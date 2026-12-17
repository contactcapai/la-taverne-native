//! « Le Grimoire », step 4: personal Polestar guide, port of the prototype
//! `D:\COWORK\wow\generateur\generer_guide.py` (30/11/2026, 16:58). Same choices, same texts,
//! same order; the data comes from the Grimoire base instead of the files:
//! merged state (capture), Auctionator prices, GearQuest picks and facts, Polestar quests,
//! NPC spots and French names. Import format: Polestar `Core/Import.lua` (format 11).
use crate::grimoire_db::Db;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

const SLOTS_GQ: [&str; 15] = [
    "Back", "Chest", "Feet", "Finger", "Hands", "Head", "Legs", "MainHand", "Neck", "Ranged", "SecondaryHand",
    "Shoulder", "Trinket", "Waist", "Wrist",
];
fn slot_inv(slot: &str) -> i64 {
    match slot {
        "Head" => 1, "Neck" => 2, "Shoulder" => 3, "Chest" => 5, "Waist" => 6, "Legs" => 7, "Feet" => 8,
        "Wrist" => 9, "Hands" => 10, "Finger" => 11, "Trinket" => 13, "Back" => 15, "MainHand" => 16,
        "SecondaryHand" => 17, "Ranged" => 18, _ => 0,
    }
}
fn slot_fr(slot: &str) -> &'static str {
    match slot {
        "Head" => "Tête", "Neck" => "Cou", "Shoulder" => "Épaules", "Chest" => "Torse", "Waist" => "Taille",
        "Legs" => "Jambes", "Feet" => "Pieds", "Wrist" => "Poignets", "Hands" => "Mains", "Finger" => "Anneau",
        "Trinket" => "Bijou", "Back" => "Dos", "MainHand" => "Arme", "SecondaryHand" => "Bouclier", "Ranged" => "Libram",
        _ => "?",
    }
}
/// GearQuest's class keys from the game's class name (French or English client).
fn class_key(name: &str) -> String {
    match name.to_lowercase().as_str() {
        "guerrier" | "guerrière" | "warrior" => "WARRIOR",
        "paladin" => "PALADIN",
        "chasseur" | "chasseresse" | "hunter" => "HUNTER",
        "voleur" | "voleuse" | "rogue" => "ROGUE",
        "prêtre" | "prêtresse" | "priest" => "PRIEST",
        "chaman" | "chamane" | "shaman" => "SHAMAN",
        "mage" => "MAGE",
        "démoniste" | "warlock" => "WARLOCK",
        "druide" | "druidesse" | "druid" => "DRUID",
        other => return other.to_uppercase(),
    }
    .into()
}

// Curated in the prototype (Brice's choices and conquestcapped.com), kept as they are.
const DUNGEON: [&str; 2] = ["boss_drop", "raid_trash"];
/// Quests left out at Brice's request (too long, collections).
const EXCLURE: [&str; 5] = ["The Green Hills of Stranglethorn", "Chapter I", "Chapter II", "Chapter III", "Chapter IV"];
const INSTANCES: [&str; 19] = [
    "Sunken Temple", "Scarlet Monastery", "Maraudon", "Uldaman", "Zul'Farrak", "Razorfen Downs", "Razorfen Kraul",
    "Blackfathom Deeps", "Gnomeregan", "Shadowfang Keep", "The Stockade", "Wailing Caverns", "Dire Maul",
    "Blackrock Depths", "Blackrock Spire", "Stratholme", "Scholomance", "Ragefire Chasm", "The Deadmines",
];
/// Rives claires first, then Kalimdor, then Stranglethorn.
const ORDRE_ZONES: [i64; 9] = [2548, 1413, 1445, 1444, 1443, 1446, 1454, 1411, 1434];
/// (plans, item, spell, French name, skill, standing) of the grand guardian set (DSL).
const GG: [(i64, i64, i64, &str, i64, i64); 4] = [
    (251420, 250568, 1252317, "Gantelets de grand gardien", 175, 5),
    (251430, 250578, 1252327, "Espauliers de grand gardien", 210, 5),
    (251435, 250583, 1252332, "Garde-poignets de grand gardien", 225, 6),
    (251415, 250563, 1252312, "Solerets de grand gardien", 240, 6),
];
/// Writ item -> (reputation, customer, zone), in the prototype's order (conquestcapped.com).
const WRITS: [(i64, i64, &str, &str); 11] = [
    (7941, 125, "Torwa Pathfinder", "Un'Goro"), (3837, 125, "Spek", "Riverglades"),
    (7922, 125, "Furious Shadowforge Digger", "Terres ingrates"), (7964, 125, "Master Smith Burninate", "Gorge des Vents brûlants"),
    (11144, 125, "Spigot Operator Luglunket", "Tanaris"), (3485, 75, "\"Sea Wolf\" MacKinley", "Strangleronce"),
    (2865, 75, "Ziz Fizziks", "Serres-Rocheuses"), (3848, 75, "\"Plucky\" Johnson", "Mille pointes"),
    (11128, 75, "Muggol Breezebeard", "Hautes-terres d'Arathi"), (3491, 75, "Gorgrash", "Contreforts de Hautebrande"),
    (5541, 75, "Cowardly Peon", "Orneval"),
];

fn sql(e: rusqlite::Error) -> String {
    format!("Base du Grimoire : {e}")
}
fn norm(t: &str) -> String {
    t.replace('\u{a0}', " ").replace('’', "'").to_lowercase()
}
/// Leading digits of a QuestDB start/finish field ("3336", "3336,3337" …).
fn leading(s: &Option<String>) -> Option<i64> {
    let s = s.as_deref()?;
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s[..end].parse().ok()
}
fn copper(c: f64) -> String {
    format!("{:.2}", c / 100.)
}

struct Quest {
    title: String,
    title_fr: Option<String>,
    level: i64,
    min_level: i64,
    faction: Option<i64>,
    start: Option<String>,
    end: Option<String>,
    zone: Option<i64>,
    pre: Vec<i64>,
    elite: bool,
}
struct Npc {
    name: String,
    /// QuestDB points, first cluster of each map: (map, x, y, frame).
    points: Vec<(i64, f64, f64, String)>,
}
struct Data {
    quests: HashMap<i64, Quest>,
    by_title: HashMap<String, Vec<i64>>,
    npcs: HashMap<i64, Npc>,
    item_fr: HashMap<i64, String>,
    fr_ids: HashMap<String, i64>,
    auction: HashMap<i64, i64>,
}

impl Data {
    fn load(db: &Db, faction: &str) -> Result<Self, String> {
        let c = &db.conn;
        let mut quests = HashMap::new();
        let mut by_title: HashMap<String, Vec<i64>> = HashMap::new();
        let mut stmt = c
            .prepare("SELECT id, title_en, title_fr, level, min_level, faction, start_npc, end_npc, zone, pre, elite FROM quests")
            .map_err(sql)?;
        let rows = stmt
            .query_map([], |r| {
                let pre: Option<String> = r.get(9)?;
                let pre = pre
                    .and_then(|p| serde_json::from_str::<Value>(&p).ok())
                    .and_then(|p| p["any"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()))
                    .unwrap_or_default();
                Ok((r.get::<_, i64>(0)?, Quest {
                    title: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    title_fr: r.get(2)?,
                    level: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    min_level: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    faction: r.get(5)?,
                    start: r.get(6)?,
                    end: r.get(7)?,
                    zone: r.get(8)?,
                    pre,
                    elite: r.get::<_, Option<i64>>(10)?.unwrap_or(0) != 0,
                }))
            })
            .map_err(sql)?;
        for row in rows {
            let (id, q) = row.map_err(sql)?;
            by_title.entry(q.title.clone()).or_default().push(id);
            quests.insert(id, q);
        }
        for ids in by_title.values_mut() {
            ids.sort();
        }
        let mut npcs = HashMap::new();
        let mut stmt = c.prepare("SELECT id, name_en, spots FROM npcs").map_err(sql)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)))
            .map_err(sql)?;
        for row in rows {
            let (id, name, spots) = row.map_err(sql)?;
            let spots: Value = spots.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
            // Only QuestDB's points, the first cluster of each map, as the prototype reads them.
            let points = spots
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|p| p.get("codex").is_none() && p["cluster"].as_i64() == Some(0))
                        .filter_map(|p| Some((p["map"].as_i64()?, p["x"].as_f64()?, p["y"].as_f64()?, p["frame"].as_str().unwrap_or("").to_string())))
                        .collect()
                })
                .unwrap_or_default();
            npcs.insert(id, Npc { name: name.unwrap_or_default(), points });
        }
        let mut item_fr = HashMap::new();
        let mut fr_ids = HashMap::new();
        let mut stmt = c.prepare("SELECT id, name_fr FROM items WHERE name_fr IS NOT NULL ORDER BY id").map_err(sql)?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(sql)?;
        for row in rows {
            let (id, name) = row.map_err(sql)?;
            fr_ids.insert(norm(&name), id);
            item_fr.insert(id, name);
        }
        // Auctionator: the realm key of this faction seen last; each item's latest day.
        let realm: Option<String> = c
            .query_row(
                "SELECT realm_faction FROM ah_prices WHERE source='Auctionator' AND instr(realm_faction, ?1) > 0
                 GROUP BY realm_faction ORDER BY MAX(seen_at) DESC LIMIT 1",
                params![faction],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql)?;
        let mut auction = HashMap::new();
        if let Some(realm) = realm {
            let mut stmt = c
                .prepare(
                    "SELECT a.item_id, a.min_copper FROM ah_prices a JOIN (SELECT item_id, MAX(day) AS day FROM ah_prices
                     WHERE realm_faction=?1 AND source='Auctionator' GROUP BY item_id) b ON a.item_id=b.item_id AND a.day=b.day
                     WHERE a.realm_faction=?1 AND a.source='Auctionator'",
                )
                .map_err(sql)?;
            let rows = stmt.query_map(params![realm], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).map_err(sql)?;
            for row in rows {
                let (id, price) = row.map_err(sql)?;
                auction.insert(id, price);
            }
        }
        Ok(Self { quests, by_title, npcs, item_fr, fr_ids, auction })
    }
    /// The prototype's npc(): a point for the arrow, on the live map when there is one.
    fn npc(&self, id: i64, zone: Option<i64>) -> Option<Map<String, Value>> {
        let n = self.npcs.get(&id)?;
        let t = n
            .points
            .iter()
            .find(|p| p.3 == "1")
            .or_else(|| n.points.iter().find(|p| zone.is_some_and(|z| p.0 == z)))
            .or(n.points.first())?;
        let mut d = Map::new();
        d.insert("npc".into(), json!(id));
        d.insert("npcName".into(), json!(n.name.trim_start_matches('\'')));
        d.insert("map".into(), json!(t.0));
        d.insert("x".into(), json!(t.1));
        d.insert("y".into(), json!(t.2));
        if t.3 == "0" {
            d.insert("f".into(), json!("e"));
        }
        Some(d)
    }
    fn fr_item(&self, id: i64, default: &str) -> String {
        match self.item_fr.get(&id) {
            Some(fr) if fr != default => format!("{fr} ({default})"),
            _ => default.to_string(),
        }
    }
    fn fr_quest(&self, id: i64, default: &str) -> String {
        self.quests.get(&id).and_then(|q| q.title_fr.clone()).unwrap_or_else(|| default.to_string())
    }
}

struct Found {
    id: i64,
    title: String,
    qlvl: i64,
    start: Option<Map<String, Value>>,
    finish: Option<Map<String, Value>>,
    pre: Vec<i64>,
}
fn quest_for(d: &Data, title: &str, faction: &str, lvl: i64) -> Option<Found> {
    let side = if faction == "Alliance" { 1 } else { 2 };
    for id in d.by_title.get(title)? {
        let q = &d.quests[id];
        if (q.faction.is_none() || q.faction == Some(side)) && q.min_level <= lvl + 2 {
            return Some(Found {
                id: *id,
                title: title.to_string(),
                qlvl: q.level,
                start: leading(&q.start).and_then(|n| d.npc(n, q.zone)),
                finish: leading(&q.end).and_then(|n| d.npc(n, q.zone)),
                pre: q.pre.clone(),
            });
        }
    }
    None
}
fn goal(fields: Value, place: Option<&Map<String, Value>>) -> Value {
    let mut g = fields.as_object().cloned().unwrap_or_default();
    if let Some(place) = place {
        g.extend(place.clone());
    }
    Value::Object(g)
}

/// Adler-32 of the payload, 8 hex digits, then base64 of zlib (Polestar `Import.Decode`).
pub fn import_string(payload: &[u8]) -> Result<String, String> {
    use base64::Engine;
    use std::io::Write;
    let (mut a, mut b) = (1u32, 0u32);
    for &ch in payload {
        a = (a + ch as u32) % 65521;
        b = (b + a) % 65521;
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(payload).map_err(|e| e.to_string())?;
    let packed = z.finish().map_err(|e| e.to_string())?;
    Ok(format!("!PS1!{:08x}!{}", (b << 16) | a, base64::engine::general_purpose::STANDARD.encode(packed)))
}

/// GearQuest names the professions in English; the capture in the game's language.
const TRADES: [(&str, &str, &str); 7] = [
    ("Blacksmithing", "Forge", "forger"),
    ("Leatherworking", "Travail du cuir", "confectionner"),
    ("Tailoring", "Couture", "coudre"),
    ("Engineering", "Ingénierie", "fabriquer"),
    ("Alchemy", "Alchimie", "préparer"),
    ("Enchanting", "Enchantement", "fabriquer"),
    ("Jewelcrafting", "Joaillerie", "tailler"),
];

/// The steps a character could follow, before they are put in order and packed for Polestar.
pub struct Draft {
    name: String,
    level: i64,
    faction: String,
    class: String,
    spec: String,
    trades: Vec<(String, i64)>,
    captured: i64,
    pub steps: Vec<Value>,
}
/// What the assistant answered to a request, once checked: nothing in it can name a quest,
/// an item or a place, only choose among the steps of the draft and comment them.
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub order: Vec<usize>,
    pub advice: HashMap<usize, String>,
    pub message: String,
}
/// Plain text of a bounded length, on one line.
fn tidy(text: &str, max: usize) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    flat.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}
impl Plan {
    /// From `{"ordre":[2,0],"conseils":{"2":"…"},"message":"…"}`. A step that does not exist,
    /// a step named twice or an empty order refuses the whole answer.
    pub fn from_answer(answer: &Value, steps: usize) -> Result<Self, String> {
        let order: Vec<usize> = answer["ordre"]
            .as_array()
            .ok_or("Réponse de l'assistant sans ordre des étapes.")?
            .iter()
            .map(|v| v.as_u64().map(|n| n as usize).filter(|n| *n < steps).ok_or("L'assistant a nommé une étape qui n'existe pas."))
            .collect::<Result<_, _>>()?;
        if order.is_empty() || order.iter().collect::<HashSet<_>>().len() != order.len() {
            return Err("Ordre des étapes vide ou répété dans la réponse de l'assistant.".into());
        }
        let advice = answer["conseils"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.parse::<usize>().ok().filter(|n| order.contains(n))?, tidy(v.as_str()?, 220))))
            .filter(|(_, text)| !text.is_empty())
            .collect();
        Ok(Self { order, advice, message: tidy(answer["message"].as_str().unwrap_or(""), 600) })
    }
}
impl Draft {
    /// What is sent to the assistant: the class, the level, the trades and the possible
    /// steps. No character name, no player name, no identifier of the capture.
    pub fn dossier(&self, request: &str) -> Value {
        json!({
            "personnage": {"classe": self.class, "specialisation": self.spec, "niveau": self.level, "faction": self.faction,
                "metiers": self.trades.iter().map(|(n, r)| format!("{n} {r}")).collect::<Vec<_>>()},
            "demande": tidy(request, 400),
            "etapes": self.steps.iter().enumerate().map(|(i, s)| json!({
                "n": i,
                "titre": s["title"],
                "note": s["note"],
                "actions": s["goals"].as_array().into_iter().flatten().filter_map(|g| g["t"].as_str()).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }
    /// `{guide, import, steps, reply}`: the steps in the engine's order, or the ones the plan
    /// kept, in its order, each with its advice.
    pub fn finish(mut self, version: i64, plan: Option<&Plan>) -> Result<Value, String> {
        if let Some(plan) = plan {
            let mut kept = vec![];
            for n in &plan.order {
                let mut step = self.steps.get(*n).cloned().ok_or("Étape inconnue.")?;
                if let Some(advice) = plan.advice.get(n) {
                    let note = step["note"].as_str().unwrap_or("").to_string();
                    step["note"] = json!(format!("{note} Conseil : {advice}").trim());
                }
                kept.push(step);
            }
            self.steps = kept;
        }
        self.steps.truncate(60);
        let Draft { name, level: lvl, faction: fac, class: cls, spec, trades, captured, steps } = self;
        let date = chrono::DateTime::from_timestamp(captured, 0).map(|d| d.format("%d/%m %H:%M").to_string()).unwrap_or_default();
        let trades = if trades.is_empty() {
            "sans métier".to_string()
        } else {
            trades.iter().map(|(n, r)| format!("{n} {r}")).collect::<Vec<_>>().join(", ")
        };
        let guide = json!({"id": format!("{}/equipement-{lvl}", name.to_lowercase()), "title": format!("{name} – plan perso niv. {lvl}"),
            "faction": fac, "classes": [cls], "minLevel": lvl, "maxLevel": lvl + 5, "category": "Leveling", "author": "La Taverne (généré)",
            "version": version,
            "why": format!("Généré le {date} depuis La Taverne : équipement {spec} (GearQuest), {trades}, prix HV relevés.{}",
                if plan.is_some() { " Étapes choisies et ordonnées par l'assistant à la demande du joueur." } else { "" }),
            "steps": steps});
        let payload = serde_json::to_vec(&json!({"format": 11, "license": "Perso", "guide": guide})).map_err(|e| e.to_string())?;
        let import = import_string(&payload)?;
        Ok(json!({"guide": guide, "import": import, "steps": guide["steps"].as_array().map(Vec::len).unwrap_or(0),
            "reply": plan.map(|p| p.message.clone()).unwrap_or_default()}))
    }
}
/// The specs GearQuest ranks for this character's class and faction: `{class, level, specs}`.
pub fn specs(db: &Db, who: &str) -> Result<Option<Value>, String> {
    let Some(state) = db.state(who)? else { return Ok(None) };
    let identity = &state["sections"]["identity"]["data"];
    let cls = class_key(identity["className"].as_str().unwrap_or(""));
    let fac = identity["faction"].as_str().unwrap_or("").to_string();
    let mut stmt = db.conn.prepare("SELECT DISTINCT spec FROM gear_picks WHERE class=?1 AND faction=?2 ORDER BY spec").map_err(sql)?;
    let specs: Vec<String> = stmt.query_map(params![cls, fac], |r| r.get(0)).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)?;
    Ok(Some(json!({"class": cls, "level": identity["level"], "specs": specs})))
}
/// The gear guide of a character: `{guide, import, steps}`. `version`: the guide's version
/// (the generation time); `spec`: GearQuest's spec ("protection" in the prototype).
pub fn gear_guide(db: &Db, who: &str, spec: &str, version: i64) -> Result<Option<Value>, String> {
    draft(db, who, spec)?.map(|d| d.finish(version, None)).transpose()
}
/// The possible steps of a character's gear guide, in the engine's order.
pub fn draft(db: &Db, who: &str, spec: &str) -> Result<Option<Draft>, String> {
    let Some(state) = db.state(who)? else { return Ok(None) };
    let s = &state["sections"];
    let identity = &s["identity"]["data"];
    let lvl = identity["level"].as_i64().ok_or("Niveau inconnu : envoyer un relevé.")?;
    let fac = identity["faction"].as_str().filter(|f| !f.is_empty()).ok_or("Faction inconnue.")?.to_string();
    let cls = class_key(identity["className"].as_str().unwrap_or(""));
    let name = identity["name"].as_str().unwrap_or(who).to_string();
    let captured = identity["capturedAt"].as_i64().unwrap_or(0);
    let list = |k: &str| s[k]["data"].as_array().cloned().unwrap_or_default();
    let equipment = list("equipment");
    let equipped: HashMap<i64, i64> = equipment.iter().filter_map(|e| Some((e["slot"].as_i64()?, e["id"].as_i64()?))).collect();
    let equipped_ids: HashSet<i64> = equipped.values().copied().collect();
    let prof: HashMap<String, i64> = list("professions").iter().filter_map(|p| Some((p["name"].as_str()?.to_string(), p["rank"].as_i64()?))).collect();
    let forge = prof.get("Forge").or(prof.get("Blacksmithing")).copied().unwrap_or(0);
    let economy = &s["economy"]["data"];
    let known: HashMap<i64, Value> = economy["recipes"].as_array().into_iter().flatten()
        .filter_map(|r| Some((r["itemID"].as_i64()?, r.clone()))).collect();
    let prices: HashMap<String, i64> = economy["prices"].as_array().into_iter().flatten()
        .filter_map(|p| Some((norm(p["name"].as_str()?), p["copper"].as_i64()?))).collect();
    let d = Data::load(db, &fac)?;
    let prix = |nom: &str, iid: Option<i64>| -> Option<i64> {
        let iid = iid.or_else(|| d.fr_ids.get(&norm(nom)).copied());
        if let Some(p) = iid.and_then(|i| d.auction.get(&i)) {
            return Some(*p);
        }
        prices.get(&norm(nom)).copied()
    };

    // GearQuest: picks of this class, spec and faction covering the level; facts; craft skills.
    let c = &db.conn;
    let mut stmt = c
        .prepare("SELECT item_id, slot, rank FROM gear_picks WHERE class=?1 AND spec=?2 AND faction=?3
                  AND min_level <= ?4 AND max_level >= ?4 ORDER BY ord")
        .map_err(sql)?;
    let band: Vec<(i64, String, i64)> = stmt
        .query_map(params![cls, spec, fac, lvl], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(sql)?
        .collect::<Result<_, _>>()
        .map_err(sql)?;
    if band.is_empty() {
        return Err(format!("Aucun classement GearQuest pour {cls} {spec} {fac} niveau {lvl} : lancer `grimoire ingerer --classes {cls}`."));
    }
    let mut stmt = c.prepare("SELECT item_id, name, source_type, quest_name, zone FROM gear_facts WHERE class=?1").map_err(sql)?;
    let facts: HashMap<i64, (Option<String>, Option<String>, Option<String>, Option<String>)> = stmt
        .query_map(params![cls], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))))
        .map_err(sql)?
        .collect::<Result<_, _>>()
        .map_err(sql)?;
    // GearQuest's CraftSkills: the recipes that carry reagents.
    let mut stmt = c
        .prepare("SELECT item_id, profession, skill_req FROM recipes WHERE reagents IS NOT NULL AND item_id IS NOT NULL ORDER BY spell_id")
        .map_err(sql)?;
    let skills: HashMap<i64, (String, i64)> = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, (r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, Option<i64>>(2)?.unwrap_or(0)))))
        .map_err(sql)?
        .collect::<Result<_, _>>()
        .map_err(sql)?;

    // 4. One choice per slot.
    let mut steps: Vec<(Option<(usize, i64)>, Value)> = vec![];
    for slot in SLOTS_GQ {
        let mut cand: Vec<&(i64, String, i64)> = band.iter().filter(|p| p.1 == slot).collect();
        cand.sort_by_key(|p| p.2);
        if cand.is_empty() {
            continue;
        }
        let cur = if slot == "Finger" || slot == "Trinket" { None } else { equipped.get(&slot_inv(slot)).copied() };
        let cur_rank = cand.iter().find(|p| Some(p.0) == cur).map(|p| p.2).unwrap_or(999);
        for &&(id, _, rank) in &cand {
            if rank >= cur_rank || equipped_ids.contains(&id) {
                break;
            }
            let (fname, st, quest_name, zone) = facts.get(&id).cloned().unwrap_or_default();
            let name = fname.unwrap_or_else(|| id.to_string());
            if st.as_deref().is_some_and(|s| DUNGEON.contains(&s)) {
                continue;
            }
            if let Some((have, verb, need)) = skills.get(&id).and_then(|(profession, need)| {
                let (_, fr, verb) = TRADES.iter().find(|t| t.0 == profession)?;
                Some((prof.get(*fr).or(prof.get(profession.as_str())).copied().unwrap_or(0), *verb, *need))
            }) {
                if let Some(r) = known.get(&id).filter(|_| have >= need) {
                    let rname = r["name"].as_str().unwrap_or("");
                    let reag: Vec<String> = r["reagents"].as_array().into_iter().flatten()
                        .map(|g| format!("{} {}", g["quantity"], g["name"].as_str().unwrap_or(""))).collect();
                    steps.push((None, json!({"title": format!("{} : {verb} {rname}", slot_fr(slot)),
                        "note": format!("Composants : {}.", reag.join(", ")),
                        "goals": [{"t": "craft", "spell": r["id"], "spellName": rname, "text": rname},
                                  {"t": "equip", "item": id, "itemName": name}]})));
                    break;
                }
                continue; // Unknown recipe or skill too low: next candidate.
            }
            if st.as_deref() != Some("quest_reward") {
                continue;
            }
            let quest_name = quest_name.unwrap_or_default();
            if EXCLURE.contains(&quest_name.as_str()) {
                continue;
            }
            let Some(q) = quest_for(&d, &quest_name, &fac, lvl) else { continue };
            let (Some(start), Some(finish)) = (&q.start, &q.finish) else { continue };
            if q.qlvl > lvl + 3 || q.qlvl < lvl - 6 || zone.as_deref().is_some_and(|z| INSTANCES.contains(&z)) {
                continue;
            }
            let mut pre = String::new();
            let titles: Vec<String> = q.pre.iter().filter_map(|x| d.quests.get(x).map(|pq| d.fr_quest(*x, &pq.title))).collect();
            if !titles.is_empty() {
                pre = format!(" Pré-requis : {}.", titles.join(", "));
            }
            let mut g: Vec<Value> = vec![];
            for x in &q.pre {
                let Some(pq) = d.quests.get(x) else { continue };
                let na = leading(&pq.start).and_then(|n| d.npc(n, pq.zone));
                let nb = leading(&pq.end).and_then(|n| d.npc(n, pq.zone));
                if let (Some(na), Some(nb)) = (na, nb) {
                    g.push(goal(json!({"t": "accept", "quest": x, "title": pq.title}), Some(&na)));
                    g.push(goal(json!({"t": "turnin", "quest": x, "title": pq.title}), Some(&nb)));
                }
                break;
            }
            g.push(goal(json!({"t": "accept", "quest": q.id, "title": q.title}), Some(start)));
            g.push(goal(json!({"t": "turnin", "quest": q.id, "title": q.title}), Some(finish)));
            g.push(json!({"t": "equip", "item": id, "itemName": name}));
            let nfr = d.fr_item(id, &name);
            let qfr = d.fr_quest(q.id, &q.title);
            let ids: Vec<i64> = std::iter::once(q.id)
                .chain(g.iter().filter(|x| x["t"] == "accept").filter_map(|x| x["quest"].as_i64()))
                .collect();
            let elite_id = ids.iter().copied().find(|i| d.quests.get(i).is_some_and(|q| q.elite));
            let mut when = vec![json!({"k": "turnedin", "q": q.id, "neg": true})];
            if let Some(e) = elite_id {
                when.push(json!({"k": "group", "q": e}));
            }
            let zmap = g.iter().find(|x| x["t"] == "accept").and_then(|x| x["map"].as_i64()).unwrap_or(0);
            let order = (ORDRE_ZONES.iter().position(|z| *z == zmap).unwrap_or(99), q.qlvl);
            steps.push((Some(order), json!({"when": when,
                "title": format!("{} : {nfr}{}", slot_fr(slot), if elite_id.is_some() { " (élite, en groupe)" } else { "" }),
                "note": format!("Récompense de « {qfr} » (niv. {}). Choisis {nfr}.{pre}", q.qlvl),
                "goals": g})));
            break;
        }
    }
    // Crafts first, then quests by zone and level (stable, as Python's sort).
    steps.sort_by_key(|(order, _)| order.map(|(z, l)| (z as i64, l)).unwrap_or((-1, 0)));
    let mut steps: Vec<Value> = steps.into_iter().map(|(_, s)| s).collect();

    // Grand guardian set (DSL reputation), plans from Gor'mak.
    let gor = json!({"npc": 248197, "npcName": "Gor'mak", "map": 1413, "x": 49.8, "y": 29.6});
    // Plate for tanks, forged, sold in Durotar: only for a Horde smith who wears plate.
    let guardian = fac == "Horde" && forge > 0 && matches!(cls.as_str(), "WARRIOR" | "PALADIN") && spec == "protection";
    for (standing, rang) in [(5, "Amical"), (6, "Honoré")] {
        let lot: Vec<_> = GG.iter().filter(|x| guardian && x.5 == standing && !equipped_ids.contains(&x.1)).collect();
        if lot.is_empty() {
            continue;
        }
        let mut goals = vec![json!({"t": "rep", "faction": 2587, "factionName": "Durotar Supply and Logistics", "standing": standing})];
        for (plan, item, spell, nom, comp, _) in lot {
            goals.push(goal(json!({"t": "buy", "item": plan, "itemName": format!("Plans : {}", nom.to_lowercase())}), gor.as_object()));
            if forge < *comp {
                goals.push(json!({"t": "skill", "skill": "Blacksmithing", "level": comp}));
            }
            goals.push(json!({"t": "craft", "spell": spell, "spellName": nom, "text": nom}));
            goals.push(json!({"t": "equip", "item": item, "itemName": nom}));
        }
        let at = if standing == 5 {
            0
        } else {
            steps.iter().filter(|x| x["title"].as_str().is_some_and(|t| t.contains("forger"))).count()
        };
        steps.insert(at, json!({"title": format!("Grand gardien ({rang} DSL)"),
            "when": [{"k": "rep", "faction": 2587, "standing": standing}],
            "note": format!("Dès que tu es {rang} avec Durotar Supply & Logistics : plans chez Gor'mak ({} Faveur chacun), puis forge. Meilleures pièces de tank pour ton niveau.",
                if standing == 5 { "60" } else { "90" }),
            "goals": goals}));
    }

    // 5. Reputation: the cheapest writs to fill.
    let mut offres = vec![];
    for (iid, rep, client, zone) in WRITS {
        let Some(r) = known.get(&iid) else { continue };
        let rname = r["name"].as_str().unwrap_or("");
        let mut chars = rname.chars();
        let lowered: String = chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default();
        let wname = format!("Commission d’artisan : {lowered}");
        let Some(c) = prix(&wname, None) else { continue };
        let mats: i64 = r["reagents"].as_array().into_iter().flatten()
            .map(|g| prix(g["name"].as_str().unwrap_or(""), g["id"].as_i64()).unwrap_or(0) * g["quantity"].as_i64().unwrap_or(0))
            .sum();
        offres.push((c as f64 / rep as f64, r, wname, c, mats, rep, client, zone));
    }
    offres.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, r, wname, c, mats, rep, client, zone) in offres.into_iter().take(6) {
        let rname = r["name"].as_str().unwrap_or("");
        steps.push(json!({"title": format!("Réputation : {rname} ({rep})"),
            "when": [{"k": "rep", "faction": 2587, "standing": 6, "neg": true}],
            "note": format!("Achète « {wname} » à l'HV (~{} pa). Composants ~{:.0} pa si achetés (moins si tu mines). Livre à {client} ({zone}).",
                copper(c as f64), mats as f64 / 100.),
            "goals": [{"t": "craft", "spell": r["id"], "spellName": rname, "text": rname},
                      {"t": "task", "text": format!("Livrer à {client}, {zone}")}]}));
    }

    let mut trades: Vec<(String, i64)> = prof.into_iter().collect();
    trades.sort();
    Ok(Some(Draft { name, level: lvl, faction: fac, class: cls, spec: spec.into(), trades, captured, steps }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_string_matches_polestar_envelope() {
        // Adler-32 of "Wikipedia" is 11E60398 (reference value).
        let s = import_string(b"Wikipedia").unwrap();
        assert!(s.starts_with("!PS1!11e60398!"), "{s}");
        use base64::Engine;
        let packed = base64::engine::general_purpose::STANDARD.decode(&s[14..]).unwrap();
        let mut out = String::new();
        std::io::Read::read_to_string(&mut flate2::read::ZlibDecoder::new(&packed[..]), &mut out).unwrap();
        assert_eq!(out, "Wikipedia");
    }
    #[test]
    fn helpers_follow_the_prototype() {
        assert_eq!(norm("Commission d’artisan\u{a0}: X"), "commission d'artisan : x");
        assert_eq!(leading(&Some("3336,12".into())), Some(3336));
        assert_eq!(leading(&Some("o12".into())), None);
        assert_eq!(class_key("Paladin"), "PALADIN");
        assert_eq!(class_key("Démoniste"), "WARLOCK");
        assert_eq!(copper(17950.), "179.50");
    }
    fn sample() -> Draft {
        Draft {
            name: "Élodie".into(),
            level: 25,
            faction: "Horde".into(),
            class: "WARLOCK".into(),
            spec: "affliction".into(),
            trades: vec![("Couture".into(), 150)],
            captured: 1_700_000_000,
            steps: (0..3)
                .map(|n| json!({"title": format!("Étape {n}"), "note": "Note.", "goals": [{"t": "accept", "quest": n}]}))
                .collect(),
        }
    }
    #[test]
    fn the_assistant_only_chooses_and_orders_the_steps_of_the_draft() {
        // The dossier never carries the character's name.
        let dossier = sample().dossier("que des quêtes\nen solo");
        assert!(!dossier.to_string().contains("Élodie"));
        assert_eq!(dossier["demande"], "que des quêtes en solo");
        assert_eq!(dossier["etapes"][2]["actions"], json!(["accept"]));
        // A sound answer: two steps kept, in the asked order, one with an advice.
        let answer = json!({"ordre": [2, 0], "conseils": {"2": "Commence  ici.", "1": "ignoré", "x": "ignoré"}, "message": "Voilà."});
        let plan = Plan::from_answer(&answer, 3).unwrap();
        assert_eq!(plan.order, [2, 0]);
        assert_eq!(plan.advice, HashMap::from([(2, "Commence ici.".to_string())]));
        let out = sample().finish(7, Some(&plan)).unwrap();
        assert_eq!(out["steps"], 2);
        assert_eq!(out["reply"], "Voilà.");
        assert_eq!(out["guide"]["steps"][0]["title"], "Étape 2");
        assert_eq!(out["guide"]["steps"][0]["note"], "Note. Conseil : Commence ici.");
        // The goals are the engine's, untouched.
        assert_eq!(out["guide"]["steps"][1]["goals"], json!([{"t": "accept", "quest": 0}]));
        // An unknown step, a repeated one, no order: the whole answer is refused.
        for bad in [json!({"ordre": [0, 3]}), json!({"ordre": [1, 1]}), json!({"ordre": []}), json!({"message": "x"}), json!({"ordre": ["0"]})] {
            assert!(Plan::from_answer(&bad, 3).is_err(), "{bad}");
        }
        // Without a plan: every step, in the engine's order.
        assert_eq!(sample().finish(7, None).unwrap()["steps"], 3);
    }
}
