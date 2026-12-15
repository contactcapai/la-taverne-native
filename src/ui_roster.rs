//! Ten compact portraits; all details and individual gain controls are contextual.
use crate::{model, ui_theme::pal, App, GOLD, MUTED};
use eframe::egui::{self, Color32, Rect, RichText, Stroke};

/// Space between two medallions.
const GAP: f32 = 14.;
/// Height of the lines under a portrait: tags, name, race and class, status.
const CAPTION: f32 = 84.;
/// While a screen is watched the companions shrink to a row: the name only.
const CAPTION_COMPACT: f32 = 22.;

/// Columns, rows, portrait side and cell width that show everyone without scrolling.
fn roster_layout(available: egui::Vec2, count: usize, caption: f32) -> (usize, usize, f32, f32) {
    let count = count.clamp(1, 10);
    let narrowest = if caption > 40. { 96. } else { 40. };
    let mut best = (1, count, 0.0_f32, narrowest);
    for columns in 1..=count.min(if caption > 40. { 5 } else { 10 }) {
        let rows = count.div_ceil(columns);
        let cell = ((available.x - (columns - 1) as f32 * GAP) / columns as f32).min(240.);
        if cell < narrowest && columns > 1 {
            continue;
        }
        let side = cell
            .min((available.y - (rows - 1) as f32 * GAP) / rows as f32 - caption)
            // A large window gives the portraits more room, up to a point.
            .clamp(36., (available.y * 0.26).clamp(132., 190.));
        if side > best.2 || ((side - best.2).abs() < 0.01 && rows < best.1) {
            best = (columns, rows, side, cell.max(side));
        }
    }
    best
}
/// The text, shortened with an ellipsis until it fits the width.
fn fitted(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
    let mut kept = text.chars().count();
    while galley.size().x > width && kept > 1 {
        kept -= 1;
        let short = text.chars().take(kept).collect::<String>();
        galley = painter.layout_no_wrap(format!("{}…", short.trim_end()), font.clone(), color);
    }
    galley
}
fn halo_strength(muted: bool, age: Option<std::time::Duration>) -> f32 {
    if muted {
        return 0.;
    }
    age.map_or(0., |age| (1. - age.as_secs_f32() / 0.5).clamp(0., 1.))
}
impl App {
    pub(crate) fn draw_native_roster(&mut self, ui: &mut egui::Ui, compact: bool) {
        if self.people.is_empty() {
            if compact {
                return;
            }
            ui.add_space((ui.available_height() * 0.28).max(12.));
            let here = self.data.settings.room.clone();
            let (other, other_title) = if here == "donjon" {
                ("taverne", "À la Taverne")
            } else {
                ("donjon", "Au Donjon")
            };
            let present = self.presence.people(&here).to_vec();
            let elsewhere = self.presence.people(other).to_vec();
            ui.vertical_centered(|ui| {
                if present.is_empty() {
                    ui.label(RichText::new("Une place vous attend.").color(GOLD));
                    ui.label(
                        RichText::new(if self.presence.known() {
                            "Personne pour l’instant : soyez le premier autour du feu."
                        } else {
                            "Entrez, le feu est déjà allumé."
                        })
                        .color(MUTED),
                    );
                } else {
                    ui.label(
                        RichText::new(if present.len() == 1 {
                            "1 compagnon est déjà là".to_string()
                        } else {
                            format!("{} compagnons sont déjà là", present.len())
                        })
                        .color(GOLD)
                        .size(17.),
                    );
                    ui.add_space(6.);
                    for person in &present {
                        ui.label(RichText::new(&person.name).strong());
                        let detail = [person.race.as_str(), person.class_name.as_str()]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        if !detail.is_empty() {
                            ui.label(RichText::new(detail).color(MUTED).small());
                        }
                        ui.add_space(4.);
                    }
                    ui.label(
                        RichText::new("Vous les voyez sans être entré : ils ne vous entendent pas.")
                            .color(MUTED)
                            .small(),
                    );
                }
                if !elsewhere.is_empty() {
                    ui.add_space(10.);
                    ui.label(
                        RichText::new(format!(
                            "{other_title} : {}",
                            elsewhere
                                .iter()
                                .map(|p| p.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ))
                        .color(MUTED),
                    );
                }
            });
            return;
        }
        let screen_status = crate::screen::status();
        let count = self.people.len().min(10);
        let caption = if compact { CAPTION_COMPACT } else { CAPTION };
        let (mut columns, mut rows, mut side, mut cell) =
            roster_layout(ui.available_size(), count, caption);
        // The bonnet sits above each portrait: several rows make room for it, and the row
        // under a watched screen goes without.
        let bonnet = (!compact && self.skin() == crate::ui_season::Skin::Noel)
            .then(|| self.textures.get("bonnet-noel").cloned())
            .flatten();
        let mut head = 0.;
        if bonnet.is_some() && rows > 1 {
            // As much room as the portraits can give without shrinking by more than a fifth.
            let plain = side;
            for room in [34., 24., 12.] {
                head = room;
                (columns, rows, side, cell) =
                    roster_layout(ui.available_size(), count, caption + head);
                if side >= plain * 0.8 {
                    break;
                }
            }
        }
        let caption = caption + head;
        let grid_width = ui.available_width();
        let block = (side + caption) * rows as f32 + (rows - 1) as f32 * GAP;
        // The circle of companions sits in the middle of the scene.
        ui.add_space(((ui.available_height() - block) / 2.).max(0.));
        let (grid, _) =
            ui.allocate_exact_size(egui::vec2(grid_width, block), egui::Sense::hover());
        for (index, person) in self.people.clone().into_iter().take(10).enumerate() {
            let own = person.id == self.identity;
            let muted = if own {
                self.muted
            } else {
                person.profile.muted
            };
            let halo = halo_strength(muted, self.speakers.get(&person.id).map(|at| at.elapsed()));
            let character = person
                .profile
                .character
                .clone()
                .and_then(|value| serde_json::from_value::<model::Character>(value).ok());
            let card = character.as_ref().and_then(|c| c.card.clone());
            let name = card
                .as_ref()
                .map(model::Card::display_name)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| person.profile.name.clone());
            let race = card
                .as_ref()
                .map(|c| c.race.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&person.profile.race);
            let class = card
                .as_ref()
                .map(|c| c.class_name.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&person.profile.class_name);
            let row_count = (count - (index / columns) * columns).min(columns);
            let row_width = row_count as f32 * cell + (row_count - 1) as f32 * GAP;
            let slot = Rect::from_min_size(
                grid.min
                    + egui::vec2(
                        (grid_width - row_width) * 0.5 + (index % columns) as f32 * (cell + GAP),
                        (index / columns) as f32 * (side + caption + GAP),
                    ),
                egui::vec2(cell, side + caption),
            );
            let portrait = Rect::from_center_size(
                egui::pos2(slot.center().x, slot.top() + head + side / 2.),
                egui::Vec2::splat(side),
            )
            .shrink(4.);
            let radius = portrait.width() / 2.;
            let volume_rect = Rect::from_min_size(
                portrait.right_bottom() - egui::vec2(22., 22.),
                egui::vec2(22., 22.),
            );
            // Give the volume control its own non-overlapping click target.
            let avatar_hit = if own {
                portrait
            } else {
                Rect::from_min_max(
                    portrait.min,
                    egui::pos2(portrait.right(), volume_rect.top()),
                )
            };
            let response = ui.interact(
                avatar_hit,
                ui.id().with((&person.id, "portrait")),
                egui::Sense::click(),
            );
            let response = if own {
                response
            } else {
                response.union(ui.interact(
                    Rect::from_min_max(
                        egui::pos2(portrait.left(), volume_rect.top()),
                        egui::pos2(volume_rect.left(), portrait.bottom()),
                    ),
                    ui.id().with((&person.id, "portrait-lower")),
                    egui::Sense::click(),
                ))
            };
            if halo > 0. {
                for ring in (1..=4).rev() {
                    ui.painter().circle_stroke(
                        portrait.center(),
                        radius + ring as f32 * 1.6,
                        Stroke::new(
                            2.,
                            Color32::from_rgba_unmultiplied(
                                100,
                                240,
                                164,
                                (halo * (52 - ring * 8) as f32) as u8,
                            ),
                        ),
                    );
                }
            }
            ui.painter()
                .circle_filled(portrait.center(), radius, Color32::from_rgb(47, 36, 28));
            if let Some(texture) = self.textures.get(&person.profile.avatar) {
                egui::Image::new(texture)
                    .corner_radius(radius as u8)
                    .paint_at(ui, portrait.shrink(2.));
            } else {
                ui.painter().text(
                    portrait.center(),
                    egui::Align2::CENTER_CENTER,
                    name.chars().next().unwrap_or('?'),
                    crate::ui_theme::fantasy_font(side * 0.4),
                    GOLD,
                );
            }
            ui.painter().circle_stroke(
                portrait.center(),
                radius - 1.,
                Stroke::new(
                    if halo > 0. { 3.0_f32 } else { 2. },
                    if halo > 0. {
                        Color32::from_rgb(112, 238, 162)
                    } else if response.hovered() || own {
                        GOLD
                    } else {
                        Color32::from_rgb(141, 109, 61)
                    },
                ),
            );
            if let Some(bonnet) = &bonnet {
                crate::ui_season::bonnet(
                    ui,
                    bonnet,
                    portrait.center(),
                    radius,
                    // Never past the top of the scene, nor into the names of the row above.
                    (portrait.top() - ui.clip_rect().top() - 2.)
                        .min(if rows > 1 { head + 18. } else { f32::INFINITY })
                        .max(0.),
                );
            }
            if muted {
                let dot = portrait.center() + egui::vec2(-radius, radius) * 0.72;
                ui.painter().circle_filled(
                    dot,
                    5.,
                    Color32::from_rgb(233, 125, 100),
                );
                ui.painter()
                    .circle_stroke(dot, 5., Stroke::new(1.5, Color32::from_rgb(29, 22, 18)));
            }
            // A companion who shares a screen carries a badge: the screen opens on request only.
            let shares = if own {
                screen_status.sharing
            } else {
                screen_status.remotes.iter().any(|id| id == &person.id)
            };
            if shares && !compact {
                let watching = !own && self.screen_watching(&person.id);
                let live = Color32::from_rgb(226, 96, 84);
                let label = if own {
                    "● EN DIRECT"
                } else if watching {
                    "● MASQUER"
                } else {
                    "● VOIR L’ÉCRAN"
                };
                let galley = ui.painter().layout_no_wrap(
                    label.into(),
                    egui::FontId::proportional(11.),
                    Color32::WHITE,
                );
                // In place of the status line, under the name.
                let badge = Rect::from_center_size(
                    egui::pos2(slot.center().x, slot.bottom() - 11.),
                    galley.size() + egui::vec2(12., 6.),
                );
                let badge_response = (!own).then(|| {
                    ui.interact(
                        badge,
                        ui.id().with((&person.id, "screen-badge")),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if watching {
                        "Masquer son écran"
                    } else {
                        "Regarder son écran"
                    })
                });
                let hovered = badge_response.as_ref().is_some_and(|r| r.hovered());
                ui.painter().rect_filled(
                    badge,
                    9.,
                    if watching || hovered {
                        live
                    } else {
                        Color32::from_rgba_unmultiplied(21, 16, 13, 230)
                    },
                );
                ui.painter().rect_stroke(
                    badge,
                    9.,
                    Stroke::new(1., live),
                    egui::StrokeKind::Inside,
                );
                ui.painter().galley(
                    badge.min + egui::vec2(6., 3.),
                    galley,
                    Color32::WHITE,
                );
                if badge_response.is_some_and(|r| r.clicked()) {
                    self.screen_toggle(&person.id);
                }
            }
            {
                let painter = ui.painter();
                let centre = slot.center().x;
                let mut y = portrait.bottom() + 9.;
                if !compact {
                    let mut tags = vec![];
                    match person.profile.role.as_str() {
                        "Tank" => tags.push(("Tank", Color32::from_rgb(126, 200, 227))),
                        "Soigneur" => tags.push(("Soin", pal::GREEN)),
                        "DPS" => tags.push(("Dégâts", pal::EMBER)),
                        "Flexible" => tags.push(("Flexible", GOLD)),
                        _ => {}
                    }
                    if person.profile.ready {
                        tags.push(("Prêt", pal::GREEN));
                    }
                    let pills = tags
                        .iter()
                        .map(|(text, color)| {
                            painter.layout_no_wrap(
                                (*text).to_owned(),
                                egui::FontId::proportional(11.5),
                                *color,
                            )
                        })
                        .collect::<Vec<_>>();
                    let total = pills.iter().map(|g| g.size().x + 14.).sum::<f32>()
                        + pills.len().saturating_sub(1) as f32 * 4.;
                    let mut x = centre - total / 2.;
                    for (galley, (_, color)) in pills.into_iter().zip(&tags) {
                        let pill = Rect::from_min_size(
                            egui::pos2(x, y),
                            egui::vec2(galley.size().x + 14., 18.),
                        );
                        painter.rect_filled(pill, 9., Color32::from_rgb(29, 22, 18));
                        painter.rect_stroke(
                            pill,
                            9.,
                            Stroke::new(1., color.gamma_multiply(0.55)),
                            egui::StrokeKind::Inside,
                        );
                        x = pill.right() + 4.;
                        painter.galley(pill.center() - galley.size() / 2., galley, *color);
                    }
                    y += 23.;
                }
                let title = fitted(
                    painter,
                    &name,
                    egui::FontId::proportional(if compact { 13. } else { 16. }),
                    if own { GOLD } else { pal::TEXT },
                    slot.width(),
                );
                painter.galley(
                    egui::pos2(centre - title.size().x / 2., y - if compact { 6. } else { 0. }),
                    title,
                    pal::TEXT,
                );
                if !compact {
                    y += 21.;
                    let kind = fitted(
                        painter,
                        &format!("{race} · {class}"),
                        egui::FontId::proportional(12.5),
                        Color32::from_rgb(206, 191, 172),
                        slot.width(),
                    );
                    painter.galley(
                        egui::pos2(centre - kind.size().x / 2., y),
                        kind,
                        MUTED,
                    );
                    y += 17.;
                    let state = if shares {
                        None
                    } else if muted {
                        Some(("Micro coupé".to_string(), pal::RED))
                    } else if !person.profile.activity.trim().is_empty() {
                        Some((
                            format!("« {} »", person.profile.activity.trim()),
                            Color32::from_rgb(206, 191, 172),
                        ))
                    } else {
                        None
                    };
                    if let Some((text, color)) = state {
                        let line = fitted(
                            painter,
                            &text,
                            egui::FontId::proportional(12.5),
                            color,
                            slot.width(),
                        );
                        painter.galley(egui::pos2(centre - line.size().x / 2., y), line, color);
                    }
                }
            }
            let response = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_ui(|ui| {
                    ui.set_max_width(280.);
                    ui.label(
                        RichText::new(&name)
                            .font(crate::ui_theme::fantasy_font(17.))
                            .color(GOLD),
                    );
                    ui.label(format!("{race} · {class}"));
                    if let Some(quality) = self.connection_health.get(&person.id) {
                        ui.small(match quality.as_str() {
                            "Poor" => "Connexion dégradée",
                            "Lost" => "Connexion perdue",
                            "Excellent" => "Connexion excellente",
                            "Good" => "Connexion bonne",
                            _ => "Connexion en cours de mesure",
                        });
                    }
                    if let Some(card) = &card {
                        ui.small(format!("Niveau {}", card.level));
                    }
                    if let Some(main) = character.as_ref().and_then(|c| c.main.as_ref()) {
                        ui.small(format!("Reroll de {}", main.name));
                    }
                    if own {
                        ui.colored_label(GOLD, "Vous");
                    }
                    if muted {
                        ui.label("Micro coupé");
                    } else if halo > 0. {
                        ui.colored_label(Color32::LIGHT_GREEN, "Parle actuellement");
                    }
                    if person.profile.ready {
                        ui.label("Prêt pour l’aventure");
                    }
                    if !person.profile.role.is_empty() {
                        ui.label(&person.profile.role);
                    }
                    if !person.profile.activity.is_empty() {
                        ui.label(&person.profile.activity);
                    }
                    ui.small("Cliquer pour ouvrir la fiche personnage");
                });
            if response.clicked() {
                if !own {
                    self.friend_view
                        .open(person.profile.name.clone(), character.unwrap_or_default());
                    self.window = "friend".into();
                } else {
                    self.selected_card = card;
                    self.extras_value = None;
                    self.extras_section.clear();
                    self.extras_id = 0;
                    self.character_first = self
                        .selected_card
                        .as_ref()
                        .map(|c| c.name.clone())
                        .unwrap_or_default();
                    self.character_last = self
                        .selected_card
                        .as_ref()
                        .map(|c| c.surname.clone())
                        .unwrap_or_default();
                    self.window = "character".into();
                }
            }
            if !own {
                let volume_key = if person.profile.player_id.is_empty() {
                    &person.id
                } else {
                    &person.profile.player_id
                };
                self.audio.set_remote_volume(
                    &person.id,
                    self.data
                        .settings
                        .remote_volumes
                        .get(volume_key)
                        .copied()
                        .unwrap_or(1.),
                );
                let control = ui
                    .interact(
                        volume_rect,
                        ui.id().with((&person.id, "volume")),
                        egui::Sense::click(),
                    )
                    .on_hover_text(format!("Régler le volume de {name}"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let p = ui.painter();
                p.rect_filled(volume_rect, 11., Color32::from_rgb(29, 22, 18));
                p.rect_stroke(
                    volume_rect,
                    11.,
                    Stroke::new(
                        1.,
                        if control.hovered() {
                            GOLD
                        } else {
                            Color32::from_rgb(114, 92, 56)
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                let c = volume_rect.center();
                p.add(egui::Shape::convex_polygon(
                    vec![
                        c + egui::vec2(-7., -3.),
                        c + egui::vec2(-4., -3.),
                        c + egui::vec2(0., -6.),
                        c + egui::vec2(0., 6.),
                        c + egui::vec2(-4., 3.),
                        c + egui::vec2(-7., 3.),
                    ],
                    GOLD,
                    Stroke::NONE,
                ));
                p.add(egui::Shape::line(
                    vec![
                        c + egui::vec2(3., -4.),
                        c + egui::vec2(5., 0.),
                        c + egui::vec2(3., 4.),
                    ],
                    Stroke::new(1.4, GOLD),
                ));
                egui::Popup::from_toggle_button_response(&control).show(|ui| {
                    ui.set_width(220.);
                    ui.label(RichText::new(&name).color(GOLD));
                    let key = if person.profile.player_id.is_empty() {
                        person.id.clone()
                    } else {
                        person.profile.player_id.clone()
                    };
                    let volume = self.data.settings.remote_volumes.entry(key).or_insert(1.);
                    ui.add(
                        egui::Slider::new(volume, 0.0..=10.0)
                            .text("Voix")
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.))
                            .custom_parser(|s| {
                                s.trim()
                                    .trim_end_matches('%')
                                    .trim()
                                    .parse::<f64>()
                                    .ok()
                                    .map(|v| v / 100.)
                            }),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Couper").clicked() {
                            *volume = 0.;
                        }
                        if ui.button("100 %").clicked() {
                            *volume = 1.;
                        }
                    });
                    if *volume > 2. {
                        ui.small("Forte amplification : risque de saturation. Réglez d’abord le micro de votre compagnon.");
                    }
                    self.audio.set_remote_volume(&person.id, *volume);
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ten_portraits_fit_without_scrolling() {
        for (space, caption) in [
            (egui::vec2(536., 330.), CAPTION),
            (egui::vec2(720., 460.), CAPTION),
            (egui::vec2(1100., 700.), CAPTION),
            (egui::vec2(536., 92.), CAPTION_COMPACT),
        ] {
            for count in 1..=10 {
                let (columns, rows, side, cell) = roster_layout(space, count, caption);
                assert!(columns * rows >= count);
                assert!(side <= cell + 0.01);
                assert!(cell * columns as f32 + (columns - 1) as f32 * GAP <= space.x + 0.01);
                assert!(
                    (side + caption) * rows as f32 + (rows - 1) as f32 * GAP <= space.y + 0.01,
                    "{count} in {space:?}: {rows} rows of {side}"
                );
            }
            assert!(roster_layout(space, 1, caption).2 >= roster_layout(space, 10, caption).2);
        }
    }
    #[test]
    fn halo_fades_and_muting_hides_it_immediately() {
        use std::time::Duration;
        assert_eq!(halo_strength(false, None), 0.);
        assert_eq!(halo_strength(false, Some(Duration::ZERO)), 1.);
        assert!(halo_strength(false, Some(Duration::from_millis(250))) > 0.);
        assert_eq!(halo_strength(false, Some(Duration::from_millis(500))), 0.);
        assert_eq!(halo_strength(true, Some(Duration::ZERO)), 0.);
    }
}
