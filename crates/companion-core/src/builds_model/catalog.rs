//! The item table the manager works with, built from a `get_item_db`
//! response.
//!
//! The backend answers the full table (`Item` rows with acquisition and
//! provenance). The preview mock answers the narrow rows it can derive from
//! Data Dragon alone (`name`, `gold`, `image`, `maps`, `sr`, `from`, `tags`).
//! Both load; a narrow row gets the fields the rules read from what Data
//! Dragon implies: a finished item builds into nothing, a consumable carries
//! the tag, an item with a price is a purchase.

use crate::context::normalize;
use crate::items::{Acquisition, Item, ItemDb, Provenance};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Boots over this price count as finished items although they build into
/// the enchanted variants (`normalizeItemData`).
const FINISHED_BOOTS_GOLD: i64 = 900;

/// The item table of a `get_item_db` response. `version` is the latest asset
/// version (it stamps narrow rows); `champion_slugs` lets champion-bound
/// items resolve. Rows without a name are skipped; no usable row is an error.
/// Without an installed patch, the patch most rows name judges; see
/// [`item_db_from_catalog_at`].
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn item_db_from_catalog(
    rows: &Value,
    version: &str,
    champion_slugs: BTreeMap<i64, String>,
) -> Result<ItemDb, String> {
    item_db_from_catalog_at(rows, version, None, champion_slugs)
}

/// [`item_db_from_catalog`] for rows that may hold historic ids the newest
/// table lacks (`this.items = { ...this.items, ...next.items }`,
/// ui/shared.js:373-375): `item_version` is the patch of the table in use
/// (`LolData.itemVersion`), so a row of another patch is never sold
/// (ui/shared.js:700-701), and only the rows of that patch are found by name
/// (`this.nameIndex = next.nameIndex`). A narrow row names its own patch when
/// it carries `assetVersion`. Without `item_version` the patch most rows name
/// is the fallback, not an installed patch.
pub fn item_db_from_catalog_at(
    rows: &Value,
    version: &str,
    item_version: Option<&str>,
    champion_slugs: BTreeMap<i64, String>,
) -> Result<ItemDb, String> {
    let table = rows
        .as_object()
        .ok_or_else(|| "get_item_db ohne Item-Tabelle".to_owned())?;
    let parsed: Vec<(i64, &Value)> = table
        .iter()
        .filter_map(|(id, row)| Some((id.parse::<i64>().ok()?, row)))
        .collect();
    // The recipe tree read backwards: what an item builds into.
    let builds_into: BTreeSet<i64> = parsed
        .iter()
        .flat_map(|(_, row)| row["from"].as_array().into_iter().flatten())
        .filter_map(Value::as_i64)
        .collect();
    let mut items = BTreeMap::new();
    for (id, row) in parsed {
        let item = if row.get("acquisition").is_some() {
            Item::deserialize(row).ok()
        } else {
            narrow(row, version, builds_into.contains(&id))
        };
        if let Some(item) = item {
            items.insert(id, item);
        }
    }
    if items.is_empty() {
        return Err("get_item_db lieferte keine Items".to_owned());
    }
    let item_version = item_version
        .map(str::to_owned)
        .or_else(|| crate::items::majority_patch(items.values()).map(str::to_owned));
    let mut name_index: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    for (id, item) in &items {
        if item_version
            .as_deref()
            .is_some_and(|installed| item.asset_version != installed)
        {
            continue;
        }
        name_index
            .entry(normalize(&item.name))
            .or_default()
            .push(*id);
    }
    Ok(ItemDb::from_parts(items, name_index)
        .with_versions(Some(version.to_owned()), item_version)
        .with_champion_slugs(champion_slugs))
}

fn narrow(row: &Value, version: &str, is_component: bool) -> Option<Item> {
    let name = row["name"].as_str()?.to_owned();
    let gold = row["gold"].as_i64().unwrap_or(0);
    let tags: Vec<String> = row["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tag| tag.as_str().map(str::to_owned))
        .collect();
    let has_tag = |wanted: &str| tags.iter().any(|tag| tag == wanted);
    let maps: BTreeMap<String, Value> = row["maps"]
        .as_object()
        .map(|maps| {
            maps.iter()
                .map(|(map, flag)| (map.clone(), flag.clone()))
                .collect()
        })
        .unwrap_or_default();
    let purchasable = gold > 0;
    Some(Item {
        name,
        gold,
        image: row["image"].as_str().map(str::to_owned),
        sr: maps.get("11") == Some(&Value::Bool(true)),
        maps,
        from: row["from"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .collect(),
        special_recipe: 0,
        is_final: !is_component || (has_tag("Boots") && gold >= FINISHED_BOOTS_GOLD),
        purchasable,
        in_store: true,
        consumable: has_tag("Consumable"),
        tags,
        required_champion: None,
        required_ally: None,
        mode_variant: None,
        acquisition: if purchasable {
            Acquisition::Purchase
        } else {
            Acquisition::Unavailable
        },
        asset_version: row["assetVersion"]
            .as_str()
            .filter(|patch| !patch.is_empty())
            .unwrap_or(version)
            .to_owned(),
        locale: String::new(),
        provenance: Provenance {
            schema: "get_item_db-narrow".to_owned(),
            data_dragon: String::new(),
            cdragon_patch: None,
            plugin: None,
            catalog: None,
            variant_known: false,
            epicness: None,
            required_level: None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{ItemContext, ItemMode, Purpose};
    use serde_json::json;

    const VERSION: &str = "16.18.1";

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../tests/fixtures/items-16.18.1.json"))
            .expect("fixture parses")
    }

    /// The rows the preview mock derives from the Data Dragon table.
    fn narrow_rows(fixture: &Value) -> Value {
        let table = fixture["dataDragon"]["data"].as_object().expect("table");
        Value::Object(
            table
                .iter()
                .map(|(id, raw)| {
                    let from: Vec<i64> = raw["from"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|id| id.as_str().expect("id").parse().expect("number"))
                        .collect();
                    (
                        id.clone(),
                        json!({
                            "name": raw["name"],
                            "gold": raw["gold"]["total"],
                            "image": raw["image"]["full"],
                            "maps": raw["maps"],
                            "sr": raw["maps"]["11"] == json!(true),
                            "from": from,
                            "tags": raw["tags"].as_array().cloned().unwrap_or_default(),
                        }),
                    )
                })
                .collect(),
        )
    }

    fn rift() -> ItemContext {
        ItemContext {
            mode: ItemMode::Rift,
            map_id: None,
            asset_version: Some(VERSION.to_owned()),
            mode_variant: None,
            champion_id: None,
        }
    }

    #[test]
    fn narrow_rows_agree_with_the_normalized_table() {
        let fixture = fixture();
        let full = ItemDb::from_data_dragon(
            &fixture["dataDragon"],
            Some(&fixture["evidence"]),
            VERSION,
            "en_US",
        )
        .expect("fixture normalizes");
        let derived = item_db_from_catalog(&narrow_rows(&fixture), VERSION, BTreeMap::new())
            .expect("narrow rows load");
        for (id, item) in full.items() {
            let narrow = derived.item(*id).expect("the item is kept");
            assert_eq!(narrow.name, item.name, "name of {id}");
            assert_eq!(narrow.gold, item.gold, "gold of {id}");
            assert_eq!(narrow.from, item.from, "recipe of {id}");
            assert_eq!(narrow.is_final, item.is_final, "finished flag of {id}");
            assert_eq!(
                narrow.consumable, item.consumable,
                "consumable flag of {id}"
            );
            assert_eq!(narrow.maps, item.maps, "maps of {id}");
        }
        assert_eq!(derived.name_index(), full.name_index());
    }

    #[test]
    fn narrow_rows_make_rift_purchases_legal() {
        let fixture = fixture();
        let derived = item_db_from_catalog(&narrow_rows(&fixture), VERSION, BTreeMap::new())
            .expect("narrow rows load");
        let legal = |id: i64| derived.item_allowed(id, &rift(), Purpose::Target);
        assert!(legal(3074), "a finished Rift item");
        assert!(legal(1053), "a component");
        assert!(!legal(1221), "a free quest reward is no purchase");
        assert!(!legal(223074), "an Arena-only row is not on the Rift map");
        assert!(!derived.item_allowed(220_007, &rift(), Purpose::Shop));
    }

    #[test]
    fn full_rows_load_unchanged() {
        let fixture = fixture();
        let full = ItemDb::from_data_dragon(
            &fixture["dataDragon"],
            Some(&fixture["evidence"]),
            VERSION,
            "en_US",
        )
        .expect("fixture normalizes");
        let rows = serde_json::to_value(full.items()).expect("rows serialize");
        let loaded = item_db_from_catalog(&rows, VERSION, BTreeMap::new()).expect("loads");
        assert_eq!(loaded.items(), full.items());
        // The installed snapshot version comes from the rows.
        assert!(loaded.item_allowed(3074, &rift(), Purpose::Target));
    }

    #[test]
    fn rows_without_a_name_are_skipped_and_an_empty_table_is_an_error() {
        let rows = json!({ "1": { "gold": 10 }, "2": { "name": "Ok", "gold": 10 } });
        let db = item_db_from_catalog(&rows, VERSION, BTreeMap::new()).expect("one row loads");
        assert_eq!(db.items().len(), 1);
        assert!(item_db_from_catalog(&json!({ "1": {} }), VERSION, BTreeMap::new()).is_err());
        assert!(item_db_from_catalog(&json!([]), VERSION, BTreeMap::new()).is_err());
    }

    #[test]
    fn boots_over_the_price_line_are_finished_although_they_build_further() {
        let rows = json!({
            "1001": { "name": "Boots", "gold": 300, "from": [], "tags": ["Boots"], "maps": { "11": true } },
            "3006": { "name": "Berserker's Greaves", "gold": 1100, "from": [1001], "tags": ["Boots"], "maps": { "11": true } },
            "3171": { "name": "Enchanted", "gold": 400, "from": [3006], "tags": [], "maps": { "11": true } },
        });
        let db = item_db_from_catalog(&rows, VERSION, BTreeMap::new()).expect("loads");
        assert!(!db.item(1001).expect("boots").is_final);
        assert!(db.item(3006).expect("greaves").is_final);
        assert!(db.item(3171).expect("enchant").is_final);
    }
}
