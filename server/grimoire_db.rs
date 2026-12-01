//! « Le Grimoire » (0.8, step 3): one SQLite file next to the API state, private to its owner.
//! Personal tables (characters, captures, merged state, auction prices) and reference tables
//! read from the owner's installed addons. Every reference row keeps its source and date.
use rusqlite::{params, Connection};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const MAX_ROWS: usize = 5000;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS characters(
    id INTEGER PRIMARY KEY, guid TEXT NOT NULL UNIQUE, name TEXT NOT NULL, realm TEXT NOT NULL,
    faction TEXT, class TEXT, race TEXT, slug TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS snapshots(
    id INTEGER PRIMARY KEY, character_id INTEGER NOT NULL REFERENCES characters(id),
    captured_at INTEGER NOT NULL, source TEXT NOT NULL, received_at INTEGER NOT NULL, raw TEXT NOT NULL,
    UNIQUE(character_id, captured_at));
CREATE TABLE IF NOT EXISTS char_state(
    character_id INTEGER NOT NULL REFERENCES characters(id), section TEXT NOT NULL,
    data TEXT NOT NULL, captured_at INTEGER NOT NULL, PRIMARY KEY(character_id, section));
CREATE TABLE IF NOT EXISTS ah_prices(
    item_id INTEGER NOT NULL, realm_faction TEXT NOT NULL, day INTEGER NOT NULL,
    min_copper INTEGER NOT NULL, source TEXT NOT NULL, seen_at INTEGER NOT NULL,
    PRIMARY KEY(item_id, realm_faction, day, source));
CREATE TABLE IF NOT EXISTS items(
    id INTEGER PRIMARY KEY, name_en TEXT, name_fr TEXT, quality INTEGER, ilvl INTEGER, req_level INTEGER,
    slot INTEGER, armor_type TEXT, stats TEXT, sources TEXT,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL);
CREATE TABLE IF NOT EXISTS quests(
    id INTEGER PRIMARY KEY, title_en TEXT, title_fr TEXT, level INTEGER, min_level INTEGER, faction INTEGER,
    start_npc TEXT, end_npc TEXT, zone INTEGER, pre TEXT, rewards TEXT,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL);
CREATE TABLE IF NOT EXISTS npcs(
    id INTEGER PRIMARY KEY, name_en TEXT, name_fr TEXT, faction TEXT, roles TEXT, spots TEXT, level INTEGER,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL);
CREATE TABLE IF NOT EXISTS recipes(
    spell_id INTEGER PRIMARY KEY, item_id INTEGER, profession TEXT, skill_req INTEGER, reagents TEXT,
    recipe_item_id INTEGER, sources TEXT,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL);
CREATE TABLE IF NOT EXISTS vendors(
    npc_id INTEGER NOT NULL, item_id INTEGER NOT NULL, price INTEGER, currency TEXT, rep_faction INTEGER,
    rep_standing INTEGER,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL,
    PRIMARY KEY(npc_id, item_id));
CREATE TABLE IF NOT EXISTS factions(
    id INTEGER PRIMARY KEY, name_en TEXT, name_fr TEXT, side TEXT,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL);
CREATE TABLE IF NOT EXISTS gear_picks(
    class TEXT NOT NULL, spec TEXT NOT NULL, faction TEXT NOT NULL, slot TEXT NOT NULL, item_id INTEGER NOT NULL,
    min_level INTEGER NOT NULL, max_level INTEGER NOT NULL, rank INTEGER NOT NULL, score REAL, flag INTEGER,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL,
    PRIMARY KEY(class, spec, faction, slot, item_id, min_level));
CREATE TABLE IF NOT EXISTS writs(
    item_id INTEGER PRIMARY KEY, name_fr TEXT, tier INTEGER, rep INTEGER, item_requested INTEGER,
    customer TEXT, zone TEXT, profession TEXT, skill INTEGER,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL);
CREATE TABLE IF NOT EXISTS facts(
    id INTEGER PRIMARY KEY, topic TEXT NOT NULL, statement TEXT NOT NULL, source_url TEXT, verified_at INTEGER);
CREATE TABLE IF NOT EXISTS gear_facts(
    item_id INTEGER NOT NULL, class TEXT NOT NULL, name TEXT, quality INTEGER, ilvl INTEGER, req_level INTEGER,
    source_type TEXT, quest_name TEXT, zone TEXT,
    source TEXT NOT NULL, source_version TEXT, fetched_at INTEGER NOT NULL, confidence REAL,
    PRIMARY KEY(item_id, class));
CREATE INDEX IF NOT EXISTS gear_picks_level ON gear_picks(class, spec, faction, min_level, max_level);
CREATE INDEX IF NOT EXISTS ah_prices_item ON ah_prices(item_id, realm_faction);
";

/// Reference tables the ingestion may fill, with their columns. Values that are JSON
/// (objects, arrays) are stored as text.
const TABLES: [(&str, &[&str]); 9] = [
    ("items", &["id", "name_en", "name_fr", "quality", "ilvl", "req_level", "slot", "armor_type", "stats", "sources",
        "item_class", "subclass", "class_mask", "side", "bonding", "sell_price", "icon"]),
    ("quests", &["id", "title_en", "title_fr", "level", "min_level", "faction", "start_npc", "end_npc", "zone", "pre", "rewards", "elite"]),
    ("npcs", &["id", "name_en", "name_fr", "faction", "roles", "spots", "level"]),
    ("recipes", &["spell_id", "item_id", "profession", "skill_req", "reagents", "recipe_item_id", "sources"]),
    ("vendors", &["npc_id", "item_id", "price", "currency", "rep_faction", "rep_standing"]),
    ("factions", &["id", "name_en", "name_fr", "side"]),
    ("gear_picks", &["class", "spec", "faction", "slot", "item_id", "min_level", "max_level", "rank", "score", "flag", "ord"]),
    ("gear_facts", &["item_id", "class", "name", "quality", "ilvl", "req_level", "source_type", "quest_name", "zone"]),
    ("writs", &["item_id", "name_fr", "tier", "rep", "item_requested", "customer", "zone", "profession", "skill"]),
];
/// Columns added after the first deployment (30/11/2026): created on an existing file.
/// Items (1/12/2026, Codex): item class and subclass, classes allowed (bit mask, null = all),
/// side (1 Alliance, 2 Horde, null = both), binding, sell price (copper), icon file id.
const ADDED: [(&str, &str, &str); 10] = [
    ("quests", "elite", "INTEGER"),
    ("gear_picks", "ord", "INTEGER"),
    ("characters", "name_realm", "TEXT"),
    ("items", "item_class", "INTEGER"),
    ("items", "subclass", "INTEGER"),
    ("items", "class_mask", "INTEGER"),
    ("items", "side", "INTEGER"),
    ("items", "bonding", "INTEGER"),
    ("items", "sell_price", "INTEGER"),
    ("items", "icon", "INTEGER"),
];
/// "groki-schlingue": lowercased by Rust (SQLite's lower() leaves accents as they are).
fn name_realm(name: &str, realm: &str) -> String {
    format!("{name}-{realm}").to_lowercase()
}
const COUNTED: [&str; 14] = [
    "characters", "snapshots", "char_state", "ah_prices", "items", "quests", "npcs", "recipes", "vendors",
    "factions", "gear_picks", "gear_facts", "writs", "facts",
];
/// Identity fields of a capture; every other top-level field is a section of the state.
const IDENTITY: [&str; 12] = [
    "schemaVersion", "addonVersion", "capturedAt", "interface", "guid", "name", "realm", "level", "race",
    "className", "faction", "guild",
];
const NOT_SECTIONS: [&str; 4] = ["fieldCapturedAt", "warnings", "sources", "diag"];

pub struct Db {
    /// Read by the guide generator (`grimoire_guide.rs`).
    pub(crate) conn: Connection,
}

fn sql(e: rusqlite::Error) -> String {
    format!("Base du Grimoire : {e}")
}
fn filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => true,
    }
}
/// SQLite value of a JSON field: numbers and text as such, structures as JSON text.
fn cell(value: Option<&Value>) -> rusqlite::types::Value {
    use rusqlite::types::Value as V;
    match value {
        None | Some(Value::Null) => V::Null,
        Some(Value::Bool(b)) => V::Integer(*b as i64),
        Some(Value::Number(n)) => match n.as_i64() {
            Some(i) => V::Integer(i),
            None => V::Real(n.as_f64().unwrap_or(0.)),
        },
        Some(Value::String(s)) => V::Text(s.clone()),
        Some(other) => V::Text(other.to_string()),
    }
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::with(Connection::open(path).map_err(sql)?)
    }
    pub fn memory() -> Result<Self, String> {
        Self::with(Connection::open_in_memory().map_err(sql)?)
    }
    fn with(conn: Connection) -> Result<Self, String> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;")
            .map_err(sql)?;
        conn.execute_batch(SCHEMA).map_err(sql)?;
        for (table, column, kind) in ADDED {
            let present = conn
                .prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name=?1"))
                .and_then(|mut s| s.exists(params![column]))
                .map_err(sql)?;
            if !present {
                conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}")).map_err(sql)?;
            }
        }
        // Characters stored before `name_realm` existed.
        let missing: Vec<(i64, String, String)> = conn
            .prepare("SELECT id, name, realm FROM characters WHERE name_realm IS NULL")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect())
            .map_err(sql)?;
        for (id, name, realm) in missing {
            conn.execute("UPDATE characters SET name_realm=?1 WHERE id=?2", params![name_realm(&name, &realm), id])
                .map_err(sql)?;
        }
        Ok(Self { conn })
    }

    /// Stores one capture (raw, as archived on the PC) and updates the merged state: a section
    /// replaces the stored one only when it has something and is not older.
    pub fn record_snapshot(&mut self, raw: &Value, now: i64) -> Result<Value, String> {
        let o = raw.as_object().ok_or("Relevé JSON attendu.")?;
        let text = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let guid = text("guid");
        let name = text("name");
        let realm = text("realm");
        let at = o.get("capturedAt").and_then(Value::as_i64).ok_or("Relevé sans date.")?;
        if !guid.starts_with("Player-") || guid.len() > 100 || name.trim().is_empty() || name.len() > 100 || realm.len() > 100 {
            return Err("Identité du personnage invalide.".into());
        }
        if !(1_000_000_000..=now + 300).contains(&at) {
            return Err("Date de relevé invalide.".into());
        }
        let slug = name.to_lowercase();
        let tx = self.conn.transaction().map_err(sql)?;
        tx.execute(
            "INSERT INTO characters(guid, name, realm, faction, class, race, slug, name_realm) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(guid) DO UPDATE SET name=excluded.name, realm=excluded.realm, faction=excluded.faction,
             class=excluded.class, race=excluded.race, slug=excluded.slug, name_realm=excluded.name_realm",
            params![guid, name, realm, text("faction"), text("className"), text("race"), slug, name_realm(&name, &realm)],
        )
        .map_err(sql)?;
        let id: i64 = tx
            .query_row("SELECT id FROM characters WHERE guid=?1", params![guid], |r| r.get(0))
            .map_err(sql)?;
        let stored = tx
            .execute(
                "INSERT OR IGNORE INTO snapshots(character_id, captured_at, source, received_at, raw) VALUES(?1,?2,'LaTaverne',?3,?4)",
                params![id, at, now, raw.to_string()],
            )
            .map_err(sql)?;
        let stamps = o.get("fieldCapturedAt").and_then(Value::as_object);
        let mut sections: Vec<(String, Value, i64)> = vec![(
            "identity".into(),
            Value::Object(IDENTITY.iter().filter_map(|k| o.get(*k).map(|v| (k.to_string(), v.clone()))).collect()),
            at,
        )];
        for (k, v) in o {
            if IDENTITY.contains(&k.as_str()) || NOT_SECTIONS.contains(&k.as_str()) || !filled(v) {
                continue;
            }
            let date = stamps.and_then(|s| s.get(k)).and_then(Value::as_i64).unwrap_or(at);
            sections.push((k.clone(), v.clone(), date));
        }
        let mut updated = vec![];
        for (section, data, date) in sections {
            let changed = tx
                .execute(
                    "INSERT INTO char_state(character_id, section, data, captured_at) VALUES(?1,?2,?3,?4)
                     ON CONFLICT(character_id, section) DO UPDATE SET data=excluded.data, captured_at=excluded.captured_at
                     WHERE excluded.captured_at >= char_state.captured_at",
                    params![id, section, data.to_string(), date],
                )
                .map_err(sql)?;
            if changed > 0 {
                updated.push(section);
            }
        }
        tx.commit().map_err(sql)?;
        Ok(json!({"character": slug, "newCapture": stored > 0, "sections": updated}))
    }

    /// Merged state of a character, by name ("groki") or name-realm ("groki-schlingue").
    pub fn state(&self, who: &str) -> Result<Option<Value>, String> {
        // Exact first: the GUID as it is, or name-realm; then the name alone, if only one has it.
        let lowered = who.to_lowercase();
        type Row = (i64, String, String, String, String, String, bool);
        let candidates: Vec<Row> = self
            .conn
            .prepare(
                "SELECT id, name, realm, faction, class, race, (guid=?1 OR name_realm=?2) AS exact FROM characters
                 WHERE guid=?1 OR name_realm=?2 OR slug=?2 ORDER BY exact DESC, id",
            )
            .and_then(|mut s| {
                s.query_map(params![who, lowered], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
                })?
                .collect()
            })
            .map_err(sql)?;
        let Some(first) = candidates.first() else {
            return Ok(None);
        };
        if !first.6 && candidates.len() > 1 {
            let realms: Vec<&str> = candidates.iter().map(|c| c.2.as_str()).collect();
            return Err(format!(
                "Plusieurs personnages s'appellent {who} ({}) : préciser nom-royaume, par exemple {}.",
                realms.join(", "),
                name_realm(&first.1, &first.2)
            ));
        }
        let (id, name, realm, faction, class, race, _) = first.clone();
        let mut stmt = self
            .conn
            .prepare("SELECT section, data, captured_at FROM char_state WHERE character_id=?1 ORDER BY section")
            .map_err(sql)?;
        let mut sections = Map::new();
        let rows = stmt
            .query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
            .map_err(sql)?;
        for row in rows {
            let (section, data, at) = row.map_err(sql)?;
            let data: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
            sections.insert(section, json!({"capturedAt": at, "data": data}));
        }
        let captures: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM snapshots WHERE character_id=?1", params![id], |r| r.get(0))
            .map_err(sql)?;
        Ok(Some(json!({"name": name, "realm": realm, "faction": faction, "class": class, "race": race,
            "captures": captures, "sections": sections})))
    }

    /// Auctionator prices as archived by the PC: `{realmKey, source, items: {id: {min, day, history}}}`.
    pub fn record_prices(&mut self, body: &Value, now: i64) -> Result<usize, String> {
        let realm = body.get("realmKey").and_then(Value::as_str).filter(|k| !k.is_empty() && k.len() <= 120)
            .ok_or("Royaume des prix manquant.")?;
        let source = body.get("source").and_then(Value::as_str).filter(|s| s.len() <= 40).unwrap_or("Auctionator");
        let items = body.get("items").and_then(Value::as_object).ok_or("Liste de prix manquante.")?;
        if items.len() > 200_000 {
            return Err("Trop de prix.".into());
        }
        let tx = self.conn.transaction().map_err(sql)?;
        let mut count = 0;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO ah_prices(item_id, realm_faction, day, min_copper, source, seen_at) VALUES(?1,?2,?3,?4,?5,?6)
                     ON CONFLICT(item_id, realm_faction, day, source) DO UPDATE SET min_copper=excluded.min_copper, seen_at=excluded.seen_at",
                )
                .map_err(sql)?;
            for (id, item) in items {
                let Ok(id) = id.parse::<i64>() else { continue };
                let mut days: Vec<(i64, i64)> = item
                    .get("history")
                    .and_then(Value::as_object)
                    .map(|h| h.iter().filter_map(|(d, p)| Some((d.parse().ok()?, p.as_i64()?))).collect())
                    .unwrap_or_default();
                // Auctionator's current minimum, last: it is the price of its latest day.
                if let (Some(day), Some(min)) = (item.get("day").and_then(Value::as_i64), item.get("min").and_then(Value::as_i64)) {
                    days.push((day, min));
                }
                for (day, price) in days.into_iter().filter(|(_, p)| *p > 0) {
                    stmt.execute(params![id, realm, day, price, source, now]).map_err(sql)?;
                    count += 1;
                }
            }
        }
        tx.commit().map_err(sql)?;
        Ok(count)
    }

    /// One batch of reference rows: `{table, source, sourceVersion, reset, rows: [...]}`.
    /// `reset` (first batch of a source) removes that source's previous rows of the table.
    pub fn ingest(&mut self, body: &Value, now: i64) -> Result<usize, String> {
        let table = body.get("table").and_then(Value::as_str).ok_or("Table manquante.")?;
        let (_, columns) = TABLES.iter().find(|(t, _)| *t == table).ok_or("Table inconnue.")?;
        let source = body.get("source").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 80)
            .ok_or("Source manquante.")?;
        let version = body.get("sourceVersion").and_then(Value::as_str).unwrap_or("");
        let rows = body.get("rows").and_then(Value::as_array).ok_or("Lignes manquantes.")?;
        if rows.len() > MAX_ROWS {
            return Err(format!("{MAX_ROWS} lignes au plus par envoi."));
        }
        // `class`: the reset only removes that class's rows (GearQuest tables), so that
        // ingesting one class never erases the others.
        let class = body.get("class").and_then(Value::as_str);
        if class.is_some() && !columns.contains(&"class") {
            return Err("Cette table n'a pas de classe.".into());
        }
        let tx = self.conn.transaction().map_err(sql)?;
        if body.get("reset").and_then(Value::as_bool) == Some(true) {
            match class {
                Some(class) => tx
                    .execute(&format!("DELETE FROM {table} WHERE source=?1 AND class=?2"), params![source, class]),
                None => tx.execute(&format!("DELETE FROM {table} WHERE source=?1"), params![source]),
            }
            .map_err(sql)?;
        }
        if let Some(class) = class {
            if rows.iter().any(|r| r.get("class").and_then(Value::as_str) != Some(class)) {
                return Err("Toutes les lignes d'un envoi par classe doivent être de cette classe.".into());
            }
        }
        let names = columns.join(",");
        let marks = (1..=columns.len() + 4).map(|i| format!("?{i}")).collect::<Vec<_>>().join(",");
        {
            let mut stmt = tx
                .prepare(&format!(
                    "INSERT OR REPLACE INTO {table}({names},source,source_version,fetched_at,confidence) VALUES({marks})"
                ))
                .map_err(sql)?;
            for row in rows {
                let row = row.as_object().ok_or("Ligne JSON attendue.")?;
                let mut values: Vec<rusqlite::types::Value> = columns.iter().map(|c| cell(row.get(*c))).collect();
                values.push(rusqlite::types::Value::Text(source.into()));
                values.push(rusqlite::types::Value::Text(version.into()));
                values.push(rusqlite::types::Value::Integer(now));
                values.push(cell(row.get("confidence")));
                stmt.execute(rusqlite::params_from_iter(values)).map_err(sql)?;
            }
        }
        tx.commit().map_err(sql)?;
        Ok(rows.len())
    }

    pub fn counts(&self) -> Result<Value, String> {
        let mut out = Map::new();
        for table in COUNTED {
            let n: i64 = self
                .conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .map_err(sql)?;
            out.insert(table.into(), json!(n));
        }
        Ok(Value::Object(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_764_600_000;
    fn capture(at: i64) -> Value {
        json!({"schemaVersion":1,"addonVersion":"0.6.0","capturedAt":at,"guid":"Player-1-ABC","name":"Groki",
            "realm":"Schlingue","faction":"Horde","className":"Paladin","race":"Orc","level":40,"guild":"",
            "equipment":[{"id":1,"slot":1}],"bags":[{"id":2}],"reputations":[{"id":2587,"value":1200}],
            "money":100,"warnings":["x"],"fieldCapturedAt":{"bags":at - 50},
            "economy":{"recipes":[{"id":10}],"prices":[]}})
    }
    #[test]
    fn grimoire_state_keeps_the_newest_filled_sections() {
        let mut db = Db::memory().unwrap();
        let first = db.record_snapshot(&capture(NOW - 1000), NOW).unwrap();
        assert_eq!(first["character"], "groki");
        assert_eq!(first["newCapture"], true);
        assert!(first["sections"].as_array().unwrap().iter().any(|s| s == "bags"));
        let again = db.record_snapshot(&capture(NOW - 1000), NOW).unwrap();
        assert_eq!(again["newCapture"], false, "a capture is stored once");
        // Newer capture with empty bags and new money: bags stay, money changes.
        let mut next = capture(NOW - 10);
        next["bags"] = json!([]);
        next["money"] = json!(250);
        next["level"] = json!(41);
        db.record_snapshot(&next, NOW).unwrap();
        // An older capture arriving late changes nothing.
        let mut late = capture(NOW - 5000);
        late["money"] = json!(1);
        db.record_snapshot(&late, NOW).unwrap();
        let state = db.state("Groki").unwrap().unwrap();
        assert_eq!(state["captures"], 3);
        assert_eq!(state["sections"]["money"]["data"], 250);
        assert_eq!(state["sections"]["bags"]["data"][0]["id"], 2);
        assert_eq!(state["sections"]["bags"]["capturedAt"], NOW - 1050, "section date, not capture date");
        assert_eq!(state["sections"]["identity"]["data"]["level"], 41);
        assert!(state["sections"].get("warnings").is_none());
        assert!(db.state("groki-schlingue").unwrap().is_some());
        assert!(db.state("Player-1-ABC").unwrap().is_some(), "GUID as it is");
        assert!(db.state("personne").unwrap().is_none());
        // Accents: lowered by Rust, found by name-realm and by name.
        let mut accent = capture(NOW - 100);
        accent["guid"] = json!("Player-2-DEF");
        accent["name"] = json!("Élodie");
        accent["realm"] = json!("Écarlate");
        db.record_snapshot(&accent, NOW).unwrap();
        assert_eq!(db.state("élodie-écarlate").unwrap().unwrap()["name"], "Élodie");
        assert_eq!(db.state("ÉLODIE").unwrap().unwrap()["realm"], "Écarlate");
        // Same name on two realms: the name alone is refused, name-realm picks the right one.
        let mut twin = capture(NOW - 100);
        twin["guid"] = json!("Player-3-GHI");
        twin["realm"] = json!("Autre");
        db.record_snapshot(&twin, NOW).unwrap();
        assert!(db.state("groki").unwrap_err().contains("groki-schlingue"));
        assert_eq!(db.state("groki-autre").unwrap().unwrap()["realm"], "Autre");
        assert!(db.record_snapshot(&json!({"guid":"x","name":"a","capturedAt":NOW}), NOW).is_err());
        assert!(db.record_snapshot(&json!({"guid":"Player-1","name":"a","capturedAt":NOW + 9999}), NOW).is_err());
    }
    #[test]
    fn grimoire_prices_and_reference_rows() {
        let mut db = Db::memory().unwrap();
        let prices = json!({"realmKey":"PvE Horde","source":"Auctionator","items":{
            "2840":{"min":179,"day":2524,"history":{"2523":190,"2524":179}},
            "35":{"min":749,"day":2524,"history":{}},
            "bad":{"min":1}}});
        assert_eq!(db.record_prices(&prices, NOW).unwrap(), 4, "two days of history, then the current minimum over its day");
        assert_eq!(db.record_prices(&prices, NOW).unwrap(), 4, "idempotent");
        let rows: Vec<Value> = (1..=3).map(|i| json!({"id": i, "name_en": format!("Item {i}"), "stats": {"sta": i}})).collect();
        let batch = json!({"table":"items","source":"Polestar","sourceVersion":"1.0","reset":true,"rows":rows});
        assert_eq!(db.ingest(&batch, NOW).unwrap(), 3);
        // A new reset of the same source replaces its rows.
        let batch = json!({"table":"items","source":"Polestar","reset":true,"rows":[{"id":9,"name_en":"Nine"}]});
        db.ingest(&batch, NOW).unwrap();
        let picks = json!({"table":"gear_picks","source":"GearQuest","rows":[
            {"class":"PALADIN","spec":"protection","faction":"Horde","slot":"Chest","item_id":6542,
             "min_level":10,"max_level":10,"rank":2,"score":1.56,"flag":1}]});
        db.ingest(&picks, NOW).unwrap();
        // Re-ingesting another class with a class-scoped reset keeps the paladin rows.
        let warrior = json!({"table":"gear_picks","source":"GearQuest","class":"WARRIOR","reset":true,"rows":[
            {"class":"WARRIOR","spec":"protection","faction":"Horde","slot":"Chest","item_id":1,"min_level":10,"max_level":10,"rank":1}]});
        db.ingest(&warrior, NOW).unwrap();
        db.ingest(&warrior, NOW).unwrap();
        let picks_now: i64 = db.conn.query_row("SELECT COUNT(*) FROM gear_picks", [], |r| r.get(0)).unwrap();
        assert_eq!(picks_now, 2, "one PALADIN row kept, one WARRIOR row");
        let mixed = json!({"table":"gear_picks","source":"GearQuest","class":"WARRIOR","rows":[{"class":"PALADIN"}]});
        assert!(db.ingest(&mixed, NOW).is_err());
        assert!(db.ingest(&json!({"table":"items","source":"x","class":"WARRIOR","rows":[]}), NOW).is_err());
        db.conn.execute("DELETE FROM gear_picks WHERE class='WARRIOR'", []).unwrap();
        let counts = db.counts().unwrap();
        assert_eq!(counts["ah_prices"], 3);
        assert_eq!(counts["items"], 1);
        assert_eq!(counts["gear_picks"], 1);
        let stats: String = db.conn.query_row("SELECT name_en FROM items WHERE id=9", [], |r| r.get(0)).unwrap();
        assert_eq!(stats, "Nine");
        // Codex rows (wago.tools): class, side and binding columns, added on an existing file.
        let codex = json!({"table":"items","source":"wago.tools","sourceVersion":"1.60.1.71139","reset":true,"rows":[
            {"id":2840,"name_en":"Copper Bar","name_fr":"Barre de cuivre","item_class":7,"subclass":7,
             "class_mask":null,"side":null,"bonding":0,"sell_price":10,"icon":133217},
            {"id":5000,"name_en":"Horde Only","item_class":4,"subclass":4,"class_mask":2,"side":2}]});
        assert_eq!(db.ingest(&codex, NOW).unwrap(), 2);
        let (side, mask, sell): (i64, i64, Option<i64>) = db.conn
            .query_row("SELECT side, class_mask, sell_price FROM items WHERE id=5000", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        assert_eq!((side, mask, sell), (2, 2, None));
        assert!(db.ingest(&json!({"table":"characters","source":"x","rows":[]}), NOW).is_err(), "personal tables are not writable");
        assert!(db.ingest(&json!({"table":"items","source":"","rows":[]}), NOW).is_err());
        let too_many: Vec<Value> = (0..=MAX_ROWS).map(|i| json!({"id": i})).collect();
        assert!(db.ingest(&json!({"table":"items","source":"x","rows":too_many}), NOW).is_err());
    }
    #[test]
    fn grimoire_file_survives_reopening() {
        let path = std::env::temp_dir().join(format!("taverne-grimoire-{}.sqlite", uuid::Uuid::new_v4()));
        {
            let mut db = Db::open(&path).unwrap();
            db.record_snapshot(&capture(NOW - 10), NOW).unwrap();
        }
        // A base from before `name_realm`: the column is added and filled on opening.
        {
            let db = Db::open(&path).unwrap();
            db.conn.execute("UPDATE characters SET name_realm=NULL", []).unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.counts().unwrap()["snapshots"], 1);
        assert!(db.state("groki-schlingue").unwrap().is_some());
        drop(db);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}
