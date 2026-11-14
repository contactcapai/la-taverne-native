//! Bounded history of our own observations. Provider responses must never enter this store.
//!
//! Every filesystem operation and every history merge runs on one background worker.
//! Enqueuing and polling from egui are non-blocking. Dropping the handle disconnects the
//! queue; the worker drains accepted commands and finishes its last atomic write.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const RETENTION_DAYS: u64 = 30;
pub const MAX_POINTS: usize = 100_000;
pub const MAX_FILE_BYTES: usize = 20 * 1024 * 1024;
pub const MAX_FAVORITES: usize = 1_000;
const MAX_BATCH: usize = 10_000;
const QUEUE_CAPACITY: usize = 4;
const WRITE_DELAY: Duration = Duration::from_millis(350);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
const PRUNE_INTERVAL: Duration = Duration::from_secs(60);
const POINT_BYTE_BUDGET: usize = MAX_FILE_BYTES - 32 * 1024;
static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalPoint {
    pub market: String,
    pub item_id: u64,
    pub name: String,
    pub copper: u64,
    pub source: String,
    pub observed_at: i64,
}

impl LocalPoint {
    /// Whitelisting our local sources prevents accidental persistence of a web feed.
    pub fn validate(&self) -> bool {
        self.valid_at(unix_now())
    }

    fn valid_at(&self, now: i64) -> bool {
        valid_id(self.item_id)
            && (1..=1_000_000_000_000).contains(&self.copper)
            && (1_000_000_000..=now.saturating_add(300)).contains(&self.observed_at)
            && valid_text(&self.market, 330)
            && valid_text(&self.name, 300)
            && matches!(
                self.source.as_str(),
                "AH : minimum affiché" | "Auctionator" | "Saisie manuelle"
            )
    }

    // Text cannot contain control characters. JSON can therefore at most double its
    // UTF-8 byte count (quotes/backslashes); 192 covers all fixed keys and numbers.
    fn encoded_budget(&self) -> usize {
        192 + 2 * (self.market.len() + self.name.len() + self.source.len())
    }
}

#[derive(Clone, Debug, Default)]
pub struct StoreSnapshot {
    pub points: Vec<LocalPoint>,
    pub favorites: BTreeSet<u64>,
    /// Empty when healthy. A read failure remains visible and disables writeback.
    pub status: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    points: Vec<LocalPoint>,
    favorites: BTreeSet<u64>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            schema: 1,
            points: Vec::new(),
            favorites: BTreeSet::new(),
        }
    }
}

enum Command {
    Ingest(Vec<LocalPoint>),
    Favorite(u64, bool),
}

/// A lazy owner should construct this once, using a dedicated file in its data directory.
pub struct StoreWorker {
    commands: Option<SyncSender<Command>>,
    latest: Arc<Mutex<Option<StoreSnapshot>>>,
    completion: Receiver<Result<(), String>>,
    shutdown_result: Option<Result<(), String>>,
}

impl StoreWorker {
    pub fn new(path: PathBuf) -> Self {
        let (commands, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);
        let (finished, completion) = mpsc::sync_channel(1);
        let latest = Arc::new(Mutex::new(None));
        let output = Arc::clone(&latest);
        let started = thread::Builder::new()
            .name("taverne-market-store".into())
            .spawn(move || {
                let result = run(path, receiver, output);
                let _ = finished.try_send(result);
            });
        let commands = if started.is_ok() {
            Some(commands)
        } else {
            if let Ok(mut value) = latest.lock() {
                *value = Some(StoreSnapshot {
                    status: "Le service d’historique local n’a pas pu démarrer.".into(),
                    ..Default::default()
                });
            }
            None
        };
        // Dropping a JoinHandle detaches it. The queue owns the worker's lifetime.
        Self {
            commands,
            latest,
            completion,
            shutdown_result: None,
        }
    }

    /// True means accepted into the bounded queue, not already committed to disk.
    /// A caller receiving false should retain its dirty state and retry on a later frame.
    pub fn ingest(&self, points: Vec<LocalPoint>) -> bool {
        if points.len() > MAX_BATCH {
            return false;
        }
        self.commands
            .as_ref()
            .is_some_and(|tx| tx.try_send(Command::Ingest(points)).is_ok())
    }

    pub fn set_favorite(&self, id: u64, enabled: bool) -> bool {
        valid_id(id)
            && self
                .commands
                .as_ref()
                .is_some_and(|tx| tx.try_send(Command::Favorite(id, enabled)).is_ok())
    }

    /// Coalesced output: only the latest completed snapshot is retained.
    pub fn poll(&self) -> Option<StoreSnapshot> {
        self.latest.try_lock().ok()?.take()
    }

    /// Call only from app shutdown, never a UI frame. An acknowledgement means the
    /// worker drained the accepted commands and atomically saved all retained changes.
    /// A timeout stops waiting after two seconds; the detached worker may finish later.
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.shutdown_with_timeout(SHUTDOWN_TIMEOUT)
    }

    fn shutdown_with_timeout(&mut self, timeout: Duration) -> Result<(), String> {
        if let Some(result) = &self.shutdown_result {
            return result.clone();
        }
        // Dropping the only sender leaves queued commands available to the receiver.
        // Disconnected is observed only after every accepted command has been drained.
        self.commands.take();
        let result = match self.completion.recv_timeout(timeout) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err(
                "La fermeture de l’historique dépasse le délai de 2 secondes ; la dernière sauvegarde n’est pas confirmée."
                    .into(),
            ),
            Err(RecvTimeoutError::Disconnected) => Err(
                "Le service d’historique s’est arrêté sans confirmer sa sauvegarde.".into(),
            ),
        };
        self.shutdown_result = Some(result.clone());
        result
    }
}

impl Drop for StoreWorker {
    fn drop(&mut self) {
        // Disconnection wakes recv_timeout, without joining a disk operation on the UI.
        self.commands.take();
    }
}

struct State {
    document: Document,
    writable: bool,
    status: String,
    pruned_on_load: bool,
}

impl State {
    fn load(path: &Path, now: i64) -> Self {
        match read_document(path, now) {
            Ok(mut document) => {
                let loaded_count = document.points.len();
                bound_points(&mut document.points, now, MAX_POINTS, POINT_BYTE_BUDGET);
                Self {
                    pruned_on_load: loaded_count != document.points.len(),
                    document,
                    writable: true,
                    status: String::new(),
                }
            }
            Err(error) => Self {
                document: Document::default(),
                writable: false,
                pruned_on_load: false,
                status: format!(
                    "Historique local illisible ({error}). Le fichier est conservé ; les modifications restent dans cette session."
                ),
            },
        }
    }

    fn snapshot(&self) -> StoreSnapshot {
        StoreSnapshot {
            points: self.document.points.clone(),
            favorites: self.document.favorites.clone(),
            status: self.status.clone(),
        }
    }

    fn apply(&mut self, commands: Vec<Command>, now: i64) -> bool {
        let before = self.document.points.len();
        let cutoff = now.saturating_sub((RETENTION_DAYS * 86_400) as i64);
        let mut incoming = Vec::new();
        let mut changed = false;
        let mut invalid = 0usize;
        for command in commands {
            match command {
                Command::Ingest(points) => {
                    for point in points {
                        if point.valid_at(now) {
                            if point.observed_at >= cutoff {
                                incoming.push(point);
                            }
                        } else {
                            invalid += 1;
                        }
                    }
                }
                Command::Favorite(id, enabled) if valid_id(id) => {
                    if enabled {
                        if self.document.favorites.len() < MAX_FAVORITES
                            || self.document.favorites.contains(&id)
                        {
                            changed |= self.document.favorites.insert(id);
                        } else if self.writable {
                            self.status = format!("Maximum de {MAX_FAVORITES} favoris atteint.");
                        }
                    } else {
                        changed |= self.document.favorites.remove(&id);
                    }
                }
                Command::Favorite(_, _) => {}
            }
        }
        if !incoming.is_empty() {
            // A keyed lookup detects exact repeated imports before sorting/cloning the
            // full history. Values changed at the same instant are deliberately replaced.
            let previous: std::collections::BTreeMap<_, _> = self
                .document
                .points
                .iter()
                .map(|p| {
                    (
                        (
                            p.market.as_str(),
                            p.item_id,
                            p.source.as_str(),
                            p.observed_at,
                        ),
                        p,
                    )
                })
                .collect();
            changed |= incoming.iter().any(|p| {
                previous
                    .get(&(
                        p.market.as_str(),
                        p.item_id,
                        p.source.as_str(),
                        p.observed_at,
                    ))
                    .is_none_or(|old| **old != *p)
            });
            drop(previous);
            self.document.points.extend(incoming);
        }
        bound_points(
            &mut self.document.points,
            now,
            MAX_POINTS,
            POINT_BYTE_BUDGET,
        );
        changed |= before != self.document.points.len();
        if invalid > 0 && self.writable {
            self.status = format!(
                "{invalid} relevé(s) ignoré(s) : donnée locale invalide ou source non autorisée."
            );
        }
        changed
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        if !self.writable {
            return Err(self.status.clone());
        }
        match write_document(path, &self.document) {
            Ok(()) => {
                // Keep input-validation/favorite notices, clear a recovered disk failure.
                if self
                    .status
                    .starts_with("Enregistrement de l’historique impossible")
                {
                    self.status.clear();
                }
                Ok(())
            }
            Err(error) => {
                self.status = format!(
                    "Enregistrement de l’historique impossible ({error}). La dernière sauvegarde reste intacte."
                );
                Err(self.status.clone())
            }
        }
    }
}

fn run(
    path: PathBuf,
    receiver: Receiver<Command>,
    latest: Arc<Mutex<Option<StoreSnapshot>>>,
) -> Result<(), String> {
    let mut state = State::load(&path, unix_now());
    publish(&latest, state.snapshot());
    let mut dirty = state.pruned_on_load;
    let mut write_at = dirty.then(|| Instant::now() + WRITE_DELAY);
    let mut next_prune = Instant::now() + PRUNE_INTERVAL;
    loop {
        let now = Instant::now();
        let timeout = write_at
            .unwrap_or(next_prune)
            .min(next_prune)
            .saturating_duration_since(now);
        match receiver.recv_timeout(timeout) {
            Ok(first) => {
                let mut commands = vec![first];
                while commands.len() <= QUEUE_CAPACITY {
                    match receiver.try_recv() {
                        Ok(command) => commands.push(command),
                        Err(_) => break,
                    }
                }
                let old_status = state.status.clone();
                if state.apply(commands, unix_now()) {
                    dirty = true;
                    write_at.get_or_insert_with(|| Instant::now() + WRITE_DELAY);
                    publish(&latest, state.snapshot());
                } else if old_status != state.status {
                    publish(&latest, state.snapshot());
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let result = if dirty { state.save(&path) } else { Ok(()) };
                if result.is_err() {
                    publish(&latest, state.snapshot());
                }
                return result;
            }
        }
        if Instant::now() >= next_prune {
            if state.apply(Vec::new(), unix_now()) {
                dirty = true;
                write_at.get_or_insert_with(|| Instant::now() + WRITE_DELAY);
                publish(&latest, state.snapshot());
            }
            next_prune = Instant::now() + PRUNE_INTERVAL;
        }
        if write_at.is_some_and(|at| Instant::now() >= at) {
            let old_status = state.status.clone();
            // Keep the persistence debt after a failed write, so shutdown retries and
            // cannot acknowledge success while an accepted change remains only in RAM.
            dirty = state.save(&path).is_err();
            write_at = None;
            if old_status != state.status {
                publish(&latest, state.snapshot());
            }
        }
    }
}

fn publish(latest: &Mutex<Option<StoreSnapshot>>, snapshot: StoreSnapshot) {
    // Build the potentially sizeable snapshot before acquiring the short-held lock.
    if let Ok(mut value) = latest.lock() {
        *value = Some(snapshot);
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs().min(i64::MAX as u64) as i64)
        .unwrap_or(0)
}

fn valid_id(id: u64) -> bool {
    (1..1_000_000_000).contains(&id)
}

fn valid_text(text: &str, limit: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= limit
        && !text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn same_observation(a: &LocalPoint, b: &LocalPoint) -> bool {
    a.market == b.market
        && a.item_id == b.item_id
        && a.source == b.source
        && a.observed_at == b.observed_at
}

fn bound_points(points: &mut Vec<LocalPoint>, now: i64, count: usize, bytes: usize) {
    let cutoff = now.saturating_sub((RETENTION_DAYS * 86_400) as i64);
    points.retain(|p| p.observed_at >= cutoff && p.valid_at(now));
    // Stable sorting of reversed input retains the last import for duplicate keys.
    points.reverse();
    points.sort_by(|a, b| {
        (&a.market, a.item_id, &a.source, a.observed_at).cmp(&(
            &b.market,
            b.item_id,
            &b.source,
            b.observed_at,
        ))
    });
    points.dedup_by(|a, b| same_observation(a, b));
    points.sort_by(|a, b| {
        (a.observed_at, &a.market, a.item_id, &a.source).cmp(&(
            b.observed_at,
            &b.market,
            b.item_id,
            &b.source,
        ))
    });
    let mut total_bytes: usize = points.iter().map(LocalPoint::encoded_budget).sum();
    let mut remove = points.len().saturating_sub(count);
    for point in points.iter().take(remove) {
        total_bytes = total_bytes.saturating_sub(point.encoded_budget());
    }
    while total_bytes > bytes && remove < points.len() {
        total_bytes = total_bytes.saturating_sub(points[remove].encoded_budget());
        remove += 1;
    }
    if remove > 0 {
        points.drain(..remove);
    }
}

fn read_document(path: &Path, now: i64) -> Result<Document, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Document::default());
        }
        Err(error) => return Err(error.to_string()),
    };
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_FILE_BYTES as u64 {
        return Err("fichier trop volumineux".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err("fichier trop volumineux".into());
    }
    let document: Document =
        serde_json::from_slice(&bytes).map_err(|_| "format JSON non reconnu")?;
    if document.schema != 1
        || document.points.len() > MAX_POINTS
        || document.favorites.len() > MAX_FAVORITES
        || !document.favorites.iter().all(|id| valid_id(*id))
        || !document.points.iter().all(|point| point.valid_at(now))
    {
        return Err("format ou données hors limites".into());
    }
    Ok(document)
}

fn write_document(path: &Path, document: &Document) -> Result<(), String> {
    let bytes = serde_json::to_vec(document).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err("fichier trop volumineux".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let filename = path.file_name().ok_or("nom de fichier absent")?;
    let mut temporary_name = filename.to_os_string();
    temporary_name.push(format!(
        ".pending-{}-{}",
        std::process::id(),
        NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed)
    ));
    let temporary = parent.join(temporary_name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|e| e.to_string())?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temporary, path));
    if result.is_err() {
        // Only our newly created temporary file is removed. Never remove the target.
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "taverne-market-store-{}-{}",
                std::process::id(),
                NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn file(&self) -> PathBuf {
            self.0.join("history.json")
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn point(id: u64, at: i64) -> LocalPoint {
        LocalPoint {
            market: "Relevé du joueur / Horde".into(),
            item_id: id,
            name: "Étoffe de lin".into(),
            copper: 123,
            source: "AH : minimum affiché".into(),
            observed_at: at,
        }
    }

    #[test]
    fn local_history_rejects_web_feeds_and_invalid_quotes() {
        let now = unix_now();
        let mut p = point(2589, now);
        assert!(p.validate());
        p.source = "AHledger".into();
        assert!(!p.validate());
        p.source = "Saisie manuelle".into();
        p.copper = 0;
        assert!(!p.validate());
        p.copper = 1;
        p.observed_at = now + 301;
        assert!(!p.validate());
        p.observed_at = now;
        p.market = "\u{202e}Horde".into();
        assert!(!p.validate());
    }

    #[test]
    fn local_history_deduplicates_without_blending_markets_sources_or_dates() {
        let now = unix_now();
        let a = point(2589, now - 60);
        let mut corrected = a.clone();
        corrected.copper = 150;
        let mut other_market = a.clone();
        other_market.market = "Autre marché / Horde".into();
        let mut other_source = a.clone();
        other_source.source = "Auctionator".into();
        let mut points = vec![
            a.clone(),
            other_market,
            other_source,
            point(2589, now),
            corrected,
        ];
        bound_points(&mut points, now, 100, usize::MAX);
        assert_eq!(points.len(), 4);
        assert_eq!(
            points
                .iter()
                .find(|p| same_observation(p, &a))
                .unwrap()
                .copper,
            150
        );
        let unchanged = points.clone();
        bound_points(&mut points, now, 100, usize::MAX);
        assert_eq!(points, unchanged);
    }

    #[test]
    fn local_history_prunes_oldest_by_time_count_and_encoded_budget() {
        let now = unix_now();
        let mut points = vec![
            point(1, now - (RETENTION_DAYS * 86_400) as i64 - 1),
            point(2, now - 30),
            point(3, now - 20),
            point(4, now - 10),
        ];
        bound_points(&mut points, now, 2, usize::MAX);
        assert_eq!(
            points.iter().map(|p| p.item_id).collect::<Vec<_>>(),
            vec![3, 4]
        );
        let one_budget = points[1].encoded_budget();
        bound_points(&mut points, now, 100, one_budget);
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].item_id, 4);
        let encoded = serde_json::to_vec(&points[0]).unwrap();
        assert!(encoded.len() <= one_budget);
    }

    #[test]
    fn corrupt_local_history_is_preserved_and_never_overwritten() {
        let directory = TestDirectory::new();
        let path = directory.file();
        let original = b"This is not a JSON history. Preserve it.";
        fs::write(&path, original).unwrap();
        let now = unix_now();
        let mut state = State::load(&path, now);
        assert!(!state.writable);
        assert!(state.status.contains("conservé"));
        assert!(state.apply(vec![Command::Ingest(vec![point(2589, now)])], now));
        assert!(state.save(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(state.document.points.len(), 1);
    }

    #[test]
    fn local_history_rejects_oversized_file_before_parsing() {
        let directory = TestDirectory::new();
        let path = directory.file();
        let file = File::create(&path).unwrap();
        file.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
        drop(file);
        let state = State::load(&path, unix_now());
        assert!(!state.writable);
        assert!(state.status.contains("trop volumineux"));
        assert_eq!(
            fs::metadata(&path).unwrap().len(),
            MAX_FILE_BYTES as u64 + 1
        );
    }

    #[test]
    fn local_history_favorites_and_escaped_text_stay_bounded() {
        let directory = TestDirectory::new();
        let now = unix_now();
        let mut state = State::load(&directory.file(), now);
        let commands = (1..=MAX_FAVORITES as u64 + 1)
            .map(|id| Command::Favorite(id, true))
            .collect();
        assert!(state.apply(commands, now));
        assert_eq!(state.document.favorites.len(), MAX_FAVORITES);
        assert!(state.status.contains("favoris"));
        let mut escaped = point(1, now);
        escaped.name = "\"\\é".repeat(100);
        escaped.market = "é界".repeat(165);
        assert!(escaped.validate());
        assert!(serde_json::to_vec(&escaped).unwrap().len() <= escaped.encoded_budget());
    }

    #[test]
    fn local_history_atomic_replacement_and_favorites_roundtrip() {
        let directory = TestDirectory::new();
        let path = directory.file();
        let now = unix_now();
        let mut state = State::load(&path, now);
        assert!(state.apply(vec![Command::Ingest(vec![point(2589, now)])], now));
        state.save(&path).unwrap();
        assert!(state.status.is_empty());
        assert!(state.apply(
            vec![
                Command::Favorite(2589, true),
                Command::Ingest(vec![point(2592, now)])
            ],
            now
        ));
        state.save(&path).unwrap();
        let loaded = State::load(&path, now);
        assert!(loaded.writable);
        assert_eq!(loaded.document.points.len(), 2);
        assert!(loaded.document.favorites.contains(&2589));
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
        assert!(!state.apply(vec![Command::Ingest(loaded.document.points)], now));
    }

    #[test]
    fn local_history_failed_commit_preserves_existing_target() {
        let directory = TestDirectory::new();
        let path = directory.file();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("untouched.txt"), b"keep").unwrap();
        let document = Document {
            points: vec![point(2589, unix_now())],
            ..Default::default()
        };
        assert!(write_document(&path, &document).is_err());
        assert_eq!(fs::read(path.join("untouched.txt")).unwrap(), b"keep");
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
    }

    #[test]
    fn local_history_worker_roundtrip_uses_only_its_isolated_path() {
        let directory = TestDirectory::new();
        let path = directory.file();
        let worker = StoreWorker::new(path.clone());
        assert!(worker.ingest(vec![point(2589, unix_now())]));
        assert!(worker.set_favorite(2589, true));
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut saw_data = false;
        loop {
            if let Some(value) = worker.poll() {
                saw_data |= value.points.len() == 1 && value.favorites.contains(&2589);
            }
            if saw_data
                && read_document(&path, unix_now())
                    .is_ok_and(|d| d.points.len() == 1 && d.favorites.contains(&2589))
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "worker did not persist accepted observations"
            );
            thread::sleep(Duration::from_millis(10));
        }
        drop(worker);
        let loaded = State::load(&path, unix_now());
        assert_eq!(loaded.document.points.len(), 1);
        assert!(loaded.document.favorites.contains(&2589));
    }

    #[test]
    fn local_history_shutdown_flushes_accepted_commands_before_acknowledging() {
        let directory = TestDirectory::new();
        let path = directory.file();
        let now = unix_now();
        let mut worker = StoreWorker::new(path.clone());
        assert!(worker.ingest(vec![point(2589, now)]));
        assert!(worker.set_favorite(2589, true));
        assert!(worker.ingest(vec![point(2592, now)]));
        worker.shutdown().unwrap();
        let document = read_document(&path, now).unwrap();
        assert_eq!(document.points.len(), 2);
        assert!(document.favorites.contains(&2589));
        assert!(!worker.ingest(vec![point(2600, now)]));
        assert!(!worker.set_favorite(2592, true));
        // Idempotent closure preserves the received acknowledgement.
        worker.shutdown().unwrap();
    }

    #[test]
    fn local_history_startup_prunes_disk_even_without_ingestion() {
        let directory = TestDirectory::new();
        let path = directory.file();
        let now = unix_now();
        let document = Document {
            points: vec![point(2589, now - (RETENTION_DAYS * 86_400) as i64 - 1)],
            favorites: BTreeSet::from([2589]),
            ..Default::default()
        };
        write_document(&path, &document).unwrap();
        let mut worker = StoreWorker::new(path.clone());
        worker.shutdown().unwrap();
        let stored = read_document(&path, now).unwrap();
        assert!(stored.points.is_empty());
        assert!(stored.favorites.contains(&2589));
    }

    #[test]
    fn local_history_empty_tick_prunes_expired_observations_only_once() {
        let directory = TestDirectory::new();
        let path = directory.file();
        let now = unix_now();
        let mut state = State::load(&path, now);
        assert!(state.apply(vec![Command::Ingest(vec![point(2589, now)])], now));
        state.save(&path).unwrap();
        let after_retention = now + (RETENTION_DAYS * 86_400) as i64 + 1;
        assert!(state.apply(Vec::new(), after_retention));
        state.save(&path).unwrap();
        assert!(read_document(&path, after_retention)
            .unwrap()
            .points
            .is_empty());
        assert!(!state.apply(Vec::new(), after_retention));
    }

    #[test]
    fn local_history_shutdown_reports_an_unpersisted_change() {
        let directory = TestDirectory::new();
        let path = directory.file();
        let original = b"Preserve this corrupt file.";
        fs::write(&path, original).unwrap();
        let mut worker = StoreWorker::new(path.clone());
        assert!(worker.ingest(vec![point(2589, unix_now())]));
        let error = worker.shutdown().unwrap_err();
        assert!(error.contains("conservé"));
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(worker.shutdown().unwrap_err(), error);
    }

    #[test]
    fn local_history_shutdown_timeout_never_claims_a_successful_flush() {
        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);
        let (_unfinished, completion) = mpsc::sync_channel(1);
        let mut worker = StoreWorker {
            commands: Some(sender),
            latest: Arc::new(Mutex::new(None)),
            completion,
            shutdown_result: None,
        };
        // No worker can acknowledge this channel. A zero timeout tests the failure
        // path deterministically without depending on scheduler speed or disk delays.
        let error = worker.shutdown_with_timeout(Duration::ZERO).unwrap_err();
        assert!(error.contains("pas confirmée"));
        assert!(worker.commands.is_none());
        assert!(matches!(
            receiver.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }
}
