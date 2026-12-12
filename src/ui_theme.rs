use eframe::egui::{self, Color32, FontId, TextStyle};

/// The wood-and-ember palette shared by the whole application.
#[allow(dead_code)]
pub mod pal {
    use eframe::egui::Color32;
    pub const BG: Color32 = Color32::from_rgb(21, 16, 13);
    pub const WOOD: Color32 = Color32::from_rgb(29, 22, 18);
    pub const PANEL: Color32 = Color32::from_rgb(38, 29, 23);
    pub const PANEL2: Color32 = Color32::from_rgb(53, 40, 31);
    pub const LINE: Color32 = Color32::from_rgb(77, 60, 47);
    pub const TEXT: Color32 = Color32::from_rgb(244, 234, 219);
    pub const MUTED: Color32 = Color32::from_rgb(188, 171, 149);
    pub const GOLD: Color32 = Color32::from_rgb(233, 196, 119);
    pub const EMBER: Color32 = Color32::from_rgb(242, 144, 63);
    pub const RED: Color32 = Color32::from_rgb(243, 138, 116);
    pub const GREEN: Color32 = Color32::from_rgb(155, 214, 132);
}
/// Heights of the tab bar and of the action bar; floating dialogs stay between them.
pub const TOP_BAR: f32 = 60.;
pub const BOTTOM_BAR: f32 = 72.;
pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "taverne-title".into(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Cinzel.ttf")).into(),
    );
    fonts.font_data.insert(
        "taverne-body".into(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/AlegreyaSans-Regular.ttf"))
            .into(),
    );
    // Lato stays behind Alegreya Sans for the few signs it lacks (arrows in the feed).
    fonts.font_data.insert(
        "taverne-fallback".into(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Lato-Regular.ttf")).into(),
    );
    let mut title_fallbacks = fonts.families[&egui::FontFamily::Proportional].clone();
    title_fallbacks.insert(0, "taverne-fallback".into());
    title_fallbacks.insert(0, "taverne-title".into());
    fonts
        .families
        .insert(egui::FontFamily::Name("Fantasy".into()), title_fallbacks);
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "taverne-body".into());
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(1, "taverne-fallback".into());
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    // No global override: it would also repaint placeholders, weak text and links
    // in the body colour, and a hint would read as typed text.
    style.visuals.override_text_color = None;
    style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(242, 238, 228);
    style.visuals.weak_text_color = Some(Color32::from_rgb(154, 136, 116));
    style.visuals.panel_fill = pal::BG;
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, pal::LINE);
    style.visuals.window_fill = Color32::from_rgb(38, 29, 23);
    style.visuals.extreme_bg_color = Color32::from_rgb(24, 18, 15);
    style.visuals.faint_bg_color = Color32::from_rgb(45, 34, 27);
    style.visuals.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(100, 82, 66));
    style.visuals.window_corner_radius = egui::CornerRadius::same(12);
    style.visuals.selection.bg_fill = Color32::from_rgb(88, 70, 39);
    style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, crate::GOLD);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(50, 38, 29);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(50, 38, 29);
    style.visuals.widgets.inactive.bg_stroke =
        egui::Stroke::new(1.0_f32, Color32::from_rgb(83, 66, 52));
    style.visuals.widgets.inactive.fg_stroke.color = Color32::from_rgb(242, 231, 216);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(67, 52, 40);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(67, 52, 40);
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, crate::GOLD);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(64, 64, 42);
    for widget in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
    ] {
        widget.corner_radius = egui::CornerRadius::same(8);
    }
    style.spacing.item_spacing = egui::vec2(10., 9.);
    style.spacing.button_padding = egui::vec2(14., 9.);
    style.spacing.interact_size = egui::vec2(40., 32.);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(16.));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(15.));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.));
    style
        .text_styles
        .insert(TextStyle::Heading, fantasy_font(21.));
    ctx.set_style(style);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
}
pub fn fantasy_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("Fantasy".into()))
}

pub fn dialog_frame() -> egui::Frame {
    egui::Frame::window(&egui::Style::default())
        .fill(Color32::from_rgb(32, 24, 20))
        .stroke(egui::Stroke::new(1.2, Color32::from_rgb(133, 103, 58)))
        .corner_radius(12)
        .inner_margin(16)
}

pub fn dialog_banner(ui: &mut egui::Ui, icon: egui::TextureId, title: &str, subtitle: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(46, 35, 27))
        .stroke(egui::Stroke::new(1., Color32::from_rgb(89, 76, 52)))
        .corner_radius(9)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(egui::Image::new((icon, egui::vec2(56., 56.))).corner_radius(7));
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(fantasy_font(20.))
                            .color(crate::GOLD),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(subtitle)
                                .size(13.)
                                .color(Color32::from_rgb(206, 191, 172)),
                        )
                        .wrap(),
                    );
                });
            });
        });
    ui.add_space(12.);
}

pub fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.add_space(7.);
    ui.label(
        egui::RichText::new(title)
            .font(fantasy_font(16.))
            .color(crate::GOLD),
    );
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 3.), egui::Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(1., Color32::from_rgb(73, 70, 52)),
    );
    ui.add_space(3.);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_light_preference_cannot_replace_native_palette() {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::ThemePreference::Light);
        apply(&ctx);
        assert_eq!(ctx.theme(), egui::Theme::Dark);
        assert_eq!(
            ctx.style().visuals.panel_fill,
            pal::BG
        );
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("La Taverne");
            });
        });
        assert_eq!(ctx.theme(), egui::Theme::Dark);
        assert!(ctx.style().visuals.dark_mode);
    }
}


/// Background of the tab bar and of the action bar.
pub fn bar_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(pal::WOOD)
        .inner_margin(egui::Margin::symmetric(16, 0))
}

/// A tab of the top bar: full height, gold underline when selected, optional head count.
pub fn tab(ui: &mut egui::Ui, label: &str, count: Option<usize>, selected: bool) -> egui::Response {
    let font = FontId::proportional(15.);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), pal::TEXT);
    let badge = count.map(|n| {
        ui.painter()
            .layout_no_wrap(n.to_string(), FontId::proportional(12.), pal::TEXT)
    });
    let badge_width = badge.as_ref().map_or(0., |b| b.size().x.max(8.) + 12. + 8.);
    let size = egui::vec2(text.size().x + badge_width + 28., ui.available_height());
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
    });
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0., pal::GOLD.gamma_multiply(0.07));
        p.rect_filled(
            egui::Rect::from_min_max(rect.left_bottom() - egui::vec2(0., 3.), rect.right_bottom()),
            0.,
            pal::GOLD,
        );
    } else if response.has_focus() {
        p.rect_stroke(
            rect.shrink(3.),
            6.,
            egui::Stroke::new(1., pal::GOLD),
            egui::StrokeKind::Inside,
        );
    }
    let color = if selected {
        pal::GOLD
    } else if response.hovered() {
        pal::TEXT
    } else {
        pal::MUTED
    };
    p.text(
        egui::pos2(rect.left() + 14., rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    if let Some(badge) = badge {
        let width = badge.size().x.max(8.) + 12.;
        let pill = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 14. - width / 2., rect.center().y),
            egui::vec2(width, 20.),
        );
        p.rect_filled(pill, 10., pal::PANEL2);
        p.galley(pill.center() - badge.size() / 2., badge, pal::TEXT);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The player's chip at the right of the tab bar: portrait and name.
pub fn chip(ui: &mut egui::Ui, portrait: Option<egui::TextureId>, name: &str) -> egui::Response {
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), FontId::proportional(14.), pal::TEXT);
    let size = egui::vec2(text.size().x.min(150.) + 30. + 4. + 8. + 14., 38.);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{name} : réglages"))
    });
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(
        rect,
        19.,
        if response.hovered() {
            pal::PANEL2
        } else {
            pal::PANEL
        },
    );
    p.rect_stroke(
        rect,
        19.,
        egui::Stroke::new(
            1.,
            if response.hovered() || response.has_focus() {
                pal::GOLD
            } else {
                pal::LINE
            },
        ),
        egui::StrokeKind::Inside,
    );
    let face = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 19., rect.center().y),
        egui::Vec2::splat(30.),
    );
    match portrait {
        Some(id) => {
            egui::Image::new((id, face.size()))
                .corner_radius(15)
                .paint_at(ui, face);
        }
        None => {
            p.circle_filled(face.center(), 15., pal::PANEL2);
            p.text(
                face.center(),
                egui::Align2::CENTER_CENTER,
                name.chars().next().unwrap_or('?').to_uppercase().to_string(),
                FontId::proportional(15.),
                pal::GOLD,
            );
        }
    }
    p.galley(
        egui::pos2(face.right() + 8., rect.center().y - text.size().y / 2.),
        text,
        pal::TEXT,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Line pictograms of the action bar, drawn on a 24-unit grid.
#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Mic,
    Ear,
    Note,
    Mug,
    Screen,
    Door,
}

pub fn glyph(painter: &egui::Painter, center: egui::Pos2, side: f32, kind: Glyph, color: Color32) {
    let origin = center - egui::Vec2::splat(side / 2.);
    let point = |x: f32, y: f32| origin + egui::vec2(x, y) * side / 24.;
    let stroke = egui::Stroke::new((side / 12.).clamp(1.4, 2.4), color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([point(a.0, a.1), point(b.0, b.1)], stroke);
    };
    let arc = |cx: f32, cy: f32, r: f32, from: f32, to: f32| {
        let points = (0..=14)
            .map(|i| {
                let a = from + (to - from) * i as f32 / 14.;
                point(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect::<Vec<_>>();
        painter.add(egui::Shape::line(points, stroke));
    };
    let boxed = |a: (f32, f32), b: (f32, f32), radius: f32| {
        painter.rect_stroke(
            egui::Rect::from_min_max(point(a.0, a.1), point(b.0, b.1)),
            radius * side / 24.,
            stroke,
            egui::StrokeKind::Middle,
        );
    };
    use std::f32::consts::PI;
    match kind {
        Glyph::Mic => {
            boxed((9., 3.), (15., 14.), 3.);
            arc(12., 11., 6., 0., PI);
            line((12., 17.), (12., 21.));
            line((9., 21.), (15., 21.));
        }
        Glyph::Ear => {
            arc(12., 13., 8., PI, 2. * PI);
            boxed((3., 13.), (7., 19.5), 1.5);
            boxed((17., 13.), (21., 19.5), 1.5);
        }
        Glyph::Note => {
            line((9., 18.), (9., 5.));
            line((9., 5.), (19., 3.));
            line((19., 3.), (19., 16.));
            painter.circle_stroke(point(6.5, 18.), 2.5 * side / 24., stroke);
            painter.circle_stroke(point(16.5, 16.), 2.5 * side / 24., stroke);
        }
        Glyph::Mug => {
            boxed((5., 6.), (15., 20.), 2.);
            arc(15., 13., 4., -PI / 2., PI / 2.);
            line((5., 10.), (15., 10.));
        }
        Glyph::Screen => {
            boxed((3., 5.), (21., 16.), 2.);
            line((12., 16.), (12., 20.));
            line((8., 20.), (16., 20.));
        }
        Glyph::Door => {
            painter.add(egui::Shape::line(
                vec![point(13., 4.), point(5., 4.), point(5., 20.), point(13., 20.)],
                stroke,
            ));
            line((10., 12.), (21., 12.));
            line((18., 9.), (21., 12.));
            line((18., 15.), (21., 12.));
        }
    }
}

/// How a round button of the action bar reads.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    /// Something is running: gold ring.
    On,
    /// Cut: red, with a strike-through that does not rely on colour alone.
    Off,
    /// The main action: filled gold.
    Main,
}

pub fn round_button(
    ui: &mut egui::Ui,
    kind: Glyph,
    label: &str,
    tone: Tone,
    size: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let lit = enabled && (response.hovered() || response.has_focus());
    let (fill, ring, ink) = match tone {
        Tone::Plain => (pal::PANEL, pal::LINE, pal::TEXT),
        Tone::On => (pal::PANEL, pal::GOLD, pal::GOLD),
        Tone::Off => (Color32::from_rgb(61, 35, 34), pal::RED.gamma_multiply(0.7), pal::RED),
        Tone::Main => (pal::GOLD, pal::GOLD, Color32::from_rgb(36, 24, 8)),
    };
    let fade = if enabled { 1. } else { 0.5 };
    let p = ui.painter();
    let radius = size / 2.;
    p.circle_filled(
        rect.center(),
        radius,
        if lit && tone != Tone::Main {
            pal::PANEL2
        } else {
            fill.gamma_multiply(fade)
        },
    );
    p.circle_stroke(
        rect.center(),
        radius - 0.5,
        egui::Stroke::new(
            if lit { 1.6_f32 } else { 1. },
            if lit { pal::GOLD } else { ring.gamma_multiply(fade) },
        ),
    );
    let side = (size * 0.44).max(18.);
    glyph(p, rect.center(), side, kind, ink.gamma_multiply(fade));
    if tone == Tone::Off {
        let half = egui::vec2(side * 0.55, -side * 0.55);
        let ends = [rect.center() - half, rect.center() + half];
        p.line_segment(ends, egui::Stroke::new(5., fill));
        p.line_segment(ends, egui::Stroke::new(2.2, ink));
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A pill with a pictogram and a label: entering (gold) or leaving (red) the room.
pub fn pill_button(ui: &mut egui::Ui, kind: Glyph, label: &str, leaving: bool) -> egui::Response {
    let ink = if leaving { pal::RED } else { Color32::from_rgb(36, 24, 8) };
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(15.), ink);
    let size = egui::vec2(text.size().x + 18. + 8. + 36., 48.);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let lit = enabled && (response.hovered() || response.has_focus());
    let fade = if enabled { 1. } else { 0.45 };
    let p = ui.painter();
    let fill = if leaving {
        if lit {
            Color32::from_rgb(61, 35, 34)
        } else {
            pal::PANEL
        }
    } else {
        pal::GOLD.gamma_multiply(if lit { 1. } else { 0.92 })
    };
    p.rect_filled(rect, 24., fill.gamma_multiply(fade));
    p.rect_stroke(
        rect,
        24.,
        egui::Stroke::new(
            1.,
            if leaving {
                Color32::from_rgb(107, 58, 48)
            } else {
                pal::GOLD
            },
        ),
        egui::StrokeKind::Inside,
    );
    glyph(
        p,
        egui::pos2(rect.left() + 18. + 9., rect.center().y),
        18.,
        kind,
        ink.gamma_multiply(fade),
    );
    p.galley_with_override_text_color(
        egui::pos2(rect.left() + 18. + 18. + 8., rect.center().y - text.size().y / 2.),
        text,
        ink.gamma_multiply(fade),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
