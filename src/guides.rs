//! Polestar guides generated for a character, kept on this PC so that they can be read again
//! and copied later (the newest 20 per character). `<données>/guides/<guid>/<date>.json`.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const KEPT: usize = 20;
const MAX_FILE: u64 = 512 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedGuide {
    pub created_at: i64,
    pub guid: String,
    pub name: String,
    pub title: String,
    /// The `!PS1!` string to paste in Polestar (`/polestar import`).
    pub import: String,
    pub steps: Vec<Step>,
    /// The spec the guide was made for, what the player asked and what the assistant
    /// answered (all empty for the guides kept before requests existed).
    #[serde(default)]
    pub spec: String,
    #[serde(default)]
    pub request: String,
    #[serde(default)]
    pub reply: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub title: String,
    pub goals: Vec<String>,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}
/// One Polestar goal in French words: « Rendre « La quête » à Gor'mak (54, 31) ».
pub fn describe(goal: &Value) -> String {
    let name = |k| text(goal, k);
    let quest = name("title").map(|t| format!("« {t} »")).unwrap_or_else(|| "la quête".into());
    let npc = name("npcName");
    let mut line = match goal["t"].as_str().unwrap_or("") {
        "accept" => format!("Prendre {quest}{}", npc.as_ref().map(|n| format!(" auprès de {n}")).unwrap_or_default()),
        "turnin" => format!("Rendre {quest}{}", npc.as_ref().map(|n| format!(" à {n}")).unwrap_or_default()),
        "craft" => format!("Fabriquer {}", name("spellName").or(name("text")).unwrap_or_else(|| "l’objet".into())),
        "equip" => format!("Équiper {}", name("itemName").or(name("text")).unwrap_or_else(|| "l’objet".into())),
        "buy" => format!(
            "Acheter {}{}",
            name("itemName").or(name("text")).unwrap_or_else(|| "l’objet".into()),
            npc.as_ref().map(|n| format!(" chez {n}")).unwrap_or_default()
        ),
        "skill" => format!("Monter le métier au rang {}", goal["level"].as_i64().unwrap_or(0)),
        "rep" => format!(
            "Réputation {} : {}",
            name("factionName").unwrap_or_default(),
            name("standing").or_else(|| goal["standing"].as_i64().map(|s| s.to_string())).unwrap_or_default()
        ),
        "goto" => name("text").unwrap_or_else(|| "Se rendre au point indiqué".into()),
        _ => name("text").or(name("title")).unwrap_or_else(|| "Étape".into()),
    };
    if let (Some(x), Some(y)) = (goal["x"].as_f64(), goal["y"].as_f64()) {
        line.push_str(&format!(" ({x:.0}, {y:.0})"));
    }
    line
}

impl SavedGuide {
    /// From the server's answer: `guide` (Polestar guide JSON) and its import string.
    pub fn from_answer(guid: &str, name: &str, guide: &Value, import: String, now: i64) -> Self {
        let steps = guide["steps"]
            .as_array()
            .map(|steps| {
                steps
                    .iter()
                    .take(60)
                    .map(|s| Step {
                        title: text(s, "title").unwrap_or_else(|| "Étape".into()),
                        goals: s["goals"].as_array().map(|g| g.iter().take(20).map(describe).collect()).unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            created_at: now,
            guid: guid.into(),
            name: name.into(),
            title: text(guide, "title").unwrap_or_else(|| format!("Guide de {name}")),
            import,
            steps,
            spec: String::new(),
            request: String::new(),
            reply: String::new(),
        }
    }
    pub fn date(&self) -> String {
        chrono::DateTime::from_timestamp(self.created_at, 0)
            .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y à %H:%M").to_string())
            .unwrap_or_default()
    }
}

/// `<root>/guides/<guid>`, the GUID kept to letters, digits and dashes.
pub fn folder(root: &Path, guid: &str) -> PathBuf {
    let safe: String = guid.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(100).collect();
    root.join("guides").join(if safe.is_empty() { "inconnu".into() } else { safe })
}

/// Writes the guide (atomically), then keeps only the newest `KEPT`.
pub fn save(root: &Path, guide: &SavedGuide) -> Result<(), String> {
    let dir = folder(root, &guide.guid);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Guides : {e}"))?;
    let file = dir.join(format!("{}.json", guide.created_at));
    let tmp = file.with_extension("tmp");
    let bytes = serde_json::to_vec_pretty(guide).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &file)).map_err(|e| format!("Guides : {e}"))?;
    let mut files = guide_files(&dir);
    files.sort();
    let excess = files.len().saturating_sub(KEPT);
    for old in files.into_iter().take(excess) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}
fn guide_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|x| x == "json")
                        && p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.parse::<i64>().is_ok())
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The character's saved guides, newest first. Unreadable files are skipped.
pub fn list(root: &Path, guid: &str) -> Vec<SavedGuide> {
    let mut guides: Vec<SavedGuide> = guide_files(&folder(root, guid))
        .into_iter()
        .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() <= MAX_FILE))
        .filter_map(|p| serde_json::from_slice::<SavedGuide>(&std::fs::read(p).ok()?).ok())
        .filter(|g| g.guid == guid && g.import.starts_with("!PS1!"))
        .collect();
    guides.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    guides.truncate(KEPT);
    guides
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn guides_describe_polestar_goals_in_french() {
        assert_eq!(
            describe(&json!({"t": "turnin", "quest": 1, "title": "Bandits", "npcName": "Gor'mak", "map": 1413, "x": 54.2, "y": 31.0})),
            "Rendre « Bandits » à Gor'mak (54, 31)"
        );
        assert_eq!(describe(&json!({"t": "craft", "spell": 9, "spellName": "Heaume en plaques d'acier"})), "Fabriquer Heaume en plaques d'acier");
        assert_eq!(describe(&json!({"t": "task", "text": "Livrer à Gor'mak"})), "Livrer à Gor'mak");
        assert_eq!(describe(&json!({"t": "inconnu"})), "Étape");
    }

    #[test]
    fn guides_are_kept_per_character_newest_first() {
        let root = std::env::temp_dir().join(format!("taverne-guides-{}", uuid::Uuid::new_v4()));
        let guide = json!({"title": "Groki – plan perso niv. 41", "steps": [
            {"title": "Tête : forger Heaume", "goals": [{"t": "craft", "spellName": "Heaume"}]},
            {"title": "Grand gardien (Amical DSL)"}]});
        for at in 1..=(KEPT as i64 + 3) {
            let g = SavedGuide::from_answer("Player-1-ABC", "Groki", &guide, format!("!PS1!{at}"), 1_764_600_000 + at);
            save(&root, &g).unwrap();
        }
        let other = SavedGuide::from_answer("Player-2-DEF", "Autre", &guide, "!PS1!x".into(), 1_764_600_000);
        save(&root, &other).unwrap();
        let list = list(&root, "Player-1-ABC");
        assert_eq!(list.len(), KEPT, "only the newest are kept");
        assert_eq!(list[0].import, format!("!PS1!{}", KEPT + 3));
        assert_eq!(list[0].title, "Groki – plan perso niv. 41");
        assert_eq!(list[0].steps.len(), 2);
        assert_eq!(list[0].steps[0].goals, vec!["Fabriquer Heaume"]);
        assert!(list[0].steps[1].goals.is_empty());
        assert_eq!(super::list(&root, "Player-2-DEF").len(), 1);
        assert!(super::list(&root, "Player-3").is_empty());
        // A GUID never leaves the guides folder.
        assert!(folder(&root, "../..\\x").starts_with(root.join("guides")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
