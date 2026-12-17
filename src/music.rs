//! Bounded native stereo distribution; YouTube uses the bundled local resolver and decoder.
use crate::protocol::Song;
use rodio::Source;
use std::{
    io::{BufReader, Cursor, Read, Seek},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
const MAX_MEDIA: u64 = 128 * 1024 * 1024;
const MAX_LOOP_MEDIA: usize = 8 * 1024 * 1024;
pub fn service_error(status: u16) -> String {
    match status {
        401 | 403 => "Le serveur refuse l’accès musical. Vérifiez le code du salon dans Réglages.",
        429 => "Le serveur musical est occupé. Patientez quelques secondes puis réessayez.",
        502 => "Le fournisseur musical n’a pas pu préparer ce morceau. Réessayez ou choisissez un autre titre.",
        503 => "Le service musical est indisponible sur le serveur. Les fichiers de votre ordinateur restent utilisables.",
        504 => "La préparation du morceau a pris trop de temps. Réessayez.",
        _ => return format!("La demande musicale a échoué (code {status})."),
    }.into()
}
#[derive(Debug)]
pub enum MusicEvent {
    Frame(Vec<i16>),
    Ended,
    Error(String),
}
enum MediaSource {
    File(String),
    YouTube(String),
    Remote {
        api: String,
        code: String,
        id: String,
    },
}
pub struct Metadata {
    pub title: String,
    pub duration: u64,
}
pub struct MusicPlayer {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    pub events: Receiver<MusicEvent>,
    worker: Option<thread::JoinHandle<()>>,
    metadata: Arc<Mutex<Option<Metadata>>>,
}
impl MusicPlayer {
    pub fn start(source: String, position_ms: u64) -> Self {
        Self::create(MediaSource::File(source), position_ms, false)
    }
    pub fn start_looped(source: String) -> Self {
        Self::create(MediaSource::File(source), 0, true)
    }
    pub fn start_remote(api: String, code: String, id: String, position_ms: u64) -> Self {
        Self::create(MediaSource::Remote { api, code, id }, position_ms, false)
    }
    pub fn start_youtube(id: String, position_ms: u64) -> Self {
        Self::create(MediaSource::YouTube(id), position_ms, false)
    }
    pub fn take_metadata(&self) -> Option<Metadata> {
        self.metadata.lock().ok()?.take()
    }
    fn create(source: MediaSource, position_ms: u64, looped: bool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let (tx, events) = mpsc::sync_channel(8);
        let cancel = stop.clone();
        let pause = paused.clone();
        let metadata = Arc::new(Mutex::new(None));
        let ready = metadata.clone();
        let worker = thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let MediaSource::YouTube(id) = &source {
                    crate::local_youtube::play(id, position_ms, &cancel, &pause, &tx, &ready)
                } else {
                    decode(&source, position_ms, looped, &cancel, &pause, &tx)
                }
            }));
            match result {
                Ok(Ok(true)) => {
                    send(&tx, MusicEvent::Ended, &cancel);
                }
                Ok(Ok(false)) => {}
                Ok(Err(e)) => {
                    send(&tx, MusicEvent::Error(e), &cancel);
                }
                Err(_) => {
                    send(
                        &tx,
                        MusicEvent::Error(
                            "Le décodeur audio a rencontré un fichier invalide.".into(),
                        ),
                        &cancel,
                    );
                }
            }
        });
        Self {
            stop,
            paused,
            events,
            worker: Some(worker),
            metadata,
        }
    }
    pub fn pause(&self, value: bool) {
        self.paused.store(value, Ordering::Release);
        if let Some(w) = &self.worker {
            w.thread().unpark();
        }
    }
    /// Signal cancellation, wake clock/backpressure waits, and join the owning worker.
    /// HTTPS futures also observe cancellation every 10ms and are dropped on cancellation.
    pub fn close(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(w) = self.worker.take() {
            w.thread().unpark();
            while self.events.try_recv().is_ok() {}
            let _ = w.join();
        }
        while self.events.try_recv().is_ok() {}
    }
}
impl Drop for MusicPlayer {
    fn drop(&mut self) {
        self.close();
    }
}
fn cancelled(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Acquire)
}
fn send(tx: &SyncSender<MusicEvent>, mut event: MusicEvent, stop: &AtomicBool) -> bool {
    loop {
        if cancelled(stop) {
            return false;
        }
        match tx.try_send(event) {
            Ok(()) => return true,
            Err(mpsc::TrySendError::Full(v)) => {
                event = v;
                thread::park_timeout(Duration::from_millis(2));
            }
            Err(_) => return false,
        }
    }
}
async fn wait_cancel(stop: &AtomicBool) {
    loop {
        if cancelled(stop) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
fn validate_remote(api: &str, code: &str, id: &str) -> Result<(), String> {
    let url = reqwest::Url::parse(api).map_err(|_| "Adresse du jukebox invalide")?;
    let local = matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "::1" | "[::1]")
    );
    if !(url.scheme() == "https" || local && url.scheme() == "http")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Le jukebox exige HTTPS hors de ce PC.".into());
    }
    if code.trim().is_empty()
        || code.len() > 256
        || id.len() != 11
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return Err("Demande musicale invalide".into());
    }
    Ok(())
}
fn load_small_source(source: &str, stop: &AtomicBool) -> Result<Option<Vec<u8>>, String> {
    if let Some(name) = source.strip_prefix("builtin:") {
        let bytes: &[u8] = match name {
            "ambience-tavern-fire.wav" => {
                include_bytes!("../assets/audio/ambience-tavern-fire.wav")
            }
            "arrival-tavern.wav" => include_bytes!("../assets/audio/arrival-tavern.wav"),
            "arrival-noel.wav" => include_bytes!("../assets/audio/arrival-noel.wav"),
            "departure-noel.wav" => include_bytes!("../assets/audio/departure-noel.wav"),
            "departure-tavern.wav" => include_bytes!("../assets/audio/departure-tavern.wav"),
            "reaction-cheers.wav" => include_bytes!("../assets/audio/reaction-cheers.wav"),
            "gesture-bell.wav" => include_bytes!("../assets/audio/gesture-bell.wav"),
            "gesture-clap.wav" => include_bytes!("../assets/audio/gesture-clap.wav"),
            "gesture-coin.wav" => include_bytes!("../assets/audio/gesture-coin.wav"),
            "gesture-dice.wav" => include_bytes!("../assets/audio/gesture-dice.wav"),
            "gesture-fist.wav" => include_bytes!("../assets/audio/gesture-fist.wav"),
            "gesture-horn.wav" => include_bytes!("../assets/audio/gesture-horn.wav"),
            "gesture-log.wav" => include_bytes!("../assets/audio/gesture-log.wav"),
            "gesture-lute.wav" => include_bytes!("../assets/audio/gesture-lute.wav"),
            "gesture-mug.wav" => include_bytes!("../assets/audio/gesture-mug.wav"),
            "gesture-sleep.wav" => include_bytes!("../assets/audio/gesture-sleep.wav"),
            "gesture-toast.wav" => include_bytes!("../assets/audio/gesture-toast.wav"),
            "gesture-tomato.wav" => include_bytes!("../assets/audio/gesture-tomato.wav"),
            "dungeon.wav" => return Ok(Some(dungeon_wav())),
            _ => return Err("Son intégré inconnu".into()),
        };
        return Ok(Some(bytes.to_vec()));
    }
    // Direct HTTPS files are an optional bounded download. YouTube uses the
    // incremental PCM endpoint below; ordinary local files are decoded from File.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async{tokio::select!{biased;
  _=wait_cancel(stop)=>Ok(None),
  result=async{
   let client=reqwest::Client::builder().redirect(reqwest::redirect::Policy::limited(5)).connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(30)).build().map_err(|e|e.to_string())?;
   let mut response=client.get(source).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
   if response.content_length().is_some_and(|n|n>MAX_MEDIA){return Err("Fichier HTTPS trop grand (128 Mio maximum).".into());}
   let mut bytes=Vec::new();while let Some(chunk)=response.chunk().await.map_err(|e|e.to_string())?{if bytes.len()+chunk.len()>MAX_MEDIA as usize{return Err("Fichier HTTPS trop grand (128 Mio maximum).".into());}bytes.extend_from_slice(&chunk);}Ok(Some(bytes))
  }=>result
 }})
}
#[derive(Clone, Copy)]
struct StreamTimeouts {
    headers: Duration,
    stall: Duration,
}
impl Default for StreamTimeouts {
    fn default() -> Self {
        Self {
            headers: Duration::from_secs(45),
            stall: Duration::from_secs(20),
        }
    }
}
async fn wait_pause(paused: &AtomicBool) {
    while !paused.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
async fn resume(stop: &AtomicBool, paused: &AtomicBool) -> bool {
    while paused.load(Ordering::Acquire) {
        if cancelled(stop) {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    !cancelled(stop)
}
pub(crate) fn send_frame(
    tx: &SyncSender<MusicEvent>,
    samples: Vec<i16>,
    stop: &AtomicBool,
    paused: &AtomicBool,
) -> bool {
    let mut event = MusicEvent::Frame(samples);
    loop {
        if cancelled(stop) {
            return false;
        }
        if paused.load(Ordering::Acquire) {
            thread::park_timeout(Duration::from_millis(10));
            continue;
        }
        match tx.try_send(event) {
            Ok(()) => return true,
            Err(mpsc::TrySendError::Full(v)) => {
                event = v;
                thread::park_timeout(Duration::from_millis(2));
            }
            Err(_) => return false,
        }
    }
}
async fn stream_remote(
    api: &str,
    code: &str,
    id: &str,
    position_ms: u64,
    stop: &AtomicBool,
    paused: &AtomicBool,
    tx: &SyncSender<MusicEvent>,
    timeouts: StreamTimeouts,
) -> Result<bool, String> {
    validate_remote(api, code, id)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;
    let request = client
        .post(format!("{}/v1/music/stream", api.trim_end_matches('/')))
        .json(&serde_json::json!({"code":code,"id":id,"positionMs":position_ms}));
    let mut response = tokio::select! {biased;
     _=wait_cancel(stop)=>return Ok(false),
     result=tokio::time::timeout(timeouts.headers,request.send())=>result.map_err(|_|"Préparation musicale trop longue".to_string())?.map_err(|e|e.to_string())?
    };
    if !response.status().is_success() {
        return Err(service_error(response.status().as_u16()));
    }
    if response
        .headers()
        .get("X-Taverne-Audio-Format")
        .and_then(|v| v.to_str().ok())
        != Some("pcm_s16le_48000_2")
    {
        return Err("Format du flux musical incompatible".into());
    }
    // Infer the transport's Bytes type directly so no new direct dependency is
    // necessary. A chunk is retained until consumed, never a complete track.
    let mut chunk = loop {
        if !resume(stop, paused).await {
            return Ok(false);
        }
        let result = tokio::select! {biased;
            _=wait_cancel(stop)=>return Ok(false),
            _=wait_pause(paused)=>continue,
            result=tokio::time::timeout(timeouts.stall,response.chunk())=>result.map_err(|_|"Le flux musical ne répond plus".to_string())?.map_err(|e|e.to_string())?
        };
        break result;
    };
    let mut offset = 0usize;
    let mut frame = [0u8; 3840];
    let mut fill = 0usize;
    let mut delivered = false;
    let mut due = Instant::now();
    loop {
        if cancelled(stop) {
            return Ok(false);
        }
        if paused.load(Ordering::Acquire) {
            if !resume(stop, paused).await {
                return Ok(false);
            }
            due = Instant::now();
        }
        if chunk.as_ref().is_none_or(|bytes| offset == bytes.len()) {
            chunk = loop {
                if !resume(stop, paused).await {
                    return Ok(false);
                }
                let result = tokio::select! {biased;
                 _=wait_cancel(stop)=>return Ok(false),
                 _=wait_pause(paused)=>{due=Instant::now();continue;},
                 result=tokio::time::timeout(timeouts.stall,response.chunk())=>result.map_err(|_|"Le flux musical ne répond plus".to_string())?.map_err(|e|e.to_string())?
                };
                break result;
            };
            offset = 0;
            if chunk.is_none() {
                if fill % 4 != 0 {
                    return Err("Fin de flux musical tronquée".into());
                }
                if fill > 0 {
                    if !delivered {
                        return Err(
                            "Le flux musical a été interrompu avant sa première trame.".into()
                        );
                    }
                    let samples = frame[..fill]
                        .chunks_exact(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]]))
                        .collect();
                    if !send_frame(tx, samples, stop, paused) {
                        return Ok(false);
                    }
                } else if !delivered {
                    return Err("Le serveur musical a terminé sans fournir de son.".into());
                }
                return Ok(true);
            }
        }
        let bytes = chunk.as_ref().unwrap();
        let n = (3840 - fill).min(bytes.len() - offset);
        frame[fill..fill + n].copy_from_slice(&bytes[offset..offset + n]);
        fill += n;
        offset += n;
        if fill == 3840 {
            let samples = frame
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect();
            if !send_frame(tx, samples, stop, paused) {
                return Ok(false);
            }
            delivered = true;
            fill = 0;
            due += Duration::from_millis(20);
            while Instant::now() < due {
                if cancelled(stop) {
                    return Ok(false);
                }
                if paused.load(Ordering::Acquire) {
                    if !resume(stop, paused).await {
                        return Ok(false);
                    }
                    due = Instant::now();
                    break;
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
}
trait SeekRead: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> SeekRead for T {}
struct CancelReader {
    inner: Box<dyn SeekRead>,
    stop: Arc<AtomicBool>,
}
impl Read for CancelReader {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        if cancelled(&self.stop) {
            return Err(std::io::Error::other("Lecture arrêtée"));
        }
        self.inner.read(bytes)
    }
}
impl Seek for CancelReader {
    fn seek(&mut self, position: std::io::SeekFrom) -> std::io::Result<u64> {
        if cancelled(&self.stop) {
            return Err(std::io::Error::other("Lecture arrêtée"));
        }
        self.inner.seek(position)
    }
}
fn dungeon_wav() -> Vec<u8> {
    let rate = 32000u32;
    let length = rate as usize * 24;
    let fade = (rate as f32 * 0.4) as usize;
    let mut seed = 9127u32;
    let mut low = 0f32;
    let mut raw = Vec::with_capacity(length + fade);
    for i in 0..length + fade {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = seed as f32 / u32::MAX as f32 * 2. - 1.;
        low += 0.015 * (noise - low);
        let t = i as f32 / rate as f32;
        raw.push(
            low * (1.4 + 0.4 * (t * 0.37).sin())
                + 0.018 * (t * 2. * std::f32::consts::PI * 73.).sin(),
        );
    }
    for i in 0..fade {
        let w = i as f32 / fade as f32;
        raw[i] = raw[length + i] * (1. - w) + raw[i] * w;
    }
    let data_bytes = (length * 2) as u32;
    let mut wav = Vec::with_capacity(length * 2 + 44);
    wav.extend(b"RIFF");
    wav.extend((data_bytes + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * 2).to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(data_bytes.to_le_bytes());
    for v in raw.iter().take(length) {
        wav.extend(((v.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
    }
    wav
}
/// true = naturally ended; false = cancelled/disconnected.
fn decode(
    source: &MediaSource,
    position_ms: u64,
    looped: bool,
    stop: &Arc<AtomicBool>,
    paused: &AtomicBool,
    tx: &SyncSender<MusicEvent>,
) -> Result<bool, String> {
    if let MediaSource::Remote { api, code, id } = source {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        return rt.block_on(stream_remote(
            api,
            code,
            id,
            position_ms,
            stop,
            paused,
            tx,
            StreamTimeouts::default(),
        ));
    }
    if cancelled(stop) {
        return Ok(false);
    }
    let MediaSource::File(source) = source else {
        unreachable!()
    };
    let reader: Box<dyn SeekRead> =
        if source.starts_with("builtin:") || source.starts_with("https://") {
            let Some(bytes) = load_small_source(source, stop)? else {
                return Ok(false);
            };
            if looped && bytes.len() > MAX_LOOP_MEDIA {
                return Err("Ambiance trop grande (8 Mio maximum).".into());
            }
            Box::new(Cursor::new(bytes))
        } else {
            let file = std::fs::File::open(source).map_err(|e| format!("Fichier musical : {e}"))?;
            if looped && file.metadata().map_err(|e| e.to_string())?.len() > MAX_LOOP_MEDIA as u64 {
                return Err("Ambiance trop grande (8 Mio maximum).".into());
            }
            Box::new(file)
        };
    if cancelled(stop) {
        return Ok(false);
    }
    let mut decoder = rodio::Decoder::new(BufReader::with_capacity(
        65536,
        CancelReader {
            inner: reader,
            stop: stop.clone(),
        },
    ))
    .map_err(|e| e.to_string())?;
    if looped
        && decoder
            .total_duration()
            .is_some_and(|d| d > Duration::from_secs(600))
    {
        return Err("Ambiance trop longue (10 minutes maximum).".into());
    }
    let seeked = position_ms == 0 || decoder.try_seek(Duration::from_millis(position_ms)).is_ok();
    let uniform =
        rodio::source::UniformSourceIterator::new(decoder.convert_samples::<i16>(), 2, 48_000);
    let mut pcm: Box<dyn Source<Item = i16> + Send> = if looped {
        Box::new(uniform.repeat_infinite())
    } else {
        Box::new(uniform)
    };
    let mut skip = if seeked {
        0
    } else {
        position_ms.saturating_mul(96)
    };
    while skip > 0 {
        if cancelled(stop) {
            return Ok(false);
        }
        let n = skip.min(4096);
        for _ in 0..n {
            if pcm.next().is_none() {
                return Ok(true);
            }
        }
        skip -= n;
    }
    let mut due = Instant::now();
    loop {
        if cancelled(stop) {
            return Ok(false);
        }
        if paused.load(Ordering::Acquire) {
            thread::park_timeout(Duration::from_millis(10));
            due = Instant::now();
            continue;
        }
        let samples: Vec<i16> = pcm.by_ref().take(1920).collect();
        if samples.is_empty() {
            return Ok(true);
        }
        let duration = Duration::from_secs_f64(samples.len() as f64 / 96000.);
        if !send_frame(tx, samples, stop, paused) {
            return Ok(false);
        }
        due += duration;
        loop {
            let now = Instant::now();
            if now >= due {
                if now.duration_since(due) > Duration::from_millis(200) {
                    due = now;
                }
                break;
            }
            if cancelled(stop) {
                return Ok(false);
            }
            if paused.load(Ordering::Acquire) {
                break;
            }
            thread::park_timeout(due - now);
        }
    }
}
pub fn local_search(folder: &str, query: &str) -> Result<Vec<Song>, String> {
    let query = query.to_lowercase();
    let mut songs = Vec::new();
    for entry in std::fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .take(10_000)
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        if !p.is_file()
            || !p.extension().is_some_and(|e| {
                ["wav", "mp3", "ogg", "flac"].contains(&e.to_string_lossy().to_lowercase().as_str())
            })
        {
            continue;
        }
        let title = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if !title.to_lowercase().contains(&query) {
            continue;
        }
        let source = p.to_string_lossy().to_string();
        songs.push(Song {
            duration: 0,
            id: source.clone(),
            title,
            source,
            by: String::new(),
        });
        if songs.len() == 50 {
            break;
        }
    }
    Ok(songs)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn response_server(
        status: u16,
        format: Option<&'static str>,
        body: Vec<u8>,
        declared: Option<usize>,
    ) -> (String, thread::JoinHandle<()>) {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = socket.read(&mut buf).unwrap();
                if n == 0 {
                    return;
                }
                request.extend_from_slice(&buf[..n]);
                if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let text = String::from_utf8_lossy(&request[..end]);
                    let len = text
                        .lines()
                        .find_map(|l| {
                            l.split_once(':')
                                .filter(|(k, _)| k.eq_ignore_ascii_case("Content-Length"))
                                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + len {
                        break;
                    }
                }
                assert!(request.len() < 8192);
            }
            let format = format
                .map(|f| format!("X-Taverne-Audio-Format: {f}\r\n"))
                .unwrap_or_default();
            let headers = format!(
                "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\n{format}Connection: close\r\n\r\n",
                declared.unwrap_or(body.len())
            );
            let _ = socket.write_all(headers.as_bytes());
            let _ = socket.write_all(&body);
        });
        (format!("http://{addr}"), worker)
    }
    fn expect_stream_error(api: String, expected_frames: usize, contains: &str) {
        let mut p = MusicPlayer::start_remote(api, "test-code".into(), "abcdefghijk".into(), 0);
        let mut frames = 0;
        loop {
            match p.events.recv_timeout(Duration::from_secs(3)).unwrap() {
                MusicEvent::Frame(_) => frames += 1,
                MusicEvent::Ended => panic!("Failure must not silently advance the queue"),
                MusicEvent::Error(e) => {
                    assert!(e.contains(contains), "{e}");
                    break;
                }
            }
        }
        assert_eq!(frames, expected_frames);
        p.close();
        assert!(p.worker.is_none());
    }
    #[test]
    fn successful_http_without_pcm_is_an_error_not_end_of_track() {
        let (api, server) = response_server(200, Some("pcm_s16le_48000_2"), vec![], None);
        expect_stream_error(api, 0, "sans fournir de son");
        server.join().unwrap();
    }
    #[test]
    fn refused_code_and_wrong_or_missing_format_never_play() {
        let (api, server) = response_server(401, Some("pcm_s16le_48000_2"), vec![], None);
        expect_stream_error(api, 0, "code du salon");
        server.join().unwrap();
        for format in [None, Some("pcm_s16le_48000_1")] {
            let (api, server) = response_server(200, format, vec![0; 4], None);
            expect_stream_error(api, 0, "incompatible");
            server.join().unwrap();
        }
    }
    #[test]
    fn incomplete_stereo_frame_is_an_error_even_after_valid_audio() {
        for bytes in [2, 3, 3842] {
            let (api, server) =
                response_server(200, Some("pcm_s16le_48000_2"), vec![0; bytes], None);
            expect_stream_error(api, usize::from(bytes > 3840), "tronquée");
            server.join().unwrap();
        }
    }
    #[test]
    fn incomplete_http_body_is_an_error() {
        let (api, server) = response_server(200, Some("pcm_s16le_48000_2"), vec![0; 3], Some(3840));
        expect_stream_error(api, 0, "");
        server.join().unwrap();
    }
    #[test]
    fn tiny_stereo_body_cannot_silently_advance_the_playlist() {
        for bytes in [4, 1920, 3836] {
            let (api, server) =
                response_server(200, Some("pcm_s16le_48000_2"), vec![0; bytes], None);
            expect_stream_error(api, 0, "première trame");
            server.join().unwrap();
        }
    }
    #[test]
    fn valid_stereo_tail_after_complete_frame_is_preserved() {
        let (api, server) = response_server(200, Some("pcm_s16le_48000_2"), vec![0; 3844], None);
        let mut p = MusicPlayer::start_remote(api, "test-code".into(), "abcdefghijk".into(), 0);
        match p.events.recv_timeout(Duration::from_secs(2)).unwrap() {
            MusicEvent::Frame(v) => assert_eq!(v.len(), 1920),
            v => panic!("{v:?}"),
        }
        match p.events.recv_timeout(Duration::from_secs(2)).unwrap() {
            MusicEvent::Frame(v) => assert_eq!(v.len(), 2),
            v => panic!("{v:?}"),
        }
        assert!(matches!(
            p.events.recv_timeout(Duration::from_secs(2)),
            Ok(MusicEvent::Ended)
        ));
        p.close();
        server.join().unwrap();
    }
    fn stream_server(
        frames: usize,
        declared: Option<u64>,
        split: usize,
        hold: bool,
    ) -> (
        String,
        thread::JoinHandle<()>,
        mpsc::Sender<()>,
        Receiver<String>,
    ) {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (done, finish) = mpsc::channel();
        let (request_tx, request_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = socket.read(&mut buf).unwrap();
                if n == 0 {
                    return;
                }
                request.extend_from_slice(&buf[..n]);
                if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..end]);
                    let len = headers
                        .lines()
                        .find_map(|l| {
                            l.split_once(':')
                                .filter(|(k, _)| k.eq_ignore_ascii_case("Content-Length"))
                                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + len {
                        break;
                    }
                }
                assert!(request.len() < 8192);
            }
            let _ = request_tx.send(String::from_utf8_lossy(&request).into_owned());
            let length = declared.unwrap_or(frames as u64 * 3840);
            let header=format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nX-Taverne-Audio-Format: pcm_s16le_48000_2\r\nX-Taverne-Duration-Seconds: 43200\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
            if socket.write_all(header.as_bytes()).is_err() {
                return;
            }
            let frame = (0..960)
                .flat_map(|_| [1234i16.to_le_bytes(), (-2345i16).to_le_bytes()].concat())
                .collect::<Vec<_>>();
            for _ in 0..frames {
                for bytes in frame.chunks(split.max(1)) {
                    if socket.write_all(bytes).is_err() {
                        return;
                    }
                }
            }
            if hold {
                let _ = finish.recv_timeout(Duration::from_secs(3));
            }
        });
        (format!("http://{addr}"), worker, done, request_rx)
    }
    #[test]
    fn remote_pcm_stream_plays_progressively_with_long_content_length() {
        let (api, server, release, request) = stream_server(3, Some(43200 * 192000), 37, true);
        let mut p =
            MusicPlayer::start_remote(api, "secret-code".into(), "abcdefghijk".into(), 7200000);
        let wire = request.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(wire.starts_with("POST /v1/music/stream "));
        assert!(wire.contains("\"positionMs\":7200000"));
        // A frame arrives while an advertised 12-hour body is still open; no download-all.
        for _ in 0..2 {
            match p.events.recv_timeout(Duration::from_secs(2)).unwrap() {
                MusicEvent::Frame(v) => {
                    assert_eq!(v.len(), 1920);
                    assert!(v.chunks_exact(2).all(|s| s == [1234, -2345]));
                }
                v => panic!("{v:?}"),
            }
        }
        p.close();
        assert!(p.worker.is_none());
        let _ = release.send(());
        server.join().unwrap();
    }
    #[test]
    fn streaming_pause_is_bounded_and_cancel_joins_under_backpressure() {
        let (api, server, release, _) = stream_server(10000, Some(43200 * 192000), 3840, true);
        let mut p = MusicPlayer::start_remote(api, "secret-code".into(), "abcdefghijk".into(), 0);
        assert!(matches!(
            p.events.recv_timeout(Duration::from_secs(2)),
            Ok(MusicEvent::Frame(_))
        ));
        p.pause(true);
        thread::sleep(Duration::from_millis(60));
        let queued = p.events.try_iter().collect::<Vec<_>>();
        assert!(queued.len() <= 8);
        thread::sleep(Duration::from_millis(100));
        assert!(p.events.try_recv().is_err());
        let now = Instant::now();
        p.close();
        assert!(now.elapsed() < Duration::from_secs(1));
        assert!(p.worker.is_none());
        let _ = release.send(());
        server.join().unwrap();
    }
    #[test]
    fn streamed_terminal_event_is_delivered_after_frames() {
        let (api, server, _, _) = stream_server(3, None, 13, false);
        let mut p = MusicPlayer::start_remote(api, "secret-code".into(), "abcdefghijk".into(), 0);
        let mut frames = 0;
        loop {
            match p.events.recv_timeout(Duration::from_secs(2)).unwrap() {
                MusicEvent::Frame(v) => {
                    assert_eq!(v.len(), 1920);
                    frames += 1;
                }
                MusicEvent::Ended => break,
                MusicEvent::Error(e) => panic!("{e}"),
            }
        }
        assert_eq!(frames, 3);
        p.close();
        server.join().unwrap();
    }
    #[test]
    fn paused_stream_does_not_spend_its_read_stall_budget() {
        let (api, server, release, _) = stream_server(1, Some(7680), 3840, true);
        let stop = Arc::new(AtomicBool::new(false));
        let pause = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::sync_channel(8);
        let cancel = stop.clone();
        let paused = pause.clone();
        let worker = thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(stream_remote(
                &api,
                "secret-code",
                "abcdefghijk",
                0,
                &cancel,
                &paused,
                &tx,
                StreamTimeouts {
                    headers: Duration::from_secs(1),
                    stall: Duration::from_millis(60),
                },
            ))
        });
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(MusicEvent::Frame(_))
        ));
        pause.store(true, Ordering::Release);
        thread::sleep(Duration::from_millis(200));
        assert!(!worker.is_finished());
        stop.store(true, Ordering::Release);
        assert!(!worker.join().unwrap().unwrap());
        let _ = release.send(());
        server.join().unwrap();
    }
    #[test]
    fn active_stream_detects_read_stall() {
        let (api, server, release, _) = stream_server(1, Some(7680), 3840, true);
        let (tx, _rx) = mpsc::sync_channel(8);
        let stop = AtomicBool::new(false);
        let paused = AtomicBool::new(false);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = rt.block_on(stream_remote(
            &api,
            "secret-code",
            "abcdefghijk",
            0,
            &stop,
            &paused,
            &tx,
            StreamTimeouts {
                headers: Duration::from_secs(1),
                stall: Duration::from_millis(60),
            },
        ));
        assert!(result.unwrap_err().contains("ne répond plus"));
        let _ = release.send(());
        server.join().unwrap();
    }
    #[test]
    fn local_file_larger_than_old_limit_decodes_without_loading_all() {
        use std::io::{Seek, Write};
        let file = wave(0);
        let bytes = 129u32 * 1024 * 1024;
        let mut f = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
        f.seek(std::io::SeekFrom::Start(4)).unwrap();
        f.write_all(&(bytes + 36).to_le_bytes()).unwrap();
        f.seek(std::io::SeekFrom::Start(40)).unwrap();
        f.write_all(&bytes.to_le_bytes()).unwrap();
        f.set_len(bytes as u64 + 44).unwrap();
        drop(f);
        let mut p = MusicPlayer::start(file.clone(), 0);
        assert!(matches!(
            p.events.recv_timeout(Duration::from_secs(2)),
            Ok(MusicEvent::Frame(_))
        ));
        p.close();
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn cancel_reader_interrupts_decoder_reads_and_seeks() {
        let stop = Arc::new(AtomicBool::new(false));
        let mut reader = CancelReader {
            inner: Box::new(Cursor::new(vec![1u8; 16])),
            stop: stop.clone(),
        };
        let mut sample = [0; 4];
        assert_eq!(reader.read(&mut sample).unwrap(), 4);
        stop.store(true, Ordering::Release);
        assert!(reader.read(&mut sample).is_err());
        assert!(reader.seek(std::io::SeekFrom::Start(0)).is_err());
    }
    fn wave(samples: usize) -> String {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!(
            "taverne-audio-{}-{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut f = std::fs::File::create(&path).unwrap();
        let len = (samples * 2) as u32;
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + len).to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&48000u32.to_le_bytes()).unwrap();
        f.write_all(&96000u32.to_le_bytes()).unwrap();
        f.write_all(&2u16.to_le_bytes()).unwrap();
        f.write_all(&16u16.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&len.to_le_bytes()).unwrap();
        for _ in 0..samples {
            f.write_all(&1234i16.to_le_bytes()).unwrap();
        }
        path.to_string_lossy().into_owned()
    }
    #[test]
    fn looping_is_continuous_and_stop_joins() {
        let file = wave(480);
        let mut p = MusicPlayer::start_looped(file.clone());
        for _ in 0..3 {
            match p.events.recv_timeout(Duration::from_secs(2)).unwrap() {
                MusicEvent::Frame(v) => {
                    assert_eq!(v.len(), 1920);
                    assert!(v.iter().all(|v| *v == 1234));
                }
                v => panic!("Unexpected {v:?}"),
            }
        }
        let before = Instant::now();
        p.close();
        assert!(before.elapsed() < Duration::from_secs(1));
        assert!(p.worker.is_none());
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn terminal_event_survives_full_frame_queue() {
        let file = wave(960 * 9);
        let mut p = MusicPlayer::start(file.clone(), 0);
        thread::sleep(Duration::from_millis(250));
        let mut frames = 0;
        loop {
            match p.events.recv_timeout(Duration::from_secs(2)).unwrap() {
                MusicEvent::Frame(_) => frames += 1,
                MusicEvent::Ended => break,
                MusicEvent::Error(e) => panic!("{e}"),
            }
        }
        assert_eq!(frames, 9);
        p.close();
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn stereo_decoder_preserves_separate_channels() {
        let file = wave(1920 * 3);
        let mut bytes = std::fs::read(&file).unwrap();
        bytes[22..24].copy_from_slice(&2u16.to_le_bytes());
        bytes[28..32].copy_from_slice(&192000u32.to_le_bytes());
        bytes[32..34].copy_from_slice(&4u16.to_le_bytes());
        for frame in bytes[44..].chunks_exact_mut(4) {
            frame[..2].copy_from_slice(&1000i16.to_le_bytes());
            frame[2..].copy_from_slice(&(-2000i16).to_le_bytes());
        }
        std::fs::write(&file, bytes).unwrap();
        let mut p = MusicPlayer::start(file.clone(), 0);
        let frame = p.events.recv_timeout(Duration::from_secs(2)).unwrap();
        match frame {
            MusicEvent::Frame(v) => {
                assert_eq!(v.len(), 1920);
                assert!(v.chunks_exact(2).all(|f| f == [1000, -2000]));
            }
            v => panic!("Unexpected {v:?}"),
        }
        p.close();
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn long_seek_can_be_cancelled() {
        let file = wave(48000);
        let mut p = MusicPlayer::start_looped(file.clone());
        p.close();
        assert!(p.worker.is_none());
        let mut p = MusicPlayer::start(file.clone(), 86400000);
        let before = Instant::now();
        p.close();
        assert!(before.elapsed() < Duration::from_secs(1));
        assert!(p.worker.is_none());
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn pending_remote_request_can_be_cancelled_and_joined() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (accepted, ready) = mpsc::channel();
        let (release, finished) = mpsc::channel();
        let server = thread::spawn(move || {
            let (_socket, _) = listener.accept().unwrap();
            accepted.send(()).unwrap();
            let _ = finished.recv_timeout(Duration::from_secs(3));
        });
        let mut p = MusicPlayer::start_remote(
            format!("http://{addr}"),
            "test-code".into(),
            "abcdefghijk".into(),
            0,
        );
        ready.recv_timeout(Duration::from_secs(2)).unwrap();
        let before = Instant::now();
        p.close();
        assert!(before.elapsed() < Duration::from_secs(1));
        assert!(p.worker.is_none());
        let _ = release.send(());
        server.join().unwrap();
    }
    #[test]
    fn invalid_source_reports_error() {
        let p = MusicPlayer::start("this-file-does-not-exist.wav".into(), 0);
        assert!(matches!(
            p.events.recv_timeout(Duration::from_secs(3)),
            Ok(MusicEvent::Error(_))
        ));
    }
    #[test]
    fn cancel_missing_source_is_safe() {
        let mut p = MusicPlayer::start("missing.wav".into(), 0);
        p.close();
    }
}
