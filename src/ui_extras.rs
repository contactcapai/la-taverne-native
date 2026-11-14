//! Native, semantic character details. Never renders a raw JSON object as product UI.
use crate::{model, App, GOLD, MUTED};
use eframe::egui::{self, RichText};
use serde_json::Value;
use std::collections::BTreeMap;

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}
fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn matches(value: &str, query: &str) -> bool {
    let haystack = model::normalize_search(value);
    model::normalize_search(query)
        .split_whitespace()
        .all(|word| haystack.contains(word))
}
fn number(value: &Value) -> String {
    value
        .as_u64()
        .map(|n| n.to_string())
        .unwrap_or_else(|| "non indiqué".into())
}
fn item_link(
    images: &mut crate::remote_images::RemoteImages,
    previews: &mut crate::item_preview::NativeItemPreviews,
    ui: &mut egui::Ui,
    item: &Value,
) {
    images.show(ui, text(item, "icon"), egui::vec2(28.0, 28.0));
    let name = text(item, "name");
    let response = if let Some(url) = item["id"].as_u64().and_then(model::wowhead_item_url) {
        ui.hyperlink_to(
            if name.is_empty() {
                "Voir l’objet"
            } else {
                name
            },
            url,
        )
    } else {
        ui.label(if name.is_empty() {
            "Objet non renseigné"
        } else {
            name
        })
    };
    let fallback = model::Item {
        id: item["id"].as_u64(),
        name: name.into(),
        icon: text(item, "icon").into(),
        quality: text(item, "quality").into(),
        level: item["level"].as_u64().and_then(|v| u32::try_from(v).ok()),
        slot: text(item, "slot").into(),
    };
    previews.bind(response, &fallback);
}
fn criterion(ui: &mut egui::Ui, value: &Value, depth: usize) {
    if value.is_null() || depth > 10 {
        return;
    }
    let children = array(&value["children"]);
    let completed = value["completed"].as_bool().unwrap_or(false);
    let description = text(value, "description");
    let mark = if completed { "Accompli" } else { "Objectif" };
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(
            if completed {
                egui::Color32::LIGHT_GREEN
            } else {
                MUTED
            },
            mark,
        );
        if !description.is_empty() {
            ui.label(description);
        }
        if let Some(amount) = value["amount"].as_f64() {
            ui.label(format!("Progression connue : {amount}"));
        } else if !completed && children.is_empty() {
            ui.colored_label(MUTED, "Progression non renseignée");
        }
    });
    if !children.is_empty() {
        if text(value, "operator") == "OR" {
            ui.colored_label(MUTED, "Au moins un des objectifs suivants :");
        }
        ui.indent(format!("criteria-{}-{depth}", value["id"]), |ui| {
            for child in children {
                criterion(ui, child, depth + 1)
            }
        });
    }
}

impl App {
    pub(crate) fn draw_extras(&mut self, ui: &mut egui::Ui, value: &Value) {
        let section = value["section"]
            .as_str()
            .unwrap_or(self.extras_section.as_str())
            .to_owned();
        let data = value.get("data").unwrap_or(value);
        ui.separator();
        if let Some(received) = value["retrievedAt"].as_str() {
            ui.colored_label(MUTED, format!("Reçu le {received}"));
        }
        ui.small("Données du dernier profil WoW publié ; une déconnexion du jeu peut être nécessaire avant actualisation.");
        if section == "recipe" || section == "achievement" {
            ui.horizontal(|ui| {
                if ui
                    .button(if section == "recipe" {
                        "Mes métiers"
                    } else {
                        "Mes hauts faits"
                    })
                    .clicked()
                {
                    let parent = if section == "recipe" {
                        "professions"
                    } else {
                        "achievements"
                    };
                    self.extras_section = parent.into();
                    self.extras_id = 0;
                    self.extras_value = self
                        .selected_card
                        .as_ref()
                        .and_then(|card| {
                            self.data
                                .extras
                                .get(&model::ExtrasCache::key(card, parent, None))
                        })
                        .cloned();
                    if self.extras_value.is_none() {
                        self.request_character(parent, None);
                    }
                }
                if ui
                    .button(if section == "achievement" {
                        "Actualiser la progression"
                    } else {
                        "Actualiser ce détail"
                    })
                    .clicked()
                {
                    if section == "achievement" {
                        self.extras_id = 0;
                        self.request_character("achievements", None);
                    } else {
                        self.request_character("recipe", data["id"].as_u64());
                    }
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.extras_search).hint_text(
                        if section == "achievements" {
                            "Nom, numéro ou catégorie"
                        } else {
                            "Métier, recette ou catégorie"
                        },
                    ),
                );
                if ui.button("Actualiser").clicked() {
                    self.extras_id = 0;
                    self.request_character(&section, None);
                }
            });
        }
        match section.as_str() {
            "professions" => self.native_professions(ui, data),
            "achievements" => self.native_achievements(ui, data),
            "recipe" => self.native_recipe(ui, data),
            "achievement" => self.native_achievement(ui, data),
            _ => {
                ui.label("Cette rubrique n’est pas disponible.");
            }
        }
    }
    fn native_professions(&mut self, ui: &mut egui::Ui, data: &Value) {
        let professions = array(&data["professions"]);
        if professions.is_empty() {
            ui.label("Aucun métier publié pour ce personnage.");
        }
        for profession in professions {
            self.images
                .show(ui, text(profession, "icon"), egui::vec2(36.0, 36.0));
            let pname = text(profession, "name");
            let id = profession["id"].as_u64().unwrap_or(0);
            let mut shown = 0;
            let label = if profession["secondary"] == true {
                format!("{pname} · métier secondaire")
            } else {
                pname.into()
            };
            egui::CollapsingHeader::new(RichText::new(label).color(GOLD))
                .id_salt(("profession", id))
                .default_open(true)
                .show(ui, |ui| {
                    for tier in array(&profession["tiers"]) {
                        let tname = text(tier, "name");
                        let recipes: Vec<_> = array(&tier["recipes"])
                            .iter()
                            .filter(|recipe| {
                                matches(
                                    &format!(
                                        "{} {} {} {} {}",
                                        pname,
                                        tname,
                                        text(recipe, "name"),
                                        recipe["id"],
                                        text(&recipe["category"], "name")
                                    ),
                                    &self.extras_search,
                                )
                            })
                            .collect();
                        if recipes.is_empty() && !self.extras_search.is_empty() {
                            continue;
                        }
                        ui.label(format!(
                            "{tname} · {} / {}",
                            number(&tier["skill"]),
                            number(&tier["max"])
                        ));
                        let mut groups: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
                        for recipe in recipes {
                            let category = text(&recipe["category"], "name");
                            groups
                                .entry(if category.is_empty() {
                                    if tname.is_empty() {
                                        "Non classées".into()
                                    } else {
                                        tname.into()
                                    }
                                } else {
                                    category.into()
                                })
                                .or_default()
                                .push(recipe)
                        }
                        for (category, mut recipes) in groups {
                            recipes.sort_by_key(|v| model::normalize_search(text(v, "name")));
                            shown += recipes.len();
                            egui::CollapsingHeader::new(format!("{category} · {}", recipes.len()))
                                .id_salt(("recipes", id, tier["id"].as_u64(), &category))
                                .default_open(!self.extras_search.is_empty())
                                .show(ui, |ui| {
                                    for recipe in recipes {
                                        let rid = recipe["id"].as_u64().unwrap_or(0);
                                        let label = if text(recipe, "name").is_empty() {
                                            format!("Recette #{rid}")
                                        } else {
                                            text(recipe, "name").into()
                                        };
                                        if ui.button(label).clicked() {
                                            self.extras_id = rid;
                                            self.extras_section = "recipe".into();
                                            self.extras_value = self
                                                .data
                                                .extras
                                                .get(&format!("recipe:{rid}"))
                                                .cloned();
                                            self.request_character("recipe", Some(rid));
                                        }
                                    }
                                });
                        }
                    }
                    if shown == 0 && !self.extras_search.is_empty() {
                        ui.colored_label(MUTED, "Aucune recette correspondante dans ce métier.");
                    }
                });
        }
    }
    fn native_achievements(&mut self, ui: &mut egui::Ui, data: &Value) {
        let filter_id = egui::Id::new("native-achievement-filter");
        let sort_id = egui::Id::new("native-achievement-sort");
        let mut filter = ui.ctx().data_mut(|d| {
            d.get_temp::<String>(filter_id)
                .unwrap_or_else(|| "all".into())
        });
        let mut sort = ui.ctx().data_mut(|d| {
            d.get_temp::<String>(sort_id)
                .unwrap_or_else(|| "status".into())
        });
        ui.horizontal_wrapped(|ui| {
            for (key, label) in [
                ("all", "Tous"),
                ("done", "Accomplis"),
                ("progress", "À accomplir"),
            ] {
                ui.selectable_value(&mut filter, key.into(), label);
            }
            egui::ComboBox::from_id_salt("achievement-sort")
                .selected_text(match sort.as_str() {
                    "name" => "Nom",
                    "recent" => "Récents",
                    "progress" => "Progression connue",
                    _ => "État",
                })
                .show_ui(ui, |ui| {
                    for (key, label) in [
                        ("status", "État"),
                        ("name", "Nom"),
                        ("recent", "Récents"),
                        ("progress", "Progression connue"),
                    ] {
                        ui.selectable_value(&mut sort, key.into(), label);
                    }
                });
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(filter_id, filter.clone());
            d.insert_temp(sort_id, sort.clone());
        });
        let items = model::select_achievements(
            array(&data["achievements"]),
            &self.extras_search,
            &filter,
            &sort,
        );
        ui.label(format!("{} hauts faits", items.len()));
        let mut groups: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
        for item in items {
            let group = text(&item["category"], "name");
            groups
                .entry(if group.is_empty() {
                    "Non classés".into()
                } else {
                    group.into()
                })
                .or_default()
                .push(item)
        }
        for (category, items) in groups {
            egui::CollapsingHeader::new(format!("{category} · {}", items.len()))
                .id_salt(("achievements", &category))
                .default_open(!self.extras_search.is_empty())
                .show(ui, |ui| {
                    for item in items {
                        let id = item["id"].as_u64().unwrap_or(0);
                        let completed = item["completed"] == true;
                        let progress = model::achievement_progress(item);
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(
                                if completed {
                                    egui::Color32::LIGHT_GREEN
                                } else {
                                    MUTED
                                },
                                if completed { "Accompli" } else { "À faire" },
                            );
                            let label = if text(item, "name").is_empty() {
                                format!("Haut fait #{id}")
                            } else {
                                text(item, "name").into()
                            };
                            if ui.button(label).clicked() {
                                self.extras_id = id;
                                self.extras_section = "achievement".into();
                                self.extras_value =
                                    self.data.extras.get(&format!("achievement:{id}")).cloned();
                                self.request_character("achievement", Some(id));
                            }
                            if !completed && progress.known {
                                ui.small(format!(
                                    "{} objectif(s) accompli(s)",
                                    progress.completed_criteria
                                ));
                            }
                        });
                    }
                });
        }
    }
    fn native_recipe(&mut self, ui: &mut egui::Ui, data: &Value) {
        self.images
            .show(ui, text(data, "icon"), egui::vec2(48.0, 48.0));
        ui.heading(text(data, "name"));
        if !text(data, "description").is_empty() {
            ui.label(text(data, "description"));
        }
        if let Some(category) = data["category"]["name"].as_str() {
            ui.colored_label(MUTED, category);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Objet fabriqué :");
            if data["item"].is_object() {
                item_link(&mut self.images, &mut self.item_previews, ui, &data["item"]);
            } else {
                ui.label("non renseigné");
            }
        });
        ui.add(egui::Slider::new(&mut self.craft_count, 1..=99).text("Fabrications"));
        ui.label(format!(
            "Quantité produite : {}",
            model::output_quantity(data, self.craft_count)
        ));
        ui.heading("Composants");
        for reagent in array(&data["reagents"]) {
            ui.horizontal_wrapped(|ui| {
                let quantity = reagent["quantity"]
                    .as_u64()
                    .and_then(|n| n.checked_mul(self.craft_count as u64))
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "?".into());
                ui.label(format!("{quantity} ×"));
                item_link(&mut self.images, &mut self.item_previews, ui, reagent);
            });
        }
        let id = data["id"].as_u64().unwrap_or(0);
        let rows = model::craft_catalog(
            &self.data.companions,
            &self.data.roster,
            &self.data.extras,
            "",
        );
        if let Some(row) = rows.iter().find(|r| r.id == id) {
            ui.heading("Artisans connus");
            ui.label(row.crafters.join(", "));
            ui.small("Cette liste provient des recettes apprises conservées ; elle ne prouve pas la disponibilité du joueur dans WoW.");
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copier les composants").clicked() {
                ui.ctx()
                    .copy_text(model::ingredient_list(data, self.craft_count));
            }
            let crafter = self
                .selected_card
                .as_ref()
                .map(|c| c.display_name())
                .unwrap_or_else(|| "l’artisan".into());
            let request = model::craft_request(data, self.craft_count, &crafter);
            if ui.button("Copier la demande").clicked() {
                ui.ctx().copy_text(request.clone());
            }
            if ui.button("Préparer une demande").clicked() {
                if !self.chat_input.is_empty() {
                    self.chat_input.push('\n');
                }
                self.chat_input.push_str(&request);
                self.notice = "Demande ajoutée au brouillon. Rien n’a encore été envoyé.".into();
            }
        });
    }
    fn native_achievement(&mut self, ui: &mut egui::Ui, data: &Value) {
        self.images
            .show(ui, text(data, "icon"), egui::vec2(48.0, 48.0));
        let id = data["id"].as_u64().unwrap_or(0);
        ui.heading(text(data, "name"));
        if !text(data, "description").is_empty() {
            ui.label(text(data, "description"));
        }
        if !text(data, "category").is_empty() {
            ui.colored_label(MUTED, text(data, "category"));
        }
        if data["accountWide"] == true {
            ui.label("Haut fait partagé sur le compte");
        }
        let progress = self
            .selected_card
            .as_ref()
            .and_then(|card| {
                self.data
                    .extras
                    .get(&model::ExtrasCache::key(card, "achievements", None))
            })
            .and_then(|v| v["data"]["achievements"].as_array())
            .and_then(|items| items.iter().find(|v| v["id"].as_u64() == Some(id)));
        if let Some(progress) = progress {
            ui.label(if progress["completed"] == true {
                "Accompli"
            } else {
                "À accomplir"
            });
            let merged =
                crate::characters::merge_criteria(&data["criteria"], &progress["criteria"]);
            criterion(ui, &merged, 0);
        } else {
            ui.colored_label(
                MUTED,
                "Progression personnage indisponible ; objectifs de référence :",
            );
            criterion(ui, &data["criteria"], 0);
        }
        if !text(data, "reward").is_empty() {
            ui.heading("Récompense annoncée");
            ui.label(text(data, "reward"));
        }
        if let Some(url) = model::wowhead_achievement_url(id) {
            ui.hyperlink_to("Voir ce haut fait sur Wowhead", url);
        }
    }
}
