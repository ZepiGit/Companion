//! Roundtrip oracle for the `fetch_probuilds` payload: the backend-shaped
//! answer (every key present, `null` where the provider had no value)
//! deserializes into the typed shape and serializes back to the same JSON. The
//! preview mock leaves keys out; that shape must load, with the missing keys
//! reading as absent.

// The shared helpers also serve the scenario tests; this file needs only the
// JSON comparison.
#[allow(dead_code)]
mod common;

use common::assert_json_close;
use companion_ipc::payloads::{ProBuildsResponse, KEYSTONE_SLOT};
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).expect("fixture is readable"))
        .expect("fixture is JSON")
}

#[test]
fn the_backend_shape_roundtrips() {
    let recorded = fixture("probuilds_backend.json");
    let typed: ProBuildsResponse =
        serde_json::from_value(recorded.clone()).expect("the fixture deserializes");
    let back = serde_json::to_value(&typed).expect("the typed payload serializes");
    assert_json_close(&back, &recorded);
}

#[test]
fn the_preview_shape_loads_with_absent_keys() {
    let typed: ProBuildsResponse =
        serde_json::from_value(fixture("probuilds_preview.json")).expect("deserializes");
    let first = &typed.matches[0];
    assert_eq!(first.name.as_deref(), Some("Faker"));
    assert_eq!(first.final_build.len(), 7);
    assert_eq!(first.skill_order.len(), 18);
    assert_eq!(first.cs, None);
    assert_eq!(first.duration_sec, None);
    assert_eq!(first.runes.primary_style, None);
    assert_eq!(typed.source, None);
}

#[test]
fn the_typed_fields_carry_the_values() {
    let typed: ProBuildsResponse =
        serde_json::from_value(fixture("probuilds_backend.json")).expect("deserializes");
    let first = &typed.matches[0];
    assert_eq!(first.name.as_deref(), Some("Faker"));
    assert_eq!(first.final_build, [6653, 3020, 3089]);
    assert_eq!(
        first.runes.primary,
        Some(vec![Some(8112), Some(8126), Some(8137), Some(8135)])
    );
    assert_eq!(first.timestamp, Some(1_700_000_000_000.0));
    let thin = &typed.matches[1];
    assert_eq!(thin.kills, None);
    assert!(thin.final_build.is_empty());
}

#[test]
fn explicit_nulls_stay_where_the_backend_put_them() {
    let typed: ProBuildsResponse =
        serde_json::from_value(fixture("probuilds_backend.json")).expect("deserializes");
    let caps = &typed.matches[2];
    assert_eq!(caps.spells, None, "a null list is not an empty list");
    assert_eq!(
        caps.runes.primary,
        Some(vec![None, Some(8126), None, Some(8135)]),
        "empty slots keep their position"
    );
    assert_eq!(caps.runes.secondary, Some(vec![Some(8009), None]));
    assert_eq!(caps.runes.shards, None);
    let humanoid = &typed.matches[3];
    assert_eq!(humanoid.spells, Some(vec![Some(4), None]));

    let back = serde_json::to_value(&typed).expect("serializes");
    assert_eq!(back["matches"][2]["runes"]["primary"][0], Value::Null);
    assert_eq!(back["matches"][2]["spells"], Value::Null);
    assert_eq!(back["matches"][3]["spells"], json!([4, null]));
}

#[test]
fn the_render_lists_skip_the_empty_slots_but_keep_the_keystone_slot() {
    let typed: ProBuildsResponse =
        serde_json::from_value(fixture("probuilds_backend.json")).expect("deserializes");

    let faker = &typed.matches[0];
    let slots: Vec<_> = faker.runes.primary_slots().collect();
    assert_eq!(slots, [(0, 8112), (1, 8126), (2, 8137), (3, 8135)]);
    assert_eq!(slots[0].0, KEYSTONE_SLOT, "the first slot is the keystone");

    // No keystone: the second slot must not take its place.
    let caps = &typed.matches[2];
    let slots: Vec<_> = caps.runes.primary_slots().collect();
    assert_eq!(slots, [(1, 8126), (3, 8135)]);
    assert!(slots.iter().all(|(slot, _)| *slot != KEYSTONE_SLOT));
    assert_eq!(caps.runes.secondary_ids().collect::<Vec<_>>(), [8009]);
    assert_eq!(caps.runes.shard_slots().count(), 0);
    assert_eq!(caps.spell_ids().count(), 0);

    let humanoid = &typed.matches[3];
    assert_eq!(humanoid.runes.primary_slots().count(), 3);
    assert_eq!(humanoid.runes.secondary_ids().count(), 0);
    assert_eq!(
        humanoid.runes.shard_slots().collect::<Vec<_>>(),
        [Some(5005), None, Some(5011)],
        "an empty shard slot keeps its place"
    );
    assert_eq!(humanoid.spell_ids().collect::<Vec<_>>(), [4]);
}

#[test]
fn the_lists_the_backend_builds_tolerate_a_null() {
    let typed: ProBuildsResponse = serde_json::from_value(json!({
        "matches": [{
            "name": "Caps",
            "skillOrder": null,
            "itemPath": [1052, null],
            "finalBuild": [3020, null, 3089],
        }],
    }))
    .expect("a thin answer deserializes");
    let m = &typed.matches[0];
    assert!(m.skill_order.is_empty());
    assert_eq!(m.item_path, [1052]);
    assert_eq!(m.final_build, [3020, 3089]);
    assert_eq!(m.spells, None);
}

#[test]
fn an_empty_answer_is_an_empty_list() {
    let typed: ProBuildsResponse = serde_json::from_value(json!({})).expect("deserializes");
    assert!(typed.matches.is_empty());
    assert_eq!(typed.source, None);
}
