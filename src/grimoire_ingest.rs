//! Reads the reference data of the owner's installed addons (Polestar, GearQuest) into rows of
//! the Grimoire tables. Read-only, data files only, no Lua evaluated. The rows go to the owner's
//! private base and are never redistributed (Polestar data: see each LICENSE-DATA.txt;
//! GearQuest: no licence found, personal use only).
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

const MAX_FILE: u64 = 64 * 1024 * 1024;
/// GearQuest's slot order (index 1 = Back).
const GQ_SLOTS: [&str; 15] = [
    "Back", "Chest", "Feet", "Finger", "Hands", "Head", "Legs", "MainHand", "Neck", "Ranged", "SecondaryHand",
    "Shoulder", "Trinket", "Waist", "Wrist",
];

#[derive(Default)]
pub struct Knowledge {
    /// table -> (source, source version, rows)
    pub tables: BTreeMap<&'static str, Vec<(String, String, Vec<Value>)>>,
    pub notes: Vec<String>,
}
impl Knowledge {
    fn push(&mut self, table: &'static str, source: &str, version: &str, rows: Vec<Value>) {
        if !rows.is_empty() {
            self.tables.entry(table).or_default().push((source.into(), version.into(), rows));
        }
    }
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        self.tables.iter().map(|(t, v)| (*t, v.iter().map(|(_, _, r)| r.len()).sum())).collect()
    }
}

fn read(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| format!("{} : {e}", path.display()))?
        .take(MAX_FILE)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
fn num(s: &str) -> Option<i64> {
    s.trim().parse().ok()
}
fn ids(s: &str) -> Vec<i64> {
    s.split(|c: char| !c.is_ascii_digit()).filter_map(num).collect()
}
/// Polestar's "%XX" escapes in Codex text fields.
fn unesc(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `R("kind", lo, hi, [[ lines ]])` chunks (QuestDB, frFR names) -> (kind, body).
fn long_chunks(text: &str) -> Vec<(String, &str)> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(at) = rest.find("R(\"") {
        let after = &rest[at + 3..];
        let Some(q) = after.find('"') else { break };
        let kind = after[..q].to_string();
        let Some(open) = after.find("[[") else { break };
        let body_start = &after[open + 2..];
        let Some(close) = body_start.find("]]") else { break };
        out.push((kind, &body_start[..close]));
        rest = &body_start[close + 2..];
    }
    out
}
/// "<id>\t<payload>" lines of a chunk.
fn id_lines(body: &str) -> impl Iterator<Item = (i64, &str)> {
    body.lines().filter_map(|l| {
        let (id, rest) = l.split_once('\t')?;
        Some((num(id)?, rest))
    })
}

/// Polestar_frFR/Names.lua -> kind -> id -> French name.
fn french_names(addons: &Path) -> HashMap<String, HashMap<i64, String>> {
    let mut out: HashMap<String, HashMap<i64, String>> = HashMap::new();
    if let Ok(text) = read(&addons.join("Polestar_frFR/Names.lua")) {
        for (kind, body) in long_chunks(&text) {
            let map = out.entry(kind).or_default();
            for (id, rest) in id_lines(body) {
                let name = rest.split('\t').next().unwrap_or("").trim();
                if !name.is_empty() {
                    map.insert(id, name.to_string());
                }
            }
        }
    }
    out
}

/// `C.Register("group", "names", "records" | nil, lo, hi)` calls of the Codex pack.
struct Codex {
    names: HashMap<String, HashMap<i64, String>>,
    records: HashMap<String, HashMap<i64, String>>,
}
fn codex(addons: &Path) -> Result<Codex, String> {
    let dir = addons.join("Polestar_Codex");
    let mut c = Codex { names: HashMap::new(), records: HashMap::new() };
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| format!("{} : {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "lua"))
        .collect();
    files.sort();
    for path in files {
        let bytes = read(&path)?.into_bytes();
        let marker = b"C.Register(";
        let mut i = 0;
        while let Some(at) = bytes[i..].windows(marker.len()).position(|w| w == marker) {
            i += at + marker.len();
            let mut args: Vec<Option<Vec<u8>>> = vec![];
            for _ in 0..3 {
                while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace() || *b == b',') {
                    i += 1;
                }
                if bytes.get(i) == Some(&b'"') {
                    let (s, end) = crate::addon::lua_string(&bytes, i + 1)?;
                    i = end.ok_or("Chaîne Codex non terminée")?;
                    args.push(Some(s));
                } else {
                    args.push(None);
                }
            }
            let (Some(Some(group)), Some(Some(names))) = (args.first(), args.get(1)) else { continue };
            let group = String::from_utf8_lossy(group).into_owned();
            let names = String::from_utf8_lossy(names);
            let map = c.names.entry(group.clone()).or_default();
            for line in names.split('\n') {
                let mut f = line.splitn(3, '\t');
                if let (Some(id), Some(_flags), Some(name)) = (f.next().and_then(num), f.next(), f.next()) {
                    map.insert(id, name.to_string());
                }
            }
            if let Some(Some(recs)) = args.get(2) {
                let map = c.records.entry(group).or_default();
                for line in String::from_utf8_lossy(recs).split('\n') {
                    if let Some((id, rec)) = line.split_once('\t') {
                        if let Some(id) = num(id) {
                            map.insert(id, rec.to_string());
                        }
                    }
                }
            }
        }
    }
    Ok(c)
}
/// One Codex source field ("v<npc>,<cost>,<limited>,<from>" …), as Polestar's decodeSource.
fn source(field: &str) -> Option<Value> {
    let (kind, fields): (&str, &[&str]) = match field.chars().next()? {
        'v' => ("vendor", &["npc", "cost", "limited"]),
        'd' => ("drop", &["npc", "chance", "instance"]),
        'o' => ("object", &["object", "chance"]),
        'q' => ("quest", &["quest", "choice"]),
        'g' => ("gift", &["npc", "spell"]),
        'c' => ("craft", &["spell", "skillLine", "skill"]),
        'r' => ("rep", &["faction", "standing", "npc"]),
        'p' => ("pvp", &["rank", "npc"]),
        'n' => ("container", &["item", "chance"]),
        'w' => ("world", &["minLevel", "maxLevel"]),
        _ => return None,
    };
    let parts: Vec<&str> = field[1..].split(',').collect();
    let mut out = Map::new();
    out.insert("type".into(), json!(kind));
    for (i, name) in fields.iter().enumerate() {
        let Some(v) = parts.get(i).filter(|v| !v.is_empty()) else { continue };
        let value = match *name {
            "limited" | "choice" => json!(*v == "1"),
            "instance" => json!(unesc(v)),
            _ => v.parse::<f64>().map(|n| if n.fract() == 0. { json!(n as i64) } else { json!(n) }).unwrap_or(json!(v)),
        };
        out.insert((*name).into(), value);
    }
    if let Some(from) = parts.get(fields.len()) {
        out.insert("from".into(), json!(from));
    }
    Some(Value::Object(out))
}

/// `[id]="inv ilvl req quality class subclass tokens"` (Polestar_ItemDB).
fn item_stats(addons: &Path) -> HashMap<i64, Value> {
    let mut out = HashMap::new();
    for file in ["Polestar_ItemDB/Items.lua", "Polestar_ItemDB/Forever.lua"] {
        let Ok(text) = read(&addons.join(file)) else { continue };
        // Forever.lua: only the item table, before the leveling table.
        let text = text.split("DB.RegisterLeveling").next().unwrap_or("");
        for line in text.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix('[') else { continue };
            let Some((id, rest)) = rest.split_once("]=\"") else { continue };
            let (Some(id), Some(body)) = (num(id), rest.strip_suffix("\",")) else { continue };
            let f: Vec<&str> = body.split(' ').collect();
            if f.len() < 6 {
                continue;
            }
            let mut stats = Map::new();
            for token in &f[6..] {
                let split = token.find(|c: char| c.is_ascii_digit() || c == '-').unwrap_or(token.len());
                let (k, v) = token.split_at(split);
                if let Some(v) = num(v) {
                    stats.insert(k.into(), json!(v));
                }
            }
            // Forever's own table comes second and wins over the Era one.
            out.insert(id, json!({"slot": num(f[0]), "ilvl": num(f[1]), "req": num(f[2]), "quality": num(f[3]),
                "armor_type": format!("{}:{}", f[4], f[5]), "stats": stats}));
        }
    }
    out
}

fn polestar(addons: &Path, fr: &HashMap<String, HashMap<i64, String>>, k: &mut Knowledge) -> Result<(), String> {
    let none = HashMap::new();
    let fr_of = |kind: &str| fr.get(kind).unwrap_or(&none);
    let quest_db = addons.join("Polestar_QuestDB");
    let meta = read(&quest_db.join("MapFrames.lua")).unwrap_or_default();
    let version = meta
        .split("Q.SetMeta(")
        .nth(1)
        .and_then(|s| s.split(')').next())
        .unwrap_or("")
        .to_string();
    let codex_meta = read(&addons.join("Polestar_Codex/Meta.lua")).unwrap_or_default();
    let codex_version = codex_meta
        .lines()
        .find(|l| l.contains("generated") || l.contains("version"))
        .unwrap_or("")
        .trim()
        .chars()
        .take(80)
        .collect::<String>();

    // Quests (QuestDB): title;level;minLevel;races;classes;faction;start;finish;startItem;pre;excl;
    // objectives;zone;events;skill;holiday;preAll;…
    // Quests Polestar's own guides mark as group quests (`k = "group", q = <id>`): elite.
    let mut elite = std::collections::HashSet::new();
    for pack in ["Polestar_Guides", "Polestar_Guides_Horde", "Polestar_Guides_Alliance"] {
        let text = read(&addons.join(pack).join("Guides.lua")).unwrap_or_default();
        for part in text.split("k = \"group\", q = ").skip(1) {
            if let Some(id) = num(part.split(|c: char| !c.is_ascii_digit()).next().unwrap_or("")) {
                elite.insert(id);
            }
        }
    }
    let mut quests = vec![];
    for (kind, body) in long_chunks(&read(&quest_db.join("Quests.lua"))?) {
        if kind != "quests" {
            continue;
        }
        for (id, rest) in id_lines(body) {
            let f: Vec<&str> = rest.split(';').collect();
            let get = |i: usize| f.get(i).copied().unwrap_or("");
            quests.push(json!({"id": id, "title_en": get(0).trim_start_matches('\''), "title_fr": fr_of("quest").get(&id),
                "level": num(get(1)), "min_level": num(get(2)), "faction": num(get(5)),
                "start_npc": Some(get(6)).filter(|s| !s.is_empty()), "end_npc": Some(get(7)).filter(|s| !s.is_empty()),
                "zone": num(get(12)), "pre": {"any": ids(get(9)), "all": ids(get(16)), "exclusive": ids(get(10))},
                "elite": elite.contains(&id) as i64}));
        }
    }
    k.push("quests", "Polestar_QuestDB", &version, quests);

    // NPC spots (QuestDB): name;(map;frame;count;(x;y;radius)*count)*
    let mut spots: HashMap<i64, (String, Vec<Value>)> = HashMap::new();
    for (kind, body) in long_chunks(&read(&quest_db.join("Npcs.lua"))?) {
        if kind != "npcs" {
            continue;
        }
        for (id, rest) in id_lines(body) {
            let p: Vec<&str> = rest.split(';').collect();
            let mut points = vec![];
            let mut i = 1;
            while i + 2 < p.len() && !p[i].is_empty() {
                let (Some(map), frame, Some(n)) = (num(p[i]), p[i + 1], num(p[i + 2])) else { break };
                for c in 0..n.max(0) as usize {
                    let at = i + 3 + 3 * c;
                    if let (Some(x), Some(y)) = (p.get(at).and_then(|v| v.parse::<f64>().ok()), p.get(at + 1).and_then(|v| v.parse::<f64>().ok())) {
                        points.push(json!({"map": map, "frame": frame, "cluster": c, "x": x, "y": y}));
                    }
                }
                i += 3 + 3 * n.max(0) as usize;
            }
            spots.insert(id, (p[0].trim_start_matches('\'').to_string(), points));
        }
    }

    let c = codex(addons)?;
    let empty = HashMap::new();
    let names = |g: &str| c.names.get(g).unwrap_or(&empty);
    let records = |g: &str| c.records.get(g).unwrap_or(&empty);
    let skills = names("skill").clone();

    // NPCs: Codex record level;levelMax;faction;flags;instance;roles;loot;spawns…, QuestDB spots.
    let mut npcs = vec![];
    let mut seen = std::collections::HashSet::new();
    for group in ["npc", "rare"] {
        for (id, name) in names(group) {
            let rec = records(group).get(id).map(String::as_str).unwrap_or("");
            let t: Vec<&str> = rec.split(';').collect();
            let roles: Vec<String> = t.get(5).filter(|r| !r.is_empty()).map(|r| r.split(',').map(unesc).collect()).unwrap_or_default();
            let mut points = spots.get(id).map(|s| s.1.clone()).unwrap_or_default();
            if points.is_empty() {
                for g in t.iter().skip(7).filter(|g| g.contains(',') && !g.starts_with(['z', 't', 'v'])) {
                    let v: Vec<&str> = g.split(',').collect();
                    let map = num(v[0]);
                    for xy in v[2..].chunks(2) {
                        if let [x, y] = xy {
                            if let (Some(x), Some(y)) = (num(x), num(y)) {
                                points.push(json!({"map": map, "frame": v[1], "codex": true, "x": x as f64 / 10., "y": y as f64 / 10.}));
                            }
                        }
                    }
                }
            }
            seen.insert(*id);
            npcs.push(json!({"id": id, "name_en": name, "name_fr": fr_of("npc").get(id), "level": t.first().and_then(|v| num(v)),
                "faction": t.get(2).filter(|f| !f.is_empty()), "roles": roles, "spots": points}));
        }
    }
    for (id, (name, points)) in &spots {
        if !seen.contains(id) {
            npcs.push(json!({"id": id, "name_en": name, "name_fr": fr_of("npc").get(id), "spots": points}));
        }
    }
    k.push("npcs", "Polestar", &codex_version, npcs);

    // Items: Codex (name, quality, required level, sources) + ItemDB (slot, item level, stats).
    let stats = item_stats(addons);
    let mut items = vec![];
    let mut vendors: BTreeMap<(i64, i64), Value> = BTreeMap::new();
    let mut recipe_sources: HashMap<i64, (i64, Value, Option<i64>, Option<i64>)> = HashMap::new();
    for group in ["item", "mount", "pet", "recipe", "tabard"] {
        for (id, name) in names(group) {
            let rec = records(group).get(id).map(String::as_str).unwrap_or("");
            let t: Vec<&str> = rec.split(';').collect();
            let quality = t.first().and_then(|q| num(q.trim_end_matches(char::is_alphabetic)));
            let sources: Vec<Value> = t.iter().skip(7).filter_map(|f| source(f)).collect();
            for s in &sources {
                match s["type"].as_str() {
                    Some("vendor") => {
                        if let Some(npc) = s["npc"].as_i64() {
                            vendors.insert((npc, *id), json!({"npc_id": npc, "item_id": id, "price": s.get("cost"), "currency": "copper"}));
                        }
                    }
                    Some("rep") => {
                        if let Some(npc) = s["npc"].as_i64() {
                            let row = vendors.entry((npc, *id)).or_insert_with(|| json!({"npc_id": npc, "item_id": id}));
                            row["rep_faction"] = s["faction"].clone();
                            row["rep_standing"] = s["standing"].clone();
                        }
                    }
                    _ => {}
                }
            }
            if group == "recipe" {
                if let Some(spell) = t.get(2).and_then(|s| num(s)) {
                    recipe_sources.insert(spell, (*id, json!(sources), t.get(5).and_then(|s| num(s)), t.get(6).and_then(|s| num(s))));
                }
            }
            let s = stats.get(id);
            items.push(json!({"id": id, "name_en": name, "name_fr": fr_of("item").get(id),
                "quality": quality.or_else(|| s.and_then(|s| s["quality"].as_i64())),
                "req_level": t.get(1).and_then(|v| num(v)).or_else(|| s.and_then(|s| s["req"].as_i64())),
                "ilvl": s.map(|s| s["ilvl"].clone()), "slot": s.map(|s| s["slot"].clone()),
                "armor_type": s.map(|s| s["armor_type"].clone()), "stats": s.map(|s| s["stats"].clone()),
                "sources": sources}));
        }
    }
    // Items Polestar names in French but the Codex does not list: their French name still counts
    // (guide texts, prices looked up by name).
    let listed: std::collections::HashSet<i64> = items.iter().filter_map(|i| i["id"].as_i64()).collect();
    let mut named: Vec<(&i64, &String)> = fr_of("item").iter().filter(|(id, _)| !listed.contains(id)).collect();
    named.sort();
    items.extend(named.into_iter().map(|(id, name)| json!({"id": id, "name_fr": name})));
    k.push("items", "Polestar", &codex_version, items);
    k.push("vendors", "Polestar", &codex_version, vendors.into_values().collect());

    // Factions: name and side.
    let factions = names("faction")
        .iter()
        .map(|(id, name)| json!({"id": id, "name_en": name, "name_fr": fr_of("faction").get(id),
            "side": records("faction").get(id).map(|s| unesc(s))}))
        .collect();
    k.push("factions", "Polestar", &codex_version, factions);

    // Spells that create items (kind;item;class), for recipes without GearQuest data.
    let spell_items: HashMap<i64, i64> = records("spell")
        .iter()
        .filter_map(|(id, rec)| Some((*id, num(rec.split(';').nth(1)?)?)))
        .collect();
    let recipes: Vec<Value> = recipe_sources
        .iter()
        .map(|(spell, (recipe_item, sources, line, rank))| {
            json!({"spell_id": spell, "item_id": spell_items.get(spell), "recipe_item_id": recipe_item,
                "profession": line.and_then(|l| skills.get(&l).cloned()), "skill_req": rank, "sources": sources})
        })
        .collect();
    k.push("recipes", "Polestar", &codex_version, recipes);
    Ok(())
}

fn gearquest(addons: &Path, classes: &[String], k: &mut Knowledge) -> Result<(), String> {
    let generated = addons.join("GearQuestForever/_generated");
    // Crafted item -> { profession, skill, spellId, reagents = {{id, qty, "name"}, …} }
    let mut recipe_items: HashMap<i64, i64> = HashMap::new();
    if let Ok(text) = read(&generated.join("CraftRecipes.generated.lua")) {
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("GQ.CraftRecipes[") else { continue };
            let Some((item, rest)) = rest.split_once(']') else { continue };
            if let (Some(item), Some(recipe)) = (num(item), rest.split('{').nth(1).and_then(|r| num(r.split(',').next()?))) {
                recipe_items.insert(item, recipe);
            }
        }
    }
    let mut recipes = vec![];
    if let Ok(text) = read(&generated.join("CraftSkills.generated.lua")) {
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("GQ.CraftSkills[") else { continue };
            let Some((item, body)) = rest.split_once(']') else { continue };
            let Some(item) = num(item) else { continue };
            let field = |name: &str| -> Option<&str> {
                let at = body.find(&format!("{name} = "))? + name.len() + 3;
                let rest = &body[at..];
                Some(rest[..rest.find([',', '}']).unwrap_or(rest.len())].trim())
            };
            let Some(spell) = field("spellId").and_then(num) else { continue };
            let mut reagents = vec![];
            if let Some(at) = body.find("reagents = {") {
                for r in body[at + 12..].split('{').skip(1) {
                    let r = r.split('}').next().unwrap_or("");
                    let mut parts = r.splitn(3, ',');
                    if let (Some(id), Some(qty)) = (parts.next().and_then(num), parts.next().and_then(num)) {
                        let name = parts.next().unwrap_or("").trim().trim_matches('"');
                        reagents.push(json!({"id": id, "quantity": qty, "name": name}));
                    }
                }
            }
            recipes.push(json!({"spell_id": spell, "item_id": item, "recipe_item_id": recipe_items.get(&item),
                "profession": field("profession").map(|p| p.trim_matches('"')), "skill_req": field("skill").and_then(num),
                "reagents": reagents}));
        }
    }
    k.push("recipes", "GearQuest", "", recipes);

    // Per-class picks: "<id> <slot> <min> <max> <rank> <spec> <score> <flag>" per faction.
    let mut picks = vec![];
    let mut facts = vec![];
    let entries = std::fs::read_dir(addons).map_err(|e| e.to_string())?;
    let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    dirs.sort();
    for dir in dirs {
        let Some(class) = dir.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("GearQuestForever_")) else { continue };
        if !class.chars().all(|c| c.is_ascii_uppercase()) || !classes.is_empty() && !classes.iter().any(|c| c == class) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(&dir) else { continue };
        for file in files.flatten().map(|e| e.path()) {
            let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if !(name.starts_with("Data.") && name.ends_with(".generated.lua") && !name.contains("Early")) {
                continue;
            }
            let text = read(&file)?;
            // Item facts, before the picks: `[id]={name="…",quality=2,sourceType="quest_reward",questName="…",zone="…"},`
            let head = &text[..text.find("PicksPacked").unwrap_or(text.len())];
            for line in head.lines() {
                let line = line.trim();
                let Some(rest) = line.strip_prefix('[') else { continue };
                let Some((id, body)) = rest.split_once("]={") else { continue };
                let Some(id) = num(id) else { continue };
                let fields = lua_fields(body);
                let text_of = |k: &str| fields.get(k).cloned();
                facts.push(json!({"item_id": id, "class": class, "name": text_of("name"),
                    "quality": text_of("quality").and_then(|v| num(&v)), "ilvl": text_of("ilvl").and_then(|v| num(&v)),
                    "req_level": text_of("reqLevel").and_then(|v| num(&v)), "source_type": text_of("sourceType"),
                    "quest_name": text_of("questName"), "zone": text_of("zone")}));
            }
            let specs: Vec<String> = text
                .lines()
                .find(|l| l.contains("spec") && l.contains("is always one of"))
                .map(|l| l.split('"').skip(1).step_by(2).map(String::from).collect())
                .unwrap_or_default();
            let Some(rows_at) = text.find("rows = {") else { continue };
            for faction in ["Alliance", "Horde"] {
                let key = format!("[\"{faction}\"] = \"");
                let Some(at) = text[rows_at..].find(&key) else { continue };
                let body = &text[rows_at + at + key.len()..];
                let body = &body[..body.find('"').unwrap_or(body.len())];
                for row in body.split("\\n") {
                    let p: Vec<&str> = row.split_whitespace().collect();
                    if p.len() < 7 {
                        continue;
                    }
                    let (Some(id), Some(slot), Some(min), Some(max), Some(rank), Some(spec)) =
                        (num(p[0]), num(p[1]), num(p[2]), num(p[3]), num(p[4]), num(p[5]))
                    else {
                        continue;
                    };
                    let spec = specs.get((spec - 1).max(0) as usize).cloned().unwrap_or_else(|| spec.to_string());
                    let slot = GQ_SLOTS.get((slot - 1).max(0) as usize).copied().unwrap_or("?");
                    // `ord`: the file's order, which breaks ties between equal ranks as GearQuest does.
                    picks.push(json!({"class": class, "spec": spec, "faction": faction, "slot": slot, "item_id": id,
                        "min_level": min, "max_level": max, "rank": rank, "score": p[6].parse::<f64>().ok(),
                        "flag": p.get(7).and_then(|f| num(f)), "ord": picks.len()}));
                }
            }
        }
    }
    if picks.is_empty() {
        k.notes.push("GearQuest : aucun classement de classe trouvé.".into());
    }
    k.push("gear_picks", "GearQuest", "", picks);
    k.push("gear_facts", "GearQuest", "", facts);
    Ok(())
}
/// `name="Foreman Belt",quality=2,zone="Loch Modan"},` -> fields (strings unescaped, bare values as text).
fn lua_fields(body: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let b = body.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i] == b',' || b[i] == b' ') {
            i += 1;
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        if start == i || b.get(i) != Some(&b'=') {
            break;
        }
        let key = body[start..i].to_string();
        i += 1;
        if b.get(i) == Some(&b'"') {
            let Ok((value, Some(end))) = crate::addon::lua_string(b, i + 1) else { break };
            out.insert(key, String::from_utf8_lossy(&value).into_owned());
            i = end;
        } else {
            let start = i;
            while i < b.len() && b[i] != b',' && b[i] != b'}' {
                i += 1;
            }
            out.insert(key, body[start..i].trim().to_string());
        }
    }
    out
}

/// Everything the Grimoire reads from an AddOns folder.
/// `classes`: GearQuest classes to keep ("PALADIN"…), all of them when empty.
pub fn read_addons(addons: &Path, classes: &[String]) -> Result<Knowledge, String> {
    if !addons.join("Polestar_QuestDB").is_dir() && !addons.join("GearQuestForever").is_dir() {
        return Err(format!("Ni Polestar ni GearQuest dans {}", addons.display()));
    }
    let mut k = Knowledge::default();
    let fr = french_names(addons);
    if fr.is_empty() {
        k.notes.push("Polestar_frFR absent : pas de noms français.".into());
    }
    if addons.join("Polestar_QuestDB").is_dir() && addons.join("Polestar_Codex").is_dir() {
        polestar(addons, &fr, &mut k)?;
    } else {
        k.notes.push("Polestar_QuestDB ou Polestar_Codex absent.".into());
    }
    if addons.join("GearQuestForever").is_dir() {
        gearquest(addons, classes, &mut k)?;
    } else {
        k.notes.push("GearQuest absent.".into());
    }
    merge_recipes(&mut k);
    k.notes.push("Commissions (writs) : aucune source dans les addons ; table remplie plus tard (sources web curées).".into());
    Ok(k)
}
/// Polestar knows where a recipe is learnt, GearQuest its reagents: one row per spell, the
/// fields of both, so that neither replaces the other in the base. GearQuest's values come
/// first (profession, skill it is learnt at, crafted item: what the prototype reads), Polestar
/// fills the rest (sources, recipe item when GearQuest has none).
fn merge_recipes(k: &mut Knowledge) {
    let Some(mut parts) = k.tables.remove("recipes") else { return };
    parts.sort_by_key(|(source, _, _)| source != "GearQuest");
    let mut sources: Vec<String> = parts.iter().map(|(s, _, _)| s.clone()).collect();
    sources.dedup();
    let version = parts.iter().map(|(_, v, _)| v.as_str()).find(|v| !v.is_empty()).unwrap_or("").to_string();
    let mut merged: BTreeMap<i64, Map<String, Value>> = BTreeMap::new();
    for (_, _, rows) in parts {
        for row in rows {
            let (Some(spell), Value::Object(fields)) = (row["spell_id"].as_i64(), row) else { continue };
            let entry = merged.entry(spell).or_default();
            for (key, value) in fields {
                if !value.is_null() && entry.get(&key).is_none_or(Value::is_null) {
                    entry.insert(key, value);
                }
            }
        }
    }
    k.push("recipes", &sources.join("+"), &version, merged.into_values().map(Value::Object).collect());
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    /// Small copies of each format, as the addons write them.
    fn fixture() -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("taverne-ingest-{}", uuid::Uuid::new_v4()));
        write(&root, "Polestar_QuestDB/MapFrames.lua", "Q.SetMeta({items=1,npcs=1,quests=1,schema=2})\n");
        write(&root, "Polestar_QuestDB/Quests.lua",
            "local R = Q.AddChunk\nR(\"quests\", 840, 840, [[\n\n840\t'Conscript of the Horde;12;10;178;;2;3336;3337;;;;;1411;;;;;2;4992\n]])\n");
        write(&root, "Polestar_QuestDB/Npcs.lua",
            "R(\"npcs\", 3336, 3337, [[\n\n3336\t'Takrin Pathseeker;1411;1;1;50.8;43.6;2\n3337\t'Kargal Battlescar;1413;0;1;62;19.6;2\n]])\n");
        write(&root, "Polestar_frFR/Names.lua",
            "R(\"quest\", 1, 1, [[\n840\tConscrit de la Horde\n]])\nR(\"item\", 1, 1, [[\n2840\tBarre de cuivre\n]])\nR(\"npc\", 1, 1, [[\n3336\tTakrin Cherchesentier\n]])\n");
        write(&root, "Polestar_Codex/Items1.lua",
            "C.Register(\"item\", \"\\n2840\\t1\\tCopper Bar\", \"\\n2840\\t1;0;;;;;;v3356,600,,e\\n\", 2840, 2840)\n");
        write(&root, "Polestar_Codex/Recipes1.lua",
            "C.Register(\"recipe\", \"\\n7978\\t2\\tPlans: Copper Chain Vest\", \"\\n7978\\t2;10;2661;;;164;40;v3356,700,,e;r2587,5,3356,u\\n\", 7978, 7978)\n");
        write(&root, "Polestar_Codex/Npcs1.lua",
            "C.Register(\"npc\", \"\\n3356\\t\\tSumi\", \"\\n3356\\t30;30;H;;;vendor,trainer:164;;1454,1,780,600\\n\")\n");
        write(&root, "Polestar_Codex/Factions1.lua", "C.Register(\"faction\", \"\\n2587\\t\\tDurotar Supply and Logistics\", \"\\n2587\\tH\\n\")\n");
        write(&root, "Polestar_Codex/Skills1.lua", "C.Register(\"skill\", \"\\n164\\t\\tBlacksmithing\")\n");
        write(&root, "Polestar_Codex/Spells1.lua", "C.Register(\"spell\", \"\\n2661\\t\\tCopper Chain Vest\", \"\\n2661\\tcraft;3471;\\n\")\n");
        write(&root, "Polestar_ItemDB/Items.lua", "DB.Register({ schema = 1 }, {\n[2840]=\"0 10 0 1 7 0\",\n[3471]=\"5 9 4 1 4 3 armor40 sta2\",\n})\n");
        write(&root, "Polestar_ItemDB/Forever.lua", "DB.Register(nil, {\n[3471]=\"5 10 5 2 4 3 armor45 sta3\",\n})\nDB.RegisterLeveling({}, {\n[1]=\"x x x x x x\",\n})\n");
        write(&root, "GearQuestForever/_generated/CraftRecipes.generated.lua", "GQ.CraftRecipes[3471] = { 7978, \"Plans: Copper Chain Vest\", 1, 2 }\n");
        write(&root, "GearQuestForever/_generated/CraftSkills.generated.lua",
            "GQ.CraftSkills[3471] = { profession = \"Blacksmithing\", skill = 35, spellId = 2661, reagents = {{2840,8,\"Copper Bar\"}} }\n");
        write(&root, "GearQuestForever_PALADIN/Data.Paladin.generated.lua",
            "--   spec     is always one of \"retribution\" / \"protection\" / \"holy\" / \"shockadin\"\nGQ.Data.items = {\n    [3471]={name=\"Copper Chain Vest\",quality=2,ilvl=10,reqLevel=5,sourceType=\"quest_reward\",questName=\"A \\\"Test\\\", quest\",zone=\"Durotar\"},\n}\nPicksPacked = {\n    rows = {\n        [\"Alliance\"] = \"3471 2 10 12 1 2 1.5 0\",\n        [\"Horde\"] = \"3471 2 10 12 1 2 1.5 0\\n6542 1 10 10 2 2 1.56 1\",\n    },\n}\n");
        root
    }
    #[test]
    fn addons_are_read_into_grimoire_rows() {
        let root = fixture();
        let k = read_addons(&root, &[]).unwrap();
        let counts = k.counts();
        assert_eq!(counts["quests"], 1);
        assert_eq!(counts["npcs"], 3, "the Codex NPC plus the two QuestDB-only ones");
        assert_eq!(counts["items"], 2);
        assert_eq!(counts["vendors"], 2);
        assert_eq!(counts["factions"], 1);
        assert_eq!(counts["recipes"], 1, "Polestar and GearQuest merged into one row per spell");
        assert_eq!(k.tables["recipes"][0].0, "GearQuest+Polestar");
        assert_eq!(counts["gear_picks"], 3);
        assert_eq!(counts["gear_facts"], 1);
        let fact = &k.tables["gear_facts"][0].2[0];
        assert_eq!((fact["quest_name"].as_str(), fact["source_type"].as_str(), fact["quality"].as_i64(), fact["zone"].as_str()),
            (Some("A \"Test\", quest"), Some("quest_reward"), Some(2), Some("Durotar")));
        assert_eq!(k.tables["quests"][0].2[0]["elite"], 0);
        let rows = |t: &str| -> Vec<Value> { k.tables[t].iter().flat_map(|(_, _, r)| r.clone()).collect() };
        let quest = &rows("quests")[0];
        assert_eq!(quest["title_fr"], "Conscrit de la Horde");
        assert_eq!((quest["faction"].as_i64(), quest["zone"].as_i64(), quest["start_npc"].as_str()), (Some(2), Some(1411), Some("3336")));
        let items = rows("items");
        let vest = items.iter().find(|i| i["id"] == 7978).unwrap();
        assert_eq!(vest["sources"][1]["type"], "rep");
        let bar = items.iter().find(|i| i["id"] == 2840).unwrap();
        assert_eq!(bar["name_fr"], "Barre de cuivre");
        let vendors = rows("vendors");
        let plans = vendors.iter().find(|v| v["item_id"] == 7978).unwrap();
        assert_eq!((plans["price"].as_i64(), plans["rep_faction"].as_i64(), plans["rep_standing"].as_i64()), (Some(700), Some(2587), Some(5)));
        let recipe = &rows("recipes")[0];
        assert_eq!((recipe["item_id"].as_i64(), recipe["profession"].as_str(), recipe["skill_req"].as_i64()), (Some(3471), Some("Blacksmithing"), Some(35)), "GearQuest first, as the prototype");
        assert_eq!(recipe["reagents"][0]["quantity"], 8, "reagents from GearQuest");
        assert_eq!(recipe["sources"][0]["type"], "vendor", "where it is learnt, from Polestar");
        assert_eq!(recipe["recipe_item_id"], 7978);
        let npcs = rows("npcs");
        let sumi = npcs.iter().find(|n| n["id"] == 3356).unwrap();
        assert_eq!(sumi["roles"][1], "trainer:164");
        assert_eq!(sumi["spots"][0]["x"], 78.0);
        let takrin = npcs.iter().find(|n| n["id"] == 3336).unwrap();
        assert_eq!((takrin["name_fr"].as_str(), takrin["spots"][0]["x"].as_f64()), (Some("Takrin Cherchesentier"), Some(50.8)));
        let picks = rows("gear_picks");
        let horde: Vec<_> = picks.iter().filter(|p| p["faction"] == "Horde").collect();
        assert_eq!((horde[1]["spec"].as_str(), horde[1]["slot"].as_str(), horde[1]["flag"].as_i64()), (Some("protection"), Some("Back"), Some(1)));
        let armor = items.iter().find(|i| i["id"] == 7978);
        assert!(armor.is_some());
        assert_eq!(item_stats(&root)[&3471]["stats"]["armor"], 45, "Forever's table wins");
        assert!(read_addons(&root.join("missing"), &[]).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn codex_text_escapes() {
        assert_eq!(unesc("a%2Cb"), "a,b");
        assert_eq!(unesc("100%"), "100%");
        assert_eq!(source("v3356,600,1,e").unwrap()["limited"], true);
        assert!(source("x1").is_none());
    }
}
