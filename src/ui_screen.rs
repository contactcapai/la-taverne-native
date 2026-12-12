//! Screen sharing in the room: the button, the choice of what to share, and the viewer.
use crate::{screen, App, GOLD, MUTED};
use eframe::egui::{self, RichText};
use std::time::Duration;

const LIVE: egui::Color32 = egui::Color32::from_rgb(226, 96, 84);

pub(crate) struct ScreenUi {
    picker: bool,
    targets: Vec<screen::Target>,
    quality: screen::Quality,
    viewer: bool,
    selected: Option<String>,
    texture: Option<egui::TextureHandle>,
    /// The viewer lives in its own window, for a second monitor.
    detached: bool,
    /// Send the sound along with the picture.
    with_sound: bool,
    /// How loud the watched screen plays here, and whether it is silenced.
    volume: f32,
    muted: bool,
    /// Sound of a watched screen is in the mixer and must be removed on closing.
    playing: bool,
}
impl Default for ScreenUi {
    fn default() -> Self {
        Self {
            picker: false,
            targets: vec![],
            quality: screen::Quality::default(),
            viewer: false,
            selected: None,
            texture: None,
            detached: false,
            with_sound: true,
            volume: 1.,
            muted: false,
            playing: false,
        }
    }
}
/// Name of the watched screen's sound in the mixer.
const SOUND: &str = "screen-share";

impl App {
    fn screen_name(&self, identity: &str) -> String {
        self.people
            .iter()
            .find(|p| p.id == identity)
            .map(|p| p.profile.name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Un compagnon".into())
    }
    /// Whether the player is looking at this companion's screen right now.
    pub(crate) fn screen_watching(&self, identity: &str) -> bool {
        self.screen_ui.viewer && self.screen_ui.selected.as_deref() == Some(identity)
    }
    /// Opens this companion's screen, or hides it when it is the one on display.
    pub(crate) fn screen_toggle(&mut self, identity: &str) {
        if self.screen_watching(identity) {
            self.screen_ui.viewer = false;
        } else {
            if self.screen_ui.selected.as_deref() != Some(identity) {
                self.screen_ui.texture = None;
            }
            self.screen_ui.selected = Some(identity.into());
            self.screen_ui.viewer = true;
        }
    }
    /// In the room's action bar.
    pub(crate) fn draw_screen_button(&mut self, ui: &mut egui::Ui) {
        use crate::ui_theme::{round_button, Glyph, Tone};
        if screen::status().wanted.is_some() {
            if round_button(ui, Glyph::Screen, "Arrêter le partage", Tone::On, 48.)
                .on_hover_text("Arrêter le partage : vos compagnons ne verront plus votre écran.")
                .clicked()
            {
                screen::stop();
            }
        } else if ui
            .add_enabled_ui(self.network.is_some() && !self.reconnecting, |ui| {
                round_button(ui, Glyph::Screen, "Partager mon écran", Tone::Plain, 48.)
            })
            .inner
            .on_hover_text("Partager mon écran : montrer un écran ou une fenêtre aux compagnons.")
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
                    ui.label(format!(
                        "Vous partagez : {}{}",
                        target.title,
                        if status.sound { " · avec le son" } else { " · sans le son" }
                    ));
                } else {
                    ui.spinner();
                    ui.label("Démarrage du partage d’écran…");
                }
            });
        }
        for identity in &status.remotes {
            let name = self.screen_name(identity);
            let watching = self.screen_watching(identity);
            // Shown in the scene already, with its own way back.
            if watching && !self.screen_ui.detached {
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(LIVE, "●");
                ui.label(format!("{name} partage son écran."));
                if ui
                    .small_button(if watching { "Masquer" } else { "Regarder" })
                    .clicked()
                {
                    self.screen_toggle(identity);
                }
            });
        }
    }
    /// Floating windows: the choice of what to share, and the friend's screen.
    pub(crate) fn draw_screen_windows(&mut self, ctx: &egui::Context) {
        self.draw_screen_picker(ctx);
        let status = screen::status();
        // A screen is only ever shown because the player asked for it: nothing opens by
        // itself, and when the companion being watched stops, the viewer closes.
        let current = self
            .screen_ui
            .selected
            .clone()
            .filter(|who| self.screen_ui.viewer && status.remotes.contains(who));
        let Some(current) = current else {
            self.screen_ui.viewer = false;
            self.screen_ui.detached = false;
            self.screen_ui.texture = None;
            screen::watch(false, None);
            if std::mem::take(&mut self.screen_ui.playing) {
                self.audio.remove_remote(SOUND);
            }
            return;
        };
        screen::watch(true, Some(current.clone()));
        // The sound of the watched screen has its own volume, apart from voices and music.
        let has_sound = status.sounds.contains(&current);
        let heard = screen::take_audio();
        if !heard.is_empty() {
            self.screen_ui.playing = true;
            self.audio.push_stereo(SOUND, &heard, false);
        }
        self.audio.set_remote_volume(
            SOUND,
            if self.screen_ui.muted {
                0.
            } else {
                self.screen_ui.volume
            },
        );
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
        let mut sound = (self.screen_ui.volume, self.screen_ui.muted);
        let texture = self.screen_ui.texture.clone();
        let content = |ui: &mut egui::Ui, detach: &mut bool, sound: &mut (f32, bool)| {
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
                ui.separator();
                if has_sound {
                    let (volume, muted) = sound;
                    if ui
                        .small_button(if *muted { "Remettre le son" } else { "Couper le son" })
                        .on_hover_text("Ne change que le son de cet écran, pas les voix.")
                        .clicked()
                    {
                        *muted = !*muted;
                    }
                    let mut percent = if *muted { 0. } else { *volume * 100. };
                    if ui
                        .add(
                            egui::Slider::new(&mut percent, 0.0..=150.0)
                                .suffix(" %")
                                .fixed_decimals(0)
                                .text("Son"),
                        )
                        .on_hover_text("Volume du son de cet écran, chez vous seulement.")
                        .changed()
                    {
                        *volume = (percent / 100.).clamp(0., 1.5);
                        *muted = percent < 0.5;
                    }
                } else {
                    ui.label(RichText::new("Partage sans le son").color(MUTED));
                }
            });
            // Take the whole area, so the window keeps the size the player gave it.
            let area = ui.available_size().max(egui::vec2(480., 270.));
            let (rect, _) = ui.allocate_exact_size(area, egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 6., egui::Color32::from_rgb(17, 12, 10));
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
                    egui::CentralPanel::default()
                        .show(ctx, |ui| content(ui, &mut detach, &mut sound));
                    if ctx.input(|i| i.viewport().close_requested()) {
                        open = false;
                    }
                },
            );
        }
        // Not detached: the scene of the room shows it, see `draw_screen_stage`.
        self.screen_ui.detached = detach;
        (self.screen_ui.volume, self.screen_ui.muted) = sound;
        if !open {
            self.screen_ui.viewer = false;
            self.screen_ui.detached = false;
        }
    }
    /// The watched screen takes the scene, the companions shrink to a row under it.
    /// Returns false when nothing is watched here, so the scene shows the companions.
    pub(crate) fn draw_screen_stage(&mut self, ui: &mut egui::Ui) -> bool {
        let status = screen::status();
        let Some(current) = self.screen_ui.selected.clone().filter(|who| {
            self.screen_ui.viewer && !self.screen_ui.detached && status.remotes.contains(who)
        }) else {
            return false;
        };
        let name = self.screen_name(&current);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(LIVE, "● EN DIRECT");
            ui.label(
                RichText::new(format!("{name} partage son écran"))
                    .font(crate::ui_theme::fantasy_font(17.))
                    .color(GOLD),
            );
            if ui
                .button("Revenir au feu")
                .on_hover_text("Masquer cet écran et retrouver les compagnons.")
                .clicked()
            {
                self.screen_ui.viewer = false;
            }
            if ui
                .button("Fenêtre séparée")
                .on_hover_text("Pratique pour un second écran ou le plein écran.")
                .clicked()
            {
                self.screen_ui.detached = true;
            }
            if status.sounds.contains(&current) {
                ui.spacing_mut().slider_width = 64.;
                let mut percent = if self.screen_ui.muted {
                    0.
                } else {
                    self.screen_ui.volume * 100.
                };
                ui.label("Son");
                if ui
                    .add(
                        egui::Slider::new(&mut percent, 0.0..=150.0)
                            .suffix(" %")
                            .fixed_decimals(0),
                    )
                    .on_hover_text("Volume du son de cet écran, chez vous seulement.")
                    .changed()
                {
                    self.screen_ui.volume = (percent / 100.).clamp(0., 1.5);
                    self.screen_ui.muted = percent < 0.5;
                }
            } else {
                ui.label(RichText::new("Partage sans le son").color(MUTED));
            }
        });
        let rest = ui.available_rect_before_wrap();
        let view = egui::Rect::from_min_max(
            rest.min,
            egui::pos2(rest.right(), (rest.bottom() - 100.).max(rest.top() + 80.)),
        );
        ui.painter()
            .rect_filled(view, 10., egui::Color32::from_rgb(17, 12, 10));
        ui.painter().rect_stroke(
            view,
            10.,
            egui::Stroke::new(1., crate::ui_theme::pal::LINE),
            egui::StrokeKind::Inside,
        );
        match &self.screen_ui.texture {
            Some(texture) => {
                let size = texture.size_vec2();
                let room = view.shrink(2.);
                let scale = (room.width() / size.x).min(room.height() / size.y);
                ui.painter().image(
                    texture.id(),
                    egui::Rect::from_center_size(room.center(), size * scale),
                    egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
                    egui::Color32::WHITE,
                );
            }
            None => {
                ui.painter().text(
                    view.center(),
                    egui::Align2::CENTER_CENTER,
                    "En attente de l’image…",
                    egui::FontId::proportional(16.),
                    MUTED,
                );
            }
        }
        let below = egui::Rect::from_min_max(egui::pos2(rest.left(), view.bottom() + 8.), rest.max);
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(below)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        self.draw_native_roster(&mut row, true);
        true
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
                ui.set_width(480.);
                ui.label("Que voulez-vous montrer aux compagnons du salon ?");
                ui.small(RichText::new("Tout le salon peut regarder.").color(MUTED));
                ui.add_space(6.);
                ui.checkbox(&mut self.screen_ui.with_sound, "Partager aussi le son");
                ui.small(
                    RichText::new(if self.screen_ui.with_sound {
                        "Une fenêtre : le son de cette application. Un écran : tout le son du PC, sauf les voix de La Taverne."
                    } else {
                        "Seule l’image sera envoyée."
                    })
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
                        let mut targets: Vec<_> = self
                            .screen_ui
                            .targets
                            .iter()
                            .filter(|t| t.kind == kind)
                            // Helper windows of other applications: nothing to show in them.
                            .filter(|t| kind == screen::Kind::Screen || !t.title.ends_with("-siw"))
                            .collect();
                        if targets.is_empty() {
                            continue;
                        }
                        if kind == screen::Kind::Window {
                            targets.sort_by_key(|t| window_label(&t.title).0.to_lowercase());
                        }
                        ui.strong(heading);
                        for target in targets {
                            // The application first: a browser's title starts with its tab.
                            let (app, detail) = match kind {
                                screen::Kind::Screen => (target.title.as_str(), ""),
                                screen::Kind::Window => window_label(&target.title),
                            };
                            let mut label = egui::text::LayoutJob::default();
                            let font = egui::TextStyle::Button.resolve(ui.style());
                            label.append(
                                app,
                                0.,
                                egui::TextFormat::simple(font.clone(), crate::ui_theme::pal::TEXT),
                            );
                            if !detail.is_empty() {
                                label.append(
                                    &format!("  ·  {detail}"),
                                    0.,
                                    egui::TextFormat::simple(font, MUTED),
                                );
                            }
                            if ui
                                .add_sized(
                                    [ui.available_width(), 28.],
                                    egui::Button::new(label).truncate(),
                                )
                                .on_hover_text(&target.title)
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
            screen::start(target, self.screen_ui.quality, self.screen_ui.with_sound);
            self.screen_ui.picker = false;
        }
        if !open {
            self.screen_ui.picker = false;
        }
    }
}

/// A window title as (application, rest). Most applications end their title with their own
/// name (« page - Google Chrome », « salon - Discord »): the picker shows that name first.
fn window_label(title: &str) -> (&str, &str) {
    let cut = [" - ", " – ", " — "]
        .iter()
        .filter_map(|separator| title.rfind(separator).map(|at| (at, separator.len())))
        .max_by_key(|(at, _)| *at);
    match cut {
        Some((at, width)) => {
            let app = title[at + width..].trim();
            let detail = title[..at].trim();
            if app.is_empty() || detail.is_empty() || app.chars().count() > 40 {
                (title, "")
            } else {
                (app, detail)
            }
        }
        None => (title, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::window_label;
    #[test]
    fn the_application_name_comes_first_in_the_share_picker() {
        assert_eq!(
            window_label("(878) Vérino - YouTube - Google Chrome"),
            ("Google Chrome", "(878) Vérino - YouTube")
        );
        assert_eq!(
            window_label("#la-taverne | Esport Des Sacres - Discord"),
            ("Discord", "#la-taverne | Esport Des Sacres")
        );
        assert_eq!(window_label("Claude"), ("Claude", ""));
        assert_eq!(window_label("Notes — Bloc-notes"), ("Bloc-notes", "Notes"));
        assert_eq!(window_label(" - "), (" - ", ""));
    }
}
