//! Roundtrip oracle for the `get_static_meta` payload. The fixture is what the
//! real backend parser writes (`parse_meta` of
//! `crates/companion-backend/src/static_data.rs`) for a runesReforged.json
//! Data Dragon served for patch 16.18.1; the backend test
//! `the_ipc_fixture_is_what_the_parser_writes` keeps the two together. A typed
//! payload read and written again must keep exactly those keys, and the keys
//! the producers leave out or write as `null` must stay that way.

#[allow(dead_code)]
mod common;

use common::assert_json_close;
use companion_core::profile_history::field::Field as Member;
use companion_ipc::payloads::Field;
use companion_ipc::StaticMetaPayload;
use serde_json::{json, Value};

fn backend_answer() -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/static_meta_backend.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("fixture is readable"))
        .expect("fixture is JSON")
}

fn roundtrip(payload: &Value) -> StaticMetaPayload {
    let typed: StaticMetaPayload =
        serde_json::from_value(payload.clone()).expect("the payload reads");
    assert_json_close(
        &serde_json::to_value(&typed).expect("the payload writes"),
        payload,
    );
    typed
}

#[test]
fn the_answer_of_the_real_parser_roundtrips() {
    let typed = roundtrip(&backend_answer());
    assert_eq!(typed.version, "16.18.1");
    let Field::Value(trees) = &typed.rune_trees else {
        panic!("the answer carries the trees");
    };
    let ids: Vec<Option<i64>> = trees.iter().map(|tree| tree.id.get()).collect();
    assert_eq!(
        ids,
        [8100, 8300, 8000, 8400, 8200].map(Some),
        "the trees keep the order of the document"
    );
    let precision = &trees[2];
    assert_eq!(precision.name.as_str(), Some("Precision"));
    assert_eq!(precision.slots().len(), 4);
    assert_eq!(precision.slots()[0].runes().len(), 4, "keystone row");
    let press_the_attack = &precision.slots()[0].runes()[0];
    assert_eq!(press_the_attack.id.get(), Some(8005));
    assert!(press_the_attack.long_desc.is_some());
}

#[test]
fn an_answer_from_before_the_trees_keeps_the_key_out() {
    let mut answer = backend_answer();
    answer
        .as_object_mut()
        .expect("an object")
        .remove("runeTrees");
    let typed = roundtrip(&answer);
    assert_eq!(typed.rune_trees, Field::Absent);
    assert!(serde_json::to_value(&typed)
        .expect("writes")
        .get("runeTrees")
        .is_none());
}

#[test]
fn an_explicit_null_stays_null_at_every_level() {
    let mut answer = backend_answer();
    answer["runeTrees"] = Value::Null;
    assert_eq!(roundtrip(&answer).rune_trees, Field::Null);

    let sparse = json!({
        "version": "16.18.1",
        "champions": {},
        "runes": {},
        "spells": {},
        "runeTrees": [
            { "id": 8000, "name": null, "slots": null },
            { "id": null, "slots": [{ "runes": null }, { "runes": [{ "id": 8005, "longDesc": null }, {}] }] },
            {},
        ],
    });
    let typed = roundtrip(&sparse);
    let Field::Value(trees) = &typed.rune_trees else {
        panic!("a list");
    };
    assert_eq!(trees[0].name, Member::Null);
    assert_eq!(trees[0].slots, Member::Null);
    assert_eq!(trees[0].key, Member::Missing);
    assert_eq!(trees[1].id, Member::Null);
    assert_eq!(trees[1].slots()[1].runes()[0].long_desc, Member::Null);
    assert_eq!(trees[1].slots()[1].runes()[0].short_desc, Member::Missing);
    assert_eq!(trees[2].slots(), []);
}

#[test]
fn a_preview_tree_without_the_descriptions_loads_and_writes_back_the_same_keys() {
    // The preview mock writes the trees of its rune fixture: ids, keys, icons
    // and names, no descriptions.
    let answer = json!({
        "version": "16.18.1",
        "champions": {},
        "runes": {},
        "spells": {},
        "runeTrees": [{
            "id": 8100, "key": "Domination", "icon": "perk-images/Styles/7200_Domination.png", "name": "Domination",
            "slots": [{ "runes": [{ "id": 8112, "key": "Electrocute", "icon": "e.png", "name": "Electrocute" }] }],
        }],
    });
    let typed = roundtrip(&answer);
    let Field::Value(trees) = &typed.rune_trees else {
        panic!("a list");
    };
    assert_eq!(trees[0].slots()[0].runes()[0].short_desc, Member::Missing);
}
