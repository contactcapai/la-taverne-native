//! Explicit public projection. No inventory, bank, paths, account names or full save data.
use serde::{Deserialize, Serialize};

pub const MAX_SHARED_CHARACTERS: usize = 8;
pub const MAX_SHARED_BYTES: usize = 22_000;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SharedAdventure {
    pub key: String,
    pub name: String,
    pub realm: String,
    pub level: u32,
    pub race: String,
    pub class_name: String,
    pub faction: String,
    pub captured_at: i64,
    pub main: bool,
    pub equipment: Vec<SharedItem>,
    pub professions: Vec<SharedProfession>,
    pub quests: Vec<SharedQuest>,
    pub quests_total: u32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SharedItem { pub id: u64, pub name: String, pub slot: u32 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SharedProfession { pub name: String, pub rank: u32, pub max_rank: u32 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SharedQuest { pub id: u64, pub name: String, pub dungeon: String, pub status: String }

impl SharedAdventure {
    pub fn sanitize(&mut self) -> bool {
        self.key = super::clean_text(&self.key, 140);
        self.name = super::clean_text(&self.name, 81);
        self.realm = super::clean_text(&self.realm, 80);
        self.race = super::clean_text(&self.race, 64);
        self.class_name = super::clean_text(&self.class_name, 64);
        self.faction = super::clean_text(&self.faction, 40);
        self.equipment.truncate(19);
        let mut slots = std::collections::BTreeSet::new();
        self.equipment.retain_mut(|item| {
            item.name = super::clean_text(&item.name, 80);
            item.id > 0 && item.id < 1_000_000_000 && (1..=19).contains(&item.slot)
                && !item.name.is_empty() && slots.insert(item.slot)
        });
        self.professions.truncate(10);
        self.professions.retain_mut(|p| {
            p.name = super::clean_text(&p.name, 64);
            !p.name.is_empty() && p.rank <= p.max_rank && p.max_rank <= 10_000
        });
        self.quests_total = self.quests_total.max(self.quests.len() as u32).min(700);
        self.quests.truncate(100);
        let mut ids = std::collections::BTreeSet::new();
        self.quests.retain_mut(|q| {
            q.name = super::clean_text(&q.name, 100);
            q.dungeon = super::clean_text(&q.dungeon, 80);
            q.id > 0 && q.id < 1_000_000_000 && !q.name.is_empty() && ids.insert(q.id)
                && ["active", "todo", "done", "unknown"].contains(&q.status.as_str())
        });
        !self.key.is_empty() && !self.name.is_empty() && (1..=999).contains(&self.level)
            && (1_000_000_000..=chrono::Utc::now().timestamp()+300).contains(&self.captured_at)
    }
}

/// Give every selected character a place before spending the remaining budget on quests.
/// This keeps the legacy 32 KB character transport contract (22 KB + existing card).
pub fn bounded_adventures(input: Vec<SharedAdventure>) -> Vec<SharedAdventure> {
    let mut seen = std::collections::BTreeSet::new();
    let mut output = Vec::new();
    let mut pending = Vec::new();
    let mut bytes = 2usize; // outer []
    for mut entry in input.into_iter().take(MAX_SHARED_CHARACTERS) {
        if !entry.sanitize() || !seen.insert(entry.key.clone()) { continue; }
        let quests = std::mem::take(&mut entry.quests);
        let equipment = std::mem::take(&mut entry.equipment);
        let professions = std::mem::take(&mut entry.professions);
        let entry_bytes = serde_json::to_vec(&entry).map_or(MAX_SHARED_BYTES+1,|b|b.len())
            + usize::from(!output.is_empty());
        if bytes+entry_bytes > MAX_SHARED_BYTES {
            continue;
        }
        bytes += entry_bytes;
        output.push(entry);
        pending.push((equipment,professions,quests));
    }
    for (index, (equipment,professions,_)) in pending.iter().enumerate() {
        for item in equipment {
            let size=serde_json::to_vec(item).map_or(MAX_SHARED_BYTES+1,|b|b.len())+usize::from(!output[index].equipment.is_empty());
            if bytes+size>MAX_SHARED_BYTES {break;}
            bytes+=size;
            output[index].equipment.push(item.clone());
        }
        for profession in professions {
            let size=serde_json::to_vec(profession).map_or(MAX_SHARED_BYTES+1,|b|b.len())+usize::from(!output[index].professions.is_empty());
            if bytes+size>MAX_SHARED_BYTES {break;}
            bytes+=size;
            output[index].professions.push(profession.clone());
        }
    }
    for (index, (_,_,quests)) in pending.into_iter().enumerate() {
        for quest in quests {
            let quest_bytes = serde_json::to_vec(&quest).map_or(MAX_SHARED_BYTES+1,|b|b.len())
                + usize::from(!output[index].quests.is_empty());
            if bytes+quest_bytes > MAX_SHARED_BYTES {
                break;
            }
            bytes += quest_bytes;
            output[index].quests.push(quest);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(key: &str) -> SharedAdventure {
        SharedAdventure { key:key.into(), name:"Groki".into(), level:28,
            captured_at:chrono::Utc::now().timestamp(), ..Default::default() }
    }
    #[test]
    fn public_contract_rejects_private_fields() {
        let mut json = serde_json::to_value(entry("a")).unwrap();
        for field in ["bags", "bank", "path", "account"] {
            json[field] = serde_json::json!(["private"]);
            assert!(serde_json::from_value::<SharedAdventure>(json.clone()).is_err());
            json.as_object_mut().unwrap().remove(field);
        }
    }
    #[test]
    fn public_projection_is_bounded_and_preserves_selected_rerolls() {
        let input = (0..8).map(|i| {
            let mut a = entry(&i.to_string());
            a.quests = (1..101).map(|id| SharedQuest {id, name:"q".repeat(100), dungeon:"d".repeat(80), status:"active".into()}).collect();
            a
        }).collect();
        let output = bounded_adventures(input);
        assert_eq!(output.len(), 8);
        assert!(serde_json::to_vec(&output).unwrap().len() <= MAX_SHARED_BYTES);
        assert!(output.iter().map(|a| a.quests.len()).sum::<usize>() < 800);
    }
    #[test]
    fn rejects_bad_dates_duplicate_slots_and_invalid_progress() {
        let mut a = entry("a");
        a.equipment = vec![SharedItem{id:1,name:"Sword".into(),slot:16}; 2];
        a.professions = vec![SharedProfession{name:"Test".into(),rank:400,max_rank:300}];
        assert!(a.sanitize());
        assert_eq!(a.equipment.len(),1);
        assert!(a.professions.is_empty());
        a.captured_at = chrono::Utc::now().timestamp()+1000;
        assert!(!a.sanitize());
        assert_eq!(bounded_adventures(vec![entry("a"),entry("a")]).len(),1);
    }
}
