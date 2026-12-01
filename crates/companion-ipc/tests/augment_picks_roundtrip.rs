//! Roundtrip oracle for `augment-picks`. The fixtures under
//! `fixtures/augments/` are output of the backend producer, not of the
//! preview mock: `augment_picks::picks_from_eog` over a Mayhem end-of-game
//! body with `attach_names` (an id the catalog does not know keeps `null`),
//! and over an Arena body without the catalog (no `names`). The writer ran
//! once as a test in `companion-backend` and was removed again.

#[allow(dead_code)]
mod common;

use common::{assert_json_close, repo_root};
use companion_ipc::{AugmentPicksPayload, Field};
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let path = repo_root()
        .join("crates/companion-ipc/tests/fixtures/augments")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is JSON: {error}"))
}

fn roundtrip(payload: &Value) -> AugmentPicksPayload {
    let typed: AugmentPicksPayload = serde_json::from_value(payload.clone())
        .unwrap_or_else(|error| panic!("the payload deserializes: {error}: {payload}"));
    let back = serde_json::to_value(&typed).expect("the typed payload serializes");
    assert_json_close(&back, payload);
    typed
}

#[test]
fn the_producer_fixtures_roundtrip_with_and_without_names() {
    let mayhem = roundtrip(&fixture("augment_picks_mayhem.json"));
    assert_eq!(mayhem.mode, "mayhem");
    let local = &mayhem.players[0];
    assert!(local.local);
    assert_eq!(
        local.names,
        Field::Value(vec![
            Some("Steel Your Heart".to_owned()),
            Some("Goliath".to_owned()),
            None
        ]),
        "an unknown id keeps its null"
    );
    let arena = roundtrip(&fixture("augment_picks_arena_without_catalog.json"));
    assert!(arena.players.iter().all(|player| player.names.is_absent()));
}

#[test]
fn an_explicit_null_of_the_names_stays_null() {
    let payload = json!({
        "mode": "arena", "gameId": 1,
        "players": [{ "name": "", "champion": "", "championId": 0, "local": true, "ids": [], "names": null }],
    });
    let typed = roundtrip(&payload);
    assert_eq!(typed.players[0].names, Field::Null);
}
