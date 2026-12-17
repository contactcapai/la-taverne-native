use super::*;
use crate::atelier_style::{
    self as atelier, Icon, BORDER as LINE, GOLD, MINT, MUTED, PANEL as SURFACE, PANEL_ALT, TEXT,
};
use egui::{Align, Color32, Layout, RichText, Sense, Vec2};

const SELECTED: Color32 = Color32::from_rgb(53, 48, 34);

fn quiet(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).size(12.).color(MUTED));
}
fn panel(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, LINE))
        .corner_radius(10)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            ui.with_layout(Layout::top_down(Align::Min), add);
        });
}
fn emblem(ui: &mut egui::Ui, kind: Icon, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(rect, 8, PANEL_ALT);
    ui.painter().rect_stroke(
        rect,
        8,
        egui::Stroke::new(1.0_f32, GOLD.gamma_multiply(0.35)),
        egui::StrokeKind::Inside,
    );
    atelier::icon(ui.painter(), rect.shrink(size * 0.22), kind, GOLD);
}
fn section_title(ui: &mut egui::Ui, kind: Icon, title: &str, count: usize) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
        atelier::icon(ui.painter(), rect, kind, GOLD);
        ui.label(RichText::new(title).strong().size(15.).color(TEXT));
        atelier::status(ui, &count.to_string(), MUTED);
    });
    ui.add_space(4.);
}
fn favorite_card(ui: &mut egui::Ui, kind: Icon, title: &str, detail: &str) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.), Sense::click());
    let hovered = response.hovered();
    ui.painter()
        .rect_filled(rect, 8, if hovered { PANEL_ALT } else { SURFACE });
    ui.painter().rect_stroke(
        rect,
        8,
        egui::Stroke::new(
            1.0_f32,
            if hovered {
                GOLD.gamma_multiply(0.5)
            } else {
                LINE
            },
        ),
        egui::StrokeKind::Inside,
    );
    atelier::icon(
        ui.painter(),
        egui::Rect::from_min_size(rect.min + Vec2::new(12., 17.), Vec2::splat(24.)),
        kind,
        GOLD,
    );
    let text_rect = egui::Rect::from_min_max(
        rect.min + Vec2::new(48., 10.),
        rect.max - Vec2::new(76., 8.),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(text_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(text_rect.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing.y = 3.;
    child.add(egui::Label::new(RichText::new(title).strong().color(TEXT)).truncate());
    child.add(egui::Label::new(RichText::new(detail).size(12.).color(MUTED)).truncate());
    ui.painter().text(
        egui::pos2(rect.right() - 14., rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "Ouvrir ›",
        egui::FontId::proportional(12.),
        if hovered { GOLD } else { MUTED },
    );
    response.on_hover_text(format!("{title}\n{detail}"))
}
fn cell(ui: &mut egui::Ui, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing.y = 1.;
    add(&mut child);
}
fn truncate(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(text).truncate())
        .on_hover_text(text);
}
fn numeric(ui: &mut egui::Ui, text: impl Into<String>, color: Color32) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add(egui::Label::new(RichText::new(text.into()).color(color)).truncate());
    });
}
fn total(rows: &[Need], missing: bool) -> (u128, usize) {
    rows.iter().fold((0, 0), |(sum, unknown), row| {
        let quantity = if missing { row.missing } else { row.required };
        match (quantity, row.price) {
            (0, _) => (sum, unknown),
            (_, Some(price)) => (sum + quantity as u128 * price as u128, unknown),
            _ => (sum, unknown + 1),
        }
    })
}
fn total_label(value: (u128, usize)) -> String {
    match value {
        (0, n) if n > 0 => format!("{n} prix inconnu(s)"),
        (sum, 0) => money(sum),
        (sum, n) => format!("{} + {n} inconnu(s)", money(sum)),
    }
}

impl Workshop {
    /// The workshop's own tabs, in one row above its pages, like the notebook's.
    pub fn navigation(&mut self, ui: &mut egui::Ui) {
        self.load();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("L’Atelier")
                    .font(crate::ui_theme::fantasy_font(24.))
                    .color(GOLD),
            )
            .on_hover_text("Métiers et marché · stocks privés, sacs relevés, prix unitaires observés");
            ui.add_space(8.);
            // Icons when the row has room for them; a narrow window keeps the bare labels.
            let icons = ui.available_width() > 1000.;
            use crate::ui_shortcuts::Glyph;
            for (tab, label, icon) in [
                (0, "Artisanat", Glyph::Anvil),
                (3, "Artisans", Glyph::Person),
                (2, "Hôtel des ventes", Glyph::Scales),
                (1, "Courses", Glyph::Basket),
                (4, "Favoris", Glyph::Star),
                (5, "Données", Glyph::Scrolls),
            ] {
                let text = if tab == 1 && !self.saved.plans.is_empty() {
                    format!("{label} · {}", self.saved.plans.len())
                } else {
                    label.to_string()
                };
                let button = ui
                    .add(
                        egui::Button::new(if icons { format!("         {text}") } else { text })
                            .selected(self.tab == tab)
                            .corner_radius(16),
                    );
                let button = if tab == 3 {
                    button.on_hover_text("Qui sait fabriquer quoi dans le groupe")
                } else {
                    button
                };
                if icons {
                    crate::ui_shortcuts::glyph(
                        ui.painter(),
                        egui::Rect::from_center_size(
                            button.rect.left_center() + egui::vec2(20., 0.),
                            egui::Vec2::splat(21.),
                        ),
                        icon,
                        None,
                    );
                }
                if button.clicked() {
                    self.tab = tab;
                    if tab == 2 {
                        self.market_panel.set_view(MarketView::Prices);
                    }
                    if tab == 5 {
                        self.market_panel.set_view(MarketView::Sources);
                    }
                }
            }
            if !self.writable {
                atelier::status(ui, "Session non enregistrée", GOLD);
            }
            if !self.status.is_empty() {
                ui.add(egui::Label::new(RichText::new(&self.status).size(12.).color(GOLD)).wrap());
            }
        });
    }
    fn context_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            quiet(ui, "Stocks & prix locaux");
            egui::ComboBox::from_id_salt("atelier-local-market")
                .width(190.)
                .selected_text(if self.saved.market.is_empty() {
                    "Aucun relevé local"
                } else {
                    &self.saved.market
                })
                .show_ui(ui, |ui| {
                    for label in local_market_choices(
                        &self.catalog.markets,
                        self.market_panel.local_markets(),
                    ) {
                        changed |= ui
                            .selectable_value(&mut self.saved.market, label.to_string(), label)
                            .changed();
                    }
                });
            if changed {
                self.owner.clear();
                self.profession.clear();
                self.save();
            }
            quiet(
                ui,
                format!(
                    "{} sacs inclus · {} prix utilisables",
                    self.valuation.included_sources,
                    self.valuation.prices.len()
                ),
            );
            if self.valuation.included_sources == 0 {
                atelier::status(ui, "Stocks inconnus", GOLD);
            }
        });
        if changed {
            ui.ctx().request_repaint();
        }
        changed
    }
    pub(super) fn artisanat_ui(&mut self, ui: &mut egui::Ui) -> Option<u64> {
        atelier::page_header(
            ui,
            Icon::Craft,
            "Artisanat",
            &format!(
                "{} recettes connues · préparez vos prochaines fabrications",
                self.catalog.entries.len()
            ),
        );
        if self.context_ui(ui) {
            return None;
        }
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.add_sized(
                [ui.available_width().min(390.), 30.],
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Recette, artisan, métier, composant ou ID…"),
            );
            ui.checkbox(&mut self.favorites_only, "Favoris");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.selectable_value(&mut self.compact, false, "Confort");
                ui.selectable_value(&mut self.compact, true, "Compact");
            });
        });
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("atelier-profession")
                .width(145.)
                .selected_text(if self.profession.is_empty() {
                    "Tous les métiers"
                } else {
                    &self.profession
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.profession, String::new(), "Tous les métiers");
                    for item in &self.catalog.professions {
                        ui.selectable_value(&mut self.profession, item.clone(), item);
                    }
                });
            egui::ComboBox::from_id_salt("atelier-owner")
                .width(145.)
                .selected_text(if self.owner.is_empty() {
                    "Tous les artisans"
                } else {
                    &self.owner
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.owner, String::new(), "Tous les artisans");
                    for item in &self.catalog.owners {
                        ui.selectable_value(&mut self.owner, item.clone(), item);
                    }
                });
            egui::ComboBox::from_id_salt("atelier-order")
                .width(140.)
                .selected_text(if self.cost_order {
                    "Coût croissant"
                } else {
                    "Nom de recette"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.cost_order, false, "Nom de recette");
                    ui.selectable_value(&mut self.cost_order, true, "Coût croissant");
                });
            quiet(ui, format!("{} résultats", self.filtered.len()));
        });
        ui.add_space(6.);
        let entries = Arc::clone(&self.catalog.entries);
        let filtered = Arc::clone(&self.filtered);
        let available = ui.available_size();
        let inspector_width = available.x.mul_add(0.29, 0.).clamp(290., 340.);
        let table_width = (available.x - inspector_width - 14.).max(260.);
        let mut request = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x=0.;
            ui.allocate_ui_with_layout(Vec2::new(table_width,available.y),Layout::top_down(Align::Min),|ui| {
                ui.set_min_width(table_width);ui.set_max_width(table_width);
                if entries.is_empty() {
                    atelier::empty_state(ui,Icon::Craft,"Votre catalogue se construit ici","Ouvrez vos métiers en jeu puis utilisez /taverne capture et importez le relevé dans Mes personnages.");ui.add_space(8.);if atelier::primary_button(ui,"Charger les métiers des artisans").clicked(){self.tab=3;}quiet(ui,"Les recettes ne sont ajoutées que lorsqu’un artisan les connaît.");return;
                }
                let content_width=table_width-18.;
                let remaining=content_width-68.;
                let widths=[28.,remaining*0.40,remaining*0.23,remaining*0.23,remaining*0.14];
                ui.horizontal(|ui|{ui.spacing_mut().item_spacing.x=10.;for (width,title) in widths.into_iter().zip(["","Recette / métier","Artisan","Coût matières","État"]) {cell(ui,width,20.,|ui|{quiet(ui,title);});}});
                ui.separator();let row_height=if self.compact {44.}else{58.};
                ui.spacing_mut().item_spacing.y=2.;
                egui::ScrollArea::vertical().id_salt("atelier-recipes").auto_shrink([false,false]).max_height(ui.available_height()).show_rows(ui,row_height,filtered.len(),|ui,range|{
                    for position in range {let entry=&entries[filtered[position]];let selected=self.selected==entry.key;
                        let (rect,response)=ui.allocate_exact_size(Vec2::new(content_width,row_height),Sense::hover());
                        let hovered=response.hovered();
                        ui.painter().rect_filled(rect,5,if selected{SELECTED}else if hovered{PANEL_ALT}else if position%2==0{SURFACE}else{SURFACE.gamma_multiply(0.65)});
                        if selected{ui.painter().rect_stroke(rect,5,egui::Stroke::new(1.0_f32,GOLD.gamma_multiply(0.5)),egui::StrokeKind::Inside);ui.painter().rect_filled(egui::Rect::from_min_max(rect.min+Vec2::new(0.,6.),egui::pos2(rect.left()+2.,rect.bottom()-6.)),1,GOLD);}
                        ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(0.,4.))).layout(Layout::left_to_right(Align::Center)),|ui|{
                            ui.spacing_mut().item_spacing.x=10.;
                            cell(ui,widths[0],row_height-8.,|ui|{let favorite=self.saved.favorites.contains(&entry.key);let (star,response)=ui.allocate_exact_size(Vec2::new(26.,26.),Sense::click());atelier::icon(ui.painter(),star.shrink(4.),Icon::Star,if favorite{GOLD}else{MUTED});if response.on_hover_text("Favori").clicked(){self.toggle_favorite(&entry.key);}});
                            cell(ui,widths[1],row_height-8.,|ui|{
                                if ui.add(egui::Label::new(RichText::new(&entry.recipe.name).color(if selected{GOLD}else{TEXT}).strong()).truncate().sense(Sense::click())).on_hover_text(&entry.recipe.name).clicked(){self.selected=entry.key.clone();self.crafts=1;}
                                ui.add(egui::Label::new(RichText::new(&entry.profession_label).size(12.).color(MUTED)).truncate());
                            });
                            cell(ui,widths[2],row_height-8.,|ui|{truncate(ui,&entry.owner_label);quiet(ui,if entry.api_id.is_some(){"Fiche · connue"}else if entry.key.starts_with("group:"){"Mémoire du groupe"}else{"Relevé addon"});});
                            cell(ui,widths[3],row_height-8.,|ui|{numeric(ui,recipe_value(&entry.recipe,&self.valuation.prices).map(money).unwrap_or_else(||"Inconnu".into()),if entry.recipe.complete{GOLD}else{MUTED});});
                            cell(ui,widths[4],row_height-8.,|ui|{atelier::status(ui,if !entry.details_loaded{"À lire"}else if entry.key.starts_with("group:"){"Chez un ami"}else if !entry.recipe.complete{"Partiel"}else{"Connue"},if !entry.details_loaded{MUTED}else if entry.key.starts_with("group:"){MINT}else if !entry.recipe.complete{GOLD}else{MINT});});
                        });
                    }
                });
                if filtered.is_empty(){ui.label("Aucune recette ne correspond aux filtres.");if ui.button("Réinitialiser les filtres").clicked(){self.query.clear();self.owner.clear();self.profession.clear();self.favorites_only=false;}}
            });
            ui.add_space(14.);
            ui.allocate_ui_with_layout(Vec2::new(inspector_width,available.y),Layout::top_down(Align::Min),|ui|{
                ui.set_min_width(inspector_width);ui.set_max_width(inspector_width);
                if let Some(entry)=self.catalog.by_key.get(&self.selected).and_then(|i|entries.get(*i)){request=self.inspector_ui(ui,entry,available.y);}
                else{atelier::empty_state(ui,Icon::Craft,"Détail de la recette","Sélectionnez une recette pour préparer sa fabrication.");}
            });
        });
        request
    }
    fn inspector_ui(&mut self, ui: &mut egui::Ui, entry: &Entry, height: f32) -> Option<u64> {
        self.refresh_selected_needs(entry);
        let mut request = None;
        let (outer, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height.max(200.)),
            Sense::hover(),
        );
        ui.painter().rect_filled(outer, 8, SURFACE);
        ui.painter().rect_stroke(
            outer,
            8,
            egui::Stroke::new(1.0_f32, LINE),
            egui::StrokeKind::Inside,
        );
        let content = outer.shrink(12.);
        let footer_height = 132.;
        let body = egui::Rect::from_min_max(
            content.min,
            egui::pos2(content.right(), content.bottom() - footer_height - 8.),
        );
        let footer =
            egui::Rect::from_min_max(egui::pos2(content.left(), body.bottom() + 8.), content.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)),|ui|{
            ui.set_clip_rect(body);ui.spacing_mut().item_spacing.x=8.;egui::ScrollArea::vertical().id_salt("recipe-inspector").max_height(body.height()).auto_shrink([false,false]).show(ui,|ui|{
                ui.horizontal(|ui|{ui.spacing_mut().item_spacing.x=10.;emblem(ui,Icon::Craft,34.);let width=ui.available_width();cell(ui,width,40.,|ui|{ui.add(egui::Label::new(RichText::new(&entry.recipe.name).size(18.).strong().color(TEXT)).truncate()).on_hover_text(&entry.recipe.name);ui.add(egui::Label::new(RichText::new(format!("{} · #{}",entry.profession_label,entry.recipe.id)).size(12.).color(MUTED)).truncate());});});
                ui.add(egui::Label::new(RichText::new(format!("Par {}",entry.owner_label)).color(TEXT)).truncate()).on_hover_text(&entry.owner_label);
                ui.horizontal(|ui|{ui.label("Fabrications");if ui.add(egui::DragValue::new(&mut self.crafts).range(1..=999)).changed(){self.refresh_selected_needs(entry);}});
                quiet(ui,if entry.recipe.output_min>0{format!("Production : {} à {} objets",entry.recipe.output_min as u64*self.crafts as u64,entry.recipe.output_max as u64*self.crafts as u64)}else{"Quantité produite inconnue".into()});
                ui.separator();
                if !entry.details_loaded {
                    ui.label("Les composants de cette recette n’ont pas encore été chargés.");if ui.button("Charger les composants").clicked(){request=entry.api_id;}
                } else {
                    if !entry.recipe.complete {atelier::status(ui,"Composants partiels",GOLD);quiet(ui,"Vérifiez les variantes en jeu.");}
                    let rows=Arc::clone(&self.selected_needs);
                    for row in rows.iter(){ui.push_id(row.id,|ui|{
                        ui.horizontal(|ui|{ui.spacing_mut().item_spacing.x=4.;let name_width=(ui.available_width()-60.).max(60.);cell(ui,name_width,20.,|ui|{truncate(ui,&row.name);});cell(ui,56.,20.,|ui|{numeric(ui,format!("× {}",row.required),ui.visuals().text_color());});});
                        ui.horizontal_wrapped(|ui|{quiet(ui,if self.valuation.included_sources>0{format!("Sacs {} · manque {}",row.stock,row.missing)}else{"Sacs inconnus · besoin à confirmer".into()});
                            if ui.small_button("AH").on_hover_text("Ouvrir cet objet dans le marché local").clicked(){self.tab=2;self.market_panel.select_local_item(row.id);}
                        });ui.add_space(3.);
                    });}
                    if ui.add_enabled(entry.recipe.complete&&!rows.is_empty(),egui::Button::new("Copier la demande à l’artisan").small()).clicked(){ui.ctx().copy_text(format!("Bonjour ! Pourrais-tu faire {} fabrication(s) de {} ?\n{}\nQuantités et disponibilité à confirmer ensemble.",self.crafts,entry.recipe.name,rows.iter().map(|r|format!("{} × {}",r.required,r.name)).collect::<Vec<_>>().join("\n")));}
                    if let Some(sale)=self.valuation.prices.get(&entry.recipe.item_id).cloned().filter(|_|entry.recipe.output_min>0) {
                        ui.collapsing("Hypothèse de vente",|ui|{
                            ui.horizontal(|ui|{ui.label("Commission");ui.add(egui::DragValue::new(&mut self.fee).range(0..=30).suffix(" %"));});
                            if let Some(cost)=recipe_value(&entry.recipe,&self.valuation.prices){let net=sale.copper as u128*entry.recipe.output_min as u128*self.crafts as u128*(100-self.fee as u128)/100;let cost=cost*self.crafts as u128;
                                ui.label(format!("Net théorique : {}",money(net)));ui.label(format!("Écart matières : {}{}",if net>=cost{"+"}else{"−"},money(net.abs_diff(cost))));quiet(ui,"Prix observé ; hors dépôt, frais d’artisan et aléas de vente.");
                            }else{ui.label("Prix de composants manquants.");}
                        });
                    }
                }
            });
        });
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(footer)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(footer);
                ui.spacing_mut().item_spacing.y = 4.;
                ui.separator();
                let rows = Arc::clone(&self.selected_needs);
                quiet(ui, "VALEUR DES MATIÈRES");
                let value = if entry.recipe.complete {
                    total_label(total(&rows, false))
                } else {
                    "Estimation incomplète".into()
                };
                ui.add(
                    egui::Label::new(RichText::new(&value).size(20.).strong().color(GOLD))
                        .truncate(),
                )
                .on_hover_text(&value);
                quiet(
                    ui,
                    if self.valuation.included_sources > 0 {
                        format!("Achats : {}", total_label(total(&rows, true)))
                    } else {
                        "Achats à confirmer · stocks inconnus".into()
                    },
                );
                let enabled = entry.details_loaded
                    && entry.recipe.complete
                    && !rows.is_empty()
                    && (self.saved.plans.len() < 100
                        || self.saved.plans.iter().any(|p| p.key == entry.key));
                if ui
                    .add_enabled_ui(enabled, |ui| {
                        atelier::primary_button(ui, "Ajouter aux courses")
                    })
                    .inner
                    .clicked()
                {
                    self.add_plan(entry);
                }
            },
        );
        request
    }
    fn open_market(&mut self, id: u64) {
        self.tab = 2;
        self.market_panel.set_view(MarketView::Prices);
        self.market_panel.select_item(id);
    }

    pub(super) fn shopping_ui(&mut self, ui: &mut egui::Ui) {
        atelier::page_header(
            ui,
            Icon::Cart,
            "Liste de courses",
            "Toutes vos fabrications, une seule liste de composants.",
        );
        if self.context_ui(ui) {
            return;
        }
        quiet(ui,"Les besoins sont regroupés avant de déduire les sacs : chaque composant est compté une seule fois.");
        ui.add_space(8.);
        if self.saved.plans.is_empty() {
            atelier::empty_state(
                ui,
                Icon::Cart,
                "Votre prochaine fabrication commence ici",
                "Ajoutez une ou plusieurs recettes depuis Artisanat.",
            );
            if atelier::primary_button(ui, "Choisir une recette").clicked() {
                self.tab = 0;
            }
            return;
        }
        self.refresh_plan_needs();
        let available = ui.available_size();
        let right = 300.;
        let left = (available.x - right - 14.).max(300.);
        ui.horizontal_top(|ui|{
            ui.spacing_mut().item_spacing.x=0.;
            ui.allocate_ui_with_layout(Vec2::new(left,available.y),Layout::top_down(Align::Min),|ui|{
                ui.set_min_width(left);ui.set_max_width(left);section_title(ui,Icon::Craft,"À fabriquer",self.saved.plans.len());
                let mut remove=None;let mut changed=false;
                egui::ScrollArea::vertical().id_salt("atelier-plans").max_height((available.y*0.28).clamp(70.,130.)).auto_shrink([false,true]).show_rows(ui,34.,self.saved.plans.len(),|ui,range|{
                    for i in range{let plan=&mut self.saved.plans[i];ui.push_id(i,|ui|{ui.horizontal(|ui|{
                        ui.spacing_mut().item_spacing.x=8.;changed|=ui.add(egui::DragValue::new(&mut plan.crafts).range(1..=999)).changed();
                        ui.add(egui::Label::new(RichText::new(&plan.recipe.name).strong().color(TEXT)).truncate());
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.small_button("Retirer").clicked(){remove=Some(i);}});
                    });});}
                });
                if let Some(i)=remove{self.saved.plans.remove(i);changed=true;}if changed{self.plans_changed();self.refresh_plan_needs();}
                ui.add_space(8.);ui.separator();let rows=Arc::clone(&self.plan_needs);quiet(ui,format!("{} composants regroupés · faire défiler",rows.len()));
                let columns=left-18.-32.;
                let widths=[columns*0.36,columns*0.10,columns*0.10,columns*0.13,columns*0.31];
                ui.horizontal(|ui|{ui.spacing_mut().item_spacing.x=8.;for (w,label) in widths.into_iter().zip(["Composant","Besoin","Sacs","Manque","Prix unitaire"]){cell(ui,w,20.,|ui|{quiet(ui,label);});}});
                let height=(ui.clip_rect().bottom()-ui.cursor().top()-24.).max(70.);
                ui.spacing_mut().item_spacing.y=2.;
                egui::ScrollArea::vertical().id_salt("atelier-shopping-needs").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).max_height(height).auto_shrink([false,false]).show_rows(ui,42.,rows.len(),|ui,range|{
                    for i in range{let row=&rows[i];let (rect,response)=ui.allocate_exact_size(Vec2::new(left-18.,42.),Sense::hover());ui.painter().rect_filled(rect,5,if response.hovered(){PANEL_ALT}else if i%2==0{SURFACE}else{SURFACE.gamma_multiply(0.65)});ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(0.,2.))).layout(Layout::left_to_right(Align::Center)),|ui|{ui.spacing_mut().item_spacing.x=8.;
                        cell(ui,widths[0],38.,|ui|{truncate(ui,&row.name);quiet(ui,format!("#{}",row.id));});
                        cell(ui,widths[1],38.,|ui|{numeric(ui,row.required.to_string(),ui.visuals().text_color());});
                        cell(ui,widths[2],38.,|ui|{numeric(ui,if self.valuation.included_sources>0{row.stock.to_string()}else{"?".into()},MUTED);});
                        cell(ui,widths[3],38.,|ui|{numeric(ui,if self.valuation.included_sources>0{row.missing.to_string()}else{"?".into()},if row.missing>0{GOLD}else{MINT});});
                        cell(ui,widths[4],38.,|ui|{if let Some(price)=row.price{let response=ui.add(egui::Label::new(money(price as u128)).truncate());if let Some(source)=&row.quote{response.on_hover_text(source);}}else{atelier::status(ui,"Prix inconnu",GOLD);}});
                    });}
                });
            });ui.add_space(14.);
            ui.allocate_ui_with_layout(Vec2::new(right,available.y),Layout::top_down(Align::Min),|ui|{
                ui.set_min_width(right);ui.set_max_width(right);let rows=Arc::clone(&self.plan_needs);
                panel(ui,|ui|{
                    ui.spacing_mut().item_spacing.y=6.;
                    let complete=self.saved.plans.iter().all(|p|p.recipe.complete&&!p.recipe.reagents.is_empty());
                    ui.horizontal(|ui|{quiet(ui,"BUDGET DES ACHATS");atelier::status(ui,if !complete||total(&rows,true).1>0{"Partiel"}else if self.valuation.included_sources==0{"À vérifier"}else{"Estimé"},GOLD);});
                    let value=if !complete{"Estimation incomplète".into()}else if self.valuation.included_sources>0{total_label(total(&rows,true))}else{"À confirmer".into()};ui.add(egui::Label::new(RichText::new(&value).strong().size(24.).color(GOLD)).truncate()).on_hover_text(value);
                    if self.valuation.included_sources==0{quiet(ui,"Les stocks sont inconnus pour ce marché.");}
                    ui.separator();quiet(ui,"Valeur totale des matières");ui.strong(if complete{total_label(total(&rows,false))}else{"Estimation incomplète".into()});ui.add_space(8.);
                    if self.saved.plans.iter().any(|p|!p.recipe.complete){ui.colored_label(GOLD,"Au moins une recette est incomplète.");}
                    quiet(ui,"Sacs uniquement. Banque, courrier et autres réservations ne sont pas comptés.");ui.add_space(10.);
                    if atelier::primary_button(ui,"Copier la liste de courses").clicked(){
                        let known=self.valuation.included_sources>0;ui.ctx().copy_text(format!("Courses — {}\n{}\n{}\nPrix indicatifs ; vérifier en jeu.",self.saved.market,rows.iter().filter(|r|!known||r.missing>0).map(|r|format!("{} × {} (#{})",if known{r.missing}else{r.required},r.name,r.id)).collect::<Vec<_>>().join("\n"),if known{"Stocks : derniers sacs relevés."}else{"Stocks inconnus : besoins totaux, à vérifier avant achat."}));self.status="Liste copiée.".into();
                    }
                    if ui.small_button("Ajouter une recette").clicked(){self.tab=0;}
                });
            });
        });
    }

    pub(super) fn favorites_ui(&mut self, ui: &mut egui::Ui) {
        atelier::page_header(
            ui,
            Icon::Star,
            "Favoris",
            "Vos recettes et objets suivis, prêts à retrouver.",
        );
        if self.context_ui(ui) {
            return;
        }
        ui.add_sized(
            [ui.available_width().min(460.), 30.],
            egui::TextEdit::singleline(&mut self.favorite_query)
                .hint_text("Rechercher parmi les favoris…"),
        );
        ui.add_space(10.);
        let query = model::normalize_search(&self.favorite_query);
        let entries = Arc::clone(&self.catalog.entries);
        let recipes: Vec<_> = self
            .saved
            .favorites
            .iter()
            .filter_map(|key| self.catalog.by_key.get(key).map(|index| *index))
            .filter(|index| entries[*index].search.contains(&query))
            .collect();
        let orphan = self
            .saved
            .favorites
            .iter()
            .filter(|key| !self.catalog.by_key.contains_key(*key))
            .count();
        let watched = self.market_panel.watched_items();
        egui::ScrollArea::vertical().id_salt("atelier-favorites").auto_shrink([false,false]).show(ui,|ui|{
            section_title(ui,Icon::Craft,"Recettes enregistrées",recipes.len());
            for index in recipes{let entry=&entries[index];ui.horizontal(|ui|{
                let (star,response)=ui.allocate_exact_size(Vec2::splat(26.),Sense::click());atelier::icon(ui.painter(),star.shrink(3.),Icon::Star,GOLD);if response.on_hover_text("Retirer des favoris").clicked(){self.toggle_favorite(&entry.key);}
                if favorite_card(ui,Icon::Craft,&entry.recipe.name,&format!("{} · {}",entry.profession_label,entry.owner_label)).clicked(){self.selected=entry.key.clone();self.tab=0;self.crafts=1;}
            });}
            if self.saved.favorites.is_empty(){atelier::empty_state(ui,Icon::Star,"Gardez vos recettes à portée de main","Marquez une recette avec l’étoile dans Artisanat.");}
            if orphan>0{quiet(ui,format!("{orphan} favori(s) conservé(s) hors du catalogue de ce marché. Ils réapparaîtront avec leur source."));}
            ui.add_space(18.);section_title(ui,Icon::Market,"Objets suivis",watched.len());
            if watched.is_empty(){quiet(ui,"Suivez un objet avec l’étoile depuis l’hôtel des ventes.");}
            for (id,name) in watched {if model::normalize_search(&format!("{id} {name}")).contains(&query){if favorite_card(ui,Icon::Market,&name,&format!("Objet #{id} · consulter les prix observés")).clicked(){self.open_market(id);}}}
            quiet(ui,"Ouvrez un objet puis choisissez son marché dans l’hôtel des ventes.");
        });
    }
    pub(super) fn sources_ui(&mut self, ui: &mut egui::Ui) {
        self.market_panel.set_data_scope(true);
        atelier::page_header(
            ui,
            Icon::Sources,
            "Données & sources",
            "Consultez la fraîcheur de vos relevés et leurs connexions.",
        );
        if self.context_ui(ui) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.old_stock, "Inclure les sacs de plus de 24 h");
            ui.checkbox(&mut self.old_prices, "Utiliser les prix de plus de 24 h");
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Charger les métiers des artisans").clicked() {
                self.tab = 3;
            }
            if ui.button("Gérer mes prix manuels").clicked() {
                self.manual_open = true;
            }
            quiet(
                ui,
                format!(
                    "{} recettes · {} artisans · {} métiers",
                    self.catalog.entries.len(),
                    self.catalog.owners.len(),
                    self.catalog.professions.len()
                ),
            );
        });
        ui.collapsing(format!("{} relevé(s) de sacs · {} inclus",self.valuation.sources.len(),self.valuation.included_sources),|ui|{
            egui::ScrollArea::vertical().id_salt("atelier-source-details").max_height(110.).show(ui,|ui|{for source in &self.valuation.sources{ui.label(format!("{} · il y a {} · {}",source.name,age(source.captured_at),if self.old_stock||is_recent_at(source.captured_at,chrono::Utc::now().timestamp()){"inclus"}else{"ancien, exclu"}));}});
            quiet(ui,"Relevez les sacs avec /taverne capture puis /reload. Les stocks restent sur cet ordinateur.");
        });
        ui.separator();
        self.market_ui(ui);
    }
    pub(super) fn manual_price_window(&mut self, ctx: &egui::Context) {
        if !self.manual_open {
            return;
        }
        let mut open = self.manual_open;
        egui::Window::new("Prix unitaires saisis localement")
            .id(egui::Id::new("atelier-manual-price"))
            .open(&mut open)
            .default_width(490.)
            .resizable(true)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Marché local : {}",
                    if self.saved.market.is_empty() {
                        "aucun"
                    } else {
                        &self.saved.market
                    }
                ));
                quiet(
                    ui,
                    "Cette saisie ne change pas le marché web et n’effectue aucun achat.",
                );
                ui.horizontal(|ui| {
                    ui.label("ID de l’objet");
                    ui.add(egui::DragValue::new(&mut self.price_id).range(1..=999_999_999));
                });
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.price_gold)
                            .range(0..=100_000_000)
                            .suffix(" po"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.price_silver)
                            .range(0..=99)
                            .suffix(" pa"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.price_copper)
                            .range(0..=99)
                            .suffix(" pc"),
                    );
                });
                let value = self.price_gold * 10000 + self.price_silver * 100 + self.price_copper;
                if ui
                    .add_enabled(
                        self.price_id > 0
                            && value > 0
                            && value <= 1_000_000_000_000
                            && !self.saved.market.is_empty(),
                        egui::Button::new("Enregistrer ce prix observé"),
                    )
                    .clicked()
                {
                    let name = self
                        .catalog
                        .entries
                        .iter()
                        .flat_map(|e| e.recipe.reagents.iter())
                        .find(|r| r.id == self.price_id)
                        .map(|r| r.name.clone())
                        .or_else(|| {
                            self.valuation
                                .all_prices
                                .get(&self.price_id)
                                .map(|p| p.name.clone())
                        })
                        .unwrap_or_else(|| format!("Objet #{}", self.price_id));
                    self.saved
                        .prices
                        .retain(|p| p.id != self.price_id || p.market != self.saved.market);
                    self.saved.prices.push(Price {
                        id: self.price_id,
                        name,
                        copper: value,
                        market: self.saved.market.clone(),
                        source: "Saisie manuelle".into(),
                        captured_at: chrono::Utc::now().timestamp(),
                    });
                    if self.saved.prices.len() > 400 {
                        self.saved.prices.remove(0);
                    }
                    self.prices_changed();
                    self.status = "Prix enregistré dans ce marché local.".into();
                }
                ui.separator();
                let mut remove = None;
                egui::ScrollArea::vertical()
                    .id_salt("atelier-manual-quotes")
                    .max_height(220.)
                    .show(ui, |ui| {
                        for price in self
                            .saved
                            .prices
                            .iter()
                            .filter(|p| p.market == self.saved.market)
                        {
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{} · {} · {}",
                                    price.name,
                                    money(price.copper as u128),
                                    age(price.captured_at)
                                ));
                                if ui.small_button("Effacer").clicked() {
                                    remove = Some(price.id);
                                }
                            });
                        }
                    });
                if let Some(id) = remove {
                    self.saved
                        .prices
                        .retain(|p| p.id != id || p.market != self.saved.market);
                    self.prices_changed();
                }
            });
        self.manual_open = open;
    }
}
