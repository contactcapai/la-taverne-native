//! The original jukebox's local resolver/decoder, without Tauri or a video window.
use crate::{model, music, process_tree, protocol::Song, youtube};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::{io::AsyncReadExt, process::Command};

struct Tool {
    name: &'static str,
    size: u64,
    sha256: &'static str,
    compressed: &'static [u8],
}
const TOOLS: &[Tool] = &[
    Tool {
        name: "yt-dlp.exe",
        size: 23575744,
        sha256: "f5389d3698ecde4ef06f4e6b1ce0294fe9ac1396228c8990b8d3416d6d177a7d",
        compressed: include_bytes!("../assets/music-tools/yt-dlp.exe.gz"),
    },
    Tool {
        name: "node.exe",
        size: 85119640,
        sha256: "c5ff4c736112dd483c750fd4149d30c8a116db1a49b8b3ec88be4b65e6c86c19",
        compressed: include_bytes!("../assets/music-tools/node.exe.gz"),
    },
    Tool {
        name: "ffmpeg.exe",
        size: 227398656,
        sha256: "09948d4cdd0650da6ff5a87577469f2a218dc2615ae379f8f734d24c49de0f73",
        compressed: include_bytes!("../assets/music-tools/ffmpeg.exe.gz"),
    },
];
static PREPARING: Mutex<()> = Mutex::new(());
fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Acquire)
}

fn valid_file(path: &Path, tool: &Tool, stop: &AtomicBool) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    if file.metadata().map(|m| m.len()).ok() != Some(tool.size) {
        return false;
    }
    let mut hash = Sha256::new();
    let mut bytes = [0u8; 65536];
    loop {
        if stopped(stop) {
            return false;
        }
        match file.read(&mut bytes) {
            Ok(0) => break,
            Ok(n) => hash.update(&bytes[..n]),
            Err(_) => return false,
        }
    }
    format!("{:x}", hash.finalize()) == tool.sha256
}
fn tools(stop: &AtomicBool, playback: bool) -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Err("La lecture YouTube locale est disponible sur Windows.".into());
    }
    let _guard = loop {
        if stopped(stop) {
            return Err("Préparation arrêtée.".into());
        }
        match PREPARING.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::Poisoned(error)) => break error.into_inner(),
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let root = model::data_dir().join("music-tools/2026.10.26-v1");
    fs::create_dir_all(&root).map_err(|e| format!("Préparation du Jukebox : {e}"))?;
    for tool in TOOLS.iter().take(if playback { 3 } else { 2 }) {
        let destination = root.join(tool.name);
        if valid_file(&destination, tool, stop) {
            continue;
        }
        let temporary = root.join(format!("{}.{}.tmp", tool.name, uuid::Uuid::new_v4()));
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _cleanup = Cleanup(temporary.clone());
        let mut target = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| e.to_string())?;
        let mut decoder = flate2::read::GzDecoder::new(tool.compressed);
        let mut hash = Sha256::new();
        let mut total = 0u64;
        let mut bytes = [0u8; 65536];
        loop {
            if stopped(stop) {
                return Err("Préparation arrêtée.".into());
            }
            let n = decoder
                .read(&mut bytes)
                .map_err(|_| "Les outils intégrés du Jukebox sont endommagés.")?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > tool.size {
                return Err("Outil musical de taille incorrecte.".into());
            }
            hash.update(&bytes[..n]);
            target.write_all(&bytes[..n]).map_err(|e| e.to_string())?;
        }
        if total != tool.size || format!("{:x}", hash.finalize()) != tool.sha256 {
            return Err(
                "L’empreinte d’un outil musical est incorrecte. Réinstallez La Taverne.".into(),
            );
        }
        target.sync_all().map_err(|e| e.to_string())?;
        drop(target);
        if destination.exists() {
            fs::remove_file(&destination).map_err(|e| e.to_string())?;
        }
        fs::rename(&temporary, &destination).map_err(|e| e.to_string())?;
    }
    for (name, text) in [
        (
            "yt-dlp-LICENSES.txt",
            include_str!("../assets/music-tools/yt-dlp-LICENSES.txt"),
        ),
        (
            "Node-LICENSE.txt",
            include_str!("../assets/music-tools/Node-LICENSE.txt"),
        ),
        (
            "FFmpeg-LICENSE.txt",
            include_str!("../assets/music-tools/FFmpeg-LICENSE.txt"),
        ),
        (
            "FFmpeg-README.txt",
            include_str!("../assets/music-tools/FFmpeg-README.txt"),
        ),
        (
            "PROVENANCE.txt",
            include_str!("../assets/music-tools/PROVENANCE.txt"),
        ),
    ] {
        let path = root.join(name);
        if !path.exists() {
            fs::write(path, text).map_err(|e| e.to_string())?;
        }
    }
    Ok(root)
}
fn base(root: &Path) -> Command {
    let mut command = Command::new(root.join("yt-dlp.exe"));
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args([
            "--ignore-config",
            "--no-cookies",
            "--no-cookies-from-browser",
            "--no-cache-dir",
            "--no-playlist",
            "--socket-timeout",
            "12",
            "--retries",
            "0",
            "--js-runtimes",
        ])
        .arg(format!("node:{}", root.join("node.exe").display()));
    command
}
async fn cancelled(stop: &AtomicBool) {
    while !stopped(stop) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
async fn pause_requested(paused: &AtomicBool) {
    while !paused.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
async fn bounded(
    mut input: impl tokio::io::AsyncRead + Unpin,
    limit: u64,
) -> Result<Vec<u8>, std::io::Error> {
    let mut bytes = Vec::new();
    (&mut input).take(limit + 1).read_to_end(&mut bytes).await?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::other("Réponse musicale trop volumineuse"));
    }
    Ok(bytes)
}
fn provider_error(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr).to_lowercase();
    if text.contains("sign in") || text.contains("not a bot") || text.contains("confirm your age") {
        "YouTube demande une vérification et refuse ce titre sur ce PC. Aucun compte ni cookie n’est utilisé. Choisissez un autre morceau.".into()
    } else if text.contains("private") || text.contains("unavailable") || text.contains("removed") {
        "Cette vidéo est indisponible, privée ou supprimée.".into()
    } else {
        "YouTube n’a pas fourni de flux lisible. Réessayez ou choisissez un autre morceau.".into()
    }
}
async fn capture(command: Command, stop: &AtomicBool) -> Result<Option<Value>, String> {
    let (mut child, tree) = process_tree::spawn(command)
        .await
        .map_err(|e| format!("Démarrage du Jukebox : {e}"))?;
    let stdout = child.stdout.take().ok_or("Sortie du lecteur absente")?;
    let stderr = child.stderr.take().ok_or("Diagnostic du lecteur absent")?;
    let operation = async {
        let (out, err, status) = tokio::try_join!(
            bounded(stdout, 8 * 1024 * 1024),
            bounded(stderr, 65536),
            child.wait()
        )
        .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(provider_error(&err));
        }
        serde_json::from_slice(&out)
            .map(Some)
            .map_err(|_| "Réponse YouTube illisible.".to_string())
    };
    let result = tokio::select! { biased;
        _=cancelled(stop)=>Ok(None),
        result=tokio::time::timeout(Duration::from_secs(45),operation)=>match result {
            Ok(result)=>result,
            Err(_)=>Err("YouTube met trop de temps à répondre.".to_string()),
        },
    };
    drop(tree);
    let _ = child.kill().await;
    let _ = child.wait().await;
    result
}
fn query_arg(query: &str) -> Result<String, String> {
    let query = query.trim();
    if query.is_empty() || query.len() > 240 || query.chars().any(char::is_control) {
        return Err("Saisissez un titre ou un lien YouTube.".into());
    }
    if query.contains("://") {
        return youtube::url_id(query)
            .map(|id| format!("https://www.youtube.com/watch?v={id}"))
            .ok_or_else(|| "Collez le lien d’une vidéo YouTube.".into());
    }
    Ok(format!("ytsearch5:{query}"))
}
fn song(value: &Value) -> Option<Song> {
    let id = value["id"].as_str().filter(|id| youtube::valid_id(id))?;
    let duration = value["duration"]
        .as_f64()
        .filter(|d| d.is_finite() && *d >= 1. && *d <= 43200.)?;
    Some(Song {
        id: id.into(),
        title: model::clean_text(value["title"].as_str().unwrap_or("Musique YouTube"), 140),
        source: format!("youtube:{id}"),
        by: String::new(),
        duration: duration.round() as u64,
    })
}
pub fn search(query: &str) -> Result<Vec<Song>, String> {
    let argument = query_arg(query)?;
    let stop = AtomicBool::new(false);
    let root = tools(&stop, false)?;
    let mut command = base(&root);
    command.args([
        "--flat-playlist",
        "--skip-download",
        "--dump-single-json",
        "--",
        &argument,
    ]);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let value = runtime
        .block_on(capture(command, &stop))?
        .ok_or("Recherche arrêtée")?;
    Ok(value["entries"]
        .as_array()
        .map(|entries| entries.iter().filter_map(song).take(5).collect())
        .unwrap_or_else(|| song(&value).into_iter().collect()))
}
fn stream_headers(value: &Value) -> Result<(String, String), String> {
    let url = value["url"].as_str().ok_or("Flux musical absent")?;
    let parsed = reqwest::Url::parse(url).map_err(|_| "Flux musical invalide")?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !parsed
            .host_str()
            .is_some_and(|h| h.ends_with(".googlevideo.com"))
    {
        return Err("Source musicale inattendue.".into());
    }
    let mut headers = String::new();
    if let Some(values) = value["http_headers"].as_object() {
        for (key, value) in values {
            if let Some(value) = value.as_str() {
                if !key.contains(['\r', '\n'])
                    && !value.contains(['\r', '\n'])
                    && !matches!(
                        key.to_ascii_lowercase().as_str(),
                        "cookie" | "authorization"
                    )
                {
                    headers.push_str(&format!("{key}: {value}\r\n"));
                }
            }
        }
    }
    Ok((parsed.to_string(), headers))
}
pub fn play(
    id: &str,
    position: u64,
    stop: &AtomicBool,
    paused: &AtomicBool,
    tx: &SyncSender<music::MusicEvent>,
    metadata: &Arc<Mutex<Option<music::Metadata>>>,
) -> Result<bool, String> {
    if !youtube::valid_id(id) || position > 43200_000 {
        return Err("Morceau YouTube invalide.".into());
    }
    let root = tools(stop, true)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let mut command = base(&root);
        command
            .args([
                "--skip-download",
                "--dump-single-json",
                "-f",
                "bestaudio[protocol^=m3u8]/best[protocol^=m3u8]",
                "--",
            ])
            .arg(format!("https://www.youtube.com/watch?v={id}"));
        let Some(value) = capture(command, stop).await? else {
            return Ok(false);
        };
        let song = song(&value).ok_or("Ce morceau est indisponible ou sa durée est inconnue.")?;
        let (url, headers) = stream_headers(&value)?;
        if let Ok(mut slot) = metadata.lock() {
            *slot = Some(music::Metadata {
                title: song.title,
                duration: song.duration,
            });
        }
        let mut decoder = Command::new(root.join("ffmpeg.exe"));
        decoder
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .args([
                "-v",
                "error",
                "-nostdin",
                "-rw_timeout",
                "15000000",
                "-headers",
                &headers,
            ]);
        if position > 0 {
            decoder
                .arg("-ss")
                .arg(format!("{:.3}", position as f64 / 1000.));
        }
        decoder.args([
            "-i", &url, "-vn", "-f", "s16le", "-ar", "48000", "-ac", "2", "pipe:1",
        ]);
        let (mut child, tree) = process_tree::spawn(decoder)
            .await
            .map_err(|e| format!("Démarrage du décodeur : {e}"))?;
        let mut stdout = child.stdout.take().ok_or("Sortie audio absente")?;
        let stderr = child.stderr.take().ok_or("Diagnostic audio absent")?;
        // Continuously drain stderr without letting diagnostics consume unbounded memory.
        let diagnostics = tokio::spawn(async move {
            let mut stderr = stderr;
            let mut buffer = [0; 4096];
            while stderr.read(&mut buffer).await.is_ok_and(|n| n > 0) {}
        });
        let result = stream_pcm(&mut stdout, stop, paused, tx, Duration::from_secs(20)).await;
        let result = if matches!(result, Ok(true)) {
            tokio::select! { biased;
                _=cancelled(stop)=>Ok(false),
                status=tokio::time::timeout(Duration::from_secs(3),child.wait())=>match status {
                    Ok(Ok(status)) if status.success()=>Ok(true),
                    _=>Err("Le flux musical s’est interrompu. La file est conservée.".into()),
                }
            }
        } else {
            result
        };
        drop(tree);
        let _ = child.kill().await;
        let _ = child.wait().await;
        diagnostics.abort();
        let _ = diagnostics.await;
        result
    })
}
async fn stream_pcm(
    input: &mut (impl tokio::io::AsyncRead + Unpin),
    stop: &AtomicBool,
    paused: &AtomicBool,
    tx: &SyncSender<music::MusicEvent>,
    stall: Duration,
) -> Result<bool, String> {
    let mut frame = [0u8; 3840];
    let mut fill = 0;
    let mut sent = false;
    let mut due = Instant::now();
    loop {
        if stopped(stop) {
            return Ok(false);
        }
        while paused.load(Ordering::Acquire) {
            if stopped(stop) {
                return Ok(false);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
            due = Instant::now();
        }
        let n = tokio::select! { biased;
            _=cancelled(stop)=>return Ok(false),
            _=pause_requested(paused)=>continue,
            result=tokio::time::timeout(stall,input.read(&mut frame[fill..]))=>result.map_err(|_|"Le flux musical ne répond plus.")?.map_err(|e|e.to_string())?,
        };
        if n == 0 {
            if !sent || fill % 4 != 0 {
                return Err("Flux audio vide ou tronqué.".into());
            }
            if fill > 0
                && !music::send_frame(
                    tx,
                    frame[..fill]
                        .chunks_exact(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]]))
                        .collect(),
                    stop,
                    paused,
                )
            {
                return Ok(false);
            }
            return Ok(true);
        }
        fill += n;
        if fill < frame.len() {
            continue;
        }
        if !music::send_frame(
            tx,
            frame
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect(),
            stop,
            paused,
        ) {
            return Ok(false);
        }
        sent = true;
        fill = 0;
        due += Duration::from_millis(20);
        while Instant::now() < due && !paused.load(Ordering::Acquire) {
            if stopped(stop) {
                return Ok(false);
            }
            tokio::time::sleep(
                due.saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(10)),
            )
            .await;
        }
        if Instant::now().saturating_duration_since(due) > Duration::from_millis(200) {
            due = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn queries_and_streams_cannot_select_an_arbitrary_command_or_host() {
        assert_eq!(query_arg("funk groove").unwrap(), "ytsearch5:funk groove");
        assert_eq!(
            query_arg("https://youtu.be/v1tW5sBiiQQ").unwrap(),
            "https://www.youtube.com/watch?v=v1tW5sBiiQQ"
        );
        assert_eq!(query_arg("--exec=cmd").unwrap(), "ytsearch5:--exec=cmd");
        assert!(query_arg("one\ntwo").is_err());
        assert!(query_arg("https://evil.invalid/music").is_err());
        for url in [
            "http://r.googlevideo.com/a",
            "https://googlevideo.com.evil.invalid/a",
            "https://user:secret@r.googlevideo.com/a",
        ] {
            assert!(stream_headers(&serde_json::json!({"url":url})).is_err());
        }
        let (_, headers) = stream_headers(
            &serde_json::json!({"url":"https://r.googlevideo.com/a","http_headers":{
                "User-Agent":"test","Cookie":"private","Authorization":"private","Bad":"a\r\nb"
            }}),
        )
        .unwrap();
        assert_eq!(headers, "User-Agent: test\r\n");
    }
    #[test]
    fn metadata_supports_long_tracks_and_never_launches_a_guest_video() {
        let value = serde_json::json!({"id":"v1tW5sBiiQQ","title":"Long mix","duration":7200});
        let track = song(&value).unwrap();
        assert_eq!(track.duration, 7200);
        // Requests keep the existing server's supported source. Only the host
        // publishes the audio source, which 0.2.6/0.2.7 won't treat as a player.
        assert!(crate::protocol::remote_song_source(&track.source));
        let broadcast = format!("youtube-audio:{}", track.id);
        assert!(broadcast.strip_prefix("youtube:").is_none());
        assert_eq!(youtube::source_id(&broadcast), Some("v1tW5sBiiQQ"));
        assert!(song(&serde_json::json!({"id":"v1tW5sBiiQQ","duration":0})).is_none());
    }
    #[test]
    fn local_pcm_preserves_stereo_and_rejects_truncated_or_empty_output() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let stop = AtomicBool::new(false);
        let paused = AtomicBool::new(false);
        let (tx, rx) = mpsc::sync_channel(8);
        let bytes = (0..961)
            .flat_map(|_| [1234i16.to_le_bytes(), (-2345i16).to_le_bytes()].concat())
            .collect::<Vec<_>>();
        assert!(runtime
            .block_on(stream_pcm(
                &mut bytes.as_slice(),
                &stop,
                &paused,
                &tx,
                Duration::from_secs(1)
            ))
            .unwrap());
        let music::MusicEvent::Frame(first) = rx.recv().unwrap() else {
            panic!("frame expected")
        };
        assert_eq!(first.len(), 1920);
        assert!(first.chunks_exact(2).all(|s| s == [1234, -2345]));
        let music::MusicEvent::Frame(tail) = rx.recv().unwrap() else {
            panic!("tail expected")
        };
        assert_eq!(tail, [1234, -2345]);
        assert!(runtime
            .block_on(stream_pcm(
                &mut [].as_slice(),
                &stop,
                &paused,
                &tx,
                Duration::from_secs(1)
            ))
            .is_err());
        let mut truncated = bytes;
        truncated.push(1);
        assert!(runtime
            .block_on(stream_pcm(
                &mut truncated.as_slice(),
                &stop,
                &paused,
                &tx,
                Duration::from_secs(1)
            ))
            .is_err());
    }
    #[test]
    fn local_pcm_cancels_while_paused_or_waiting_on_a_silent_decoder() {
        for initially_paused in [false, true] {
            let stop = Arc::new(AtomicBool::new(false));
            let cancel = stop.clone();
            let worker = std::thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                let (mut input, _writer) = tokio::io::duplex(4096);
                let (tx, _rx) = mpsc::sync_channel(8);
                runtime.block_on(stream_pcm(
                    &mut input,
                    &cancel,
                    &AtomicBool::new(initially_paused),
                    &tx,
                    Duration::from_secs(30),
                ))
            });
            std::thread::sleep(Duration::from_millis(50));
            let start = Instant::now();
            stop.store(true, Ordering::Release);
            assert!(!worker.join().unwrap().unwrap());
            assert!(start.elapsed() < Duration::from_secs(1));
        }
    }
}
