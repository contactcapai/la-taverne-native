//! Bounded native networking. TCP is restricted to loopback for local validation;
//! remote sessions use the LiveKit native adapter.
use crate::protocol::*;
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
#[path = "../server/livekit_client.rs"]
mod livekit_client;

/// Longest wait for a clean goodbye when leaving; the window is blocked during it.
const LEAVE_GRACE: Duration = Duration::from_millis(800);
pub struct Network {
    tx: SyncSender<ClientMessage>,
    rx: Receiver<ServerMessage>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    limits: std::sync::Mutex<EventLimits>,
}
impl Network {
    pub fn connect(address: &str, code: &str, profile: Profile) -> Result<Self, String> {
        if !profile.validate() {
            return Err("Profil invalide".into());
        }
        if code.trim().is_empty() {
            return Err("Saisis le code du groupe".into());
        }
        if address.starts_with("https://") || address.starts_with("http://") {
            let (tx, commands) = mpsc::sync_channel(100);
            let (events, rx) = mpsc::sync_channel(250);
            let stop = Arc::new(AtomicBool::new(false));
            let stopping = stop.clone();
            let address = address.to_owned();
            let code = code.to_owned();
            let worker = thread::spawn(move || {
                let result = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .map_err(|e| e.to_string())
                    .and_then(|rt| {
                        let result=rt.block_on(async {
                            tokio::select! {
                                result=livekit_client::run(&address,&code,profile,commands,&events,&stopping)=>result,
                                _=async {while !stopping.load(Ordering::Relaxed){tokio::time::sleep(Duration::from_millis(25)).await;}
                                    // Once asked to stop, leave the session time to say goodbye to the
                                    // media server (`room.close()`); cutting it short can leave a ghost
                                    // participant in the room until the server times it out.
                                    tokio::time::sleep(LEAVE_GRACE).await;}=>Ok(()),
                            }
                        });
                        rt.shutdown_timeout(Duration::from_secs(2));
                        result
                    });
                let reason = result.err().unwrap_or_else(|| "Déconnexion".into());
                let _ = events.try_send(ServerMessage::Disconnected { reason });
            });
            return Ok(Self {
                tx,
                rx,
                stop,
                worker: Some(worker),
                limits: Default::default(),
            });
        }
        let address = address.strip_prefix("tcp://").unwrap_or(address);
        let addresses: Vec<_> = address
            .to_socket_addrs()
            .map_err(|e| e.to_string())?
            .collect();
        if addresses.is_empty() || addresses.iter().any(|a| !a.ip().is_loopback()) {
            return Err("TCP réservé aux essais locaux. Utilise une session LiveKit chiffrée pour un serveur distant.".into());
        }
        let mut stream = TcpStream::connect_timeout(&addresses[0], Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        stream.set_nodelay(true).map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        stream
            .write_all(&frame(&ClientMessage::Hello {
                version: 1,
                code: code.trim().into(),
                profile,
            })?)
            .map_err(|e| e.to_string())?;
        stream.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (tx, commands) = mpsc::sync_channel(100);
        let (events, rx) = mpsc::sync_channel(250);
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let worker = thread::spawn(move || {
            let reason = run_client(&mut stream, commands, &events, &stopping)
                .err()
                .unwrap_or_else(|| "Déconnexion".into());
            let _ = stream.shutdown(Shutdown::Both);
            let _ = events.try_send(ServerMessage::Disconnected { reason });
        });
        Ok(Self {
            tx,
            rx,
            stop,
            worker: Some(worker),
            limits: Default::default(),
        })
    }
    pub fn send(&self, message: ClientMessage) -> Result<(), String> {
        if matches!(
            &message,
            ClientMessage::Chat { .. }
                | ClientMessage::Image { .. }
                | ClientMessage::Cheers
                | ClientMessage::Gesture { .. }
        ) && !self
            .limits
            .lock()
            .map_err(|_| "Envoi indisponible")?
            .accept(&message, Instant::now(), true)
        {
            return Err(if matches!(&message, ClientMessage::Image { .. }) {
                "Patiente cinq secondes entre deux images."
            } else if matches!(&message, ClientMessage::Cheers) {
                "Patiente cinq secondes avant de trinquer à nouveau."
            } else if matches!(&message, ClientMessage::Gesture { .. }) {
                "Patiente trois secondes entre deux gestes."
            } else {
                "Patiente un instant avant le prochain message."
            }
            .into());
        }
        self.tx
            .try_send(message)
            .map_err(|_| "Connexion interrompue ou envoi saturé".into())
    }
    pub fn poll(&self) -> Vec<ServerMessage> {
        self.rx.try_iter().take(250).collect()
    }
    pub fn disconnect(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
impl Drop for Network {
    fn drop(&mut self) {
        self.disconnect();
    }
}
fn run_client(
    stream: &mut TcpStream,
    commands: Receiver<ClientMessage>,
    events: &SyncSender<ServerMessage>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut input = Vec::new();
    let mut output = Vec::new();
    let mut sent = 0;
    let mut ping = Instant::now();
    let mut seen = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if output.is_empty() {
            if let Ok(m) = commands.try_recv() {
                output = frame(&m)?;
                sent = 0;
            } else if ping.elapsed() > Duration::from_secs(5) {
                output = frame(&ClientMessage::Ping)?;
                sent = 0;
                ping = Instant::now();
            }
        }
        if sent < output.len() {
            match stream.write(&output[sent..]) {
                Ok(0) => return Err("Connexion fermée".into()),
                Ok(n) => {
                    sent += n;
                    if sent == output.len() {
                        output.clear();
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        let mut buf = [0u8; 16384];
        match stream.read(&mut buf) {
            Ok(0) => return Err("Le serveur a fermé la connexion".into()),
            Ok(n) => {
                input.extend_from_slice(&buf[..n]);
                seen = Instant::now()
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(e.to_string()),
        }
        while let Some(message) = extract::<ServerMessage>(&mut input)? {
            match events.try_send(message) {
                Ok(()) => {}
                Err(mpsc::TrySendError::Full(
                    ServerMessage::Audio { .. } | ServerMessage::MusicAudio { .. },
                )) => {}
                Err(_) => return Err("Réception saturée".into()),
            }
        }
        if seen.elapsed() > Duration::from_secs(20) {
            return Err("Le serveur ne répond plus".into());
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rate_rejection_happens_before_command_enqueue() {
        let (tx, commands) = mpsc::sync_channel(8);
        let (_events, rx) = mpsc::channel();
        let network = Network {
            tx,
            rx,
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
            limits: Default::default(),
        };
        network
            .send(ClientMessage::Chat {
                text: "first draft".into(),
                loot: None,
            })
            .unwrap();
        assert!(network
            .send(ClientMessage::Chat {
                text: "keep this draft".into(),
                loot: None
            })
            .is_err());
        assert!(
            matches!(commands.try_recv(),Ok(ClientMessage::Chat{text,..})if text=="first draft")
        );
        assert!(commands.try_recv().is_err());
        network.send(ClientMessage::Cheers).unwrap();
        assert!(network.send(ClientMessage::Cheers).is_err());
        assert!(matches!(commands.try_recv(), Ok(ClientMessage::Cheers)));
        assert!(commands.try_recv().is_err());
    }
    #[test]
    fn cancelling_stalled_admission_releases_worker() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (accepted, ready) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = accepted.send(());
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut b = [0; 4096];
            while let Ok(n) = stream.read(&mut b) {
                if n == 0 {
                    break;
                }
            }
        });
        let session = Network::connect(
            &format!("http://{address}"),
            "local-test-code",
            Profile::default(),
        )
        .unwrap();
        ready.recv_timeout(Duration::from_secs(3)).unwrap();
        thread::sleep(Duration::from_millis(100));
        let before = Instant::now();
        drop(session);
        assert!(
            before.elapsed() < Duration::from_secs(3),
            "Annulation trop lente"
        );
        server.join().unwrap();
    }
    fn wait(n: &Network, kind: &str) -> ServerMessage {
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until {
            for m in n.poll() {
                if matches!(
                    &m,
                    ServerMessage::Disconnected { .. } | ServerMessage::Error { .. }
                ) {
                    panic!("{m:?}")
                }
                if serde_json::to_value(&m).unwrap()["type"] == kind {
                    return m;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("Délai dépassé : {kind}")
    }
    /// Joins the group's real server with the code this PC already remembers, then leaves.
    /// Says whether the media connection itself works; the code is never printed.
    #[test]
    #[ignore = "joins the real group server with the code saved on this PC"]
    fn service_join_smoke() {
        let address = std::env::var("TAVERNE_SERVICE_API").expect("TAVERNE_SERVICE_API requis");
        assert!(address.starts_with("https://"));
        let code = crate::credentials::load()
            .expect("coffre Windows illisible")
            .expect("aucun code du groupe mémorisé sur ce PC");
        let started = Instant::now();
        let network = Network::connect(
            &address,
            &code,
            Profile {
                name: "Essai technique".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let until = Instant::now() + Duration::from_secs(25);
        let mut outcome = "aucune réponse en 25 s".to_string();
        'wait: while Instant::now() < until {
            for message in network.poll() {
                match message {
                    ServerMessage::Welcome { participants, .. } => {
                        outcome = format!("ENTRÉ, {} présent(s)", participants.len());
                        break 'wait;
                    }
                    ServerMessage::Disconnected { reason } => {
                        outcome = format!("ÉCHEC : {reason}");
                        break 'wait;
                    }
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
        println!("essai d’entrée : {outcome} ({:.1} s)", started.elapsed().as_secs_f32());
        drop(network);
        assert!(outcome.starts_with("ENTRÉ"), "{outcome}");
    }
    /// Real screen capture, real video track, real media server: a friend receives pictures.
    /// Both sessions live in this process and share one request, so each shares to the other.
    #[test]
    #[ignore = "requires isolated local LiveKit, Rust admission API and a desktop to capture"]
    fn livekit_loopback_screen_share() {
        use crate::screen;
        let address = std::env::var("TAVERNE_SMOKE_API").expect("TAVERNE_SMOKE_API requis");
        let code = std::env::var("TAVERNE_GROUP_CODE").expect("TAVERNE_GROUP_CODE requis");
        assert!(
            address.starts_with("http://127.0.0.1:"),
            "Test autorisé exclusivement en loopback"
        );
        let connect = |name: &str| {
            let network = Network::connect(
                &address,
                &code,
                Profile {
                    name: name.into(),
                    ..Default::default()
                },
            )
            .unwrap();
            let _ = wait(&network, "welcome");
            network
        };
        let a = connect("Écran A");
        let b = connect("Écran B");
        thread::sleep(Duration::from_secs(2));
        let targets = screen::targets();
        println!("cibles : {targets:?}");
        let target = targets
            .into_iter()
            .find(|t| t.kind == screen::Kind::Screen)
            .expect("au moins un écran à capturer");
        screen::watch(true, None);
        screen::start(target, screen::Quality::Smooth, true);
        // Another program plays a Windows sound: La Taverne's own sound is never captured.
        let mut player = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Start-Sleep 4; 1..3 | % { (New-Object Media.SoundPlayer 'C:/Windows/Media/Alarm01.wav').PlaySync() }",
            ])
            .spawn()
            .ok();
        let mut heard = 0usize;
        let mut loud = 0usize;
        let started = Instant::now();
        let mut pictures = 0;
        let mut size = (0, 0);
        while started.elapsed() < Duration::from_secs(25) && (pictures < 20 || loud < 4800) {
            let sound = screen::take_audio();
            heard += sound.len();
            loud += sound.iter().filter(|s| s.abs() > 0.01).count();
            let _ = a.poll();
            let _ = b.poll();
            let status = screen::status();
            assert!(status.error.is_empty(), "{}", status.error);
            if let Some(frame) = screen::take_frame() {
                assert_eq!(frame.rgba.len(), frame.width * frame.height * 4);
                // A real picture is not a uniform black rectangle.
                assert!(frame.rgba.chunks(4).any(|p| p[0] > 24 || p[1] > 24 || p[2] > 24));
                size = (frame.width, frame.height);
                pictures += 1;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let status = screen::status();
        println!(
            "partage d’écran : {pictures} image(s) reçue(s) en {:.1} s, {} × {}, {} partage(s) distant(s)",
            started.elapsed().as_secs_f32(),
            size.0,
            size.1,
            status.remotes.len()
        );
        assert!(status.sharing && !status.remotes.is_empty());
        assert!(pictures >= 20, "trop peu d’images reçues : {pictures}");
        assert!(size.0 <= 1280 && size.1 <= 720 && size.0 >= 320);
        println!(
            "son du partage : envoyé {}, {} annoncé(s), {heard} échantillons reçus dont {loud} audibles",
            status.sound,
            status.sounds.len()
        );
        if let Some(player) = &mut player {
            let _ = player.kill();
        }
        assert!(status.sound && !status.sounds.is_empty(), "le son n’est pas parti");
        assert!(loud >= 4800, "le son du PC n’est pas arrivé : {loud}");
        // Stopping withdraws the track for everyone.
        screen::stop();
        let stopped = Instant::now();
        while stopped.elapsed() < Duration::from_secs(10) && !screen::status().remotes.is_empty() {
            let _ = a.poll();
            let _ = b.poll();
            thread::sleep(Duration::from_millis(50));
        }
        assert!(screen::status().remotes.is_empty(), "le partage est resté affiché");
        drop(a);
        drop(b);
    }
    #[test]
    #[ignore = "requires isolated local LiveKit and Rust admission API"]
    fn livekit_loopback_chat_voice_and_jukebox() {
        let address = std::env::var("TAVERNE_SMOKE_API").expect("TAVERNE_SMOKE_API requis");
        let code = std::env::var("TAVERNE_GROUP_CODE").expect("TAVERNE_GROUP_CODE requis");
        assert!(
            address.starts_with("http://127.0.0.1:"),
            "Test autorisé exclusivement en loopback"
        );
        let a = Network::connect(
            &address,
            &code,
            Profile {
                name: "Test A".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let aid = match wait(&a, "welcome") {
            ServerMessage::Welcome { identity, .. } => identity,
            _ => unreachable!(),
        };
        let b = Network::connect(
            &address,
            &code,
            Profile {
                name: "Test B".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let _ = wait(&b, "welcome");
        thread::sleep(Duration::from_secs(2));
        let _ = a.poll();
        let _ = b.poll();
        a.send(ClientMessage::Chat {
            text: "Message média natif".into(),
            loot: None,
        })
        .unwrap();
        assert!(
            matches!(wait(&b, "chat"), ServerMessage::Chat { text, sender, .. } if text == "Message média natif" && sender == aid)
        );
        a.send(ClientMessage::ClaimJukebox).unwrap();
        assert!(
            matches!(wait(&b, "jukebox"), ServerMessage::Jukebox { state } if state.host == aid)
        );
        let mut received = 0;
        let mut energy = 0f64;
        for frame in 0..150 {
            let samples = (0..AUDIO_SAMPLES)
                .map(|i| {
                    (((frame * AUDIO_SAMPLES + i) as f32 * 440. * std::f32::consts::TAU
                        / SAMPLE_RATE as f32)
                        .sin()
                        * 8000.) as i16
                })
                .collect();
            a.send(ClientMessage::Audio {
                samples,
                sequence: frame as u64,
            })
            .unwrap();
            thread::sleep(Duration::from_millis(20));
            for event in b.poll() {
                if let ServerMessage::Audio {
                    samples, sender, ..
                } = event
                {
                    assert_eq!(sender, aid);
                    received += samples.len();
                    energy += samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>();
                }
            }
        }
        assert!(
            received > 24_000,
            "Réception WebRTC insuffisante: {received}"
        );
        assert!(
            energy / received as f64 > 100_000.,
            "Le signal reçu est silencieux"
        );
        let mut stereo = Vec::new();
        for frame in 0..150 {
            let samples = (0..AUDIO_SAMPLES)
                .flat_map(|i| {
                    let t = (frame * AUDIO_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
                    [
                        (t * 220. * std::f32::consts::TAU).sin(),
                        (t * 660. * std::f32::consts::TAU).sin(),
                    ]
                    .map(|v| (v * 8000.) as i16)
                })
                .collect();
            a.send(ClientMessage::MusicAudio {
                samples,
                sequence: frame as u64,
            })
            .unwrap();
            thread::sleep(Duration::from_millis(20));
            for event in b.poll() {
                if let ServerMessage::MusicAudio {
                    samples, sender, ..
                } = event
                {
                    assert_eq!(sender, aid);
                    stereo.extend(samples);
                }
            }
        }
        assert!(stereo.len() > 96_000, "Réception musique insuffisante");
        let stable = &stereo[48_000..];
        let channels = [
            stable.iter().step_by(2).copied().collect::<Vec<_>>(),
            stable
                .iter()
                .skip(1)
                .step_by(2)
                .copied()
                .collect::<Vec<_>>(),
        ];
        let frequency = |v: &Vec<i16>| {
            v.windows(2).filter(|w| w[0] <= 0 && w[1] > 0).count() as f64 * SAMPLE_RATE as f64
                / v.len() as f64
        };
        assert!(
            (180. ..280.).contains(&frequency(&channels[0])),
            "Canal gauche : {} Hz",
            frequency(&channels[0])
        );
        assert!(
            (500. ..800.).contains(&frequency(&channels[1])),
            "Canal droit : {} Hz",
            frequency(&channels[1])
        );
        drop(a);
        drop(b);
    }

    #[test]
    #[ignore = "explicit public YouTube and isolated local LiveKit test; no microphone"]
    fn local_youtube_reaches_another_native_client() {
        let address = std::env::var("TAVERNE_SMOKE_API").unwrap();
        assert!(address.starts_with("http://127.0.0.1:"));
        let code = std::env::var("TAVERNE_GROUP_CODE").unwrap();
        let a = Network::connect(
            &address,
            &code,
            Profile {
                name: "Music sender test".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let aid = match wait(&a, "welcome") {
            ServerMessage::Welcome { identity, .. } => identity,
            _ => unreachable!(),
        };
        let b = Network::connect(
            &address,
            &code,
            Profile {
                name: "Audio-only receiver test".into(),
                ..Default::default()
            },
        )
        .unwrap();
        wait(&b, "welcome");
        thread::sleep(Duration::from_secs(2));
        a.poll();
        b.poll();
        a.send(ClientMessage::ClaimJukebox).unwrap();
        assert!(matches!(wait(&b,"jukebox"),ServerMessage::Jukebox{state} if state.host==aid));
        let song = crate::protocol::Song {
            id: "v1tW5sBiiQQ".into(),
            title: "Local music test".into(),
            source: "youtube-audio:v1tW5sBiiQQ".into(),
            duration: 3638,
            by: String::new(),
        };
        a.send(ClientMessage::Jukebox {
            state: crate::protocol::JukeboxState {
                host: aid.clone(),
                current: Some(song),
                paused: false,
                revision: 2,
                ..Default::default()
            },
        })
        .unwrap();
        let mut player = crate::music::MusicPlayer::start_youtube("v1tW5sBiiQQ".into(), 0);
        let start = Instant::now();
        let mut sequence = 0;
        let mut transmitted = 0usize;
        let mut received = 0usize;
        let mut energy = 0f64;
        let mut receiver_source = None;
        while start.elapsed() < Duration::from_secs(100) && received < 960_000 {
            for event in a.poll() {
                if let ServerMessage::Error { message }
                | ServerMessage::Disconnected { reason: message } = event
                {
                    panic!("{message}")
                }
            }
            if let Ok(event) = player.events.recv_timeout(Duration::from_millis(10)) {
                match event {
                    crate::music::MusicEvent::Frame(samples) => {
                        transmitted += samples.len();
                        sequence += 1;
                        a.send(ClientMessage::MusicAudio { samples, sequence })
                            .unwrap();
                    }
                    crate::music::MusicEvent::Error(error) => panic!("{error}"),
                    crate::music::MusicEvent::Ended => panic!("unexpected early ending"),
                }
            }
            for event in b.poll() {
                match event {
                    ServerMessage::MusicAudio {
                        samples, sender, ..
                    } => {
                        assert_eq!(sender, aid);
                        assert_eq!(samples.len() % 2, 0);
                        received += samples.len();
                        energy += samples
                            .iter()
                            .map(|s| (*s as f64 / 32768.).powi(2))
                            .sum::<f64>();
                    }
                    ServerMessage::Jukebox { state } => {
                        receiver_source = state.current.map(|song| song.source)
                    }
                    ServerMessage::Error { message }
                    | ServerMessage::Disconnected { reason: message } => panic!("{message}"),
                    _ => {}
                }
            }
        }
        let closing = Instant::now();
        player.close();
        let closed_in = closing.elapsed();
        assert!(closed_in < Duration::from_secs(2));
        assert!(received >= 960_000, "insufficient remote audio: {received}");
        assert!(energy / received as f64 > 0.000001, "silent receiver");
        assert_eq!(
            receiver_source.as_deref(),
            Some("youtube-audio:v1tW5sBiiQQ")
        );
        let report = serde_json::json!({"source":"local YouTube tools -> native LiveKit stereo -> separate native client", "transmittedSeconds":transmitted as f64/96000.,"receivedSeconds":received as f64/96000.,"receiverRms":(energy/received as f64).sqrt(),"closeMs":closed_in.as_millis(),"receiverSource":receiver_source,"microphone":false});
        std::fs::create_dir_all(crate::model::data_dir()).unwrap();
        std::fs::write(
            crate::model::data_dir().join("music-reception-proof.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        println!("{report}");
    }
}
