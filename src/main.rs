#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod addon;
mod addon_discovery;
mod addon_install;
mod adventures;
mod alts;
mod atelier_style;
mod auctionator;
mod audio;
mod audio_quality;
mod characters;
mod chat_images;
mod credentials;
mod dsp;
mod file_picker;
mod grimoire;
mod group;
mod group_sync;
mod guides;
mod hotkey;
mod item_preview;
mod local_youtube;
mod market;
mod mic_setup;
mod model;
mod music;
mod network;
mod persist;
mod presence;
#[path = "../server/process_tree.rs"]
mod process_tree;
mod protocol;
mod remote_images;
mod screen;
mod screen_audio;
mod ui_addon;
mod ui_avatar;
mod ui_calendar;
mod ui_craft;
mod ui_diagnostics;
mod ui_extras;
mod ui_friend;
mod ui_jukebox;
mod ui_room;
mod ui_screen;
mod ui_roster;
mod ui_splash;
mod ui_theme;
mod ui_update;
mod ui_voice;
mod update_helper_asset;
mod updater;
mod workshop;
mod youtube;
use eframe::egui::{self, Color32, RichText};
use model::{AppData, ChatEntry};
use protocol::{ClientMessage, JukeboxState, Participant, Profile, ServerMessage, Song};
use std::{
    collections::BTreeMap,
    sync::mpsc,
    time::{Duration, Instant},
};
const GOLD: Color32 = Color32::from_rgb(237, 189, 119);
const MUTED: Color32 = Color32::from_rgb(155, 178, 174);
#[derive(Clone)]
struct CharacterLoadContext {
    section: String,
    id: Option<u64>,
    card: Option<model::Card>,
    first_name: String,
    surname: String,
    api: String,
    window: String,
}
impl CharacterLoadContext {
    fn matches(
        &self,
        card_id: Option<u64>,
        first_name: &str,
        surname: &str,
        section: &str,
        id: u64,
        api: &str,
        window: &str,
    ) -> bool {
        self.card.as_ref().map(|card| card.id) == card_id
            && self.first_name == first_name
            && self.surname == surname
            && self.section == section
            && self.id.unwrap_or(0) == id
            && self.api == api
            && self.window == window
    }
}
#[cfg(test)]
mod character_context_tests {
    use super::*;
    #[test]
    fn obsolete_character_results_cannot_replace_a_new_selection_or_query() {
        let context = CharacterLoadContext {
            section: "recipe".into(),
            id: Some(1850),
            card: Some(model::Card {
                id: 7,
                ..Default::default()
            }),
            first_name: "Groki".into(),
            surname: "Schlingue".into(),
            api: "http://127.0.0.1:8791".into(),
            window: "character".into(),
        };
        let matches = |card, first, surname, section, id, api, window| {
            context.matches(card, first, surname, section, id, api, window)
        };
        assert!(matches(
            Some(7),
            "Groki",
            "Schlingue",
            "recipe",
            1850,
            "http://127.0.0.1:8791",
            "character"
        ));
        assert!(!matches(
            Some(8),
            "Groki",
            "Schlingue",
            "recipe",
            1850,
            "http://127.0.0.1:8791",
            "character"
        ));
        assert!(!matches(
            Some(7),
            "Autre",
            "Schlingue",
            "recipe",
            1850,
            "http://127.0.0.1:8791",
            "character"
        ));
        assert!(!matches(
            Some(7),
            "Groki",
            "Autre",
            "recipe",
            1850,
            "http://127.0.0.1:8791",
            "character"
        ));
        assert!(!matches(
            Some(7),
            "Groki",
            "Schlingue",
            "professions",
            0,
            "http://127.0.0.1:8791",
            "character"
        ));
        assert!(!matches(
            Some(7),
            "Groki",
            "Schlingue",
            "recipe",
            1851,
            "http://127.0.0.1:8791",
            "character"
        ));
        assert!(!matches(
            Some(7),
            "Groki",
            "Schlingue",
            "recipe",
            1850,
            "https://other.invalid",
            "character"
        ));
        assert!(!matches(
            Some(7),
            "Groki",
            "Schlingue",
            "recipe",
            1850,
            "http://127.0.0.1:8791",
            "companions"
        ));
    }
}
struct App {
    startup_frames: u8,
    chat_images: chat_images::ChatImages,
    splash: ui_splash::Splash,
    render_check: Option<ui_diagnostics::RenderCheck>,
    diagnostic_music: u8,
    diagnostic_session: bool,
    data: AppData,
    file: std::path::PathBuf,
    saver: persist::Saver,
    data_warning: Option<String>,
    /// Automatic return to the room after an unexpected loss: (attempt, when to try).
    rejoin: Option<(u32, Instant)>,
    /// The connection now in flight is automatic attempt number n.
    rejoining: Option<u32>,
    /// The "addon out of date" banner was dismissed for this session.
    addon_warning_dismissed: bool,
    group: group_sync::GroupSync,
    group_forget_confirm: bool,
    screen_ui: ui_screen::ScreenUi,
    presence: presence::Presence,
    group_key_draft: String,
    code: String,
    status: String,
    notice: String,
    notice_until: Option<Instant>,
    last_cheers: Option<Instant>,
    speakers: BTreeMap<String, Instant>,
    audio: audio::AudioEngine,
    devices: audio::DeviceList,
    connection_health: BTreeMap<String, String>,
    reconnecting: bool,
    audio_recover_at: Option<Instant>,
    audio_recover_capture: bool,
    audio_recover_attempts: u8,
    mic_calibration: mic_setup::Calibration,
    network: Option<network::Network>,
    connecting: Option<mpsc::Receiver<Result<network::Network, String>>>,
    identity: String,
    people: Vec<Participant>,
    jukebox: JukeboxState,
    jukebox_ui: ui_jukebox::JukeboxUi,
    music: Option<music::MusicPlayer>,
    sequence: u64,
    capture: Vec<f32>,
    window: String,
    chat_input: String,
    chat_search: String,
    chat_kind: String,
    clear_chat_confirmation: bool,
    loot_input: String,
    companion_search: String,
    character_search: String,
    craft_panel: ui_craft::CraftPanel,
    music_folder: String,
    music_query: String,
    music_source: String,
    music_title: String,
    music_results: Vec<Song>,
    music_search_worker: Option<mpsc::Receiver<Result<Vec<Song>, String>>>,
    avatar_path: String,
    updates: ui_update::UpdateUiState,
    images: remote_images::RemoteImages,
    file_picker: file_picker::NativeFilePicker,
    addon_panel: ui_addon::AddonPanel,
    friend_view: ui_friend::FriendView,
    avatar_import: Option<mpsc::Receiver<Result<String, String>>>,
    item_previews: item_preview::NativeItemPreviews,
    monitor: bool,
    muted: bool,
    mute_state: u64,
    mic_hotkey: hotkey::MicHotkey,
    deafened: bool,
    mic_active: bool,
    role: String,
    goal: String,
    ready: bool,
    textures: BTreeMap<String, egui::TextureHandle>,
    profile_sent: String,
    last_save: Instant,
    last_music_sync: Instant,
    retry: Instant,
    character_first: String,
    character_last: String,
    character_api: String,
    character_worker: Option<mpsc::Receiver<Result<serde_json::Value, String>>>,
    character_context: Option<CharacterLoadContext>,
    selected_card: Option<model::Card>,
    extras_section: String,
    extras_value: Option<serde_json::Value>,
    extras_search: String,
    last_extras_view: String,
    extras_id: u64,
    craft_count: u32,
    ambience: Option<music::MusicPlayer>,
    effect: Option<music::MusicPlayer>,
    last_ambience: String,
    auto_attempted: bool,
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        ui_theme::apply(&cc.egui_ctx);
        let file = model::data_dir().join("client.json");
        // An unreadable file is set aside (or saving is blocked) before any automatic save.
        let persist::Loaded {
            mut data,
            warning: data_warning,
            blocked: save_blocked,
        } = persist::load(&file);
        let status: String = "Hors ligne".into();
        if data.settings.server.starts_with("ws://127.0.0.1") {
            data.settings.server = "tcp://127.0.0.1:8790".into();
        }
        let diagnostic_code = std::env::var("TAVERNE_NATIVE_DIAGNOSTIC_CODE")
            .ok()
            .filter(|_| {
                reqwest::Url::parse(&data.settings.server).is_ok_and(|url| {
                    matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
                })
            });
        let diagnostic_music = if diagnostic_code.is_some()
            && std::env::var("TAVERNE_NATIVE_DIAGNOSTIC_MUSIC").as_deref() == Ok("1")
        {
            1
        } else {
            0
        };
        let diagnostic_session = diagnostic_code.is_some();
        let code = diagnostic_code
            .or_else(|| {
                if std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK").is_none() {
                    credentials::load().ok().flatten()
                } else {
                    None
                }
            })
            .unwrap_or_default();
        let mut textures = BTreeMap::new();
        for (key, bytes) in [
            (
                "tavern-emblem",
                include_bytes!("../assets/fantasy-original/tavern-emblem.png").as_slice(),
            ),
            (
                "microphone",
                include_bytes!("../assets/fantasy-original/microphone.png").as_slice(),
            ),
            (
                "listening",
                include_bytes!("../assets/fantasy-original/listening.png").as_slice(),
            ),
            (
                "room-entry",
                include_bytes!("../assets/fantasy-original/room-entry.png").as_slice(),
            ),
            (
                "jukebox",
                include_bytes!("../assets/fantasy-original/jukebox.png").as_slice(),
            ),
            (
                "craft",
                include_bytes!("../assets/fantasy-original/craft.png").as_slice(),
            ),
            (
                "companions",
                include_bytes!("../assets/fantasy-original/companions.png").as_slice(),
            ),
            (
                "connection",
                include_bytes!("../assets/fantasy-original/connection.png").as_slice(),
            ),
            (
                "voice",
                include_bytes!("../assets/fantasy-original/voice.png").as_slice(),
            ),
            (
                "ambience",
                include_bytes!("../assets/fantasy-original/ambience.png").as_slice(),
            ),
            (
                "profile",
                include_bytes!("../assets/fantasy-original/profile.png").as_slice(),
            ),
            (
                "character",
                include_bytes!("../assets/fantasy-original/character.png").as_slice(),
            ),
            (
                "taverne",
                include_bytes!("../assets/fantasy-original/tavern.png").as_slice(),
            ),
            (
                "donjon",
                include_bytes!("../assets/fantasy-original/dungeon.png").as_slice(),
            ),
            (
                "orc-warrior",
                include_bytes!("../assets/avatars/orc-warrior.jpg").as_slice(),
            ),
            (
                "orc-warlock",
                include_bytes!("../assets/avatars/orc-warlock.jpg").as_slice(),
            ),
            (
                "tauren-druid",
                include_bytes!("../assets/avatars/tauren-druid.jpg").as_slice(),
            ),
            (
                "undead-rogue",
                include_bytes!("../assets/avatars/undead-rogue.jpg").as_slice(),
            ),
            (
                "troll-hunter",
                include_bytes!("../assets/avatars/troll-hunter.jpg").as_slice(),
            ),
            (
                "eolide-shaman",
                include_bytes!("../assets/avatars/eolide-shaman.jpg").as_slice(),
            ),
        ] {
            if let Ok(img) = image::load_from_memory(bytes) {
                let img = if key == "taverne" || key == "donjon" {
                    img.thumbnail(1280, 1280)
                } else if key == "tavern-emblem" {
                    img.thumbnail(512, 512)
                } else {
                    img.thumbnail(128, 128)
                };
                let rgba = img.to_rgba8();
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                textures.insert(
                    key.into(),
                    cc.egui_ctx.load_texture(key, color, Default::default()),
                );
            }
        }
        let character_api = data.settings.character_api.clone();
        let music_folder = data.settings.local_music_folder.clone();
        let role = data.character.role.clone();
        let goal = data.character.goal.clone();
        let selected_card = data.roster.selected().cloned();
        let audio = audio::AudioEngine::new();
        let render_check = ui_diagnostics::RenderCheck::from_environment();
        let mic_hotkey = hotkey::MicHotkey::new(
            data.settings.mic_shortcut.clone(),
            audio.mute_control(),
            cc.egui_ctx.clone(),
            render_check.is_some(),
        );
        Self {
            startup_frames: 0,
            chat_images: Default::default(),
            splash: ui_splash::Splash::default(),
            render_check,
            diagnostic_music,
            diagnostic_session,
            data,
            saver: persist::Saver::new(file.clone(), save_blocked),
            data_warning,
            rejoin: None,
            rejoining: None,
            addon_warning_dismissed: false,
            group: group_sync::GroupSync::new(ui_calendar::identity_token()),
            group_forget_confirm: false,
            screen_ui: Default::default(),
            presence: Default::default(),
            group_key_draft: String::new(),
            file,
            code,
            status,
            notice: String::new(),
            notice_until: None,
            last_cheers: None,
            speakers: BTreeMap::new(),
            audio,
            devices: audio::AudioEngine::devices(),
            network: None,
            connecting: None,
            identity: String::new(),
            people: vec![],
            jukebox: Default::default(),
            music: None,
            sequence: 0,
            capture: vec![],
            window: String::new(),
            chat_input: String::new(),
            chat_search: String::new(),
            chat_kind: "all".into(),
            clear_chat_confirmation: false,
            loot_input: String::new(),
            companion_search: String::new(),
            character_search: String::new(),
            craft_panel: Default::default(),
            connection_health: BTreeMap::new(),
            reconnecting: false,
            audio_recover_at: None,
            audio_recover_capture: false,
            audio_recover_attempts: 0,
            mic_calibration: Default::default(),
            music_folder,
            music_query: String::new(),
            music_source: String::new(),
            music_title: String::new(),
            music_results: vec![],
            jukebox_ui: Default::default(),
            music_search_worker: None,
            avatar_path: String::new(),
            updates: Default::default(),
            images: Default::default(),
            file_picker: Default::default(),
            addon_panel: Default::default(),
            friend_view: Default::default(),
            avatar_import: None,
            item_previews: Default::default(),
            monitor: false,
            muted: false,
            mute_state: 0,
            mic_hotkey,
            deafened: false,
            mic_active: false,
            role,
            goal,
            ready: false,
            textures,
            profile_sent: String::new(),
            last_save: Instant::now(),
            last_music_sync: Instant::now(),
            retry: Instant::now(),
            character_first: String::new(),
            character_last: String::new(),
            character_api,
            character_worker: None,
            character_context: None,
            selected_card,
            extras_section: String::new(),
            extras_value: None,
            extras_search: String::new(),
            last_extras_view: String::new(),
            extras_id: 0,
            craft_count: 1,
            ambience: None,
            effect: None,
            last_ambience: String::new(),
            auto_attempted: false,
        }
    }
    fn profile(&self) -> Profile {
        let mut character = self.data.roster.character(&self.role, &self.goal);
        character.adventures = self.addon_panel.shared_adventures();
        Profile {
            player_id: self.data.settings.player_id.clone(),
            entrance: self.data.settings.entrance.clone(),
            name: self.data.settings.name.clone(),
            room: self.data.settings.room.clone(),
            race: self.data.settings.race.clone(),
            class_name: self.data.settings.class_name.clone(),
            mode: self.data.settings.voice_mode.clone(),
            avatar: self.data.settings.avatar.clone(),
            muted: !self.audio.transmitting(),
            ready: self.ready,
            role: self.role.clone(),
            activity: self.goal.clone(),
            character: character.wire_value(),
            ..Default::default()
        }
    }
    fn sync_settings(&mut self) {
        self.data.character = self.data.roster.character(&self.role, &self.goal);
        self.data.settings.character_api = self.character_api.clone();
        self.data.settings.local_music_folder = self.music_folder.clone();
    }
    fn send(&mut self, message: ClientMessage) {
        self.try_send(message);
    }
    fn try_send(&mut self, message: ClientMessage) -> bool {
        if self.reconnecting {
            self.status = "Reconnexion en cours : réessayez lorsque le salon est rétabli.".into();
            return false;
        }
        if let Some(n) = &self.network {
            if let Err(e) = n.send(message) {
                self.status = e;
                return false;
            }
            true
        } else {
            self.status = "Rejoins d’abord le salon.".into();
            false
        }
    }
    fn connect(&mut self) {
        if self.connecting.is_some() {
            return;
        }
        self.leave();
        self.status = "Connexion au salon…".into();
        let address = self.data.settings.server.clone();
        let code = self.code.clone();
        let profile = self.profile();

        let (tx, rx) = mpsc::channel();
        self.connecting = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(network::Network::connect(&address, &code, profile));
        });
    }
    fn start_audio(&mut self) {
        if self.mic_active || self.audio_recover_at.is_some() {
            return;
        }
        let input = (!self.data.settings.input_device.is_empty())
            .then_some(self.data.settings.input_device.as_str());
        let output = (!self.data.settings.output_device.is_empty())
            .then_some(self.data.settings.output_device.as_str());
        match self.audio.start(input, output) {
            Ok(()) => {
                self.mic_active = true;
            }
            Err(e) => self.status = e,
        }
    }
    fn start_output(&mut self) {
        if self.audio_recover_at.is_some() {
            return;
        }
        let output = (!self.data.settings.output_device.is_empty())
            .then_some(self.data.settings.output_device.as_str());
        if let Err(e) = self.audio.start_output(output) {
            self.status = e;
        }
    }
    fn leave(&mut self) {
        self.rejoin = None;
        self.rejoining = None;
        self.reconnecting = false;
        self.connection_health.clear();
        self.audio_recover_at = None;
        self.network = None;
        for person in &self.people {
            self.audio.remove_remote(&person.id);
        }
        self.audio.remove_music("local-jukebox");
        self.people.clear();
        self.identity.clear();
        self.jukebox = Default::default();
        self.jukebox_ui = Default::default();
        self.music = None;
        self.ready = false;
        self.profile_sent.clear();
        self.capture.clear();
        self.data.companions.live.clear();
        if !self.monitor {
            self.audio.stop();
            self.mic_active = false;
            self.last_ambience.clear();
        }
        self.status = "Hors ligne".into();
        self.retry = Instant::now();
    }
    /// Plans automatic attempt number `attempt`, or gives up once the delays are exhausted.
    fn schedule_rejoin(&mut self, attempt: u32, reason: &str) {
        if !should_rejoin(reason) {
            self.rejoin = None;
            self.status = reason.into();
            return;
        }
        match rejoin_delay(attempt) {
            Some(delay) => {
                self.rejoin = Some((attempt, Instant::now() + delay));
                self.status = format!(
                    "Connexion perdue · nouvelle tentative dans {} s",
                    delay.as_secs()
                );
            }
            None => {
                self.rejoin = None;
                self.status =
                    "Connexion perdue. Les tentatives automatiques sont arrêtées : entrez de nouveau dans le salon.".into();
            }
        }
    }
    fn switch_room(&mut self, room: &str) {
        if self.data.settings.room == room {
            return;
        }
        let connected = self.network.is_some();
        self.leave();
        self.data.settings.room = room.into();
        if connected {
            self.connect();
        }
    }
    fn tick(&mut self, ctx: &egui::Context) {
        self.addon_panel.poll();
        // Grimoire: the Polestar guide goes to the clipboard as soon as it arrives, whatever the page.
        if let Some(guide) = self.addon_panel.take_guide() {
            ctx.copy_text(guide);
        }
        if self.render_check.is_none() {
            let revision = self.addon_panel.snapshots_revision();
            self.craft_panel
                .workshop
                .observe_sources(&self.addon_panel.snapshots(), revision);
        }
        self.sync_mute();
        self.item_previews.poll();
        if let Some((kind, Some(path))) = self.file_picker.poll() {
            match kind {
                file_picker::PickerKind::AddonSave => self.addon_panel.add_path(path),
                file_picker::PickerKind::WowFolder => self.addon_panel.connect_folder(path),
                file_picker::PickerKind::InstallAddon => self.addon_panel.install_addon(path),
                file_picker::PickerKind::ArchiveFolder => self.addon_panel.set_archive_folder(path),
                file_picker::PickerKind::ChatImage => {
                    self.chat_images.file(ctx, path);
                }
                file_picker::PickerKind::Avatar => {
                    self.avatar_path = path.to_string_lossy().into();
                    self.begin_avatar_import();
                }
                file_picker::PickerKind::MusicFolder => {
                    self.music_folder = path.to_string_lossy().into()
                }
                file_picker::PickerKind::MusicFile => {
                    self.music_title = path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into();
                    self.music_source = path.to_string_lossy().into();
                }
            }
        }
        if let Some(result) = self
            .avatar_import
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            self.avatar_import = None;
            match result {
                Ok(avatar) => {
                    self.data.settings.avatar = avatar;
                    self.status = "Portrait importé et recadré.".into();
                }
                Err(e) => self.status = e,
            }
        }
        if self.data.settings.unified_api {
            let api = if self.data.settings.server.starts_with("https://")
                || self.data.settings.server.starts_with("http://")
            {
                self.data.settings.server.clone()
            } else {
                "http://127.0.0.1:8791".into()
            };
            self.character_api = api.clone();
            self.data.settings.music_api = api;
        }
        self.craft_panel.poll(&mut self.data);
        // Calendar: silent refresh and reminders, even when its page is closed.
        // Render checks stay offline.
        if self.render_check.is_none() {
            self.addon_panel.configure_calendar(
                &self.character_api,
                &self.code,
                &self.data.settings.name,
            );
            // Group memory: publish what the player chose, fetch what friends published.
            self.group.configure(
                &self.character_api,
                &self.code,
                &self.data.settings.name,
            );
            let panel = &self.addon_panel;
            self.group.tick(|| panel.group_choice());
            self.addon_panel.observe_group_mine(self.group.mine());
            self.addon_panel.observe_group(&self.group.group, self.group.revision);
            self.craft_panel.group_artisans = self.group.artisans();
            // Who is already there, as long as the player has not joined.
            self.presence.tick(
                &self.character_api,
                &self.code,
                self.network.is_none() && self.connecting.is_none(),
            );
            self.craft_panel
                .workshop
                .observe_group(self.group.rows(), self.group.revision);
            let reminders = self.addon_panel.calendar_tick();
            if let Some(reminder) = reminders.first() {
                self.notice = format!(
                    "Rappel : {} commence dans {} min ({}).",
                    reminder.dungeon,
                    reminder.minutes,
                    chrono::DateTime::from_timestamp(reminder.starts, 0)
                        .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
                        .unwrap_or_default()
                );
                self.notice_until = Some(Instant::now() + Duration::from_secs(120));
                self.play_effect("arrival-tavern.wav", self.data.settings.cheers_volume.max(0.4));
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
        }
        self.speakers
            .retain(|_, at| at.elapsed() < Duration::from_millis(500));
        if self
            .notice_until
            .is_some_and(|until| Instant::now() > until)
        {
            self.notice.clear();
            self.notice_until = None;
        }
        self.updates.poll();
        if let Some(result) = self
            .music_search_worker
            .as_ref()
            .and_then(|r| r.try_recv().ok())
        {
            self.music_search_worker = None;
            self.jukebox_ui.searched = true;
            match result {
                Ok(songs) => {
                    self.music_results = songs;
                    self.status = "Recherche terminée".into();
                }
                Err(e) => {
                    self.jukebox_ui.search_error = Some(e.clone());
                    self.status = e;
                }
            }
        }
        if !self.auto_attempted {
            self.auto_attempted = true;
            if !self.data.settings.update_manifest.is_empty()
                && !self.data.settings.update_public_key.is_empty()
            {
                self.updates.check(&self.data.settings);
            }
            if self.data.settings.auto_connect && !self.code.is_empty() {
                self.connect();
            }
        }
        let connected_result = self.connecting.as_ref().and_then(|r| r.try_recv().ok());
        if let Some(result) = connected_result {
            self.connecting = None;
            match result {
                Ok(n) => self.network = Some(n),
                Err(e) => {
                    self.retry = Instant::now();
                    match self.rejoining.take() {
                        Some(attempt) => self.schedule_rejoin(attempt + 1, &e),
                        None => self.status = e,
                    }
                }
            }
        }
        if let Some((attempt, at)) = self.rejoin {
            if self.connecting.is_none() && self.network.is_none() && Instant::now() >= at {
                self.connect();
                // `connect` starts from a clean state; mark this one as automatic afterwards.
                self.rejoining = Some(attempt);
                self.status = "Connexion perdue · nouvelle tentative en cours…".into();
            }
        }
        let events = self.network.as_ref().map(|n| n.poll()).unwrap_or_default();
        for event in events {
            match event {
                ServerMessage::Welcome {
                    identity,
                    participants,
                    jukebox,
                } => {
                    self.identity = identity;
                    self.people = participants.clone();
                    self.update_people(participants);
                    self.jukebox = jukebox;
                    self.status = if self.rejoining.take().is_some() {
                        "De retour dans le salon".into()
                    } else {
                        "Dans le salon".into()
                    };
                    if self.data.settings.auto_connect
                        && !self.diagnostic_session
                        && !self.code.is_empty()
                    {
                        if let Err(e) = credentials::save(&self.code) {
                            self.notice = e;
                            self.notice_until = Some(Instant::now() + Duration::from_secs(8));
                        }
                    }
                    self.start_audio();
                    if !self.audio.has_output() {
                        self.start_output();
                    }
                }
                ServerMessage::Roster { participants } => self.update_people(participants),
                ServerMessage::Image {
                    name,
                    image,
                    text,
                    at_ms,
                    ..
                } => {
                    self.data.chat.add(ChatEntry {
                        image: Some(image),
                        room: self.data.settings.room.clone(),
                        kind: "image".into(),
                        name,
                        text,
                        at: at_ms,
                        loot: None,
                    });
                }
                ServerMessage::Chat {
                    name,
                    text,
                    loot,
                    at_ms,
                    ..
                } => {
                    self.data.chat.add(ChatEntry {
                        image: None,
                        room: self.data.settings.room.clone(),
                        kind: if loot.is_some() { "loot" } else { "message" }.into(),
                        name,
                        text,
                        at: at_ms,
                        loot: loot.and_then(|v| serde_json::from_value(v).ok()),
                    });
                }
                ServerMessage::Cheers { name, at_ms, .. } => {
                    self.notice = format!("{name} lève sa chope. Santé !");
                    self.notice_until = Some(Instant::now() + Duration::from_millis(4500));
                    self.data.chat.add(ChatEntry {
                        image: None,
                        room: self.data.settings.room.clone(),
                        kind: "cheers".into(),
                        name,
                        text: "Santé !".into(),
                        at: at_ms,
                        loot: None,
                    });
                    if self.data.settings.cheers_enabled {
                        self.play_effect("reaction-cheers.wav", self.data.settings.cheers_volume);
                    }
                }
                ServerMessage::Audio {
                    sender, samples, ..
                } => {
                    if !samples.is_empty()
                        && samples
                            .iter()
                            .map(|s| (*s as f32 / 32768.).powi(2))
                            .sum::<f32>()
                            / samples.len() as f32
                            > 0.000625
                    {
                        self.speakers.insert(sender.clone(), Instant::now());
                    }
                    self.audio.push_remote(
                        &sender,
                        &samples
                            .iter()
                            .map(|s| *s as f32 / 32768.)
                            .collect::<Vec<_>>(),
                    )
                }
                ServerMessage::MusicAudio {
                    sender, samples, ..
                } if sender == self.jukebox.host
                    && !self.jukebox.paused
                    && self.jukebox.current.is_some() =>
                {
                    self.audio.push_remote_music(
                        &sender,
                        &samples
                            .iter()
                            .map(|s| *s as f32 / 32768.)
                            .collect::<Vec<_>>(),
                    )
                }
                ServerMessage::Jukebox { mut state } => {
                    if state.host == self.identity
                        && self.jukebox.host == self.identity
                        && self.music.is_some()
                        && state.current == self.jukebox.current
                    {
                        state.position_ms = self.jukebox.position_ms;
                        state.changed_at_ms = protocol::now_ms();
                    }
                    if state.paused || state.current.is_none() || state.host != self.jukebox.host {
                        self.audio.remove_music(&self.jukebox.host);
                        self.audio.remove_music("local-jukebox");
                    }
                    if state.host != self.identity {
                        self.music = None;
                    }
                    self.jukebox = state;
                    self.finish_jukebox_request();
                }
                ServerMessage::MediaHealth {
                    participant,
                    quality,
                    reconnecting,
                } => {
                    if participant == self.identity {
                        if quality == "Reconnecting" {
                            self.reconnecting = true;
                            self.capture.clear();
                        }
                        if quality == "Reconnected" {
                            self.reconnecting = false;
                            self.profile_sent.clear();
                            self.status = "Connexion vocale rétablie.".into();
                        }
                        if reconnecting {
                            self.status =
                                "Connexion vocale interrompue · reconnexion en cours…".into();
                        }
                    }
                    if self.connection_health.len() < 64
                        || self.connection_health.contains_key(&participant)
                    {
                        self.connection_health.insert(participant, quality);
                    }
                }
                ServerMessage::Error { message } => self.status = message,
                ServerMessage::Disconnected { reason } => {
                    // The room was joined, or an automatic attempt was under way: come back
                    // alone. A refusal by the server or a session opened elsewhere stops it.
                    let attempt = match (self.rejoining, self.identity.is_empty()) {
                        (Some(attempt), _) => Some(attempt + 1),
                        (None, false) => Some(0),
                        (None, true) => None,
                    };
                    let first_loss = self.rejoining.is_none() && attempt.is_some();
                    self.leave();
                    match attempt.filter(|_| {
                        should_rejoin(&reason)
                            && !self.code.is_empty()
                            && self.render_check.is_none()
                    }) {
                        Some(attempt) => {
                            if first_loss && should_rejoin(&reason) {
                                self.play_effect(
                                    "departure-tavern.wav",
                                    self.data.settings.cheers_volume.max(0.4),
                                );
                            }
                            self.schedule_rejoin(attempt, &reason);
                        }
                        None => self.status = reason,
                    }
                }
                _ => {}
            }
        }
        if let Some(metadata) = self
            .music
            .as_ref()
            .and_then(|player| player.take_metadata())
        {
            if let Some(song) = &mut self.jukebox.current {
                song.title = metadata.title;
                song.duration = metadata.duration;
            }
            if self.jukebox.host == self.identity && !self.identity.is_empty() {
                self.publish_music();
            }
        }
        let profile = self.profile();
        if self.diagnostic_music == 1 && !self.identity.is_empty() {
            self.add_jukebox_song(Song {
                id: "diagnostic-local".into(),
                title: "Diagnostic de diffusion native".into(),
                source: std::env::var("TAVERNE_NATIVE_DIAGNOSTIC_TRACK")
                    .map(|id| format!("youtube:{id}"))
                    .unwrap_or_else(|_| "builtin:ambience-tavern-fire.wav".into()),
                by: "Diagnostic local".into(),
                duration: std::env::var("TAVERNE_NATIVE_DIAGNOSTIC_DURATION")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(40),
            });
            self.diagnostic_music = 3;
        }
        let encoded = serde_json::to_string(&profile).unwrap_or_default();
        if self.network.is_some()
            && !self.identity.is_empty()
            && encoded != self.profile_sent
            && !self.reconnecting
        {
            if self.try_send(ClientMessage::Profile { profile }) {
                self.profile_sent = encoded;
            }
        }
        self.audio.set_voice(dsp::VoiceSettings {
            race: self.data.settings.race.clone(),
            mode: self.data.settings.voice_mode.clone(),
            intensity: self.data.settings.intensity,
            sensitivity: self.data.settings.sensitivity,
            denoise: self.data.settings.denoise,
            gate: self.data.settings.speech_gate,
            gain: self.data.settings.microphone_gain,
        });
        let own_speech =
            self.audio.transmitting() && self.mic_active && self.audio.processed_level() > 0.015;
        self.audio
            .set_ducking(self.data.settings.music_ducking, own_speech);
        if own_speech {
            self.speakers.insert(self.identity.clone(), Instant::now());
        }
        if !self.audio.transmitting() || self.reconnecting {
            self.capture.clear();
        }
        self.audio.set_monitor(self.monitor);
        self.audio.set_deafened(self.deafened);
        self.audio
            .set_master_volume(self.data.settings.master_volume);
        self.audio
            .set_monitor_volume(self.data.settings.monitor_volume);
        self.audio.set_music_volume(self.data.settings.music_volume);
        self.capture.extend(self.audio.drain_capture(9600));
        while self.capture.len() >= 960 {
            let samples = self
                .capture
                .drain(..960)
                .map(|v| (v.clamp(-1., 1.) * 32767.) as i16)
                .collect();
            if self.network.is_some()
                && !self.reconnecting
                && self.audio.transmitting()
                && self.audio.mute_state() == self.mute_state
            {
                self.sequence += 1;
                self.send(ClientMessage::Audio {
                    samples,
                    sequence: self.sequence,
                });
            }
        }
        let music_events = self
            .music
            .as_ref()
            .filter(|_| !self.jukebox.paused)
            .map(|p| p.events.try_iter().take(8).collect::<Vec<_>>())
            .unwrap_or_default();
        for event in music_events {
            match event {
                music::MusicEvent::Frame(mut samples) => {
                    if self.jukebox.position_ms == 0 {
                        self.status = "Diffusion musicale en cours".into();
                    }
                    self.jukebox.position_ms = self
                        .jukebox
                        .position_ms
                        .saturating_add(samples.len() as u64 / 96);
                    samples.resize(1920, 0);
                    self.audio.push_remote_music(
                        "local-jukebox",
                        &samples
                            .iter()
                            .map(|s| *s as f32 / 32768.)
                            .collect::<Vec<_>>(),
                    );
                    if self.network.is_some() {
                        self.sequence += 1;
                        self.send(ClientMessage::MusicAudio {
                            samples,
                            sequence: self.sequence,
                        });
                    }
                }
                music::MusicEvent::Ended => {
                    if ui_jukebox::ended_early(
                        self.jukebox.current.as_ref(),
                        self.jukebox.position_ms,
                    ) {
                        self.fail_music("Le morceau s’est interrompu avant la fin. La file est conservée : réessayez ou passez au morceau suivant.".into());
                    } else {
                        self.next_song();
                    }
                }
                music::MusicEvent::Error(e) => {
                    self.fail_music(e);
                }
            }
        }
        let ambience_events = self
            .ambience
            .as_ref()
            .map(|p| p.events.try_iter().take(8).collect::<Vec<_>>())
            .unwrap_or_default();
        if self.music.is_some()
            && self.jukebox.host == self.identity
            && !self.identity.is_empty()
            && self.last_music_sync.elapsed() > Duration::from_secs(3)
        {
            self.publish_music();
        }
        for e in ambience_events {
            match e {
                music::MusicEvent::Frame(v) => {
                    let samples = v
                        .iter()
                        .map(|s| *s as f32 / 32768. * self.data.settings.ambience_volume)
                        .collect::<Vec<_>>();
                    self.audio.push_stereo("ambience", &samples, false);
                }
                music::MusicEvent::Error(e) => {
                    self.status = e;
                    self.ambience = None;
                    self.data.settings.ambience_enabled = false;
                }
                music::MusicEvent::Ended => {
                    self.ambience = None;
                    self.last_ambience.clear();
                }
            }
        }
        let effect_events = self
            .effect
            .as_ref()
            .map(|p| p.events.try_iter().take(8).collect::<Vec<_>>())
            .unwrap_or_default();
        for e in effect_events {
            match e {
                music::MusicEvent::Frame(v) => {
                    self.audio.push_stereo(
                        "effect",
                        &v.iter().map(|s| *s as f32 / 32768.).collect::<Vec<_>>(),
                        false,
                    );
                }
                music::MusicEvent::Error(e) => {
                    self.status = e;
                    self.effect = None;
                }
                music::MusicEvent::Ended => self.effect = None,
            }
        }
        if self.effect.is_none() && self.audio.pending_remote("effect") == 0 {
            self.audio.remove_remote("effect");
        }
        let ambience_key = format!(
            "{}:{}",
            self.data.settings.ambience_enabled, self.data.settings.room
        );
        if ambience_key != self.last_ambience {
            self.last_ambience = ambience_key;
            self.ambience = None;
            self.audio.remove_remote("ambience");
            if self.data.settings.ambience_enabled {
                self.start_output();
                self.ambience = Some(music::MusicPlayer::start_looped(
                    asset_path(if self.data.settings.room == "donjon" {
                        "audio/dungeon.wav"
                    } else {
                        "audio/ambience-tavern-fire.wav"
                    })
                    .to_string_lossy()
                    .into(),
                ));
            }
        }
        let audio_errors = self.audio.errors();
        if let Some(e) = audio_errors.last() {
            self.status = e.clone();
            if self.data.settings.audio_recovery
                && self.audio_recover_at.is_none()
                && self.audio.is_running()
            {
                self.audio_recover_capture = self.audio.is_capturing();
                self.audio_recover_attempts = 0;
                self.audio_recover_at = Some(Instant::now() + Duration::from_secs(2));
                self.audio.stop();
                self.mic_active = false;
                self.capture.clear();
            }
        }
        if self.audio_recover_at.is_some_and(|at| Instant::now() >= at) {
            if !self.data.settings.audio_recovery {
                self.audio_recover_at = None;
            } else {
                let result = if self.audio_recover_capture {
                    self.audio.start(
                        Some(&self.data.settings.input_device),
                        Some(&self.data.settings.output_device),
                    )
                } else {
                    self.audio
                        .start_output(Some(&self.data.settings.output_device))
                };
                match result {
                    Ok(()) => {
                        self.mic_active = self.audio.is_capturing();
                        self.audio_recover_at = None;
                        self.status = "Périphériques audio retrouvés.".into();
                    }
                    Err(e) => {
                        self.audio_recover_attempts += 1;
                        self.audio_recover_at = (self.audio_recover_attempts < 10)
                            .then(|| Instant::now() + Duration::from_secs(3));
                        self.status = if self.audio_recover_at.is_some() {
                            format!("Audio en attente du périphérique : {e}")
                        } else {
                            format!("Audio indisponible : {e}. Réessayez dans Ma voix.")
                        };
                    }
                }
            }
        }
        if !self.mic_active
            && self.network.is_none()
            && self.ambience.is_none()
            && self.effect.is_none()
            && self.music.is_none()
            && self.audio.has_output()
            && self.audio.pending_audio() == 0
        {
            self.audio.stop();
        }
        if self.last_save.elapsed() > Duration::from_secs(5) {
            self.sync_settings();
            if self.diagnostic_session {
                let state = serde_json::json!({
                    "connected": !self.identity.is_empty(),
                    "microphone": self.mic_active,
                    "participants": self.people.len(),
                    "musicPositionMs": self.jukebox.position_ms,
                    "musicPaused": self.jukebox.paused,
                    "youtubeOpen": false,
                    "musicBackend": "native-audio",
                    "musicSource": self.jukebox.current.as_ref().map(|song| &song.source),
                    "status": self.status,
                    "atMs": protocol::now_ms()
                });
                if let Ok(bytes) = serde_json::to_vec_pretty(&state) {
                    let _ =
                        std::fs::write(self.file.with_file_name("diagnostic-state.json"), bytes);
                }
            }
            // Serialised and written off this thread, and only when something changed.
            self.saver.autosave(&self.data);
            if let Some(e) = self.saver.error() {
                self.status = e
            }
            self.last_save = Instant::now();
        }
        if let Some(result) = self
            .character_worker
            .as_ref()
            .and_then(|r| r.try_recv().ok())
        {
            self.character_worker = None;
            match result {
                Ok(value) => self.receive_character(value),
                Err(e) => {
                    let current = self.character_context.take().is_some_and(|context| {
                        context.matches(
                            self.selected_card.as_ref().map(|card| card.id),
                            &self.character_first,
                            &self.character_last,
                            &self.extras_section,
                            self.extras_id,
                            &self.character_api,
                            &self.window,
                        )
                    });
                    if current {
                        self.status = e;
                    }
                }
            }
        }
    }
    fn update_people(&mut self, people: Vec<Participant>) {
        let old = self.people.len();
        let changed = old != people.len();
        let known: std::collections::BTreeSet<_> =
            self.people.iter().map(|p| p.id.clone()).collect();
        for p in &people {
            if !known.contains(&p.id) {
                self.data.chat.add(ChatEntry {
                    image: None,
                    room: self.data.settings.room.clone(),
                    kind: "join".into(),
                    name: p.profile.name.clone(),
                    text: match p.profile.entrance.as_str() {
                        "hero" => "fait une entrée héroïque !",
                        "sneak" => "se glisse discrètement dans la salle…",
                        "toast" => "arrive avec une tournée !",
                        "none" => "a rejoint le salon",
                        _ => "pousse la porte de la Taverne.",
                    }
                    .into(),
                    at: protocol::now_ms(),
                    loot: None,
                });
            }
        }
        for p in &self.people {
            if !people.iter().any(|n| n.id == p.id) {
                self.audio.remove_remote(&p.id);
                self.data.chat.add(ChatEntry {
                    image: None,
                    room: self.data.settings.room.clone(),
                    kind: "leave".into(),
                    name: p.profile.name.clone(),
                    text: "quitte le salon".into(),
                    at: protocol::now_ms(),
                    loot: None,
                });
            }
        }
        self.people = people;
        let seen: Vec<_> = self
            .people
            .iter()
            .filter_map(|p| {
                p.profile
                    .character
                    .clone()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .map(|c| (p.profile.name.clone(), c))
            })
            .collect();
        self.data.companions.observe(&seen);
        if changed && self.data.settings.movement_enabled {
            self.play_effect(
                if self.people.len() > old {
                    "arrival-tavern.wav"
                } else {
                    "departure-tavern.wav"
                },
                self.data.settings.movement_volume,
            );
        }
    }
    fn play_effect(&mut self, file: &str, volume: f32) {
        if self.deafened {
            return;
        }
        self.start_output();
        self.audio.remove_remote("effect");
        self.audio.set_remote_volume("effect", volume);
        self.effect = Some(music::MusicPlayer::start(
            asset_path(&format!("audio/{file}"))
                .to_string_lossy()
                .into(),
            0,
        ));
    }
    fn publish_music(&mut self) {
        self.last_music_sync = Instant::now();
        self.jukebox.revision += 1;
        self.jukebox.changed_at_ms = protocol::now_ms();
        self.send(ClientMessage::Jukebox {
            state: self.jukebox.clone(),
        });
    }
    fn next_song(&mut self) {
        self.music = None;
        if self.jukebox.host != self.identity || self.identity.is_empty() {
            return;
        }
        self.jukebox.current = if self.jukebox.queue.is_empty() {
            None
        } else {
            Some(self.jukebox.queue.remove(0))
        };
        self.jukebox.position_ms = 0;
        self.jukebox.paused = false;
        self.play_current();
        self.publish_music();
    }
    fn play_current(&mut self) {
        if self.identity.is_empty() || self.jukebox.host != self.identity {
            return;
        }
        let Some(mut song) = self.jukebox.current.clone() else {
            return;
        };
        let youtube_id = youtube::source_id(&song.source).map(str::to_string);
        if let Some(id) = &youtube_id {
            // 0.2.6/0.2.7 receivers treat this as a regular music track and never
            // launch their official video player for this distinct source.
            song.source = format!("youtube-audio:{id}");
            self.jukebox.current = Some(song.clone());
        }
        self.start_output();
        if !self.audio.has_output() {
            self.fail_music(format!(
                "Impossible d’ouvrir la sortie audio : {}",
                self.status
            ));
            return;
        }
        self.jukebox_ui.playback_error = None;
        self.music = Some(if let Some(id) = youtube_id {
            music::MusicPlayer::start_youtube(id, self.jukebox.position_ms)
        } else {
            music::MusicPlayer::start(song.source.clone(), self.jukebox.position_ms)
        });
        self.status = format!("Préparation musicale sur ce PC : {}", song.title);
    }
    fn search_online(&mut self) {
        if self.music_search_worker.is_some() {
            return;
        }
        let query = self.music_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.jukebox_ui.search_error = None;
        self.jukebox_ui.searched = false;
        self.music_results.clear();
        let (tx, rx) = mpsc::channel();
        self.music_search_worker = Some(rx);
        self.status = "Recherche musicale sur ce PC…".into();
        std::thread::spawn(move || {
            let _ = tx.send(local_youtube::search(&query));
        });
    }
    fn send_chat(&mut self) {
        if self.chat_images.busy() {
            return;
        }
        let text = self
            .chat_input
            .lines()
            .map(|line| model::clean_text(line, 1000))
            .collect::<Vec<_>>()
            .join("\n")
            .chars()
            .take(1000)
            .collect::<String>();
        if let Some(image) = self.chat_images.draft.clone() {
            if self.try_send(ClientMessage::Image { image, text }) {
                self.chat_images.draft = None;
                self.chat_input.clear();
            }
        } else if !text.is_empty() {
            if self.try_send(ClientMessage::Chat { text, loot: None }) {
                self.chat_input.clear();
            }
        }
    }
    fn request_character(&mut self, section: &str, id: Option<u64>) {
        if self.character_worker.is_some() {
            return;
        }
        self.extras_section = section.into();
        self.extras_id = id.unwrap_or(0);
        self.character_context = Some(CharacterLoadContext {
            section: section.to_string(),
            id,
            card: self.selected_card.clone(),
            first_name: self.character_first.clone(),
            surname: self.character_last.clone(),
            api: self.character_api.clone(),
            window: self.window.clone(),
        });
        let address = self.character_api.clone();
        let code = self.code.clone();
        let first = self.character_first.clone();
        let last = self.character_last.clone();
        let section = section.to_string();
        let (tx, rx) = mpsc::channel();
        self.character_worker = Some(rx);
        self.status = "Chargement du personnage…".into();
        std::thread::spawn(move || {
            let request = characters::CharacterRequest {
                api: address,
                code,
                first_name: first,
                surname: last,
                section: if section == "profile" {
                    None
                } else {
                    Some(section)
                },
                id,
            };
            let result = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| e.to_string())
                .and_then(|client| characters::execute(&client, &request));
            let _ = tx.send(result);
        });
    }
    fn receive_character(&mut self, value: serde_json::Value) {
        let Some(context) = self.character_context.take() else {
            return;
        };
        let current = context.matches(
            self.selected_card.as_ref().map(|card| card.id),
            &self.character_first,
            &self.character_last,
            &self.extras_section,
            self.extras_id,
            &self.character_api,
            &self.window,
        );
        if context.section != "profile" {
            if let Some(card) = &context.card {
                let key = model::ExtrasCache::key(card, &context.section, context.id);
                if let Err(error) = self.data.extras.put(key, value.clone()) {
                    if current {
                        self.status = error;
                        return;
                    }
                }
            }
        }
        // Completed data may enrich its captured cache entry, but never restore an old screen.
        if !current {
            return;
        }
        self.status = "Données reçues".into();
        if self.extras_section == "profile" {
            let candidate = value
                .get("card")
                .or_else(|| value.get("character"))
                .or_else(|| value.get("data"))
                .unwrap_or(&value)
                .clone();
            match serde_json::from_value::<model::Card>(candidate) {
                Ok(card) => {
                    self.selected_card = Some(card);
                    self.extras_value = None;
                }
                Err(e) => self.status = format!("Fiche incompatible : {e}"),
            }
        } else {
            self.extras_value = Some(value);
        }
    }
}
fn asset_path(relative: &str) -> std::path::PathBuf {
    if let Some(name) = relative.strip_prefix("audio/") {
        return std::path::PathBuf::from(format!("builtin:{name}"));
    }
    let executable = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_default()
        .join("assets")
        .join(relative);
    if executable.exists() {
        executable
    } else {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(relative)
    }
}
fn music_time(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}
fn option_label(value: &str) -> &str {
    match value {
        "all" => "Tous",
        "message" => "Messages",
        "image" => "Images",
        "loot" => "Objets",
        "join" => "Arrivées",
        "leave" => "Départs",
        "cheers" => "Chopes",
        "main" => "Main en premier",
        "name" => "Nom",
        "level" => "Niveau",
        "door" => "Pousser la porte",
        "hero" => "Entrée héroïque",
        "sneak" => "Arrivée discrète",
        "toast" => "Offrir une tournée",
        "none" => "Sans annonce",
        "" => "Sans rôle",
        other => other,
    }
}
fn select(ui: &mut egui::Ui, label: &str, value: &mut String, options: &[&str]) {
    egui::ComboBox::from_id_salt(label)
        .selected_text(option_label(value.as_str()))
        .show_ui(ui, |ui| {
            for option in options {
                ui.selectable_value(value, (*option).to_string(), option_label(option));
            }
        });
}
/// Wait before automatic attempt number `attempt` (0 is the first): 1, 2, 5, 10 s, then 30 s
/// for about ten minutes, then nothing.
fn rejoin_delay(attempt: u32) -> Option<Duration> {
    match attempt {
        0 => Some(Duration::from_secs(1)),
        1 => Some(Duration::from_secs(2)),
        2 => Some(Duration::from_secs(5)),
        3 => Some(Duration::from_secs(10)),
        4..=23 => Some(Duration::from_secs(30)),
        _ => None,
    }
}
/// A refusal by the server, a removal or the same identity joining elsewhere must not be
/// answered by coming back in a loop.
fn should_rejoin(reason: &str) -> bool {
    !["Admission refusée", "DuplicateIdentity", "ParticipantRemoved", "RoomDeleted"]
        .iter()
        .any(|stop| reason.contains(stop))
}
#[cfg(test)]
mod rejoin_tests {
    use super::*;
    #[test]
    fn delays_grow_then_stop_after_about_ten_minutes() {
        let delays: Vec<u64> = (0..30)
            .map_while(rejoin_delay)
            .map(|d| d.as_secs())
            .collect();
        assert_eq!(&delays[..5], [1, 2, 5, 10, 30]);
        assert_eq!(delays.len(), 24);
        let total: u64 = delays.iter().sum();
        assert!((600..=660).contains(&total), "{total}");
        assert!(rejoin_delay(24).is_none());
    }
    #[test]
    fn refusals_and_takeovers_are_not_retried() {
        assert!(should_rejoin("Connexion média fermée : SignalClose"));
        assert!(should_rejoin("Délai de connexion média dépassé"));
        assert!(should_rejoin("Le serveur ne répond plus"));
        assert!(!should_rejoin("Admission refusée (401 Unauthorized)"));
        assert!(!should_rejoin("Connexion média fermée : DuplicateIdentity"));
        assert!(!should_rejoin("Connexion média fermée : ParticipantRemoved"));
        assert!(!should_rejoin("Connexion média fermée : RoomDeleted"));
    }
}
/// Where the data shown by La Taverne comes from. Third-party addons are read on the player's
/// own PC when installed; none of their data is bundled with La Taverne.
const CREDITS: &[&str] = &[
    "La Taverne lit d’abord ce que le jeu fournit lui-même, par son propre addon.",
    "Quêtes de donjon : addon ForeverDungeonJournal, s’il est installé chez vous.",
    "Prix relevés en jeu : hôtel des ventes affiché et addon Auctionator, s’il est installé.",
    "Prix et historique en ligne : AHledger (ahledger.com), conservés le temps permis par le service, jamais archivés.",
    "Fiches de personnages : API Blizzard Forever, par le serveur du groupe. Aperçus d’objets : Wowhead.",
    "Les addons tiers sont lus s’ils sont présents, jamais recopiés. Sans eux, la fonction concernée s’efface.",
    "La Taverne n’est pas affiliée à Blizzard Entertainment ni aux auteurs de ces addons et services.",
    "Bibliothèques logicielles : voir docs/DEPENDENCIES.md et le dossier licenses.",
];
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.sync_mute();
        if let Some(binding) = self.mic_hotkey.poll() {
            self.data.settings.mic_shortcut = binding;
            if let Err(error) = self.saver.save_now(&self.data) {
                self.mic_hotkey.error =
                    Some(format!("Raccourci appliqué, mais non mémorisé : {error}"));
            }
        }
        // Windows launcher show flags can override the initial window attributes.
        // Apply once after the window has actually been shown, never on later restores.
        if self.startup_frames < 3 {
            self.startup_frames += 1;
            if self.startup_frames == 3
                && (self.render_check.is_none()
                    || std::env::var_os("TAVERNE_NATIVE_RENDER_MAXIMIZED").is_some())
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }
        if self.splash.show(
            ctx,
            &self.textures["taverne"],
            &self.textures["tavern-emblem"],
        ) {
            return;
        }
        if let Some(mut check) = self.render_check.take() {
            check.before(self, ctx);
            self.render_check = Some(check);
        }
        self.tick(ctx);
        self.chat_images.poll(ctx);
        self.refresh_avatar_textures(ctx);
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::D)
        }) {
            self.deafened = !self.deafened;
        }
        if let Some(warning) = self.data_warning.clone() {
            egui::TopBottomPanel::top("data-warning").show(ctx, |ui| {
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(GOLD, "Données :");
                    ui.label(warning);
                    if ui.button("Compris").clicked() {
                        self.data_warning = None;
                    }
                });
                ui.add_space(6.);
            });
        }
        // The application updates itself; the addon in the game folder does not. Say so.
        if let Some((installed, bundled)) = self
            .addon_panel
            .outdated_addon()
            .filter(|_| !self.addon_warning_dismissed && self.render_check.is_none())
        {
            egui::TopBottomPanel::top("addon-warning").show(ctx, |ui| {
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(GOLD, "Addon WoW :");
                    ui.label(format!(
                        "la version installée dans le jeu ({installed}) est plus ancienne que celle de l’application ({bundled}). Certains relevés manquent tant qu’elle n’est pas mise à jour."
                    ));
                    if ui
                        .add_enabled(
                            !self.addon_panel.install_busy(),
                            egui::Button::new("Mettre à jour l’addon"),
                        )
                        .clicked()
                    {
                        self.addon_panel.update_addon();
                    }
                    if ui.small_button("Plus tard").clicked() {
                        self.addon_warning_dismissed = true;
                    }
                });
                let status = self.addon_panel.install_status();
                if !status.is_empty() {
                    ui.colored_label(GOLD, RichText::new(status).strong());
                }
                ui.add_space(6.);
            });
        }
        egui::TopBottomPanel::top("header")
            .exact_height(70.)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add(egui::Image::new((
                        self.textures["tavern-emblem"].id(),
                        egui::vec2(52., 52.),
                    )));
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("LA TAVERNE")
                                .font(ui_theme::fantasy_font(20.))
                                .color(GOLD),
                        );
                        if self.window == "craft" {
                            if ui.small_button("← Retour au salon").clicked() {
                                self.window.clear();
                            }
                        } else {
                            ui.label(RichText::new("VOTRE FEU DE CAMP").size(10.).color(MUTED));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (name, title) in [
                            ("connection", "Réglages"),
                            ("companions", "Compagnons"),
                            ("craft", "Atelier"),
                            ("jukebox", "Jukebox"),
                        ] {
                            if ui_theme::navigation_button(
                                ui,
                                name,
                                title,
                                self.window == name,
                                self.textures[name].id(),
                            )
                            .clicked()
                            {
                                self.window = name.into();
                            }
                        }
                    });
                });
            });
        egui::TopBottomPanel::bottom("controls")
            .min_height(84.)
            .show(ctx, |ui| {
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.colored_label(
                            GOLD,
                            if self.muted {
                                "Micro coupé"
                            } else if self.mic_active {
                                "Micro actif"
                            } else {
                                "Micro inactif"
                            },
                        );
                        ui.label(&self.status);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.network.is_some() {
                            if ui_theme::control_button(
                                ui,
                                "Quitter le salon",
                                self.textures["room-entry"].id(),
                                false,
                                true,
                            )
                            .clicked()
                            {
                                self.leave();
                            }
                        } else if ui
                            .add_enabled_ui(self.connecting.is_none(), |ui| {
                                ui_theme::control_button(
                                    ui,
                                    if self.connecting.is_some() {
                                        "Connexion…"
                                    } else if self.rejoin.is_some() {
                                        "Arrêter les tentatives"
                                    } else {
                                        "Entrer dans le salon"
                                    },
                                    self.textures["room-entry"].id(),
                                    false,
                                    true,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            if self.rejoin.is_some() {
                                self.leave();
                            } else {
                                self.connect();
                            }
                        }
                        if ui_theme::control_button(
                            ui,
                            if self.deafened {
                                "Réactiver l’écoute"
                            } else {
                                "Couper l’écoute"
                            },
                            self.textures["listening"].id(),
                            self.deafened,
                            false,
                        )
                        .clicked()
                        {
                            self.deafened = !self.deafened;
                        }
                        if ui_theme::control_button(
                            ui,
                            if self.muted {
                                "Réactiver le micro"
                            } else {
                                "Couper le micro"
                            },
                            self.textures["microphone"].id(),
                            self.muted,
                            false,
                        )
                        .on_hover_text(self.mic_hotkey.hint())
                        .clicked()
                        {
                            self.audio.mute_control().toggle();
                            self.sync_mute();
                        }
                    });
                });
            });
        if self.window != "craft" {
            egui::SidePanel::left("rooms")
                .exact_width(216.)
                .show(ctx, |ui| {
                    ui.add_space(20.);
                    ui.colored_label(MUTED, "LES SALONS");
                    for (room, title, caption) in [
                        ("taverne", "La Taverne", "Autour du feu"),
                        ("donjon", "Le Donjon", "Prêts pour l’aventure"),
                    ] {
                        ui.add_space(10.);
                        if ui
                            .add_sized(
                                [190., 66.],
                                egui::Button::image_and_text(
                                    egui::Image::new((
                                        self.textures[room].id(),
                                        egui::vec2(42., 42.),
                                    ))
                                    .corner_radius(6),
                                    RichText::new(format!("{title}\n{caption}")).size(14.),
                                )
                                .selected(self.data.settings.room == room),
                            )
                            .clicked()
                        {
                            self.switch_room(room);
                        }
                    }
                    ui.add_space(25.);
                    for (name, title) in [
                        ("voice", "Ma voix"),
                        ("ambience", "Ambiances"),
                        ("profile", "Mon profil"),
                        ("character", "Mon personnage"),
                    ] {
                        if ui_theme::navigation_button(
                            ui,
                            name,
                            title,
                            self.window == name,
                            self.textures[name].id(),
                        )
                        .clicked()
                        {
                            if name == "character" {
                                self.selected_card = self.data.roster.selected().cloned();
                                self.extras_value = None;
                                if let Some(card) = &self.selected_card {
                                    self.character_first = card.name.clone();
                                    self.character_last = card.surname.clone();
                                }
                            }
                            self.window = name.into();
                        }
                    }
                    ui.add_space(25.);
                    ui.colored_label(GOLD, &self.data.settings.name);
                    ui.label(format!(
                        "{} · {}",
                        self.data.settings.race, self.data.settings.class_name
                    ));
                    ui.label(
                        RichText::new(concat!("Client natif · ", env!("CARGO_PKG_VERSION")))
                            .size(11.)
                            .color(MUTED),
                    );
                });
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.updates.has_update() {
                ui.horizontal(|ui| {
                    ui.colored_label(GOLD, &self.updates.message);
                    if ui.button("Ouvrir la mise à jour").clicked() {
                        self.window = "connection".into();
                    }
                });
            }
            if self.window == "craft" {
                self.draw_workshop(ui);
                return;
            }
            ui.add_space(10.);
            let room = self.data.settings.room.clone();
            let available = ui.available_width();
            let height = if ui.available_height() < 540. {
                126.
            } else {
                150.
            };
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(available, height), egui::Sense::hover());
            if let Some(texture) = self.textures.get(&room) {
                ui.painter().image(
                    texture.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0., 0.2), egui::pos2(1., 0.75)),
                    Color32::WHITE,
                );
            }
            let mut shade = egui::Mesh::default();
            shade.colored_vertex(
                rect.left_top(),
                Color32::from_rgba_unmultiplied(9, 24, 28, 238),
            );
            shade.colored_vertex(
                rect.right_top(),
                Color32::from_rgba_unmultiplied(9, 24, 28, 52),
            );
            shade.colored_vertex(
                rect.right_bottom(),
                Color32::from_rgba_unmultiplied(9, 24, 28, 52),
            );
            shade.colored_vertex(
                rect.left_bottom(),
                Color32::from_rgba_unmultiplied(9, 24, 28, 238),
            );
            shade.add_triangle(0, 1, 2);
            shade.add_triangle(0, 2, 3);
            ui.painter().add(egui::Shape::mesh(shade));
            ui.painter().text(
                rect.left_top() + egui::vec2(24., 22.),
                egui::Align2::LEFT_TOP,
                "VOTRE ESCALE ENTRE DEUX AVENTURES",
                egui::FontId::proportional(11.),
                GOLD,
            );
            ui.painter().text(
                rect.left_top() + egui::vec2(24., 48.),
                egui::Align2::LEFT_TOP,
                if room == "taverne" {
                    "La Taverne"
                } else {
                    "Le Donjon"
                },
                ui_theme::fantasy_font(34.),
                Color32::WHITE,
            );
            ui.painter().text(
                rect.left_top() + egui::vec2(24., 102.),
                egui::Align2::LEFT_TOP,
                "Un salon privé, entre compagnons.",
                egui::FontId::proportional(14.),
                Color32::LIGHT_GRAY,
            );
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} / 10 compagnons", self.people.len()));
                if ui
                    .add_enabled(
                        self.network.is_some()
                            && self
                                .last_cheers
                                .is_none_or(|at| at.elapsed() > Duration::from_secs(5)),
                        egui::Button::new("Lever ma chope"),
                    )
                    .clicked()
                {
                    if self.try_send(ClientMessage::Cheers) {
                        self.last_cheers = Some(Instant::now());
                    }
                }
                self.draw_screen_button(ui);
                if ui
                    .checkbox(&mut self.ready, "Prêt pour l’aventure")
                    .changed()
                {
                    self.data.character.ready = self.ready;
                }
                select(ui, "role", &mut self.role, model::ROLES);
                ui.add(
                    egui::TextEdit::singleline(&mut self.goal)
                        .hint_text("Envie du moment")
                        .desired_width(170.)
                        .char_limit(80),
                );
            });
            if !self.notice.is_empty() {
                ui.colored_label(GOLD, &self.notice);
            }
            self.draw_screen_banner(ui);
            self.draw_room_content(ui);
        });
        self.draw_window(ctx);
        self.draw_screen_windows(ctx);
        self.chat_images.viewer(ctx);
        if let Some(check) = self.render_check.as_mut() {
            check.after(ctx);
        }
        if self.clear_chat_confirmation {
            egui::Window::new("Effacer le fil sur ce PC ?")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Les messages de ce salon seront retirés de votre historique local.");
                    ui.horizontal(|ui| {
                        if ui.button("Annuler").clicked() {
                            self.clear_chat_confirmation = false;
                        }
                        if ui.button("Effacer mon historique").clicked() {
                            self.data.chat.clear(&self.data.settings.room);
                            self.clear_chat_confirmation = false;
                        }
                    });
                });
        }
        ctx.request_repaint_after(Duration::from_millis(
            if self.network.is_some() || self.mic_active || self.audio.has_output() {
                16
            } else {
                100
            },
        ));
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.leave();
        self.audio.stop();
        if let Err(error) = self.craft_panel.workshop.shutdown() {
            eprintln!("Historique AH : {error}");
        }
        self.ambience = None;
        self.effect = None;
        self.sync_settings();
        self.saver.shutdown(&self.data);
    }
}
impl App {
    fn sync_mute(&mut self) {
        let state = self.audio.mute_state();
        if state != self.mute_state {
            // Clear unsent UI-side audio even after a rapid mute then unmute.
            self.capture.clear();
            self.speakers.remove(&self.identity);
            self.mute_state = state;
        }
        self.muted = state & 1 != 0;
    }
    fn draw_window(&mut self, ctx: &egui::Context) {
        if self.window.is_empty() {
            return;
        }
        if self.window == "craft" {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.window.clear();
            }
            return;
        }
        if self.window == "character" {
            let mut open = true;
            let rect = ctx.content_rect();
            let content_size = egui::vec2(
                (rect.width() - 96.).min(1080.),
                (rect.height() - 135.).min(750.),
            );
            egui::Window::new("Le carnet d’aventures")
                .id(egui::Id::new("adventure-workspace-v4"))
                .frame(ui_theme::dialog_frame())
                .open(&mut open)
                .default_pos(rect.min + egui::vec2(18., 18.))
                .default_size(content_size)
                .max_size(content_size)
                .min_width(620.)
                .min_height(360.)
                .constrain_to(rect)
                .resizable(true)
                .show(ctx, |ui| {
                    let size = ui.available_size().min(content_size);
                    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(area));
                    body.set_clip_rect(area);
                    self.draw_characters(&mut body);
                });
            if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.window.clear();
            }
            return;
        }
        let mut open = true;
        let title = match self.window.as_str() {
            "connection" => "Réglages de connexion",
            "profile" => "Mon profil",
            "voice" => "Ma voix",
            "ambience" => "Ambiances",
            "jukebox" => "Jukebox partagé",
            "character" => "Personnages et aventures",
            "character_legacy" => "Fiches du salon",
            "friend" => "Aventures des compagnons",
            "companions" => "Carnet de compagnons",
            "craft" => "Atelier et hôtel des ventes",
            _ => "La Taverne",
        };
        egui::Window::new(title)
            .frame(ui_theme::dialog_frame())
            .id(egui::Id::new(if self.window == "jukebox" {
                "jukebox-window"
            } else if self.window == "voice" {
                "voice-controls-v2"
            } else if self.window == "craft" {
                "atelier-window-v1"
            } else if matches!(self.window.as_str(), "character" | "friend") {
                "character-adventures-window"
            } else {
                "options-window"
            }))
            .open(&mut open)
            .default_width(if self.window == "voice" {
                720.
            } else if self.window == "craft" {
                (ctx.content_rect().width() - 80.).clamp(580., 900.)
            } else if matches!(self.window.as_str(), "character" | "friend") {
                (ctx.content_rect().width() - 100.).clamp(580., 820.)
            } else if self.window == "jukebox" {
                640.
            } else {
                580.
            })
            .default_height(if self.window == "voice" {
                (ctx.content_rect().height() - 150.).clamp(360., 650.)
            } else if self.window == "craft" {
                (ctx.content_rect().height() - 100.).clamp(400., 760.)
            } else if self.window == "jukebox" {
                (ctx.content_rect().height() - 160.).clamp(360., 600.)
            } else if matches!(self.window.as_str(), "character" | "friend") {
                (ctx.content_rect().height() - 140.).clamp(360., 700.)
            } else {
                480.
            })
            .resizable(true)
            .show(ctx, |ui| {
                let banner = match self.window.as_str() {
                    "ambience" => Some((
                        "ambience",
                        "Au rythme de la taverne",
                        "Feu de cheminée, arrivées et chopes : composez votre ambiance.",
                    )),
                    "profile" => Some((
                        "profile",
                        "Votre place au coin du feu",
                        "Choisissez votre nom, votre portrait et votre annonce d’entrée.",
                    )),
                    "character" => None,
                    "companions" => Some((
                        "companions",
                        "Les visages familiers",
                        "Retrouvez vos compagnons et gardez vos favoris à portée de main.",
                    )),
                    "voice" => None,
                    "jukebox" => Some((
                        "jukebox",
                        "La musique du salon",
                        "Cherchez un titre, puis cliquez sur Lire. Tout le salon en profite.",
                    )),
                    "craft" => Some((
                        "craft",
                        "L’atelier des compagnons",
                        "Préparez vos fabrications, vos composants et vos achats.",
                    )),
                    "connection" => Some((
                        "connection",
                        "Préparer votre escale",
                        "Connexion, préférences et mises à jour de La Taverne.",
                    )),
                    _ => None,
                };
                if let Some((key, heading, subtitle)) = banner {
                    ui_theme::dialog_banner(ui, self.textures[key].id(), heading, subtitle);
                }
                egui::ScrollArea::vertical()
                    .id_salt(("dialog-body", self.window.clone()))
                    .show(ui, |ui| match self.window.as_str() {
                        "connection" => {
                            ui_theme::section_heading(ui, "Rejoindre les compagnons");
                            ui.label("Adresse du serveur natif");
                            ui.text_edit_singleline(&mut self.data.settings.server);
                            ui.label(
                            "Essai local : tcp://127.0.0.1:8790 · Distant : https://votre-instance",
                        );
                            ui.label("Code du groupe");
                            ui.add(egui::TextEdit::singleline(&mut self.code).password(true));
                            ui.checkbox(
                                &mut self.data.settings.auto_connect,
                                "Me reconnecter au lancement",
                            );
                            ui.horizontal(|ui| {
                                if ui.button("Mémoriser dans Windows").clicked() {
                                    self.status = match credentials::save(&self.code) {
                                        Ok(()) => "Code mémorisé dans le coffre Windows.".into(),
                                        Err(e) => e,
                                    };
                                }
                                if ui.button("Oublier le code").clicked() {
                                    self.status = match credentials::forget() {
                                        Ok(()) => {
                                            self.code.clear();
                                            "Code oublié.".into()
                                        }
                                        Err(e) => e,
                                    };
                                }
                            });
                            ui.separator();
                            ui.collapsing("Adresses avancées", |ui| {
                                ui.checkbox(
                                    &mut self.data.settings.unified_api,
                                    "Utiliser le même serveur pour toutes les fonctions",
                                );
                                ui.add_enabled_ui(!self.data.settings.unified_api, |ui| {
                                    ui.label("Serveur des personnages");
                                    ui.text_edit_singleline(&mut self.character_api);
                                    ui.label("Serveur du jukebox");
                                    ui.text_edit_singleline(&mut self.data.settings.music_api);
                                });
                            });
                            ui.label("Utilisez l’adresse transmise pour votre groupe.");
                            ui.add(
                                egui::Slider::new(&mut self.data.settings.master_volume, 0.0..=1.)
                                    .text("Volume de sortie"),
                            );
                            if ui.button("Enregistrer les réglages").clicked() {
                                self.sync_settings();
                                self.status = match self.saver.save_now(&self.data) {
                                    Ok(()) => "Réglages enregistrés.".into(),
                                    Err(e) => e,
                                };
                            }
                            ui.separator();
                            self.updates.ui(ui, &mut self.data.settings);
                            ui.separator();
                            egui::CollapsingHeader::new("Mémoire du groupe").show(ui, |ui| {
                                let (members, characters, mine) = self.group.summary();
                                ui.label(format!(
                                    "{members} membre(s) · {characters} personnage(s) publié(s), dont {mine} à vous."
                                ));
                                ui.small("Pour publier un personnage : Mon personnage → sa fiche → « Publier ce personnage dans la mémoire du groupe ». Rien n’est publié sans cette case. Une fiche non mise à jour pendant 90 jours est retirée.");
                                if !self.group.status.is_empty() {
                                    ui.colored_label(GOLD, &self.group.status);
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if self.group_forget_confirm {
                                        if ui.button("Confirmer : tout retirer").clicked() {
                                            self.addon_panel.unpublish_all();
                                            self.group.forget();
                                            self.group_forget_confirm = false;
                                        }
                                        if ui.small_button("Garder").clicked() {
                                            self.group_forget_confirm = false;
                                        }
                                    } else if ui.button("Tout retirer du serveur…").clicked() {
                                        self.group_forget_confirm = true;
                                    }
                                });
                                ui.add_space(6.);
                                ui.strong("Clé de groupe");
                                ui.small("Elle prouve que vos inscriptions et votre fiche sont les vôtres. Copiez-la avant de changer de PC ou de réinstaller, puis collez-la ici sur le nouveau. Ne la donnez à personne.");
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button("Copier ma clé de groupe").clicked() {
                                        ui.ctx().copy_text(self.group.token().to_string());
                                        self.group.status = "Clé copiée. Gardez-la en lieu sûr.".into();
                                    }
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.group_key_draft)
                                            .hint_text("Coller une clé venant d’un autre PC")
                                            .password(true)
                                            .char_limit(64)
                                            .desired_width(230.),
                                    );
                                    if ui
                                        .add_enabled(
                                            !self.group_key_draft.trim().is_empty(),
                                            egui::Button::new("Utiliser cette clé"),
                                        )
                                        .clicked()
                                    {
                                        match ui_calendar::replace_identity(&self.group_key_draft) {
                                            Ok(token) => {
                                                self.addon_panel.set_identity(token.clone());
                                                self.group.set_token(token);
                                                self.group_key_draft.clear();
                                                self.group.status = "Clé adoptée. L’ancienne est conservée dans le dossier de données.".into();
                                            }
                                            Err(error) => self.group.status = error,
                                        }
                                    }
                                });
                            });
                            egui::CollapsingHeader::new("Sources et remerciements").show(
                                ui,
                                |ui| {
                                    for line in CREDITS {
                                        ui.label(*line);
                                    }
                                    ui.hyperlink_to("Prices from AHledger", "https://ahledger.com");
                                },
                            );
                        }
                        "profile" => {
                            ui_theme::section_heading(ui, "Votre identité");
                            ui.label("Nom affiché");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.data.settings.name)
                                    .char_limit(32),
                            );
                            ui.horizontal(|ui| {
                                select(ui, "race", &mut self.data.settings.race, model::RACES);
                                select(
                                    ui,
                                    "class",
                                    &mut self.data.settings.class_name,
                                    model::CLASSES,
                                );
                            });
                            ui.separator();
                            ui_theme::section_heading(ui, "Votre portrait");
                            ui.horizontal_wrapped(|ui| {
                                for key in [
                                    "orc-warrior",
                                    "orc-warlock",
                                    "tauren-druid",
                                    "undead-rogue",
                                    "troll-hunter",
                                    "eolide-shaman",
                                ] {
                                    if let Some(tex) = self.textures.get(key) {
                                        if ui
                                            .add(
                                                egui::Button::image(
                                                    egui::Image::new(tex)
                                                        .fit_to_exact_size(egui::vec2(76., 76.)),
                                                )
                                                .selected(self.data.settings.avatar == key),
                                            )
                                            .clicked()
                                        {
                                            self.data.settings.avatar = key.into();
                                        }
                                    }
                                }
                            });
                            self.avatar_controls(ui);
                            if ui.button("Afficher mon initiale").clicked() {
                                self.data.settings.avatar.clear();
                            }
                            ui_theme::section_heading(ui, "Votre arrivée");
                            select(
                                ui,
                                "entrance",
                                &mut self.data.settings.entrance,
                                &["door", "hero", "sneak", "toast", "none"],
                            );
                        }
                        "voice" => self.draw_voice_controls(ui),
                        "ambience" => {
                            ui_theme::section_heading(ui, "Le souffle du lieu");
                            ui.checkbox(
                                &mut self.data.settings.ambience_enabled,
                                "Activer l’ambiance du salon",
                            );
                            ui.add(
                                egui::Slider::new(
                                    &mut self.data.settings.ambience_volume,
                                    0.0..=1.,
                                )
                                .text("Ambiance"),
                            );
                            ui_theme::section_heading(ui, "Les allées et venues");
                            ui.checkbox(
                                &mut self.data.settings.movement_enabled,
                                "Sons d’arrivée et de départ",
                            );
                            ui.add(
                                egui::Slider::new(
                                    &mut self.data.settings.movement_volume,
                                    0.0..=1.,
                                )
                                .text("Arrivées et départs"),
                            );
                            ui.horizontal(|ui| {
                                if ui.button("Écouter l’arrivée").clicked() {
                                    self.play_effect(
                                        "arrival-tavern.wav",
                                        self.data.settings.movement_volume,
                                    );
                                }
                                if ui.button("Écouter le départ").clicked() {
                                    self.play_effect(
                                        "departure-tavern.wav",
                                        self.data.settings.movement_volume,
                                    );
                                }
                            });
                            ui_theme::section_heading(ui, "À la vôtre");
                            ui.checkbox(&mut self.data.settings.cheers_enabled, "Son des chopes");
                            ui.add(
                                egui::Slider::new(&mut self.data.settings.cheers_volume, 0.0..=1.)
                                    .text("Chopes"),
                            );
                            if ui.button("Écouter les chopes").clicked() {
                                self.play_effect(
                                    "reaction-cheers.wav",
                                    self.data.settings.cheers_volume,
                                );
                            }
                        }
                        "jukebox" => self.draw_jukebox(ui),
                        "character" => self.draw_characters(ui),
                        "friend" => self.draw_friend(ui),
                        "character_legacy" => self.draw_shared_characters(ui),
                        "companions" => {
                            ui_theme::section_heading(ui, "Votre carnet");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.companion_search)
                                    .hint_text("Rechercher un compagnon"),
                            );
                            let entries = self
                                .data
                                .companions
                                .search(&self.companion_search)
                                .into_iter()
                                .cloned()
                                .collect::<Vec<_>>();
                            for entry in entries {
                                if let Some(card) = entry.character.card.clone() {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .button(if entry.favorite {
                                                "Favori"
                                            } else {
                                                "Favoriser"
                                            })
                                            .clicked()
                                        {
                                            self.data.companions.favorite(card.id);
                                        }
                                        if ui.button(card.display_name()).clicked() {
                                            self.character_first = card.name.clone();
                                            self.character_last = card.surname.clone();
                                            self.selected_card = Some(card.clone());
                                            self.extras_value = None;
                                            self.friend_view
                                                .open(entry.name.clone(), entry.character.clone());
                                            self.window = "friend".into();
                                        }
                                        ui.label(if self.data.companions.live.contains(&card.id) {
                                            "Dans ce salon"
                                        } else if self.network.is_some() {
                                            "Absent de ce salon"
                                        } else {
                                            "Présence inconnue"
                                        });
                                        if ui.small_button("Oublier").clicked() {
                                            self.data.companions.forget(card.id);
                                        }
                                    });
                                }
                            }
                            ui.separator();
                            if ui.button("Ajouter par nom de personnage").clicked() {
                                self.selected_card = None;
                                self.window = "character".into();
                            }
                        }
                        "craft" => self.draw_workshop(ui),
                        _ => {}
                    });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.window.clear();
        }
    }
    fn draw_workshop(&mut self, ui: &mut egui::Ui) {
        let snapshots = self.addon_panel.snapshots();
        let revision = self.addon_panel.snapshots_revision();
        if let Some(selection) = self.craft_panel.ui(
            ui,
            &mut self.data,
            &self.character_api,
            &self.code,
            &snapshots,
            revision,
        ) {
            let card = selection.card;
            self.character_first = card.name.clone();
            self.character_last = card.surname.clone();
            self.selected_card = Some(card);
            self.extras_id = selection.recipe_id;
            self.extras_section = "recipe".into();
            self.extras_value = self
                .data
                .extras
                .get(&format!("recipe:{}", selection.recipe_id))
                .cloned();
            if self.extras_value.is_none() {
                self.request_character("recipe", Some(selection.recipe_id));
            }
            self.craft_panel.workshop.select_api(selection.recipe_id);
        }
    }
    fn draw_characters(&mut self, ui: &mut egui::Ui) {
        self.addon_panel.configure_calendar(
            &self.character_api,
            &self.code,
            &self.data.settings.name,
        );
        let (browse, apply) = self.addon_panel.draw(
            ui,
            self.file_picker.is_pending(),
            self.selected_card.as_ref(),
        );
        if let Some(kind) = browse {
            self.file_picker.request(kind);
        }
        if let (Some(snapshot), Some(card)) = (apply, self.selected_card.as_mut()) {
            match ui_addon::apply_to_card(card, &snapshot) {
                Ok(()) => {
                    if let Some(stored) = self
                        .data
                        .roster
                        .characters
                        .iter_mut()
                        .find(|c| c.id == card.id)
                    {
                        *stored = card.clone();
                        self.data.character = self.data.roster.character(&self.role, &self.goal);
                    }
                    self.status = "Niveau et équipement actualisés depuis le relevé local.".into();
                }
                Err(e) => self.status = e,
            }
        }
        if self.addon_panel.show_legacy()
            && ui
                .button("Fiches du salon et recherche Blizzard →")
                .clicked()
        {
            self.window = "character_legacy".into();
        }
    }
    fn draw_shared_characters(&mut self, ui: &mut egui::Ui) {
        if ui.button("← Revenir au carnet d’aventures").clicked() {
            self.window = "character".into();
        }
        ui_theme::section_heading(ui, "Mes personnages");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.character_search)
                    .hint_text("Rechercher un personnage"),
            );
            select(
                ui,
                "character-sort",
                &mut self.data.settings.character_sort,
                &["main", "name", "level"],
            );
        });
        let cards = self
            .data
            .roster
            .search(&self.character_search, &self.data.settings.character_sort)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        for card in cards {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(
                        self.data.roster.selected_id == Some(card.id),
                        card.display_name(),
                    )
                    .clicked()
                {
                    self.data.roster.select(card.id);
                    self.selected_card = Some(card.clone());
                    self.character_first = card.name.clone();
                    self.character_last = card.surname.clone();
                    self.extras_value = None;
                    self.data.character = self.data.roster.character(&self.role, &self.goal);
                }
                if ui
                    .small_button(if self.data.roster.main_id == Some(card.id) {
                        "Main"
                    } else {
                        "Définir comme main"
                    })
                    .clicked()
                {
                    self.data.roster.set_main(card.id);
                }
                if ui.small_button("Retirer").clicked() {
                    self.data.roster.remove(card.id);
                    self.data.character = self.data.roster.character(&self.role, &self.goal);
                }
            });
        }
        if ui.button("Dissocier du salon").clicked() {
            self.data.roster.selected_id = None;
            self.data.character.card = None;
        }
        ui.separator();
        ui_theme::section_heading(ui, "Retrouver un personnage");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.character_first)
                    .hint_text("Prénom")
                    .desired_width(150.),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.character_last)
                    .hint_text("Nom")
                    .desired_width(150.),
            );
            if ui
                .add_enabled(
                    self.character_worker.is_none(),
                    egui::Button::new("Rechercher"),
                )
                .clicked()
            {
                self.request_character("profile", None);
            }
        });
        if let Some(card) = self.selected_card.clone() {
            ui.heading(card.display_name());
            if ui
                .button("Ajouter à mes personnages et le partager")
                .clicked()
            {
                match self.data.roster.add(card.clone()) {
                    Ok(()) => {
                        self.data.character = self.data.roster.character(&self.role, &self.goal);
                        self.status = "Personnage lié au salon.".into();
                    }
                    Err(e) => self.status = e,
                }
            }
            ui.horizontal(|ui| {
                if !card.portrait.is_empty() {
                    self.images.show(ui, &card.portrait, egui::vec2(140., 180.));
                }
                if !card.avatar.is_empty() {
                    self.images.show(ui, &card.avatar, egui::vec2(72., 72.));
                }
            });
            ui.label(format!(
                "Niveau {} · {} · {}",
                card.level, card.race, card.class_name
            ));
            if !card.guild.is_empty() {
                ui.colored_label(GOLD, &card.guild);
            }
            if let Some(date) = &card.retrieved_at {
                ui.colored_label(MUTED, format!("Récupéré : {date}"));
            }
            if ui.button("Ajouter au carnet").clicked() {
                if let Err(e) = self.data.companions.add(card.clone()) {
                    self.status = e;
                }
            }
            ui.collapsing("Équipement", |ui| {
                for item in &card.equipment {
                    ui.horizontal(|ui| {
                        if !item.icon.is_empty() {
                            self.images.show(ui, &item.icon, egui::vec2(32., 32.));
                        }
                        ui.label(&item.slot);
                        let response = ui.colored_label(Color32::LIGHT_BLUE, &item.name);
                        self.item_previews.bind(response, item);
                        if let Some(id) = item.id {
                            ui.hyperlink_to(
                                "Voir l’objet",
                                model::wowhead_item_url(id).unwrap_or_default(),
                            );
                        }
                        if ui
                            .add_enabled(self.network.is_some(), egui::Button::new("Partager"))
                            .clicked()
                        {
                            self.try_send(ClientMessage::Chat {
                                text: String::new(),
                                loot: serde_json::to_value(item).ok(),
                            });
                        }
                    });
                }
            });
            ui.horizontal(|ui| {
                for (section, label) in
                    [("professions", "Métiers"), ("achievements", "Hauts faits")]
                {
                    if ui.button(label).clicked() {
                        self.character_first = card.name.clone();
                        self.character_last = card.surname.clone();
                        self.extras_id = 0;
                        self.extras_section = section.into();
                        self.extras_value = self
                            .data
                            .extras
                            .get(&model::ExtrasCache::key(&card, section, None))
                            .cloned();
                        self.request_character(section, None);
                    }
                }
            });
        }
        if self.character_worker.is_some() {
            ui.spinner();
        }
        if let Some(value) = self.extras_value.clone() {
            ui.separator();
            let key = format!(
                "{}:{}:{}",
                self.selected_card.as_ref().map_or(0, |c| c.id),
                self.extras_section,
                self.extras_id
            );
            let anchor = ui.heading(match self.extras_section.as_str() {
                "professions" => "Métiers",
                "achievements" => "Hauts faits",
                "recipe" => "Recette",
                "achievement" => "Objectifs du haut fait",
                _ => "Détails",
            });
            if self.last_extras_view != key {
                anchor.scroll_to_me(Some(egui::Align::Min));
                self.last_extras_view = key;
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.extras_search)
                    .hint_text("Filtrer les rubriques"),
            );
            self.draw_extras(ui, &value);
        }
    }
}
fn main() -> eframe::Result {
    let icon_image = image::load_from_memory(include_bytes!(
        "../assets/fantasy-original/tavern-emblem.png"
    ))
    .expect("embedded application icon")
    .thumbnail(256, 256)
    .into_rgba8();
    let icon = egui::IconData {
        width: icon_image.width(),
        height: icon_image.height(),
        rgba: icon_image.into_raw(),
    };
    let default_size = if std::env::var_os("TAVERNE_NATIVE_RENDER_SMALL").is_some() {
        [940., 640.]
    } else {
        [1250., 820.]
    };
    let size = if std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK").is_some() {
        std::env::var("TAVERNE_NATIVE_RENDER_SIZE")
            .ok()
            .and_then(|value| {
                let (w, h) = value.split_once('x')?;
                let w = w.parse::<u32>().ok()?;
                let h = h.parse::<u32>().ok()?;
                ((940..=3840).contains(&w) && (640..=2160).contains(&h))
                    .then_some([w as f32, h as f32])
            })
            .unwrap_or(default_size)
    } else {
        default_size
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_maximized(
                std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK").is_none()
                    || std::env::var_os("TAVERNE_NATIVE_RENDER_MAXIMIZED").is_some(),
            )
            .with_inner_size(size)
            .with_min_inner_size([940., 640.]),
        ..Default::default()
    };
    eframe::run_native(
        "La Taverne native",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
