//! Read-only access to Auctionator's price database (`AUCTIONATOR_PRICE_DATABASE`).
//! Each realm entry is a CBOR document (LibCBOR) stored in a Lua string. Nothing is evaluated,
//! nothing is written in the game folder, and Auctionator's data is never redistributed.
use serde::Serialize;
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
};

/// Auctionator's file can be large on a busy auction house.
pub const MAX_FILE: u64 = 128 * 1024 * 1024;
const MAX_ITEMS: usize = 8_000_000;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemPrice {
    /// Latest minimum buyout seen, in copper.
    pub min: u64,
    /// Auctionator's own day number of the latest history entry (0 when there is none).
    pub day: i64,
    /// Auctionator's day number -> minimum price that day, in copper.
    pub history: BTreeMap<i64, u64>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Realm {
    /// Auctionator's key, realm and faction (for instance "PvE Horde").
    pub key: String,
    pub items: BTreeMap<u64, ItemPrice>,
    /// Item variants ("gr:<id>:<suffix>" and the like) -> minimum price, in copper.
    pub variants: BTreeMap<String, u64>,
    /// Entries that were not prices (unknown shape).
    pub skipped: usize,
}

/// `WTF/Account/<account>/SavedVariables/Auctionator.lua` of every account of the client.
pub fn find_files(wow: &Path) -> Vec<PathBuf> {
    let Some(root) = [wow.join("_forever_/WTF/Account"), wow.join("WTF/Account")]
        .into_iter()
        .find(|p| p.is_dir())
    else {
        return vec![];
    };
    let mut files = vec![];
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten().take(200) {
            let path = entry.path().join("SavedVariables/Auctionator.lua");
            if entry.path().symlink_metadata().is_ok_and(|m| m.is_dir())
                && path.symlink_metadata().is_ok_and(|m| m.is_file())
            {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

pub fn read(path: &Path) -> Result<Vec<Realm>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| format!("Auctionator.lua inaccessible : {e}"))?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("Auctionator.lua trop volumineux (128 Mio maximum).".into());
    }
    parse(&bytes)
}

pub fn parse(input: &[u8]) -> Result<Vec<Realm>, String> {
    const MARKER: &[u8] = b"AUCTIONATOR_PRICE_DATABASE";
    let start = input
        .windows(MARKER.len())
        .position(|w| w == MARKER)
        .ok_or("Base de prix Auctionator absente de ce fichier.")?;
    let mut p = Parser { b: input, i: start + MARKER.len() };
    p.expect(b'=')?;
    p.expect(b'{')?;
    let mut realms = vec![];
    loop {
        p.ws();
        match p.peek() {
            None => return Err("Base de prix Auctionator tronquée.".into()),
            Some(b'}') => break,
            _ => {}
        }
        let key = p.key()?;
        p.expect(b'=')?;
        p.ws();
        match p.peek() {
            Some(b'"') => {
                let (value, end) = crate::addon::lua_string(input, p.i + 1)?;
                p.i = end.ok_or("Chaîne Auctionator non terminée.")?;
                // "__dbversion" and other settings are numbers, not realms.
                let doc = Cbor::decode(&value)
                    .map_err(|e| format!("Prix Auctionator « {key} » illisibles : {e}"))?;
                realms.push(realm(key, doc));
            }
            // Older uncompressed database: not read, never guessed.
            Some(b'{') => p.skip_table()?,
            _ => p.skip_scalar(),
        }
        p.ws();
        if matches!(p.peek(), Some(b',') | Some(b';')) {
            p.i += 1;
        }
    }
    Ok(realms)
}

fn realm(key: String, doc: Cbor) -> Realm {
    let mut out = Realm { key, items: BTreeMap::new(), variants: BTreeMap::new(), skipped: 0 };
    let Cbor::Map(entries) = doc else {
        out.skipped = 1;
        return out;
    };
    for (k, v) in entries {
        let Some(name) = k.as_key() else {
            out.skipped += 1;
            continue;
        };
        let Some(min) = v.field("m").and_then(Cbor::as_price) else {
            out.skipped += 1;
            continue;
        };
        match name.parse::<u64>() {
            Ok(id) if id > 0 => {
                let mut history = BTreeMap::new();
                match v.field("h") {
                    Some(Cbor::Map(days)) => {
                        for (day, price) in days {
                            if let (Some(day), Some(price)) =
                                (day.as_key().and_then(|d| d.parse::<i64>().ok()), price.as_price())
                            {
                                history.insert(day, price);
                            }
                        }
                    }
                    // A Lua table with keys 1..n is encoded as an array: no day numbers to keep.
                    _ => {}
                }
                let day = history.keys().next_back().copied().unwrap_or(0);
                out.items.insert(id, ItemPrice { min, day, history });
            }
            _ => {
                out.variants.insert(name, min);
            }
        }
    }
    out
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}
impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    /// Spaces and `-- comments` (WoW writes `-- [1]` after array values).
    fn ws(&mut self) {
        loop {
            while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                self.i += 1;
            }
            if self.b[self.i.min(self.b.len())..].starts_with(b"--") {
                while self.peek().is_some_and(|c| c != b'\n') {
                    self.i += 1;
                }
            } else {
                return;
            }
        }
    }
    fn expect(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.peek() != Some(c) {
            return Err(format!("Auctionator.lua : « {} » attendu.", c as char));
        }
        self.i += 1;
        Ok(())
    }
    fn key(&mut self) -> Result<String, String> {
        self.ws();
        if self.peek() == Some(b'[') {
            self.i += 1;
            self.ws();
            let key = if self.peek() == Some(b'"') {
                let (k, end) = crate::addon::lua_string(self.b, self.i + 1)?;
                self.i = end.ok_or("Clé Auctionator non terminée.")?;
                String::from_utf8_lossy(&k).into_owned()
            } else {
                let start = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == b'-' || c == b'.') {
                    self.i += 1;
                }
                String::from_utf8_lossy(&self.b[start..self.i]).into_owned()
            };
            self.expect(b']')?;
            Ok(key)
        } else {
            let start = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_') {
                self.i += 1;
            }
            if start == self.i {
                return Err("Auctionator.lua : clé attendue.".into());
            }
            Ok(String::from_utf8_lossy(&self.b[start..self.i]).into_owned())
        }
    }
    fn skip_scalar(&mut self) {
        while self.peek().is_some_and(|c| !matches!(c, b',' | b';' | b'}' | b'\n')) {
            self.i += 1;
        }
    }
    fn skip_table(&mut self) -> Result<(), String> {
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            match c {
                b'"' => {
                    let (_, end) = crate::addon::lua_string(self.b, self.i + 1)?;
                    self.i = end.ok_or("Chaîne Auctionator non terminée.")?;
                    continue;
                }
                b'-' if self.b[self.i..].starts_with(b"--") => {
                    self.ws();
                    continue;
                }
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        self.i += 1;
                        return Ok(());
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
        Err("Table Auctionator tronquée.".into())
    }
}

/// The subset of CBOR (RFC 8949) LibCBOR writes, decoded with bounds on depth and size.
#[derive(Clone, Debug, PartialEq)]
pub enum Cbor {
    Int(i128),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Cbor>),
    Map(Vec<(Cbor, Cbor)>),
    Float(f64),
    Bool(bool),
    Null,
}
impl Cbor {
    pub fn decode(bytes: &[u8]) -> Result<Cbor, String> {
        let mut r = Reader { b: bytes, i: 0, budget: MAX_ITEMS };
        let value = r.item(0)?.ok_or("fin inattendue")?;
        Ok(value)
    }
    fn as_key(&self) -> Option<String> {
        match self {
            Cbor::Text(s) => Some(s.clone()),
            Cbor::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
            Cbor::Int(n) => Some(n.to_string()),
            Cbor::Float(f) if f.fract() == 0. && f.is_finite() => Some((*f as i64).to_string()),
            _ => None,
        }
    }
    fn as_price(&self) -> Option<u64> {
        match self {
            Cbor::Int(n) if *n > 0 && *n <= 1_000_000_000_000 => Some(*n as u64),
            Cbor::Float(f) if f.is_finite() && *f >= 1. && *f <= 1e12 => Some(f.round() as u64),
            _ => None,
        }
    }
    fn field(&self, name: &str) -> Option<&Cbor> {
        let Cbor::Map(entries) = self else { return None };
        // LibCBOR writes Lua strings as byte strings: compare both forms.
        entries
            .iter()
            .find(|(k, _)| match k {
                Cbor::Text(t) => t == name,
                Cbor::Bytes(b) => b == name.as_bytes(),
                _ => false,
            })
            .map(|(_, v)| v)
    }
}
struct Reader<'a> {
    b: &'a [u8],
    i: usize,
    budget: usize,
}
impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, String> {
        let b = *self.b.get(self.i).ok_or("fin inattendue")?;
        self.i += 1;
        Ok(b)
    }
    fn take(&mut self, n: u64) -> Result<&[u8], String> {
        let n = usize::try_from(n).map_err(|_| "longueur invalide")?;
        let end = self.i.checked_add(n).filter(|e| *e <= self.b.len()).ok_or("longueur invalide")?;
        let slice = &self.b[self.i..end];
        self.i = end;
        Ok(slice)
    }
    fn uint(&mut self, info: u8) -> Result<u64, String> {
        Ok(match info {
            0..=23 => info as u64,
            24 => self.byte()? as u64,
            25 => u16::from_be_bytes(self.take(2)?.try_into().unwrap()) as u64,
            26 => u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as u64,
            27 => u64::from_be_bytes(self.take(8)?.try_into().unwrap()),
            _ => return Err("entier invalide".into()),
        })
    }
    /// `None` is the "break" byte that ends an indefinite-length item.
    fn item(&mut self, depth: usize) -> Result<Option<Cbor>, String> {
        if depth > 32 {
            return Err("imbrication trop profonde".into());
        }
        self.budget = self.budget.checked_sub(1).ok_or("trop d'éléments")?;
        let initial = self.byte()?;
        let (major, info) = (initial >> 5, initial & 0x1f);
        if initial == 0xff {
            return Ok(None);
        }
        let indefinite = info == 31 && (2..=5).contains(&major);
        let arg = if indefinite || major == 7 { 0 } else { self.uint(info)? };
        Ok(Some(match major {
            0 => Cbor::Int(arg as i128),
            1 => Cbor::Int(-1 - arg as i128),
            2 | 3 => {
                let mut data = Vec::new();
                if indefinite {
                    while let Some(chunk) = self.item(depth + 1)? {
                        match chunk {
                            Cbor::Bytes(b) => data.extend(b),
                            Cbor::Text(t) => data.extend(t.into_bytes()),
                            _ => return Err("fragment de chaîne invalide".into()),
                        }
                    }
                } else {
                    data.extend_from_slice(self.take(arg)?);
                }
                if major == 2 {
                    Cbor::Bytes(data)
                } else {
                    Cbor::Text(String::from_utf8_lossy(&data).into_owned())
                }
            }
            4 => {
                let mut items = Vec::new();
                if indefinite {
                    while let Some(v) = self.item(depth + 1)? {
                        items.push(v);
                    }
                } else {
                    // Each element takes at least one byte: a length beyond the input is invalid.
                    if arg > (self.b.len() - self.i) as u64 {
                        return Err("longueur invalide".into());
                    }
                    for _ in 0..arg {
                        items.push(self.item(depth + 1)?.ok_or("fin de tableau inattendue")?);
                    }
                }
                Cbor::Array(items)
            }
            5 => {
                let mut entries = Vec::new();
                if indefinite {
                    while let Some(k) = self.item(depth + 1)? {
                        let v = self.item(depth + 1)?.ok_or("valeur manquante")?;
                        entries.push((k, v));
                    }
                } else {
                    if arg.saturating_mul(2) > (self.b.len() - self.i) as u64 {
                        return Err("longueur invalide".into());
                    }
                    for _ in 0..arg {
                        let k = self.item(depth + 1)?.ok_or("clé manquante")?;
                        let v = self.item(depth + 1)?.ok_or("valeur manquante")?;
                        entries.push((k, v));
                    }
                }
                Cbor::Map(entries)
            }
            // Tags (dates, big numbers…) are not used for prices: keep the tagged value.
            6 => self.item(depth + 1)?.ok_or("étiquette sans valeur")?,
            _ => match info {
                20 => Cbor::Bool(false),
                21 => Cbor::Bool(true),
                22 | 23 => Cbor::Null,
                24 => {
                    self.byte()?;
                    Cbor::Null
                }
                25 => Cbor::Float(half(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))),
                26 => Cbor::Float(f32::from_be_bytes(self.take(4)?.try_into().unwrap()) as f64),
                27 => Cbor::Float(f64::from_be_bytes(self.take(8)?.try_into().unwrap())),
                0..=19 => Cbor::Null,
                _ => return Err("valeur simple invalide".into()),
            },
        }))
    }
}
fn half(bits: u16) -> f64 {
    let sign = if bits & 0x8000 != 0 { -1. } else { 1. };
    let exp = ((bits >> 10) & 0x1f) as i32;
    let frac = (bits & 0x3ff) as f64;
    sign * match exp {
        0 => frac * 2f64.powi(-24),
        31 => {
            if frac == 0. {
                f64::INFINITY
            } else {
                f64::NAN
            }
        }
        _ => (1. + frac / 1024.) * 2f64.powi(exp - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Minimal CBOR writer for the fixtures (definite lengths, like LibCBOR).
    fn head(major: u8, n: u64, out: &mut Vec<u8>) {
        let m = major << 5;
        match n {
            0..=23 => out.push(m | n as u8),
            24..=0xff => out.extend([m | 24, n as u8]),
            0x100..=0xffff => {
                out.push(m | 25);
                out.extend((n as u16).to_be_bytes())
            }
            0x1_0000..=0xffff_ffff => {
                out.push(m | 26);
                out.extend((n as u32).to_be_bytes())
            }
            _ => {
                out.push(m | 27);
                out.extend(n.to_be_bytes())
            }
        }
    }
    fn text(s: &str, out: &mut Vec<u8>) {
        head(3, s.len() as u64, out);
        out.extend(s.as_bytes());
    }
    /// Lua string body as WoW writes it: printable ASCII kept, every other byte as \ddd.
    fn lua_escape(bytes: &[u8]) -> String {
        bytes
            .iter()
            .map(|&b| match b {
                b'"' => "\\\"".to_string(),
                b'\\' => "\\\\".to_string(),
                0x20..=0x7e => (b as char).to_string(),
                // Three digits, as Lua writes them, so a following digit is not absorbed.
                _ => format!("\\{b:03}"),
            })
            .collect()
    }
    fn realm_doc() -> Vec<u8> {
        let mut doc = Vec::new();
        head(5, 4, &mut doc);
        // "2840" = {m = 1250, h = {[1795] = 1300, [1796] = 1250}}
        text("2840", &mut doc);
        head(5, 2, &mut doc);
        text("m", &mut doc);
        head(0, 1250, &mut doc);
        text("h", &mut doc);
        head(5, 2, &mut doc);
        head(0, 1795, &mut doc);
        head(0, 1300, &mut doc);
        text("1796", &mut doc); // Day keys may also come as text.
        head(0, 1250, &mut doc);
        // 12345 (integer key) = {m = 99000000} : price above 16 bits, no history.
        head(0, 12345, &mut doc);
        head(5, 1, &mut doc);
        text("m", &mut doc);
        head(0, 99_000_000, &mut doc);
        // Variant with a float price.
        text("gr:7959:1186", &mut doc);
        head(5, 1, &mut doc);
        text("m", &mut doc);
        doc.push(0xfb);
        doc.extend(54321.0f64.to_be_bytes());
        // Something that is not a price.
        text("note", &mut doc);
        text("ignore me", &mut doc);
        doc
    }
    fn file(doc: &[u8]) -> String {
        format!(
            "AUCTIONATOR_CONFIG = {{\n[\"x\"] = \"PvE Horde\",\n}}\nAUCTIONATOR_PRICE_DATABASE = {{\n[\"__dbversion\"] = 6,\n[\"Other Alliance\"] = {{\n[\"1\"] = {{ \"a\", -- [1]\n}},\n}},\n[\"PvE Horde\"] = \"{}\",\n}}\nAUCTIONATOR_POSTING_HISTORY = {{}}\n",
            lua_escape(doc)
        )
    }
    #[test]
    fn auctionator_realm_prices_are_decoded_from_cbor_in_lua_strings() {
        let realms = parse(file(&realm_doc()).as_bytes()).unwrap();
        assert_eq!(realms.len(), 1, "old uncompressed tables and settings are skipped");
        let r = &realms[0];
        assert_eq!(r.key, "PvE Horde");
        assert_eq!(r.items.len(), 2);
        let ore = &r.items[&2840];
        assert_eq!((ore.min, ore.day), (1250, 1796));
        assert_eq!(ore.history[&1795], 1300);
        assert_eq!(r.items[&12345].min, 99_000_000);
        assert_eq!(r.items[&12345].day, 0);
        assert_eq!(r.variants["gr:7959:1186"], 54321);
        assert_eq!(r.skipped, 1);
    }
    #[test]
    fn indefinite_lengths_half_floats_and_hostile_input() {
        // {_ "m": 7.0 (f16) } with an indefinite map and an indefinite text key.
        let doc = [0xbf, 0x7f, 0x61, b'm', 0xff, 0xf9, 0x47, 0x00, 0xff];
        let value = Cbor::decode(&doc).unwrap();
        assert_eq!(value.field("m").and_then(Cbor::as_price), Some(7));
        // Lengths beyond the input, deep nesting and truncation are refused, never trusted.
        assert!(Cbor::decode(&[0x9b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]).is_err());
        assert!(Cbor::decode(&[0x81; 64]).is_err());
        assert!(Cbor::decode(&[0x62, b'a']).is_err());
        assert!(parse(b"AUCTIONATOR_PRICE_DATABASE = {\n[\"PvE Horde\"] = \"\\255").is_err());
        assert!(parse(b"nothing here").is_err());
        let truncated = file(&realm_doc()[..10]);
        assert!(parse(truncated.as_bytes()).is_err());
    }
    /// Real file, read-only: `TAVERNE_AUCTIONATOR=<path> cargo test -- --ignored real_auctionator --nocapture`.
    #[test]
    #[ignore]
    fn real_auctionator_file() {
        let path = std::env::var("TAVERNE_AUCTIONATOR").expect("TAVERNE_AUCTIONATOR");
        let started = std::time::Instant::now();
        let realms = read(Path::new(&path)).unwrap();
        for r in &realms {
            let with_history = r.items.values().filter(|i| !i.history.is_empty()).count();
            let first = r.items.iter().next().map(|(id, p)| (*id, p.min, p.day));
            println!("{} : {} objets ({} avec historique), {} variantes, {} ignorées, exemple {:?}",
                r.key, r.items.len(), with_history, r.variants.len(), r.skipped, first);
        }
        println!("lu en {:?}", started.elapsed());
        assert!(!realms.is_empty());
    }
    #[test]
    fn auctionator_files_are_found_per_account_only() {
        let root = std::env::temp_dir().join(format!("taverne-auctionator-{}", uuid::Uuid::new_v4()));
        let account = root.join("_forever_/WTF/Account/ACCOUNT/SavedVariables/Auctionator.lua");
        std::fs::create_dir_all(account.parent().unwrap()).unwrap();
        std::fs::write(&account, file(&realm_doc())).unwrap();
        let character = root.join("_forever_/WTF/Account/ACCOUNT/93/Groki/SavedVariables/Auctionator.lua");
        std::fs::create_dir_all(character.parent().unwrap()).unwrap();
        std::fs::write(&character, b"x").unwrap();
        assert_eq!(find_files(&root), vec![account.clone()]);
        assert_eq!(read(&account).unwrap()[0].items.len(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }
}
