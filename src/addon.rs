//! La Taverne's own export contract. Read data, never evaluate Lua.
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read, path::Path};

pub const MAX_FILE: usize = 2 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema_version: u32,
    pub addon_version: String,
    pub captured_at: i64,
    pub interface: u32,
    pub guid: String,
    pub name: String,
    pub realm: String,
    pub level: u32,
    pub race: String,
    pub class_name: String,
    pub faction: String,
    pub guild: String,
    pub equipment: Vec<ExportItem>,
    pub bags: Vec<ExportItem>,
    pub professions: Vec<Profession>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub dungeons: Vec<Dungeon>,
    #[serde(default)]
    pub economy: Economy,
    /// Result of `/taverne diag`. Optional and read leniently: a malformed block is dropped
    /// without rejecting the rest of the export.
    #[serde(default, deserialize_with = "lenient_diag")]
    pub diag: Option<Diag>,
    /// Third-party addons whose data appears in this export (block name -> addon name).
    #[serde(default, deserialize_with = "lenient_sources")]
    pub sources: std::collections::BTreeMap<String, String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diag {
    pub at: i64,
    pub build: String,
    pub build_number: String,
    #[serde(default)]
    pub interface: u32,
    #[serde(default)]
    pub project_id: i64,
    pub apis: std::collections::BTreeMap<String, bool>,
    pub addons: Vec<String>,
    pub comm: String,
    #[serde(default)]
    pub comm_result: String,
}
impl Diag {
    fn valid(&self) -> bool {
        let now = chrono::Utc::now().timestamp();
        (1_000_000_000..=now + 300).contains(&self.at)
            && text_ok(&self.build, 32)
            && text_ok(&self.build_number, 32)
            && text_ok(&self.comm_result, 40)
            && ["ok", "pending", "no-echo", "no-api", "instance", "refused"]
                .contains(&self.comm.as_str())
            && self.apis.len() <= 64
            && self.apis.keys().all(|k| !k.is_empty() && text_ok(k, 80))
            && self.addons.len() <= 100
            && self.addons.iter().all(|a| !a.is_empty() && text_ok(a, 60))
    }
    pub fn comm_label(&self) -> &'static str {
        match self.comm.as_str() {
            "ok" => "reçu en retour (monde ouvert)",
            "pending" => "envoyé, relevé fait avant la réponse",
            "no-echo" => "envoyé, aucun retour",
            "instance" => "non essayé : en instance",
            "refused" => "refusé par le client",
            _ => "API absente",
        }
    }
    /// Plain-text report, meant to be copied and pasted.
    pub fn report(&self, addon_version: &str) -> String {
        let date = chrono::DateTime::from_timestamp(self.at, 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%d/%m/%Y à %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "date inconnue".into());
        let list = |wanted: bool| {
            let names: Vec<&str> = self
                .apis
                .iter()
                .filter(|(_, present)| **present == wanted)
                .map(|(name, _)| name.as_str())
                .collect();
            if names.is_empty() {
                "aucune".to_string()
            } else {
                names.join(", ")
            }
        };
        format!(
            "Diagnostic La Taverne (addon {addon_version}) du {date}\nClient : {} (build {}), interface {}, projet {}\nAPI présentes : {}\nAPI absentes : {}\nMessage d’addon : {} [{}]\nAddons actifs ({}) : {}",
            self.build,
            self.build_number,
            self.interface,
            self.project_id,
            list(true),
            list(false),
            self.comm_label(),
            self.comm_result,
            self.addons.len(),
            if self.addons.is_empty() {
                "aucun listé".to_string()
            } else {
                self.addons.join(", ")
            }
        )
    }
}
fn lenient_diag<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Diag>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<Diag>(value)
        .ok()
        .filter(Diag::valid))
}
fn lenient_sources<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<String, String>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(
        serde_json::from_value::<std::collections::BTreeMap<String, String>>(value)
            .ok()
            .filter(|sources| {
                sources.len() <= 10
                    && sources.iter().all(|(k, v)| {
                        !k.is_empty() && !v.is_empty() && text_ok(k, 40) && text_ok(v, 80)
                    })
            })
            .unwrap_or_default(),
    )
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Economy {
    #[serde(default)]
    pub recipes: Vec<Recipe>,
    #[serde(default)]
    pub prices: Vec<Price>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub id: u64,
    pub name: String,
    pub profession: String,
    pub captured_at: i64,
    pub reagents: Vec<Reagent>,
    pub complete: bool,
    #[serde(rename = "itemID")]
    pub item_id: u64,
    pub output_min: u32,
    pub output_max: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reagent {
    pub id: u64,
    pub name: String,
    pub quantity: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub id: u64,
    pub name: String,
    pub copper: u64,
    pub source: String,
    pub captured_at: i64,
    pub market: String,
}
impl Economy {
    pub fn validate(&self) -> bool {
        let now = chrono::Utc::now().timestamp();
        let date = |at| (1_000_000_000..=now + 300).contains(&at);
        let id = |n| (1..1_000_000_000).contains(&n);
        self.recipes.len() <= 500
            && self.prices.len() <= 400
            && self.recipes.iter().all(|r| {
                id(r.id)
                    && !r.name.is_empty()
                    && text_ok(&r.name, 300)
                    && text_ok(&r.profession, 160)
                    && date(r.captured_at)
                    && (r.item_id == 0 || id(r.item_id))
                    && r.output_min <= r.output_max
                    && r.output_max <= 10000
                    && r.reagents.len() <= 40
                    && r.reagents.iter().all(|i| {
                        id(i.id) && text_ok(&i.name, 300) && i.quantity > 0 && i.quantity <= 100000
                    })
            })
            && self.prices.iter().all(|p| {
                id(p.id)
                    && p.copper > 0
                    && p.copper <= 1_000_000_000_000
                    && date(p.captured_at)
                    && text_ok(&p.name, 300)
                    && text_ok(&p.source, 80)
                    && !p.market.is_empty()
                    && text_ok(&p.market, 330)
            })
            && self
                .recipes
                .iter()
                .map(|r| r.id)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.recipes.len()
            && self
                .prices
                .iter()
                .map(|p| (&p.market, p.id))
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.prices.len()
    }
    /// Missing observations are unknown, not deletions. Preserve last seen recipes/prices across game sessions.
    pub fn merge_previous(&mut self, previous: &Self) {
        let mut recipes: std::collections::BTreeMap<_, _> =
            previous.recipes.iter().map(|r| (r.id, r.clone())).collect();
        for r in &self.recipes {
            if recipes
                .get(&r.id)
                .is_none_or(|old| old.captured_at <= r.captured_at)
            {
                recipes.insert(r.id, r.clone());
            }
        }
        let mut prices: std::collections::BTreeMap<_, _> = previous
            .prices
            .iter()
            .map(|p| ((p.market.clone(), p.id), p.clone()))
            .collect();
        for p in &self.prices {
            let key = (p.market.clone(), p.id);
            if prices
                .get(&key)
                .is_none_or(|old| old.captured_at <= p.captured_at)
            {
                prices.insert(key, p.clone());
            }
        }
        self.recipes = recipes.into_values().collect();
        self.recipes
            .sort_by_key(|r| std::cmp::Reverse(r.captured_at));
        self.recipes.truncate(500);
        self.prices = prices.into_values().collect();
        self.prices
            .sort_by_key(|p| std::cmp::Reverse(p.captured_at));
        self.prices.truncate(400);
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dungeon {
    pub key: String,
    pub name: String,
    pub level: String,
    pub location: String,
    pub quests: Vec<Quest>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    pub id: u64,
    pub name: String,
    pub pickup: String,
    pub objective: String,
    pub note: String,
    pub faction: String,
    pub class_only: String,
    pub requires: u32,
    pub status: String,
    pub steps: Vec<QuestStep>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestStep {
    pub id: u64,
    pub name: String,
    pub pickup: String,
    pub status: String,
}
fn quest_status(s: &str) -> bool {
    ["done", "active", "todo", "unknown"].contains(&s)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportItem {
    pub id: u64,
    pub name: String,
    pub slot: u32,
    pub count: u32,
    #[serde(default)]
    pub bag: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profession {
    pub id: u32,
    pub name: String,
    pub rank: u32,
    pub max_rank: u32,
}
fn text_ok(s: &str, max: usize) -> bool {
    s.len() <= max && !s.chars().any(char::is_control)
}
impl Snapshot {
    pub fn validate(&self) -> Result<(), String> {
        if !self.economy.validate() {
            return Err("Relevé de l’atelier invalide ou trop volumineux.".into());
        }
        if self.dungeons.len() > 60
            || self.dungeons.iter().map(|d| d.quests.len()).sum::<usize>() > 700
            || self.dungeons.iter().any(|d| {
                !text_ok(&d.key, 400)
                    || !text_ok(&d.name, 400)
                    || !text_ok(&d.level, 120)
                    || !text_ok(&d.location, 1000)
                    || d.quests.len() > 80
                    || d.quests.iter().any(|q| {
                        q.id == 0
                            || q.id >= 1_000_000_000
                            || !quest_status(&q.status)
                            || q.requires > 999
                            || !text_ok(&q.name, 400)
                            || !text_ok(&q.pickup, 1200)
                            || !text_ok(&q.objective, 1200)
                            || !text_ok(&q.note, 1200)
                            || !text_ok(&q.faction, 120)
                            || !text_ok(&q.class_only, 120)
                            || q.steps.len() > 30
                            || q.steps.iter().any(|s| {
                                s.id == 0
                                    || s.id >= 1_000_000_000
                                    || !quest_status(&s.status)
                                    || !text_ok(&s.name, 400)
                                    || !text_ok(&s.pickup, 1200)
                            })
                    })
            })
        {
            return Err("Journal des donjons invalide ou trop volumineux.".into());
        }
        if self.schema_version != 1 {
            return Err("Version de relevé non prise en charge. Mettre à jour La Taverne.".into());
        }
        let now = chrono::Utc::now().timestamp();
        if !self.guid.starts_with("Player-")
            || !text_ok(&self.guid, 100)
            || self.name.trim().is_empty()
            || self.realm.trim().is_empty()
            || !text_ok(&self.name, 160)
            || !text_ok(&self.realm, 160)
            || !text_ok(&self.addon_version, 32)
            || self.level == 0
            || self.level > 999
            || self.captured_at < 1_000_000_000
            || self.captured_at > now + 300
            || [&self.race, &self.class_name, &self.faction, &self.guild]
                .iter()
                .any(|s| !text_ok(s, 160))
            || self.equipment.len() > 19
            || self.bags.len() > 600
            || self.professions.len() > 10
            || self.warnings.len() > 10
            || self.warnings.iter().any(|s| !text_ok(s, 300))
        {
            return Err("Relevé invalide ou trop volumineux.".into());
        }
        let mut equipment_slots = std::collections::BTreeSet::new();
        let mut bag_slots = std::collections::BTreeSet::new();
        for i in self.equipment.iter().chain(&self.bags) {
            if i.id == 0
                || i.id >= 1_000_000_000
                || i.count == 0
                || i.count > 1_000_000
                || !text_ok(&i.name, 300)
                || i.name.is_empty()
            {
                return Err("Objet invalide dans le relevé.".into());
            }
        }
        if self
            .equipment
            .iter()
            .any(|i| !(1..=19).contains(&i.slot) || i.count != 1 || !equipment_slots.insert(i.slot))
            || self.bags.iter().any(|i| {
                i.bag > 5 || i.slot == 0 || i.slot > 100 || !bag_slots.insert((i.bag, i.slot))
            })
            || self.professions.iter().any(|p| {
                p.name.is_empty()
                    || !text_ok(&p.name, 160)
                    || p.rank > p.max_rank
                    || p.max_rank > 10000
            })
        {
            return Err("Emplacement ou métier invalide dans le relevé.".into());
        }
        Ok(())
    }
    pub fn date(&self) -> String {
        chrono::DateTime::from_timestamp(self.captured_at, 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%d/%m/%Y à %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "Date inconnue".into())
    }
}

/// JSON text of `LaTaverneExport = "..."`, decoded without evaluating any Lua.
fn export_json(input: &[u8]) -> Result<Vec<u8>, String> {
    if input.len() > MAX_FILE {
        return Err("Fichier trop volumineux (2 Mio maximum).".into());
    }
    let source = std::str::from_utf8(input).map_err(|_| "Fichier non UTF-8")?;
    let source = source.trim_start_matches('\u{feff}').trim();
    let source = strip_settings(source)?;
    let source = source
        .strip_prefix("LaTaverneExport")
        .ok_or("Choisir la sauvegarde LaTaverne.lua, pas le fichier de l'addon.")?;
    let source = source
        .trim_start()
        .strip_prefix('=')
        .ok_or("Affectation invalide")?
        .trim_start();
    let bytes = source.as_bytes();
    if bytes.first() != Some(&b'"') {
        return Err("Chaîne de sauvegarde attendue.".into());
    }
    let (out, end) = lua_string(bytes, 1)?;
    let closed = end.is_some();
    let i = end.unwrap_or(bytes.len());
    if !closed || !strip_settings(&source[i..])?.trim().is_empty() {
        return Err(
            "Sauvegarde incomplète ou contenu inattendu. Aucun code Lua n'est exécuté.".into(),
        );
    }
    Ok(out)
}
/// Decodes the body of a double-quoted Lua string as WoW writes it; `start` is the index just
/// after the opening quote. Returns the bytes and the index after the closing quote (`None`
/// when the string is not closed). Nothing is evaluated.
pub fn lua_string(bytes: &[u8], start: usize) -> Result<(Vec<u8>, Option<usize>), String> {
    let mut out = Vec::new();
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        if b == b'"' {
            return Ok((out, Some(i)));
        }
        if b == b'\n' || b == b'\r' {
            return Err("Chaîne Lua tronquée.".into());
        }
        if b != b'\\' {
            out.push(b);
            continue;
        }
        let esc = *bytes.get(i).ok_or("Échappement incomplet")?;
        i += 1;
        match esc {
            b'\\' | b'"' | b'\'' => out.push(esc),
            b'n' | b'\n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'a' => out.push(7),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'v' => out.push(11),
            b'\r' => {
                if bytes.get(i) == Some(&b'\n') {
                    i += 1;
                }
                out.push(b'\n');
            }
            b'0'..=b'9' => {
                let mut n = (esc - b'0') as u16;
                for _ in 0..2 {
                    match bytes.get(i) {
                        Some(c @ b'0'..=b'9') => {
                            n = n * 10 + (c - b'0') as u16;
                            i += 1;
                        }
                        _ => break,
                    }
                }
                out.push(u8::try_from(n).map_err(|_| "Échappement Lua hors plage")?);
            }
            _ => return Err("Échappement Lua non reconnu.".into()),
        }
    }
    Ok((out, None))
}
/// Only `LaTaverneExport = "..."` is accepted. Strict bounded Lua string decoder,
/// supporting WoW's escaped quotes, decimal byte escapes and escaped newlines.
pub fn parse_saved_variables(input: &[u8]) -> Result<Snapshot, String> {
    let out = export_json(input)?;
    let snapshot: Snapshot =
        serde_json::from_slice(&out).map_err(|_| "Relevé JSON incomplet ou invalide")?;
    snapshot.validate()?;
    Ok(snapshot)
}
/// The checked snapshot plus the complete export as written by the addon, every section
/// included (the application only models some of them).
pub fn read_export(path: &Path) -> Result<(Snapshot, serde_json::Value), String> {
    let bytes = read_file(path)?;
    let snapshot = parse_saved_variables(&bytes)?;
    let raw = serde_json::from_slice(&export_json(&bytes)?)
        .map_err(|_| "Relevé JSON incomplet ou invalide")?;
    Ok((snapshot, raw))
}
// WoW writes both saved variables into one file. Accept only our numeric angle
// table, before or after the export; never evaluate or skip arbitrary Lua.
fn strip_settings(source: &str) -> Result<&str, String> {
    let source = source.trim();
    let Some(rest) = source.strip_prefix("LaTaverneSettings") else {
        return Ok(source);
    };
    let rest = rest
        .trim_start()
        .strip_prefix('=')
        .ok_or("Réglages invalides")?
        .trim_start();
    let rest = rest
        .strip_prefix('{')
        .ok_or("Réglages invalides")?
        .trim_start();
    let rest = if let Some(rest) = rest.strip_prefix('}') {
        rest
    } else {
        let rest = rest
            .strip_prefix("[\"angle\"]")
            .ok_or("Réglage inconnu")?
            .trim_start();
        let rest = rest.strip_prefix('=').ok_or("Angle invalide")?.trim_start();
        let end = rest
            .find(|c: char| c == ',' || c == '}' || c.is_whitespace())
            .ok_or("Angle tronqué")?;
        let angle = rest[..end].parse::<f64>().map_err(|_| "Angle invalide")?;
        if !angle.is_finite() || angle.abs() > 10000. {
            return Err("Angle hors limites".into());
        }
        let rest = rest[end..].trim_start();
        let rest = rest.strip_prefix(',').unwrap_or(rest).trim_start();
        rest.strip_prefix('}').ok_or("Réglages invalides")?
    };
    Ok(rest.trim_start())
}
fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| format!("Sauvegarde inaccessible : {e}"))?
        .take((MAX_FILE + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}
pub fn read_snapshot(path: &Path) -> Result<Snapshot, String> {
    parse_saved_variables(&read_file(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A real save, read-only: `TAVERNE_EXPORT=<…/LaTaverne.lua> cargo test -- --ignored real_export --nocapture`.
    #[test]
    #[ignore]
    fn real_export() {
        let path = std::env::var("TAVERNE_EXPORT").expect("TAVERNE_EXPORT");
        match read_snapshot(Path::new(&path)) {
            Ok(s) => println!("lu : {} niveau {}, {} métiers, {} recettes", s.name, s.level, s.professions.len(), s.economy.recipes.len()),
            Err(e) => panic!("refusé : {e}"),
        }
    }
    #[test]
    fn reads_actual_lua_export_from_mocked_game() {
        let s =
            parse_saved_variables(include_bytes!("../addon/tests/generated-snapshot.lua")).unwrap();
        assert_eq!(s.name, "Élodie Test");
        assert_eq!(s.professions.len(), 3);
        assert_eq!(s.bags[0].count, 7);
        assert_eq!(s.equipment[0].id, 123);
    }
    #[test]
    fn economy_roundtrip_preserves_observations_without_inventing_prices() {
        let s = parse_saved_variables(include_bytes!(
            "../addon/tests/generated-economy-snapshot.lua"
        ))
        .unwrap();
        assert_eq!(s.economy.recipes.len(), 2);
        assert_eq!(
            s.economy
                .prices
                .iter()
                .find(|p| p.id == 456)
                .unwrap()
                .copper,
            1250
        );
        let mut merged = Economy::default();
        merged.merge_previous(&s.economy);
        assert_eq!(merged.recipes.len(), 2);
        let mut bad = merged.clone();
        bad.prices[0].copper = 0;
        assert!(!bad.validate());
        bad = merged.clone();
        bad.recipes[0].reagents.push(Reagent {
            id: 0,
            name: "Bad".into(),
            quantity: 2,
        });
        assert!(!bad.validate());
        bad = merged.clone();
        bad.prices.push(bad.prices[0].clone());
        assert!(!bad.validate());
        let mut newer = merged.clone();
        newer.prices[0].captured_at += 1;
        newer.prices[0].copper = 1300;
        newer.merge_previous(&merged);
        assert_eq!(newer.prices[0].copper, 1300);
    }
    #[test]
    fn addon_dungeon_bridge_roundtrip_and_bounds() {
        let s = parse_saved_variables(include_bytes!(
            "../addon/tests/generated-dungeon-snapshot.lua"
        ))
        .unwrap();
        assert_eq!(s.dungeons[0].quests[1].status, "done");
        assert_eq!(s.dungeons[0].quests[0].steps[0].pickup, "First NPC");
        let mut bad = s.clone();
        bad.dungeons[0].quests[0].status = "invalid".into();
        assert!(bad.validate().is_err());
        let mut bad = s.clone();
        bad.dungeons = vec![s.dungeons[0].clone(); 61];
        assert!(bad.validate().is_err());
    }
    #[test]
    fn diagnostic_from_the_mocked_game_is_read_and_reported() {
        let s = parse_saved_variables(include_bytes!(
            "../addon/tests/generated-diag-snapshot.lua"
        ))
        .unwrap();
        assert_eq!(s.addon_version, "0.6.2");
        assert!(s.sources.is_empty());
        let diag = s.diag.expect("diag");
        assert_eq!(diag.comm, "ok");
        assert_eq!(diag.project_id, 18);
        assert!(diag.apis["C_ChatInfo.SendAddonMessage"]);
        assert!(!diag.apis["GetItemInfo"]);
        assert_eq!(diag.addons, ["Questie", "ForeverDungeonJournal"]);
        let report = diag.report(&s.addon_version);
        assert!(report.contains("interface 16001"));
        assert!(report.contains("API absentes : C_AuctionHouse.GetBrowseResults"));
        assert!(report.contains("reçu en retour"));
        assert!(report.contains("Addons actifs (2) : Questie, ForeverDungeonJournal"));
    }
    #[test]
    fn exports_without_or_with_a_malformed_diagnostic_are_still_read() {
        // Older addon: no diag, no sources.
        let s = parse_saved_variables(lua(&fixture()).as_bytes()).unwrap();
        assert!(s.diag.is_none() && s.sources.is_empty());
        let good = serde_json::json!({"at":1700000000,"build":"1.60.1","buildNumber":"70338",
            "interface":16001,"projectId":18,"apis":{"GetMoney":true},"addons":["Questie"],
            "comm":"no-echo","commResult":"0"});
        let mut v = fixture();
        v["diag"] = good.clone();
        v["sources"] = serde_json::json!({"dungeons":"ForeverDungeonJournal"});
        let s = parse_saved_variables(lua(&v).as_bytes()).unwrap();
        assert_eq!(s.diag.as_ref().unwrap().comm, "no-echo");
        assert_eq!(s.sources["dungeons"], "ForeverDungeonJournal");
        // Out-of-bounds or malformed blocks are dropped; the character is still read.
        let mut wrong_comm = good.clone();
        wrong_comm["comm"] = "autre".into();
        let mut too_many = good.clone();
        too_many["addons"] = serde_json::Value::Array(vec!["A".into(); 101]);
        let mut long_key = good.clone();
        long_key["apis"] = serde_json::json!({"x".repeat(81): true});
        for bad in [
            serde_json::json!("texte"),
            serde_json::json!({"at":1700000000}),
            wrong_comm,
            too_many,
            long_key,
        ] {
            let mut v = fixture();
            v["diag"] = bad;
            v["sources"] = serde_json::json!({"dungeons": "x".repeat(81)});
            let s = parse_saved_variables(lua(&v).as_bytes()).unwrap();
            assert!(s.diag.is_none() && s.sources.is_empty());
            assert_eq!(s.name, "Élodie");
        }
    }
    fn fixture() -> serde_json::Value {
        serde_json::json!({"schemaVersion":1,"addonVersion":"0.1.0","capturedAt":1700000000,
            "interface":16001,"guid":"Player-1-ABC","name":"Élodie","realm":"Test",
            "level":20,"race":"Orc","className":"Démoniste","faction":"Horde","guild":"",
            "equipment":[],"bags":[{"id":123,"name":"Étoffe","count":2,"bag":0,"slot":1}],
            "professions":[],"warnings":[]})
    }
    fn lua(v: &serde_json::Value) -> String {
        format!(
            "LaTaverneExport = {}\n",
            serde_json::to_string(&v.to_string()).unwrap()
        )
    }
    #[test]
    fn unicode_and_quotes_roundtrip() {
        let mut v = fixture();
        v["guild"] = "L'\"amitié\" \\ test".into();
        let s = parse_saved_variables(lua(&v).as_bytes()).unwrap();
        assert_eq!(s.name, "Élodie");
        assert_eq!(s.guild, "L'\"amitié\" \\ test");
        assert_eq!(s.bags[0].count, 2);
    }
    #[test]
    fn addon_minimap_settings_before_or_after_export_are_data_only() {
        let export = lua(&fixture());
        let settings = "LaTaverneSettings = {\n [\"angle\"] = -42.125,\n}\n";
        assert!(parse_saved_variables(format!("{settings}{export}").as_bytes()).is_ok());
        assert!(parse_saved_variables(format!("{export}{settings}").as_bytes()).is_ok());
        assert!(parse_saved_variables(
            format!("{export}LaTaverneSettings = {{[\"angle\"] = os.execute('x')}}").as_bytes()
        )
        .is_err());
        assert!(parse_saved_variables(format!("{export}{settings}print('x')").as_bytes()).is_err());
    }
    #[test]
    fn decimal_utf8_byte_escapes() {
        let text = lua(&fixture()).replace('É', "\\195\\137");
        assert_eq!(
            parse_saved_variables(text.as_bytes()).unwrap().name,
            "Élodie"
        );
    }
    #[test]
    fn rejects_code_truncation_and_oversize() {
        let text = lua(&fixture());
        assert!(parse_saved_variables(format!("{text} os.execute(\"bad\")").as_bytes()).is_err());
        assert!(parse_saved_variables(&text.as_bytes()[..text.len() - 3]).is_err());
        assert!(parse_saved_variables(&vec![b' '; MAX_FILE + 1]).is_err());
        assert!(parse_saved_variables(b"LaTaverneExport = loadstring('bad')()").is_err());
    }
    #[test]
    fn rejects_unsupported_schema_and_duplicate_slots() {
        let mut v = fixture();
        v["schemaVersion"] = 2.into();
        assert!(parse_saved_variables(lua(&v).as_bytes()).is_err());
        v["schemaVersion"] = 1.into();
        let duplicate = v["bags"][0].clone();
        v["bags"].as_array_mut().unwrap().push(duplicate);
        assert!(parse_saved_variables(lua(&v).as_bytes()).is_err());
    }
}
