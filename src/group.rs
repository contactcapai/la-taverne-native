//! Shared memory of the group. Same rules in the client and in the API.
//!
//! Each member publishes a projection of the characters they chose: identity, professions and
//! learned recipes; and, when they tick it (0.8), their outing preparation: dungeon quests
//! taken or done, running lockouts, equipment durability. No bags, no gold, no paths, no
//! account names. A member only ever writes their own
//! entry, so there is nothing to merge between members.
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};

pub const MAX_MEMBERS: usize = 30;
pub const MAX_CHARACTERS: usize = 8;
pub const MAX_RECIPES: usize = 500;
/// Eight characters with 500 recipes each weigh about 380 KB.
pub const MAX_MEMBER_BYTES: usize = 480_000;
pub const MAX_BYTES: usize = 16_000_000;
/// An entry that was not refreshed for this long is removed.
pub const EXPIRY: i64 = 90 * 86400;
/// Shortest time between two publications by the same member, in seconds.
pub const PUBLISH_GAP: i64 = 60;
/// Dungeon quests a preparation may list (taken or done), and lockouts.
pub const MAX_PREP_QUESTS: usize = 800;
pub const MAX_PREP_LOCKOUTS: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    /// Changes with every modification; never reused, even after the file is reset.
    pub revision: u64,
    pub members: Vec<Member>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
    pub actor: String,
    pub player: String,
    pub updated: i64,
    pub characters: Vec<Character>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Character {
    pub key: String,
    pub name: String,
    pub realm: String,
    pub level: u32,
    pub race: String,
    pub class_name: String,
    pub faction: String,
    pub captured_at: i64,
    pub main: bool,
    pub professions: Vec<Profession>,
    pub recipes: Vec<Recipe>,
    /// Outing preparation, only when the member shares it (0.8). Older clients ignore it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prep: Option<Prep>,
}
/// What an organizer needs to know before an outing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prep {
    pub captured_at: i64,
    /// Equipment durability, percent.
    pub durability: Option<u8>,
    /// Dungeon quests completed, and in the quest log (ids). A quest of the dungeon in neither
    /// list is still to take. Plain lists: the API reads them through `serde_json::Value`,
    /// which does not turn object keys back into numbers.
    pub done: Vec<u64>,
    pub active: Vec<u64>,
    pub lockouts: Vec<PrepLockout>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrepLockout {
    pub name: String,
    pub reset_at: i64,
    pub players: u32,
    pub bosses: u32,
    pub killed: u32,
}
impl Prep {
    pub fn valid(&self, now: i64) -> bool {
        (1_000_000_000..=now + 300).contains(&self.captured_at)
            && self.durability.is_none_or(|d| d <= 100)
            && self.done.len() + self.active.len() <= MAX_PREP_QUESTS
            && self.done.iter().chain(&self.active).all(|q| id(*q))
            && self.lockouts.len() <= MAX_PREP_LOCKOUTS
            && self.lockouts.iter().all(|l| {
                text(&l.name, 120) && l.reset_at > 1_000_000_000 && l.players <= 100 && l.bosses <= 100 && (l.bosses == 0 || l.killed <= l.bosses)
            })
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profession {
    pub name: String,
    pub rank: u32,
    pub max_rank: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub id: u64,
    pub name: String,
    pub profession: String,
    pub item_id: u64,
    pub captured_at: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// `known` is the revision the caller already holds; 0 when it holds nothing.
    List {
        #[serde(default)]
        known: u64,
    },
    /// Replaces the caller's entry. An empty list removes it.
    Publish { characters: Vec<Character> },
    /// Removes the caller's entry.
    Forget,
}

fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && optional(s, max)
}
fn optional(s: &str, max: usize) -> bool {
    s.len() <= max
        && !s.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}
fn id(n: u64) -> bool {
    (1..1_000_000_000).contains(&n)
}

impl Character {
    pub fn valid(&self, now: i64) -> bool {
        let date = |at: i64| (1_000_000_000..=now + 300).contains(&at);
        let mut recipes = std::collections::BTreeSet::new();
        text(&self.key, 140)
            && text(&self.name, 81)
            && text(&self.realm, 80)
            && (1..=999).contains(&self.level)
            && optional(&self.race, 64)
            && optional(&self.class_name, 64)
            && optional(&self.faction, 40)
            && date(self.captured_at)
            && self.professions.len() <= 10
            && self
                .professions
                .iter()
                .all(|p| text(&p.name, 64) && p.rank <= p.max_rank && p.max_rank <= 10_000)
            && self.prep.as_ref().is_none_or(|p| p.valid(now))
            && self.recipes.len() <= MAX_RECIPES
            && self.recipes.iter().all(|r| {
                id(r.id)
                    && recipes.insert(r.id)
                    && text(&r.name, 120)
                    && optional(&r.profession, 64)
                    && (r.item_id == 0 || id(r.item_id))
                    && date(r.captured_at)
            })
    }
}

impl Group {
    fn bump(&mut self, now: i64) {
        // Tied to the clock so that a reset file can never reuse an old revision number.
        self.revision = (self.revision + 1).max(now.max(0) as u64 * 1000);
    }
    pub fn validate(&self, now: i64) -> Result<(), String> {
        let mut actors = std::collections::BTreeSet::new();
        let fine = self.members.len() <= MAX_MEMBERS
            && self.members.iter().all(|m| {
                let mut keys = std::collections::BTreeSet::new();
                text(&m.actor, 64)
                    && actors.insert(&m.actor)
                    && text(&m.player, 160)
                    && m.updated >= 1_000_000_000
                    && !m.characters.is_empty()
                    && m.characters.len() <= MAX_CHARACTERS
                    && m.characters.iter().all(|c| c.valid(now) && keys.insert(&c.key))
                    && serde_json::to_vec(m).is_ok_and(|bytes| bytes.len() <= MAX_MEMBER_BYTES)
            })
            && serde_json::to_vec(self).is_ok_and(|bytes| bytes.len() <= MAX_BYTES);
        if fine {
            Ok(())
        } else {
            Err("Mémoire du groupe invalide ou trop volumineuse".into())
        }
    }
    /// Applies one action for the holder of `token`. Returns whether anything changed.
    pub fn apply(
        &mut self,
        token: &str,
        player: &str,
        action: Action,
        now: i64,
    ) -> Result<bool, String> {
        let actor = crate::adventures::actor(token)?;
        let mut next = self.clone();
        let before = next.members.len();
        next.members.retain(|m| now - m.updated <= EXPIRY);
        let mut changed = next.members.len() != before;
        match action {
            Action::List { .. } => {}
            Action::Forget => {
                let before = next.members.len();
                next.members.retain(|m| m.actor != actor);
                changed |= next.members.len() != before;
            }
            Action::Publish { characters } => {
                if !text(player, 160) {
                    return Err("Indiquez un nom dans Mon profil.".into());
                }
                let existing = next.members.iter().position(|m| m.actor == actor);
                if existing.is_some_and(|i| now - next.members[i].updated < PUBLISH_GAP) {
                    return Err("Publication trop rapprochée. Réessayez dans une minute.".into());
                }
                if characters.is_empty() {
                    if let Some(i) = existing {
                        next.members.remove(i);
                        changed = true;
                    }
                } else {
                    let member = Member {
                        actor,
                        player: player.trim().into(),
                        updated: now,
                        characters,
                    };
                    match existing {
                        Some(i) => next.members[i] = member,
                        None if next.members.len() >= MAX_MEMBERS => {
                            return Err("Le groupe a atteint 30 membres publiés.".into())
                        }
                        None => next.members.push(member),
                    }
                    changed = true;
                }
            }
        }
        if changed {
            next.bump(now);
            next.validate(now)
                .map_err(|_| "Fiche invalide ou trop volumineuse.".to_string())?;
            *self = next;
        }
        Ok(changed)
    }
    /// What a caller receives: the whole group, or a short notice when it already holds it.
    pub fn view(&self, known: u64) -> serde_json::Value {
        if known != 0 && known == self.revision {
            serde_json::json!({"unchanged": true, "revision": self.revision})
        } else {
            serde_json::to_value(self).unwrap_or_default()
        }
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::File::open(path) {
            Ok(file) => {
                let mut bytes = vec![];
                file.take(MAX_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                if bytes.len() > MAX_BYTES {
                    return Err("Mémoire du groupe trop volumineuse".into());
                }
                let value: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                value.validate(i64::MAX - 300)?;
                Ok(value)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    /// Loads the file, or sets an unreadable one aside under a dated name and starts empty, so
    /// that a damaged group file never stops the voice server and is never overwritten.
    /// The second value says what happened, when something did.
    pub fn load_or_set_aside(path: &Path, stamp: &str) -> Result<(Self, Option<String>), String> {
        match Self::load(path) {
            Ok(group) => Ok((group, None)),
            Err(error) => {
                let aside = path.with_extension(format!("illisible-{stamp}.json"));
                std::fs::rename(path, &aside).map_err(|e| {
                    format!("Mémoire du groupe illisible ({error}) et impossible à mettre de côté : {e}")
                })?;
                Ok((
                    Self::default(),
                    Some(format!(
                        "Mémoire du groupe illisible ({error}) : fichier conservé sous {}",
                        aside.display()
                    )),
                ))
            }
        }
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(self).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        std::fs::rename(tmp, path).map_err(|e| e.to_string())
    }
}

/// The answer to any action, as the client reads it.
#[derive(Debug, PartialEq)]
pub enum Reply {
    Unchanged,
    Full(Group),
}
pub fn parse_reply(bytes: &[u8], now: i64) -> Result<Reply, String> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| "Réponse du groupe invalide")?;
    if value["unchanged"] == true {
        return Ok(Reply::Unchanged);
    }
    let group: Group = serde_json::from_value(value).map_err(|_| "Réponse du groupe invalide")?;
    group.validate(now)?;
    Ok(Reply::Full(group))
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_800_000_000;
    fn token() -> String {
        uuid::Uuid::new_v4().to_string()
    }
    fn character(key: &str, recipes: usize) -> Character {
        Character {
            key: key.into(),
            name: "Groki".into(),
            realm: "Forever".into(),
            level: 30,
            race: "Orc".into(),
            class_name: "Chaman".into(),
            faction: "Horde".into(),
            captured_at: NOW - 600,
            main: true,
            prep: None,
            professions: vec![Profession {
                name: "Joaillerie".into(),
                rank: 120,
                max_rank: 150,
            }],
            recipes: (1..=recipes as u64)
                .map(|id| Recipe {
                    id,
                    name: format!("Recette {id}"),
                    profession: "Joaillerie".into(),
                    item_id: 1000 + id,
                    captured_at: NOW - 600,
                })
                .collect(),
        }
    }
    fn publish(characters: Vec<Character>) -> Action {
        Action::Publish { characters }
    }

    #[test]
    fn preparation_is_bounded_and_ignored_by_older_clients() {
        let mut c = character("Forever:Player-1", 2);
        let mut prep = Prep { captured_at: NOW - 60, durability: Some(56), ..Default::default() };
        prep.done.push(101);
        prep.active.push(102);
        prep.lockouts.push(PrepLockout { name: "Repaire d’Onyxia".into(), reset_at: NOW + 3600, players: 40, bosses: 1, killed: 1 });
        c.prep = Some(prep.clone());
        assert!(c.valid(NOW));
        let mut bad = prep.clone();
        bad.done.push(0);
        c.prep = Some(bad);
        assert!(!c.valid(NOW), "quest ids only");
        // The API reads the action through serde_json::Value: the block must survive that path.
        let action = serde_json::to_value(Action::Publish { characters: vec![Character { prep: Some(prep.clone()), ..c.clone() }] }).unwrap();
        let Action::Publish { characters } = serde_json::from_value::<Action>(action).unwrap() else { panic!() };
        assert_eq!(characters[0].prep.as_ref(), Some(&prep));
        let mut bad = prep.clone();
        bad.durability = Some(101);
        c.prep = Some(bad);
        assert!(!c.valid(NOW));
        let mut bad = prep.clone();
        bad.lockouts[0].killed = 2;
        c.prep = Some(bad);
        assert!(!c.valid(NOW), "more bosses killed than the instance has");
        c.prep = Some(prep);
        // An older client reads the entry without the block and keeps the rest.
        #[derive(serde::Deserialize)]
        struct Old {
            key: String,
            recipes: Vec<Recipe>,
        }
        let old: Old = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!((old.key.as_str(), old.recipes.len()), ("Forever:Player-1", 2));
        // Without a preparation, the JSON has no « prep » at all.
        c.prep = None;
        assert!(!serde_json::to_string(&c).unwrap().contains("prep"));
    }
    #[test]
    fn a_member_publishes_replaces_and_forgets_only_their_own_entry() {
        let mut g = Group::default();
        let (a, b) = (token(), token());
        assert!(g.apply(&a, "Brice", publish(vec![character("c1", 3)]), NOW).unwrap());
        assert!(g.apply(&b, "Ami", publish(vec![character("c2", 1)]), NOW).unwrap());
        assert_eq!(g.members.len(), 2);
        let first = g.revision;
        // Too soon for the same member; another member is not held back by it.
        assert!(g.apply(&a, "Brice", publish(vec![character("c1", 4)]), NOW + 10).is_err());
        assert_eq!(g.revision, first);
        // Later, the entry is replaced, not duplicated.
        assert!(g.apply(&a, "Brice", publish(vec![character("c1", 4)]), NOW + 61).unwrap());
        assert_eq!(g.members.len(), 2);
        let mine = g.members.iter().find(|m| m.player == "Brice").unwrap();
        assert_eq!(mine.characters[0].recipes.len(), 4);
        assert!(g.revision > first);
        // Forgetting removes only the caller's entry; a stranger forgetting changes nothing.
        assert!(!g.apply(&token(), "Autre", Action::Forget, NOW + 62).unwrap());
        assert_eq!(g.members.len(), 2);
        assert!(g.apply(&b, "Ami", Action::Forget, NOW + 62).unwrap());
        assert_eq!(g.members.len(), 1);
        assert_eq!(g.members[0].player, "Brice");
        // Publishing an empty list is the same as forgetting.
        assert!(g.apply(&a, "Brice", publish(vec![]), NOW + 200).unwrap());
        assert!(g.members.is_empty());
        assert!(!g.apply(&a, "Brice", publish(vec![]), NOW + 400).unwrap());
    }

    #[test]
    fn bounds_are_enforced_and_a_refusal_changes_nothing() {
        let mut g = Group::default();
        let a = token();
        g.apply(&a, "Brice", publish(vec![character("c1", 2)]), NOW).unwrap();
        let before = g.clone();
        let later = NOW + 120;
        let mut cases: Vec<Vec<Character>> = vec![
            (0..9).map(|i| character(&format!("c{i}"), 1)).collect(),
            vec![character("same", 1), character("same", 1)],
            vec![character("c1", MAX_RECIPES + 1)],
        ];
        let mut bad = character("c1", 1);
        bad.level = 0;
        cases.push(vec![bad]);
        let mut bad = character("c1", 1);
        bad.captured_at = later + 4000;
        cases.push(vec![bad]);
        let mut bad = character("c1", 2);
        bad.recipes[1].id = bad.recipes[0].id;
        cases.push(vec![bad]);
        let mut bad = character("c1", 1);
        bad.name = "Nom\u{202e}inversé".into();
        cases.push(vec![bad]);
        let mut bad = character("c1", 1);
        bad.professions[0].rank = 999;
        cases.push(vec![bad]);
        for characters in cases {
            assert!(g.apply(&a, "Brice", publish(characters), later).is_err());
            assert_eq!(g, before);
        }
        assert!(g.apply(&a, "", publish(vec![character("c1", 1)]), later).is_err());
        assert!(g.apply("pas-un-jeton", "Brice", Action::Forget, later).is_err());
        assert_eq!(g, before);
        // Eight characters with 500 recipes each stay under the per-member size limit.
        let full: Vec<Character> = (0..MAX_CHARACTERS)
            .map(|i| character(&format!("c{i}"), MAX_RECIPES))
            .collect();
        assert!(g.apply(&a, "Brice", publish(full), later).unwrap());
        assert!(serde_json::to_vec(&g.members[0]).unwrap().len() <= MAX_MEMBER_BYTES);
    }

    #[test]
    fn the_group_is_capped_and_stale_entries_expire() {
        let mut g = Group::default();
        for i in 0..MAX_MEMBERS {
            g.apply(&token(), &format!("Joueur {i}"), publish(vec![character("c", 1)]), NOW)
                .unwrap();
        }
        assert!(g.apply(&token(), "De trop", publish(vec![character("c", 1)]), NOW).is_err());
        assert_eq!(g.members.len(), MAX_MEMBERS);
        let keeper = token();
        // One member refreshes later; after ninety days only that one remains.
        g.members.pop();
        g.apply(&keeper, "Fidèle", publish(vec![character("c", 1)]), NOW + 86400)
            .unwrap();
        let revision = g.revision;
        assert!(g
            .apply(&token(), "Curieux", Action::List { known: 0 }, NOW + EXPIRY + 3600)
            .unwrap());
        assert_eq!(g.members.len(), 1);
        assert_eq!(g.members[0].player, "Fidèle");
        assert!(g.revision > revision);
    }

    #[test]
    fn listing_with_a_known_revision_is_answered_briefly() {
        let mut g = Group::default();
        g.apply(&token(), "Brice", publish(vec![character("c1", 2)]), NOW).unwrap();
        let full = serde_json::to_vec(&g.view(0)).unwrap();
        assert_eq!(parse_reply(&full, NOW).unwrap(), Reply::Full(g.clone()));
        let brief = serde_json::to_vec(&g.view(g.revision)).unwrap();
        assert!(brief.len() < 80);
        assert_eq!(parse_reply(&brief, NOW).unwrap(), Reply::Unchanged);
        // A stale revision gets the whole group again.
        let again = serde_json::to_vec(&g.view(g.revision - 1)).unwrap();
        assert_eq!(parse_reply(&again, NOW).unwrap(), Reply::Full(g.clone()));
        assert!(parse_reply(b"{\"members\":[{\"actor\":\"\"}]}", NOW).is_err());
        assert!(parse_reply(b"pas du json", NOW).is_err());
        // A file reset never brings an old revision number back.
        let mut fresh = Group::default();
        fresh
            .apply(&token(), "Brice", publish(vec![character("c1", 1)]), NOW + 5)
            .unwrap();
        assert!(fresh.revision > g.revision);
    }

    #[test]
    fn an_unreadable_file_is_set_aside_and_a_good_one_round_trips() {
        let root = std::env::temp_dir().join(format!("taverne-group-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("admission.group.json");
        let (empty, note) = Group::load_or_set_aside(&file, "20261114-120000").unwrap();
        assert!(empty.members.is_empty() && note.is_none());
        let mut g = Group::default();
        g.apply(&token(), "Brice", publish(vec![character("c1", 2)]), NOW).unwrap();
        g.save(&file).unwrap();
        let (loaded, note) = Group::load_or_set_aside(&file, "20261114-120000").unwrap();
        assert_eq!(loaded, g);
        assert!(note.is_none());
        std::fs::write(&file, b"{\"members\": [").unwrap();
        let (empty, note) = Group::load_or_set_aside(&file, "20261114-120000").unwrap();
        assert!(empty.members.is_empty());
        assert!(note.unwrap().contains("illisible-20261114-120000"));
        assert!(!file.exists());
        assert_eq!(
            std::fs::read(root.join("admission.group.illisible-20261114-120000.json")).unwrap(),
            b"{\"members\": ["
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
