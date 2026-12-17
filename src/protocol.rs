//! Native protocol v1. PCM transport is intentionally independent of LiveKit.
use serde::{Deserialize, Serialize};

// A roster may contain ten bounded profiles (avatar + character), not just one.
pub const MAX_FRAME: usize = 1024 * 1024;
pub const SAMPLE_RATE: u32 = 48_000;
pub const AUDIO_SAMPLES: usize = 960;
pub const MUSIC_SAMPLES: usize = AUDIO_SAMPLES * 2;
pub const CAPACITY: usize = 10;
pub const QUEUE_LIMIT: usize = 20;
pub const IMAGE_BYTES: usize = 180_000;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatImage {
    pub jpeg: String,
    pub width: u32,
    pub height: u32,
}
impl ChatImage {
    pub fn valid(&self) -> bool {
        use base64::Engine;
        self.width > 0
            && self.height > 0
            && self.width <= 1600
            && self.height <= 1600
            && self.jpeg.len() <= IMAGE_BYTES.div_ceil(3) * 4
            && base64::engine::general_purpose::STANDARD
                .decode(&self.jpeg)
                .is_ok_and(|v| v.len() <= IMAGE_BYTES && v.starts_with(&[0xff, 0xd8, 0xff]))
    }
}

/// Stateful event limits matching the original chat/social contract. At most ten
/// timestamps are retained per peer. Outbound checks also preserve the 500 ms
/// minimum between messages; inbound bursts tolerate reliable-channel batching.
#[derive(Default)]
pub(crate) struct EventLimits {
    image: Option<std::time::Instant>,
    chat: std::collections::VecDeque<std::time::Instant>,
    cheers: Option<std::time::Instant>,
    gesture: Option<std::time::Instant>,
}
/// The classes whose talent trees the Codex holds, by the name the files and the server use.
pub const CODEX_CLASSES: [&str; 9] = [
    "warrior", "paladin", "hunter", "rogue", "priest", "shaman", "mage", "warlock", "druid",
];
/// The tavern gestures, beyond the raised mug (which keeps its own message so that older
/// applications still see it). Each travels as its short name.
pub const GESTURES: [&str; 13] = [
    "log", "dice", "clap", "toast", "fist", "tomato", "lute", "bell", "sleep", "horn", "coin", "die",
    "dice3",
];
/// The faces (1–6) of a dice gesture, one per die; empty for any other gesture.
pub fn dice_faces(kind: &str, value: u8) -> Vec<u8> {
    let count = match kind {
        "die" => 1,
        "dice" => 2,
        "dice3" => 3,
        _ => return vec![],
    };
    (0..count).rev().map(|i| value / 6u8.pow(i) % 6 + 1).collect()
}
/// Whether a received gesture is one we know, with a value that makes sense for it.
pub fn gesture_valid(kind: &str, value: u8) -> bool {
    GESTURES.contains(&kind)
        && match kind {
            "die" => value < 6,
            "dice" => value < 36,
            "dice3" => value < 216,
            "coin" => value < 2,
            _ => value == 0,
        }
}
impl EventLimits {
    pub(crate) fn accept(
        &mut self,
        message: &ClientMessage,
        now: std::time::Instant,
        outbound: bool,
    ) -> bool {
        use std::time::Duration;
        match message {
            ClientMessage::Image { image, text } => {
                if !image.valid()
                    || text.chars().count() > 1000
                    || self
                        .image
                        .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(5))
                {
                    return false;
                }
                self.image = Some(now);
                true
            }
            ClientMessage::Chat { .. } => {
                self.chat
                    .retain(|t| now.saturating_duration_since(*t) < Duration::from_secs(10));
                if self.chat.len() >= 10
                    || outbound
                        && self.chat.back().is_some_and(|t| {
                            now.saturating_duration_since(*t) < Duration::from_millis(500)
                        })
                {
                    return false;
                }
                self.chat.push_back(now);
                true
            }
            ClientMessage::Cheers => {
                if self
                    .cheers
                    .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(5))
                {
                    return false;
                }
                self.cheers = Some(now);
                true
            }
            ClientMessage::Gesture { .. } => {
                if self
                    .gesture
                    .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(3))
                {
                    return false;
                }
                self.gesture = Some(now);
                true
            }
            _ => true,
        }
    }
}

#[cfg(test)]
mod event_limit_tests {
    use super::*;
    use std::time::{Duration, Instant};
    #[test]
    fn image_rate_limits_and_wire_bounds() {
        use base64::Engine;
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::new(8, 8))
            .unwrap();
        let image = ChatImage {
            jpeg: base64::engine::general_purpose::STANDARD.encode(jpeg),
            width: 8,
            height: 8,
        };
        assert!(image.valid());
        let message = ClientMessage::Image {
            image: image.clone(),
            text: String::new(),
        };
        let mut limits = EventLimits::default();
        let now = Instant::now();
        assert!(limits.accept(&message, now, true));
        assert!(!limits.accept(&message, now + Duration::from_secs(4), true));
        assert!(limits.accept(&message, now + Duration::from_secs(5), true));
        let mut invalid = image;
        invalid.width = 1601;
        assert!(!invalid.valid());
        invalid.width = 8;
        invalid.jpeg = "A".repeat(IMAGE_BYTES * 2);
        assert!(!invalid.valid());
    }
    #[test]
    fn outbound_chat_interval_and_rolling_window() {
        let now = Instant::now();
        let mut limits = EventLimits::default();
        let chat = ClientMessage::Chat {
            text: "message".into(),
            loot: None,
        };
        assert!(limits.accept(&chat, now, true));
        assert!(!limits.accept(&chat, now + Duration::from_millis(499), true));
        for i in 1..10 {
            assert!(limits.accept(&chat, now + Duration::from_millis(i * 500), true));
        }
        assert!(!limits.accept(&chat, now + Duration::from_secs(5), true));
        assert!(limits.accept(&chat, now + Duration::from_secs(10), true));
        assert_eq!(limits.chat.len(), 10);
    }
    #[test]
    fn receive_bursts_and_cheers_are_bounded_independently() {
        let now = Instant::now();
        let mut limits = EventLimits::default();
        let chat = ClientMessage::Chat {
            text: "message".into(),
            loot: None,
        };
        for _ in 0..10 {
            assert!(limits.accept(&chat, now, false));
        }
        assert!(!limits.accept(&chat, now, false));
        assert!(limits.accept(&ClientMessage::Cheers, now, false));
        assert!(!limits.accept(
            &ClientMessage::Cheers,
            now + Duration::from_millis(4999),
            false
        ));
        assert!(limits.accept(&ClientMessage::Cheers, now + Duration::from_secs(5), false));
        assert!(limits.accept(&chat, now + Duration::from_secs(10), false));
    }
}

/// Guests may request YouTube IDs, never arbitrary files on the host's PC.
pub fn remote_song_source(source: &str) -> bool {
    source.strip_prefix("youtube:").is_some_and(|id| {
        id.len() == 11
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    })
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub room: String,
    pub race: String,
    pub class_name: String,
    pub mode: String,
    pub avatar: String,
    pub player_id: String,
    pub muted: bool,
    pub ready: bool,
    pub role: String,
    pub activity: String,
    pub entrance: String,
    pub character: Option<serde_json::Value>,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Aventurier".into(),
            room: "taverne".into(),
            race: "Orc".into(),
            class_name: "Guerrier".into(),
            mode: "normal".into(),
            avatar: String::new(),
            player_id: String::new(),
            muted: false,
            ready: false,
            role: String::new(),
            activity: String::new(),
            entrance: "door".into(),
            character: None,
        }
    }
}
impl Profile {
    pub fn validate(&self) -> bool {
        ["taverne", "donjon"].contains(&self.room.as_str())
            && ["door", "hero", "sneak", "toast", "none"].contains(&self.entrance.as_str())
            && !self.name.trim().is_empty()
            && !self.name.chars().any(char::is_control)
            && self.name.chars().count() <= 64
            && [
                &self.race,
                &self.class_name,
                &self.mode,
                &self.player_id,
                &self.role,
                &self.activity,
            ]
            .iter()
            .all(|s| s.len() <= 256)
            && self.avatar.len() <= 15_000
            && (self.avatar.is_empty()
                || self.avatar.starts_with("data:image/png;base64,")
                || self.avatar.starts_with("data:image/jpeg;base64,")
                || self.avatar.starts_with("data:image/webp;base64,")
                || [
                    "orc-warrior",
                    "orc-warlock",
                    "tauren-druid",
                    "undead-rogue",
                    "troll-hunter",
                    "eolide-shaman",
                ]
                .contains(&self.avatar.as_str()))
            && self
                .character
                .as_ref()
                .map_or(true, |v| v.to_string().len() <= 32_000)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Participant {
    pub id: String,
    pub profile: Profile,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub source: String,
    pub by: String,
    #[serde(default)]
    pub duration: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct JukeboxState {
    pub host: String,
    pub queue: Vec<Song>,
    pub current: Option<Song>,
    pub paused: bool,
    pub position_ms: u64,
    pub changed_at_ms: u64,
    pub revision: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Image {
        image: ChatImage,
        text: String,
    },
    Hello {
        version: u32,
        code: String,
        profile: Profile,
    },
    Profile {
        profile: Profile,
    },
    Chat {
        text: String,
        loot: Option<serde_json::Value>,
    },
    Cheers,
    /// A tavern gesture; `value` carries the draw for the dice (0–35) and the coin (0–1).
    Gesture {
        kind: String,
        #[serde(default)]
        value: u8,
    },
    Audio {
        samples: Vec<i16>,
        sequence: u64,
    },
    MusicAudio {
        samples: Vec<i16>,
        sequence: u64,
    },
    ClaimJukebox,
    ReleaseJukebox,
    AddSong {
        song: Song,
    },
    Jukebox {
        state: JukeboxState,
    },
    Ping,
    Leave,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    MediaHealth {
        participant: String,
        quality: String,
        reconnecting: bool,
    },
    Image {
        sender: String,
        name: String,
        image: ChatImage,
        text: String,
        at_ms: u64,
    },
    Welcome {
        identity: String,
        participants: Vec<Participant>,
        jukebox: JukeboxState,
    },
    Roster {
        participants: Vec<Participant>,
    },
    Chat {
        sender: String,
        name: String,
        text: String,
        loot: Option<serde_json::Value>,
        at_ms: u64,
    },
    Cheers {
        sender: String,
        name: String,
        at_ms: u64,
    },
    Gesture {
        sender: String,
        name: String,
        kind: String,
        value: u8,
        at_ms: u64,
    },
    Audio {
        sender: String,
        samples: Vec<i16>,
        sequence: u64,
    },
    MusicAudio {
        sender: String,
        samples: Vec<i16>,
        sequence: u64,
    },
    Jukebox {
        state: JukeboxState,
    },
    Error {
        message: String,
    },
    Pong,
    Disconnected {
        reason: String,
    },
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn frame<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let data = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    if data.len() > MAX_FRAME {
        return Err("Message trop volumineux".into());
    }
    let mut out = Vec::with_capacity(data.len() + 4);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend(data);
    Ok(out)
}
pub fn extract<T: serde::de::DeserializeOwned>(buffer: &mut Vec<u8>) -> Result<Option<T>, String> {
    if buffer.len() < 4 {
        return Ok(None);
    }
    let n = u32::from_be_bytes(buffer[..4].try_into().unwrap()) as usize;
    if n == 0 || n > MAX_FRAME {
        return Err("Taille de message invalide".into());
    }
    if buffer.len() < n + 4 {
        return Ok(None);
    }
    let message =
        serde_json::from_slice(&buffer[4..n + 4]).map_err(|_| "Message invalide".to_owned())?;
    buffer.drain(..n + 4);
    Ok(Some(message))
}
