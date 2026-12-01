//! Golden test for the next-buy model: every case in
//! `tests/golden/overlay_next_buy.json` (recorded by running the real
//! `render` of ui/overlay.js, the `global-key` handler of ui/main.js and the
//! readers of ui/shared.js and ui/i18n.js, see
//! `tools/oracle/cases/overlay_next_buy.mjs`) must be reproduced by
//! `companion_core::overlay::next_buy`.
//!
//! The item table of a case is the preview catalog, normalized and then
//! edited the way the case says, and it reaches the model through
//! `item_db_from_replies`, the same constructor the overlay process uses for
//! the host's replies.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::i18n::ui_lang;
use companion_core::item_status::next_check_ms;
use companion_core::items::ItemDb;
use companion_core::overlay::next_buy::{
    build_hotkeys, item_db_from_replies, locale_int, press_build_hotkey, CatalogStatus,
    NextBuyModel, Row, View,
};
use companion_core::prefs::{PrefStore, WriteCommand};
use serde_json::{json, Value};

const VERSION: &str = "16.18.1";

fn fixture() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/companion-core/tests/fixtures/items-preview-16.18.1.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("preview catalog exists"))
        .expect("preview catalog is JSON")
}

/// `{ path, set } | { path, delete: true }` on dotted paths, the edit list of
/// the oracle cases.
fn apply_edits(root: &mut Value, edits: &Value) {
    for edit in edits.as_array().into_iter().flatten() {
        let path = edit["path"].as_str().expect("edit path");
        let (parent_path, last) = path.rsplit_once('.').expect("a dotted edit path");
        let mut parent = &mut *root;
        for key in parent_path.split('.') {
            parent = &mut parent[key];
        }
        let map = parent.as_object_mut().expect("an object to edit");
        match edit.get("set") {
            Some(value) => {
                map.insert(last.to_owned(), value.clone());
            }
            None => {
                assert_eq!(edit["delete"], json!(true), "unknown edit {edit}");
                map.remove(last);
            }
        }
    }
}

fn catalog_of(spec: &Value) -> ItemDb {
    let fixture = fixture();
    let normalized = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        VERSION,
        "en_US",
    )
    .expect("the preview catalog normalizes");
    let mut items = serde_json::to_value(normalized.items()).expect("items serialize");
    apply_edits(&mut items, &spec["itemEdits"]);
    let meta = spec["champs"].as_object().map(|champs| {
        let champions: serde_json::Map<String, Value> = champs
            .iter()
            .map(|(id, slug)| (id.clone(), json!({ "slug": slug })))
            .collect();
        json!({ "champions": champions })
    });
    item_db_from_replies(&items, meta.as_ref()).expect("the edited table is a catalog")
}

/// The table the host serves when the optional evidence answered as the spec
/// says: the rows of the fixture, nothing (a 404, or a body without rows) or
/// one thin row. `evidence_doc` of the backend leaves the slot empty for a
/// 404 in the same way.
fn evidence_catalog_of(spec: &Value) -> ItemDb {
    let fixture = fixture();
    let mut evidence = fixture["evidence"].clone();
    evidence["plugin"] = match spec["plugin"].as_str().expect("plugin kind") {
        "full" => evidence["plugin"].clone(),
        "missing" | "empty" => json!([]),
        "thin" => json!([{ "id": 1001, "iconPath": "" }]),
        other => panic!("unknown evidence kind {other}"),
    };
    evidence["catalog"] = match spec["catalog"].as_str().expect("catalog kind") {
        "full" => evidence["catalog"].clone(),
        "missing" | "empty" => json!({}),
        "thin" => json!({ "Items/1001": { "itemID": 1001, "__type": "Other" } }),
        other => panic!("unknown evidence kind {other}"),
    };
    let normalized =
        ItemDb::from_data_dragon(&fixture["dataDragon"], Some(&evidence), VERSION, "en_US")
            .expect("the preview catalog normalizes");
    let items = serde_json::to_value(normalized.items()).expect("items serialize");
    item_db_from_replies(&items, None).expect("the table is a catalog")
}

fn prefs_of(spec: &Value) -> PrefStore {
    let store: BTreeMap<String, String> = spec["store"]
        .as_object()
        .map(|store| {
            store
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().expect("raw string").to_owned()))
                .collect()
        })
        .unwrap_or_default();
    PrefStore::with_snapshot("overlay", store)
}

fn row_json(row: &Row, component: bool, icon_mode: bool) -> Value {
    let first = match &row.icon_url {
        Some(url) => json!({ "icon": url, "name": row.name }),
        None => json!({ "name": row.name }),
    };
    json!({
        "comp": component,
        "iconMode": icon_mode,
        "ready": row.ready,
        "first": first,
        "percent": row.percent,
        "gold": row.gold_text,
    })
}

/// What the fake `#panel` of the oracle holds, from the Rust model.
fn panel_json(model: &NextBuyModel) -> Value {
    match &model.view {
        View::Hidden => json!({ "hidden": true, "rows": [] }),
        View::Note(text) => json!({ "hidden": false, "rows": [{ "note": text }] }),
        View::Rows { target, components } => {
            let rows: Vec<Value> = std::iter::once(row_json(target, false, model.icon_mode))
                .chain(
                    components
                        .iter()
                        .map(|row| row_json(row, true, model.icon_mode)),
                )
                .collect();
            json!({ "hidden": false, "rows": rows })
        }
    }
}

fn run(case: &GoldenCase) -> Value {
    assert_eq!(case.function, "Date.__nextBuyOracle", "case {}", case.id);
    let args = case.args.as_array().expect("args is a JSON array");
    let (op, spec) = (args[0].as_str().expect("op"), &args[1]);
    let mut prefs = prefs_of(spec);
    match op {
        "render" => {
            let db = catalog_of(spec);
            // The model is stateless; the JS renders every tick into the same
            // DOM, and the last tick is the recorded one.
            let live = spec["lives"].as_array().and_then(|lives| lives.last());
            panel_json(&NextBuyModel::build(live, Some(&db), &prefs))
        }
        "hotkey" => {
            let db = catalog_of(spec);
            // A release edge never reaches the handler's body.
            let writes = if spec["down"].as_bool().unwrap_or(true) {
                press_build_hotkey(
                    &mut prefs,
                    Some(&db),
                    Some(&spec["live"]),
                    spec["key"].as_str().expect("key"),
                )
            } else {
                Vec::new()
            };
            let writes: Vec<Value> = writes
                .iter()
                .map(|mutation| match &mutation.write {
                    WriteCommand::Set { key, value } => json!([key, value]),
                    WriteCommand::Remove { key } => json!([key, null]),
                })
                .collect();
            json!({
                "writes": writes,
                "flexTarget": prefs.get("flexTarget_v1"),
                "targetMode": prefs.get("targetMode_v1"),
            })
        }
        "buildHotkeys" => {
            let hotkeys = build_hotkeys(&prefs);
            json!({ "previous": hotkeys.previous, "next": hotkeys.next })
        }
        "itemStatus" => {
            let status = CatalogStatus::of_table(&evidence_catalog_of(spec));
            json!({
                "state": status.as_str(),
                "evidenceComplete": status == CatalogStatus::Ready,
                "needsEvidence": status.needs_evidence(),
                "nextCheckAfterMs": next_check_ms(status == CatalogStatus::Ready, 0),
            })
        }
        "lang" => json!(ui_lang(&prefs).code()),
        "localeInt" => json!(locale_int(
            spec["value"].as_i64().expect("value"),
            ui_lang(&prefs)
        )),
        other => panic!("unknown op {other}"),
    }
}

/// The part of a hotkey record the Rust side can reproduce: the JS also
/// reports the log lines and toasts of the dashboard, which have no
/// counterpart in the overlay.
fn comparable(case: &GoldenCase) -> Value {
    let mut expected = case.result.clone();
    if let Some(record) = expected.as_object_mut() {
        if case.args[0] == json!("hotkey") {
            record.remove("logged");
            record.remove("toasts");
        }
    }
    expected
}

#[test]
fn the_next_buy_model_reproduces_the_js_golden() {
    let cases = load_golden("overlay_next_buy");
    assert!(
        cases.len() >= 150,
        "the golden file records at least 150 cases, has {}",
        cases.len()
    );
    // Every divergence is named, not just the first.
    // The `itemLoad` scripts need the loader of the host and replay there:
    // crates/companion-backend/tests/item_freshness.rs runs each of them
    // through the real loader and `companion_core::item_status`.
    let diverging: Vec<&str> = cases
        .iter()
        .filter(|case| case.args[0] != json!("itemLoad"))
        .filter(|case| {
            let actual = run(case);
            let expected = comparable(case);
            std::panic::catch_unwind(|| assert_json_close(&actual, &expected)).is_err()
        })
        .map(|case| case.id.as_str())
        .collect();
    assert!(
        diverging.is_empty(),
        "cases diverge from the golden: {diverging:?}"
    );
}

/// Cases the port must keep; a dropped case fails here instead of silently
/// shrinking the golden file.
const REQUIRED_CASES: [&str; 17] = [
    "item-status-complete",
    "item-status-catalog-missing",
    "item-status-both-missing",
    "early",
    "gold-short",
    "full-build",
    "not-in-game",
    "fractional-gold-bar-rounds-up",
    "fractional-gold-half-percent",
    "note-no-build",
    "note-unknown-mode",
    "note-unverified-build",
    "champion-bound-target-matches",
    "champion-bound-target-other-champion",
    "language-regional-code-is-english",
    "language-de-big-numbers",
    "press-next",
];

#[test]
fn the_golden_file_keeps_the_named_cases() {
    let cases = load_golden("overlay_next_buy");
    for id in REQUIRED_CASES {
        assert!(
            cases.iter().any(|case| case.id == id),
            "golden file is missing {id}"
        );
    }
}
