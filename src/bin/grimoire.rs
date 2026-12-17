//! « Le Grimoire » from the PC: fills the private base with the installed addons' reference
//! data, sends the archived state and Auctionator prices, and reads them back.
//!   grimoire ingerer [--addons <dossier AddOns>] [--classes PALADIN,WARRIOR] [--essai]
//!   grimoire envoyer --archive <dossier d'archive>
//!   grimoire etat <personnage>
//!   grimoire guide <personnage> [--spec protection] [--sortie fichier] [--json fichier]
//!   grimoire comptes
//!   grimoire codex [--build 1.60.1.71139] [--essai]   (tables du client Forever, wago.tools)
//!   grimoire talents [--classe paladin] [--sortie dossier]   (arbres de talents, ForeverDB.net)
//! Server: TAVERNE_GRIMOIRE_URL (default: the group server) and the personal key, from
//! TAVERNE_GRIMOIRE_KEY or %LOCALAPPDATA%/LaTaverneNative/grimoire.key.
#[allow(dead_code)]
#[path = "../addon.rs"]
mod addon;
#[path = "../grimoire_ingest.rs"]
mod grimoire_ingest;
#[path = "../codex_wago.rs"]
mod codex_wago;
#[path = "../codex_foreverdb.rs"]
mod codex_foreverdb;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const BATCH: usize = 2000;
const DEFAULT_ADDONS: &str = r"D:\World of Warcraft\_forever_\Interface\AddOns";
const DEFAULT_URL: &str = "https://taverne-native.esportdessacres.fr";
/// `%LOCALAPPDATA%\LaTaverneNative\grimoire.key`, next to the application's data.
fn key_file() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("LaTaverneNative")
        .join("grimoire.key")
}

struct Api {
    url: String,
    key: String,
    http: reqwest::blocking::Client,
}
impl Api {
    fn from_env() -> Result<Self, String> {
        let url = std::env::var("TAVERNE_GRIMOIRE_URL").unwrap_or_else(|_| DEFAULT_URL.into());
        // The key never appears on a command line: environment, else the private key file.
        let key_file = key_file();
        let key = std::env::var("TAVERNE_GRIMOIRE_KEY")
            .ok()
            .or_else(|| std::fs::read_to_string(&key_file).ok().map(|k| k.trim().to_string()))
            .filter(|k| k.len() >= 32)
            .ok_or_else(|| format!("Clé du Grimoire introuvable : TAVERNE_GRIMOIRE_KEY ou {}", key_file.display()))?;
        let parsed = reqwest::Url::parse(&url).map_err(|_| "TAVERNE_GRIMOIRE_URL invalide.")?;
        let local = parsed.host_str().is_some_and(|h| h == "127.0.0.1" || h == "localhost");
        if parsed.scheme() != "https" && !local {
            return Err("HTTPS requis hors de ce PC : la clé ne part jamais en clair.".into());
        }
        let http = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(180))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { url: url.trim_end_matches('/').into(), key, http })
    }
    fn answer(response: reqwest::Result<reqwest::blocking::Response>) -> Result<Value, String> {
        let response = response.map_err(|e| format!("API injoignable : {e}"))?;
        let status = response.status();
        let body: Value = response.json().unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(format!("API : {status} {}", body.get("message").or(body.get("error")).unwrap_or(&body)));
        }
        Ok(body)
    }
    fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        Self::answer(self.http.post(format!("{}{path}", self.url)).bearer_auth(&self.key).json(body).send())
    }
    fn get(&self, path: &str) -> Result<Value, String> {
        Self::answer(self.http.get(format!("{}{path}", self.url)).bearer_auth(&self.key).send())
    }
}

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}
fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{} : {e}", path.display()))
}

fn ingest(args: &[String]) -> Result<(), String> {
    let addons = PathBuf::from(option(args, "--addons").unwrap_or_else(|| DEFAULT_ADDONS.into()));
    let classes: Vec<String> = option(args, "--classes")
        .map(|c| c.split(',').map(|c| c.trim().to_uppercase()).filter(|c| !c.is_empty()).collect())
        .unwrap_or_default();
    let started = std::time::Instant::now();
    let knowledge = grimoire_ingest::read_addons(&addons, &classes)?;
    println!("Lu dans {} en {:.1} s :", addons.display(), started.elapsed().as_secs_f32());
    for (table, count) in knowledge.counts() {
        println!("  {table:<11} {count:>7}");
    }
    for note in &knowledge.notes {
        println!("  · {note}");
    }
    if args.iter().any(|a| a == "--essai") {
        println!("Essai : rien n'a été envoyé.");
        return Ok(());
    }
    let api = Api::from_env()?;
    for (table, parts) in &knowledge.tables {
        for (source, version, rows) in parts {
            // GearQuest tables go class by class: a reset only replaces the classes sent now.
            let mut groups: Vec<(Option<String>, Vec<Value>)> = vec![];
            if table.starts_with("gear_") {
                let mut by_class: std::collections::BTreeMap<String, Vec<Value>> = Default::default();
                for row in rows {
                    by_class.entry(row["class"].as_str().unwrap_or("").to_string()).or_default().push(row.clone());
                }
                groups.extend(by_class.into_iter().map(|(c, r)| (Some(c), r)));
            } else {
                groups.push((None, rows.clone()));
            }
            for (class, rows) in &groups {
                for (i, chunk) in rows.chunks(BATCH).enumerate() {
                    let mut body = json!({"table": table, "source": source, "sourceVersion": version,
                        "reset": i == 0, "rows": chunk});
                    if let Some(class) = class {
                        body["class"] = json!(class);
                    }
                    api.post("/v1/grimoire/knowledge", &body)?;
                }
            }
            println!("Envoyé : {table} ({source}) {} lignes", rows.len());
        }
    }
    print_counts(&api.get("/v1/grimoire/counts")?);
    Ok(())
}

/// Le Codex : objets et factions du client Forever (wago.tools), envoyés au Grimoire.
fn codex(args: &[String]) -> Result<(), String> {
    let cache = key_file().with_file_name("codex-cache");
    let started = std::time::Instant::now();
    let wago = codex_wago::Wago::connect(&cache, option(args, "--build"))?;
    let rows = codex_wago::read(&wago)?;
    println!("wago.tools, build {} (cache : {}), lu en {:.1} s :", wago.build, cache.display(), started.elapsed().as_secs_f32());
    let with_fr = rows.items.iter().filter(|i| i["name_fr"].is_string()).count();
    let sided = |s: i64| rows.items.iter().filter(|i| i["side"] == json!(s)).count();
    let restricted = rows.items.iter().filter(|i| i["class_mask"].is_i64()).count();
    println!("  items    {:>7}  (noms FR : {with_fr}, Alliance seule : {}, Horde seule : {}, réservés à des classes : {restricted})",
        rows.items.len(), sided(1), sided(2));
    println!("  factions {:>7}", rows.factions.len());
    for id in [19019, 2840, 6948] {
        if let Some(item) = rows.items.iter().find(|i| i["id"] == json!(id)) {
            println!("  · {id} : {} / {}", item["name_en"], item["name_fr"]);
        }
    }
    if let Some(f) = rows.factions.iter().find(|f| f["id"] == json!(2587)) {
        println!("  · faction 2587 : {} / {}", f["name_en"], f["name_fr"]);
    }
    if args.iter().any(|a| a == "--essai") {
        println!("Essai : rien n'a été envoyé.");
        return Ok(());
    }
    let api = Api::from_env()?;
    for (table, rows) in [("items", &rows.items), ("factions", &rows.factions)] {
        for (i, chunk) in rows.chunks(BATCH).enumerate() {
            api.post("/v1/grimoire/knowledge", &json!({"table": table, "source": codex_wago::SOURCE,
                "sourceVersion": wago.build, "reset": i == 0, "rows": chunk}))?;
        }
        println!("Envoyé : {table} ({}) {} lignes", codex_wago::SOURCE, rows.len());
    }
    print_counts(&api.get("/v1/grimoire/counts")?);
    Ok(())
}

fn send(args: &[String]) -> Result<(), String> {
    let archive = PathBuf::from(option(args, "--archive").ok_or("--archive <dossier> requis.")?);
    let api = Api::from_env()?;
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&archive)
        .map_err(|e| format!("{} : {e}", archive.display()))?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for dir in &entries {
        let state = dir.join("etat_actuel.json");
        if state.is_file() {
            let answer = api.post("/v1/grimoire/snapshot", &read_json(&state)?)?;
            println!("État envoyé : {} · sections mises à jour : {}", answer["character"],
                answer["sections"].as_array().map(|s| s.len()).unwrap_or(0));
        }
    }
    let prices = archive.join("auctionator");
    if let Ok(files) = std::fs::read_dir(&prices) {
        for file in files.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")) {
            let answer = api.post("/v1/grimoire/prices", &read_json(&file)?)?;
            println!("Prix envoyés : {} · {} lignes", file.display(), answer["prices"]);
        }
    }
    Ok(())
}

fn print_counts(counts: &Value) {
    println!("Base du Grimoire :");
    if let Some(map) = counts.as_object() {
        for (table, n) in map {
            println!("  {table:<11} {n:>7}");
        }
    }
}

/// Talent trees of every class (or one), from ForeverDB.net, one file per class. About two
/// minutes a class: the French name of each talent is its own paced call.
fn talents(args: &[String]) -> Result<(), String> {
    let folder = option(args, "--sortie").map(PathBuf::from).unwrap_or_else(|| {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("LaTaverneNative")
            .join("codex-cache")
            .join("foreverdb")
    });
    let wanted = option(args, "--classe");
    let classes: Vec<&str> = match &wanted {
        Some(class) => vec![*codex_foreverdb::CLASSES
            .iter()
            .find(|c| **c == class.to_lowercase())
            .ok_or_else(|| format!("Classe inconnue. Classes : {}", codex_foreverdb::CLASSES.join(", ")))?],
        None => codex_foreverdb::CLASSES.to_vec(),
    };
    let mut client = codex_foreverdb::Client::new(codex_foreverdb::key()?)?;
    for class in classes {
        let trees = codex_foreverdb::class_trees(&mut client, class, chrono::Utc::now().timestamp())?;
        let count: usize = trees["trees"].as_array().into_iter().flatten()
            .map(|t| t["talents"].as_array().map_or(0, Vec::len)).sum();
        let file = codex_foreverdb::write(&folder, class, &trees)?;
        println!("{class:<8} {count:>3} talents, build {} → {}", trees["build"].as_str().unwrap_or("?"), file.display());
    }
    println!("{} appels à ForeverDB.net. Data from ForeverDB.net (https://foreverdb.net).", client.calls);
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("ingerer") => ingest(&args),
        Some("envoyer") => send(&args),
        Some("codex") => codex(&args),
        Some("talents") => talents(&args),
        Some("etat") => {
            let who = args.get(1).ok_or("grimoire etat <personnage>")?;
            let state = Api::from_env()?.get(&format!("/v1/grimoire/state/{who}"))?;
            println!("{} ({}, {} {}) · {} relevés archivés", state["name"], state["realm"], state["race"], state["class"], state["captures"]);
            if let Some(sections) = state["sections"].as_object() {
                for (name, s) in sections {
                    let date = s["capturedAt"].as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default();
                    let size = match &s["data"] { Value::Array(a) => format!("{} éléments", a.len()), Value::Object(o) => format!("{} champs", o.len()), v => v.to_string() };
                    println!("  {name:<16} {date}  {size}");
                }
            }
            Ok(())
        }
        Some("guide") => {
            let who = args.get(1).filter(|w| !w.starts_with("--")).ok_or("grimoire guide <personnage> [--spec protection] [--sortie fichier]")?;
            let spec = option(&args, "--spec").unwrap_or_else(|| "protection".into());
            let answer = Api::from_env()?.get(&format!("/v1/grimoire/polestar/{who}?type=gear&spec={spec}"))?;
            let import = answer["import"].as_str().ok_or("Réponse sans chaîne d'import.")?;
            let out = PathBuf::from(option(&args, "--sortie").unwrap_or_else(|| format!("guide-{}.txt", who.to_lowercase())));
            std::fs::write(&out, import).map_err(|e| format!("{} : {e}", out.display()))?;
            if let Some(json) = option(&args, "--json") {
                std::fs::write(&json, serde_json::to_vec_pretty(&answer["guide"]).unwrap_or_default()).map_err(|e| e.to_string())?;
            }
            println!("{} — {} étapes, {} caractères → {}", answer["guide"]["title"].as_str().unwrap_or(""), answer["steps"], import.len(), out.display());
            for step in answer["guide"]["steps"].as_array().into_iter().flatten() {
                println!("  · {}", step["title"].as_str().unwrap_or(""));
            }
            println!("En jeu : /polestar import, coller le contenu du fichier, Importer.");
            Ok(())
        }
        Some("comptes") => {
            print_counts(&Api::from_env()?.get("/v1/grimoire/counts")?);
            Ok(())
        }
        _ => Err("usage : grimoire ingerer [--addons <dossier>] [--classes PALADIN,…] [--essai] | envoyer --archive <dossier> | etat <personnage> | guide <personnage> | comptes | codex [--build b] [--essai]".into()),
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("Grimoire : {e}");
        std::process::exit(1);
    }
}
