//! Screen sharing in the room: the button, the choice of what to share, and the viewer.
use crate::{screen, App, GOLD, MUTED};
use eframe::egui::{self, RichText};
use std::time::Duration;

const LIVE: egui::Color32 = egui::Color32::from_rgb(226, 96, 84);

#[derive(Default)]
pub(crate) struct ScreenUi {
    picker: bool,
    targets: Vec<screen::Target>,
    quality: screen::Quality,
    viewer: bool,
    /// The friend whose share the player closed: it does not reopen by itself.
    closed_for: Option<String>,
    selected: Option<String>,
    texture: Option<egui::TextureHandle>,
    /// The viewer lives in its own window, for a second monitor.
    detached: bool,
}

impl App {
    fn screen_name(&self, identity: &str) -> String {
        self.people
            .iter()
            .find(|p| p.id == identity)
            .map(|p| p.profile.name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Un compagnon".into())
    }
    /// In the room's action bar.
    pub(crate) fn draw_screen_button(&mut self, ui: &mut egui::Ui) {
        if screen::status().wanted.is_some() {
            if ui
                .button(RichText::new("■ Arrêter le partage").color(LIVE))
                .on_hover_text("Vos compagnons ne verront plus votre écran.")
                .clicked()
            {
                screen::stop();
            }
        } else if ui
            .add_enabled(
                self.network.is_some() && !self.reconnecting,
                egui::Button::new("Partager mon écran"),
            )
            .on_hover_text("Montrer un écran ou une fenêtre aux compagnons du salon.")
            .on_disabled_hover_text("Rejoignez d’abord un salon.")
            .clicked()
        {
            self.screen_ui.targets = screen::targets();
            self.screen_ui.picker = true;
        }
    }
    /// Under the action bar: what is shared right now, by the player or by friends.
    pub(crate) fn draw_screen_banner(&mut self, ui: &mut egui::Ui) {
        let status = screen::status();
        if !status.error.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(GOLD, &status.error);
                if ui.small_button("Compris").clicked() {
                    screen::clear_error();
                }
            });
        }
        if let Some(target) = &status.wanted {
            ui.horizontal_wrapped(|ui| {
                if status.sharing {
                    ui.colored_label(LIVE, "● EN DIRECT");
                    ui.label(format!("Vous partagez : {}", target.title));
                } else {
                    ui.spinner();
                    ui.label("Démarrage du partage d’écran…");
                }
            });
        }
        for identity in &status.remotes {
            let name = self.screen_name(identity);
            let watching =
                self.screen_ui.viewer && self.screen_ui.selected.as_ref() == Some(identity);
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(LIVE, "●");
                ui.label(format!("{name} partage son écran."));
                if watching {
                    if ui.small_button("Masquer").clicked() {
                        self.screen_ui.viewer = false;
                        self.screen_ui.closed_for = Some(identity.clone());
                    }
                } else if ui.small_button("Regarder").clicked() {
                    self.screen_ui.viewer = true;
                    self.screen_ui.selected = Some(identity.clone());
                    self.screen_ui.closed_for = None;
                }
            });
        }
    }
    /// Floating windows: the choice of what to share, and the friend's screen.
    pub(crate) fn draw_screen_windows(&mut self, ctx: &egui::Context) {
        self.draw_screen_picker(ctx);
        let status = screen::status();
        // Follow the friend being watched, or the first one sharing.
        let current = self
            .screen_ui
            .selected
            .clone()
            .filter(|who| status.remotes.contains(who))
            .or_else(|| status.remotes.first().cloned());
        let Some(current) = current else {
            // Nobody shares any more: next time, the viewer opens by itself again.
            self.screen_ui.viewer = false;
            self.screen_ui.selected = None;
            self.screen_ui.closed_for = None;
            self.screen_ui.texture = None;
            screen::watch(false, None);
            return;
        };
        if self.screen_ui.selected.as_ref() != Some(&current) {
            self.screen_ui.selected = Some(current.clone());
            self.screen_ui.texture = None;
            // A new share opens by itself, unless the player closed this very one.
            if self.screen_ui.closed_for.as_ref() != Some(&current) {
                self.screen_ui.viewer = true;
            }
        }
        screen::watch(self.screen_ui.viewer, Some(current.clone()));
        if !self.screen_ui.viewer {
            self.screen_ui.texture = None;
            return;
        }
        if let Some(frame) = screen::take_frame() {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [frame.width, frame.height],
                &frame.rgba,
            );
            match &mut self.screen_ui.texture {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.screen_ui.texture = Some(ctx.load_texture(
                        "screen-share",
                        image,
                        egui::TextureOptions::LINEAR,
                    ))
                }
            }
        }
        // Pictures arrive without any input: keep drawing while the viewer is open.
        ctx.request_repaint_after(Duration::from_millis(40));
        let title = format!("Écran de {}", self.screen_name(&current));
        let mut open = true;
        let mut detach = self.screen_ui.detached;
        let texture = self.screen_ui.texture.clone();
        let content = |ui: &mut egui::Ui, detach: &mut bool| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(LIVE, "● EN DIRECT");
                if let Some((width, height)) = status.size {
                    ui.label(RichText::new(format!("{width} × {height}")).color(MUTED));
                }
                let label = if *detach {
                    "Ramener dans La Taverne"
                } else {
                    "Fenêtre séparée"
                };
                if ui
                    .small_button(label)
                    .on_hover_text("Pratique pour un second écran ou le plein écran.")
                    .clicked()
                {
                    *detach = !*detach;
                }
            });
            // Take the whole area, so the window keeps the size the player gave it.
            let area = ui.available_size().max(egui::vec2(480., 270.));
            let (rect, _) = ui.allocate_exact_size(area, egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 6., egui::Color32::from_rgb(6, 14, 16));
            match &texture {
                Some(texture) => {
                    let size = texture.size_vec2();
                    let scale = (rect.width() / size.x).min(rect.height() / size.y);
                    let picture = egui::Rect::from_center_size(rect.center(), size * scale);
                    ui.painter().image(
                        texture.id(),
                        picture,
                        egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
                        egui::Color32::WHITE,
                    );
                }
                None => {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "En attente de l’image…",
                        egui::FontId::proportional(16.),
                        MUTED,
                    );
                }
            }
        };
        if self.screen_ui.detached {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("taverne-screen-viewer"),
                egui::ViewportBuilder::default()
                    .with_title(&title)
                    .with_inner_size([1280., 760.])
                    .with_min_inner_size([480., 300.]),
                |ctx, _| {
                    egui::CentralPanel::default().show(ctx, |ui| content(ui, &mut detach));
                    if ctx.input(|i| i.viewport().close_requested()) {
                        open = false;
                    }
                },
            );
        } else {
            egui::Window::new(&title)
                .id(egui::Id::new("taverne-screen-viewer"))
                .open(&mut open)
                .resizable(true)
                .default_size([880., 560.])
                .min_size([500., 330.])
                .pivot(egui::Align2::CENTER_CENTER)
                .default_pos(ctx.screen_rect().center())
                .show(ctx, |ui| content(ui, &mut detach));
        }
        self.screen_ui.detached = detach;
        if !open {
            self.screen_ui.viewer = false;
            self.screen_ui.detached = false;
            self.screen_ui.closed_for = Some(current);
        }
    }
    fn draw_screen_picker(&mut self, ctx: &egui::Context) {
        if !self.screen_ui.picker {
            return;
        }
        let mut open = true;
        let mut chosen = None;
        egui::Window::new("Partager mon écran")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.set_width(420.);
                ui.label("Que voulez-vous montrer aux compagnons du salon ?");
                ui.small(
                    RichText::new(
                        "Seule l’image est envoyée, pas le son. Tout le salon peut regarder.",
                    )
                    .color(MUTED),
                );
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.label("Qualité :");
                    for quality in [screen::Quality::Smooth, screen::Quality::Sharp] {
                        ui.selectable_value(&mut self.screen_ui.quality, quality, quality.label());
                    }
                });
                ui.small(match self.screen_ui.quality {
                    screen::Quality::Smooth => "Fluide : idéal pour montrer un combat ou un déplacement.",
                    screen::Quality::Sharp => "Net : idéal pour lire une interface, une carte ou un texte.",
                });
                ui.add_space(6.);
                if self.screen_ui.targets.is_empty() {
                    ui.colored_label(GOLD, "Aucun écran ni fenêtre à partager n’a été trouvé.");
                }
                egui::ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                    for (kind, heading) in [
                        (screen::Kind::Screen, "Écrans"),
                        (screen::Kind::Window, "Fenêtres"),
                    ] {
                        let targets: Vec<_> = self
                            .screen_ui
                            .targets
                            .iter()
                            .filter(|t| t.kind == kind)
                            .collect();
                        if targets.is_empty() {
                            continue;
                        }
                        ui.strong(heading);
                        for target in targets {
                            if ui
                                .add_sized(
                                    [ui.available_width(), 28.],
                                    egui::Button::new(&target.title).truncate(),
                                )
                                .clicked()
                            {
                                chosen = Some(target.clone());
                            }
                        }
                        ui.add_space(4.);
                    }
                });
                if ui.small_button("Actualiser la liste").clicked() {
                    self.screen_ui.targets = screen::targets();
                }
            });
        if let Some(target) = chosen {
            screen::start(target, self.screen_ui.quality);
            self.screen_ui.picker = false;
        }
        if !open {
            self.screen_ui.picker = false;
        }
    }
}
