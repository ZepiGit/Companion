//! The browse context a recommendation is asked for and answered in
//! (`browseDataContext`, `dataContextKey`, `recommendationMatches`) and the
//! item check every section passes before it shows (`compatibleRecommendation`).

use serde_json::{json, Map, Value};

use crate::items::{ItemContext, ItemDb, ItemMode, Purpose};
use crate::shell::Mode;

pub use crate::builds_model::{
    recommendation_matches, recommendation_mode, QuickPickContext as BrowseContext,
};

/// `browseDataContext(championId)`: the champion, the mode chip, the lane tab
/// (`recPos`), the stored region and rank, and the asset version of the
/// loaded catalog (`LolData.itemVersion || LolData.version`).
pub fn browse_context(
    champion: Option<i64>,
    mode: Mode,
    rec_pos: &str,
    region: &str,
    tier: &str,
    asset_version: Option<&str>,
) -> BrowseContext {
    BrowseContext::browse(
        champion,
        mode.as_str(),
        rec_pos,
        region,
        tier,
        asset_version.filter(|version| !version.is_empty()),
    )
}

/// The item context of `{ ...context, assetVersion }`: a browse context names
/// one of the four modes, so its map is not pinned and no variant is set.
pub fn item_context(context: &BrowseContext) -> ItemContext {
    let mode = match context.mode.as_str() {
        "RIFT" => ItemMode::Rift,
        "ARAM" => ItemMode::Aram,
        "MAYHEM" => ItemMode::Mayhem,
        "ARENA" => ItemMode::Arena,
        _ => ItemMode::Unknown,
    };
    ItemContext {
        mode,
        map_id: None,
        asset_version: context.asset_version.clone(),
        mode_variant: None,
        champion_id: context.champion_id,
    }
}

const ROW_SECTIONS: [&str; 4] = ["core", "starter", "boots", "prism"];

/// `compatibleRecommendation`: every item row whose items are not all legal
/// recommendations here drops out, a section that lost all its rows is marked
/// `unavailable` with the reason `item-context-unverified`, and Arena rows
/// lose their win rate (`winRate: null`). The late items and the item tiers
/// keep their legal entries.
pub fn compatible_recommendation(rec: &Value, context: &BrowseContext, db: &ItemDb) -> Value {
    compatible_recommendation_in(rec, &item_context(context), context.mode == "ARENA", db)
}

/// `compatibleRecommendation` under explicit item rules: the running match
/// pins its map and variant, a browse context does not. `arena` drops the
/// win rates of the kept rows.
pub fn compatible_recommendation_in(
    rec: &Value,
    items: &ItemContext,
    arena: bool,
    db: &ItemDb,
) -> Value {
    let items = items.clone();
    let legal = |id: &Value| {
        id.as_i64()
            .is_some_and(|id| db.item_allowed(id, &items, Purpose::Recommendation))
    };
    let mut result: Map<String, Value> = rec.as_object().cloned().unwrap_or_default();
    let mut sections: Map<String, Value> = rec
        .get("sections")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for section in ROW_SECTIONS {
        let rows: Vec<Value> = rec
            .get(section)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let kept: Vec<Value> = rows
            .iter()
            .filter(|row| {
                row.get("ids")
                    .and_then(Value::as_array)
                    .is_some_and(|ids| !ids.is_empty() && ids.iter().all(&legal))
            })
            .map(|row| {
                let mut row = row.clone();
                if arena {
                    if let Some(object) = row.as_object_mut() {
                        object.insert("winRate".to_owned(), Value::Null);
                    }
                }
                row
            })
            .collect();
        if !rows.is_empty() && kept.is_empty() {
            sections.insert(
                section.to_owned(),
                json!({ "status": "unavailable", "reason": "item-context-unverified" }),
            );
        }
        result.insert(section.to_owned(), Value::Array(kept));
    }
    result.insert("sections".to_owned(), Value::Object(sections));
    let late: Vec<Value> = rec
        .get("late")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|id| legal(id))
        .cloned()
        .collect();
    result.insert("late".to_owned(), Value::Array(late));
    let tiers: Vec<Value> = rec
        .get("itemRecommendations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|row| row.get("id").is_some_and(legal))
        .cloned()
        .collect();
    result.insert("itemRecommendations".to_owned(), Value::Array(tiers));
    Value::Object(result)
}
