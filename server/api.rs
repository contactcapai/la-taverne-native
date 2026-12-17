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
    announcer: crate::announce::Announcer,
    group: Mutex<crate::group::Group>,
    group_file: PathBuf,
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
/// Talent trees of a class, for the group: the file prepared from ForeverDB.net with
/// `grimoire talents` and placed beside the state (`<state>.codex/talents-<class>.json`).
/// The server only reads it: it never calls ForeverDB itself and holds no key for it.
async fn codex_talents(State(app): State<Arc<App>>, Json(body): Json<Value>) -> ApiResult {
    app.authenticate(&body).await?;
    let class = body["class"]
        .as_str()
        .and_then(|c| crate::protocol::CODEX_CLASSES.iter().find(|known| **known == c))
        .ok_or_else(|| error(400, "UNKNOWN_CLASS"))?;
    let file = app.state_file.with_extension("codex").join(format!("talents-{class}.json"));
    let bytes = tokio::fs::read(&file).await.map_err(|_| error(404, "CODEX_MISSING"))?;
    serde_json::from_slice(&bytes).map(Json).map_err(|_| error(503, "CODEX_UNREADABLE"))
}
async fn calendar(State(app): State<Arc<App>>, Json(body): Json<Value>) -> ApiResult {
    app.authenticate(&body).await?;
    let action: crate::adventures::Action = serde_json::from_value(body["action"].clone())
        .map_err(|_| error(400, "INVALID_CALENDAR_ACTION"))?;
    let mut current = app.calendar.lock().await;
    if !matches!(action, crate::adventures::Action::List) {
        let cancelling = match &action {
            crate::adventures::Action::Cancel { id, .. } => Some(id.clone()),
            _ => None,
        };
        let creating = matches!(action, crate::adventures::Action::Create { .. });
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
        // Announce only what is now saved; a failed announcement never undoes the change.
        if creating {
            if let Some(outing) = next
                .events
                .iter()
                .find(|e| !current.events.iter().any(|old| old.id == e.id))
            {
                app.announcer.post(crate::announce::created(outing));
            }
        } else if let Some(outing) = cancelling
            .and_then(|id| next.events.iter().find(|e| e.id == id && e.cancelled))
        {
            app.announcer.post(crate::announce::cancelled(outing));
        }
        *current = next;
    }
    // A client that does not say it understands group sizes (0.7 and earlier) gets the view its
    // validation accepts: outings of 5, counted sign-ups only.
    let knows = |feature: &str| {
        body["features"]
            .as_array()
            .is_some_and(|f| f.iter().any(|x| x.as_str() == Some(feature)))
    };
    // « Je ne viens pas » (1.2) : seuls les clients qui l'annoncent reçoivent ces réponses.
    let view = if !knows(crate::adventures::FEATURE) {
        current.legacy_view()
    } else if knows(crate::adventures::FEATURE_DECLINE) {
        current.clone()
    } else {
        current.without_declined()
    };
    Ok(Json(
        serde_json::to_value(&view).map_err(|_| error(500, "CALENDAR_ERROR"))?,
    ))
}
/// Largest accepted body for the group route; every other route keeps the 4 096-byte limit.
const GROUP_BODY_LIMIT: usize = 512 * 1024;
async fn group(State(app): State<Arc<App>>, Json(body): Json<Value>) -> ApiResult {
    app.authenticate(&body).await?;
    let action: crate::group::Action = serde_json::from_value(body["action"].clone())
        .map_err(|_| error(400, "INVALID_GROUP_ACTION"))?;
    let known = match &action {
        crate::group::Action::List { known } => *known,
        _ => 0,
    };
    let mut current = app.group.lock().await;
    let mut next = current.clone();
    let changed = next
        .apply(
            body["token"].as_str().unwrap_or(""),
            body["player"].as_str().unwrap_or(""),
            action,
            (now_ms() / 1000) as i64,
        )
        .map_err(|message| (StatusCode::CONFLICT, Json(json!({"error":message}))))?;
    if changed {
        next.save(&app.group_file)
            .map_err(|_| error(503, "GROUP_SAVE_FAILED"))?;
        *current = next;
    }
    Ok(Json(current.view(known)))
}
fn routes(app: Arc<App>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/v1/join", post(join))
        .route("/v1/presence", post(presence))
        .route("/v1/character", post(character))
        .route("/v1/calendar", post(calendar))
        .route("/v1/codex/talents", post(codex_talents))
        .route(
            "/v1/group",
            post(group).layer(DefaultBodyLimit::max(GROUP_BODY_LIMIT)),
        )
        .route("/v1/music/search", post(music_search))
        .route("/v1/music/audio", post(music_audio))
        .route("/v1/music/stream", post(music_stream))
        .layer(DefaultBodyLimit::max(4096))
        .with_state(app)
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
fn presence_text(value: &str, max: usize) -> String {
    value
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}
/// What the group may know about someone in a room: a name, a race, a class. A participant
/// can rewrite its own metadata, so everything is bounded and cleaned here.
fn presence_person(name: &str, metadata: &str) -> Option<Value> {
    let name = presence_text(name, 32);
    if name.is_empty() {
        return None;
    }
    let profile: Value = serde_json::from_str(metadata).unwrap_or(Value::Null);
    let field = |key: &str| presence_text(profile[key].as_str().unwrap_or(""), 64);
    Some(json!({"name": name, "race": field("race"), "className": field("class_name")}))
}
/// Who is in each room, for someone who holds the group code but has not joined the voice.
async fn presence(State(app): State<Arc<App>>, Json(body): Json<Value>) -> ApiResult {
    app.authenticate(&body).await?;
    let existing = app
        .rooms
        .list_rooms(ROOMS.iter().map(|s| s.to_string()).collect())
        .await
        .map_err(|_| error(503, "MEDIA_UNAVAILABLE"))?;
    let mut rooms = Vec::new();
    for (key, room) in [("taverne", ROOMS[0]), ("donjon", ROOMS[1])] {
        let mut people = Vec::new();
        if existing.iter().any(|r| r.name == room) {
            for person in app
                .rooms
                .list_participants(room)
                .await
                .map_err(|_| error(503, "MEDIA_UNAVAILABLE"))?
                .into_iter()
                .take(CAPACITY)
            {
                people.extend(presence_person(&person.name, &person.metadata));
            }
        }
        rooms.push(json!({"room": key, "people": people}));
    }
    Ok(Json(json!({ "rooms": rooms })))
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
            can_publish_sources: vec![
                "microphone".into(),
                "screen_share_audio".into(),
                "screen_share".into(),
            ],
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
    let group_file = state_file.with_extension("group.json");
    let stamp = (now_ms() / 1000).to_string();
    let (group_state, note) = crate::group::Group::load_or_set_aside(&group_file, &stamp)?;
    if let Some(note) = note {
        eprintln!("{note}");
    }
    // Grimoire: private knowledge base, active only with TAVERNE_GRIMOIRE_KEY.
    let grimoire = Arc::new(crate::grimoire_api::Grimoire::from_env(&state_file)?);
    if grimoire.enabled() {
        println!("Grimoire actif : {}", state_file.with_extension("grimoire.sqlite").display());
    }
    let app = Arc::new(App {
        calendar: Mutex::new(calendar_state),
        calendar_file,
        announcer: crate::announce::Announcer::from_env()?,
        group: Mutex::new(group_state),
        group_file,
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
    if app.announcer.enabled() {
        let calendar = app.clone();
        tokio::spawn(async move {
            let mut fired = std::collections::BTreeSet::new();
            let mut timer = tokio::time::interval(Duration::from_secs(60));
            loop {
                timer.tick().await;
                let due = {
                    let current = calendar.calendar.lock().await;
                    crate::announce::due(&current, (now_ms() / 1000) as i64, &mut fired)
                };
                for outing in due {
                    calendar
                        .announcer
                        .post(crate::announce::reminder(&outing));
                }
            }
        });
        println!("Annonces Discord du calendrier activées");
    }
    let routes = routes(app).merge(crate::grimoire_api::routes(grimoire));
    println!("API Rust isolée sur {bind}; salons native-taverne / native-donjon");
    axum::serve(listener, routes)
        .await
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn test_app(file: &PathBuf) -> Arc<App> {
        Arc::new(App {
            calendar: Mutex::new(crate::adventures::Calendar::default()),
            calendar_file: file.clone(),
            announcer: crate::announce::Announcer::disabled(),
            group: Mutex::new(crate::group::Group::default()),
            group_file: file.with_extension("group.json"),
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
        })
    }
    #[tokio::test]
    async fn codex_talents_need_the_group_code_a_known_class_and_a_prepared_file() {
        let file = test_file(&format!("codex-{}.json", uuid::Uuid::new_v4()));
        let app = test_app(&file);
        let ask = |code: &str, class: &str| codex_talents(State(app.clone()), Json(json!({"code":code,"class":class})));
        assert_eq!(ask("wrong", "paladin").await.unwrap_err().0, StatusCode::UNAUTHORIZED);
        // Only the nine class names: nothing else can name a file.
        assert_eq!(ask("test-group", "../paladin").await.unwrap_err().0, StatusCode::BAD_REQUEST);
        assert_eq!(ask("test-group", "paladin").await.unwrap_err().0, StatusCode::NOT_FOUND);
        let folder = app.state_file.with_extension("codex");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("talents-paladin.json"), br#"{"class":"paladin","trees":[]}"#).unwrap();
        assert_eq!(ask("test-group", "paladin").await.unwrap().0["class"], "paladin");
        let _ = std::fs::remove_dir_all(folder);
    }
    #[tokio::test]
    async fn presence_needs_the_group_code_and_shows_only_bounded_identity() {
        let app = test_app(&test_file("presence.json"));
        // The code is checked before the media server is asked anything.
        let refused = presence(State(app.clone()), Json(json!({"code":"wrong"})))
            .await
            .unwrap_err();
        assert_eq!(refused.0, StatusCode::UNAUTHORIZED);
        assert_eq!(
            presence_person(
                "Lunéa",
                r#"{"name":"x","race":"Tauren","class_name":"Druide","player_id":"secret","avatar":"data"}"#
            ),
            Some(json!({"name":"Lunéa","race":"Tauren","className":"Druide"}))
        );
        // A participant may rewrite its own metadata: nothing unbounded or unreadable goes out.
        let long = "x".repeat(500);
        let hostile = format!(r#"{{"race":"{long}","class_name":"a{}b"}}"#, '\u{202e}');
        let person = presence_person(&long, &hostile).unwrap();
        assert_eq!(person["name"].as_str().unwrap().len(), 32);
        assert_eq!(person["race"].as_str().unwrap().len(), 64);
        assert_eq!(person["className"], "ab");
        assert_eq!(presence_person("  ", "{}"), None);
        assert_eq!(
            presence_person("Groki", "pas du json"),
            Some(json!({"name":"Groki","race":"","className":""}))
        );
    }
    fn test_file(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("taverne-api-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        folder.join(format!("{name}.json"))
    }
    /// Through a real listener, so that the body limits of the router are the ones exercised.
    #[tokio::test]
    async fn group_route_end_to_end_with_its_own_body_limit() {
        let file = test_file("admission");
        let app = test_app(&file);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, routes(app)).await.unwrap();
        });
        let http = reqwest::Client::new();
        let url = format!("http://{address}/v1/group");
        let now = (now_ms() / 1000) as i64;
        let character = |key: &str, recipes: u64| {
            json!({"key":key,"name":"Groki","realm":"Forever","level":30,"race":"Orc",
                "class_name":"Chaman","faction":"Horde","captured_at":now-60,"main":true,
                "professions":[{"name":"Joaillerie","rank":120,"max_rank":150}],
                "recipes":(1..=recipes).map(|id| json!({"id":id,"name":format!("Recette {id}"),
                    "profession":"Joaillerie","item_id":1000+id,"captured_at":now-60})).collect::<Vec<_>>()})
        };
        let call = |token: &str, player: &str, action: Value| {
            http.post(&url)
                .json(&json!({"code":"test-group","token":token,"player":player,"action":action}))
                .send()
        };
        let (a, b) = (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string());
        // Wrong code: refused before anything is read.
        let refused = http
            .post(&url)
            .json(&json!({"code":"wrong","token":a,"player":"Brice","action":{"kind":"list"}}))
            .send()
            .await
            .unwrap();
        assert_eq!(refused.status(), 401);
        // A full-size entry (8 characters, 500 recipes each, far above 4 096 bytes) is accepted.
        let big: Vec<Value> = (0..8).map(|i| character(&format!("c{i}"), 500)).collect();
        let body = json!({"kind":"publish","characters":big});
        assert!(serde_json::to_vec(&body).unwrap().len() > 100_000);
        let published = call(&a, "Brice", body).await.unwrap();
        assert_eq!(published.status(), 200);
        let group: Value = published.json().await.unwrap();
        assert_eq!(group["members"][0]["characters"].as_array().unwrap().len(), 8);
        let revision = group["revision"].as_u64().unwrap();
        // Two members publishing at the same time both land.
        let c = uuid::Uuid::new_v4().to_string();
        let (rb, rc) = tokio::join!(
            call(&b, "Ami", json!({"kind":"publish","characters":[character("b1", 2)]})),
            call(&c, "Autre", json!({"kind":"publish","characters":[character("c1", 2)]}))
        );
        assert!(rb.unwrap().status().is_success() && rc.unwrap().status().is_success());
        // Listing: brief when nothing changed since the known revision, full otherwise.
        let listed: Value = call(&b, "Ami", json!({"kind":"list","known":revision}))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(listed["members"].as_array().unwrap().len(), 3);
        let latest = listed["revision"].as_u64().unwrap();
        let brief: Value = call(&b, "Ami", json!({"kind":"list","known":latest}))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(brief["unchanged"], true);
        // Too soon, invalid entry, oversized body: each is refused and nothing changes.
        let soon = call(&b, "Ami", json!({"kind":"publish","characters":[character("b1", 3)]}))
            .await
            .unwrap();
        assert_eq!(soon.status(), 409);
        let mut invalid = character("x", 1);
        invalid["level"] = json!(0);
        let stranger = uuid::Uuid::new_v4().to_string();
        let bad = call(&stranger, "Zed", json!({"kind":"publish","characters":[invalid]}))
            .await
            .unwrap();
        assert_eq!(bad.status(), 409);
        let huge = "x".repeat(GROUP_BODY_LIMIT + 1000);
        let too_big = call(&stranger, "Zed", json!({"kind":"list","padding":huge}))
            .await
            .unwrap();
        assert_eq!(too_big.status(), 413);
        // The other routes keep their small limit.
        let calendar_url = format!("http://{address}/v1/calendar");
        let padded = http
            .post(&calendar_url)
            .json(&json!({"code":"test-group","action":{"kind":"list"},"padding":"x".repeat(5000)}))
            .send()
            .await
            .unwrap();
        assert_eq!(padded.status(), 413);
        // Forgetting removes only the caller's entry, and the file on disk follows.
        let after: Value = call(&b, "Ami", json!({"kind":"forget"}))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let players: Vec<&str> = after["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["player"].as_str().unwrap())
            .collect();
        assert_eq!(players.len(), 2);
        assert!(!players.contains(&"Ami"));
        let saved = crate::group::Group::load(&file.with_extension("group.json")).unwrap();
        assert_eq!(saved.members.len(), 2);
        server.abort();
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }
    #[tokio::test]
    async fn calendar_auth_persistence_and_concurrent_last_slot() {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("server/runtime/addon-check")
            .join(format!("taverne-calendar-{}.json", uuid::Uuid::new_v4()));
        let app = test_app(&file);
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
        // A friend who still sees revision 1 takes another role at the same time: accepted.
        let other = Json(
            json!({"code":"test-group","token":uuid::Uuid::new_v4().to_string(),"player":"Ami","action":{"kind":"join","id":id,"revision":1,"character":"Autre","guid":"Player-autre","level":30,"role":"DPS"}}),
        );
        calendar(State(app.clone()), other).await.unwrap();
        assert_eq!(app.calendar.lock().await.events[0].signups.len(), 2);
        assert!(calendar(State(app.clone()),Json(json!({"code":"test-group","token":uuid::Uuid::new_v4().to_string(),"player":"Test","action":{"kind":"cancel","id":id,"revision":2}}))).await.is_err());
        assert!(!app.calendar.lock().await.events[0].cancelled);
        // A raid of 40: a 0.8 client sees it; an older one (no `features`) does not, and the
        // view it gets still passes its own validation.
        let raid = |features: Value| {
            Json(json!({"code":"test-group","token":owner,"player":"Test","features":features,
                "action":{"kind":"create","dungeon":"Onyxia","starts":now_ms()/1000+7200,"notes":"","size":40}}))
        };
        let modern = calendar(State(app.clone()), raid(json!(["groupes"]))).await.unwrap().0;
        assert_eq!(modern["events"].as_array().unwrap().len(), 2);
        let list = |features: Value| Json(json!({"code":"test-group","features":features,"action":{"kind":"list"}}));
        let old = calendar(State(app.clone()), list(Value::Null)).await.unwrap().0;
        let old: crate::adventures::Calendar = serde_json::from_value(old).unwrap();
        assert_eq!(old.events.len(), 1, "the raid is left out for an older client");
        old.validate().unwrap();
        let new = calendar(State(app.clone()), list(json!(["groupes"]))).await.unwrap().0;
        assert_eq!(new["events"].as_array().unwrap().len(), 2);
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
