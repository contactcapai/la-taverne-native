//! Loopback-only test relay, deliberately not an Internet media server.
use crate::protocol::*;
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
struct Peer {
    person: Participant,
    send: SyncSender<ServerMessage>,
}
#[derive(Default)]
struct Hub {
    peers: HashMap<String, Peer>,
    music: HashMap<String, JukeboxState>,
    next: u64,
}
impl Hub {
    fn roster(&self, room: &str) -> Vec<Participant> {
        let mut p: Vec<_> = self
            .peers
            .values()
            .filter(|p| p.person.profile.room == room)
            .map(|p| p.person.clone())
            .collect();
        p.sort_by(|a, b| a.id.cmp(&b.id));
        p
    }
    fn broadcast(&self, room: &str, msg: ServerMessage, except: &str) {
        for (id, p) in &self.peers {
            if id != except && p.person.profile.room == room {
                let _ = p.send.try_send(msg.clone());
            }
        }
    }
    fn announce(&self, room: &str) {
        self.broadcast(
            room,
            ServerMessage::Roster {
                participants: self.roster(room),
            },
            "",
        );
    }
    fn music(&self, room: &str) -> JukeboxState {
        self.music.get(room).cloned().unwrap_or_default()
    }
    fn broadcast_music(&self, room: &str) {
        self.broadcast(
            room,
            ServerMessage::Jukebox {
                state: self.music(room),
            },
            "",
        );
    }
    fn remove(&mut self, id: &str) {
        if let Some(p) = self.peers.remove(id) {
            let room = p.person.profile.room;
            let s = self.music.entry(room.clone()).or_default();
            if s.host == id {
                s.host.clear();
                s.current = None;
                s.paused = true;
                s.revision += 1;
                self.broadcast_music(&room);
            }
            self.announce(&room);
        }
    }
}
pub fn serve(listener: TcpListener, code: String, stop: Arc<AtomicBool>) -> Result<(), String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let hub = Arc::new(Mutex::new(Hub::default()));
    let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                if active.load(Ordering::Relaxed) >= 32 {
                    let _ = stream.shutdown(Shutdown::Both);
                    continue;
                }
                active.fetch_add(1, Ordering::Relaxed);
                let h = hub.clone();
                let secret = code.clone();
                let a = active.clone();
                let s = stop.clone();
                thread::spawn(move || {
                    let result = session(stream, &secret, &h, &s);
                    #[cfg(test)]
                    if let Err(error) = &result {
                        eprintln!("Local relay session: {error}");
                    }
                    let _ = result;
                    a.fetch_sub(1, Ordering::Relaxed);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(5))
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}
fn read_message(stream: &mut TcpStream) -> Result<ClientMessage, String> {
    let mut size = [0; 4];
    stream.read_exact(&mut size).map_err(|e| e.to_string())?;
    let n = u32::from_be_bytes(size) as usize;
    if n == 0 || n > MAX_FRAME {
        return Err("Trame invalide".into());
    }
    let mut data = vec![0; n];
    stream.read_exact(&mut data).map_err(|e| e.to_string())?;
    serde_json::from_slice(&data).map_err(|_| "Message invalide".into())
}
fn same_secret(a: &str, b: &str) -> bool {
    let mut diff = a.len() ^ b.len();
    for (i, x) in b.bytes().enumerate() {
        diff |= (a.as_bytes().get(i).copied().unwrap_or(0) ^ x) as usize;
    }
    diff == 0
}
fn session(
    mut stream: TcpStream,
    code: &str,
    hub: &Arc<Mutex<Hub>>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    // Winsock sockets accepted from a nonblocking listener can inherit that mode.
    // This per-peer worker uses bounded blocking reads/writes with timeouts.
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;
    stream.set_nodelay(true).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;
    let hello = read_message(&mut stream)?;
    let profile = match hello {
        ClientMessage::Hello {
            version: 1,
            code: given,
            mut profile,
        } if same_secret(&given, code) && profile.validate() => {
            profile.ready = false;
            profile
        }
        _ => {
            let _ = stream.write_all(&frame(&ServerMessage::Error {
                message: "Code, profil ou version incorrect".into(),
            })?);
            return Ok(());
        }
    };
    let (tx, rx) = mpsc::sync_channel(50);
    let id;
    {
        let mut h = hub.lock().unwrap();
        if h.peers.len() >= CAPACITY {
            stream
                .write_all(&frame(&ServerMessage::Error {
                    message: "Le groupe est complet (10 personnes)".into(),
                })?)
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
        h.next += 1;
        id = format!("native-{}", h.next);
        let person = Participant {
            id: id.clone(),
            profile: profile.clone(),
        };
        h.peers.insert(
            id.clone(),
            Peer {
                person,
                send: tx.clone(),
            },
        );
        let _ = tx.try_send(ServerMessage::Welcome {
            identity: id.clone(),
            participants: h.roster(&profile.room),
            jukebox: h.music(&profile.room),
        });
        h.announce(&profile.room);
    }
    let mut output = stream.try_clone().map_err(|e| e.to_string())?;
    let writer_stop = stop.clone();
    let writer = thread::spawn(move || {
        while !writer_stop.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(message) => {
                    if frame(&message)
                        .and_then(|b| output.write_all(&b).map_err(|e| e.to_string()))
                        .is_err()
                    {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
        let _ = output.shutdown(Shutdown::Both);
    });
    let mut budget = Instant::now();
    let mut count = 0u32;
    let mut audio_count = 0u32;
    let mut music_count = 0u32;
    let mut event_limits = EventLimits::default();
    while !stop.load(Ordering::Relaxed) {
        let m = match read_message(&mut stream) {
            Ok(m) => m,
            Err(_) => break,
        };
        if budget.elapsed() > Duration::from_secs(1) {
            budget = Instant::now();
            count = 0;
            audio_count = 0;
            music_count = 0;
        }
        if matches!(m, ClientMessage::Audio { .. }) {
            audio_count += 1;
            if audio_count > 75 {
                break;
            }
        } else if matches!(m, ClientMessage::MusicAudio { .. }) {
            music_count += 1;
            if music_count > 75 {
                break;
            }
        } else {
            count += 1;
            if count > 20 {
                break;
            }
        }
        if !event_limits.accept(&m, Instant::now(), false) {
            continue;
        }
        let mut h = hub.lock().unwrap();
        let Some(p) = h.peers.get(&id) else { break };
        let profile = p.person.profile.clone();
        let room = profile.room.clone();
        match m {
            ClientMessage::Image { image, text } => {
                if image.valid() {
                    h.broadcast(
                        &room,
                        ServerMessage::Image {
                            sender: id.clone(),
                            name: profile.name,
                            image,
                            text: text.chars().take(1000).collect(),
                            at_ms: now_ms(),
                        },
                        "",
                    );
                }
            }
            ClientMessage::Ping => {
                let _ = tx.try_send(ServerMessage::Pong);
            }
            ClientMessage::Leave | ClientMessage::Hello { .. } => break,
            ClientMessage::Profile { profile: p } => {
                if !p.validate() || p.room != room {
                    let _ = tx.try_send(ServerMessage::Error {
                        message: "Quitte le salon avant de changer de salon".into(),
                    });
                    continue;
                }
                h.peers.get_mut(&id).unwrap().person.profile = p;
                h.announce(&room);
            }
            ClientMessage::Chat { text, loot } => {
                let text: String = text
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .take(1000)
                    .collect();
                let loot = loot.filter(|v| v.to_string().len() < 4000);
                if !text.trim().is_empty() || loot.is_some() {
                    h.broadcast(
                        &room,
                        ServerMessage::Chat {
                            sender: id.clone(),
                            name: profile.name,
                            text,
                            loot,
                            at_ms: now_ms(),
                        },
                        "",
                    );
                }
            }
            ClientMessage::Cheers => h.broadcast(
                &room,
                ServerMessage::Cheers {
                    sender: id.clone(),
                    name: profile.name,
                    at_ms: now_ms(),
                },
                "",
            ),
            ClientMessage::Audio { samples, sequence } => {
                if samples.len() == AUDIO_SAMPLES && !profile.muted {
                    h.broadcast(
                        &room,
                        ServerMessage::Audio {
                            sender: id.clone(),
                            samples,
                            sequence,
                        },
                        &id,
                    )
                }
            }
            ClientMessage::MusicAudio { samples, sequence } => {
                if samples.len() == MUSIC_SAMPLES && h.music(&room).host == id {
                    h.broadcast(
                        &room,
                        ServerMessage::MusicAudio {
                            sender: id.clone(),
                            samples,
                            sequence,
                        },
                        &id,
                    )
                }
            }
            ClientMessage::ClaimJukebox => {
                let s = h.music.entry(room.clone()).or_default();
                if s.host.is_empty() || s.host == id {
                    s.host = id.clone();
                    s.revision += 1;
                    s.changed_at_ms = now_ms();
                    h.broadcast_music(&room);
                }
            }
            ClientMessage::ReleaseJukebox => {
                let s = h.music.entry(room.clone()).or_default();
                if s.host == id {
                    s.host.clear();
                    s.current = None;
                    s.paused = true;
                    s.revision += 1;
                    s.changed_at_ms = now_ms();
                    h.broadcast_music(&room);
                }
            }
            ClientMessage::AddSong { mut song } => {
                if h.music(&room).host != id && !remote_song_source(&song.source) {
                    let _ = tx.try_send(ServerMessage::Error {
                        message: "Seul le PC lecteur peut ajouter ses fichiers locaux.".into(),
                    });
                    continue;
                }
                if song.title.len() > 240 || song.source.len() > 2048 || song.id.len() > 128 {
                    continue;
                }
                song.by = profile.name;
                let s = h.music.entry(room.clone()).or_default();
                if s.queue.len() < QUEUE_LIMIT {
                    s.queue.push(song);
                    s.revision += 1;
                    h.broadcast_music(&room);
                }
            }
            ClientMessage::Jukebox { mut state } => {
                let old = h.music(&room);
                if old.host != id
                    || state.queue.len() > QUEUE_LIMIT
                    || serde_json::to_vec(&state).unwrap_or_default().len() > 32_000
                {
                    continue;
                }
                state.host = id.clone();
                state.revision = old.revision + 1;
                state.changed_at_ms = now_ms();
                h.music.insert(room.clone(), state);
                h.broadcast_music(&room);
            }
        }
    }
    hub.lock().unwrap().remove(&id);
    drop(tx);
    let _ = stream.shutdown(Shutdown::Both);
    let _ = writer.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn connect(address: std::net::SocketAddr, code: &str, name: &str, room: &str) -> TcpStream {
        let mut s = TcpStream::connect(address).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let p = Profile {
            name: name.into(),
            room: room.into(),
            ..Default::default()
        };
        s.write_all(
            &frame(&ClientMessage::Hello {
                version: 1,
                code: code.into(),
                profile: p,
            })
            .unwrap(),
        )
        .unwrap();
        s
    }
    fn receive(s: &mut TcpStream) -> ServerMessage {
        let mut n = [0; 4];
        s.read_exact(&mut n).unwrap();
        let mut b = vec![0; u32::from_be_bytes(n) as usize];
        s.read_exact(&mut b).unwrap();
        serde_json::from_slice(&b).unwrap()
    }
    fn until(s: &mut TcpStream, kind: &str) -> ServerMessage {
        for _ in 0..12 {
            let m = receive(s);
            if serde_json::to_value(&m).unwrap()["type"] == kind {
                return m;
            }
        }
        panic!("Message absent: {kind}")
    }
    #[test]
    fn auth_chat_audio_jukebox_and_room_isolation() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let server =
            thread::spawn(move || serve(listener, "secret-local-test".into(), st).unwrap());
        let mut bad = connect(address, "wrong", "Refusé", "taverne");
        assert!(matches!(receive(&mut bad), ServerMessage::Error { .. }));
        let mut a = connect(address, "secret-local-test", "Alice", "taverne");
        let who = match receive(&mut a) {
            ServerMessage::Welcome { identity, .. } => identity,
            _ => panic!(),
        };
        let mut b = connect(address, "secret-local-test", "Bob", "taverne");
        assert!(
            matches!(receive(&mut b),ServerMessage::Welcome{participants,..}if participants.len()==2)
        );
        let mut c = connect(address, "secret-local-test", "Charlie", "donjon");
        assert!(
            matches!(receive(&mut c),ServerMessage::Welcome{participants,..}if participants.len()==1)
        );
        a.write_all(
            &frame(&ClientMessage::Chat {
                text: "Bonjour".into(),
                loot: None,
            })
            .unwrap(),
        )
        .unwrap();
        assert!(
            matches!(until(&mut b,"chat"),ServerMessage::Chat{text,name,..}if text=="Bonjour"&&name=="Alice")
        );
        a.write_all(
            &frame(&ClientMessage::Audio {
                samples: vec![123; AUDIO_SAMPLES],
                sequence: 3,
            })
            .unwrap(),
        )
        .unwrap();
        assert!(
            matches!(until(&mut b,"audio"),ServerMessage::Audio{sender,samples,sequence:3}if sender==who&&samples==vec![123;AUDIO_SAMPLES])
        );
        a.write_all(&frame(&ClientMessage::ClaimJukebox).unwrap())
            .unwrap();
        assert!(matches!(until(&mut b,"jukebox"),ServerMessage::Jukebox{state}if state.host==who));
        b.write_all(
            &frame(&ClientMessage::AddSong {
                song: Song {
                    title: "Chanson".into(),
                    source: "youtube:abcdefghijk".into(),
                    ..Default::default()
                },
            })
            .unwrap(),
        )
        .unwrap();
        assert!(
            matches!(until(&mut b,"jukebox"),ServerMessage::Jukebox{state}if state.queue.len()==1&&state.queue[0].by=="Bob")
        );
        // A ping sent after all the broadcasts gives a deterministic barrier: the other
        // Images use the same room isolation as text and voice.
        use base64::Engine;
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::new(32, 32))
            .unwrap();
        let attachment = ChatImage {
            jpeg: base64::engine::general_purpose::STANDARD.encode(jpeg),
            width: 32,
            height: 32,
        };
        a.write_all(
            &frame(&ClientMessage::Image {
                image: attachment.clone(),
                text: "Capture du salon".into(),
            })
            .unwrap(),
        )
        .unwrap();
        assert!(
            matches!(until(&mut b,"image"), ServerMessage::Image { image, name, text, .. } if image.jpeg == attachment.jpeg && name == "Alice" && text == "Capture du salon")
        );

        // A ping sent after all the broadcasts gives a deterministic barrier: the other
        // room must see only its own roster and pong, never chat/audio/music.
        c.write_all(&frame(&ClientMessage::Ping).unwrap()).unwrap();
        loop {
            match receive(&mut c) {
                ServerMessage::Roster { participants } => assert_eq!(participants.len(), 1),
                ServerMessage::Pong => break,
                other => panic!("Fuite entre salons: {other:?}"),
            }
        }
        drop(a);
        drop(b);
        drop(c);
        stop.store(true, Ordering::Relaxed);
        server.join().unwrap();
    }
    #[test]
    fn frame_limits_and_validation() {
        let mut p = Profile::default();
        assert!(p.validate());
        p.room = "private".into();
        assert!(!p.validate());
        let mut oversized = ((MAX_FRAME + 1) as u32).to_be_bytes().to_vec();
        assert!(extract::<ClientMessage>(&mut oversized).is_err());
        assert!(!same_secret("x", "xy"));
        assert!(same_secret("abcd", "abcd"));
    }
    #[test]
    fn relay_drops_excess_chat_and_reactions_without_disconnect() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let server =
            thread::spawn(move || serve(listener, "burst-events-test".into(), stopping).unwrap());
        let mut client = connect(address, "burst-events-test", "Burst", "taverne");
        assert!(matches!(
            receive(&mut client),
            ServerMessage::Welcome { .. }
        ));
        for i in 0..11 {
            client
                .write_all(
                    &frame(&ClientMessage::Chat {
                        text: format!("message {i}"),
                        loot: None,
                    })
                    .unwrap(),
                )
                .unwrap();
        }
        for _ in 0..2 {
            client
                .write_all(&frame(&ClientMessage::Cheers).unwrap())
                .unwrap();
        }
        client
            .write_all(&frame(&ClientMessage::Ping).unwrap())
            .unwrap();
        let mut chats = 0;
        let mut cheers = 0;
        loop {
            match receive(&mut client) {
                ServerMessage::Chat { .. } => chats += 1,
                ServerMessage::Cheers { .. } => cheers += 1,
                ServerMessage::Roster { .. } => {}
                ServerMessage::Pong => break,
                other => panic!("Unexpected event: {other:?}"),
            }
        }
        assert_eq!(chats, 10);
        assert_eq!(cheers, 1);
        drop(client);
        stop.store(true, Ordering::Relaxed);
        server.join().unwrap();
    }
    #[test]
    fn global_capacity_counts_both_rooms_and_releases_on_departure() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let server = thread::spawn(move || {
            serve(listener, "capacity-test-secret".into(), stopping).unwrap()
        });
        let mut clients = Vec::new();
        for i in 0..CAPACITY {
            let mut client = connect(
                address,
                "capacity-test-secret",
                &format!("Joueur{i}"),
                if i % 2 == 0 { "taverne" } else { "donjon" },
            );
            assert!(matches!(
                receive(&mut client),
                ServerMessage::Welcome { .. }
            ));
            clients.push(client);
        }
        let mut extra = connect(address, "capacity-test-secret", "En trop", "donjon");
        assert!(
            matches!(receive(&mut extra),ServerMessage::Error{message}if message.contains("complet"))
        );
        drop(clients.pop());
        let until = Instant::now() + Duration::from_secs(2);
        let replacement = loop {
            let mut c = connect(address, "capacity-test-secret", "Remplaçant", "taverne");
            if matches!(receive(&mut c), ServerMessage::Welcome { .. }) {
                break c;
            }
            assert!(Instant::now() < until, "La place n'est pas libérée");
            thread::sleep(Duration::from_millis(10));
        };
        drop(clients);
        drop(replacement);
        stop.store(true, Ordering::Relaxed);
        server.join().unwrap();
    }
    #[test]
    fn full_roster_with_large_bounded_profiles_fits_transport() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let server =
            thread::spawn(move || serve(listener, "large-profile-test".into(), stopping).unwrap());
        let mut clients = Vec::new();
        for i in 0..CAPACITY {
            let profile = Profile {
                name: format!("Personnage{i}"),
                avatar: format!("data:image/png;base64,{}", "A".repeat(14_000)),
                character: Some(serde_json::json!({"synthetic":"x".repeat(30_000)})),
                ..Default::default()
            };
            assert!(profile.validate());
            let mut stream = TcpStream::connect(address).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            stream
                .write_all(
                    &frame(&ClientMessage::Hello {
                        version: 1,
                        code: "large-profile-test".into(),
                        profile,
                    })
                    .unwrap(),
                )
                .unwrap();
            assert!(
                matches!(receive(&mut stream),ServerMessage::Welcome{participants,..}if participants.len()==i+1)
            );
            clients.push(stream);
        }
        drop(clients);
        stop.store(true, Ordering::Relaxed);
        server.join().unwrap();
    }
}
