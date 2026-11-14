//! Native Blizzard Forever adapter. All credentials and OAuth tokens remain server-side.
use reqwest::{Client, Url};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};

const PROFILE: &str = "profile-forever-eu";
const STATIC: &str = "static-forever-eu";
#[derive(Clone, Debug)]
pub struct WowError {
    pub status: u16,
    pub code: &'static str,
}
impl WowError {
    fn new(status: u16, code: &'static str) -> Self {
        Self { status, code }
    }
}
struct Cached {
    at: Instant,
    value: Value,
    bytes: usize,
}
pub struct CharacterService {
    client: Client,
    client_id: String,
    client_secret: String,
    token: Mutex<Option<(String, Instant)>>,
    cache: Mutex<BTreeMap<String, Cached>>,
    definitions: Mutex<BTreeMap<String, Cached>>,
    pending: Mutex<BTreeMap<String, Arc<Mutex<()>>>>,
    slots: Semaphore,
}
impl CharacterService {
    pub fn from_env() -> Self {
        Self::new(
            std::env::var("TAVERNE_BLIZZARD_CLIENT_ID").unwrap_or_default(),
            std::env::var("TAVERNE_BLIZZARD_CLIENT_SECRET").unwrap_or_default(),
        )
    }
    pub fn new(client_id: String, client_secret: String) -> Self {
        Self {
            client: Client::builder()
                .connect_timeout(Duration::from_secs(4))
                .timeout(Duration::from_secs(15))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap_or_default(),
            client_id,
            client_secret,
            token: Mutex::new(None),
            cache: Mutex::new(BTreeMap::new()),
            definitions: Mutex::new(BTreeMap::new()),
            pending: Mutex::new(BTreeMap::new()),
            slots: Semaphore::new(4),
        }
    }
    async fn auth(&self) -> Result<String, WowError> {
        if self.client_id.is_empty() || self.client_secret.is_empty() {
            return Err(WowError::new(503, "CHARACTERS_UNAVAILABLE"));
        }
        let mut cached = self.token.lock().await;
        if let Some((token, expiry)) = cached.as_ref() {
            if Instant::now() < *expiry {
                return Ok(token.clone());
            }
        }
        let response = self
            .client
            .post("https://oauth.battle.net/token")
            .basic_auth(&self.client_id, Some(&self.client_secret))
            .form(&[("grant_type", "client_credentials")])
            .send()
            .await
            .map_err(|_| WowError::new(503, "BLIZZARD_UNREACHABLE"))?;
        let response = checked(response)?;
        let data = bounded_json(response).await?;
        let token = data["access_token"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() < 8192)
            .ok_or_else(|| WowError::new(503, "INVALID_TOKEN_RESPONSE"))?
            .to_owned();
        let seconds = data["expires_in"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or_else(|| WowError::new(503, "INVALID_TOKEN_RESPONSE"))?;
        *cached = Some((
            token.clone(),
            Instant::now() + Duration::from_secs(seconds.saturating_sub(60).min(86400)),
        ));
        Ok(token)
    }
    async fn get(&self, path: &str, namespace: &str) -> Result<Value, WowError> {
        let mut url = Url::parse("https://eu.api.blizzard.com").unwrap();
        url.set_path(path);
        url.query_pairs_mut()
            .append_pair("namespace", namespace)
            .append_pair("locale", "fr_FR");
        for retry in 0..2 {
            let token = self.auth().await?;
            let response = self
                .client
                .get(url.clone())
                .bearer_auth(token)
                .send()
                .await
                .map_err(|_| WowError::new(503, "BLIZZARD_UNREACHABLE"))?;
            if response.status().as_u16() == 401 && retry == 0 {
                *self.token.lock().await = None;
                continue;
            }
            return bounded_json(checked(response)?).await;
        }
        Err(WowError::new(503, "ACCESS_DENIED"))
    }
    async fn definition(&self, kind: &str, id: &str) -> Result<Value, WowError> {
        let path = format!("/data/wow/{kind}/{id}");
        if let Some(value) = cached(&self.definitions, &path, Duration::from_secs(86400)).await {
            return Ok(value);
        }
        let value = self.get(&path, STATIC).await?;
        put_cache(&self.definitions, path, value.clone(), 1024).await;
        Ok(value)
    }
    async fn icon(&self, kind: &str, id: u64, deadline: Instant) -> String {
        if Instant::now() >= deadline {
            return String::new();
        }
        let kind = format!("media/{kind}");
        let id = id.to_string();
        match tokio::time::timeout(
            deadline.saturating_duration_since(Instant::now()),
            self.definition(&kind, &id),
        )
        .await
        {
            Ok(Ok(media)) => assets_icon(&media),
            _ => String::new(),
        }
    }
    async fn enrich_items(&self, items: &mut [Value], deadline: Instant) {
        let deadline = std::cmp::min(deadline, Instant::now() + Duration::from_secs(2));
        let mut requested = 0;
        for item in items.iter_mut().take(100) {
            if Instant::now() >= deadline {
                break;
            }
            if item["icon"].as_str().is_some_and(|s| !s.is_empty()) {
                continue;
            }
            if let Some(id) = item["id"].as_u64() {
                let key = format!("/data/wow/media/item/{id}");
                if cached(&self.definitions, &key, Duration::from_secs(86400))
                    .await
                    .is_none()
                {
                    if requested >= 6 {
                        continue;
                    }
                    requested += 1;
                }
                let icon = self.icon("item", id, deadline).await;
                if !icon.is_empty() {
                    item["icon"] = json!(icon)
                }
            }
        }
    }
    pub async fn lookup(
        &self,
        first: &str,
        surname: &str,
        section: Option<&str>,
        id: Option<u64>,
    ) -> Result<Value, WowError> {
        let slug = character_slug(first, surname)?;
        if section
            .is_some_and(|s| !["professions", "achievements", "recipe", "achievement"].contains(&s))
        {
            return Err(WowError::new(400, "INVALID_CHARACTER_SECTION"));
        }
        if section.is_some_and(|s| s == "recipe" || s == "achievement")
            && !id.is_some_and(|i| i > 0 && i < 1_000_000_000)
        {
            return Err(WowError::new(400, "INVALID_CHARACTER_SECTION"));
        }
        let key = format!("{}:{}:{}", slug, section.unwrap_or("card"), id.unwrap_or(0));
        if let Some(value) = cached(&self.cache, &key, Duration::from_secs(300)).await {
            return Ok(value);
        }
        let lock = {
            let mut pending = self.pending.lock().await;
            if let Some(lock) = pending.get(&key) {
                lock.clone()
            } else {
                if pending.len() >= 64 {
                    return Err(WowError::new(429, "RATE_LIMITED"));
                }
                let lock = Arc::new(Mutex::new(()));
                pending.insert(key.clone(), lock.clone());
                lock
            }
        };
        let _guard = lock.lock().await;
        if let Some(value) = cached(&self.cache, &key, Duration::from_secs(300)).await {
            return Ok(value);
        }
        let slot = self
            .slots
            .try_acquire()
            .map_err(|_| WowError::new(429, "RATE_LIMITED"));
        let result = match slot {
            Ok(_slot) => {
                let task = async {
                    match section {
                        Some(section) => self.extras(&slug, section, id.unwrap_or(0)).await,
                        None => self.card(&slug).await,
                    }
                };
                tokio::time::timeout(Duration::from_secs(35), task)
                    .await
                    .map_err(|_| WowError::new(503, "BLIZZARD_UNREACHABLE"))
                    .and_then(|v| v)
            }
            Err(error) => Err(error),
        };
        if let Ok(value) = &result {
            put_cache(&self.cache, key.clone(), value.clone(), 256).await
        }
        self.pending.lock().await.remove(&key);
        result
    }
    async fn card(&self, slug: &str) -> Result<Value, WowError> {
        let path = format!("/profile/wow/character/{slug}");
        let profile = self.get(&path, PROFILE).await?;
        let equipment_path = path.clone() + "/equipment";
        let media_path = path + "/character-media";
        let (equipment, media) = tokio::join!(
            self.get(&equipment_path, PROFILE),
            self.get(&media_path, PROFILE)
        );
        let mut value = character_card(&profile, equipment.as_ref().ok(), media.as_ref().ok())?;
        if let Some(items) = value["card"]["equipment"].as_array_mut() {
            self.enrich_items(items, Instant::now() + Duration::from_secs(3))
                .await
        }
        value["availability"] = json!({"equipment":if equipment.is_ok(){"available"}else{"UNAVAILABLE"},"media":if media.is_ok(){"available"}else{"UNAVAILABLE"}});
        Ok(value)
    }
    async fn extras(&self, slug: &str, section: &str, id: u64) -> Result<Value, WowError> {
        let deadline = Instant::now() + Duration::from_secs(15);
        let path = format!("/profile/wow/character/{slug}");
        let data = match section {
            "professions" => {
                let raw = self.get(&(path + "/professions"), PROFILE).await?;
                if !raw["character"].is_object() {
                    return Err(WowError::new(503, "INVALID_PROFESSIONS"));
                }
                let mut professions = Vec::new();
                for (key, secondary) in [("primaries", false), ("secondaries", true)] {
                    for entry in array(&raw[key]).iter().take(20) {
                        professions.push(self.profession(entry, secondary, deadline).await)
                    }
                }
                json!({"professions":professions})
            }
            "achievements" => {
                let raw = self.get(&(path + "/achievements"), PROFILE).await?;
                if !raw["character"].is_object() {
                    return Err(WowError::new(503, "INVALID_ACHIEVEMENTS"));
                }
                let catalog = self
                    .definition("achievement", "index")
                    .await
                    .unwrap_or(Value::Null);
                let names: BTreeMap<u64, &Value> = array(&catalog["achievements"])
                    .iter()
                    .filter_map(|v| v["id"].as_u64().map(|id| (id, v)))
                    .collect();
                let mut achievements = Vec::new();
                for item in array(&raw["achievements"]).iter().take(5000) {
                    let id = item["id"].as_u64().unwrap_or(0);
                    let definition = names.get(&id).copied().unwrap_or(&Value::Null);
                    let category = category(&item["category"])
                        .or_else(|| category(&item["achievement"]["category"]))
                        .or_else(|| category(&definition["category"]));
                    let mut entry = json!({"id":id,"name":if label(&definition["name"]).is_empty(){label(&item["achievement"])}else{label(&definition["name"])},"completed":item["criteria"]["is_completed"]==true||item["completed_timestamp"].as_u64().is_some_and(|n|n>0),"completedAt":item["completed_timestamp"],"criteria":criteria(&item["criteria"],false,0)});
                    if let Some(group) = category {
                        entry["category"] = group
                    }
                    achievements.push(entry)
                }
                self.enrich_achievement_categories(&mut achievements, deadline)
                    .await;
                json!({"total":raw["total_quantity"],"achievements":achievements})
            }
            "recipe" => {
                let raw = self.definition("recipe", &id.to_string()).await?;
                let mut item = if raw["crafted_item"].is_object() {
                    json!({"id":raw["crafted_item"]["id"],"name":label(&raw["crafted_item"]),"icon":embedded_icon(&raw["crafted_item"])})
                } else {
                    Value::Null
                };
                let mut reagents:Vec<Value>=array(&raw["reagents"]).iter().take(100).map(|entry|json!({"id":entry["reagent"]["id"],"name":label(&entry["reagent"]),"quantity":entry["quantity"],"icon":embedded_icon(&entry["reagent"])})).collect();
                if !item.is_null() {
                    self.enrich_items(std::slice::from_mut(&mut item), deadline)
                        .await
                }
                self.enrich_items(&mut reagents, deadline).await;
                let mut value = json!({"id":raw["id"],"name":label(&raw),"icon":self.icon("recipe",id,deadline).await,"description":label(&raw["description"]),"item":item,"quantity":raw["crafted_quantity"],"reagents":reagents});
                if let Some(group) = category(&raw["category"]) {
                    value["category"] = group
                }
                value
            }
            "achievement" => {
                let raw = self.definition("achievement", &id.to_string()).await?;
                json!({"id":raw["id"],"name":label(&raw),"icon":self.icon("achievement",id,deadline).await,"description":label(&raw["description"]),"reward":label(&raw["reward_description"]),"accountWide":raw["is_account_wide"]==true,"category":label(&raw["category"]),"categoryInfo":category(&raw["category"]),"criteria":criteria(&raw["criteria"],true,0)})
            }
            _ => return Err(WowError::new(400, "INVALID_CHARACTER_SECTION")),
        };
        Ok(json!({"section":section,"retrievedAt":chrono::Utc::now().to_rfc3339(),"data":data}))
    }
    async fn profession(&self, entry: &Value, secondary: bool, deadline: Instant) -> Value {
        let id = entry["profession"]["id"].as_u64().unwrap_or(0);
        let info = if Instant::now() < deadline {
            self.definition("profession", &id.to_string())
                .await
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        let mut tiers = Vec::new();
        for tier in array(&entry["tiers"]).iter().take(30) {
            let tier_id = tier["tier"]["id"].as_u64().unwrap_or(0);
            let catalog = if Instant::now() < deadline {
                self.definition(&format!("profession/{id}/skill-tier"), &tier_id.to_string())
                    .await
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            let mut names = BTreeMap::new();
            recipe_groups(&catalog["categories"], &mut names, &[], 0);
            let mut recipes = Vec::new();
            for recipe in array(&tier["known_recipes"]).iter().take(5000) {
                let rid = recipe["id"].as_u64().unwrap_or(0);
                let (name, group) = if let Some((name, group)) = names.get(&rid) {
                    (name.clone(), group.clone())
                } else {
                    let details = if Instant::now() < deadline {
                        self.definition("recipe", &rid.to_string())
                            .await
                            .unwrap_or(Value::Null)
                    } else {
                        Value::Null
                    };
                    (
                        if label(&details).is_empty() {
                            label(recipe)
                        } else {
                            label(&details)
                        },
                        category(&recipe["category"]),
                    )
                };
                let mut value = json!({"id":rid,"name":name,"icon":embedded_icon(recipe)});
                if let Some(group) = group {
                    value["category"] = group
                }
                recipes.push(value)
            }
            tiers.push(json!({"id":tier_id,"name":if label(&catalog["name"]).is_empty(){label(&tier["tier"])}else{label(&catalog["name"])},"skill":tier["skill_points"],"max":tier["max_skill_points"],"recipes":recipes}));
        }
        json!({"id":id,"name":if label(&info).is_empty(){label(&entry["profession"])}else{label(&info)},"icon":self.icon("profession",id,deadline).await,"secondary":secondary,"tiers":tiers})
    }
    async fn enrich_achievement_categories(&self, items: &mut [Value], deadline: Instant) {
        // Catalog category traversal is optional and cached; do not fetch every achievement definition.
        if Instant::now() >= deadline || items.iter().all(|i| i["category"].is_object()) {
            return;
        }
        let category_deadline = std::cmp::min(deadline, Instant::now() + Duration::from_secs(2));
        let index = match tokio::time::timeout(
            category_deadline.saturating_duration_since(Instant::now()),
            self.definition("achievement-category", "index"),
        )
        .await
        {
            Ok(Ok(v)) => v,
            _ => return,
        };
        let mut queue: Vec<u64> = array(&index["categories"])
            .iter()
            .chain(array(&index["root_categories"]).iter())
            .filter_map(|v| v["id"].as_u64())
            .take(80)
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut memberships = BTreeMap::new();
        {
            let definitions = self.definitions.lock().await;
            for (key, entry) in definitions.iter().filter(|(key, entry)| {
                key.starts_with("/data/wow/achievement-category/")
                    && entry.at.elapsed() < Duration::from_secs(86400)
            }) {
                let _ = key;
                let raw = &entry.value;
                let parent = label(&raw["parent_category"]);
                let name = if parent.is_empty() {
                    label(raw)
                } else {
                    format!("{} · {}", parent, label(raw))
                };
                for achievement in array(&raw["achievements"]) {
                    if let Some(id) = achievement["id"].as_u64() {
                        memberships.insert(id, json!({"id":raw["id"],"name":name}));
                    }
                }
            }
        }
        let mut requested = 0;
        while let Some(id) = queue.pop() {
            if Instant::now() >= category_deadline || seen.len() >= 80 {
                break;
            }
            if !seen.insert(id) {
                continue;
            }
            let key = format!("/data/wow/achievement-category/{id}");
            if cached(&self.definitions, &key, Duration::from_secs(86400))
                .await
                .is_none()
            {
                if requested >= 6 {
                    continue;
                }
                requested += 1;
            }
            let sid = id.to_string();
            let raw = match tokio::time::timeout(
                category_deadline.saturating_duration_since(Instant::now()),
                self.definition("achievement-category", &sid),
            )
            .await
            {
                Ok(Ok(v)) => v,
                _ => continue,
            };
            for achievement in array(&raw["achievements"]) {
                if let Some(id) = achievement["id"].as_u64() {
                    let parent = label(&raw["parent_category"]);
                    let name = if parent.is_empty() {
                        label(&raw)
                    } else {
                        format!("{} · {}", parent, label(&raw))
                    };
                    memberships.insert(id, json!({"id":raw["id"],"name":name}));
                }
            }
            for sub in array(&raw["subcategories"]) {
                if let Some(id) = sub["id"].as_u64() {
                    queue.push(id)
                }
            }
        }
        for item in items {
            if item["category"].is_null() {
                if let Some(category) = item["id"].as_u64().and_then(|id| memberships.get(&id)) {
                    item["category"] = category.clone()
                }
            }
        }
    }
}
fn checked(response: reqwest::Response) -> Result<reqwest::Response, WowError> {
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(match response.status().as_u16() {
            404 => WowError::new(404, "CHARACTER_NOT_FOUND"),
            429 => WowError::new(429, "RATE_LIMITED"),
            401 | 403 => WowError::new(503, "ACCESS_DENIED"),
            _ => WowError::new(503, "BLIZZARD_ERROR"),
        })
    }
}
async fn bounded_json(mut response: reqwest::Response) -> Result<Value, WowError> {
    if response.content_length().is_some_and(|n| n > 8_000_000) {
        return Err(WowError::new(503, "UPSTREAM_TOO_LARGE"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| WowError::new(503, "BLIZZARD_UNREACHABLE"))?
    {
        if bytes.len() + chunk.len() > 8_000_000 {
            return Err(WowError::new(503, "UPSTREAM_TOO_LARGE"));
        }
        bytes.extend_from_slice(&chunk)
    }
    serde_json::from_slice(&bytes).map_err(|_| WowError::new(503, "INVALID_JSON_RESPONSE"))
}
async fn cached(
    cache: &Mutex<BTreeMap<String, Cached>>,
    key: &str,
    ttl: Duration,
) -> Option<Value> {
    cache
        .lock()
        .await
        .get(key)
        .filter(|entry| entry.at.elapsed() < ttl)
        .map(|entry| entry.value.clone())
}
async fn put_cache(
    cache: &Mutex<BTreeMap<String, Cached>>,
    key: String,
    value: Value,
    limit: usize,
) {
    let mut cache = cache.lock().await;
    let bytes = value.to_string().len();
    cache.remove(&key);
    while !cache.is_empty()
        && (cache.len() >= limit
            || cache.values().map(|v| v.bytes).sum::<usize>() + bytes > 32 * 1024 * 1024)
    {
        let oldest = cache
            .iter()
            .min_by_key(|(_, v)| v.at)
            .map(|(k, _)| k.clone());
        if let Some(oldest) = oldest {
            cache.remove(&oldest);
        }
    }
    cache.insert(
        key,
        Cached {
            at: Instant::now(),
            value,
            bytes,
        },
    );
}
fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn label(value: &Value) -> String {
    value
        .as_str()
        .or_else(|| value["name"].as_str())
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(300)
        .collect()
}
fn category(value: &Value) -> Option<Value> {
    let name = label(value);
    (!name.is_empty()).then(|| json!({"id":value["id"].as_u64().filter(|id|*id>0),"name":name}))
}
pub fn character_slug(first: &str, surname: &str) -> Result<String, WowError> {
    for part in [first, surname] {
        let part = part.trim();
        if !(1..=40).contains(&part.chars().count())
            || !part.chars().all(|c| {
                c.is_alphabetic()
                    || matches!(c, '’' | '\'' | '-')
                    || matches!(c as u32, 0x0300..=0x036f)
            })
        {
            return Err(WowError::new(400, "INVALID_CHARACTER_NAME"));
        }
    }
    Ok(format!("{}-{}", first.trim(), surname.trim()).to_lowercase())
}
fn safe_image(value: &str) -> String {
    if value.len() > 512 {
        return String::new();
    }
    let Ok(url) = Url::parse(value) else {
        return String::new();
    };
    let host = url.host_str().unwrap_or("");
    if url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && (host == "render.worldofwarcraft.com"
            || host.ends_with(".blizzard.com")
            || host.ends_with(".battle.net"))
    {
        value.into()
    } else {
        String::new()
    }
}
fn assets_icon(media: &Value) -> String {
    array(&media["assets"])
        .iter()
        .find(|a| a["key"] == "icon")
        .map(|a| safe_image(a["value"].as_str().unwrap_or("")))
        .unwrap_or_default()
}
fn embedded_icon(value: &Value) -> String {
    for key in ["icon", "icon_url", "iconUrl"] {
        if let Some(value) = value[key].as_str() {
            let safe = safe_image(value);
            if !safe.is_empty() {
                return safe;
            }
        }
    }
    assets_icon(&value["media"])
}
pub fn character_card(
    profile: &Value,
    equipment: Option<&Value>,
    media: Option<&Value>,
) -> Result<Value, WowError> {
    if !profile["id"].as_u64().is_some_and(|id| id > 0)
        || label(&profile["name"]).is_empty()
        || profile["level"].as_u64().is_none()
    {
        return Err(WowError::new(503, "INVALID_PROFILE_RESPONSE"));
    }
    let media = media.unwrap_or(&Value::Null);
    let image = |key: &str| {
        array(&media["assets"])
            .iter()
            .find(|a| a["key"] == key)
            .map(|a| safe_image(a["value"].as_str().unwrap_or("")))
            .unwrap_or_default()
    };
    let items:Vec<_>=equipment.map(|e|array(&e["equipped_items"])).unwrap_or(&[]).iter().take(30).map(|item|json!({"id":item["item"]["id"],"name":label(&item["name"]),"slot":label(&item["slot"]),"quality":label(&item["quality"]),"level":item["level"]["value"],"icon":embedded_icon(item)})).collect();
    let portrait = image("main-raw");
    Ok(
        json!({"card":{"id":profile["id"],"name":label(&profile["name"]),"surname":label(&profile["surname"]),"level":profile["level"],"race":label(&profile["race"]),"className":label(&profile["character_class"]),"faction":label(&profile["faction"]),"guild":label(&profile["guild"]),"ruleset":label(&profile["ruleset"]),"rulesetId":profile["ruleset"]["id"],"region":"eu","equippedItemLevel":profile["equipped_item_level"],"lastLoginAt":profile["last_login_timestamp"],"retrievedAt":chrono::Utc::now().to_rfc3339(),"avatar":image("avatar"),"portrait":if portrait.is_empty(){image("main")}else{portrait},"equipment":items},"source":"Blizzard / Forever / EU","experimental":true}),
    )
}
pub fn criteria(value: &Value, definition: bool, depth: usize) -> Value {
    if value.is_null() || depth > 10 {
        return Value::Null;
    }
    let children: Vec<_> = array(&value["child_criteria"])
        .iter()
        .take(500)
        .map(|c| criteria(c, definition, depth + 1))
        .filter(|c| !c.is_null())
        .collect();
    if definition {
        json!({"id":value["id"],"description":label(&value["description"]),"amount":value["amount"],"operator":value["operator"]["type"].as_str().unwrap_or(""),"children":children})
    } else {
        json!({"id":value["id"],"amount":value["amount"],"completed":value["is_completed"]==true,"children":children})
    }
}
fn recipe_groups(
    groups: &Value,
    result: &mut BTreeMap<u64, (String, Option<Value>)>,
    parents: &[String],
    depth: usize,
) {
    if depth > 10 {
        return;
    }
    for group in array(groups).iter().take(500) {
        let mut path = parents.to_vec();
        let name = label(&group["name"]);
        if !name.is_empty() {
            path.push(name)
        }
        let category = if path.is_empty() {
            None
        } else {
            Some(json!({"id":group["id"],"name":path.join(" · ")}))
        };
        for recipe in array(&group["recipes"]) {
            if let Some(id) = recipe["id"].as_u64() {
                result.insert(id, (label(recipe), category.clone()));
            }
        }
        recipe_groups(&group["sub_categories"], result, &path, depth + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_card_keeps_equipment_and_refuses_untrusted_images() {
        let profile = json!({"id":7,"name":"Groki","surname":"Schlingue","level":21,"race":{"name":"Orc"},"character_class":{"name":"Guerrier"}});
        let equipment = json!({"equipped_items":[{"item":{"id":3488},"name":"Bague","slot":{"name":"Doigt"},"level":{"value":20}}]});
        let media = json!({"assets":[{"key":"avatar","value":"https://evil.invalid/avatar.png"}]});
        let value = character_card(&profile, Some(&equipment), Some(&media)).unwrap();
        assert_eq!(value["card"]["equipment"][0]["id"], 3488);
        assert_eq!(value["card"]["avatar"], "");
        assert_eq!(value["card"]["className"], "Guerrier");
    }
    #[test]
    fn definitions_keep_alternative_criteria() {
        let raw = json!({"id":1,"operator":{"type":"OR"},"child_criteria":[{"id":2,"description":"A"},{"id":3,"description":"B"}]});
        let value = criteria(&raw, true, 0);
        assert_eq!(value["operator"], "OR");
        assert_eq!(value["children"].as_array().unwrap().len(), 2)
    }
    #[test]
    fn learned_recipe_categories_recurse() {
        let raw = json!([{"id":10,"name":"Forge","sub_categories":[{"id":11,"name":"Anneaux","recipes":[{"id":1850,"name":"Bague"}]}]}]);
        let mut result = BTreeMap::new();
        recipe_groups(&raw, &mut result, &[], 0);
        assert_eq!(result[&1850].1.as_ref().unwrap()["name"], "Forge · Anneaux");
    }
    #[tokio::test]
    async fn missing_credentials_fail_without_remote_request() {
        let service = CharacterService::new(String::new(), String::new());
        let err = service
            .lookup("Test", "Fixture", None, None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "CHARACTERS_UNAVAILABLE");
        assert!(service.pending.lock().await.is_empty())
    }
    #[test]
    fn invalid_name_rejected() {
        assert_eq!(
            character_slug("Groki", "Schlingue").unwrap(),
            "groki-schlingue"
        );
        assert!(character_slug("Groki1", "Schlingue").is_err());
        assert!(character_slug("", "Nom").is_err())
    }
}
