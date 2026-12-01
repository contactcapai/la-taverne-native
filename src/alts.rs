//! « Mes alts » : every character of the WoW account, read from Polestar's account file
//! (`WTF/Account/<compte>/SavedVariables/Polestar.lua`, `PolestarDB.alts.chars`). Polestar
//! keeps a small entry per character as each one plays: level, XP, rested, zone, money,
//! professions, last seen. Read-only; no Lua is run: a bounded reader of the table literals
//! WoW writes. Private: never shared.
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_DEPTH: usize = 24;
const MAX_ITEMS: usize = 200_000;

/// Reader of WoW's saved-variable syntax: `Name = <value>` lines, values being tables
/// (`["key"] = v,`, `[12] = v,`, `v,`), strings, numbers, booleans and nil.
struct Lua<'a> {
    s: &'a [u8],
    i: usize,
    items: usize,
}
impl<'a> Lua<'a> {
    fn space(&mut self) {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            // Comments: `-- …` to the end of the line.
            if self.s[self.i..].starts_with(b"--") {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                continue;
            }
            break;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn word(&mut self) -> Option<String> {
        self.space();
        let start = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        (self.i > start).then(|| String::from_utf8_lossy(&self.s[start..self.i]).into_owned())
    }
    fn string(&mut self) -> Result<String, String> {
        let (out, end) = crate::addon::lua_string(self.s, self.i + 1)?;
        self.i = end.ok_or("Chaîne Lua non fermée.")?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        while self.i < self.s.len() && matches!(self.s[self.i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E' | b'x' | b'a'..=b'f' | b'A'..=b'F') {
            self.i += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).map_err(|_| "Nombre invalide.")?;
        if let Ok(n) = text.parse::<i64>() {
            return Ok(Value::from(n));
        }
        text.parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map(Value::from)
            .ok_or_else(|| format!("Nombre invalide : {text}"))
    }
    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err("Table Lua trop profonde.".into());
        }
        self.items += 1;
        if self.items > MAX_ITEMS {
            return Err("Table Lua trop grande.".into());
        }
        self.space();
        match self.s.get(self.i) {
            Some(b'{') => {
                self.i += 1;
                self.table(depth)
            }
            Some(b'"') => self.string().map(Value::String),
            Some(c) if c.is_ascii_digit() || *c == b'-' => self.number(),
            _ => match self.word().as_deref() {
                Some("true") => Ok(Value::Bool(true)),
                Some("false") => Ok(Value::Bool(false)),
                Some("nil") => Ok(Value::Null),
                other => Err(format!("Valeur Lua inattendue : {other:?}")),
            },
        }
    }
    /// A table: keyed entries become an object, positional ones an array (keys "1", "2"… when
    /// both are mixed).
    fn table(&mut self, depth: usize) -> Result<Value, String> {
        let mut keyed = Map::new();
        let mut list = Vec::new();
        loop {
            if self.eat(b'}') {
                break;
            }
            self.space();
            if self.s.get(self.i) == Some(&b'[') {
                self.i += 1;
                self.space();
                let key = match self.s.get(self.i) {
                    Some(b'"') => self.string()?,
                    _ => match self.value(depth + 1)? {
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => b.to_string(),
                        _ => return Err("Clé Lua inattendue.".into()),
                    },
                };
                if !self.eat(b']') || !self.eat(b'=') {
                    return Err("Clé Lua mal formée.".into());
                }
                let value = self.value(depth + 1)?;
                keyed.insert(key, value);
            } else {
                list.push(self.value(depth + 1)?);
            }
            if !self.eat(b',') && !self.eat(b';') {
                if self.eat(b'}') {
                    break;
                }
                return Err("Table Lua mal formée.".into());
            }
        }
        if keyed.is_empty() {
            return Ok(Value::Array(list));
        }
        for (i, v) in list.into_iter().enumerate() {
            keyed.entry((i + 1).to_string()).or_insert(v);
        }
        Ok(Value::Object(keyed))
    }
}

/// The top-level assignments of a saved-variables file (`PolestarDB = {…}`), as JSON values.
pub fn read_saved_variables(text: &[u8]) -> Result<Map<String, Value>, String> {
    let mut lua = Lua { s: text, i: 0, items: 0 };
    let mut out = Map::new();
    loop {
        lua.space();
        if lua.i >= lua.s.len() {
            break;
        }
        let name = lua.word().ok_or("Nom de variable attendu.")?;
        if !lua.eat(b'=') {
            return Err(format!("« = » attendu après {name}."));
        }
        let value = lua.value(0)?;
        out.insert(name, value);
    }
    Ok(out)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Alt {
    pub name: String,
    pub realm: String,
    /// Polestar's class token (« PALADIN »).
    pub class: String,
    pub race: String,
    pub faction: String,
    pub level: u32,
    pub xp: u64,
    pub xp_max: u64,
    pub rested: u64,
    pub resting: bool,
    pub zone: String,
    pub money: u64,
    /// (French name, rank), highest rank first.
    pub professions: Vec<(String, u32)>,
    /// Server time of the last writing (its last session).
    pub seen: i64,
}

/// French name of a profession skill line (the ones Polestar records).
pub fn profession(skill: u32) -> Option<&'static str> {
    Some(match skill {
        164 => "Forge",
        165 => "Travail du cuir",
        171 => "Alchimie",
        182 => "Herboristerie",
        185 => "Cuisine",
        186 => "Minage",
        197 => "Couture",
        202 => "Ingénierie",
        333 => "Enchantement",
        356 => "Pêche",
        393 => "Dépeçage",
        129 => "Secourisme",
        _ => return None,
    })
}

fn text(v: &Value, max: usize) -> String {
    v.as_str()
        .filter(|s| s.len() <= max && !s.chars().any(char::is_control))
        .unwrap_or_default()
        .to_string()
}

/// `PolestarDB.alts.chars` -> the characters, most recently played first.
pub fn alts_of(saved: &Map<String, Value>) -> Vec<Alt> {
    let Some(chars) = saved.get("PolestarDB").and_then(|db| db["alts"]["chars"].as_object()) else {
        return vec![];
    };
    let mut alts: Vec<Alt> = chars
        .iter()
        .take(100)
        .filter_map(|(key, c)| {
            let name = Some(text(&c["name"], 80)).filter(|n| !n.is_empty()).unwrap_or_else(|| {
                key.split('-').next().unwrap_or_default().chars().take(80).collect()
            });
            if name.is_empty() || name.chars().any(char::is_control) {
                return None;
            }
            let mut professions: Vec<(String, u32)> = c["profs"]
                .as_object()
                .map(|p| {
                    p.iter()
                        .filter_map(|(k, v)| {
                            let skill = k.parse::<u32>().ok()?;
                            Some((profession(skill)?.to_string(), v.as_u64()?.min(1000) as u32))
                        })
                        .collect()
                })
                .unwrap_or_default();
            professions.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            let num = |k: &str| c[k].as_u64().unwrap_or(0);
            Some(Alt {
                name,
                realm: text(&c["realm"], 80),
                class: text(&c["class"], 20),
                race: text(&c["race"], 40),
                faction: text(&c["faction"], 20),
                level: num("level").min(999) as u32,
                xp: num("xp"),
                xp_max: num("xpMax"),
                rested: num("rested"),
                resting: c["resting"].as_bool().unwrap_or(false),
                zone: text(&c["zone"], 120),
                money: num("money"),
                professions,
                seen: c["seen"].as_i64().unwrap_or(0),
            })
        })
        .collect();
    alts.sort_by(|a, b| b.seen.cmp(&a.seen).then(a.name.cmp(&b.name)));
    alts
}

/// `WTF/Account/<compte>/SavedVariables/Polestar.lua` of every account of the client.
pub fn find_files(wow: &Path) -> Vec<PathBuf> {
    let Some(root) = [wow.join("_forever_/WTF/Account"), wow.join("WTF/Account")].into_iter().find(|p| p.is_dir())
    else {
        return vec![];
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .take(200)
                .map(|e| e.path().join("SavedVariables/Polestar.lua"))
                .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// Every account's characters (empty when Polestar is not installed).
pub fn read(wow: &Path) -> Result<Vec<Alt>, String> {
    let mut alts = vec![];
    for file in find_files(wow) {
        let meta = std::fs::metadata(&file).map_err(|e| e.to_string())?;
        if meta.len() > MAX_FILE {
            return Err("Fichier de Polestar trop volumineux.".into());
        }
        let bytes = std::fs::read(&file).map_err(|e| format!("Polestar : {e}"))?;
        alts.extend(alts_of(&read_saved_variables(&bytes)?));
    }
    alts.sort_by(|a, b| b.seen.cmp(&a.seen).then(a.name.cmp(&b.name)));
    Ok(alts)
}

/// The account's characters for the interface: read in the background when Polestar's file
/// changes (checked every 15 s at most while the page is shown).
#[derive(Default)]
pub struct State {
    pub list: Vec<Alt>,
    pub error: String,
    seen: Option<(PathBuf, Vec<std::time::SystemTime>)>,
    checked: Option<std::time::Instant>,
    worker: Option<std::sync::mpsc::Receiver<Result<Vec<Alt>, String>>>,
}
impl State {
    pub fn poll(&mut self, wow: Option<&Path>) {
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(Ok(list)) => {
                    self.list = list;
                    self.error.clear();
                    self.worker = None;
                }
                Ok(Err(e)) => {
                    self.error = e;
                    self.worker = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.worker = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
            return;
        }
        let Some(wow) = wow else { return };
        if self.checked.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(15)) {
            return;
        }
        self.checked = Some(std::time::Instant::now());
        let stamps: Vec<_> = find_files(wow)
            .iter()
            .filter_map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok())
            .collect();
        let key = (wow.to_path_buf(), stamps);
        if self.seen.as_ref() == Some(&key) {
            return;
        }
        self.seen = Some(key);
        let (tx, rx) = std::sync::mpsc::channel();
        let wow = wow.to_path_buf();
        if std::thread::Builder::new()
            .name("taverne-alts".into())
            .spawn(move || {
                let _ = tx.send(read(&wow));
            })
            .is_ok()
        {
            self.worker = Some(rx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
PolestarDB = {
	["alts"] = {
		["chars"] = {
			["Ana Smith-Royaume"] = {
				["class"] = "PALADIN",
				["level"] = 41,
				["profs"] = {
					[164] = 225,
					[186] = 230,
					[999] = 1,
				},
				["money"] = 2325887,
				["xp"] = 43740,
				["zone"] = "Rives Claires",
				["xpMax"] = 95800,
				["tabs"] = {
					{
						["title"] = "Guide \"un\"",
						["complete"] = true,
					}, -- [1]
				},
				["name"] = "Ana Smith",
				["faction"] = "Horde",
				["seen"] = 1764590000,
				["rested"] = 1200,
				["race"] = "Scourge",
				["resting"] = true,
			},
			["Bob"] = {
				["class"] = "MAGE",
				["level"] = 12,
				["seen"] = 1764000000,
			},
		},
	},
	["ratio"] = 0.5,
	["off"] = false,
	["none"] = nil,
}
PolestarLanguage = nil
PolestarFlightsDB = {
}
"#;

    #[test]
    fn alts_are_read_from_polestar_without_running_lua() {
        let saved = read_saved_variables(SAMPLE.as_bytes()).unwrap();
        assert_eq!(saved["PolestarDB"]["ratio"], 0.5);
        assert_eq!(saved["PolestarFlightsDB"], Value::Array(vec![]));
        assert_eq!(saved["PolestarDB"]["alts"]["chars"]["Ana Smith-Royaume"]["tabs"][0]["title"], "Guide \"un\"");
        let alts = alts_of(&saved);
        assert_eq!(alts.len(), 2);
        let ana = &alts[0];
        assert_eq!((ana.name.as_str(), ana.class.as_str(), ana.level), ("Ana Smith", "PALADIN", 41));
        assert_eq!((ana.money, ana.xp, ana.xp_max, ana.rested, ana.resting), (2325887, 43740, 95800, 1200, true));
        assert_eq!(ana.professions, vec![("Minage".to_string(), 230), ("Forge".to_string(), 225)], "unknown skills left out");
        assert_eq!(alts[1].name, "Bob", "a name from its key, older last");
    }

    /// `TAVERNE_WOW=<dossier WoW> cargo test --bin la-taverne-native -- --ignored real_alts --nocapture`
    #[test]
    #[ignore]
    fn real_alts() {
        let wow = std::env::var("TAVERNE_WOW").expect("TAVERNE_WOW");
        let started = std::time::Instant::now();
        let alts = read(Path::new(&wow)).unwrap();
        println!("{} personnages lus en {:?}", alts.len(), started.elapsed());
        for a in &alts {
            println!("  {} · {} niv. {} · {} pc · {} · {:?}", a.name, a.class, a.level, a.money, a.zone, a.professions);
        }
    }

    #[test]
    fn hostile_lua_is_refused_not_run() {
        for bad in ["X = os.execute(\"calc\")", "X = {", "X = { [\"a\"] }", "X = \"open", "= 1"] {
            assert!(read_saved_variables(bad.as_bytes()).is_err(), "{bad}");
        }
        let deep = format!("X = {}{}", "{".repeat(40), "}".repeat(40));
        assert!(read_saved_variables(deep.as_bytes()).is_err(), "depth bounded");
    }
}
