//! Lookups from user text to item ids: `searchItems`, `parseItemSet` and
//! `matchItem` (ui/shared.js:733-747, 1162-1211).

use super::availability::{ItemContext, Purpose};
use super::db::{Acquisition, ItemDb};
use super::js_number;
use crate::context::normalize;
use crate::js_value::truthy;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;

/// `searchItems` default for `limit`.
pub const DEFAULT_SEARCH_LIMIT: usize = 400;

/// Finished items cost at least this much to show up in the empty search
/// (`LolData.COMPLETE_MIN_GOLD`).
const COMPLETE_MIN_GOLD: i64 = 2200;

/// Below this price a final item is a starter (Doran's, potions, wards) and
/// an imported item set drops it.
const STARTER_MAX_GOLD: i64 = 500;

/// Upper bound for the repeat count of one item-set entry. The JS loops
/// `count` times without a bound and would hang on a pasted count of 1e12;
/// a build has six slots, so 99 copies already exceed any real set.
pub const MAX_ENTRY_COUNT: usize = 99;

/// One result of [`ItemDb::search_items`], JSON-identical to the JS rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: i64,
    pub name: String,
    pub gold: i64,
    #[serde(rename = "final")]
    pub is_final: bool,
    pub acquisition: Acquisition,
}

/// The result of [`ItemDb::parse_item_set`]: the purchase order with
/// component items, the champions the set names and its title.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSet {
    pub ids: Vec<i64>,
    /// `associatedChampions` of every parsed set, as the export wrote them.
    pub champions: Vec<Value>,
    /// The first non-empty title. A title that is not a string is not kept
    /// (JS would return it as is), but it still counts as the first title.
    pub title: Option<String>,
}

/// The item id a JS `items[value]` lookup would reach: an integral number, or
/// a string that is the canonical decimal form of an id. Everything else
/// (booleans, null, arrays, padded or signed strings) finds nothing; JS would
/// also stringify one-element arrays, which no item-set export contains.
fn item_key(value: &Value) -> Option<i64> {
    match value {
        Value::Number(_) => {
            let number = js_number(value);
            (number.is_finite() && number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0)
                .then_some(number as i64)
        }
        Value::String(text) => text
            .parse::<i64>()
            .ok()
            .filter(|id| id.to_string() == *text),
        _ => None,
    }
}

impl ItemDb {
    /// ui/shared.js:733 `searchItems`: shop-legal, non-consumable items whose
    /// normalized name contains the normalized query. An empty query lists
    /// only finished items of at least 2200 gold. Finished items come first,
    /// then by price descending, then by id; at most `limit` rows.
    pub fn search_items(&self, query: &str, limit: usize, context: &ItemContext) -> Vec<SearchHit> {
        let query = normalize(query);
        let mut hits: Vec<SearchHit> = self
            .items
            .iter()
            .filter(|(id, item)| {
                self.item_allowed(**id, context, Purpose::Shop) && !item.consumable
            })
            .filter(|(_, item)| {
                if query.is_empty() {
                    item.is_final && item.gold >= COMPLETE_MIN_GOLD
                } else {
                    normalize(&item.name).contains(&query)
                }
            })
            .map(|(id, item)| SearchHit {
                id: *id,
                name: item.name.clone(),
                gold: item.gold,
                is_final: item.is_final,
                acquisition: item.acquisition,
            })
            .collect();
        hits.sort_by(|a, b| match (a.is_final, b.is_final) {
            (x, y) if x == y => b.gold.cmp(&a.gold).then(a.id.cmp(&b.id)),
            (true, _) => Ordering::Less,
            _ => Ordering::Greater,
        });
        hits.truncate(limit);
        hits
    }

    /// ui/shared.js:1166 `parseItemSet`: reads a LoL item-set export
    /// (`[{ title, associatedChampions, blocks: [{ items: [{ id, count }] }] }]`,
    /// one set or an array) and keeps the full purchase order, components
    /// included. Items that are unknown, not recommendable in the context,
    /// consumable, free or starter items are dropped. `None` when the text is
    /// no item-set JSON or nothing survives.
    ///
    /// Port limits: input that makes the JS throw (non-iterable
    /// `associatedChampions`, null blocks or entries) is skipped instead, a
    /// repeat count is capped at [`MAX_ENTRY_COUNT`], and JSON that
    /// `serde_json` rejects but `JSON.parse` accepts (lone surrogate escapes,
    /// numbers beyond f64 range) counts as no item set.
    pub fn parse_item_set(&self, text: &str, context: &ItemContext) -> Option<ItemSet> {
        // Tolerate surrounding quotes that some copy sources add.
        let data: Value = serde_json::from_str(text.trim_matches(['"', '\''])).ok()?;
        let sets: Vec<&Value> = match &data {
            Value::Array(sets) => sets.iter().collect(),
            single => vec![single],
        };
        let mut ids = Vec::new();
        let mut champions = Vec::new();
        let mut title = None;
        let mut title_taken = false;
        for set in sets {
            let Some(blocks) = set["blocks"].as_array() else {
                continue;
            };
            // `title ??= set.title || null`: the first truthy title wins.
            if !title_taken && truthy(&set["title"]) {
                title_taken = true;
                title = set["title"].as_str().map(str::to_owned);
            }
            champions.extend(
                set["associatedChampions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
            for entry in blocks
                .iter()
                .flat_map(|block| block["items"].as_array().into_iter().flatten())
            {
                let Some(id) = item_key(&entry["id"]) else {
                    continue;
                };
                let Some(item) = self.items.get(&id) else {
                    continue;
                };
                if !self.item_allowed(id, context, Purpose::Recommendation)
                    || item.consumable
                    || item.gold == 0
                {
                    continue;
                }
                // Real components such as swords still build further and stay in.
                if item.is_final && item.gold < STARTER_MAX_GOLD {
                    continue;
                }
                // JS `for (i = 0; i < (entry.count || 1); i++)`: a fractional
                // count rounds up, a negative or non-numeric one adds nothing.
                let count = if truthy(&entry["count"]) {
                    js_number(&entry["count"])
                } else {
                    1.0
                };
                let repeat = if count > 0.0 {
                    count.ceil().min(MAX_ENTRY_COUNT as f64) as usize
                } else {
                    0
                };
                ids.extend(std::iter::repeat_n(id, repeat));
            }
        }
        (!ids.is_empty()).then_some(ItemSet {
            ids,
            champions,
            title,
        })
    }

    /// ui/shared.js:1197 `matchItem`: resolves one line of a pasted build to an
    /// item id. A line of digits is an explicit id and is never replaced by a
    /// same-named item. Otherwise the legal item whose normalized name equals
    /// the line, or contains it, or is contained in it, wins; an exact match
    /// beats a partial one and a shorter name beats a longer one. Two
    /// candidates that tie for first place stay unknown (`None`).
    pub fn match_item(&self, line: &str, context: &ItemContext) -> Option<i64> {
        let wanted = normalize(line);
        if wanted.is_empty() {
            return None;
        }
        // JS `\d` is ASCII only; a number beyond i64 cannot be an item id.
        if wanted.bytes().all(|byte| byte.is_ascii_digit()) {
            return wanted
                .parse::<i64>()
                .ok()
                .filter(|id| self.item_allowed(*id, context, Purpose::Recommendation));
        }
        struct Candidate {
            id: i64,
            exact: bool,
            length: usize,
        }
        let mut matches: Vec<Candidate> = Vec::new();
        for (id, item) in &self.items {
            if !self.item_allowed(*id, context, Purpose::Recommendation) {
                continue;
            }
            let name = normalize(&item.name);
            if name == wanted || name.contains(&wanted) || wanted.contains(&name) {
                // JS `name.length` counts UTF-16 code units, not characters.
                matches.push(Candidate {
                    id: *id,
                    exact: name == wanted,
                    length: name.encode_utf16().count(),
                });
            }
        }
        matches.sort_by(|a, b| b.exact.cmp(&a.exact).then(a.length.cmp(&b.length)));
        match matches.as_slice() {
            [] => None,
            [only] => Some(only.id),
            [first, second, ..] if first.exact == second.exact && first.length == second.length => {
                None
            }
            [first, ..] => Some(first.id),
        }
    }
}
