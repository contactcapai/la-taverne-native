#[path = "addon_view.rs"]
mod view;
// Local addon snapshots deliberately live outside network Profile and AppData.
use crate::{
    addon::{self, Snapshot},
    model::{self, Card, Item},
};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

const MAX_SOURCES: usize = 20;
#[derive(Clone, Serialize, Deserialize)]
struct Source {
    path: PathBuf,
    snapshot: Option<Snapshot>,
    #[serde(skip)]
    error: String,
}
impl Source {
    fn accept(&mut self, result: Result<Snapshot, String>) -> bool {
        match result {
            Err(e) => self.error = e,
            Ok(mut snapshot) => {
                if self
                    .snapshot
                    .as_ref()
                    .is_some_and(|old| old.guid != snapshot.guid || old.realm != snapshot.realm)
                {
                    self.error = "Ce fichier correspond maintenant à un autre personnage. Retirer puis réimporter.".into();
                } else if self
                    .snapshot
                    .as_ref()
                    .is_some_and(|old| old.captured_at > snapshot.captured_at)
                {
                    self.error =
                        "Sauvegarde plus ancienne ignorée ; dernier relevé conservé.".into();
                } else {
                    self.error.clear();
                    if let Some(previous) = &self.snapshot {
                        snapshot.economy.merge_previous(&previous.economy);
                        if snapshot.diag.is_none() {
                            snapshot.diag = previous.diag.clone();
                        }
                    }
                    if self.snapshot.as_ref() != Some(&snapshot) {
                        self.snapshot = Some(snapshot);
                        return true;
                    }
                }
            }
        }
        false
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// Characters published in the group memory (kept on the group server, visible offline).
    #[serde(default)]
    published: Vec<PathBuf>,
    /// Keys of characters the player explicitly withdrew from the group memory. A character
    /// published from another PC stays published until it is listed here.
    #[serde(default)]
    withdrawn: Vec<String>,
    #[serde(default)]
    shared: Vec<PathBuf>,
    #[serde(default)]
    share_quests: bool,
    /// Publish the outing preparation (dungeon quests, lockouts, durability) of the published
    /// characters in the group memory (0.8). Off until ticked.
    #[serde(default)]
    share_prep: bool,
    #[serde(default)]
    main: Option<PathBuf>,
    #[serde(default)]
    wow_folder: Option<PathBuf>,
    sources: Vec<Source>,
    automatic: bool,
    /// Personal archive (Grimoire): off until a folder is chosen.
    #[serde(default)]
    grimoire: crate::grimoire::Settings,
}
type Batch = Vec<(PathBuf, Result<Snapshot, String>)>;
fn snapshot_cache(sources: &[Source]) -> Arc<[Snapshot]> {
    let mut unique = std::collections::BTreeMap::new();
    for snapshot in sources.iter().filter_map(|source| source.snapshot.as_ref()) {
        let key = (snapshot.realm.as_str(), snapshot.guid.as_str());
        if unique
            .get(&key)
            .is_none_or(|old: &&Snapshot| old.captured_at < snapshot.captured_at)
        {
            unique.insert(key, snapshot);
        }
    }
    unique.into_values().cloned().collect::<Vec<_>>().into()
}
/// Outing preparation of a character, as published when the player ticks it: dungeon quests
/// taken or done, running lockouts, equipment durability. Never gold, bags or bank.
pub fn prep_of(s: &Snapshot, now: i64) -> crate::group::Prep {
    let (cur, max) = s
        .equipment
        .iter()
        .filter_map(|i| i.durability.zip(i.durability_max))
        .fold((0u64, 0u64), |(c, m), (n, x)| (c + n as u64, m + x as u64));
    let (mut done, mut active) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for q in s.dungeons.iter().flat_map(|d| d.quests.iter()) {
        if done.len() + active.len() >= crate::group::MAX_PREP_QUESTS {
            break;
        }
        match q.status.as_str() {
            "done" => {
                done.insert(q.id);
            }
            "active" => {
                active.insert(q.id);
            }
            _ => {}
        }
    }
    let lockouts = s
        .running_lockouts(now)
        .into_iter()
        .take(crate::group::MAX_PREP_LOCKOUTS)
        .map(|l| crate::group::PrepLockout {
            name: l.name.chars().take(120).collect(),
            reset_at: l.reset_at,
            players: l.players.min(100),
            bosses: l.bosses.min(100),
            killed: l.killed.min(l.bosses.min(100)),
        })
        .collect();
    crate::group::Prep {
        captured_at: s.captured_at,
        durability: (max > 0).then(|| (cur * 100 / max).min(100) as u8),
        done: done.into_iter().collect(),
        active: active.into_iter().collect(),
        lockouts,
    }
}
fn relevant_quest(s: &Snapshot, q: &addon::Quest) -> bool {
    // Active/completed quests are authoritative. Catalogue entries are only candidates.
    if q.status == "active" || q.status == "done" {
        return true;
    }
    (q.faction.is_empty() || q.faction == "Both" || q.faction == s.faction)
        && q.requires <= s.level
        // The addon 0.7 class token first: a feminine French class name (« Guerrière ») is then no
        // longer missed.
        && (q.class_only.is_empty() || addon::class_token(&q.class_only) == s.class_token())
}
pub struct AddonPanel {
    cached_snapshots: Arc<[Snapshot]>,
    snapshots_revision: u64,
    /// The player's own entry in the group memory, as the server holds it.
    group_mine: Arc<Vec<crate::group::Character>>,
    installation: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    install_status: String,
    /// Folder of the installation in progress, and of one waiting for the game to close.
    install_folder: Option<PathBuf>,
    install_waiting: Option<PathBuf>,
    install_check: Instant,
    /// Version of the addon found in the game folder, re-read from time to time.
    installed_addon: Option<String>,
    version_check: Option<Instant>,
    view: view::View,
    discovery: Option<mpsc::Receiver<(PathBuf, Result<Vec<PathBuf>, String>)>>,
    saved: Saved,
    worker: Option<mpsc::Receiver<Batch>>,
    queued_refresh: bool,
    last_check: Instant,
    selected: Option<PathBuf>,
    search: String,
    pub status: String,
    grimoire: crate::grimoire::State,
}
impl Default for AddonPanel {
    fn default() -> Self {
        let path = model::data_dir().join("addon-local.json");
        let mut status = String::new();
        let mut saved = Saved::default();
        if path.exists() {
            let load = (|| -> Result<Saved, String> {
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .map_err(|e| e.to_string())?
                    .take(40_000_001)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 40_000_000 {
                    return Err("Cache des relevés trop volumineux".into());
                }
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())
            })();
            match load {
                Ok(mut state) => {
                    state.sources.truncate(MAX_SOURCES);
                    state
                        .shared
                        .retain(|p| state.sources.iter().any(|s| &s.path == p));
                    state.shared.truncate(8);
                    for source in &mut state.sources {
                        if source
                            .snapshot
                            .as_ref()
                            .is_some_and(|s| s.validate().is_err())
                        {
                            source.snapshot = None;
                            source.error =
                                "Relevé en cache invalide : réimporter la sauvegarde.".into();
                        }
                    }
                    saved = state;
                }
                Err(e) => status = format!("Cache local non chargé : {e}"),
            }
        }
        let selected = saved.sources.first().map(|s| s.path.clone());
        let cached_snapshots = snapshot_cache(&saved.sources);
        Self {
            cached_snapshots,
            snapshots_revision: 1,
            group_mine: Arc::default(),
            installation: None,
            install_status: String::new(),
            install_folder: None,
            install_waiting: None,
            install_check: Instant::now(),
            installed_addon: None,
            version_check: None,
            view: Default::default(),
            discovery: None,
            saved,
            worker: None,
            queued_refresh: false,
            last_check: Instant::now() - Duration::from_secs(15),
            selected,
            search: String::new(),
            status,
            grimoire: Default::default(),
        }
    }
}
impl AddonPanel {
    pub fn preview_economy(&mut self) {
        let mut s = addon::parse_saved_variables(include_bytes!(
            "../addon/tests/generated-economy-snapshot.lua"
        ))
        .unwrap();
        s.captured_at = chrono::Utc::now().timestamp() - 600;
        for r in &mut s.economy.recipes {
            r.captured_at = s.captured_at;
        }
        for p in &mut s.economy.prices {
            p.captured_at = s.captured_at;
        }
        self.saved.sources = vec![Source {
            path: PathBuf::from("demo-economy.lua"),
            snapshot: Some(s),
            error: String::new(),
        }];
        self.rebuild_snapshot_cache();
    }
    /// Render checks only: a main character, a reroll and a few outings.
    pub fn preview_roster(&mut self) {
        self.preview_economy();
        let first = self.saved.sources[0].clone();
        let mut second = first.clone();
        second.path = PathBuf::from("demo-reroll.lua");
        if let Some(s) = &mut second.snapshot {
            s.name = "Zarok".into();
            s.guid = format!("{}-reroll", s.guid);
            s.level = 24;
        }
        self.saved.main = Some(first.path.clone());
        self.selected = Some(first.path.clone());
        self.saved.sources.push(second);
        self.rebuild_snapshot_cache();
        self.preview_planner();
        let seen = chrono::Utc::now().timestamp();
        let alt = |name: &str, race: &str, class: &str, level, xp, money, zone: &str, professions: &[(&str, u32)], age| crate::alts::Alt {
            name: name.into(),
            class: class.into(),
            race: race.into(),
            level,
            xp,
            xp_max: 100,
            rested: if level > 1 { 82_816 } else { 0 },
            resting: level != 20,
            zone: zone.into(),
            money,
            professions: professions.iter().map(|(n, r)| (n.to_string(), *r)).collect(),
            seen: seen - age,
            ..Default::default()
        };
        self.view.alts.list = vec![
            alt("Groki Schlingue", "Scourge", "PALADIN", 47, 73, 328_596, "Tanaris", &[("Cuisine", 255), ("Minage", 254), ("Pêche", 233), ("Forge", 216), ("Secourisme", 142)], 3_600),
            alt("Groki Bank", "Tauren", "DRUID", 1, 25, 11_738, "Thunder Bluff", &[], 90_000),
            alt("Groki Frappe", "Orc", "WARRIOR", 20, 52, 35_523, "Fossoyeuse", &[("Minage", 113), ("Secourisme", 111), ("Ingénierie", 101), ("Cuisine", 80)], 93_000),
            alt("Élodie Test", "Human", "WARLOCK", 25, 10, 123_456, "Durotar", &[("Couture", 120), ("Enchantement", 95)], 200_000),
        ];
    }
    /// Render checks only: one character published from another PC.
    pub fn preview_elsewhere(&mut self) {
        use crate::group::{Character, Profession, Recipe};
        let at = chrono::Utc::now().timestamp() - 7200;
        self.group_mine = Arc::new(vec![Character {
            key: "Forever:demo-autre-pc".into(),
            name: "Thalya Brumelune".into(),
            realm: "Forever".into(),
            level: 42,
            race: "Troll".into(),
            class_name: "Chasseur".into(),
            faction: "Horde".into(),
            captured_at: at,
            main: false,
            prep: None,
            professions: vec![
                Profession {
                    name: "Travail du cuir".into(),
                    rank: 210,
                    max_rank: 225,
                },
                Profession {
                    name: "Dépeçage".into(),
                    rank: 225,
                    max_rank: 225,
                },
            ],
            recipes: (1..=18)
                .map(|id| Recipe {
                    id,
                    name: format!("Recette {id}"),
                    profession: "Travail du cuir".into(),
                    item_id: 0,
                    captured_at: at,
                })
                .collect(),
        }]);
    }
    pub fn snapshots(&self) -> Arc<[Snapshot]> {
        Arc::clone(&self.cached_snapshots)
    }
    pub fn snapshots_revision(&self) -> u64 {
        self.snapshots_revision
    }
    fn rebuild_snapshot_cache(&mut self) {
        self.cached_snapshots = snapshot_cache(&self.saved.sources);
        self.snapshots_revision = self.snapshots_revision.wrapping_add(1);
    }
    pub fn install_addon(&mut self, folder: PathBuf) {
        if self.installation.is_some() {
            return;
        }
        let target = folder.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("taverne-addon-install".into())
            .spawn(move || {
                let _ = tx.send(crate::addon_install::install(&folder));
            }) {
            Ok(_) => {
                self.installation = Some(rx);
                self.install_folder = Some(target);
                self.install_waiting = None;
                self.install_status = "Installation de l'addon…".into();
            }
            Err(e) => self.install_status = format!("Installation indisponible : {e}"),
        }
    }
    /// Projection published in the group memory: identity, professions and learned recipes
    /// of the characters the player ticked. No bags, no equipment, no paths.
    pub fn group_characters(&self) -> Vec<crate::group::Character> {
        use crate::group::{Character, Profession, Recipe, MAX_CHARACTERS, MAX_RECIPES};
        // Limits are in bytes on the wire: cut on a character boundary.
        fn fit(text: &str, max: usize) -> String {
            let clean = model::clean_text(text, max);
            let mut end = clean.len().min(max);
            while !clean.is_char_boundary(end) {
                end -= 1;
            }
            clean[..end].to_string()
        }
        let now = chrono::Utc::now().timestamp();
        let mut latest: std::collections::BTreeMap<String, Character> = Default::default();
        for source in self
            .saved
            .sources
            .iter()
            .filter(|source| self.saved.published.contains(&source.path))
        {
            let Some(s) = source.snapshot.as_ref() else {
                continue;
            };
            let mut seen = std::collections::BTreeSet::new();
            let mut character = Character {
                key: fit(&format!("{}:{}", s.realm, s.guid), 140),
                name: fit(&view::display_name(source, s), 81),
                realm: fit(&s.realm, 80),
                level: s.level,
                race: fit(&s.race, 64),
                class_name: fit(&s.class_name, 64),
                faction: fit(&s.faction, 40),
                captured_at: s.captured_at,
                main: self.saved.main.as_ref() == Some(&source.path),
                prep: self.saved.share_prep.then(|| prep_of(s, now)),
                professions: s
                    .professions
                    .iter()
                    .take(10)
                    .map(|p| Profession {
                        name: fit(&p.name, 64),
                        rank: p.rank,
                        max_rank: p.max_rank,
                    })
                    .collect(),
                recipes: s
                    .economy
                    .recipes
                    .iter()
                    .filter(|r| seen.insert(r.id))
                    .take(MAX_RECIPES)
                    .map(|r| Recipe {
                        id: r.id,
                        name: fit(&r.name, 120),
                        profession: fit(&r.profession, 64),
                        item_id: r.item_id,
                        captured_at: r.captured_at,
                    })
                    .collect(),
            };
            // One invalid character must never block the others.
            if character.valid(now)
                && latest
                    .get(&character.key)
                    .is_none_or(|old| old.captured_at <= character.captured_at)
            {
                // The same character imported from two files stays the main one.
                character.main |= latest.get(&character.key).is_some_and(|old| old.main);
                latest.insert(character.key.clone(), character);
            } else if character.main {
                if let Some(kept) = latest.get_mut(&character.key) {
                    kept.main = true;
                }
            }
        }
        latest.into_values().take(MAX_CHARACTERS).collect()
    }
    /// (installed, bundled) when the addon in the game folder is older than the application's.
    pub fn outdated_addon(&self) -> Option<(String, String)> {
        let bundled = crate::addon_install::bundled_version();
        self.installed_addon
            .clone()
            .filter(|installed| crate::addon_install::outdated(installed, &bundled))
            .map(|installed| (installed, bundled))
    }
    pub fn install_status(&self) -> &str {
        &self.install_status
    }
    pub fn install_busy(&self) -> bool {
        self.installation.is_some() || self.install_waiting.is_some()
    }
    /// Updates the addon in the game folder already known to the application.
    pub fn update_addon(&mut self) {
        if let Some(folder) = self.saved.wow_folder.clone() {
            self.install_addon(folder);
        }
    }
    pub fn cancel_waiting_install(&mut self) {
        if self.install_waiting.take().is_some() {
            self.install_status = "Mise à jour en attente annulée.".into();
        }
    }
    pub fn unpublish_all(&mut self) {
        // Also withdraw what another PC published: the request to the server may fail.
        let kept: Vec<String> = self.group_mine.iter().map(|c| c.key.clone()).collect();
        if !self.saved.published.is_empty() || !kept.is_empty() {
            self.saved.published.clear();
            for key in kept {
                self.withdraw(key);
            }
            self.save();
        }
    }
    fn withdraw(&mut self, key: String) {
        self.saved.withdrawn.retain(|k| k != &key);
        self.saved.withdrawn.push(key);
        // Bounded: only the most recent decisions matter.
        let extra = self.saved.withdrawn.len().saturating_sub(64);
        self.saved.withdrawn.drain(..extra);
    }
    /// What the server holds for this player; drives the cards of characters that have no
    /// snapshot on this PC.
    pub fn observe_group_mine(&mut self, mine: Arc<Vec<crate::group::Character>>) {
        if !Arc::ptr_eq(&self.group_mine, &mine) {
            self.group_mine = mine;
        }
    }
    fn local_keys(&self) -> std::collections::BTreeSet<String> {
        self.saved
            .sources
            .iter()
            .filter_map(|source| source.snapshot.as_ref())
            .map(|s| format!("{}:{}", s.realm, s.guid))
            .collect()
    }
    /// The player's published characters that have no snapshot on this PC.
    fn elsewhere(&self) -> Vec<crate::group::Character> {
        let local = self.local_keys();
        self.group_mine
            .iter()
            .filter(|c| !local.contains(&c.key) && !self.saved.withdrawn.contains(&c.key))
            .cloned()
            .collect()
    }
    /// Whether this character is in the group memory, from this PC or another one.
    fn is_published(&self, path: &std::path::Path, key: &str) -> bool {
        self.saved.published.iter().any(|p| p == path)
            || (self.group_mine.iter().any(|c| c.key == key)
                && !self.saved.withdrawn.iter().any(|k| k == key))
    }
    /// Everything the group memory needs from this PC.
    pub fn group_choice(&self) -> crate::group_sync::Choice {
        crate::group_sync::Choice {
            ticked: self.group_characters(),
            local: self.local_keys(),
            withdrawn: self.saved.withdrawn.iter().cloned().collect(),
        }
    }
    pub fn shared_adventures(&self) -> Vec<crate::model::shared_adventures::SharedAdventure> {
        use crate::model::shared_adventures::*;
        let values = self
            .saved
            .sources
            .iter()
            .filter(|source| self.saved.shared.contains(&source.path))
            .filter_map(|source| {
                let s = source.snapshot.as_ref()?;
                let mut quests = if self.saved.share_quests {
                    s.dungeons
                        .iter()
                        .flat_map(|d| {
                            d.quests
                                .iter()
                                .filter(|q| relevant_quest(s, q))
                                .map(move |q| (d, q))
                        })
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                quests.sort_by_key(|(_, q)| match q.status.as_str() {
                    "active" => 0,
                    "todo" => 1,
                    "done" => 2,
                    _ => 3,
                });
                Some(SharedAdventure {
                    key: format!("{}:{}", s.realm, s.guid),
                    name: view::display_name(source, s),
                    realm: s.realm.clone(),
                    level: s.level,
                    race: s.race.clone(),
                    class_name: s.class_name.clone(),
                    faction: s.faction.clone(),
                    captured_at: s.captured_at,
                    main: self.saved.main.as_ref() == Some(&source.path),
                    equipment: s
                        .equipment
                        .iter()
                        .map(|i| SharedItem {
                            id: i.id,
                            name: i.name.clone(),
                            slot: i.slot,
                        })
                        .collect(),
                    professions: s
                        .professions
                        .iter()
                        .map(|p| SharedProfession {
                            name: p.name.clone(),
                            rank: p.rank,
                            max_rank: p.max_rank,
                        })
                        .collect(),
                    quests_total: quests.len() as u32,
                    quests: quests
                        .into_iter()
                        .take(100)
                        .map(|(d, q)| SharedQuest {
                            id: q.id,
                            name: q.name.clone(),
                            dungeon: d.name.clone(),
                            status: q.status.clone(),
                        })
                        .collect(),
                })
            })
            .collect();
        bounded_adventures(values)
    }
    pub fn local_quest_ids(&self) -> Vec<u64> {
        self.saved
            .sources
            .iter()
            .filter(|source| self.selected.as_ref() == Some(&source.path))
            .filter_map(|source| source.snapshot.as_ref())
            .flat_map(|s| {
                s.dungeons
                    .iter()
                    .flat_map(move |d| d.quests.iter().filter(move |q| relevant_quest(s, q)))
            })
            .filter(|q| q.status == "active" || q.status == "todo")
            .map(|q| q.id)
            .collect()
    }
    pub fn connect_folder(&mut self, folder: PathBuf) {
        if self.discovery.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("taverne-wow-discovery".into())
            .spawn(move || {
                let result = crate::addon_discovery::discover(&folder);
                let _ = tx.send((folder, result));
            }) {
            Ok(_) => {
                self.discovery = Some(rx);
                self.status.clear();
            }
            Err(e) => self.status = format!("Recherche indisponible : {e}"),
        }
    }
    fn save(&mut self) {
        let result = (|| -> Result<(), String> {
            let dir = model::data_dir();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let bytes = serde_json::to_vec(&self.saved).map_err(|e| e.to_string())?;
            if bytes.len() > 40_000_000 {
                return Err("Cache trop volumineux".into());
            }
            let temporary = dir.join("addon-local.json.tmp");
            std::fs::write(&temporary, bytes).map_err(|e| e.to_string())?;
            std::fs::rename(temporary, dir.join("addon-local.json")).map_err(|e| e.to_string())
        })();
        if let Err(e) = result {
            self.status = format!("Relevés non enregistrés : {e}");
        }
    }
    pub fn add_path(&mut self, path: PathBuf) {
        if !self.saved.sources.iter().any(|s| s.path == path) {
            if self.saved.sources.len() >= MAX_SOURCES {
                self.status = "20 sauvegardes maximum. Retirer un ancien relevé.".into();
                return;
            }
            self.saved.sources.push(Source {
                path: path.clone(),
                snapshot: None,
                error: String::new(),
            });
        }
        self.selected = Some(path);
        self.queued_refresh = true;
        self.last_check = Instant::now() - Duration::from_secs(15);
        self.save();
        self.refresh();
    }
    fn refresh(&mut self) {
        if self.saved.sources.is_empty() {
            self.queued_refresh = false;
            return;
        }
        if self.worker.is_some() {
            return;
        }
        let paths: Vec<_> = self.saved.sources.iter().map(|s| s.path.clone()).collect();
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("taverne-addon-import".into())
            .spawn(move || {
                let results = paths
                    .into_iter()
                    .map(|p| {
                        let result = addon::read_snapshot(&p);
                        (p, result)
                    })
                    .collect();
                let _ = tx.send(results);
            }) {
            Ok(_) => {
                self.worker = Some(rx);
                self.queued_refresh = false;
                self.last_check = Instant::now();
            }
            Err(e) => self.status = format!("Import indisponible : {e}"),
        }
    }
    pub fn poll(&mut self) {
        if let Some(result) = self
            .installation
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Installation interrompue. Réessayez.".into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            })
        {
            self.installation = None;
            self.version_check = None;
            match result {
                // The game is running: keep the request and carry it out when the game closes.
                Err(e) if e == crate::addon_install::GAME_OPEN && self.install_folder.is_some() => {
                    self.install_waiting = self.install_folder.take();
                    self.install_check = Instant::now();
                    self.install_status = "WoW est ouvert : l’addon sera mis à jour tout seul dès que vous quitterez le jeu. Laissez La Taverne ouverte.".into();
                }
                Ok(folder) => {
                    self.install_status=format!("Addon {} installé. Lancez WoW (ou relancez-le s’il était ouvert), activez La Taverne puis cliquez sur sa chope pour créer un relevé.", crate::addon_install::bundled_version());
                    self.saved.wow_folder = Some(folder.clone());
                    self.saved.automatic = true;
                    self.save();
                    self.connect_folder(folder);
                }
                Err(e) => self.install_status = e,
            }
        }
        // A request made while the game was running goes through once the game is closed.
        if self.installation.is_none()
            && self.install_waiting.is_some()
            && self.install_check.elapsed() >= Duration::from_secs(5)
        {
            self.install_check = Instant::now();
            if crate::addon_install::game_is_closed() {
                if let Some(folder) = self.install_waiting.take() {
                    self.install_addon(folder);
                }
            }
        }
        // Which addon version is in the game folder: looked up now and then, never every frame.
        if self
            .version_check
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(30))
        {
            self.version_check = Some(Instant::now());
            self.installed_addon = self
                .saved
                .wow_folder
                .as_deref()
                .and_then(crate::addon_install::installed_version);
        }
        if let Some(result) = self.discovery.as_ref().map(|rx| rx.try_recv()) {
            match result {
                Ok((folder, result)) => {
                    self.discovery = None;
                    match result {
                        Ok(paths) => {
                            self.saved.wow_folder = Some(folder);
                            self.saved.automatic = true;
                            let count = paths.len();
                            let mut skipped = 0;
                            for path in paths {
                                if !self.saved.sources.iter().any(|s| s.path == path) {
                                    if self.saved.sources.len() >= MAX_SOURCES {
                                        skipped += 1;
                                        continue;
                                    }
                                    self.saved.sources.push(Source {
                                        path,
                                        snapshot: None,
                                        error: String::new(),
                                    });
                                }
                            }
                            if self.selected.is_none() {
                                self.selected = self.saved.sources.first().map(|s| s.path.clone());
                            }
                            self.status = if count == 0 {
                                "WoW est connecté. Dans le jeu, tapez /taverne capture, puis cliquez sur Actualiser.".into()
                            } else if skipped > 0 {
                                format!("{count} personnages détectés ; {skipped} non ajoutés (limite de 20).")
                            } else {
                                format!("WoW connecté · {count} personnage(s) détecté(s).")
                            };
                            self.queued_refresh = true;
                            self.save();
                        }
                        Err(e) => self.status = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.discovery = None;
                    self.status = "Recherche interrompue. Réessayez Connecter mon WoW.".into();
                }
                _ => {}
            }
        }
        let result = self.worker.as_ref().map(|rx| rx.try_recv());
        match result {
            Some(Ok(batch)) => {
                self.worker = None;
                let mut changed = false;
                for (path, result) in batch {
                    let Some(source) = self.saved.sources.iter_mut().find(|s| s.path == path)
                    else {
                        continue;
                    };
                    changed |= source.accept(result);
                }
                if changed {
                    self.rebuild_snapshot_cache();
                    self.save();
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.worker = None;
                self.status = "Lecture interrompue. Réessayer l'import.".into();
            }
            _ => {}
        }
        if self.saved.automatic
            && self.last_check.elapsed() >= Duration::from_secs(10)
            && self.discovery.is_none()
        {
            self.last_check = Instant::now();
            if let Some(folder) = self.saved.wow_folder.clone() {
                self.connect_folder(folder);
            } else {
                self.refresh();
            }
        }
        if self.queued_refresh {
            self.refresh();
        }
        self.grimoire.poll_guide();
        if self.saved.grimoire.enabled || self.grimoire.busy() {
            let paths: Vec<PathBuf> = self.saved.sources.iter().map(|s| s.path.clone()).collect();
            self.grimoire
                .poll(&self.saved.grimoire, &paths, self.saved.wow_folder.as_deref());
        }
    }
    /// The Polestar guide just received, to put on the clipboard (once).
    pub fn take_guide(&mut self) -> Option<String> {
        self.grimoire.take_guide()
    }
    pub fn set_archive_folder(&mut self, folder: PathBuf) {
        self.saved.grimoire.enabled = true;
        self.saved.grimoire.folder = Some(folder);
        self.grimoire.reset();
        self.save();
    }
    fn set_archive_enabled(&mut self, enabled: bool) {
        self.saved.grimoire.enabled = enabled && self.saved.grimoire.folder.is_some();
        self.grimoire.reset();
        self.save();
    }
}

pub fn same_character_name(card: &Card, s: &Snapshot) -> bool {
    card.display_name().trim().to_lowercase() == s.name.trim().to_lowercase()
}
pub fn apply_to_card(card: &mut Card, s: &Snapshot) -> Result<(), String> {
    s.validate()?;
    if !same_character_name(card, s) {
        return Err("Le nom du personnage ne correspond pas.".into());
    }
    card.level = s.level;
    card.equipment = s
        .equipment
        .iter()
        .map(|i| Item {
            id: Some(i.id),
            name: i.name.clone(),
            slot: slot_name(i.slot).into(),
            ..Default::default()
        })
        .collect();
    card.retrieved_at = Some(format!("Addon La Taverne · {}", s.date()));
    Ok(())
}
fn slot_name(slot: u32) -> &'static str {
    match slot {
        1 => "Tête",
        2 => "Cou",
        3 => "Épaules",
        4 => "Chemise",
        5 => "Torse",
        6 => "Taille",
        7 => "Jambes",
        8 => "Pieds",
        9 => "Poignets",
        10 => "Mains",
        11 => "Doigt 1",
        12 => "Doigt 2",
        13 => "Bijou 1",
        14 => "Bijou 2",
        15 => "Dos",
        16 => "Main droite",
        17 => "Main gauche",
        18 => "Distance",
        19 => "Tabard",
        _ => "Objet",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_snapshots_deduplicate_newest_and_remove_missing_characters() {
        let older = addon::parse_saved_variables(include_bytes!(
            "../addon/tests/generated-economy-snapshot.lua"
        ))
        .unwrap();
        let mut newer = older.clone();
        newer.captured_at += 1;
        newer.bags.clear();
        let mut sources = vec![
            Source {
                path: "older.lua".into(),
                snapshot: Some(older),
                error: String::new(),
            },
            Source {
                path: "newer.lua".into(),
                snapshot: Some(newer.clone()),
                error: String::new(),
            },
        ];
        let first = snapshot_cache(&sources);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0], newer);
        sources.clear();
        assert!(snapshot_cache(&sources).is_empty());
        assert_eq!(first[0], newer);
    }
    #[test]
    fn common_quest_candidates_respect_character_restrictions() {
        let mut s = sample();
        // Without the addon 0.7 token, a feminine class name is still recognised.
        s.class_file.clear();
        s.class_name = "Druidesse".into();
        s.faction = "Horde".into();
        let mut q = addon::Quest {
            id: 1,
            name: "Test".into(),
            pickup: String::new(),
            objective: String::new(),
            note: String::new(),
            faction: "Horde".into(),
            class_only: "DRUID".into(),
            requires: 1,
            status: "todo".into(),
            steps: Vec::new(),
        };
        assert!(relevant_quest(&s, &q));
        q.faction = "Alliance".into();
        assert!(!relevant_quest(&s, &q));
        q.faction = "Both".into();
        q.requires = s.level + 1;
        assert!(!relevant_quest(&s, &q));
        q.requires = 1;
        q.class_only = "WARRIOR".into();
        assert!(!relevant_quest(&s, &q));
        q.status = "active".into();
        assert!(relevant_quest(&s, &q));
    }
    fn sample() -> Snapshot {
        addon::parse_saved_variables(include_bytes!("../addon/tests/generated-snapshot.lua"))
            .unwrap()
    }
    #[test]
    fn addon_import_keeps_last_good_snapshot_on_failure_stale_or_identity_change() {
        let s = sample();
        let mut source = Source {
            path: PathBuf::from("fixture.lua"),
            snapshot: Some(s.clone()),
            error: String::new(),
        };
        assert!(!source.accept(Err("Fichier en cours d'écriture".into())));
        let mut old = s.clone();
        old.captured_at -= 1;
        assert!(!source.accept(Ok(old)));
        let mut other = s.clone();
        other.guid = "Player-2-DEF".into();
        assert!(!source.accept(Ok(other)));
        assert_eq!(source.snapshot.as_ref(), Some(&s));
        let mut updated = s.clone();
        updated.bags[0].count = 8;
        assert!(source.accept(Ok(updated.clone()))); // Even within the same second.
        assert_eq!(source.snapshot, Some(updated));
        assert!(source.error.is_empty());
    }
    #[test]
    fn addon_enrichment_preserves_identity_and_does_not_add_private_inventory() {
        let s = sample();
        let mut card = Card {
            id: 42,
            name: "Élodie".into(),
            surname: "Test".into(),
            avatar: "https://example.test/avatar.png".into(),
            ..Default::default()
        };
        apply_to_card(&mut card, &s).unwrap();
        assert_eq!(card.id, 42);
        assert_eq!(card.level, 25);
        assert_eq!(card.avatar, "https://example.test/avatar.png");
        assert_eq!(card.equipment[0].id, Some(123));
        let json = serde_json::to_value(&card).unwrap();
        assert!(json.get("bags").is_none());
        assert!(json.get("professions").is_none());
        card.name = "Autre".into();
        assert!(apply_to_card(&mut card, &s).is_err());
    }
    #[test]
    fn addon_panel_renders_without_network_or_game() {
        let path = PathBuf::from("fixture.lua");
        let mut panel = AddonPanel {
            cached_snapshots: vec![sample()].into(),
            snapshots_revision: 1,
            group_mine: Arc::default(),
            installation: None,
            install_status: String::new(),
            install_folder: None,
            install_waiting: None,
            install_check: Instant::now(),
            installed_addon: None,
            version_check: None,
            view: Default::default(),
            discovery: None,
            saved: Saved {
                shared: Vec::new(),
                share_quests: false,
                share_prep: false,
                main: None,
                wow_folder: None,
                sources: vec![Source {
                    path: path.clone(),
                    snapshot: Some(sample()),
                    error: String::new(),
                }],
                published: vec![],
                withdrawn: vec![],
                automatic: false,
                grimoire: Default::default(),
            },
            worker: None,
            queued_refresh: false,
            last_check: Instant::now(),
            selected: Some(path),
            search: String::new(),
            status: String::new(),
            grimoire: Default::default(),
        };
        let ctx = egui::Context::default();
        // The notebook draws its title in the theme's own font family.
        crate::ui_theme::apply(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let (browse, apply) = panel.draw(ui, false, None);
                assert!(browse.is_none() && apply.is_none());
            });
        });
        assert!(panel.worker.is_none());
        // Importing a character never silently publishes it or its inventory.
        assert!(panel.shared_adventures().is_empty());
        panel.saved.shared.push(PathBuf::from("fixture.lua"));
        let shared = panel.shared_adventures();
        assert_eq!(shared.len(), 1);
        assert!(shared[0].quests.is_empty());
        let encoded = serde_json::to_value(&shared).unwrap();
        assert!(encoded[0].get("bags").is_none());
        assert!(encoded[0].get("path").is_none());
        panel.saved.shared.clear();
        assert!(panel.shared_adventures().is_empty());
    }
    #[test]
    fn group_projection_publishes_only_ticked_characters_without_private_data() {
        let path = PathBuf::from("fixture-economy.lua");
        let mut snapshot = addon::parse_saved_variables(include_bytes!(
            "../addon/tests/generated-economy-snapshot.lua"
        ))
        .unwrap();
        snapshot.captured_at = chrono::Utc::now().timestamp() - 600;
        for recipe in &mut snapshot.economy.recipes {
            recipe.captured_at = snapshot.captured_at;
        }
        snapshot.guild = "Guilde très privée".into();
        snapshot.bags = vec![addon::ExportItem {
            id: 4242,
            name: "Trésor caché du sac".into(),
            slot: 1,
            count: 3,
            bag: 0,
            durability: None,
            durability_max: None,
        }];
        snapshot.equipment = vec![addon::ExportItem {
            id: 4343,
            name: "Épée portée en secret".into(),
            slot: 16,
            count: 1,
            bag: 0,
            durability: None,
            durability_max: None,
        }];
        let mut panel = AddonPanel {
            cached_snapshots: Arc::default(),
            snapshots_revision: 1,
            group_mine: Arc::default(),
            installation: None,
            install_status: String::new(),
            install_folder: None,
            install_waiting: None,
            install_check: Instant::now(),
            installed_addon: None,
            version_check: None,
            view: Default::default(),
            discovery: None,
            saved: Saved {
                shared: vec![path.clone()],
                share_quests: true,
                share_prep: false,
                main: Some(path.clone()),
                wow_folder: None,
                sources: vec![
                    Source {
                        path: path.clone(),
                        snapshot: Some(snapshot.clone()),
                        error: String::new(),
                    },
                    // The same character imported twice counts once.
                    Source {
                        path: PathBuf::from("copie.lua"),
                        snapshot: Some(snapshot.clone()),
                        error: String::new(),
                    },
                ],
                published: vec![],
                withdrawn: vec![],
                automatic: false,
                grimoire: Default::default(),
            },
            worker: None,
            queued_refresh: false,
            last_check: Instant::now(),
            selected: None,
            search: String::new(),
            status: String::new(),
            grimoire: Default::default(),
        };
        // Sharing in the voice room is a separate consent: nothing is published by default.
        assert!(panel.group_characters().is_empty());
        panel.saved.published = vec![path, PathBuf::from("copie.lua")];
        let characters = panel.group_characters();
        assert_eq!(characters.len(), 1);
        let published = &characters[0];
        assert!(published.main && published.valid(chrono::Utc::now().timestamp()));
        assert_eq!(published.recipes.len(), snapshot.economy.recipes.len());
        assert_eq!(published.professions.len(), snapshot.professions.len());
        let wire = serde_json::to_string(&characters).unwrap();
        for private in [
            "bags",
            "equipment",
            "guid\"",
            "prices",
            "copper",
            "fixture",
            "guild",
            "Guilde très privée",
        ] {
            assert!(!wire.contains(private), "{private} must not be published");
        }
        for item in snapshot.bags.iter().chain(&snapshot.equipment) {
            assert!(!wire.contains(&item.name), "{} must stay private", item.name);
        }
    }
    #[test]
    fn addon_new_source_is_not_lost_when_an_import_is_already_running() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut panel = AddonPanel {
            cached_snapshots: Arc::default(),
            snapshots_revision: 1,
            group_mine: Arc::default(),
            installation: None,
            install_status: String::new(),
            install_folder: None,
            install_waiting: None,
            install_check: Instant::now(),
            installed_addon: None,
            version_check: None,
            view: Default::default(),
            discovery: None,
            saved: Saved {
                shared: Vec::new(),
                share_quests: false,
                share_prep: false,
                main: None,
                wow_folder: None,
                sources: vec![Source {
                    path: PathBuf::from(concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/addon/tests/generated-snapshot.lua"
                    )),
                    snapshot: None,
                    error: String::new(),
                }],
                published: vec![],
                withdrawn: vec![],
                automatic: false,
                grimoire: Default::default(),
            },
            worker: Some(rx),
            queued_refresh: true,
            last_check: Instant::now(),
            selected: None,
            search: String::new(),
            status: String::new(),
            grimoire: Default::default(),
        };
        panel.poll();
        assert!(panel.queued_refresh);
        tx.send(vec![]).unwrap();
        panel.poll();
        assert!(panel.worker.is_some());
        assert!(!panel.queued_refresh);
        // Drop the receiver without applying results: this test never writes a cache.
    }
}
