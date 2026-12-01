//! Le Codex (1/12/2026) : les tables du client WoW Forever exportées par wago.tools
//! (produit `wowf`), lues en CSV et mises en lignes du Grimoire (objets, factions).
//! Données de Blizzard, accès toléré, sans compte ; elles ne vont que dans la base privée.
//! Les fichiers téléchargés sont gardés par build : un build déjà lu ne se retélécharge pas.
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

pub const SOURCE: &str = "wago.tools";
const BASE: &str = "https://wago.tools";
const PRODUCT: &str = "wowf";
const MAX_CSV: u64 = 64 * 1024 * 1024;

/// A CSV export: header names -> column, then the rows (RFC 4180: quotes, doubled quotes,
/// line breaks inside quotes).
pub struct Csv {
    header: HashMap<String, usize>,
    pub rows: Vec<Vec<String>>,
}
impl Csv {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut rows: Vec<Vec<String>> = vec![];
        let mut row: Vec<String> = vec![];
        let mut field = String::new();
        let mut quoted = false;
        let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
        while let Some(c) = chars.next() {
            if quoted {
                match c {
                    '"' if chars.peek() == Some(&'"') => {
                        chars.next();
                        field.push('"');
                    }
                    '"' => quoted = false,
                    _ => field.push(c),
                }
                continue;
            }
            match c {
                '"' if field.is_empty() => quoted = true,
                ',' => row.push(std::mem::take(&mut field)),
                '\r' => {}
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                _ => field.push(c),
            }
        }
        if quoted {
            return Err("CSV : guillemet non fermé.".into());
        }
        if !field.is_empty() || !row.is_empty() {
            row.push(field);
            rows.push(row);
        }
        if rows.is_empty() {
            return Err("CSV vide.".into());
        }
        let header = rows.remove(0).into_iter().enumerate().map(|(i, h)| (h, i)).collect();
        Ok(Self { header, rows })
    }
    pub fn col(&self, name: &str) -> Result<usize, String> {
        self.header.get(name).copied().ok_or_else(|| format!("Colonne {name} absente."))
    }
}
fn cell<'a>(row: &'a [String], col: usize) -> &'a str {
    row.get(col).map(String::as_str).unwrap_or("")
}
fn int(row: &[String], col: usize) -> Option<i64> {
    cell(row, col).trim().parse().ok()
}

pub struct Wago {
    http: reqwest::blocking::Client,
    cache: PathBuf,
    pub build: String,
}
impl Wago {
    /// `build`: a given client build, else the newest `wowf` build wago.tools knows.
    pub fn connect(cache_root: &Path, build: Option<String>) -> Result<Self, String> {
        let http = reqwest::blocking::Client::builder()
            .user_agent(concat!("la-taverne-codex/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|e| e.to_string())?;
        let build = match build {
            Some(b) => b,
            None => {
                let builds: Value = http
                    .get(format!("{BASE}/api/builds"))
                    .send()
                    .and_then(|r| r.error_for_status())
                    .and_then(|r| r.json())
                    .map_err(|e| format!("wago.tools : liste des builds illisible ({e})"))?;
                newest_build(&builds).ok_or("wago.tools : aucun build wowf.")?
            }
        };
        if build.is_empty() || !build.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err(format!("Build invalide : {build}"));
        }
        let cache = cache_root.join(&build);
        Ok(Self { http, cache, build })
    }
    /// One table, in English (`None`) or in a locale (`frFR`).
    pub fn table(&self, name: &str, locale: Option<&str>) -> Result<Csv, String> {
        let file = self.cache.join(format!("{name}.{}.csv", locale.unwrap_or("enUS")));
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(_) => {
                let mut url = format!("{BASE}/db2/{name}/csv?build={}", self.build);
                if let Some(locale) = locale {
                    url.push_str(&format!("&locale={locale}"));
                }
                let response = self
                    .http
                    .get(&url)
                    .send()
                    .and_then(|r| r.error_for_status())
                    .map_err(|e| format!("wago.tools {name} : {e}"))?;
                if response.content_length().is_some_and(|n| n > MAX_CSV) {
                    return Err(format!("wago.tools {name} : fichier trop gros."));
                }
                let text = response.text().map_err(|e| format!("wago.tools {name} : {e}"))?;
                if text.len() as u64 > MAX_CSV {
                    return Err(format!("wago.tools {name} : fichier trop gros."));
                }
                std::fs::create_dir_all(&self.cache).map_err(|e| e.to_string())?;
                let tmp = file.with_extension("tmp");
                std::fs::write(&tmp, &text).and_then(|_| std::fs::rename(&tmp, &file)).map_err(|e| e.to_string())?;
                text
            }
        };
        Csv::parse(&text).map_err(|e| format!("{name} : {e}"))
    }
}

/// The newest `wowf` build in wago.tools' list (`created_at` is "AAAA-MM-JJ HH:MM:SS").
pub fn newest_build(builds: &Value) -> Option<String> {
    builds[PRODUCT]
        .as_array()?
        .iter()
        .filter(|b| b["is_bgdl"] != json!(true))
        .max_by(|a, b| a["created_at"].as_str().cmp(&b["created_at"].as_str()))
        .and_then(|b| b["version"].as_str())
        .map(String::from)
}

/// Side of a race mask: 1 Alliance, 2 Horde, None = both (or every race). The client splits the
/// 64-bit mask into two signed 32-bit halves (`AllowableRace_0` low, `_1` high); -1 -1 = every race.
/// `races`: playable race bit -> Alliance (0) or Horde (1).
fn side(low: i64, high: i64, races: &HashMap<u32, i64>) -> Option<i64> {
    let mask = (low as u32 as u64) | ((high as u32 as u64) << 32);
    if mask == 0 || mask == u64::MAX {
        return None;
    }
    let mut sides = HashSet::new();
    for (bit, faction) in races {
        if *bit < 64 && mask >> bit & 1 == 1 {
            sides.insert(*faction);
        }
    }
    match (sides.contains(&0), sides.contains(&1)) {
        (true, false) => Some(1),
        (false, true) => Some(2),
        _ => None,
    }
}

/// Rows read from the client tables, by Grimoire table.
pub struct Rows {
    pub items: Vec<Value>,
    pub factions: Vec<Value>,
}

pub fn read(w: &Wago) -> Result<Rows, String> {
    // Playable races: bit -> side.
    let races_csv = w.table("ChrRaces", None)?;
    let (bit_c, side_c) = (races_csv.col("PlayableRaceBit")?, races_csv.col("Alliance")?);
    let races: HashMap<u32, i64> = races_csv
        .rows
        .iter()
        .filter_map(|r| {
            let bit = int(r, bit_c).filter(|b| (0..64).contains(b))?;
            let side = int(r, side_c).filter(|s| *s == 0 || *s == 1)?;
            Some((bit as u32, side))
        })
        .collect();

    // Item class and subclass, icon (Item), and French names (ItemSparse frFR).
    let item = w.table("Item", None)?;
    let (i_id, i_class, i_sub, i_icon) =
        (item.col("ID")?, item.col("ClassID")?, item.col("SubclassID")?, item.col("IconFileDataID")?);
    let kinds: HashMap<i64, (Option<i64>, Option<i64>, Option<i64>)> = item
        .rows
        .iter()
        .filter_map(|r| Some((int(r, i_id)?, (int(r, i_class), int(r, i_sub), int(r, i_icon).filter(|i| *i > 0)))))
        .collect();
    let fr = w.table("ItemSparse", Some("frFR"))?;
    let (fr_id, fr_name) = (fr.col("ID")?, fr.col("Display_lang")?);
    let names_fr: HashMap<i64, String> = fr
        .rows
        .iter()
        .filter_map(|r| Some((int(r, fr_id)?, cell(r, fr_name).to_string())))
        .filter(|(_, n)| !n.is_empty())
        .collect();

    let sparse = w.table("ItemSparse", None)?;
    let c = |name: &str| sparse.col(name);
    let (id_c, name_c, quality_c, ilvl_c, req_c, slot_c) =
        (c("ID")?, c("Display_lang")?, c("OverallQualityID")?, c("ItemLevel")?, c("RequiredLevel")?, c("InventoryType")?);
    let (class_c, race0_c, race1_c, bond_c, sell_c) =
        (c("AllowableClass")?, c("AllowableRace_0")?, c("AllowableRace_1")?, c("Bonding")?, c("SellPrice")?);
    let mut items = Vec::with_capacity(sparse.rows.len());
    for r in &sparse.rows {
        let Some(id) = int(r, id_c) else { continue };
        let name = cell(r, name_c);
        if name.is_empty() {
            continue;
        }
        let (item_class, subclass, icon) = kinds.get(&id).copied().unwrap_or((None, None, None));
        let class_mask = int(r, class_c).filter(|m| *m > 0 && *m != 0x7fff && *m != 0xffff);
        items.push(json!({
            "id": id, "name_en": name, "name_fr": names_fr.get(&id),
            "quality": int(r, quality_c), "ilvl": int(r, ilvl_c), "req_level": int(r, req_c),
            "slot": int(r, slot_c),
            // Same "class:subclass" form as the Polestar rows.
            "armor_type": item_class.zip(subclass).map(|(a, b)| format!("{a}:{b}")),
            "item_class": item_class, "subclass": subclass, "class_mask": class_mask,
            "side": side(int(r, race0_c).unwrap_or(0), int(r, race1_c).unwrap_or(0), &races),
            "bonding": int(r, bond_c), "sell_price": int(r, sell_c).filter(|p| *p > 0), "icon": icon,
        }));
    }

    let factions_en = w.table("Faction", None)?;
    let factions_fr = w.table("Faction", Some("frFR"))?;
    let (f_id, f_name) = (factions_fr.col("ID")?, factions_fr.col("Name_lang")?);
    let faction_fr: HashMap<i64, String> =
        factions_fr.rows.iter().filter_map(|r| Some((int(r, f_id)?, cell(r, f_name).to_string()))).collect();
    let (f_id, f_name, f_index) = (factions_en.col("ID")?, factions_en.col("Name_lang")?, factions_en.col("ReputationIndex")?);
    let factions = factions_en
        .rows
        .iter()
        .filter_map(|r| {
            let id = int(r, f_id)?;
            let name = cell(r, f_name);
            // Reputations the player can have (an index in the reputation list).
            (!name.is_empty() && int(r, f_index).is_some_and(|i| i >= 0))
                .then(|| json!({"id": id, "name_en": name, "name_fr": faction_fr.get(&id)}))
        })
        .collect();
    Ok(Rows { items, factions })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_csv_quotes_commas_and_line_breaks() {
        let csv = Csv::parse("ID,Name_lang,Note\r\n19019,\"Thunderfury, Blessed\",\"a \"\"b\"\"\nc\"\n2,x,\n").unwrap();
        assert_eq!(csv.rows.len(), 2);
        assert_eq!(csv.rows[0][csv.col("Name_lang").unwrap()], "Thunderfury, Blessed");
        assert_eq!(csv.rows[0][2], "a \"b\"\nc");
        assert_eq!(csv.rows[1], vec!["2", "x", ""]);
        assert!(Csv::parse("A\n\"open").is_err());
    }

    #[test]
    fn codex_newest_build_by_date() {
        let builds = json!({"wowf": [
            {"version": "1.60.1.71091", "created_at": "2026-11-24 15:21:07"},
            {"version": "1.60.1.71139", "created_at": "2026-11-25 19:13:07"},
            {"version": "1.60.1.99999", "created_at": "2026-11-30 10:00:00", "is_bgdl": true}],
            "wow": [{"version": "12.0", "created_at": "2027-01-01 00:00:00"}]});
        assert_eq!(newest_build(&builds).as_deref(), Some("1.60.1.71139"));
        assert_eq!(newest_build(&json!({})), None);
    }

    #[test]
    fn codex_side_of_race_masks() {
        // Human bit 0 Alliance, Orc bit 1 Horde, Skyborne bit 33 Horde (in the high half).
        let races: HashMap<u32, i64> = [(0, 0), (1, 1), (33, 1)].into_iter().collect();
        assert_eq!(side(0, 0, &races), None);
        assert_eq!(side(-1, -1, &races), None);
        assert_eq!(side(0b01, 0, &races), Some(1));
        assert_eq!(side(0b10, 0, &races), Some(2));
        assert_eq!(side(0, 0b10, &races), Some(2));
        assert_eq!(side(0b11, 0, &races), None);
        // A signed low half (bit 31 set) still reads as bits.
        assert_eq!(side(i32::MIN as i64 | 1, 0, &races), Some(1));
    }
}
