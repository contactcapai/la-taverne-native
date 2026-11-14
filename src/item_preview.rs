//! Native Forever/fr Wowhead previews. Fetches JSON only; HTML is parsed as inert data.
//! Verified public contract: https://wow.zamimg.com/js/tooltips.js, CLASSICPLUS=16,
//! selector "forever", /tooltip/item/{id}?dataEnv=16&locale=2. No script is executed.
use crate::model::{self, Item};
use eframe::egui::{self, Color32};
use scraper::{ElementRef, Html};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::Read,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
const JSON_LIMIT: usize = 64 * 1024;
const HTML_LIMIT: usize = 48 * 1024;
const TEXT_LIMIT: usize = 16 * 1024;
const CACHE_LIMIT: usize = 2 * 1024 * 1024;
const LINE_LIMIT: usize = 80;
const SPAN_LIMIT: usize = 256;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Ink {
    #[default]
    Normal,
    Gray,
    White,
    Green,
    Blue,
    Purple,
    Orange,
    Gold,
    Red,
}
impl Ink {
    fn color(self) -> Color32 {
        match self {
            Self::Normal => Color32::from_rgb(230, 234, 222),
            Self::Gray => Color32::from_rgb(168, 180, 177),
            Self::White => Color32::from_rgb(243, 241, 234),
            Self::Green => Color32::from_rgb(130, 224, 149),
            Self::Blue => Color32::from_rgb(123, 186, 255),
            Self::Purple => Color32::from_rgb(206, 159, 252),
            Self::Orange => Color32::from_rgb(255, 180, 109),
            Self::Gold => Color32::from_rgb(237, 202, 131),
            Self::Red => Color32::from_rgb(246, 146, 146),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Style {
    bold: bool,
    ink: Ink,
}
#[derive(Debug)]
struct Span {
    text: String,
    style: Style,
}
#[derive(Debug, Default)]
struct Line {
    spans: Vec<Span>,
}
#[derive(Debug)]
pub struct ItemPreview {
    pub name: String,
    icon: String,
    lines: Vec<Line>,
    bytes: usize,
}
struct Builder {
    lines: Vec<Line>,
    current: Line,
    text_bytes: usize,
    spans: usize,
}
impl Builder {
    fn new() -> Self {
        Self {
            lines: Vec::new(),
            current: Line::default(),
            text_bytes: 0,
            spans: 0,
        }
    }
    fn newline(&mut self) {
        if !self.current.spans.is_empty() && self.lines.len() < LINE_LIMIT {
            self.lines.push(std::mem::take(&mut self.current));
        }
    }
    fn text(&mut self, text: &str, style: Style) {
        if self.lines.len() >= LINE_LIMIT
            || self.spans >= SPAN_LIMIT
            || self.text_bytes >= TEXT_LIMIT
        {
            return;
        }
        let mut clean = String::new();
        let mut space = false;
        for c in text.chars() {
            if c.is_whitespace() {
                if !space {
                    clean.push(' ')
                }
                space = true;
            } else if !c.is_control()
                && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            {
                clean.push(c);
                space = false;
            }
        }
        if self.current.spans.is_empty() {
            clean = clean.trim_start().into();
        }
        let remaining = TEXT_LIMIT - self.text_bytes;
        while clean.len() > remaining {
            clean.pop();
        }
        if clean.is_empty() {
            return;
        }
        self.text_bytes += clean.len();
        if let Some(last) = self
            .current
            .spans
            .last_mut()
            .filter(|span| span.style == style)
        {
            last.text.push_str(&clean);
        } else if self.current.spans.len() < 32 {
            self.current.spans.push(Span { text: clean, style });
            self.spans += 1;
        }
    }
}
fn style_for(element: ElementRef<'_>, mut inherited: Style) -> Style {
    if matches!(element.value().name(), "b" | "strong" | "h1" | "h2" | "h3") {
        inherited.bold = true;
    }
    for class in element
        .value()
        .attr("class")
        .unwrap_or("")
        .split_ascii_whitespace()
    {
        inherited.ink = match class {
            "q0" => Ink::Gray,
            "q1" => Ink::White,
            "q2" => Ink::Green,
            "q3" => Ink::Blue,
            "q4" => Ink::Purple,
            "q5" => Ink::Orange,
            "q6" | "q7" | "q8" | "q" | "moneygold" => Ink::Gold,
            "q10" | "q9" => Ink::Red,
            _ => inherited.ink,
        };
    }
    inherited
}
fn walk(element: ElementRef<'_>, style: Style, out: &mut Builder, depth: usize) {
    if depth > 32 || out.lines.len() >= LINE_LIMIT {
        return;
    }
    let tag = element.value().name();
    if matches!(
        tag,
        "script"
            | "style"
            | "iframe"
            | "object"
            | "embed"
            | "svg"
            | "math"
            | "template"
            | "noscript"
            | "link"
            | "meta"
            | "input"
            | "button"
            | "textarea"
            | "select"
            | "video"
            | "audio"
            | "canvas"
    ) {
        return;
    }
    if element.value().attr("hidden").is_some() {
        return;
    }
    let style = style_for(element, style);
    if tag == "br" {
        out.newline();
        return;
    }
    let block = matches!(
        tag,
        "table" | "tr" | "div" | "p" | "ul" | "ol" | "li" | "h1" | "h2" | "h3"
    );
    if block {
        out.newline();
    }
    if matches!(tag, "td" | "th") && !out.current.spans.is_empty() {
        out.text("  ·  ", style);
    }
    if tag == "li" {
        out.text("• ", style);
    }
    for node in element.children() {
        if let Some(child) = ElementRef::wrap(node) {
            walk(child, style, out, depth + 1);
        } else if let Some(text) = node.value().as_text() {
            out.text(text, style);
        }
    }
    let classes = element.value().attr("class").unwrap_or("");
    for class in classes.split_ascii_whitespace() {
        match class {
            "moneygold" => out.text(" po ", style),
            "moneysilver" => out.text(" pa ", style),
            "moneycopper" => out.text(" pc ", style),
            _ => {}
        }
    }
    if block {
        out.newline();
    }
}

pub fn valid_item_id(id: u64) -> bool {
    id > 0 && id < 1_000_000_000
}
pub fn endpoint(id: u64) -> Result<String, String> {
    if !valid_item_id(id) {
        return Err("Identifiant d’objet invalide".into());
    }
    Ok(format!(
        "https://nether.wowhead.com/tooltip/item/{id}?locale=2&dataEnv=16"
    ))
}
pub fn parse_json(bytes: &[u8]) -> Result<ItemPreview, String> {
    if bytes.len() > JSON_LIMIT {
        return Err("Réponse Wowhead trop volumineuse".into());
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| "Aperçu Wowhead illisible")?;
    if value
        .get("error")
        .is_some_and(|error| !error.is_null() && error != false)
    {
        return Err("Objet indisponible chez Wowhead".into());
    }
    let name = model::clean_text(value["name"].as_str().unwrap_or(""), 200);
    let html = value["tooltip"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= HTML_LIMIT)
        .ok_or("Aperçu Wowhead absent ou trop volumineux")?;
    let fragment = Html::parse_fragment(html);
    let mut builder = Builder::new();
    walk(fragment.root_element(), Style::default(), &mut builder, 0);
    builder.newline();
    if builder.lines.is_empty() {
        return Err("Aperçu Wowhead sans texte exploitable".into());
    }
    let bytes = name.capacity()
        + builder.lines.capacity() * std::mem::size_of::<Line>()
        + builder
            .lines
            .iter()
            .map(|line| {
                line.spans.capacity() * std::mem::size_of::<Span>()
                    + line
                        .spans
                        .iter()
                        .map(|span| span.text.capacity())
                        .sum::<usize>()
            })
            .sum::<usize>();
    Ok(ItemPreview {
        icon: value["icon"]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.len() < 120
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
            .unwrap_or("")
            .to_lowercase(),
        name,
        lines: builder.lines,
        bytes,
    })
}
fn fetch(id: u64) -> Result<ItemPreview, String> {
    let url = endpoint(id)?;
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("LaTaverneNative/0.2.0 (native item tooltip)")
        .build()
        .map_err(|_| "Chargement Wowhead indisponible")?;
    let response = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Aperçu Wowhead indisponible. Le lien reste utilisable.")?;
    if response
        .content_length()
        .is_some_and(|n| n > JSON_LIMIT as u64)
    {
        return Err("Réponse Wowhead trop volumineuse".into());
    }
    let mut bytes = Vec::new();
    response
        .take(JSON_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Chargement Wowhead interrompu")?;
    parse_json(&bytes)
}
struct Entry {
    preview: Result<ItemPreview, String>,
    retrieved: Instant,
    touched: Instant,
    bytes: usize,
}
struct ResultMessage {
    id: u64,
    result: Result<ItemPreview, String>,
}
struct Trigger {
    entered: Instant,
    last_seen: Instant,
    closed: bool,
    shown: bool,
}
pub struct NativeItemPreviews {
    entries: BTreeMap<u64, Entry>,
    active: BTreeSet<u64>,
    sender: Sender<ResultMessage>,
    receiver: Receiver<ResultMessage>,
    triggers: HashMap<egui::Id, Trigger>,
}
impl Default for NativeItemPreviews {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            entries: BTreeMap::new(),
            active: BTreeSet::new(),
            sender,
            receiver,
            triggers: HashMap::new(),
        }
    }
}
impl NativeItemPreviews {
    pub fn icon_url(&mut self, id: u64) -> Option<String> {
        self.request(id);
        self.entries
            .get(&id)
            .and_then(|e| e.preview.as_ref().ok())
            .filter(|p| !p.icon.is_empty())
            .map(|p| {
                format!(
                    "https://wow.zamimg.com/images/wow/icons/large/{}.jpg",
                    p.icon
                )
            })
    }
    pub fn bind(&mut self, response: egui::Response, item: &Item) -> egui::Response {
        self.attach(&response, item);
        response
    }
    pub fn poll(&mut self) {
        for message in self.receiver.try_iter() {
            self.active.remove(&message.id);
            let bytes = message
                .result
                .as_ref()
                .map(|preview| preview.bytes)
                .unwrap_or(256);
            self.entries.insert(
                message.id,
                Entry {
                    preview: message.result,
                    retrieved: Instant::now(),
                    touched: Instant::now(),
                    bytes,
                },
            );
        }
        while self.entries.len() > 128
            || self
                .entries
                .values()
                .map(|entry| entry.bytes)
                .sum::<usize>()
                > CACHE_LIMIT
        {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.touched)
                .map(|(id, _)| *id);
            if let Some(id) = oldest {
                self.entries.remove(&id);
            } else {
                break;
            }
        }
        self.triggers
            .retain(|_, trigger| trigger.last_seen.elapsed() < Duration::from_secs(2));
    }
    pub fn request(&mut self, id: u64) {
        if std::env::var_os("TAVERNE_NATIVE_RENDER_CHECK").is_some() {
            return;
        }
        self.poll();
        if !valid_item_id(id) || self.active.len() >= 2 || self.active.contains(&id) {
            return;
        }
        if let Some(entry) = self.entries.get(&id) {
            let ttl = if entry.preview.is_ok() {
                Duration::from_secs(86400)
            } else {
                Duration::from_secs(60)
            };
            if entry.retrieved.elapsed() < ttl {
                return;
            }
        }
        self.active.insert(id);
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let result = fetch(id);
            let _ = sender.send(ResultMessage { id, result });
        });
    }
    /// Attach to the actual item widget. Hover is delayed; keyboard focus also opens it.
    /// Escape consumes only the preview's close action, preserving the parent character window.
    pub fn attach(&mut self, response: &egui::Response, item: &Item) {
        let Some(id) = item.id.filter(|id| valid_item_id(*id)) else {
            return;
        };
        self.poll();
        let active = response.hovered() || response.has_focus();
        let was_shown = self.triggers.get(&response.id).is_some_and(|trigger| {
            trigger.shown && trigger.last_seen.elapsed() < Duration::from_millis(250)
        });
        let escape = was_shown
            && response
                .ctx
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if escape {
            if let Some(trigger) = self.triggers.get_mut(&response.id) {
                trigger.closed = true;
            }
        }
        if active {
            let trigger = self.triggers.entry(response.id).or_insert_with(|| Trigger {
                entered: Instant::now(),
                last_seen: Instant::now(),
                closed: false,
                shown: false,
            });
            trigger.last_seen = Instant::now();
        }
        let closed = self
            .triggers
            .get(&response.id)
            .is_some_and(|trigger| trigger.closed);
        if closed {
            if !active {
                self.triggers.remove(&response.id);
            }
            return;
        }
        let ready = self
            .triggers
            .get(&response.id)
            .is_some_and(|trigger| trigger.entered.elapsed() >= Duration::from_millis(300));
        if active && !ready {
            response
                .ctx
                .request_repaint_after(Duration::from_millis(50));
            return;
        }
        let displayed = if response.has_focus() {
            egui::Tooltip::for_widget(response)
                .width(360.0)
                .show(|ui| self.show(ui, id, item))
                .is_some()
        } else {
            egui::Tooltip::for_enabled(response)
                .width(360.0)
                .show(|ui| self.show(ui, id, item))
                .is_some()
        };
        if displayed {
            let trigger = self.triggers.entry(response.id).or_insert_with(|| Trigger {
                entered: Instant::now(),
                last_seen: Instant::now(),
                closed: false,
                shown: true,
            });
            trigger.last_seen = Instant::now();
            trigger.shown = true;
        } else if !active {
            self.triggers.remove(&response.id);
        }
    }
    pub fn tooltip(&mut self, ui: &mut egui::Ui, item: &Item) {
        if let Some(id) = item.id {
            self.show(ui, id, item);
        } else {
            fallback(ui, item);
            ui.small("Cet objet ne possède pas d’identifiant d’aperçu.");
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, id: u64, fallback_item: &Item) {
        self.poll();
        ui.set_width(ui.available_width().clamp(220.0, 360.0));
        if !valid_item_id(id) {
            fallback(ui, fallback_item);
            ui.small("Aperçu indisponible : identifiant d’objet invalide.");
            return;
        }
        self.request(id);
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.touched = Instant::now();
            match &entry.preview {
                Ok(preview) => {
                    egui::ScrollArea::vertical()
                        .id_salt(("native-wowhead-preview", id))
                        .max_height(390.0)
                        .show(ui, |ui| {
                            for (index, line) in preview.lines.iter().enumerate() {
                                let mut job = egui::text::LayoutJob::default();
                                job.wrap.max_width = ui.available_width();
                                for span in &line.spans {
                                    job.append(
                                        &span.text,
                                        0.0,
                                        egui::TextFormat {
                                            font_id: egui::FontId::proportional(if index == 0 {
                                                15.0
                                            } else {
                                                13.0
                                            }),
                                            color: span.style.ink.color(),
                                            italics: false,
                                            extra_letter_spacing: if span.style.bold {
                                                0.35
                                            } else {
                                                0.0
                                            },
                                            ..Default::default()
                                        },
                                    );
                                }
                                ui.label(job);
                            }
                        });
                }
                Err(error) => {
                    fallback(ui, fallback_item);
                    ui.small(error);
                }
            }
        } else {
            fallback(ui, fallback_item);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.small("Chargement de l’aperçu Wowhead…");
            });
        }
        if self.active.contains(&id) {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        ui.separator();
        ui.hyperlink_to(
            "Voir l’objet sur Wowhead",
            model::wowhead_item_url(id).unwrap_or_default(),
        );
        ui.label(
            egui::RichText::new(
                "Données Wowhead · Forever · Français\nTextes du jeu © Blizzard Entertainment",
            )
            .size(10.0)
            .color(crate::MUTED),
        );
    }
}
fn fallback(ui: &mut egui::Ui, item: &Item) {
    ui.label(
        egui::RichText::new(if item.name.is_empty() {
            "Objet"
        } else {
            &item.name
        })
        .strong()
        .color(crate::GOLD),
    );
    let mut parts = Vec::new();
    if !item.quality.is_empty() {
        parts.push(item.quality.clone());
    }
    if !item.slot.is_empty() {
        parts.push(item.slot.clone());
    }
    if let Some(level) = item.level {
        parts.push(format!("Niveau {level}"));
    }
    if !parts.is_empty() {
        ui.small(parts.join(" · "));
    }
    ui.small("Informations déjà connues de La Taverne");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain(preview: &ItemPreview) -> String {
        preview
            .lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    #[test]
    fn html_is_inert_and_unsafe_subtrees_are_discarded() {
        let data = serde_json::json!({"name":"Objet","tooltip":"<b class='q4' onclick='steal()'>Objet &amp; test</b><script>STEAL_SCRIPT()</script><iframe src='https://evil.invalid'>IFRAME</iframe><style>EVIL_CSS</style><svg><text>SVG</text></svg><br><span class='q2'>+3 Endurance</span><a href='javascript:steal()'>Effet utile</a><img src='https://evil.invalid/pixel' width='999999999'>"});
        let preview = parse_json(data.to_string().as_bytes()).unwrap();
        let text = plain(&preview);
        assert!(text.contains("Objet & test"));
        assert!(text.contains("+3 Endurance"));
        assert!(text.contains("Effet utile"));
        for forbidden in [
            "STEAL",
            "IFRAME",
            "EVIL_CSS",
            "SVG",
            "javascript:",
            "evil.invalid",
        ] {
            assert!(!text.contains(forbidden));
        }
        assert!(preview.lines[0]
            .spans
            .iter()
            .any(|span| span.style.bold && span.style.ink == Ink::Purple));
    }
    #[test]
    fn preserves_rows_currencies_and_unknown_stats_without_invention() {
        let data = serde_json::json!({"name":"Hache","tooltip":"<b class=q2>Hache</b><br>Lié quand équipé<table><tr><td>Deux mains</td><th>Hache</th></tr></table><span>Statistique inconnue</span><div>Vente : <span class=moneysilver>4</span><span class=moneycopper>80</span></div>"});
        let text = plain(&parse_json(data.to_string().as_bytes()).unwrap());
        assert!(text.contains("Deux mains · Hache"));
        assert!(text.contains("4 pa"));
        assert!(text.contains("80 pc"));
        assert!(text.contains("Statistique inconnue"));
        assert!(!text.contains("Dégâts"));
    }
    #[test]
    fn fixed_endpoint_and_bounds_reject_invalid_ids_json_and_layout_dimensions() {
        assert!(endpoint(0).is_err());
        assert!(endpoint(1_000_000_000).is_err());
        assert_eq!(
            endpoint(3488).unwrap(),
            "https://nether.wowhead.com/tooltip/item/3488?locale=2&dataEnv=16"
        );
        assert!(parse_json(&vec![b' '; JSON_LIMIT + 1]).is_err());
        assert!(parse_json(br#"{"name":"x","tooltip":"","error":"missing"}"#).is_err());
        let html = format!(
            "<div style='width:999999999px;height:999999999px'>{}</div>",
            "x<br>".repeat(2000)
        );
        let preview = parse_json(
            serde_json::json!({"name":"Bounded","tooltip":html})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
        assert!(preview.lines.len() <= LINE_LIMIT);
        assert!(preview.bytes < CACHE_LIMIT);
    }
    #[test]
    #[ignore = "read-only public Wowhead integration; no private server or credentials"]
    fn public_forever_3488_native_http() {
        let preview = fetch(3488).unwrap();
        assert_eq!(preview.name, "Hache de guerre en cuivre");
        let text = plain(&preview);
        assert!(text.contains("25 - 38"));
        assert!(text.contains("Endurance"));
        assert!(text.contains("8 requis"));
    }
}
