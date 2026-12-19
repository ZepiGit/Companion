//! Golden test for the `build` module: every case in `tests/golden/build.json`
//! (recorded from the running JS) must be reproduced by the Rust port.
//!
//! The golden cases do not repeat the item table. Each one carries a `spec`
//! (see `tools/oracle/cases/build.mjs`) with the hand-built items and the skip
//! list; this file installs the same table, so both sides compute over
//! identical items.
//!
//! The ids `shared-NN` replay the build and gold tests of
//! `ui/tests/shared.test.mjs` (NN is the 1-based position of the `test()` in
//! that file). `REQUIRED_CASES` names every one of them, so a dropped case
//! fails here instead of silently shrinking the port.

mod common;

use common::{assert_cases_present, assert_json_close, load_golden, GoldenCase};
use companion_core::build::{
    component_discount, component_gold_rows, credit_tree, cycle_build_target, effective_build,
    net_cost, next_targets, remaining_build_targets, BuildData, BuildStore, GoldRow, NextTargets,
};
use companion_core::items::{Acquisition, Item, ItemDb};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The build and gold tests of ui/tests/shared.test.mjs, named by their
/// 1-based position in that file. A test that asserts several inputs has one
/// case per input (`shared-05a`, `shared-05b`, …).
const REQUIRED_CASES: [&str; 20] = [
    "shared-04-itemc",
    "shared-05a-one-component",
    "shared-05b-both-components",
    "shared-05c-nothing-owned",
    "shared-06-consumed-once",
    "shared-07a-nothing-owned",
    "shared-07b-one-component",
    "shared-07c-both-components",
    "shared-08-unknown-item",
    "shared-09-no-credit-discount",
    "shared-11-step-and-final",
    "shared-12-credit-skips",
    "shared-13-complete",
    "shared-14-one-skip",
    "shared-18-credit-and-dedup",
    "shared-19a-forward",
    "shared-19b-wrap-forward",
    "shared-19c-backward",
    "shared-19d-no-current-backward",
    "shared-20-none-open",
];

/// The inventories and gold levels the ticket asks for beyond the JS tests.
const REQUIRED_EXTRAS: [&str; 8] = [
    "extra-next-empty",
    "extra-next-two-identical",
    "extra-next-shared-component",
    "extra-rows-gold-zero",
    "extra-rows-just-under",
    "extra-rows-exact-both",
    "extra-rows-above",
    "extra-rows-shared-sibling",
];

fn cases() -> Vec<GoldenCase> {
    let cases = load_golden("build");
    assert_cases_present(&cases, &REQUIRED_CASES);
    assert_cases_present(&cases, &REQUIRED_EXTRAS);
    assert!(
        cases
            .iter()
            .all(|case| case.function == "Date.__buildOracle"),
        "a build case bypasses the oracle bridge"
    );
    cases
}

/// One item of a spec, in the shape the JS tests hand to `LolData.items`.
/// Fields the gold math never reads (maps, tags, provenance) take the defaults
/// the `Item` type needs; `can_price_item` only looks at `consumable` and
/// `acquisition`, which the spec does carry.
fn item_of(value: &Value) -> Item {
    let acquisition = value["acquisition"]
        .as_str()
        .map(|name| serde_json::from_value(json!(name)).expect("acquisition"))
        .unwrap_or(Acquisition::Purchase);
    Item {
        name: value["name"].as_str().unwrap_or("").to_owned(),
        gold: value["gold"].as_i64().unwrap_or(0),
        image: None,
        maps: BTreeMap::new(),
        sr: false,
        from: value["from"]
            .as_array()
            .map(|ids| {
                ids.iter()
                    .map(|id| id.as_i64().expect("recipe id"))
                    .collect()
            })
            .unwrap_or_default(),
        special_recipe: 0,
        is_final: value["final"].as_bool().unwrap_or(false),
        purchasable: true,
        in_store: true,
        tags: Vec::new(),
        consumable: value["consumable"].as_bool().unwrap_or(false),
        required_champion: None,
        required_ally: None,
        mode_variant: None,
        acquisition,
        asset_version: String::new(),
        locale: String::new(),
        provenance: companion_core::items::Provenance {
            schema: String::new(),
            data_dragon: String::new(),
            cdragon_patch: None,
            plugin: None,
            catalog: None,
            variant_known: false,
            epicness: None,
            required_level: None,
        },
    }
}

fn database(spec: &Value) -> ItemDb {
    let items = spec["items"]
        .as_object()
        .expect("spec items")
        .iter()
        .map(|(id, item)| (id.parse::<i64>().expect("item id"), item_of(item)))
        .collect();
    ItemDb::from_parts(items, BTreeMap::new())
}

fn ids(value: &Value) -> Vec<i64> {
    value
        .as_array()
        .expect("id list")
        .iter()
        .map(|id| id.as_i64().expect("item id"))
        .collect()
}

/// `ownedCounts` of the recorded object: keys are ids, values are counts.
fn counts(value: &Value) -> BTreeMap<i64, i64> {
    value
        .as_object()
        .expect("counts")
        .iter()
        .map(|(id, count)| {
            (
                id.parse::<i64>().expect("item id"),
                count.as_i64().expect("count"),
            )
        })
        .collect()
}

fn optional_id(value: &Value) -> Option<i64> {
    value.as_i64()
}

/// The gold argument the way the JS reads it: a finite number passes through,
/// everything else (null, a string) is no gold at all.
fn gold_arg(value: &Value) -> Option<f64> {
    value.as_f64().filter(|gold| gold.is_finite())
}

fn run(case: &GoldenCase) -> Value {
    let spec = &case.args[1];
    let db = database(spec);
    let skips = spec["skips"]
        .as_array()
        .map(|list| ids(&Value::Array(list.clone())))
        .unwrap_or_default();
    match case.args[0].as_str().expect("op") {
        // The oracle records the counts object after the call, and it always
        // passes a fresh one. Replaying that object as the input would credit
        // the tree twice.
        "creditTree" => {
            let mut owned = BTreeMap::new();
            credit_tree(&db, case.args[2].as_i64().expect("id"), &mut owned);
            serde_json::to_value(owned).expect("counts serialize")
        }
        "creditTreeTwice" => {
            let mut owned = BTreeMap::new();
            let id = case.args[2].as_i64().expect("id");
            credit_tree(&db, id, &mut owned);
            credit_tree(&db, id, &mut owned);
            serde_json::to_value(owned).expect("counts serialize")
        }
        "componentDiscount" => {
            let mut owned = counts(&case.args[3]);
            json!(component_discount(
                &db,
                case.args[2].as_i64().expect("id"),
                &mut owned
            ))
        }
        "netCost" => json!(net_cost(
            &db,
            case.args[2].as_i64().expect("id"),
            &ids(&case.args[3]),
            None
        )),
        "nextTargets" => serde_json::to_value(next_targets(
            &db,
            &ids(&case.args[2]),
            &ids(&case.args[3]),
            None,
        ))
        .expect("targets serialize"),
        "effectiveBuild" => json!(effective_build(&ids(&case.args[2]), &skips)),
        "remainingBuildTargets" => json!(remaining_build_targets(
            &db,
            &ids(&case.args[2]),
            &ids(&case.args[3]),
            None,
        )),
        "cycleBuildTarget" => json!(cycle_build_target(
            &db,
            &ids(&case.args[2]),
            &ids(&case.args[3]),
            optional_id(&case.args[4]),
            case.args[5].as_i64().expect("direction"),
            None,
        )),
        "componentGoldRows" => serde_json::to_value(component_gold_rows(
            &db,
            case.args[2].as_i64().expect("id"),
            &ids(&case.args[3]),
            gold_arg(&case.args[4]),
            None,
        ))
        .expect("rows serialize"),
        other => panic!("unknown op {other}"),
    }
}

#[test]
fn golden_build_matches_js() {
    for case in cases() {
        let actual = run(&case);
        assert_json_close(&actual, &case.result);
    }
}

/// `builds_v2` round-trips byte for byte: the stored JSON is what comes back
/// out, key order included. The ticket's boundary.
#[test]
fn builds_v2_round_trips() {
    let stored = r#"{"default":{"builds":[{"name":"Standard","items":[1,1,10],"off":[2]}],"active":0},"perChamp":{"131":{"builds":[{"name":"Build 1","items":[],"off":[]},{"name":"Second","items":[11],"off":[],"fav":true}],"active":1}}}"#;
    let data = BuildData::parse(stored).expect("builds_v2 parses");
    assert_eq!(data.to_json(), stored);
}

/// A corrupt document is refused, never repaired into a build.
#[test]
fn corrupt_builds_are_refused() {
    let error = BuildData::parse(r#"{"default":{"builds":[],"active":"no"},"perChamp":{}}"#)
        .expect_err("a string is not an index");
    assert!(error.to_string().contains("active"));
}

/// The store the JS keeps under `builds_v2` and `skips_v1`: writing and
/// reading back yields the same bytes, and a corrupt value is dropped.
#[test]
fn build_store_keeps_bytes() {
    let mut memory = BTreeMap::new();
    let document = r#"{"default":{"builds":[{"name":"Standard","items":[1],"off":[]}],"active":0},"perChamp":{}}"#;
    {
        let mut store = BuildStore::new(&mut memory);
        store.save_builds(&BuildData::parse(document).expect("parses"));
        assert_eq!(store.builds_raw(), Some(document));
    }
    memory.insert("builds_v2".to_owned(), "{not json".to_owned());
    let mut store = BuildStore::new(&mut memory);
    assert!(store.builds().is_err());
    assert!(
        !memory.contains_key("builds_v2"),
        "corrupt value is removed"
    );
}

/// The types the ticket names exist and serialize in the JS shape.
#[test]
fn named_types_serialize_like_js() {
    let targets = NextTargets {
        step: Some(1),
        final_: Some(10),
    };
    assert_eq!(
        serde_json::to_value(targets).unwrap(),
        json!({"step": 1, "final": 10})
    );
    let row = GoldRow {
        id: 1,
        name: "CompA".to_owned(),
        gold: 300,
        cost: 300,
        owned: false,
        affordable: false,
        missing: 300.0,
        gold_before: 0.0,
    };
    let value = serde_json::to_value(row).unwrap();
    // A whole purse prints without a fraction, the way JSON.stringify does.
    assert_eq!(value["missing"], json!(300));
    assert_eq!(value["goldBefore"], json!(0));
    assert_eq!(
        value
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>(),
        [
            "id",
            "name",
            "gold",
            "cost",
            "owned",
            "affordable",
            "missing",
            "goldBefore"
        ]
    );
}

#[test]
fn owned_counts_counts_physical_duplicates() {
    // Ticket 78, gap 50: `ownedCounts` of ui/shared.js counts physical
    // entries, so two control wards are two, and the map is keyed by id in
    // ascending order.
    let counts = companion_core::build::owned_counts(&[6653, 3020, 6653, 6653, 3853]);
    assert_eq!(
        counts.keys().copied().collect::<Vec<_>>(),
        [3020, 3853, 6653]
    );
    assert_eq!(counts[&6653], 3);
    assert_eq!(counts[&3020], 1);
    assert!(companion_core::build::owned_counts(&[]).is_empty());
}

#[test]
fn a_recipe_cycle_or_an_endless_chain_ends_the_walk() {
    // Data Dragon's `from` lists are taken as delivered: an item may list
    // itself, two items may list each other, and a chain may be as long as the
    // table. Each walk has to return instead of recursing until the stack
    // overflows, which would abort the process.
    let mut items = serde_json::Map::new();
    items.insert(
        "1".into(),
        json!({ "name": "self", "gold": 100, "from": [1] }),
    );
    items.insert("2".into(), json!({ "name": "a", "gold": 100, "from": [3] }));
    items.insert("3".into(), json!({ "name": "b", "gold": 40, "from": [2] }));
    for id in 1_001..=101_000_i64 {
        items.insert(
            id.to_string(),
            json!({ "name": "link", "gold": 1, "from": [id - 1] }),
        );
    }
    let db = database(&json!({ "items": items }));
    for id in [1, 2, 101_000] {
        let mut counts = BTreeMap::new();
        credit_tree(&db, id, &mut counts);
        assert!(!counts.is_empty(), "{id}");
        assert_eq!(component_discount(&db, id, &mut BTreeMap::new()), 0, "{id}");
    }
    // A cycle does not cost the discount of a component that is owned.
    let mut owned = companion_core::build::owned_counts(&[3]);
    assert_eq!(component_discount(&db, 2, &mut owned), 40);
}

/// Ticket 78, gap 3: the build hotkeys stay a companion feature. The old case
/// pinned the handler's early return for a missing item table
/// (`!wasInGame || !LolData.items`) next to the read-only key poller; the
/// game half and the successful press are pinned by
/// `overlay_next_buy`'s golden cases (`press-outside-a-game`, `press-next`).
/// Here a bound press without the table writes nothing and leaves
/// `flexTarget_v1`/`targetMode_v1` untouched.
#[test]
fn a_build_hotkey_needs_the_companion_item_table() {
    let mut store = BTreeMap::new();
    store.insert(
        "buildHotkeys_v1".to_owned(),
        json!({ "previous": "F7", "next": "F8" }).to_string(),
    );
    store.insert(
        "builds_v2".to_owned(),
        json!({
            "default": { "builds": [{ "name": "Preview Build", "items": [6653], "off": [] }], "active": 0 },
            "perChamp": {},
        })
        .to_string(),
    );
    let mut prefs = companion_core::prefs::PrefStore::with_snapshot("overlay", store);
    let live = json!({
        "inGame": true, "championId": 103, "champion": "Ahri",
        "gold": 900, "items": [], "gameTime": 360,
    });

    let writes =
        companion_core::overlay::next_buy::press_build_hotkey(&mut prefs, None, Some(&live), "F8");
    assert!(writes.is_empty(), "no table, no write");
    assert_eq!(prefs.get("flexTarget_v1"), None);
    assert_eq!(prefs.get("targetMode_v1"), None);
}
