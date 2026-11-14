use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub struct Item {
    pub id: u32,
    pub name: &'static str,
    pub category: &'static str,
    pub stock: u32,
    pub copper: Option<u64>,
    pub mark: &'static str,
}
#[derive(Clone)]
pub struct Recipe {
    pub name: String,
    pub profession: &'static str,
    pub owner: &'static str,
    pub ingredients: Vec<(usize, u32)>,
    pub complete: bool,
    pub level: u32,
}
#[derive(Clone)]
pub struct Need {
    pub item: usize,
    pub required: u64,
    pub stock: u64,
    pub missing: u64,
    pub unit: Option<u64>,
}

pub fn items() -> Vec<Item> {
    vec![
        Item {
            id: 2447,
            name: "Pacifique",
            category: "Plante",
            stock: 16,
            copper: Some(2400),
            mark: "P",
        },
        Item {
            id: 765,
            name: "Feuillargent",
            category: "Plante",
            stock: 9,
            copper: Some(3800),
            mark: "F",
        },
        Item {
            id: 3371,
            name: "Fiole vide",
            category: "Fourniture",
            stock: 20,
            copper: Some(100),
            mark: "V",
        },
        Item {
            id: 2770,
            name: "Minerai de cuivre",
            category: "Minerai",
            stock: 32,
            copper: Some(12500),
            mark: "Cu",
        },
        Item {
            id: 2840,
            name: "Barre de cuivre",
            category: "Métal",
            stock: 12,
            copper: Some(16800),
            mark: "Cu",
        },
        Item {
            id: 2589,
            name: "Étoffe de lin",
            category: "Tissu",
            stock: 28,
            copper: Some(4400),
            mark: "L",
        },
        Item {
            id: 2592,
            name: "Étoffe de laine",
            category: "Tissu",
            stock: 7,
            copper: Some(9600),
            mark: "La",
        },
        Item {
            id: 2835,
            name: "Pierre brute",
            category: "Pierre",
            stock: 10,
            copper: Some(1800),
            mark: "Pb",
        },
        Item {
            id: 774,
            name: "Malachite",
            category: "Gemme",
            stock: 2,
            copper: Some(32800),
            mark: "M",
        },
        Item {
            id: 2318,
            name: "Cuir léger",
            category: "Cuir",
            stock: 14,
            copper: Some(6900),
            mark: "C",
        },
        Item {
            id: 2320,
            name: "Fil grossier",
            category: "Fourniture",
            stock: 15,
            copper: Some(50),
            mark: "Fi",
        },
        Item {
            id: 2450,
            name: "Églantine",
            category: "Plante",
            stock: 0,
            copper: None,
            mark: "E",
        },
        Item {
            id: 118,
            name: "Potion de soins mineure",
            category: "Consommable",
            stock: 5,
            copper: Some(14600),
            mark: "S",
        },
        Item {
            id: 2455,
            name: "Potion de mana mineure",
            category: "Consommable",
            stock: 4,
            copper: Some(17200),
            mark: "Ma",
        },
        Item {
            id: 3575,
            name: "Barre de fer",
            category: "Métal",
            stock: 8,
            copper: Some(48700),
            mark: "Fe",
        },
        Item {
            id: 4306,
            name: "Étoffe de soie",
            category: "Tissu",
            stock: 21,
            copper: Some(21100),
            mark: "So",
        },
    ]
}
pub fn recipes() -> Vec<Recipe> {
    let bases = [
        (
            "Potion de soins mineure",
            "Alchimie",
            "Groki",
            vec![(0, 2), (1, 1), (2, 1)],
        ),
        (
            "Potion de mana mineure",
            "Alchimie",
            "Groki",
            vec![(1, 2), (11, 1), (2, 1)],
        ),
        (
            "Élixir de force du lion",
            "Alchimie",
            "Lunéa",
            vec![(0, 1), (1, 2), (2, 1)],
        ),
        (
            "Bague de cuivre",
            "Joaillerie",
            "Elyan",
            vec![(4, 2), (8, 1)],
        ),
        (
            "Brassards en cuivre",
            "Forge",
            "Groki",
            vec![(4, 4), (7, 2)],
        ),
        ("Pierre à aiguiser brute", "Forge", "Groki", vec![(7, 2)]),
        ("Sac en lin", "Couture", "Lunéa", vec![(5, 6), (10, 3)]),
        ("Robe en lin", "Couture", "Lunéa", vec![(5, 4), (10, 2)]),
        (
            "Bottes en cuir léger",
            "Travail du cuir",
            "Elyan",
            vec![(9, 6), (10, 2)],
        ),
        ("Bandage en laine", "Secourisme", "Groki", vec![(6, 2)]),
        ("Gants en soie", "Couture", "Lunéa", vec![(15, 4), (10, 2)]),
        ("Boucle en fer", "Forge", "Groki", vec![(14, 2)]),
    ];
    (0..480)
        .map(|i| {
            let (name, profession, owner, ingredients) = &bases[i % bases.len()];
            Recipe {
                name: if i < bases.len() {
                    name.to_string()
                } else {
                    format!("{name} · modèle {}", i / bases.len() + 1)
                },
                profession,
                owner,
                ingredients: ingredients.clone(),
                complete: i % 29 != 28,
                level: 1 + (i as u32 * 7) % 300,
            }
        })
        .collect()
}
pub fn needs(plans: &BTreeMap<usize, u32>, recipes: &[Recipe], items: &[Item]) -> Vec<Need> {
    let mut sums = BTreeMap::<usize, u64>::new();
    for (id, count) in plans {
        for (item, n) in &recipes[*id].ingredients {
            *sums.entry(*item).or_default() += *n as u64 * *count as u64;
        }
    }
    sums.into_iter()
        .map(|(item, required)| {
            let stock = items[item].stock as u64;
            Need {
                item,
                required,
                stock,
                missing: required.saturating_sub(stock),
                unit: items[item].copper,
            }
        })
        .collect()
}
pub fn totals(rows: &[Need], missing: bool) -> (u64, usize) {
    let mut cost = 0;
    let mut unknown = 0;
    for r in rows {
        let count = if missing { r.missing } else { r.required };
        if count == 0 {
            continue;
        }
        match r.unit {
            Some(p) => cost += p * count,
            None => unknown += 1,
        }
    }
    (cost, unknown)
}
pub fn money(copper: u64) -> String {
    if copper == 0 {
        return "0 pc".into();
    }
    [
        (copper / 10000, "po"),
        (copper / 100 % 100, "pa"),
        (copper % 100, "pc"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, u)| format!("{n} {u}"))
    .collect::<Vec<_>>()
    .join(" ")
}
pub fn gold(copper: f64) -> String {
    if copper < 100. {
        format!("{copper:.0} pc")
    } else {
        format!("{:.2} po", copper / 10000.).replace('.', ",")
    }
}
pub fn recipe_cost(r: &Recipe, items: &[Item]) -> Option<u64> {
    if !r.complete {
        return None;
    }
    r.ingredients.iter().try_fold(0, |sum, (id, n)| {
        items[*id].copper.map(|p| sum + p * (*n as u64))
    })
}
pub fn filter_recipes(
    recipes: &[Recipe],
    query: &str,
    profession: &str,
    owner: &str,
    only_favs: bool,
    favs: &BTreeSet<usize>,
    cost_order: bool,
    items: &[Item],
) -> Vec<usize> {
    let query = query.to_lowercase();
    let mut ids: Vec<_> = recipes
        .iter()
        .enumerate()
        .filter(|(id, r)| {
            (profession == "Tous les métiers" || r.profession == profession)
                && (owner == "Tous les artisans" || r.owner == owner)
                && (!only_favs || favs.contains(id))
                && (query.is_empty()
                    || format!("{} {} {}", r.name, r.profession, r.owner)
                        .to_lowercase()
                        .contains(&query))
        })
        .map(|(id, _)| id)
        .collect();
    if cost_order {
        ids.sort_by_key(|id| recipe_cost(&recipes[*id], items).unwrap_or(u64::MAX));
    }
    ids
}
pub fn history(item: &Item) -> Vec<Option<f64>> {
    let Some(base) = item.copper else {
        return vec![];
    };
    let raw: Vec<f64> = (0..30)
        .map(|i| {
            let t = i as f64;
            1.13 - t * 0.0045 + (t * 0.73 + item.id as f64).sin() * 0.055 + (t * 0.25).cos() * 0.035
        })
        .collect();
    let last = raw[29];
    raw.into_iter()
        .enumerate()
        .map(|(i, v)| {
            if i == 10 || i == 11 {
                None
            } else {
                Some((base as f64 * v / last).round())
            }
        })
        .collect()
}
pub fn supply(item: &Item) -> Vec<Option<u32>> {
    (0..30)
        .map(|i| {
            if i == 10 || i == 11 {
                None
            } else {
                Some(210 + ((i * 73 + item.id as usize * 11) % 480) as u32)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_stock_is_subtracted_once() {
        let items = items();
        let recipes = recipes();
        let plans = BTreeMap::from([(0, 10), (2, 10)]);
        let rows = needs(&plans, &recipes, &items);
        let herb = rows.iter().find(|r| r.item == 0).unwrap();
        assert_eq!((herb.required, herb.stock, herb.missing), (30, 16, 14));
    }
    #[test]
    fn unknown_is_not_free() {
        let items = items();
        let recipes = recipes();
        let rows = needs(&BTreeMap::from([(1, 3)]), &recipes, &items);
        assert_eq!(totals(&rows, true).1, 1);
        assert_eq!(recipe_cost(&recipes[1], &items), None);
    }
    #[test]
    fn history_preserves_missing_days_and_matches_last_quote() {
        for item in items() {
            let h = history(&item);
            if let Some(p) = item.copper {
                assert_eq!(h[29], Some(p as f64));
                assert!(h[10].is_none() && h[11].is_none());
            } else {
                assert!(h.is_empty())
            }
        }
    }
    #[test]
    fn filtering_uses_separate_domains() {
        let r = recipes();
        let i = items();
        let f = BTreeSet::from([0, 3]);
        let rows = filter_recipes(&r, "soins", "Alchimie", "Groki", true, &f, false, &i);
        assert_eq!(rows, vec![0]);
    }
    #[test]
    fn positive_prices_never_look_free() {
        assert_eq!(money(50), "50 pc");
        assert_eq!(money(2400), "24 pa");
        assert_eq!(money(12500), "1 po 25 pa");
        assert_eq!(money(10001), "1 po 1 pc");
        assert_eq!(money(0), "0 pc");
    }
}
