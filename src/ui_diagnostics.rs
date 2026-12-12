//! Application-owned render checks: captures only this egui viewport, never the desktop.
use crate::{model, protocol, App};
use eframe::egui;
use std::path::PathBuf;
const VIEWS: [&str; 35] = [
    "salon-vide",
    "salon-compagnons",
    "donjon",
    "profile",
    "voice",
    "ambience",
    "jukebox",
    "connection",
    "character",
    "professions",
    "achievements",
    "recipe",
    "companions",
    "craft",
    "chat-image",
    "chat-image-zoom",
    "roster-full",
    "jukebox-results",
    "jukebox-playing",
    "jukebox-error",
    "addon-equipment",
    "addon-bags",
    "addon-professions",
    "adventure-dungeons",
    "adventure-calendar",
    "adventure-rerolls",
    "friend-equipment",
    "friend-professions",
    "friend-quests",
    "atelier-fabriquer",
    "atelier-courses",
    "atelier-prix",
    "atelier-favoris",
    "atelier-donnees",
    "atelier-artisans",
];
pub struct RenderCheck {
    directory: PathBuf,
    phase: usize,
    frames: usize,
    waiting: bool,
    prepared: bool,
    files: Vec<String>,
}
impl RenderCheck {
    pub fn from_environment() -> Option<Self> {
        let directory = std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK").map(PathBuf::from)?;
        std::fs::create_dir_all(&directory).ok()?;
        Some(Self {
            directory,
            phase: 0,
            frames: 0,
            waiting: false,
            prepared: false,
            files: vec![],
        })
    }
    pub fn before(&mut self, app: &mut App, ctx: &egui::Context) {
        // Render checks must not capture stale tooltips from the physical cursor.
        ctx.input_mut(|input| input.pointer = Default::default());
        if self.phase == 16 {
            for index in [0, 3, 7] {
                if let Some(person) = app.people.get(index) {
                    app.speakers
                        .insert(person.id.clone(), std::time::Instant::now());
                }
            }
        }
        let captures = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|event| {
                    if let egui::Event::Screenshot { image, .. } = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        });
        for image in captures {
            if !self.waiting || self.phase >= VIEWS.len() {
                continue;
            }
            let name = format!("{:02}-{}.png", self.phase, VIEWS[self.phase]);
            let pixels = image
                .pixels
                .iter()
                .flat_map(|p| p.to_array())
                .collect::<Vec<_>>();
            let result = image::save_buffer(
                self.directory.join(&name),
                &pixels,
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            );
            if let Err(e) = result {
                let _ = std::fs::write(self.directory.join("ERROR.txt"), e.to_string());
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.files.push(name);
            self.phase += 1;
            self.frames = 0;
            self.waiting = false;
            self.prepared = false;
        }
        if self.phase == VIEWS.len() {
            let _=std::fs::write(self.directory.join("render-report.json"),serde_json::to_vec_pretty(&serde_json::json!({"views":self.files,"theme":"dark","source":"application-owned OpenGL framebuffer","network":false,"microphone":false})).unwrap());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.prepared {
            self.prepare(app);
            self.prepared = true;
        }
        self.frames += 1;
        if self.frames > 200 && !self.waiting {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    pub fn after(&mut self, ctx: &egui::Context) {
        if self.phase < VIEWS.len() && self.frames >= 20 && !self.waiting {
            self.waiting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
                self.phase,
            )));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(25));
    }
    fn prepare(&self, app: &mut App) {
        if self.phase == 0 {
            app.data = model::AppData::default();
            app.code.clear();
            app.auto_attempted = true;
            app.identity = "diagnostic-moi".into();
            app.window.clear();
            app.people.clear();
            // Friends already in the rooms, seen before joining.
            app.presence.preview();
            return;
        }
        let card = model::Card {
            id: 1,
            name: "Groki".into(),
            surname: "Schlingue".into(),
            level: 35,
            race: "Orc".into(),
            class_name: "Chaman".into(),
            guild: "Les Compagnons".into(),
            equipment: vec![model::Item {
                id: Some(3488),
                name: "Bague de cuivre".into(),
                slot: "Doigt".into(),
                quality: "Inhabituel".into(),
                level: Some(20),
                icon: String::new(),
            }],
            ..Default::default()
        };
        if self.phase == 1 {
            let _ = app.data.roster.add(card.clone());
            let _ = app.data.companions.add(card.clone());
            app.data.settings.name = "Groki".into();
            app.data.settings.avatar = "orc-warrior".into();
            app.people = vec![
                protocol::Participant {
                    id: app.identity.clone(),
                    profile: app.profile(),
                },
                protocol::Participant {
                    id: "diagnostic-ami".into(),
                    profile: protocol::Profile {
                        name: "Lunéa".into(),
                        race: "Elfe de la nuit".into(),
                        class_name: "Druide".into(),
                        avatar: "tauren-druid".into(),
                        ready: true,
                        activity: "Une aventure à partager".into(),
                        ..Default::default()
                    },
                },
            ];
            let now = protocol::now_ms();
            for (minutes, kind, name, text) in [
                (26 * 60, "leave", "Geff", "quitte le salon"),
                (95, "join", "Lunéa", "pousse la porte de la Taverne."),
                (94, "message", "Lunéa", "Bonsoir ! Quelqu’un pour les Profondeurs de Brassenoire ce soir ?"),
                (93, "message", "Groki", "Présent. Je finis une quête et j’arrive, il me manque juste deux griffes."),
                (92, "join", "Geff", "fait une entrée héroïque."),
                (91, "message", "Geff", "Je peux tanker si vous voulez, mais il faut que je répare avant : mon armure est dans le rouge et je n’ai plus une pièce d’argent sur moi."),
                (90, "cheers", "Lunéa", "lève sa chope !"),
                (60, "message", "Groki", "On part à 21 h ?"),
                (59, "message", "Lunéa", "Parfait."),
                (58, "message", "Geff", "Ça me va. Je préviens Thalya."),
                (12, "leave", "Geff", "quitte le salon"),
            ] {
                app.data.chat.add(model::ChatEntry {
                    image: None,
                    room: "taverne".into(),
                    kind: kind.into(),
                    name: name.into(),
                    text: text.into(),
                    at: now.saturating_sub(minutes * 60_000),
                    loot: None,
                });
            }
            app.data.chat.add(model::ChatEntry {
                image: None,
                room: "taverne".into(),
                kind: "message".into(),
                name: "Lunéa".into(),
                text: "Une place près du feu ?\nOn prépare notre prochaine aventure.".into(),
                at: protocol::now_ms(),
                loot: None,
            });
            app.data.chat.add(model::ChatEntry {
                image: None,
                room: "taverne".into(),
                kind: "loot".into(),
                name: "Groki".into(),
                text: String::new(),
                at: protocol::now_ms(),
                loot: Some(card.equipment[0].clone()),
            });
        }
        let profession = serde_json::json!({"section":"professions","retrievedAt":"2026-11-08T11:00:00Z","data":{"professions":[{"id":755,"name":"Joaillerie","tiers":[{"id":1,"name":"Artisanat","skill":125,"max":150,"recipes":[{"id":1850,"name":"Bague de cuivre","category":{"id":1,"name":"Bijoux"}}]}]}]}});
        let recipe = serde_json::json!({"section":"recipe","retrievedAt":"2026-11-08T11:00:00Z","data":{"id":1850,"name":"Bague de cuivre","description":"Un bijou façonné avec soin.","quantity":{"value":1},"item":{"id":3488,"name":"Bague de cuivre"},"reagents":[{"id":2840,"name":"Barre de cuivre","quantity":2}]}});
        let achievements = serde_json::json!({"section":"achievements","retrievedAt":"2026-11-08T11:00:00Z","data":{"total":2,"achievements":[{"id":1,"name":"Un premier pas dans l’aventure","completed":true,"category":{"id":1,"name":"Exploration"}},{"id":2,"name":"Sur la route des compagnons","completed":false,"category":{"id":1,"name":"Exploration"},"criteria":{"id":2,"completed":false,"children":[{"id":3,"completed":true},{"id":4,"completed":false}]}}]}});
        let _ = app.data.extras.put(
            model::ExtrasCache::key(&card, "professions", None),
            profession.clone(),
        );
        let _ = app.data.extras.put("recipe:1850".into(), recipe.clone());
        app.data.settings.room = if self.phase == 2 { "donjon" } else { "taverne" }.into();
        app.window = match VIEWS[self.phase] {
            "addon-equipment" | "addon-bags" | "addon-professions" | "adventure-dungeons"
            | "adventure-calendar" | "adventure-rerolls" => "character",
            "jukebox-results" | "jukebox-playing" | "jukebox-error" => "jukebox",
            "salon-compagnons" | "donjon" | "chat-image" | "chat-image-zoom" | "roster-full" => "",
            "professions" | "achievements" | "recipe" => "character",
            other => other,
        }
        .into();
        if (20..26).contains(&self.phase) {
            app.addon_panel.preview_roster();
            app.addon_panel.preview_tab(self.phase - 20);
        }
        if self.phase == 25 {
            app.addon_panel.preview_elsewhere();
        }
        if self.phase == 34 {
            use crate::group_sync::Artisan;
            let at = chrono::Utc::now().timestamp();
            app.craft_panel.group_artisans = std::sync::Arc::new(vec![
                Artisan {
                    name: "Mulgor".into(),
                    player: "Lunéa".into(),
                    own: false,
                    class_name: "Druide".into(),
                    level: 31,
                    captured_at: at - 3 * 86400,
                    professions: vec![
                        ("Alchimie".into(), 150, 150, 34),
                        ("Herboristerie".into(), 145, 225, 0),
                    ],
                },
                Artisan {
                    name: "Thalya Brumelune".into(),
                    player: String::new(),
                    own: true,
                    class_name: "Chasseur".into(),
                    level: 42,
                    captured_at: at - 7200,
                    professions: vec![("Travail du cuir".into(), 210, 225, 18)],
                },
            ]);
        }
        // A friend shares a screen in the populated room only.
        crate::screen::preview(if self.phase == 1 {
            app.people.get(1).map(|p| p.id.as_str())
        } else {
            None
        });
        if self.phase == 1 && std::env::var_os("TAVERNE_NATIVE_RENDER_VIEWER").is_some() {
            if let Some(id) = app.people.get(1).map(|p| p.id.clone()) {
                if !app.screen_watching(&id) {
                    app.screen_toggle(&id);
                }
            }
        }
        if (26..29).contains(&self.phase) {
            use model::shared_adventures::*;
            let companion = model::Character {
                adventures: [
                    ("Mulgor", "Tauren", "Druide", 31),
                    ("Thrag", "Orc", "Guerrier", 28),
                    ("Elyan", "Éolide", "Chaman", 24),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (name, race, class, level))| SharedAdventure {
                    key: format!("demo-friend-{i}"),
                    name: name.into(),
                    race: race.into(),
                    class_name: class.into(),
                    level,
                    main: i == 0,
                    realm: "Forever — démonstration".into(),
                    captured_at: chrono::Utc::now().timestamp() - 600,
                    equipment: vec![
                        SharedItem {
                            id: 3488,
                            name: "Épée de cuivre — démo".into(),
                            slot: 16,
                        },
                        SharedItem {
                            id: 2589,
                            name: "Équipement de démonstration".into(),
                            slot: 5,
                        },
                    ],
                    professions: vec![
                        SharedProfession {
                            name: "Herboristerie".into(),
                            rank: 145,
                            max_rank: 225,
                        },
                        SharedProfession {
                            name: "Alchimie".into(),
                            rank: 120,
                            max_rank: 150,
                        },
                    ],
                    quests: vec![SharedQuest {
                        id: 999003,
                        name: "Exemple : une quête en cours".into(),
                        dungeon: "Donjon de démonstration".into(),
                        status: "active".into(),
                    }],
                    quests_total: 1,
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            };
            app.friend_view
                .open("Compagnon de démonstration".into(), companion);
            app.friend_view.preview_tab(self.phase - 26);
            app.window = "friend".into();
        }
        if self.phase >= 29 {
            app.window = "craft".into();
            app.addon_panel.preview_economy();
            let tab = match self.phase {
                32 => 4,
                33 => 5,
                34 => 3,
                n => (n - 29) as u8,
            };
            app.craft_panel.workshop.preview(tab);
            app.status = "Vérification sur données de test · hors ligne".into();
        }
        if (17..20).contains(&self.phase) {
            let song = protocol::Song {
                id: "diagnostic".into(),
                source: "builtin:ambience-tavern-fire.wav".into(),
                title: "Une soirée à l’auberge — musique des compagnons".into(),
                by: "Groki".into(),
                duration: 213,
            };
            app.music_results = vec![song.clone()];
            app.jukebox_ui.searched = true;
            if self.phase >= 18 {
                app.jukebox.host = app.identity.clone();
                app.jukebox.current = Some(song.clone());
                app.jukebox.queue = vec![song];
                app.jukebox.position_ms = 25_000;
                app.jukebox.paused = self.phase == 19;
            }
            if self.phase == 19 {
                app.jukebox_ui.playback_error = Some("Le morceau s’est interrompu avant la fin. La file est conservée : réessayez ou passez au morceau suivant.".into());
            }
        }
        if self.phase == 14 || self.phase == 15 {
            let image = crate::chat_images::compress(
                image::load_from_memory(include_bytes!("../assets/fantasy-original/tavern.png"))
                    .unwrap(),
            )
            .unwrap();
            app.data.chat.add(model::ChatEntry {
                image: Some(image.clone()),
                room: "taverne".into(),
                kind: "image".into(),
                name: "Lunéa".into(),
                text: "Une capture de notre taverne !".into(),
                at: protocol::now_ms(),
                loot: None,
            });
            if self.phase == 14 {
                app.chat_images.draft = Some(image);
            } else {
                app.chat_images.draft = None;
                app.chat_images.open_image(image);
            }
        }
        if self.phase == 16 {
            app.chat_images = Default::default();
            app.muted = false;
            app.audio.set_muted(false);
            let avatars = [
                "orc-warrior",
                "tauren-druid",
                "undead-rogue",
                "eolide-shaman",
                "troll-hunter",
                "orc-warlock",
            ];
            app.people = (0..10)
                .map(|i| protocol::Participant {
                    id: if i == 0 {
                        app.identity.clone()
                    } else {
                        format!("portrait-{i}")
                    },
                    profile: protocol::Profile {
                        name: format!("Compagnon {}", i + 1),
                        avatar: avatars[i % avatars.len()].into(),
                        muted: i == 5,
                        ready: i == 2,
                        race: "Orc".into(),
                        class_name: "Guerrier".into(),
                        activity: "Autour du feu".into(),
                        ..Default::default()
                    },
                })
                .collect();
        }
        app.selected_card = Some(card.clone());
        app.character_first = card.name;
        app.character_last = card.surname;
        app.extras_value = match self.phase {
            9 => Some(profession),
            10 => Some(achievements),
            11 => Some(recipe),
            _ => None,
        };
        app.extras_section = match self.phase {
            9 => "professions",
            10 => "achievements",
            11 => "recipe",
            _ => "profile",
        }
        .into();
    }
}
