//! Seasonal decor painted over the regular interface. Nothing here moves a control or changes
//! a layout: a skin is a set of drawings, chosen by the date or by the player.
//!
//! To add a season: a variant of `Skin`, its dates in `in_season`, its name in `CHOICES` and in
//! `option_label` (main.rs), then its drawings where `Skin::Noel` is tested.
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skin {
    None,
    Noel,
}

/// Values of `Settings::season_skin`, in the order offered.
pub const CHOICES: [&str; 3] = ["auto", "off", "noel"];

/// The skin the calendar calls for. Christmas runs from 1 December to Epiphany.
fn in_season(month: u32, day: u32) -> Skin {
    match (month, day) {
        (12, _) | (1, 1..=6) => Skin::Noel,
        _ => Skin::None,
    }
}

fn resolve(setting: &str, month: u32, day: u32) -> Skin {
    match setting {
        "noel" => Skin::Noel,
        "off" => Skin::None,
        _ => in_season(month, day),
    }
}

pub fn current(setting: &str) -> Skin {
    // The capture bench chooses its decor itself, whatever the day it runs.
    static FORCED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let forced = FORCED.get_or_init(|| {
        std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK")?;
        std::env::var("TAVERNE_NATIVE_RENDER_SKIN").ok()
    });
    use chrono::Datelike;
    let today = chrono::Local::now().date_naive();
    resolve(forced.as_deref().unwrap_or(setting), today.month(), today.day())
}

impl crate::App {
    pub(crate) fn skin(&self) -> Skin {
        current(&self.data.settings.season_skin)
    }
    /// The picture of a room: the one of the season when it exists, the usual one otherwise.
    pub(crate) fn room_texture(&self, room: &str) -> Option<&egui::TextureHandle> {
        let seasonal = match self.skin() {
            Skin::Noel => self.textures.get(&format!("{room}-noel")),
            Skin::None => None,
        };
        seasonal.or_else(|| self.textures.get(room))
    }
    /// Clock of the decor, frozen when the player asked for a still one. With `smooth`, asks
    /// for the next frame too, but only while the window has the focus.
    pub(crate) fn season_clock(&self, ctx: &egui::Context, smooth: bool) -> f64 {
        if self.data.settings.reduced_motion {
            return 0.;
        }
        if smooth && ctx.input(|i| i.focused) {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        ctx.input(|i| i.time)
    }
}

/// A repeatable value in 0..1 for flake `n`.
fn noise(n: u32, salt: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / 16_777_216.
}

/// Snow falling inside `rect`: near flakes are larger, brighter and faster.
pub fn snow(painter: &egui::Painter, rect: Rect, time: f64) {
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let count = ((rect.area() / 7000.) as u32).clamp(30, 170);
    let fall = f64::from(rect.height() + 24.);
    for n in 0..count {
        let depth = noise(n, 3);
        let speed = f64::from(16. + depth * 30.);
        let y = ((f64::from(noise(n, 2)) * fall + time * speed) % fall) as f32 - 12.;
        let sway = (time * f64::from(0.35 + noise(n, 4) * 0.5) + f64::from(n)).sin() as f32;
        painter.circle_filled(
            Pos2::new(
                rect.left() + noise(n, 1) * rect.width() + sway * (6. + depth * 10.),
                rect.top() + y,
            ),
            0.9 + depth * 2.1,
            Color32::from_rgba_unmultiplied(238, 243, 250, (70. + depth * 120.) as u8),
        );
    }
}

/// A string of lights hanging from the top edge of the tab bar, in the strip above the tabs.
pub fn garland(painter: &egui::Painter, bar: Rect, time: f64) {
    const BULBS: [Color32; 4] = [
        Color32::from_rgb(232, 78, 64),
        Color32::from_rgb(244, 198, 96),
        Color32::from_rgb(104, 196, 118),
        Color32::from_rgb(110, 176, 236),
    ];
    let swags = (bar.width() / 104.).round().max(1.) as usize;
    let span = bar.width() / swags as f32;
    let at = |swag: usize, t: f32| {
        Pos2::new(
            bar.left() + (swag as f32 + t) * span,
            bar.top() - 1. + 28. * t * (1. - t),
        )
    };
    for swag in 0..swags {
        painter.add(Shape::line(
            (0..=12).map(|i| at(swag, i as f32 / 12.)).collect(),
            Stroke::new(1., Color32::from_rgb(78, 104, 66)),
        ));
        for bulb in 0..4 {
            let index = swag * 4 + bulb;
            let centre = at(swag, (bulb as f32 + 0.5) / 4.) + egui::vec2(0., 2.6);
            let glow = 0.7 + 0.3 * (time * 1.6 + index as f64 * 2.4).sin() as f32;
            let color = BULBS[index % BULBS.len()];
            painter.circle_filled(centre, 6., color.gamma_multiply(0.10 * glow));
            painter.circle_filled(centre, 2.5, color.gamma_multiply(0.55 + 0.45 * glow));
        }
    }
}

/// Snow settled along the top edge of the action bar, inside its free margin.
pub fn snow_ledge(painter: &egui::Painter, bar: Rect) {
    let color = Color32::from_rgba_unmultiplied(226, 234, 245, 200);
    let steps = (bar.width() / 5.).ceil() as u32;
    let mut mesh = egui::Mesh::default();
    let mut edge = Vec::with_capacity(steps as usize + 1);
    for i in 0..=steps {
        let x = (bar.left() + i as f32 * 5.).min(bar.right());
        let depth = 2.2 + 1.1 * (x * 0.031).sin() + 0.7 * (x * 0.0117 + 1.3).sin();
        let low = Pos2::new(x, bar.top() + depth.max(1.));
        mesh.colored_vertex(Pos2::new(x, bar.top()), color);
        mesh.colored_vertex(low, color);
        edge.push(low);
        if i > 0 {
            let v = i * 2;
            mesh.add_triangle(v - 2, v - 1, v + 1);
            mesh.add_triangle(v - 2, v + 1, v);
        }
    }
    painter.add(Shape::mesh(mesh));
    // The mesh has hard edges: a soft line smooths the lower one.
    painter.add(Shape::line(edge, Stroke::new(1., color.gamma_multiply(0.6))));
}

/// The painted bonnet, sitting on the rim of a round portrait of the given radius: the face
/// stays clear. `room` is the height free above the portrait.
pub fn bonnet(
    ui: &egui::Ui,
    texture: &egui::TextureHandle,
    centre: Pos2,
    radius: f32,
    room: f32,
) {
    let shape = texture.size_vec2().y / texture.size_vec2().x;
    let width = radius.min(room / shape);
    let size = egui::vec2(width, width * shape);
    // The fur overlaps the rim by a few pixels, as if resting on it.
    let brim = centre + egui::vec2(radius * 0.05, size.y * 0.1 - radius);
    egui::Image::new(texture)
        .rotate(0.12, egui::Vec2::splat(0.5))
        .paint_at(
            ui,
            Rect::from_center_size(brim - egui::vec2(0., size.y / 2.), size),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_brings_christmas_from_december_to_epiphany() {
        assert_eq!(resolve("auto", 12, 1), Skin::Noel);
        assert_eq!(resolve("auto", 12, 31), Skin::Noel);
        assert_eq!(resolve("auto", 1, 6), Skin::Noel);
        assert_eq!(resolve("auto", 1, 7), Skin::None);
        assert_eq!(resolve("auto", 11, 30), Skin::None);
        assert_eq!(resolve("auto", 7, 14), Skin::None);
    }

    #[test]
    fn the_player_choice_wins_over_the_calendar() {
        assert_eq!(resolve("off", 12, 25), Skin::None);
        assert_eq!(resolve("noel", 7, 14), Skin::Noel);
        // A value written by a later version falls back to the calendar.
        assert_eq!(resolve("halloween", 12, 25), Skin::Noel);
        assert_eq!(resolve("", 7, 14), Skin::None);
    }

    #[test]
    fn every_choice_offered_has_a_name() {
        for choice in CHOICES {
            assert_ne!(crate::option_label(choice), choice);
        }
    }

    #[test]
    fn flakes_are_spread_and_stay_in_range() {
        let values: Vec<f32> = (0..200).map(|n| noise(n, 1)).collect();
        assert!(values.iter().all(|v| (0. ..1.).contains(v)));
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        assert!((0.4..0.6).contains(&mean));
    }
}
