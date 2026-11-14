use super::*;
use std::hash::{Hash, Hasher};

/// Both inputs contain local realm/faction labels; web market identifiers never enter this list.
pub(super) fn local_market_choices<'a>(
    live: &'a [String],
    historical: &'a [String],
) -> Vec<&'a str> {
    live.iter()
        .chain(historical)
        .map(String::as_str)
        .filter(|label| !label.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[derive(Clone)]
pub(super) struct Entry {
    pub key: String,
    pub recipe: Recipe,
    pub owners: Vec<String>,
    pub professions: Vec<String>,
    pub owner_label: String,
    pub profession_label: String,
    pub search: String,
    pub api_id: Option<u64>,
    pub details_loaded: bool,
}

#[derive(Clone)]
pub(super) struct SourceInfo {
    pub name: String,
    pub captured_at: i64,
}

#[derive(Default)]
pub(super) struct CatalogCache {
    pub signature: Option<(u64, String)>,
    pub revision: u64,
    pub entries: Arc<Vec<Entry>>,
    pub by_key: BTreeMap<String, usize>,
    pub professions: Vec<String>,
    pub owners: Vec<String>,
    pub markets: Vec<String>,
}

#[derive(Default)]
pub(super) struct ValuationCache {
    pub signature: Option<(u64, u64, String, bool, bool)>,
    pub revision: u64,
    pub next_expiry: Option<i64>,
    pub stock: BTreeMap<u64, u64>,
    pub prices: BTreeMap<u64, Price>,
    pub all_prices: BTreeMap<u64, Price>,
    pub sources: Vec<SourceInfo>,
    pub included_sources: usize,
}

#[derive(Default, PartialEq)]
pub(super) struct FilterStamp {
    pub catalogue: u64,
    pub valuation: u64,
    pub favorites: u64,
    pub query: String,
    pub owner: String,
    pub profession: String,
    pub only_favorites: bool,
    pub cost_order: bool,
}

pub(super) fn source_signature(data: &AppData, revision: u64) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    revision.hash(&mut hash);
    data.extras.revision().hash(&mut hash);
    for card in &data.roster.characters {
        card.id.hash(&mut hash);
        card.name.hash(&mut hash);
        card.surname.hash(&mut hash);
    }
    for companion in &data.companions.entries {
        if let Some(card) = &companion.character.card {
            card.id.hash(&mut hash);
            card.name.hash(&mut hash);
            card.surname.hash(&mut hash);
        }
    }
    hash.finish()
}

/// Multiple imported files may contain the same character. A bag is counted once.
pub(super) fn latest_sources<'a>(snapshots: &'a [Snapshot], selected: &str) -> Vec<&'a Snapshot> {
    let mut by_character = BTreeMap::new();
    for snapshot in snapshots.iter().filter(|s| market(s) == selected) {
        let key = (&snapshot.realm, &snapshot.guid);
        if by_character
            .get(&key)
            .is_none_or(|old: &&Snapshot| old.captured_at <= snapshot.captured_at)
        {
            by_character.insert(key, snapshot);
        }
    }
    by_character.into_values().collect()
}

impl CatalogCache {
    pub fn refresh(
        &mut self,
        signature: u64,
        selected: &str,
        data: &AppData,
        snapshots: &[Snapshot],
        manual: &[Price],
        group: &[GroupRow],
    ) {
        let stamp = (signature, selected.to_string());
        if self.signature.as_ref() == Some(&stamp) {
            return;
        }
        let mut entries = Vec::new();
        for snapshot in latest_sources(snapshots, selected) {
            for recipe in &snapshot.economy.recipes {
                entries.push(Entry {
                    key: format!("local:{}:{}", snapshot.guid, recipe.id),
                    recipe: recipe.clone(),
                    owners: vec![snapshot.name.clone()],
                    professions: vec![recipe.profession.clone()],
                    owner_label: snapshot.name.clone(),
                    profession_label: recipe.profession.clone(),
                    search: String::new(),
                    api_id: None,
                    details_loaded: true,
                });
            }
        }
        for row in model::craft_catalog(&data.companions, &data.roster, &data.extras, "") {
            let details = data.extras.get(&format!("recipe:{}", row.id));
            let mut recipe = details.map(api_recipe).unwrap_or_else(|| Recipe {
                id: row.id,
                name: row.name.clone(),
                ..Default::default()
            });
            if recipe.name.is_empty() {
                recipe.name = row.name;
            }
            if recipe.profession.is_empty() {
                recipe.profession = row.professions.join(", ");
            }
            entries.push(Entry {
                key: format!("api:{}", row.id),
                recipe,
                owner_label: row.crafters.join(", "),
                profession_label: row.professions.join(", "),
                owners: row.crafters,
                professions: row.professions,
                search: String::new(),
                api_id: Some(row.id),
                details_loaded: details.is_some(),
            });
        }
        // Friends' recipes from the group memory: known even when they are offline. The list
        // of components is not published, so these entries only say who can craft what.
        for row in group {
            entries.push(Entry {
                key: row.key.clone(),
                recipe: row.recipe.clone(),
                owners: vec![row.owner.clone()],
                professions: vec![row.recipe.profession.clone()],
                owner_label: format!("{} · groupe", row.owner),
                profession_label: row.recipe.profession.clone(),
                search: String::new(),
                api_id: None,
                details_loaded: true,
            });
        }
        for entry in &mut entries {
            entry.search = model::normalize_search(&format!(
                "{} {} {} {} {}",
                entry.recipe.id,
                entry.recipe.name,
                entry.owner_label,
                entry.profession_label,
                entry
                    .recipe
                    .reagents
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        entries.sort_by_cached_key(|entry| {
            (
                model::normalize_search(&entry.recipe.name),
                entry.key.clone(),
            )
        });
        self.by_key = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.key.clone(), i))
            .collect();
        self.professions = entries
            .iter()
            .flat_map(|e| e.professions.iter())
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.owners = entries
            .iter()
            .flat_map(|e| e.owners.iter())
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.markets = snapshots
            .iter()
            .map(market)
            .chain(manual.iter().map(|p| p.market.clone()))
            .chain((!selected.is_empty()).then(|| selected.to_string()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.entries = Arc::new(entries);
        self.signature = Some(stamp);
        self.revision = self.revision.wrapping_add(1);
    }
}

impl ValuationCache {
    pub fn refresh(
        &mut self,
        source_revision: u64,
        manual_revision: u64,
        selected: &str,
        old_stock: bool,
        old_prices: bool,
        snapshots: &[Snapshot],
        manual: &[Price],
        now: i64,
    ) {
        let stamp = (
            source_revision,
            manual_revision,
            selected.to_string(),
            old_stock,
            old_prices,
        );
        if self.signature.as_ref() == Some(&stamp) && self.next_expiry.is_none_or(|at| now < at) {
            return;
        }
        self.stock.clear();
        self.prices.clear();
        self.all_prices.clear();
        self.sources.clear();
        self.included_sources = 0;
        let mut expirations = Vec::new();
        for snapshot in latest_sources(snapshots, selected) {
            self.sources.push(SourceInfo {
                name: snapshot.name.clone(),
                captured_at: snapshot.captured_at,
            });
            if old_stock || is_recent_at(snapshot.captured_at, now) {
                self.included_sources += 1;
                for item in &snapshot.bags {
                    *self.stock.entry(item.id).or_default() += item.count as u64;
                }
                if !old_stock {
                    expirations.push(snapshot.captured_at.saturating_add(86401));
                }
            }
            for quote in &snapshot.economy.prices {
                if quote.market == selected
                    && quote.copper > 0
                    && self
                        .all_prices
                        .get(&quote.id)
                        .is_none_or(|old| old.captured_at <= quote.captured_at)
                {
                    self.all_prices.insert(quote.id, quote.clone());
                }
            }
        }
        // Manual input wins an equal timestamp, matching the legacy Atelier behavior.
        for quote in manual
            .iter()
            .filter(|p| p.market == selected && p.copper > 0)
        {
            if self
                .all_prices
                .get(&quote.id)
                .is_none_or(|old| old.captured_at <= quote.captured_at)
            {
                self.all_prices.insert(quote.id, quote.clone());
            }
        }
        for (id, quote) in &self.all_prices {
            if old_prices || is_recent_at(quote.captured_at, now) {
                self.prices.insert(*id, quote.clone());
                if !old_prices {
                    expirations.push(quote.captured_at.saturating_add(86401));
                }
            }
        }
        self.next_expiry = expirations.into_iter().filter(|at| *at > now).min();
        self.signature = Some(stamp);
        self.revision = self.revision.wrapping_add(1);
    }
}

pub(super) fn is_recent_at(at: i64, now: i64) -> bool {
    at > 0 && now.saturating_sub(at).max(0) <= 86400
}

pub(super) fn filtered_entries(
    entries: &[Entry],
    stamp: &FilterStamp,
    favorites: &BTreeSet<String>,
    prices: &BTreeMap<u64, Price>,
) -> Vec<usize> {
    let query = model::normalize_search(&stamp.query);
    let tokens: Vec<_> = query.split_whitespace().collect();
    let mut result: Vec<_> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            (!stamp.only_favorites || favorites.contains(&entry.key))
                && (stamp.owner.is_empty() || entry.owners.contains(&stamp.owner))
                && (stamp.profession.is_empty() || entry.professions.contains(&stamp.profession))
                && tokens.iter().all(|token| entry.search.contains(token))
        })
        .map(|(index, _)| index)
        .collect();
    if stamp.cost_order {
        result.sort_by_cached_key(|i| {
            (
                recipe_value(&entries[*i].recipe, prices).unwrap_or(u128::MAX),
                entries[*i].key.clone(),
            )
        });
    }
    result
}

pub(super) fn recipe_value(recipe: &Recipe, prices: &BTreeMap<u64, Price>) -> Option<u128> {
    if !recipe.complete || recipe.reagents.is_empty() {
        return None;
    }
    recipe.reagents.iter().try_fold(0u128, |sum, r| {
        prices
            .get(&r.id)
            .filter(|p| p.copper > 0)
            .map(|p| sum + r.quantity as u128 * p.copper as u128)
    })
}
