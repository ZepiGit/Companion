//! Golden test for the item value panel view: every case in
//! `tests/golden/overlay_item_diff_view.json` (recorded by running
//! `renderItemValue` of ui/overlay.js with the real `ItemDiff` of
//! ui/item-diff.js, `shared.js`, `i18n.js` and `dom.js` in a jsdom window, see
//! `tools/oracle/cases/overlay_item_diff_view.mjs`) must be reproduced by
//! `companion_core::overlay::item_diff::view`.
//!
//! The item table of a case is the preview catalog, normalized and then
//! edited the way the case says, and it reaches the view through
//! `item_db_from_replies`, the same constructor the overlay process uses for
//! the host's replies.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::i18n::{t as tr, Lang};
use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::{
    whole, AssetVersions, DeltaKind, ItemDiffView, PlayerView, Side, SlotState, SlotView, TeamView,
};
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::overlay::skills::ChampionTable;
use companion_core::prefs::PrefStore;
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

/// The table the host serves for the case, `None` before the first load.
fn catalog_of(spec: &Value) -> Option<ItemDb> {
    if spec["noItems"] == json!(true) || spec["noItemTable"] == json!(true) {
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
    Some(
        item_db_from_replies(&items, champion_meta_of(spec).as_ref())
            .expect("the edited table is a catalog"),
    )
}

/// The `get_static_meta` reply the case's `LolData.champs` stands for.
fn champion_meta_of(spec: &Value) -> Option<Value> {
    spec["champs"].as_object().map(|champs| {
        let champions: serde_json::Map<String, Value> = champs
            .iter()
            .map(|(id, slug)| (id.clone(), json!({ "slug": slug })))
            .collect();
        json!({ "champions": champions })
    })
}

/// The champion table the shell holds for the case: loaded apart from the item
/// table, so a case without items can still have one (`LolData.champs` is set
/// by `loadMeta`, not by `load`).
fn champions_of(spec: &Value) -> Option<ChampionTable> {
    ChampionTable::from_meta(&champion_meta_of(spec)?)
}

/// The three patches `LolData` holds for the case, handed to the view as the
/// shell hands them: independent of the table. The preview catalog sets the
/// latest and the item patch to its own and leaves the champion patch unset; a
/// case can set all three apart, or have no patch at all (`noItems`).
fn versions_of(spec: &Value) -> AssetVersions {
    if spec["noItems"] == json!(true) {
        return AssetVersions::default();
    }
    let Some(versions) = spec.get("versions") else {
        return AssetVersions {
            item_version: Some(VERSION.to_owned()),
            version: Some(VERSION.to_owned()),
            meta_version: None,
        };
    };
    let patch = |key: &str| versions[key].as_str().map(str::to_owned);
    AssetVersions {
        item_version: patch("itemVersion"),
        version: patch("version"),
        meta_version: patch("metaVersion"),
    }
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

fn team_json(team: &TeamView) -> Value {
    json!({
        "sum": team.sum,
        "sumTitle": team.sum_title,
        "label": team.label,
        "incomplete": team.incomplete,
    })
}

fn slot_json(slot: &SlotView) -> Value {
    let (filled, unknown, icon, alt, count) = match &slot.state {
        SlotState::Filled { icon_url, count } => (
            true,
            false,
            json!(icon_url),
            json!(slot.title),
            json!(count),
        ),
        SlotState::Empty => (false, false, Value::Null, Value::Null, Value::Null),
        SlotState::Unknown => (false, true, Value::Null, Value::Null, Value::Null),
    };
    json!({
        "trinket": slot.trinket,
        "filled": filled,
        "unknown": unknown,
        "title": slot.title,
        "icon": icon,
        "alt": alt,
        "count": count,
    })
}

fn player_json(player: &Option<PlayerView>) -> Value {
    let Some(player) = player else {
        return Value::Null;
    };
    json!({
        "me": player.is_me,
        "portrait": player.portrait_url,
        "name": player.name,
        "nameTitle": player.name,
        "value": {
            "text": player.value.text,
            "title": player.value.title,
            "unknown": player.value.unknown,
            "aria": player.value.unknown.then_some(&player.value.title),
        },
        "slots": player.slots.iter().map(slot_json).collect::<Vec<_>>(),
    })
}

/// What the jsdom `#itemdiff` of the oracle holds, from the Rust view.
fn view_json(view: Option<&ItemDiffView>) -> Value {
    let Some(view) = view else {
        return json!({ "hidden": true });
    };
    let kind = match view.delta.kind {
        DeltaKind::Incomplete => "incomplete",
        DeltaKind::Lead => "lead",
        DeltaKind::Behind => "behind",
        DeltaKind::Equal => "equal",
    };
    let arrow = view.delta.arrow.map(|side| match side {
        Side::Left => "left",
        Side::Right => "right",
    });
    json!({
        "hidden": false,
        "title": view.title,
        "left": team_json(&view.left),
        "right": team_json(&view.right),
        "delta": {
            "kind": kind,
            "text": view.delta.text,
            "title": view.delta.label,
            "aria": view.delta.label,
            "arrow": arrow,
            // The left arrow is the right one turned half a circle.
            "rotated": (arrow == Some("left")).then_some("rotate(180 8 8)"),
        },
        "kills": [view.kills.left, view.kills.label, view.kills.right],
        "rows": view.rows.iter().map(|row| json!({
            "left": player_json(&row.left),
            "right": player_json(&row.right),
        })).collect::<Vec<_>>(),
    })
}

fn run(case: &GoldenCase) -> Value {
    assert_eq!(
        case.function, "Date.__itemDiffViewOracle",
        "case {}",
        case.id
    );
    let spec = &case.args[0];
    let db = catalog_of(spec);
    let prefs = prefs_of(spec);
    let champions = champions_of(spec);
    let versions = versions_of(spec);
    view_json(
        ItemDiffView::build(
            spec.get("live"),
            db.as_ref(),
            champions.as_ref(),
            &versions,
            &prefs,
        )
        .as_ref(),
    )
}

#[test]
fn the_item_diff_view_reproduces_the_js_golden() {
    let cases = load_golden("overlay_item_diff_view");
    assert!(
        cases.len() >= 70,
        "the golden file records at least 70 cases, has {}",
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
fn whole_numbers_round_like_math_round() {
    // The catalog prices are whole, so no golden case reaches a fraction; the
    // rule of `String(Math.round(n))` is pinned here.
    for (value, text) in [
        (0.0, "0"),
        (0.4, "0"),
        (0.5, "1"),
        (2.5, "3"),
        (1234.4, "1234"),
        (-0.4, "0"),
        (-0.5, "0"),
        (-1.5, "-1"),
        (-2.5, "-2"),
        (-2.6, "-3"),
        (16200.0, "16200"),
    ] {
        assert_eq!(whole(value), text, "Math.round({value})");
    }
}

/// Cases the port must keep; a dropped case fails here instead of silently
/// shrinking the golden file.
const REQUIRED_CASES: [&str; 26] = [
    "w2-base",
    "w2-slots-and-kills-alt",
    "w2-unknown-enemy",
    "w2-unknown-own",
    "5v5-order-own",
    "5v5-chaos-own",
    "standard-lead-left",
    "standard-behind-right",
    "standard-tie",
    "unknown-id-incomplete-team",
    "items-null-is-unknown",
    "fewer-than-five-players",
    "no-item-table",
    "patch-meta-differs-from-item-and-latest",
    "patch-meta-empty-falls-to-latest",
    "patch-meta-alone",
    "patch-empty-own-asset-falls-to-item-patch",
    "patch-no-table-item-and-latest",
    "patch-no-table-latest-only",
    "portrait-exact-slug-only",
    "portrait-without-an-item-table",
    "no-portrait-without-the-champion-table",
    "language-fr",
    "language-de_DE",
    "mode-UNKNOWN-hides",
    "mode-KIWI-draws",
];

#[test]
fn the_golden_file_keeps_the_named_cases() {
    let cases = load_golden("overlay_item_diff_view");
    for id in REQUIRED_CASES {
        assert!(
            cases.iter().any(|case| case.id == id),
            "golden file is missing {id}"
        );
    }
}

#[test]
fn every_text_of_the_panel_exists_in_every_language() {
    // A missing key reads as the key itself; the JS then falls back to its own
    // English table, which the port does not have, so the dictionary must hold
    // each one.
    for key in [
        "overlay.panel.itemdiff",
        "overlay.itemdiff.ally",
        "overlay.itemdiff.enemy",
        "overlay.itemdiff.value",
        "overlay.itemdiff.difference",
        "overlay.itemdiff.kills",
        "overlay.itemdiff.incomplete",
        "overlay.itemdiff.unknown",
        "overlay.itemdiff.missingData",
        "overlay.itemdiff.emptySlot",
        "overlay.itemdiff.trinket",
    ] {
        for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko, Lang::Fr] {
            assert_ne!(tr(key, lang), key, "{key} is missing in {lang:?}");
        }
    }
}
