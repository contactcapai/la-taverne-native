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

/// The jukebox's third-party tools. Since 0.8 they are no longer inside the executable: they are
/// downloaded once, at first use, from the update server (`<updates>/music-tools/<version>/<name>.gz`),
/// and checked against the size and SHA-256 below, which the signed executable carries. An update
/// of La Taverne that keeps the same tools downloads nothing. Tools already extracted by an
/// earlier version (same folder) are used as they are.
struct Tool {
    name: &'static str,
    size: u64,
    sha256: &'static str,
}
const TOOLS_VERSION: &str = "2026.10.26-v1";
const TOOLS: &[Tool] = &[
    Tool {
        name: "yt-dlp.exe",
        size: 23575744,
        sha256: "f5389d3698ecde4ef06f4e6b1ce0294fe9ac1396228c8990b8d3416d6d177a7d",
    },
    Tool {
        name: "node.exe",
        size: 85119640,
        sha256: "c5ff4c736112dd483c750fd4149d30c8a116db1a49b8b3ec88be4b65e6c86c19",
    },
    Tool {
        name: "ffmpeg.exe",
        size: 227398656,
        sha256: "09948d4cdd0650da6ff5a87577469f2a218dc2615ae379f8f734d24c49de0f73",
    },
];
/// Where the tools are served when the build names no update channel.
const DEFAULT_UPDATES: &str = "https://taverne-native.esportdessacres.fr/updates/native.json";
static PREPARING: Mutex<()> = Mutex::new(());
/// Tools whose SHA-256 was checked during this session: later uses only check the size.
static VERIFIED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Download in progress (tool, bytes written, bytes to write for all the tools needed now).
static PROGRESS: Mutex<Option<(&'static str, u64, u64)>> = Mutex::new(None);

fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Acquire)
}
/// « Préparation du Jukebox (une seule fois) : téléchargement de node.exe, 42 % » while the
/// tools download; `None` otherwise.
pub fn preparation() -> Option<String> {
    let progress = PROGRESS.lock().ok()?;
    let (name, done, total) = (*progress)?;
    let percent = if total == 0 { 0 } else { done * 100 / total };
    Some(format!("Préparation du Jukebox (une seule fois) : téléchargement de {name}, {percent} %"))
}
fn set_progress(value: Option<(&'static str, u64, u64)>) {
    if let Ok(mut progress) = PROGRESS.lock() {
        *progress = value;
    }
}

/// `<folder of the update manifest>/music-tools/<version>/`. `TAVERNE_MUSIC_TOOLS_URL` replaces
/// it (tests, a local copy); HTTPS is required except on this PC.
fn tools_url() -> Result<reqwest::Url, String> {
    let base = match std::env::var("TAVERNE_MUSIC_TOOLS_URL") {
        Ok(url) if !url.trim().is_empty() => format!("{}/", url.trim().trim_end_matches('/')),
        _ => {
            let manifest = option_env!("TAVERNE_NATIVE_UPDATE_URL")
                .filter(|u| !u.is_empty())
                .unwrap_or(DEFAULT_UPDATES);
            let manifest =
                reqwest::Url::parse(manifest).map_err(|_| "Adresse des mises à jour invalide.")?;
            manifest
                .join(&format!("music-tools/{TOOLS_VERSION}/"))
                .map_err(|_| "Adresse des outils du Jukebox invalide.")?
                .to_string()
        }
    };
    let url = reqwest::Url::parse(&base).map_err(|_| "Adresse des outils du Jukebox invalide.")?;
    let local = url.host_str().is_some_and(|h| h == "127.0.0.1" || h == "localhost");
    if url.scheme() != "https" && !(local && url.scheme() == "http") {
        return Err("Les outils du Jukebox ne se téléchargent qu’en HTTPS.".into());
    }
    Ok(url)
}

fn hash_matches(path: &Path, tool: &Tool, stop: &AtomicBool) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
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
/// Size every time; SHA-256 once per session and file.
fn valid_file(path: &Path, tool: &Tool, stop: &AtomicBool) -> bool {
    if fs::metadata(path).map(|m| m.len()).ok() != Some(tool.size) {
        return false;
    }
    if VERIFIED.lock().is_ok_and(|v| v.iter().any(|p| p == path)) {
        return true;
    }
    let valid = hash_matches(path, tool, stop);
    if valid {
        if let Ok(mut verified) = VERIFIED.lock() {
            verified.push(path.to_path_buf());
        }
    }
    valid
}
fn forget(path: &Path) {
    if let Ok(mut verified) = VERIFIED.lock() {
        verified.retain(|p| p != path);
    }
}

/// Writes `tool`, decompressed from `compressed`, to `temporary`, and checks its size and
/// SHA-256. `done`/`total`: progress over all the tools prepared now.
fn unpack(
    compressed: impl Read,
    tool: &'static Tool,
    temporary: &Path,
    stop: &AtomicBool,
    done: u64,
    total: u64,
) -> Result<(), String> {
    let mut target = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporary)
        .map_err(|e| e.to_string())?;
    let mut decoder = flate2::read::GzDecoder::new(compressed);
    let mut hash = Sha256::new();
    let mut written = 0u64;
    let mut bytes = [0u8; 65536];
    loop {
        if stopped(stop) {
            return Err("Préparation arrêtée.".into());
        }
        let n = decoder.read(&mut bytes).map_err(|_| {
            "Téléchargement des outils du Jukebox interrompu ou endommagé. Réessayez."
        })?;
        if n == 0 {
            break;
        }
        written += n as u64;
        if written > tool.size {
            return Err("Outil musical de taille incorrecte.".into());
        }
        hash.update(&bytes[..n]);
        target.write_all(&bytes[..n]).map_err(|e| e.to_string())?;
        set_progress(Some((tool.name, done + written, total)));
    }
    if written != tool.size || format!("{:x}", hash.finalize()) != tool.sha256 {
        return Err(
            "L’empreinte d’un outil musical téléchargé est incorrecte. Réessayez plus tard.".into(),
        );
    }
    target.sync_all().map_err(|e| e.to_string())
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
    let root = model::data_dir().join("music-tools").join(TOOLS_VERSION);
    fs::create_dir_all(&root).map_err(|e| format!("Préparation du Jukebox : {e}"))?;
    let needed: Vec<&'static Tool> = TOOLS
        .iter()
        .take(if playback { 3 } else { 2 })
        .filter(|tool| !valid_file(&root.join(tool.name), tool, stop))
        .collect();
    if stopped(stop) {
        return Err("Préparation arrêtée.".into());
    }
    if !needed.is_empty() {
        struct Clear;
        impl Drop for Clear {
            fn drop(&mut self) {
                set_progress(None);
            }
        }
        let _clear = Clear;
        let base = tools_url()?;
        let http = reqwest::blocking::Client::builder()
            .user_agent(concat!("la-taverne-native/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(1800))
            .build()
            .map_err(|e| e.to_string())?;
        let total: u64 = needed.iter().map(|t| t.size).sum();
        let mut done = 0u64;
        for tool in needed {
            set_progress(Some((tool.name, done, total)));
            let destination = root.join(tool.name);
            let temporary = root.join(format!("{}.{}.tmp", tool.name, uuid::Uuid::new_v4()));
            struct Cleanup(PathBuf);
            impl Drop for Cleanup {
                fn drop(&mut self) {
                    let _ = fs::remove_file(&self.0);
                }
            }
            let _cleanup = Cleanup(temporary.clone());
            let url = base
                .join(&format!("{}.gz", tool.name))
                .map_err(|e| e.to_string())?;
            let response = http
                .get(url)
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|_| {
                    "Téléchargement des outils du Jukebox impossible. Vérifiez la connexion et réessayez."
                })?;
            unpack(response, tool, &temporary, stop, done, total)?;
            forget(&destination);
            if destination.exists() {
                fs::remove_file(&destination).map_err(|e| e.to_string())?;
            }
            fs::rename(&temporary, &destination).map_err(|e| e.to_string())?;
            if let Ok(mut verified) = VERIFIED.lock() {
                verified.push(destination);
            }
            done += tool.size;
        }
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

    /// Real download of the three tools into an empty data folder:
    /// `TAVERNE_NATIVE_DATA=<dossier vide> [TAVERNE_MUSIC_TOOLS_URL=<…>] cargo test --bin la-taverne-native -- --ignored real_tools_download --nocapture`
    #[test]
    #[ignore]
    fn real_tools_download() {
        assert!(std::env::var("TAVERNE_NATIVE_DATA").is_ok(), "TAVERNE_NATIVE_DATA : un dossier vide");
        let started = Instant::now();
        let watch = std::thread::spawn(move || {
            let mut last = String::new();
            while started.elapsed() < Duration::from_secs(1800) {
                if let Some(p) = preparation() {
                    if p != last && p.ends_with("0 %") {
                        println!("{p}");
                        last = p;
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let stop = AtomicBool::new(false);
        let root = tools(&stop, true).unwrap();
        println!("Téléchargés et vérifiés en {:.1} s dans {}", started.elapsed().as_secs_f32(), root.display());
        let again = Instant::now();
        tools(&stop, true).unwrap();
        println!("Second appel (rien à télécharger) : {:.3} s", again.elapsed().as_secs_f32());
        assert!(again.elapsed() < Duration::from_secs(1));
        drop(watch);
    }

    #[test]
    fn jukebox_tools_come_from_the_update_folder_and_are_checked() {
        // Default address: next to the update manifest, in the tools' own versioned folder.
        if std::env::var("TAVERNE_MUSIC_TOOLS_URL").is_err() && option_env!("TAVERNE_NATIVE_UPDATE_URL").is_none() {
            assert_eq!(
                tools_url().unwrap().as_str(),
                "https://taverne-native.esportdessacres.fr/updates/music-tools/2026.10.26-v1/"
            );
        }
        // A downloaded tool is written only if its size and SHA-256 match the executable's.
        use flate2::{write::GzEncoder, Compression};
        static TOOL: Tool = Tool {
            name: "essai.exe",
            size: 5,
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
        };
        let gz = |bytes: &[u8]| {
            let mut e = GzEncoder::new(Vec::new(), Compression::fast());
            e.write_all(bytes).unwrap();
            e.finish().unwrap()
        };
        let dir = std::env::temp_dir().join(format!("taverne-outils-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let stop = AtomicBool::new(false);
        let good = dir.join("good.tmp");
        unpack(&gz(b"hello")[..], &TOOL, &good, &stop, 0, 5).unwrap();
        assert_eq!(fs::read(&good).unwrap(), b"hello");
        assert!(valid_file(&good, &TOOL, &stop));
        assert!(unpack(&gz(b"hellO")[..], &TOOL, &dir.join("bad.tmp"), &stop, 0, 5).is_err(), "wrong hash");
        assert!(unpack(&gz(b"hello!")[..], &TOOL, &dir.join("long.tmp"), &stop, 0, 5).is_err(), "too long");
        assert!(unpack(&b"pas du gzip"[..], &TOOL, &dir.join("junk.tmp"), &stop, 0, 5).is_err());
        // Once checked in this session, a file of the right size is trusted without rehashing.
        fs::write(&good, b"HELLO").unwrap();
        assert!(valid_file(&good, &TOOL, &stop));
        forget(&good);
        assert!(!valid_file(&good, &TOOL, &stop), "forgotten: hashed again");
        assert!(preparation().is_some_and(|p| p.contains("essai.exe")), "progress shown while unpacking");
        set_progress(None);
        assert_eq!(preparation(), None);
        let _ = fs::remove_dir_all(&dir);
    }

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
