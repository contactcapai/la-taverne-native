//! Protection of `client.json`.
//!
//! An unreadable file is set aside under a dated name instead of being overwritten by the next
//! automatic save. Automatic saves are serialised and written off the interface thread, and only
//! when the data changed since the last write.
use crate::model::{self, AppData};
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
};

const KEPT_ASIDE: usize = 3;
const ASIDE_PREFIX: &str = "client.illisible-";

pub struct Loaded {
    pub data: AppData,
    /// Shown until the player dismisses it; `None` when the file was read or absent.
    pub warning: Option<String>,
    /// True when the unreadable file could not be set aside: nothing may be written this session.
    pub blocked: bool,
}

pub fn load(path: &Path) -> Loaded {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    load_with(path, &stamp, |from, to| fs::rename(from, to))
}

fn load_with(
    path: &Path,
    stamp: &str,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Loaded {
    if !path.exists() {
        return Loaded {
            data: AppData::default(),
            warning: None,
            blocked: false,
        };
    }
    let error = match AppData::load(path) {
        Ok(data) => {
            return Loaded {
                data,
                warning: None,
                blocked: false,
            }
        }
        Err(error) => error,
    };
    match set_aside(path, stamp, rename) {
        Ok(kept) => Loaded {
            data: AppData::default(),
            warning: Some(format!(
                "Vos données n’ont pas pu être lues ({error}). L’ancien fichier est conservé sous le nom {} ; La Taverne repart avec des données vides.",
                kept.file_name().unwrap_or_default().to_string_lossy()
            )),
            blocked: false,
        },
        Err(why) => Loaded {
            data: AppData::default(),
            warning: Some(format!(
                "Vos données n’ont pas pu être lues ({error}) ni mises de côté ({why}). Rien ne sera enregistré pendant cette session, pour ne pas écraser {}.",
                path.display()
            )),
            blocked: true,
        },
    }
}

/// Renames the unreadable file to `client.illisible-<stamp>.json`, then keeps the newest three.
fn set_aside(
    path: &Path,
    stamp: &str,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<PathBuf, String> {
    let mut target = path.with_file_name(format!("{ASIDE_PREFIX}{stamp}.json"));
    let mut suffix = 2;
    while target.exists() {
        target = path.with_file_name(format!("{ASIDE_PREFIX}{stamp}-{suffix}.json"));
        suffix += 1;
        if suffix > 50 {
            return Err("trop de fichiers mis de côté".into());
        }
    }
    rename(path, &target).map_err(|e| e.to_string())?;
    if let Some(folder) = path.parent() {
        let mut aside: Vec<PathBuf> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|p| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.starts_with(ASIDE_PREFIX) && n.ends_with(".json")
                })
            })
            .collect();
        // Dated names sort chronologically.
        aside.sort();
        let extra = aside.len().saturating_sub(KEPT_ASIDE);
        for old in aside.into_iter().take(extra) {
            if old != target {
                let _ = fs::remove_file(old);
            }
        }
    }
    Ok(target)
}

type Fingerprint = (usize, u64);
fn fingerprint(bytes: &[u8]) -> Fingerprint {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    (bytes.len(), hasher.finish())
}

/// Serialises and writes when the content differs from the last write (or always, when `force`).
/// The mutex also keeps the worker and the interface thread from writing at the same time.
fn write_if_changed(
    path: &Path,
    data: &AppData,
    last: &Mutex<Option<Fingerprint>>,
    force: bool,
) -> Result<bool, String> {
    let bytes = serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?;
    let print = fingerprint(&bytes);
    let mut last = last.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !force && *last == Some(print) {
        return Ok(false);
    }
    model::write_bytes(path, &bytes)?;
    *last = Some(print);
    Ok(true)
}

pub struct Saver {
    path: PathBuf,
    blocked: bool,
    last: Arc<Mutex<Option<Fingerprint>>>,
    queue: Option<mpsc::SyncSender<AppData>>,
    errors: mpsc::Receiver<String>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Saver {
    pub fn new(path: PathBuf, blocked: bool) -> Self {
        let last = Arc::new(Mutex::new(None));
        let (queue, input) = mpsc::sync_channel::<AppData>(1);
        let (failure, errors) = mpsc::channel();
        let worker = (!blocked)
            .then(|| {
                let (path, last) = (path.clone(), last.clone());
                thread::Builder::new()
                    .name("taverne-save".into())
                    .spawn(move || {
                        while let Ok(data) = input.recv() {
                            if let Err(error) = write_if_changed(&path, &data, &last, false) {
                                let _ = failure.send(error);
                            }
                        }
                    })
                    .ok()
            })
            .flatten();
        Self {
            path,
            blocked,
            last,
            queue: Some(queue),
            errors,
            worker,
        }
    }
    /// Periodic save: hands a copy to the worker; skipped while the previous one is still running.
    pub fn autosave(&self, data: &AppData) {
        if self.blocked {
            return;
        }
        match (&self.worker, &self.queue) {
            (Some(_), Some(queue)) => {
                let _ = queue.try_send(data.clone());
            }
            // The worker could not start: fall back to a direct write.
            _ => {
                let _ = write_if_changed(&self.path, data, &self.last, false);
            }
        }
    }
    /// Latest failure of a background save, if any.
    pub fn error(&self) -> Option<String> {
        self.errors.try_iter().last()
    }
    /// Explicit save requested by the player; reports its result.
    pub fn save_now(&self, data: &AppData) -> Result<(), String> {
        if self.blocked {
            return Err(
                "Enregistrement suspendu : l’ancien fichier de données est illisible et n’a pas pu être mis de côté."
                    .into(),
            );
        }
        write_if_changed(&self.path, data, &self.last, true).map(|_| ())
    }
    /// Stops the worker, then writes the final state if it changed.
    pub fn shutdown(&mut self, data: &AppData) {
        self.queue = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        if !self.blocked {
            let _ = write_if_changed(&self.path, data, &self.last, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("taverne-persist-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        root
    }
    fn real(from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }
    fn refused(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "refusé"))
    }

    #[test]
    fn absent_and_valid_files_load_without_warning() {
        let root = folder("valid");
        let file = root.join("client.json");
        let loaded = load_with(&file, "20261114-101500", real);
        assert!(loaded.warning.is_none() && !loaded.blocked);
        let mut data = AppData::default();
        data.settings.room = "donjon".into();
        data.save(&file).unwrap();
        let loaded = load_with(&file, "20261114-101500", real);
        assert!(loaded.warning.is_none() && !loaded.blocked);
        assert_eq!(loaded.data.settings.room, "donjon");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unreadable_file_is_set_aside_intact_and_never_overwritten() {
        let root = folder("corrupt");
        let file = root.join("client.json");
        let damaged = b"{\"settings\": {\"room\": \"tav".to_vec();
        fs::write(&file, &damaged).unwrap();
        let loaded = load_with(&file, "20261114-101500", real);
        assert!(!loaded.blocked);
        assert!(loaded.warning.unwrap().contains("client.illisible-20261114-101500.json"));
        let aside = root.join("client.illisible-20261114-101500.json");
        assert_eq!(fs::read(&aside).unwrap(), damaged);
        assert!(!file.exists());
        // The session then saves normally, next to the file set aside.
        let mut saver = Saver::new(file.clone(), false);
        saver.shutdown(&loaded.data);
        assert!(AppData::load(&file).is_ok());
        assert_eq!(fs::read(&aside).unwrap(), damaged);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn oversized_file_is_set_aside_too() {
        let root = folder("big");
        let file = root.join("client.json");
        fs::write(&file, vec![b' '; 6_000_001]).unwrap();
        let loaded = load_with(&file, "20261114-101500", real);
        assert!(!loaded.blocked && loaded.warning.is_some());
        assert_eq!(
            fs::metadata(root.join("client.illisible-20261114-101500.json")).unwrap().len(),
            6_000_001
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn when_setting_aside_fails_nothing_is_ever_written() {
        let root = folder("blocked");
        let file = root.join("client.json");
        let damaged = b"not json at all".to_vec();
        fs::write(&file, &damaged).unwrap();
        let loaded = load_with(&file, "20261114-101500", refused);
        assert!(loaded.blocked);
        assert!(loaded.warning.unwrap().contains("Rien ne sera enregistré"));
        let mut saver = Saver::new(file.clone(), loaded.blocked);
        saver.autosave(&loaded.data);
        assert!(saver.save_now(&loaded.data).is_err());
        saver.shutdown(&loaded.data);
        assert_eq!(fs::read(&file).unwrap(), damaged);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn only_the_three_newest_files_set_aside_are_kept() {
        let root = folder("prune");
        let file = root.join("client.json");
        for day in 10..=14 {
            fs::write(&file, format!("damaged {day}")).unwrap();
            let loaded = load_with(&file, &format!("202611{day}-080000"), real);
            assert!(!loaded.blocked);
        }
        let mut names: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "client.illisible-20261112-080000.json",
                "client.illisible-20261113-080000.json",
                "client.illisible-20261114-080000.json"
            ]
        );
        // Same second twice: the second file gets a suffix instead of replacing the first.
        fs::write(&file, "damaged again").unwrap();
        load_with(&file, "20261114-080000", real);
        assert!(root.join("client.illisible-20261114-080000-2.json").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unchanged_data_is_not_rewritten_and_changed_data_is() {
        let root = folder("changed");
        let file = root.join("client.json");
        let last = Mutex::new(None);
        let mut data = AppData::default();
        assert_eq!(write_if_changed(&file, &data, &last, false), Ok(true));
        assert_eq!(write_if_changed(&file, &data, &last, false), Ok(false));
        data.settings.room = "donjon".into();
        assert_eq!(write_if_changed(&file, &data, &last, false), Ok(true));
        assert_eq!(write_if_changed(&file, &data, &last, false), Ok(false));
        // An explicit save always writes.
        assert_eq!(write_if_changed(&file, &data, &last, true), Ok(true));
        assert_eq!(AppData::load(&file).unwrap().settings.room, "donjon");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn background_save_reaches_the_disk_and_reports_failures() {
        let root = folder("worker");
        let file = root.join("client.json");
        let mut data = AppData::default();
        data.settings.room = "donjon".into();
        let mut saver = Saver::new(file.clone(), false);
        saver.autosave(&data);
        saver.shutdown(&data);
        assert_eq!(AppData::load(&file).unwrap().settings.room, "donjon");
        assert!(saver.error().is_none());
        // A folder in place of the file makes the write fail: the error is reported, not lost.
        let wrong = root.join("folder.json");
        fs::create_dir_all(&wrong).unwrap();
        let mut saver = Saver::new(wrong, false);
        saver.autosave(&data);
        if let Some(worker) = saver.worker.take() {
            saver.queue = None;
            let _ = worker.join();
        }
        assert!(saver.error().is_some());
        let _ = fs::remove_dir_all(root);
    }
}
