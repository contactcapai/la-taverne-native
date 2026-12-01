use crate::{
    adventures::{self, Action, Calendar},
    model,
};
use chrono::{Datelike, TimeZone};
use eframe::egui::{self, Color32, RichText};
use std::{
    io::Read,
    sync::mpsc,
    time::{Duration, Instant},
};
/// One signed-up character's preparation, as known to this PC.
#[derive(Clone, Debug, Default)]
pub struct PrepRow {
    pub name: String,
    pub level: u32,
    /// None: the member does not share it.
    pub prep: Option<crate::group::Prep>,
}
/// What « Préparation » needs: preparations by character GUID, and the dungeon quest lists of
/// the journal (from this PC's relevés): (dungeon name, [(quest id, quest name)]).
#[derive(Clone, Debug, Default)]
pub struct PrepContext {
    pub people: std::collections::BTreeMap<String, PrepRow>,
    pub dungeons: Vec<(String, Vec<(u64, String)>)>,
}
fn same_place(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    !a.is_empty() && !b.is_empty() && (a == b || a.contains(&b) || b.contains(&a))
}
/// One line per signed-up character: durability, lockout on this place, quests to take.
pub fn prep_lines(e: &adventures::Outing, ctx: &PrepContext, now: i64) -> Vec<(String, bool)> {
    let quests = ctx.dungeons.iter().find(|(name, _)| same_place(name, &e.dungeon)).map(|(_, q)| q);
    e.signups
        .iter()
        .filter(|s| s.status != "bench")
        .map(|s| {
            let who = format!("{} (niv. {})", s.character, s.level);
            let Some(prep) = ctx.people.get(&s.guid).and_then(|r| r.prep.as_ref()) else {
                return (format!("{who} : préparation non partagée"), false);
            };
            let mut parts = vec![];
            let mut ready = true;
            if let Some(d) = prep.durability {
                if d < 30 {
                    ready = false;
                    parts.push(format!("durabilité {d} %, à réparer"));
                } else {
                    parts.push(format!("durabilité {d} %"));
                }
            }
            match prep.lockouts.iter().find(|l| l.reset_at > now && same_place(&l.name, &e.dungeon)) {
                Some(l) => {
                    ready = false;
                    let bosses = if l.bosses > 0 { format!(", {}/{} boss", l.killed, l.bosses) } else { String::new() };
                    parts.push(format!("déjà verrouillé{bosses}"));
                }
                None => parts.push("pas de verrou".into()),
            }
            if let Some(quests) = quests {
                let todo: Vec<&str> = quests
                    .iter()
                    .filter(|(id, _)| !prep.done.contains(id) && !prep.active.contains(id))
                    .map(|(_, name)| name.as_str())
                    .collect();
                let active = quests.iter().filter(|(id, _)| prep.active.contains(id)).count();
                if !todo.is_empty() {
                    ready = false;
                    let shown: Vec<&str> = todo.iter().take(4).copied().collect();
                    let more = if todo.len() > 4 { format!(" et {} autre(s)", todo.len() - 4) } else { String::new() };
                    parts.push(format!("quêtes à prendre : {}{more}", shown.join(", ")));
                }
                if active > 0 {
                    parts.push(format!("{active} quête(s) en cours"));
                }
                if todo.is_empty() && active == 0 {
                    parts.push("quêtes du donjon déjà faites".into());
                }
            }
            (format!("{who} : {}", parts.join(" · ")), ready)
        })
        .collect()
}
/// Pause between two automatic refreshes of the group calendar, and after a failed one.
const REFRESH: Duration = Duration::from_secs(60);
const REFRESH_AFTER_FAILURE: Duration = Duration::from_secs(300);
pub struct Planner {
    local: Calendar,
    shared: Calendar,
    pub remote: bool,
    token: String,
    pub status: String,
    worker: Option<mpsc::Receiver<Result<Calendar, String>>>,
    api: String,
    code: String,
    player: String,
    dungeon: String,
    date: String,
    time: String,
    notes: String,
    create: bool,
    role: String,
    /// Group size and role caps of the outing being created; sign-up status.
    size: u32,
    caps: adventures::Caps,
    status_choice: String,
    character: usize,
    month: chrono::NaiveDate,
    day: Option<chrono::NaiveDate>,
    confirm_cancel: Option<String>,
    load_failed: bool,
    /// The running request: (plain listing, started without the player asking).
    pending: (bool, bool),
    next_refresh: Option<Instant>,
    fired: std::collections::BTreeSet<(String, i64)>,
}
impl Default for Planner {
    fn default() -> Self {
        let dir = model::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let (local, status, load_failed) = match Calendar::load(&dir.join("calendar-local.json")) {
            Ok(c) => (c, String::new(), false),
            Err(e) => (
                Calendar::default(),
                format!("Carnet non chargé : {e}"),
                true,
            ),
        };
        let token = identity_token();
        let today = chrono::Local::now().date_naive();
        Self {
            local,
            shared: Calendar::default(),
            remote: false,
            token,
            status,
            worker: None,
            api: String::new(),
            code: String::new(),
            player: String::new(),
            dungeon: String::new(),
            date: today.format("%Y-%m-%d").to_string(),
            time: "21:00".into(),
            notes: String::new(),
            create: false,
            role: "DPS".into(),
            size: 5,
            caps: adventures::Caps::default_for(5),
            status_choice: "yes".into(),
            character: 0,
            month: today.with_day(1).unwrap(),
            day: None,
            confirm_cancel: None,
            load_failed,
            pending: (false, false),
            next_refresh: None,
            fired: Default::default(),
        }
    }
}
/// The player's group identity: a random key kept in a local file, created on first use.
/// It signs calendar sign-ups and the entry published in the group memory.
pub fn identity_token() -> String {
    let dir = model::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let key = dir.join("calendar-identity.txt");
    let token = std::fs::read_to_string(&key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| adventures::actor(s).is_ok())
        .unwrap_or_default();
    if !token.is_empty() {
        return token;
    }
    let fresh = uuid::Uuid::new_v4().to_string();
    if std::fs::write(key, &fresh).is_ok() {
        fresh
    } else {
        String::new()
    }
}
/// Adopts a key copied from another PC. The previous key is kept next to it, never erased.
pub fn replace_identity(token: &str) -> Result<String, String> {
    let token = token.trim().to_string();
    adventures::actor(&token).map_err(|_| "Cette clé de groupe n’est pas valide.".to_string())?;
    let dir = model::data_dir();
    let key = dir.join("calendar-identity.txt");
    if let Ok(previous) = std::fs::read_to_string(&key) {
        if previous.trim() == token {
            return Ok(token);
        }
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        std::fs::write(dir.join(format!("calendar-identity.ancienne-{stamp}.txt")), previous)
            .map_err(|e| format!("Ancienne clé impossible à conserver : {e}"))?;
    }
    std::fs::write(key, &token).map_err(|e| e.to_string())?;
    Ok(token)
}
impl Planner {
    pub fn set_token(&mut self, token: String) {
        self.token = token;
        self.fired.clear();
        self.next_refresh = None;
    }
    pub fn configure(&mut self, api: &str, code: &str, player: &str) {
        if self.api != api || self.code != code {
            self.worker = None;
            self.shared = Calendar::default();
            self.status.clear();
            self.next_refresh = None;
        }
        self.api = api.into();
        self.code = code.into();
        self.player = player.into();
    }
    pub fn plan(&mut self, name: &str) {
        self.dungeon = name.into();
        self.create = true;
    }
    fn request(&mut self, action: Action) {
        self.send(action, false)
    }
    /// Collects a finished request. Returns true while one is still running.
    fn poll_worker(&mut self) -> bool {
        let Some(rx) = &self.worker else { return false };
        let (listing, quiet) = self.pending;
        match rx.try_recv() {
            Ok(result) => {
                self.worker = None;
                self.next_refresh = Some(
                    Instant::now()
                        + if result.is_ok() {
                            REFRESH
                        } else {
                            REFRESH_AFTER_FAILURE
                        },
                );
                match result {
                    Ok(calendar) => {
                        self.shared = calendar;
                        // A refresh must not close a form the player is filling in.
                        if !listing {
                            self.create = false;
                        }
                        if !quiet {
                            self.status = "Calendrier du groupe actualisé.".into()
                        }
                    }
                    Err(error) if !quiet => self.status = error,
                    Err(_) => {}
                }
                false
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.worker = None;
                self.next_refresh = Some(Instant::now() + REFRESH_AFTER_FAILURE);
                if !quiet {
                    self.status = "Connexion interrompue : actualisez avant de réessayer.".into()
                }
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
        }
    }
    /// Called on every application tick, whether or not the calendar is on screen: keeps the
    /// group calendar fresh and returns the reminders that are now due.
    pub fn tick(&mut self) -> Vec<adventures::Reminder> {
        self.poll_worker();
        let group = self.api.starts_with("https://") && !self.code.trim().is_empty();
        if group
            && self.worker.is_none()
            && !self.token.is_empty()
            && self.next_refresh.is_none_or(|at| Instant::now() >= at)
        {
            self.send(Action::List, true);
        }
        let Ok(me) = adventures::actor(&self.token) else {
            return vec![];
        };
        let now = chrono::Utc::now().timestamp();
        let mut due = self.local.due_reminders(&me, now, &mut self.fired);
        due.extend(self.shared.due_reminders(&me, now, &mut self.fired));
        due
    }
    fn send(&mut self, action: Action, quiet: bool) {
        if self.worker.is_some() {
            return;
        }
        if self.token.is_empty() {
            self.status = "Impossible de mémoriser votre identité de calendrier.".into();
            return;
        }
        if !self.remote && !quiet {
            if self.load_failed {
                self.status = "Carnet local illisible : fichier conservé, écriture bloquée.".into();
                return;
            }
            let mut next = self.local.clone();
            self.status = match next
                .apply(
                    &self.token,
                    &self.player,
                    action,
                    chrono::Utc::now().timestamp(),
                )
                .and_then(|_| next.save(&model::data_dir().join("calendar-local.json")))
            {
                Ok(()) => {
                    self.local = next;
                    self.create = false;
                    "Enregistré dans votre carnet local.".into()
                }
                Err(e) => e,
            };
            return;
        }
        let api = self.api.clone();
        let code = self.code.clone();
        let token = self.token.clone();
        let player = self.player.clone();
        self.pending = (matches!(action, Action::List), quiet);
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new().name("calendar".into()).spawn(move||{
            let result=(||->Result<Calendar,String>{
                let root=reqwest::Url::parse(&api).map_err(|_|"Adresse du serveur invalide")?;
                let local=matches!(root.host_str(),Some("localhost"|"127.0.0.1"|"::1"));
                if !(root.scheme()=="https" || local && root.scheme()=="http") || !root.username().is_empty()
                    || root.password().is_some() || root.query().is_some() || root.fragment().is_some() {return Err("Serveur HTTPS requis".into())}
                if code.trim().is_empty(){return Err("Renseignez le code du groupe dans les réglages de connexion.".into())}
                let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(12)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
                let r=client.post(root.join("/v1/calendar").map_err(|e|e.to_string())?).json(&serde_json::json!({"code":code,"token":token,"player":player,"action":action,"features":[adventures::FEATURE]})).send().map_err(|_|"Serveur indisponible. Aucune modification confirmée : actualisez avant de réessayer.".to_string())?;
                let status=r.status();let mut bytes=vec![];r.take(2_000_001).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
                if bytes.len()>2_000_000{return Err("Réponse trop volumineuse".into())}
                if !status.is_success(){return Err(if status.as_u16()==404 {"Le serveur doit être mis à jour pour activer le calendrier partagé.".into()}else{
                    serde_json::from_slice::<serde_json::Value>(&bytes).ok().and_then(|v|v["error"].as_str().map(|s|model::clean_text(s,240))).unwrap_or_else(||format!("Serveur : {status}"))})}
                let c:Calendar=serde_json::from_slice(&bytes).map_err(|_|"Calendrier reçu invalide")?;c.validate()?;Ok(c)
            })();let _=tx.send(result);
        }) {Ok(_)=>{self.worker=Some(rx);if !quiet{self.status="Connexion au calendrier…".into();}},Err(e)=>{self.next_refresh=Some(Instant::now()+REFRESH_AFTER_FAILURE);if !quiet{self.status=e.to_string()}}}
    }
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        characters: &[(String, String, u32)],
        prep: &PrepContext,
        dungeons: &[String],
    ) {
        if self.poll_worker() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        ui.heading("Calendrier des donjons");
        ui.label("Choisissez votre personnage, réservez votre rôle, retrouvez vos compagnons.");
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(self.worker.is_none(), |ui| {
                if ui
                    .selectable_label(!self.remote, "Mon carnet local")
                    .clicked()
                {
                    self.remote = false;
                    self.status.clear();
                }
                if ui
                    .selectable_label(self.remote, "Calendrier du groupe")
                    .clicked()
                {
                    self.remote = true;
                    self.request(Action::List);
                }
                if ui.button("Actualiser").clicked() {
                    self.request(Action::List)
                }
                if ui.button("+ Préparer une sortie").clicked() {
                    self.create = !self.create;
                }
            });
        });
        ui.small(if self.remote {"Partagé avec les membres ayant le code du groupe. Actualisé seul chaque minute ; rappel une heure puis un quart d’heure avant vos sorties."} else {"Carnet privé sur ce PC. Les sorties et inscriptions ici ne sont pas transmises au groupe."});
        if !self.status.is_empty() {
            ui.colored_label(Color32::from_rgb(218, 178, 101), &self.status);
        }
        if self.worker.is_some() && !self.pending.1 {
            ui.spinner();
        }
        if self.create {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.strong("Nouvelle sortie");
                egui::ComboBox::from_id_salt("outing-dungeon")
                    .selected_text(if self.dungeon.is_empty() {
                        "Choisir un donjon"
                    } else {
                        &self.dungeon
                    })
                    .show_ui(ui, |ui| {
                        for name in dungeons {
                            ui.selectable_value(&mut self.dungeon, name.clone(), name);
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut self.dungeon)
                        .hint_text("Donjon (saisie libre possible)")
                        .char_limit(100),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label("Date locale");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.date)
                            .desired_width(100.)
                            .hint_text("AAAA-MM-JJ")
                            .char_limit(10),
                    );
                    ui.label("Heure");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.time)
                            .desired_width(55.)
                            .hint_text("21:00")
                            .char_limit(5),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Groupe");
                    let before = self.size;
                    egui::ComboBox::from_id_salt("outing-size")
                        .selected_text(size_label(self.size))
                        .show_ui(ui, |ui| {
                            for size in adventures::SIZES {
                                ui.selectable_value(&mut self.size, size, size_label(size));
                            }
                        });
                    if self.size != before {
                        self.caps = adventures::Caps::default_for(self.size);
                    }
                    ui.label("Tanks");
                    ui.add(egui::DragValue::new(&mut self.caps.tank).range(0..=self.size));
                    ui.label("Soigneurs");
                    ui.add(egui::DragValue::new(&mut self.caps.heal).range(0..=self.size));
                    ui.label("DPS");
                    ui.add(egui::DragValue::new(&mut self.caps.dps).range(0..=self.size));
                    let total = self.caps.total();
                    if total != self.size {
                        ui.colored_label(Color32::from_rgb(214, 110, 86), format!("{total} / {} places", self.size));
                    }
                });
                ui.add(
                    egui::TextEdit::singleline(&mut self.notes)
                        .hint_text("Rendez-vous, niveau souhaité, objectif…")
                        .char_limit(300)
                        .desired_width(f32::INFINITY),
                );
                if ui
                    .add_enabled(
                        self.worker.is_none(),
                        egui::Button::new(if self.remote {
                            "Publier la sortie au groupe"
                        } else {
                            "Enregistrer dans mon carnet"
                        }),
                    )
                    .clicked()
                {
                    match parse_local(&self.date, &self.time) {
                        Ok(starts) => self.request(Action::Create {
                            dungeon: self.dungeon.trim().into(),
                            starts,
                            notes: self.notes.clone(),
                            size: Some(self.size),
                            caps: Some(self.caps),
                        }),
                        Err(e) => self.status = e,
                    }
                }
            });
        }
        ui.add_space(8.);
        ui.horizontal(|ui| {
            if ui.small_button("<").clicked() {
                if let Some(d) = self.month.checked_sub_months(chrono::Months::new(1)) {
                    self.month = d;
                }
            }
            ui.strong(format!(
                "{} {}",
                [
                    "Janvier",
                    "Février",
                    "Mars",
                    "Avril",
                    "Mai",
                    "Juin",
                    "Juillet",
                    "Août",
                    "Septembre",
                    "Octobre",
                    "Novembre",
                    "Décembre"
                ][self.month.month0() as usize],
                self.month.year()
            ));
            if ui.small_button(">").clicked() {
                if let Some(d) = self.month.checked_add_months(chrono::Months::new(1)) {
                    self.month = d;
                }
            }
            if ui.small_button("Toutes les dates").clicked() {
                self.day = None;
            }
        });
        let events = if self.remote {
            &self.shared
        } else {
            &self.local
        }
        .events
        .clone();
        let offset = self.month.weekday().num_days_from_monday() as i64;
        egui::Grid::new("outing-month")
            .num_columns(7)
            .spacing([6., 3.])
            .show(ui, |ui| {
                for day in ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"] {
                    ui.small(day);
                }
                ui.end_row();
                for cell in 0..42 {
                    let d = self.month + chrono::Duration::days(cell - offset);
                    let n = events
                        .iter()
                        .filter(|e| !e.cancelled && local_date(e.starts) == Some(d))
                        .count();
                    let label = if n > 0 {
                        format!("{} ·{n}", d.day())
                    } else {
                        d.day().to_string()
                    };
                    if ui
                        .add_enabled(
                            d.month() == self.month.month(),
                            egui::Button::new(label)
                                .selected(self.day == Some(d))
                                .min_size(egui::vec2(44., 24.)),
                        )
                        .clicked()
                    {
                        self.day = Some(d);
                        self.date = d.format("%Y-%m-%d").to_string();
                    }
                    if cell % 7 == 6 {
                        ui.end_row();
                    }
                }
            });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("S’inscrire avec");
            self.character = self.character.min(characters.len().saturating_sub(1));
            egui::ComboBox::from_id_salt("outing-character")
                .selected_text(
                    characters
                        .get(self.character)
                        .map(|c| c.0.as_str())
                        .unwrap_or("Importez un personnage"),
                )
                .show_ui(ui, |ui| {
                    for (i, c) in characters.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.character,
                            i,
                            format!("{} · niv. {}", c.0, c.2),
                        );
                    }
                });
            egui::ComboBox::from_id_salt("outing-role")
                .selected_text(&self.role)
                .show_ui(ui, |ui| {
                    for r in adventures::ROLES {
                        ui.selectable_value(&mut self.role, r.into(), r);
                    }
                });
            egui::ComboBox::from_id_salt("outing-status")
                .selected_text(status_label(&self.status_choice))
                .show_ui(ui, |ui| {
                    for st in adventures::STATUSES {
                        ui.selectable_value(&mut self.status_choice, st.into(), status_label(st));
                    }
                });
        });
        let me = adventures::actor(&self.token).unwrap_or_default();
        let shown: Vec<_> = events
            .iter()
            .filter(|e| self.day.is_none_or(|d| local_date(e.starts) == Some(d)))
            .collect();
        if shown.is_empty() {
            ui.add_space(12.);
            ui.label("Aucune sortie prévue. Préparez la première avec vos compagnons.");
        }
        for e in shown {
            ui.push_id(&e.id, |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.strong(RichText::new(&e.dungeon).size(18.));
                    let when = chrono::Local
                        .timestamp_opt(e.starts, 0)
                        .single()
                        .map(|d| d.format("%d/%m à %H:%M").to_string())
                        .unwrap_or_default();
                    ui.label(format!(
                        "{when} · {} · proposé par {} · {} / {} inscrits",
                        size_label(e.size),
                        e.organizer,
                        e.confirmed().count(),
                        e.size
                    ));
                    if !e.notes.is_empty() {
                        ui.label(&e.notes);
                    }
                    let caps = e.caps();
                    for role in adventures::ROLES {
                        let names = e
                            .confirmed()
                            .filter(|s| s.role == role)
                            .map(|s| format!("{} (niv. {}, {})", s.character, s.level, s.player))
                            .collect::<Vec<_>>();
                        let cap = caps.of(role);
                        ui.label(format!(
                            "{role} {}/{cap} : {}",
                            names.len(),
                            if names.is_empty() {
                                "places disponibles".into()
                            } else if names.len() < cap as usize {
                                format!("{} · reste {}", names.join(", "), cap as usize - names.len())
                            } else {
                                names.join(", ")
                            }
                        ));
                    }
                    for (status, title) in [("maybe", "Peut-être"), ("bench", "Remplaçants")] {
                        let names = e
                            .signups
                            .iter()
                            .filter(|s| s.status == status)
                            .map(|s| format!("{} ({}, niv. {}, {})", s.character, s.role, s.level, s.player))
                            .collect::<Vec<_>>();
                        if !names.is_empty() {
                            ui.label(RichText::new(format!("{title} : {}", names.join(", "))).color(Color32::from_rgb(157, 177, 172)));
                        }
                    }
                    if self.remote && !e.cancelled && e.starts > chrono::Utc::now().timestamp() && !e.signups.is_empty() {
                        egui::CollapsingHeader::new("Préparation")
                            .id_salt(("prep", &e.id))
                            .show(ui, |ui| {
                                for (line, ready) in prep_lines(e, prep, chrono::Utc::now().timestamp()) {
                                    ui.label(RichText::new(format!("{} {line}", if ready { "✓" } else { "•" })).color(
                                        if ready { Color32::from_rgb(92, 168, 104) } else { Color32::from_rgb(215, 222, 214) },
                                    ));
                                }
                                ui.small("Quêtes, verrous et durabilité de ceux qui partagent leur préparation (Aventures → fiche du personnage). Quêtes lues dans le journal des donjons de ce PC.");
                            });
                    }
                    if e.cancelled {
                        ui.label("Sortie annulée");
                    } else if e.starts <= chrono::Utc::now().timestamp() {
                        ui.label("Sortie passée");
                    } else {
                        ui.add_enabled_ui(self.worker.is_none(), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(
                                        !characters.is_empty(),
                                        egui::Button::new(
                                            if e.signups.iter().any(|s| s.actor == me) {
                                                "Changer mon inscription"
                                            } else {
                                                "M’inscrire"
                                            },
                                        ),
                                    )
                                    .clicked()
                                {
                                    if let Some(c) = characters.get(self.character) {
                                        self.request(Action::Join {
                                            id: e.id.clone(),
                                            revision: e.revision,
                                            character: c.0.clone(),
                                            guid: c.1.clone(),
                                            level: c.2,
                                            role: self.role.clone(),
                                            status: Some(self.status_choice.clone()),
                                        });
                                    }
                                }
                                if e.signups.iter().any(|s| s.actor == me)
                                    && ui.button("Me désinscrire").clicked()
                                {
                                    self.request(Action::Leave {
                                        id: e.id.clone(),
                                        revision: e.revision,
                                    });
                                }
                                if e.owner == me && ui.small_button("Annuler la sortie…").clicked()
                                {
                                    self.confirm_cancel = Some(e.id.clone());
                                }
                                if self.confirm_cancel.as_ref() == Some(&e.id) {
                                    if ui.button("Confirmer l’annulation").clicked() {
                                        self.request(Action::Cancel {
                                            id: e.id.clone(),
                                            revision: e.revision,
                                        });
                                        self.confirm_cancel = None;
                                    }
                                    if ui.small_button("Garder").clicked() {
                                        self.confirm_cancel = None;
                                    }
                                }
                            });
                        });
                    }
                });
            });
        }
    }
}
fn size_label(size: u32) -> String {
    match size {
        5 => "5 (donjon)".into(),
        n => format!("{n} (raid)"),
    }
}
fn status_label(status: &str) -> &'static str {
    match status {
        "maybe" => "Peut-être",
        "bench" => "Remplaçant",
        _ => "Je viens",
    }
}
fn local_date(t: i64) -> Option<chrono::NaiveDate> {
    chrono::Local
        .timestamp_opt(t, 0)
        .single()
        .map(|d| d.date_naive())
}
fn parse_local(date: &str, time: &str) -> Result<i64, String> {
    let d = chrono::NaiveDateTime::parse_from_str(&format!("{date} {time}"), "%Y-%m-%d %H:%M")
        .map_err(|_| "Date attendue : AAAA-MM-JJ et heure HH:MM")?;
    chrono::Local
        .from_local_datetime(&d)
        .single()
        .map(|t| t.timestamp())
        .ok_or_else(|| {
            "Heure ambiguë ou inexistante au changement d’heure. Choisissez une autre heure.".into()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::group::{Prep, PrepLockout};

    #[test]
    fn preparation_lines_tell_who_is_ready() {
        let now = 1_800_000_000;
        let signup = |guid: &str, status: &str| adventures::Signup {
            actor: guid.into(),
            player: "P".into(),
            character: guid.into(),
            guid: guid.into(),
            role: "DPS".into(),
            level: 41,
            status: status.into(),
        };
        let e = adventures::Outing {
            id: "x".into(),
            revision: 1,
            owner: "o".into(),
            organizer: "Brice".into(),
            dungeon: "Repaire d’Onyxia".into(),
            starts: now + 3600,
            notes: String::new(),
            cancelled: false,
            signups: vec![signup("prêt", "yes"), signup("pas-prêt", "maybe"), signup("muet", "yes"), signup("banc", "bench")],
            size: 40,
            caps: None,
        };
        let mut ctx = PrepContext::default();
        ctx.dungeons.push(("Onyxia".into(), vec![(1, "Clé".into()), (2, "Tête".into())]));
        let mut ready = Prep { captured_at: now, durability: Some(90), ..Default::default() };
        ready.done = vec![1, 2];
        let mut late = Prep { captured_at: now, durability: Some(12), ..Default::default() };
        late.active = vec![1];
        late.lockouts.push(PrepLockout { name: "Repaire d’Onyxia".into(), reset_at: now + 60, players: 40, bosses: 1, killed: 1 });
        for (guid, prep) in [("prêt", Some(ready)), ("pas-prêt", Some(late)), ("muet", None)] {
            ctx.people.insert(guid.into(), PrepRow { name: guid.into(), level: 41, prep });
        }
        let lines = prep_lines(&e, &ctx, now);
        assert_eq!(lines.len(), 3, "substitutes are left out");
        assert!(lines[0].1 && lines[0].0.contains("quêtes du donjon déjà faites") && lines[0].0.contains("pas de verrou"));
        let not = &lines[1].0;
        assert!(!lines[1].1);
        assert!(not.contains("à réparer") && not.contains("déjà verrouillé, 1/1 boss") && not.contains("quêtes à prendre : Tête") && not.contains("1 quête(s) en cours"), "{not}");
        assert!(lines[2].0.ends_with("préparation non partagée") && !lines[2].1);
        // A lockout past its reset no longer counts.
        assert!(prep_lines(&e, &ctx, now + 120)[1].0.contains("pas de verrou"));
    }
}
