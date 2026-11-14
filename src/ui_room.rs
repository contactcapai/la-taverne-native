//! The room's two native panels. Rendering reads cached state only.
use crate::{model, protocol::ClientMessage, App, GOLD, MUTED};
use eframe::egui::{self, Color32, RichText};

fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgb(17, 33, 37))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(112, 91, 57)))
        .corner_radius(12)
        .inner_margin(12)
}
pub(crate) fn room_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .font(crate::ui_theme::fantasy_font(18.))
            .color(GOLD),
    );
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 3.), egui::Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(1., Color32::from_rgb(79, 70, 49)),
    );
}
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
        _ => Color32::from_rgb(220, 232, 224),
    }
}

impl App {
    pub(crate) fn draw_room_content(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let height = ui.available_height().max(180.0);
        let gap = 12.0;
        let roster_width = ((width - gap) * 0.45).max(240.0);
        let chat_width = (width - gap - roster_width).max(260.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(roster_width, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        panel().show(ui, |ui| {
                            ui.set_width((roster_width - 26.0).max(100.0));
                            ui.set_min_height((height - 26.0).max(100.0));
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                            self.draw_native_roster(ui);
                        });
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(chat_width, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        panel().show(ui, |ui| {
                            ui.set_width((chat_width - 26.0).max(100.0));
                            ui.set_min_height((height - 26.0).max(100.0));
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            self.draw_native_chat(ui);
                        });
                    },
                );
            });
        });
    }
    fn draw_native_chat(&mut self, ui: &mut egui::Ui) {
        let compact = ui.available_height() < 300.;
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
        room_heading(ui, "Le fil du salon");
        ui.scope(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
            ui.horizontal(|ui| {
                let search_width = (ui.available_width() - 158.0).max(65.0);
                ui.add_sized(
                    [search_width, 28.0],
                    egui::TextEdit::singleline(&mut self.chat_search)
                        .hint_text(RichText::new("Rechercher…").color(MUTED))
                        .desired_width(search_width),
                );
                egui::ComboBox::from_id_salt("chat-filter")
                    .width(82.0)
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
                if ui
                    .add_sized([58.0, 28.0], egui::Button::new("Effacer"))
                    .on_hover_text("Effacer uniquement l’historique de ce salon sur ce PC")
                    .clicked()
                {
                    self.clear_chat_confirmation = true;
                }
            });
        });
        let chat_height = (ui.available_height() - if compact { 100. } else { 130. }).max(12.);
        let room = self.data.settings.room.clone();
        egui::ScrollArea::vertical()
            .id_salt("chat")
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .max_height(chat_height)
            .min_scrolled_height(chat_height)
            .show(ui, |ui| {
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
                for entry in entries {
                    ui.push_id((entry.at, &entry.name, &entry.text), |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(23, 37, 38))
                            .stroke(egui::Stroke::new(
                                1.,
                                entry
                                    .loot
                                    .as_ref()
                                    .map(|item| loot_color(&item.quality).gamma_multiply(0.45))
                                    .unwrap_or(Color32::from_rgb(67, 66, 49)),
                            ))
                            .corner_radius(8)
                            .inner_margin(8)
                            .show(ui, |ui| {
                                ui.set_width((ui.available_width() - 2.).max(60.));
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(&entry.name).strong().color(GOLD));
                                    ui.label(
                                        RichText::new(local_time(entry.at)).small().color(MUTED),
                                    )
                                    .on_hover_text(local_date(entry.at));
                                });
                                if !entry.text.is_empty() {
                                    ui.add(egui::Label::new(&entry.text).wrap());
                                }
                                if let Some(image) = &entry.image {
                                    self.chat_images.show(ui, image, 160.);
                                }
                                if let Some(item) = &entry.loot {
                                    ui.horizontal_wrapped(|ui| {
                                        let name_response = ui.label(
                                            RichText::new(&item.name)
                                                .color(loot_color(&item.quality)),
                                        );
                                        self.item_previews.bind(name_response, item);
                                        if let Some(url) = item.id.and_then(model::wowhead_item_url)
                                        {
                                            let link = ui.hyperlink_to("Voir l’objet", url);
                                            self.item_previews.bind(link, item);
                                        }
                                    });
                                    let mut details = Vec::new();
                                    if !item.quality.is_empty() {
                                        details.push(item.quality.clone());
                                    }
                                    if !item.slot.is_empty() {
                                        details.push(item.slot.clone());
                                    }
                                    if let Some(level) = item.level {
                                        details.push(format!("Niveau {level}"));
                                    }
                                    if !details.is_empty() {
                                        ui.small(details.join(" · "));
                                    }
                                }
                            });
                        ui.add_space(3.0);
                    });
                }
            });
        ui.horizontal_top(|ui| {
            let editor_width = (ui.available_width() - 80.0).max(90.0);
            let response = ui
                .add_sized(
                    [editor_width, 44.0],
                    egui::TextEdit::multiline(&mut self.chat_input)
                        .hint_text(RichText::new("Écrire aux compagnons…").color(MUTED))
                        .desired_rows(2)
                        .desired_width(editor_width)
                        .return_key(egui::KeyboardShortcut::new(
                            egui::Modifiers::SHIFT,
                            egui::Key::Enter,
                        ))
                        .char_limit(1000),
                )
                .on_hover_text("Entrée : envoyer · Maj + Entrée : nouvelle ligne");
            let mut clicked = false;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.spacing_mut().button_padding = egui::vec2(7.0, 5.0);
                clicked = ui
                    .add_enabled(
                        self.network.is_some()
                            && !self.chat_images.busy()
                            && (!self.chat_input.trim().is_empty()
                                || self.chat_images.draft.is_some()),
                        egui::Button::new("Envoyer").min_size(egui::vec2(72.0, 27.0)),
                    )
                    .clicked();
                ui.label(
                    RichText::new(format!("{} / 1 000", self.chat_input.chars().count()))
                        .size(10.0)
                        .color(MUTED),
                );
            });
            self.chat_images
                .paste_shortcut(ui.ctx(), response.has_focus() && self.window.is_empty());
            let enter = response.has_focus()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            if clicked || enter {
                self.send_chat();
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(8., 3.);
            if ui
                .add_enabled(
                    !self.file_picker.is_pending() && !self.chat_images.busy(),
                    egui::Button::new("Image…"),
                )
                .on_hover_text("Choisir une image ou glisser une capture dans le fil")
                .clicked()
            {
                self.file_picker
                    .request(crate::file_picker::PickerKind::ChatImage);
            }
            if ui
                .add_enabled(!self.chat_images.busy(), egui::Button::new("Coller"))
                .on_hover_text("Coller une capture du presse-papiers · Ctrl+V dans le message")
                .clicked()
            {
                self.chat_images.paste(ui.ctx());
            }
            if self.chat_images.busy() {
                ui.spinner();
                ui.small("Préparation…");
            } else if self.chat_images.draft.is_some() && !compact {
                ui.colored_label(GOLD, "Image jointe");
            }
            if compact {
                ui.menu_button("Objet WoW…", |ui| {
                    ui.set_min_width(300.);
                    self.draw_loot_input(ui);
                });
            }
        });
        if let Some(image) = self.chat_images.draft.clone() {
            let mut remove = false;
            egui::Window::new("Image à envoyer")
                .id(egui::Id::new("chat-image-draft"))
                .frame(crate::ui_theme::dialog_frame())
                .default_width(350.)
                .resizable(false)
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
        if !compact {
            self.draw_loot_input(ui);
        }
    }
    fn draw_loot_input(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
            let width = (ui.available_width() - 84.0).max(90.0);
            ui.add_sized(
                [width, 28.0],
                egui::TextEdit::singleline(&mut self.loot_input)
                    .hint_text(RichText::new("Objet ou lien WoW…").color(MUTED))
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
                        }
                    }
                    Err(error) => self.status = error,
                }
            }
        });
    }
}
