//! Bounded, native client data. The room password deliberately never enters this file.
#[path = "shared_adventures.rs"]
pub mod shared_adventures;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const RACES: &[&str] = &[
    "Orc",
    "Tauren",
    "Mort-vivant",
    "Gnome",
    "Humain",
    "Nain",
    "Troll",
    "Elfe de la nuit",
    "Éolide",
];
pub const CLASSES: &[&str] = &[
    "Guerrier",
    "Chaman",
    "Mage",
    "Démoniste",
    "Prêtre",
    "Voleur",
    "Chasseur",
    "Druide",
    "Paladin",
];
pub const ROLES: &[&str] = &["", "Tank", "Soigneur", "DPS", "Flexible"];
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}
pub fn clean_text(input: &str, max: usize) -> String {
    input
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}
/// Gain de la musique à la première ouverture : 25 % sur la réglette (0,25 au cube).
pub const MUSIC_VOLUME_DEFAULT: f32 = 0.015625;

fn clamp(value: f32, default: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, max)
    } else {
        default
    }
}

/// Windows virtual keys: independent of the keyboard layout and egui focus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicShortcut {
    pub enabled: bool,
    pub hold: bool,
    pub key: u16,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The key is only observed, never reserved: the game still receives it. Required for
    /// mouse buttons, and what allows a single key without Ctrl or Alt.
    pub passthrough: bool,
}
impl Default for MicShortcut {
    fn default() -> Self {
        Self {
            enabled: true,
            hold: false,
            key: b'M' as u16,
            ctrl: true,
            alt: false,
            shift: true,
            passthrough: false,
        }
    }
}
impl MicShortcut {
    pub fn keys() -> impl Iterator<Item = u16> {
        (b'A' as u16..=b'Z' as u16)
            .chain(b'0' as u16..=b'9' as u16)
            .chain(0x70..=0x7a) // F1–F11; Windows reserves F12 for debuggers.
            .chain(0x7c..=0x87) // F13–F24
            .chain([0x13, 0x91, 0x2d, 0x2e])
            .chain(Self::MOUSE)
    }
    /// Middle button and the two side buttons. Left and right clicks are never offered.
    pub const MOUSE: [u16; 3] = [0x04, 0x05, 0x06];
    pub fn is_mouse(&self) -> bool {
        Self::MOUSE.contains(&self.key)
    }
    /// True when the combination is held, given a "is this virtual key down" probe. Modifiers
    /// must match exactly, so that Ctrl+V never counts as V alone.
    pub fn held(&self, down: impl Fn(u16) -> bool) -> bool {
        down(self.key)
            && down(0x11) == self.ctrl
            && down(0x12) == self.alt
            && down(0x10) == self.shift
    }
    pub fn key_label(&self) -> String {
        match self.key {
            0x30..=0x39 | 0x41..=0x5a => char::from_u32(self.key as u32).unwrap().to_string(),
            0x70..=0x87 => format!("F{}", self.key - 0x6f),
            0x13 => "Pause".into(),
            0x91 => "Arrêt défil.".into(),
            0x2d => "Inser".into(),
            0x2e => "Suppr".into(),
            0x04 => "Souris : bouton du milieu".into(),
            0x05 => "Souris : bouton latéral 1".into(),
            0x06 => "Souris : bouton latéral 2".into(),
            _ => "Choisir une touche".into(),
        }
    }
    pub fn label(&self) -> String {
        if !self.enabled {
            return "Désactivé".into();
        }
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Maj".to_string());
        }
        parts.push(self.key_label());
        parts.join(" + ")
    }
    pub fn validate(&self) -> Result<(), String> {
        if !Self::keys().any(|key| key == self.key) {
            return Err("Choisissez une touche dans la liste.".into());
        }
        if self.enabled && self.is_mouse() && !self.passthrough {
            return Err("Un bouton de souris demande l’option « Laisser la touche au jeu ».".into());
        }
        if self.enabled
            && !self.passthrough
            && matches!(self.key, 0x30..=0x39 | 0x41..=0x5a)
            && !self.ctrl
            && !self.alt
        {
            return Err("Ajoutez Ctrl ou Alt pour une lettre ou un chiffre, choisissez une touche F1 à F11, ou cochez « Laisser la touche au jeu ».".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MicPreset {
    pub gain: f32,
    pub denoise: bool,
    pub gate: bool,
    pub sensitivity: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub server: String,
    pub unified_api: bool,
    pub player_id: String,
    pub character_api: String,
    pub music_api: String,
    pub local_music_folder: String,
    pub update_manifest: String,
    pub update_public_key: String,
    pub room: String,
    pub name: String,
    pub race: String,
    pub class_name: String,
    pub avatar: String,
    pub input_device: String,
    pub output_device: String,
    pub mic_shortcut: MicShortcut,
    pub voice_mode: String,
    pub intensity: f32,
    pub sensitivity: f32,
    pub denoise: bool,
    pub speech_gate: bool,
    pub microphone_gain: f32,
    pub mic_presets: BTreeMap<String, MicPreset>,
    pub music_ducking: bool,
    pub audio_recovery: bool,
    pub master_volume: f32,
    pub music_volume: f32,
    pub monitor_volume: f32,
    pub ambience_volume: f32,
    pub movement_volume: f32,
    pub cheers_volume: f32,
    pub ambience_enabled: bool,
    pub movement_enabled: bool,
    pub cheers_enabled: bool,
    /// Show and hear the other tavern gestures (log in the fire, dice, applause…).
    pub gestures_enabled: bool,
    pub entrance: String,
    pub auto_connect: bool,
    pub remote_volumes: BTreeMap<String, f32>,
    pub reduced_motion: bool,
    pub character_sort: String,
    /// "auto" follows the calendar, "off" shows none, otherwise the name of a skin.
    pub season_skin: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            unified_api: true,
            server: option_env!("TAVERNE_NATIVE_DEFAULT_SERVER")
                .unwrap_or("tcp://127.0.0.1:8790")
                .into(),
            player_id: uuid::Uuid::new_v4().to_string(),
            character_api: "http://127.0.0.1:8791".into(),
            music_api: "http://127.0.0.1:8791".into(),
            local_music_folder: String::new(),
            update_manifest: option_env!("TAVERNE_NATIVE_UPDATE_URL")
                .unwrap_or("")
                .into(),
            update_public_key: option_env!("TAVERNE_NATIVE_UPDATE_PUBLIC_KEY")
                .unwrap_or("")
                .into(),
            room: "taverne".into(),
            name: "Aventurier".into(),
            race: "Orc".into(),
            class_name: "Guerrier".into(),
            avatar: String::new(),
            input_device: String::new(),
            output_device: String::new(),
            mic_shortcut: MicShortcut::default(),
            voice_mode: "normal".into(),
            intensity: 0.7,
            sensitivity: 0.5,
            denoise: true,
            speech_gate: true,
            microphone_gain: 1.0,
            mic_presets: BTreeMap::new(),
            music_ducking: true,
            audio_recovery: true,
            master_volume: 1.0,
            music_volume: MUSIC_VOLUME_DEFAULT,
            monitor_volume: 0.4,
            ambience_volume: 0.2,
            movement_volume: 0.5,
            cheers_volume: 0.5,
            ambience_enabled: false,
            movement_enabled: true,
            cheers_enabled: true,
            gestures_enabled: true,
            entrance: "door".into(),
            auto_connect: false,
            remote_volumes: BTreeMap::new(),
            reduced_motion: false,
            character_sort: "main".into(),
            season_skin: "auto".into(),
        }
    }
}
impl Settings {
    /// Keep the saved value as a linear gain for compatibility. Only the UI
    /// scale changes: low listening levels get more room on the slider.
    pub fn music_volume_percent(&self) -> f64 {
        (clamp(self.music_volume, MUSIC_VOLUME_DEFAULT, 1.0) as f64).cbrt() * 100.0
    }
    pub fn set_music_volume_percent(&mut self, percent: f64) {
        if percent.is_finite() {
            self.music_volume = (percent.clamp(0.0, 100.0) / 100.0).powi(3) as f32;
        }
    }
    pub fn sanitize(&mut self) {
        if self.mic_shortcut.validate().is_err() {
            self.mic_shortcut = MicShortcut::default();
        }
        if !["door", "hero", "sneak", "toast", "none"].contains(&self.entrance.as_str()) {
            self.entrance = "door".into();
        }
        self.name = clean_text(&self.name, 32);
        if self.name.is_empty() {
            self.name = "Aventurier".into()
        }
        self.server = clean_text(&self.server, 512);
        if uuid::Uuid::parse_str(&self.player_id)
            .ok()
            .is_none_or(|id| id.get_version_num() != 4)
        {
            self.player_id = uuid::Uuid::new_v4().to_string();
        }
        self.character_api = clean_text(&self.character_api, 512);
        self.music_api = clean_text(&self.music_api, 512);
        self.local_music_folder = clean_text(&self.local_music_folder, 4096);
        self.update_manifest = clean_text(&self.update_manifest, 512);
        self.update_public_key = clean_text(&self.update_public_key, 128);
        if !["taverne", "donjon"].contains(&self.room.as_str()) {
            self.room = "taverne".into()
        }
        if !RACES.contains(&self.race.as_str()) {
            self.race = "Orc".into()
        }
        if !CLASSES.contains(&self.class_name.as_str()) {
            self.class_name = "Guerrier".into()
        }
        if !["normal", "immersive", "comic"].contains(&self.voice_mode.as_str()) {
            self.voice_mode = "normal".into()
        }
        self.intensity = clamp(self.intensity, 0.7, 1.0);
        self.sensitivity = clamp(self.sensitivity, 0.5, 1.0);
        self.microphone_gain = clamp(self.microphone_gain, 1.0, 2.0);
        self.mic_presets.retain(|name, p| {
            name.len() <= 512
                && p.gain.is_finite()
                && (0.0..=2.0).contains(&p.gain)
                && p.sensitivity.is_finite()
                && (0.0..=1.0).contains(&p.sensitivity)
        });
        while self.mic_presets.len() > 32 {
            self.mic_presets.pop_last();
        }
        self.master_volume = clamp(self.master_volume, 1.0, 1.0);
        self.music_volume = clamp(self.music_volume, MUSIC_VOLUME_DEFAULT, 1.0);
        self.monitor_volume = clamp(self.monitor_volume, 0.4, 1.0);
        self.ambience_volume = clamp(self.ambience_volume, 0.2, 1.0);
        self.movement_volume = clamp(self.movement_volume, 0.5, 1.0);
        self.cheers_volume = clamp(self.cheers_volume, 0.5, 1.0);
        self.remote_volumes = self
            .remote_volumes
            .iter()
            .filter(|(k, v)| k.len() <= 160 && v.is_finite())
            .take(120)
            .map(|(k, v)| (k.clone(), v.clamp(0.0, 10.0)))
            .collect();
        if self.avatar.len() > 15000 {
            self.avatar.clear()
        }
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut value: Self = read_json(path, 512_000)?;
        value.sanitize();
        Ok(value)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut value = self.clone();
        value.sanitize();
        write_json(path, &value)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Item {
    pub id: Option<u64>,
    pub name: String,
    pub slot: String,
    pub quality: String,
    pub level: Option<u32>,
    pub icon: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Card {
    pub id: u64,
    pub name: String,
    pub surname: String,
    pub level: u32,
    pub race: String,
    pub class_name: String,
    pub faction: String,
    pub guild: String,
    pub ruleset_id: Option<u64>,
    pub region: String,
    pub avatar: String,
    pub portrait: String,
    pub retrieved_at: Option<String>,
    pub equipment: Vec<Item>,
}
impl Card {
    pub fn display_name(&self) -> String {
        format!("{} {}", self.name, self.surname).trim().into()
    }
    pub fn sanitize(&mut self) -> bool {
        self.name = clean_text(&self.name, 40);
        self.surname = clean_text(&self.surname, 40);
        self.race = clean_text(&self.race, 64);
        self.class_name = clean_text(&self.class_name, 64);
        self.guild = clean_text(&self.guild, 64);
        self.faction = clean_text(&self.faction, 64);
        self.region = "eu".into();
        self.avatar = safe_image(&self.avatar);
        self.portrait = safe_image(&self.portrait);
        self.retrieved_at = self.retrieved_at.as_ref().map(|s| clean_text(s, 64));
        self.equipment.truncate(30);
        for item in &mut self.equipment {
            item.name = clean_text(&item.name, 80);
            item.slot = clean_text(&item.slot, 40);
            item.quality = clean_text(&item.quality, 24);
            item.icon = safe_image(&item.icon)
        }
        self.id > 0 && self.id < 1_000_000_000 && !self.name.is_empty() && self.level < 1000
    }
}
pub fn safe_image(value: &str) -> String {
    if value.len() > 512 {
        return String::new();
    }
    let Ok(url) = reqwest::Url::parse(value) else {
        return String::new();
    };
    let host = url.host_str().unwrap_or("");
    if url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && (host == "render.worldofwarcraft.com"
            || host.ends_with(".blizzard.com")
            || host.ends_with(".battle.net"))
    {
        value.into()
    } else {
        String::new()
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MainCharacter {
    pub id: u64,
    pub name: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Character {
    pub card: Option<Card>,
    pub role: String,
    pub goal: String,
    pub main: Option<MainCharacter>,
    pub adventures: Vec<shared_adventures::SharedAdventure>,
    #[serde(skip)]
    pub ready: bool,
}
impl Character {
    pub fn wire_value(&self) -> Option<Value> {
        let mut character = self.clone();
        character.sanitize();
        let mut bytes = serde_json::to_vec(&character).ok()?.len();
        while bytes > 32_000 {
            if let Some(a) = character
                .adventures
                .iter_mut()
                .rev()
                .find(|a| !a.quests.is_empty())
            {
                let item = a.quests.pop()?;
                bytes -= serde_json::to_vec(&item).ok()?.len() + usize::from(!a.quests.is_empty());
            } else if let Some(card) = character.card.as_mut().filter(|c| !c.equipment.is_empty()) {
                let item = card.equipment.pop()?;
                bytes -=
                    serde_json::to_vec(&item).ok()?.len() + usize::from(!card.equipment.is_empty());
            } else if let Some(a) = character
                .adventures
                .iter_mut()
                .rev()
                .find(|a| !a.equipment.is_empty())
            {
                let item = a.equipment.pop()?;
                bytes -=
                    serde_json::to_vec(&item).ok()?.len() + usize::from(!a.equipment.is_empty());
            } else {
                return None;
            }
        }
        serde_json::to_value(character).ok()
    }
    pub fn sanitize(&mut self) {
        self.adventures =
            shared_adventures::bounded_adventures(std::mem::take(&mut self.adventures));
        if let Some(card) = &mut self.card {
            if !card.sanitize() {
                self.card = None
            }
        }
        if !ROLES.contains(&self.role.as_str()) {
            self.role.clear()
        }
        self.goal = clean_text(&self.goal, 80);
        if let Some(main) = &mut self.main {
            main.name = clean_text(&main.name, 81);
            if main.id == 0 {
                self.main = None
            }
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Roster {
    pub characters: Vec<Card>,
    pub selected_id: Option<u64>,
    pub main_id: Option<u64>,
}
impl Roster {
    pub fn add(&mut self, mut card: Card) -> Result<(), String> {
        if !card.sanitize() {
            return Err("Fiche invalide".into());
        }
        let id = card.id;
        if let Some(old) = self.characters.iter_mut().find(|c| c.id == id) {
            *old = card
        } else {
            if self.characters.len() >= 60 {
                return Err("60 personnages maximum".into());
            }
            self.characters.push(card)
        }
        if self.main_id.is_none() {
            self.main_id = Some(id)
        }
        self.selected_id = Some(id);
        Ok(())
    }
    pub fn selected(&self) -> Option<&Card> {
        self.characters
            .iter()
            .find(|c| Some(c.id) == self.selected_id)
    }
    pub fn select(&mut self, id: u64) -> bool {
        if self.characters.iter().any(|c| c.id == id) {
            self.selected_id = Some(id);
            true
        } else {
            false
        }
    }
    pub fn set_main(&mut self, id: u64) -> bool {
        if self.characters.iter().any(|c| c.id == id) {
            self.main_id = Some(id);
            true
        } else {
            false
        }
    }
    pub fn remove(&mut self, id: u64) {
        self.characters.retain(|c| c.id != id);
        if self.selected_id == Some(id) {
            self.selected_id = None
        }
        if self.main_id == Some(id) {
            self.main_id = self.characters.first().map(|c| c.id)
        }
    }
    pub fn search(&self, query: &str, sort: &str) -> Vec<&Card> {
        let tokens: Vec<_> = normalize_search(query)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let mut cards: Vec<_> = self
            .characters
            .iter()
            .filter(|c| {
                let haystack =
                    normalize_search(&format!("{} {} {}", c.display_name(), c.race, c.class_name));
                tokens.iter().all(|t| haystack.contains(t))
            })
            .collect();
        cards.sort_by(|a, b| match sort {
            "level" => b
                .level
                .cmp(&a.level)
                .then_with(|| a.display_name().cmp(&b.display_name())),
            "name" => a.display_name().cmp(&b.display_name()),
            _ => ((Some(a.id) != self.main_id), a.display_name())
                .cmp(&((Some(b.id) != self.main_id), b.display_name())),
        });
        cards
    }
    pub fn character(&self, role: &str, goal: &str) -> Character {
        Character {
            card: self.selected().cloned(),
            role: role.into(),
            goal: goal.into(),
            main: self
                .characters
                .iter()
                .find(|c| Some(c.id) == self.main_id && Some(c.id) != self.selected_id)
                .map(|c| MainCharacter {
                    id: c.id,
                    name: c.display_name(),
                }),
            ready: false,
            adventures: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Companion {
    pub character: Character,
    pub name: String,
    pub avatar: String,
    pub favorite: bool,
    pub last_seen: Option<u64>,
    pub saved_at: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionBook {
    pub entries: Vec<Companion>,
    #[serde(skip)]
    pub live: BTreeSet<u64>,
}
impl CompanionBook {
    pub fn add(&mut self, card: Card) -> Result<(), String> {
        let mut card = card;
        if !card.sanitize() {
            return Err("Fiche invalide".into());
        }
        let id = card.id;
        if let Some(old) = self
            .entries
            .iter_mut()
            .find(|e| e.character.card.as_ref().is_some_and(|c| c.id == id))
        {
            old.character.card = Some(card)
        } else {
            self.entries.push(Companion {
                name: card.display_name(),
                character: Character {
                    card: Some(card),
                    ..Default::default()
                },
                saved_at: now_ms(),
                ..Default::default()
            })
        }
        self.trim();
        Ok(())
    }
    pub fn observe(&mut self, people: &[(String, Character)]) {
        self.live.clear();
        for (name, character) in people {
            let Some(card) = &character.card else {
                continue;
            };
            if self.add(card.clone()).is_err() {
                continue;
            }
            self.live.insert(card.id);
            if let Some(entry) = self
                .entries
                .iter_mut()
                .find(|e| e.character.card.as_ref().is_some_and(|c| c.id == card.id))
            {
                entry.name = clean_text(name, 64);
                entry.character = character.clone();
                entry.character.sanitize();
                entry.character.ready = false;
                entry.last_seen = Some(now_ms());
            }
        }
        self.trim()
    }
    pub fn favorite(&mut self, id: u64) {
        if let Some(e) = self
            .entries
            .iter_mut()
            .find(|e| e.character.card.as_ref().is_some_and(|c| c.id == id))
        {
            e.favorite = !e.favorite
        }
    }
    pub fn forget(&mut self, id: u64) -> bool {
        if self.live.contains(&id) {
            return false;
        }
        self.entries
            .retain(|e| !e.character.card.as_ref().is_some_and(|c| c.id == id));
        true
    }
    pub fn search(&self, query: &str) -> Vec<&Companion> {
        let needle = normalize_search(query);
        let mut items: Vec<_> = self
            .entries
            .iter()
            .filter(|e| {
                normalize_search(&format!(
                    "{} {} {}",
                    e.name,
                    e.character
                        .card
                        .as_ref()
                        .map(|c| format!("{} {} {}", c.display_name(), c.race, c.class_name))
                        .unwrap_or_default(),
                    e.character
                        .main
                        .as_ref()
                        .map(|m| m.name.as_str())
                        .unwrap_or("")
                ))
                .contains(&needle)
            })
            .collect();
        items.sort_by_key(|e| {
            (
                !self
                    .live
                    .contains(&e.character.card.as_ref().map(|c| c.id).unwrap_or(0)),
                !e.favorite,
                e.name.to_lowercase(),
            )
        });
        items
    }
    pub fn trim(&mut self) {
        self.entries.sort_by_key(|e| {
            (
                !e.favorite,
                std::cmp::Reverse(e.last_seen.unwrap_or(e.saved_at)),
            )
        });
        self.entries.truncate(60);
        for e in &mut self.entries {
            e.character.ready = false
        }
    }
}
pub fn normalize_search(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            _ => c,
        })
        .collect()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<crate::protocol::ChatImage>,
    pub room: String,
    pub kind: String,
    pub at: u64,
    pub name: String,
    pub text: String,
    pub loot: Option<Item>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatHistory {
    pub entries: Vec<ChatEntry>,
}
impl ChatHistory {
    pub fn add(&mut self, mut entry: ChatEntry) -> bool {
        if !["taverne", "donjon"].contains(&entry.room.as_str())
            || !["message", "image", "loot", "join", "leave", "cheers"]
                .contains(&entry.kind.as_str())
        {
            return false;
        }
        entry.name = clean_text(&entry.name, 80);
        entry.text = entry
            .text
            .lines()
            .map(|s| clean_text(s, 1000))
            .collect::<Vec<_>>()
            .join("\n")
            .chars()
            .take(1000)
            .collect();
        if entry.name.is_empty()
            || (entry.kind == "image" && !entry.image.as_ref().is_some_and(|image| image.valid()))
            || (entry.kind == "message" && entry.text.is_empty())
            || (entry.kind == "loot" && entry.loot.is_none())
        {
            return false;
        }
        self.entries.push(entry);
        self.trim();
        true
    }
    pub fn trim(&mut self) {
        // Keep at most eight compressed attachments across both rooms (under 2 MB).
        let mut remaining = 8usize;
        for entry in self.entries.iter_mut().rev() {
            if entry.image.is_some() {
                if remaining == 0 || !entry.image.as_ref().is_some_and(|image| image.valid()) {
                    entry.image = None;
                    entry.kind = "message".into();
                    entry.text = "Image retirée de l’historique local.".into();
                } else {
                    remaining -= 1;
                }
            }
        }
        for room in ["taverne", "donjon"] {
            let count = self.entries.iter().filter(|e| e.room == room).count();
            let mut discard = count.saturating_sub(200);
            self.entries.retain(|e| {
                if e.room == room && discard > 0 {
                    discard -= 1;
                    false
                } else {
                    true
                }
            })
        }
    }
    pub fn clear(&mut self, room: &str) {
        self.entries.retain(|e| e.room != room)
    }
    pub fn list<'a>(&'a self, room: &str, query: &str, kind: &str) -> Vec<&'a ChatEntry> {
        let needle = normalize_search(query);
        self.entries
            .iter()
            .filter(|e| {
                e.room == room
                    && (kind == "all" || kind == e.kind)
                    && normalize_search(&format!(
                        "{} {} {}",
                        e.name,
                        e.text,
                        e.loot.as_ref().map(|l| l.name.as_str()).unwrap_or("")
                    ))
                    .contains(&needle)
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtrasCache {
    pub entries: Vec<(String, Value)>,
    #[serde(skip)]
    revision: u64,
}
impl ExtrasCache {
    /// In-process generation: large catalogue views rebuild only after a write.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn key(card: &Card, section: &str, id: Option<u64>) -> String {
        match section {
            "recipe" | "achievement" => format!("{}:{}", section, id.unwrap_or(0)),
            _ => format!("eu:{}:{}", card.id, section),
        }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }
    pub fn put(&mut self, key: String, value: Value) -> Result<(), String> {
        if key.len() > 160
            || serde_json::to_vec(&value).map_err(|e| e.to_string())?.len() > 1_200_000
        {
            return Err("Rubrique trop volumineuse".into());
        }
        if self.get(&key) == Some(&value) {
            return Ok(());
        }
        self.entries.retain(|(k, _)| k != &key);
        self.entries.push((key, value));
        while self.entries.len() > 100
            || serde_json::to_vec(&self.entries)
                .map_err(|e| e.to_string())?
                .len()
                > 1_200_000
        {
            self.entries.remove(0);
        }
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppData {
    pub settings: Settings,
    pub roster: Roster,
    pub character: Character,
    pub companions: CompanionBook,
    pub chat: ChatHistory,
    pub extras: ExtrasCache,
}
impl AppData {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut data: Self = read_json(path, 6_000_000)?;
        data.settings.sanitize();
        data.character.sanitize();
        data.character.ready = false;
        data.roster.characters.retain_mut(Card::sanitize);
        data.roster.characters.truncate(60);
        data.companions.entries.retain_mut(|e| {
            e.character.sanitize();
            e.character.card.is_some()
        });
        data.companions.trim();
        data.chat.trim();
        data.extras.entries.truncate(100);
        Ok(data)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        write_json(path, self)
    }
}
pub fn is_test_installation() -> bool {
    std::env::var_os("TAVERNE_NATIVE_TEST_CHANNEL").is_some_and(|value| value == "1")
        || std::env::current_exe()
            .ok()
            .and_then(|path| {
                path.parent()
                    .map(|parent| parent.join("aventures-test.installation"))
            })
            .is_some_and(|path| path.is_file())
}
pub fn data_dir() -> PathBuf {
    std::env::var_os("TAVERNE_NATIVE_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .or_else(|| std::env::var_os("XDG_DATA_HOME"))
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
                .join(if is_test_installation() {
                    "LaTaverneNative-AddonPrototype"
                } else {
                    "LaTaverneNative"
                })
        })
}
fn read_json<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> Result<T, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > limit {
        return Err("Fichier de préférences trop volumineux".into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| format!("Préférences illisibles : {e}"))
}
pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?
        }
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    write_bytes(path, &bytes)
}
/// Atomic write: a complete neighbour file first, then a rename over the target.
pub(crate) fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?
        }
    }
    let temporary = path.with_extension("json.pending");
    let mut file = fs::File::create(&temporary).map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
    drop(file);
    fs::rename(&temporary, path).map_err(|e| e.to_string())
}

#[derive(Clone, Debug)]
pub struct CraftRow {
    pub id: u64,
    pub name: String,
    pub crafters: Vec<String>,
    pub professions: Vec<String>,
}
/// Only a character's learned recipes prove ownership. Definitions alone do not.
pub fn craft_catalog(
    book: &CompanionBook,
    roster: &Roster,
    cache: &ExtrasCache,
    query: &str,
) -> Vec<CraftRow> {
    let mut cards: BTreeMap<u64, &Card> = roster.characters.iter().map(|c| (c.id, c)).collect();
    for e in &book.entries {
        if let Some(c) = &e.character.card {
            cards.insert(c.id, c);
        }
    }
    let mut rows: BTreeMap<u64, CraftRow> = BTreeMap::new();
    for card in cards.values() {
        let Some(saved) = cache.get(&ExtrasCache::key(card, "professions", None)) else {
            continue;
        };
        let Some(profs) = saved["data"]["professions"].as_array() else {
            continue;
        };
        for prof in profs {
            let Some(tiers) = prof["tiers"].as_array() else {
                continue;
            };
            for tier in tiers {
                let Some(recipes) = tier["recipes"].as_array() else {
                    continue;
                };
                for recipe in recipes {
                    let Some(id) = recipe["id"].as_u64().filter(|id| *id > 0) else {
                        continue;
                    };
                    let row = rows.entry(id).or_insert_with(|| CraftRow {
                        id,
                        name: recipe["name"].as_str().unwrap_or("Recette").into(),
                        crafters: vec![],
                        professions: vec![],
                    });
                    let owner = card.display_name();
                    if !row.crafters.contains(&owner) {
                        row.crafters.push(owner)
                    }
                    let skill = prof["name"].as_str().unwrap_or("Métier").to_string();
                    if !row.professions.contains(&skill) {
                        row.professions.push(skill)
                    }
                }
            }
        }
    }
    let tokens: Vec<_> = normalize_search(query)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut result: Vec<_> = rows
        .into_values()
        .filter(|r| {
            let haystack = normalize_search(&format!(
                "{} {} {} {}",
                r.id,
                r.name,
                r.crafters.join(" "),
                r.professions.join(" ")
            ));
            tokens.iter().all(|t| haystack.contains(t))
        })
        .collect();
    result.sort_by_key(|r| normalize_search(&r.name));
    result
}
pub fn ingredient_list(recipe: &Value, count: u32) -> String {
    let count = count.clamp(1, 99) as u64;
    let mut lines = vec![format!(
        "Composants pour {count} fabrication(s) de {} :",
        recipe["name"].as_str().unwrap_or("cette recette")
    )];
    if let Some(reagents) = recipe["reagents"].as_array() {
        for item in reagents.iter().take(100) {
            lines.push(format!(
                "• {} × {}",
                item["quantity"]
                    .as_u64()
                    .and_then(|n| n.checked_mul(count))
                    .map(|n| n.to_string())
                    .unwrap_or("?".into()),
                clean_text(item["name"].as_str().unwrap_or("Composant"), 300)
            ))
        }
    }
    lines.push("À confirmer avec l’artisan ; les stocks ne sont pas connus.".into());
    lines.join("\n")
}

pub fn wowhead_item_url(id: u64) -> Option<String> {
    (id > 0 && id < 1_000_000_000).then(|| format!("https://www.wowhead.com/forever/fr/item={id}"))
}
pub fn wowhead_achievement_url(id: u64) -> Option<String> {
    (id > 0 && id < 1_000_000_000)
        .then(|| format!("https://www.wowhead.com/forever/fr/achievement={id}"))
}
pub fn parse_loot(input: &str) -> Result<Item, String> {
    let input = clean_text(input, 2000);
    if input.is_empty() {
        return Err("Indique le nom ou le lien de l’objet".into());
    }
    if let Some(start) = input.find("|Hitem:") {
        let rest = &input[start + 7..];
        let digits = rest
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>();
        let id = digits
            .parse::<u64>()
            .map_err(|_| "Identifiant objet invalide")?;
        if wowhead_item_url(id).is_none() {
            return Err("Identifiant objet invalide".into());
        }
        let name = rest
            .split_once("|h[")
            .and_then(|(_, s)| s.split_once("]|h"))
            .map(|(s, _)| s)
            .ok_or("Lien WoW incomplet")?;
        let quality = if input.starts_with("|c") {
            match input.get(2..10).unwrap_or("").to_ascii_lowercase().as_str() {
                "ff9d9d9d" => "Mauvais",
                "ffffffff" => "Commun",
                "ff1eff00" => "Inhabituel",
                "ff0070dd" => "Rare",
                "ffa335ee" => "Épique",
                "ffff8000" => "Légendaire",
                "ffe6cc80" => "Héritage",
                _ => "",
            }
        } else {
            ""
        };
        return Ok(Item {
            id: Some(id),
            name: clean_text(name, 120),
            quality: quality.into(),
            ..Default::default()
        });
    }
    if input.starts_with("http:") || input.starts_with("https:") {
        let url = reqwest::Url::parse(&input).map_err(|_| "Lien Wowhead invalide")?;
        if url.scheme() != "https"
            || !matches!(url.host_str(), Some("wowhead.com" | "www.wowhead.com"))
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Lien Wowhead HTTPS requis".into());
        }
        let id = url
            .path_segments()
            .into_iter()
            .flatten()
            .find_map(|s| s.strip_prefix("item=").and_then(|s| s.parse::<u64>().ok()))
            .or_else(|| {
                url.query_pairs()
                    .find(|(k, _)| k == "item")
                    .and_then(|(_, v)| v.parse().ok())
            })
            .filter(|id| wowhead_item_url(*id).is_some())
            .ok_or("Lien d’objet Wowhead requis")?;
        return Ok(Item {
            id: Some(id),
            name: format!("Objet #{id}"),
            ..Default::default()
        });
    }
    if input.contains("|H") || input.contains("|c") || input.contains("|h") {
        return Err("Lien WoW incomplet".into());
    }
    Ok(Item {
        name: clean_text(&input, 120),
        ..Default::default()
    })
}
pub fn craft_request(recipe: &Value, count: u32, crafter: &str) -> String {
    format!(
        "Bonjour {}, pourrais-tu fabriquer {} × {} ?\n{}",
        clean_text(crafter, 120),
        count.clamp(1, 99),
        clean_text(recipe["name"].as_str().unwrap_or("cet objet"), 300),
        ingredient_list(recipe, count)
    )
}
pub fn output_quantity(recipe: &Value, count: u32) -> String {
    let count = count.clamp(1, 99) as u64;
    let value = |key: &str| {
        recipe["quantity"][key]
            .as_u64()
            .and_then(|n| n.checked_mul(count))
    };
    match (value("value"), value("minimum"), value("maximum")) {
        (Some(n), _, _) => n.to_string(),
        (_, Some(a), Some(b)) if a == b => a.to_string(),
        (_, Some(a), Some(b)) => format!("{a} à {b}"),
        (_, Some(a), _) => format!("au moins {a}"),
        (_, _, Some(b)) => format!("jusqu’à {b}"),
        _ => "non indiquée".into(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct AchievementProgress {
    pub completed_criteria: usize,
    pub started: bool,
    pub known: bool,
}
pub fn achievement_progress(item: &Value) -> AchievementProgress {
    fn visit(node: &Value, result: &mut AchievementProgress) {
        let completed = node["completed"].as_bool().unwrap_or(false);
        let amount = node["amount"].as_f64();
        result.known |= amount.is_some() || completed;
        result.started |= completed || amount.is_some_and(|n| n > 0.0);
        if let Some(children) = node["children"].as_array().filter(|v| !v.is_empty()) {
            for child in children {
                visit(child, result)
            }
        } else if completed {
            result.completed_criteria += 1
        }
    }
    let mut result = AchievementProgress::default();
    visit(&item["criteria"], &mut result);
    result
}
pub fn select_achievements<'a>(
    items: &'a [Value],
    query: &str,
    filter: &str,
    sort: &str,
) -> Vec<&'a Value> {
    let tokens: Vec<_> = normalize_search(query)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let completed = |item: &Value| item["completed"].as_bool().unwrap_or(false);
    let mut rows: Vec<_> = items
        .iter()
        .filter(|item| {
            let haystack = normalize_search(&format!(
                "{} {} {}",
                item["name"].as_str().unwrap_or(""),
                item["id"],
                item["category"]["name"].as_str().unwrap_or("")
            ));
            tokens.iter().all(|t| haystack.contains(t))
                && match filter {
                    "done" => completed(item),
                    "progress" => !completed(item),
                    _ => true,
                }
        })
        .collect();
    rows.sort_by(|a, b| {
        let by_name = || {
            normalize_search(a["name"].as_str().unwrap_or(""))
                .cmp(&normalize_search(b["name"].as_str().unwrap_or("")))
        };
        match sort {
            "name" => by_name(),
            "recent" => completed(b)
                .cmp(&completed(a))
                .then_with(|| {
                    b["completedAt"]
                        .as_u64()
                        .unwrap_or(0)
                        .cmp(&a["completedAt"].as_u64().unwrap_or(0))
                })
                .then_with(by_name),
            "progress" => completed(a)
                .cmp(&completed(b))
                .then_with(|| {
                    achievement_progress(b)
                        .completed_criteria
                        .cmp(&achievement_progress(a).completed_criteria)
                })
                .then_with(by_name),
            _ => completed(a).cmp(&completed(b)).then_with(by_name),
        }
    });
    rows
}

#[cfg(test)]
mod tests {
    #[test]
    fn catalogue_generation_changes_only_for_accepted_different_data() {
        let mut cache = ExtrasCache::default();
        assert_eq!(cache.revision(), 0);
        cache
            .put("recipe:1".into(), serde_json::json!({"id":1}))
            .unwrap();
        let first = cache.revision();
        cache
            .put("recipe:1".into(), serde_json::json!({"id":1}))
            .unwrap();
        assert_eq!(cache.revision(), first);
        assert!(cache.put("x".repeat(161), serde_json::json!({})).is_err());
        assert_eq!(cache.revision(), first);
        cache
            .put(
                "recipe:1".into(),
                serde_json::json!({"id":1,"name":"Nouvelle recette"}),
            )
            .unwrap();
        assert!(cache.revision() > first);
        let persisted = serde_json::to_value(&cache).unwrap();
        assert!(persisted.get("revision").is_none());
    }
    #[test]
    fn shared_companion_wire_keeps_legacy_transport_budget_and_rerolls() {
        use shared_adventures::*;
        let mut character = Character::default();
        let image = format!("https://render.worldofwarcraft.com/{}", "a".repeat(460));
        character.card = Some(Card {
            id: 1,
            name: "Old card".into(),
            level: 28,
            equipment: vec![
                Item {
                    id: Some(1),
                    name: "x".repeat(80),
                    icon: image,
                    slot: "Torse".into(),
                    ..Default::default()
                };
                30
            ],
            ..Default::default()
        });
        character.adventures = (0..8)
            .map(|i| SharedAdventure {
                key: i.to_string(),
                name: format!("Reroll {i}"),
                level: 28,
                captured_at: chrono::Utc::now().timestamp(),
                quests: (1..101)
                    .map(|id| SharedQuest {
                        id,
                        name: "q".repeat(100),
                        dungeon: "d".repeat(80),
                        status: "active".into(),
                    })
                    .collect(),
                ..Default::default()
            })
            .collect();
        let value = character.wire_value().unwrap();
        assert!(serde_json::to_vec(&value).unwrap().len() <= 32_000);
        assert_eq!(value["adventures"].as_array().unwrap().len(), 8);
        assert!(crate::protocol::Profile {
            character: Some(value.clone()),
            ..Default::default()
        }
        .validate());
        assert!(value["adventures"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c.get("bags").is_none()));
        let legacy: Character = serde_json::from_value(serde_json::json!({"role":"Tank"})).unwrap();
        assert!(legacy.adventures.is_empty());
    }
    #[test]
    fn microphone_gain_keeps_old_profiles_at_unity_and_bounds_new_values() {
        let mut settings: super::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.microphone_gain, 1.);
        settings.microphone_gain = f32::NAN;
        settings.sanitize();
        assert_eq!(settings.microphone_gain, 1.);
        settings.microphone_gain = 10.;
        settings.sanitize();
        assert_eq!(settings.microphone_gain, 2.);
        settings.microphone_gain = -1.;
        settings.sanitize();
        assert_eq!(settings.microphone_gain, 0.);
    }
    use super::*;
    #[test]
    fn music_slider_preserves_existing_listening_levels_on_load_and_roundtrip() {
        for gain in [0.0, 0.001, 0.03, 0.35, 1.0] {
            let mut settings: Settings =
                serde_json::from_value(serde_json::json!({"music_volume": gain})).unwrap();
            settings.sanitize();
            let saved = settings.music_volume;
            let percent = settings.music_volume_percent();
            // Merely displaying the new scale must not rewrite the saved gain.
            assert_eq!(settings.music_volume, saved);
            settings.set_music_volume_percent(percent);
            let mut restored: Settings =
                serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
            restored.sanitize();
            assert!((restored.music_volume - saved).abs() < 1e-7);
        }
        let missing: Settings = serde_json::from_str("{}").unwrap();
        // Première ouverture : la réglette démarre à 25 %.
        assert_eq!(missing.music_volume, MUSIC_VOLUME_DEFAULT);
        assert!((missing.music_volume_percent() - 25.0).abs() < 0.001);
    }
    #[test]
    fn music_slider_gives_fine_low_volume_control_and_exact_silence() {
        let mut settings = Settings::default();
        settings.set_music_volume_percent(30.0);
        assert!((settings.music_volume - 0.027).abs() < 1e-7);
        let previous = settings.music_volume;
        settings.set_music_volume_percent(30.1);
        assert!(settings.music_volume > previous);
        assert!(settings.music_volume - previous < 0.0003);
        settings.set_music_volume_percent(f64::NAN);
        assert!(settings.music_volume.is_finite());
        settings.set_music_volume_percent(-1.0);
        assert_eq!(settings.music_volume, 0.0);
        settings.set_music_volume_percent(101.0);
        assert_eq!(settings.music_volume, 1.0);
        settings.music_volume = f32::NAN;
        settings.sanitize();
        assert_eq!(settings.music_volume, MUSIC_VOLUME_DEFAULT);
    }
    fn card(id: u64) -> Card {
        Card {
            id,
            name: format!("Aventurier{id}"),
            level: 10,
            ..Default::default()
        }
    }
    #[test]
    fn roster_switch_does_not_invent_main_or_ready() {
        let mut r = Roster::default();
        r.add(card(1)).unwrap();
        r.add(card(2)).unwrap();
        assert_eq!(r.character("Tank", "").main.unwrap().id, 1);
        r.set_main(2);
        assert!(r.character("Tank", "").main.is_none());
        assert!(!r.select(99));
    }
    #[test]
    fn book_bounded_favorites_preserved_and_ready_ephemeral() {
        let mut b = CompanionBook::default();
        b.add(card(1)).unwrap();
        b.favorite(1);
        for id in 2..80 {
            b.add(card(id)).unwrap()
        }
        assert_eq!(b.entries.len(), 60);
        assert!(b
            .entries
            .iter()
            .any(|e| e.character.card.as_ref().unwrap().id == 1));
        b.observe(&[(
            "Test".into(),
            Character {
                card: Some(card(1)),
                ready: true,
                ..Default::default()
            },
        )]);
        assert!(!b.entries[0].character.ready);
        assert!(!b.forget(1));
        b.observe(&[]);
        assert!(b.forget(1));
    }
    #[test]
    fn chat_limits_are_per_room() {
        let mut h = ChatHistory::default();
        for room in ["taverne", "donjon"] {
            for _ in 0..250 {
                h.add(ChatEntry {
                    image: None,
                    room: room.into(),
                    kind: "message".into(),
                    name: "Test".into(),
                    text: "Salut".into(),
                    ..Default::default()
                });
            }
        }
        assert_eq!(h.entries.len(), 400);
        h.clear("taverne");
        assert_eq!(h.entries.len(), 200);
    }
    #[test]
    fn image_history_is_bounded_and_legacy_messages_still_load() {
        use base64::Engine;
        let old: ChatEntry = serde_json::from_str(
            r#"{"room":"taverne","kind":"message","name":"Alice","text":"Bonjour"}"#,
        )
        .unwrap();
        assert!(old.image.is_none());
        let mut history = ChatHistory::default();
        let image = crate::protocol::ChatImage {
            jpeg: base64::engine::general_purpose::STANDARD.encode([0xff, 0xd8, 0xff]),
            width: 1,
            height: 1,
        };
        for _ in 0..12 {
            assert!(history.add(ChatEntry {
                room: "taverne".into(),
                kind: "image".into(),
                name: "Alice".into(),
                image: Some(image.clone()),
                ..Default::default()
            }));
        }
        assert_eq!(
            history
                .entries
                .iter()
                .filter(|entry| entry.image.is_some())
                .count(),
            8
        );
        let restored: ChatHistory =
            serde_json::from_slice(&serde_json::to_vec(&history).unwrap()).unwrap();
        assert_eq!(restored.list("taverne", "", "image").len(), 8);
        history.clear("taverne");
        assert!(history.entries.is_empty());
    }
    #[test]
    fn cache_bounded_and_definitions_do_not_imply_ownership() {
        let mut cache = ExtrasCache::default();
        for i in 0..110 {
            cache
                .put(format!("recipe:{i}"), serde_json::json!({"id":i}))
                .unwrap()
        }
        assert_eq!(cache.entries.len(), 100);
        let mut r = Roster::default();
        r.add(card(1)).unwrap();
        assert!(craft_catalog(&CompanionBook::default(), &r, &cache, "").is_empty());
    }
    #[test]
    fn recipe_quantity_is_checked() {
        let recipe = serde_json::json!({"name":"Bague","reagents":[{"name":"Or","quantity":2},{"name":"Mystère"}]});
        let list = ingredient_list(&recipe, 3);
        assert!(list.contains("6 × Or"));
        assert!(list.contains("? × Mystère"));
    }
    #[test]
    fn unsafe_images_and_invalid_numbers_removed() {
        assert!(safe_image("http://render.worldofwarcraft.com/x").is_empty());
        assert!(safe_image("https://evilblizzard.com/x").is_empty());
        assert!(!safe_image("https://render.worldofwarcraft.com/x").is_empty());
        let mut s = Settings {
            intensity: f32::NAN,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.intensity, 0.7)
    }
    #[test]
    fn persistence_never_contains_ready_or_code() {
        let value = AppData {
            character: Character {
                ready: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let json = serde_json::to_string(&value).unwrap();
        assert!(!json.contains("ready"));
        assert!(!json.contains("password"));
    }
    #[test]
    fn craft_catalog_requires_learned_profile_and_merges_owners() {
        let mut cache = ExtrasCache::default();
        let mut roster = Roster::default();
        roster.add(card(1)).unwrap();
        roster.add(card(2)).unwrap();
        cache
            .put(
                "recipe:1850".into(),
                serde_json::json!({"data":{"id":1850,"name":"Bague"}}),
            )
            .unwrap();
        assert!(craft_catalog(&CompanionBook::default(), &roster, &cache, "").is_empty());
        for id in [1, 2] {
            cache.put(format!("eu:{id}:professions"),serde_json::json!({"data":{"professions":[{"id":164,"name":"Forge","tiers":[{"id":1,"recipes":[{"id":1850,"name":"Bague"}]}]}]}})).unwrap();
        }
        let result = craft_catalog(&CompanionBook::default(), &roster, &cache, "bague forge");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].crafters.len(), 2);
        assert_eq!(result[0].id, 1850);
    }
    #[test]
    fn loot_parsing_preserves_quality_and_limits_destinations() {
        let loot = parse_loot("|cffa335ee|Hitem:3488:0:0|h[Bague épique]|h|r").unwrap();
        assert_eq!(loot.id, Some(3488));
        assert_eq!(loot.quality, "Épique");
        assert_eq!(
            parse_loot("https://www.wowhead.com/forever/fr/item=3488")
                .unwrap()
                .id,
            Some(3488)
        );
        assert!(parse_loot("https://evil.invalid/item=3488").is_err());
        assert!(parse_loot("|Hitem:3488").is_err());
    }
    #[test]
    fn output_quantities_keep_ranges_and_unknowns() {
        assert_eq!(
            output_quantity(
                &serde_json::json!({"quantity":{"minimum":1,"maximum":3}}),
                2
            ),
            "2 à 6"
        );
        assert_eq!(
            output_quantity(&serde_json::json!({"quantity":null}), 2),
            "non indiquée"
        );
    }
    #[test]
    fn player_id_is_stable_after_roundtrip_and_repaired_if_invalid() {
        let settings = Settings::default();
        let json = serde_json::to_string(&settings).unwrap();
        let restored: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(settings.player_id, restored.player_id);
        let mut invalid = Settings {
            player_id: "bad".into(),
            ..Default::default()
        };
        invalid.sanitize();
        assert_eq!(
            uuid::Uuid::parse_str(&invalid.player_id)
                .unwrap()
                .get_version_num(),
            4
        );
    }
}
