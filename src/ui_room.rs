//! The room's two native panels. Rendering reads cached state only.
use crate::{model, protocol::ClientMessage, ui_theme::pal, App, GOLD, MUTED};
use eframe::egui::{self, Color32, RichText};

fn local_time(at: u64) -> String {
    i64::try_from(at)
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".into())
}
fn local_date(at: u64) -> String {
    i64::try_from(at)
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%d/%m/%Y à %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}
fn loot_color(quality: &str) -> Color32 {
    match quality {
        "Mauvais" => Color32::from_rgb(157, 157, 157),
        "Inhabituel" => Color32::from_rgb(88, 216, 112),
        "Rare" => Color32::from_rgb(102, 174, 255),
        "Épique" => Color32::from_rgb(201, 144, 252),
        "Légendaire" => Color32::from_rgb(255, 173, 86),
        _ => Color32::from_rgb(237, 226, 210),
    }
}

impl App {
    /// The thread keeps its own column at the right of every room screen.
    pub(crate) fn draw_fil_panel(&mut self, ctx: &egui::Context) {
        let width = (ctx.content_rect().width() * 0.36).clamp(330., 440.);
        egui::SidePanel::right("fil")
            .exact_width(width)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(pal::WOOD)
                    .inner_margin(egui::Margin::symmetric(14, 12)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                self.draw_native_chat(ui);
            });
    }
    /// The scene: the room's picture, the companions in medallions, the player's own line.
    pub(crate) fn draw_room_content(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let room = self.data.settings.room.clone();
        let painter = ui.painter_at(rect);
        if let Some(texture) = self.room_texture(&room) {
            let size = texture.size_vec2();
            let scale = (rect.width() / size.x).max(rect.height() / size.y);
            let shown = rect.size() / scale / size;
            painter.image(
                texture.id(),
                rect,
                egui::Rect::from_center_size(egui::pos2(0.5, 0.5), shown),
                Color32::from_gray(165),
            );
        }
        // Darker at the top and at the bottom, where the text sits.
        let mut shade = egui::Mesh::default();
        for (at, alpha) in [(0., 225), (0.3, 95), (0.68, 95), (1., 235)] {
            let y = rect.top() + rect.height() * at;
            let color = Color32::from_rgba_unmultiplied(21, 16, 13, alpha);
            shade.colored_vertex(egui::pos2(rect.left(), y), color);
            shade.colored_vertex(egui::pos2(rect.right(), y), color);
        }
        for band in 0..3 {
            let i = band * 2;
            shade.add_triangle(i, i + 1, i + 3);
            shade.add_triangle(i, i + 3, i + 2);
        }
        painter.add(egui::Shape::mesh(shade));
        if self.skin() == crate::ui_season::Skin::Noel {
            crate::ui_season::snow(&painter, rect, self.season_clock(ui.ctx(), true));
        }

        let inner = rect.shrink2(egui::vec2(22., 14.));
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        content.set_clip_rect(rect);
        let ui = &mut content;
        ui.spacing_mut().item_spacing.y = 4.;
        let donjon = room == "donjon";
        ui.label(
            RichText::new(if donjon { "Le Donjon" } else { "La Taverne" })
                .font(crate::ui_theme::fantasy_font(28.))
                .color(Color32::WHITE),
        );
        let here = self.people.len();
        let detail = if self.network.is_none() {
            "vous n’êtes pas encore entré".to_string()
        } else if donjon {
            let ready = self.people.iter().filter(|p| p.profile.ready).count();
            format!("{here} sur 10, {ready} prêt(s)")
        } else {
            format!(
                "{here} autour du feu, {} place(s) libre(s)",
                10usize.saturating_sub(here)
            )
        };
        ui.label(
            RichText::new(format!(
                "{} · {detail}",
                if donjon {
                    "Le groupe se prépare avant de partir"
                } else {
                    "Un salon privé, entre compagnons"
                }
            ))
            .color(Color32::from_rgb(229, 217, 201)),
        );
        if self.updates.has_update() {
            ui.horizontal(|ui| {
                ui.colored_label(GOLD, &self.updates.message);
                if ui.button("Ouvrir la mise à jour").clicked() {
                    self.window = "connection".into();
                }
            });
        }
        if !self.notice.is_empty() {
            ui.colored_label(GOLD, &self.notice);
        }
        self.draw_screen_banner(ui);
        ui.add_space(6.);

        let rest = ui.available_rect_before_wrap();
        let strip = egui::Rect::from_min_max(
            egui::pos2(rest.left(), rest.bottom() - 50.),
            rest.max,
        );
        let middle = egui::Rect::from_min_max(
            rest.min,
            egui::pos2(rest.right(), strip.top() - 10.),
        );
        // The player's own line: ready, role, wish of the moment.
        ui.painter().rect_filled(
            strip,
            12.,
            Color32::from_rgba_unmultiplied(29, 22, 18, 232),
        );
        ui.painter().rect_stroke(
            strip,
            12.,
            egui::Stroke::new(1., pal::LINE),
            egui::StrokeKind::Inside,
        );
        let mut mine = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(strip.shrink2(egui::vec2(14., 6.)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        if mine
            .checkbox(&mut self.ready, "Prêt pour l’aventure")
            .changed()
        {
            self.data.character.ready = self.ready;
        }
        crate::select(&mut mine, "role", &mut self.role, model::ROLES);
        let wish = mine.available_width().max(80.);
        mine.add(
            egui::TextEdit::singleline(&mut self.goal)
                .hint_text("Envie du moment")
                .desired_width(wish)
                .char_limit(80),
        );

        let mut scene = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(middle)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        scene.set_clip_rect(middle.expand(8.));
        if !self.draw_screen_stage(&mut scene) {
            self.draw_native_roster(&mut scene, false);
        }
    }
    fn draw_native_chat(&mut self, ui: &mut egui::Ui) {
        let chat_rect = ui.max_rect();
        if self.window.is_empty()
            && ui.ctx().input(|i| {
                i.pointer
                    .latest_pos()
                    .is_some_and(|pos| chat_rect.contains(pos))
            })
        {
            let files = ui.ctx().input(|i| i.raw.dropped_files.clone());
            if let Some(path) = files.first().and_then(|file| file.path.clone()) {
                self.chat_images.file(ui.ctx(), path);
            }
            if !ui.ctx().input(|i| i.raw.hovered_files.is_empty()) {
                ui.painter().rect_stroke(
                    chat_rect.shrink(2.),
                    8.,
                    egui::Stroke::new(2., GOLD),
                    egui::StrokeKind::Inside,
                );
            }
        }
        // Title, search, filter and history menu share one row: the messages get the height.
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if ui.available_width() < 400. {
                    "Le fil"
                } else {
                    "Le fil du salon"
                })
                    .font(crate::ui_theme::fantasy_font(18.))
                    .color(GOLD),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().button_padding = egui::vec2(7.0, 3.0);
                ui.spacing_mut().interact_size.y = 24.0;
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.menu_button("···", |ui| {
                    if ui.button("Effacer l’historique de ce salon…").clicked() {
                        self.clear_chat_confirmation = true;
                    }
                })
                .response
                .on_hover_text("Options du fil · l’historique n’est effacé que sur ce PC");
                egui::ComboBox::from_id_salt("chat-filter")
                    .width(84.0)
                    .selected_text(crate::option_label(&self.chat_kind))
                    .show_ui(ui, |ui| {
                        for kind in ["all", "message", "image", "loot", "join", "leave", "cheers"] {
                            ui.selectable_value(
                                &mut self.chat_kind,
                                kind.into(),
                                crate::option_label(kind),
                            );
                        }
                    });
                let search_width = (ui.available_width() - 12.0).clamp(50.0, 170.0);
                ui.add_sized(
                    [search_width, 24.0],
                    egui::TextEdit::singleline(&mut self.chat_search)
                        .hint_text("Rechercher…")
                        .desired_width(search_width),
                );
            });
        });
        let (rule, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 3.), egui::Sense::hover());
        ui.painter().line_segment(
            [rule.left_center(), rule.right_center()],
            egui::Stroke::new(1., Color32::from_rgb(79, 70, 49)),
        );

        // The composer grows with the text (1 to 5 rows); everything above it is the thread.
        let loot_id = egui::Id::new("chat-loot-row");
        let loot_open = ui.data(|data| data.get_temp::<bool>(loot_id).unwrap_or(false));
        let body_font = egui::TextStyle::Body.resolve(ui.style());
        let row_height = ui.text_style_height(&egui::TextStyle::Body);
        let editor_width = (ui.available_width() - 34.0 - 78.0 - 12.0).max(90.0);
        let rows = ui
            .painter()
            .layout(
                self.chat_input.clone(),
                body_font,
                Color32::WHITE,
                editor_width - 10.0,
            )
            .rows
            .len()
            .clamp(1, 5);
        let editor_height = rows as f32 * row_height + 12.0;
        let count = self.chat_input.chars().count();
        let mut reserved = editor_height + 8.0;
        if loot_open {
            reserved += 34.0;
        }
        if count > 800 || self.chat_images.busy() {
            reserved += 20.0;
        }
        let chat_height = (ui.available_height() - reserved).max(12.);
        let room = self.data.settings.room.clone();
        let own_name = self.data.settings.name.clone();
        egui::ScrollArea::vertical()
            .id_salt("chat")
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .max_height(chat_height)
            .min_scrolled_height(chat_height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
                let entries = self
                    .data
                    .chat
                    .list(&room, &self.chat_search, &self.chat_kind);
                if entries.is_empty() {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(if self.chat_search.is_empty() {
                            "Les nouvelles de vos compagnons apparaîtront ici."
                        } else {
                            "Aucun message correspondant."
                        })
                        .color(MUTED)
                        .small(),
                    );
                }
                let today = chrono::Local::now().date_naive();
                let mut previous_day = Some(today);
                for entry in entries {
                    let day = day_of(entry.at);
                    if day.is_some() && day != previous_day {
                        day_separator(ui, &day_label(day.unwrap(), today));
                    }
                    if day.is_some() {
                        previous_day = day;
                    }
                    ui.push_id((entry.at, &entry.name, &entry.text), |ui| {
                        ui.horizontal_top(|ui| {
                            time_cell(ui, entry.at);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 2.0;
                                if is_event(&entry.kind) {
                                    ui.add(
                                        egui::Label::new(event_job(
                                            &entry.kind,
                                            &entry.name,
                                            &entry.text,
                                        ))
                                        .wrap(),
                                    );
                                    return;
                                }
                                let color = name_color(&entry.name, entry.name == own_name);
                                if let Some(item) = &entry.loot {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 7.0;
                                        ui.spacing_mut().interact_size.y = 17.0;
                                        ui.label(RichText::new(&entry.name).size(15.).color(color));
                                        let name_response = ui.label(
                                            RichText::new(format!("[{}]", item.name))
                                                .size(15.)
                                                .color(loot_color(&item.quality)),
                                        );
                                        self.item_previews.bind(name_response, item);
                                        let mut details = Vec::new();
                                        if !item.quality.is_empty() {
                                            details.push(item.quality.clone());
                                        }
                                        if !item.slot.is_empty() {
                                            details.push(item.slot.clone());
                                        }
                                        if let Some(level) = item.level {
                                            details.push(format!("niv. {level}"));
                                        }
                                        if !details.is_empty() {
                                            ui.label(
                                                RichText::new(details.join(" · "))
                                                    .size(12.)
                                                    .color(MUTED),
                                            );
                                        }
                                        if let Some(url) = item.id.and_then(model::wowhead_item_url)
                                        {
                                            let link = ui.hyperlink_to(
                                                RichText::new("Voir l’objet").size(12.),
                                                url,
                                            );
                                            self.item_previews.bind(link, item);
                                        }
                                    });
                                    if !entry.text.is_empty() {
                                        ui.add(
                                            egui::Label::new(RichText::new(&entry.text).size(15.))
                                                .wrap(),
                                        );
                                    }
                                } else {
                                    ui.add(
                                        egui::Label::new(message_job(
                                            &entry.name,
                                            &entry.text,
                                            color,
                                        ))
                                        .wrap(),
                                    );
                                }
                                if let Some(image) = &entry.image {
                                    self.chat_images.show(ui, image, 160.);
                                }
                            });
                        });
                    });
                }
            });
        if self.chat_images.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.small("Préparation de l’image…");
            });
        } else if count > 800 {
            ui.label(
                RichText::new(format!("{count} / 1 000 caractères"))
                    .size(11.0)
                    .color(if count >= 1000 { GOLD } else { MUTED }),
            );
        }
        if loot_open {
            self.draw_loot_input(ui);
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Max), |ui| {
            ui.set_height(editor_height);
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.scope(|ui| {
                ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
                ui.spacing_mut().interact_size.y = 30.0;
                ui.menu_button(RichText::new("+").size(17.), |ui| {
                    if ui
                        .add_enabled(
                            !self.file_picker.is_pending() && !self.chat_images.busy(),
                            egui::Button::new("Image…"),
                        )
                        .on_hover_text("Choisir une image, ou glisser une capture dans le fil")
                        .clicked()
                    {
                        self.file_picker
                            .request(crate::file_picker::PickerKind::ChatImage);
                    }
                    if ui
                        .add_enabled(
                            !self.chat_images.busy(),
                            egui::Button::new("Coller une capture"),
                        )
                        .on_hover_text("Ctrl+V dans le message fait la même chose")
                        .clicked()
                    {
                        self.chat_images.paste(ui.ctx());
                    }
                    if ui
                        .button("Objet WoW…")
                        .on_hover_text(
                            "Partager un objet par son nom ou son lien · un lien d’objet collé dans le message est reconnu",
                        )
                        .clicked()
                    {
                        ui.data_mut(|data| data.insert_temp(loot_id, !loot_open));
                    }
                })
                .response
                .on_hover_text("Joindre une image ou un objet");
            });
            let response = ui
                .add_sized(
                    [editor_width, editor_height],
                    egui::TextEdit::multiline(&mut self.chat_input)
                        .hint_text("Écrire aux compagnons…")
                        .desired_rows(1)
                        .desired_width(editor_width)
                        .return_key(egui::KeyboardShortcut::new(
                            egui::Modifiers::SHIFT,
                            egui::Key::Enter,
                        ))
                        .char_limit(1000),
                )
                .on_hover_text("Entrée : envoyer · Maj + Entrée : nouvelle ligne");
            let clicked = ui
                .add_enabled(
                    self.network.is_some()
                        && !self.chat_images.busy()
                        && (!self.chat_input.trim().is_empty() || self.chat_images.draft.is_some()),
                    egui::Button::new("Envoyer").min_size(egui::vec2(72.0, 30.0)),
                )
                .on_disabled_hover_text(if self.network.is_some() {
                    "Écrivez un message ou joignez une image"
                } else {
                    "Entrez dans le salon pour écrire"
                })
                .clicked();
            self.chat_images
                .paste_shortcut(ui.ctx(), response.has_focus() && self.window.is_empty());
            key_diagnostic(ui, response.has_focus());
            let enter = response.has_focus()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            if clicked || enter {
                // A pasted in-game item link is shared as an object, not as raw text.
                if self.chat_images.draft.is_none() && self.chat_input.contains("|Hitem:") {
                    if let Ok(item) = model::parse_loot(&self.chat_input) {
                        if self.try_send(ClientMessage::Chat {
                            text: String::new(),
                            loot: serde_json::to_value(item).ok(),
                        }) {
                            self.chat_input.clear();
                        }
                        return;
                    }
                }
                self.send_chat();
            }
        });
        if let Some(image) = self.chat_images.draft.clone() {
            let mut remove = false;
            egui::Window::new("Image à envoyer")
                .id(egui::Id::new("chat-image-draft"))
                .frame(crate::ui_theme::dialog_frame())
                .default_width(350.)
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |preview| {
                    self.chat_images.show(preview, &image, 200.);
                    preview.small(format!(
                        "{} × {} · {} Ko · prête à partager",
                        image.width,
                        image.height,
                        image.jpeg.len() * 3 / 4 / 1000
                    ));
                    preview.horizontal(|preview| {
                        remove = preview.button("Retirer").clicked();
                        if preview
                            .add_enabled(
                                self.network.is_some(),
                                egui::Button::new("Envoyer l’image"),
                            )
                            .clicked()
                        {
                            self.send_chat();
                        }
                    });
                });
            if remove {
                self.chat_images.draft = None;
            }
        }
        if !self.chat_images.error.is_empty() {
            egui::Window::new("Partage d’image")
                .collapsible(false)
                .show(ui.ctx(), |notice| {
                    notice.label(&self.chat_images.error);
                    if notice.button("Fermer").clicked() {
                        self.chat_images.error.clear();
                    }
                });
        }
    }
    fn draw_loot_input(&mut self, ui: &mut egui::Ui) {
        let loot_id = egui::Id::new("chat-loot-row");
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            let width = (ui.available_width() - 84.0 - 34.0).max(90.0);
            ui.add_sized(
                [width, 28.0],
                egui::TextEdit::singleline(&mut self.loot_input)
                    .hint_text("Nom ou lien d’un objet WoW…")
                    .desired_width(width)
                    .char_limit(2000),
            );
            if ui
                .add_enabled(
                    self.network.is_some() && !self.loot_input.trim().is_empty(),
                    egui::Button::new("Partager").min_size(egui::vec2(76.0, 28.0)),
                )
                .clicked()
            {
                match model::parse_loot(&self.loot_input) {
                    Ok(item) => {
                        if self.try_send(ClientMessage::Chat {
                            text: String::new(),
                            loot: serde_json::to_value(item).ok(),
                        }) {
                            self.loot_input.clear();
                            ui.data_mut(|data| data.insert_temp(loot_id, false));
                        }
                    }
                    Err(error) => self.status = error,
                }
            }
            if ui
                .add(egui::Button::new("×").min_size(egui::vec2(26.0, 28.0)))
                .on_hover_text("Fermer")
                .clicked()
            {
                ui.data_mut(|data| data.insert_temp(loot_id, false));
            }
        });
    }
}

/// Arrivals, departures and toasts: one quiet line each, never a card.
fn is_event(kind: &str) -> bool {
    matches!(kind, "join" | "leave" | "cheers")
}
const DIM: Color32 = Color32::from_rgb(152, 134, 114);
const EVENT_NAME: Color32 = Color32::from_rgb(198, 182, 162);
const TEXT: Color32 = Color32::from_rgb(236, 233, 224);
/// A stable colour per companion so a conversation can be followed at a glance.
fn name_color(name: &str, own: bool) -> Color32 {
    const PALETTE: [Color32; 6] = [
        Color32::from_rgb(126, 200, 227),
        Color32::from_rgb(158, 217, 140),
        Color32::from_rgb(236, 151, 127),
        Color32::from_rgb(201, 160, 245),
        Color32::from_rgb(130, 214, 190),
        Color32::from_rgb(242, 160, 200),
    ];
    if own {
        return GOLD;
    }
    let hash = name
        .bytes()
        .fold(2166136261_u32, |hash, byte| (hash ^ byte as u32).wrapping_mul(16777619));
    PALETTE[hash as usize % PALETTE.len()]
}
fn text_format(size: f32, color: Color32) -> egui::TextFormat {
    egui::TextFormat {
        font_id: egui::FontId::proportional(size),
        color,
        ..Default::default()
    }
}
fn message_job(name: &str, text: &str, color: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(name, 0., text_format(14., color));
    if !text.is_empty() {
        job.append(text, 8., text_format(14., TEXT));
    }
    job
}
fn event_job(kind: &str, name: &str, text: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        match kind {
            "join" => "→",
            "leave" => "←",
            _ => "•",
        },
        0.,
        text_format(12.5, DIM),
    );
    job.append(name, 6., text_format(12.5, EVENT_NAME));
    if !text.is_empty() {
        job.append(text, 5., text_format(12.5, DIM));
    }
    job
}
fn time_cell(ui: &mut egui::Ui, at: u64) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(32., 17.), egui::Sense::hover());
    ui.painter().text(
        rect.left_center() + egui::vec2(0., 1.),
        egui::Align2::LEFT_CENTER,
        local_time(at),
        egui::FontId::proportional(11.),
        DIM,
    );
    response.on_hover_text(local_date(at));
}
fn day_of(at: u64) -> Option<chrono::NaiveDate> {
    i64::try_from(at)
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|at| at.with_timezone(&chrono::Local).date_naive())
}
fn day_label(day: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    const DAYS: [&str; 7] = [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ];
    const MONTHS: [&str; 12] = [
        "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre",
        "octobre", "novembre", "décembre",
    ];
    match (today - day).num_days() {
        0 => "Aujourd’hui".into(),
        1 => "Hier".into(),
        _ => {
            let mut label = format!(
                "{} {} {}",
                DAYS[day.weekday().num_days_from_monday() as usize],
                if day.day() == 1 {
                    "1er".to_string()
                } else {
                    day.day().to_string()
                },
                MONTHS[day.month0() as usize]
            );
            if day.year() != today.year() {
                label.push_str(&format!(" {}", day.year()));
            }
            label
        }
    }
}
fn day_separator(ui: &mut egui::Ui, label: &str) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.), egui::Sense::hover());
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_owned(), egui::FontId::proportional(11.), DIM);
    let half = galley.size().x / 2. + 10.;
    let stroke = egui::Stroke::new(1., Color32::from_rgb(74, 58, 45));
    let center = rect.center();
    painter.line_segment([rect.left_center(), egui::pos2(center.x - half, center.y)], stroke);
    painter.line_segment([egui::pos2(center.x + half, center.y), rect.right_center()], stroke);
    painter.galley(center - galley.size() / 2., galley, DIM);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn date(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }
    #[test]
    fn day_labels_read_naturally_in_french() {
        let today = date(2026, 12, 12);
        assert_eq!(day_label(today, today), "Aujourd’hui");
        assert_eq!(day_label(date(2026, 12, 11), today), "Hier");
        assert_eq!(day_label(date(2026, 12, 1), today), "mardi 1er décembre");
        assert_eq!(day_label(date(2025, 8, 15), today), "vendredi 15 août 2025");
    }
    #[test]
    fn name_colours_are_stable_and_own_name_is_gold() {
        assert_eq!(name_color("Geff", false), name_color("Geff", false));
        assert_eq!(name_color("Geff", true), GOLD);
        assert_ne!(name_color("Geff", false), GOLD);
    }
    #[test]
    fn only_presence_and_toasts_are_quiet_events() {
        for kind in ["join", "leave", "cheers"] {
            assert!(is_event(kind));
        }
        for kind in ["message", "image", "loot", ""] {
            assert!(!is_event(kind));
        }
    }
}

/// Diagnostic only, with `TAVERNE_DEBUG_KEYS=<file>`: which key events reach the composer.
/// Typed text is never written, only its length.
fn key_diagnostic(ui: &egui::Ui, composer_focused: bool) {
    use std::io::Write;
    static PATH: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    let Some(path) = PATH.get_or_init(|| std::env::var_os("TAVERNE_DEBUG_KEYS")) else {
        return;
    };
    let line = ui.input(|i| {
        let events = i
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Key { key, pressed, repeat, modifiers, .. } => Some(format!(
                    "Key({key:?},{},{},{modifiers:?})",
                    if *pressed { "down" } else { "up" },
                    if *repeat { "repeat" } else { "once" }
                )),
                egui::Event::Text(text) => Some(format!("Text(len {})", text.chars().count())),
                egui::Event::WindowFocused(on) => Some(format!("WindowFocused({on})")),
                egui::Event::Ime(_) => Some("Ime".to_string()),
                _ => None,
            })
            .collect::<Vec<_>>();
        (!events.is_empty()).then(|| {
            format!(
                "{:.3} window_focused={} composer_focused={composer_focused} modifiers={:?} {}\n",
                i.time,
                i.focused,
                i.modifiers,
                events.join(" ")
            )
        })
    });
    if let Some(line) = line {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}
