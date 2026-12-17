//! The frame around every screen: tabs at the top, voice and room actions at the bottom.
use crate::{
    ui_theme::{self, pal, Glyph, Tone},
    App, GOLD, MUTED,
};
use eframe::egui::{self, RichText};
use std::time::Duration;

impl App {
    /// People in a room, when it is known: the live list once joined, the server's answer before.
    fn room_count(&self, room: &str) -> Option<usize> {
        let here = self.data.settings.room == room;
        if self.network.is_some() {
            return here.then_some(self.people.len());
        }
        self.presence
            .rooms
            .iter()
            .find(|(key, _)| key == room)
            .map(|(_, people)| people.len())
    }
    pub(crate) fn open_notebook(&mut self) {
        self.selected_card = self.data.roster.selected().cloned();
        self.extras_value = None;
        if let Some(card) = &self.selected_card {
            self.character_first = card.name.clone();
            self.character_last = card.surname.clone();
        }
        self.window = "character".into();
    }
    /// The notebook, the companions and a companion's sheet are pages of their own.
    pub(crate) fn is_book(&self) -> bool {
        matches!(
            self.window.as_str(),
            "character" | "character_legacy" | "companions" | "friend"
        )
    }
    pub(crate) fn draw_book(&mut self, ui: &mut egui::Ui) {
        // On a very wide window the page keeps a readable measure, centred.
        let mut area = ui.max_rect();
        if area.width() > 1560. {
            area = area.shrink2(egui::vec2((area.width() - 1560.) / 2., 0.));
        }
        let mut page = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut page;
        match self.window.as_str() {
            "character" => self.draw_characters(ui),
            "character_legacy" => {
                egui::ScrollArea::vertical()
                    .id_salt("legacy-page")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.draw_shared_characters(ui));
            }
            "friend" => {
                if ui.button("← Compagnons").clicked() {
                    self.window = "companions".into();
                    return;
                }
                ui.add_space(6.);
                egui::ScrollArea::vertical()
                    .id_salt("friend-page")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.draw_friend(ui));
            }
            _ => self.draw_companions(ui),
        }
    }
    /// The companions as cards: portrait, where they are, favourite.
    pub(crate) fn draw_companions(&mut self, ui: &mut egui::Ui) {
        let entries = self
            .data
            .companions
            .search(&self.companion_search)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let here = entries
            .iter()
            .filter(|entry| {
                entry
                    .character
                    .card
                    .as_ref()
                    .is_some_and(|card| self.data.companions.live.contains(&card.id))
            })
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Compagnons")
                    .font(ui_theme::fantasy_font(24.))
                    .color(GOLD),
            );
            ui.label(
                RichText::new(if self.network.is_some() {
                    format!("{here} dans ce salon · {} dans le carnet", entries.len())
                } else {
                    format!("{} dans le carnet", entries.len())
                })
                .color(MUTED),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.companion_search)
                    .hint_text("Rechercher un compagnon")
                    .desired_width(220.),
            );
            if ui.button("+ Ajouter par nom de personnage").clicked() {
                self.selected_card = None;
                self.window = "character".into();
            }
            // Room for the icon is kept by the leading spaces; it is painted over them.
            let wall = ui
                .add(egui::Button::new("         Mur des trophées").corner_radius(16))
                .on_hover_text("Les trophées et le score de chaque joueur du groupe");
            crate::ui_shortcuts::glyph(
                ui.painter(),
                egui::Rect::from_center_size(wall.rect.left_center() + egui::vec2(20., 0.), egui::Vec2::splat(21.)),
                crate::ui_shortcuts::Glyph::Star,
                None,
            );
            if wall.clicked() {
                self.trophy_popup = !self.trophy_popup;
            }
        });
        ui.add_space(10.);
        if entries.is_empty() {
            ui.label(
                RichText::new(if self.companion_search.trim().is_empty() {
                    "Votre carnet est vide. Les compagnons croisés au salon s’y ajoutent depuis leur fiche."
                } else {
                    "Aucun compagnon ne correspond à cette recherche."
                })
                .color(MUTED),
            );
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("companions-page")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(12., 12.);
                    for entry in entries {
                        let Some(card) = entry.character.card.clone() else {
                            continue;
                        };
                        let live = self.data.companions.live.contains(&card.id);
                        let (rect, response) = ui
                            .allocate_exact_size(egui::vec2(176., 190.), egui::Sense::click());
                        let lit = response.hovered() || response.has_focus();
                        ui.painter().rect_filled(
                            rect,
                            12.,
                            if lit { pal::PANEL2 } else { pal::PANEL },
                        );
                        ui.painter().rect_stroke(
                            rect,
                            12.,
                            egui::Stroke::new(
                                1.,
                                if lit || entry.favorite {
                                    GOLD
                                } else {
                                    pal::LINE
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        let mut inside = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect.shrink(10.))
                                .layout(egui::Layout::top_down(egui::Align::Center)),
                        );
                        inside.spacing_mut().item_spacing.y = 3.;
                        let key = crate::ui_friend::portrait_key(&card.race, &card.class_name);
                        if let Some(texture) = self
                            .textures
                            .get(key)
                            .or_else(|| self.textures.get("tavern-emblem"))
                        {
                            inside.add(
                                egui::Image::new(texture)
                                    .fit_to_exact_size(egui::Vec2::splat(76.))
                                    .corner_radius(38),
                            );
                        }
                        inside.add(
                            egui::Label::new(
                                RichText::new(card.display_name()).size(16.).color(pal::TEXT),
                            )
                            .selectable(false)
                            .truncate(),
                        );
                        inside.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "Niv. {} · {} · {}",
                                    card.level, card.race, card.class_name
                                ))
                                .size(12.5)
                                .color(MUTED),
                            )
                            .selectable(false)
                            .truncate(),
                        );
                        inside.add(
                            egui::Label::new(
                                RichText::new(if live {
                                    "Dans ce salon"
                                } else if self.network.is_some() {
                                    "Absent de ce salon"
                                } else {
                                    "Présence inconnue"
                                })
                                .size(12.5)
                                .color(if live { pal::GREEN } else { MUTED }),
                            )
                            .selectable(false),
                        );
                        inside.horizontal(|ui| {
                            ui.spacing_mut().button_padding = egui::vec2(8., 3.);
                            ui.spacing_mut().item_spacing.x = 6.;
                            if ui
                                .small_button(if entry.favorite {
                                    "★ Favori"
                                } else {
                                    "☆ Favori"
                                })
                                .clicked()
                            {
                                self.data.companions.favorite(card.id);
                            }
                            if ui.small_button("Oublier").clicked() {
                                self.data.companions.forget(card.id);
                            }
                        });
                        if response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Ouvrir sa fiche")
                            .clicked()
                        {
                            self.character_first = card.name.clone();
                            self.character_last = card.surname.clone();
                            self.selected_card = Some(card.clone());
                            self.extras_value = None;
                            self.friend_view
                                .open(entry.name.clone(), entry.character.clone());
                            self.window = "friend".into();
                        }
                    }
                });
            });
    }
    /// Settings and the jukebox replace the scene; the thread stays at their right.
    pub(crate) fn is_page(&self) -> bool {
        matches!(
            self.window.as_str(),
            "connection" | "profile" | "voice" | "ambience" | "jukebox"
        )
    }
    pub(crate) fn draw_page(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        // The room stays behind, dimmed: the page belongs to the same place.
        if let Some(texture) = self.room_texture(&self.data.settings.room) {
            let size = texture.size_vec2();
            let scale = (rect.width() / size.x).max(rect.height() / size.y);
            ui.painter_at(rect).image(
                texture.id(),
                rect,
                egui::Rect::from_center_size(egui::pos2(0.5, 0.5), rect.size() / scale / size),
                egui::Color32::from_gray(42),
            );
        }
        let inner = rect.shrink2(egui::vec2(22., 14.));
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        content.set_clip_rect(rect);
        let ui = &mut content;
        let jukebox = self.window == "jukebox";
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if jukebox { "Le jukebox" } else { "Réglages" })
                    .font(ui_theme::fantasy_font(26.))
                    .color(egui::Color32::WHITE),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("Revenir au feu")
                    .on_hover_text("Fermer et retrouver les compagnons (Échap)")
                    .clicked()
                {
                    self.window.clear();
                }
            });
        });
        if !jukebox {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 38.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    for (name, title) in [
                        ("profile", "Mon profil"),
                        ("voice", "Ma voix"),
                        ("ambience", "Ambiances"),
                        ("connection", "Connexion"),
                    ] {
                        if ui_theme::tab(ui, title, None, self.window == name).clicked() {
                            self.window = name.into();
                        }
                    }
                },
            );
            let (rule, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 1.), egui::Sense::hover());
            ui.painter().line_segment(
                [rule.left_center(), rule.right_center()],
                egui::Stroke::new(1., pal::LINE),
            );
        }
        ui.add_space(8.);
        let width = ui.available_width().min(820.);
        let height = ui.available_height();
        egui::Frame::new()
            .fill(egui::Color32::from_rgba_unmultiplied(29, 22, 18, 240))
            .stroke(egui::Stroke::new(1., pal::LINE))
            .corner_radius(12)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(width - 34.);
                ui.set_height(height - 34.);
                self.draw_dialog_body(ui);
            });
    }
    pub(crate) fn draw_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .exact_height(ui_theme::TOP_BAR)
            .frame(ui_theme::bar_frame())
            .show(ctx, |ui| {
                let bar = ui.max_rect().expand2(egui::vec2(16., 0.));
                if self.skin() == crate::ui_season::Skin::Noel {
                    // Before the tabs, so that nothing of theirs is ever covered.
                    crate::ui_season::garland(
                        &ui.painter().with_clip_rect(bar),
                        bar,
                        self.season_clock(ctx, false),
                    );
                }
                ui.spacing_mut().item_spacing.x = 6.;
                let roomy = ui.available_width() >= 1040.;
                ui.horizontal_centered(|ui| {
                    ui.add(egui::Image::new((
                        self.textures["tavern-emblem"].id(),
                        egui::vec2(38., 38.),
                    )));
                    if roomy {
                        ui.label(
                            RichText::new("LA TAVERNE")
                                .font(ui_theme::fantasy_font(19.))
                                .color(GOLD),
                        );
                    }
                    ui.add_space(12.);
                    // Dialogs float over the room, so the room's tab stays lit behind them.
                    let page = match self.window.as_str() {
                        "craft" => "craft",
                        "character" => "character",
                        "companions" | "friend" => "companions",
                        _ => "",
                    };
                    for (room, title) in [("taverne", "La Taverne"), ("donjon", "Le Donjon")] {
                        let selected = page.is_empty() && self.data.settings.room == room;
                        if ui_theme::tab(ui, title, self.room_count(room), selected)
                            .on_hover_text(if room == "taverne" {
                                "Autour du feu"
                            } else {
                                "Prêts pour l’aventure"
                            })
                            .clicked()
                        {
                            // Back to the scene, whatever page or dialog was open.
                            self.window.clear();
                            self.request_room(room);
                        }
                    }
                    let (bar, _) =
                        ui.allocate_exact_size(egui::vec2(17., 26.), egui::Sense::hover());
                    ui.painter().line_segment(
                        [bar.center_top(), bar.center_bottom()],
                        egui::Stroke::new(1., pal::LINE),
                    );
                    if ui_theme::tab(ui, "Carnet", None, page == "character")
                        .on_hover_text("Personnages, donjons, quêtes et calendrier")
                        .clicked()
                    {
                        self.open_notebook();
                    }
                    if ui_theme::tab(ui, "Atelier", None, page == "craft")
                        .on_hover_text("Artisanat, hôtel des ventes et liste de courses")
                        .clicked()
                    {
                        self.window = "craft".into();
                    }
                    if ui_theme::tab(ui, "Compagnons", None, page == "companions")
                        .on_hover_text("Retrouver les personnages de votre carnet")
                        .clicked()
                    {
                        self.window = "companions".into();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let portrait = self
                            .textures
                            .get(&self.data.settings.avatar)
                            .map(|texture| texture.id());
                        let chip = ui_theme::chip(ui, portrait, &self.data.settings.name)
                            .on_hover_text("Profil, voix, ambiances et connexion");
                        egui::Popup::menu(&chip).show(|ui| {
                            ui.set_min_width(210.);
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    self.data.settings.race, self.data.settings.class_name
                                ))
                                .color(MUTED),
                            );
                            ui.separator();
                            for (name, title) in [
                                ("profile", "Mon profil"),
                                ("voice", "Ma voix"),
                                ("ambience", "Ambiances"),
                                ("connection", "Connexion et mises à jour"),
                            ] {
                                if ui
                                    .selectable_label(self.window == name, title)
                                    .clicked()
                                {
                                    self.window = name.into();
                                }
                            }
                            ui.separator();
                            ui.label(
                                RichText::new(concat!(
                                    "Client natif · ",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .size(11.)
                                .color(MUTED),
                            );
                        });
                    });
                });
            });
    }
    pub(crate) fn draw_action_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("controls")
            .exact_height(ui_theme::BOTTOM_BAR)
            .frame(ui_theme::bar_frame())
            .show(ctx, |ui| {
                let full = ui.max_rect();
                if self.skin() == crate::ui_season::Skin::Noel {
                    let bar = full.expand2(egui::vec2(16., 0.));
                    crate::ui_season::snow_ledge(&ui.painter().with_clip_rect(bar), bar);
                }
                let joined = self.network.is_some();
                let join_label = if joined {
                    "Quitter"
                } else if self.connecting.is_some() {
                    "Connexion…"
                } else if self.rejoin.is_some() {
                    "Arrêter les tentatives"
                } else {
                    "Entrer dans le salon"
                };
                // Four round buttons, the larger microphone, the pill and the gaps between them.
                let pill = ui
                    .painter()
                    .layout_no_wrap(
                        join_label.to_owned(),
                        egui::FontId::proportional(15.),
                        pal::TEXT,
                    )
                    .size()
                    .x
                    + 62.;
                let centre = 3. * 48. + 56. + pill + 4. * 10.;
                let side = ((full.width() - centre) / 2. - 12.).clamp(60., 330.);

                // Left: what is playing, and the way to the jukebox.
                let left = egui::Rect::from_min_size(full.min, egui::vec2(side, full.height()));
                let mut area = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(left)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                area.set_clip_rect(left);
                let jukebox_open = self.window == "jukebox";
                let playing = self.jukebox.current.as_ref();
                if ui_theme::round_button(
                    &mut area,
                    Glyph::Note,
                    "Jukebox",
                    if playing.is_some() && !self.jukebox.paused {
                        Tone::On
                    } else {
                        Tone::Plain
                    },
                    44.,
                )
                .on_hover_text("Choisir et partager la musique du salon")
                .clicked()
                {
                    if jukebox_open {
                        self.window.clear();
                    } else {
                        self.window = "jukebox".into();
                    }
                }
                if side > 150. {
                    area.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        ui.add_space((ui.available_height() - 38.).max(0.) / 2.);
                        match playing {
                            Some(song) => {
                                ui.add(egui::Label::new(&song.title).truncate());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(if self.jukebox.paused {
                                            format!("En pause · proposé par {}", song.by)
                                        } else {
                                            format!("Proposé par {}", song.by)
                                        })
                                        .size(13.)
                                        .color(MUTED),
                                    )
                                    .truncate(),
                                );
                            }
                            None => {
                                ui.label("Aucune musique");
                                ui.label(
                                    RichText::new("Ouvrir le jukebox pour en choisir")
                                        .size(13.)
                                        .color(MUTED),
                                );
                            }
                        }
                    });
                }

                // Right: the voice state and the last thing the application said.
                let right = egui::Rect::from_min_max(
                    egui::pos2(full.right() - side, full.top()),
                    full.max,
                );
                if side > 150. {
                    let mut area = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(right)
                            .layout(egui::Layout::top_down(egui::Align::Max)),
                    );
                    area.set_clip_rect(right);
                    area.spacing_mut().item_spacing.y = 2.;
                    area.add_space((right.height() - 38.).max(0.) / 2.);
                    let (voice, color) = if self.muted {
                        ("Micro coupé", pal::RED)
                    } else if self.mic_active {
                        ("Micro actif", pal::GREEN)
                    } else {
                        ("Micro inactif", MUTED)
                    };
                    area.label(RichText::new(voice).color(color));
                    area.add(
                        egui::Label::new(RichText::new(&self.status).size(13.).color(MUTED))
                            .truncate(),
                    )
                    .on_hover_text(&self.status);
                }

                // Centre: the actions, the microphone largest.
                let middle = egui::Rect::from_center_size(
                    full.center(),
                    egui::vec2(centre, full.height()),
                );
                let mut area = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(middle)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                area.spacing_mut().item_spacing.x = 10.;
                let rested = self
                    .last_cheers
                    .is_none_or(|at| at.elapsed() > Duration::from_secs(5));
                // The mug opens the gestures: the raised mug first, then the others.
                let mug = area
                    .add_enabled_ui(joined, |ui| {
                        ui_theme::round_button(ui, Glyph::Mug, "Gestes de taverne", Tone::Plain, 48.)
                    })
                    .inner
                    .on_hover_text("Gestes de taverne")
                    .on_disabled_hover_text("Rejoignez d’abord un salon.");
                egui::Popup::from_toggle_button_response(&mug)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                    .show(|ui| self.gesture_menu(ui, rested));
                if ui_theme::round_button(
                    &mut area,
                    Glyph::Ear,
                    if self.deafened {
                        "Réactiver l’écoute"
                    } else {
                        "Couper l’écoute"
                    },
                    if self.deafened { Tone::Off } else { Tone::Plain },
                    48.,
                )
                .on_hover_text(if self.deafened {
                    "Écoute coupée — cliquez pour réentendre (Ctrl+Maj+D)"
                } else {
                    "Couper l’écoute (Ctrl+Maj+D)"
                })
                .clicked()
                {
                    self.deafened = !self.deafened;
                }
                if ui_theme::round_button(
                    &mut area,
                    Glyph::Mic,
                    if self.muted {
                        "Réactiver le micro"
                    } else {
                        "Couper le micro"
                    },
                    if self.muted { Tone::Off } else { Tone::Main },
                    56.,
                )
                .on_hover_text(if self.muted {
                    "Micro coupé — cliquez pour parler"
                } else {
                    "Couper le micro"
                })
                .on_hover_text(self.mic_hotkey.hint())
                .clicked()
                {
                    self.audio.mute_control().toggle();
                    self.sync_mute();
                }
                self.draw_screen_button(&mut area);
                let pressed = area
                    .add_enabled_ui(joined || self.connecting.is_none(), |ui| {
                        ui_theme::pill_button(ui, Glyph::Door, join_label, joined)
                    })
                    .inner
                    .on_hover_text(if joined {
                        "Quitter la conversation"
                    } else {
                        "Entrer dans le salon"
                    })
                    .clicked();
                if pressed {
                    if joined || self.rejoin.is_some() {
                        self.leave();
                    } else {
                        self.connect();
                    }
                }
            });
    }
}
