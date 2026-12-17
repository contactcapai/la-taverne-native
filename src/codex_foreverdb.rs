//! Talent trees from ForeverDB.net (https://foreverdb.net), read once per game build from this
//! PC and kept as one small file per class. The data is theirs (GPL-3.0 with attribution): every
//! file carries the credit line, and the application shows it wherever a tree appears.
//! The key stays out of the repository and of the command line: `FOREVERDB_API_KEY`, else the
//! private file `C:\ClesPrivees\foreverdb.env`.
use serde_json::{json, Value};
use std::{path::Path, time::Duration};

pub const CLASSES: [&str; 9] = [
    "warrior", "paladin", "hunter", "rogue", "priest", "shaman", "mage", "warlock", "druid",
];
const API: &str = "https://api.foreverdb.net/api/v1";
/// ForeverDB asks servers to name themselves; the free plan allows 30 calls a minute.
const AGENT: &str = "LaTaverne/1.1 (+https://taverne-native.esportdessacres.fr)";
const PAUSE: Duration = Duration::from_millis(2200);

pub fn key() -> Result<String, String> {
    let from_file = || {
        std::fs::read_to_string(r"C:\ClesPrivees\foreverdb.env").ok().and_then(|text| {
            text.lines()
                .find_map(|l| l.trim().strip_prefix("FOREVERDB_API_KEY=").map(|k| k.trim().to_string()))
        })
    };
    std::env::var("FOREVERDB_API_KEY")
        .ok()
        .or_else(from_file)
        .filter(|k| k.len() >= 16)
        .ok_or_else(|| "Clé ForeverDB introuvable : FOREVERDB_API_KEY ou C:\\ClesPrivees\\foreverdb.env".into())
}

pub struct Client {
    http: reqwest::blocking::Client,
    key: String,
    pub calls: usize,
}
impl Client {
    pub fn new(key: String) -> Result<Self, String> {
        let http = reqwest::blocking::Client::builder()
            .user_agent(AGENT)
            .timeout(Duration::from_secs(40))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { http, key, calls: 0 })
    }
    /// One paced call; waits and retries once when the service says to slow down.
    fn get(&mut self, path: &str) -> Result<Value, String> {
        for attempt in 0..2 {
            if self.calls > 0 {
                std::thread::sleep(PAUSE);
            }
            self.calls += 1;
            let response = self
                .http
                .get(format!("{API}{path}"))
                .header("X-API-Key", &self.key)
                .send()
                .map_err(|e| format!("ForeverDB injoignable : {}", e.without_url()))?;
            let status = response.status().as_u16();
            if status == 429 && attempt == 0 {
                let wait = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(60)
                    .min(120);
                std::thread::sleep(Duration::from_secs(wait + 1));
                continue;
            }
            if status != 200 {
                return Err(format!("ForeverDB a répondu {status} pour {path}."));
            }
            return response.json().map_err(|_| "Réponse ForeverDB illisible.".to_string());
        }
        Err("ForeverDB demande de ralentir : réessayez plus tard.".into())
    }
}

/// The trimmed tree of one class: what the character sheet draws, nothing else.
pub fn class_trees(client: &mut Client, class: &str, now: i64) -> Result<Value, String> {
    let answer = client.get(&format!("/classes/{class}?lang=fr"))?;
    let mut trees = vec![];
    for tree in answer["data"]["talentTrees"].as_array().ok_or("Arbres de talents absents.")? {
        let mut talents = vec![];
        for talent in tree["talents"].as_array().into_iter().flatten() {
            let ranks = talent["ranks"].as_array().cloned().unwrap_or_default();
            let first = ranks.first().and_then(|r| r["spellId"].as_u64());
            // The class answer keeps the English name: the spell's own page has the game's French one.
            let name_fr = match first {
                Some(spell) => client
                    .get(&format!("/spells/{spell}?lang=fr"))
                    .ok()
                    .and_then(|s| s["data"]["name"].as_str().map(str::to_string)),
                None => None,
            };
            talents.push(shape_talent(talent, name_fr));
        }
        trees.push(json!({ "name": tree["name"], "talents": talents }));
    }
    Ok(json!({
        "class": class,
        "build": answer["meta"]["build"],
        "fetchedAt": now,
        "source": "ForeverDB.net",
        "sourceUrl": "https://foreverdb.net",
        "attribution": answer["meta"]["attribution"],
        "trees": trees,
    }))
}
fn shape_talent(talent: &Value, name_fr: Option<String>) -> Value {
    let ranks: Vec<Value> = talent["ranks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| json!({ "spellId": r["spellId"], "text": r["description"] }))
        .collect();
    let requires: Vec<Value> = talent["prerequisites"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| json!({ "id": p["talentId"], "rank": p["rank"] }))
        .collect();
    json!({
        "id": talent["id"],
        "name": name_fr.unwrap_or_else(|| talent["name"].as_str().unwrap_or("").to_string()),
        "nameEn": talent["name"],
        "tier": talent["tier"],
        "column": talent["column"],
        "level": talent["level"],
        "maxRanks": talent["maxRanks"],
        "requires": requires,
        "ranks": ranks,
    })
}

pub fn write(folder: &Path, class: &str, trees: &Value) -> Result<std::path::PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{} : {e}", folder.display()))?;
    let file = folder.join(format!("talents-{class}.json"));
    std::fs::write(&file, serde_json::to_vec(trees).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{} : {e}", file.display()))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn foreverdb_talent_keeps_its_place_ranks_and_prerequisites() {
        let talent = json!({"id": 7, "name": "Illumination", "tier": 3, "column": 2, "level": 20, "maxRanks": 5,
            "icon": "https://example.invalid/i.webp",
            "prerequisites": [{"talentId": 5, "rank": 2}],
            "ranks": [{"rank": 1, "spellId": 20210, "description": "Texte", "descriptionEn": "Text"}]});
        let shaped = shape_talent(&talent, Some("Illumination FR".into()));
        assert_eq!(shaped["name"], "Illumination FR");
        assert_eq!(shaped["nameEn"], "Illumination");
        assert_eq!((shaped["tier"].as_u64(), shaped["column"].as_u64()), (Some(3), Some(2)));
        assert_eq!(shaped["requires"][0], json!({"id": 5, "rank": 2}));
        assert_eq!(shaped["ranks"][0], json!({"spellId": 20210, "text": "Texte"}));
        // No icon address and no English text: only what the sheet shows.
        assert!(shaped.get("icon").is_none());
        assert_eq!(shape_talent(&talent, None)["name"], "Illumination");
    }
}
