//! "Save as build" (`adoptBuild`): the first starter set, the chosen core, the
//! first boots and up to three late items become a named build of the
//! champion, without consumables and without what is no legal recommendation
//! in the recommendation's own context.

use serde_json::{Map, Value};

use super::context::recommendation_mode;
use super::js::{js_text, truthy};
use crate::builds_model::{neutral_source_key, BuildAction};
use crate::i18n::{t, Lang};
use crate::items::{ItemContext, ItemDb, Purpose};

/// The write "Save as build" makes, and what the page says about it.
#[derive(Debug, Clone, PartialEq)]
pub struct AdoptOutcome {
    pub action: BuildAction,
    pub champion: i64,
    pub name: String,
    pub count: usize,
}

impl AdoptOutcome {
    /// The old UI's log line.
    pub fn log_line(&self) -> String {
        format!(
            "Build \"{}\" \u{fc}bernommen ({} Items).",
            self.name, self.count
        )
    }
}

fn ids_of(row: Option<&Value>) -> Vec<Value> {
    row.and_then(|row| row.get("ids"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn first_row<'a>(rec: &'a Value, key: &str) -> Option<&'a Value> {
    rec.get(key)
        .and_then(Value::as_array)
        .and_then(|rows| rows.first())
}

/// `adoptBuild(rec, core)`. `None` when the champion is not in the catalog or
/// no item is left (the old UI then does nothing).
pub fn adopt_build(
    rec: &Value,
    core: &Value,
    db: &ItemDb,
    known_champion: impl Fn(i64) -> bool,
    asset_version: Option<&str>,
    lang: Lang,
) -> Option<AdoptOutcome> {
    let id_value = rec
        .get("championId")
        .filter(|id| !id.is_null())
        .or_else(|| {
            rec.get("context")
                .and_then(|context| context.get("championId"))
        })?;
    let champion = id_value
        .as_i64()
        .or_else(|| id_value.as_str().and_then(|text| text.trim().parse().ok()))?;
    if !known_champion(champion) {
        return None;
    }
    // `{ ...rec.context, championId, mode, assetVersion }`.
    let mut context: Map<String, Value> = rec
        .get("context")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    context.insert("championId".to_owned(), Value::from(champion));
    context.insert("mode".to_owned(), Value::String(recommendation_mode(rec)));
    context.insert(
        "assetVersion".to_owned(),
        asset_version.map_or(Value::Null, |version| Value::String(version.to_owned())),
    );
    let items = ItemContext::from_json(&Value::Object(context));

    let mut ids: Vec<Value> = ids_of(first_row(rec, "starter"));
    ids.extend(ids_of(Some(core)));
    for id in ids_of(first_row(rec, "boots")) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let late: Vec<Value> = rec
        .get("late")
        .and_then(Value::as_array)
        .map(|late| late.iter().take(3).cloned().collect())
        .unwrap_or_default();
    for id in late {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let clean: Vec<i64> = ids
        .iter()
        .filter_map(Value::as_i64)
        .filter(|id| {
            db.item_allowed(*id, &items, Purpose::Recommendation)
                && !db.item(*id).is_some_and(|item| item.consumable)
        })
        .collect();
    if clean.is_empty() {
        return None;
    }
    let provider = rec.get("provider");
    let label = t(neutral_source_key(provider.and_then(Value::as_str)), lang);
    let position = rec
        .get("position")
        .map_or_else(|| "undefined".to_owned(), js_text);
    let name = format!("{label} {position}");
    let patch = rec.get("patch").filter(|patch| truthy(patch)).map(js_text);
    Some(AdoptOutcome {
        count: clean.len(),
        action: BuildAction::Adopt {
            champion,
            name: name.clone(),
            ids: clean,
            src: provider.cloned(),
            patch,
        },
        champion,
        name,
    })
}
