//! Golden test for the `items` module: every case in `tests/golden/items.json`
//! (recorded from the running JS) must be reproduced by the Rust port.
//!
//! The golden cases do not repeat the item DB. Each one carries a small
//! `spec` (see `tools/oracle/cases/items.mjs`) that edits the committed
//! fixture `tests/fixtures/items-16.18.1.json`; this file applies the same
//! edit lists to the same fixture, so both sides build identical databases.

mod common;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::context::normalize_context;
use companion_core::items::{
    Acquisition, Item, ItemContext, ItemDataError, ItemDb, Purpose, Reason, DEFAULT_SEARCH_LIMIT,
    MAX_ENTRY_COUNT,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const VERSION: &str = "16.18.1";

fn fixture() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("items-16.18.1.json");
    serde_json::from_str(&fs::read_to_string(path).expect("item fixture exists"))
        .expect("item fixture is JSON")
}

// ---- spec interpreter (mirror of the bridge in tools/oracle/cases/items.mjs) ----

/// Resolves a dotted path from `root`; arrays are indexed by position.
fn node_at<'a>(root: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(root, |node, key| match node {
        Value::Array(items) => &items[key.parse::<usize>().expect("array index")],
        other => &other[key],
    })
}

fn apply_edits(root: &mut Value, edits: &Value) {
    let Some(edits) = edits.as_array() else {
        return;
    };
    for edit in edits {
        let path = edit["path"].as_str().expect("edit path");
        let (parent_path, last) = match path.rsplit_once('.') {
            Some((parent, last)) => (Some(parent), last),
            None => (None, path),
        };
        let replacement = if let Some(value) = edit.get("set") {
            Some(value.clone())
        } else if let Some(source) = edit.get("copyFrom") {
            Some(node_at(root, source.as_str().expect("copyFrom path")).clone())
        } else {
            assert_eq!(edit["delete"], json!(true), "unknown edit {edit}");
            None
        };
        let mut parent = &mut *root;
        if let Some(parent_path) = parent_path {
            for key in parent_path.split('.') {
                parent = match parent {
                    Value::Array(items) => &mut items[key.parse::<usize>().expect("array index")],
                    other => &mut other[key],
                };
            }
        }
        match (parent, replacement) {
            (Value::Array(items), Some(value)) => {
                items[last.parse::<usize>().expect("array index")] = value
            }
            (Value::Object(map), Some(value)) => {
                map.insert(last.to_owned(), value);
            }
            (Value::Object(map), None) => {
                map.remove(last);
            }
            (other, _) => panic!("cannot edit {other}"),
        }
    }
}

fn inputs_of(spec: &Value) -> (Value, Option<Value>) {
    let fixture = fixture();
    let mut data_dragon = fixture["dataDragon"].clone();
    apply_edits(&mut data_dragon, &spec["dataEdits"]);
    let evidence = if spec.get("evidence") == Some(&Value::Null) {
        None
    } else {
        let mut evidence = fixture["evidence"].clone();
        apply_edits(&mut evidence, &spec["evidenceEdits"]);
        Some(evidence)
    };
    (data_dragon, evidence)
}

fn normalize(spec: &Value) -> Result<ItemDb, ItemDataError> {
    let (data_dragon, evidence) = inputs_of(spec);
    ItemDb::from_data_dragon(
        &data_dragon,
        evidence.as_ref(),
        spec["assetVersion"].as_str().unwrap_or(VERSION),
        spec["locale"].as_str().unwrap_or("en_US"),
    )
}

/// The LolData state a spec describes: normalized items, the version fields,
/// the champion table and the post-normalization item edits.
fn install(spec: &Value) -> ItemDb {
    let db = normalize(spec).expect("the spec normalizes");
    let version = |key: &str| match spec.get(key) {
        None => Some(VERSION.to_owned()),
        Some(value) => value.as_str().map(str::to_owned),
    };
    let mut items_json = serde_json::to_value(db.items()).expect("items serialize");
    apply_edits(&mut items_json, &spec["itemEdits"]);
    let items: BTreeMap<i64, Item> =
        serde_json::from_value(items_json).expect("edited items parse");
    let champs: BTreeMap<i64, String> = spec["champs"]
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(id, slug)| {
                    (
                        id.parse().expect("champion id"),
                        slug.as_str().expect("slug").to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    ItemDb::from_parts(items, db.name_index().clone())
        .with_versions(version("version"), version("itemVersion"))
        .with_champion_slugs(champs)
}

fn context_arg(value: &Value) -> ItemContext {
    ItemContext::from_json(value)
}

fn dispatch(case: &GoldenCase) -> Value {
    assert_eq!(case.function, "Date.__itemsOracle", "case {}", case.id);
    let args = case.args.as_array().expect("args is a JSON array");
    let op = args[0].as_str().expect("op name");
    let spec = &args[1];
    let rest = &args[2..];
    if op == "normalizeItemData" {
        return match normalize(spec) {
            Err(error) => json!({ "error": error.to_string() }),
            Ok(db) if spec["only"] == json!("nameIndex") => json!({ "nameIndex": db.name_index() }),
            Ok(db) => match spec["pick"].as_array() {
                None => json!({ "items": db.items(), "nameIndex": db.name_index() }),
                Some(pick) => {
                    let items: serde_json::Map<String, Value> = pick
                        .iter()
                        .map(|id| {
                            let id = id.as_i64().expect("picked id");
                            (
                                id.to_string(),
                                serde_json::to_value(&db.items()[&id]).expect("item"),
                            )
                        })
                        .collect();
                    json!({ "items": items })
                }
            },
        };
    }
    let db = install(spec);
    match op {
        "itemAvailability" => {
            let id = rest[0].as_i64().expect("item id");
            let purpose = rest
                .get(2)
                .and_then(Value::as_str)
                .unwrap_or("recommendation");
            serde_json::to_value(db.availability_named(id, &context_arg(&rest[1]), purpose))
                .expect("availability serializes")
        }
        "canPriceItem" => {
            let id = rest[0].as_i64().expect("item id");
            let context = rest.get(1).map(context_arg);
            json!(db.can_price_item(id, context.as_ref()))
        }
        "searchItems" => {
            // JS `query || ""` and the default limit of 400 when the argument is left out.
            let query = rest[0].as_str().unwrap_or("");
            let limit = rest.get(1).map_or(DEFAULT_SEARCH_LIMIT, |v| {
                v.as_u64().expect("limit") as usize
            });
            let context = context_arg(rest.get(2).unwrap_or(&Value::Null));
            serde_json::to_value(db.search_items(query, limit, &context)).expect("hits serialize")
        }
        "parseItemSet" => serde_json::to_value(
            db.parse_item_set(rest[0].as_str().expect("text"), &context_arg(&rest[1])),
        )
        .expect("item set serializes"),
        "matchItem" => {
            let line = rest[0].as_str().unwrap_or("");
            serde_json::to_value(db.match_item(line, &context_arg(&rest[1])))
                .expect("id serializes")
        }
        other => panic!("case {}: unknown op {other}", case.id),
    }
}

#[test]
fn items_reproduce_the_js_golden() {
    let cases = load_golden("items");
    // Porting contract (ticket 12): the whole fixture through normalizeItemData,
    // every item in every mode and purpose, and the four lookup functions.
    assert!(
        cases.len() >= 500,
        "the golden file must record at least 500 cases, has {}",
        cases.len()
    );
    let count = |op: &str| {
        cases
            .iter()
            .filter(|case| case.args[0] == json!(op))
            .count()
    };
    assert!(count("normalizeItemData") >= 40);
    assert!(count("itemAvailability") >= 250);
    assert!(count("canPriceItem") >= 40);
    assert!(count("searchItems") >= 40);
    assert!(count("parseItemSet") >= 50);
    assert!(count("matchItem") >= 40);
    for case in &cases {
        let actual = dispatch(case);
        assert_json_close(&actual, &case.result);
    }
}

// ---- behaviour the golden cannot carry ---------------------------------------

fn fixture_db() -> ItemDb {
    install(&json!({}))
}

fn rift() -> ItemContext {
    ItemContext::from_json(&json!({ "mode": "RIFT", "championId": 131, "assetVersion": VERSION }))
}

#[test]
fn every_reason_the_js_can_return_is_in_the_golden() {
    // The Reason enum is the closed set of itemAvailability reasons; the golden
    // matrix must exercise all of them or a rename would go unnoticed.
    let seen: std::collections::BTreeSet<String> = load_golden("items")
        .iter()
        .filter(|case| case.args[0] == json!("itemAvailability"))
        .map(|case| case.result["reason"].as_str().expect("reason").to_owned())
        .collect();
    for reason in Reason::ALL {
        let name = serde_json::to_value(reason).expect("reason serializes");
        assert!(
            seen.contains(name.as_str().unwrap()),
            "no golden case for {name}"
        );
    }
    assert_eq!(seen.len(), Reason::ALL.len());
}

#[test]
fn json_context_and_typed_context_agree() {
    // The typed path (GameContext from ticket 11) and the JSON path that mirrors
    // `context.mode`/`normalizeContext` must produce the same admission.
    let inputs = [
        json!({ "queueId": 420, "gameMode": "CLASSIC", "mapId": 11, "championId": 131, "assetVersion": VERSION }),
        json!({ "queueId": 2400, "gameMode": "KIWI", "modeVariant": "jade", "assetVersion": VERSION }),
        json!({ "queueId": 1700, "gameMode": "CHERRY", "mapId": 30 }),
        json!({ "gameMode": "CLASSIC" }),
        json!({}),
    ];
    let db = fixture_db();
    for input in inputs {
        let typed = ItemContext::from(&normalize_context(&input));
        let from_json = ItemContext::from_json(&input);
        for id in [3074, 223074, 3040, 447100] {
            for purpose in [Purpose::Shop, Purpose::Recommendation, Purpose::Target] {
                assert_eq!(
                    db.availability(id, &typed, purpose),
                    db.availability(id, &from_json, purpose),
                    "{input} item {id} {purpose:?}"
                );
            }
        }
    }
}

#[test]
fn a_known_mode_in_the_input_is_used_as_is() {
    // JS skips normalizeContext when context.mode is one of the four modes, so
    // gameMode and queueId do not get a vote.
    let db = fixture_db();
    let context = ItemContext::from_json(
        &json!({ "mode": "ARENA", "queueId": 420, "gameMode": "CLASSIC", "assetVersion": VERSION }),
    );
    assert!(db.availability(223074, &context, Purpose::Shop).legal);
    assert!(!db.availability(3074, &context, Purpose::Shop).legal);
}

#[test]
fn availability_serializes_with_the_js_names() {
    let db = fixture_db();
    let actual =
        serde_json::to_value(db.availability(3040, &rift(), Purpose::Recommendation)).unwrap();
    assert_eq!(
        actual,
        json!({ "legal": true, "acquisition": "transformation", "reason": "transformation" })
    );
    let actual =
        serde_json::to_value(db.availability(447100, &rift(), Purpose::Recommendation)).unwrap();
    assert_eq!(
        actual,
        json!({ "legal": false, "acquisition": "arena-offer", "reason": "map-not-proven" })
    );
}

#[test]
fn availability_for_a_missing_item_is_unavailable() {
    let availability = fixture_db().availability(999_999, &rift(), Purpose::Shop);
    assert!(!availability.legal);
    assert_eq!(availability.acquisition, Acquisition::Unavailable);
    assert_eq!(availability.reason, Reason::UnknownItem);
}

#[test]
fn a_non_string_title_still_takes_the_title_slot() {
    // JS `title ??= set.title || null` keeps a numeric title; the typed result
    // cannot, but the slot must stay taken so a later set does not replace it.
    let text = json!([
        { "title": 5, "blocks": [{ "items": [{ "id": 3077 }] }] },
        { "title": "Second", "blocks": [{ "items": [{ "id": 3074 }] }] },
    ])
    .to_string();
    let set = fixture_db()
        .parse_item_set(&text, &rift())
        .expect("both sets parse");
    assert_eq!(set.ids, vec![3077, 3074]);
    assert_eq!(set.title, None);
}

#[test]
fn an_absurd_count_is_capped() {
    // The JS loops `count` times and would hang on a pasted count of 1e12; the
    // port must not allocate without bound.
    let text = json!({ "blocks": [{ "items": [{ "id": 3077, "count": 1_000_000_000_000_u64 }] }] })
        .to_string();
    let set = fixture_db().parse_item_set(&text, &rift()).expect("parses");
    assert_eq!(set.ids.len(), MAX_ENTRY_COUNT);
}

#[test]
fn ids_that_javascript_would_not_find_are_skipped() {
    let text = json!({ "blocks": [{ "items": [
        { "id": true }, { "id": null }, { "id": [3074] }, { "id": " 3074" }, { "id": -3074 }, { "id": 3003 },
    ] }] })
    .to_string();
    // `[3074]` would stringify to "3074" in JS; arrays are no id in the port.
    let set = fixture_db()
        .parse_item_set(&text, &rift())
        .expect("one entry stays");
    assert_eq!(set.ids, vec![3003]);
}

#[test]
fn item_keys_must_be_canonical_integers() {
    // JS keeps "03074" as its own key (and then never finds it by 3074); the
    // typed table cannot, so such a document is refused instead of mis-keyed.
    let mut data = fixture()["dataDragon"].clone();
    let item = data["data"]["3074"].clone();
    data["data"]
        .as_object_mut()
        .unwrap()
        .insert("03074".to_owned(), item);
    let error = ItemDb::from_data_dragon(&data, None, VERSION, "en_US").unwrap_err();
    assert_eq!(error.to_string(), "Ungültiges Item 03074");
}

#[test]
fn gold_must_be_integral() {
    let mut data = fixture()["dataDragon"].clone();
    data["data"]["3074"]["gold"]["total"] = json!(3300.5);
    let error = ItemDb::from_data_dragon(&data, None, VERSION, "en_US").unwrap_err();
    assert_eq!(error.to_string(), "Ungültiges Item 3074");
}

#[test]
fn the_db_survives_a_json_round_trip() {
    let db = fixture_db();
    let items: BTreeMap<i64, Item> =
        serde_json::from_value(serde_json::to_value(db.items()).unwrap()).unwrap();
    assert_eq!(&items, db.items());
}

#[test]
fn purpose_parses_exactly_the_three_names() {
    assert_eq!(Purpose::parse("shop"), Some(Purpose::Shop));
    assert_eq!(
        Purpose::parse("recommendation"),
        Some(Purpose::Recommendation)
    );
    assert_eq!(Purpose::parse("target"), Some(Purpose::Target));
    assert_eq!(Purpose::parse("Shop"), None);
    assert_eq!(Purpose::parse(""), None);
}
