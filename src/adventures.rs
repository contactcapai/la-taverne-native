//! Shared calendar rules. Same validation in the offline notebook and API.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};
pub const ROLES: [&str; 3] = ["Tank", "Soigneur", "DPS"];
/// Group sizes of WoW Forever: dungeons (5), Barrow Deeps (10), Hyjal (20), Onyxia (40).
pub const SIZES: [u32; 4] = [5, 10, 20, 40];
/// Sign-up status: counted in the roles (« yes »), « maybe », substitute (« bench »), or an
/// explicit refusal (« no »), which takes no place and gets no reminder.
pub const STATUSES: [&str; 4] = ["yes", "maybe", "bench", "no"];
/// Refusals kept per outing, beyond the places.
pub const DECLINED_MAX: usize = 60;
/// Extra places for « maybe » and substitutes, beyond the group size.
pub const EXTRA: usize = 15;
/// The feature a client announces (`features` in its request) when it understands group sizes
/// and statuses; without it, the server sends the older view (see `Calendar::legacy_view`).
pub const FEATURE: &str = "groupes";
/// Announced by a client that understands the « no » status; the others never receive it
/// (see `Calendar::without_declined`), because their validation would reject the calendar.
pub const FEATURE_DECLINE: &str = "refus";
/// Tanks, healers, damage dealers of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caps {
    pub tank: u32,
    pub heal: u32,
    pub dps: u32,
}
impl Caps {
    /// Usual composition of a group of that size.
    pub fn default_for(size: u32) -> Self {
        match size {
            10 => Caps { tank: 2, heal: 3, dps: 5 },
            20 => Caps { tank: 3, heal: 5, dps: 12 },
            40 => Caps { tank: 5, heal: 10, dps: 25 },
            _ => Caps { tank: 1, heal: 1, dps: 3 },
        }
    }
    pub fn of(&self, role: &str) -> u32 {
        match role {
            "Tank" => self.tank,
            "Soigneur" => self.heal,
            _ => self.dps,
        }
    }
    pub fn total(&self) -> u32 {
        self.tank + self.heal + self.dps
    }
}
fn five() -> u32 {
    5
}
fn yes() -> String {
    "yes".into()
}
fn is_yes(s: &str) -> bool {
    s == "yes"
}
/// Reminder thresholds before an outing, in seconds: one hour, then a quarter of an hour.
pub const REMINDERS: [i64; 2] = [3600, 900];
#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub id: String,
    pub dungeon: String,
    pub starts: i64,
    /// Whole minutes left when the reminder fires (at least one).
    pub minutes: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Calendar {
    pub events: Vec<Outing>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Outing {
    pub id: String,
    pub revision: u64,
    pub owner: String,
    pub organizer: String,
    pub dungeon: String,
    pub starts: i64,
    pub notes: String,
    pub cancelled: bool,
    pub signups: Vec<Signup>,
    /// Group size (5 when absent: outings made before 0.8).
    #[serde(default = "five")]
    pub size: u32,
    /// Role caps; the usual composition of the size when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caps: Option<Caps>,
}
impl Outing {
    pub fn caps(&self) -> Caps {
        self.caps.unwrap_or_else(|| Caps::default_for(self.size))
    }
    /// Sign-ups counted in the roles (« yes »).
    /// Sign-ups that hold a place: everyone except those who answered « no ».
    pub fn places_taken(&self) -> usize {
        self.signups.iter().filter(|s| s.status != "no").count()
    }
    pub fn confirmed(&self) -> impl Iterator<Item = &Signup> {
        self.signups.iter().filter(|s| is_yes(&s.status))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Signup {
    pub actor: String,
    pub player: String,
    pub character: String,
    pub guid: String,
    pub role: String,
    pub level: u32,
    /// « yes » (counted), « maybe » or « bench » (substitute). « yes » when absent.
    #[serde(default = "yes", skip_serializing_if = "is_yes_ref")]
    pub status: String,
}
fn is_yes_ref(s: &String) -> bool {
    is_yes(s)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    List,
    Create {
        dungeon: String,
        starts: i64,
        notes: String,
        /// 0.8: group size and role caps (5 and its usual composition when absent).
        #[serde(default)]
        size: Option<u32>,
        #[serde(default)]
        caps: Option<Caps>,
    },
    Join {
        id: String,
        revision: u64,
        character: String,
        guid: String,
        level: u32,
        role: String,
        /// 0.8: « yes », « maybe » or « bench » (« yes » when absent).
        #[serde(default)]
        status: Option<String>,
    },
    Leave {
        id: String,
        revision: u64,
    },
    Cancel {
        id: String,
        revision: u64,
    },
}
pub fn actor(token: &str) -> Result<String, String> {
    uuid::Uuid::parse_str(token).map_err(|_| "Identité du calendrier invalide")?;
    Ok(format!("{:x}", Sha256::digest(token.as_bytes())))
}
fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}
impl Calendar {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = std::collections::BTreeSet::new();
        if self.events.len() > 200
            || self.events.iter().any(|e| {
                !ids.insert(&e.id)
                    || !text(&e.id, 64)
                    || !text(&e.owner, 64)
                    || !text(&e.organizer, 160)
                    || !text(&e.dungeon, 400)
                    || e.starts < 1_000_000_000
                    || e.notes.len() > 1200
                    || e.notes.chars().any(char::is_control)
                    || !SIZES.contains(&e.size)
                    || e.caps().total() != e.size
                    || e.places_taken() > e.size as usize + EXTRA
                    || e.signups.len() - e.places_taken() > DECLINED_MAX
                    || e.signups.iter().any(|s| {
                        !text(&s.actor, 64)
                            || !text(&s.player, 160)
                            || !text(&s.character, 200)
                            || !text(&s.guid, 120)
                            || s.level == 0
                            || s.level > 999
                            || !ROLES.contains(&s.role.as_str())
                            || !STATUSES.contains(&s.status.as_str())
                    })
                    || e.signups
                        .iter()
                        .map(|s| &s.actor)
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != e.signups.len()
                    || ROLES.iter().any(|role| {
                        e.confirmed().filter(|s| s.role == *role).count() > e.caps().of(role) as usize
                    })
            })
        {
            return Err("Calendrier invalide ou trop volumineux".into());
        }
        Ok(())
    }
    pub fn apply(
        &mut self,
        token: &str,
        player: &str,
        action: Action,
        now: i64,
    ) -> Result<(), String> {
        let actor = actor(token)?;
        if !text(player, 160) {
            return Err("Indiquez un nom dans Mon profil.".into());
        }
        let mut next = self.clone();
        match action {
            Action::List => return Ok(()),
            Action::Create {
                dungeon,
                starts,
                notes,
                size,
                caps,
            } => {
                let size = size.unwrap_or(5);
                if !SIZES.contains(&size) {
                    return Err("Taille de groupe inconnue (5, 10, 20 ou 40).".into());
                }
                let caps = caps.filter(|c| *c != Caps::default_for(size));
                if caps.is_some_and(|c| c.total() != size || c.tank + c.heal == 0) {
                    return Err(format!("Les rôles doivent faire {size} places en tout, avec au moins un tank ou un soigneur."));
                }
                if starts <= now || starts > now + 366 * 86400 {
                    return Err("Choisissez une date future dans les douze prochains mois.".into());
                }
                if next.events.len() >= 200 {
                    return Err("Limite de 200 sorties atteinte.".into());
                }
                next.events.push(Outing {
                    id: uuid::Uuid::new_v4().to_string(),
                    revision: 1,
                    owner: actor,
                    organizer: player.into(),
                    dungeon,
                    starts,
                    notes,
                    cancelled: false,
                    signups: vec![],
                    size,
                    caps,
                });
            }
            other => {
                let (id, rev) = match &other {
                    Action::Join { id, revision, .. }
                    | Action::Leave { id, revision }
                    | Action::Cancel { id, revision } => (id, *revision),
                    _ => unreachable!(),
                };
                let e = next
                    .events
                    .iter_mut()
                    .find(|e| &e.id == id)
                    .ok_or("Sortie introuvable")?;
                // Only a cancellation needs the caller to have seen the latest state. Sign-ups
                // are checked against the current roles under the same lock, so two friends
                // joining at once must not reject each other.
                if matches!(other, Action::Cancel { .. }) && e.revision != rev {
                    return Err("La sortie a changé. Actualisez puis réessayez.".into());
                }
                if e.cancelled || e.starts <= now {
                    return Err("Cette sortie est terminée ou annulée.".into());
                }
                match other {
                    Action::Join {
                        character,
                        guid,
                        level,
                        role,
                        status,
                        ..
                    } => {
                        if !ROLES.contains(&role.as_str()) {
                            return Err("Rôle inconnu".into());
                        }
                        let status = status.unwrap_or_else(yes);
                        if !STATUSES.contains(&status.as_str()) {
                            return Err("Statut d’inscription inconnu".into());
                        }
                        e.signups.retain(|s| s.actor != actor);
                        if is_yes(&status)
                            && e.confirmed().filter(|s| s.role == role).count() >= e.caps().of(&role) as usize
                        {
                            return Err("Ce rôle est complet. Choisissez un autre rôle, ou inscrivez-vous comme remplaçant.".into());
                        }
                        if status == "no" {
                            if e.signups.len() - e.places_taken() >= DECLINED_MAX {
                                return Err("Trop de réponses sur cette sortie.".into());
                            }
                        } else if e.places_taken() >= e.size as usize + EXTRA {
                            return Err("Cette sortie n’a plus de place, même en remplaçant.".into());
                        }
                        e.signups.push(Signup {
                            actor,
                            player: player.into(),
                            character,
                            guid,
                            level,
                            role,
                            status,
                        });
                    }
                    Action::Leave { .. } => e.signups.retain(|s| s.actor != actor),
                    Action::Cancel { .. } => {
                        if e.owner != actor {
                            return Err("Seul l’organisateur peut annuler cette sortie.".into());
                        }
                        e.cancelled = true;
                    }
                    _ => unreachable!(),
                }
                e.revision += 1;
            }
        }
        next.events.sort_by_key(|e| e.starts);
        next.validate()?;
        *self = next;
        Ok(())
    }
    /// What an older client can read: its validation knows only groups of 5 (1 tank, 1 healer,
    /// 3 DPS) with every sign-up counted. Larger outings are left out (it shows them after its
    /// update) and « maybe » or substitute sign-ups are not sent.
    /// The calendar for a client that knows group sizes but not the « no » status.
    pub fn without_declined(&self) -> Calendar {
        Calendar {
            events: self
                .events
                .iter()
                .map(|e| Outing {
                    signups: e.signups.iter().filter(|s| s.status != "no").cloned().collect(),
                    ..e.clone()
                })
                .collect(),
        }
    }
    pub fn legacy_view(&self) -> Calendar {
        Calendar {
            events: self
                .events
                .iter()
                .filter(|e| e.size == 5 && e.caps() == Caps::default_for(5))
                .map(|e| Outing { signups: e.confirmed().cloned().collect(), ..e.clone() })
                .collect(),
        }
    }
    /// Reminders now due for `actor` (organizer or signed up). Each threshold fires once per
    /// outing; when several are already passed (application started late), one reminder is
    /// returned and all of them are marked as fired.
    pub fn due_reminders(
        &self,
        actor: &str,
        now: i64,
        fired: &mut std::collections::BTreeSet<(String, i64)>,
    ) -> Vec<Reminder> {
        let mut due = vec![];
        for e in &self.events {
            let left = e.starts - now;
            if e.cancelled
                || left <= 0
                || !(e.owner == actor
                    || e.signups.iter().any(|s| s.actor == actor && s.status != "no"))
            {
                continue;
            }
            let mut fresh = false;
            for threshold in REMINDERS {
                if left <= threshold && fired.insert((e.id.clone(), threshold)) {
                    fresh = true;
                }
            }
            if fresh {
                due.push(Reminder {
                    id: e.id.clone(),
                    dungeon: e.dungeon.clone(),
                    starts: e.starts,
                    minutes: ((left + 59) / 60).max(1),
                });
            }
        }
        due
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::File::open(path) {
            Ok(file) => {
                let mut bytes = vec![];
                file.take(2_000_001)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 2_000_000 {
                    return Err("Calendrier trop volumineux".into());
                }
                let value: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                value.validate()?;
                Ok(value)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(self).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        std::fs::rename(tmp, path).map_err(|e| e.to_string())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adventure_signup_capacity_ownership_and_conflicts() {
        let mut c = Calendar::default();
        let a = uuid::Uuid::new_v4().to_string();
        let b = uuid::Uuid::new_v4().to_string();
        let now = 1_800_000_000;
        c.apply(
            &a,
            "Brice",
            Action::Create {
                dungeon: "Test".into(),
                starts: now + 3600,
                notes: String::new(),
                size: None,
                caps: None,
            },
            now,
        )
        .unwrap();
        let id = c.events[0].id.clone();
        let join = |rev, role: &str| Action::Join {
            id: id.clone(),
            revision: rev,
            character: "Reroll".into(),
            guid: "Player-1".into(),
            level: 28,
            role: role.into(),
            status: None,
        };
        c.apply(&a, "Brice", join(1, "Tank"), now).unwrap();
        // A friend who still sees revision 1 joins another role: no false conflict.
        c.apply(&b, "Ami", join(1, "DPS"), now).unwrap();
        assert_eq!(c.events[0].signups.len(), 2);
        // The role limit still holds, whatever revision is sent.
        assert!(c.apply(&b, "Ami", join(3, "Tank"), now).is_err());
        c.apply(&a, "Brice", join(1, "Soigneur"), now).unwrap();
        assert_eq!(c.events[0].signups.len(), 2);
        assert!(c.events[0]
            .signups
            .iter()
            .any(|s| s.player == "Brice" && s.role == "Soigneur"));
        // Leaving with a stale revision works too.
        c.apply(
            &b,
            "Ami",
            Action::Leave {
                id: id.clone(),
                revision: 1,
            },
            now,
        )
        .unwrap();
        assert_eq!(c.events[0].signups.len(), 1);
        let revision = c.events[0].revision;
        // Cancelling stays reserved to the organizer and to the latest revision.
        let cancel = |revision| Action::Cancel {
            id: id.clone(),
            revision,
        };
        assert!(c.apply(&b, "Ami", cancel(revision), now).is_err());
        assert!(c.apply(&a, "Brice", cancel(revision - 1), now).is_err());
        assert!(!c.events[0].cancelled);
        c.apply(&a, "Brice", cancel(revision), now).unwrap();
        assert!(c.apply(&b, "Ami", join(revision + 1, "DPS"), now).is_err());
    }
    #[test]
    fn raids_have_their_size_caps_maybe_and_substitutes() {
        let mut c = Calendar::default();
        let now = 1_800_000_000;
        let org = uuid::Uuid::new_v4().to_string();
        let create = |size, caps| Action::Create {
            dungeon: "Repaire d’Onyxia".into(),
            starts: now + 3600,
            notes: String::new(),
            size,
            caps,
        };
        assert!(c.apply(&org, "Brice", create(Some(7), None), now).is_err(), "unknown size");
        let wrong = Caps { tank: 2, heal: 2, dps: 2 };
        assert!(c.apply(&org, "Brice", create(Some(10), Some(wrong)), now).is_err(), "caps must fill the group");
        let custom = Caps { tank: 1, heal: 3, dps: 6 };
        c.apply(&org, "Brice", create(Some(10), Some(custom)), now).unwrap();
        c.apply(&org, "Brice", create(Some(40), Some(Caps::default_for(40))), now).unwrap();
        let (ten, forty) = (c.events[0].id.clone(), c.events[1].id.clone());
        assert_eq!(c.events[0].caps(), custom);
        assert_eq!(c.events[1].caps, None, "the usual composition is not stored");
        let join = |id: &str, role: &str, status: Option<&str>| Action::Join {
            id: id.into(),
            revision: 1,
            character: "Reroll".into(),
            guid: "Player-1".into(),
            level: 41,
            role: role.into(),
            status: status.map(String::from),
        };
        let players: Vec<String> = (0..40).map(|_| uuid::Uuid::new_v4().to_string()).collect();
        // The single tank place of the custom 10, then substitutes and « maybe » beyond it.
        c.apply(&players[0], "A", join(&ten, "Tank", None), now).unwrap();
        assert!(c.apply(&players[1], "B", join(&ten, "Tank", None), now).is_err(), "tank full");
        c.apply(&players[1], "B", join(&ten, "Tank", Some("bench")), now).unwrap();
        c.apply(&players[2], "C", join(&ten, "DPS", Some("maybe")), now).unwrap();
        assert!(c.apply(&players[3], "D", join(&ten, "DPS", Some("parfois")), now).is_err());
        let e = &c.events[0];
        assert_eq!((e.signups.len(), e.confirmed().count()), (3, 1));
        // 25 DPS fit in the 40, the 26th does not.
        for p in &players[..25] {
            c.apply(p, "X", join(&forty, "DPS", None), now).unwrap();
        }
        assert!(c.apply(&players[25], "Y", join(&forty, "DPS", None), now).is_err());
        c.validate().unwrap();
        // An older client sees the outings of 5 only, with counted sign-ups only.
        c.apply(&org, "Brice", create(None, None), now).unwrap();
        let five = c.events.iter().find(|e| e.size == 5).unwrap().id.clone();
        c.apply(&players[0], "A", join(&five, "Tank", None), now).unwrap();
        c.apply(&players[1], "B", join(&five, "Tank", Some("bench")), now).unwrap();
        let old = c.legacy_view();
        assert_eq!(old.events.len(), 1);
        assert_eq!(old.events[0].signups.len(), 1);
        // … and its JSON has no new field an older client would reject or count.
        let text = serde_json::to_string(&old).unwrap();
        assert!(!text.contains("status") && !text.contains("caps"), "{text}");
        old.validate().unwrap();
        // A calendar saved before 0.8 (no size, no status) still loads.
        let before = r#"{"events":[{"id":"x","revision":1,"owner":"o","organizer":"Brice","dungeon":"Test","starts":1800003600,"notes":"","cancelled":false,"signups":[{"actor":"a","player":"A","character":"C","guid":"G","role":"Tank","level":20}]}]}"#;
        let loaded: Calendar = serde_json::from_str(before).unwrap();
        loaded.validate().unwrap();
        assert_eq!((loaded.events[0].size, loaded.events[0].signups[0].status.as_str()), (5, "yes"));
    }
    #[test]
    fn reminders_fire_once_per_threshold_for_participants_only() {
        let mut c = Calendar::default();
        let a = uuid::Uuid::new_v4().to_string();
        let b = uuid::Uuid::new_v4().to_string();
        let stranger = actor(&uuid::Uuid::new_v4().to_string()).unwrap();
        let now = 1_800_000_000;
        let create = |starts| Action::Create {
            dungeon: "Test".into(),
            starts,
            notes: String::new(),
            size: None,
            caps: None,
        };
        c.apply(&a, "Brice", create(now + 2 * 3600), now).unwrap();
        let id = c.events[0].id.clone();
        c.apply(
            &b,
            "Ami",
            Action::Join {
                id: id.clone(),
                revision: 1,
                character: "Reroll".into(),
                guid: "Player-1".into(),
                level: 28,
                role: "DPS".into(),
                status: None,
            },
            now,
        )
        .unwrap();
        let (owner, friend) = (actor(&a).unwrap(), actor(&b).unwrap());
        let mut fired = std::collections::BTreeSet::new();
        let start = now + 2 * 3600;
        // Too early, then exactly one hour before, then nothing until the quarter of an hour.
        assert!(c.due_reminders(&owner, now, &mut fired).is_empty());
        let due = c.due_reminders(&owner, start - 3600, &mut fired);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].minutes, 60);
        assert!(c.due_reminders(&owner, start - 3000, &mut fired).is_empty());
        let due = c.due_reminders(&owner, start - 899, &mut fired);
        assert_eq!((due.len(), due[0].minutes), (1, 15));
        assert!(c.due_reminders(&owner, start - 60, &mut fired).is_empty());
        assert!(c.due_reminders(&owner, start, &mut fired).is_empty());
        // A signed-up friend who starts the application ten minutes before gets one reminder.
        let mut late = std::collections::BTreeSet::new();
        let due = c.due_reminders(&friend, start - 600, &mut late);
        assert_eq!((due.len(), due[0].minutes), (1, 10));
        assert!(c.due_reminders(&friend, start - 590, &mut late).is_empty());
        // Someone who is neither organizer nor signed up hears nothing; nor after a cancellation.
        assert!(c
            .due_reminders(&stranger, start - 600, &mut Default::default())
            .is_empty());
        let revision = c.events[0].revision;
        c.apply(&a, "Brice", Action::Cancel { id, revision }, now)
            .unwrap();
        assert!(c
            .due_reminders(&friend, start - 600, &mut Default::default())
            .is_empty());
    }
    #[test]
    fn a_refusal_takes_no_place_gets_no_reminder_and_stays_hidden_from_older_clients() {
        let mut c = Calendar::default();
        let now = 1_800_000_000;
        let ids: Vec<String> = (0..7).map(|_| uuid::Uuid::new_v4().to_string()).collect();
        c.apply(
            &ids[0],
            "Brice",
            Action::Create {
                dungeon: "Brassenoire".into(),
                starts: now + 1800,
                notes: String::new(),
                size: None,
                caps: None,
            },
            now,
        )
        .unwrap();
        let id = c.events[0].id.clone();
        let join = |c: &Calendar, role: &str, status: &str| Action::Join {
            id: id.clone(),
            revision: c.events[0].revision,
            character: "Reroll".into(),
            guid: "Player-1".into(),
            level: 30,
            role: role.into(),
            status: Some(status.into()),
        };
        // The only tank place is taken, yet a tank can still say no.
        let a = join(&c, "Tank", "yes");
        c.apply(&ids[1], "A", a, now).unwrap();
        let a = join(&c, "Tank", "no");
        c.apply(&ids[2], "B", a, now).unwrap();
        let e = &c.events[0];
        assert_eq!((e.signups.len(), e.places_taken(), e.confirmed().count()), (2, 1, 1));
        c.validate().unwrap();
        // No reminder for the one who declined; one for the one who comes.
        let (comes, declined) = (actor(&ids[1]).unwrap(), actor(&ids[2]).unwrap());
        assert_eq!(c.due_reminders(&comes, now, &mut Default::default()).len(), 1);
        assert!(c.due_reminders(&declined, now, &mut Default::default()).is_empty());
        // Changing one's mind replaces the answer.
        let a = join(&c, "DPS", "yes");
        c.apply(&ids[2], "B", a, now).unwrap();
        assert_eq!(c.events[0].places_taken(), 2);
        let a = join(&c, "DPS", "no");
        c.apply(&ids[2], "B", a, now).unwrap();
        // Clients before the « no » status receive a calendar their validation accepts.
        let older = c.without_declined();
        assert_eq!(older.events[0].signups.len(), 1);
        assert!(older.events[0].signups.iter().all(|s| STATUSES[..3].contains(&s.status.as_str())));
        assert_eq!(c.legacy_view().events[0].signups.len(), 1);
        // The stored calendar survives a save and a reload.
        let text = serde_json::to_string(&c).unwrap();
        let loaded: Calendar = serde_json::from_str(&text).unwrap();
        loaded.validate().unwrap();
        assert_eq!(loaded.events[0].signups.len(), 2);
    }
}
