use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, TextureHandle, Vec2};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Splash {
    started: Option<Instant>,
    finished: bool,
    capture_requested: bool,
}

impl Splash {
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        background: &TextureHandle,
        emblem: &TextureHandle,
        skin: crate::ui_season::Skin,
    ) -> bool {
        if self.finished {
            return false;
        }
        let elapsed = self
            .started
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f32();
        // Capture the real startup viewport before the regular UI diagnostics begin.
        if let Some(directory) = std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK") {
            ctx.input(|i| {
                for event in &i.events {
                    if let egui::Event::Screenshot { image, .. } = event {
                        let pixels: Vec<u8> =
                            image.pixels.iter().flat_map(|p| p.to_array()).collect();
                        if let Err(error) = image::save_buffer(
                            std::path::PathBuf::from(&directory).join("startup.png"),
                            &pixels,
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                        ) {
                            eprintln!("Startup capture failed: {error}");
                        }
                    }
                }
            });
            if elapsed > 0.8 && !self.capture_requested {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                self.capture_requested = true;
            }
        }
        let skip = elapsed > 0.15
            && ctx.input(|i| {
                i.pointer.any_click()
                    || i.key_pressed(egui::Key::Enter)
                    || i.key_pressed(egui::Key::Space)
                    || i.key_pressed(egui::Key::Escape)
            });
        if elapsed >= 2.2 || skip {
            self.finished = true;
            return false;
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter();
                let center = rect.center();
                let noel = skin == crate::ui_season::Skin::Noel;
                let scale = (rect.height() / 820.)
                    .min(rect.width() / 1250.)
                    .clamp(0.65, 1.3);
                let image_aspect = background.size_vec2().x / background.size_vec2().y;
                let view_aspect = rect.width() / rect.height();
                let crop = (view_aspect / image_aspect).min(1.);
                let uv = Rect::from_min_max(
                    Pos2::new((1. - crop) * 0.5, 0.),
                    Pos2::new((1. + crop) * 0.5, 1.),
                );
                painter.image(background.id(), rect, uv, Color32::WHITE);
                painter.rect_filled(rect, 0., Color32::from_rgba_unmultiplied(17, 12, 10, 222));
                let border = rect.shrink(24. * scale);
                painter.rect_stroke(
                    border,
                    8.,
                    Stroke::new(1., Color32::from_rgb(104, 82, 48)),
                    egui::StrokeKind::Inside,
                );
                let logo_center = center + Vec2::new(0., -85. * scale);
                for radius in (1..=12).rev() {
                    painter.circle_filled(
                        logo_center,
                        (85. + radius as f32 * 7.) * scale,
                        Color32::from_rgba_unmultiplied(220, 135, 40, 3),
                    );
                }
                painter.circle_stroke(
                    logo_center,
                    145. * scale,
                    Stroke::new(1., Color32::from_rgb(100, 79, 44)),
                );
                painter.image(
                    emblem.id(),
                    Rect::from_center_size(logo_center, Vec2::splat(260. * scale)),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                    Color32::WHITE,
                );
                painter.text(
                    center + Vec2::new(0., 100. * scale),
                    Align2::CENTER_CENTER,
                    "La Taverne",
                    crate::ui_theme::fantasy_font(60. * scale),
                    crate::GOLD,
                );
                let ornament_y = center.y + 154. * scale;
                for direction in [-1., 1.] {
                    painter.line_segment(
                        [
                            Pos2::new(center.x + direction * 22. * scale, ornament_y),
                            Pos2::new(center.x + direction * 170. * scale, ornament_y),
                        ],
                        Stroke::new(1., Color32::from_rgb(141, 109, 61)),
                    );
                }
                let diamond: Vec<Pos2> = [(0., -5.), (5., 0.), (0., 5.), (-5., 0.)]
                    .iter()
                    .map(|(x, y)| Pos2::new(center.x + x * scale, ornament_y + y * scale))
                    .collect();
                painter.add(egui::Shape::convex_polygon(
                    diamond,
                    crate::GOLD,
                    Stroke::NONE,
                ));
                painter.text(
                    center + Vec2::new(0., 195. * scale),
                    Align2::CENTER_CENTER,
                    "VOTRE FEU DE CAMP",
                    egui::FontId::proportional(16. * scale),
                    crate::MUTED,
                );
                painter.text(
                    center + Vec2::new(0., 230. * scale),
                    Align2::CENTER_CENTER,
                    if noel {
                        "Joyeux Noël, compagnons : une place vous attend près du feu."
                    } else {
                        "Une place vous attend, entre compagnons."
                    },
                    egui::FontId::proportional(15. * scale),
                    Color32::from_rgb(205, 198, 178),
                );
                if noel {
                    crate::ui_season::snow(painter, rect, f64::from(elapsed));
                }
                for n in 0..if noel { 0 } else { 18 } {
                    let x = rect.left() + rect.width() * ((n as f32 * 0.618).fract());
                    let y = rect.bottom()
                        - ((n as f32 * 43. + elapsed * (13. + (n % 4) as f32 * 3.))
                            % rect.height());
                    painter.circle_filled(
                        Pos2::new(x, y),
                        (1. + (n % 2) as f32 * 0.5) * scale,
                        Color32::from_rgba_unmultiplied(244, 176, 78, 75),
                    );
                }
                painter.text(
                    Pos2::new(center.x, rect.bottom() - 48. * scale),
                    Align2::CENTER_CENTER,
                    "Cliquer ou appuyer sur Entrée pour continuer",
                    egui::FontId::proportional(12.),
                    crate::MUTED,
                );
            });
        ctx.request_repaint_after(Duration::from_millis(33));
        true
    }
}
