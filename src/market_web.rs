//! AHledger public client. Provider responses are memory-only and never enter the local store.
//! Schema: https://ahledger.com/developers (checked 2026-11-13).
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::Read,
    sync::mpsc,
    time::{Duration, Instant},
};

const BASE: &str = "https://api.ahledger.com";
const MAX_BODY: u64 = 8 * 1024 * 1024;
const MAX_ITEMS: usize = 50_000;

#[derive(Clone, Debug, Deserialize)]
pub struct Market {
    pub id: String,
    pub game: String,
    pub ruleset: String,
    pub faction: String,
    pub region: String,
    pub label: String,
}

impl Market {
    pub fn display(&self) -> String {
        format!(
            "{} · {} · {} · {}",
            self.label,
            self.ruleset,
            self.faction,
            self.region.to_uppercase()
        )
    }
}

#[derive(Clone, Debug)]
pub struct SeriesPoint {
    pub at: i64,
    pub minimum: Option<u64>,
    pub median: Option<u64>,
    pub quantity: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct History {
    pub market: String,
    pub item_id: u64,
    pub name: String,
    pub days: u32,
    pub latest: Option<SeriesPoint>,
    pub source: String,
    pub points: Vec<SeriesPoint>,
    pub attribution_url: String,
}

#[derive(Clone, Debug)]
pub struct Table {
    pub market: String,
    pub observed_at: i64,
    pub items: BTreeMap<u64, SeriesPoint>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Markets,
    Table {
        market: String,
    },
    History {
        market: String,
        item: u64,
        days: u32,
    },
}

pub enum Payload {
    Markets(Vec<Market>),
    Table(Table),
    History(History),
}
pub struct Reply {
    pub request: Request,
    pub result: Result<Cached<Payload>, String>,
}

pub struct Cached<T> {
    pub value: T,
    valid_until: Instant,
}
impl<T> Cached<T> {
    pub fn is_valid(&self) -> bool {
        Instant::now() < self.valid_until
    }
    pub fn seconds_left(&self) -> u64 {
        self.valid_until
            .saturating_duration_since(Instant::now())
            .as_secs()
    }
    pub fn map<U>(self, map: impl FnOnce(T) -> U) -> Cached<U> {
        Cached {
            value: map(self.value),
            valid_until: self.valid_until,
        }
    }
}

/// A bounded queue prevents UI interaction from creating unbounded work.
pub struct WebWorker {
    tx: mpsc::SyncSender<Request>,
    rx: mpsc::Receiver<Reply>,
}
impl WebWorker {
    pub fn new() -> Self {
        let (tx, input) = mpsc::sync_channel::<Request>(2);
        let (output, rx) = mpsc::sync_channel(2);
        let failure_output = output.clone();
        let spawned = std::thread::Builder::new()
            .name("taverne-market-web".into())
            .spawn(move || {
                let client = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(15))
                    .connect_timeout(Duration::from_secs(8))
                    .redirect(reqwest::redirect::Policy::none())
                    .user_agent(format!(
                        "LaTaverne/{} (AHledger public client)",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .build();
                let mut next_allowed = Instant::now();
                while let Ok(request) = input.recv() {
                    while Instant::now() < next_allowed {
                        std::thread::sleep(
                            next_allowed
                                .saturating_duration_since(Instant::now())
                                .min(Duration::from_secs(60)),
                        );
                    }
                    let result = match &client {
                        Ok(client) => fetch(client, &request, &mut next_allowed),
                        Err(_) => Err("Impossible d’initialiser le client HTTPS.".into()),
                    };
                    next_allowed = next_allowed.max(Instant::now() + Duration::from_secs(2));
                    if output.send(Reply { request, result }).is_err() {
                        break;
                    }
                }
            });
        if spawned.is_err() {
            let _ = failure_output.try_send(Reply {
                request: Request::Markets,
                result: Err("Le service AHledger n’a pas pu démarrer.".into()),
            });
        }
        Self { tx, rx }
    }
    pub fn request(&self, request: Request) -> bool {
        self.tx.try_send(request).is_ok()
    }
    pub fn poll(&self) -> Option<Reply> {
        self.rx.try_recv().ok()
    }
}

fn safe_market(id: &str) -> bool {
    id.len() <= 100
        && id.starts_with("forever.")
        && id.split('.').count() == 4
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'.' || c == b'-')
}

fn fetch(
    client: &reqwest::blocking::Client,
    request: &Request,
    next_allowed: &mut Instant,
) -> Result<Cached<Payload>, String> {
    let path = match request {
        Request::Markets => "/v1/markets".to_owned(),
        Request::Table { market } if safe_market(market) => format!("/v1/pricetable/{market}"),
        Request::History { market, item, days }
            if safe_market(market)
                && *item > 0
                && *item <= 1_000_000_000
                && matches!(days, 7 | 30) =>
        {
            format!("/v1/prices/{market}/{item}?range={days}d")
        }
        _ => return Err("Marché ou objet AHledger invalide.".into()),
    };
    let response = client.get(format!("{BASE}{path}")).send().map_err(|err| {
        if err.is_timeout() {
            "AHledger ne répond pas dans le délai prévu.".to_string()
        } else {
            format!("AHledger inaccessible (réseau / DNS / TLS) : {err}")
        }
    })?;
    if matches!(response.status().as_u16(), 429 | 503) {
        let retry = retry_seconds(
            response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()),
            chrono::Utc::now().timestamp(),
        );
        *next_allowed = Instant::now()
            .checked_add(Duration::from_secs(retry))
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(315_360_000));
        return Err(format!(
            "AHledger indisponible ou limité (HTTP {}). Prochaine requête dans au moins {retry} s.",
            response.status().as_u16()
        ));
    }
    if response.status().as_u16() == 403 {
        return Err("Accès refusé par AHledger. La période demandée peut nécessiter une clé ; aucune clé n’est configurée.".into());
    }
    if !response.status().is_success() {
        return Err(format!(
            "AHledger : réponse HTTP {}.",
            response.status().as_u16()
        ));
    }
    let ttl = cache_ttl(
        response
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok()),
        response.headers().get("age").and_then(|v| v.to_str().ok()),
    )
    .ok_or_else(|| {
        "AHledger ne fournit pas de durée de cache exploitable ; données non conservées."
            .to_string()
    })?;
    let valid_until = Instant::now() + ttl;
    let mut bytes = Vec::new();
    response
        .take(MAX_BODY + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Réponse AHledger interrompue.".to_string())?;
    if bytes.len() as u64 > MAX_BODY {
        return Err("Réponse AHledger trop volumineuse (limite 8 Mio).".into());
    }
    let text =
        std::str::from_utf8(&bytes).map_err(|_| "Réponse AHledger non UTF-8.".to_string())?;
    let now = chrono::Utc::now().timestamp();
    let value = match request {
        Request::Markets => Payload::Markets(parse_markets(text)?),
        Request::Table { market } => Payload::Table(parse_table(text, market, now)?),
        Request::History { market, item, days } => {
            Payload::History(parse_history(text, market, *item, *days, now)?)
        }
    };
    if Instant::now() >= valid_until {
        return Err("La réponse AHledger a expiré pendant son chargement.".into());
    }
    Ok(Cached { value, valid_until })
}

fn retry_seconds(value: Option<&str>, now: i64) -> u64 {
    let Some(value) = value else {
        return 60;
    };
    if let Ok(seconds) = value.trim().parse::<u64>() {
        return seconds.max(2);
    }
    chrono::DateTime::parse_from_rfc2822(value.trim())
        .ok()
        .map(|at| at.timestamp().saturating_sub(now).max(2) as u64)
        .unwrap_or(60)
}

/// Private cache: do not use s-maxage, nor retain a no-cache/no-store response.
fn cache_ttl(control: Option<&str>, age: Option<&str>) -> Option<Duration> {
    let mut max_age: Option<u64> = None;
    for part in control?.split(',') {
        let part = part.trim().to_ascii_lowercase();
        if part == "no-store" || part.starts_with("no-cache") {
            return None;
        }
        if let Some(v) = part.strip_prefix("max-age=") {
            let seconds = v.trim_matches('"').parse::<u64>().ok()?;
            max_age = Some(max_age.map_or(seconds, |existing| existing.min(seconds)));
        }
    }
    let age = match age {
        Some(v) => v.trim().parse::<u64>().ok()?,
        None => 0,
    };
    let seconds = max_age?.saturating_sub(age).min(3600);
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

fn parse_markets(text: &str) -> Result<Vec<Market>, String> {
    #[derive(Deserialize)]
    struct Envelope {
        markets: Vec<Market>,
    }
    let mut result: Envelope = serde_json::from_str(text)
        .map_err(|_| "Liste des marchés AHledger illisible.".to_string())?;
    if result.markets.len() > 500 {
        return Err("Liste des marchés AHledger trop volumineuse.".into());
    }
    result
        .markets
        .retain(|m| m.game == "forever" && safe_market(&m.id));
    for m in &mut result.markets {
        m.label = crate::model::clean_text(&m.label, 100);
        m.ruleset = crate::model::clean_text(&m.ruleset, 40);
        m.faction = crate::model::clean_text(&m.faction, 40);
        m.region = crate::model::clean_text(&m.region, 20);
    }
    result.markets.sort_by(|a, b| a.id.cmp(&b.id));
    result.markets.dedup_by(|a, b| a.id == b.id);
    Ok(result.markets)
}

fn valid_time(at: i64, now: i64) -> bool {
    at >= 1_000_000_000 && at <= now.saturating_add(300)
}
fn price(value: Option<u64>) -> Option<u64> {
    value.filter(|v| *v > 0 && *v <= 1_000_000_000_000)
}
fn timestamp(value: &str, now: i64) -> Option<i64> {
    let at = chrono::DateTime::parse_from_rfc3339(value)
        .ok()?
        .timestamp();
    valid_time(at, now).then_some(at)
}

fn parse_table(text: &str, expected: &str, now: i64) -> Result<Table, String> {
    let mut lines = text.lines();
    let header: Vec<_> = lines.next().unwrap_or_default().split('|').collect();
    if header.len() != 4 || header[0] != "AHL1" || header[1].replace('/', ".") != expected {
        return Err("Le tableau AHledger ne correspond pas au marché choisi.".into());
    }
    let at = header[2]
        .parse::<i64>()
        .map_err(|_| "Date du tableau AHledger invalide.")?;
    let rows = header[3]
        .parse::<usize>()
        .map_err(|_| "Taille du tableau AHledger invalide.")?;
    if !valid_time(at, now) || rows > MAX_ITEMS {
        return Err("Tableau AHledger hors limites.".into());
    }
    let mut items = BTreeMap::new();
    for line in lines.filter(|line| !line.trim().is_empty()) {
        let fields: Vec<_> = line.split(':').collect();
        if fields.len() < 4 {
            return Err("Ligne du tableau AHledger incomplète.".into());
        }
        let id = fields[0]
            .parse::<u64>()
            .map_err(|_| "Identifiant AHledger invalide.")?;
        if id == 0 || id > 1_000_000_000 || items.len() >= MAX_ITEMS {
            return Err("Objet AHledger hors limites.".into());
        }
        let field = |index: usize| -> Result<Option<u64>, String> {
            let value = fields[index];
            if value.is_empty() {
                Ok(None)
            } else {
                value
                    .parse::<u64>()
                    .map(Some)
                    .map_err(|_| "Valeur du tableau AHledger invalide.".into())
            }
        };
        if items
            .insert(
                id,
                SeriesPoint {
                    at,
                    median: price(field(1)?),
                    minimum: price(field(2)?),
                    quantity: field(3)?,
                },
            )
            .is_some()
        {
            return Err("Objet AHledger dupliqué dans le tableau.".into());
        }
    }
    if items.len() != rows {
        return Err("Tableau AHledger tronqué : nombre d’objets incohérent.".into());
    }
    Ok(Table {
        market: expected.to_owned(),
        observed_at: at,
        items,
    })
}

fn parse_history(
    text: &str,
    expected: &str,
    item: u64,
    days: u32,
    now: i64,
) -> Result<History, String> {
    #[derive(Deserialize)]
    struct Item {
        id: u64,
        name: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Latest {
        observed_at: String,
        #[serde(default)]
        source: String,
        min_buyout: Option<u64>,
        median: Option<u64>,
        quantity: Option<u64>,
    }
    #[derive(Deserialize)]
    struct Point {
        t: String,
        min: Option<u64>,
        median: Option<u64>,
        quantity: Option<u64>,
    }
    #[derive(Deserialize)]
    struct Attribution {
        url: String,
    }
    #[derive(Deserialize)]
    struct Envelope {
        market: String,
        item: Item,
        range: String,
        latest: Option<Latest>,
        series: Vec<Point>,
        attribution: Option<Attribution>,
    }
    let raw: Envelope =
        serde_json::from_str(text).map_err(|_| "Historique AHledger illisible.".to_string())?;
    if raw.market.replace('/', ".") != expected
        || raw.item.id != item
        || raw.range != format!("{days}d")
    {
        return Err(
            "L’historique AHledger ne correspond pas au marché, à l’objet ou à la période choisis."
                .into(),
        );
    }
    if raw.series.len() > 3000 {
        return Err("Historique AHledger trop volumineux.".into());
    }
    let mut points = Vec::with_capacity(raw.series.len());
    for point in raw.series {
        let at = timestamp(&point.t, now).ok_or("Date AHledger invalide.")?;
        if at >= now - i64::from(days) * 86400 {
            points.push(SeriesPoint {
                at,
                minimum: price(point.min),
                median: price(point.median),
                quantity: point.quantity,
            });
        }
    }
    points.sort_by_key(|p| p.at);
    points.dedup_by_key(|p| p.at);
    let source = raw
        .latest
        .as_ref()
        .map(|l| crate::model::clean_text(&l.source, 80))
        .unwrap_or_default();
    let latest = raw
        .latest
        .map(|l| -> Result<SeriesPoint, String> {
            Ok(SeriesPoint {
                at: timestamp(&l.observed_at, now)
                    .ok_or("Date du dernier relevé AHledger invalide.")?,
                minimum: price(l.min_buyout),
                median: price(l.median),
                quantity: l.quantity,
            })
        })
        .transpose()?;
    let attribution_url = raw
        .attribution
        .map(|a| a.url)
        .filter(|url| {
            reqwest::Url::parse(url).is_ok_and(|u| {
                u.scheme() == "https"
                    && u.host_str() == Some("ahledger.com")
                    && u.username().is_empty()
                    && u.password().is_none()
            })
        })
        .unwrap_or_else(|| "https://ahledger.com/".into());
    Ok(History {
        market: expected.into(),
        item_id: item,
        name: crate::model::clean_text(&raw.item.name, 300),
        days,
        latest,
        source,
        points,
        attribution_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_after_respects_long_delays_and_http_dates() {
        assert_eq!(retry_seconds(Some("120"), 0), 120);
        assert_eq!(retry_seconds(Some("900"), 0), 900);
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-13T12:00:00Z")
            .unwrap()
            .timestamp();
        assert_eq!(
            retry_seconds(Some("Fri, 13 Nov 2026 12:05:00 GMT"), now),
            300
        );
        assert_eq!(retry_seconds(Some("invalid"), now), 60);
    }
    #[test]
    fn cache_expiry_and_revalidation_are_strict() {
        assert_eq!(
            cache_ttl(Some("public, max-age=60"), Some("50")),
            Some(Duration::from_secs(10))
        );
        for control in [
            "no-store, max-age=60",
            "no-cache, max-age=60",
            "s-maxage=60",
            "max-age=0",
        ] {
            assert!(cache_ttl(Some(control), None).is_none());
        }
        assert!(cache_ttl(Some("max-age=60"), Some("60")).is_none());
        assert!(cache_ttl(None, None).is_none());
        let expired = Cached {
            value: 1,
            valid_until: Instant::now() - Duration::from_secs(1),
        };
        assert!(!expired.is_valid());
    }
    #[test]
    fn tables_preserve_missing_metrics_and_check_market_and_count() {
        let text = "AHL1|forever/normal/horde/eu|1794000000|2\n2589:20:18:3420:::::\n2592:::0:::::";
        let table = parse_table(text, "forever.normal.horde.eu", 1795000000).unwrap();
        assert_eq!(table.items[&2589].median, Some(20));
        assert_eq!(table.items[&2592].minimum, None);
        assert_eq!(table.items[&2592].quantity, Some(0));
        assert!(parse_table(text, "forever.normal.alliance.eu", 1795000000).is_err());
        assert!(parse_table(
            &text.replace("|2", "|3"),
            "forever.normal.horde.eu",
            1795000000
        )
        .is_err());
    }
    #[test]
    fn history_rejects_cross_market_and_keeps_gaps() {
        let text = r#"{"market":"forever.normal.horde.eu","item":{"id":2589,"name":"Linen"},"range":"7d","latest":null,"series":[{"t":"2026-11-12T12:00:00Z","min":null,"median":20,"quantity":null},{"t":"2026-11-12T16:00:00Z","min":19,"median":22,"quantity":5}]}"#;
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-13T00:00:00Z")
            .unwrap()
            .timestamp();
        let history = parse_history(text, "forever.normal.horde.eu", 2589, 7, now).unwrap();
        assert_eq!(history.points.len(), 2);
        assert!(history.latest.is_none());
        assert!(history.points[0].minimum.is_none());
        assert!(history.points[0].quantity.is_none());
        assert!(parse_history(text, "forever.normal.alliance.eu", 2589, 7, now).is_err());
        assert!(parse_history(text, "forever.normal.horde.eu", 2589, 30, now).is_err());
        assert!(parse_history(text, "forever.normal.horde.eu", 2592, 7, now).is_err());
    }
}
