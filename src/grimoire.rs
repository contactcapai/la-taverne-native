//! « Le Grimoire », personal archive (0.8, step 2). Off unless the player picks a folder.
//! Each new LaTaverne capture is copied there as a dated JSON file, `etat_actuel.json` keeps the
//! merged latest state, and Auctionator's prices are copied as JSON. Read-only towards the game:
//! nothing is ever written in `WTF` or `AddOns`.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};

const MAX_STATE: u64 = 64 * 1024 * 1024;
pub const STATE_FILE: &str = "etat_actuel.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// Also send each new state and the prices to the Grimoire on the group's server (private).
    #[serde(default)]
    pub send: bool,
}

/// File-name-safe folder for one character, "Groki-Schlingue".
pub fn character_folder(name: &str, realm: &str) -> String {
    let raw = format!("{name}-{realm}");
    let safe: String = raw
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(80)
        .collect();
    if !safe.chars().any(char::is_alphanumeric) {
        "personnage".into()
    } else {
        safe
    }
}

fn read_json(path: &Path) -> Option<Value> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(MAX_STATE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_STATE {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}
fn write_atomic(path: &Path, value: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes).map_err(|e| format!("{} : {e}", temporary.display()))?;
    std::fs::rename(&temporary, path).map_err(|e| format!("{} : {e}", path.display()))
}
fn captured_at(value: &Value) -> Option<i64> {
    value.get("capturedAt").and_then(Value::as_i64)
}

/// Archives one capture. Returns the dated file written, or `None` when this capture was
/// already archived. `etat_actuel.json` is merged at the same time.
pub fn record(folder: &Path, raw: &Value) -> Result<Option<PathBuf>, String> {
    let at = captured_at(raw).ok_or("Relevé sans date.")?;
    let name = raw.get("name").and_then(Value::as_str).unwrap_or("");
    let realm = raw.get("realm").and_then(Value::as_str).unwrap_or("");
    let dir = folder.join(character_folder(name, realm));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{} : {e}", dir.display()))?;
    let local = chrono::DateTime::from_timestamp(at, 0)
        .ok_or("Date de relevé invalide.")?
        .with_timezone(&chrono::Local);
    let state_path = dir.join(STATE_FILE);
    let minute = dir.join(format!("{}.json", local.format("%Y-%m-%d_%H%M")));
    // Two captures in the same minute: the second one gets its seconds.
    let second = dir.join(format!("{}.json", local.format("%Y-%m-%d_%H%M%S")));
    for path in [&minute, &second] {
        if path.exists() && read_json(path).as_ref().and_then(captured_at) == Some(at) {
            // Already archived. A state left behind (its writing failed last time) is repaired.
            if read_json(&state_path).as_ref().and_then(captured_at).is_some_and(|s| s >= at) {
                return Ok(None);
            }
            write_state(&state_path, raw, at)?;
            return Ok(Some(path.clone()));
        }
    }
    let path = if minute.exists() { second } else { minute };
    if path.exists() {
        return Ok(None);
    }
    write_atomic(&path, raw)?;
    write_state(&state_path, raw, at)?;
    Ok(Some(path))
}
fn write_state(state_path: &Path, raw: &Value, at: i64) -> Result<(), String> {
    let state = match read_json(state_path) {
        Some(old) if captured_at(&old).is_some_and(|old_at| old_at > at) => merge(raw, &old),
        Some(old) => merge(&old, raw),
        None => raw.clone(),
    };
    write_atomic(state_path, &state)
}

fn filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => true,
    }
}
fn key_of(entry: &Value, fields: &[&str]) -> Option<String> {
    let parts: Vec<String> = fields
        .iter()
        .map(|f| match entry.get(*f) {
            Some(Value::String(s)) => s.clone(),
            Some(v) if !v.is_null() => v.to_string(),
            _ => String::new(),
        })
        .collect();
    (!parts.iter().all(String::is_empty)).then(|| parts.join("\u{1f}"))
}
/// Union of two lists by key; `newer` wins on a shared key unless `keep_newest` finds the
/// older entry more recent by its own `capturedAt`.
fn union(older: &[Value], newer: &[Value], key: &dyn Fn(&Value) -> Option<String>, by_date: bool) -> Vec<Value> {
    let mut out: Vec<Value> = newer.to_vec();
    let mut index: HashMap<String, usize> = HashMap::new();
    for (i, v) in out.iter().enumerate() {
        if let Some(k) = key(v) {
            index.insert(k, i);
        }
    }
    for v in older {
        match key(v).and_then(|k| index.get(&k).copied()) {
            Some(i) => {
                let date = |x: &Value| x.get("capturedAt").and_then(Value::as_i64).unwrap_or(0);
                if by_date && date(v) > date(&out[i]) {
                    out[i] = v.clone();
                }
            }
            None => out.push(v.clone()),
        }
    }
    out
}

/// Field-by-field merge of two captures of the same character, `new` being the more recent:
/// a section missing or empty in `new` keeps its `old` value (and date); factions, recipes and
/// prices are merged entry by entry. Mirrors what the addon does, as a second safety net.
pub fn merge(old: &Value, new: &Value) -> Value {
    let (Some(o), Some(n)) = (old.as_object(), new.as_object()) else {
        return new.clone();
    };
    if o.get("guid") != n.get("guid") {
        return new.clone();
    }
    let mut out = n.clone();
    let empty = Map::new();
    let old_stamps = o.get("fieldCapturedAt").and_then(Value::as_object).unwrap_or(&empty);
    let mut stamps = n.get("fieldCapturedAt").and_then(Value::as_object).cloned().unwrap_or_default();
    for (k, ov) in o {
        if matches!(k.as_str(), "fieldCapturedAt" | "warnings" | "capturedAt" | "addonVersion") {
            continue;
        }
        if !n.get(k).is_some_and(filled) && filled(ov) {
            out.insert(k.clone(), ov.clone());
            if let Some(s) = old_stamps.get(k) {
                stamps.insert(k.clone(), s.clone());
            }
        }
    }
    let list = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    if let (Some(a), Some(b)) = (o.get("reputations"), n.get("reputations")) {
        if filled(a) && filled(b) {
            let key = |v: &Value| match v.get("id").and_then(Value::as_u64) {
                Some(id) if id > 0 => Some(id.to_string()),
                _ => key_of(v, &["name"]),
            };
            let merged = union(&list(o, "reputations"), &list(n, "reputations"), &key, true);
            out.insert("reputations".into(), Value::Array(merged));
        }
    }
    if let (Some(oe), Some(ne)) = (
        o.get("economy").and_then(Value::as_object),
        n.get("economy").and_then(Value::as_object),
    ) {
        let mut economy = ne.clone();
        let recipes = union(&list(oe, "recipes"), &list(ne, "recipes"), &|v| key_of(v, &["id"]), false);
        let prices = union(&list(oe, "prices"), &list(ne, "prices"), &|v| key_of(v, &["market", "id"]), true);
        economy.insert("recipes".into(), Value::Array(recipes));
        economy.insert("prices".into(), Value::Array(prices));
        out.insert("economy".into(), Value::Object(economy));
    }
    out.insert("fieldCapturedAt".into(), Value::Object(stamps));
    Value::Object(out)
}

/// Auctionator prices as JSON in `<folder>/auctionator/<realm key>.json`; also returns them.
pub fn write_auctionator(folder: &Path, realm: &crate::auctionator::Realm, read_at: i64) -> Result<(PathBuf, Value), String> {
    let dir = folder.join("auctionator");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{} : {e}", dir.display()))?;
    let path = dir.join(format!("{}.json", character_folder(&realm.key, "").trim_end_matches('-')));
    let value = serde_json::json!({
        "realmKey": realm.key,
        "readAt": read_at,
        "source": "Auctionator",
        // Auctionator counts days from its own day zero; "day" and "history" keys use it.
        "dayZero": "2020-01-01",
        "count": realm.items.len(),
        "items": realm.items,
        "variants": realm.variants,
    });
    write_atomic(&path, &value)?;
    Ok((path, value))
}

/// The personal key of the Grimoire base, kept next to the application's data
/// (`grimoire.key`, the file the `grimoire` tool reads too). Never shown, never saved elsewhere.
pub fn key() -> Option<String> {
    std::env::var("TAVERNE_GRIMOIRE_KEY")
        .ok()
        .or_else(|| std::fs::read_to_string(crate::model::data_dir().join("grimoire.key")).ok())
        .map(|k| k.trim().to_string())
        .filter(|k| k.len() >= 32 && k.len() <= 256)
}
/// Where and how to reach the Grimoire on the group's server.
#[derive(Clone)]
pub struct Remote {
    pub api: String,
    pub key: String,
}
impl Remote {
    fn url(&self, path: &str) -> Result<String, String> {
        let base = self.api.trim_end_matches('/');
        let parsed = reqwest::Url::parse(base).map_err(|_| "Adresse du serveur invalide.")?;
        let local = parsed.host_str().is_some_and(|h| h == "127.0.0.1" || h == "localhost");
        if parsed.scheme() != "https" && !local {
            return Err("Le Grimoire n'est joint qu'en HTTPS.".into());
        }
        Ok(format!("{base}{path}"))
    }
    /// Err((worth retrying, message)): unreachable, rate-limited or failing server.
    fn send(&self, request: reqwest::blocking::RequestBuilder) -> Result<Value, (bool, String)> {
        let response = request
            .bearer_auth(&self.key)
            .timeout(Duration::from_secs(120))
            .send()
            .map_err(|_| (true, "Serveur du Grimoire injoignable.".to_string()))?;
        let status = response.status();
        let body: Value = response.json().unwrap_or(Value::Null);
        if !status.is_success() {
            let why = body.get("message").or(body.get("error")).and_then(Value::as_str).unwrap_or("erreur");
            let retry = status.is_server_error() || status.as_u16() == 429;
            return Err((retry, format!("Grimoire : {why} ({})", status.as_u16())));
        }
        Ok(body)
    }
    fn post_status(&self, path: &str, body: &Value) -> Result<Value, (bool, String)> {
        let url = self.url(path).map_err(|e| (false, e))?;
        self.send(reqwest::blocking::Client::new().post(url).json(body))
    }
    pub fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        self.post_status(path, body).map_err(|(_, e)| e)
    }
    pub fn get(&self, path: &str) -> Result<Value, String> {
        self.send(reqwest::blocking::Client::new().get(self.url(path)?)).map_err(|(_, e)| e)
    }
}

pub struct AuctionRead {
    pub path: PathBuf,
    pub modified: SystemTime,
    /// Realm key and number of items, or the reason it could not be read.
    pub result: Result<Vec<(String, usize)>, String>,
}
#[derive(Default)]
pub struct Report {
    pub archived: Vec<PathBuf>,
    pub errors: Vec<String>,
    pub auction: Vec<AuctionRead>,
    /// What went to the Grimoire on the server.
    pub sent: Vec<String>,
    /// Archived files whose sending failed for a reason that may pass (network, server):
    /// sent again at the next runs.
    pub unsent: Vec<PathBuf>,
}

/// Archives new captures and prices; with `remote`, sends what changed to the Grimoire, plus
/// `pending` (files a previous run could not send). `everything`: every archived state and
/// price file, for « Envoyer maintenant ».
fn run(
    folder: PathBuf,
    sources: Vec<PathBuf>,
    auction: Vec<(PathBuf, SystemTime)>,
    remote: Option<Remote>,
    everything: bool,
    pending: Vec<PathBuf>,
) -> Report {
    let mut report = Report::default();
    // Archived files to send: an `etat_actuel.json`, or a price file of `auctionator/`.
    let mut files: Vec<PathBuf> = pending;
    for path in sources {
        // A save that cannot be read is already reported by the regular import.
        if let Ok((_, raw)) = crate::addon::read_export(&path) {
            match record(&folder, &raw) {
                Ok(Some(written)) => {
                    if let Some(dir) = written.parent() {
                        files.push(dir.join(STATE_FILE));
                    }
                    report.archived.push(written);
                }
                Ok(None) => {}
                Err(e) => report.errors.push(format!("Archive : {e}")),
            }
        }
    }
    let now = chrono::Utc::now().timestamp();
    for (path, modified) in auction {
        let result = crate::auctionator::read(&path).and_then(|realms| {
            realms
                .iter()
                .map(|r| {
                    let (written, _) = write_auctionator(&folder, r, now)?;
                    files.push(written);
                    Ok((r.key.clone(), r.items.len()))
                })
                .collect()
        });
        report.auction.push(AuctionRead { path, modified, result });
    }
    let Some(remote) = remote else { return report };
    if everything {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
        dirs.sort();
        files.extend(dirs.iter().map(|d| d.join(STATE_FILE)).filter(|p| p.is_file()));
        let mut prices: Vec<PathBuf> = std::fs::read_dir(folder.join("auctionator"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        prices.sort();
        files.extend(prices);
    }
    // States first, then prices, each file once.
    let is_price = |p: &Path| p.parent().and_then(|d| d.file_name()).is_some_and(|n| n == "auctionator");
    files.sort_by_key(|p| (is_price(p), p.clone()));
    files.dedup();
    for file in files {
        let Some(value) = read_json(&file) else { continue };
        let (route, label) = if is_price(&file) {
            ("/v1/grimoire/prices", format!("prix {}", value["realmKey"].as_str().unwrap_or("?")))
        } else {
            ("/v1/grimoire/snapshot", String::new())
        };
        match remote.post_status(route, &value) {
            Ok(answer) if label.is_empty() => report.sent.push(format!("état de {}", answer["character"].as_str().unwrap_or("?"))),
            Ok(_) => report.sent.push(label),
            Err((retry, e)) => {
                if retry {
                    report.unsent.push(file);
                }
                report.errors.push(e);
            }
        }
    }
    report
}

/// Runs in the background every few seconds while enabled; the UI thread never reads files.
#[derive(Default)]
pub struct State {
    worker: Option<mpsc::Receiver<Report>>,
    last_run: Option<Instant>,
    seen: HashMap<PathBuf, SystemTime>,
    /// Archived files a run could not send (network, server): sent again by the next runs.
    unsent: std::collections::BTreeSet<PathBuf>,
    pub last_archived: Option<PathBuf>,
    pub archived_count: usize,
    pub auction: Vec<String>,
    pub error: String,
    /// The group server's API (set by the application), for the Grimoire routes.
    pub api: String,
    send_now: bool,
    pub last_sent: String,
    guide: Option<mpsc::Receiver<Result<(String, u64), String>>>,
    guide_ready: Option<String>,
    /// Bumped each time a guide is saved on this PC (the Guides tab reloads its list).
    pub guides_revision: u64,
    /// The character the guide in progress is for (shown in its message).
    guide_for: String,
    pub guide_status: String,
    /// The specs a guide can be made for, per character: asked once, in the background.
    specs: Option<(String, Vec<String>, bool)>,
    specs_pending: Option<(String, mpsc::Receiver<Result<(Vec<String>, bool), String>>)>,
}
impl State {
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    fn remote(&self) -> Option<Remote> {
        let key = key()?;
        (!self.api.is_empty()).then(|| Remote { api: self.api.clone(), key })
    }
    /// A key file and a server: the Grimoire can be reached.
    pub fn reachable(&self) -> bool {
        self.remote().is_some()
    }
    /// Why the Grimoire cannot be reached, in words (None when it can).
    pub fn unreachable_reason(&self) -> Option<String> {
        if key().is_none() {
            let file = crate::model::data_dir().join("grimoire.key");
            if let Ok(value) = std::env::var("TAVERNE_GRIMOIRE_KEY") {
                return Some(format!(
                    "la variable TAVERNE_GRIMOIRE_KEY remplace le fichier mais n'est pas une clé ({} caractères)",
                    value.trim().len()
                ));
            }
            return Some(match std::fs::read(&file) {
                Err(e) => format!("clé du Grimoire illisible ({}) : {e}", file.display()),
                Ok(bytes) => match String::from_utf8(bytes) {
                    Err(_) => format!("clé du Grimoire mal encodée ({})", file.display()),
                    Ok(text) => format!(
                        "clé du Grimoire de longueur inattendue : {} caractères ({})",
                        text.trim().len(),
                        file.display()
                    ),
                },
            });
        }
        self.api.is_empty().then(|| "adresse du serveur du groupe pas encore connue".to_string())
    }
    /// « Envoyer maintenant »: every archived state and price file at the next run.
    pub fn send_everything(&mut self) {
        self.send_now = true;
        self.last_run = None;
    }
    pub fn guide_busy(&self) -> bool {
        self.guide.is_some()
    }
    /// Asks the server for the character's Polestar gear guide, in the background.
    /// `guid`: the character's GUID, exact even for two characters of the same name.
    /// The specs the Grimoire can make a guide for, and whether the assistant is plugged in.
    /// Empty until the server answered (or when it is an older one).
    pub fn guide_specs(&mut self, guid: &str) -> (Vec<String>, bool) {
        if let Some((asked, rx)) = &self.specs_pending {
            match rx.try_recv() {
                Ok(answer) => {
                    let (specs, assistant) = answer.unwrap_or_default();
                    self.specs = Some((asked.clone(), specs, assistant));
                    self.specs_pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.specs_pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some((known, specs, assistant)) = &self.specs {
            if known == guid {
                return (specs.clone(), *assistant);
            }
        }
        if self.specs_pending.as_ref().is_none_or(|(asked, _)| asked != guid) {
            if let Some(remote) = self.remote() {
                let path = format!("/v1/grimoire/specs/{guid}");
                let (tx, rx) = mpsc::sync_channel(1);
                let spawned = std::thread::Builder::new().name("taverne-grimoire-specs".into()).spawn(move || {
                    let _ = tx.send(remote.get(&path).map(|answer| {
                        let specs = answer["specs"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|s| s.as_str())
                            .filter(|s| !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_lowercase()))
                            .take(12)
                            .map(String::from)
                            .collect();
                        (specs, answer["assistant"].as_bool().unwrap_or(false))
                    }));
                });
                if spawned.is_ok() {
                    self.specs_pending = Some((guid.to_string(), rx));
                } else {
                    self.specs = Some((guid.to_string(), vec![], false));
                }
            }
        }
        (vec![], false)
    }
    /// A guide for `spec`; with a `request`, the assistant chooses and orders the steps.
    pub fn request_guide(&mut self, guid: &str, name: &str, spec: &str, request: &str) {
        let Some(remote) = self.remote() else {
            self.guide_status = "Grimoire non configuré : clé ou serveur absent.".into();
            return;
        };
        if self.guide.is_some() {
            return;
        }
        self.guide_for = name.to_string();
        let request = request.trim().to_string();
        let path = if request.is_empty() {
            format!("/v1/grimoire/polestar/{guid}?type=gear&spec={spec}")
        } else {
            format!("/v1/grimoire/polestar/{guid}/ask")
        };
        let (guid, name, spec) = (guid.to_string(), name.to_string(), spec.to_string());
        let (tx, rx) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new().name("taverne-grimoire-guide".into()).spawn(move || {
            let answer = if request.is_empty() {
                remote.get(&path)
            } else {
                remote.post(&path, &serde_json::json!({"spec": spec, "request": request}))
            };
            let result = answer.and_then(|answer| {
                let import = answer["import"].as_str().ok_or("Réponse sans guide.")?.to_string();
                // Kept on this PC (Guides tab), then copied: a lost clipboard loses nothing.
                let mut saved = crate::guides::SavedGuide::from_answer(&guid, &name, &answer["guide"], import.clone(),
                    chrono::Utc::now().timestamp());
                saved.spec = spec.clone();
                saved.request = request.chars().take(400).collect();
                saved.reply = crate::model::clean_text(answer["reply"].as_str().unwrap_or(""), 600);
                crate::guides::save(&crate::model::data_dir(), &saved)?;
                Ok((import, answer["steps"].as_u64().unwrap_or(0)))
            });
            let _ = tx.send(result);
        });
        match spawned {
            Ok(_) => {
                self.guide = Some(rx);
                self.guide_status = "Guide en préparation…".into();
            }
            Err(e) => self.guide_status = format!("Guide indisponible : {e}"),
        }
    }
    /// The import string once it arrived (to be copied by the UI), once.
    pub fn poll_guide(&mut self) {
        let Some(rx) = &self.guide else { return };
        match rx.try_recv() {
            Ok(Ok((import, steps))) => {
                self.guide = None;
                self.guide_status = format!("Guide de {} ({steps} étapes) enregistré et copié. En jeu : /polestar import, coller (Ctrl+V), Importer.", self.guide_for);
                self.guide_ready = Some(import);
                self.guides_revision += 1;
            }
            Ok(Err(e)) => {
                self.guide = None;
                self.guide_status = e;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.guide = None;
                self.guide_status = "Guide interrompu, réessayez.".into();
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }
    pub fn take_guide(&mut self) -> Option<String> {
        self.guide_ready.take()
    }
    /// Forget what was read so that everything is checked again (new folder, new WoW).
    pub fn reset(&mut self) {
        self.seen.clear();
        self.last_run = None;
        self.auction.clear();
        self.error.clear();
    }
    pub fn poll(&mut self, settings: &Settings, sources: &[PathBuf], wow: Option<&Path>) {
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(report) => {
                    self.worker = None;
                    self.archived_count += report.archived.len();
                    if let Some(last) = report.archived.last() {
                        self.last_archived = Some(last.clone());
                    }
                    self.error = report.errors.join(" · ");
                    // Kept for the next runs until the server takes them.
                    self.unsent.extend(report.unsent);
                    if !self.unsent.is_empty() {
                        self.error = format!("{} · {} envoi(s) en attente, nouvel essai dans 10 s.", self.error, self.unsent.len());
                    }
                    if !report.sent.is_empty() {
                        let at = chrono::Local::now().format("%H:%M");
                        self.last_sent = format!("Envoyé au Grimoire à {at} : {}.", report.sent.join(", "));
                    }
                    for read in report.auction {
                        match read.result {
                            Ok(realms) => {
                                self.seen.insert(read.path, read.modified);
                                self.auction = realms
                                    .into_iter()
                                    .map(|(key, count)| format!("{key} : {count} objets"))
                                    .collect();
                            }
                            Err(e) => {
                                // Not retried until the file changes again.
                                self.seen.insert(read.path, read.modified);
                                self.error = e;
                            }
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.error = "Archive interrompue ; nouvel essai dans quelques secondes.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            return;
        }
        let (true, Some(folder)) = (settings.enabled, settings.folder.clone()) else {
            return;
        };
        if self.last_run.is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
            return;
        }
        self.last_run = Some(Instant::now());
        // Auctionator is decoded again only when its file changed.
        let auction: Vec<(PathBuf, SystemTime)> = wow
            .map(crate::auctionator::find_files)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| {
                let modified = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
                (self.seen.get(&p) != Some(&modified)).then_some((p, modified))
            })
            .collect();
        let sources = sources.to_vec();
        let remote = if settings.send { self.remote() } else { None };
        let everything = std::mem::take(&mut self.send_now) && remote.is_some();
        // Files a previous run could not send: tried again (kept while sending is off).
        let pending: Vec<PathBuf> = if remote.is_some() { std::mem::take(&mut self.unsent).into_iter().collect() } else { vec![] };
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("taverne-grimoire".into())
            .spawn(move || {
                let _ = tx.send(run(folder, sources, auction, remote, everything, pending));
            }) {
            Ok(_) => self.worker = Some(rx),
            Err(e) => self.error = format!("Archive indisponible : {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("taverne-grimoire-{}", uuid::Uuid::new_v4()))
    }
    fn capture(at: i64) -> Value {
        json!({"schemaVersion":1,"capturedAt":at,"guid":"Player-1-ABC","name":"Groki","realm":"Schlingue",
            "equipment":[{"id":1}],"bags":[{"id":2}],"professions":[{"name":"Forge","rank":150}],
            "reputations":[{"id":2587,"name":"Durotar Supply and Logistics","value":1200,"capturedAt":at}],
            "money":100,"warnings":[],
            "fieldCapturedAt":{"equipment":at,"bags":at,"professions":at},
            "economy":{"recipes":[{"id":10,"name":"A"}],"prices":[{"id":456,"market":"M","copper":100,"capturedAt":at}]}})
    }
    #[test]
    fn each_capture_is_archived_once_and_the_state_is_merged() {
        let root = temp();
        let first = capture(1_764_500_000);
        let written = record(&root, &first).unwrap().expect("first capture written");
        assert!(written.starts_with(root.join("Groki-Schlingue")));
        assert!(written.file_name().unwrap().to_string_lossy().ends_with(".json"));
        assert_eq!(record(&root, &first).unwrap(), None, "same capture is not archived twice");
        // Logout capture from an older addon: empty sections, a new price, a new faction.
        let mut logout = capture(1_764_500_400);
        logout["equipment"] = json!([]);
        logout["bags"] = json!([]);
        logout["professions"] = Value::Null;
        logout["money"] = json!(250);
        logout["reputations"] = json!([{"id":76,"name":"Orgrimmar","value":10,"capturedAt":1_764_500_400}]);
        logout["economy"] = json!({"recipes":[],"prices":[{"id":457,"market":"M","copper":9,"capturedAt":1_764_500_400}]});
        logout["fieldCapturedAt"] = json!({"money":1_764_500_400});
        assert!(record(&root, &logout).unwrap().is_some());
        let state = read_json(&root.join("Groki-Schlingue").join(STATE_FILE)).unwrap();
        assert_eq!(state["capturedAt"], 1_764_500_400);
        assert_eq!(state["equipment"], json!([{"id":1}]), "empty never replaces filled");
        assert_eq!(state["professions"][0]["rank"], 150);
        assert_eq!(state["fieldCapturedAt"]["bags"], 1_764_500_000, "kept sections keep their date");
        assert_eq!(state["money"], 250);
        assert_eq!(state["reputations"].as_array().unwrap().len(), 2);
        assert_eq!(state["economy"]["recipes"].as_array().unwrap().len(), 1);
        assert_eq!(state["economy"]["prices"].as_array().unwrap().len(), 2);
        // An older capture arriving late never overwrites the newer state.
        let mut late = capture(1_764_400_000);
        late["money"] = json!(1);
        assert!(record(&root, &late).unwrap().is_some());
        let state = read_json(&root.join("Groki-Schlingue").join(STATE_FILE)).unwrap();
        assert_eq!(state["money"], 250);
        assert_eq!(state["capturedAt"], 1_764_500_400);
        let files = std::fs::read_dir(root.join("Groki-Schlingue")).unwrap().count();
        assert_eq!(files, 4, "three dated captures and the state");
        std::fs::remove_dir_all(root).unwrap();
    }
    /// A one-thread HTTP server that answers 200 and keeps (request line, authorization, body).
    fn fake_server(answers: usize) -> (String, std::thread::JoinHandle<Vec<(String, String, Value)>>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut seen = vec![];
            for _ in 0..answers {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let (mut length, mut auth) = (0usize, String::new());
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let line = line.trim_end().to_string();
                    if line.is_empty() {
                        break;
                    }
                    let lower = line.to_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                    if lower.starts_with("authorization:") {
                        auth = line["authorization:".len()..].trim().to_string();
                    }
                }
                let mut body = vec![0; length];
                std::io::Read::read_exact(&mut reader, &mut body).unwrap();
                seen.push((first.trim().to_string(), auth, serde_json::from_slice(&body).unwrap_or(Value::Null)));
                let answer = r#"{"character":"groki","prices":3}"#;
                let mut stream = stream;
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
            }
            seen
        });
        (url, handle)
    }
    #[test]
    fn archived_state_and_prices_are_sent_to_the_grimoire_with_the_key() {
        let root = temp();
        record(&root, &capture(1_764_500_000)).unwrap();
        std::fs::create_dir_all(root.join("auctionator")).unwrap();
        std::fs::write(root.join("auctionator/PvE_Horde.json"), r#"{"realmKey":"PvE Horde","items":{"2840":{"min":179,"day":2524}}}"#).unwrap();
        let (url, server) = fake_server(2);
        let key = "k".repeat(40);
        let report = run(root.clone(), vec![], vec![], Some(Remote { api: url, key: key.clone() }), true, vec![]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.sent, vec!["état de groki".to_string(), "prix PvE Horde".to_string()]);
        let seen = server.join().unwrap();
        assert!(seen[0].0.starts_with("POST /v1/grimoire/snapshot "));
        assert_eq!(seen[0].1, format!("Bearer {key}"));
        assert_eq!(seen[0].2["name"], "Groki");
        assert!(seen[1].0.starts_with("POST /v1/grimoire/prices "));
        assert_eq!(seen[1].2["items"]["2840"]["min"], 179);
        // Without « everything », nothing already archived is sent again.
        let quiet = run(root.clone(), vec![], vec![], Some(Remote { api: "http://127.0.0.1:9".into(), key }), false, vec![]);
        assert!(quiet.sent.is_empty() && quiet.errors.is_empty());
        // The key never travels in clear text to another host.
        let remote = Remote { api: "http://example.com".into(), key: "k".repeat(40) };
        assert!(remote.post("/v1/grimoire/snapshot", &Value::Null).unwrap_err().contains("HTTPS"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_failed_send_is_tried_again_and_a_missing_state_is_rebuilt() {
        let root = temp();
        let export = std::env::temp_dir().join(format!("taverne-export-{}.lua", uuid::Uuid::new_v4()));
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/addon/tests/generated-snapshot.lua"), &export).unwrap();
        let key = "k".repeat(40);
        // Server down (nothing listens on port 9): the new capture is archived, its sending kept.
        let down = Remote { api: "http://127.0.0.1:9".into(), key: key.clone() };
        let first = run(root.clone(), vec![export.clone()], vec![], Some(down), false, vec![]);
        assert_eq!(first.archived.len(), 1);
        assert_eq!(first.unsent.len(), 1, "{:?}", first.errors);
        assert!(first.unsent[0].ends_with(STATE_FILE));
        // Next run, server back: the pending state goes, although nothing new was archived.
        let (url, server) = fake_server(1);
        let second = run(root.clone(), vec![export.clone()], vec![], Some(Remote { api: url, key }), false, first.unsent);
        assert!(second.archived.is_empty() && second.unsent.is_empty() && second.errors.is_empty(), "{:?}", second.errors);
        assert_eq!(second.sent.len(), 1);
        assert!(server.join().unwrap()[0].0.starts_with("POST /v1/grimoire/snapshot "));
        // A state lost after its capture was archived is rebuilt (and so sent again).
        let (_, raw) = crate::addon::read_export(&export).unwrap();
        let dir = first.archived[0].parent().unwrap().to_path_buf();
        std::fs::remove_file(dir.join(STATE_FILE)).unwrap();
        assert!(record(&root, &raw).unwrap().is_some());
        assert_eq!(read_json(&dir.join(STATE_FILE)).unwrap()["capturedAt"], raw["capturedAt"]);
        assert!(record(&root, &raw).unwrap().is_none());
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_file(export).unwrap();
    }
    /// The button's path against the real server:
    /// `TAVERNE_API=https://… TAVERNE_GRIMOIRE_KEY=… cargo test -- --ignored real_grimoire_guide --nocapture`.
    #[test]
    #[ignore]
    fn real_grimoire_guide() {
        let mut state = State { api: std::env::var("TAVERNE_API").expect("TAVERNE_API"), ..Default::default() };
        assert!(state.reachable());
        state.request_guide(&std::env::var("TAVERNE_GUIDE_FOR").unwrap_or_else(|_| "groki".into()), "Groki", "protection", "");
        let started = Instant::now();
        while state.guide_busy() && started.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(200));
            state.poll_guide();
        }
        println!("{}", state.guide_status);
        let import = state.take_guide().expect("guide");
        println!("{} caractères, début {}", import.len(), &import[..14]);
        assert!(import.starts_with("!PS1!"));
    }
    #[test]
    fn merge_keeps_the_newest_price_and_ignores_another_character() {
        let mut old = capture(100);
        old["economy"]["prices"] = json!([{"id":456,"market":"M","copper":5,"capturedAt":300}]);
        let new = capture(200);
        let merged = merge(&old, &new);
        assert_eq!(merged["economy"]["prices"][0]["copper"], 5, "older capture, newer quote");
        let mut other = capture(50);
        other["guid"] = json!("Player-9-XYZ");
        assert_eq!(merge(&other, &new), new);
        assert_eq!(character_folder("Élodie", "Royaume des \"Ombres\""), "Élodie-Royaume_des__Ombres_");
        assert_eq!(character_folder("..", "/"), "personnage");
    }
    /// Real files, read-only, archived into a folder of your choice:
    /// `TAVERNE_WOW=<dossier WoW> TAVERNE_ARCHIVE=<dossier> cargo test -- --ignored real_grimoire --nocapture`.
    #[test]
    #[ignore]
    fn real_grimoire_run() {
        let wow = PathBuf::from(std::env::var("TAVERNE_WOW").expect("TAVERNE_WOW"));
        let archive = PathBuf::from(std::env::var("TAVERNE_ARCHIVE").expect("TAVERNE_ARCHIVE"));
        let sources = crate::addon_discovery::discover(&wow).unwrap();
        let auction = crate::auctionator::find_files(&wow)
            .into_iter()
            .map(|p| (p, SystemTime::now()))
            .collect();
        let report = run(archive, sources, auction, None, false, vec![]);
        println!("archivés : {:?}", report.archived);
        println!("erreurs : {:?}", report.errors);
        for a in &report.auction {
            println!("{} : {:?}", a.path.display(), a.result);
        }
        assert!(report.errors.is_empty());
    }
    #[test]
    fn the_mocked_game_export_is_archived_with_every_section() {
        let root = temp();
        let (_, raw) = crate::addon::read_export(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/addon/tests/generated-snapshot.lua"
        )))
        .unwrap();
        let written = record(&root, &raw).unwrap().unwrap();
        let archived = read_json(&written).unwrap();
        for section in ["reputations", "questsCompleted", "talents", "spells", "currencies", "writs", "fieldCapturedAt"] {
            assert!(archived.get(section).is_some(), "{section} archived");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
