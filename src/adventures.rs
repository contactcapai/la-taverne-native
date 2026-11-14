//! Shared calendar rules. Same validation in the offline notebook and API.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};
pub const ROLES: [&str; 3] = ["Tank", "Soigneur", "DPS"];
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
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Signup {
    pub actor: String,
    pub player: String,
    pub character: String,
    pub guid: String,
    pub role: String,
    pub level: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    List,
    Create {
        dungeon: String,
        starts: i64,
        notes: String,
    },
    Join {
        id: String,
        revision: u64,
        character: String,
        guid: String,
        level: u32,
        role: String,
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
                    || e.signups.len() > 5
                    || e.signups.iter().any(|s| {
                        !text(&s.actor, 64)
                            || !text(&s.player, 160)
                            || !text(&s.character, 200)
                            || !text(&s.guid, 120)
                            || s.level == 0
                            || s.level > 999
                            || !ROLES.contains(&s.role.as_str())
                    })
                    || e.signups
                        .iter()
                        .map(|s| &s.actor)
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != e.signups.len()
                    || ROLES.iter().any(|role| {
                        e.signups.iter().filter(|s| s.role == *role).count()
                            > if *role == "DPS" { 3 } else { 1 }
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
            } => {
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
                        ..
                    } => {
                        if !ROLES.contains(&role.as_str()) {
                            return Err("Rôle inconnu".into());
                        }
                        e.signups.retain(|s| s.actor != actor);
                        let cap = if role == "DPS" { 3 } else { 1 };
                        if e.signups.iter().filter(|s| s.role == role).count() >= cap {
                            return Err("Ce rôle est complet. Choisissez un autre rôle.".into());
                        }
                        e.signups.push(Signup {
                            actor,
                            player: player.into(),
                            character,
                            guid,
                            level,
                            role,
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
                || !(e.owner == actor || e.signups.iter().any(|s| s.actor == actor))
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
}
