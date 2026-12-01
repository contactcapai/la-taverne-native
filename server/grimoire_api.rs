//! « Le Grimoire » routes, under /v1/grimoire. Private: a personal key
//! (`TAVERNE_GRIMOIRE_KEY`, sent as `Authorization: Bearer …`), distinct from the group code.
//! Without that key the routes answer 503 and nothing is created.
use crate::grimoire_db::Db;
use axum::{
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

/// A whole capture (2 MiB at most from the addon) or a full Auctionator realm.
pub const BODY_LIMIT: usize = 8 * 1024 * 1024;

pub struct Grimoire {
    key: Option<[u8; 32]>,
    db: Option<Mutex<Db>>,
    failures: Mutex<(u64, u32)>,
}
type Reply = Result<Json<Value>, (StatusCode, Json<Value>)>;
fn error(status: u16, code: &str) -> (StatusCode, Json<Value>) {
    (
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(json!({"error": code})),
    )
}
fn rejected(status: u16, message: String) -> (StatusCode, Json<Value>) {
    (
        StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST),
        Json(json!({"error": "GRIMOIRE_REJECTED", "message": message})),
    )
}
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Grimoire {
    /// The database is opened only when a key of 32 characters or more is configured.
    pub fn from_env(state_file: &std::path::Path) -> Result<Self, String> {
        let key = std::env::var("TAVERNE_GRIMOIRE_KEY").unwrap_or_default();
        if key.is_empty() {
            return Ok(Self::disabled());
        }
        if key.len() < 32 {
            return Err("TAVERNE_GRIMOIRE_KEY : 32 caractères au moins".into());
        }
        let path = state_file.with_extension("grimoire.sqlite");
        Ok(Self::with(&key, Db::open(&path)?))
    }
    pub fn disabled() -> Self {
        Self { key: None, db: None, failures: Mutex::new((0, 0)) }
    }
    pub fn with(key: &str, db: Db) -> Self {
        Self { key: Some(Sha256::digest(key.as_bytes()).into()), db: Some(Mutex::new(db)), failures: Mutex::new((0, 0)) }
    }
    pub fn enabled(&self) -> bool {
        self.db.is_some()
    }
    fn check(&self, headers: &HeaderMap) -> Result<(), (StatusCode, Json<Value>)> {
        let Some(expected) = &self.key else { return Err(error(503, "GRIMOIRE_DISABLED")) };
        let minute = (now() / 60) as u64;
        let mut failures = self.failures.lock().map_err(|_| error(500, "INTERNAL_ERROR"))?;
        if failures.0 != minute {
            *failures = (minute, 0);
        }
        if failures.1 >= 10 {
            return Err(error(429, "RATE_LIMITED"));
        }
        let given = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .filter(|v| v.len() <= 256)
            .unwrap_or("");
        let hashed: [u8; 32] = Sha256::digest(given.as_bytes()).into();
        if expected.iter().zip(hashed).fold(0u8, |n, (a, b)| n | (a ^ b)) != 0 {
            failures.1 += 1;
            return Err(error(401, "UNAUTHORIZED"));
        }
        Ok(())
    }
    /// SQLite is synchronous: run it off the async workers.
    async fn run<T: Send + 'static>(
        self: &Arc<Self>,
        job: impl FnOnce(&mut Db) -> Result<T, String> + Send + 'static,
    ) -> Result<T, (StatusCode, Json<Value>)> {
        let me = self.clone();
        tokio::task::spawn_blocking(move || {
            let db = me.db.as_ref().ok_or_else(|| error(503, "GRIMOIRE_DISABLED"))?;
            let mut db = db.lock().map_err(|_| error(500, "INTERNAL_ERROR"))?;
            job(&mut db).map_err(|m| rejected(400, m))
        })
        .await
        .map_err(|_| error(500, "INTERNAL_ERROR"))?
    }
}

async fn snapshot(State(g): State<Arc<Grimoire>>, headers: HeaderMap, Json(body): Json<Value>) -> Reply {
    g.check(&headers)?;
    Ok(Json(g.run(move |db| db.record_snapshot(&body, now())).await?))
}
async fn prices(State(g): State<Arc<Grimoire>>, headers: HeaderMap, Json(body): Json<Value>) -> Reply {
    g.check(&headers)?;
    let count = g.run(move |db| db.record_prices(&body, now())).await?;
    Ok(Json(json!({"prices": count})))
}
async fn knowledge(State(g): State<Arc<Grimoire>>, headers: HeaderMap, Json(body): Json<Value>) -> Reply {
    g.check(&headers)?;
    let count = g.run(move |db| db.ingest(&body, now())).await?;
    Ok(Json(json!({"rows": count})))
}
async fn state(State(g): State<Arc<Grimoire>>, headers: HeaderMap, Path(who): Path<String>) -> Reply {
    g.check(&headers)?;
    if who.is_empty() || who.len() > 120 {
        return Err(error(400, "INVALID_CHARACTER"));
    }
    match g.run(move |db| db.state(&who)).await? {
        Some(state) => Ok(Json(state)),
        None => Err(error(404, "UNKNOWN_CHARACTER")),
    }
}
/// Personal Polestar guide (`type=gear`, `spec=protection` by default): `{import, steps, guide}`.
async fn polestar(
    State(g): State<Arc<Grimoire>>,
    headers: HeaderMap,
    Path(who): Path<String>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Reply {
    g.check(&headers)?;
    if who.is_empty() || who.len() > 120 {
        return Err(error(400, "INVALID_CHARACTER"));
    }
    if query.get("type").is_some_and(|t| t != "gear") {
        return Err(rejected(400, "Seul le plan d'équipement (type=gear) existe pour l'instant.".into()));
    }
    let spec = query.get("spec").cloned().unwrap_or_else(|| "protection".into());
    if spec.len() > 40 || !spec.chars().all(|c| c.is_ascii_lowercase()) {
        return Err(error(400, "INVALID_SPEC"));
    }
    match g.run(move |db| crate::grimoire_guide::gear_guide(db, &who, &spec, now())).await? {
        Some(guide) => Ok(Json(guide)),
        None => Err(error(404, "UNKNOWN_CHARACTER")),
    }
}
async fn counts(State(g): State<Arc<Grimoire>>, headers: HeaderMap) -> Reply {
    g.check(&headers)?;
    Ok(Json(g.run(|db| db.counts()).await?))
}

pub fn routes(grimoire: Arc<Grimoire>) -> Router {
    Router::new()
        .route("/v1/grimoire/snapshot", post(snapshot).layer(DefaultBodyLimit::max(BODY_LIMIT)))
        .route("/v1/grimoire/prices", post(prices).layer(DefaultBodyLimit::max(BODY_LIMIT)))
        .route("/v1/grimoire/knowledge", post(knowledge).layer(DefaultBodyLimit::max(BODY_LIMIT)))
        .route("/v1/grimoire/state/{character}", get(state))
        .route("/v1/grimoire/polestar/{character}", get(polestar))
        .route("/v1/grimoire/counts", get(counts))
        .with_state(grimoire)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn headers(value: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("authorization", value.parse().unwrap());
        h
    }
    #[test]
    fn grimoire_key_is_required_and_failures_are_limited() {
        let key = "k".repeat(40);
        let g = Grimoire::with(&key, Db::memory().unwrap());
        assert!(g.check(&headers(&format!("Bearer {key}"))).is_ok());
        assert_eq!(g.check(&headers("Bearer wrong")).unwrap_err().0, StatusCode::UNAUTHORIZED);
        assert_eq!(g.check(&HeaderMap::new()).unwrap_err().0, StatusCode::UNAUTHORIZED);
        for _ in 0..10 {
            let _ = g.check(&headers("Bearer wrong"));
        }
        assert_eq!(g.check(&headers(&format!("Bearer {key}"))).unwrap_err().0, StatusCode::TOO_MANY_REQUESTS);
        let off = Grimoire::disabled();
        assert!(!off.enabled());
        assert_eq!(off.check(&headers(&format!("Bearer {key}"))).unwrap_err().0, StatusCode::SERVICE_UNAVAILABLE);
    }
    #[tokio::test]
    async fn grimoire_handlers_store_and_return_the_state() {
        let key = "k".repeat(40);
        let g = Arc::new(Grimoire::with(&key, Db::memory().unwrap()));
        let auth = headers(&format!("Bearer {key}"));
        let capture = json!({"capturedAt": now() - 60, "guid": "Player-1-ABC", "name": "Groki", "realm": "Schlingue",
            "bags": [{"id": 2}]});
        let Json(stored) = snapshot(State(g.clone()), auth.clone(), Json(capture)).await.unwrap();
        assert_eq!(stored["character"], "groki");
        let Json(s) = state(State(g.clone()), auth.clone(), Path("groki".into())).await.unwrap();
        assert_eq!(s["sections"]["bags"]["data"][0]["id"], 2);
        assert_eq!(state(State(g.clone()), auth.clone(), Path("x".into())).await.unwrap_err().0, StatusCode::NOT_FOUND);
        let bad = snapshot(State(g.clone()), auth.clone(), Json(json!({"name": "x"}))).await.unwrap_err();
        assert_eq!(bad.0, StatusCode::BAD_REQUEST);
        let Json(c) = counts(State(g), auth).await.unwrap();
        assert_eq!(c["characters"], 1);
    }
}
