use eframe::egui::{
    self, Align, Color32, FontId, Layout, Margin, Rect, RichText, Sense, Stroke, Vec2,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};
mod data;
use data::*;

const BG: Color32 = Color32::from_rgb(16, 25, 29);
const NAV: Color32 = Color32::from_rgb(12, 20, 24);
const SURFACE: Color32 = Color32::from_rgb(24, 36, 42);
const SURFACE2: Color32 = Color32::from_rgb(30, 44, 49);
const BORDER: Color32 = Color32::from_rgb(48, 65, 70);
const TEXT: Color32 = Color32::from_rgb(235, 237, 229);
const MUTED: Color32 = Color32::from_rgb(157, 178, 181);
const GOLD: Color32 = Color32::from_rgb(212, 173, 101);
const MINT: Color32 = Color32::from_rgb(125, 201, 177);
const SELECTED: Color32 = Color32::from_rgb(54, 51, 39);

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Craft,
    Market,
    Shopping,
    Favorites,
    Data,
}
impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Craft => "Artisanat",
            Self::Market => "Hôtel des ventes",
            Self::Shopping => "Liste de courses",
            Self::Favorites => "Favoris",
            Self::Data => "Données & sources",
        }
    }
}
struct Render {
    directory: PathBuf,
    phase: usize,
    frames: usize,
    waiting: bool,
    files: Vec<serde_json::Value>,
}
pub struct Mockup {
    page: Page,
    items: Vec<Item>,
    recipes: Vec<Recipe>,
    selected_recipe: usize,
    selected_item: usize,
    craft_query: String,
    market_query: String,
    profession: String,
    owner: String,
    only_favs: bool,
    cost_order: bool,
    compact: bool,
    recipe_favorites: BTreeSet<usize>,
    item_favorites: BTreeSet<usize>,
    favorite_revision: usize,
    visible: Vec<usize>,
    filter_stamp: String,
    quantity: u32,
    plans: BTreeMap<usize, u32>,
    period: usize,
    observations: bool,
    market_favorites: bool,
    status: String,
    render: Option<Render>,
}

fn small(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).size(12.).color(MUTED));
}
fn pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.12))
        .corner_radius(5)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.).color(color));
        });
}
struct PanelCard(egui::Frame);
impl PanelCard {
    fn inner_margin(mut self, margin: i8) -> Self {
        self.0 = self.0.inner_margin(margin);
        self
    }
    fn show<R>(
        self,
        ui: &mut egui::Ui,
        add: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        self.0.show(ui, |ui| {
            ui.with_layout(Layout::top_down(Align::Min), add).inner
        })
    }
}
fn block() -> PanelCard {
    PanelCard(
        egui::Frame::new()
            .fill(SURFACE)
            .corner_radius(10)
            .inner_margin(16)
            .stroke(Stroke::new(1.0_f32, BORDER)),
    )
}
fn button(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(if active { GOLD } else { TEXT }))
            .fill(if active { SELECTED } else { SURFACE2 })
            .corner_radius(6),
    )
}
fn icon(ui: &mut egui::Ui, mark: &str, size: f32, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(r, 6., color.gamma_multiply(0.15));
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        mark,
        FontId::proportional(if size > 36. { 17. } else { 13. }),
        color,
    );
}
fn cell(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, 36.),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_size(Vec2::new(width, 36.));
            add(ui);
        },
    );
}
fn date(index: usize) -> String {
    (chrono::NaiveDate::from_ymd_opt(2026, 10, 15).unwrap() + chrono::Duration::days(index as i64))
        .format("%d/%m")
        .to_string()
}

impl Mockup {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "Lato".into(),
            egui::FontData::from_static(include_bytes!("../../assets/fonts/Lato-Regular.ttf"))
                .into(),
        );
        fonts.font_data.insert(
            "Cinzel".into(),
            egui::FontData::from_static(include_bytes!("../../assets/fonts/Cinzel.ttf")).into(),
        );
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "Lato".into());
        fonts.families.insert(
            egui::FontFamily::Name("brand".into()),
            vec!["Cinzel".into()],
        );
        cc.egui_ctx.set_fonts(fonts);
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark);
        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BG;
        style.visuals.window_fill = SURFACE;
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.faint_bg_color = SURFACE2;
        style.visuals.extreme_bg_color = NAV;
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        style.visuals.widgets.inactive.bg_fill = SURFACE2;
        style.visuals.widgets.inactive.weak_bg_fill = SURFACE2;
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(45, 62, 66);
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(45, 62, 66);
        style.visuals.widgets.active.bg_fill = SELECTED;
        style.visuals.selection.bg_fill = SELECTED;
        style.visuals.selection.stroke = Stroke::new(1.0_f32, GOLD);
        style.spacing.item_spacing = egui::vec2(10., 10.);
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.button_padding = egui::vec2(12., 8.);
        style.spacing.interact_size = egui::vec2(40., 34.);
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(15.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(12.));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, FontId::proportional(27.));
        cc.egui_ctx.set_style(style);
        let render = std::env::var_os("TAVERNE_MOCKUP_RENDER_DIR")
            .map(PathBuf::from)
            .and_then(|directory| {
                std::fs::create_dir_all(&directory).ok()?;
                Some(Render {
                    directory,
                    phase: 0,
                    frames: 0,
                    waiting: false,
                    files: vec![],
                })
            });
        Self {
            page: Page::Craft,
            items: items(),
            recipes: recipes(),
            selected_recipe: 0,
            selected_item: 3,
            craft_query: String::new(),
            market_query: String::new(),
            profession: "Tous les métiers".into(),
            owner: "Tous les artisans".into(),
            only_favs: false,
            cost_order: false,
            compact: true,
            recipe_favorites: BTreeSet::from([0, 3, 6]),
            item_favorites: BTreeSet::from([0, 3, 8]),
            favorite_revision: 0,
            visible: vec![],
            filter_stamp: String::new(),
            quantity: 12,
            plans: BTreeMap::from([(0, 12), (1, 4), (2, 8), (3, 3)]),
            period: 30,
            observations: false,
            market_favorites: false,
            status: "Prototype natif Rust · aucun réseau, microphone ou compte connecté".into(),
            render,
        }
    }
    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("navigation")
            .exact_width(195.)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(NAV)
                    .inner_margin(Margin::symmetric(18, 20)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    icon(ui, "T", 35., GOLD);
                    ui.label(
                        RichText::new("LA TAVERNE")
                            .font(FontId::new(16., egui::FontFamily::Name("brand".into())))
                            .color(GOLD),
                    );
                });
                small(ui, "L’atelier des compagnons");
                ui.add_space(29.);
                small(ui, "VOTRE ESPACE");
                ui.add_space(4.);
                for (page, label, mark) in [
                    (Page::Craft, "Artisanat", "A"),
                    (Page::Market, "Marché AH", "H"),
                    (Page::Shopping, "Mes courses", "C"),
                    (Page::Favorites, "Favoris", "F"),
                    (Page::Data, "Données", "D"),
                ] {
                    let active = self.page == page;
                    let label = if page == Page::Shopping {
                        format!("{mark}   {label}  {}", self.plans.len())
                    } else {
                        format!("{mark}   {label}")
                    };
                    if ui
                        .add_sized(
                            [ui.available_width(), 43.],
                            egui::Button::new(RichText::new(label).size(14.).color(if active {
                                GOLD
                            } else {
                                MUTED
                            }))
                            .fill(if active {
                                SELECTED
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(7),
                        )
                        .clicked()
                    {
                        self.page = page;
                    }
                }
                ui.add_space(24.);
                ui.separator();
                ui.add_space(7.);
                small(ui, "RACCOURCIS");
                if ui
                    .add(egui::Button::new("Mes métiers").frame(false))
                    .clicked()
                {
                    self.page = Page::Craft;
                    self.owner = "Groki".into();
                }
                if ui
                    .add(egui::Button::new("Prix à compléter").frame(false))
                    .clicked()
                {
                    self.page = Page::Market;
                    self.selected_item = 11;
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    small(ui, "Présentation · version 01");
                    ui.add_space(14.);
                    egui::Frame::new()
                        .fill(SURFACE)
                        .corner_radius(8)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.set_width(139.);
                            ui.label(RichText::new("Le salon reste à portée").size(13.));
                            small(ui, "Emplacement du vocal");
                            small(ui, "Aucun micro actif ici");
                        });
                });
            });
    }
    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("context")
            .exact_height(76.)
            .frame(
                egui::Frame::new()
                    .fill(NAV)
                    .inner_margin(Margin::symmetric(24, 15)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        small(ui, "PERSONNAGE DE DÉMONSTRATION");
                        ui.label(RichText::new("Groki  ·  Horde").size(15.));
                    });
                    ui.add_space(28.);
                    ui.vertical(|ui| {
                        small(ui, "MARCHÉ SÉLECTIONNÉ");
                        ui.label("EU · Marché de démonstration");
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill(ui, "MAQUETTE · DONNÉES FICTIVES", GOLD);
                    });
                });
            });
        egui::TopBottomPanel::bottom("status")
            .exact_height(30.)
            .frame(
                egui::Frame::new()
                    .fill(NAV)
                    .inner_margin(Margin::symmetric(24, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    small(ui, &self.status);
                });
            });
    }
    fn heading(&self, ui: &mut egui::Ui, subtitle: &str) {
        ui.horizontal(|ui| {
            ui.heading(self.page.title());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                small(ui, "ESPACE ÉCONOMIE");
            });
        });
        ui.label(RichText::new(subtitle).size(14.).color(MUTED));
        ui.add_space(10.);
    }
    fn craft(&mut self, ui: &mut egui::Ui) {
        self.heading(
            ui,
            "Une recette à gauche, ses composants et ses artisans à droite.",
        );
        ui.horizontal(|ui| {
            ui.add_sized(
                [230., 34.],
                egui::TextEdit::singleline(&mut self.craft_query)
                    .hint_text("Rechercher une recette…"),
            );
            egui::ComboBox::from_id_salt("profession")
                .selected_text(&self.profession)
                .width(155.)
                .show_ui(ui, |ui| {
                    for p in [
                        "Tous les métiers",
                        "Alchimie",
                        "Forge",
                        "Joaillerie",
                        "Couture",
                        "Travail du cuir",
                        "Secourisme",
                    ] {
                        ui.selectable_value(&mut self.profession, p.into(), p);
                    }
                });
            egui::ComboBox::from_id_salt("owner")
                .selected_text(&self.owner)
                .width(125.)
                .show_ui(ui, |ui| {
                    for p in ["Tous les artisans", "Groki", "Lunéa", "Elyan"] {
                        ui.selectable_value(&mut self.owner, p.into(), p);
                    }
                });
            ui.checkbox(&mut self.only_favs, "Favoris");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Confort", !self.compact).clicked() {
                    self.compact = false;
                }
                if button(ui, "Compact", self.compact).clicked() {
                    self.compact = true;
                }
            });
        });
        let stamp = format!(
            "{}|{}|{}|{}|{}|{}",
            self.craft_query,
            self.profession,
            self.owner,
            self.only_favs,
            self.cost_order,
            self.favorite_revision
        );
        if stamp != self.filter_stamp {
            self.visible = filter_recipes(
                &self.recipes,
                &self.craft_query,
                &self.profession,
                &self.owner,
                self.only_favs,
                &self.recipe_favorites,
                self.cost_order,
                &self.items,
            );
            self.filter_stamp = stamp;
            if !self.visible.contains(&self.selected_recipe) {
                if let Some(first) = self.visible.first() {
                    self.selected_recipe = *first;
                    self.quantity = 1;
                }
            }
        }
        ui.add_space(4.);
        ui.horizontal(|ui| {
            small(
                ui,
                format!(
                    "{} recettes · catalogue fictif de 480 entrées",
                    self.visible.len()
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                small(ui, "Recettes de tous vos personnages et compagnons");
            });
        });
        ui.add_space(3.);
        let width = ui.available_width();
        let detail = if width < 1110. { 304. } else { 338. };
        let list = width - detail - 16.;
        let height = ui.available_height();
        ui.horizontal_top(|ui|{
            ui.allocate_ui_with_layout(egui::vec2(list,height),Layout::top_down(Align::Min),|ui|{
                block().inner_margin(10).show(ui,|ui|{
                    ui.set_width(list-22.);let w=ui.available_width();
                    let name_w=(w-237.).max(190.);
                    ui.horizontal(|ui|{cell(ui,name_w,|ui|{small(ui,"RECETTE / MÉTIER");});cell(ui,65.,|ui|{small(ui,"ARTISAN");});cell(ui,107.,|ui|{if ui.add(egui::Button::new(RichText::new(if self.cost_order{"COÛT ↑"}else{"COÛT MATIÈRES"}).size(11.).color(MUTED)).frame(false)).clicked(){self.cost_order=!self.cost_order;}});small(ui,"ÉTAT");});
                    ui.separator();
                    if self.visible.is_empty(){ui.add_space(30.);ui.label("Aucune recette ne correspond aux filtres.");if ui.button("Effacer les filtres").clicked(){self.craft_query.clear();self.profession="Tous les métiers".into();self.owner="Tous les artisans".into();self.only_favs=false;}}
                    let visible=self.visible.clone();
                    let row_height=if self.compact{46.}else{58.};
                    ui.spacing_mut().item_spacing.y=2.;
                    egui::ScrollArea::vertical().id_salt("recipe-list").auto_shrink([false,false]).max_height((height-75.).max(150.)).show_rows(ui,row_height,visible.len(),|ui,range|{
                        for row in range{let id=visible[row];let recipe=self.recipes[id].clone();let is_fav=self.recipe_favorites.contains(&id);let is_selected=self.selected_recipe==id;
                            let(rect,response)=ui.allocate_exact_size(egui::vec2(ui.available_width(),row_height),Sense::click());
                            if is_selected||response.hovered(){ui.painter().rect_filled(rect,6.,if is_selected{SELECTED}else{SURFACE2});}
                            if is_selected{ui.painter().rect_filled(Rect::from_min_size(rect.min,egui::vec2(3.,rect.height())),2.,GOLD);}
                            ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(7.,5.))),|ui|{ui.horizontal(|ui|{
                                cell(ui,name_w-7.,|ui|{if ui.add(egui::Button::new(RichText::new(if is_fav{"★"}else{"☆"}).size(17.).color(if is_fav{GOLD}else{MUTED})).frame(false).min_size(egui::vec2(24.,30.))).clicked(){if is_fav{self.recipe_favorites.remove(&id);}else{self.recipe_favorites.insert(id);}self.favorite_revision+=1;}
                                    ui.vertical(|ui|{ui.add(egui::Label::new(RichText::new(&recipe.name).size(14.).color(if is_selected{GOLD}else{TEXT})).truncate()).on_hover_text(&recipe.name);small(ui,format!("{} · niveau {}",recipe.profession,recipe.level));});
                                });
                                cell(ui,65.,|ui|{ui.label(RichText::new(recipe.owner).size(13.));});
                                cell(ui,107.,|ui|{ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ui.label(RichText::new(recipe_cost(&recipe,&self.items).map(money).unwrap_or("À compléter".into())).size(13.).color(if recipe_cost(&recipe,&self.items).is_some(){TEXT}else{GOLD}));});});
                                ui.label(RichText::new(if recipe.complete{"•"}else{"!"}).color(if recipe.complete{MINT}else{GOLD})).on_hover_text(if recipe.complete{"Composants connus"}else{"Recette partielle"});
                            });});if response.clicked(){self.selected_recipe=id;self.quantity=1;}
                        }
                    });
                });
            });
            ui.add_space(6.);
            ui.allocate_ui_with_layout(egui::vec2(detail,height),Layout::top_down(Align::Min),|ui|{if self.visible.is_empty(){block().show(ui,|ui|{ui.set_width(detail-34.);ui.label("Choisissez une recette pour afficher ses composants.");});}else{self.recipe_detail(ui,detail,height);}});
        });
    }
    fn recipe_detail(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let recipe = self.recipes[self.selected_recipe].clone();
        block().show(ui, |ui| {
            ui.set_width(width - 34.);
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), (height - 34.).max(280.)),
                Sense::hover(),
            );
            let footer_height = 145.;
            let body = Rect::from_min_max(
                rect.min,
                egui::pos2(rect.right(), rect.bottom() - footer_height - 10.),
            );
            let footer = Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - footer_height),
                rect.max,
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(body)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(body));
                    ui.spacing_mut().item_spacing.y = 6.;
                    egui::ScrollArea::vertical()
                        .id_salt("recipe-detail")
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                        )
                        .max_height(body.height())
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                icon(
                                    ui,
                                    if recipe.profession == "Alchimie" {
                                        "A"
                                    } else {
                                        "R"
                                    },
                                    40.,
                                    MINT,
                                );
                                ui.vertical(|ui| {
                                    small(ui, format!("{} · {}", recipe.profession, recipe.owner));
                                    ui.label(RichText::new(&recipe.name).size(18.).strong());
                                });
                            });
                            ui.add_space(4.);
                            ui.horizontal(|ui| {
                                ui.label("Fabrications");
                                ui.add(
                                    egui::DragValue::new(&mut self.quantity)
                                        .range(1..=999)
                                        .speed(1),
                                );
                                small(ui, format!("→ {} objet(s)", self.quantity));
                            });
                            ui.separator();
                            ui.label(RichText::new("Composants").strong());
                            let rows = needs(
                                &BTreeMap::from([(self.selected_recipe, self.quantity)]),
                                &self.recipes,
                                &self.items,
                            );
                            for r in &rows {
                                let item = &self.items[r.item];
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        if ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(item.name).size(14.),
                                                )
                                                .sense(Sense::click()),
                                            )
                                            .on_hover_text("Ouvrir le prix de ce composant")
                                            .clicked()
                                        {
                                            self.selected_item = r.item;
                                            self.page = Page::Market;
                                        }
                                        small(
                                            ui,
                                            format!("{} requis · {} en sacs", r.required, r.stock),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(if r.missing > 0 {
                                                format!("− {}", r.missing)
                                            } else {
                                                "Prêt".into()
                                            })
                                            .color(if r.missing > 0 { GOLD } else { MINT }),
                                        );
                                    });
                                });
                            }
                        });
                },
            );
            let rows = needs(
                &BTreeMap::from([(self.selected_recipe, self.quantity)]),
                &self.recipes,
                &self.items,
            );
            let (value, unknown) = totals(&rows, false);
            let (cash, cash_unknown) = totals(&rows, true);
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(footer)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 5.;
                    ui.painter().line_segment(
                        [footer.left_top(), footer.right_top()],
                        Stroke::new(1.0_f32, BORDER),
                    );
                    ui.add_space(5.);
                    let value_text = if !recipe.complete {
                        "À vérifier".into()
                    } else if unknown == 0 {
                        money(value)
                    } else {
                        format!("{} + ?", money(value))
                    };
                    let cash_text = if !recipe.complete {
                        "À vérifier".into()
                    } else if cash_unknown == 0 {
                        money(cash)
                    } else {
                        format!("{} + ?", money(cash))
                    };
                    for (label, value, color) in [
                        ("Valeur des matières", value_text, TEXT),
                        ("Achats manquants", cash_text, GOLD),
                    ] {
                        let (line, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 20.),
                            Sense::hover(),
                        );
                        ui.painter().text(
                            line.left_center(),
                            egui::Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(12.),
                            MUTED,
                        );
                        ui.painter().text(
                            line.right_center(),
                            egui::Align2::RIGHT_CENTER,
                            value,
                            FontId::proportional(14.),
                            color,
                        );
                    }
                    if unknown > 0 {
                        ui.label(
                            RichText::new(format!("{unknown} prix inconnu · total incomplet"))
                                .size(12.)
                                .color(GOLD),
                        );
                    }
                    if ui
                        .add_enabled(
                            recipe.complete,
                            egui::Button::new(
                                RichText::new("Ajouter aux courses").strong().color(NAV),
                            )
                            .fill(GOLD)
                            .min_size(egui::vec2(ui.available_width(), 38.)),
                        )
                        .clicked()
                    {
                        let count = self.plans.entry(self.selected_recipe).or_default();
                        *count = (*count + self.quantity).min(999);
                        self.status =
                            format!("{} ajoutée aux courses · simulation locale", recipe.name);
                    }
                    small(ui, "Sacs uniquement · relevé fictif de 14:20");
                },
            );
        });
    }
    fn market(&mut self, ui: &mut egui::Ui) {
        self.heading(
            ui,
            "Comprendre l’évolution d’un prix avant de préparer ses achats.",
        );
        let width = ui.available_width();
        let list = if width < 1110. { 266. } else { 300. };
        let detail = width - list - 16.;
        let height = ui.available_height();
        ui.horizontal_top(|ui|{
            ui.allocate_ui_with_layout(egui::vec2(list,height),Layout::top_down(Align::Min),|ui|{
                block().inner_margin(12).show(ui,|ui|{ui.set_width(list-26.);
                    ui.add_sized([ui.available_width(),34.],egui::TextEdit::singleline(&mut self.market_query).hint_text("Rechercher un objet…"));
                    ui.horizontal(|ui|{ui.checkbox(&mut self.market_favorites,"Objets suivis");ui.with_layout(Layout::right_to_left(Align::Center),|ui|{small(ui,"PRIX / UNITÉ");});});ui.separator();
                    let query=self.market_query.to_lowercase();
                    let ids:Vec<_>=self.items.iter().enumerate().filter(|(id,item)|(!self.market_favorites||self.item_favorites.contains(id))&&(query.is_empty()||item.name.to_lowercase().contains(&query)||item.id.to_string().contains(&query))).map(|(id,_)|id).collect();
                    small(ui,format!("{} objets dans la démonstration",ids.len()));
                    egui::ScrollArea::vertical().id_salt("market-list").auto_shrink([false,false]).max_height(height-146.).show_rows(ui,65.,ids.len(),|ui,range|{
                        for n in range{let id=ids[n];let item=&self.items[id];let selected=self.selected_item==id;let(rect,response)=ui.allocate_exact_size(egui::vec2(ui.available_width(),65.),Sense::click());
                            if selected||response.hovered(){ui.painter().rect_filled(rect,6.,if selected{SELECTED}else{SURFACE2});}
                            ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(7.)),|ui|{ui.horizontal(|ui|{icon(ui,item.mark,34.,if item.category=="Plante"{MINT}else{GOLD});ui.vertical(|ui|{ui.add(egui::Label::new(RichText::new(item.name).size(14.).color(if selected{GOLD}else{TEXT})).truncate()).on_hover_text(item.name);ui.horizontal(|ui|{ui.label(RichText::new(item.copper.map(|p|gold(p as f64)).unwrap_or("Prix inconnu".into())).size(13.).color(if item.copper.is_some(){TEXT}else{GOLD}));if self.item_favorites.contains(&id){ui.label(RichText::new("★").color(GOLD).size(12.));}});});});});if response.clicked(){self.selected_item=id;self.observations=false;}
                        }
                    });
                });
            });ui.add_space(6.);
            ui.allocate_ui_with_layout(egui::vec2(detail,height),Layout::top_down(Align::Min),|ui|{
                block().show(ui,|ui|{ui.set_width(detail-34.);let item=self.items[self.selected_item].clone();
                    ui.horizontal(|ui|{icon(ui,item.mark,40.,GOLD);ui.vertical(|ui|{ui.label(RichText::new(item.name).size(23.).strong());small(ui,format!("{} · objet #{} · prix unitaires",item.category,item.id));});ui.with_layout(Layout::right_to_left(Align::Center),|ui|{let fav=self.item_favorites.contains(&self.selected_item);if button(ui,if fav{"★ Suivi"}else{"☆ Suivre"},fav).clicked(){if fav{self.item_favorites.remove(&self.selected_item);}else{self.item_favorites.insert(self.selected_item);}}});});
                    let history=history(&item);let start=30-self.period;let points:Vec<_>=history.iter().skip(start).flatten().copied().collect();
                    if points.is_empty(){
                        ui.add_space(45.);ui.label(RichText::new("Pas encore d’historique").size(24.));ui.label("Cet objet n’a aucun relevé dans la démonstration.");ui.add_space(12.);small(ui,"Un prix absent ne vaut pas zéro. Le graphique apparaîtra lorsque des observations compatibles seront disponibles.");ui.add_space(20.);if ui.button("Comprendre les sources de prix").clicked(){self.page=Page::Data;}return;
                    }
                    let first=points[0];let last=*points.last().unwrap();let min=points.iter().copied().fold(f64::INFINITY,f64::min);let change=(last/first-1.)*100.;
                    ui.add_space(7.);let metric_w=(ui.available_width()-20.)/3.;
                    ui.horizontal(|ui|{self.metric(ui,metric_w,"DERNIER MINIMUM",&gold(last),"Relevé fictif · 13/11, 14:20",TEXT);self.metric(ui,metric_w,"ÉVOLUTION SUR LA PÉRIODE",&format!("{change:+.1} %").replace('.',","),"Premier / dernier relevé",if change<=0.{MINT}else{GOLD});self.metric(ui,metric_w,"PLUS BAS OBSERVÉ",&gold(min),"Dans les relevés affichés",TEXT);});
                    ui.add_space(7.);ui.horizontal(|ui|{if button(ui,"Historique",!self.observations).clicked(){self.observations=false;}if button(ui,"Relevés",self.observations).clicked(){self.observations=true;}ui.with_layout(Layout::right_to_left(Align::Center),|ui|{for days in[30,7]{if button(ui,&format!("{days} jours"),self.period==days).clicked(){self.period=days;}}});});
                    if self.observations{
                        ui.add_space(8.);ui.horizontal(|ui|{cell(ui,100.,|ui|{small(ui,"DATE");});cell(ui,155.,|ui|{small(ui,"MINIMUM / UNITÉ");});cell(ui,150.,|ui|{small(ui,"QUANTITÉ PROPOSÉE");});small(ui,"SOURCE");});ui.separator();
                        let quantities=supply(&item);egui::ScrollArea::vertical().id_salt("observations").max_height((height-300.).max(150.)).show(ui,|ui|{for i in(start..30).rev(){ui.horizontal(|ui|{cell(ui,100.,|ui|{ui.label(date(i));});cell(ui,155.,|ui|{ui.label(history[i].map(gold).unwrap_or("Sans relevé".into()));});cell(ui,150.,|ui|{ui.label(quantities[i].map(|v|v.to_string()).unwrap_or("—".into()));});small(ui,"Démonstration");});}});
                    }else{
                        ui.add_space(5.);ui.horizontal(|ui|{ui.label(RichText::new("Prix unitaire minimal").strong().size(14.));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{small(ui,"●  Minimum observé");});});
                        let chart_h=if height<700.{155.}else{245.};self.price_chart(ui,&item,chart_h);
                        ui.horizontal(|ui|{ui.label(RichText::new("Quantité proposée").strong().size(14.));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{small(ui,"Offre présente · pas des ventes");});});self.supply_chart(ui,&item,if height<700.{62.}else{112.});
                    }
                });
            });
        });
    }
    fn metric(
        &self,
        ui: &mut egui::Ui,
        width: f32,
        label: &str,
        value: &str,
        note: &str,
        color: Color32,
    ) {
        egui::Frame::new()
            .fill(SURFACE2)
            .corner_radius(7)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.set_width((width - 24.).max(100.));
                    ui.spacing_mut().item_spacing.y = 3.;
                    small(ui, label);
                    ui.label(RichText::new(value).size(24.).strong().color(color));
                    small(ui, note);
                });
            });
    }
    fn price_chart(&self, ui: &mut egui::Ui, item: &Item, height: f32) {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
        let p = ui.painter_at(rect);
        let plot = rect.shrink2(egui::vec2(0., 8.));
        let plot = Rect::from_min_max(
            plot.min + egui::vec2(55., 6.),
            plot.max - egui::vec2(12., 24.),
        );
        let h = history(item);
        let start = 30 - self.period;
        let numbers: Vec<_> = h.iter().skip(start).flatten().copied().collect();
        let low = numbers.iter().copied().fold(f64::INFINITY, f64::min);
        let high = numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let span = (high - low).max(100.);
        let lo = (low - span * 0.3).max(0.);
        let hi = high + span * 0.3;
        let (unit, divisor) = if hi < 10000. {
            ("pa", 100.)
        } else {
            ("po", 10000.)
        };
        let point = |i: usize, v: f64| {
            egui::pos2(
                plot.left() + (i - start) as f32 / (self.period - 1) as f32 * plot.width(),
                plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height(),
            )
        };
        for tick in 0..4 {
            let value = lo + (hi - lo) * (tick as f64) / 3.;
            let y = point(start, value).y;
            p.line_segment(
                [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
                Stroke::new(1.0_f32, BORDER),
            );
            p.text(
                egui::pos2(plot.left() - 9., y),
                egui::Align2::RIGHT_CENTER,
                format!("{:.2}", value / divisor).replace('.', ","),
                FontId::proportional(12.),
                MUTED,
            );
        }
        p.text(
            egui::pos2(rect.left(), rect.top() + 1.),
            egui::Align2::LEFT_TOP,
            unit,
            FontId::proportional(11.),
            MUTED,
        );
        for tick in 0..5 {
            let i = start + (self.period - 1) * tick / 4;
            let x = point(i, lo).x;
            p.text(
                egui::pos2(x, plot.bottom() + 13.),
                if tick == 0 {
                    egui::Align2::LEFT_CENTER
                } else if tick == 4 {
                    egui::Align2::RIGHT_CENTER
                } else {
                    egui::Align2::CENTER_CENTER
                },
                date(i),
                FontId::proportional(12.),
                MUTED,
            );
        }
        let mut previous = None;
        for i in start..30 {
            if let Some(v) = h[i] {
                let next = point(i, v);
                if let Some(prev) = previous {
                    p.line_segment([prev, next], Stroke::new(2.5_f32, GOLD));
                }
                p.circle_filled(next, 2.5, GOLD);
                previous = Some(next);
            } else {
                previous = None;
            }
        }
        if start <= 10 {
            let x = point(10, lo).x;
            let x2 = point(11, lo).x;
            p.rect_filled(
                Rect::from_min_max(egui::pos2(x, plot.top()), egui::pos2(x2, plot.bottom())),
                0.,
                MUTED.gamma_multiply(0.07),
            );
        }
        if let Some(pos) = response.hover_pos() {
            if plot.contains(pos) {
                let i = start
                    + (((pos.x - plot.left()) / plot.width() * (self.period - 1) as f32).round()
                        as usize)
                        .min(self.period - 1);
                let x = point(i, lo).x;
                p.line_segment(
                    [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
                    Stroke::new(1.0_f32, MUTED),
                );
                if let Some(v) = h[i] {
                    p.circle_filled(point(i, v), 4.5, GOLD);
                }
                response.on_hover_text(format!(
                    "{} · {}\nSource : données fictives",
                    date(i),
                    h[i].map(gold).unwrap_or("Aucun relevé".into())
                ));
            }
        }
    }
    fn supply_chart(&self, ui: &mut egui::Ui, item: &Item, height: f32) {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
        let p = ui.painter_at(rect);
        let plot = Rect::from_min_max(
            rect.min + egui::vec2(55., 4.),
            rect.max - egui::vec2(12., 20.),
        );
        let quantities = supply(item);
        let start = 30 - self.period;
        let max = quantities
            .iter()
            .skip(start)
            .flatten()
            .copied()
            .max()
            .unwrap_or(1) as f32;
        p.line_segment(
            [plot.left_bottom(), plot.right_bottom()],
            Stroke::new(1.0_f32, BORDER),
        );
        p.text(
            egui::pos2(plot.left() - 9., plot.top()),
            egui::Align2::RIGHT_TOP,
            format!("{}", max as u32),
            FontId::proportional(11.),
            MUTED,
        );
        p.text(
            egui::pos2(plot.left() - 9., plot.bottom()),
            egui::Align2::RIGHT_BOTTOM,
            "0",
            FontId::proportional(11.),
            MUTED,
        );
        let step = plot.width() / self.period as f32;
        for i in start..30 {
            if let Some(v) = quantities[i] {
                let x = plot.left() + (i - start) as f32 * step;
                let bar = Rect::from_min_max(
                    egui::pos2(
                        x + step * 0.18,
                        plot.bottom() - v as f32 / max * plot.height(),
                    ),
                    egui::pos2(x + step * 0.82, plot.bottom()),
                );
                p.rect_filled(bar, 2., MINT.gamma_multiply(0.65));
            }
        }
        if let Some(pos) = response.hover_pos() {
            if plot.contains(pos) {
                let i = start + (((pos.x - plot.left()) / step) as usize).min(self.period - 1);
                response.on_hover_text(format!(
                    "{} · {}\nQuantité proposée, jamais un volume vendu.",
                    date(i),
                    quantities[i]
                        .map(|v| format!("{v} unités"))
                        .unwrap_or("Aucun relevé".into())
                ));
            }
        }
    }
    fn shopping(&mut self, ui: &mut egui::Ui) {
        self.heading(
            ui,
            "Les besoins sont regroupés avant de déduire vos stocks disponibles.",
        );
        let width = ui.available_width();
        let side = 300.;
        let main = width - side - 16.;
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(main, height),
                Layout::top_down(Align::Min),
                |ui| {
                    block().show(ui, |ui| {
                        ui.set_width(main - 34.);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Fabrications prévues").size(18.).strong());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                small(ui, format!("{} recettes", self.plans.len()));
                            });
                        });
                        let mut remove = None;
                        for (id, count) in &mut self.plans {
                            ui.push_id(*id, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(count).range(1..=999).suffix(" ×"));
                                    ui.label(&self.recipes[*id].name);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(egui::Button::new("Retirer").frame(false))
                                            .clicked()
                                        {
                                            remove = Some(*id);
                                        }
                                    });
                                });
                            });
                        }
                        if let Some(id) = remove {
                            self.plans.remove(&id);
                        }
                        if self.plans.is_empty() {
                            ui.label("Ajoutez une recette depuis Artisanat.");
                        }
                    });
                    ui.add_space(4.);
                    let rows = needs(&self.plans, &self.recipes, &self.items);
                    block().show(ui, |ui| {
                        ui.set_width(main - 34.);
                        ui.label(RichText::new("Composants à rassembler").size(18.).strong());
                        ui.add_space(4.);
                        let col_name = (ui.available_width() - 400.).max(145.);
                        ui.horizontal(|ui| {
                            cell(ui, col_name, |ui| {
                                small(ui, "COMPOSANT");
                            });
                            for label in ["BESOIN", "EN SACS", "MANQUE", "PRIX / U.", "ACHAT"] {
                                cell(ui, 65., |ui| {
                                    small(ui, label);
                                });
                            }
                        });
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("shopping-rows")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .max_height(
                                (ui.clip_rect().bottom() - ui.cursor().top() - 45.).max(80.),
                            )
                            .show(ui, |ui| {
                                for r in &rows {
                                    ui.horizontal(|ui| {
                                        cell(ui, col_name, |ui| {
                                            ui.label(
                                                RichText::new(self.items[r.item].name).size(14.),
                                            );
                                        });
                                        for (n, color) in [
                                            (r.required, TEXT),
                                            (r.stock, MUTED),
                                            (r.missing, if r.missing > 0 { GOLD } else { MINT }),
                                        ] {
                                            cell(ui, 65., |ui| {
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(n.to_string())
                                                                .color(color),
                                                        );
                                                    },
                                                );
                                            });
                                        }
                                        cell(ui, 65., |ui| {
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(
                                                            r.unit
                                                                .map(|v| {
                                                                    format!(
                                                                        "{:.2}",
                                                                        v as f64 / 10000.
                                                                    )
                                                                    .replace('.', ",")
                                                                })
                                                                .unwrap_or("?".into()),
                                                        )
                                                        .size(13.),
                                                    );
                                                },
                                            );
                                        });
                                        cell(ui, 65., |ui| {
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(if r.missing == 0 {
                                                            "—".into()
                                                        } else {
                                                            r.unit
                                                                .map(|v| {
                                                                    format!(
                                                                        "{:.2}",
                                                                        (v * r.missing) as f64
                                                                            / 10000.
                                                                    )
                                                                    .replace('.', ",")
                                                                })
                                                                .unwrap_or("?".into())
                                                        })
                                                        .size(13.)
                                                        .color(
                                                            if r.unit.is_none() && r.missing > 0 {
                                                                GOLD
                                                            } else {
                                                                TEXT
                                                            },
                                                        ),
                                                    );
                                                },
                                            );
                                        });
                                    });
                                    ui.separator();
                                }
                            });
                        small(
                            ui,
                            "Prix et achats en pièces d’or · « ? » signifie qu’un prix manque.",
                        );
                    });
                },
            );
            ui.add_space(6.);
            ui.allocate_ui_with_layout(
                egui::vec2(side, height),
                Layout::top_down(Align::Min),
                |ui| {
                    let rows = needs(&self.plans, &self.recipes, &self.items);
                    let (cash, unknown) = totals(&rows, true);
                    let (value, _) = totals(&rows, false);
                    block().show(ui, |ui| {
                        ui.set_width(side - 34.);
                        small(ui, "BUDGET DES ACHATS");
                        ui.label(RichText::new(money(cash)).size(29.).color(GOLD));
                        if unknown > 0 {
                            pill(ui, &format!("+ {unknown} prix à compléter"), GOLD);
                        } else {
                            pill(ui, "Tous les prix sont connus", MINT);
                        }
                        ui.add_space(10.);
                        ui.separator();
                        ui.label(format!("{} composants différents", rows.len()));
                        ui.label(format!(
                            "{} lignes à acheter",
                            rows.iter().filter(|r| r.missing > 0).count()
                        ));
                        small(ui, format!("Valeur connue des matières : {}", money(value)));
                        ui.add_space(12.);
                        if ui
                            .add_sized(
                                [ui.available_width(), 38.],
                                egui::Button::new(
                                    RichText::new("Copier la liste de courses")
                                        .color(NAV)
                                        .strong(),
                                )
                                .fill(GOLD),
                            )
                            .clicked()
                        {
                            let text = rows
                                .iter()
                                .filter(|r| r.missing > 0)
                                .map(|r| format!("{} × {}", r.missing, self.items[r.item].name))
                                .collect::<Vec<_>>()
                                .join("\n");
                            ui.ctx()
                                .copy_text(format!("Liste de démonstration La Taverne\n{text}"));
                            self.status = "Liste de démonstration copiée.".into();
                        }
                        if ui
                            .add_sized(
                                [ui.available_width(), 34.],
                                egui::Button::new("Compléter les prix"),
                            )
                            .clicked()
                        {
                            self.page = Page::Market;
                            self.selected_item = 11;
                        }
                        ui.add_space(12.);
                        small(ui, "Stocks privés de Groki, Lunéa et Elyan.");
                        small(ui, "Sacs uniquement · pas de banque ni courrier.");
                        small(
                            ui,
                            "Les dépenses sont estimées. Vérifiez les lots et les prix en jeu.",
                        );
                    });
                },
            );
        });
    }
    fn favorites(&mut self, ui: &mut egui::Ui) {
        self.heading(
            ui,
            "Vos recettes récurrentes et vos objets suivis, réunis sans mélanger les données.",
        );
        let width = (ui.available_width() - 18.) / 2.;
        ui.horizontal_top(|ui| {
            block().show(ui, |ui| {
                ui.set_width(width - 34.);
                ui.label(RichText::new("Recettes favorites").size(20.));
                small(
                    ui,
                    format!(
                        "{} recettes enregistrées dans cette session",
                        self.recipe_favorites.len()
                    ),
                );
                ui.add_space(8.);
                let favs: Vec<_> = self.recipe_favorites.iter().copied().collect();
                for id in favs {
                    let recipe = &self.recipes[id];
                    ui.horizontal(|ui| {
                        icon(ui, "R", 38., MINT);
                        ui.vertical(|ui| {
                            ui.label(&recipe.name);
                            small(ui, format!("{} · {}", recipe.profession, recipe.owner));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Ouvrir").clicked() {
                                self.selected_recipe = id;
                                self.page = Page::Craft;
                            }
                        });
                    });
                    ui.separator();
                }
                if self.recipe_favorites.is_empty() {
                    ui.label("Cliquez sur une étoile dans Artisanat.");
                }
            });
            block().show(ui, |ui| {
                ui.set_width(width - 34.);
                ui.label(RichText::new("Objets suivis à l’AH").size(20.));
                small(
                    ui,
                    format!("{} objets · relevés fictifs", self.item_favorites.len()),
                );
                ui.add_space(8.);
                let favs: Vec<_> = self.item_favorites.iter().copied().collect();
                for id in favs {
                    let item = &self.items[id];
                    ui.horizontal(|ui| {
                        icon(ui, item.mark, 38., GOLD);
                        ui.vertical(|ui| {
                            ui.label(item.name);
                            small(
                                ui,
                                item.copper
                                    .map(|p| format!("Dernier minimum : {}", gold(p as f64)))
                                    .unwrap_or("Prix à compléter".into()),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Historique").clicked() {
                                self.selected_item = id;
                                self.page = Page::Market;
                            }
                        });
                    });
                    ui.separator();
                }
                if self.item_favorites.is_empty() {
                    ui.label("Utilisez Suivre sur une fiche de marché.");
                }
            });
        });
        ui.add_space(18.);
        small(ui,"Les favoris sont modifiables pendant cette présentation. Aucun compte ni préférence réelle n’est modifié.");
    }
    fn data_page(&mut self, ui: &mut egui::Ui) {
        self.heading(
            ui,
            "Savoir d’où vient un prix, ce qu’il couvre et quand il a été relevé.",
        );
        let width = (ui.available_width() - 28.) / 3.;
        ui.horizontal_top(|ui|{
            for(title,tag,desc,detail,color)in[
                ("Relevés de l’addon","DONNÉES PERSONNELLES","Recettes apprises et stocks des sacs.","L’addon relève les informations visibles en jeu. Banque et courrier exclus.",MINT),
                ("API Blizzard Forever","CONNEXION À PRÉVOIR","Instantanés des enchères publiques.","Marché exact, règles et maisons d’enchères à vérifier avant de fusionner les prix.",GOLD),
                ("AHledger","CONNEXION À PRÉVOIR","Des séries de prix pour démarrer.","Couverture du marché, attribution et durée de cache à respecter avant connexion.",GOLD),
            ]{block().show(ui,|ui|{ui.set_width(width-34.);small(ui,tag);ui.label(RichText::new(title).size(20.).strong());ui.add_space(5.);ui.label(desc);ui.add_space(12.);pill(ui,"Simulation uniquement",color);ui.add_space(8.);small(ui,detail);});}
        });
        ui.add_space(18.);
        block().show(ui,|ui|{ui.set_width(ui.available_width());ui.label(RichText::new("Des indicateurs explicites").size(20.));ui.add_space(5.);
            egui::Grid::new("quality-guide").num_columns(2).spacing([24.,16.]).show(ui,|ui|{
                pill(ui,"Récent",MINT);ui.label("Date et source visibles sur chaque relevé ; cadence dépendante du fournisseur.");ui.end_row();
                pill(ui,"Ancien",GOLD);ui.label("Un prix conservé peut servir de repère, mais n’est pas présenté comme actuel.");ui.end_row();
                pill(ui,"Incomplet",GOLD);ui.label("Composants ou prix manquants : afficher le sous-total connu et ce qui manque.");ui.end_row();
                pill(ui,"Sans données",MUTED);ui.label("Aucune courbe fabriquée à partir d’un relevé unique ou d’une période absente.");ui.end_row();
            });
        });
        ui.add_space(16.);
        ui.horizontal(|ui|{ui.vertical(|ui|{ui.label(RichText::new("Vos inventaires restent privés").color(MINT).strong());small(ui,"La consultation des prix publics n’exige pas d’envoyer les sacs des personnages.");});ui.with_layout(Layout::right_to_left(Align::Center),|ui|{pill(ui,"AUCUN SERVICE CONNECTÉ",MUTED);});});
    }
    fn render_before(&mut self, ctx: &egui::Context) {
        let Some(render) = &mut self.render else {
            return;
        };
        ctx.input_mut(|input| input.pointer = Default::default());
        let shots = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| {
                    if let egui::Event::Screenshot { image, .. } = e {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        });
        let names = [
            "01-artisanat.png",
            "02-ah.png",
            "03-courses.png",
            "04-favoris.png",
            "05-donnees.png",
        ];
        for image in shots {
            if !render.waiting || render.phase >= 5 {
                continue;
            }
            let name = names[render.phase];
            let pixels: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            match image::save_buffer(
                render.directory.join(name),
                &pixels,
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            ) {
                Ok(()) => render.files.push(
                    serde_json::json!({"file":name,"width":image.width(),"height":image.height()}),
                ),
                Err(e) => {
                    let _ = std::fs::write(render.directory.join("ERROR.txt"), e.to_string());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
            render.phase += 1;
            render.frames = 0;
            render.waiting = false;
        }
        if render.phase >= 5 {
            let _=std::fs::write(render.directory.join("render-report.json"),serde_json::to_vec_pretty(&serde_json::json!({"screens":render.files,"synthetic_data":true,"network":false,"audio":false,"source":"native egui application framebuffer"})).unwrap());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.page = [
            Page::Craft,
            Page::Market,
            Page::Shopping,
            Page::Favorites,
            Page::Data,
        ][render.phase];
        render.frames += 1;
        if render.frames > 200 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
impl eframe::App for Mockup {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.render_before(ctx);
        self.sidebar(ctx);
        self.header(ctx);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(24, 18)),
            )
            .show(ctx, |ui| match self.page {
                Page::Craft => self.craft(ui),
                Page::Market => self.market(ui),
                Page::Shopping => self.shopping(ui),
                Page::Favorites => self.favorites(ui),
                Page::Data => self.data_page(ui),
            });
        if let Some(r) = &mut self.render {
            if r.phase < 5 && r.frames >= 20 && !r.waiting {
                r.waiting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
                    r.phase,
                )));
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(25));
        }
    }
}
