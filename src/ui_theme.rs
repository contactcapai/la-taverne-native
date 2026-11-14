use eframe::egui::{self, Color32, FontId, TextStyle};
pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "taverne-title".into(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Cinzel.ttf")).into(),
    );
    fonts.font_data.insert(
        "taverne-body".into(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Lato-Regular.ttf")).into(),
    );
    let mut title_fallbacks = fonts.families[&egui::FontFamily::Proportional].clone();
    title_fallbacks.insert(0, "taverne-title".into());
    fonts
        .families
        .insert(egui::FontFamily::Name("Fantasy".into()), title_fallbacks);
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "taverne-body".into());
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.override_text_color = Some(Color32::from_rgb(242, 238, 228));
    style.visuals.panel_fill = Color32::from_rgb(13, 27, 31);
    style.visuals.window_fill = Color32::from_rgb(18, 36, 40);
    style.visuals.extreme_bg_color = Color32::from_rgb(10, 23, 27);
    style.visuals.faint_bg_color = Color32::from_rgb(22, 42, 46);
    style.visuals.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(71, 92, 90));
    style.visuals.window_corner_radius = egui::CornerRadius::same(12);
    style.visuals.selection.bg_fill = Color32::from_rgb(88, 70, 39);
    style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, crate::GOLD);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(25, 46, 50);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(25, 46, 50);
    style.visuals.widgets.inactive.bg_stroke =
        egui::Stroke::new(1.0_f32, Color32::from_rgb(53, 76, 78));
    style.visuals.widgets.inactive.fg_stroke.color = Color32::from_rgb(230, 235, 227);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 62, 65);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(38, 62, 65);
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
        .insert(TextStyle::Body, FontId::proportional(15.));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.));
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
        .fill(Color32::from_rgb(16, 30, 33))
        .stroke(egui::Stroke::new(1.2, Color32::from_rgb(133, 103, 58)))
        .corner_radius(12)
        .inner_margin(16)
}

pub fn dialog_banner(ui: &mut egui::Ui, icon: egui::TextureId, title: &str, subtitle: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(32, 40, 37))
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
                                .color(Color32::from_rgb(185, 199, 187)),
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
            Color32::from_rgb(13, 27, 31)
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

/// Native, resolution-independent navigation with labelled pictograms.
pub fn navigation_button(
    ui: &mut egui::Ui,
    kind: &str,
    label: &str,
    selected: bool,
    icon: egui::TextureId,
) -> egui::Response {
    let width = match kind {
        "jukebox" | "craft" | "connection" => 124.,
        "companions" => 150.,
        _ => 190.,
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 48.), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let active = selected || response.hovered() || response.has_focus();
    let p = ui.painter();
    let gold = Color32::from_rgb(237, 189, 119);
    p.rect_filled(
        rect,
        9.,
        if active {
            Color32::from_rgb(39, 53, 50)
        } else {
            Color32::from_rgb(19, 36, 40)
        },
    );
    p.rect_stroke(
        rect,
        9.,
        egui::Stroke::new(
            1.,
            if active {
                Color32::from_rgb(135, 111, 70)
            } else {
                Color32::from_rgb(38, 59, 61)
            },
        ),
        egui::StrokeKind::Inside,
    );
    if selected {
        p.rect_filled(
            egui::Rect::from_min_size(rect.min + egui::vec2(0., 12.), egui::vec2(3., 24.)),
            2.,
            gold,
        );
    }
    p.image(
        icon,
        egui::Rect::from_min_size(rect.min + egui::vec2(7., 5.), egui::vec2(38., 38.)),
        egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
        Color32::WHITE,
    );
    p.text(
        rect.min + egui::vec2(55., 24.),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.),
        if selected {
            gold
        } else {
            Color32::from_rgb(237, 235, 225)
        },
    );
    response.on_hover_text(match kind {
        "jukebox" => "Choisir et partager la musique du salon",
        "craft" => "Trouver un artisan et ses recettes",
        "companions" => "Retrouver les personnages de votre carnet",
        "connection" => "Connexion au salon et préférences de l’application",
        "voice" => "Microphone, effets de voix et retour casque",
        "ambience" => "Sons du lieu et annonces d’entrée",
        "profile" => "Nom, portrait et préférences",
        _ => "Personnages, équipement et métiers",
    })
}

/// Footer actions keep text and a visible strike-through for muted states.
pub fn control_button(
    ui: &mut egui::Ui,
    label: &str,
    icon: egui::TextureId,
    muted: bool,
    primary: bool,
) -> egui::Response {
    let accent = if muted {
        Color32::from_rgb(245, 153, 126)
    } else {
        crate::GOLD
    };
    let fill = if muted {
        Color32::from_rgb(61, 35, 34)
    } else if primary {
        Color32::from_rgb(71, 55, 32)
    } else {
        Color32::from_rgb(19, 36, 40)
    };
    let response = ui.add_sized(
        [if primary { 208. } else { 190. }, 50.],
        egui::Button::image_and_text(
            egui::Image::new((icon, egui::vec2(36., 36.))),
            egui::RichText::new(label)
                .size(14.)
                .color(if muted || primary {
                    accent
                } else {
                    Color32::from_rgb(237, 235, 225)
                }),
        )
        .fill(fill)
        .stroke(egui::Stroke::new(
            1.,
            if muted || primary {
                accent.gamma_multiply(0.7)
            } else {
                Color32::from_rgb(53, 76, 78)
            },
        )),
    );
    if muted {
        let start = response.rect.left_center() + egui::vec2(14., 14.);
        let end = start + egui::vec2(28., -28.);
        ui.painter().line_segment(
            [start, end],
            egui::Stroke::new(5., Color32::from_rgb(35, 22, 21)),
        );
        ui.painter()
            .line_segment([start, end], egui::Stroke::new(2.5, accent));
    }
    response.on_hover_text(if primary {
        "Entrer dans le salon ou quitter la conversation"
    } else if muted {
        "Son coupé — cliquez pour réactiver"
    } else {
        "Cliquez pour couper le son"
    })
}
