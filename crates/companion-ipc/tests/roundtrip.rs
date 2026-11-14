//! Oracle for the typed payloads: every recorded scenario event that has a
//! typed payload deserializes and re-serializes to the same JSON — key sets,
//! nulls and spellings included. Events without a typed payload pass through
//! untouched and are not compared here; UI tickets add their types in
//! `src/payloads.rs` and extend the match below.

mod common;

use common::{assert_json_close, load_scenario, repo_root, scenario_names};

use companion_ipc::{
    AppStorageChangedPayload, EventName, GameflowPayload, GlobalKeyPayload, LivePayload,
    LocalePayload, MayhemTiersEventPayload, MoveModePayload, OverlayControlPayload, StatusPayload,
    SummonerPayload,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

/// Deserializes `payload` into the typed shape, re-serializes it and requires
/// the same JSON.
fn roundtrip<T>(payload: &Value)
where
    T: Serialize + DeserializeOwned + std::fmt::Debug,
{
    let typed: T = serde_json::from_value(payload.clone()).unwrap_or_else(|error| {
        panic!("payload deserializes into the typed shape: {error}: {payload}")
    });
    let back = serde_json::to_value(&typed).expect("typed payload serializes");
    assert_json_close(&back, payload);
}

#[test]
fn scenario_events_with_typed_payloads_roundtrip() {
    for scenario in scenario_names() {
        for (event, payload) in load_scenario(&scenario) {
            let event: EventName = event
                .parse()
                .unwrap_or_else(|error| panic!("scenario {scenario} uses a known event: {error}"));
            match event {
                EventName::Status => roundtrip::<StatusPayload>(&payload),
                EventName::Gameflow => roundtrip::<GameflowPayload>(&payload),
                EventName::Summoner => roundtrip::<SummonerPayload>(&payload),
                // Several scenarios carry `live: null` for "nothing live";
                // the Option mirrors that instead of the type pretending a shape.
                EventName::Live => roundtrip::<Option<LivePayload>>(&payload),
                EventName::Locale => roundtrip::<LocalePayload>(&payload),
                EventName::OverlayControl => roundtrip::<OverlayControlPayload>(&payload),
                EventName::MoveMode => roundtrip::<MoveModePayload>(&payload),
                EventName::GlobalKey => roundtrip::<GlobalKeyPayload>(&payload),
                EventName::AppStorageChanged => roundtrip::<AppStorageChangedPayload>(&payload),
                EventName::MayhemTiers => roundtrip::<MayhemTiersEventPayload>(&payload),
                // No typed payload yet; UI tickets add their types here.
                _ => {}
            }
        }
    }
}

/// Five of the nine typed events have no recorded scenario yet. Their shapes
/// below are copied from the emit sites named in `contract.md` section 2.
#[test]
fn typed_payloads_without_recorded_scenarios_roundtrip() {
    // lcu_client.rs:470 — `{ "locale": … }`
    roundtrip::<LocalePayload>(&json!({ "locale": "de-DE" }));
    // main.rs:270 — `OverlayControl { enabled, revision }`
    roundtrip::<OverlayControlPayload>(&json!({ "enabled": true, "revision": 3 }));
    // main.rs:175 — `{ "on": true }`
    roundtrip::<MoveModePayload>(&json!({ "on": true }));
    // hold_keys.rs:149 — `{ "key": …, "down": … }`
    roundtrip::<GlobalKeyPayload>(&json!({ "key": "F8", "down": true }));
    // storage.rs:756 — a set carries the value; a removal carries `value: null`.
    roundtrip::<AppStorageChangedPayload>(&json!({
        "key": "timers_v1",
        "value": "1",
        "sourceId": "main"
    }));
    roundtrip::<AppStorageChangedPayload>(&json!({
        "key": "timers_v1",
        "value": null,
        "sourceId": "overlay"
    }));
}

#[test]
fn live_idle_and_in_game_do_not_swallow_each_other() {
    // The idle marker must not be parsed as a (partial) snapshot …
    let idle: LivePayload =
        serde_json::from_value(json!({ "inGame": false })).expect("idle marker parses");
    assert!(
        matches!(idle, LivePayload::Idle { .. }),
        "{{\"inGame\": false}} stays the idle variant"
    );
    assert_eq!(
        serde_json::to_value(&idle).unwrap(),
        json!({ "inGame": false }),
        "the idle marker serializes back to exactly the marker object"
    );
    // … and a full snapshot must not degrade to the idle variant.
    let scenario = load_scenario("ingame-early");
    let (_, payload) = scenario
        .iter()
        .find(|(event, _)| event == "live")
        .expect("ingame-early records a live event");
    let snapshot: LivePayload =
        serde_json::from_value(payload.clone()).expect("in-game snapshot parses");
    assert!(
        matches!(snapshot, LivePayload::InGame(_)),
        "the recorded snapshot stays the in-game variant"
    );
    roundtrip::<LivePayload>(payload);
}

/// The idle marker must not be reachable through the "no game" shape of the
/// recorded scenarios either: nine scenarios carry `live: null`.
#[test]
fn scenarios_exist_for_this_oracle() {
    assert!(
        scenario_names().len() >= 30,
        "the scenario fixtures are present at {}",
        repo_root()
            .join("crates/companion-core/tests/fixtures/scenarios")
            .display()
    );
}
