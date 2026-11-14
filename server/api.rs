//! Isolated admission API. A separate LiveKit media instance remains required.
use crate::jukebox_api::MusicService;
use crate::{characters_api::CharacterService, protocol::*};
use axum::{
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use livekit_api::{
    access_token::{AccessToken, VideoGrants},
    services::room::{CreateRoomOptions, RoomClient},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Mutex;
const ROOMS: [&str; 2] = ["native-taverne", "native-donjon"];
#[derive(Clone, Serialize, Deserialize)]
struct Reservation {
    identity: String,
    room: String,
    until: u64,
}
struct Admission {
    rows: Vec<Reservation>,
    minute: u64,
    requests: u32,
    failures: u32,
}
struct App {
    calendar: Mutex<crate::adventures::Calendar>,
    calendar_file: PathBuf,
    rooms: RoomClient,
    admission: Mutex<Admission>,
    code: [u8; 32],
    api_key: String,
    secret: String,
    public_url: String,
    state_file: PathBuf,
    characters: CharacterService,
    music: MusicService,
}
type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;
async fn calendar(State(app): State<Arc<App>>, Json(body): Json<Value>) -> ApiResult {
    app.authenticate(&body).await?;
    let action: crate::adventures::Action = serde_json::from_value(body["action"].clone())
        .map_err(|_| error(400, "INVALID_CALENDAR_ACTION"))?;
    let mut current = app.calendar.lock().await;
    if !matches!(action, crate::adventures::Action::List) {
        let mut next = current.clone();
        next.apply(
            body["token"].as_str().unwrap_or(""),
            body["player"].as_str().unwrap_or(""),
            action,
            (now_ms() / 1000) as i64,
        )
        .map_err(|message| (StatusCode::CONFLICT, Json(json!({"error":message}))))?;
        next.save(&app.calendar_file)
            .map_err(|_| error(503, "CALENDAR_SAVE_FAILED"))?;
        *current = next;
    }
    Ok(Json(
        serde_json::to_value(&*current).map_err(|_| error(500, "CALENDAR_ERROR"))?,
    ))
}
fn error(status: u16, code: &str) -> (StatusCode, Json<Value>) {
    (
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(json!({"error":code})),
    )
}
fn hash(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}
fn authorized(expected: &[u8; 32], provided: &str) -> bool {
    let given = hash(provided);
    expected
        .iter()
        .zip(given)
        .fold(0u8, |n, (a, b)| n | (a ^ b))
        == 0
}
fn room_name(value: &str) -> Option<&'static str> {
    match value {
        "taverne" => Some(ROOMS[0]),
        "donjon" => Some(ROOMS[1]),
        _ => None,
    }
}
impl App {
    async fn authenticate(&self, body: &Value) -> Result<(), (StatusCode, Json<Value>)> {
        let mut a = self.admission.lock().await;
        let minute = now_ms() / 60_000;
        if a.minute != minute {
            a.minute = minute;
            a.requests = 0;
            a.failures = 0
        }
        a.requests += 1;
        if a.requests > 60 || a.failures >= 20 {
            return Err(error(429, "RATE_LIMITED"));
        }
        if !body["code"]
            .as_str()
            .is_some_and(|v| v.len() <= 256 && authorized(&self.code, v))
        {
            a.failures += 1;
            return Err(error(401, "INVALID_CODE"));
        }
        Ok(())
    }
    fn save(&self, rows: &[Reservation]) -> Result<(), String> {
        let bytes = serde_json::to_vec(rows).map_err(|e| e.to_string())?;
        let tmp = self.state_file.with_extension("tmp");
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(tmp, &self.state_file).map_err(|e| e.to_string())
    }
    async fn refresh(&self, a: &mut Admission, reconcile: bool) -> Result<usize, String> {
        let rooms = self
            .rooms
            .list_rooms(ROOMS.iter().map(|s| s.to_string()).collect())
            .await
            .map_err(|_| "Média indisponible")?;
        let mut people = Vec::new();
        for room in rooms {
            for person in self
                .rooms
                .list_participants(&room.name)
                .await
                .map_err(|_| "Média indisponible")?
            {
                people.push((person.identity, room.name.clone()));
            }
        }
        let now = now_ms();
        for row in &mut a.rows {
            if people
                .iter()
                .any(|(id, r)| id == &row.identity && r == &row.room)
            {
                row.until = now + 70_000
            }
        }
        a.rows.retain(|r| r.until > now);
        if reconcile {
            let mut allowed = 0;
            for (id, room) in &people {
                if a.rows.iter().any(|r| &r.identity == id && &r.room == room) && allowed < CAPACITY
                {
                    allowed += 1
                } else {
                    self.rooms
                        .remove_participant(room, id)
                        .await
                        .map_err(|_| "Réconciliation indisponible")?;
                }
            }
        }
        let pending = a
            .rows
            .iter()
            .filter(|r| {
                !people
                    .iter()
                    .any(|(id, room)| id == &r.identity && room == &r.room)
            })
            .count();
        self.save(&a.rows)?;
        Ok(people.len() + pending)
    }
}
async fn health() -> Json<Value> {
    Json(json!({"ok":true,"service":"la-taverne-native-api"}))
}
async fn ready(State(app): State<Arc<App>>) -> ApiResult {
    app.rooms
        .list_rooms(ROOMS.iter().map(|s| s.to_string()).collect())
        .await
        .map_err(|_| error(503, "MEDIA_UNAVAILABLE"))?;
    Ok(Json(json!({"ok":true})))
}
async fn join(State(app): State<Arc<App>>, Json(body): Json<Value>) -> ApiResult {
    app.authenticate(&body).await?;
    let room = body["room"]
        .as_str()
        .and_then(room_name)
        .ok_or_else(|| error(400, "INVALID_ROOM"))?;
    let p = Profile {
        name: body["name"].as_str().unwrap_or("Aventurier").into(),
        room: body["room"].as_str().unwrap().into(),
        race: body["race"].as_str().unwrap_or("").into(),
        class_name: body["className"].as_str().unwrap_or("").into(),
        mode: body["mode"].as_str().unwrap_or("normal").into(),
        player_id: body["playerId"].as_str().unwrap_or("").into(),
        ..Default::default()
    };
    if !p.validate()
        || p.name.chars().count() > 32
        || !["normal", "immersive", "comic"].contains(&p.mode.as_str())
    {
        return Err(error(400, "INVALID_PROFILE"));
    }
    let mut admission = app.admission.lock().await;
    let count = app
        .refresh(&mut admission, false)
        .await
        .map_err(|_| error(503, "MEDIA_UNAVAILABLE"))?;
    if count >= CAPACITY {
        return Err(error(409, "GROUP_FULL"));
    }
    app.rooms
        .create_room(
            room,
            CreateRoomOptions {
                max_participants: CAPACITY as u32,
                empty_timeout: 300,
                departure_timeout: 30,
                ..Default::default()
            },
        )
        .await
        .map_err(|_| error(503, "MEDIA_UNAVAILABLE"))?;
    let identity = uuid::Uuid::new_v4().to_string();
    let metadata = serde_json::to_string(&p).map_err(|_| error(500, "INTERNAL_ERROR"))?;
    let token = AccessToken::with_api_key(&app.api_key, &app.secret)
        .with_identity(&identity)
        .with_name(&p.name)
        .with_metadata(&metadata)
        .with_ttl(Duration::from_secs(60))
        .with_grants(VideoGrants {
            room_join: true,
            room: room.into(),
            can_publish: Some(true),
            can_subscribe: Some(true),
            can_publish_data: Some(true),
            can_publish_sources: vec!["microphone".into(), "screen_share_audio".into()],
            can_update_own_metadata: Some(true),
            ..Default::default()
        })
        .to_jwt()
        .map_err(|_| error(500, "INTERNAL_ERROR"))?;
    admission.rows.push(Reservation {
        identity: identity.clone(),
        room: room.into(),
        until: now_ms() + 70_000,
    });
    app.save(&admission.rows)
        .map_err(|_| error(503, "STATE_UNAVAILABLE"))?;
    Ok(Json(
        json!({"identity":identity,"token":token,"url":app.public_url,"room":p.room,"expiresIn":60}),
    ))
}
async fn character(State(app): State<Arc<App>>, Json(body): Json<Value>) -> ApiResult {
    app.authenticate(&body).await?;
    let first = body["firstName"].as_str().unwrap_or("");
    let surname = body["surname"].as_str().unwrap_or("");
    app.characters
        .lookup(
            first,
            surname,
            body["section"].as_str(),
            body["id"].as_u64(),
        )
        .await
        .map(Json)
        .map_err(|e| error(e.status, e.code))
}
async fn music_search(State(app): State<Arc<App>>, Json(body): Json<Value>) -> ApiResult {
    app.authenticate(&body).await?;
    let query = body["query"]
        .as_str()
        .ok_or_else(|| error(400, "INVALID_MUSIC_QUERY"))?;
    app.music
        .search(query)
        .await
        .map(Json)
        .map_err(|e| error(e.status, e.code))
}
async fn music_audio(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Result<axum::response::Response, (StatusCode, Json<Value>)> {
    app.authenticate(&body).await?;
    let id = body["id"]
        .as_str()
        .ok_or_else(|| error(400, "INVALID_MUSIC_ID"))?;
    let bytes = tokio::time::timeout(Duration::from_secs(180), app.music.audio(id))
        .await
        .map_err(|_| error(504, "MUSIC_TIMEOUT"))?
        .map_err(|e| error(e.status, e.code))?;
    Ok((
        [
            ("Content-Type", "audio/wav"),
            ("Cache-Control", "no-store"),
            ("X-Content-Type-Options", "nosniff"),
        ],
        bytes,
    )
        .into_response())
}
async fn music_stream(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Result<axum::response::Response, (StatusCode, Json<Value>)> {
    app.authenticate(&body).await?;
    let id = body["id"]
        .as_str()
        .ok_or_else(|| error(400, "INVALID_MUSIC_ID"))?;
    let position = body
        .get("positionMs")
        .map(|v| {
            v.as_u64()
                .ok_or_else(|| error(400, "INVALID_MUSIC_POSITION"))
        })
        .transpose()?
        .unwrap_or(0);
    let receiver = tokio::time::timeout(Duration::from_secs(45), app.music.stream(id, position))
        .await
        .map_err(|_| error(504, "MUSIC_TIMEOUT"))?
        .map_err(|e| error(e.status, e.code))?;
    let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|chunk| (chunk, receiver))
    });
    axum::response::Response::builder()
        .header("Content-Type", "application/octet-stream")
        .header("X-Taverne-Audio-Format", "pcm_s16le_48000_2")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(axum::body::Body::from_stream(stream))
        .map_err(|_| error(500, "INTERNAL_ERROR"))
}
pub async fn run() -> Result<(), String> {
    let env = |key: &str| std::env::var(key).map_err(|_| format!("Configuration {key} manquante"));
    let api_key = env("LIVEKIT_API_KEY")?;
    let secret = env("LIVEKIT_API_SECRET")?;
    let code = env("TAVERNE_GROUP_CODE")?;
    if secret.len() < 32 || code.len() < 24 {
        return Err(
            "Secret LiveKit >=32 caractères et code de groupe >=24 caractères requis".into(),
        );
    }
    let public_url = env("LIVEKIT_PUBLIC_URL")?;
    let u = reqwest::Url::parse(&public_url).map_err(|_| "LIVEKIT_PUBLIC_URL invalide")?;
    if u.scheme() != "wss"
        && !(u.scheme() == "ws"
            && u.host_str()
                .is_some_and(|h| ["127.0.0.1", "localhost"].contains(&h)))
    {
        return Err("WSS requis hors local".into());
    }
    let internal = env("LIVEKIT_INTERNAL_URL")?;
    let state_file = PathBuf::from(
        std::env::var("TAVERNE_STATE_FILE").unwrap_or_else(|_| "native-admission.json".into()),
    );
    let rows: Vec<Reservation> = match std::fs::read(&state_file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| "État d'admission invalide")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.to_string()),
    };
    if rows.len() > CAPACITY || rows.iter().any(|r| !ROOMS.contains(&r.room.as_str())) {
        return Err("État d'admission invalide".into());
    }
    let calendar_file = state_file.with_extension("calendar.json");
    let calendar_state = crate::adventures::Calendar::load(&calendar_file)?;
    let app = Arc::new(App {
        calendar: Mutex::new(calendar_state),
        calendar_file,
        rooms: RoomClient::with_api_key(&internal, &api_key, &secret)
            .with_request_timeout(Duration::from_secs(3)),
        admission: Mutex::new(Admission {
            rows,
            minute: 0,
            requests: 0,
            failures: 0,
        }),
        code: hash(&code),
        api_key,
        secret,
        public_url,
        state_file,
        characters: CharacterService::from_env(),
        music: MusicService::from_env(),
    });
    let bind = std::env::var("TAVERNE_API_BIND").unwrap_or_else(|_| "127.0.0.1:8791".into());
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .map_err(|e| e.to_string())?;
    if !listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .ip()
        .is_loopback()
    {
        return Err(
            "API HTTP réservée au loopback ; ajouter un reverse proxy HTTPS pour l'instance isolée"
                .into(),
        );
    }
    let guard = app.clone();
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(Duration::from_secs(10));
        loop {
            timer.tick().await;
            let mut a = guard.admission.lock().await;
            if guard.refresh(&mut a, true).await.is_err() {
                eprintln!("Réconciliation média indisponible");
            }
        }
    });
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/v1/join", post(join))
        .route("/v1/character", post(character))
        .route("/v1/calendar", post(calendar))
        .route("/v1/music/search", post(music_search))
        .route("/v1/music/audio", post(music_audio))
        .route("/v1/music/stream", post(music_stream))
        .layer(DefaultBodyLimit::max(4096))
        .with_state(app);
    println!("API Rust isolée sur {bind}; salons native-taverne / native-donjon");
    axum::serve(listener, routes)
        .await
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn calendar_auth_persistence_and_concurrent_last_slot() {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("server/runtime/addon-check")
            .join(format!("taverne-calendar-{}.json", uuid::Uuid::new_v4()));
        let app = Arc::new(App {
            calendar: Mutex::new(crate::adventures::Calendar::default()),
            calendar_file: file.clone(),
            rooms: RoomClient::with_api_key("http://127.0.0.1:1", "test", "test"),
            admission: Mutex::new(Admission {
                rows: vec![],
                minute: 0,
                requests: 0,
                failures: 0,
            }),
            code: hash("test-group"),
            api_key: "test".into(),
            secret: "test".into(),
            public_url: "ws://127.0.0.1:1".into(),
            state_file: file.with_extension("unused"),
            characters: CharacterService::new(String::new(), String::new()),
            music: MusicService::from_env(),
        });
        assert!(calendar(
            State(app.clone()),
            Json(json!({"code":"wrong","action":{"kind":"list"}}))
        )
        .await
        .is_err());
        let owner = uuid::Uuid::new_v4().to_string();
        calendar(State(app.clone()),Json(json!({"code":"test-group","token":owner,"player":"Test","action":{"kind":"create","dungeon":"Test","starts":now_ms()/1000+3600,"notes":""}}))).await.unwrap();
        let id = app.calendar.lock().await.events[0].id.clone();
        let body = |token: String| {
            Json(
                json!({"code":"test-group","token":token,"player":"Test","action":{"kind":"join","id":id,"revision":1,"character":"Reroll","guid":"Player-test","level":30,"role":"Tank"}}),
            )
        };
        let (a, b) = tokio::join!(
            calendar(State(app.clone()), body(uuid::Uuid::new_v4().to_string())),
            calendar(State(app.clone()), body(uuid::Uuid::new_v4().to_string()))
        );
        assert_ne!(a.is_ok(), b.is_ok());
        let saved = crate::adventures::Calendar::load(&file).unwrap();
        assert_eq!(saved.events[0].signups.len(), 1);
        assert!(calendar(State(app.clone()),Json(json!({"code":"test-group","token":uuid::Uuid::new_v4().to_string(),"player":"Test","action":{"kind":"cancel","id":id,"revision":2}}))).await.is_err());
        assert!(!app.calendar.lock().await.events[0].cancelled);
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn code_and_room_validation() {
        assert!(authorized(&hash("secret"), "secret"));
        assert!(!authorized(&hash("secret"), "wrong"));
        assert_eq!(room_name("taverne"), Some("native-taverne"));
        assert_eq!(room_name("other"), None);
    }
}
