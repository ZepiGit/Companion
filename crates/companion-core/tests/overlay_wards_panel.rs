//! Golden test for the control ward panel model: every case in
//! `tests/golden/overlay_wards_panel.json` (recorded by running the real
//! `WardCounter.update` and `render` of ui/ward-counter.js, `renderWards` of
//! ui/overlay.js, dom.js, shared.js and i18n.js, see
//! `tools/oracle/cases/overlay_wards_panel.mjs`) must be reproduced by
//! `companion_core::overlay::wards`.
//!
//! The item table of a case is the preview catalog, normalized and then
//! edited the way the case says, and it reaches the model through
//! `item_db_from_replies`, the constructor the overlay process uses for the
//! host's replies.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::i18n::ui_lang;
use companion_core::items::{Item, ItemDb};
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::overlay::wards::{self, Cell, WardState, WardTick, WardsModel};
use companion_core::prefs::PrefStore;
use serde_json::{json, Value};

const VERSION: &str = "16.18.1";

fn fixture() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../ui/tests/fixtures/items-preview-16.18.1.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("preview catalog exists"))
        .expect("preview catalog is JSON")
}

/// `{ path, set } | { path, delete: true } | { path, copy }` on dotted paths,
/// the edit list of the oracle cases. `copy` names a sibling of the last path
/// segment and puts a deep copy of it there.
fn apply_edits(root: &mut Value, edits: &Value) {
    for edit in edits.as_array().into_iter().flatten() {
        let path = edit["path"].as_str().expect("edit path");
        let mut keys: Vec<&str> = path.split('.').collect();
        let last = keys.pop().expect("a path");
        let mut parent = &mut *root;
        for key in keys {
            parent = &mut parent[key];
        }
        let map = parent.as_object_mut().expect("an object to edit");
        if let Some(value) = edit.get("set") {
            map.insert(last.to_owned(), value.clone());
        } else if let Some(sibling) = edit.get("copy").and_then(Value::as_str) {
            let copy = map[sibling].clone();
            map.insert(last.to_owned(), copy);
        } else {
            assert_eq!(edit["delete"], json!(true), "unknown edit {edit}");
            map.remove(last);
        }
    }
}

/// The table a case loads: the normalized preview catalog with the edits
/// applied, the champion table of `champs`, and the patch the kind says.
fn catalog_of(spec: &Value) -> Option<ItemDb> {
    let kind = spec["catalog"].as_str().unwrap_or("full");
    if kind == "none" {
        return None;
    }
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
    let db = item_db_from_replies(&items, meta.as_ref()).expect("the table is a catalog");
    if kind == "no-version" {
        // The same tables before any patch is known.
        let items: BTreeMap<i64, Item> = db.items().clone();
        let slugs = meta
            .as_ref()
            .and_then(|meta| meta["champions"].as_object())
            .map(|champions| {
                champions
                    .iter()
                    .map(|(id, champion)| {
                        (
                            id.parse().expect("a champion id"),
                            champion["slug"].as_str().expect("a slug").to_owned(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        return Some(ItemDb::from_parts(items, BTreeMap::new()).with_champion_slugs(slugs));
    }
    Some(db)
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

/// What the fake `#wards` of the oracle holds, from the Rust model.
fn panel_json(model: Option<&WardsModel>) -> Value {
    let Some(model) = model else {
        return json!({ "hidden": true });
    };
    let rows: Vec<Value> = model
        .rows
        .iter()
        .map(|row| {
            let (kind, text, icon, count) = match &row.cell {
                Cell::Untrackable => ("untrackable", "\u{2014}".to_owned(), None, None),
                Cell::Unknown => ("unknown", "\u{2014}".to_owned(), None, None),
                Cell::Empty => ("used", String::new(), None, None),
                Cell::Used { count, icon_url } => (
                    "used",
                    count.to_string(),
                    icon_url.clone(),
                    Some(count.to_string()),
                ),
            };
            json!({
                "key": row.key,
                "portrait": row.portrait_url,
                "cell": kind,
                "text": text,
                "icon": icon,
                "count": count,
                "label": row.label,
                "title": row.label,
            })
        })
        .collect();
    json!({
        "hidden": false,
        "title": model.title,
        "hint": model.hint,
        "limitations": model.limitations,
        "ariaDescription": model.limitations,
        "rows": rows,
    })
}

fn run(case: &GoldenCase) -> Value {
    assert_eq!(case.function, "Date.__wardPanelOracle", "case {}", case.id);
    let spec = &case.args.as_array().expect("args is a JSON array")[0];
    let lives = spec["lives"].as_array().expect("lives");
    // The store folds every tick when it arrives; the panel reads the last.
    let mut state = WardState::default();
    for live in lives {
        let tick: WardTick = serde_json::from_value(live.clone()).unwrap_or_default();
        state = wards::update(state, &tick);
    }
    let db = catalog_of(spec);
    let lang = ui_lang(&prefs_of(spec));
    // A tick that is not there (`undefined` in the JS, dropped by the JSON
    // round trip of the case) reads as no live payload.
    let last = lives.last().filter(|live| !live.is_null());
    let model = WardsModel::build(&state, last, lang, db.as_ref());
    panel_json(model.as_ref())
}

#[test]
fn the_ward_panel_model_reproduces_the_js_golden() {
    let cases = load_golden("overlay_wards_panel");
    assert!(
        cases.len() >= 60,
        "the golden file records at least 60 cases, has {}",
        cases.len()
    );
    // Every divergence is named, not just the first.
    let diverging: Vec<&str> = cases
        .iter()
        .filter(|case| {
            let actual = run(case);
            std::panic::catch_unwind(|| assert_json_close(&actual, &case.result)).is_err()
        })
        .map(|case| case.id.as_str())
        .collect();
    assert!(
        diverging.is_empty(),
        "cases diverge from the golden: {diverging:?}"
    );
}

#[test]
fn the_control_ward_icon_takes_the_first_patch_the_table_knows() {
    // ui/shared.js:429 — the patch of the item itself, else the installed item
    // patch, else the latest one. The preview table has no control ward and
    // both patches are one value there, so the order is pinned here.
    let ward = "https://ddragon.leagueoflegends.com/cdn";
    let table = || ItemDb::from_parts(BTreeMap::new(), BTreeMap::new());
    let both = table().with_versions(Some("16.18.1".into()), Some("16.17.1".into()));
    assert_eq!(
        both.item_icon_url(2055).as_deref(),
        Some(format!("{ward}/16.17.1/img/item/2055.png").as_str()),
        "the installed item patch comes before the latest one"
    );
    let latest = table().with_versions(Some("16.18.1".into()), None);
    assert_eq!(
        latest.item_icon_url(2055).as_deref(),
        Some(format!("{ward}/16.18.1/img/item/2055.png").as_str())
    );
    let empty = table().with_versions(Some("16.18.1".into()), Some(String::new()));
    assert_eq!(
        empty.item_icon_url(2055).as_deref(),
        Some(format!("{ward}/16.18.1/img/item/2055.png").as_str()),
        "an empty patch reads as unknown"
    );
    assert_eq!(table().item_icon_url(2055), None, "no patch, no address");
    assert_eq!(both.item_icon_url(0), None);
    assert_eq!(both.item_icon_url(-1), None);
}

#[test]
fn a_champion_portrait_needs_the_slug_and_the_latest_patch() {
    // Only an exact slug of the table resolves, at the latest patch: the
    // installed item patch is no champion patch.
    let slugs = BTreeMap::from([(103, "Ahri".to_owned())]);
    let table = ItemDb::from_parts(BTreeMap::new(), BTreeMap::new())
        .with_versions(Some("16.18.1".into()), Some("16.17.1".into()))
        .with_champion_slugs(slugs.clone());
    assert_eq!(
        table.champion_icon_url("Ahri").as_deref(),
        Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Ahri.png")
    );
    assert_eq!(table.champion_icon_url("ahri"), None);
    assert_eq!(table.champion_icon_url(""), None);
    let no_patch = ItemDb::from_parts(BTreeMap::new(), BTreeMap::new())
        .with_versions(None, Some("16.17.1".into()))
        .with_champion_slugs(slugs);
    assert_eq!(no_patch.champion_icon_url("Ahri"), None);
}

/// Cases the port must keep; a dropped case fails here instead of silently
/// shrinking the golden file.
const REQUIRED_CASES: [&str; 14] = [
    "hidden-without-a-tick",
    "hidden-outside-a-game",
    "hidden-empty-roster",
    "baseline-is-an-empty-field",
    "one-used",
    "support-item-is-a-dash",
    "unknown-inventory-keeps-nothing-visible",
    "new-session-starts-empty",
    "new-session-with-a-broken-roster-is-hidden",
    "portrait-exact-slug",
    "portrait-name-is-not-a-slug",
    "nothing-loaded",
    "control-ward-in-the-table-keeps-its-patch",
    "language-de-field",
];

#[test]
fn the_golden_file_keeps_the_named_cases() {
    let cases = load_golden("overlay_wards_panel");
    for id in REQUIRED_CASES {
        assert!(
            cases.iter().any(|case| case.id == id),
            "golden file is missing {id}"
        );
    }
}
