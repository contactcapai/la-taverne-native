//! The real talent trees on the character sheet. The trees themselves (every talent, its
//! place, its ranks) come from ForeverDB.net through the group's server; the points come
//! from the character's own capture. Credit is shown under the trees, as ForeverDB asks.
use crate::addon::Snapshot;
use eframe::egui::{self, Color32, Rect, RichText, Sense, Stroke, Vec2};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::Read,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

const GOLD: Color32 = Color32::from_rgb(233, 196, 119);
const MUTED: Color32 = Color32::from_rgb(185, 168, 146);
const CELL: Vec2 = Vec2::new(100., 44.);
const GAP: Vec2 = Vec2::new(6., 14.);
/// A tree older than this is fetched again, in case the game changed it.
const STALE: i64 = 7 * 24 * 3600;
const RETRY: Duration = Duration::from_secs(300);

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ClassTrees {
    build: String,
    fetched_at: i64,
    trees: Vec<Tree>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Tree {
    name: String,
    talents: Vec<Node>,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Node {
    id: u64,
    name: String,
    tier: u32,
    column: u32,
    level: u32,
    max_ranks: u32,
    requires: Vec<Need>,
    ranks: Vec<Rank>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Need {
    id: u64,
    rank: u32,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Rank {
    spell_id: u64,
    text: String,
}
impl ClassTrees {
    /// Refuses anything that could not be a talent tree, wherever the file came from.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let trees: Self = serde_json::from_slice(bytes).ok()?;
        let sound = !trees.trees.is_empty()
            && trees.trees.len() <= 5
            && trees.trees.iter().all(|t| {
                !t.talents.is_empty()
                    && t.talents.len() <= 60
                    && t.talents.iter().all(|n| (1..=12).contains(&n.tier) && (1..=6).contains(&n.column))
            });
        sound.then_some(trees)
    }
}

/// ForeverDB's texts carry invisible marks between words; the fonts of the application would
/// draw them as empty boxes, so they are left out on screen (the saved file keeps them).
fn readable(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(*c as u32, 0x200B..=0x200F | 0x2060..=0x2064 | 0xFEFF))
        .collect()
}
/// The file name of a class, from the game's token (`PALADIN`).
fn slug(token: &str) -> Option<&'static str> {
    crate::protocol::CODEX_CLASSES.iter().copied().find(|c| c.eq_ignore_ascii_case(token))
}

#[derive(Default)]
pub struct TalentCodex {
    api: String,
    code: String,
    known: BTreeMap<&'static str, Arc<ClassTrees>>,
    worker: Option<(&'static str, mpsc::Receiver<Result<Vec<u8>, String>>)>,
    failed: BTreeMap<&'static str, (Instant, String)>,
}
impl TalentCodex {
    pub fn configure(&mut self, api: &str, code: &str) {
        if self.api != api || self.code != code {
            self.api = api.into();
            self.code = code.into();
            self.failed.clear();
        }
    }
    fn file(class: &str) -> std::path::PathBuf {
        crate::model::data_dir().join("codex").join(format!("talents-{class}.json"))
    }
    /// The trees of a class: memory, else this PC's copy, else the group's server (asked in
    /// the background; the answer shows at a later frame).
    fn trees(&mut self, class: &'static str, ctx: &egui::Context) -> Option<Arc<ClassTrees>> {
        if let Some((asked, rx)) = &self.worker {
            match rx.try_recv() {
                Ok(Ok(bytes)) => {
                    if let Some(trees) = ClassTrees::parse(&bytes) {
                        let file = Self::file(asked);
                        if let Some(folder) = file.parent() {
                            let _ = std::fs::create_dir_all(folder);
                        }
                        let _ = std::fs::write(file, &bytes);
                        self.known.insert(asked, Arc::new(trees));
                    } else {
                        self.failed.insert(asked, (Instant::now(), "Arbres reçus illisibles.".into()));
                    }
                    self.worker = None;
                }
                Ok(Err(message)) => {
                    self.failed.insert(asked, (Instant::now(), message));
                    self.worker = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.worker = None,
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
            }
        }
        if !self.known.contains_key(class) {
            if let Some(trees) = std::fs::read(Self::file(class)).ok().and_then(|b| ClassTrees::parse(&b)) {
                self.known.insert(class, Arc::new(trees));
            }
        }
        let known = self.known.get(class).cloned();
        let fresh = known
            .as_ref()
            .is_some_and(|t| chrono::Utc::now().timestamp() - t.fetched_at < STALE);
        let waited = self.failed.get(class).is_none_or(|(at, _)| at.elapsed() > RETRY);
        if !fresh && waited && self.worker.is_none() && !self.code.trim().is_empty() && !self.api.is_empty() {
            self.fetch(class);
        }
        known
    }
    fn fetch(&mut self, class: &'static str) {
        let (api, code) = (self.api.clone(), self.code.clone());
        let (tx, rx) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new().name("talents".into()).spawn(move || {
            let result = (|| -> Result<Vec<u8>, String> {
                let root = reqwest::Url::parse(&api).map_err(|_| "Adresse du serveur invalide")?;
                let local = matches!(root.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
                if !(root.scheme() == "https" || local && root.scheme() == "http") {
                    return Err("Serveur HTTPS requis".into());
                }
                let client = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(12))
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .map_err(|e| e.to_string())?;
                let answer = client
                    .post(root.join("/v1/codex/talents").map_err(|e| e.to_string())?)
                    .json(&serde_json::json!({ "code": code, "class": class }))
                    .send()
                    .map_err(|_| "Serveur du groupe injoignable.".to_string())?;
                let status = answer.status().as_u16();
                if status != 200 {
                    return Err(match status {
                        404 => "Les arbres de talents arrivent avec la prochaine mise à jour du serveur.".into(),
                        401 => "Code du groupe refusé.".into(),
                        _ => format!("Serveur : {status}"),
                    });
                }
                let mut bytes = vec![];
                answer.take(600_001).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                if bytes.len() > 600_000 {
                    return Err("Réponse trop volumineuse".into());
                }
                Ok(bytes)
            })();
            let _ = tx.send(result);
        });
        match spawned {
            Ok(_) => self.worker = Some((class, rx)),
            Err(e) => {
                self.failed.insert(class, (Instant::now(), e.to_string()));
            }
        }
    }

    /// Draws the trees and returns true; false when there is nothing to draw yet, so that the
    /// caller falls back to the plain list (with `note` saying why, when it is worth saying).
    pub fn draw(&mut self, ui: &mut egui::Ui, s: &Snapshot, note: &mut String) -> bool {
        let Some(class) = slug(&s.class_token()) else { return false };
        let Some(trees) = self.trees(class, ui.ctx()) else {
            *note = match (&self.worker, self.failed.get(class)) {
                (Some(_), _) => "Chargement des arbres de talents…".into(),
                (None, Some((_, message))) => message.clone(),
                _ => String::new(),
            };
            return false;
        };
        // What the character has: by spell when the capture has it, else by place in the tab.
        let by_spell: BTreeMap<u64, (u32, &str)> = s
            .talents
            .iter()
            .flat_map(|t| &t.talents)
            .filter_map(|t| Some((t.spell_id?, (t.rank, t.name.as_str()))))
            .collect();
        let by_place: BTreeMap<(usize, u32, u32), (u32, &str)> = s
            .talents
            .iter()
            .enumerate()
            .flat_map(|(tab, t)| t.talents.iter().map(move |x| ((tab, x.tier, x.column), (x.rank, x.name.as_str()))))
            .collect();
        let held = |tab: usize, node: &Node| -> Option<(u32, &str)> {
            node.ranks
                .iter()
                .find_map(|r| by_spell.get(&r.spell_id).copied())
                .or_else(|| by_spell.is_empty().then(|| by_place.get(&(tab, node.tier, node.column)).copied()).flatten())
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(18., 14.);
            for (tab, tree) in trees.trees.iter().enumerate() {
                let ranks: BTreeMap<u64, u32> =
                    tree.talents.iter().filter_map(|n| Some((n.id, held(tab, n)?.0))).collect();
                let points: u32 = ranks.values().sum();
                // The capture names the tree in the game's language; ForeverDB only in English.
                let title = s
                    .talents
                    .iter()
                    .find(|t| {
                        t.points > 0
                            && t.talents.iter().any(|x| {
                                tree.talents
                                    .iter()
                                    .any(|n| x.spell_id.is_some_and(|id| n.ranks.iter().any(|r| r.spell_id == id)))
                            })
                    })
                    .or_else(|| by_spell.is_empty().then(|| s.talents.get(tab)).flatten())
                    .map_or(tree.name.as_str(), |t| t.name.as_str());
                let tiers = tree.talents.iter().map(|n| n.tier).max().unwrap_or(1) as f32;
                let size = Vec2::new(4. * CELL.x + 3. * GAP.x + 20., 34. + tiers * (CELL.y + GAP.y) + 6.);
                let (block, _) = ui.allocate_exact_size(size, Sense::hover());
                let painter = ui.painter_at(block);
                painter.rect_filled(block, 12., Color32::from_rgb(38, 29, 23));
                painter.rect_stroke(
                    block,
                    12.,
                    Stroke::new(1., if points > 0 { GOLD.gamma_multiply(0.6) } else { Color32::from_rgb(91, 73, 58) }),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    block.left_top() + Vec2::new(12., 17.),
                    egui::Align2::LEFT_CENTER,
                    title,
                    egui::FontId::proportional(15.),
                    if points > 0 { GOLD } else { MUTED },
                );
                painter.text(
                    block.right_top() + Vec2::new(-12., 17.),
                    egui::Align2::RIGHT_CENTER,
                    format!("{points} pts"),
                    egui::FontId::proportional(13.),
                    if points > 0 { GOLD } else { MUTED },
                );
                let place = |n: &Node| {
                    Rect::from_min_size(
                        block.left_top()
                            + Vec2::new(
                                10. + (n.column.clamp(1, 4) - 1) as f32 * (CELL.x + GAP.x),
                                34. + (n.tier - 1) as f32 * (CELL.y + GAP.y),
                            ),
                        CELL,
                    )
                };
                // The links first, under the talents.
                for node in &tree.talents {
                    for need in &node.requires {
                        if let Some(parent) = tree.talents.iter().find(|n| n.id == need.id) {
                            let met = ranks.get(&need.id).is_some_and(|r| *r >= need.rank);
                            painter.line_segment(
                                [place(parent).center_bottom(), place(node).center_top()],
                                Stroke::new(2., if met { GOLD } else { Color32::from_rgb(91, 73, 58) }),
                            );
                        }
                    }
                }
                for node in &tree.talents {
                    let rect = place(node);
                    let have = held(tab, node);
                    let rank = have.map_or(0, |h| h.0);
                    let full = rank >= node.max_ranks.max(1);
                    let response = ui.interact(rect, ui.id().with(("talent", tab, node.id)), Sense::hover());
                    painter.rect_filled(
                        rect,
                        8.,
                        if rank > 0 { Color32::from_rgb(66, 50, 30) } else { Color32::from_rgb(29, 22, 18) },
                    );
                    painter.rect_stroke(
                        rect,
                        8.,
                        Stroke::new(
                            if response.hovered() { 1.8 } else { 1.1 },
                            if rank > 0 || response.hovered() { GOLD } else { Color32::from_rgb(91, 73, 58) },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    // The game's own name from the capture when the talent is learnt.
                    let name = have.map(|h| h.1).filter(|n| !n.is_empty()).unwrap_or(&node.name);
                    let mut job = egui::text::LayoutJob::simple(
                        readable(name),
                        egui::FontId::proportional(11.),
                        if rank > 0 { Color32::from_rgb(244, 232, 205) } else { MUTED.gamma_multiply(0.75) },
                        CELL.x - 12.,
                    );
                    job.wrap.max_rows = 2;
                    job.wrap.overflow_character = Some('…');
                    job.halign = egui::Align::Center;
                    let text = painter.layout_job(job);
                    painter.galley(
                        egui::pos2(rect.center().x, rect.top() + (CELL.y - 11. - text.size().y) / 2.),
                        text,
                        Color32::WHITE,
                    );
                    painter.text(
                        rect.center_bottom() + Vec2::new(0., -7.),
                        egui::Align2::CENTER_CENTER,
                        format!("{rank} / {}", node.max_ranks.max(1)),
                        egui::FontId::proportional(10.),
                        if full { Color32::from_rgb(140, 214, 140) } else if rank > 0 { GOLD } else { MUTED.gamma_multiply(0.7) },
                    );
                    response.on_hover_ui(|ui| {
                        ui.set_max_width(340.);
                        ui.label(RichText::new(readable(name)).color(GOLD).strong());
                        ui.small(format!(
                            "Rang {rank} sur {} · rangée {} · niveau {} requis",
                            node.max_ranks.max(1),
                            node.tier,
                            node.level
                        ));
                        let shown = (rank.max(1) as usize).min(node.ranks.len());
                        if let Some(text) = shown.checked_sub(1).and_then(|i| node.ranks.get(i)) {
                            ui.label(readable(&text.text));
                        }
                        if rank > 0 && !full {
                            if let Some(next) = node.ranks.get(rank as usize) {
                                ui.add_space(4.);
                                ui.small("Rang suivant :");
                                ui.label(RichText::new(readable(&next.text)).color(MUTED));
                            }
                        }
                        ui.small("Data from ForeverDB.net");
                    });
                }
            }
        });
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.small("Arbres de talents :");
            ui.hyperlink_to(RichText::new("Data from ForeverDB.net").small(), "https://foreverdb.net");
            if !trees.build.is_empty() {
                ui.small(format!("· version du jeu {}", trees.build));
            }
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn talent_trees_are_checked_and_their_hidden_marks_left_out() {
        let good = br#"{"build":"1.60","fetchedAt":5,"trees":[{"name":"Holy","talents":[
            {"id":1,"name":"Focalisation","tier":1,"column":2,"level":10,"maxRanks":5,
             "requires":[{"id":9,"rank":2}],"ranks":[{"spellId":20205,"text":"Conf\u200b\u2063ere"}]}]}]}"#;
        let trees = ClassTrees::parse(good).expect("a sound tree");
        assert_eq!(trees.trees[0].talents[0].requires[0].rank, 2);
        assert_eq!(readable(&trees.trees[0].talents[0].ranks[0].text), "Confere");
        // A place outside the grid, or no tree at all: refused.
        assert!(ClassTrees::parse(br#"{"trees":[{"name":"x","talents":[{"id":1,"tier":40,"column":1}]}]}"#).is_none());
        assert!(ClassTrees::parse(br#"{"trees":[]}"#).is_none());
        assert_eq!(slug("PALADIN"), Some("paladin"));
        assert_eq!(slug("DEATHKNIGHT"), None);
    }
}
