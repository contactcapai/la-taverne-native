//! Who is in the rooms, asked from the group server without joining the voice.
use std::{
    io::Read,
    sync::mpsc,
    time::{Duration, Instant},
};

const EVERY: Duration = Duration::from_secs(30);
const AFTER_FAILURE: Duration = Duration::from_secs(120);
const AFTER_OLD_SERVER: Duration = Duration::from_secs(1800);
const OLD_SERVER: &str = "ancien serveur";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub name: String,
    pub race: String,
    pub class_name: String,
}
/// Room key ("taverne", "donjon") and the people in it.
pub type Rooms = Vec<(String, Vec<Person>)>;

#[derive(Default)]
pub struct Presence {
    api: String,
    code: String,
    worker: Option<mpsc::Receiver<Result<Rooms, String>>>,
    next: Option<Instant>,
    /// Empty until the server answered once; then one entry per room, even when empty.
    pub rooms: Rooms,
}

fn text(value: &serde_json::Value) -> String {
    crate::model::clean_text(value.as_str().unwrap_or(""), 64)
}
/// Reads the server's answer; unknown rooms and nameless people are ignored.
pub fn parse(bytes: &[u8]) -> Result<Rooms, String> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| "Réponse de présence invalide")?;
    let rooms = value["rooms"]
        .as_array()
        .ok_or("Réponse de présence invalide")?;
    Ok(rooms
        .iter()
        .filter_map(|room| {
            let key = room["room"].as_str()?;
            ["taverne", "donjon"].contains(&key).then(|| {
                let people = room["people"]
                    .as_array()
                    .map(|people| {
                        people
                            .iter()
                            .take(crate::protocol::CAPACITY)
                            .map(|p| Person {
                                name: text(&p["name"]),
                                race: text(&p["race"]),
                                class_name: text(&p["className"]),
                            })
                            .filter(|p| !p.name.trim().is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                (key.to_string(), people)
            })
        })
        .collect())
}
fn fetch(api: &str, code: &str) -> Result<Rooms, String> {
    let root = reqwest::Url::parse(api).map_err(|_| "Adresse du serveur invalide")?;
    let local = matches!(root.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
    if !(root.scheme() == "https" || local && root.scheme() == "http")
        || !root.username().is_empty()
        || root.password().is_some()
        || root.query().is_some()
        || root.fragment().is_some()
    {
        return Err("Serveur HTTPS requis".into());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(6))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .post(root.join("/v1/presence").map_err(|e| e.to_string())?)
        .json(&serde_json::json!({ "code": code }))
        .send()
        .map_err(|_| "Serveur indisponible.".to_string())?;
    let status = response.status();
    if status.as_u16() == 404 {
        return Err(OLD_SERVER.into());
    }
    if !status.is_success() {
        return Err(format!("Serveur : {status}"));
    }
    let mut bytes = vec![];
    response
        .take(64_001)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 64_000 {
        return Err("Réponse trop volumineuse".into());
    }
    parse(&bytes)
}

impl Presence {
    /// Called on every application tick. `watching` is false once in a room: the room itself
    /// then says who is there.
    pub fn tick(&mut self, api: &str, code: &str, watching: bool) {
        if self.api != api || self.code != code {
            self.api = api.into();
            self.code = code.into();
            self.worker = None;
            self.rooms.clear();
            self.next = None;
        }
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(Ok(rooms)) => {
                    self.rooms = rooms;
                    self.next = Some(Instant::now() + EVERY);
                    self.worker = None;
                }
                Ok(Err(error)) => {
                    // Silent: this is a courtesy, never a reason to worry the player.
                    self.rooms.clear();
                    self.next = Some(
                        Instant::now()
                            + if error == OLD_SERVER {
                                AFTER_OLD_SERVER
                            } else {
                                AFTER_FAILURE
                            },
                    );
                    self.worker = None;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.next = Some(Instant::now() + AFTER_FAILURE);
                    self.worker = None;
                }
            }
        }
        if !watching {
            // Ask again as soon as the player leaves the room.
            self.rooms.clear();
            self.next = None;
            return;
        }
        let ready = (api.starts_with("https://") || api.starts_with("http://127.0.0.1"))
            && !code.trim().is_empty();
        if !ready || self.next.is_some_and(|at| Instant::now() < at) {
            return;
        }
        let (api, code) = (api.to_owned(), code.to_owned());
        let (tx, rx) = mpsc::sync_channel(1);
        self.next = Some(Instant::now() + AFTER_FAILURE);
        if std::thread::Builder::new()
            .name("presence".into())
            .spawn(move || {
                let _ = tx.send(fetch(&api, &code));
            })
            .is_ok()
        {
            self.worker = Some(rx);
        }
    }
    pub fn people(&self, room: &str) -> &[Person] {
        self.rooms
            .iter()
            .find(|(key, _)| key == room)
            .map(|(_, people)| people.as_slice())
            .unwrap_or(&[])
    }
    /// The server answered: an empty room is known to be empty.
    pub fn known(&self) -> bool {
        !self.rooms.is_empty()
    }
    /// Render checks only.
    pub fn preview(&mut self) {
        let person = |name: &str, race: &str, class_name: &str| Person {
            name: name.into(),
            race: race.into(),
            class_name: class_name.into(),
        };
        self.rooms = vec![
            (
                "taverne".into(),
                vec![
                    person("Lunéa", "Tauren", "Druide"),
                    person("Kargath", "Orc", "Chaman"),
                ],
            ),
            ("donjon".into(), vec![person("Zul’jin", "Troll", "Chasseur")]),
        ];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_bounded_and_unknown_rooms_ignored() {
        let rooms = parse(
            r#"{"rooms":[
                {"room":"taverne","people":[{"name":"Lunéa","race":"Tauren","className":"Druide"},{"name":"  "},{"race":"Orc"}]},
                {"room":"donjon","people":[]},
                {"room":"ailleurs","people":[{"name":"Intrus"}]}]}"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(rooms.len(), 2);
        assert_eq!(
            rooms[0].1,
            [Person {
                name: "Lunéa".into(),
                race: "Tauren".into(),
                class_name: "Druide".into()
            }]
        );
        assert!(rooms[1].1.is_empty());
        let crowd: Vec<_> = (0..40)
            .map(|i| serde_json::json!({"name": format!("P{i}{}", "x".repeat(200))}))
            .collect();
        let bytes =
            serde_json::to_vec(&serde_json::json!({"rooms":[{"room":"taverne","people":crowd}]}))
                .unwrap();
        let rooms = parse(&bytes).unwrap();
        assert_eq!(rooms[0].1.len(), crate::protocol::CAPACITY);
        assert!(rooms[0].1.iter().all(|p| p.name.chars().count() <= 64));
        assert!(parse(b"pas du json").is_err() && parse(b"{}").is_err());
    }

    #[test]
    fn nothing_is_asked_while_in_a_room_or_without_a_code() {
        let mut presence = Presence::default();
        presence.tick("https://exemple.invalid", "", true);
        assert!(presence.worker.is_none());
        presence.tick("https://exemple.invalid", "code", false);
        assert!(presence.worker.is_none());
        presence.tick("http://exemple.invalid", "code", true);
        assert!(presence.worker.is_none(), "plain HTTP only on this PC");
    }
}
