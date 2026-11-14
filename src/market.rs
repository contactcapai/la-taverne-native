//! Native AH workspace. Local observations and licensed provider data are separate datasets.
#[path = "market_store.rs"]
mod market_store;
#[path = "market_web.rs"]
mod market_web;

use crate::addon::{Price, Snapshot};
use crate::atelier_style as look;
use eframe::egui::{self, Color32, RichText};
use market_store::{LocalPoint, StoreSnapshot, StoreWorker};
use market_web::{Cached, History, Market, Payload, Request, SeriesPoint, Table, WebWorker};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    hash::{Hash, Hasher},
    time::Duration,
};

const GOLD: Color32 = look::GOLD;
const TEAL: Color32 = look::MINT;
const MUTED: Color32 = look::MUTED;
const MAX_NAMES: usize = 50_000;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum MarketView {
    #[default]
    Prices,
    Observations,
    Sources,
}

#[derive(Clone)]
struct ItemRow {
    id: u64,
    name: String,
    search: String,
    copper: Option<u64>,
    at: Option<i64>,
}

pub struct MarketPanel {
    view: MarketView,
    preview: bool,
    store: Option<StoreWorker>,
    local: StoreSnapshot,
    local_index: BTreeMap<(String, u64), Vec<usize>>,
    historical_markets: Vec<String>,
    observation_rows: Vec<usize>,
    observations_dirty: bool,
    local_revision: u64,
    detail_key: Option<(String, u64, String, u32, u64, i64)>,
    detail_sources: Vec<String>,
    detail_latest: Option<LocalPoint>,
    detail_series: Vec<SeriesPoint>,
    detail_count: usize,
    pending: VecDeque<Vec<LocalPoint>>,
    input_hash: Option<u64>,
    names: BTreeMap<u64, String>,
    favorites: BTreeSet<u64>,
    rows: Vec<ItemRow>,
    filtered: Vec<usize>,
    rows_dirty: bool,
    filter_dirty: bool,
    query: String,
    favorites_only: bool,
    local_market: String,
    selected: Option<u64>,
    days: u32,
    local_source: String,
    web_mode: bool,
    web: Option<WebWorker>,
    markets: Option<Cached<Vec<Market>>>,
    selected_web_market: String,
    table: Option<Cached<Table>>,
    history: Option<Cached<History>>,
    in_flight: Option<Request>,
    web_status: String,
    local_status: String,
}

impl Default for MarketPanel {
    fn default() -> Self {
        Self {
            view: MarketView::Prices,
            preview: std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK").is_some(),
            store: None,
            local: StoreSnapshot::default(),
            local_index: BTreeMap::new(),
            historical_markets: vec![],
            observation_rows: vec![],
            observations_dirty: true,
            pending: VecDeque::new(),
            local_revision: 0,
            detail_key: None,
            detail_sources: vec![],
            detail_latest: None,
            detail_series: vec![],
            detail_count: 0,
            input_hash: None,
            names: BTreeMap::new(),
            favorites: BTreeSet::new(),
            rows: vec![],
            filtered: vec![],
            rows_dirty: true,
            filter_dirty: true,
            query: String::new(),
            favorites_only: false,
            local_market: String::new(),
            selected: None,
            days: 7,
            local_source: String::new(),
            web_mode: false,
            web: None,
            markets: None,
            selected_web_market: String::new(),
            table: None,
            history: None,
            in_flight: None,
            web_status: "Choisissez explicitement un marché AHledger pour consulter ses prix."
                .into(),
            local_status: String::new(),
        }
    }
}

impl MarketPanel {
    /// Configure before preview ingestion. Never enables IO in a render-check process.
    pub fn set_preview(&mut self, preview: bool) {
        self.preview = preview || std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK").is_some();
        if self.preview {
            self.store = None;
            self.web = None;
            self.pending.clear();
            self.in_flight = None;
        }
    }
    /// Called only from application shutdown, never while rendering a frame.
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.flush_pending();
        // Always flush already accepted batches, even when a newer batch is still pending.
        if let Some(store) = &mut self.store {
            store.shutdown()?;
        }
        if !self.pending.is_empty() {
            return Err(
                "Des relevés n’ont pas encore pu être confiés à l’historique local.".into(),
            );
        }
        Ok(())
    }
    fn ensure_store(&mut self) {
        if self.store.is_none() && !self.preview {
            self.store = Some(StoreWorker::new(
                crate::model::data_dir().join("market-observations-v1.json"),
            ));
        }
    }

    /// Called on an accepted addon revision, including while the workshop is closed.
    /// Provider values can never be passed through this API.
    pub fn ingest(&mut self, snapshots: &[Snapshot], manual: &[Price]) {
        self.ensure_store();
        self.poll();
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        for snapshot in snapshots {
            snapshot.guid.hash(&mut hash);
            snapshot.captured_at.hash(&mut hash);
            for p in &snapshot.economy.prices {
                hash_price(p, &mut hash);
            }
        }
        for p in manual {
            hash_price(p, &mut hash);
        }
        let fingerprint = hash.finish();
        if self.input_hash == Some(fingerprint) {
            return;
        }
        self.input_hash = Some(fingerprint);
        for snapshot in snapshots {
            for item in snapshot.bags.iter().chain(&snapshot.equipment) {
                self.remember_name(item.id, &item.name);
            }
            for recipe in &snapshot.economy.recipes {
                self.remember_name(recipe.item_id, &recipe.name);
                for reagent in &recipe.reagents {
                    self.remember_name(reagent.id, &reagent.name);
                }
            }
        }
        let mut points = Vec::new();
        for price in snapshots
            .iter()
            .flat_map(|s| &s.economy.prices)
            .chain(manual)
        {
            self.remember_name(price.id, &price.name);
            let point = LocalPoint {
                market: price.market.clone(),
                item_id: price.id,
                name: price.name.clone(),
                copper: price.copper,
                source: price.source.clone(),
                observed_at: price.captured_at,
            };
            if point.validate() {
                points.push(point);
            }
        }
        points.sort_by_key(|p| p.observed_at);
        if points.len() > market_store::MAX_POINTS {
            points.drain(..points.len() - market_store::MAX_POINTS);
        }
        if self.preview {
            // Diagnostics remain entirely in memory, even if a real profile path is inherited.
            self.local.points = points;
            self.rebuild_local_index();
        } else {
            for chunk in points.chunks(10_000) {
                self.pending.push_back(chunk.to_vec());
            }
            while self.pending.len() > 10 {
                self.pending.pop_front();
                self.local_status =
                    "Import chargé : seuls les 100 000 relevés les plus récents sont en attente."
                        .into();
            }
            self.flush_pending();
        }
        self.rows_dirty = true;
    }

    fn remember_name(&mut self, id: u64, name: &str) {
        if id > 0
            && !name.trim().is_empty()
            && (self.names.len() < MAX_NAMES || self.names.contains_key(&id))
        {
            self.names.insert(id, crate::model::clean_text(name, 300));
        }
    }

    fn flush_pending(&mut self) {
        if let Some(store) = &self.store {
            while let Some(points) = self.pending.front() {
                if !store.ingest(points.clone()) {
                    break;
                }
                self.pending.pop_front();
            }
        }
    }

    /// Lightweight tick: no filesystem reads or network work on the UI thread.
    pub fn poll(&mut self) {
        self.flush_pending();
        if let Some(snapshot) = self.store.as_ref().and_then(StoreWorker::poll) {
            self.favorites = snapshot.favorites.clone();
            self.local = snapshot;
            self.rebuild_local_index();
            self.rows_dirty = true;
        }
        while let Some(reply) = self.web.as_ref().and_then(WebWorker::poll) {
            if self.in_flight.as_ref() == Some(&reply.request) {
                self.in_flight = None;
            }
            // A response from an earlier selection cannot replace the current screen.
            let relevant = match &reply.request {
                Request::Markets => true,
                Request::Table { market } => market == &self.selected_web_market,
                Request::History { market, item, days } => {
                    market == &self.selected_web_market
                        && Some(*item) == self.selected
                        && *days == self.days
                }
            };
            if !relevant {
                continue;
            }
            match reply.result {
                Ok(cached) if cached.is_valid() => {
                    self.web_status =
                        "Données reçues. La date de relevé figure auprès de chaque prix.".into();
                    match &cached.value {
                        Payload::Markets(_) => {
                            self.markets = Some(cached.map(|p| {
                                if let Payload::Markets(v) = p {
                                    v
                                } else {
                                    unreachable!()
                                }
                            }))
                        }
                        Payload::Table(_) => {
                            self.table = Some(cached.map(|p| {
                                if let Payload::Table(v) = p {
                                    v
                                } else {
                                    unreachable!()
                                }
                            }))
                        }
                        Payload::History(_) => {
                            self.history = Some(cached.map(|p| {
                                if let Payload::History(v) = p {
                                    v
                                } else {
                                    unreachable!()
                                }
                            }))
                        }
                    }
                    self.rows_dirty = true;
                }
                Ok(_) => self.web_status = "Réponse AHledger expirée, supprimée du cache.".into(),
                Err(error) => self.web_status = error,
            }
        }
        let mut expired = false;
        if self.markets.as_ref().is_some_and(|v| !v.is_valid()) {
            self.markets = None;
            expired = true;
        }
        if self.table.as_ref().is_some_and(|v| !v.is_valid()) {
            self.table = None;
            expired = true;
            // Derived list rows contain provider prices too; purge them on the background tick.
            if self.web_mode {
                self.rows.clear();
                self.filtered.clear();
            }
        }
        if self.history.as_ref().is_some_and(|v| !v.is_valid()) {
            self.history = None;
            expired = true;
        }
        if expired {
            self.rows_dirty = true;
            self.web_status = "Le cache AHledger a expiré et a été supprimé. Actualisez pour obtenir de nouveaux relevés.".into();
        }
    }

    fn rebuild_local_index(&mut self) {
        self.observations_dirty = true;
        self.local_revision = self.local_revision.wrapping_add(1);
        self.local_index.clear();
        for (index, point) in self.local.points.iter().enumerate() {
            self.local_index
                .entry((point.market.clone(), point.item_id))
                .or_default()
                .push(index);
            if self.names.len() < MAX_NAMES || self.names.contains_key(&point.item_id) {
                self.names.insert(point.item_id, point.name.clone());
            }
        }
        for indices in self.local_index.values_mut() {
            indices.sort_by_key(|&i| self.local.points[i].observed_at);
        }
        self.historical_markets.clear();
        // BTreeMap keys are grouped by literal local market. Clone each label only once.
        for (market, _) in self.local_index.keys() {
            if self.historical_markets.last() != Some(market) {
                self.historical_markets.push(market.clone());
            }
        }
    }

    pub fn set_view(&mut self, view: MarketView) {
        self.view = view;
    }
    pub fn select_item(&mut self, item_id: u64) {
        if self.selected != Some(item_id) {
            self.history = None;
            self.local_source.clear();
        }
        self.selected = Some(item_id);
        self.view = MarketView::Prices;
    }
    pub fn select_local_item(&mut self, item_id: u64) {
        self.web_mode = false;
        self.rows_dirty = true;
        self.select_item(item_id);
    }
    pub fn watched_items(&self) -> Vec<(u64, String)> {
        self.favorites
            .iter()
            .take(market_store::MAX_FAVORITES)
            .map(|id| (*id, self.item_name(*id)))
            .collect()
    }
    /// Markets still present in the private observation history, independent of current imports.
    /// The slice is updated with the store snapshot; provider market IDs never enter this list.
    pub fn local_markets(&self) -> &[String] {
        &self.historical_markets
    }
    pub fn favorites_ui(&mut self, ui: &mut egui::Ui) -> Option<u64> {
        self.ensure_store();
        self.poll();
        let items = self.watched_items();
        if items.is_empty() {
            ui.label("Suivez un objet avec l’étoile depuis l’hôtel des ventes.");
        }
        let mut selected = None;
        egui::ScrollArea::vertical()
            .id_salt("market_favorites")
            .show_rows(ui, 36., items.len(), |ui, range| {
                for index in range {
                    let (id, name) = &items[index];
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("★")
                            .on_hover_text("Ne plus suivre")
                            .clicked()
                        {
                            self.toggle_favorite(*id);
                        }
                        if ui
                            .selectable_label(false, format!("{name}   #{id}"))
                            .clicked()
                        {
                            selected = Some(*id);
                        }
                    });
                }
            });
        selected
    }
    fn item_name(&self, id: u64) -> String {
        self.names
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("Objet #{id}"))
    }
    fn toggle_favorite(&mut self, id: u64) {
        let enabled = !self.favorites.contains(&id);
        if enabled && self.favorites.len() >= market_store::MAX_FAVORITES {
            self.local_status = "Limite de 1 000 objets suivis atteinte.".into();
            return;
        }
        if self.preview
            || self
                .store
                .as_ref()
                .is_some_and(|s| s.set_favorite(id, enabled))
        {
            if enabled {
                self.favorites.insert(id);
            } else {
                self.favorites.remove(&id);
            }
            self.filter_dirty = true;
        } else {
            self.local_status = "Enregistrement occupé ; réessayez de suivre cet objet.".into();
        }
    }

    fn request(&mut self, request: Request) {
        if self.preview {
            self.web_status = "Aperçu : les accès au réseau sont désactivés.".into();
            return;
        }
        if self.in_flight.is_some() {
            return;
        }
        if !matches!(request, Request::Markets) {
            let listed = self
                .markets
                .as_ref()
                .filter(|c| c.is_valid())
                .is_some_and(|c| c.value.iter().any(|m| m.id == self.selected_web_market));
            if !listed {
                self.web_status = "Rechargez la liste AHledger et choisissez un marché proposé par le fournisseur.".into();
                return;
            }
        }
        let worker = self.web.get_or_insert_with(WebWorker::new);
        if worker.request(request.clone()) {
            self.in_flight = Some(request);
            self.web_status = "Chargement AHledger…".into();
        } else {
            self.web_status = "Le service AHledger est occupé ; réessayez.".into();
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, local_market: &str) {
        self.ensure_store();
        self.poll();
        if self.local_market != local_market {
            self.local_market = local_market.to_string();
            self.rows_dirty = true;
            self.observations_dirty = true;
            self.local_source.clear();
        }
        // Keep cache expiry honest even when the user is idle. No automatic requests.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.view, MarketView::Prices, "Prix & graphiques");
            ui.selectable_value(&mut self.view, MarketView::Observations, "Mes relevés");
            ui.selectable_value(&mut self.view, MarketView::Sources, "Sources");
        });
        if self.view == MarketView::Sources {
            self.sources_ui(ui);
            return;
        }
        if self.view == MarketView::Observations {
            self.observations_ui(ui);
            return;
        }
        self.context_ui(ui);
        self.update_rows();
        ui.separator();
        let height = ui.available_height().max(240.);
        let width = ui.available_width();
        if width >= 780. {
            let list_width = (width * 0.30).clamp(260., 360.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(list_width, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| self.list_ui(ui, height),
                );
                ui.separator();
                ui.allocate_ui_with_layout(
                    egui::vec2((width - list_width - 24.).max(200.), height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("market_details")
                            .max_height(height)
                            .show(ui, |ui| self.detail_ui(ui));
                    },
                );
            });
        } else if self.selected.is_some() {
            if ui.button("← Retour aux objets").clicked() {
                self.selected = None;
                self.history = None;
            }
            egui::ScrollArea::vertical()
                .id_salt("market_details_compact")
                .max_height((height - 44.).max(120.))
                .show(ui, |ui| self.detail_ui(ui));
        } else {
            self.list_ui(ui, height);
        }
    }

    fn context_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let old = self.web_mode;
            ui.selectable_value(&mut self.web_mode, false, "Mes observations");
            ui.selectable_value(&mut self.web_mode, true, "AHledger · web");
            if old != self.web_mode {
                self.rows_dirty = true;
                self.local_source.clear();
            }
            if !self.web_mode {
                look::status(
                    ui,
                    if self.local_market.is_empty() {
                        "Marché local non choisi"
                    } else {
                        &self.local_market
                    },
                    GOLD,
                );
            }
        });
        if self.web_mode {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.in_flight.is_none(),
                        egui::Button::new("Charger les marchés"),
                    )
                    .clicked()
                {
                    self.request(Request::Markets);
                }
                let markets = self
                    .markets
                    .as_ref()
                    .map(|c| c.value.clone())
                    .unwrap_or_default();
                let label = markets
                    .iter()
                    .find(|m| m.id == self.selected_web_market)
                    .map(Market::display)
                    .unwrap_or_else(|| "Choisir un marché AHledger…".into());
                let previous = self.selected_web_market.clone();
                egui::ComboBox::from_id_salt("market_web_choice")
                    .selected_text(label)
                    .width(300.)
                    .show_ui(ui, |ui| {
                        for market in &markets {
                            ui.selectable_value(
                                &mut self.selected_web_market,
                                market.id.clone(),
                                market.display(),
                            )
                            .on_hover_text(&market.id);
                        }
                    });
                if previous != self.selected_web_market {
                    self.table = None;
                    self.history = None;
                    self.rows_dirty = true;
                    self.web_status =
                        "Marché sélectionné. Chargez les prix pour consulter ses objets.".into();
                }
                if ui
                    .add_enabled(
                        self.in_flight.is_none() && !self.selected_web_market.is_empty(),
                        egui::Button::new("Actualiser les prix"),
                    )
                    .clicked()
                {
                    self.request(Request::Table {
                        market: self.selected_web_market.clone(),
                    });
                }
            });
            ui.label(
                RichText::new(&self.web_status)
                    .small()
                    .color(if self.in_flight.is_some() {
                        GOLD
                    } else {
                        MUTED
                    }),
            );
        } else if self.local.points.is_empty() {
            ui.label(RichText::new("Aucun relevé enregistré. Importez l’addon ou saisissez un prix depuis l’atelier.").small().color(MUTED));
        }
    }

    fn update_rows(&mut self) {
        if self.rows_dirty {
            let mut items: BTreeMap<u64, ItemRow> = BTreeMap::new();
            // Names come only from the addon/local catalog, never a persisted web catalog.
            for (&id, name) in &self.names {
                items.insert(
                    id,
                    ItemRow {
                        id,
                        name: name.clone(),
                        search: String::new(),
                        copper: None,
                        at: None,
                    },
                );
            }
            if self.web_mode {
                if let Some(table) = self
                    .table
                    .as_ref()
                    .filter(|c| c.is_valid() && c.value.market == self.selected_web_market)
                {
                    for (&id, point) in &table.value.items {
                        let row = items.entry(id).or_insert_with(|| ItemRow {
                            id,
                            name: format!("Objet #{id}"),
                            search: String::new(),
                            copper: None,
                            at: None,
                        });
                        row.copper = point.minimum;
                        row.at = Some(point.at);
                    }
                }
            } else {
                for ((market, id), indices) in &self.local_index {
                    if market != &self.local_market {
                        continue;
                    }
                    if let Some(point) = indices.last().map(|&i| &self.local.points[i]) {
                        let row = items.entry(*id).or_insert_with(|| ItemRow {
                            id: *id,
                            name: point.name.clone(),
                            search: String::new(),
                            copper: None,
                            at: None,
                        });
                        row.copper = Some(point.copper);
                        row.at = Some(point.observed_at);
                    }
                }
            }
            self.rows = items.into_values().collect();
            for row in &mut self.rows {
                row.search = format!("{} {}", crate::model::normalize_search(&row.name), row.id);
            }
            self.rows.sort_by(|a, b| {
                b.copper
                    .is_some()
                    .cmp(&a.copper.is_some())
                    .then_with(|| a.search.cmp(&b.search))
            });
            self.rows_dirty = false;
            self.filter_dirty = true;
        }
        if self.filter_dirty {
            let query = crate::model::normalize_search(self.query.trim());
            self.filtered = self
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    (!self.favorites_only || self.favorites.contains(&r.id))
                        && query.split_whitespace().all(|word| r.search.contains(word))
                })
                .map(|(i, _)| i)
                .collect();
            self.filter_dirty = false;
        }
    }

    fn list_ui(&mut self, ui: &mut egui::Ui, height: f32) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Objets").strong());
            ui.label(RichText::new(format!("{}", self.filtered.len())).color(MUTED));
            if ui
                .selectable_label(self.favorites_only, "★ Suivis")
                .clicked()
            {
                self.favorites_only = !self.favorites_only;
                self.filter_dirty = true;
            }
        });
        if ui
            .add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Rechercher un nom ou un ID…")
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            self.filter_dirty = true;
        }
        self.update_rows();
        if self.web_mode {
            ui.label(
                RichText::new("Noms locaux · autres objets par identifiant")
                    .small()
                    .color(MUTED),
            );
        }
        if self.filtered.is_empty() {
            look::empty_state(
                ui,
                look::Icon::Market,
                "Aucun objet trouvé",
                "Modifiez la recherche ou importez de nouveaux relevés.",
            );
            return;
        }
        let rows_height = (height - 108.).max(70.);
        egui::ScrollArea::vertical()
            .id_salt("market_object_list")
            .max_height(rows_height)
            .auto_shrink([false, false])
            .show_rows(ui, 58., self.filtered.len(), |ui, range| {
                for n in range {
                    let row = self.rows[self.filtered[n]].clone();
                    ui.push_id(row.id, |ui| {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 58.),
                            egui::Sense::hover(),
                        );
                        let star_rect = egui::Rect::from_center_size(
                            egui::pos2(rect.left() + 21., rect.center().y),
                            egui::vec2(30., 34.),
                        );
                        let main_rect =
                            egui::Rect::from_min_max(rect.min + egui::vec2(40., 0.), rect.max);
                        let main = ui
                            .interact(main_rect, ui.id().with("open"), egui::Sense::click())
                            .on_hover_text(format!(
                                "{} · #{}\n{}",
                                row.name,
                                row.id,
                                row.at
                                    .map(date)
                                    .unwrap_or_else(|| "Aucune date de relevé".into())
                            ));
                        let star = ui
                            .interact(star_rect, ui.id().with("follow"), egui::Sense::click())
                            .on_hover_text(if self.favorites.contains(&row.id) {
                                "Ne plus suivre cet objet"
                            } else {
                                "Suivre cet objet"
                            });
                        let selected = self.selected == Some(row.id);
                        let fill = if selected {
                            GOLD.linear_multiply(0.14)
                        } else if main.hovered() {
                            look::PANEL_ALT
                        } else if n % 2 == 0 {
                            look::PANEL
                        } else {
                            look::BG
                        };
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 8., fill);
                        if selected {
                            painter.rect_stroke(
                                rect,
                                8.,
                                egui::Stroke::new(1.0_f32, GOLD.linear_multiply(0.55)),
                                egui::StrokeKind::Inside,
                            );
                            painter.rect_filled(
                                egui::Rect::from_min_max(
                                    rect.min + egui::vec2(0., 10.),
                                    egui::pos2(rect.left() + 3., rect.bottom() - 10.),
                                ),
                                2.,
                                GOLD,
                            );
                        }
                        if star.hovered() {
                            painter.rect_filled(star_rect, 6., GOLD.linear_multiply(0.12));
                        }
                        look::icon(
                            &painter,
                            star_rect.shrink2(egui::vec2(6., 8.)),
                            look::Icon::Star,
                            if self.favorites.contains(&row.id) {
                                GOLD
                            } else {
                                MUTED.linear_multiply(0.8)
                            },
                        );
                        paint_one_line(
                            &painter,
                            rect.min + egui::vec2(44., 10.),
                            (rect.width() - 132.).max(60.),
                            &row.name,
                            13.,
                            if selected { GOLD } else { look::TEXT },
                        );
                        painter.text(
                            egui::pos2(rect.right() - 11., rect.top() + 17.),
                            egui::Align2::RIGHT_CENTER,
                            format!("#{}", row.id),
                            egui::FontId::proportional(10.),
                            MUTED,
                        );
                        let price_text = row
                            .copper
                            .map(money)
                            .unwrap_or_else(|| "Prix inconnu".into());
                        let price_width = painter
                            .layout_no_wrap(
                                price_text.clone(),
                                egui::FontId::proportional(11.),
                                GOLD,
                            )
                            .size()
                            .x;
                        let age_width = (rect.width() - 44. - price_width - 24.).max(0.);
                        if age_width >= 30. {
                            paint_one_line(
                                &painter,
                                egui::pos2(rect.left() + 44., rect.bottom() - 21.),
                                age_width,
                                &row.at.map(age).unwrap_or_else(|| "Non relevé".into()),
                                10.,
                                MUTED,
                            );
                        }
                        painter.text(
                            egui::pos2(rect.right() - 11., rect.bottom() - 15.),
                            egui::Align2::RIGHT_CENTER,
                            price_text,
                            egui::FontId::proportional(11.),
                            if row.copper.is_some() { GOLD } else { MUTED },
                        );
                        if star.clicked() {
                            self.toggle_favorite(row.id);
                        }
                        if main.clicked() {
                            self.select_item(row.id);
                            if self.web_mode {
                                self.request(Request::History {
                                    market: self.selected_web_market.clone(),
                                    item: row.id,
                                    days: self.days,
                                });
                            }
                        }
                    });
                }
            });
    }

    fn detail_ui(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selected else {
            ui.add_space(32.);
            look::empty_state(
                ui,
                look::Icon::Market,
                "Choisissez un objet",
                "Sélectionnez un objet dans la liste pour consulter ses prix et ses relevés datés.",
            );
            return;
        };
        let history = self
            .history
            .as_ref()
            .filter(|c| {
                c.is_valid()
                    && c.value.market == self.selected_web_market
                    && c.value.item_id == id
                    && c.value.days == self.days
            })
            .map(|c| c.value.clone());
        let title = if self.web_mode {
            history
                .as_ref()
                .map(|h| h.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| self.item_name(id))
        } else {
            self.item_name(id)
        };
        let old_days = self.days;
        ui.horizontal_wrapped(|ui| {
            ui.heading(title);
            ui.label(RichText::new(format!("#{id}")).small().color(MUTED));
            if ui
                .button(if self.favorites.contains(&id) {
                    "★ Suivi"
                } else {
                    "☆ Suivre"
                })
                .clicked()
            {
                self.toggle_favorite(id);
            }
            ui.add_space(8.);
            ui.selectable_value(&mut self.days, 7, "7 jours");
            ui.selectable_value(&mut self.days, 30, "30 jours");
        });
        if old_days != self.days && self.web_mode {
            self.history = None;
            self.request(Request::History {
                market: self.selected_web_market.clone(),
                item: id,
                days: self.days,
            });
        }
        if self.web_mode {
            if ui
                .add_enabled(
                    self.in_flight.is_none(),
                    egui::Button::new("Charger cet historique"),
                )
                .clicked()
            {
                self.request(Request::History {
                    market: self.selected_web_market.clone(),
                    item: id,
                    days: self.days,
                });
            }
            // A range switch invalidates the old view before drawing, even in this frame.
            let history = history.filter(|h| h.days == self.days);
            if let Some(history) = history {
                if let Some(latest) = &history.latest {
                    price_cards(ui, latest.minimum, latest.median, latest.quantity);
                    ui.horizontal_wrapped(|ui| {
                        look::status(ui, &history.source, TEAL);
                        ui.label(
                            RichText::new(format!("{} · {}", date(latest.at), age(latest.at)))
                                .small()
                                .color(MUTED),
                        );
                    });
                } else {
                    ui.label("Aucun dernier relevé fourni pour cet objet.");
                }
                draw_chart(ui, &history.points, self.days, true);
                ui.hyperlink_to("Prix fournis par AHledger", &history.attribution_url);
            } else {
                let latest = self
                    .table
                    .as_ref()
                    .filter(|t| t.is_valid())
                    .and_then(|t| t.value.items.get(&id));
                if let Some(point) = latest {
                    price_cards(ui, point.minimum, point.median, point.quantity);
                    ui.label(
                        RichText::new(format!(
                            "Tableau relevé le {} · {}",
                            date(point.at),
                            age(point.at)
                        ))
                        .small()
                        .color(MUTED),
                    );
                }
                empty_chart(ui, "Historique non chargé pour cet objet et cette période.");
                ui.hyperlink_to("Prix fournis par AHledger", "https://ahledger.com/");
            }
        } else {
            self.update_local_detail(id);
            if self.detail_sources.len() > 1 {
                egui::ComboBox::from_id_salt("market_local_source")
                    .selected_text(&self.local_source)
                    .show_ui(ui, |ui| {
                        for source in &self.detail_sources {
                            ui.selectable_value(&mut self.local_source, source.clone(), source);
                        }
                    });
            }
            self.update_local_detail(id);
            if let Some(latest) = &self.detail_latest {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(money(latest.copper)).size(27.).color(GOLD));
                    ui.vertical(|ui| {
                        look::status(ui, &format!("Prix unitaire · {}", latest.source), TEAL);
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                date(latest.observed_at),
                                age(latest.observed_at)
                            ))
                            .small()
                            .color(MUTED),
                        );
                    });
                });
                draw_chart(ui, &self.detail_series, self.days, false);
                ui.label(
                    RichText::new(format!(
                        "{} relevé(s) sur cette période · observations ponctuelles{}",
                        self.detail_count,
                        if self.detail_count > self.detail_series.len() {
                            " · tracé condensé, extrêmes conservés"
                        } else {
                            ""
                        }
                    ))
                    .small()
                    .color(MUTED),
                );
            } else {
                empty_chart(ui, "Aucun relevé local pour cet objet sur ce marché.");
            }
            ui.label(RichText::new("Les relevés de sources différentes restent séparés. Aucune quantité ni vente n’est déduite d’un prix.").small().color(MUTED));
        }
        ui.label(RichText::new("Prix par unité · 1 po = 10 000 pc. Les variantes d’un même ID ne sont pas distinguées par les relevés actuels.").small().color(MUTED));
    }

    fn update_local_detail(&mut self, id: u64) {
        let minute = chrono::Utc::now().timestamp() / 60;
        let key = (
            self.local_market.clone(),
            id,
            self.local_source.clone(),
            self.days,
            self.local_revision,
            minute,
        );
        if self.detail_key.as_ref() == Some(&key) {
            return;
        }
        let indices = self.local_index.get(&(self.local_market.clone(), id));
        self.detail_sources = indices
            .into_iter()
            .flatten()
            .map(|&i| self.local.points[i].source.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if !self.detail_sources.contains(&self.local_source) {
            self.local_source = self.detail_sources.first().cloned().unwrap_or_default();
        }
        let cutoff = chrono::Utc::now().timestamp() - i64::from(self.days) * 86400;
        self.detail_latest = None;
        let mut series = Vec::new();
        for &index in indices.into_iter().flatten() {
            let point = &self.local.points[index];
            if point.source != self.local_source {
                continue;
            }
            self.detail_latest = Some(point.clone());
            if point.observed_at >= cutoff {
                series.push(SeriesPoint {
                    at: point.observed_at,
                    minimum: Some(point.copper),
                    median: None,
                    quantity: None,
                });
            }
        }
        self.detail_count = series.len();
        self.detail_series = decimate(series);
        self.detail_key = Some((
            self.local_market.clone(),
            id,
            self.local_source.clone(),
            self.days,
            self.local_revision,
            minute,
        ));
    }

    fn observations_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(&self.local_market).color(GOLD));
        ui.label("Relevés addon et saisies manuelles uniquement. Les prix web ne sont jamais archivés ici.");
        if self.observations_dirty {
            self.observation_rows = self
                .local
                .points
                .iter()
                .enumerate()
                .filter(|(_, p)| p.market == self.local_market)
                .map(|(i, _)| i)
                .collect();
            self.observation_rows
                .sort_by_key(|&i| std::cmp::Reverse(self.local.points[i].observed_at));
            self.observations_dirty = false;
        }
        ui.label(
            RichText::new(format!(
                "{} relevés conservés · fenêtre de 30 jours",
                self.observation_rows.len()
            ))
            .small()
            .color(MUTED),
        );
        egui::ScrollArea::vertical()
            .id_salt("market_observations")
            .show_rows(ui, 58., self.observation_rows.len(), |ui, range| {
                for n in range {
                    let point = self.local.points[self.observation_rows[n]].clone();
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 58.),
                        egui::Sense::click(),
                    );
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(
                        rect,
                        8.,
                        if response.hovered() {
                            look::PANEL_ALT
                        } else if n % 2 == 0 {
                            look::PANEL
                        } else {
                            look::BG
                        },
                    );
                    paint_one_line(
                        &painter,
                        rect.min + egui::vec2(12., 9.),
                        (rect.width() - 220.).max(80.),
                        &format!("{}  ·  #{}", point.name, point.item_id),
                        13.,
                        look::TEXT,
                    );
                    painter.text(
                        egui::pos2(rect.right() - 12., rect.top() + 17.),
                        egui::Align2::RIGHT_CENTER,
                        money(point.copper),
                        egui::FontId::proportional(13.),
                        GOLD,
                    );
                    let tag_width = paint_tag(
                        &painter,
                        rect.min + egui::vec2(12., 33.),
                        &point.source,
                        TEAL,
                    );
                    paint_one_line(
                        &painter,
                        rect.min + egui::vec2(22. + tag_width, 35.),
                        (rect.width() - tag_width - 36.).max(60.),
                        &format!("{} · {}", date(point.observed_at), age(point.observed_at)),
                        11.,
                        MUTED,
                    );
                    if response
                        .on_hover_text(format!("{} · {}", point.name, point.market))
                        .clicked()
                    {
                        self.select_item(point.item_id);
                    }
                }
            });
    }

    fn sources_ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("market_sources").show(ui, |ui| {
            source_card(ui, "Relevés de votre addon", "AH : minimum affiché / Auctionator", "Des observations datées sur le marché royaume / faction de votre addon. Le prix correspond à une unité ; aucune quantité en vente n’est disponible dans l’export actuel.");
            source_card(ui, "Vos saisies manuelles", "Prix indicatifs, conservés séparément", "Ajoutez ou corrigez un prix depuis l’atelier. La source reste explicite dans les coûts et l’historique ; ce n’est pas un relevé de vente réalisée.");
            source_card(ui, "AHledger · WoW Forever", "Marché choisi explicitement dans la liste du fournisseur", "Prix minimum, médiane, quantités proposées et historique lorsque disponibles. Le marché web ne se déduit jamais automatiquement de votre royaume ou faction locale. L’accès à 30 jours dépend des droits du fournisseur.");
            ui.hyperlink_to("Documentation et conditions AHledger", "https://ahledger.com/developers");
            ui.label(RichText::new(&self.web_status).color(MUTED));
            if let Some(table) = &self.table { if table.is_valid() { ui.label(format!("Cache du tableau : encore {} s · relevé du {}", table.seconds_left(), date(table.value.observed_at))); } }
            ui.label("Le cache web reste en mémoire jusqu’à son expiration. Il est ensuite supprimé ; aucun historique AHledger n’est archivé sur votre disque.");
            ui.separator();
            ui.strong("Historique local");
            ui.label("30 jours maximum · 100 000 observations maximum · 20 Mio maximum. Les points les plus anciens sont retirés lorsque l’une de ces limites est atteinte.");
            ui.label("Les trous du graphique signalent des relevés absents. Les quantités proposées ne mesurent pas les ventes. Les prix peuvent être anciens, incomplets ou différents en jeu.");
            if !self.local.status.is_empty() { ui.colored_label(GOLD, &self.local.status); }
            if !self.local_status.is_empty() { ui.colored_label(GOLD, &self.local_status); }
            if self.preview { ui.label("Mode aperçu : réseau et écriture de l’historique désactivés."); }
        });
    }
}

fn hash_price(p: &Price, hash: &mut impl Hasher) {
    p.id.hash(hash);
    p.name.hash(hash);
    p.copper.hash(hash);
    p.source.hash(hash);
    p.captured_at.hash(hash);
    p.market.hash(hash);
}
fn money(copper: u64) -> String {
    format!(
        "{} po {:02} pa {:02} pc",
        copper / 10000,
        copper / 100 % 100,
        copper % 100
    )
}
fn date(at: i64) -> String {
    chrono::DateTime::from_timestamp(at, 0)
        .map(|d| d.format("%d/%m/%Y %H:%M UTC").to_string())
        .unwrap_or_else(|| "Date inconnue".into())
}
fn age(at: i64) -> String {
    let seconds = (chrono::Utc::now().timestamp() - at).max(0);
    match seconds {
        0..=119 => "à l’instant".into(),
        120..=3599 => format!("il y a {} min", seconds / 60),
        3600..=86399 => format!("il y a {} h", seconds / 3600),
        _ => format!("il y a {} j", seconds / 86400),
    }
}
fn source_card(ui: &mut egui::Ui, title: &str, state: &str, description: &str) {
    egui::Frame::new()
        .fill(look::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, look::BORDER))
        .corner_radius(10)
        .inner_margin(12.)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(18., 18.), egui::Sense::hover());
                look::icon(ui.painter(), rect, look::Icon::Sources, TEAL);
                ui.label(RichText::new(title).strong().color(look::TEXT));
            });
            ui.label(RichText::new(state).color(GOLD));
            ui.label(RichText::new(description).color(MUTED));
        });
}
fn paint_one_line(
    painter: &egui::Painter,
    pos: egui::Pos2,
    width: f32,
    text: &str,
    size: f32,
    color: Color32,
) {
    let mut job =
        egui::text::LayoutJob::simple(text.into(), egui::FontId::proportional(size), color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    painter.galley(pos, painter.layout_job(job), color);
}
fn paint_tag(painter: &egui::Painter, pos: egui::Pos2, text: &str, color: Color32) -> f32 {
    let galley = painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(10.), color);
    let size = galley.size() + egui::vec2(12., 5.);
    painter.rect_filled(
        egui::Rect::from_min_size(pos, size),
        4.,
        color.linear_multiply(0.09),
    );
    painter.galley(pos + egui::vec2(6., 2.), galley, color);
    size.x
}
fn metric_card(ui: &mut egui::Ui, title: &str, value: String, color: Color32) {
    egui::Frame::new()
        .fill(look::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, look::BORDER))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.label(RichText::new(title).size(10.).color(MUTED));
            ui.label(RichText::new(value).size(21.).color(color));
        });
}
fn price_cards(
    ui: &mut egui::Ui,
    minimum: Option<u64>,
    median: Option<u64>,
    quantity: Option<u64>,
) {
    ui.horizontal_wrapped(|ui| {
        metric_card(
            ui,
            "MINIMUM / UNITÉ",
            minimum.map(money).unwrap_or_else(|| "Inconnu".into()),
            GOLD,
        );
        metric_card(
            ui,
            "MÉDIANE / UNITÉ",
            median.map(money).unwrap_or_else(|| "Inconnue".into()),
            TEAL,
        );
        if let Some(quantity) = quantity {
            metric_card(ui, "UNITÉS EN VENTE", quantity.to_string(), look::TEXT);
        }
    });
}
fn empty_chart(ui: &mut egui::Ui, message: &str) {
    let height = if ui.clip_rect().height() < 430. {
        118.
    } else {
        150.
    };
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 10., look::PANEL);
    painter.rect_stroke(
        rect,
        10.,
        egui::Stroke::new(1.0_f32, look::BORDER),
        egui::StrokeKind::Inside,
    );
    look::icon(
        &painter,
        egui::Rect::from_center_size(rect.center() - egui::vec2(0., 21.), egui::vec2(24., 24.)),
        look::Icon::Market,
        MUTED.linear_multiply(0.7),
    );
    let galley = painter.layout(
        message.into(),
        egui::FontId::proportional(12.),
        MUTED,
        (rect.width() - 44.).max(80.),
    );
    painter.galley(
        egui::pos2(rect.center().x - galley.size().x / 2., rect.center().y + 5.),
        galley,
        MUTED,
    );
}
fn legend(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(13., 12.), egui::Sense::hover());
        ui.painter().line_segment(
            [rect.left_center(), rect.right_center()],
            egui::Stroke::new(1.5_f32, color),
        );
        ui.painter().circle_filled(rect.center(), 2.5, color);
        ui.label(RichText::new(text).size(11.).color(MUTED));
    });
}

fn decimate(points: Vec<SeriesPoint>) -> Vec<SeriesPoint> {
    if points.len() <= 600 {
        return points;
    }
    let mut result = Vec::with_capacity(600);
    result.push(points[0].clone());
    for bucket in points.chunks(points.len().div_ceil(299)) {
        if let Some(point) = bucket.iter().min_by_key(|p| p.minimum) {
            result.push(point.clone());
        }
        if let Some(point) = bucket.iter().max_by_key(|p| p.minimum) {
            result.push(point.clone());
        }
    }
    result.push(points.last().unwrap().clone());
    result.sort_by_key(|p| p.at);
    result.dedup_by_key(|p| p.at);
    result
}

/// Fixed period axis, dots for sparse local samples, breaks for missing provider buckets.
fn draw_chart(ui: &mut egui::Ui, points: &[SeriesPoint], days: u32, provider: bool) {
    let now = chrono::Utc::now().timestamp();
    let start = now - i64::from(days) * 86400;
    let values: Vec<_> = points
        .iter()
        .filter(|p| p.at >= start && p.at <= now)
        .flat_map(|p| [p.minimum, p.median].into_iter().flatten())
        .collect();
    if values.is_empty() {
        empty_chart(ui, "Aucun prix disponible sur la période sélectionnée.");
        draw_quantities(ui, points, start, now);
        return;
    }
    let minimum = *values.iter().min().unwrap() as f64;
    let maximum = *values.iter().max().unwrap() as f64;
    let padding = ((maximum - minimum) * 0.12).max(maximum * 0.03).max(1.);
    let low = (minimum - padding).max(0.);
    let high = maximum + padding;
    let (unit, scale, decimals) = if maximum < 100. {
        ("pc", 1., 0)
    } else if maximum < 10000. {
        ("pa", 100., 2)
    } else {
        ("po", 10000., 2)
    };
    ui.horizontal_wrapped(|ui| {
        legend(ui, if provider { "Minimum" } else { "Prix observé" }, GOLD);
        if provider {
            legend(ui, "Médiane", TEAL);
        }
        ui.label(
            RichText::new(format!("prix en {unit} · UTC"))
                .small()
                .color(MUTED),
        );
    });
    let chart_height = if ui.clip_rect().height() < 430. {
        140.
    } else {
        180.
    };
    let (outer, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(200.), chart_height),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(outer);
    painter.rect_filled(outer, 10., look::PANEL);
    painter.rect_stroke(
        outer,
        10.,
        egui::Stroke::new(1.0_f32, look::BORDER),
        egui::StrokeKind::Inside,
    );
    let plot = egui::Rect::from_min_max(
        outer.min + egui::vec2(68., 12.),
        outer.max - egui::vec2(12., 24.),
    );
    let pos = |at: i64, copper: u64| {
        egui::pos2(
            plot.left() + ((at - start) as f64 / (now - start) as f64) as f32 * plot.width(),
            plot.bottom() - ((copper as f64 - low) / (high - low)) as f32 * plot.height(),
        )
    };
    for index in 0..=3 {
        let ratio = index as f32 / 3.;
        let y = plot.bottom() - plot.height() * ratio;
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            egui::Stroke::new(0.7_f32, look::BORDER.linear_multiply(0.65)),
        );
        painter.text(
            egui::pos2(plot.left() - 6., y),
            egui::Align2::RIGHT_CENTER,
            format!(
                "{:.*}",
                decimals,
                (low + (high - low) * ratio as f64) / scale
            )
            .replace('.', ","),
            egui::FontId::proportional(11.),
            MUTED,
        );
    }
    for (at, align, x) in [
        (start, egui::Align2::LEFT_TOP, plot.left()),
        (now, egui::Align2::RIGHT_TOP, plot.right()),
    ] {
        let text = chrono::DateTime::from_timestamp(at, 0)
            .map(|d| d.format("%d/%m").to_string())
            .unwrap_or_default();
        painter.text(
            egui::pos2(x, plot.bottom() + 7.),
            align,
            text,
            egui::FontId::proportional(11.),
            MUTED,
        );
    }
    let gap = if days <= 7 { 3 * 3600 } else { 36 * 3600 };
    for (median, color) in [(false, GOLD), (true, TEAL)] {
        let mut previous: Option<(i64, egui::Pos2)> = None;
        for point in points.iter().filter(|p| p.at >= start && p.at <= now) {
            let value = if median { point.median } else { point.minimum };
            if let Some(value) = value {
                let current = pos(point.at, value);
                if provider {
                    if let Some((at, prior)) = previous {
                        if point.at - at <= gap {
                            painter
                                .line_segment([prior, current], egui::Stroke::new(1.8_f32, color));
                        }
                    }
                }
                if !provider {
                    painter.circle_filled(current, 7.5, color.linear_multiply(0.12));
                }
                painter.circle_filled(current, if provider { 2.2 } else { 3.8 }, color);
                previous = Some((point.at, current));
            } else {
                previous = None;
            }
        }
    }
    if let Some(pointer) = response.hover_pos() {
        if let Some(point) = points
            .iter()
            .filter(|p| p.at >= start && p.at <= now)
            .min_by(|a, b| {
                let ax = pos(a.at, a.minimum.or(a.median).unwrap_or(0)).x;
                let bx = pos(b.at, b.minimum.or(b.median).unwrap_or(0)).x;
                (ax - pointer.x).abs().total_cmp(&(bx - pointer.x).abs())
            })
        {
            response.on_hover_ui(|ui| {
                ui.label(date(point.at));
                if let Some(value) = point.minimum {
                    ui.label(format!(
                        "{} : {}",
                        if provider { "Minimum" } else { "Prix observé" },
                        money(value)
                    ));
                }
                if let Some(value) = point.median {
                    ui.label(format!("Médiane : {}", money(value)));
                }
                if let Some(quantity) = point.quantity {
                    ui.label(format!("En vente : {quantity} unités"));
                }
            });
        }
    }
    draw_quantities(ui, points, start, now);
}

fn draw_quantities(ui: &mut egui::Ui, points: &[SeriesPoint], start: i64, now: i64) {
    let samples: Vec<_> = points
        .iter()
        .filter(|point| point.at >= start && point.at <= now)
        .filter_map(|point| point.quantity.map(|quantity| (point.at, quantity)))
        .collect();
    if samples.is_empty() {
        ui.label(
            RichText::new("Quantités non relevées par cette source.")
                .small()
                .color(MUTED),
        );
        return;
    }
    ui.label(
        RichText::new("Unités proposées par relevé · pas des ventes")
            .small()
            .color(MUTED),
    );
    let highest = samples
        .iter()
        .map(|(_, quantity)| *quantity)
        .max()
        .unwrap_or(0);
    let histogram_height = if ui.clip_rect().height() < 430. {
        52.
    } else {
        72.
    };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(200.), histogram_height),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 10., look::PANEL);
    painter.rect_stroke(
        rect,
        10.,
        egui::Stroke::new(1.0_f32, look::BORDER),
        egui::StrokeKind::Inside,
    );
    let plot = egui::Rect::from_min_max(
        rect.min + egui::vec2(68., 8.),
        rect.max - egui::vec2(12., 10.),
    );
    for (value, y) in [(0, plot.bottom()), (highest, plot.top())] {
        painter.text(
            egui::pos2(plot.left() - 6., y),
            egui::Align2::RIGHT_CENTER,
            value.to_string(),
            egui::FontId::proportional(10.),
            MUTED,
        );
    }
    painter.line_segment(
        [plot.left_bottom(), plot.right_bottom()],
        egui::Stroke::new(0.7_f32, look::BORDER.linear_multiply(0.65)),
    );
    let bar_width = (plot.width() / samples.len().max(1) as f32 * 0.65).clamp(2., 12.);
    let x = |at| plot.left() + ((at - start) as f64 / (now - start) as f64) as f32 * plot.width();
    for &(at, quantity) in &samples {
        let top = plot.bottom() - (quantity as f64 / highest.max(1) as f64) as f32 * plot.height();
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2((x(at) - bar_width / 2.).max(plot.left()), top),
                egui::pos2((x(at) + bar_width / 2.).min(plot.right()), plot.bottom()),
            ),
            1.,
            TEAL.linear_multiply(0.55),
        );
    }
    if let Some(pointer) = response.hover_pos() {
        if let Some(&(at, quantity)) = samples.iter().min_by(|a, b| {
            (x(a.0) - pointer.x)
                .abs()
                .total_cmp(&(x(b.0) - pointer.x).abs())
        }) {
            response.on_hover_ui(|ui| {
                ui.label(date(at));
                ui.label(format!("{quantity} unités proposées"));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(market: &str, source: &str, copper: u64, at: i64) -> Price {
        Price {
            id: 2589,
            name: "Étoffe de lin".into(),
            market: market.into(),
            source: source.into(),
            copper,
            captured_at: at,
        }
    }

    #[test]
    fn preview_ingestion_is_memory_only_and_keeps_market_and_sources_separate() {
        let mut panel = MarketPanel::default();
        panel.set_preview(true);
        let now = chrono::Utc::now().timestamp();
        let prices = vec![
            quote("Alpha / Horde", "Saisie manuelle", 120, now - 30),
            quote("Alpha / Alliance", "Saisie manuelle", 999, now),
            quote("Alpha / Horde", "Auctionator", 150, now),
        ];
        panel.ingest(&[], &prices);
        assert!(panel.store.is_none());
        assert!(panel.web.is_none());
        assert_eq!(panel.local.points.len(), 3);
        panel.local_market = "Alpha / Horde".into();
        panel.update_rows();
        assert_eq!(panel.rows[0].copper, Some(150));
        panel.local_source = "Saisie manuelle".into();
        panel.update_local_detail(2589);
        assert_eq!(panel.detail_count, 1);
        assert_eq!(panel.detail_latest.as_ref().unwrap().copper, 120);
        assert!(panel.selected_web_market.is_empty());
        panel.ingest(&[], &prices);
        assert_eq!(panel.local.points.len(), 3);
    }

    #[test]
    fn provider_rows_cannot_be_ingested_as_local_history() {
        let mut panel = MarketPanel::default();
        panel.set_preview(true);
        panel.ingest(
            &[],
            &[quote(
                "forever.normal.horde.eu",
                "AHledger",
                100,
                chrono::Utc::now().timestamp(),
            )],
        );
        assert!(panel.local.points.is_empty());
    }

    #[test]
    fn stored_markets_remain_discoverable_without_current_sources() {
        let mut panel = MarketPanel::default();
        panel.set_preview(true);
        let now = chrono::Utc::now().timestamp();
        // A snapshot loaded from the private store; no current addon or manual sources.
        panel.local.points = ["Ancien / Horde", "Autre / Alliance", "Ancien / Horde"]
            .into_iter()
            .enumerate()
            .map(|(index, market)| LocalPoint {
                market: market.into(),
                item_id: 2589 + index as u64,
                name: "Étoffe".into(),
                copper: 120,
                source: "Saisie manuelle".into(),
                observed_at: now,
            })
            .collect();
        panel.rebuild_local_index();
        panel.local_market = "Nouveau / Horde".into();
        panel.selected_web_market = "forever.normal.horde.eu".into();
        assert_eq!(
            panel.local_markets(),
            &["Ancien / Horde".to_owned(), "Autre / Alliance".to_owned()]
        );
        // Once retention really removes the points, the cached labels disappear too.
        panel.local.points.clear();
        panel.rebuild_local_index();
        assert!(panel.local_markets().is_empty());
    }

    #[test]
    fn chart_decimation_is_bounded_and_retains_extremes_and_endpoints() {
        let points: Vec<_> = (0..100_000)
            .map(|i| SeriesPoint {
                at: i,
                minimum: Some(if i == 51234 {
                    999_999
                } else if i == 43210 {
                    1
                } else {
                    100
                }),
                median: None,
                quantity: None,
            })
            .collect();
        let reduced = decimate(points);
        assert!(reduced.len() <= 600);
        assert_eq!(reduced.first().unwrap().at, 0);
        assert_eq!(reduced.last().unwrap().at, 99_999);
        assert!(reduced.iter().any(|p| p.minimum == Some(999_999)));
        assert!(reduced.iter().any(|p| p.minimum == Some(1)));
    }
}
