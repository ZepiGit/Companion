//! Text and item-set import and export of a build (`parseBuildInput` and
//! `importProBuildToActive` of ui/main.js, over `parseItemSet` and
//! `matchItem` of the item module).

use crate::context::is_js_whitespace;
use crate::items::{ItemContext, ItemDb};
use serde_json::{json, Value};

/// Where the imported items came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSource {
    /// A League item-set JSON export.
    ItemSet,
    /// One item per line, by name or id.
    Text,
}

/// The result of reading the import box.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportOutcome {
    pub source: ImportSource,
    /// The item ids in purchase order; empty when nothing was recognized.
    pub ids: Vec<i64>,
    /// The title of the item set, when it has one.
    pub title: Option<String>,
    /// Lines that named no item (text import only).
    pub unrecognized: Vec<String>,
}

/// Reads the import box: a League item-set JSON first, otherwise one item per
/// line. Empty `ids` means the import failed and nothing is saved.
pub fn parse_import(db: &ItemDb, context: &ItemContext, raw: &str) -> ImportOutcome {
    let trimmed = raw.trim_matches(is_js_whitespace);
    if let Some(set) = db.parse_item_set(trimmed, context) {
        return ImportOutcome {
            source: ImportSource::ItemSet,
            ids: set.ids,
            title: set.title,
            unrecognized: Vec::new(),
        };
    }
    let mut ids = Vec::new();
    let mut unrecognized = Vec::new();
    for line in raw
        .split('\n')
        .map(|line| line.trim_matches(is_js_whitespace))
        .filter(|line| !line.is_empty())
    {
        match db.match_item(line, context) {
            Some(id) => ids.push(id),
            None => unrecognized.push(line.to_owned()),
        }
    }
    ImportOutcome {
        source: ImportSource::Text,
        ids,
        title: None,
        unrecognized,
    }
}

/// The items of a pro build the active build takes over: known items that
/// are not consumables, in the pro's final slot order.
pub fn pro_import_ids(db: &ItemDb, final_build: &[i64]) -> Vec<i64> {
    final_build
        .iter()
        .copied()
        .filter(|id| db.item(*id).is_some_and(|item| !item.consumable))
        .collect()
}

/// One item name per line, the form the text import reads back. An id the
/// table does not know is written as its number, which the import also reads.
pub fn export_text(db: &ItemDb, ids: &[i64]) -> String {
    ids.iter()
        .map(|id| {
            db.item(*id)
                .map_or_else(|| id.to_string(), |item| item.name.clone())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A League item-set export of one build: a single block in purchase order,
/// consecutive copies of an item folded into its count. `champions` become
/// the associated champions; the client reads the file from its item-set
/// folder.
pub fn export_item_set(title: &str, champions: &[i64], ids: &[i64]) -> String {
    let mut entries: Vec<(i64, u64)> = Vec::new();
    for id in ids {
        match entries.last_mut() {
            Some((last, count)) if last == id => *count += 1,
            _ => entries.push((*id, 1)),
        }
    }
    let items: Vec<Value> = entries
        .iter()
        .map(|(id, count)| json!({ "id": id.to_string(), "count": count }))
        .collect();
    let set = json!({
        "title": title,
        "type": "custom",
        "map": "any",
        "mode": "any",
        "associatedMaps": [],
        "associatedChampions": champions,
        "blocks": [{ "type": "Build order", "items": items }],
    });
    serde_json::to_string_pretty(&set).expect("a JSON value serializes")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::ItemMode;

    fn db() -> ItemDb {
        let fixture: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/items-16.18.1.json"))
                .expect("fixture parses");
        ItemDb::from_data_dragon(
            &fixture["dataDragon"],
            Some(&fixture["evidence"]),
            "16.18.1",
            "en_US",
        )
        .expect("fixture normalizes")
        .with_versions(Some("16.18.1".to_owned()), Some("16.18.1".to_owned()))
    }

    fn rift() -> ItemContext {
        ItemContext {
            mode: ItemMode::Rift,
            map_id: None,
            asset_version: Some("16.18.1".to_owned()),
            mode_variant: None,
            champion_id: Some(131),
        }
    }

    #[test]
    fn lines_resolve_by_name_and_by_id() {
        let outcome = parse_import(&db(), &rift(), "Ravenous Hydra\n 3003 \n\nNo Such Item\n");
        assert_eq!(outcome.source, ImportSource::Text);
        assert_eq!(outcome.ids, [3074, 3003]);
        assert_eq!(outcome.unrecognized, ["No Such Item"]);
    }

    #[test]
    fn an_item_set_export_wins_over_lines() {
        let set =
            r#"{"title":"Carry","blocks":[{"items":[{"id":"3003","count":1},{"id":"3040"}]}]}"#;
        let outcome = parse_import(&db(), &rift(), set);
        assert_eq!(outcome.source, ImportSource::ItemSet);
        assert_eq!(outcome.ids, [3003, 3040]);
        assert_eq!(outcome.title.as_deref(), Some("Carry"));
    }

    #[test]
    fn an_empty_box_recognizes_nothing() {
        for raw in ["", "  \n \t ", "nonsense"] {
            assert!(parse_import(&db(), &rift(), raw).ids.is_empty(), "{raw:?}");
        }
    }

    #[test]
    fn the_exported_text_imports_back_to_the_same_build() {
        let ids = [3003, 3074, 3040];
        let text = export_text(&db(), &ids);
        assert_eq!(text, "Archangel's Staff\nRavenous Hydra\nSeraph's Embrace");
        assert_eq!(parse_import(&db(), &rift(), &text).ids, ids);
    }

    #[test]
    fn an_unknown_id_exports_as_its_number() {
        assert_eq!(export_text(&db(), &[999_999]), "999999");
    }

    #[test]
    fn the_exported_item_set_imports_back_with_repeats() {
        let ids = [3003, 3003, 3040, 3074];
        let set = export_item_set("Mid", &[131], &ids);
        let value: Value = serde_json::from_str(&set).expect("valid JSON");
        assert_eq!(value["associatedChampions"], json!([131]));
        assert_eq!(
            value["blocks"][0]["items"][0],
            json!({ "id": "3003", "count": 2 })
        );
        let outcome = parse_import(&db(), &rift(), &set);
        assert_eq!(outcome.source, ImportSource::ItemSet);
        assert_eq!(outcome.ids, ids);
        assert_eq!(outcome.title.as_deref(), Some("Mid"));
    }

    #[test]
    fn a_pro_import_drops_unknown_items_and_consumables() {
        assert_eq!(
            pro_import_ids(&db(), &[3074, 220_007, 999_999, 3003]),
            [3074, 3003]
        );
    }
}
