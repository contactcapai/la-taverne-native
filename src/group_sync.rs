//! Client side of the group memory: publishes the characters the player chose, keeps a copy
//! of what the group published, and turns it into rows for the workshop.
use crate::{
    addon,
    group::{self, Action, Character, Group, Reply},
    model,
};
use std::{
    collections::BTreeSet,
    hash::{Hash, Hasher},
    io::Read,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

const LIST_EVERY: Duration = Duration::from_secs(300);
const AFTER_FAILURE: Duration = Duration::from_secs(300);
const AFTER_OLD_SERVER: Duration = Duration::from_secs(1800);
/// A little more than the server's own gap between two publications.
const PUBLISH_EVERY: Duration = Duration::from_secs(group::PUBLISH_GAP as u64 + 10);
const CACHE_FILE: &str = "group-cache.json";

/// One recipe known by a friend's published character.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupRow {
    pub key: String,
    pub owner: String,
    pub recipe: addon::Recipe,
}

/// One published character, as the artisans page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Artisan {
    pub name: String,
    /// The friend's name; empty for the player's own characters.
    pub player: String,
    /// Published by the player from another PC.
    pub own: bool,
    pub class_name: String,
    pub level: u32,
    pub captured_at: i64,
    /// Name, rank, maximum rank, number of recipes recorded.
    pub professions: Vec<(String, u32, u32, usize)>,
}

/// Friends' characters, and the player's own ones that have no snapshot on this PC.
pub fn artisans(group: &Group, me: &str, local: &BTreeSet<String>) -> Vec<Artisan> {
    let mut found = vec![];
    for member in &group.members {
        let own = member.actor == me;
        for character in &member.characters {
            if own && local.contains(&character.key) {
                continue;
            }
            let mut professions: Vec<_> = character
                .professions
                .iter()
                .map(|p| {
                    let recipes = character
                        .recipes
                        .iter()
                        .filter(|r| r.profession == p.name)
                        .count();
                    (p.name.clone(), p.rank, p.max_rank, recipes)
                })
                .collect();
            professions.sort_by(|a, b| b.1.cmp(&a.1));
            found.push(Artisan {
                name: character.name.clone(),
                player: if own { String::new() } else { member.player.clone() },
                own,
                class_name: character.class_name.clone(),
                level: character.level,
                captured_at: character.captured_at,
                professions,
            });
        }
    }
    found.sort_by(|a, b| (a.own, &a.player, &a.name).cmp(&(b.own, &b.player, &b.name)));
    found
}

/// What this PC wants in the player's entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// Characters ticked on this PC, built from its own snapshots.
    pub ticked: Vec<Character>,
    /// Keys of every character that has a snapshot on this PC, ticked or not.
    pub local: BTreeSet<String>,
    /// Keys the player explicitly withdrew from the group memory.
    pub withdrawn: BTreeSet<String>,
}

/// The entry to publish: what is ticked here, plus what the player published from another PC
/// and never withdrew. Without this, a second PC with no snapshot would erase the entry.
pub fn merged(choice: &Choice, mine: &[Character]) -> Vec<Character> {
    let mut entry: Vec<Character> = choice
        .ticked
        .iter()
        .map(|local| {
            // The other PC may hold a more recent capture of the same character.
            mine.iter()
                .find(|kept| kept.key == local.key && kept.captured_at > local.captured_at)
                .unwrap_or(local)
                .clone()
        })
        .collect();
    for kept in mine {
        if !choice.withdrawn.contains(&kept.key) && !entry.iter().any(|c| c.key == kept.key) {
            entry.push(kept.clone());
        }
    }
    entry.truncate(group::MAX_CHARACTERS);
    entry
}

#[derive(Clone, Copy, PartialEq)]
enum Pending {
    List,
    Publish(u64),
    Forget,
}

pub struct GroupSync {
    api: String,
    code: String,
    player: String,
    token: String,
    pub group: Group,
    pub status: String,
    worker: Option<mpsc::Receiver<Result<Reply, String>>>,
    pending: Pending,
    next_list: Instant,
    next_publish: Instant,
    /// Fingerprint of the last entry the server accepted during this session.
    sent: Option<u64>,
    /// Bumped whenever `rows` changes, so the workshop knows when to rebuild.
    pub revision: u64,
    rows: Arc<Vec<GroupRow>>,
    /// The server answered during this session: only then is the player's entry known, and
    /// only then may it be replaced.
    listed: bool,
    /// Keys of the characters that have a snapshot on this PC.
    local: BTreeSet<String>,
    /// The player's own entry as the server holds it.
    mine: Arc<Vec<Character>>,
    artisans: Arc<Vec<Artisan>>,
}

fn fingerprint(characters: &[Character]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_vec(characters)
        .unwrap_or_default()
        .hash(&mut hasher);
    hasher.finish()
}

/// Whether the entry on the server must be replaced by `desired`.
fn must_publish(desired: &[Character], sent: Option<u64>, server_has_me: bool) -> bool {
    if desired.is_empty() {
        // Nothing to publish: only act if an entry is still on the server.
        return server_has_me && sent != Some(fingerprint(desired));
    }
    sent != Some(fingerprint(desired))
}

/// Recipes published by friends, and by the player from another PC (characters with no
/// snapshot here, listed in `local`): one row per character and recipe.
pub fn rows(group: &Group, me: &str, local: &BTreeSet<String>) -> Vec<GroupRow> {
    let mut rows = vec![];
    for member in &group.members {
        let own = member.actor == me;
        let short: String = member.actor.chars().take(12).collect();
        for character in &member.characters {
            if own && local.contains(&character.key) {
                continue;
            }
            for recipe in &character.recipes {
                rows.push(GroupRow {
                    key: format!("group:{short}:{}:{}", character.key, recipe.id),
                    owner: if own {
                        format!("{} (vous · autre PC)", character.name)
                    } else {
                        format!("{} ({})", character.name, member.player)
                    },
                    recipe: addon::Recipe {
                        id: recipe.id,
                        name: recipe.name.clone(),
                        profession: recipe.profession.clone(),
                        captured_at: recipe.captured_at,
                        item_id: recipe.item_id,
                        ..Default::default()
                    },
                });
            }
        }
    }
    rows
}

fn post(
    api: &str,
    code: &str,
    token: &str,
    player: &str,
    action: &Action,
) -> Result<Reply, String> {
    let root = reqwest::Url::parse(api).map_err(|_| "Adresse du serveur invalide")?;
    let local = matches!(root.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
    if !(root.scheme() == "https" || local && root.scheme() == "http")
        || !root.username().is_empty()
        || root.password().is_some()
        || root.query().is_some()
        || root.fragment().is_some()
    {
        return Err("Serveur HTTPS requis".into());
    }
    let body = serde_json::to_vec(
        &serde_json::json!({"code": code, "token": token, "player": player, "action": action}),
    )
    .map_err(|e| e.to_string())?;
    if body.len() > 500_000 {
        return Err("Fiche trop volumineuse pour être publiée.".into());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .post(root.join("/v1/group").map_err(|e| e.to_string())?)
        .header("Content-Type", "application/json")
        .body(body)
        .send()
        .map_err(|_| "Serveur indisponible.".to_string())?;
    let status = response.status();
    let mut bytes = vec![];
    response
        .take(group::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > group::MAX_BYTES {
        return Err("Réponse trop volumineuse".into());
    }
    if !status.is_success() {
        return Err(match status.as_u16() {
            404 => OLD_SERVER.into(),
            413 => "Fiche trop volumineuse pour le serveur.".into(),
            _ => serde_json::from_slice::<serde_json::Value>(&bytes)
                .ok()
                .and_then(|v| v["error"].as_str().map(|s| model::clean_text(s, 240)))
                .unwrap_or_else(|| format!("Serveur : {status}")),
        });
    }
    group::parse_reply(&bytes, chrono::Utc::now().timestamp())
}
const OLD_SERVER: &str = "Le serveur doit être mis à jour pour activer la mémoire du groupe.";

impl GroupSync {
    pub fn new(token: String) -> Self {
        let cached = std::fs::read(model::data_dir().join(CACHE_FILE))
            .ok()
            .and_then(|bytes| group::parse_reply(&bytes, chrono::Utc::now().timestamp()).ok());
        let group = match cached {
            Some(Reply::Full(group)) => group,
            _ => Group::default(),
        };
        let mut this = Self {
            api: String::new(),
            code: String::new(),
            player: String::new(),
            token,
            group,
            status: String::new(),
            worker: None,
            pending: Pending::List,
            next_list: Instant::now() + Duration::from_secs(4),
            next_publish: Instant::now() + Duration::from_secs(8),
            sent: None,
            revision: 0,
            rows: Arc::new(vec![]),
            listed: false,
            local: BTreeSet::new(),
            mine: Arc::new(vec![]),
            artisans: Arc::new(vec![]),
        };
        this.rebuild();
        this
    }
    pub fn me(&self) -> String {
        crate::adventures::actor(&self.token).unwrap_or_default()
    }
    pub fn rows(&self) -> Arc<Vec<GroupRow>> {
        Arc::clone(&self.rows)
    }
    /// Published characters for the artisans page.
    pub fn artisans(&self) -> Arc<Vec<Artisan>> {
        Arc::clone(&self.artisans)
    }
    /// The player's own published characters, wherever they were published from.
    pub fn mine(&self) -> Arc<Vec<Character>> {
        Arc::clone(&self.mine)
    }
    fn rebuild(&mut self) {
        let me = self.me();
        self.rows = Arc::new(rows(&self.group, &me, &self.local));
        self.artisans = Arc::new(artisans(&self.group, &me, &self.local));
        self.mine = Arc::new(
            self.group
                .members
                .iter()
                .find(|m| m.actor == me)
                .map(|m| m.characters.clone())
                .unwrap_or_default(),
        );
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn configure(&mut self, api: &str, code: &str, player: &str) {
        if self.api != api || self.code != code {
            // Another server or another group: what we hold belongs elsewhere.
            if !self.api.is_empty() {
                self.group = Group::default();
                self.rebuild();
            }
            self.worker = None;
            self.sent = None;
            self.listed = false;
            self.status.clear();
            self.next_list = Instant::now() + Duration::from_secs(2);
        }
        self.api = api.into();
        self.code = code.into();
        self.player = player.into();
    }
    pub fn set_token(&mut self, token: String) {
        self.token = token;
        self.sent = None;
        self.rebuild();
    }
    fn ready(&self) -> bool {
        (self.api.starts_with("https://") || self.api.starts_with("http://127.0.0.1"))
            && !self.code.trim().is_empty()
            && !self.token.is_empty()
    }
    /// Members, published characters, and how many of those are the player's own.
    pub fn summary(&self) -> (usize, usize, usize) {
        let me = self.me();
        (
            self.group.members.len(),
            self.group.members.iter().map(|m| m.characters.len()).sum(),
            self.group
                .members
                .iter()
                .filter(|m| m.actor == me)
                .map(|m| m.characters.len())
                .sum(),
        )
    }
    fn send(&mut self, action: Action, pending: Pending) {
        if self.worker.is_some() {
            return;
        }
        let (api, code, token, player) = (
            self.api.clone(),
            self.code.clone(),
            self.token.clone(),
            self.player.clone(),
        );
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("group".into())
            .spawn(move || {
                let _ = tx.send(post(&api, &code, &token, &player, &action));
            }) {
            Ok(_) => {
                self.worker = Some(rx);
                self.pending = pending;
            }
            Err(error) => {
                self.status = error.to_string();
                self.next_list = Instant::now() + AFTER_FAILURE;
                self.next_publish = Instant::now() + AFTER_FAILURE;
            }
        }
    }
    fn poll(&mut self) {
        let Some(rx) = &self.worker else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Connexion interrompue.".into()),
        };
        self.worker = None;
        let now = Instant::now();
        match result {
            Ok(reply) => {
                self.listed = true;
                if let Reply::Full(group) = reply {
                    if let Ok(bytes) = serde_json::to_vec(&group) {
                        let _ = model::write_bytes(&model::data_dir().join(CACHE_FILE), &bytes);
                    }
                    self.group = group;
                    self.rebuild();
                }
                self.next_list = now + LIST_EVERY;
                self.status = match self.pending {
                    Pending::Publish(print) => {
                        self.sent = Some(print);
                        self.next_publish = now + PUBLISH_EVERY;
                        "Fiche publiée au groupe.".into()
                    }
                    Pending::Forget => {
                        self.sent = None;
                        "Votre fiche a été retirée du serveur.".into()
                    }
                    Pending::List => String::new(),
                };
            }
            Err(error) => {
                let wait = if error == OLD_SERVER {
                    AFTER_OLD_SERVER
                } else {
                    AFTER_FAILURE
                };
                match self.pending {
                    Pending::List => self.next_list = now + wait,
                    // A refusal for publishing too soon clears itself after the server's gap.
                    _ => self.next_publish = now + wait.min(PUBLISH_EVERY * 2),
                }
                if error == OLD_SERVER {
                    self.next_list = now + wait;
                    self.next_publish = now + wait;
                }
                self.status = error;
            }
        }
    }
    pub fn token(&self) -> &str {
        &self.token
    }
    /// Called on every application tick. `choice` gives what this PC wants published; it is
    /// only evaluated when a publication may be due, at most every few seconds.
    pub fn tick(&mut self, choice: impl FnOnce() -> Choice) {
        self.poll();
        if !self.ready() || self.worker.is_some() {
            return;
        }
        let now = Instant::now();
        if now >= self.next_publish {
            // Look again in a few seconds at the earliest: building the entry is not free.
            self.next_publish = now + Duration::from_secs(5);
            let choice = choice();
            if choice.local != self.local {
                self.local = choice.local.clone();
                self.rebuild();
            }
            // Never replace the entry before the server said what it holds: characters
            // published from another PC would be lost.
            let desired = merged(&choice, &self.mine);
            let server_has_me = !self.mine.is_empty();
            if self.listed && must_publish(&desired, self.sent, server_has_me) {
                let print = fingerprint(&desired);
                self.send(
                    Action::Publish {
                        characters: desired,
                    },
                    Pending::Publish(print),
                );
                return;
            }
        }
        if now >= self.next_list {
            self.send(
                Action::List {
                    known: self.group.revision,
                },
                Pending::List,
            );
        }
    }
    /// Explicit request: remove everything this player published.
    pub fn forget(&mut self) {
        if !self.ready() {
            self.status = "Renseignez le serveur et le code du groupe.".into();
            return;
        }
        if self.worker.is_some() {
            self.status = "Une synchronisation est en cours : réessayez dans un instant.".into();
            return;
        }
        self.send(Action::Forget, Pending::Forget);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn character(key: &str, recipes: u64) -> Character {
        Character {
            key: key.into(),
            name: format!("Perso {key}"),
            realm: "Forever".into(),
            level: 20,
            captured_at: 1_800_000_000,
            recipes: (1..=recipes)
                .map(|id| group::Recipe {
                    id,
                    name: format!("Recette {id}"),
                    profession: "Couture".into(),
                    item_id: 100 + id,
                    captured_at: 1_800_000_000,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn publication_happens_only_when_the_entry_differs() {
        let mine = vec![character("a", 2)];
        // Never sent in this session: publish.
        assert!(must_publish(&mine, None, false));
        assert!(must_publish(&mine, None, true));
        // Already accepted as is: nothing to do.
        assert!(!must_publish(&mine, Some(fingerprint(&mine)), true));
        // A new recipe changes the entry.
        let more = vec![character("a", 3)];
        assert!(must_publish(&more, Some(fingerprint(&mine)), true));
        // Nothing chosen and nothing on the server: stay silent.
        assert!(!must_publish(&[], None, false));
        // Nothing chosen any more but an entry remains: withdraw it once.
        assert!(must_publish(&[], Some(fingerprint(&mine)), true));
        assert!(!must_publish(&[], Some(fingerprint(&[])), true));
    }

    #[test]
    fn a_second_pc_keeps_what_the_first_one_published() {
        let server = vec![character("a", 3), character("b", 1)];
        // New PC, nothing imported: the entry is kept whole instead of being erased.
        assert_eq!(merged(&Choice::default(), &server), server);
        // A character only known here is added to those published elsewhere.
        let here = Choice {
            ticked: vec![character("c", 2)],
            local: BTreeSet::from(["c".to_string()]),
            ..Default::default()
        };
        let keys = |entry: Vec<Character>| entry.into_iter().map(|c| c.key).collect::<Vec<_>>();
        assert_eq!(keys(merged(&here, &server)), ["c", "a", "b"]);
        // Withdrawing is explicit, and only removes that character.
        let withdrawn = Choice {
            withdrawn: BTreeSet::from(["a".to_string()]),
            ..Default::default()
        };
        assert_eq!(keys(merged(&withdrawn, &server)), ["b"]);
        // Same character on both PCs: the most recent capture wins, in both directions.
        let mut older = character("a", 1);
        older.captured_at -= 100;
        let stale = Choice {
            ticked: vec![older],
            ..Default::default()
        };
        assert_eq!(merged(&stale, &server)[0].recipes.len(), 3);
        let mut newer = character("a", 5);
        newer.captured_at += 100;
        let fresh = Choice {
            ticked: vec![newer],
            ..Default::default()
        };
        assert_eq!(merged(&fresh, &server)[0].recipes.len(), 5);
        // Never more than the server accepts.
        let many: Vec<_> = (0..12).map(|i| character(&format!("k{i}"), 1)).collect();
        assert_eq!(
            merged(&Choice::default(), &many).len(),
            group::MAX_CHARACTERS
        );
    }

    #[test]
    fn nothing_is_published_before_the_server_answered() {
        let choice = || Choice {
            ticked: vec![character("a", 1)],
            ..Default::default()
        };
        let mut sync = GroupSync::new(uuid::Uuid::new_v4().to_string());
        sync.configure("http://127.0.0.1:9", "code", "Brice");
        sync.next_publish = Instant::now();
        sync.next_list = Instant::now() + Duration::from_secs(60);
        sync.tick(choice);
        assert!(sync.worker.is_none(), "no request before the first answer");
        sync.listed = true;
        sync.next_publish = Instant::now();
        sync.tick(choice);
        assert!(sync.worker.is_some());
    }

    #[test]
    fn rows_list_friends_recipes_and_never_the_players_own() {
        let me = "moi".to_string();
        let group = Group {
            revision: 5,
            members: vec![
                group::Member {
                    actor: me.clone(),
                    player: "Brice".into(),
                    updated: 1_800_000_000,
                    characters: vec![character("a", 3)],
                },
                group::Member {
                    actor: "abcdefghijklmnopqrstuvwxyz".into(),
                    player: "Lunéa".into(),
                    updated: 1_800_000_000,
                    characters: vec![character("b", 2), character("c", 1)],
                },
            ],
        };
        // On a PC without that snapshot, the player's own recipes come back from the group.
        let elsewhere = rows(&group, &me, &BTreeSet::new());
        assert_eq!(elsewhere.len(), 6);
        assert_eq!(
            elsewhere
                .iter()
                .filter(|r| r.owner == "Perso a (vous · autre PC)")
                .count(),
            3
        );
        // The artisans page lists the same characters, with recipes counted per profession.
        let mut with_profession = group.clone();
        with_profession.members[1].characters[0].professions = vec![group::Profession {
            name: "Couture".into(),
            rank: 120,
            max_rank: 150,
        }];
        let listed = artisans(&with_profession, &me, &BTreeSet::from(["a".to_string()]));
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|a| !a.own && a.player == "Lunéa"));
        assert_eq!(listed[0].professions, [("Couture".to_string(), 120, 150, 2)]);
        let everywhere = artisans(&with_profession, &me, &BTreeSet::new());
        assert_eq!(everywhere.iter().filter(|a| a.own).count(), 1);
        // The player's own character has a snapshot on this PC: only friends are listed.
        let rows = rows(&group, &me, &BTreeSet::from(["a".to_string()]));
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.owner.ends_with("(Lunéa)")));
        assert_eq!(rows[0].key, "group:abcdefghijkl:b:1");
        assert_eq!(rows[0].recipe.item_id, 101);
        assert_eq!(rows[0].recipe.profession, "Couture");
        // Keys are unique, so the workshop can index them.
        let keys: std::collections::BTreeSet<_> = rows.iter().map(|r| &r.key).collect();
        assert_eq!(keys.len(), rows.len());
    }

    /// Real contract check against a locally started `taverne-api`:
    /// `TAVERNE_GROUP_TEST_API=http://127.0.0.1:PORT TAVERNE_GROUP_TEST_CODE=… cargo test
    /// --bin la-taverne-native group_live_local -- --ignored`
    #[test]
    #[ignore = "requires a locally started taverne-api"]
    fn group_live_local() {
        let api = std::env::var("TAVERNE_GROUP_TEST_API").expect("TAVERNE_GROUP_TEST_API");
        let code = std::env::var("TAVERNE_GROUP_TEST_CODE").expect("TAVERNE_GROUP_TEST_CODE");
        assert!(api.starts_with("http://127.0.0.1:"), "loopback only");
        let now = chrono::Utc::now().timestamp();
        let mut mine = character("live-a", 40);
        mine.captured_at = now - 60;
        for recipe in &mut mine.recipes {
            recipe.captured_at = now - 60;
        }
        let (me, friend) = (
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
        );
        let publish = Action::Publish {
            characters: vec![mine.clone()],
        };
        let Reply::Full(group) = post(&api, &code, &me, "Brice", &publish).unwrap() else {
            panic!("full group expected after a publication")
        };
        let my_actor = crate::adventures::actor(&me).unwrap();
        assert!(group.members.iter().any(|m| m.actor == my_actor));
        // A friend sees the entry, as rows the workshop can show.
        let Reply::Full(seen) =
            post(&api, &code, &friend, "Ami", &Action::List { known: 0 }).unwrap()
        else {
            panic!("full group expected")
        };
        let friend_actor = crate::adventures::actor(&friend).unwrap();
        let listed = rows(&seen, &friend_actor, &BTreeSet::new());
        assert_eq!(listed.iter().filter(|r| r.owner.ends_with("(Brice)")).count(), 40);
        assert_eq!(
            post(&api, &code, &friend, "Ami", &Action::List { known: seen.revision }),
            Ok(Reply::Unchanged)
        );
        // Publishing again at once is refused with the server's own words.
        let error = post(&api, &code, &me, "Brice", &publish).unwrap_err();
        assert!(error.contains("trop rapprochée"), "{error}");
        // A wrong code is refused.
        assert!(post(&api, "mauvais-code", &me, "Brice", &Action::Forget).is_err());
        // Forgetting removes the entry for everyone.
        post(&api, &code, &me, "Brice", &Action::Forget).unwrap();
        let Reply::Full(after) =
            post(&api, &code, &friend, "Ami", &Action::List { known: 0 }).unwrap()
        else {
            panic!("full group expected")
        };
        assert!(!after.members.iter().any(|m| m.actor == my_actor));
        println!("mémoire du groupe : publication, lecture, inchangé, refus, oubli — conformes");
    }

    /// One canned HTTP answer on a local port, to exercise the real request path.
    fn serve(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 8192];
            // Read headers, then the announced body.
            loop {
                let n = stream.read(&mut buffer).unwrap_or(0);
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request).to_string();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text[..end]
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8_lossy(&request).to_string()
        });
        (address, handle)
    }

    #[test]
    fn requests_reach_the_group_route_and_answers_are_understood() {
        let token = uuid::Uuid::new_v4().to_string();
        let list = Action::List { known: 7 };
        let (address, server) = serve("200 OK", r#"{"unchanged":true,"revision":7}"#);
        assert_eq!(
            post(&address, "code-du-groupe", &token, "Brice", &list),
            Ok(Reply::Unchanged)
        );
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /v1/group "));
        assert!(request.contains(r#""kind":"list""#) && request.contains(r#""known":7"#));
        // An older server does not know the route.
        let (address, server) = serve("404 Not Found", "{}");
        assert_eq!(
            post(&address, "code", &token, "Brice", &list),
            Err(OLD_SERVER.into())
        );
        server.join().unwrap();
        // A refusal carries the server's own explanation.
        let (address, server) = serve(
            "409 Conflict",
            r#"{"error":"Publication trop rapprochée. Réessayez dans une minute."}"#,
        );
        assert_eq!(
            post(&address, "code", &token, "Brice", &list),
            Err("Publication trop rapprochée. Réessayez dans une minute.".into())
        );
        server.join().unwrap();
        // Plain HTTP is refused anywhere but on this PC, before any request is sent.
        assert_eq!(
            post("http://exemple.test", "code", &token, "Brice", &list),
            Err("Serveur HTTPS requis".into())
        );
    }
}
