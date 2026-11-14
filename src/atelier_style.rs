//! Shared native presentation for the crafting workspace. No data or network state.
use eframe::egui::{self, Align2, Color32, FontId, Rect, Response, RichText, Sense, Stroke, Vec2};

pub const BG: Color32 = Color32::from_rgb(12, 24, 28);
pub const PANEL: Color32 = Color32::from_rgb(21, 35, 39);
pub const PANEL_ALT: Color32 = Color32::from_rgb(25, 41, 44);
pub const BORDER: Color32 = Color32::from_rgb(48, 67, 68);
pub const GOLD: Color32 = Color32::from_rgb(231, 188, 118);
pub const MINT: Color32 = Color32::from_rgb(138, 202, 177);
pub const TEXT: Color32 = Color32::from_rgb(239, 235, 223);
pub const MUTED: Color32 = Color32::from_rgb(164, 184, 180);

#[derive(Clone, Copy)]
pub enum Icon {
    Craft,
    Market,
    Cart,
    Star,
    Sources,
}

pub fn icon(painter: &egui::Painter, rect: Rect, kind: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let origin = rect.center() - Vec2::splat(side * 0.5);
    let point = |x: f32, y: f32| origin + egui::vec2(x, y) * side / 24.;
    let stroke = Stroke::new((side / 16.).clamp(1., 2.2), color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([point(a.0, a.1), point(b.0, b.1)], stroke);
    };
    match kind {
        Icon::Craft => {
            painter.add(egui::Shape::closed_line(
                vec![
                    point(3., 10.),
                    point(21., 10.),
                    point(17., 14.),
                    point(14., 14.),
                    point(14., 18.),
                    point(18., 20.),
                    point(6., 20.),
                    point(10., 18.),
                    point(10., 14.),
                    point(6., 14.),
                ],
                stroke,
            ));
            line((12., 3.), (16., 7.));
            line((10., 5.), (14., 1.));
            line((14., 9.), (18., 5.));
        }
        Icon::Market => {
            painter.circle_stroke(point(10., 10.), side * 0.29, stroke);
            line((16., 8.), (20., 12.));
            painter.add(egui::Shape::line(
                vec![
                    point(20., 12.),
                    point(20., 18.),
                    point(16., 21.),
                    point(11., 21.),
                    point(7., 18.),
                ],
                stroke,
            ));
            line((10., 6.), (10., 14.));
            line((7.5, 8.), (12.5, 8.));
            line((7.5, 12.), (12.5, 12.));
        }
        Icon::Cart => {
            line((2., 4.), (5., 4.));
            painter.add(egui::Shape::line(
                vec![
                    point(5., 4.),
                    point(7., 16.),
                    point(19., 16.),
                    point(22., 7.),
                    point(6., 7.),
                ],
                stroke,
            ));
            painter.circle_stroke(point(9., 20.), side * 0.06, stroke);
            painter.circle_stroke(point(18., 20.), side * 0.06, stroke);
            line((11., 9.), (11., 13.));
            line((16., 9.), (16., 13.));
        }
        Icon::Star => {
            let points = (0..10)
                .map(|i| {
                    let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.;
                    rect.center()
                        + egui::vec2(angle.cos(), angle.sin())
                            * side
                            * if i % 2 == 0 { 0.44 } else { 0.20 }
                })
                .collect();
            painter.add(egui::Shape::closed_line(points, stroke));
        }
        Icon::Sources => {
            painter.add(egui::Shape::closed_line(
                vec![
                    point(3., 7.),
                    point(12., 3.),
                    point(21., 7.),
                    point(12., 11.),
                ],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![point(3., 12.), point(12., 16.), point(21., 12.)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![point(3., 17.), point(12., 21.), point(21., 17.)],
                stroke,
            ));
        }
    }
}

pub fn page_header(ui: &mut egui::Ui, kind: Icon, title: &str, subtitle: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.), Sense::hover());
    let emblem = Rect::from_min_size(rect.min, Vec2::splat(35.));
    let p = ui.painter();
    p.rect_filled(emblem, 10., Color32::from_rgb(43, 45, 35));
    p.rect_stroke(
        emblem,
        10.,
        Stroke::new(1.0_f32, Color32::from_rgb(85, 76, 50)),
        egui::StrokeKind::Inside,
    );
    icon(p, emblem.shrink(8.), kind, GOLD);
    let text_x = rect.left() + 49.;
    let clip =
        Rect::from_min_max(egui::pos2(text_x, rect.top()), rect.max).intersect(ui.clip_rect());
    let p = p.with_clip_rect(clip);
    p.text(
        egui::pos2(text_x, rect.top()),
        Align2::LEFT_TOP,
        title,
        crate::ui_theme::fantasy_font(21.),
        TEXT,
    );
    p.text(
        egui::pos2(text_x, rect.top() + 25.),
        Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(11.),
        MUTED,
    );
}

pub fn nav_button(
    ui: &mut egui::Ui,
    kind: Icon,
    label: &str,
    selected: bool,
    badge: Option<usize>,
) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let p = ui.painter();
    let hovered = response.hovered() || response.has_focus();
    if selected || hovered {
        p.rect_filled(
            rect,
            8.,
            if selected {
                Color32::from_rgb(49, 47, 34)
            } else {
                PANEL_ALT
            },
        );
        p.rect_stroke(
            rect,
            8.,
            Stroke::new(
                1.0_f32,
                if selected {
                    Color32::from_rgb(109, 88, 50)
                } else {
                    BORDER
                },
            ),
            egui::StrokeKind::Inside,
        );
    }
    if selected {
        p.rect_filled(
            Rect::from_min_size(rect.min + egui::vec2(0., 10.), egui::vec2(3., 24.)),
            2.,
            GOLD,
        );
    }
    icon(
        p,
        Rect::from_min_size(rect.min + egui::vec2(11., 12.), Vec2::splat(20.)),
        kind,
        if selected { GOLD } else { MUTED },
    );
    let reserved = if badge.is_some() { 32. } else { 6. };
    let text_rect = Rect::from_min_max(
        rect.min + egui::vec2(41., 0.),
        rect.max - egui::vec2(reserved, 0.),
    );
    p.with_clip_rect(text_rect.intersect(ui.clip_rect())).text(
        text_rect.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.),
        if selected { GOLD } else { TEXT },
    );
    if let Some(count) = badge {
        let pill = Rect::from_center_size(
            rect.right_center() - egui::vec2(17., 0.),
            egui::vec2(24., 22.),
        );
        p.rect_filled(pill, 6., Color32::from_rgb(61, 57, 39));
        p.text(
            pill.center(),
            Align2::CENTER_CENTER,
            if count > 99 {
                "99+".into()
            } else {
                count.to_string()
            },
            FontId::proportional(11.),
            GOLD,
        );
    }
    response.on_hover_text(label)
}

pub fn status(ui: &mut egui::Ui, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(11.), color);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2((galley.size().x + 14.).min(ui.available_width()), 22.),
        Sense::hover(),
    );
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, 5., color.gamma_multiply(0.13));
    p.galley(rect.min + egui::vec2(7., 4.), galley, color);
}

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> Response {
    ui.add_sized(
        egui::vec2(ui.available_width(), 35.),
        egui::Button::new(RichText::new(label).strong().color(BG))
            .fill(GOLD)
            .corner_radius(7.),
    )
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(10)
        .inner_margin(14)
}

pub fn empty_state(ui: &mut egui::Ui, kind: Icon, title: &str, detail: &str) {
    card_frame().show(ui, |ui| {
        let (emblem, _) = ui.allocate_exact_size(Vec2::splat(32.), Sense::hover());
        icon(ui.painter(), emblem.shrink(3.), kind, GOLD);
        ui.add_space(3.);
        ui.label(RichText::new(title).size(17.).color(TEXT));
        ui.add(egui::Label::new(RichText::new(detail).size(12.).color(MUTED)).wrap());
    });
}

pub fn workspace(ui: &mut egui::Ui, area: Rect, navigation: Rect) {
    let p = ui.painter();
    p.rect_filled(area, 0., BG);
    let side = Rect::from_min_max(
        navigation.min - egui::vec2(8., 8.),
        navigation.max + egui::vec2(4., 8.),
    );
    p.rect_filled(side, 0., Color32::from_rgb(17, 31, 34));
    p.line_segment(
        [side.right_top(), side.right_bottom()],
        Stroke::new(1.0_f32, BORDER),
    );
}

pub fn apply_spacing(ui: &mut egui::Ui) {
    let style = ui.style_mut();
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.extreme_bg_color = BG;
    style.visuals.faint_bg_color = PANEL;
    style.spacing.button_padding = egui::vec2(11., 7.);
    style.spacing.item_spacing = egui::vec2(9., 8.);
}
