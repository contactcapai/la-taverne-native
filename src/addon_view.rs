use super::*;
use crate::{
    file_picker::PickerKind, item_preview::NativeItemPreviews, remote_images::RemoteImages,
};
use egui::{Color32, RichText, Vec2};
const GOLD: Color32 = Color32::from_rgb(218, 178, 101);
const MUTED: Color32 = Color32::from_rgb(157, 177, 172);
const PANEL: Color32 = Color32::from_rgb(24, 43, 45);
#[derive(Default)]
pub(super) struct View {
    tab: usize,
    page: usize,
    roster_search: String,
    dungeon_search: String,
    dungeon_key: String,
    show_done: bool,
    planner: crate::ui_calendar::Planner,
    images: RemoteImages,
    previews: NativeItemPreviews,
    portraits: std::collections::BTreeMap<String, egui::TextureHandle>,
}
fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(10)
        .inner_margin(12)
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(64, 83, 78)))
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
    fn installation_controls(&mut self, ui: &mut egui::Ui, picker_busy: bool) -> Option<PickerKind> {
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
        ui.add_space(8.);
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
    pub fn configure_calendar(&mut self, api: &str, code: &str, player: &str) {
        if self.grimoire.api != api {
            self.grimoire.api = api.to_string();
        }
        self.view.planner.configure(api, code, player);
    }
    pub fn set_identity(&mut self, token: String) {
        self.view.planner.set_token(token);
    }
    pub fn calendar_tick(&mut self) -> Vec<crate::adventures::Reminder> {
        self.view.planner.tick()
    }
    pub fn show_legacy(&self) -> bool {
        self.view.page == 4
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
        let height = (ui.available_height() - if self.view.page == 4 { 38. } else { 0. }).max(260.);
        let side = if ui.available_width() < 780. {
            155.
        } else {
            205.
        };
        ui.horizontal_top(|ui|{
            ui.allocate_ui_with_layout(Vec2::new(side,height),egui::Layout::top_down(egui::Align::Min),|ui|{
                ui.set_width(side);
                ui.heading(RichText::new("AVENTURES").color(GOLD));
                if height > 600. {ui.small("Votre compagnie, au même endroit");}
                ui.add_space(12.);
                for (index,label) in [(0,"Tous mes personnages"),(2,"Donjons et quêtes"),(3,"Calendrier des sorties"),(4,"Connexion et réglages")] {
                    if ui.add_sized([side,if height<600. {28.}else{32.}],egui::Button::new(label).selected(self.view.page==index)).clicked(){self.view.page=index;}
                }
                ui.add_space(12.);ui.separator();
                ui.strong(format!("MES PERSONNAGES · {}",self.saved.sources.len()));
                ui.add(egui::TextEdit::singleline(&mut self.view.roster_search).hint_text("Nom, classe ou métier…").desired_width(side));
                ui.add_space(6.);
                let query=self.view.roster_search.to_lowercase();
                let mut sources=self.saved.sources.clone();
                sources.sort_by_key(|s|(self.saved.main.as_ref()!=Some(&s.path),s.snapshot.as_ref().map(|s|s.name.clone()).unwrap_or_default()));
                egui::ScrollArea::vertical().id_salt("adventure-roster").max_height(ui.available_height().max(70.)).show(ui,|ui|{
                    for source in sources {
                        if let Some(s)=&source.snapshot {
                            if !format!("{} {} {}",display_name(&source,s),s.class_name,s.professions.iter().map(|p|p.name.as_str()).collect::<Vec<_>>().join(" ")).to_lowercase().contains(&query){continue}
                            let main=self.saved.main.as_ref()==Some(&source.path);
                            let label=format!("{}{}\n{} · niv. {}",if main{"★ "}else{""},display_name(&source,s),s.class_name,s.level);
                            let response=ui.add_sized([side,if height<600. {44.}else{54.}],egui::Button::new(label).wrap().selected(self.selected.as_ref()==Some(&source.path)));
                            if response.clicked(){self.selected=Some(source.path.clone());self.view.page=1;self.search.clear();}
                            response.on_hover_text(format!("{} · {}",s.race,age(s)));
                        }else{ui.colored_label(GOLD,source.path.parent().and_then(|p|p.parent()).and_then(|p|p.file_name()).unwrap_or_default().to_string_lossy());ui.small(&source.error);}
                    }
                });
            });
            ui.separator();
            let width=ui.available_width().max(250.);
            ui.allocate_ui_with_layout(Vec2::new(width,height),egui::Layout::top_down(egui::Align::Min),|ui|{
                ui.set_width(width);
                egui::ScrollArea::vertical().id_salt(("adventure-content",self.view.page)).auto_shrink([false,false]).max_height(height).show(ui,|ui|{
                    ui.set_width((width-12.).max(230.));
                    match self.view.page {
                        0=>{
                            if let Some(kind)=self.installation_controls(ui,picker_busy) { browse=Some(kind); }
                            ui.heading("Vos personnages et rerolls");
                            ui.label(RichText::new("Choisissez votre prochaine aventure.").color(MUTED));
                            ui.add_space(8.);
                            ui.horizontal_wrapped(|ui|{
                                if ui.add_enabled(!picker_busy,egui::Button::new("+ Connecter mes personnages")).clicked(){browse=Some(PickerKind::WowFolder);}
                                if ui.add_enabled(self.worker.is_none()&&self.discovery.is_none(),egui::Button::new("Actualiser les relevés")).clicked(){self.refresh_or_discover();}
                            });
                            if self.worker.is_some()||self.discovery.is_some(){ui.spinner();}
                            if !self.status.is_empty(){ui.colored_label(GOLD,&self.status);}
                            ui.add_space(12.);
                            let elsewhere=self.elsewhere();
                            if self.saved.sources.is_empty(){panel().show(ui,|ui|{ui.strong("Bienvenue dans votre carnet d’aventures");ui.label("Activez La Taverne en jeu, cliquez sur sa chope puis sur Actualiser. Connectez ensuite le dossier de WoW ici.");ui.small("Chaque reroll apparaît après son premier relevé en jeu.");if elsewhere.is_empty(){ui.small("Déjà des personnages publiés depuis un autre PC ? Collez votre clé de groupe dans Réglages → Mémoire du groupe : ils reviennent ici avec leurs métiers et leurs recettes.");}});ui.add_space(8.);}
                            let mut sources=self.saved.sources.clone(); sources.sort_by_key(|s|(self.saved.main.as_ref()!=Some(&s.path),s.snapshot.as_ref().map(|s|s.name.clone()).unwrap_or_default()));
                            let count=if ui.available_width()>720. {2}else{1};
                            for row in sources.chunks(count) {
                                ui.columns(count,|cols|{for (i,source) in row.iter().enumerate(){self.roster_card(&mut cols[i],source);}});
                                ui.add_space(8.);
                            }
                            if !elsewhere.is_empty(){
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
                        1=>{apply=self.draw_character_detail(ui,card);}
                        2=>self.draw_dungeons(ui),
                        3=>{
                            let chars=self.saved.sources.iter().filter_map(|src|src.snapshot.as_ref().map(|s|(display_name(src,s),format!("{}:{}",s.realm,s.guid),s.level))).collect::<Vec<_>>();
                            let names=self.saved.sources.iter().filter_map(|s|s.snapshot.as_ref()).flat_map(|s|s.dungeons.iter().map(|d|d.name.clone())).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
                            self.view.planner.draw(ui,&chars,&names);
                        }
                        _=>{
                            if let Some(kind)=self.installation_controls(ui,picker_busy) { browse=Some(kind); }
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
            });
        });
        (browse, apply)
    }
    fn roster_card(&mut self, ui: &mut egui::Ui, source: &Source) {
        let Some(s) = &source.snapshot else { return };
        panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(190.);
            ui.horizontal(|ui| {
                self.view
                    .portrait(ui, &s.class_name, &s.race, Vec2::splat(48.));
                ui.vertical(|ui| {
                    ui.strong(RichText::new(display_name(source, s)).size(19.).color(GOLD));
                    ui.label(format!("{} · niveau {}", s.class_name, s.level));
                    ui.small(if self.saved.main.as_ref() == Some(&source.path) {
                        "PERSONNAGE PRINCIPAL"
                    } else if self.saved.main.is_some() {
                        "REROLL"
                    } else {
                        "PERSONNAGE"
                    });
                });
            });
            ui.small(format!(
                "{} objets équipés · {} piles · {} métiers",
                s.equipment.len(),
                s.bags.len(),
                s.professions.len()
            ));
            ui.small(RichText::new(age(s)).color(MUTED));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Voir la fiche").clicked() {
                    self.selected = Some(source.path.clone());
                    self.view.page = 1;
                }
                if ui.button("Préparer un donjon").clicked() {
                    self.selected = Some(source.path.clone());
                    self.view.page = 2;
                }
            });
            if self.saved.main.as_ref() != Some(&source.path)
                && ui.small_button("Définir comme principal").clicked()
            {
                self.saved.main = Some(source.path.clone());
                self.save();
            }
        });
    }
    /// A character of the player known only through the group memory.
    fn elsewhere_card(&mut self, ui: &mut egui::Ui, c: &crate::group::Character) {
        panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(150.);
            ui.horizontal(|ui| {
                self.view
                    .portrait(ui, &c.class_name, &c.race, Vec2::splat(48.));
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
                    ui.label("Cliquez sur un personnage dans la liste de gauche, ou revenez à la vue d’ensemble.");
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
                .portrait(ui, &s.class_name, &s.race, Vec2::splat(52.));
            ui.vertical(|ui| {
                ui.heading(RichText::new(display_name(&source, s)).color(GOLD));
                ui.label(format!(
                    "{} · {} · niveau {}",
                    s.race, s.class_name, s.level
                ));
                ui.small(age(s)).on_hover_text(s.date());
            });
        });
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
        // Grimoire: the personal Polestar guide, made on the server from the latest state sent.
        if self.grimoire.reachable() {
            ui.add_space(6.);
            if let Some(import) = self.grimoire.take_guide() {
                ui.ctx().copy_text(import);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!self.grimoire.guide_busy(), egui::Button::new("Générer mon guide Polestar"))
                    .on_hover_text("Plan d'équipement (GearQuest), réputation DSL et commissions, à partir du dernier relevé envoyé au Grimoire. La chaîne est copiée dans le presse-papiers.")
                    .clicked()
                {
                    self.grimoire.request_guide(&s.name, "protection");
                }
                if self.grimoire.guide_busy() { ui.spinner(); }
            });
            if !self.grimoire.guide_status.is_empty() { ui.small(&self.grimoire.guide_status); }
        }
        ui.add_space(8.);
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
            ui.small(format!(
                "Identité, métiers et {} recette(s) relevée(s) sont conservés sur le serveur du groupe et lisibles par ceux qui ont le code. Jamais les sacs ni l’équipement. Pour retirer : décochez, ou « Tout retirer du serveur » dans Réglages.",
                s.economy.recipes.len()
            ));
        }
        ui.horizontal_wrapped(|ui| {
            for (i, title) in [
                format!("Équipement ({})", s.equipment.len()),
                format!("Sacs ({})", s.bags.len()),
                format!("Métiers ({})", s.professions.len()),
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
                        ui.push_id((item.bag, item.slot), |ui| {
                            self.view.item(ui, item, Vec2::splat(58.));
                        });
                    }
                });
                ui.add_space(6.);
                ui.small("Survolez un objet pour ses détails. Cliquez pour l'ouvrir sur Wowhead.");
            }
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
    fn portrait(&mut self, ui: &mut egui::Ui, class: &str, race: &str, size: Vec2) {
        let key = if race == "Orc" && class == "Démoniste" {
            "orc-warlock"
        } else if race == "Orc" && class == "Guerrier" {
            "orc-warrior"
        } else if race == "Tauren" && class == "Druide" {
            "tauren-druid"
        } else if race == "Éolide" && class == "Chaman" {
            "eolide-shaman"
        } else if race == "Troll" && class == "Chasseur" {
            "troll-hunter"
        } else if race == "Mort-vivant" && class == "Voleur" {
            "undead-rogue"
        } else {
            "emblem"
        };
        if !self.portraits.contains_key(key) {
            let bytes: &[u8] = match key {
                "orc-warlock" => include_bytes!("../assets/avatars/orc-warlock.jpg"),
                "orc-warrior" => include_bytes!("../assets/avatars/orc-warrior.jpg"),
                "tauren-druid" => include_bytes!("../assets/avatars/tauren-druid.jpg"),
                "eolide-shaman" => include_bytes!("../assets/avatars/eolide-shaman.jpg"),
                "troll-hunter" => include_bytes!("../assets/avatars/troll-hunter.jpg"),
                "undead-rogue" => include_bytes!("../assets/avatars/undead-rogue.jpg"),
                _ => include_bytes!("../assets/fantasy-original/tavern-emblem.png"),
            };
            if let Ok(image) = crate::remote_images::decode_image(bytes) {
                self.portraits.insert(
                    key.into(),
                    ui.ctx()
                        .load_texture(format!("addon-{key}"), image, Default::default()),
                );
            }
        }
        if let Some(texture) = self.portraits.get(key) {
            ui.add(
                egui::Image::new(texture)
                    .fit_to_exact_size(size)
                    .corner_radius(8),
            );
        }
    }
    fn item(&mut self, ui: &mut egui::Ui, item: &addon::ExportItem, size: Vec2) {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        ui.painter()
            .rect_filled(rect, 5., Color32::from_rgb(15, 31, 34));
        if let Some(url) = self.previews.icon_url(item.id) {
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(3.)), |ui| {
                self.images.show(ui, &url, size - Vec2::splat(6.));
            });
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
