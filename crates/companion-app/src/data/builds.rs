//! The saved builds and their companions in the storage: `builds_v2` (the
//! default build plus one container per champion), `skips_v1` (steps marked
//! done), `skillOrder_v1` (the saved skill order per champion) and
//! `flexTarget_v1` (the manual gold target). The functions port the
//! `LolData` helpers of ui/shared.js (`getBuilds`/`saveBuilds`, `getSkips`,
//! `setSkillOrder`, `getFlexTarget`/`setFlexTarget`); the favorites and the
//! skip writes are `companion_core::builds_model` and `live_board`.
//!
//! The documents stay `serde_json::Value`s on purpose: the JSON forms are a
//! byte-level contract with the old UI and the overlays, and fields this
//! layer does not know (`src`, `patch`, `fav`, ...) must survive a
//! read-modify-write untouched. `preserve_order` (enabled through
//! companion-core) keeps the key order of the stored document;
//! `companion_core::builds_model::js_ordered` restores the one reordering
//! `JSON.stringify` applies on top, integer-like keys (champion ids) first in
//! ascending order.

use companion_core::builds_model::js_ordered;
use companion_core::prefs::keys as PrefKeys;
use companion_core::prefs::PrefStore;
use companion_core::truthy;
use dioxus::prelude::ReadableExt;
use serde_json::{json, Map, Value};

use crate::data::{JsonRead, Peek, StoreAccess};
use crate::state::AppState;

fn items_or_empty(value: Option<&Value>) -> Value {
    match value {
        Some(value) if truthy(value) => value.clone(),
        _ => json!([]),
    }
}

/// `mkContainer` of `_migrateBuilds` and the shape `scopeContainer` creates:
/// one build and the active index.
fn container(name: &str, items: Option<&Value>, off: Option<&Value>) -> Value {
    json!({
        "builds": [{ "name": name, "items": items_or_empty(items), "off": items_or_empty(off) }],
        "active": 0,
    })
}

/// The older forms `_migrateBuilds` lifts while `builds_v2` is missing.
const BUILDS_V1: &str = "builds_v1";
const LEGACY_BUILD: &str = "build";

/// The stored text [`get_builds`] reads the document from. A reader that
/// parsed the document keeps it while the store still holds this text, so a
/// write of another key costs a string comparison instead of a parse.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BuildsSource([Option<String>; 3]);

impl BuildsSource {
    const KEYS: [&'static str; 3] = [PrefKeys::BUILDS_V2, BUILDS_V1, LEGACY_BUILD];

    pub(crate) fn of(store: &PrefStore) -> Self {
        Self(Self::KEYS.map(|key| store.get(key).map(str::to_owned)))
    }

    /// Whether `store` still holds the text this source was taken from.
    pub(crate) fn holds(&self, store: &PrefStore) -> bool {
        Self::KEYS
            .iter()
            .zip(&self.0)
            .all(|(key, text)| store.get(key) == text.as_deref())
    }
}

/// `_migrateBuilds`: the `builds_v1` form, or the oldest single-build form,
/// lifted into the v2 document. Nothing is written back — the caller saves
/// when the user changes something, like the JS.
fn migrate_builds(store: &mut impl JsonRead) -> Value {
    if let Some(v1) = store.read_json(BUILDS_V1).filter(truthy) {
        let mut per_champ = Map::new();
        if let Some(Value::Object(rows)) = v1.get("perChamp") {
            for (champion, items) in rows {
                let off = v1.get("offPerChamp").and_then(|off| off.get(champion));
                per_champ.insert(champion.clone(), container("Build 1", Some(items), off));
            }
        }
        return json!({
            "default": container("Standard", v1.get("default"), v1.get("offDefault")),
            "perChamp": js_ordered(per_champ),
        });
    }
    let legacy = store.read_json(LEGACY_BUILD).unwrap_or_else(|| json!([]));
    json!({
        "default": container("Standard", Some(&legacy), None),
        "perChamp": {},
    })
}

/// `getBuilds`: the v2 document when stored, else the migrated older form.
pub(crate) fn get_builds(store: &mut impl JsonRead) -> Value {
    match store.read_json(PrefKeys::BUILDS_V2).filter(truthy) {
        Some(builds) => builds,
        None => migrate_builds(store),
    }
}

/// `saveBuilds`.
pub(crate) fn save_builds(store: &mut StoreAccess<'_>, builds: &Value) {
    store.write_json(PrefKeys::BUILDS_V2, builds);
}

/// `getSkips`: the build steps marked as done for the running match.
pub(crate) fn skips(store: &mut impl JsonRead) -> Vec<Value> {
    match store.read_json(PrefKeys::SKIPS_V1) {
        Some(Value::Array(skips)) => skips,
        _ => Vec::new(),
    }
}

/// `setSkillOrder`: stores the entry for one champion, keeping the others.
pub(crate) fn set_skill_order(store: &mut StoreAccess<'_>, champion_id: i64, data: &Value) {
    if !truthy(data) {
        return;
    }
    let mut all = match store.read_json(PrefKeys::SKILL_ORDER_V1) {
        Some(Value::Object(all)) => all,
        _ => Map::new(),
    };
    all.insert(champion_id.to_string(), data.clone());
    store.write_json(PrefKeys::SKILL_ORDER_V1, &Value::Object(js_ordered(all)));
}

/// `getFlexTarget`: the manual gold target item id, when set.
pub(crate) fn flex_target(store: &mut impl JsonRead) -> Option<Value> {
    store.read_json(PrefKeys::FLEX_TARGET_V1)
}

/// `setFlexTarget`: `None` clears the target.
pub(crate) fn set_flex_target(store: &mut StoreAccess<'_>, id: Option<i64>) {
    match id {
        Some(id) => store.write_json(PrefKeys::FLEX_TARGET_V1, &json!(id)),
        None => store.remove_item(PrefKeys::FLEX_TARGET_V1),
    }
}

/// The builds document as reactive state: reads the store signal, so a save
/// here or a foreign `builds_v2` change re-renders every reader.
pub(crate) fn current(state: &AppState) -> Value {
    let prefs = state.prefs();
    let prefs = prefs.read();
    get_builds(&mut Peek(&prefs))
}

/// The skipped build steps as reactive state.
pub(crate) fn current_skips(state: &AppState) -> Vec<Value> {
    let prefs = state.prefs();
    let prefs = prefs.read();
    skips(&mut Peek(&prefs))
}

/// The manual gold target as reactive state.
pub(crate) fn current_flex_target(state: &AppState) -> Option<Value> {
    let prefs = state.prefs();
    let prefs = prefs.read();
    flex_target(&mut Peek(&prefs))
}

/// Applies one action to the stored document and saves it when it changed. A
/// refused action saves nothing.
pub(crate) fn dispatch(state: &AppState, action: companion_core::builds_model::BuildAction) {
    use companion_core::build::BuildData;
    // The old handlers call `renderManager()` after a build-level action
    // whether or not it changed the document.
    if action.redraws_manager() {
        let mut redraws = state.data.builds_redraws;
        redraws += 1;
    }
    state.with_store(|store| {
        let Ok(before) = serde_json::from_value::<BuildData>(get_builds(store)) else {
            return;
        };
        let after = companion_core::builds_model::apply(before.clone(), action);
        if after != before {
            if let Ok(value) = serde_json::to_value(&after) {
                save_builds(store, &value);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::store_with;
    use companion_core::prefs::WriteCommand;

    /// A write of another key keeps the parsed document: the reader holds
    /// only the three texts the document is read from, so it compares them
    /// instead of parsing again (a memo that wakes on every store write
    /// would otherwise re-parse on each favorite or overlay write).
    #[test]
    fn a_source_holds_while_its_text_is_untouched_by_other_writes() {
        let document = r#"{"default":{"builds":[],"active":0},"perChamp":{}}"#;
        let mut store = store_with(&[(PrefKeys::BUILDS_V2, document), (PrefKeys::MODE_V1, "rift")]);
        let source = BuildsSource::of(&store);
        assert!(source.holds(&store));

        store.set_item(PrefKeys::MODE_V1, "aram").expect("a write");
        assert!(source.holds(&store), "another key changed, not the text");

        store
            .set_item(
                PrefKeys::BUILDS_V2,
                r#"{"default":{"builds":[],"active":0}}"#,
            )
            .expect("a write");
        assert!(!source.holds(&store), "the document itself moved");

        let migrated = BuildsSource::of(&store);
        store
            .set_item(BUILDS_V1, r#"{"default":"[3074]"}"#)
            .expect("a write");
        assert!(
            !migrated.holds(&store),
            "the older forms count too: get_builds migrates from them"
        );
    }

    /// The writes as (key, Some(value) | None for a removal).
    fn writes(access: StoreAccess<'_>) -> Vec<(String, Option<String>)> {
        access
            .into_mutations()
            .into_iter()
            .map(|mutation| match mutation.write {
                WriteCommand::Set { key, value } => (key, Some(value)),
                WriteCommand::Remove { key } => (key, None),
            })
            .collect()
    }

    /// A document as the JS writes it: unknown fields (`src`, `patch`),
    /// non-ASCII text, a non-alphabetical key order and champion ids in the
    /// ascending order JSON.stringify gives integer-like keys.
    const BUILDS_V2: &str = concat!(
        r#"{"default":{"builds":[{"name":"Standard","items":[3074,3158],"off":[1]}],"active":0},"#,
        r#""perChamp":{"15":{"builds":[{"name":"Crit","items":[3031],"off":[],"src":"opgg","patch":"16.18","fav":true}],"active":0},"#,
        r#""131":{"builds":[{"name":"Mondschein \u00e4","items":[3157],"off":[]},{"name":"Build 2","items":[],"off":[]}],"active":1}}}"#
    );

    #[test]
    fn an_untouched_document_round_trips_byte_for_byte() {
        let doc = BUILDS_V2.replace(r"\u00e4", "\u{e4}");
        let mut store = store_with(&[("builds_v2", &doc)]);
        let mut access = StoreAccess::new(&mut store);
        let builds = get_builds(&mut access);
        save_builds(&mut access, &builds);
        assert!(
            writes(access).is_empty(),
            "reading and saving an unchanged document must reproduce the stored bytes"
        );
        // Unknown fields survive (the key order is the stored one).
        assert_eq!(builds["perChamp"]["15"]["builds"][0]["src"], "opgg");
    }

    #[test]
    fn missing_v2_migrates_from_v1() {
        let v1 = r#"{"default":["3074"],"offDefault":[0],"perChamp":{"131":[3157,3158]},"offPerChamp":{"131":[1]}}"#;
        let mut store = store_with(&[("builds_v1", v1)]);
        let builds = get_builds(&mut StoreAccess::new(&mut store));
        assert_eq!(
            builds,
            json!({
                "default": { "builds": [{ "name": "Standard", "items": ["3074"], "off": [0] }], "active": 0 },
                "perChamp": { "131": { "builds": [{ "name": "Build 1", "items": [3157, 3158], "off": [1] }], "active": 0 } },
            })
        );
        // The v1 path never writes: only a user change saves the v2 form.
        assert_eq!(store.get("builds_v2"), None);
    }

    #[test]
    fn the_oldest_single_build_form_migrates_too() {
        let mut store = store_with(&[("build", "[3074,3158]")]);
        assert_eq!(
            get_builds(&mut StoreAccess::new(&mut store)),
            json!({
                "default": { "builds": [{ "name": "Standard", "items": [3074, 3158], "off": [] }], "active": 0 },
                "perChamp": {},
            })
        );
        // Nothing stored at all: the empty default build.
        let mut store = store_with(&[]);
        assert_eq!(
            get_builds(&mut StoreAccess::new(&mut store))["default"]["builds"][0]["items"],
            json!([])
        );
    }

    #[test]
    fn a_falsy_stored_document_falls_through_to_the_migration() {
        // `if (v2) return v2`: a stored `0` or `false` is not a document.
        for raw in ["0", "false", r#""""#] {
            let mut store = store_with(&[("builds_v2", raw)]);
            let builds = get_builds(&mut StoreAccess::new(&mut store));
            assert_eq!(
                builds["default"]["builds"][0]["name"], "Standard",
                "raw {raw}"
            );
        }
    }

    #[test]
    fn a_non_array_skip_value_reads_as_no_skips() {
        let mut store = store_with(&[("skips_v1", r#"{"a":1}"#)]);
        assert!(skips(&mut StoreAccess::new(&mut store)).is_empty());
    }

    #[test]
    fn set_skill_order_is_keyed_by_champion_and_js_ordered() {
        let entry = json!({
            "order": ["Q", "W"],
            "priority": ["Q"],
            "context": { "mode": "RIFT", "modeVariant": null },
        });
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        set_skill_order(&mut access, 131, &entry);
        // A lower champion id is added later: JSON.stringify lists it first.
        set_skill_order(&mut access, 15, &json!({ "order": [] }));
        let written = writes(access);
        assert_eq!(
            written[1].1.as_deref(),
            Some(
                r#"{"15":{"order":[]},"131":{"order":["Q","W"],"priority":["Q"],"context":{"mode":"RIFT","modeVariant":null}}}"#
            )
        );
    }

    #[test]
    fn set_skill_order_ignores_missing_data() {
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        set_skill_order(&mut access, 1, &Value::Null);
        assert!(writes(access).is_empty());
    }

    #[test]
    fn keys_added_to_a_stored_map_land_in_the_order_json_stringify_writes() {
        // An entry for champion 7 joins {"200", "x"}: integer-like keys come
        // first and ascending, which the stored text must show.
        let mut store = store_with(&[("skillOrder_v1", r#"{"200":{"order":["Q"]},"x":{}}"#)]);
        let mut access = StoreAccess::new(&mut store);
        set_skill_order(&mut access, 7, &json!({ "order": ["W"] }));
        let written = writes(access);
        let text = written[0].1.as_deref().expect("a set");
        assert!(
            text.find(r#""7""#) < text.find(r#""200""#)
                && text.find(r#""200""#) < text.find(r#""x""#),
            "{text}"
        );
    }

    #[test]
    fn the_flex_target_stores_a_bare_number_and_clears_on_none() {
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        set_flex_target(&mut access, Some(3074));
        assert_eq!(flex_target(&mut access), Some(json!(3074)));
        set_flex_target(&mut access, None);
        assert_eq!(flex_target(&mut access), None);
        assert_eq!(
            writes(access),
            [
                ("flexTarget_v1".to_owned(), Some("3074".to_owned())),
                ("flexTarget_v1".to_owned(), None),
            ]
        );
    }
}
