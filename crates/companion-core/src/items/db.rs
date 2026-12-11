//! Item table types and `normalizeItemData` (ui/shared.js:287).

use super::{js_integer, js_number, non_empty_str, present_version};
use crate::context::normalize;
use crate::js_value::truthy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fmt;

/// ui/shared.js:321 — the provenance schema tag stamped on every item.
const PROVENANCE_SCHEMA: &str = "dd-item+cdragon-itemdata-v1";

/// Largest key JS keeps in numeric order (array-index keys end at 2^32 - 2);
/// the item table is ordered by id, so larger keys cannot be mirrored.
const MAX_ITEM_KEY: u64 = 4_294_967_294;

/// Boots over this price count as finished items although they build into
/// the enchanted variants (`normalizeItemData`).
const FINISHED_BOOTS_GOLD: i64 = 900;

/// Why `normalizeItemData` refused a document. The `Display` texts are the
/// messages of the JS errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemDataError {
    /// `data.data` is missing, not an object, empty, or the document names a
    /// different version than the one requested.
    NoMatchingData,
    /// The item under this key has no string name or no finite gold total, or
    /// (port limit) a key, price or recipe id that is not a plain integer.
    InvalidItem(String),
}

impl fmt::Display for ItemDataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMatchingData => f.write_str("Data Dragon item.json ohne passenden Datensatz"),
            Self::InvalidItem(id) => write!(f, "Ungültiges Item {id}"),
        }
    }
}

impl std::error::Error for ItemDataError {}

/// How an item can be obtained, derived from Data Dragon plus the optional
/// CommunityDragon evidence. The strings are the JS `acquisition` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Acquisition {
    /// An Arena prism: offered by the game, never bought.
    ArenaOffer,
    /// Created by upgrading another item (`specialRecipe`), never bought.
    Transformation,
    Purchase,
    Unavailable,
}

/// Which documents back an item. `variant_known` and `catalog` decide whether
/// Mayhem and Arena variants can be trusted for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub schema: String,
    pub data_dragon: String,
    pub cdragon_patch: Option<String>,
    pub plugin: Option<String>,
    pub catalog: Option<String>,
    pub variant_known: bool,
    pub epicness: Option<i64>,
    pub required_level: Option<i64>,
}

/// One item of the database, JSON-identical to the entries `normalizeItemData`
/// builds (the `image` key is absent, not null, when Data Dragon has none).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub name: String,
    /// Total price in gold.
    pub gold: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Data Dragon's per-map flags, kept as given: only a literal `true`
    /// proves a map, so `"true"` or `1` must stay distinguishable.
    pub maps: BTreeMap<String, Value>,
    /// Summoner's Rift flag (`maps["11"] === true`).
    pub sr: bool,
    pub from: Vec<i64>,
    pub special_recipe: i64,
    /// A finished item: it builds into nothing, or it is boots over 900 gold.
    #[serde(rename = "final")]
    pub is_final: bool,
    pub purchasable: bool,
    pub in_store: bool,
    pub tags: Vec<String>,
    pub consumable: bool,
    pub required_champion: Option<String>,
    pub required_ally: Option<String>,
    /// `Some("project_jade")` for League Classic items that share a name with
    /// the mode items they must never replace.
    pub mode_variant: Option<String>,
    pub acquisition: Acquisition,
    pub asset_version: String,
    pub locale: String,
    pub provenance: Provenance,
}

/// The shared item database plus the three `LolData` fields the availability
/// rules read next to it: the latest asset patch, the installed item snapshot
/// version and the champion slugs (for champion-bound items).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ItemDb {
    pub(super) items: BTreeMap<i64, Item>,
    pub(super) name_index: BTreeMap<String, Vec<i64>>,
    pub(super) version: Option<String>,
    pub(super) item_version: Option<String>,
    pub(super) meta_version: Option<String>,
    pub(super) champion_slugs: BTreeMap<i64, String>,
}

impl ItemDb {
    /// Assembles a database from a ready table, e.g. when a loader merges a
    /// fresh snapshot into the historic items. Versions and champions start
    /// empty; set them with [`with_versions`](Self::with_versions) and
    /// [`with_champion_slugs`](Self::with_champion_slugs).
    pub fn from_parts(items: BTreeMap<i64, Item>, name_index: BTreeMap<String, Vec<i64>>) -> Self {
        Self {
            items,
            name_index,
            ..Self::default()
        }
    }

    /// `LolData.version` (latest Data Dragon asset patch, not the statistics
    /// patch) and `LolData.itemVersion` (the installed item snapshot).
    pub fn with_versions(mut self, version: Option<String>, item_version: Option<String>) -> Self {
        self.version = version;
        self.item_version = item_version;
        self
    }

    /// `LolData.metaVersion`: the patch of the champion snapshot, which the
    /// champion portraits are named after.
    pub fn with_meta_version(mut self, meta_version: Option<String>) -> Self {
        self.meta_version = meta_version;
        self
    }

    /// `LolData.champs` reduced to what items read: champion id -> slug.
    pub fn with_champion_slugs(mut self, champion_slugs: BTreeMap<i64, String>) -> Self {
        self.champion_slugs = champion_slugs;
        self
    }

    pub fn items(&self) -> &BTreeMap<i64, Item> {
        &self.items
    }

    /// This table after a load, with the rows of `held` (the table in use
    /// before) whose ids it lacks: `this.items = { ...(this.items || {}),
    /// ...next.items }` (ui/shared.js:373-375). The name index, the patches
    /// and the champions stay this table's (`this.nameIndex =
    /// next.nameIndex`); a kept row keeps the patch it came from, or takes
    /// `held`'s own when it names none, so the rules of this table never sell
    /// it (ui/shared.js:700-701).
    pub fn merged_over(mut self, held: &ItemDb) -> Self {
        for (id, item) in &held.items {
            if self.items.contains_key(id) {
                continue;
            }
            let mut item = item.clone();
            if item.asset_version.is_empty() {
                if let Some(version) = held.item_version() {
                    item.asset_version = version.to_owned();
                }
            }
            self.items.insert(*id, item);
        }
        self
    }

    /// `LolData.version`, `None` while unset or empty (the JS reads both as
    /// absent).
    pub fn version(&self) -> Option<&str> {
        present_version(&self.version)
    }

    /// `LolData.itemVersion`, `None` while unset or empty.
    pub fn item_version(&self) -> Option<&str> {
        present_version(&self.item_version)
    }

    /// The patch the rules of this table judge with: `LolData.itemVersion ||
    /// LolData.version` (ui/main.js:1406-1411). A table that names neither
    /// (built from bare rows) takes the patch most of its rows name, never
    /// that of a kept historic row only because it sorts first.
    pub fn rules_patch(&self) -> Option<&str> {
        self.item_version()
            .or_else(|| self.version())
            .or_else(|| majority_patch(self.items.values()))
    }

    /// `LolData.metaVersion`, `None` while unset or empty.
    pub fn meta_version(&self) -> Option<&str> {
        present_version(&self.meta_version)
    }

    pub fn item(&self, id: i64) -> Option<&Item> {
        self.items.get(&id)
    }

    /// Normalized name -> item ids, ascending. Several ids can share a name
    /// (the mode twins of one item); the context decides which one is legal.
    pub fn name_index(&self) -> &BTreeMap<String, Vec<i64>> {
        &self.name_index
    }

    /// ui/shared.js:287 `normalizeItemData`: builds the table from Data Dragon's
    /// `item.json` and the optional CommunityDragon evidence
    /// (`{ patch, urls, plugin, catalog }`) for `version` and `locale`.
    ///
    /// Evidence counts only when its `patch` equals the first two segments of
    /// `version`; the catalog can then prove purchases, offers and variants.
    /// The returned database has no versions or champions yet.
    ///
    /// Port limits (JS would accept these): item keys must be canonical
    /// integers, gold totals and recipe ids integral, tags strings. Any of
    /// them breaking yields `InvalidItem` (tags: dropped) instead of a
    /// mis-keyed table.
    pub fn from_data_dragon(
        data: &Value,
        evidence: Option<&Value>,
        version: &str,
        locale: &str,
    ) -> Result<Self, ItemDataError> {
        let table = data["data"].as_object().filter(|table| !table.is_empty());
        let version_conflicts =
            truthy(&data["version"]) && data["version"].as_str() != Some(version);
        let Some(table) = table.filter(|_| !version_conflicts) else {
            return Err(ItemDataError::NoMatchingData);
        };

        let patch = version.split('.').take(2).collect::<Vec<_>>().join(".");
        let matched = evidence.is_some_and(|e| e["patch"].as_str() == Some(patch.as_str()));
        let plugin: HashMap<i64, &Value> = evidence
            .filter(|_| matched)
            .and_then(|e| e["plugin"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|row| js_integer(&row["id"]).map(|id| (id, row)))
            .collect();
        let url = |index: usize| evidence.and_then(|e| non_empty_str(&e["urls"][index]));
        let catalog = evidence.map_or(&Value::Null, |e| &e["catalog"]);

        // JS iterates integer keys in ascending order, which also decides the
        // item named by the error and the order inside each name index entry.
        let mut entries = Vec::with_capacity(table.len());
        for (key, raw) in table {
            let id = key
                .parse::<u64>()
                .ok()
                .filter(|id| id.to_string() == *key && *id <= MAX_ITEM_KEY)
                .ok_or_else(|| ItemDataError::InvalidItem(key.clone()))?;
            entries.push((id as i64, key, raw));
        }
        entries.sort_by_key(|(id, _, _)| *id);

        let mut items = BTreeMap::new();
        let mut name_index: BTreeMap<String, Vec<i64>> = BTreeMap::new();
        for (id, key, raw) in entries {
            let invalid = || ItemDataError::InvalidItem(key.clone());
            let name = raw["name"].as_str().ok_or_else(invalid)?;
            let gold = js_integer(&raw["gold"]["total"])
                .filter(|_| raw["gold"]["total"].is_number())
                .ok_or_else(invalid)?;

            let extra = plugin.get(&id).copied();
            let extra_field = |field: &str| extra.map_or(&Value::Null, |e| &e[field]);
            let bin = if matched {
                &catalog[format!("Items/{key}")]
            } else {
                &Value::Null
            };
            let verified = bin["__type"].as_str() == Some("ItemData")
                && bin["itemID"].as_f64() == Some(id as f64);

            // Patch 16.18: the project_jade icon and markup mean League Classic, not KIWI.
            let jade = non_empty_str(extra_field("iconPath"))
                .is_some_and(|icon| icon.to_ascii_lowercase().contains("project_jade"))
                || raw["description"]
                    .as_str()
                    .is_some_and(|text| text.to_ascii_lowercase().contains("<jade"));
            let tags: Vec<String> = raw["tags"]
                .as_array()
                .map(|tags| {
                    tags.iter()
                        .filter_map(|tag| tag.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let has_tag = |wanted: &str| tags.iter().any(|tag| tag == wanted);
            let consumable = raw["consumed"] == Value::Bool(true) || has_tag("Consumable");
            let special_recipe = js_integer(extra_field("specialRecipe")).unwrap_or(0);
            let maps: BTreeMap<String, Value> = raw["maps"]
                .as_object()
                .map(|maps| {
                    maps.iter()
                        .map(|(map, flag)| (map.clone(), flag.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let is_true = |value: &Value| *value == Value::Bool(true);

            let offer = is_true(&raw["maps"]["30"])
                && verified
                && bin["epicness"].as_f64() == Some(9.0)
                && bin["mRequiredLevel"].as_f64() == Some(99.0)
                && !consumable;
            let in_store = raw["inStore"] != Value::Bool(false)
                && extra_field("inStore") != &Value::Bool(false);
            let purchasable = is_true(&raw["gold"]["purchasable"]) && in_store;
            // Data Dragon covers normal Rift and ARAM purchases itself. A missing optional
            // catalog is not counter-evidence; an existing ItemData restriction still applies.
            let required_level = &bin["mRequiredLevel"];
            // Every falsy level coerces to 0 here, so the JS truthiness guard
            // needs no branch of its own.
            let below_level_99 = js_number(required_level) < 99.0;
            let catalog_purchase = verified
                && is_true(&bin["mItemDataAvailability"]["mInStore"])
                && below_level_99
                && bin["epicness"].as_f64() != Some(9.0);
            let acquisition = if offer {
                Acquisition::ArenaOffer
            } else if special_recipe > 0 && !purchasable {
                Acquisition::Transformation
            } else if purchasable && (!verified || catalog_purchase) {
                Acquisition::Purchase
            } else {
                Acquisition::Unavailable
            };

            let mut from = Vec::new();
            for component in raw["from"].as_array().into_iter().flatten() {
                from.push(js_integer(component).ok_or_else(invalid)?);
            }
            let builds_into = raw["into"].as_array().is_some_and(|into| !into.is_empty());
            let required_champion = non_empty_str(&raw["requiredChampion"])
                .or_else(|| non_empty_str(extra_field("requiredChampion")));

            let item = Item {
                name: name.to_owned(),
                gold,
                image: raw["image"]["full"].as_str().map(str::to_owned),
                sr: is_true(&raw["maps"]["11"]),
                maps,
                from,
                special_recipe,
                is_final: !builds_into || (has_tag("Boots") && gold >= FINISHED_BOOTS_GOLD),
                purchasable,
                in_store,
                consumable,
                required_champion: required_champion.map(str::to_owned),
                required_ally: non_empty_str(extra_field("requiredAlly")).map(str::to_owned),
                mode_variant: jade.then(|| "project_jade".to_owned()),
                acquisition,
                asset_version: version.to_owned(),
                locale: locale.to_owned(),
                provenance: Provenance {
                    schema: PROVENANCE_SCHEMA.to_owned(),
                    data_dragon: format!(
                        "https://ddragon.leagueoflegends.com/cdn/{version}/data/{locale}/item.json"
                    ),
                    cdragon_patch: evidence
                        .and_then(|e| non_empty_str(&e["patch"]))
                        .map(str::to_owned),
                    plugin: if extra.is_some() {
                        url(0).map(str::to_owned)
                    } else {
                        None
                    },
                    catalog: if verified {
                        url(1).map(str::to_owned)
                    } else {
                        None
                    },
                    variant_known: non_empty_str(extra_field("iconPath")).is_some(),
                    epicness: if verified {
                        js_integer(&bin["epicness"]).filter(|_| !bin["epicness"].is_null())
                    } else {
                        None
                    },
                    required_level: if verified {
                        // Known port limit: the JS `?? 0` keeps a fractional
                        // catalog number (99.5); `js_integer` collapses it
                        // through its `unwrap_or(0)`. The availability
                        // decisions read the `bin` values directly, so only
                        // this provenance field differs.
                        Some(if bin["mRequiredLevel"].is_null() {
                            0
                        } else {
                            js_integer(&bin["mRequiredLevel"]).unwrap_or(0)
                        })
                    } else {
                        None
                    },
                },
                tags,
            };
            name_index.entry(normalize(name)).or_default().push(id);
            items.insert(id, item);
        }
        Ok(Self::from_parts(items, name_index))
    }
}

/// The patch most of `items` name (the first of equals in their order);
/// `None` when none names one.
pub fn majority_patch<'a>(items: impl Iterator<Item = &'a Item>) -> Option<&'a str> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for item in items {
        let patch = item.asset_version.as_str();
        if patch.is_empty() {
            continue;
        }
        match counts.iter_mut().find(|(known, _)| *known == patch) {
            Some((_, count)) => *count += 1,
            None => counts.push((patch, 1)),
        }
    }
    let most = counts.iter().map(|(_, count)| *count).max()?;
    counts
        .into_iter()
        .find(|(_, count)| *count == most)
        .map(|(patch, _)| patch)
}
