//! Ten compact portraits; all details and individual gain controls are contextual.
use crate::{model, App, GOLD, MUTED};
use eframe::egui::{self, Color32, Rect, RichText, Stroke};

fn roster_layout(available: egui::Vec2, count: usize) -> (usize, usize, f32) {
    let count = count.clamp(1, 10);
    let mut best = (1, count, 0.0_f32);
    for columns in 1..=count.min(5) {
        let rows = count.div_ceil(columns);
        let side = ((available.x - (columns - 1) as f32 * 12.) / columns as f32)
            .min((available.y - 16. - (rows - 1) as f32 * 12.) / rows as f32)
            .clamp(24., 220.);
        if side > best.2 || ((side - best.2).abs() < 0.01 && rows < best.1) {
            best = (columns, rows, side);
        }
    }
    best
}
fn halo_strength(muted: bool, age: Option<std::time::Duration>) -> f32 {
    if muted {
        return 0.;
    }
    age.map_or(0., |age| (1. - age.as_secs_f32() / 0.5).clamp(0., 1.))
}
impl App {
    pub(crate) fn draw_native_roster(&mut self, ui: &mut egui::Ui) {
        crate::ui_room::room_heading(
            ui,
            if self.data.settings.room == "donjon" {
                "Le groupe"
            } else {
                "Autour du feu"
            },
        );
        if self.people.is_empty() {
            ui.add_space(28.);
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
        let (columns, rows, side) = roster_layout(ui.available_size(), count);
        ui.add_space(8.);
        let grid_width = ui.available_width();
        let (grid, _) = ui.allocate_exact_size(
            egui::vec2(grid_width, side * rows as f32 + (rows - 1) as f32 * 12.),
            egui::Sense::hover(),
        );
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
            let row_width = row_count as f32 * side + (row_count - 1) as f32 * 12.;
            let tile = Rect::from_min_size(
                grid.min
                    + egui::vec2(
                        (grid_width - row_width) * 0.5 + (index % columns) as f32 * (side + 12.),
                        (index / columns) as f32 * (side + 12.),
                    ),
                egui::Vec2::splat(side),
            );
            let portrait = tile.shrink(4.);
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
                    ui.painter().rect_stroke(
                        portrait.expand(ring as f32 * 1.3),
                        8.,
                        Stroke::new(
                            2.,
                            Color32::from_rgba_unmultiplied(
                                100,
                                240,
                                164,
                                (halo * (52 - ring * 8) as f32) as u8,
                            ),
                        ),
                        egui::StrokeKind::Outside,
                    );
                }
            }
            ui.painter()
                .rect_filled(portrait, 6., Color32::from_rgb(26, 43, 45));
            if let Some(texture) = self.textures.get(&person.profile.avatar) {
                egui::Image::new(texture)
                    .corner_radius(6)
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
            ui.painter().rect_stroke(
                portrait,
                6.,
                Stroke::new(
                    if halo > 0. { 2.5 } else { 1. },
                    if halo > 0. {
                        Color32::from_rgb(112, 238, 162)
                    } else if response.hovered() || own {
                        GOLD
                    } else {
                        Color32::from_rgb(116, 92, 55)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            if own || muted || person.profile.ready {
                let dot = portrait.left_bottom() + egui::vec2(7., -7.);
                ui.painter().circle_filled(
                    dot,
                    4.,
                    if muted {
                        Color32::from_rgb(233, 125, 100)
                    } else {
                        GOLD
                    },
                );
                ui.painter()
                    .circle_stroke(dot, 4., Stroke::new(1., Color32::from_rgb(13, 27, 31)));
            }
            // A companion who shares a screen carries a badge: the screen opens on request only.
            let shares = if own {
                screen_status.sharing
            } else {
                screen_status.remotes.iter().any(|id| id == &person.id)
            };
            if shares {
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
                    egui::FontId::proportional(if side < 110. { 9.5 } else { 11. }),
                    Color32::WHITE,
                );
                let badge = Rect::from_min_size(
                    portrait.left_top() + egui::vec2(5., 5.),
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
                        Color32::from_rgba_unmultiplied(13, 27, 31, 230)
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
                p.rect_filled(volume_rect, 5., Color32::from_rgb(13, 27, 31));
                p.rect_stroke(
                    volume_rect,
                    5.,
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
        for space in [
            egui::vec2(280., 180.),
            egui::vec2(420., 380.),
            egui::vec2(700., 700.),
        ] {
            let mut previous = f32::INFINITY;
            for count in 1..=10 {
                let (columns, rows, side) = roster_layout(space, count);
                assert!(columns * rows >= count);
                assert!(side * columns as f32 + (columns - 1) as f32 * 12. <= space.x + 0.01);
                assert!(side * rows as f32 + (rows - 1) as f32 * 12. + 16. <= space.y + 0.01);
                assert!(side <= previous + 0.01);
                previous = side;
            }
            assert!(roster_layout(space, 1).2 > roster_layout(space, 10).2);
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
