//! The saved builds and their companions in the storage: `builds_v2` (the
//! default build plus one container per champion), `skips_v1` (steps marked
//! done), `skillOrder_v1` (the saved skill order per champion) and
//! `flexTarget_v1` (the manual gold target). The functions port the
//! `LolData` helpers of ui/shared.js (`getBuilds`/`saveBuilds`,
//! `scopeContainer`, the favorite helpers, `getSkips`/`addSkip`/`clearSkips`,
//! `getSkillOrder`/`setSkillOrder`, `getFlexTarget`/`setFlexTarget`).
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
use dioxus::prelude::ReadableExt;
use serde_json::{json, Map, Value};

use crate::data::{JsonRead, Peek, StoreAccess};
use crate::state::AppState;

/// Which container of `builds_v2` a call addresses (`scopeContainer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Default,
    Champ(i64),
}

/// JS truthiness of a parsed JSON value (`if (v2)`, `items || []`).
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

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
pub struct BuildsSource([Option<String>; 3]);

impl BuildsSource {
    const KEYS: [&'static str; 3] = [PrefKeys::BUILDS_V2, BUILDS_V1, LEGACY_BUILD];

    pub fn of(store: &PrefStore) -> Self {
        Self(Self::KEYS.map(|key| store.get(key).map(str::to_owned)))
    }

    /// Whether `store` still holds the text this source was taken from.
    pub fn holds(&self, store: &PrefStore) -> bool {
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
pub fn get_builds(store: &mut impl JsonRead) -> Value {
    match store.read_json(PrefKeys::BUILDS_V2).filter(truthy) {
        Some(builds) => builds,
        None => migrate_builds(store),
    }
}

/// `saveBuilds`.
pub fn save_builds(store: &mut StoreAccess<'_>, builds: &Value) {
    store.write_json(PrefKeys::BUILDS_V2, builds);
}

/// `scopeContainer`: the scope's container (`builds[]` + `active`), created
/// when a champion has none yet. `None` only for a document that lacks the
/// `default`/`perChamp` objects the JS would throw on.
pub fn scope_container(builds: &mut Value, scope: Scope) -> Option<&mut Value> {
    match scope {
        Scope::Default => builds.get_mut("default"),
        Scope::Champ(id) => {
            let per_champ = builds.get_mut("perChamp")?.as_object_mut()?;
            let key = id.to_string();
            if !per_champ.get(&key).is_some_and(truthy) {
                per_champ.insert(key.clone(), container("Build 1", None, None));
                *per_champ = js_ordered(std::mem::take(per_champ));
            }
            per_champ.get_mut(&key)
        }
    }
}

/// `getFavoriteBuild`: the index of the champion's favorite build (at most
/// one build per champion carries the flag).
pub fn favorite_index(builds: &Value, champion_id: i64) -> Option<usize> {
    let container = builds
        .get("perChamp")?
        .get(champion_id.to_string())
        .filter(|container| truthy(container))?;
    container
        .get("builds")?
        .as_array()?
        .iter()
        .position(|build| build.get("fav").is_some_and(truthy))
}

/// `setFavorite`: the build at `index` becomes the exclusive favorite and the
/// active one; `None` clears the favorite of the champion.
pub fn set_favorite(store: &mut StoreAccess<'_>, champion_id: i64, index: Option<usize>) {
    let mut builds = get_builds(store);
    if let Some(container) = scope_container(&mut builds, Scope::Champ(champion_id)) {
        if let Some(list) = container.get_mut("builds").and_then(Value::as_array_mut) {
            for (position, build) in list.iter_mut().enumerate() {
                if let Some(build) = build.as_object_mut() {
                    build.insert("fav".to_owned(), Value::Bool(Some(position) == index));
                }
            }
        }
        if let (Some(index), Some(container)) = (index, container.as_object_mut()) {
            container.insert("active".to_owned(), json!(index));
        }
    }
    save_builds(store, &builds);
}

/// `toggleFavorite`: clears the favorite when `index` already is it.
pub fn toggle_favorite(store: &mut StoreAccess<'_>, champion_id: i64, index: usize) {
    let current = favorite_index(&get_builds(store), champion_id);
    set_favorite(
        store,
        champion_id,
        if current == Some(index) {
            None
        } else {
            Some(index)
        },
    );
}

/// `getSkips`: the build steps marked as done for the running match.
pub fn skips(store: &mut impl JsonRead) -> Vec<Value> {
    match store.read_json(PrefKeys::SKIPS_V1) {
        Some(Value::Array(skips)) => skips,
        _ => Vec::new(),
    }
}

/// `addSkip`.
pub fn add_skip(store: &mut StoreAccess<'_>, id: i64) {
    let mut all = skips(store);
    all.push(json!(id));
    store.write_json(PrefKeys::SKIPS_V1, &Value::Array(all));
}

/// `clearSkips`.
pub fn clear_skips(store: &mut StoreAccess<'_>) {
    store.remove_item(PrefKeys::SKIPS_V1);
}

/// The mode context a saved skill order belongs to: the entry only applies
/// while `mode` and `modeVariant` match (`getSkillOrder`'s `context`).
/// `None` fields are absent keys — JS `undefined`, which differs from a
/// stored `null`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillContext<'a> {
    pub mode: Option<&'a Value>,
    pub mode_variant: Option<&'a Value>,
}

/// `getSkillOrder`: the saved entry of a champion, filtered by the context
/// when one is given.
pub fn skill_order(
    store: &mut impl JsonRead,
    champion_id: Option<i64>,
    context: Option<SkillContext<'_>>,
) -> Option<Value> {
    let champion_id = champion_id?;
    let all = store.read_json(PrefKeys::SKILL_ORDER_V1)?;
    let entry = all
        .get(champion_id.to_string())
        .filter(|entry| truthy(entry))?;
    if let Some(context) = context {
        let saved = entry.get("context");
        let saved_mode = saved.and_then(|saved| saved.get("mode"));
        let saved_variant = saved.and_then(|saved| saved.get("modeVariant"));
        if saved_mode != context.mode || saved_variant != context.mode_variant {
            return None;
        }
    }
    Some(entry.clone())
}

/// `setSkillOrder`: stores the entry for one champion, keeping the others.
pub fn set_skill_order(
    store: &mut StoreAccess<'_>,
    champion_id: Option<i64>,
    data: Option<&Value>,
) {
    let (Some(champion_id), Some(data)) = (champion_id, data.filter(|data| truthy(data))) else {
        return;
    };
    let mut all = match store.read_json(PrefKeys::SKILL_ORDER_V1) {
        Some(Value::Object(all)) => all,
        _ => Map::new(),
    };
    all.insert(champion_id.to_string(), data.clone());
    store.write_json(PrefKeys::SKILL_ORDER_V1, &Value::Object(js_ordered(all)));
}

/// `getFlexTarget`: the manual gold target item id, when set.
pub fn flex_target(store: &mut impl JsonRead) -> Option<Value> {
    store.read_json(PrefKeys::FLEX_TARGET_V1)
}

/// `setFlexTarget`: `None` clears the target.
pub fn set_flex_target(store: &mut StoreAccess<'_>, id: Option<i64>) {
    match id {
        Some(id) => store.write_json(PrefKeys::FLEX_TARGET_V1, &json!(id)),
        None => store.remove_item(PrefKeys::FLEX_TARGET_V1),
    }
}

/// The builds document as reactive state: reads the store signal, so a save
/// here or a foreign `builds_v2` change re-renders every reader.
pub fn current(state: &AppState) -> Value {
    let prefs = state.prefs();
    let prefs = prefs.read();
    get_builds(&mut Peek(&prefs))
}

/// The skipped build steps as reactive state.
pub fn current_skips(state: &AppState) -> Vec<Value> {
    let prefs = state.prefs();
    let prefs = prefs.read();
    skips(&mut Peek(&prefs))
}

/// The manual gold target as reactive state.
pub fn current_flex_target(state: &AppState) -> Option<Value> {
    let prefs = state.prefs();
    let prefs = prefs.read();
    flex_target(&mut Peek(&prefs))
}

/// Applies one action to the stored document and saves it when it changed. A
/// refused action saves nothing.
pub fn dispatch(state: &AppState, action: companion_core::builds_model::BuildAction) {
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

/// `saveBuilds` through the app state's storage.
pub fn save(state: &AppState, builds: &Value) {
    state.with_store(|store| save_builds(store, builds));
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::prefs::{PrefStore, WriteCommand};

    fn store_with(entries: &[(&str, &str)]) -> PrefStore {
        PrefStore::with_snapshot("main", entries.iter().map(|(key, value)| (*key, *value)))
    }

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
    fn a_new_champion_container_lands_in_js_key_order() {
        // Champion 7 is added after 15 and 131; JSON.stringify would list
        // the integer-like keys ascending: 7, 15, 131.
        let doc = BUILDS_V2.replace(r"\u00e4", "\u{e4}");
        let mut store = store_with(&[("builds_v2", &doc)]);
        let mut access = StoreAccess::new(&mut store);
        let mut builds = get_builds(&mut access);
        assert!(scope_container(&mut builds, Scope::Champ(7)).is_some());
        save_builds(&mut access, &builds);
        let written = writes(access).remove(0).1.expect("a set");
        let at = |needle: &str| written.find(needle).expect("key present");
        assert!(
            at(r#""7":{"#) < at(r#""15":{"#) && at(r#""15":{"#) < at(r#""131":{"#),
            "integer-like keys list ascending: {written}"
        );
        assert!(
            written
                .contains(r#""7":{"builds":[{"name":"Build 1","items":[],"off":[]}],"active":0}"#),
            "the created container has the scopeContainer shape: {written}"
        );
    }

    #[test]
    fn the_default_scope_is_the_default_container() {
        let mut builds = json!({ "default": { "builds": [], "active": 0 }, "perChamp": {} });
        assert_eq!(
            scope_container(&mut builds, Scope::Default),
            Some(&mut json!({ "builds": [], "active": 0 }))
        );
        let mut broken = json!({});
        assert!(scope_container(&mut broken, Scope::Champ(1)).is_none());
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
    fn favorites_are_exclusive_and_activate_the_build() {
        let mut store = store_with(&[("builds_v2", BUILDS_V2)]);
        let mut access = StoreAccess::new(&mut store);
        set_favorite(&mut access, 131, Some(1));
        let saved = writes(access).remove(0).1.expect("a set");
        let builds: Value = serde_json::from_str(&saved).expect("valid JSON");
        let container = &builds["perChamp"]["131"];
        assert_eq!(container["active"], 1);
        // Every build carries the flag after setFavorite (b.fav = i === index).
        assert_eq!(container["builds"][0]["fav"], false);
        assert_eq!(container["builds"][1]["fav"], true);
        assert_eq!(favorite_index(&builds, 131), Some(1));
        // The other champion is untouched.
        assert_eq!(builds["perChamp"]["15"]["builds"][0]["fav"], true);
    }

    #[test]
    fn toggling_the_favorite_twice_clears_it_and_keeps_active() {
        let mut store = store_with(&[("builds_v2", BUILDS_V2)]);
        let mut access = StoreAccess::new(&mut store);
        toggle_favorite(&mut access, 131, 0);
        toggle_favorite(&mut access, 131, 0);
        let _ = writes(access);
        let builds = get_builds(&mut StoreAccess::new(&mut store));
        assert_eq!(favorite_index(&builds, 131), None);
        // `setFavorite(..., -1)` leaves `active` where the first toggle put it.
        assert_eq!(builds["perChamp"]["131"]["active"], 0);
        assert_eq!(builds["perChamp"]["131"]["builds"][0]["fav"], false);
    }

    #[test]
    fn a_favorite_for_a_new_champion_creates_its_container() {
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        set_favorite(&mut access, 222, Some(0));
        let _ = writes(access);
        let builds = get_builds(&mut StoreAccess::new(&mut store));
        assert_eq!(
            builds["perChamp"]["222"],
            json!({ "builds": [{ "name": "Build 1", "items": [], "off": [], "fav": true }], "active": 0 })
        );
    }

    #[test]
    fn skips_append_and_clear_in_the_stored_form() {
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        add_skip(&mut access, 1001);
        add_skip(&mut access, 3006);
        clear_skips(&mut access);
        assert_eq!(
            writes(access),
            [
                ("skips_v1".to_owned(), Some("[1001]".to_owned())),
                ("skips_v1".to_owned(), Some("[1001,3006]".to_owned())),
                ("skips_v1".to_owned(), None),
            ]
        );
        assert_eq!(store.get("skips_v1"), None);
        // A non-array value reads as no skips.
        let mut store = store_with(&[("skips_v1", r#"{"a":1}"#)]);
        assert!(skips(&mut StoreAccess::new(&mut store)).is_empty());
    }

    #[test]
    fn skill_order_is_keyed_by_champion_and_filtered_by_context() {
        let entry = json!({
            "order": ["Q", "W"],
            "priority": ["Q"],
            "context": { "mode": "RIFT", "modeVariant": null },
        });
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        set_skill_order(&mut access, Some(131), Some(&entry));
        // A lower champion id is added later: JSON.stringify lists it first.
        set_skill_order(&mut access, Some(15), Some(&json!({ "order": [] })));
        let written = writes(access);
        assert_eq!(
            written[1].1.as_deref(),
            Some(
                r#"{"15":{"order":[]},"131":{"order":["Q","W"],"priority":["Q"],"context":{"mode":"RIFT","modeVariant":null}}}"#
            )
        );

        let mut access = StoreAccess::new(&mut store);
        let rift = json!("RIFT");
        let null = Value::Null;
        // No context: the entry as saved.
        assert_eq!(
            skill_order(&mut access, Some(131), None),
            Some(entry.clone())
        );
        // Matching context (the stored `modeVariant: null` equals null, not
        // undefined).
        let same = SkillContext {
            mode: Some(&rift),
            mode_variant: Some(&null),
        };
        assert_eq!(skill_order(&mut access, Some(131), Some(same)), Some(entry));
        let undefined_variant = SkillContext {
            mode: Some(&rift),
            mode_variant: None,
        };
        assert_eq!(
            skill_order(&mut access, Some(131), Some(undefined_variant)),
            None,
            "null !== undefined"
        );
        let other_mode = json!("ARAM");
        let other = SkillContext {
            mode: Some(&other_mode),
            mode_variant: Some(&null),
        };
        assert_eq!(skill_order(&mut access, Some(131), Some(other)), None);
        assert_eq!(skill_order(&mut access, None, None), None);
        assert_eq!(skill_order(&mut access, Some(999), None), None);
    }

    #[test]
    fn set_skill_order_ignores_a_missing_champion_or_data() {
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        set_skill_order(&mut access, None, Some(&json!({ "order": [] })));
        set_skill_order(&mut access, Some(1), None);
        set_skill_order(&mut access, Some(1), Some(&Value::Null));
        assert!(writes(access).is_empty());
    }

    #[test]
    fn keys_added_to_a_stored_map_land_in_the_order_json_stringify_writes() {
        // A container for champion 7 joins {"200", "tag"}: integer-like keys
        // come first and ascending, which the stored text must show.
        let mut doc = json!({
            "default": container("Standard", None, None),
            "perChamp": { "200": container("Build 1", None, None), "tag": {} },
        });
        scope_container(&mut doc, Scope::Champ(7)).expect("the container is created");
        let keys: Vec<&str> = doc["perChamp"]
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["7", "200", "tag"]);

        let mut store = store_with(&[("skillOrder_v1", r#"{"200":{"order":["Q"]},"x":{}}"#)]);
        let mut access = StoreAccess::new(&mut store);
        set_skill_order(&mut access, Some(7), Some(&json!({ "order": ["W"] })));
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
