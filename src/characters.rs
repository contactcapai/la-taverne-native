//! Character HTTPS requests run in a dedicated worker; they never block the UI thread.
use crate::model::{clean_text, Card};
use serde_json::{json, Value};
use std::{
    io::Read,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Clone, Debug)]
pub struct CharacterRequest {
    pub api: String,
    pub code: String,
    pub first_name: String,
    pub surname: String,
    pub section: Option<String>,
    pub id: Option<u64>,
}
impl CharacterRequest {
    pub fn validate(&self) -> Result<reqwest::Url, String> {
        let url = reqwest::Url::parse(&self.api).map_err(|_| "Adresse API invalide")?;
        let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "::1"));
        if (url.scheme() != "https" && !(local && url.scheme() == "http"))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("API HTTPS requise (HTTP autorisé uniquement en boucle locale).".into());
        }
        if self.code.trim().is_empty()
            || self.code.len() > 256
            || self.code.chars().any(char::is_control)
        {
            return Err("Code du groupe invalide.".into());
        }
        if !valid_name(&self.first_name) || !valid_name(&self.surname) {
            return Err("Indique le prénom et le nom du personnage (1 à 40 lettres).".into());
        }
        if let Some(section) = self.section.as_deref() {
            if !["professions", "achievements", "recipe", "achievement"].contains(&section) {
                return Err("Rubrique inconnue".into());
            }
            if ["recipe", "achievement"].contains(&section)
                && !self.id.is_some_and(|id| id > 0 && id < 1_000_000_000)
            {
                return Err("Identifiant de détail invalide".into());
            }
        }
        url.join("/v1/character").map_err(|e| e.to_string())
    }
}
fn valid_name(value: &str) -> bool {
    let value = value.trim();
    (1..=40).contains(&value.chars().count())
        && value.chars().all(|c| {
            c.is_alphabetic()
                || matches!(c, '’' | '\'' | '-')
                || matches!(c as u32, 0x0300..=0x036f)
        })
}

#[derive(Debug)]
pub struct CharacterResponse {
    pub generation: u64,
    pub section: Option<String>,
    pub id: Option<u64>,
    pub result: Result<Value, String>,
}
enum Work {
    Request(u64, CharacterRequest),
    Stop,
}
pub struct CharacterClient {
    sender: Sender<Work>,
    pub responses: Receiver<CharacterResponse>,
    generation: Arc<AtomicU64>,
    worker: Option<JoinHandle<()>>,
}
impl Default for CharacterClient {
    fn default() -> Self {
        Self::new()
    }
}
impl CharacterClient {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        let (out, responses) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let active = generation.clone();
        let worker = thread::spawn(move || {
            let client = reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::none())
                .build();
            while let Ok(work) = receiver.recv() {
                let Work::Request(token, request) = work else {
                    break;
                };
                if active.load(Ordering::Acquire) != token {
                    continue;
                }
                let result = match &client {
                    Ok(client) => execute(client, &request),
                    Err(_) => Err("Client HTTPS indisponible".into()),
                };
                if active.load(Ordering::Acquire) == token {
                    let _ = out.send(CharacterResponse {
                        generation: token,
                        section: request.section,
                        id: request.id,
                        result,
                    });
                }
            }
        });
        Self {
            sender,
            responses,
            generation,
            worker: Some(worker),
        }
    }
    /// New requests supersede older results. In-flight I/O has a fixed 20 second deadline.
    pub fn request(&self, request: CharacterRequest) -> Result<u64, String> {
        request.validate()?;
        let token = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.sender
            .send(Work::Request(token, request))
            .map_err(|_| "Chargement indisponible".to_string())?;
        Ok(token)
    }
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}
impl Drop for CharacterClient {
    fn drop(&mut self) {
        self.cancel();
        let _ = self.sender.send(Work::Stop); /* Do not freeze app shutdown for a remote HTTP timeout. The OS reclaims the bounded worker. */
        self.worker.take();
    }
}

pub fn execute(
    client: &reqwest::blocking::Client,
    request: &CharacterRequest,
) -> Result<Value, String> {
    let endpoint = request.validate()?;
    let response=client.post(endpoint).header("Cache-Control","no-store").json(&json!({"code":request.code.trim(),"firstName":request.first_name.trim(),"surname":request.surname.trim(),"section":request.section,"id":request.id})).send().map_err(|_|"Personnage indisponible. Vérifie la connexion et réessaie.".to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(match status.as_u16() {
            401 | 403 => "Code du groupe incorrect.",
            404 => "Personnage ou détail introuvable.",
            429 => "Patiente une minute avant de réessayer.",
            _ => "Les fiches WoW sont momentanément indisponibles.",
        }
        .into());
    }
    if response.content_length().is_some_and(|n| n > 2_000_000) {
        return Err("Réponse personnage trop volumineuse".into());
    }
    let mut bytes = Vec::new();
    response
        .take(2_000_001)
        .read_to_end(&mut bytes)
        .map_err(|_| "Réponse personnage interrompue".to_string())?;
    if bytes.len() > 2_000_000 {
        return Err("Réponse personnage trop volumineuse".into());
    }
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Réponse personnage illisible".to_string())?;
    if let Some(section) = request.section.as_deref() {
        clean_extras(value, section)
    } else {
        let mut card: Card = serde_json::from_value(value["card"].clone())
            .map_err(|_| "Fiche personnage incomplète".to_string())?;
        if !card.sanitize() {
            return Err("Fiche personnage invalide".into());
        }
        Ok(json!({"card":card}))
    }
}

/// Bounds every nested array/string before admitting external data to the persistent cache.
pub fn clean_extras(mut value: Value, section: &str) -> Result<Value, String> {
    if value["section"].as_str() != Some(section)
        || !value["data"].is_object()
        || value["retrievedAt"].as_str().is_none()
    {
        return Err("Rubrique personnage invalide".into());
    }
    let valid = match section {
        "professions" => value["data"]["professions"].is_array(),
        "achievements" => value["data"]["achievements"].is_array(),
        "recipe" | "achievement" => value["data"]["id"].as_u64().is_some_and(|id| id > 0),
        _ => false,
    };
    if !valid {
        return Err("Données de rubrique incomplètes".into());
    }
    fn bound(value: &mut Value, depth: usize) {
        if depth > 14 {
            *value = Value::Null;
            return;
        }
        match value {
            Value::String(s) => *s = clean_text(s, 2000),
            Value::Array(items) => {
                items.truncate(5000);
                for item in items {
                    bound(item, depth + 1)
                }
            }
            Value::Object(map) => {
                map.retain(|k, _| k.len() <= 80);
                for value in map.values_mut() {
                    bound(value, depth + 1)
                }
            }
            _ => {}
        }
    }
    bound(&mut value, 0);
    Ok(value)
}

/// Merge dynamic counters by ID; never use array position or fabricate a percentage.
pub fn merge_criteria(definition: &Value, progress: &Value) -> Value {
    fn collect(node: &Value, map: &mut std::collections::BTreeMap<u64, Value>) {
        if let Some(id) = node["id"].as_u64() {
            map.insert(id, node.clone());
        }
        if let Some(items) = node["children"].as_array() {
            for child in items {
                collect(child, map)
            }
        }
    }
    fn apply(node: &mut Value, map: &std::collections::BTreeMap<u64, Value>) {
        if let Some(p) = node["id"].as_u64().and_then(|id| map.get(&id)) {
            for key in ["amount", "completed"] {
                if let Some(value) = p.get(key) {
                    node[key] = value.clone()
                }
            }
        }
        if let Some(items) = node["children"].as_array_mut() {
            for child in items {
                apply(child, map)
            }
        }
    }
    let mut map = std::collections::BTreeMap::new();
    collect(progress, &mut map);
    let mut result = definition.clone();
    apply(&mut result, &map);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> CharacterRequest {
        CharacterRequest {
            api: "http://127.0.0.1:8999".into(),
            code: "synthetic".into(),
            first_name: "Éolide".into(),
            surname: "L’Ancien".into(),
            section: None,
            id: None,
        }
    }
    #[test]
    fn reject_unsecured_and_invalid_requests() {
        let mut r = request();
        assert!(r.validate().is_ok());
        r.api = "http://example.com".into();
        assert!(r.validate().is_err());
        r.api = "https://user:password@example.com".into();
        assert!(r.validate().is_err());
        r = request();
        r.first_name = "x\n".into();
        assert!(r.validate().is_ok());
        r.first_name = "x1".into();
        assert!(r.validate().is_err());
        r = request();
        r.section = Some("recipe".into());
        assert!(r.validate().is_err());
    }
    #[test]
    fn detail_criteria_match_ids_and_preserve_alternatives() {
        let definition = json!({"id":1,"operator":"OR","children":[{"id":2,"description":"A"},{"id":3,"description":"B"}]});
        let progress = json!({"id":1,"children":[{"id":3,"completed":true,"amount":7},{"id":2,"completed":false,"amount":1}]});
        let merged = merge_criteria(&definition, &progress);
        assert_eq!(merged["operator"], "OR");
        assert_eq!(merged["children"][0]["amount"], 1);
        assert_eq!(merged["children"][1]["amount"], 7);
    }
    #[test]
    fn api_local_fixture_roundtrip() {
        use std::{io::Write, net::TcpListener};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let count = stream.read(&mut buffer).unwrap();
            let raw = String::from_utf8_lossy(&buffer[..count]);
            assert!(raw.starts_with("POST /v1/character"));
            let body =
                json!({"card":{"id":1,"name":"Test","surname":"Fixture","level":10}}).to_string();
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
        });
        let mut r = request();
        r.api = format!("http://{address}");
        let client = reqwest::blocking::Client::new();
        let response = execute(&client, &r).unwrap();
        assert_eq!(response["card"]["id"], 1);
        worker.join().unwrap();
    }
}
