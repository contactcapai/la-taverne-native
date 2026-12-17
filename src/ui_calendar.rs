use crate::{
    adventures::{self, Action, Calendar},
    model,
};
use crate::ui_theme::pal;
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
        .filter(|s| s.status != "bench" && s.status != "no")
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
    /// Group size and role caps of the outing being created.
    size: u32,
    caps: adventures::Caps,
    character: usize,
    month: chrono::NaiveDate,
    day: Option<chrono::NaiveDate>,
    confirm_cancel: Option<String>,
    /// The outing whose detail is shown beside the agenda, and whether the month grid is open.
    selected: Option<String>,
    month_open: bool,
    load_failed: bool,
    /// The running request: (plain listing, started without the player asking).
    pending: (bool, bool),
    next_refresh: Option<Instant>,
    fired: std::collections::BTreeSet<(String, i64)>,
    /// The group calendar was shown once on its own; afterwards the player's choice stands.
    group_opened: bool,
    /// The outing (and revision) whose sign-up already filled the character and role lists.
    prefilled: Option<(String, u64)>,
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
            character: 0,
            month: today.with_day(1).unwrap(),
            day: None,
            confirm_cancel: None,
            selected: None,
            month_open: false,
            load_failed,
            pending: (false, false),
            next_refresh: None,
            fired: Default::default(),
            group_opened: false,
            prefilled: None,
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
        // A group is configured: the shared calendar is the one people expect to see first.
        if !self.group_opened && self.api.starts_with("https://") && !self.code.trim().is_empty() {
            self.group_opened = true;
            self.remote = true;
        }
    }
    /// Render checks only: three outings in the local notebook, never saved.
    pub fn preview(&mut self) {
        let now = chrono::Utc::now().timestamp();
        let me = adventures::actor(&self.token).unwrap_or_default();
        let signup = |actor: &str, name: &str, role: &str, level: u32, status: &str| {
            adventures::Signup {
                actor: actor.into(),
                player: name.into(),
                character: name.into(),
                guid: String::new(),
                role: role.into(),
                level,
                status: status.into(),
            }
        };
        let outing = |id: &str, by: &str, dungeon: &str, hours: i64, notes: &str, signups| {
            adventures::Outing {
                id: id.into(),
                revision: 1,
                owner: "demo".into(),
                organizer: by.into(),
                dungeon: dungeon.into(),
                starts: now + hours * 3600,
                notes: notes.into(),
                cancelled: false,
                signups,
                size: 5,
                caps: None,
            }
        };
        self.group_opened = true;
        self.remote = false;
        self.local.events = vec![
            outing(
                "demo-1",
                "Rakho",
                "Profondeurs de Brassenoire",
                3,
                "Rendez-vous devant l’entrée, pierres de soins prêtes.",
                vec![
                    signup("demo-a", "Rakho", "DPS", 31, "yes"),
                    signup("demo-b", "Morgash", "DPS", 30, "yes"),
                    signup(&me, "Groki", "DPS", 31, "yes"),
                    signup("demo-c", "Thalya", "Soigneur", 29, "maybe"),
                    signup("demo-f", "Lunéa", "Soigneur", 31, "no"),
                ],
            ),
            outing(
                "demo-2",
                "Lunéa",
                "Kraal de Tranchebauge",
                4 * 24,
                "",
                vec![
                    signup("demo-d", "Lunéa", "Soigneur", 31, "yes"),
                    signup("demo-e", "Geff", "Tank", 32, "yes"),
                    signup("demo-a", "Rakho", "DPS", 31, "yes"),
                    signup("demo-b", "Morgash", "DPS", 30, "yes"),
                    signup("demo-c", "Thalya", "DPS", 29, "yes"),
                ],
            ),
            outing(
                "demo-3",
                "Geff",
                "Gnomeregan",
                14 * 24,
                "",
                vec![signup("demo-e", "Geff", "Tank", 32, "yes")],
            ),
        ];
    }
    /// The calendar the page shows: the group's once configured, else the local notebook.
    fn shown(&self) -> &Calendar {
        if self.remote {
            &self.shared
        } else {
            &self.local
        }
    }
    /// The next outing in one line, and whether the player answered it, for the room shortcut.
    pub fn next_line(&self) -> Option<String> {
        let now = chrono::Utc::now().timestamp();
        let me = adventures::actor(&self.token).unwrap_or_default();
        let e = self
            .shown()
            .events
            .iter()
            .filter(|e| !e.cancelled && e.starts > now)
            .min_by_key(|e| e.starts)?;
        let hour = chrono::Local
            .timestamp_opt(e.starts, 0)
            .single()
            .map(|d| d.format("%H:%M").to_string())
            .unwrap_or_default();
        Some(format!(
            "{} {hour} · {} · {}",
            relative_day(e.starts, now),
            e.dungeon,
            my_answer(e, &me).0.to_lowercase()
        ))
    }
    /// The month in a window: every outing of the month, what a day holds on hover. Returns
    /// true when a day was clicked; its first outing is then the one selected on the page.
    pub fn month_popup(&mut self, ui: &mut egui::Ui) -> bool {
        let now = chrono::Utc::now().timestamp();
        let today = local_date(now);
        let me = adventures::actor(&self.token).unwrap_or_default();
        let events = self.shown().events.clone();
        ui.horizontal(|ui| {
            if ui.button("‹").on_hover_text("Mois précédent").clicked() {
                if let Some(d) = self.month.checked_sub_months(chrono::Months::new(1)) {
                    self.month = d;
                }
            }
            ui.label(
                RichText::new(format!("{} {}", MONTHS[self.month.month0() as usize], self.month.year()))
                    .font(crate::ui_theme::fantasy_font(20.))
                    .color(pal::GOLD),
            );
            if ui.button("›").on_hover_text("Mois suivant").clicked() {
                if let Some(d) = self.month.checked_add_months(chrono::Months::new(1)) {
                    self.month = d;
                }
            }
            if let Some(first) = today.and_then(|t| t.with_day(1)) {
                if first != self.month && ui.small_button("Aujourd’hui").clicked() {
                    self.month = first;
                }
            }
        });
        ui.small(if self.remote {
            "Calendrier du groupe. Survolez un jour pour le détail, cliquez pour ouvrir la sortie."
        } else {
            "Carnet local. Survolez un jour pour le détail, cliquez pour ouvrir la sortie."
        });
        ui.add_space(4.);
        // A low window (940 × 640) gets shorter days, so the month never covers the action bar.
        let low = ui.ctx().screen_rect().height() < 760.;
        let cell = egui::vec2(86., if low { 46. } else { 62. });
        let offset = self.month.weekday().num_days_from_monday() as i64;
        let mut picked = None;
        egui::Grid::new("room-month").num_columns(7).spacing([4., 4.]).show(ui, |ui| {
            for day in WEEKDAYS {
                ui.label(RichText::new(day).size(12.5).color(pal::MUTED));
            }
            ui.end_row();
            for index in 0..42 {
                let d = self.month + chrono::Duration::days(index - offset);
                if index % 7 == 0 && index >= 28 && d.month() != self.month.month() {
                    break;
                }
                let mut day: Vec<&adventures::Outing> = events
                    .iter()
                    .filter(|e| !e.cancelled && local_date(e.starts) == Some(d))
                    .collect();
                day.sort_by_key(|e| e.starts);
                let inside = d.month() == self.month.month();
                let sense = if day.is_empty() { egui::Sense::hover() } else { egui::Sense::click() };
                let (rect, response) = ui.allocate_exact_size(cell, sense);
                let p = ui.painter_at(rect);
                let hot = response.hovered() && !day.is_empty();
                p.rect_filled(
                    rect,
                    8.,
                    if hot {
                        pal::PANEL.gamma_multiply(1.5)
                    } else if day.is_empty() {
                        pal::WOOD
                    } else {
                        pal::PANEL
                    },
                );
                p.rect_stroke(
                    rect,
                    8.,
                    egui::Stroke::new(1., if today == Some(d) { pal::GOLD } else { pal::LINE }),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    rect.left_top() + egui::vec2(7., 5.),
                    egui::Align2::LEFT_TOP,
                    d.day().to_string(),
                    egui::FontId::proportional(14.),
                    if !inside {
                        pal::LINE
                    } else if today == Some(d) {
                        pal::GOLD
                    } else {
                        pal::TEXT
                    },
                );
                let lines = if low { 1 } else { 2 };
                for (line, e) in day.iter().take(lines).enumerate() {
                    let hour = chrono::Local
                        .timestamp_opt(e.starts, 0)
                        .single()
                        .map(|t| t.format("%H:%M").to_string())
                        .unwrap_or_default();
                    let text = p.layout_no_wrap(
                        format!("{hour} {}", e.dungeon),
                        egui::FontId::proportional(11.5),
                        my_answer(e, &me).1,
                    );
                    p.with_clip_rect(rect.shrink2(egui::vec2(6., 0.)))
                        .galley(rect.left_top() + egui::vec2(7., 23. + 14. * line as f32), text, pal::TEXT);
                }
                if day.len() > lines {
                    p.text(
                        rect.right_top() + egui::vec2(-6., 6.),
                        egui::Align2::RIGHT_TOP,
                        format!("+{}", day.len() - lines),
                        egui::FontId::proportional(11.),
                        pal::MUTED,
                    );
                }
                if !day.is_empty() {
                    let response = response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_ui(|ui| {
                            for e in &day {
                                let hour = chrono::Local
                                    .timestamp_opt(e.starts, 0)
                                    .single()
                                    .map(|t| t.format("%H:%M").to_string())
                                    .unwrap_or_default();
                                ui.label(RichText::new(format!("{hour} · {}", e.dungeon)).color(pal::GOLD));
                                let (answer, color) = my_answer(e, &me);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} / {} inscrits · proposée par {} ·",
                                            e.confirmed().count(),
                                            e.size,
                                            e.organizer
                                        ))
                                        .color(pal::MUTED),
                                    );
                                    ui.label(RichText::new(answer).color(color));
                                });
                            }
                        });
                    if response.clicked() {
                        picked = Some(day[0].id.clone());
                    }
                }
                if index % 7 == 6 {
                    ui.end_row();
                }
            }
        });
        if picked.is_some() {
            self.selected = picked;
            self.day = None;
            self.month_open = false;
            return true;
        }
        false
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
                    // A server from before « Je ne viens pas » refuses that status by name.
                    Err(error) if !quiet => {
                        self.status = if error.contains("Statut d’inscription inconnu") {
                            "« Je ne viens pas » arrive avec la prochaine mise à jour du serveur.".into()
                        } else {
                            error
                        }
                    }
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
                let r=client.post(root.join("/v1/calendar").map_err(|e|e.to_string())?).json(&serde_json::json!({"code":code,"token":token,"player":player,"action":action,"features":[adventures::FEATURE,adventures::FEATURE_DECLINE]})).send().map_err(|_|"Serveur indisponible. Aucune modification confirmée : actualisez avant de réessayer.".to_string())?;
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
        let now = chrono::Utc::now().timestamp();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Prochaines sorties")
                    .font(crate::ui_theme::fantasy_font(20.))
                    .color(pal::GOLD),
            );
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
            });
            if ui
                .selectable_label(self.month_open, "Voir le mois")
                .on_hover_text("Le mois entier, sorties passées comprises")
                .clicked()
            {
                self.month_open = !self.month_open;
                if !self.month_open {
                    self.day = None;
                }
            }
            if ui
                .add_enabled(self.worker.is_none(), egui::Button::new("+ Préparer une sortie"))
                .clicked()
            {
                self.create = !self.create;
            }
        });
        ui.small(if self.remote {"Partagé avec les membres ayant le code du groupe. Actualisé seul chaque minute ; rappel une heure puis un quart d’heure avant vos sorties."} else {"Carnet privé sur ce PC. Les sorties et inscriptions ici ne sont pas transmises au groupe."});
        if !self.status.is_empty() {
            ui.colored_label(Color32::from_rgb(233, 196, 119), &self.status);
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
        let events = if self.remote {
            &self.shared
        } else {
            &self.local
        }
        .events
        .clone();
        if self.month_open {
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
        }
        let me = adventures::actor(&self.token).unwrap_or_default();
        let mut shown: Vec<&adventures::Outing> = events
            .iter()
            .filter(|e| match self.day {
                Some(d) => local_date(e.starts) == Some(d),
                // The agenda keeps what is coming; the month view keeps everything.
                None => self.month_open || (!e.cancelled && e.starts > now - 3 * 3600),
            })
            .collect();
        shown.sort_by_key(|e| e.starts);
        if shown.is_empty() {
            ui.add_space(12.);
            ui.label("Aucune sortie prévue. Préparez la première avec vos compagnons.");
            if !self.month_open && !events.is_empty() {
                ui.small("Les sorties passées ou annulées restent dans « Voir le mois ».");
            }
            return;
        }
        if !shown.iter().any(|e| Some(&e.id) == self.selected.as_ref()) {
            self.selected = shown.first().map(|e| e.id.clone());
        }
        let chosen = shown
            .iter()
            .find(|e| Some(&e.id) == self.selected.as_ref())
            .map(|e| (*e).clone());
        let wide = ui.available_width() > 780.;
        let detail_width = 372.;
        let list_width = if wide {
            ui.available_width() - detail_width - 14.
        } else {
            ui.available_width()
        };
        let mut pick = None;
        let month_open = self.month_open;
        let rows = |ui: &mut egui::Ui, pick: &mut Option<String>| {
            ui.set_width(list_width);
            ui.spacing_mut().item_spacing.y = 8.;
            for e in &shown {
                let on = chosen.as_ref().is_some_and(|c| c.id == e.id);
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(list_width, 66.), egui::Sense::click());
                let lit = response.hovered() || response.has_focus();
                let p = ui.painter_at(rect);
                p.rect_filled(
                    rect,
                    12.,
                    if on {
                        Color32::from_rgb(59, 45, 35)
                    } else if lit {
                        pal::PANEL2
                    } else {
                        pal::PANEL
                    },
                );
                p.rect_stroke(
                    rect,
                    12.,
                    egui::Stroke::new(if on { 1.6_f32 } else { 1. }, if on || lit { pal::GOLD } else { pal::LINE }),
                    egui::StrokeKind::Inside,
                );
                let when = chrono::Local.timestamp_opt(e.starts, 0).single();
                let day_x = rect.left() + 40.;
                if let Some(d) = when {
                    p.text(
                        egui::pos2(day_x, rect.top() + 14.),
                        egui::Align2::CENTER_CENTER,
                        WEEKDAYS[d.weekday().num_days_from_monday() as usize],
                        egui::FontId::proportional(12.),
                        pal::MUTED,
                    );
                    p.text(
                        egui::pos2(day_x, rect.center().y),
                        egui::Align2::CENTER_CENTER,
                        d.day().to_string(),
                        crate::ui_theme::fantasy_font(20.),
                        pal::GOLD,
                    );
                    p.text(
                        egui::pos2(day_x, rect.bottom() - 13.),
                        egui::Align2::CENTER_CENTER,
                        d.format("%H:%M").to_string(),
                        egui::FontId::proportional(12.),
                        pal::TEXT,
                    );
                }
                p.line_segment(
                    [egui::pos2(rect.left() + 78., rect.top() + 10.), egui::pos2(rect.left() + 78., rect.bottom() - 10.)],
                    egui::Stroke::new(1., pal::LINE),
                );
                // Right side first: its width decides how much room the title keeps.
                let mut right = rect.right() - 12.;
                let (mine_text, mine_color) = my_answer(e, &me);
                let confirmed = e.confirmed().count();
                let full = confirmed as u32 >= e.size;
                for (text, color) in [
                    (mine_text.to_string(), mine_color),
                    (format!("{confirmed} / {}", e.size), if full { pal::GREEN } else { pal::EMBER }),
                ] {
                    let galley = p.layout_no_wrap(text, egui::FontId::proportional(12.), color);
                    let pill = egui::Rect::from_min_size(
                        egui::pos2(right - galley.size().x - 16., rect.center().y - 10.),
                        egui::vec2(galley.size().x + 16., 20.),
                    );
                    p.rect_filled(pill, 10., pal::WOOD);
                    p.rect_stroke(pill, 10., egui::Stroke::new(1., color.gamma_multiply(0.55)), egui::StrokeKind::Inside);
                    p.galley(pill.center() - galley.size() / 2., galley, color);
                    right = pill.left() - 6.;
                }
                let text_left = rect.left() + 92.;
                let room = (right - text_left - 6.).max(40.);
                let title = p.layout(
                    e.dungeon.clone(),
                    egui::FontId::proportional(17.),
                    pal::TEXT,
                    f32::INFINITY,
                );
                p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(text_left, rect.top()), egui::pos2(text_left + room, rect.bottom())))
                    .galley(egui::pos2(text_left, rect.top() + 12.), title, pal::TEXT);
                let caps = e.caps();
                let missing = adventures::ROLES
                    .iter()
                    .filter_map(|role| {
                        let taken = e.confirmed().filter(|s| s.role == *role).count() as u32;
                        (caps.of(role) > taken).then(|| format!("{} {}", caps.of(role) - taken, role.to_lowercase()))
                    })
                    .collect::<Vec<_>>();
                let state = if e.cancelled {
                    "Annulée".to_string()
                } else if e.starts <= now {
                    "Passée".to_string()
                } else {
                    relative_day(e.starts, now)
                };
                let line = format!(
                    "{state} · proposée par {} · {}",
                    e.organizer,
                    if missing.is_empty() { "groupe complet".to_string() } else { format!("il manque {}", missing.join(", ")) }
                );
                let sub = p.layout(line, egui::FontId::proportional(12.5), pal::MUTED, f32::INFINITY);
                p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(text_left, rect.top()), egui::pos2(text_left + room, rect.bottom())))
                    .galley(egui::pos2(text_left, rect.top() + 37.), sub, pal::MUTED);
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *pick = Some(e.id.clone());
                }
            }
            if !month_open {
                ui.small("Les sorties passées ou annulées restent dans « Voir le mois ».");
            }
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| rows(ui, &mut pick));
                ui.add_space(6.);
                ui.vertical(|ui| {
                    ui.set_width(detail_width);
                    if let Some(e) = &chosen {
                        self.detail(ui, e, characters, prep, &me, now);
                    }
                });
            });
        } else {
            rows(ui, &mut pick);
            ui.add_space(8.);
            if let Some(e) = &chosen {
                self.detail(ui, e, characters, prep, &me, now);
            }
        }
        if pick.is_some() {
            self.selected = pick;
            self.confirm_cancel = None;
        }
    }
    /// The chosen outing: who comes in which role, then the player's own sign-up.
    fn detail(
        &mut self,
        ui: &mut egui::Ui,
        e: &adventures::Outing,
        characters: &[(String, String, u32)],
        prep: &PrepContext,
        me: &str,
        now: i64,
    ) {
        egui::Frame::new()
            .fill(pal::WOOD)
            .stroke(egui::Stroke::new(1., pal::LINE))
            .corner_radius(12)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.push_id(&e.id, |ui| {
                    let when = chrono::Local
                        .timestamp_opt(e.starts, 0)
                        .single()
                        .map(|d| {
                            format!(
                                "{} {} {} · {}",
                                WEEKDAYS_LONG[d.weekday().num_days_from_monday() as usize],
                                d.day(),
                                MONTHS[d.month0() as usize].to_lowercase(),
                                d.format("%H:%M")
                            )
                        })
                        .unwrap_or_default();
                    ui.label(RichText::new(when).size(12.5).color(pal::MUTED));
                    ui.label(
                        RichText::new(&e.dungeon)
                            .font(crate::ui_theme::fantasy_font(20.))
                            .color(pal::GOLD),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} · proposée par {} · {} / {} inscrits",
                            size_label(e.size),
                            e.organizer,
                            e.confirmed().count(),
                            e.size
                        ))
                        .color(pal::MUTED),
                    );
                    if !e.notes.is_empty() {
                        ui.label(&e.notes);
                    }
                    // The answer comes first: it must stay in view on a small window.
                    if !e.cancelled && e.starts > now {
                        ui.add_space(6.);
                        self.answer(ui, e, characters, me);
                        ui.add_space(4.);
                        ui.separator();
                    }
                    ui.add_space(6.);
                    let caps = e.caps();
                    for role in adventures::ROLES {
                        let cap = caps.of(role) as usize;
                        let taken = e.confirmed().filter(|s| s.role == role).collect::<Vec<_>>();
                        for s in &taken {
                            slot(ui, &format!("{} · niv. {}", s.character, s.level), &s.player, role, s.actor == me);
                        }
                        if cap > taken.len() {
                            let free = cap - taken.len();
                            slot(
                                ui,
                                &if free == 1 { "Place libre".to_string() } else { format!("{free} places libres") },
                                "",
                                role,
                                false,
                            );
                        }
                    }
                    for (status, title) in [("maybe", "Peut-être"), ("bench", "Remplaçants")] {
                        let names = e
                            .signups
                            .iter()
                            .filter(|s| s.status == status)
                            .map(|s| format!("{} ({}, niv. {}, {})", s.character, s.role, s.level, s.player))
                            .collect::<Vec<_>>();
                        if !names.is_empty() {
                            ui.label(RichText::new(format!("{title} : {}", names.join(", "))).color(pal::MUTED));
                        }
                    }
                    let declined = e
                        .signups
                        .iter()
                        .filter(|s| s.status == "no")
                        .map(|s| s.player.as_str())
                        .collect::<Vec<_>>();
                    if !declined.is_empty() {
                        ui.label(
                            RichText::new(format!("Ne viennent pas : {}", declined.join(", ")))
                                .color(pal::MUTED),
                        );
                    }
                    if self.remote && !e.cancelled && e.starts > now && !e.signups.is_empty() {
                        egui::CollapsingHeader::new("Préparation")
                            .id_salt(("prep", &e.id))
                            .show(ui, |ui| {
                                for (line, ready) in prep_lines(e, prep, now) {
                                    ui.label(RichText::new(format!("{} {line}", if ready { "✓" } else { "•" })).color(
                                        if ready { Color32::from_rgb(92, 168, 104) } else { Color32::from_rgb(229, 217, 201) },
                                    ));
                                }
                                ui.small("Quêtes, verrous et durabilité de ceux qui partagent leur préparation (Aventures → fiche du personnage). Quêtes lues dans le journal des donjons de ce PC.");
                            });
                    }
                    if e.cancelled {
                        ui.add_space(6.);
                        ui.label("Sortie annulée");
                    } else if e.starts <= now {
                        ui.add_space(6.);
                        ui.label("Sortie passée");
                    }
                });
            });
    }
    /// The player's own answer to an outing: character, role, then one button per answer.
    fn answer(
        &mut self,
        ui: &mut egui::Ui,
        e: &adventures::Outing,
        characters: &[(String, String, u32)],
        me: &str,
    ) {
        let mine = e.signups.iter().find(|s| s.actor == me);
        // Show the answer already given: its character and role, once per revision.
        let key = (e.id.clone(), e.revision);
        if self.prefilled.as_ref() != Some(&key) {
            self.prefilled = Some(key);
            if let Some(s) = mine.filter(|s| s.status != "no") {
                self.role = s.role.clone();
                if let Some(i) = characters
                    .iter()
                    .position(|c| c.1 == s.guid || c.0 == s.character)
                {
                    self.character = i;
                }
            }
        }
        ui.label(
            RichText::new(match mine {
                Some(s) => format!("Ma réponse : {}", status_label(&s.status)),
                None => "Ma réponse : pas encore donnée".into(),
            })
            .size(12.5)
            .color(pal::MUTED),
        );
        ui.horizontal_wrapped(|ui| {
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
        });
        let signed = mine.is_some();
        let current = mine.map(|s| s.status.clone());
        ui.add_enabled_ui(self.worker.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                // One click answers: the button of the current answer stays lit.
                for status in adventures::STATUSES {
                    let chosen = current.as_deref() == Some(status);
                    // Declining needs no character; the other answers do.
                    let possible = status == "no" || !characters.is_empty();
                    let hint = match status {
                        "maybe" => "Pas sûr : vous ne prenez pas de place dans le groupe",
                        "bench" => "Remplaçant : prêt à venir si une place se libère",
                        "no" => "L’organisateur voit que vous avez répondu non",
                        _ => "Vous prenez une place avec ce personnage et ce rôle",
                    };
                    if ui
                        .add_enabled(
                            possible,
                            egui::Button::new(status_label(status)).selected(chosen),
                        )
                        .on_hover_text(hint)
                        .clicked()
                    {
                        let c = characters.get(self.character).cloned().unwrap_or_else(|| {
                            (self.player.clone(), "sans-personnage".into(), 1)
                        });
                        if !c.0.trim().is_empty() {
                            self.request(Action::Join {
                                id: e.id.clone(),
                                revision: e.revision,
                                character: c.0,
                                guid: c.1,
                                level: c.2,
                                role: self.role.clone(),
                                status: Some(status.into()),
                            });
                        }
                    }
                }
                if signed
                    && ui
                        .small_button("Retirer ma réponse")
                        .on_hover_text("Vous redevenez « pas inscrit »")
                        .clicked()
                {
                    self.request(Action::Leave {
                        id: e.id.clone(),
                        revision: e.revision,
                    });
                }
                if e.owner == me && ui.small_button("Annuler la sortie…").clicked() {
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
}
const WEEKDAYS: [&str; 7] = ["Lun.", "Mar.", "Mer.", "Jeu.", "Ven.", "Sam.", "Dim."];
const WEEKDAYS_LONG: [&str; 7] = ["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche"];
const MONTHS: [&str; 12] = [
    "Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août", "Septembre",
    "Octobre", "Novembre", "Décembre",
];
/// « Ce soir », « Demain », « Dans 4 jours » : how far an outing is, in local days.
/// The player's own answer to an outing, as shown everywhere, with its colour.
fn my_answer(e: &adventures::Outing, me: &str) -> (&'static str, Color32) {
    match e.signups.iter().find(|s| s.actor == me).map(|s| s.status.as_str()) {
        Some("maybe") => ("Peut-être", pal::GOLD),
        Some("bench") => ("Remplaçant", pal::GOLD),
        Some("no") => ("Je ne viens pas", pal::RED),
        Some(_) => ("Je viens", pal::GREEN),
        None => ("Pas inscrit", pal::MUTED),
    }
}
fn relative_day(starts: i64, now: i64) -> String {
    match (local_date(starts), local_date(now)) {
        (Some(day), Some(today)) => match (day - today).num_days() {
            0 => "Aujourd’hui".into(),
            1 => "Demain".into(),
            n if n < 14 => format!("Dans {n} jours"),
            n => format!("Dans {} semaines", n / 7),
        },
        _ => String::new(),
    }
}
/// One line of the composition: who holds the place, or that it is free.
fn slot(ui: &mut egui::Ui, title: &str, player: &str, role: &str, own: bool) {
    let free = player.is_empty();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8., if free { pal::BG } else { pal::PANEL });
    p.rect_stroke(
        rect,
        8.,
        egui::Stroke::new(1., if own { pal::GOLD } else { pal::LINE }),
        egui::StrokeKind::Inside,
    );
    let color = match role {
        "Tank" => Color32::from_rgb(126, 200, 227),
        "Soigneur" => pal::GREEN,
        _ => pal::EMBER,
    };
    let tag = p.layout_no_wrap(
        if own { format!("{role} · vous") } else { role.to_string() },
        egui::FontId::proportional(12.),
        color,
    );
    let pill = egui::Rect::from_min_size(
        egui::pos2(rect.right() - tag.size().x - 24., rect.center().y - 10.),
        egui::vec2(tag.size().x + 16., 20.),
    );
    p.rect_stroke(pill, 10., egui::Stroke::new(1., color.gamma_multiply(0.55)), egui::StrokeKind::Inside);
    p.galley(pill.center() - tag.size() / 2., tag, color);
    let text = if free { title.to_string() } else { format!("{title} — {player}") };
    p.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(pill.left() - 6., rect.bottom())))
        .text(
            egui::pos2(rect.left() + 10., rect.center().y),
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::proportional(14.),
            if free { pal::MUTED } else { pal::TEXT },
        );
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
        "no" => "Je ne viens pas",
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
