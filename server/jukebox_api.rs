//! Server-only media provider. The Rust client contains neither yt-dlp nor a JS runtime.
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::AsyncReadExt,
    process::Command,
    sync::{mpsc, Mutex, Semaphore},
};
#[path = "process_tree.rs"]
mod process_tree;
pub type PcmReceiver = mpsc::Receiver<Result<Vec<u8>, std::io::Error>>;
const AUDIO_LIMIT: u64 = 128 * 1024 * 1024;
const SOURCE_LIMIT: u64 = 64 * 1024 * 1024;
const CACHE_LIMIT: u64 = 256 * 1024 * 1024;
#[derive(Clone, Debug)]
pub struct MusicError {
    pub status: u16,
    pub code: &'static str,
}
impl MusicError {
    fn new(status: u16, code: &'static str) -> Self {
        Self { status, code }
    }
}
pub struct MusicService {
    tools: PathBuf,
    cache: PathBuf,
    slot: Semaphore,
    stream_slot: Arc<Semaphore>,
    searches: Mutex<BTreeMap<String, (Instant, Value)>>,
}
impl MusicService {
    pub fn from_env() -> Self {
        Self::new(
            std::env::var_os("TAVERNE_MUSIC_TOOLS")
                .map(PathBuf::from)
                .unwrap_or_default(),
            std::env::var_os("TAVERNE_MUSIC_CACHE")
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("la-taverne-native-music")),
        )
    }
    pub fn new(tools: PathBuf, cache: PathBuf) -> Self {
        Self {
            tools,
            cache,
            slot: Semaphore::new(1),
            // Allow one independent jukebox host in each of the two rooms.
            stream_slot: Arc::new(Semaphore::new(2)),
            searches: Mutex::new(BTreeMap::new()),
        }
    }
    fn tool(&self, name: &str) -> Result<PathBuf, MusicError> {
        if self.tools.as_os_str().is_empty() {
            return Err(MusicError::new(503, "MUSIC_TOOLS_UNAVAILABLE"));
        }
        let file = self.tools.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.into()
        });
        if !file.is_file() {
            return Err(MusicError::new(503, "MUSIC_TOOLS_UNAVAILABLE"));
        }
        Ok(file)
    }
    fn extractor(&self) -> Result<Command, MusicError> {
        let mut cmd = hidden_command(self.tool("yt-dlp")?);
        cmd.args([
            "--ignore-config",
            "--no-cookies",
            "--no-cookies-from-browser",
            "--no-cache-dir",
            "--no-playlist",
            "--socket-timeout",
            "10",
            "--retries",
            "0",
            "--fragment-retries",
            "0",
            "--no-js-runtimes",
        ]);
        if let Ok(node) = self.tool("node") {
            cmd.arg("--js-runtimes")
                .arg(format!("node:{}", node.display()));
        }
        Ok(cmd)
    }
    pub async fn search(&self, query: &str) -> Result<Value, MusicError> {
        let query = query.trim();
        let argument = query_argument(query)?;
        if let Some((when, value)) = self.searches.lock().await.get(query) {
            if when.elapsed() < Duration::from_secs(60) {
                return Ok(value.clone());
            }
        }
        let _permit = self
            .slot
            .try_acquire()
            .map_err(|_| MusicError::new(429, "MUSIC_BUSY"))?;
        let mut cmd = self.extractor()?;
        cmd.args([
            "--flat-playlist",
            "--skip-download",
            "--dump-single-json",
            "--",
            &argument,
        ]);
        let bytes = capture(cmd, Duration::from_secs(40), 2 * 1024 * 1024, None).await?;
        let raw: Value = serde_json::from_slice(&bytes)
            .map_err(|_| MusicError::new(502, "INVALID_MUSIC_RESPONSE"))?;
        let entries: Vec<_> = if let Some(entries) = raw["entries"].as_array() {
            entries.iter().filter_map(song).take(5).collect()
        } else {
            song(&raw).into_iter().collect()
        };
        let response = json!({"songs":entries});
        let mut cache = self.searches.lock().await;
        if cache.len() >= 50 {
            let oldest = cache
                .iter()
                .min_by_key(|(_, v)| v.0)
                .map(|(k, _)| k.clone());
            if let Some(key) = oldest {
                cache.remove(&key);
            }
        }
        cache.insert(query.into(), (Instant::now(), response.clone()));
        Ok(response)
    }
    pub async fn audio(&self, id: &str) -> Result<Vec<u8>, MusicError> {
        if !valid_id(id) {
            return Err(MusicError::new(400, "INVALID_MUSIC_ID"));
        }
        let _permit = self
            .slot
            .try_acquire()
            .map_err(|_| MusicError::new(429, "MUSIC_BUSY"))?;
        tokio::fs::create_dir_all(&self.cache)
            .await
            .map_err(|_| MusicError::new(503, "MUSIC_CACHE_UNAVAILABLE"))?;
        let cached = self.cache.join(format!("{id}-stereo-v1.wav"));
        if let Ok(metadata) = tokio::fs::metadata(&cached).await {
            if metadata.len() > 44 && metadata.len() <= AUDIO_LIMIT {
                return tokio::fs::read(&cached)
                    .await
                    .map_err(|_| MusicError::new(503, "MUSIC_CACHE_UNAVAILABLE"));
            }
        }
        let url = format!("https://www.youtube.com/watch?v={id}");
        let mut metadata = self.extractor()?;
        metadata.args(["--skip-download", "--dump-single-json", "--", &url]);
        let bytes = capture(metadata, Duration::from_secs(40), 8 * 1024 * 1024, None).await?;
        let metadata: Value = serde_json::from_slice(&bytes)
            .map_err(|_| MusicError::new(502, "INVALID_MUSIC_RESPONSE"))?;
        let duration = metadata["duration"]
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 1.0 && *n <= 900.0)
            .ok_or_else(|| MusicError::new(400, "MUSIC_TOO_LONG"))?;
        if metadata["is_live"] == true || duration > 900.0 {
            return Err(MusicError::new(400, "MUSIC_TOO_LONG"));
        }
        let work = self.cache.join(format!("work-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir(&work)
            .await
            .map_err(|_| MusicError::new(503, "MUSIC_CACHE_UNAVAILABLE"))?;
        // Only generated UUID directories within the configured cache are removed by this guard.
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(work.clone());
        let source = work.join("source.audio");
        let output = work.join("decoded.wav");
        let mut download = self.extractor()?;
        download
            .args([
                "--format",
                "bestaudio/best",
                "--max-filesize",
                "64M",
                "--no-part",
                "--no-mtime",
                "--output",
            ])
            .arg(&source)
            .arg("--")
            .arg(&url);
        capture(
            download,
            Duration::from_secs(120),
            1024 * 1024,
            Some((&source, SOURCE_LIMIT)),
        )
        .await?;
        let mut ffmpeg = hidden_command(self.tool("ffmpeg")?);
        ffmpeg
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-i"])
            .arg(&source)
            .args([
                "-vn",
                "-t",
                "900",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-c:a",
                "pcm_s16le",
                "-f",
                "wav",
                "-y",
            ])
            .arg(&output);
        capture(
            ffmpeg,
            Duration::from_secs(60),
            1024,
            Some((&output, AUDIO_LIMIT)),
        )
        .await?;
        let size = tokio::fs::metadata(&output)
            .await
            .map_err(|_| MusicError::new(502, "MUSIC_DECODE_FAILED"))?
            .len();
        if size <= 44 || size > AUDIO_LIMIT {
            return Err(MusicError::new(413, "MUSIC_TOO_LARGE"));
        }
        self.trim_cache(size).await?;
        tokio::fs::rename(&output, &cached)
            .await
            .map_err(|_| MusicError::new(503, "MUSIC_CACHE_UNAVAILABLE"))?;
        tokio::fs::read(cached)
            .await
            .map_err(|_| MusicError::new(503, "MUSIC_CACHE_UNAVAILABLE"))
    }
    /// Download a fixed YouTube identity through a bounded pipe into FFmpeg.
    /// The receiver owns playback lifetime: dropping the HTTP body kills/reaps the
    /// FFmpeg job, and its permit is released. Search remains available meanwhile.
    pub async fn stream(&self, id: &str, position_ms: u64) -> Result<PcmReceiver, MusicError> {
        if !valid_id(id) || position_ms > 43_200_000 {
            return Err(MusicError::new(400, "INVALID_MUSIC_ID"));
        }
        let permit = self
            .stream_slot
            .clone()
            .try_acquire_owned()
            .map_err(|_| MusicError::new(429, "MUSIC_BUSY"))?;
        let extraction = self
            .slot
            .try_acquire()
            .map_err(|_| MusicError::new(429, "MUSIC_BUSY"))?;
        let mut download = self.extractor()?;
        download.args([
            "--format",
            "bestaudio/best",
            "--output",
            "-",
            "--no-part",
            "--no-mtime",
            "--",
            &format!("https://www.youtube.com/watch?v={id}"),
        ]);
        let mut decode = hidden_command(self.tool("ffmpeg")?);
        decode.stdin(Stdio::piped());
        decode.args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            "pipe:0",
        ]);
        // With a pipe, FFmpeg seeks while decoding rather than asking the CDN
        // directly; the extractor preserves the provider's required HTTP client.
        if position_ms > 0 {
            decode.args(["-ss", &format!("{:.3}", position_ms as f64 / 1000.)]);
        }
        decode.args([
            "-vn",
            "-t",
            "3600",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-c:a",
            "pcm_s16le",
            "-f",
            "s16le",
            "pipe:1",
        ]);
        let result = spawn_pcm(decode, permit, Some(download)).await;
        drop(extraction);
        Ok(result?.0)
    }
    async fn trim_cache(&self, incoming: u64) -> Result<(), MusicError> {
        let mut entries = tokio::fs::read_dir(&self.cache)
            .await
            .map_err(|_| MusicError::new(503, "MUSIC_CACHE_UNAVAILABLE"))?;
        let mut files = Vec::new();
        let mut size = 0;
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name
                .strip_suffix("-stereo-v1.wav")
                .or_else(|| name.strip_suffix(".wav"))
                .is_some_and(valid_id)
            {
                if let Ok(metadata) = entry.metadata().await {
                    size += metadata.len();
                    files.push((metadata.modified().ok(), metadata.len(), entry.path()));
                }
            }
        }
        files.sort_by_key(|v| v.0);
        for (_, length, path) in files {
            if size + incoming <= CACHE_LIMIT {
                break;
            }
            tokio::fs::remove_file(path)
                .await
                .map_err(|_| MusicError::new(503, "MUSIC_CACHE_UNAVAILABLE"))?;
            size = size.saturating_sub(length);
        }
        Ok(())
    }
}
struct InputProcess {
    child: tokio::process::Child,
    tree: Option<process_tree::ProcessTree>,
    pump: tokio::task::JoinHandle<std::io::Result<u64>>,
}
impl Drop for InputProcess {
    fn drop(&mut self) {
        self.pump.abort();
    }
}
async fn stop_input(input: &mut Option<InputProcess>) {
    if let Some(mut input) = input.take() {
        input.pump.abort();
        drop(input.tree.take());
        let _ = input.child.kill().await;
        let _ = input.child.wait().await;
    }
}
async fn spawn_pcm(
    command: Command,
    permit: tokio::sync::OwnedSemaphorePermit,
    download: Option<Command>,
) -> Result<(PcmReceiver, u32, Option<u32>), MusicError> {
    let (mut child, tree) = process_tree::spawn(command)
        .await
        .map_err(|_| MusicError::new(503, "MUSIC_TOOLS_UNAVAILABLE"))?;
    let pid = child.id().unwrap_or(0);
    let mut input = None;
    if let Some(download) = download {
        let (mut downloader, download_tree) = match process_tree::spawn(download).await {
            Ok(value) => value,
            Err(_) => {
                drop(tree);
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(MusicError::new(503, "MUSIC_TOOLS_UNAVAILABLE"));
            }
        };
        let mut source = downloader
            .stdout
            .take()
            .ok_or_else(|| MusicError::new(502, "MUSIC_PROCESS_FAILED"))?;
        let mut target = child
            .stdin
            .take()
            .ok_or_else(|| MusicError::new(502, "MUSIC_PROCESS_FAILED"))?;
        let pump = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let count = tokio::io::copy(&mut source, &mut target).await;
            let _ = target.shutdown().await;
            count
        });
        input = Some(InputProcess {
            child: downloader,
            tree: Some(download_tree),
            pump,
        });
    }
    let mut output = child
        .stdout
        .take()
        .ok_or_else(|| MusicError::new(502, "MUSIC_PROCESS_FAILED"))?;
    let mut first = vec![0u8; 16_384];
    let count = match tokio::time::timeout(Duration::from_secs(20), output.read(&mut first)).await {
        Ok(Ok(n)) if n > 0 => n,
        _ => {
            stop_input(&mut input).await;
            drop(tree);
            let _ = child.kill().await;
            let _ = child.wait().await;
            return Err(MusicError::new(502, "MUSIC_PROVIDER_UNAVAILABLE"));
        }
    };
    first.truncate(count);
    let input_pid = input.as_ref().and_then(|input| input.child.id());
    let (sender, receiver) = mpsc::channel(4);
    tokio::spawn(async move {
        let _permit = permit;
        let tree = tree;
        let mut bytes_produced = first.len() as u64;
        let _ = sender.send(Ok(first)).await;
        loop {
            let mut data = vec![0u8; 16_384];
            let next = tokio::select! {_=sender.closed()=>break,read=tokio::time::timeout(Duration::from_secs(20),output.read(&mut data))=>read};
            match next {
                Ok(Ok(0)) => {
                    let result = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
                    let upstream_ok = if let Some(input) = input.as_mut() {
                        matches!(tokio::time::timeout(Duration::from_secs(3),input.child.wait()).await,Ok(Ok(status))if status.success())
                    } else {
                        true
                    };
                    if !matches!(result,Ok(Ok(status))if status.success())
                        || (!upstream_ok && bytes_produced < 3600 * 192000)
                    {
                        let _ = sender
                            .send(Err(std::io::Error::other("Décodage musical interrompu")))
                            .await;
                    }
                    break;
                }
                Ok(Ok(n)) => {
                    bytes_produced += n as u64;
                    data.truncate(n);
                    if sender.send(Ok(data)).await.is_err() {
                        break;
                    }
                }
                _ => {
                    let _ = sender
                        .send(Err(std::io::Error::new(
                            std::io::ErrorKind::TimedOut,
                            "Flux musical interrompu",
                        )))
                        .await;
                    break;
                }
            }
        }
        drop(output);
        stop_input(&mut input).await;
        drop(tree);
        let _ = child.kill().await;
        let _ = child.wait().await;
    });
    Ok((receiver, pid, input_pid))
}

fn hidden_command(path: PathBuf) -> Command {
    let mut cmd = Command::new(path);
    cmd.kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    process_tree::configure(&mut cmd);
    cmd
}
async fn capture(
    command: Command,
    timeout: Duration,
    limit: u64,
    watch: Option<(&Path, u64)>,
) -> Result<Vec<u8>, MusicError> {
    let (mut child, _tree) = process_tree::spawn(command)
        .await
        .map_err(|_| MusicError::new(503, "MUSIC_TOOLS_UNAVAILABLE"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| MusicError::new(502, "MUSIC_PROCESS_FAILED"))?;
    let read = async {
        let mut bytes = Vec::new();
        stdout
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| MusicError::new(502, "MUSIC_PROCESS_FAILED"))?;
        if bytes.len() as u64 > limit {
            return Err(MusicError::new(413, "MUSIC_RESPONSE_TOO_LARGE"));
        }
        Ok(bytes)
    };
    let wait = async {
        let mut timer = tokio::time::interval(Duration::from_millis(200));
        loop {
            tokio::select! {status=child.wait()=>{let status=status.map_err(|_|MusicError::new(502,"MUSIC_PROCESS_FAILED"))?;if !status.success(){return Err(MusicError::new(502,"MUSIC_PROVIDER_UNAVAILABLE"))}return Ok(())},_=timer.tick()=>{if let Some((path,max))=watch{if tokio::fs::metadata(path).await.is_ok_and(|m|m.len()>max){return Err(MusicError::new(413,"MUSIC_TOO_LARGE"))}}}}
        }
    };
    let result = tokio::time::timeout(timeout, async { tokio::try_join!(read, wait) }).await;
    match result {
        Ok(Ok((bytes, ()))) => Ok(bytes),
        other => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            match other {
                Ok(Err(error)) => Err(error),
                _ => Err(MusicError::new(504, "MUSIC_TIMEOUT")),
            }
        }
    }
}
pub fn valid_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
pub fn query_argument(query: &str) -> Result<String, MusicError> {
    if query.is_empty() || query.chars().count() > 240 || query.chars().any(char::is_control) {
        return Err(MusicError::new(400, "INVALID_MUSIC_QUERY"));
    }
    if query.contains("://") {
        let url =
            reqwest::Url::parse(query).map_err(|_| MusicError::new(400, "INVALID_MUSIC_QUERY"))?;
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
            return Err(MusicError::new(400, "INVALID_MUSIC_QUERY"));
        }
        let id = match url.host_str() {
            Some("youtu.be") => url.path().trim_start_matches('/').to_owned(),
            Some("youtube.com" | "www.youtube.com" | "music.youtube.com" | "m.youtube.com") => url
                .query_pairs()
                .find(|(k, _)| k == "v")
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default(),
            _ => String::new(),
        };
        if !valid_id(&id) {
            return Err(MusicError::new(400, "INVALID_MUSIC_QUERY"));
        }
        Ok(format!("https://www.youtube.com/watch?v={id}"))
    } else {
        Ok(format!("ytsearch5:{query}"))
    }
}
fn song(value: &Value) -> Option<Value> {
    let id = value["id"].as_str().filter(|id| valid_id(id))?;
    let duration = value["duration"]
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 1.0)?;
    Some(
        json!({"id":id,"title":value["title"].as_str().unwrap_or("Musique").chars().filter(|c|!c.is_control()).take(140).collect::<String>(),"source":format!("youtube:{id}"),"by":value["uploader"].as_str().unwrap_or("YouTube").chars().take(64).collect::<String>(),"duration":duration.round() as u64}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "child-process fixture used by streaming cancellation test"]
    fn pcm_pipe_fixture() {
        use std::io::Write;
        let mut output = std::io::stdout().lock();
        let data = vec![0u8; 16_384];
        loop {
            if output.write_all(&data).is_err() {
                break;
            }
            let _ = output.flush();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    #[test]
    #[ignore = "child-process fixture for the extractor/decoder pipe"]
    fn pcm_copy_fixture() {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::stdout().lock());
    }
    #[tokio::test]
    async fn piped_stream_cancellation_reaps_both_helpers() {
        let executable = std::env::current_exe().unwrap();
        let slots = Arc::new(Semaphore::new(1));
        let mut source = hidden_command(executable.clone());
        source.args([
            "--ignored",
            "--exact",
            "jukebox_api::tests::pcm_pipe_fixture",
            "--nocapture",
        ]);
        let mut decoder = hidden_command(executable);
        decoder.stdin(Stdio::piped());
        decoder.args([
            "--ignored",
            "--exact",
            "jukebox_api::tests::pcm_copy_fixture",
            "--nocapture",
        ]);
        let (receiver, decoder_pid, source_pid) = spawn_pcm(
            decoder,
            slots.clone().try_acquire_owned().unwrap(),
            Some(source),
        )
        .await
        .unwrap();
        let until = Instant::now() + Duration::from_secs(2);
        while receiver.len() < 4 && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(receiver.max_capacity(), 4);
        assert_eq!(receiver.len(), 4);
        drop(receiver);
        let _released = tokio::time::timeout(Duration::from_secs(3), slots.acquire())
            .await
            .expect("Piped decoder permit was not released")
            .unwrap();
        for pid in [decoder_pid, source_pid.unwrap()] {
            #[cfg(windows)]
            unsafe {
                use windows_sys::Win32::{
                    Foundation::CloseHandle,
                    System::Threading::{
                        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                    },
                };
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !h.is_null() {
                    let mut status = 0;
                    let ok = GetExitCodeProcess(h, &mut status);
                    CloseHandle(h);
                    assert!(
                        ok != 0 && status != 259,
                        "Piped helper still running after cancellation"
                    );
                }
            }
            #[cfg(unix)]
            unsafe {
                assert_ne!(
                    libc::kill(pid as i32, 0),
                    0,
                    "Piped helper still running after cancellation"
                );
            }
        }
    }
    #[tokio::test]
    async fn streaming_backpressure_and_cancellation_release_process_and_permit() {
        let slots = Arc::new(Semaphore::new(1));
        let permit = slots.clone().try_acquire_owned().unwrap();
        let mut command = hidden_command(std::env::current_exe().unwrap());
        command.args([
            "--ignored",
            "--exact",
            "jukebox_api::tests::pcm_pipe_fixture",
            "--nocapture",
        ]);
        let (receiver, pid, _) = spawn_pcm(command, permit, None).await.unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(receiver.max_capacity(), 4);
        assert_eq!(receiver.len(), 4);
        drop(receiver);
        let _released = tokio::time::timeout(Duration::from_secs(3), slots.acquire())
            .await
            .expect("Playback permit was not released")
            .unwrap();
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::{
                Foundation::CloseHandle,
                System::Threading::{
                    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                },
            };
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !handle.is_null() {
                let mut status = 0;
                let ok = GetExitCodeProcess(handle, &mut status);
                CloseHandle(handle);
                assert!(
                    ok != 0 && status != 259,
                    "Decoder still running after cancellation"
                );
            }
        }
        #[cfg(unix)]
        unsafe {
            assert_ne!(
                libc::kill(pid as i32, 0),
                0,
                "Decoder still running after cancellation"
            );
        }
    }
    #[test]
    fn only_fixed_youtube_ids_can_reach_extractor() {
        assert!(valid_id("LrM_Y39Gmhk"));
        assert!(!valid_id("--exec=cmd"));
        assert_eq!(
            query_argument("https://youtu.be/LrM_Y39Gmhk").unwrap(),
            "https://www.youtube.com/watch?v=LrM_Y39Gmhk"
        );
        assert!(query_argument("https://localhost/private").is_err());
        assert!(query_argument("x\n--exec").is_err());
        assert_eq!(
            query_argument("--exec powershell").unwrap(),
            "ytsearch5:--exec powershell"
        );
    }
    #[test]
    fn songs_are_bounded() {
        for seconds in [1801, 7200, 43200] {
            assert!(song(&json!({"id":"LrM_Y39Gmhk","duration":seconds})).is_some());
        }
        assert!(song(&json!({"id":"LrM_Y39Gmhk","duration":0})).is_none());
        assert_eq!(
            song(&json!({"id":"LrM_Y39Gmhk","duration":180,"title":"Titre"})).unwrap()["source"],
            "youtube:LrM_Y39Gmhk"
        )
    }
    #[tokio::test]
    async fn missing_tools_are_reported_without_network() {
        let service = MusicService::new(PathBuf::new(), PathBuf::new());
        assert_eq!(
            service.search("test").await.unwrap_err().code,
            "MUSIC_TOOLS_UNAVAILABLE"
        );
        assert_eq!(
            service.audio("bad").await.unwrap_err().code,
            "INVALID_MUSIC_ID"
        )
    }
    #[test]
    #[ignore = "child-process fixture invoked only by bounded_process_capture"]
    fn slow_process_fixture() {
        std::thread::sleep(Duration::from_secs(10));
    }
    #[tokio::test]
    async fn bounded_process_capture() {
        let executable = std::env::current_exe().unwrap();
        let mut list = hidden_command(executable.clone());
        list.arg("--list");
        let error = capture(list, Duration::from_secs(5), 16, None)
            .await
            .unwrap_err();
        assert_eq!(error.code, "MUSIC_RESPONSE_TOO_LARGE");
        let mut slow = hidden_command(executable);
        slow.args([
            "--ignored",
            "--exact",
            "jukebox_api::tests::slow_process_fixture",
            "--nocapture",
        ]);
        let start = Instant::now();
        let error = capture(slow, Duration::from_millis(100), 1024, None)
            .await
            .unwrap_err();
        assert_eq!(error.code, "MUSIC_TIMEOUT");
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
