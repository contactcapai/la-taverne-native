//! SDK Rust officiel LiveKit. Its WebRTC implementation is native C++, not Rust.
use crate::protocol::Participant as NativeParticipant;
use crate::protocol::*;
use futures_util::StreamExt;
use crate::screen;
use livekit::{
    options::{AudioEncoding, TrackPublishOptions, VideoCodec, VideoEncoding},
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{native::NativeAudioSource, AudioSourceOptions, RtcAudioSource},
        audio_stream::native::NativeAudioStream,
        video_source::{native::NativeVideoSource, RtcVideoSource, VideoResolution},
        video_stream::native::NativeVideoStream,
    },
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender},
    },
    time::{Duration, Instant},
};
const TOPIC: &str = "taverne-native-v1";

struct Assembly {
    id: u64,
    next: u8,
    count: u8,
    bytes: Vec<u8>,
    started: Instant,
}
fn packets(payload: &[u8], id: u64) -> Result<Vec<Vec<u8>>, String> {
    if payload.len() > 256_000 {
        return Err("Message trop volumineux".into());
    }
    if payload.len() <= 12_000 {
        return Ok(vec![payload.to_vec()]);
    }
    let count = payload.len().div_ceil(12_000) as u8;
    Ok(payload
        .chunks(12_000)
        .enumerate()
        .map(|(index, part)| {
            let mut p = b"TAVFRAG1".to_vec();
            p.extend_from_slice(&id.to_be_bytes());
            p.push(index as u8);
            p.push(count);
            p.extend_from_slice(part);
            p
        })
        .collect())
}
fn assemble(
    incoming: &[u8],
    sender: &str,
    parts: &mut HashMap<String, Assembly>,
) -> Option<Vec<u8>> {
    parts.retain(|_, p| p.started.elapsed() < Duration::from_secs(5));
    if !incoming.starts_with(b"TAVFRAG1") {
        return (incoming.len() <= 12_000).then(|| incoming.to_vec());
    }
    if incoming.len() < 19 || incoming.len() > 12_018 {
        return None;
    }
    let id = u64::from_be_bytes(incoming[8..16].try_into().ok()?);
    let index = incoming[16];
    let count = incoming[17];
    if !(2..=22).contains(&count) || index >= count {
        return None;
    }
    if index == 0 {
        if parts.len() >= 10 {
            return None;
        }
        parts.insert(
            sender.into(),
            Assembly {
                id,
                next: 0,
                count,
                bytes: Vec::new(),
                started: Instant::now(),
            },
        );
    }
    let a = parts.get_mut(sender)?;
    if a.id != id || a.next != index || a.count != count {
        return None;
    }
    a.next += 1;
    a.bytes.extend_from_slice(&incoming[18..]);
    if a.bytes.len() > 256_000 {
        parts.remove(sender);
        return None;
    }
    if a.next == count {
        return parts.remove(sender).map(|a| a.bytes);
    }
    None
}

/// The player's own screen share: its track and the flag that stops the capture.
struct Share {
    track: LocalVideoTrack,
    stop: std::sync::Arc<AtomicBool>,
    sound: Option<LocalAudioTrack>,
}
impl Drop for Share {
    fn drop(&mut self) {
        // However the session ends, the capture thread must not outlive it.
        self.stop.store(true, Ordering::Relaxed);
    }
}
async fn end_share(room: &Room, share: &mut Option<Share>) {
    if let Some(share) = share.take() {
        share.stop.store(true, Ordering::Relaxed);
        if let Some(sound) = &share.sound {
            let _ = room.local_participant().unpublish_track(&sound.sid()).await;
        }
        let _ = room
            .local_participant()
            .unpublish_track(&share.track.sid())
            .await;
    }
    screen::set_sharing(false);
}
/// The sound that goes with the picture. The share goes on without it when it fails.
async fn begin_sound(
    room: &Room,
    target: &screen::Target,
    stop: std::sync::Arc<AtomicBool>,
) -> Result<LocalAudioTrack, String> {
    let scope = crate::screen_audio::scope(match target.kind {
        screen::Kind::Window => Some(target.id),
        screen::Kind::Screen => None,
    })
    .ok_or("le son de La Taverne elle-même n’est jamais renvoyé")?;
    let source = NativeAudioSource::new(
        AudioSourceOptions {
            echo_cancellation: false,
            noise_suppression: false,
            auto_gain_control: false,
        },
        SAMPLE_RATE,
        2,
        100,
    );
    let (packets, mut received) = tokio::sync::mpsc::channel::<Vec<i16>>(64);
    crate::screen_audio::capture(scope, stop, move |samples| {
        // A busy network must not make the sound pile up: the oldest wait is dropped.
        let _ = packets.try_send(samples);
    })?;
    let track = LocalAudioTrack::create_audio_track(
        crate::screen_audio::TRACK,
        RtcAudioSource::Native(source.clone()),
    );
    room.local_participant()
        .publish_track(
            LocalTrack::Audio(track.clone()),
            TrackPublishOptions {
                source: TrackSource::ScreenshareAudio,
                dtx: false,
                audio_encoding: Some(AudioEncoding {
                    max_bitrate: 128_000,
                }),
                ..Default::default()
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    tokio::spawn(async move {
        // Ends by itself when the capture stops.
        while let Some(samples) = received.recv().await {
            let frame = AudioFrame {
                samples_per_channel: (samples.len() / 2) as u32,
                data: samples.into(),
                sample_rate: SAMPLE_RATE,
                num_channels: 2,
            };
            if source.capture_frame(&frame).await.is_err() {
                break;
            }
        }
    });
    Ok(track)
}
async fn begin_share(
    room: &Room,
    target: screen::Target,
    quality: screen::Quality,
    with_sound: bool,
) -> Result<Share, String> {
    let (width, height, rate, bitrate) = quality.limits();
    let source = NativeVideoSource::new(VideoResolution { width, height }, true);
    let track =
        LocalVideoTrack::create_video_track("taverne-ecran", RtcVideoSource::Native(source.clone()));
    room.local_participant()
        .publish_track(
            LocalTrack::Video(track.clone()),
            TrackPublishOptions {
                source: TrackSource::Screenshare,
                video_codec: VideoCodec::VP8,
                simulcast: false,
                video_encoding: Some(VideoEncoding {
                    max_bitrate: bitrate,
                    max_framerate: rate as f64,
                }),
                ..Default::default()
            },
        )
        .await
        .map_err(|e| {
            let text = e.to_string().to_lowercase();
            if text.contains("permission") || text.contains("not allowed") || text.contains("denied")
            {
                "Le serveur du groupe n’autorise pas encore le partage d’écran : il doit être mis à jour.".to_string()
            } else {
                format!("Partage d’écran impossible : {e}")
            }
        })?;
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    if let Err(error) = screen::capture(target.clone(), quality, source, stop.clone()) {
        let _ = room.local_participant().unpublish_track(&track.sid()).await;
        return Err(format!("Capture d’écran impossible : {error}"));
    }
    let sound = if with_sound {
        match begin_sound(room, &target, stop.clone()).await {
            Ok(sound) => Some(sound),
            Err(error) => {
                screen::warn(&format!("Votre écran est partagé sans le son : {error}."));
                None
            }
        }
    } else {
        None
    };
    Ok(Share { track, stop, sound })
}
pub async fn run(
    address: &str,
    code: &str,
    profile: Profile,
    commands: Receiver<ClientMessage>,
    events: &SyncSender<ServerMessage>,
    stop: &AtomicBool,
) -> Result<(), String> {
    screen::reset();
    let result = session(address, code, profile, commands, events, stop).await;
    // Whatever ended the session, the capture stops and the viewer closes.
    screen::reset();
    result
}
async fn session(
    address: &str,
    code: &str,
    mut profile: Profile,
    commands: Receiver<ClientMessage>,
    events: &SyncSender<ServerMessage>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let url = reqwest::Url::parse(address).map_err(|_| "Adresse du serveur invalide")?;
    if url.scheme() != "https"
        && !(url.scheme() == "http"
            && url
                .host_str()
                .is_some_and(|h| ["127.0.0.1", "localhost", "[::1]"].contains(&h)))
    {
        return Err("HTTPS requis hors du PC local".into());
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Adresse de serveur invalide".into());
    }
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let response=http.post(format!("{}/v1/join",address.trim_end_matches('/'))).json(&serde_json::json!({"code":code,"room":profile.room,"name":profile.name,"race":profile.race,"className":profile.class_name,"mode":profile.mode,"playerId":profile.player_id})).send().await.map_err(|_|"Serveur d'admission inaccessible")?;
    if !response.status().is_success() {
        return Err(format!("Admission refusée ({})", response.status()));
    }
    let admission: serde_json::Value = response
        .json()
        .await
        .map_err(|_| "Réponse d'admission invalide")?;
    let token = admission["token"].as_str().ok_or("Jeton manquant")?;
    let media = admission["url"].as_str().ok_or("Adresse média manquante")?;
    let media_url = reqwest::Url::parse(media).map_err(|_| "Adresse média invalide")?;
    if media_url.scheme() != "wss"
        && !(media_url.scheme() == "ws"
            && url.scheme() == "http"
            && media_url
                .host_str()
                .is_some_and(|h| ["127.0.0.1", "localhost"].contains(&h)))
    {
        return Err("Transport média chiffré requis".into());
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let (room, mut incoming) = tokio::time::timeout(
        Duration::from_secs(15),
        Room::connect(media, token, RoomOptions::default()),
    )
    .await
    .map_err(|_| "Délai de connexion média dépassé")?
    .map_err(|e| format!("Connexion média impossible : {e}"))?;
    let id = room.local_participant().identity().to_string();
    profile.ready = false;
    let voice = NativeAudioSource::new(
        AudioSourceOptions {
            echo_cancellation: false,
            noise_suppression: false,
            auto_gain_control: false,
        },
        SAMPLE_RATE,
        1,
        100,
    );
    let music_source = NativeAudioSource::new(
        AudioSourceOptions {
            echo_cancellation: false,
            noise_suppression: false,
            auto_gain_control: false,
        },
        SAMPLE_RATE,
        2,
        100,
    );
    let track =
        LocalAudioTrack::create_audio_track("Voix native", RtcAudioSource::Native(voice.clone()));
    room.local_participant()
        .publish_track(
            LocalTrack::Audio(track.clone()),
            TrackPublishOptions {
                source: TrackSource::Microphone,
                ..Default::default()
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    let mut reconnecting = false;
    let mut music_track: Option<LocalAudioTrack> = None;
    let mut roster = HashMap::new();
    roster.insert(
        id.clone(),
        NativeParticipant {
            id: id.clone(),
            profile: profile.clone(),
        },
    );
    for p in room.remote_participants().values() {
        roster.insert(p.identity().to_string(), person(p, &profile.room));
    }
    let mut music = JukeboxState::default();
    let _ = events.try_send(ServerMessage::Welcome {
        identity: id.clone(),
        participants: roster.values().cloned().collect(),
        jukebox: music.clone(),
    });
    publish(
        &room,
        &ClientMessage::Profile {
            profile: profile.clone(),
        },
    )
    .await?;
    let mut readers: HashMap<String, tokio::task::JoinHandle<()>> = HashMap::new();
    let mut fragments = HashMap::new();
    let mut rates: HashMap<String, (Instant, u32)> = HashMap::new();
    let mut event_limits: HashMap<String, EventLimits> = HashMap::new();
    let mut tick = tokio::time::interval(Duration::from_millis(2));
    let mut share: Option<Share> = None;
    // The request already in place when the session starts is not this session's.
    let mut share_generation = screen::wanted().0;
    let mut share_check = Instant::now();
    // Screens shared by friends: publication, owner, and whether pictures are requested.
    // The last flag tells the picture from the sound that goes with it.
    let mut screens: HashMap<String, (RemoteTrackPublication, String, bool, bool)> = HashMap::new();
    while !stop.load(Ordering::Relaxed) {
        tokio::select! {
         _=tick.tick()=>{
          if share_check.elapsed()>=Duration::from_millis(150){
            share_check=Instant::now();
            let (generation,wanted)=screen::wanted();
            if generation!=share_generation&&!reconnecting{
              share_generation=generation;
              end_share(&room,&mut share).await;
              if let Some((target,quality,sound))=wanted{
                match begin_share(&room,target,quality,sound).await{
                  Ok(started)=>{screen::set_sharing(true);screen::set_sound(started.sound.is_some());share=Some(started);}
                  Err(error)=>{screen::fail(&error);share_generation=screen::wanted().0;}
                }
              }
            }
            // A capture that stopped by itself (window closed) withdrew the request: handled above.
            // Only ask the server for the pictures the player is looking at.
            for (publication,who,enabled,_) in screens.values_mut(){
              let wanted=screen::watched(who);
              if wanted!=*enabled{*enabled=wanted;publication.set_enabled(wanted);}
            }
          }
          for _ in 0..16{let Ok(command)=commands.try_recv()else{break};match command{
           ClientMessage::Leave=>{room.close().await.map_err(|e|e.to_string())?;return Ok(())},
           ClientMessage::Audio{samples,..}=>if !reconnecting&&!profile.muted&&samples.len()==AUDIO_SAMPLES{let f=AudioFrame{data:samples.into(),sample_rate:SAMPLE_RATE,num_channels:1,samples_per_channel:AUDIO_SAMPLES as u32};voice.capture_frame(&f).await.map_err(|e|e.to_string())?;},
           ClientMessage::MusicAudio{samples,..}=>if !reconnecting&&music.host==id&&samples.len()==MUSIC_SAMPLES{if music_track.is_none(){let t=LocalAudioTrack::create_audio_track("taverne-jukebox",RtcAudioSource::Native(music_source.clone()));room.local_participant().publish_track(LocalTrack::Audio(t.clone()),TrackPublishOptions{source:TrackSource::ScreenshareAudio,dtx:false,audio_encoding:Some(AudioEncoding{max_bitrate:128_000}),..Default::default()}).await.map_err(|e|e.to_string())?;music_track=Some(t);}let f=AudioFrame{data:samples.into(),sample_rate:SAMPLE_RATE,num_channels:2,samples_per_channel:AUDIO_SAMPLES as u32};music_source.capture_frame(&f).await.map_err(|e|e.to_string())?;},
           ClientMessage::Profile{profile:p}=>if p.validate()&&p.room==profile.room{profile=p.clone();if profile.muted{track.mute()}else{track.unmute()}roster.insert(id.clone(),NativeParticipant{id:id.clone(),profile:p.clone()});if !reconnecting{publish(&room,&ClientMessage::Profile{profile:p}).await?;}let _=events.try_send(ServerMessage::Roster{participants:roster.values().cloned().collect()});},
           ClientMessage::Chat{text,loot}=>{let m=ClientMessage::Chat{text:text.chars().take(1000).collect(),loot};publish(&room,&m).await?;deliver(&m,&id,&profile.name,events);},
           m @ ClientMessage::Image{..}=>{publish(&room,&m).await?;deliver(&m,&id,&profile.name,events);},
           ClientMessage::Cheers=>{publish(&room,&ClientMessage::Cheers).await?;deliver(&ClientMessage::Cheers,&id,&profile.name,events);},
           m @ ClientMessage::Gesture{..}=>{publish(&room,&m).await?;deliver(&m,&id,&profile.name,events);},
           ClientMessage::ClaimJukebox=>if music.host.is_empty()||music.host==id{music.host=id.clone();music.revision+=1;music.changed_at_ms=now_ms();publish(&room,&ClientMessage::Jukebox{state:music.clone()}).await?;let _=events.try_send(ServerMessage::Jukebox{state:music.clone()});},
           ClientMessage::ReleaseJukebox=>if music.host==id{music.host.clear();music.current=None;music.paused=true;music.revision+=1;publish(&room,&ClientMessage::ReleaseJukebox).await?;let _=events.try_send(ServerMessage::Jukebox{state:music.clone()});if let Some(t)=music_track.take(){let _=room.local_participant().unpublish_track(&t.sid()).await;}},
           ClientMessage::Jukebox{mut state}=>if music.host==id&&state.queue.len()<=QUEUE_LIMIT{state.host=id.clone();state.changed_at_ms=now_ms();state.revision=music.revision+1;music=state;publish(&room,&ClientMessage::Jukebox{state:music.clone()}).await?;let _=events.try_send(ServerMessage::Jukebox{state:music.clone()});},
           ClientMessage::AddSong{mut song}=>{song.by=profile.name.clone();if music.host==id&&music.queue.len()<QUEUE_LIMIT{music.queue.push(song);music.revision+=1;publish(&room,&ClientMessage::Jukebox{state:music.clone()}).await?;let _=events.try_send(ServerMessage::Jukebox{state:music.clone()});}else if remote_song_source(&song.source){publish(&room,&ClientMessage::AddSong{song}).await?;}else{let _=events.try_send(ServerMessage::Error{message:"Seul le PC lecteur peut ajouter ses fichiers locaux.".into()});}},
           _=>{}
          }}
         },
         event=incoming.recv()=>{let Some(event)=event else{break};match event{
          RoomEvent::ParticipantConnected(p)=>{roster.insert(p.identity().to_string(),person(&p,&profile.room));let _=events.try_send(ServerMessage::Roster{participants:roster.values().cloned().collect()});},
          RoomEvent::ParticipantActive(_)=>{publish(&room,&ClientMessage::Profile{profile:profile.clone()}).await?;if music.host==id{publish(&room,&ClientMessage::Jukebox{state:music.clone()}).await?;}},
          RoomEvent::ParticipantDisconnected(p)=>{let gone=p.identity().to_string();screens.retain(|_,(_,who,..)|who!=&gone);screen::remote_stopped(&gone);roster.remove(&gone);rates.remove(&gone);fragments.remove(&gone);event_limits.remove(&gone);if music.host==gone{music.host.clear();music.current=None;music.paused=true;let _=events.try_send(ServerMessage::Jukebox{state:music.clone()});}let _=events.try_send(ServerMessage::Roster{participants:roster.values().cloned().collect()});},
          RoomEvent::TrackSubscribed{track:RemoteTrack::Audio(t),publication,participant} if publication.name()==crate::screen_audio::TRACK=>{
            // Sound of a shared screen: only asked for while the player looks at that screen.
            let key=publication.sid().to_string();let who=participant.identity().to_string();
            screen::sound_started(&who);
            let enabled=screen::watched(&who);
            publication.set_enabled(enabled);
            screens.insert(key.clone(),(publication,who.clone(),enabled,false));
            let mut stream=NativeAudioStream::new(t.rtc_track(),SAMPLE_RATE as i32,2);
            readers.insert(key,tokio::spawn(async move{while let Some(frame)=stream.next().await{screen::receive_audio(&who,&frame.data);}}));
          },
          RoomEvent::TrackSubscribed{track:RemoteTrack::Audio(t),publication,participant}=>{let key=publication.sid().to_string();let who=participant.identity().to_string();let is_music=publication.source()==TrackSource::ScreenshareAudio;let tx=events.clone();let mut stream=NativeAudioStream::new(t.rtc_track(),SAMPLE_RATE as i32,if is_music{2}else{1});readers.insert(key,tokio::spawn(async move{let mut sequence=0;while let Some(frame)=stream.next().await{sequence+=1;let samples=frame.data.to_vec();let message=if is_music{ServerMessage::MusicAudio{sender:who.clone(),samples,sequence}}else{ServerMessage::Audio{sender:who.clone(),samples,sequence}};let _=tx.try_send(message);}}));},
          RoomEvent::TrackSubscribed{track:RemoteTrack::Video(t),publication,participant}=>if publication.source()==TrackSource::Screenshare{
            let key=publication.sid().to_string();let who=participant.identity().to_string();
            screen::remote_started(&who);
            let enabled=screen::watched(&who);
            publication.set_enabled(enabled);
            screens.insert(key.clone(),(publication,who.clone(),enabled,true));
            let mut stream=NativeVideoStream::new(t.rtc_track());
            readers.insert(key,tokio::spawn(async move{while let Some(frame)=stream.next().await{screen::receive(&who,&frame);}}));
          },
          RoomEvent::TrackUnsubscribed{publication,..}=>{let key=publication.sid().to_string();if let Some(task)=readers.remove(&key){task.abort();}if let Some((_,who,_,picture))=screens.remove(&key){if picture{screen::remote_stopped(&who);}else{screen::sound_stopped(&who);}}},
          RoomEvent::DataReceived{payload,topic,participant:Some(p),..}=>if topic.as_deref()==Some(TOPIC)&&payload.len()<=12_018{let sender=p.identity().to_string();let rate=rates.entry(sender.clone()).or_insert((Instant::now(),0));if rate.0.elapsed()>Duration::from_secs(1){*rate=(Instant::now(),0)}rate.1+=1;if rate.1>40{continue}let Some(payload)=assemble(&payload,&sender,&mut fragments)else{continue};if let Ok(m)=serde_json::from_slice::<ClientMessage>(&payload){match m{
           ClientMessage::Profile{profile:p}=>if p.validate()&&p.room==profile.room{roster.insert(sender.clone(),NativeParticipant{id:sender,profile:p});let _=events.try_send(ServerMessage::Roster{participants:roster.values().cloned().collect()});},
           ClientMessage::Jukebox{state}=>if state.queue.len()<=QUEUE_LIMIT&&state.host==sender&&(music.host.is_empty()||music.host==sender&&state.revision>=music.revision||sender<music.host){music=state;let _=events.try_send(ServerMessage::Jukebox{state:music.clone()});},
           ClientMessage::ReleaseJukebox=>if music.host==sender{music.host.clear();music.current=None;music.paused=true;let _=events.try_send(ServerMessage::Jukebox{state:music.clone()});},
           ClientMessage::AddSong{mut song}=>if music.host==id&&music.queue.len()<QUEUE_LIMIT&&remote_song_source(&song.source)&&song.source.len()<2048&&song.title.len()<240{song.by=p.name();music.queue.push(song);music.revision+=1;publish(&room,&ClientMessage::Jukebox{state:music.clone()}).await?;let _=events.try_send(ServerMessage::Jukebox{state:music.clone()});},
           ClientMessage::Chat{..}|ClientMessage::Image{..}|ClientMessage::Cheers|ClientMessage::Gesture{..}=>deliver_guarded(&mut event_limits,&m,&sender,&p.name(),events,Instant::now()),_=>{}
          }}},
          RoomEvent::ConnectionQualityChanged{quality,participant}=>{
            let _=events.try_send(ServerMessage::MediaHealth{participant:participant.identity().to_string(),quality:format!("{quality:?}"),reconnecting:false});
          },
          RoomEvent::Reconnecting=>{reconnecting=true;let _=events.try_send(ServerMessage::MediaHealth{participant:id.clone(),quality:"Reconnecting".into(),reconnecting:true});},
          RoomEvent::Reconnected=>{
            reconnecting=false;
            roster.clear();roster.insert(id.clone(),NativeParticipant{id:id.clone(),profile:profile.clone()});
            for p in room.remote_participants().values(){roster.insert(p.identity().to_string(),person(p,&profile.room));}
            publish(&room,&ClientMessage::Profile{profile:profile.clone()}).await?;
            if music.host==id{publish(&room,&ClientMessage::Jukebox{state:music.clone()}).await?;}
            let _=events.try_send(ServerMessage::Roster{participants:roster.values().cloned().collect()});
            let _=events.try_send(ServerMessage::MediaHealth{participant:id.clone(),quality:"Reconnected".into(),reconnecting:false});
          },
          RoomEvent::Disconnected{reason}=>return Err(format!("Connexion média fermée : {reason:?}")),_=>{}
         }}
        }
    }
    for (_, reader) in readers {
        reader.abort();
    }
    end_share(&room, &mut share).await;
    let _ = room.close().await;
    Ok(())
}
async fn publish(room: &Room, m: &ClientMessage) -> Result<(), String> {
    let payload = serde_json::to_vec(m).map_err(|e| e.to_string())?;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    for payload in packets(&payload, NEXT.fetch_add(1, Ordering::Relaxed))? {
        room.local_participant()
            .publish_data(DataPacket {
                payload,
                topic: Some(TOPIC.into()),
                reliable: true,
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn person(p: &RemoteParticipant, room: &str) -> crate::protocol::Participant {
    let mut profile: Profile = serde_json::from_str(&p.metadata()).unwrap_or_default();
    profile.name = p.name();
    profile.room = room.into();
    crate::protocol::Participant {
        id: p.identity().to_string(),
        profile,
    }
}
fn deliver(m: &ClientMessage, id: &str, name: &str, events: &SyncSender<ServerMessage>) {
    let msg = match m {
        ClientMessage::Image { image, text } if image.valid() => ServerMessage::Image {
            sender: id.into(),
            name: name.into(),
            image: image.clone(),
            text: text.chars().take(1000).collect(),
            at_ms: now_ms(),
        },
        ClientMessage::Chat { text, loot } => ServerMessage::Chat {
            sender: id.into(),
            name: name.into(),
            text: text.chars().take(1000).collect(),
            loot: loot.clone(),
            at_ms: now_ms(),
        },
        ClientMessage::Cheers => ServerMessage::Cheers {
            sender: id.into(),
            name: name.into(),
            at_ms: now_ms(),
        },
        ClientMessage::Gesture { kind, value } if crate::protocol::gesture_valid(kind, *value) => {
            ServerMessage::Gesture {
                sender: id.into(),
                name: name.into(),
                kind: kind.clone(),
                value: *value,
                at_ms: now_ms(),
            }
        }
        _ => return,
    };
    let _ = events.try_send(msg);
}
fn deliver_guarded(
    limits: &mut HashMap<String, EventLimits>,
    message: &ClientMessage,
    id: &str,
    name: &str,
    events: &SyncSender<ServerMessage>,
    now: Instant,
) {
    if limits
        .entry(id.into())
        .or_default()
        .accept(message, now, false)
    {
        deliver(message, id, name, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sdk_event_limits_are_per_peer_and_preserve_reliable_bursts() {
        let now = Instant::now();
        let mut limits = HashMap::new();
        let (events, received) = std::sync::mpsc::sync_channel(64);
        let message = ClientMessage::Chat {
            text: "hello".into(),
            loot: None,
        };
        for _ in 0..11 {
            deliver_guarded(&mut limits, &message, "alice", "Alice", &events, now);
        }
        deliver_guarded(
            &mut limits,
            &ClientMessage::Cheers,
            "alice",
            "Alice",
            &events,
            now,
        );
        deliver_guarded(
            &mut limits,
            &ClientMessage::Cheers,
            "alice",
            "Alice",
            &events,
            now,
        );
        deliver_guarded(&mut limits, &message, "bob", "Bob", &events, now);
        let data: Vec<_> = received.try_iter().collect();
        assert_eq!(data.len(), 12);
        assert_eq!(
            data.iter()
                .filter(|m| matches!(m,ServerMessage::Chat{sender,..}if sender=="alice"))
                .count(),
            10
        );
        assert_eq!(
            data.iter()
                .filter(|m| matches!(m, ServerMessage::Cheers { .. }))
                .count(),
            1
        );
        deliver_guarded(
            &mut limits,
            &message,
            "alice",
            "Alice",
            &events,
            now + Duration::from_secs(10),
        );
        assert!(matches!(
            received.try_recv(),
            Ok(ServerMessage::Chat { .. })
        ));
    }
    #[test]
    fn bounded_profile_fragments_round_trip() {
        let input = vec![123; 48_000];
        let p = packets(&input, 7).unwrap();
        assert_eq!(p.len(), 4);
        assert!(p.iter().all(|p| p.len() <= 12_018));
        let mut all = HashMap::new();
        for part in &p[..3] {
            assert!(assemble(part, "alice", &mut all).is_none())
        }
        assert_eq!(assemble(&p[3], "alice", &mut all), Some(input));
        assert!(all.is_empty());
        assert!(packets(&vec![0; 256_001], 8).is_err());
        assert!(assemble(&p[2], "bob", &mut all).is_none());
        let image_payload = vec![42; 245_000];
        let fragments = packets(&image_payload, 9).unwrap();
        assert!(fragments.len() < 40);
        let mut complete = None;
        for fragment in fragments {
            complete = assemble(&fragment, "alice", &mut all);
        }
        assert_eq!(complete, Some(image_payload));
    }
}
