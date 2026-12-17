//! Private local craft planning; no auction operations or inventory uploads.
use crate::{
    addon::{Price, Reagent, Recipe, Snapshot},
    market::{MarketPanel, MarketView},
    model::{self, AppData},
};
use crate::group_sync::GroupRow;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[path = "workshop_cache.rs"]
mod cache;
#[path = "workshop_ui.rs"]
mod presentation;
use cache::*;

#[derive(Clone, Serialize, Deserialize)]
struct Plan {
    key: String,
    recipe: Recipe,
    crafts: u32,
}
/// Additive schema: existing atelier.json files do not need migration.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    plans: Vec<Plan>,
    favorites: BTreeSet<String>,
    prices: Vec<Price>,
    market: String,
    /// Last AHledger market chosen explicitly by the user (an id, never provider prices).
    web_market: String,
    web_mode: bool,
}
impl Saved {
    fn valid(&self) -> bool {
        self.plans.len() <= 100
            && self.favorites.len() <= 1000
            && self.prices.len() <= 400
            && self.market.chars().count() <= 330
            && self.web_market.len() <= 100
            && self
                .favorites
                .iter()
                .all(|key| !key.is_empty() && key.len() < 300)
            && self.plans.iter().all(|p| {
                (1..=999).contains(&p.crafts)
                    && !p.key.is_empty()
                    && p.key.len() < 300
                    && p.recipe.name.chars().count() <= 300
                    && p.recipe.profession.chars().count() <= 160
                    && p.recipe.reagents.len() <= 40
                    && (!p.recipe.complete || !p.recipe.reagents.is_empty())
                    && p.recipe.output_min <= 10000
                    && p.recipe.output_max <= 10000
                    && p.recipe.output_min <= p.recipe.output_max
                    && p.recipe.reagents.iter().all(|r| {
                        (1..=100000).contains(&r.quantity)
                            && r.id > 0
                            && r.id < 1_000_000_000
                            && r.name.chars().count() <= 300
                    })
            })
            && (crate::addon::Economy {
                prices: self.prices.clone(),
                recipes: vec![],
            })
            .validate()
    }
}
pub struct Workshop {
    saved: Saved,
    pub tab: u8,
    selected: String,
    query: String,
    favorite_query: String,
    profession: String,
    owner: String,
    favorites_only: bool,
    compact: bool,
    cost_order: bool,
    crafts: u32,
    old_stock: bool,
    old_prices: bool,
    status: String,
    fee: u32,
    price_id: u64,
    price_gold: u64,
    price_silver: u64,
    price_copper: u64,
    manual_open: bool,
    loaded: bool,
    writable: bool,
    snapshot_revision: u64,
    /// Recipes published by friends in the group memory, and their revision.
    group_rows: Arc<Vec<GroupRow>>,
    group_revision: u64,
    manual_revision: u64,
    favorite_revision: u64,
    plan_revision: u64,
    ingested_revision: Option<(u64, u64)>,
    catalog: CatalogCache,
    valuation: ValuationCache,
    filter_stamp: Option<FilterStamp>,
    filtered: Arc<Vec<usize>>,
    plan_stamp: Option<(u64, u64)>,
    plan_needs: Arc<Vec<Need>>,
    selected_stamp: Option<(String, u32, u64, u64)>,
    selected_needs: Arc<Vec<Need>>,
    market_panel: MarketPanel,
}
impl Default for Workshop {
    fn default() -> Self {
        Self {
            saved: Saved::default(),
            tab: 0,
            selected: String::new(),
            query: String::new(),
            favorite_query: String::new(),
            profession: String::new(),
            owner: String::new(),
            favorites_only: false,
            compact: true,
            cost_order: false,
            crafts: 1,
            old_stock: false,
            old_prices: false,
            status: String::new(),
            fee: 5,
            price_id: 0,
            price_gold: 0,
            price_silver: 0,
            price_copper: 0,
            manual_open: false,
            loaded: false,
            writable: true,
            snapshot_revision: 0,
            group_rows: Default::default(),
            group_revision: 0,
            manual_revision: 0,
            favorite_revision: 0,
            plan_revision: 0,
            ingested_revision: None,
            catalog: CatalogCache::default(),
            valuation: ValuationCache::default(),
            filter_stamp: None,
            filtered: Arc::default(),
            plan_stamp: None,
            plan_needs: Arc::default(),
            selected_stamp: None,
            selected_needs: Arc::default(),
            market_panel: MarketPanel::default(),
        }
    }
}
#[derive(Clone)]
pub struct Need {
    pub id: u64,
    pub name: String,
    pub required: u64,
    pub stock: u64,
    pub missing: u64,
    pub price: Option<u64>,
    quote: Option<String>,
}
pub fn money(copper: u128) -> String {
    let (gold, silver, copper) = (copper / 10000, copper / 100 % 100, copper % 100);
    let mut parts = Vec::with_capacity(3);
    if gold > 0 {
        parts.push(format!("{gold} po"));
    }
    if silver > 0 {
        parts.push(format!("{silver} pa"));
    }
    if copper > 0 || parts.is_empty() {
        parts.push(format!("{copper} pc"));
    }
    parts.join(" ")
}
pub fn market(s: &Snapshot) -> String {
    format!("{} / {}", s.realm, s.faction)
}
fn age(at: i64) -> String {
    let minutes = chrono::Utc::now().timestamp().saturating_sub(at).max(0) / 60;
    if minutes < 60 {
        format!("{minutes} min")
    } else if minutes < 1440 {
        format!("{} h", minutes / 60)
    } else {
        format!("{} j", minutes / 1440)
    }
}
pub fn needs(
    recipes: impl Iterator<Item = (Recipe, u32)>,
    stock: &BTreeMap<u64, u64>,
    prices: &BTreeMap<u64, Price>,
) -> Vec<Need> {
    let mut totals: BTreeMap<u64, (String, u64)> = BTreeMap::new();
    for (recipe, count) in recipes {
        for reagent in recipe.reagents {
            let row = totals.entry(reagent.id).or_insert((reagent.name, 0));
            row.1 = row.1.saturating_add(reagent.quantity as u64 * count as u64);
        }
    }
    totals
        .into_iter()
        .map(|(id, (name, required))| {
            let stock = *stock.get(&id).unwrap_or(&0);
            let quote = prices.get(&id).filter(|p| p.copper > 0);
            Need {
                id,
                name,
                required,
                stock,
                missing: required.saturating_sub(stock),
                price: quote.map(|p| p.copper),
                quote: quote.map(|p| {
                    format!(
                        "{} · {} · relevé il y a {}",
                        p.source,
                        p.market,
                        age(p.captured_at)
                    )
                }),
            }
        })
        .collect()
}
fn api_recipe(v: &serde_json::Value) -> Recipe {
    let v = v.get("data").unwrap_or(v);
    let mut r = Recipe {
        id: v["id"].as_u64().unwrap_or(0),
        name: v["name"].as_str().unwrap_or("Recette").into(),
        item_id: v["item"]["id"]
            .as_u64()
            .filter(|id| *id < 1_000_000_000)
            .unwrap_or(0),
        ..Default::default()
    };
    let minimum = v["quantity"]["value"]
        .as_u64()
        .or(v["quantity"]["minimum"].as_u64());
    let maximum = v["quantity"]["value"]
        .as_u64()
        .or(v["quantity"]["maximum"].as_u64())
        .or(minimum);
    if let (Some(min), Some(max)) = (minimum, maximum) {
        if min > 0 && max >= min && max <= 10000 {
            r.output_min = min as u32;
            r.output_max = max as u32;
        }
    }
    if let Some(items) = v["reagents"].as_array() {
        r.complete = !items.is_empty() && items.len() <= 40;
        for item in items.iter().take(40) {
            match (
                item["id"]
                    .as_u64()
                    .filter(|id| *id > 0 && *id < 1_000_000_000),
                item["quantity"].as_u64().filter(|q| *q > 0 && *q <= 100000),
            ) {
                (Some(id), Some(q)) => r.reagents.push(Reagent {
                    id,
                    name: item["name"].as_str().unwrap_or("Composant").into(),
                    quantity: q as u32,
                }),
                _ => r.complete = false,
            }
        }
    }
    r
}
impl Workshop {
    pub fn set_snapshots_revision(&mut self, revision: u64) {
        self.snapshot_revision = revision;
    }
    pub fn manual_prices(&self) -> &[Price] {
        &self.saved.prices
    }
    pub fn selected_market(&self) -> &str {
        &self.saved.market
    }
    pub fn observe_sources(&mut self, snapshots: &[Snapshot], revision: u64) {
        self.load();
        self.set_snapshots_revision(revision);
        self.market_panel.poll();
        let stamp = (self.snapshot_revision, self.manual_revision);
        if self.ingested_revision != Some(stamp) {
            self.market_panel.ingest(snapshots, &self.saved.prices);
            self.ingested_revision = Some(stamp);
        }
    }
    pub fn observe_group(&mut self, rows: Arc<Vec<GroupRow>>, revision: u64) {
        if self.group_revision != revision {
            self.group_rows = rows;
            self.group_revision = revision;
        }
    }
    pub fn select_api(&mut self, id: u64) {
        self.selected = format!("api:{id}");
        self.tab = 0;
    }
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.market_panel.shutdown()
    }
    /// Read-only diagnostics for the isolated fixture renderer.
    pub fn qa_state(&mut self) -> serde_json::Value {
        self.refresh_plan_needs();
        let rows = &self.plan_needs;
        serde_json::json!({"catalogue_len":self.catalog.entries.len(),"filtered_len":self.filtered.len(),"catalogue_generation":self.catalog.revision,
            "plans_len":self.saved.plans.len(),"favorites_len":self.saved.favorites.len(),"writable":self.writable,"stock_known":self.valuation.included_sources>0,
            "needs":rows.iter().map(|r|serde_json::json!({"id":r.id,"required":r.required,"stock":r.stock,"missing":r.missing,"price":r.price})).collect::<Vec<_>>(),
            "material_value_known":rows.iter().filter_map(|r|r.price.map(|p|r.required as u128*p as u128)).sum::<u128>().min(u64::MAX as u128) as u64,
            "purchase_value_known":rows.iter().filter_map(|r|r.price.map(|p|r.missing as u128*p as u128)).sum::<u128>().min(u64::MAX as u128) as u64})
    }
    pub fn qa_search(&mut self, query: &str) {
        self.query = query.into();
    }
    pub fn preview(&mut self, tab: u8) {
        self.loaded = true;
        self.writable = false;
        self.tab = tab;
        self.market_panel.set_preview(true);
        if tab == 2 {
            self.market_panel.select_local_item(456);
        }
        self.saved.market = "Royaume / Horde".into();
        self.selected = "api:1850".into();
        if tab == 4 {
            self.saved.favorites.insert("api:1850".into());
        }
        self.crafts = 4;
        self.saved.plans = vec![Plan {
            key: "demo".into(),
            crafts: 3,
            recipe: Recipe {
                id: 1,
                name: "Bague de cuivre".into(),
                complete: true,
                reagents: vec![
                    Reagent {
                        id: 456,
                        name: "Étoffe".into(),
                        quantity: 4,
                    },
                    Reagent {
                        id: 999,
                        name: "Pierre fine".into(),
                        quantity: 1,
                    },
                ],
                ..Default::default()
            },
        }];
        self.plan_revision = self.plan_revision.wrapping_add(1);
    }
    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let path = model::data_dir().join("atelier.json");
        if !path.exists() {
            return;
        }
        let result = std::fs::metadata(&path)
            .map_err(|e| e.to_string())
            .and_then(|meta| {
                if meta.len() > 2_000_000 {
                    Err("Fichier trop volumineux".into())
                } else {
                    std::fs::read(&path).map_err(|e| e.to_string())
                }
            })
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).map_err(|e| e.to_string()));
        match result {
            Ok(saved) if saved.valid() => {
                self.saved = saved;
                self.market_panel
                    .restore_web_choice(&self.saved.web_market, self.saved.web_mode);
            }
            _ => {
                self.writable = false;
                self.status="Le panier sauvegardé est illisible. Le fichier est conservé ; vos modifications restent dans cette session.".into();
            }
        }
    }
    /// Draws the market panel and remembers the provider market the user chose there.
    fn market_ui(&mut self, ui: &mut egui::Ui) {
        self.market_panel.ui(ui, &self.saved.market);
        let (market, web_mode) = self.market_panel.web_choice();
        if market != self.saved.web_market || web_mode != self.saved.web_mode {
            self.saved.web_market = market.to_owned();
            self.saved.web_mode = web_mode;
            self.save();
        }
    }
    fn save(&mut self) {
        if self.writable {
            if let Err(error) =
                model::write_json(&model::data_dir().join("atelier.json"), &self.saved)
            {
                self.status = format!("Enregistrement impossible : {error}");
            }
        }
    }
    fn toggle_favorite(&mut self, key: &str) {
        if !self.saved.favorites.remove(key) && self.saved.favorites.len() < 1000 {
            self.saved.favorites.insert(key.into());
        }
        self.favorite_revision = self.favorite_revision.wrapping_add(1);
        self.save();
    }
    fn plans_changed(&mut self) {
        self.plan_revision = self.plan_revision.wrapping_add(1);
        self.save();
    }
    fn prices_changed(&mut self) {
        self.manual_revision = self.manual_revision.wrapping_add(1);
        self.catalog.signature = None;
        self.save();
    }
    fn add_plan(&mut self, entry: &Entry) {
        if let Some(plan) = self.saved.plans.iter_mut().find(|p| p.key == entry.key) {
            plan.crafts = plan.crafts.saturating_add(self.crafts).min(999);
            plan.recipe = entry.recipe.clone();
        } else if self.saved.plans.len() < 100 {
            self.saved.plans.push(Plan {
                key: entry.key.clone(),
                recipe: entry.recipe.clone(),
                crafts: self.crafts,
            });
        }
        self.plans_changed();
        self.status = "Recette ajoutée aux courses.".into();
    }
    fn prepare(&mut self, data: &AppData, snapshots: &[Snapshot]) {
        self.observe_sources(snapshots, self.snapshot_revision);
        if self.saved.market.is_empty() {
            self.saved.market = snapshots
                .iter()
                .map(market)
                .chain(self.saved.prices.iter().map(|p| p.market.clone()))
                .min()
                .unwrap_or_default();
        }
        self.catalog.refresh(
            source_signature(data, self.snapshot_revision)
                ^ self.group_revision.wrapping_mul(0x9e37_79b9_7f4a_7c15),
            &self.saved.market,
            data,
            snapshots,
            &self.saved.prices,
            &self.group_rows,
        );
        self.valuation.refresh(
            self.snapshot_revision,
            self.manual_revision,
            &self.saved.market,
            self.old_stock,
            self.old_prices,
            snapshots,
            &self.saved.prices,
            chrono::Utc::now().timestamp(),
        );
        let stamp = FilterStamp {
            catalogue: self.catalog.revision,
            valuation: if self.cost_order {
                self.valuation.revision
            } else {
                0
            },
            favorites: self.favorite_revision,
            query: self.query.clone(),
            owner: self.owner.clone(),
            profession: self.profession.clone(),
            only_favorites: self.favorites_only,
            cost_order: self.cost_order,
        };
        if self.filter_stamp.as_ref() != Some(&stamp) {
            self.filtered = Arc::new(filtered_entries(
                &self.catalog.entries,
                &stamp,
                &self.saved.favorites,
                &self.valuation.prices,
            ));
            self.filter_stamp = Some(stamp);
        }
        if self.selected.is_empty() {
            if let Some(index) = self.filtered.first() {
                self.selected = self.catalog.entries[*index].key.clone();
            }
        }
    }
    fn refresh_plan_needs(&mut self) {
        let stamp = (self.plan_revision, self.valuation.revision);
        if self.plan_stamp != Some(stamp) {
            self.plan_needs = Arc::new(needs(
                self.saved
                    .plans
                    .iter()
                    .map(|p| (p.recipe.clone(), p.crafts)),
                &self.valuation.stock,
                &self.valuation.prices,
            ));
            self.plan_stamp = Some(stamp);
        }
    }
    fn refresh_selected_needs(&mut self, entry: &Entry) {
        let stamp = (
            entry.key.clone(),
            self.crafts,
            self.catalog.revision,
            self.valuation.revision,
        );
        if self.selected_stamp.as_ref() != Some(&stamp) {
            self.selected_needs = Arc::new(needs(
                std::iter::once((entry.recipe.clone(), self.crafts)),
                &self.valuation.stock,
                &self.valuation.prices,
            ));
            self.selected_stamp = Some(stamp);
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, data: &AppData, snapshots: &[Snapshot]) -> Option<u64> {
        self.prepare(data, snapshots);
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        let mut request = None;
        match self.tab {
            0 => request = self.artisanat_ui(ui),
            1 => self.shopping_ui(ui),
            2 => {
                self.market_panel.set_data_scope(false);
                let heading_width = (ui.available_width() - 175.).max(240.);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(heading_width, 40.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            crate::atelier_style::page_header(
                                ui,
                                crate::atelier_style::Icon::Market,
                                "Hôtel des ventes",
                                "Les cours du marché, au fil de vos observations.",
                            );
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Saisir un prix local").clicked() {
                            self.manual_open = true;
                        }
                    });
                });
                self.market_ui(ui);
            }
            4 => self.favorites_ui(ui),
            5 => self.sources_ui(ui),
            _ => {
                ui.label("Chargez les métiers de vos artisans pour compléter le catalogue.");
            }
        }
        self.manual_price_window(ui.ctx());
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_local_market_remains_selectable_after_source_removal() {
        let live = vec!["Beta / Horde".to_string()];
        let history = vec![
            "Alpha / Horde".to_string(),
            "Alpha / Alliance".to_string(),
            "Beta / Horde".to_string(),
        ];
        let choices = local_market_choices(&live, &history);
        assert_eq!(
            choices,
            vec!["Alpha / Alliance", "Alpha / Horde", "Beta / Horde"]
        );
        assert_eq!(local_market_choices(&[], &history), choices);
    }
    fn recipe(quantity: u32) -> Recipe {
        Recipe {
            complete: true,
            reagents: vec![Reagent {
                id: 1,
                name: "Étoffe".into(),
                quantity,
            }],
            ..Default::default()
        }
    }
    fn quote(copper: u64) -> Price {
        Price {
            id: 1,
            name: "Étoffe".into(),
            copper,
            source: "Test".into(),
            captured_at: chrono::Utc::now().timestamp(),
            market: "Alpha / Horde".into(),
        }
    }
    #[test]
    fn group_recipes_appear_with_their_owner_and_follow_the_group_revision() {
        let row = |owner: &str, id: u64| GroupRow {
            key: format!("group:abc:{owner}:{id}"),
            owner: format!("{owner} (Lunéa)"),
            recipe: Recipe {
                id,
                name: format!("Bague {id}"),
                profession: "Joaillerie".into(),
                item_id: 1000 + id,
                captured_at: 1_800_000_000,
                ..Default::default()
            },
        };
        let data = AppData::default();
        let mut cache = CatalogCache::default();
        cache.refresh(1, "", &data, &[], &[], &[]);
        assert!(cache.entries.is_empty());
        // A new group revision changes the signature and brings the friends' recipes in.
        let rows = vec![row("Mulgor", 7), row("Thrag", 7), row("Mulgor", 8)];
        cache.refresh(2, "", &data, &[], &[], &rows);
        assert_eq!(cache.entries.len(), 3);
        assert_eq!(cache.owners, ["Mulgor (Lunéa)", "Thrag (Lunéa)"]);
        assert_eq!(cache.professions, ["Joaillerie"]);
        let entry = &cache.entries[cache.by_key["group:abc:Mulgor:8"]];
        assert_eq!(entry.owner_label, "Mulgor (Lunéa) · groupe");
        assert!(entry.search.contains("bague 8") && entry.search.contains("mulgor"));
        // Components are not published: the entry must not look like a complete recipe.
        assert!(!entry.recipe.complete && entry.recipe.reagents.is_empty());
        // Same signature: nothing is rebuilt.
        let revision = cache.revision;
        cache.refresh(2, "", &data, &[], &[], &[]);
        assert_eq!((cache.revision, cache.entries.len()), (revision, 3));
    }
    #[test]
    fn shopping_aggregates_before_subtracting_shared_stock() {
        let rows = needs(
            [(recipe(3), 2), (recipe(3), 1)].into_iter(),
            &BTreeMap::from([(1, 5)]),
            &BTreeMap::new(),
        );
        assert_eq!(
            (rows[0].required, rows[0].missing, rows[0].price),
            (9, 4, None)
        );
    }
    #[test]
    fn invalid_api_quantities_never_look_free() {
        let r = api_recipe(
            &serde_json::json!({"reagents":[{"id":1,"quantity":2},{"id":2}],"quantity":{"minimum":2,"maximum":4}}),
        );
        assert!(!r.complete);
        assert_eq!((r.output_min, r.output_max), (2, 4));
        let r = api_recipe(&serde_json::json!({"quantity":{"minimum":40000,"maximum":90000}}));
        assert_eq!(r.output_min, 0);
    }
    #[test]
    fn stock_surplus_and_zero_prices_are_distinct() {
        let rows = needs(
            [(recipe(2), 3)].into_iter(),
            &BTreeMap::from([(1, 20)]),
            &BTreeMap::from([(1, quote(0))]),
        );
        assert_eq!(rows[0].missing, 0);
        assert!(rows[0].price.is_none());
        assert_eq!(money(123456), "12 po 34 pa 56 pc");
        assert_eq!(money(50), "50 pc");
    }
    #[test]
    fn legacy_keys_and_orphan_favorites_are_preserved() {
        let json = serde_json::json!({"plans":[{"key":"local:Player-QA:10","recipe":recipe(3),"crafts":2},{"key":"api:10","recipe":recipe(3),"crafts":1}],"favorites":["local:Player-QA:10","api:10","api:99999"],"prices":[],"market":"Alpha / Horde"});
        let saved: Saved = serde_json::from_value(json).unwrap();
        assert!(saved.valid());
        let restored: Saved = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        assert_eq!(restored.plans.len(), 2);
        assert_eq!(restored.favorites.len(), 3);
        assert_ne!(restored.plans[0].key, restored.plans[1].key);
    }
    #[test]
    fn provider_market_choice_is_optional_and_bounded() {
        let old: Saved = serde_json::from_str(r#"{"market":"Royaume / Horde"}"#).unwrap();
        assert!(old.valid());
        assert!(old.web_market.is_empty() && !old.web_mode);
        let saved = Saved {
            web_market: "x".repeat(101),
            ..Default::default()
        };
        assert!(!saved.valid());
    }
    #[test]
    fn zero_quantity_plan_is_rejected_without_rewriting_file() {
        let saved = Saved {
            plans: vec![Plan {
                key: "api:1".into(),
                recipe: recipe(0),
                crafts: 1,
            }],
            ..Default::default()
        };
        assert!(!saved.valid());
    }
    #[test]
    fn prices_expire_without_an_import_and_markets_stay_separate() {
        let quote = quote(1250);
        let now = quote.captured_at;
        let mut cache = ValuationCache::default();
        cache.refresh(
            1,
            1,
            "Alpha / Horde",
            false,
            false,
            &[],
            &[quote.clone()],
            now,
        );
        assert_eq!(cache.prices.len(), 1);
        let rev = cache.revision;
        cache.refresh(
            1,
            1,
            "Alpha / Horde",
            false,
            false,
            &[],
            &[quote.clone()],
            now + 86401,
        );
        assert!(cache.prices.is_empty());
        assert!(cache.revision > rev);
        cache.refresh(1, 1, "Alpha / Alliance", true, true, &[], &[quote], now);
        assert!(cache.prices.is_empty());
    }
    #[test]
    fn normalized_filters_keep_recipe_namespaces_distinct() {
        let entry = |key: &str| Entry {
            key: key.into(),
            recipe: recipe(2),
            owners: vec!["Brice".into()],
            professions: vec!["Couture".into()],
            owner_label: "Brice".into(),
            profession_label: "Couture".into(),
            search: model::normalize_search("Étoffe Brice Couture 10"),
            api_id: None,
            details_loaded: true,
        };
        let entries = vec![entry("local:Player:10"), entry("api:10")];
        let stamp = FilterStamp {
            query: "etoffe 10".into(),
            owner: "Brice".into(),
            only_favorites: true,
            ..Default::default()
        };
        assert_eq!(
            filtered_entries(
                &entries,
                &stamp,
                &BTreeSet::from(["api:10".into()]),
                &BTreeMap::new()
            ),
            vec![1]
        );
    }
}
