use super::*;
use crate::{
    file_picker::PickerKind, item_preview::NativeItemPreviews, remote_images::RemoteImages,
};
use egui::{Color32, RichText, Vec2};
const GOLD: Color32 = Color32::from_rgb(233, 196, 119);
const MUTED: Color32 = Color32::from_rgb(185, 168, 146);
const PANEL: Color32 = Color32::from_rgb(46, 35, 27);
#[derive(Default)]
pub(super) struct View {
    tab: usize,
    page: usize,
    roster_search: String,
    dungeon_search: String,
    dungeon_key: String,
    show_done: bool,
    planner: crate::ui_calendar::Planner,
    talent_codex: crate::ui_talents::TalentCodex,
    images: RemoteImages,
    previews: NativeItemPreviews,
    portraits: std::collections::BTreeMap<String, egui::TextureHandle>,
    /// Guides saved on this PC for the character shown: (GUID, revision read, guides).
    guides: Option<(String, u64, Vec<crate::guides::SavedGuide>)>,
    guide_open: usize,
    guide_copied: bool,
    guide_spec: String,
    guide_request: String,
    /// Every character of the WoW account, from Polestar.
    pub(super) alts: crate::alts::State,
    /// Preparations published in the group memory, by character GUID, and the group revision
    /// they were read at.
    group_preps: (u64, std::collections::BTreeMap<String, crate::ui_calendar::PrepRow>),
}
/// 2 345 678 cuivre -> « 234 po 56 pa 78 pc ».
fn money(copper: u64) -> String {
    let (gold, silver, copper) = (copper / 10_000, copper / 100 % 100, copper % 100);
    let mut parts = vec![];
    if gold > 0 {
        parts.push(format!("{} po", thousands(gold as i64)));
    }
    if gold > 0 || silver > 0 {
        parts.push(format!("{silver} pa"));
    }
    parts.push(format!("{copper} pc"));
    parts.join(" ")
}
/// 12345 -> « 12 345 ».
fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}
/// French label of a character stat, and whether it is a percentage.
fn stat_label(key: &str) -> Option<(&'static str, bool)> {
    Some(match key {
        "health" => ("Points de vie", false),
        "armor" => ("Armure", false),
        "defense" => ("Défense", false),
        "dodge" => ("Esquive", true),
        "parry" => ("Parade", true),
        "block" => ("Blocage", true),
        "blockValue" => ("Valeur de blocage", false),
        "strength" => ("Force", false),
        "agility" => ("Agilité", false),
        "stamina" => ("Endurance", false),
        "intellect" => ("Intelligence", false),
        "spirit" => ("Esprit", false),
        _ => return None,
    })
}
/// Colour of a reputation standing (1 Haï … 8 Exalté).
fn standing_color(standing: u32) -> Color32 {
    match standing {
        0..=3 => Color32::from_rgb(196, 92, 72),
        4 => Color32::from_rgb(200, 170, 80),
        _ => Color32::from_rgb(92, 168, 104),
    }
}
const WORN: Color32 = Color32::from_rgb(214, 110, 86);
/// « PALADIN » -> « Paladin ».
fn class_label(token: &str) -> String {
    match token {
        "WARRIOR" => "Guerrier",
        "PALADIN" => "Paladin",
        "HUNTER" => "Chasseur",
        "ROGUE" => "Voleur",
        "PRIEST" => "Prêtre",
        "SHAMAN" => "Chaman",
        "MAGE" => "Mage",
        "WARLOCK" => "Démoniste",
        "DRUID" => "Druide",
        other => other,
    }
    .to_string()
}
/// The colour players know each class by.
fn class_color(token: &str) -> Color32 {
    let (r, g, b) = match token {
        "WARRIOR" => (199, 156, 110),
        "PALADIN" => (245, 140, 186),
        "HUNTER" => (171, 212, 115),
        "ROGUE" => (255, 245, 105),
        "PRIEST" => (240, 240, 240),
        "SHAMAN" => (70, 150, 235),
        "MAGE" => (105, 204, 240),
        "WARLOCK" => (160, 142, 214),
        "DRUID" => (255, 125, 10),
        _ => return MUTED,
    };
    Color32::from_rgb(r, g, b)
}
/// The level in a round medallion ringed by the class colour; the gold arc is the way to the
/// next level.
fn level_medallion(ui: &mut egui::Ui, level: u32, progress: Option<f32>, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(58.), egui::Sense::hover());
    let painter = ui.painter();
    let (centre, radius) = (rect.center(), 26.);
    painter.circle_filled(centre, radius, Color32::from_rgb(24, 18, 14));
    painter.circle_stroke(centre, radius, egui::Stroke::new(3.0_f32, Color32::from_rgb(74, 58, 45)));
    if let Some(progress) = progress.filter(|p| *p > 0.) {
        let steps = (progress.clamp(0., 1.) * 48.).ceil().max(1.) as usize;
        let points = (0..=steps)
            .map(|i| {
                let angle = std::f32::consts::TAU * progress.clamp(0., 1.) * i as f32 / steps as f32
                    - std::f32::consts::FRAC_PI_2;
                centre + radius * Vec2::new(angle.cos(), angle.sin())
            })
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(3.0_f32, GOLD)));
    }
    painter.circle_stroke(centre, radius - 5., egui::Stroke::new(1.5_f32, color));
    painter.text(
        centre,
        egui::Align2::CENTER_CENTER,
        level.to_string(),
        crate::ui_theme::fantasy_font(21.),
        Color32::from_rgb(244, 234, 219),
    );
    response
}
/// Coloured words on one line, as a single label.
fn words(ui: &mut egui::Ui, parts: &[(String, Color32)]) {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Body.resolve(ui.style());
    for (i, (text, color)) in parts.iter().enumerate() {
        job.append(text, if i > 0 { 6. } else { 0. }, egui::TextFormat::simple(font.clone(), *color));
    }
    ui.label(job);
}
/// « 32 po 85 pa 96 pc », each coin in its metal.
fn coins(ui: &mut egui::Ui, copper: u64) {
    let (gold, silver, rest) = (copper / 10_000, copper / 100 % 100, copper % 100);
    let mut parts = vec![];
    if gold > 0 {
        parts.push((format!("{} po", thousands(gold as i64)), Color32::from_rgb(244, 203, 92)));
    }
    if gold > 0 || silver > 0 {
        parts.push((format!("{silver} pa"), Color32::from_rgb(205, 207, 214)));
    }
    parts.push((format!("{rest} pc"), Color32::from_rgb(208, 137, 92)));
    words(ui, &parts);
}
/// A small rounded tag, as for a profession and its rank.
fn chip(ui: &mut egui::Ui, text: &str, rank: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(60, 46, 36))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.label(RichText::new(text).small());
            ui.label(RichText::new(rank).small().color(GOLD));
        });
}
fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(10)
        .inner_margin(12)
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(91, 73, 58)))
}
/// One character of the account, as Polestar last saw it.
fn alt_card(view: &mut View, ui: &mut egui::Ui, a: &crate::alts::Alt, sex: Option<Option<u8>>, height: f32) -> f32 {
    let tracked = sex.is_some();
    let color = class_color(&a.class);
    let mut natural = 0.;
    panel().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            let progress = (a.xp_max > 0).then(|| a.xp as f32 / a.xp_max as f32);
            let hint = match progress {
                Some(p) => format!("Niveau {} · {} % vers le niveau suivant", a.level, (p * 100.) as u32),
                None => format!("Niveau {}", a.level),
            };
            if crate::avatars::find(&a.race, &a.class, sex.flatten()).is_some() {
                if let Some(response) = view.portrait(ui, &a.class, &a.race, sex.flatten(), Vec2::splat(64.)) {
                    let rect = response.rect;
                    let painter = ui.painter();
                    painter.rect_stroke(rect, 8, egui::Stroke::new(1.5_f32, color), egui::StrokeKind::Inside);
                    // The level, on a small seal at the corner of the portrait.
                    let seal = rect.right_bottom() - Vec2::splat(7.);
                    painter.circle_filled(seal, 13., Color32::from_rgb(24, 18, 14));
                    painter.circle_stroke(seal, 13., egui::Stroke::new(1.5_f32, GOLD));
                    painter.text(seal, egui::Align2::CENTER_CENTER, a.level.to_string(), crate::ui_theme::fantasy_font(14.), Color32::from_rgb(244, 234, 219));
                    response.on_hover_text(hint);
                }
                ui.add_space(6.);
            } else {
                level_medallion(ui, a.level, progress, color).on_hover_text(hint);
            }
            ui.add_space(4.);
            ui.vertical(|ui| {
                ui.add_space(4.);
                ui.label(RichText::new(&a.name).font(crate::ui_theme::fantasy_font(21.)).color(GOLD));
                let mut parts = vec![(class_label(&a.class), color)];
                if let Some(p) = progress {
                    parts.push((format!("· {} % du niveau", (p * 100.) as u32), MUTED));
                }
                words(ui, &parts);
            });
        });
        ui.add_space(6.);
        egui::Grid::new(("alt", &a.name, &a.realm)).num_columns(2).spacing([14., 5.]).min_row_height(0.).show(ui, |ui| {
            let label = |ui: &mut egui::Ui, text: &str| {
                ui.label(RichText::new(text).color(MUTED).small());
            };
            label(ui, "Bourse");
            coins(ui, a.money);
            ui.end_row();
            if !a.zone.is_empty() {
                label(ui, "Lieu");
                let mut parts = vec![(a.zone.clone(), ui.visuals().text_color())];
                if a.resting {
                    parts.push(("· au repos".into(), Color32::from_rgb(155, 214, 132)));
                }
                words(ui, &parts);
                ui.end_row();
            }
            if a.rested > 0 {
                label(ui, "Repos");
                ui.label(format!("{} xp en réserve", thousands(a.rested as i64)));
                ui.end_row();
            }
            if let Some(date) = chrono::DateTime::from_timestamp(a.seen, 0).filter(|_| a.seen > 0) {
                label(ui, "Vu le");
                ui.label(date.with_timezone(&chrono::Local).format("%d/%m à %H:%M").to_string());
                ui.end_row();
            }
        });
        if !a.professions.is_empty() {
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6., 6.);
                for (name, rank) in &a.professions {
                    chip(ui, name, &rank.to_string());
                }
            });
        }
        if !tracked {
            ui.add_space(4.);
            ui.small(RichText::new("Pas encore relevé par La Taverne").color(MUTED));
        }
        natural = ui.min_rect().height();
        if height > natural + 0.5 {
            ui.add_space((height - natural - ui.spacing().item_spacing.y).max(0.));
        }
    });
    natural
}
pub(super) fn display_name(source: &Source, s: &Snapshot) -> String {
    // The current export records UnitFullName's first value only. The saved-variable
    // character folder supplies the visible surname; never use it as a server ID.
    let folder = source
        .path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if folder.starts_with(&format!("{}-", s.name)) {
        folder.replace('-', " ")
    } else {
        s.name.clone()
    }
}
fn age(s: &Snapshot) -> String {
    let minutes = (chrono::Utc::now().timestamp() - s.captured_at).max(0) / 60;
    match minutes {
        0 => "Relevé à l'instant".into(),
        1..=59 => format!("Dernier relevé il y a {minutes} min"),
        60..=1439 => format!("Dernier relevé il y a {} h", minutes / 60),
        _ => format!("Dernier relevé il y a {} j", minutes / 1440),
    }
}
fn elsewhere_age(captured_at: i64) -> String {
    let minutes = (chrono::Utc::now().timestamp() - captured_at).max(0) / 60;
    match minutes {
        0..=59 => "Relevé il y a moins d’une heure".into(),
        60..=1439 => format!("Relevé il y a {} h", minutes / 60),
        _ => format!("Relevé il y a {} j", minutes / 1440),
    }
}
impl AddonPanel {
    /// `fold` : on the characters page the block closes itself once the addon is up to date.
    fn installation_controls(&mut self, ui: &mut egui::Ui, picker_busy: bool, fold: bool) -> Option<PickerKind> {
        let mut browse=None;
        let settled = fold
            && self.outdated_addon().is_none()
            && self.installation.is_none()
            && self.install_waiting.is_none()
            && self.install_status.is_empty();
        if let Some(installed) = self.installed_addon.clone().filter(|_| settled) {
            let mut inner = None;
            egui::CollapsingHeader::new(RichText::new(format!("Addon La Taverne {installed} installé dans WoW, à jour")).color(MUTED))
                .id_salt("addon-install-folded")
                .show(ui, |ui| inner = self.installation_block(ui, picker_busy));
            ui.add_space(6.);
            return inner;
        }
        browse = self.installation_block(ui, picker_busy);
        ui.add_space(8.);
        browse
    }
    fn installation_block(&mut self, ui: &mut egui::Ui, picker_busy: bool) -> Option<PickerKind> {
        let mut browse=None;
        panel().show(ui, |ui| {
            ui.strong("L'addon La Taverne dans votre jeu");
            ui.label("Fermez WoW. Choisissez son dossier : La Taverne installe l'addon au bon endroit.");
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!picker_busy && self.installation.is_none(), egui::Button::new("Installer / mettre à jour l'addon WoW")).clicked() {
                    if let Some(folder)=self.saved.wow_folder.clone() { self.install_addon(folder); }
                    else { browse=Some(PickerKind::InstallAddon); }
                }
                if self.saved.wow_folder.is_some() && ui.add_enabled(!picker_busy && self.installation.is_none(), egui::Button::new("Choisir un autre dossier WoW")).clicked() { browse=Some(PickerKind::InstallAddon); }
            });
            if self.installation.is_some() { ui.spinner(); }
            if self.install_waiting.is_some() && ui.small_button("Annuler la mise à jour en attente").clicked() { self.cancel_waiting_install(); }
            if !self.install_status.is_empty() { ui.colored_label(GOLD,RichText::new(&self.install_status).strong()); }
            let bundled=crate::addon_install::bundled_version();
            match (&self.installed_addon,self.outdated_addon()) {
                (_,Some((installed,_)))=>{ui.colored_label(GOLD,format!("Addon installé dans WoW : {installed} · version de l’application : {bundled}. Mise à jour à faire."));}
                (Some(installed),None)=>{ui.small(format!("Addon installé dans WoW : {installed}, à jour."));}
                (None,None)=>{if self.saved.wow_folder.is_some(){ui.small(format!("Aucun addon La Taverne trouvé dans ce dossier. Version de l’application : {bundled}."));}}
            }
            if let Some(folder)=&self.saved.wow_folder { ui.small(format!("Votre WoW : {}",folder.display())); }
            ui.small("Addon inclus dans l'application. Les anciennes versions sont sauvegardées ; vos personnages et les autres addons sont conservés.");
        });
        browse
    }
    /// Grimoire: personal archive of every capture and of Auctionator's prices, on this PC only.
    fn grimoire_controls(&mut self, ui: &mut egui::Ui, picker_busy: bool) -> Option<PickerKind> {
        let mut browse = None;
        panel().show(ui, |ui| {
            ui.strong("Grimoire : archive de mes relevés");
            ui.label("Chaque nouveau relevé est copié, daté, dans un dossier de votre choix, avec un état fusionné (etat_actuel.json) et les prix d’Auctionator. Rien n’est envoyé ni écrit dans le jeu.");
            let mut enabled = self.saved.grimoire.enabled;
            if ui.checkbox(&mut enabled, "Archiver mes relevés et les prix Auctionator").changed() {
                if enabled && self.saved.grimoire.folder.is_none() {
                    browse = Some(PickerKind::ArchiveFolder);
                } else {
                    self.set_archive_enabled(enabled);
                }
            }
            ui.horizontal_wrapped(|ui| {
                match &self.saved.grimoire.folder {
                    Some(folder) => { ui.small(format!("Dossier : {}", folder.display())); }
                    None => { ui.small("Aucun dossier choisi."); }
                }
                if ui.add_enabled(!picker_busy, egui::Button::new("Choisir le dossier…").small()).clicked() {
                    browse = Some(PickerKind::ArchiveFolder);
                }
            });
            if self.saved.grimoire.enabled {
                if self.grimoire.busy() { ui.spinner(); }
                match &self.grimoire.last_archived {
                    Some(path) => { ui.small(format!("Dernier relevé archivé : {} ({} cette session).",
                        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), self.grimoire.archived_count)); }
                    None => { ui.small("Relevés déjà archivés ; le prochain le sera à votre déconnexion ou /reload."); }
                }
                if self.saved.wow_folder.is_none() {
                    ui.small("Prix Auctionator : connectez d’abord le dossier de WoW.");
                } else if self.grimoire.auction.is_empty() {
                    ui.small("Prix Auctionator : lus dès que son fichier change (déconnexion ou /reload avec Auctionator actif).");
                } else {
                    ui.small(format!("Prix Auctionator lus : {}.", self.grimoire.auction.join(" · ")));
                }
                if !self.grimoire.error.is_empty() { ui.colored_label(GOLD, &self.grimoire.error); }
                ui.add_space(4.);
                let reachable = self.grimoire.reachable();
                let mut send = self.saved.grimoire.send;
                if ui.add_enabled(reachable, egui::Checkbox::new(&mut send, "Envoyer aussi au Grimoire (serveur du groupe, données privées)")).changed() {
                    self.saved.grimoire.send = send;
                    self.save();
                }
                if !reachable {
                    ui.small("Clé du Grimoire absente : fichier grimoire.key dans le dossier de données de La Taverne.");
                } else if self.saved.grimoire.send {
                    if ui.add_enabled(!self.grimoire.busy(), egui::Button::new("Envoyer maintenant").small()).clicked() {
                        self.grimoire.send_everything();
                    }
                    if !self.grimoire.last_sent.is_empty() { ui.small(&self.grimoire.last_sent); }
                }
            }
        });
        ui.add_space(8.);
        browse
    }
    /// The group memory changed: keep each published character's preparation (by GUID).
    pub fn observe_group(&mut self, group: &crate::group::Group, revision: u64) {
        if self.view.group_preps.0 == revision && revision != 0 {
            return;
        }
        let mut people = std::collections::BTreeMap::new();
        for c in group.members.iter().flat_map(|m| m.characters.iter()) {
            let guid = c.key.split_once(':').map(|(_, g)| g).unwrap_or(&c.key).to_string();
            people.insert(guid, crate::ui_calendar::PrepRow { name: c.name.clone(), level: c.level, prep: c.prep.clone() });
        }
        self.view.group_preps = (revision, people);
    }
    /// The group's preparations, this PC's own characters (always known here, shared or not)
    /// and the dungeon quest lists of this PC's journal.
    fn prep_context(&self) -> crate::ui_calendar::PrepContext {
        let now = chrono::Utc::now().timestamp();
        let mut ctx = crate::ui_calendar::PrepContext { people: self.view.group_preps.1.clone(), dungeons: vec![] };
        let mut seen = std::collections::BTreeSet::new();
        for s in self.saved.sources.iter().filter_map(|s| s.snapshot.as_ref()) {
            ctx.people.insert(
                s.guid.clone(),
                crate::ui_calendar::PrepRow { name: s.name.clone(), level: s.level, prep: Some(super::prep_of(s, now)) },
            );
            for d in &s.dungeons {
                if seen.insert(d.name.to_lowercase()) {
                    ctx.dungeons.push((d.name.clone(), d.quests.iter().map(|q| (q.id, q.name.clone())).collect()));
                }
            }
        }
        ctx
    }
    pub fn configure_calendar(&mut self, api: &str, code: &str, player: &str) {
        if self.grimoire.api != api {
            self.grimoire.api = api.to_string();
        }
        self.view.planner.configure(api, code, player);
        self.view.talent_codex.configure(api, code);
    }
    pub fn set_identity(&mut self, token: String) {
        self.view.planner.set_token(token);
    }
    pub fn calendar_tick(&mut self) -> Vec<crate::adventures::Reminder> {
        self.view.planner.tick()
    }
    /// The next outing in one line, for the shortcut in the room.
    pub fn calendar_next_line(&self) -> Option<String> {
        self.view.planner.next_line()
    }
    /// The month window opened from the room. True when a day was clicked: the notebook is
    /// then set on the calendar page, with that day's outing selected.
    pub fn calendar_month_popup(&mut self, ui: &mut egui::Ui) -> bool {
        let picked = self.view.planner.month_popup(ui);
        if picked {
            self.view.page = 3;
        }
        picked
    }
    pub fn open_calendar_page(&mut self) {
        self.view.page = 3;
    }
    pub fn show_legacy(&self) -> bool {
        self.view.page == 4
    }
    /// Render checks only.
    pub(crate) fn preview_planner(&mut self) {
        self.view.planner.preview();
    }
    /// Render checks only: the character sheet on its talents, with a few points placed by
    /// row and column (no spell number, as an older capture would have them).
    pub(crate) fn preview_talents(&mut self) {
        self.view.page = 1;
        self.view.tab = 4;
        let tree = |tab: u32, name: &str, held: &[(u32, u32, u32, u32)]| crate::addon::TalentTree {
            tab,
            name: name.into(),
            points: held.iter().map(|h| h.2).sum(),
            talents: held
                .iter()
                .map(|(tier, column, rank, max_rank)| crate::addon::Talent {
                    tier: *tier,
                    column: *column,
                    rank: *rank,
                    max_rank: *max_rank,
                    ..Default::default()
                })
                .collect(),
        };
        for source in &mut self.saved.sources {
            if let Some(s) = &mut source.snapshot {
                s.talents = vec![
                    tree(1, "Affliction", &[(1, 2, 5, 5), (1, 3, 5, 5), (2, 2, 2, 2), (3, 2, 2, 3)]),
                    tree(2, "Démonologie", &[(1, 1, 2, 2)]),
                    tree(3, "Destruction", &[]),
                ];
            }
        }
        self.rebuild_snapshot_cache();
    }
    pub(crate) fn preview_tab(&mut self, index: usize) {
        self.view.page = if index < 3 {
            1
        } else if index == 5 {
            0
        } else {
            index - 1
        };
        self.view.tab = index.min(2);
    }
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        picker_busy: bool,
        card: Option<&Card>,
    ) -> (Option<PickerKind>, Option<Snapshot>) {
        let mut browse = None;
        let mut apply = None;
        self.view.previews.poll();
        // The notebook's own tabs, then one scrolling page.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Carnet d’aventures").font(crate::ui_theme::fantasy_font(24.)).color(GOLD));
            ui.add_space(8.);
            use crate::ui_shortcuts::Glyph;
            for (index, label, glyph) in [
                (0, "Mes personnages", Glyph::Person),
                (2, "Donjons et quêtes", Glyph::Gate),
                (3, "Calendrier", Glyph::Calendar),
                (4, "Réglages", Glyph::Gear),
            ] {
                let on = self.view.page == index || (index == 0 && self.view.page == 1);
                // Room for the icon is kept by the leading spaces; it is painted over them.
                let tab = ui.add(egui::Button::new(format!("         {label}")).selected(on).corner_radius(16));
                crate::ui_shortcuts::glyph(
                    ui.painter(),
                    egui::Rect::from_center_size(tab.rect.left_center() + Vec2::new(20., 0.), Vec2::splat(21.)),
                    glyph,
                    None,
                );
                let tab = match index {
                    3 => tab.on_hover_text("Calendrier des sorties"),
                    4 => tab.on_hover_text("Connexion, addon et réglages"),
                    _ => tab,
                };
                if tab.clicked() {
                    self.view.page = index;
                }
            }
        });
        ui.add_space(6.);
        let height = ui.available_height().max(200.);
        let width = ui.available_width().max(250.);
        {
            {
                egui::ScrollArea::vertical().id_salt(("adventure-content",self.view.page)).auto_shrink([false,false]).max_height(height).show(ui,|ui|{
                    ui.set_width((width-12.).max(230.));
                    match self.view.page {
                        0|1=>{
                            if self.character_cards(ui) && !picker_busy { browse=Some(PickerKind::WowFolder); }
                            ui.add_space(10.);
                            if self.view.page==1 {
                                let chosen=self.selected.clone().filter(|path|self.saved.sources.iter().any(|s|&s.path==path));
                                if let Some(path)=chosen {
                                    ui.horizontal_wrapped(|ui|{
                                        if ui.button("Préparer un donjon").clicked(){self.view.page=2;}
                                        if self.saved.main.as_ref()!=Some(&path) && ui.button("Définir comme principal").clicked(){self.saved.main=Some(path.clone());self.save();}
                                    });
                                }
                                apply=self.draw_character_detail(ui,card);
                            } else {
                                if let Some(kind)=self.installation_controls(ui,picker_busy,true) { browse=Some(kind); }
                                ui.horizontal_wrapped(|ui|{
                                    if ui.add_enabled(self.worker.is_none()&&self.discovery.is_none(),egui::Button::new("Actualiser les relevés")).clicked(){self.refresh_or_discover();}
                                    if self.worker.is_some()||self.discovery.is_some(){ui.spinner();}
                                    if !self.status.is_empty(){ui.colored_label(GOLD,&self.status);}
                                });
                                ui.add_space(8.);
                                let elsewhere=self.elsewhere();
                                if self.saved.sources.is_empty(){panel().show(ui,|ui|{ui.strong("Bienvenue dans votre carnet d’aventures");ui.label("Activez La Taverne en jeu, cliquez sur sa chope puis sur Actualiser. Connectez ensuite le dossier de WoW ici.");ui.small("Chaque reroll apparaît après son premier relevé en jeu.");if elsewhere.is_empty(){ui.small("Déjà des personnages publiés depuis un autre PC ? Collez votre clé de groupe dans Réglages → Mémoire du groupe : ils reviennent ici avec leurs métiers et leurs recettes.");}});ui.add_space(8.);}
                                self.view.alts.poll(self.saved.wow_folder.as_deref());
                                self.draw_alts(ui);
                                if !elsewhere.is_empty(){
                                    let count=if ui.available_width()>1100. {3}else if ui.available_width()>720. {2}else{1};
                                    ui.add_space(4.);
                                    ui.heading("Retrouvés dans la mémoire du groupe");
                                    ui.label(RichText::new("Publiés depuis un autre PC avec votre clé de groupe. Métiers et recettes sont disponibles dans l’Atelier ; l’équipement et les sacs restent sur le PC d’origine.").color(MUTED));
                                    ui.add_space(8.);
                                    for row in elsewhere.chunks(count) {
                                        ui.columns(count,|cols|{for (i,character) in row.iter().enumerate(){self.elsewhere_card(&mut cols[i],character);}});
                                        ui.add_space(8.);
                                    }
                                }
                            }
                        }
                        2=>self.draw_dungeons(ui),
                        3=>{
                            let chars=self.saved.sources.iter().filter_map(|src|src.snapshot.as_ref().map(|s|(display_name(src,s),format!("{}:{}",s.realm,s.guid),s.level))).collect::<Vec<_>>();
                            let names=self.saved.sources.iter().filter_map(|s|s.snapshot.as_ref()).flat_map(|s|s.dungeons.iter().map(|d|d.name.clone())).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
                            let ctx=self.prep_context();
                            self.view.planner.draw(ui,&chars,&ctx,&names);
                        }
                        _=>{
                            if let Some(kind)=self.installation_controls(ui,picker_busy,false) { browse=Some(kind); }
                            ui.heading("Connexion à WoW");
                            ui.label("Les personnages, sacs et quêtes sont lus sur ce PC.");
                            if ui.add_enabled(!picker_busy,egui::Button::new("Choisir le dossier World of Warcraft")).clicked(){browse=Some(PickerKind::WowFolder);}
                            if ui.checkbox(&mut self.saved.automatic,"Lire automatiquement les nouveaux relevés").changed(){self.save();}
                            ui.label("En jeu : la chope La Taverne permet d’enregistrer le relevé en rechargeant l’interface.");
                            if ui.button("Copier /taverne capture").clicked(){ui.ctx().copy_text("/taverne capture".into());}
                            ui.small("Pour les quêtes, activez aussi Dungeon Journal et la nouvelle version de l’addon La Taverne.");
                            if !self.status.is_empty(){ui.colored_label(GOLD,&self.status);}
                            ui.add_space(8.);
                            if let Some(kind)=self.grimoire_controls(ui,picker_busy){browse=Some(kind);}
                            ui.collapsing("Fichiers et options avancées",|ui|{
                                if let Some(root)=&self.saved.wow_folder{ui.small(root.display().to_string());}
                                if ui.add_enabled(!picker_busy,egui::Button::new("Importer une sauvegarde manuellement")).clicked(){browse=Some(PickerKind::AddonSave);}
                                if let Some(path)=self.selected.clone(){ui.small(path.display().to_string());if ui.button("Retirer ce personnage du suivi local").clicked(){self.saved.sources.retain(|s|s.path!=path);self.saved.shared.retain(|p|p!=&path);if self.saved.main.as_ref()==Some(&path){self.saved.main=None;}self.selected=self.saved.sources.first().map(|s|s.path.clone());self.rebuild_snapshot_cache();self.save();}}
                            });
                        }
                    }
                });
            }
        }
        (browse, apply)
    }
    /// The player's characters as cards. Returns true when « connect a character » was clicked.
    fn character_cards(&mut self, ui: &mut egui::Ui) -> bool {
        let mut connect = false;
        let mut sources = self.saved.sources.clone();
        sources.sort_by_key(|s| {
            (
                self.saved.main.as_ref() != Some(&s.path),
                s.snapshot.as_ref().map(|s| s.name.clone()).unwrap_or_default(),
            )
        });
        if sources.len() > 8 {
            ui.add(
                egui::TextEdit::singleline(&mut self.view.roster_search)
                    .hint_text("Nom, classe ou métier…")
                    .desired_width(240.),
            );
            ui.add_space(6.);
        } else {
            self.view.roster_search.clear();
        }
        let query = self.view.roster_search.to_lowercase();
        let size = Vec2::new(176., 176.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12., 12.);
            for source in sources {
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
                let Some(s) = &source.snapshot else {
                    ui.painter().rect_filled(rect, 12., PANEL);
                    let mut inside = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect.shrink(10.))
                            .layout(egui::Layout::top_down(egui::Align::Center)),
                    );
                    inside.add(egui::Label::new(RichText::new(source.path.parent().and_then(|p| p.parent()).and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy()).color(GOLD)).selectable(false).wrap());
                    inside.add(egui::Label::new(RichText::new(&source.error).small()).selectable(false).wrap());
                    continue;
                };
                let name = display_name(&source, s);
                if !format!("{} {} {}", name, s.class_name, s.professions.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(" ")).to_lowercase().contains(&query) {
                    continue;
                }
                let chosen = self.view.page == 1 && self.selected.as_ref() == Some(&source.path);
                let lit = response.hovered() || response.has_focus();
                // Brice's wood-and-brass frame: full colour when chosen or under the mouse.
                crate::ui_shortcuts::frame(
                    ui.painter(),
                    rect,
                    30.,
                    if chosen { Color32::WHITE } else if lit { Color32::from_gray(225) } else { Color32::from_gray(165) },
                );
                let mut inside = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(Vec2::new(16., 13.)))
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                inside.spacing_mut().item_spacing.y = 3.;
                self.view.portrait(&mut inside, s.portrait_class(), s.portrait_race(), s.sex, Vec2::splat(72.));
                inside.add(egui::Label::new(RichText::new(&name).size(16.).color(GOLD)).selectable(false).truncate());
                // The class in its own colour, as in the game, and a bar of that colour on the card.
                let class = class_color(&s.class_token());
                ui.painter().rect_filled(
                    egui::Rect::from_center_size(rect.center_top() + Vec2::new(0., 108.5), Vec2::new(46., 2.)),
                    1.,
                    class,
                );
                let mut line = egui::text::LayoutJob::default();
                let part = |color| egui::TextFormat { font_id: egui::FontId::proportional(12.5), color, ..Default::default() };
                line.append(&format!("Niv. {} · {} · ", s.level, s.race), 0., part(MUTED));
                line.append(&s.class_name, 0., part(class));
                inside.add(egui::Label::new(line).selectable(false).truncate());
                let mut trades = s.professions.iter().filter(|p| p.max_rank > 0).collect::<Vec<_>>();
                trades.sort_by_key(|p| std::cmp::Reverse(p.rank));
                if !trades.is_empty() {
                    let text = trades.iter().take(2).map(|p| format!("{} {}", p.name, p.rank)).collect::<Vec<_>>().join(" · ");
                    inside.add(egui::Label::new(RichText::new(text).size(12.).color(Color32::from_rgb(229, 217, 201))).selectable(false).truncate());
                }
                let rank = if self.saved.main.as_ref() == Some(&source.path) {
                    "Principal"
                } else if self.saved.main.is_some() {
                    "Reroll"
                } else {
                    "Personnage"
                };
                let seen = match (self.saved.shared.contains(&source.path), self.saved.published.contains(&source.path)) {
                    (true, true) => " · salon et groupe",
                    (true, false) => " · partagé au salon",
                    (false, true) => " · publié au groupe",
                    (false, false) => "",
                };
                inside.add(egui::Label::new(RichText::new(format!("{rank}{seen}")).size(12.).color(if rank == "Principal" { GOLD } else { MUTED })).selectable(false).truncate());
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{} · {}", s.race, age(s))).clicked() {
                    self.selected = Some(source.path.clone());
                    self.view.page = 1;
                    self.search.clear();
                }
            }
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            let lit = response.hovered() || response.has_focus();
            ui.painter().rect_stroke(
                rect,
                12.,
                egui::Stroke::new(1., if lit { GOLD } else { Color32::from_rgb(91, 73, 58) }),
                egui::StrokeKind::Inside,
            );
            let mut inside = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink(12.))
                    .layout(egui::Layout::top_down(egui::Align::Center)),
            );
            inside.add_space(30.);
            inside.add(egui::Label::new(RichText::new("+").size(30.).color(MUTED)).selectable(false));
            inside.add(egui::Label::new(RichText::new("Connecter un personnage").color(if lit { GOLD } else { Color32::from_rgb(244, 234, 219) })).selectable(false).wrap());
            inside.add(egui::Label::new(RichText::new("Il apparaît après son premier relevé en jeu").size(12.).color(MUTED)).selectable(false).wrap());
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                connect = true;
            }
        });
        connect
    }
    /// A character of the player known only through the group memory.
    fn elsewhere_card(&mut self, ui: &mut egui::Ui, c: &crate::group::Character) {
        panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(150.);
            ui.horizontal(|ui| {
                self.view
                    .portrait(ui, &c.class_name, &c.race, None, Vec2::splat(48.));
                ui.vertical(|ui| {
                    ui.strong(RichText::new(&c.name).size(19.).color(GOLD));
                    ui.label(format!("{} · niveau {}", c.class_name, c.level));
                    ui.small(if c.main {
                        "PERSONNAGE PRINCIPAL · AUTRE PC"
                    } else {
                        "PUBLIÉ DEPUIS UN AUTRE PC"
                    });
                });
            });
            if c.professions.is_empty() {
                ui.small("Aucun métier relevé.");
            }
            for p in &c.professions {
                let recipes = c.recipes.iter().filter(|r| r.profession == p.name).count();
                ui.small(format!(
                    "{} {}/{} · {} recette(s)",
                    p.name, p.rank, p.max_rank, recipes
                ));
            }
            ui.small(RichText::new(elsewhere_age(c.captured_at)).color(MUTED));
            if ui
                .small_button("Retirer de la mémoire du groupe")
                .on_hover_text("Le personnage ne sera plus visible de vos amis, ni ici. Il reste intact sur son PC d’origine.")
                .clicked()
            {
                self.withdraw(c.key.clone());
                self.save();
            }
        });
    }
    fn refresh_or_discover(&mut self) {
        if let Some(root) = self.saved.wow_folder.clone() {
            self.connect_folder(root)
        } else {
            self.refresh()
        }
    }
    fn draw_character_detail(
        &mut self,
        ui: &mut egui::Ui,
        card: Option<&Card>,
    ) -> Option<Snapshot> {
        let mut apply = None;
        let source = self
            .saved
            .sources
            .iter()
            .find(|s| self.selected.as_ref() == Some(&s.path))
            .cloned();
        let Some(source) = source else {
            panel().show(ui, |ui| {
                if self.saved.sources.is_empty() {
                    ui.strong("Aucun personnage relevé sur ce PC");
                    ui.label("Installez l’addon La Taverne, lancez WoW une fois, puis connectez votre dossier de jeu : vos personnages apparaissent ici avec leur équipement, leurs sacs et leurs métiers.");
                    if ui.button("Commencer : Tous mes personnages").clicked() {
                        self.view.page = 0;
                    }
                } else {
                    ui.strong("Choisissez un personnage");
                    ui.label("Cliquez sur un personnage ci-dessus.");
                    if ui.button("Voir tous mes personnages").clicked() {
                        self.view.page = 0;
                    }
                }
            });
            return None;
        };
        let Some(s) = &source.snapshot else {
            ui.label("Relevé indisponible.");
            return None;
        };
        ui.horizontal(|ui| {
            self.view
                .portrait(ui, s.portrait_class(), s.portrait_race(), s.sex, Vec2::splat(52.));
            ui.vertical(|ui| {
                ui.heading(RichText::new(display_name(&source, s)).color(GOLD));
                let spec = s
                    .spec_name()
                    .map(|name| {
                        let dual = s.spec.as_ref().and_then(|p| p.groups).is_some_and(|g| g > 1);
                        format!(" · {name}{}", if dual { " (double spé)" } else { "" })
                    })
                    .unwrap_or_default();
                ui.label(format!("{} · {} · niveau {}{spec}", s.race, s.class_name, s.level));
                ui.small(age(s)).on_hover_text(s.date());
            });
        });
        self.character_summary(ui, s);
        if !source.error.is_empty() {
            ui.colored_label(GOLD, "Lecture indisponible : dernier relevé conservé.")
                .on_hover_text(&source.error);
        }
        for warning in &s.warnings {
            ui.colored_label(GOLD, warning);
        }
        if !s.sources.is_empty() {
            let names = s
                .sources
                .values()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ");
            ui.small(format!("Données lues dans vos addons installés : {names}."));
        }
        if let Some(diag) = &s.diag {
            egui::CollapsingHeader::new("Diagnostic de l’addon")
                .id_salt(("addon-diag", &source.path))
                .show(ui, |ui| {
                    let report = diag.report(&s.addon_version);
                    if ui.button("Copier le diagnostic").clicked() {
                        ui.ctx().copy_text(report.clone());
                    }
                    ui.label(report);
                });
        }
        ui.add_space(8.);
        // One button for everything about sharing: the choices open in a small panel.
        let (in_room, in_group) = (
            self.saved.shared.contains(&source.path),
            self.is_published(&source.path, &format!("{}:{}", s.realm, s.guid)),
        );
        let summary = match (in_room, in_group) {
            (true, true) => "Partage : salon et groupe",
            (true, false) => "Partage : compagnons du salon",
            (false, true) => "Partage : mémoire du groupe",
            (false, false) => "Partage : privé",
        };
        let control = ui
            .add(egui::Button::new(format!("       {summary}")).corner_radius(16))
            .on_hover_text("Choisir ce que les compagnons voient de ce personnage");
        crate::ui_shortcuts::glyph(
            ui.painter(),
            egui::Rect::from_center_size(control.rect.left_center() + Vec2::new(20., 0.), Vec2::splat(20.)),
            crate::ui_shortcuts::Glyph::Share,
            (!in_room && !in_group).then_some(Color32::from_gray(150)),
        );
        egui::Popup::from_toggle_button_response(&control)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
            ui.set_width(430.);
            ui.label(RichText::new("Qui voit ce personnage ?").color(GOLD));
                let mut shared = self.saved.shared.contains(&source.path);
                let can_share = shared || self.saved.shared.len() < 8;
                if ui.add_enabled(can_share, egui::Checkbox::new(&mut shared, "Partager ce personnage avec les compagnons du salon")).changed() {
                    self.saved.shared.retain(|p| p != &source.path);
                    if shared { self.saved.shared.push(source.path.clone()); }
                    self.save();
                }
                if !can_share { ui.small("8 personnages partagés maximum. Retirez-en un pour en choisir un autre."); }
                if shared {
                    ui.small("Identité, équipement et métiers partagés. Les sacs restent privés.");
                    if ui.checkbox(&mut self.saved.share_quests, "Partager aussi la progression des quêtes de mes personnages partagés").changed() { self.save(); }
                }
                let key = format!("{}:{}", s.realm, s.guid);
                let mut published = self.is_published(&source.path, &key);
                let can_publish = published
                    || self.saved.published.len() + self.elsewhere().len() < crate::group::MAX_CHARACTERS;
                if ui
                    .add_enabled(
                        can_publish,
                        egui::Checkbox::new(
                            &mut published,
                            "Publier ce personnage dans la mémoire du groupe (visible même hors ligne)",
                        ),
                    )
                    .changed()
                {
                    self.saved.published.retain(|p| p != &source.path);
                    self.saved.withdrawn.retain(|k| k != &key);
                    if published {
                        self.saved.published.push(source.path.clone());
                    } else {
                        self.withdraw(key);
                    }
                    self.save();
                }
                if published {
                    if ui
                        .checkbox(
                            &mut self.saved.share_prep,
                            "Partager aussi ma préparation de sortie (quêtes de donjon prises ou faites, verrous, durabilité)",
                        )
                        .on_hover_text("L’organisateur d’une sortie voit qui doit encore prendre les quêtes du donjon, qui est déjà verrouillé et qui doit réparer. Jamais l’or, les sacs ni la banque. Vaut pour tous vos personnages publiés.")
                        .changed()
                    {
                        self.save();
                    }
                    ui.small(format!(
                        "Identité, métiers et {} recette(s) relevée(s) sont conservés sur le serveur du groupe et lisibles par ceux qui ont le code. Jamais les sacs ni l’équipement. Pour retirer : décochez, ou « Tout retirer du serveur » dans Réglages.",
                        s.economy.recipes.len()
                    ));
                }
        });
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            for (i, title) in [
                format!("Équipement ({})", s.equipment.len()),
                format!("Sacs ({})", s.bags.len()),
                format!("Banque ({})", s.bank.len()),
                format!("Métiers ({})", s.professions.len()),
                format!("Talents ({} pts)", s.talents.iter().map(|t| t.points).sum::<u32>()),
                format!("Réputations ({})", s.reputations.len()),
                format!("Quêtes ({})", s.quest_log.len()),
                "Guides".to_string(),
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.view.tab, i, title);
            }
            if ui.small_button("Quêtes de donjon →").clicked() {
                self.view.page = 2;
            }
        });
        ui.separator();
        match self.view.tab {
            0 => {
                ui.columns(2, |cols| {
                    for (column, slots) in [
                        vec![1, 2, 3, 15, 5, 4, 19, 9, 16, 18],
                        vec![10, 6, 7, 8, 11, 12, 13, 14, 17],
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        for slot in slots {
                            cols[column].push_id(slot, |ui| {
                                ui.horizontal(|ui| {
                                    if let Some(item) = s.equipment.iter().find(|i| i.slot == slot)
                                    {
                                        self.view.item(ui, item, Vec2::splat(42.));
                                        ui.vertical(|ui| {
                                            ui.small(RichText::new(slot_name(slot)).color(MUTED));
                                            ui.add(egui::Label::new(&item.name).wrap());
                                            if let (Some(now), Some(max)) = (item.durability, item.durability_max) {
                                                let worn = now * 4 < max;
                                                ui.small(
                                                    RichText::new(format!("Durabilité {now} / {max}"))
                                                        .color(if worn { WORN } else { MUTED }),
                                                );
                                            }
                                        });
                                    } else {
                                        ui.label(
                                            RichText::new(format!("{} — vide", slot_name(slot)))
                                                .color(MUTED),
                                        );
                                    }
                                });
                                ui.add_space(5.);
                            });
                        }
                    }
                });
            }
            1 => {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Chercher dans mes sacs…")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.);
                let query = self.search.trim().to_lowercase();
                let filtered: Vec<_> = s
                    .bags
                    .iter()
                    .filter(|i| {
                        i.name.to_lowercase().contains(&query) || i.id.to_string().contains(&query)
                    })
                    .collect();
                if filtered.is_empty() {
                    ui.label("Aucun objet à afficher.");
                }
                ui.horizontal_wrapped(|ui| {
                    for item in filtered {
                        // Drawn straight in the wrapping row (a child scope per item would
                        // keep every item on one line).
                        self.view.item(ui, item, Vec2::splat(58.));
                    }
                });
                ui.add_space(6.);
                ui.small("Survolez un objet pour ses détails. Cliquez pour l'ouvrir sur Wowhead.");
            }
            2 => self.bank_tab(ui, s),
            4 => self.talents_tab(ui, s),
            5 => self.reputations_tab(ui, s),
            6 => self.quests_tab(ui, s),
            7 => self.guides_tab(ui, s),
            _ => {
                if s.professions.is_empty() {
                    ui.label("Aucun métier dans ce relevé.");
                }
                for p in &s.professions {
                    panel().show(ui, |ui| {
                        ui.strong(&p.name);
                        ui.add(
                            egui::ProgressBar::new(if p.max_rank == 0 {
                                0.
                            } else {
                                p.rank as f32 / p.max_rank as f32
                            })
                            .fill(GOLD)
                            .text(format!("{} / {}", p.rank, p.max_rank)),
                        );
                    });
                    ui.add_space(8.);
                }
                ui.small("Les recettes connues seront ajoutées dans une prochaine étape.");
            }
        }

        let mut named = s.clone();
        named.name = display_name(&source, s);
        if let Some(card) = card.filter(|c| same_character_name(c, &named)) {
            ui.collapsing("Fiche partagée", |ui| {
                ui.small(format!(
                    "Mettre à jour {} : niveau et équipement uniquement.",
                    card.display_name()
                ));
                if ui.button("Actualiser ma fiche du salon").clicked() {
                    apply = Some(named.clone());
                }
            });
        }
        apply
    }
    /// Money, currencies, place, experience, durability and stats (addon 0.6 sections).
    fn character_summary(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        let dated = |section: &str| {
            s.section_date(section)
                .map(|d| format!("Relevé le {d}"))
                .unwrap_or_else(|| "Date du relevé inconnue".into())
        };
        let durability = s
            .equipment
            .iter()
            .filter_map(|i| i.durability.zip(i.durability_max))
            .fold((0u64, 0u64, 0usize), |(now, max, worn), (n, m)| {
                (now + n as u64, max + m as u64, worn + usize::from(n * 4 < m))
            });
        let lockouts = s.running_lockouts(chrono::Utc::now().timestamp());
        let anything = !lockouts.is_empty()
            || s.money.is_some()
            || s.xp.is_some()
            || s.position.is_some()
            || !s.currencies.is_empty()
            || !s.stats.is_empty()
            || durability.1 > 0;
        if !anything {
            ui.small("Or, expérience, réputations, banque et journal de quêtes apparaissent ici avec l’addon La Taverne 0.6 ou plus récent.");
            return;
        }
        ui.add_space(4.);
        panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if let Some(copper) = s.money {
                    ui.label(RichText::new(money(copper)).color(GOLD).strong())
                        .on_hover_text(dated("money"));
                }
                for c in &s.currencies {
                    ui.label(format!("· {} : {}", c.name, thousands(c.quantity)))
                        .on_hover_text(dated("currencies"));
                }
                if let Some(p) = &s.position {
                    let place = if p.sub_zone.is_empty() || p.sub_zone == p.zone {
                        p.zone.clone()
                    } else {
                        format!("{} — {}", p.zone, p.sub_zone)
                    };
                    if !place.is_empty() {
                        ui.label(RichText::new(format!("· {place}")).color(MUTED))
                            .on_hover_text(dated("position"));
                    }
                }
            });
            if let Some(xp) = &s.xp {
                let rested = if xp.rested > 0 {
                    format!(" · repos {}", thousands(xp.rested as i64))
                } else {
                    String::new()
                };
                ui.add(
                    egui::ProgressBar::new((xp.current as f32 / xp.max.max(1) as f32).clamp(0., 1.))
                        .fill(GOLD)
                        .text(format!(
                            "Niveau {} · {} / {} xp{rested}",
                            s.level,
                            thousands(xp.current as i64),
                            thousands(xp.max as i64)
                        )),
                )
                .on_hover_text(dated("xp"));
            }
            let (now, max, worn) = durability;
            if max > 0 {
                let percent = now * 100 / max;
                let text = if worn > 0 {
                    format!("Durabilité de l’équipement : {percent} % · {worn} pièce(s) presque cassée(s), pensez à réparer")
                } else {
                    format!("Durabilité de l’équipement : {percent} %")
                };
                ui.label(RichText::new(text).color(if worn > 0 || percent < 30 { WORN } else { MUTED }))
                    .on_hover_text(dated("equipment"));
            }
            // Running lockouts: who is already saved where, until when.
            for l in &lockouts {
                let until = chrono::DateTime::from_timestamp(l.reset_at, 0)
                    .map(|d| d.with_timezone(&chrono::Local).format("%d/%m à %H:%M").to_string())
                    .unwrap_or_default();
                let size = if l.players > 0 { format!(" ({} joueurs)", l.players) } else { String::new() };
                let bosses = if l.bosses > 0 { format!(" · {} / {} boss", l.killed, l.bosses) } else { String::new() };
                ui.label(
                    RichText::new(format!("Verrouillé : {}{size}{bosses} · jusqu’au {until}", l.name))
                        .color(GOLD),
                )
                .on_hover_text(dated("lockouts"));
            }
            if !s.stats.is_empty() {
                egui::CollapsingHeader::new("Caractéristiques")
                    .id_salt(("stats", &s.guid))
                    .show(ui, |ui| {
                        egui::Grid::new(("stats-grid", &s.guid)).num_columns(4).spacing([18., 4.]).show(ui, |ui| {
                            let known: Vec<_> = s
                                .stats
                                .iter()
                                .filter_map(|(k, v)| stat_label(k).map(|(label, percent)| (label, percent, *v)))
                                .collect();
                            for (i, (label, percent, value)) in known.iter().enumerate() {
                                ui.label(RichText::new(*label).color(MUTED));
                                ui.label(if *percent {
                                    format!("{value:.2} %")
                                } else {
                                    thousands(value.round() as i64)
                                });
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                        ui.small(dated("stats"));
                    });
            }
        });
    }
    fn bank_tab(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        if s.bank.is_empty() {
            ui.label("Banque pas encore relevée. Ouvrez votre banque une fois en jeu : l’addon la relève à ce moment-là et la garde ensuite.");
            return;
        }
        if let Some(date) = s.section_date("bank") {
            ui.small(format!("Banque relevée le {date} (elle ne se lit qu’au banquier)."));
        }
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            for b in &s.bank {
                let item = addon::ExportItem {
                    id: b.id,
                    name: b.name.clone(),
                    slot: b.slot,
                    count: b.count,
                    bag: 0,
                    durability: None,
                    durability_max: None,
                };
                self.view.item(ui, &item, Vec2::splat(58.));
            }
        });
    }
    /// « Tous les personnages du compte » : Polestar keeps an entry per character played.
    fn draw_alts(&mut self, ui: &mut egui::Ui) {
        let list = self.view.alts.list.clone();
        if list.is_empty() {
            if !self.view.alts.error.is_empty() {
                ui.small(format!("Personnages du compte (Polestar) illisibles : {}", self.view.alts.error));
            }
            return;
        }
        // Characters La Taverne has a relevé of, with the sex it recorded.
        let known: std::collections::BTreeMap<String, Option<u8>> = self
            .saved
            .sources
            .iter()
            .filter_map(|s| s.snapshot.as_ref())
            // On Forever the « realm » of the relevé is the surname: « Groki » + « Schlingue ».
            .flat_map(|s| [format!("{} {}", s.name, s.realm).to_lowercase(), format!("{}-{}", s.name, s.realm).to_lowercase(), s.name.to_lowercase()].map(|k| (k, s.sex)))
            .collect();
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.heading(format!("Tous les personnages du compte ({})", list.len()));
            ui.add_space(10.);
            ui.label(RichText::new("Fortune du compte").color(MUTED));
            coins(ui, list.iter().map(|a| a.money).sum());
        });
        ui.label(RichText::new("Lus dans Polestar, qui note chaque personnage joué, même sans l’addon La Taverne. Privé : rien n’est partagé.").color(MUTED));
        ui.add_space(8.);
        let count = if ui.available_width() > 1180. { 3 } else if ui.available_width() > 700. { 2 } else { 1 };
        // Cards of one row share the height of the tallest, as measured on the previous frame.
        let width = ui.available_width().round() as i32;
        for (index, row) in list.chunks(count).enumerate() {
            let id = ui.id().with(("alt-row", index, count, width));
            let height = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(0.);
            let mut tallest: f32 = 0.;
            ui.columns(count, |cols| {
                for (i, a) in row.iter().enumerate() {
                    let sex = known
                        .get(&a.name.to_lowercase())
                        .or_else(|| known.get(&format!("{}-{}", a.name, a.realm).to_lowercase()).filter(|_| !a.realm.is_empty()))
                        .copied();
                    tallest = tallest.max(alt_card(&mut self.view, &mut cols[i], a, sex, height));
                }
            });
            if tallest != height {
                ui.ctx().data_mut(|d| d.insert_temp(id, tallest));
                ui.ctx().request_repaint();
            }
            ui.add_space(8.);
        }
    }
    fn talents_tab(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        let mut note = String::new();
        let drawn_trees = self.view.talent_codex.draw(ui, s, &mut note);
        if !note.is_empty() {
            ui.small(RichText::new(note).color(MUTED));
        }
        if s.talents.iter().all(|t| t.points == 0) {
            ui.label("Aucun talent dans ce relevé. L’addon La Taverne 0.7 lit les talents de WoW Forever : faites /reload ou déconnectez-vous une fois.");
            return;
        }
        let spec = s.spec_name();
        let trees: Vec<String> = s.talents.iter().map(|t| format!("{} {}", t.name, t.points)).collect();
        ui.label(RichText::new(trees.join(" / ")).color(GOLD).strong());
        if let Some(p) = &s.spec {
            let mut parts = vec![];
            if let Some(name) = &spec {
                parts.push(format!("Spécialisation : {name}"));
            }
            if let (Some(group), Some(groups)) = (p.group, p.groups) {
                if groups > 1 {
                    parts.push(format!("jeu de talents actif : {group} sur {groups}"));
                }
            }
            if !parts.is_empty() {
                ui.small(parts.join(" · "));
            }
        }
        for tree in s.talents.iter().filter(|t| t.points > 0 && !drawn_trees) {
            ui.add_space(6.);
            ui.strong(RichText::new(format!("{} · {} points", tree.name, tree.points)).color(GOLD));
            for t in &tree.talents {
                let rank = if t.max_rank > 0 { format!("{} / {}", t.rank, t.max_rank) } else { t.rank.to_string() };
                let name = if t.name.is_empty() { "Talent".to_string() } else { t.name.clone() };
                ui.label(format!("    Rangée {} · {name} ({rank})", t.tier));
            }
        }
        if let Some(date) = s.section_date("talents") {
            ui.add_space(6.);
            ui.small(format!("Relevés le {date}."));
        }
    }
    fn reputations_tab(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        if s.reputations.is_empty() {
            ui.label("Aucune réputation dans ce relevé (addon La Taverne 0.6.1 ou plus récent).");
            return;
        }
        let mut category: Option<&str> = None;
        for r in &s.reputations {
            if category != Some(r.category.as_str()) {
                ui.add_space(6.);
                ui.strong(
                    RichText::new(if r.category.is_empty() { "Autres" } else { r.category.as_str() })
                        .color(GOLD),
                );
                category = Some(r.category.as_str());
            }
            let span = (r.max - r.min).max(1);
            let done = (r.value - r.min).clamp(0, span);
            ui.horizontal(|ui| {
                ui.add_sized([220., 18.], egui::Label::new(&r.name).truncate());
                ui.add(
                    egui::ProgressBar::new(done as f32 / span as f32)
                        .desired_width(260.)
                        .fill(standing_color(r.standing))
                        .text(format!("{} · {} / {}", r.standing_label, thousands(done), thousands(span))),
                );
            });
        }
        if let Some(date) = s.section_date("reputations") {
            ui.add_space(6.);
            ui.small(format!("Relevé le {date}. Une catégorie repliée en jeu garde ses dernières valeurs."));
        }
    }
    fn quests_tab(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        if s.quests_completed > 0 {
            ui.label(RichText::new(format!("{} quêtes terminées", thousands(s.quests_completed as i64))).color(GOLD));
        }
        if !s.writs.is_empty() {
            ui.add_space(6.);
            ui.strong(format!("Commissions en sac ({})", s.writs.len()));
            for w in &s.writs {
                let count = if w.count > 1 { format!(" ×{}", w.count) } else { String::new() };
                let state = if w.in_quest_log { "acceptée" } else { "pas encore acceptée" };
                ui.label(format!("• {}{count} — {state}", w.name));
            }
        }
        ui.add_space(6.);
        if s.quest_log.is_empty() {
            ui.label("Journal de quêtes vide ou pas encore relevé (addon La Taverne 0.6 ou plus récent).");
            return;
        }
        ui.strong(format!("Journal de quêtes ({})", s.quest_log.len()));
        let mut zone: Option<&str> = None;
        for q in &s.quest_log {
            if zone != Some(q.zone.as_str()) {
                ui.add_space(4.);
                ui.label(RichText::new(if q.zone.is_empty() { "Autres" } else { q.zone.as_str() }).color(GOLD));
                zone = Some(q.zone.as_str());
            }
            let level = if q.level > 0 { format!(" [{}]", q.level) } else { String::new() };
            let state = if q.failed {
                RichText::new(" · échouée").color(WORN)
            } else if q.complete {
                RichText::new(" · à rendre").color(standing_color(5))
            } else {
                RichText::new("")
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{}{level}", q.title));
                ui.label(state);
            });
            for o in &q.objectives {
                ui.small(RichText::new(format!("      {} {}", if o.done { "✓" } else { "•" }, o.text)).color(
                    if o.done { MUTED } else { Color32::from_rgb(229, 217, 201) },
                ));
            }
        }
        if let Some(date) = s.section_date("questLog") {
            ui.add_space(6.);
            ui.small(format!("Journal relevé le {date}."));
        }
    }
    /// Polestar guides: generate one (Grimoire), then read and copy the ones kept on this PC.
    fn guides_tab(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        if self.grimoire.reachable() {
            ui.horizontal_wrapped(|ui| {
                // Which spec the guide is for: the ones the Grimoire ranks for this class.
                let (specs, assistant) = self.grimoire.guide_specs(&s.guid);
                if !specs.contains(&self.view.guide_spec) {
                    // The capture's own spec when the Grimoire names it the same way.
                    let mine = s.spec_name().unwrap_or_default().to_lowercase();
                    self.view.guide_spec = specs
                        .iter()
                        .find(|k| **k == mine)
                        .or(specs.first())
                        .cloned()
                        .unwrap_or_else(|| "protection".into());
                }
                if specs.len() > 1 {
                    egui::ComboBox::from_id_salt(("guide-spec", &s.guid))
                        .selected_text(format!("Spé : {}", self.view.guide_spec))
                        .show_ui(ui, |ui| {
                            for spec in &specs {
                                ui.selectable_value(&mut self.view.guide_spec, spec.clone(), spec);
                            }
                        });
                }
                if assistant {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.view.guide_request)
                            .char_limit(400)
                            .desired_width(ui.available_width().min(420.))
                            .hint_text("Une demande ? « que des quêtes en solo », « d’abord les armes »…"),
                    )
                    .on_hover_text("Facultatif. Avec une demande, la classe, le niveau, les métiers et les étapes possibles du guide sont envoyés à Gemini (Google), sans le nom du personnage. Gemini choisit et ordonne les étapes ; il ne peut en inventer aucune.");
                }
                if ui
                    .add_enabled(!self.grimoire.guide_busy(), egui::Button::new("Générer un nouveau guide"))
                    .on_hover_text("Plan d’équipement, réputation et commissions, calculé par le Grimoire à partir du dernier relevé envoyé. Le guide est gardé ici et copié dans le presse-papiers.")
                    .clicked()
                {
                    let (spec, request) = (self.view.guide_spec.clone(), self.view.guide_request.clone());
                    self.grimoire.request_guide(&s.guid, &s.name, &spec, &request);
                    self.view.guide_copied = false;
                }
                if self.grimoire.guide_busy() {
                    ui.spinner();
                }
            });
            if !self.grimoire.guide_status.is_empty() {
                ui.small(&self.grimoire.guide_status);
            }
        } else {
            let reason = self.grimoire.unreachable_reason().unwrap_or_default();
            ui.colored_label(GOLD, format!("Génération impossible : {reason}. Les guides déjà gardés restent lisibles ci-dessous."));
        }
        let revision = self.grimoire.guides_revision;
        // Read again for another character or after a new guide; the newest is then shown.
        if self.view.guides.as_ref().is_none_or(|(guid, seen, _)| guid != &s.guid || *seen != revision) {
            let list = crate::guides::list(&crate::model::data_dir(), &s.guid);
            self.view.guides = Some((s.guid.clone(), revision, list));
            self.view.guide_open = 0;
        }
        let Some((_, _, guides)) = &self.view.guides else { return };
        ui.add_space(6.);
        if guides.is_empty() {
            ui.label("Aucun guide gardé pour ce personnage. Ceux que vous générez sont gardés ici (les 20 derniers).");
            return;
        }
        let open = self.view.guide_open.min(guides.len() - 1);
        let mut chosen = open;
        egui::ComboBox::from_id_salt(("guide-choice", &s.guid))
            .width(ui.available_width().min(520.))
            .selected_text(format!("{} · {}", guides[open].date(), guides[open].title))
            .show_ui(ui, |ui| {
                for (i, g) in guides.iter().enumerate() {
                    ui.selectable_value(&mut chosen, i, format!("{} · {} ({} étapes)", g.date(), g.title, g.steps.len()));
                }
            });
        let guide = guides[chosen].clone();
        if chosen != open {
            self.view.guide_copied = false;
        }
        self.view.guide_open = chosen;
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Copier pour Polestar")
                .on_hover_text("En jeu : /polestar import, coller (Ctrl+V), Importer.")
                .clicked()
            {
                ui.ctx().copy_text(guide.import.clone());
                self.view.guide_copied = true;
            }
            if self.view.guide_copied {
                ui.small("Copié. En jeu : /polestar import, coller (Ctrl+V), Importer.");
            }
        });
        if !guide.request.is_empty() {
            ui.add_space(4.);
            ui.label(RichText::new(format!("Votre demande : {}", guide.request)).color(MUTED));
            if !guide.reply.is_empty() {
                ui.label(format!("Gemini : {}", guide.reply));
            }
        }
        ui.add_space(6.);
        for (n, step) in guide.steps.iter().enumerate() {
            ui.label(RichText::new(format!("{}. {}", n + 1, step.title)).color(GOLD));
            for goal in &step.goals {
                ui.small(format!("      • {goal}"));
            }
            ui.add_space(2.);
        }
    }
    fn draw_dungeons(&mut self, ui: &mut egui::Ui) {
        ui.heading("Donjons et quêtes");
        let source = self
            .saved
            .sources
            .iter()
            .find(|s| self.selected.as_ref() == Some(&s.path))
            .cloned();
        let Some(source) = source else {
            ui.label("Importez puis sélectionnez un personnage.");
            return;
        };
        let Some(s) = source.snapshot.as_ref() else {
            return;
        };
        ui.label(
            RichText::new(format!(
                "Préparation de {} · niveau {}",
                display_name(&source, s),
                s.level
            ))
            .color(GOLD),
        );
        ui.small(format!(
            "{} · données de votre Dungeon Journal installé",
            age(s)
        ));
        if s.dungeons.is_empty() {
            panel().show(ui,|ui|{ui.strong("Connectez votre Dungeon Journal");ui.label("Installez la nouvelle version de La Taverne, gardez Dungeon Journal actif puis faites un relevé en jeu. Les quêtes et leurs prérequis apparaîtront ici pour ce personnage.");if ui.button("Copier /taverne capture").clicked(){ui.ctx().copy_text("/taverne capture".into());}ui.small("Les anciens relevés ne contiennent pas encore les quêtes.");});
            return;
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.view.dungeon_search)
                .hint_text("Chercher un donjon…"),
        );
        let query = self.view.dungeon_search.to_lowercase();
        let filtered = s
            .dungeons
            .iter()
            .filter(|d| d.name.to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        if !filtered.iter().any(|d| d.key == self.view.dungeon_key) {
            self.view.dungeon_key = filtered.first().map(|d| d.key.clone()).unwrap_or_default();
        }
        egui::ComboBox::from_id_salt("dungeon-picker")
            .width(ui.available_width().min(450.))
            .selected_text(
                filtered
                    .iter()
                    .find(|d| d.key == self.view.dungeon_key)
                    .map(|d| d.name.as_str())
                    .unwrap_or("Aucun donjon"),
            )
            .show_ui(ui, |ui| {
                for d in &filtered {
                    ui.selectable_value(
                        &mut self.view.dungeon_key,
                        d.key.clone(),
                        format!("{} · {}", d.name, d.level),
                    );
                }
            });
        let Some(d) = filtered.iter().find(|d| d.key == self.view.dungeon_key) else {
            return;
        };
        ui.add_space(8.);
        panel().show(ui, |ui| {
            ui.heading(&d.name);
            ui.label(format!("Niveaux {} · {}", d.level, d.location));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Prévoir une sortie ici").clicked() {
                    self.view.planner.plan(&d.name);
                    self.view.page = 3;
                }
                if ui.button("Copier /dj pour le guidage en jeu").clicked() {
                    ui.ctx().copy_text("/dj".into());
                }
            });
        });
        ui.checkbox(
            &mut self.view.show_done,
            "Afficher aussi les quêtes terminées",
        );
        let relevant = |q: &&addon::Quest| {
            q.faction.is_empty() || q.faction == "Both" || q.faction == s.faction
        };
        let total = d.quests.iter().filter(relevant).count();
        let done = d
            .quests
            .iter()
            .filter(relevant)
            .filter(|q| q.status == "done")
            .count();
        ui.add(
            egui::ProgressBar::new(if total == 0 {
                0.
            } else {
                done as f32 / total as f32
            })
            .text(format!("{done} / {total} quêtes terminées (faction)")),
        );
        ui.small("Vérifiez les restrictions de classe et les conditions en jeu. « À vérifier » ne garantit pas qu’une quête soit disponible.");
        for q in d
            .quests
            .iter()
            .filter(relevant)
            .filter(|q| self.view.show_done || q.status != "done")
        {
            let label = match q.status.as_str() {
                "done" => "Terminée",
                "active" => "En cours",
                _ => "À vérifier / à prendre",
            };
            egui::CollapsingHeader::new(format!("{} · {}", q.name, label))
                .id_salt((d.key.as_str(), q.id))
                .default_open(q.status != "done")
                .show(ui, |ui| {
                    if q.requires > s.level {
                        ui.colored_label(
                            GOLD,
                            format!("Niveau {} requis · votre niveau : {}", q.requires, s.level),
                        );
                    }
                    if !q.class_only.is_empty() {
                        ui.colored_label(GOLD, format!("Restriction de classe : {}", q.class_only));
                    }
                    if !q.pickup.is_empty() {
                        ui.strong("Où commencer");
                        ui.label(&q.pickup);
                    } else {
                        ui.label("Point de départ non renseigné : consulter /dj en jeu.");
                    }
                    if !q.steps.is_empty() {
                        ui.strong("À faire avant cette quête");
                        for (i, step) in q.steps.iter().enumerate() {
                            ui.label(format!(
                                "{}. {} — {}",
                                i + 1,
                                step.name,
                                match step.status.as_str() {
                                    "done" => "terminée",
                                    "active" => "en cours",
                                    _ => "à vérifier",
                                }
                            ));
                            if !step.pickup.is_empty() {
                                ui.small(&step.pickup);
                            }
                        }
                    }
                    if !q.objective.is_empty() {
                        ui.label(&q.objective);
                    }
                    if !q.note.is_empty() {
                        ui.small(&q.note);
                    }
                    ui.hyperlink_to(
                        "Détails Wowhead",
                        format!("https://www.wowhead.com/classic/quest={}", q.id),
                    );
                });
        }
    }
}
impl View {
    /// The painted portrait of this race, class and sex, or the tavern's emblem.
    fn portrait(&mut self, ui: &mut egui::Ui, class: &str, race: &str, sex: Option<u8>, size: Vec2) -> Option<egui::Response> {
        let avatar = crate::avatars::find(race, class, sex);
        let key = avatar.map_or("emblem", |a| a.key);
        if !self.portraits.contains_key(key) {
            let bytes: &[u8] = match avatar {
                Some(a) => a.bytes,
                None => include_bytes!("../assets/fantasy-original/tavern-emblem.png"),
            };
            if let Ok(image) = crate::remote_images::decode_image(bytes) {
                self.portraits.insert(
                    key.into(),
                    ui.ctx()
                        .load_texture(format!("addon-{key}"), image, Default::default()),
                );
            }
        }
        self.portraits.get(key).map(|texture| {
            ui.add(
                egui::Image::new(texture)
                    .fit_to_exact_size(size)
                    .corner_radius(8),
            )
        })
    }
    fn item(&mut self, ui: &mut egui::Ui, item: &addon::ExportItem, size: Vec2) {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        ui.painter()
            .rect_filled(rect, 5., Color32::from_rgb(33, 25, 20));
        if let Some(url) = self.previews.icon_url(item.id) {
            // A child that takes no room in the row: the cell is already allocated (a scope
            // would allocate again and push every following item a little lower).
            let mut icon = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink(3.))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            self.images.show(&mut icon, &url, size - Vec2::splat(6.));
        } else {
            let initials: String = item
                .name
                .split_whitespace()
                .take(2)
                .filter_map(|s| s.chars().next())
                .collect();
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                initials,
                egui::FontId::proportional(16.),
                MUTED,
            );
        }
        ui.painter().rect_stroke(
            rect,
            5.,
            egui::Stroke::new(
                1.0_f32,
                if response.hovered() {
                    GOLD
                } else {
                    Color32::from_rgb(91, 90, 65)
                },
            ),
            egui::StrokeKind::Inside,
        );
        if item.count > 1 {
            let pos = rect.right_bottom() - Vec2::new(4., 3.);
            ui.painter().text(
                pos + Vec2::splat(1.),
                egui::Align2::RIGHT_BOTTOM,
                item.count.to_string(),
                egui::FontId::proportional(15.),
                Color32::BLACK,
            );
            ui.painter().text(
                pos,
                egui::Align2::RIGHT_BOTTOM,
                item.count.to_string(),
                egui::FontId::proportional(15.),
                Color32::WHITE,
            );
        }
        let response = response.on_hover_text(format!("{}\nQuantité : {}", item.name, item.count));
        self.previews.attach(
            &response,
            &Item {
                id: Some(item.id),
                name: item.name.clone(),
                ..Default::default()
            },
        );
        if response.clicked() {
            if let Some(url) = model::wowhead_item_url(item.id) {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        }
    }
}
