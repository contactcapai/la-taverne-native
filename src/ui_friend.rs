//! Read-only companion workspace. Local character editing is never reachable here.
use crate::{model::{self, shared_adventures::*}, App, GOLD, MUTED};
use eframe::egui::{self, RichText, Vec2, Color32};

#[derive(Default)]
pub struct FriendView {
    owner: String,
    characters: Vec<SharedAdventure>,
    selected: usize,
    tab: usize,
    legacy: bool,
    previews: crate::item_preview::NativeItemPreviews,
    images: crate::remote_images::RemoteImages,
}
impl FriendView {
    pub(crate) fn preview_tab(&mut self, tab:usize) { self.tab=tab.min(2); }
    pub fn open(&mut self, name: String, mut character: model::Character) {
        character.sanitize();
        self.owner = model::clean_text(&name, 64);
        self.characters = character.adventures;
        self.legacy = self.characters.is_empty();
        if self.legacy {
            if let Some(card) = character.card {
                self.characters.push(SharedAdventure {
                    key: format!("card-{}",card.id), name:card.display_name(), level:card.level,
                    race:card.race, class_name:card.class_name, faction:card.faction,
                    captured_at:card.retrieved_at.as_ref().and_then(|s|chrono::DateTime::parse_from_rfc3339(s).ok()).map_or(0,|d|d.timestamp()),
                    equipment:card.equipment.into_iter().map(|item|SharedItem {
                        id:item.id.unwrap_or(0),name:item.name,slot:0,
                    }).collect(), ..Default::default()
                });
            }
        }
        self.selected = self.characters.iter().position(|c|c.main).unwrap_or(0);
        self.tab = 0;
    }

    fn draw(&mut self, ui:&mut egui::Ui, local_quests:&[u64], textures:&std::collections::BTreeMap<String,egui::TextureHandle>) -> bool {
        self.previews.poll();
        let mut calendar = false;
        let height = ui.available_height().max(300.);
        let side = if ui.available_width() < 780. {155.} else {205.};
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(side,height),egui::Layout::top_down(egui::Align::Min),|ui| {
                ui.set_width(side);
                ui.heading(RichText::new("COMPAGNON").color(GOLD));
                ui.label(RichText::new(&self.owner).strong());
                ui.small("Personnages partagés");
                ui.separator();
                egui::ScrollArea::vertical().id_salt("friend-roster").max_height((height-160.).max(100.)).show(ui,|ui| {
                    for (i,c) in self.characters.iter().enumerate() {
                        let text=format!("{}{}\nNiv. {} · {}",if c.main {"★ "} else {""},c.name,c.level,c.class_name);
                        if ui.add_sized([side-8.,60.],egui::Button::new(text).selected(i==self.selected)).clicked() {
                            self.selected=i;
                        }
                    }
                });
                ui.separator();
                if ui.button("Préparer une sortie").clicked() {calendar=true;}
                ui.small("Sacs et banque privés");
            });
            ui.separator();
            let width=ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(width,height),egui::Layout::top_down(egui::Align::Min),|ui| {
                ui.set_width(width);
                let Some(c)=self.characters.get(self.selected).cloned() else {
                    ui.heading("Son carnet n'est pas encore partagé");
                    ui.label("Ton compagnon peut choisir les personnages à partager dans son carnet d'aventures, puis rejoindre ce salon avec la nouvelle version.");
                    return;
                };
                ui.horizontal(|ui| {
                    let key=portrait_key(&c.race,&c.class_name);
                    if let Some(texture)=textures.get(key) {
                        ui.add(egui::Image::new(texture).fit_to_exact_size(Vec2::splat(76.)).corner_radius(8));
                    }
                    ui.vertical(|ui| {
                        ui.heading(RichText::new(&c.name).color(GOLD));
                        ui.label(format!("Niveau {} · {} · {}",c.level,c.race,c.class_name));
                        if !c.realm.is_empty() {ui.small(&c.realm);}
                        ui.label(RichText::new(date_label(c.captured_at)).small().color(MUTED));
                    });
                });
                if self.legacy {ui.small("Fiche classique : ce compagnon n'a pas encore partagé ses relevés et ses rerolls.");}
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui| {
                    for (i,label) in ["Équipement","Métiers","Quêtes de donjon"].iter().enumerate() {
                        ui.selectable_value(&mut self.tab,i,*label);
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().id_salt(("friend-content",self.selected,self.tab)).auto_shrink([false,false]).show(ui,|ui| {
                    match self.tab {
                        0=>self.equipment(ui,&c),
                        1=>{
                            if c.professions.is_empty() {ui.label("Aucun métier partagé dans ce relevé.");}
                            for p in &c.professions {
                                panel().show(ui,|ui| {
                                    ui.set_width((width-42.).max(100.));
                                    ui.label(RichText::new(&p.name).strong().color(GOLD));
                                    let value=if p.max_rank>0 {p.rank as f32/p.max_rank as f32} else {0.};
                                    ui.add(egui::ProgressBar::new(value).text(format!("{} / {}",p.rank,p.max_rank)));
                                });
                                ui.add_space(8.);
                            }
                        },
                        _=>{
                            ui.label("Comparaison avec ton personnage sélectionné dans le carnet.");
                            ui.small("Les quêtes partagées sont un aperçu : ouvre Dungeon Journal en jeu pour les prérequis et le guidage complet.");
                            if c.quests_total > c.quests.len() as u32 {
                                ui.colored_label(MUTED,format!("Aperçu limité : {} quêtes affichées sur {} dans le relevé.",c.quests.len(),c.quests_total));
                            }
                            if c.quests.is_empty() {ui.label("Aucune quête partagée. Ton compagnon doit autoriser le partage de sa progression et actualiser son relevé.");}
                            if local_quests.is_empty() {ui.colored_label(MUTED,"Sélectionne un de tes personnages avec un relevé de quêtes pour repérer les quêtes communes.");}
                            let mut quests=c.quests.clone();
                            quests.sort_by_key(|q|(!local_quests.contains(&q.id),q.dungeon.clone(),q.name.clone()));
                            for q in &quests {
                                panel().show(ui,|ui| {
                                    ui.set_width((width-42.).max(100.));
                                    ui.label(RichText::new(&q.name).strong());
                                    ui.label(format!("{} · {}",q.dungeon,status_label(&q.status)));
                                    if ["todo","active"].contains(&q.status.as_str()) && local_quests.contains(&q.id) {
                                        ui.colored_label(GOLD,"Quête commune à préparer ensemble");
                                    }
                                });
                                ui.add_space(6.);
                            }
                        }
                    }
                });
            });
        });
        calendar
    }
    fn equipment(&mut self,ui:&mut egui::Ui,c:&SharedAdventure) {
        if c.equipment.is_empty() {ui.label("Aucun équipement partagé dans ce relevé.");return;}
        let columns=if ui.available_width()>540. {2} else {1};
        let width=(ui.available_width()-12.*columns as f32)/columns as f32;
        egui::Grid::new("friend-equipment").num_columns(columns).spacing([10.,8.]).show(ui,|ui| {
            for (index,item) in c.equipment.iter().enumerate() {
                panel().show(ui,|ui| {
                    ui.set_width((width-24.).max(100.));
                    ui.horizontal(|ui| {
                        if item.id>0 {
                            if let Some(url)=self.previews.icon_url(item.id) {self.images.show(ui,&url,Vec2::splat(40.));}
                        }
                        ui.vertical(|ui| {
                            ui.small(slot_label(item.slot));
                            let response=ui.label(RichText::new(&item.name).color(Color32::LIGHT_BLUE));
                            self.previews.bind(response,&model::Item{id:Some(item.id),name:item.name.clone(),..Default::default()});
                        });
                    });
                });
                if (index+1)%columns==0 {ui.end_row();}
            }
        });
    }
}
impl App {
    pub(crate) fn draw_friend(&mut self,ui:&mut egui::Ui) {
        let local=self.addon_panel.local_quest_ids();
        if self.friend_view.draw(ui,&local,&self.textures) {
            self.addon_panel.preview_tab(4);
            self.window="character".into();
        }
    }
}
fn panel()->egui::Frame {egui::Frame::new().fill(Color32::from_rgb(46, 35, 27)).corner_radius(8).inner_margin(10)}
fn date_label(timestamp:i64)->String {
    if timestamp<=0 {return "Date du relevé inconnue".into();}
    chrono::DateTime::from_timestamp(timestamp,0).map(|d|format!("Dernier relevé : {}",d.with_timezone(&chrono::Local).format("%d/%m/%Y à %H:%M"))).unwrap_or_else(||"Date du relevé inconnue".into())
}
fn status_label(s:&str)->&str {match s {"done"=>"Terminée","active"=>"En cours","todo"=>"À préparer",_=>"État inconnu"}}
fn slot_label(slot:u32)->&'static str {match slot {1=>"Tête",2=>"Cou",3=>"Épaules",4=>"Chemise",5=>"Torse",6=>"Taille",7=>"Jambes",8=>"Pieds",9=>"Poignets",10=>"Mains",11|12=>"Anneau",13|14=>"Bijou",15=>"Dos",16=>"Main droite",17=>"Main gauche",18=>"À distance",19=>"Tabard",_=>"Objet"}}
pub(crate) fn portrait_key(race:&str,class:&str)->&'static str {match(race,class) {("Orc","Démoniste")=>"orc-warlock",("Orc","Guerrier")=>"orc-warrior",("Tauren","Druide")=>"tauren-druid",("Éolide","Chaman")=>"eolide-shaman",("Troll","Chasseur")=>"troll-hunter",("Mort-vivant","Voleur")=>"undead-rogue",_=>"emblem"}}
