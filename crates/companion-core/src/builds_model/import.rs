//! Text and item-set import of a build (`parseBuildInput` and
//! `importProBuildToActive` of ui/main.js, over `parseItemSet` and
//! `matchItem` of the item module).

use crate::context::is_js_whitespace;
use crate::items::{ItemContext, ItemDb};

/// Reads the import box: a League item-set JSON first, otherwise one item per
/// line. The item ids in purchase order; empty means the import failed and
/// nothing is saved.
pub fn parse_import(db: &ItemDb, context: &ItemContext, raw: &str) -> Vec<i64> {
    let trimmed = raw.trim_matches(is_js_whitespace);
    if let Some(set) = db.parse_item_set(trimmed, context) {
        return set.ids;
    }
    let mut ids = Vec::new();
    for line in raw
        .split('\n')
        .map(|line| line.trim_matches(is_js_whitespace))
        .filter(|line| !line.is_empty())
    {
        if let Some(id) = db.match_item(line, context) {
            ids.push(id);
        }
    }
    ids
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::ItemMode;
    use serde_json::Value;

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
        assert_eq!(outcome, [3074, 3003]);
    }

    #[test]
    fn an_item_set_export_wins_over_lines() {
        let set =
            r#"{"title":"Carry","blocks":[{"items":[{"id":"3003","count":1},{"id":"3040"}]}]}"#;
        let outcome = parse_import(&db(), &rift(), set);
        assert_eq!(outcome, [3003, 3040]);
    }

    #[test]
    fn an_empty_box_recognizes_nothing() {
        for raw in ["", "  \n \t ", "nonsense"] {
            assert!(parse_import(&db(), &rift(), raw).is_empty(), "{raw:?}");
        }
    }

    #[test]
    fn a_pro_import_drops_unknown_items_and_consumables() {
        assert_eq!(
            pro_import_ids(&db(), &[3074, 220_007, 999_999, 3003]),
            [3074, 3003]
        );
    }
}
