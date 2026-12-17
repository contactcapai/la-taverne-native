//! Trophies of the tavern: what each player has reached, read from the characters they share
//! in the group's memory. Nothing is stored and nothing is sent: the wall is worked out again
//! from the group's memory each time, so it can never disagree with it.
use crate::group::{Character, Group};

/// One trophy, with its steps: reaching `steps[i]` earns step `i + 1`.
pub struct Kind {
    pub key: &'static str,
    pub name: &'static str,
    /// What is counted, as shown under the trophy ("niveau 42").
    pub unit: &'static str,
    pub steps: &'static [u32],
    measure: fn(&[Character]) -> u32,
}
/// Points of each step: bronze, silver, gold, then the rarer ones.
const POINTS: [u32; 6] = [10, 20, 30, 50, 80, 120];

fn best_level(c: &[Character]) -> u32 {
    c.iter().map(|c| c.level).max().unwrap_or(0)
}
fn best_trade(c: &[Character]) -> u32 {
    c.iter().flat_map(|c| &c.professions).map(|p| p.rank).max().unwrap_or(0)
}
fn seasoned_trades(c: &[Character]) -> u32 {
    let mut names: Vec<&str> =
        c.iter().flat_map(|c| &c.professions).filter(|p| p.rank >= 150).map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    names.len() as u32
}
fn recipes(c: &[Character]) -> u32 {
    let mut ids: Vec<u64> = c.iter().flat_map(|c| &c.recipes).map(|r| r.id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.len() as u32
}
fn stable(c: &[Character]) -> u32 {
    c.iter().filter(|c| c.level >= 10).count() as u32
}
fn dungeon_quests(c: &[Character]) -> u32 {
    c.iter().filter_map(|c| c.prep.as_ref()).map(|p| p.done.len() as u32).max().unwrap_or(0)
}
fn raid_bosses(c: &[Character]) -> u32 {
    c.iter()
        .filter_map(|c| c.prep.as_ref())
        .flat_map(|p| &p.lockouts)
        .filter(|l| l.players >= 10)
        .map(|l| l.killed)
        .max()
        .unwrap_or(0)
}

pub const KINDS: [Kind; 7] = [
    Kind { key: "level", name: "Aventurier", unit: "niveau", steps: &[10, 20, 30, 40, 50, 60], measure: best_level },
    Kind { key: "trade", name: "Maître artisan", unit: "en métier", steps: &[75, 150, 225, 300], measure: best_trade },
    Kind { key: "trades", name: "Touche-à-tout", unit: "métiers à 150", steps: &[1, 2, 4], measure: seasoned_trades },
    Kind { key: "recipes", name: "Grand livre de recettes", unit: "recettes", steps: &[25, 75, 150, 300], measure: recipes },
    Kind { key: "stable", name: "Écurie de héros", unit: "personnages niveau 10+", steps: &[2, 3, 5], measure: stable },
    Kind { key: "dungeons", name: "Coureur de donjons", unit: "quêtes de donjon", steps: &[5, 15, 30, 60], measure: dungeon_quests },
    Kind { key: "raid", name: "Tombeur de boss", unit: "boss de raid en une semaine", steps: &[1, 4, 8], measure: raid_bosses },
];

/// Where a player stands on one trophy.
pub struct Earned {
    pub kind: &'static Kind,
    pub value: u32,
    /// Steps reached (0 = not yet).
    pub step: usize,
}
impl Earned {
    pub fn points(&self) -> u32 {
        POINTS.iter().take(self.step).sum()
    }
    /// The next step to reach, if any.
    pub fn next(&self) -> Option<u32> {
        self.kind.steps.get(self.step).copied()
    }
}
pub struct Shelf {
    pub player: String,
    pub characters: usize,
    pub earned: Vec<Earned>,
}
impl Shelf {
    pub fn score(&self) -> u32 {
        self.earned.iter().map(Earned::points).sum()
    }
    pub fn trophies(&self) -> usize {
        self.earned.iter().map(|e| e.step).sum()
    }
}
fn shelf(player: &str, characters: &[Character]) -> Shelf {
    Shelf {
        player: player.into(),
        characters: characters.len(),
        earned: KINDS
            .iter()
            .map(|kind| {
                let value = (kind.measure)(characters);
                Earned { kind, value, step: kind.steps.iter().take_while(|s| value >= **s).count() }
            })
            .collect(),
    }
}
/// Every player who shares at least one character, best score first (then by name, so that
/// two equal scores always come in the same order).
pub fn wall(group: &Group) -> Vec<Shelf> {
    let mut shelves: Vec<Shelf> = group
        .members
        .iter()
        .filter(|m| !m.characters.is_empty() && !m.player.trim().is_empty())
        .map(|m| shelf(&m.player, &m.characters))
        .collect();
    shelves.sort_by(|a, b| b.score().cmp(&a.score()).then_with(|| a.player.to_lowercase().cmp(&b.player.to_lowercase())));
    shelves
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::group::{Member, Prep, PrepLockout, Profession, Recipe};
    fn hero(level: u32, trades: &[(&str, u32)], recipes: u64) -> Character {
        Character {
            level,
            professions: trades.iter().map(|(n, r)| Profession { name: n.to_string(), rank: *r, max_rank: 300 }).collect(),
            recipes: (1..=recipes).map(|id| Recipe { id, ..Default::default() }).collect(),
            ..Default::default()
        }
    }
    #[test]
    fn trophies_count_steps_points_and_rank_the_players() {
        let mut main = hero(42, &[("Forge", 230), ("Minage", 160)], 80);
        main.prep = Some(Prep {
            done: (1..=16).collect(),
            lockouts: vec![
                PrepLockout { players: 5, killed: 6, ..Default::default() },
                PrepLockout { players: 40, killed: 1, ..Default::default() },
            ],
            ..Default::default()
        });
        let group = Group {
            members: vec![
                Member { player: "Novice".into(), characters: vec![hero(8, &[], 0)], ..Default::default() },
                Member { player: "Groki".into(), characters: vec![main, hero(12, &[("Forge", 40)], 3)], ..Default::default() },
                Member { player: "Sans perso".into(), ..Default::default() },
            ],
            ..Default::default()
        };
        let wall = wall(&group);
        assert_eq!(wall.iter().map(|s| s.player.as_str()).collect::<Vec<_>>(), ["Groki", "Novice"]);
        let step = |key: &str| wall[0].earned.iter().find(|e| e.kind.key == key).map(|e| (e.value, e.step)).unwrap();
        assert_eq!(step("level"), (42, 4));
        assert_eq!(step("trade"), (230, 3));
        assert_eq!(step("trades"), (2, 2));
        // The same recipe known by two characters counts once.
        assert_eq!(step("recipes"), (80, 2));
        assert_eq!(step("stable"), (2, 1));
        assert_eq!(step("dungeons"), (16, 2));
        // A dungeon lockout is not a raid.
        assert_eq!(step("raid"), (1, 1));
        // 4 steps = 10+20+30+50, 3 = 60, 2 = 30 (three times), 1 = 10 (twice).
        assert_eq!(wall[0].score(), 110 + 60 + 30 + 30 + 10 + 30 + 10);
        assert_eq!(wall[0].trophies(), 15);
        assert_eq!((wall[1].score(), wall[1].trophies()), (0, 0));
        assert_eq!(wall[1].earned[0].next(), Some(10));
    }
}
