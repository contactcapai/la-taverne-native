//! Learned-recipe catalogue with voluntary, bounded, cancellable batch refresh.
use crate::{
    characters::{self, CharacterRequest},
    model::{self, AppData, Card, ExtrasCache},
    GOLD, MUTED,
};
use eframe::egui;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};

pub struct CraftSelection {
    pub card: Card,
    pub recipe_id: u64,
}
#[derive(Clone)]
struct Owner {
    card: Card,
    main_name: String,
    professions: BTreeMap<u64, String>,
    categories: BTreeSet<String>,
    received: String,
}
struct RecipeRow {
    id: u64,
    name: String,
    owners: BTreeMap<u64, Owner>,
    categories: BTreeSet<String>,
    professions: BTreeMap<u64, String>,
}
enum BatchEvent {
    Loaded(Card, Value),
    Progress(usize, usize, String),
    Error(String),
    Finished(String),
}
#[derive(Default)]
pub struct CraftPanel {
    pub workshop: crate::workshop::Workshop,
    companion: Option<u64>,
    worker: Option<Receiver<BatchEvent>>,
    cancel: Option<Arc<AtomicBool>>,
    completed: usize,
    total: usize,
    pub message: String,
    errors: Vec<String>,
    /// Characters published in the group memory, friends' and the player's from another PC.
    pub group_artisans: Arc<Vec<crate::group_sync::Artisan>>,
}
fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count > 1 { many } else { one })
}
/// "il y a 3 j" from a moment in seconds.
fn ago(at: i64) -> String {
    let minutes = (chrono::Utc::now().timestamp() - at).max(0) / 60;
    match minutes {
        0..=59 => "il y a moins d’une heure".into(),
        60..=1439 => format!("il y a {} h", minutes / 60),
        _ => format!("il y a {} j", minutes / 1440),
    }
}
fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn name(value: &Value) -> &str {
    value["name"].as_str().unwrap_or("")
}
fn cards(data: &AppData) -> Vec<(Card, String)> {
    let main = data
        .roster
        .characters
        .iter()
        .find(|c| Some(c.id) == data.roster.main_id)
        .map(|c| (c.id, c.display_name()));
    let mut result: BTreeMap<u64, (Card, String)> = BTreeMap::new();
    for entry in &data.companions.entries {
        if let Some(card) = &entry.character.card {
            result.insert(
                card.id,
                (
                    card.clone(),
                    entry
                        .character
                        .main
                        .as_ref()
                        .filter(|m| m.id != card.id)
                        .map(|m| m.name.clone())
                        .unwrap_or_default(),
                ),
            );
        }
    }
    for card in &data.roster.characters {
        result.insert(
            card.id,
            (
                card.clone(),
                main.as_ref()
                    .filter(|(id, _)| *id != card.id)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_default(),
            ),
        );
    }
    result.into_values().collect()
}
fn received(data: &AppData, card: &Card) -> String {
    data.extras
        .get(&ExtrasCache::key(card, "professions", None))
        .and_then(|v| v["retrievedAt"].as_str())
        .unwrap_or("")
        .into()
}
fn age(data: &AppData, card: &Card) -> Option<i64> {
    let value = received(data, card);
    chrono::DateTime::parse_from_rfc3339(&value)
        .ok()
        .map(|v| v.timestamp_millis())
}
fn candidates(data: &AppData, selected: Option<u64>) -> Vec<Card> {
    let mut result: Vec<_> = cards(data)
        .into_iter()
        .map(|(c, _)| c)
        .filter(|c| selected.is_none_or(|id| id == c.id))
        .collect();
    result.sort_by_key(|c| {
        (
            age(data, c).is_some(),
            age(data, c).unwrap_or(0),
            model::normalize_search(&c.display_name()),
        )
    });
    result.truncate(10);
    result
}

fn catalogue(
    data: &AppData,
    query: &str,
    selected: Option<u64>,
    profession: Option<u64>,
    category: &str,
) -> Vec<RecipeRow> {
    let mut recipes: BTreeMap<u64, RecipeRow> = BTreeMap::new();
    for (card, main_name) in cards(data) {
        if selected.is_some_and(|id| id != card.id) {
            continue;
        }
        let Some(saved) = data
            .extras
            .get(&ExtrasCache::key(&card, "professions", None))
        else {
            continue;
        };
        for skill in array(&saved["data"]["professions"]) {
            let Some(pid) = skill["id"].as_u64() else {
                continue;
            };
            if profession.is_some_and(|id| id != pid) {
                continue;
            }
            for tier in array(&skill["tiers"]) {
                for recipe in array(&tier["recipes"]) {
                    let Some(id) = recipe["id"]
                        .as_u64()
                        .filter(|id| *id > 0 && *id < 1_000_000_000)
                    else {
                        continue;
                    };
                    let group = recipe["category"]["name"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            tier["name"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .unwrap_or("Non classées")
                        });
                    if !category.is_empty() && category != group {
                        continue;
                    }
                    let row = recipes.entry(id).or_insert_with(|| RecipeRow {
                        id,
                        name: if name(recipe).is_empty() {
                            format!("Recette #{id}")
                        } else {
                            name(recipe).into()
                        },
                        owners: BTreeMap::new(),
                        categories: BTreeSet::new(),
                        professions: BTreeMap::new(),
                    });
                    row.categories.insert(group.into());
                    row.professions.insert(pid, name(skill).into());
                    let owner = row.owners.entry(card.id).or_insert_with(|| Owner {
                        card: card.clone(),
                        main_name: main_name.clone(),
                        professions: BTreeMap::new(),
                        categories: BTreeSet::new(),
                        received: received(data, &card),
                    });
                    owner.professions.insert(pid, name(skill).into());
                    owner.categories.insert(group.into());
                }
            }
        }
    }
    let tokens: Vec<_> = model::normalize_search(query)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut result: Vec<_> = recipes
        .into_values()
        .filter(|row| {
            let mut haystack = format!(
                "{} {} {} {}",
                row.id,
                row.name,
                row.categories.iter().cloned().collect::<Vec<_>>().join(" "),
                row.professions
                    .values()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            for owner in row.owners.values() {
                haystack.push_str(&format!(
                    " {} {}",
                    owner.card.display_name(),
                    owner.main_name
                ));
            }
            if let Some(definition) = data.extras.get(&format!("recipe:{}", row.id)) {
                let definition = definition.get("data").unwrap_or(definition);
                for reagent in array(&definition["reagents"]) {
                    haystack.push_str(&format!(" {} {}", name(reagent), reagent["id"]));
                }
                haystack.push_str(name(&definition["item"]));
            }
            let haystack = model::normalize_search(&haystack);
            tokens.iter().all(|token| haystack.contains(token))
        })
        .collect();
    result.sort_by_key(|row| model::normalize_search(&row.name));
    result
}

impl CraftPanel {
    pub fn poll(&mut self, data: &mut AppData) {
        let events: Vec<_> = self
            .worker
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        let mut done = false;
        for event in events {
            match event {
                BatchEvent::Loaded(card, value) => {
                    if let Err(error) = data
                        .extras
                        .put(ExtrasCache::key(&card, "professions", None), value)
                    {
                        self.errors
                            .push(format!("{} : {error}", card.display_name()));
                    }
                }
                BatchEvent::Progress(completed, total, name) => {
                    self.completed = completed;
                    self.total = total;
                    self.message = format!("Chargement {completed} / {total} · {name}");
                }
                BatchEvent::Error(error) => {
                    if self.errors.len() < 10 {
                        self.errors.push(error);
                    }
                }
                BatchEvent::Finished(message) => {
                    self.message = message;
                    done = true;
                }
            }
        }
        if done {
            self.worker = None;
            self.cancel = None;
        }
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        data: &mut AppData,
        api: &str,
        code: &str,
        snapshots: &[crate::addon::Snapshot],
        snapshots_revision: u64,
    ) -> Option<CraftSelection> {
        self.poll(data);
        self.workshop.set_snapshots_revision(snapshots_revision);
        let size = ui.available_size();
        let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let navigation_width = if size.x < 1100. { 160. } else { 180. };
        let left = egui::Rect::from_min_size(area.min, egui::vec2(navigation_width, size.y));
        let right = egui::Rect::from_min_max(egui::pos2(left.right() + 16., area.top()), area.max);
        crate::atelier_style::workspace(ui, area, left);
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(left)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(left.intersect(ui.clip_rect()));
                self.workshop.navigation(ui);
            },
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(right)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(right.intersect(ui.clip_rect()));
                crate::atelier_style::apply_spacing(ui);
                if self.workshop.tab == 3 {
                    egui::ScrollArea::vertical()
                        .id_salt("atelier-artisans-data")
                        .show(ui, |ui| self.artisans_ui(ui, data, api, code))
                        .inner
                } else {
                    self.workshop.ui(ui, data, snapshots).and_then(|recipe_id| {
                        cards(data).into_iter().find_map(|(card, _)| {
                            let saved =
                                data.extras
                                    .get(&ExtrasCache::key(&card, "professions", None))?;
                            let learned =
                                array(&saved["data"]["professions"]).iter().any(|skill| {
                                    array(&skill["tiers"]).iter().any(|tier| {
                                        array(&tier["recipes"])
                                            .iter()
                                            .any(|recipe| recipe["id"].as_u64() == Some(recipe_id))
                                    })
                                });
                            learned.then_some(CraftSelection { card, recipe_id })
                        })
                    })
                }
            },
        )
        .inner
    }
    fn artisans_ui(
        &mut self,
        ui: &mut egui::Ui,
        data: &mut AppData,
        api: &str,
        code: &str,
    ) -> Option<CraftSelection> {
        if ui.small_button("← Données et sources").clicked() {
            self.workshop.tab = 5;
        }
        crate::atelier_style::page_header(
            ui,
            crate::atelier_style::Icon::Craft,
            "Les artisans",
            "Les métiers et recettes connus de vos compagnons.",
        );
        ui.small("Les sacs proviennent uniquement de vos relevés locaux. Connaître une recette ne signifie pas que l’artisan est disponible en jeu.");
        ui.add_space(12.);
        let people = cards(data);
        egui::ComboBox::from_id_salt("craft-companion")
            .selected_text(
                self.companion
                    .and_then(|id| people.iter().find(|(card, _)| card.id == id))
                    .map(|(card, _)| card.display_name())
                    .unwrap_or_else(|| "Tous les personnages".into()),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.companion, None, "Tous les personnages");
                for (card, _) in &people {
                    ui.selectable_value(&mut self.companion, Some(card.id), card.display_name());
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.worker.is_none(),
                    egui::Button::new(if self.companion.is_some() {
                        "Actualiser ce personnage"
                    } else {
                        "Actualiser jusqu’à 10 personnages"
                    }),
                )
                .clicked()
            {
                let plan = candidates(data, self.companion);
                if plan.is_empty() {
                    self.message =
                        "Ajoutez d’abord un personnage dans Mes personnages ou Compagnons.".into();
                } else {
                    self.start(plan, api.to_owned(), code.to_owned());
                }
            }
            if self.worker.is_some() && ui.button("Arrêter le chargement").clicked() {
                if let Some(cancel) = &self.cancel {
                    cancel.store(true, Ordering::Release);
                }
                self.message = "Arrêt demandé ; les fiches déjà reçues sont conservées.".into();
            }
        });
        if self.worker.is_some() {
            ui.add(
                egui::ProgressBar::new(self.completed as f32 / self.total.max(1) as f32)
                    .text(format!("{} / {}", self.completed, self.total)),
            );
        }
        if !self.message.is_empty() {
            ui.colored_label(GOLD, &self.message);
        }
        if !self.errors.is_empty() {
            ui.collapsing(
                format!("{} fiche(s) indisponible(s)", self.errors.len()),
                |ui| {
                    for error in &self.errors {
                        ui.label(error);
                    }
                },
            );
        }
        ui.add_space(12.);
        for (card, main) in &people {
            crate::atelier_style::card_frame().show(ui, |ui| {
                ui.set_width((ui.available_width() - 1.).max(200.));
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(card.display_name())
                            .size(17.)
                            .color(crate::atelier_style::TEXT),
                    );
                    if !main.is_empty() {
                        ui.small(format!("Reroll de {main}"));
                    }
                    if data.companions.live.contains(&card.id) {
                        crate::atelier_style::status(
                            ui,
                            "Dans le salon",
                            crate::atelier_style::MINT,
                        );
                    }
                });
                let saved = data
                    .extras
                    .get(&ExtrasCache::key(card, "professions", None));
                if let Some(saved) = saved {
                    let skills = array(&saved["data"]["professions"]);
                    let known: usize = skills
                        .iter()
                        .flat_map(|p| array(&p["tiers"]).iter())
                        .map(|t| array(&t["recipes"]).len())
                        .sum();
                    let when = age(data, card)
                        .map(|ms| format!(" · fiche reçue {}", ago(ms / 1000)))
                        .unwrap_or_default();
                    ui.colored_label(
                        MUTED,
                        format!(
                            "{} · {}{when}",
                            plural(skills.len(), "métier", "métiers"),
                            plural(known, "recette apprise", "recettes apprises"),
                        ),
                    );
                } else {
                    ui.colored_label(MUTED, "Métiers non chargés");
                }
            });
            ui.add_space(4.);
        }
        ui.add_space(12.);
        ui.label(
            egui::RichText::new("Mémoire du groupe")
                .size(18.)
                .color(GOLD),
        );
        ui.small("Les personnages publiés par vos compagnons, visibles même quand ils sont hors ligne. Leurs recettes sont dans Artisanat.");
        ui.add_space(6.);
        if self.group_artisans.is_empty() {
            ui.colored_label(MUTED, "Personne n’a encore publié de personnage. Pour publier les vôtres : Mon personnage → sa fiche → « Publier ce personnage dans la mémoire du groupe ».");
        }
        for artisan in self.group_artisans.iter() {
            crate::atelier_style::card_frame().show(ui, |ui| {
                ui.set_width((ui.available_width() - 1.).max(200.));
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(&artisan.name)
                            .size(17.)
                            .color(crate::atelier_style::TEXT),
                    );
                    if artisan.own {
                        crate::atelier_style::status(ui, "Vous · autre PC", GOLD);
                    } else {
                        ui.small(format!("Personnage de {}", artisan.player));
                    }
                });
                ui.colored_label(
                    MUTED,
                    format!(
                        "{} · niveau {} · relevé {}",
                        artisan.class_name,
                        artisan.level,
                        ago(artisan.captured_at)
                    ),
                );
                if artisan.professions.is_empty() {
                    ui.small("Aucun métier relevé.");
                }
                for (name, rank, max, recipes) in &artisan.professions {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::ProgressBar::new(*rank as f32 / (*max).max(1) as f32)
                                .desired_width(150.)
                                .desired_height(12.)
                                .fill(crate::atelier_style::MINT.gamma_multiply(0.6)),
                        );
                        ui.label(format!(
                            "{name} {rank}/{max} · {}",
                            if *recipes == 0 {
                                "recettes non relevées".to_string()
                            } else {
                                plural(*recipes, "recette", "recettes")
                            }
                        ));
                    });
                }
            });
            ui.add_space(4.);
        }
        None
    }
    fn start(&mut self, cards: Vec<Card>, api: String, code: String) {
        if self.worker.is_some() {
            return;
        }
        self.completed = 0;
        self.total = cards.len();
        self.errors.clear();
        self.message = "Préparation du chargement volontaire…".into();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = match runtime {
                Ok(runtime) => runtime.block_on(batch(cards, api, code, cancel, &tx)),
                Err(_) => Err("Chargement réseau indisponible".into()),
            };
            let message = match result {
                Ok(message) => message,
                Err(error) => error,
            };
            let _ = tx.send(BatchEvent::Finished(message));
        });
    }
}
impl Drop for CraftPanel {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Release);
        }
    }
}
async fn cancelled(cancel: &AtomicBool) {
    loop {
        if cancel.load(Ordering::Acquire) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await
    }
}
async fn batch(
    cards: Vec<Card>,
    api: String,
    code: String,
    cancel: Arc<AtomicBool>,
    sender: &mpsc::Sender<BatchEvent>,
) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_secs(120);
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Client réseau indisponible")?;
    let total = cards.len().min(10);
    let mut completed = 0;
    let mut successes = 0;
    for card in cards.into_iter().take(10) {
        if Instant::now() >= deadline {
            return Ok(format!(
                "Échéance de deux minutes atteinte. {successes} fiche(s) reçue(s)."
            ));
        }
        if cancel.load(Ordering::Acquire) {
            return Ok(format!(
                "Chargement arrêté. {successes} fiche(s) reçue(s) conservée(s)."
            ));
        }
        let _ = sender.send(BatchEvent::Progress(completed, total, card.display_name()));
        let request = CharacterRequest {
            api: api.clone(),
            code: code.clone(),
            first_name: card.name.clone(),
            surname: card.surname.clone(),
            section: Some("professions".into()),
            id: None,
        };
        let mut connection = request.clone();
        connection.first_name = "Validation".into();
        connection.surname = "Connexion".into();
        connection.validate()?;
        let endpoint = match request.validate() {
            Ok(endpoint) => endpoint,
            Err(error) => {
                completed += 1;
                let _ = sender.send(BatchEvent::Error(format!(
                    "{} : {error}",
                    card.display_name()
                )));
                continue;
            }
        };
        let task = async {
            let mut response=client.post(endpoint).json(&json!({"code":request.code.trim(),"firstName":request.first_name,"surname":request.surname,"section":"professions"})).send().await.map_err(|_|"Personnage indisponible".to_string())?;
            if !response.status().is_success() {
                return Err(match response.status().as_u16() {
                    401 | 403 => "Code du groupe incorrect",
                    404 => "Personnage introuvable",
                    429 => "Patiente une minute avant de réessayer",
                    _ => "Métiers momentanément indisponibles",
                }
                .to_string());
            }
            if response.content_length().is_some_and(|n| n > 2_000_000) {
                return Err("Rubrique trop volumineuse".into());
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| "Réponse interrompue")? {
                if bytes.len() + chunk.len() > 2_000_000 {
                    return Err("Rubrique trop volumineuse".into());
                }
                bytes.extend_from_slice(&chunk)
            }
            let value: Value = serde_json::from_slice(&bytes).map_err(|_| "Rubrique illisible")?;
            characters::clean_extras(value, "professions")
        };
        let result = tokio::select! {_=cancelled(&cancel)=>return Ok(format!("Chargement arrêté. {successes} fiche(s) reçue(s) conservée(s).")),_=tokio::time::sleep(deadline.saturating_duration_since(Instant::now()))=>return Ok(format!("Échéance de deux minutes atteinte. {successes} fiche(s) reçue(s).")),result=task=>result};
        completed += 1;
        match result {
            Ok(value) => {
                successes += 1;
                let _ = sender.send(BatchEvent::Loaded(card.clone(), value));
            }
            Err(error) => {
                let halt = error.contains("Code du groupe") || error.contains("une minute");
                let _ = sender.send(BatchEvent::Error(format!(
                    "{} : {error}",
                    card.display_name()
                )));
                if halt {
                    return Ok(format!(
                        "Chargement interrompu. {successes} fiche(s) reçue(s)."
                    ));
                }
            }
        }
        let _ = sender.send(BatchEvent::Progress(completed, total, card.display_name()));
        if completed < total {
            tokio::select! {_=cancelled(&cancel)=>return Ok(format!("Chargement arrêté. {successes} fiche(s) reçue(s) conservée(s).")),_=tokio::time::sleep(deadline.saturating_duration_since(Instant::now()))=>return Ok(format!("Échéance de deux minutes atteinte. {successes} fiche(s) reçue(s).")),_=tokio::time::sleep(Duration::from_secs(2))=>{}}
        }
    }
    Ok(format!(
        "Chargement terminé. {successes} / {total} fiches reçues."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> AppData {
        let mut data = AppData::default();
        for id in [1, 2] {
            data.roster
                .add(Card {
                    id,
                    name: format!("Artisan{id}"),
                    surname: "Fixture".into(),
                    level: 20,
                    ..Default::default()
                })
                .unwrap();
            data.extras.put(format!("eu:{id}:professions"),json!({"section":"professions","retrievedAt":"2026-11-08T12:00:00Z","data":{"professions":[{"id":164,"name":"Forge","tiers":[{"id":1,"name":"Classique","recipes":[{"id":1850,"name":"Bague","category":{"name":"Anneaux"}}]}]}]}})).unwrap();
        }
        data.extras.put("recipe:1850".into(),json!({"section":"recipe","data":{"id":1850,"name":"Bague","reagents":[{"id":2840,"name":"Barre de cuivre"}]}})).unwrap();
        data
    }
    #[test]
    fn filters_owners_skills_categories_and_cached_components() {
        let data = fixture();
        let rows = catalogue(&data, "cuivre", Some(2), Some(164), "Anneaux");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].owners.keys().copied().collect::<Vec<_>>(), vec![2]);
        assert!(catalogue(&data, "cuivre", None, Some(999), "").is_empty());
        assert!(catalogue(&data, "cuivre", None, None, "Armures").is_empty());
    }
    #[test]
    fn definitions_never_invent_learned_ownership() {
        let mut data = fixture();
        data.extras
            .entries
            .retain(|(key, _)| key.starts_with("recipe:"));
        assert!(catalogue(&data, "cuivre", None, None, "").is_empty());
    }
    #[test]
    fn loading_plan_is_bounded_and_missing_first() {
        let mut data = fixture();
        for id in 3..30 {
            data.roster
                .add(Card {
                    id,
                    name: format!("Artisan{id}"),
                    surname: "Fixture".into(),
                    level: 20,
                    ..Default::default()
                })
                .unwrap();
        }
        let plan = candidates(&data, None);
        assert_eq!(plan.len(), 10);
        assert!(![1, 2].contains(&plan[0].id));
        assert_eq!(candidates(&data, Some(1)).len(), 1);
    }
    #[tokio::test]
    async fn cancelled_batch_does_not_contact_server() {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(true));
        let message = batch(
            vec![fixture().roster.characters[0].clone()],
            "http://127.0.0.1:1".into(),
            "fixture".into(),
            cancel,
            &tx,
        )
        .await
        .unwrap();
        assert!(message.contains("arrêté"));
        assert!(rx.try_recv().is_err());
    }
    #[tokio::test]
    async fn loopback_batch_skips_missing_character_and_keeps_next_profile() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let server = std::thread::spawn(move || {
            let start = Instant::now();
            let mut count = 0;
            while count < 2 && start.elapsed() < Duration::from_secs(8) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream
                            .set_read_timeout(Some(Duration::from_secs(1)))
                            .unwrap();
                        let mut bytes = [0u8; 4096];
                        let _ = stream.read(&mut bytes);
                        count += 1;
                        if count == 1 {
                            stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        } else {
                            let body=json!({"section":"professions","retrievedAt":"2026-11-08T12:00:00Z","data":{"professions":[{"id":164,"name":"Forge","tiers":[]}]}}).to_string();
                            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Err(error) => panic!("{error}"),
                }
            }
            assert_eq!(count, 2);
        });
        let (tx, rx) = mpsc::channel();
        let cards = vec![
            Card {
                id: 1,
                name: "Ancien".into(),
                surname: "Fixture".into(),
                level: 10,
                ..Default::default()
            },
            Card {
                id: 2,
                name: "Second".into(),
                surname: "Fixture".into(),
                level: 10,
                ..Default::default()
            },
        ];
        let message = batch(
            cards,
            endpoint,
            "synthetic-fixture-code".into(),
            Arc::new(AtomicBool::new(false)),
            &tx,
        )
        .await
        .unwrap();
        server.join().unwrap();
        assert!(message.contains("1 / 2"));
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events
            .iter()
            .any(|event| matches!(event, BatchEvent::Error(_))));
        assert!(events
            .iter()
            .any(|event| matches!(event,BatchEvent::Loaded(card,_)if card.id==2)));
    }
}
