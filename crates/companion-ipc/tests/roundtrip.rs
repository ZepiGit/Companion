//! Oracle for the typed payloads: every recorded scenario event that has a
//! typed payload deserializes and re-serializes to the same JSON — key sets,
//! nulls and spellings included. Events without a typed payload pass through
//! untouched and are not compared here; UI tickets add their types in
//! `src/payloads.rs` and extend the match below.

// The fixture, golden and event helpers of the shared module are not used
// by this scenario oracle.
#[allow(dead_code)]
mod common;

use common::{load_scenario, repo_root, roundtrip, scenario_names};

use companion_ipc::{
    AppStorageChangedPayload, ChampSelectSnapshot, EventName, GameflowPayload, GlobalKeyPayload,
    LivePayload, LoadingScreenSnapshot, LocalePayload, MayhemTiersEventPayload, MoveModePayload,
    OverlayControlPayload, StatusPayload, SummonerPayload,
};
use serde_json::json;

#[test]
fn scenario_events_with_typed_payloads_roundtrip() {
    for scenario in scenario_names() {
        for (event, payload) in load_scenario(&scenario) {
            let event: EventName = event
                .parse()
                .unwrap_or_else(|error| panic!("scenario {scenario} uses a known event: {error}"));
            match event {
                EventName::Status => {
                    roundtrip::<StatusPayload>(&payload);
                }
                EventName::Gameflow => {
                    roundtrip::<GameflowPayload>(&payload);
                }
                EventName::Summoner => {
                    roundtrip::<SummonerPayload>(&payload);
                }
                // Several scenarios carry `live: null` for "nothing live";
                // the Option mirrors that instead of the type pretending a shape.
                EventName::Live => {
                    roundtrip::<Option<LivePayload>>(&payload);
                }
                EventName::Locale => {
                    roundtrip::<LocalePayload>(&payload);
                }
                EventName::OverlayControl => {
                    roundtrip::<OverlayControlPayload>(&payload);
                }
                EventName::MoveMode => {
                    roundtrip::<MoveModePayload>(&payload);
                }
                EventName::GlobalKey => {
                    roundtrip::<GlobalKeyPayload>(&payload);
                }
                EventName::AppStorageChanged => {
                    roundtrip::<AppStorageChangedPayload>(&payload);
                }
                EventName::MayhemTiers => {
                    roundtrip::<MayhemTiersEventPayload>(&payload);
                }
                EventName::LoadingScreen => {
                    roundtrip::<LoadingScreenSnapshot>(&payload);
                }
                EventName::ChampSelect => {
                    roundtrip::<ChampSelectSnapshot>(&payload);
                }
                // No typed payload yet; UI tickets add their types here. The
                // remaining variants are named so a new one fails to compile
                // until it is either typed above or listed here on purpose.
                EventName::MatchHistory
                | EventName::AugmentPicks
                | EventName::RelicTimers
                | EventName::JungleTracker
                | EventName::ScoreboardGeometry
                | EventName::AugmentSelection
                | EventName::OverlayHint => {}
            }
        }
    }
}

/// Five of the twelve typed events are exercised only by the shapes below;
/// they have no recorded scenario yet (the `mayhem-tiers` event is covered by
/// its fixtures in `command_payloads.rs`). The shapes are hand copies of what
/// the backend emits, so they pin the typed payloads, not the emitters: a
/// changed `json!` at an emit site still passes here. Two emitters publish
/// the typed payload itself (`overlay-control`, `app-storage-changed`); the
/// `locale` emit is pinned by a unit test in `lcu_client.rs`.
#[test]
fn typed_payloads_without_recorded_scenarios_roundtrip() {
    // lcu_client.rs, the LCU locale watcher — `{ "locale": … }`
    roundtrip::<LocalePayload>(&json!({ "locale": "de-DE" }));
    // shell_commands.rs — the backend's `state::OverlayControl` is this type.
    roundtrip::<OverlayControlPayload>(&json!({ "enabled": true, "revision": 3 }));
    // shell_commands.rs, the move-mode toggle — `{ "on": true }`
    roundtrip::<MoveModePayload>(&json!({ "on": true }));
    // hold_keys.rs, the key poll loop — `{ "key": …, "down": … }`
    roundtrip::<GlobalKeyPayload>(&json!({ "key": "F8", "down": true }));
    // storage.rs `publish_change` — a set carries the value; a removal
    // carries `value: null`.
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
}

#[test]
fn live_validity_distinguishes_legacy_from_a_reported_zero() {
    let (_, mut payload) = load_scenario("ingame-early")
        .into_iter()
        .find(|(event, _)| event == "live")
        .unwrap();
    let LivePayload::InGame(legacy) = roundtrip(&payload) else {
        panic!("expected a live snapshot")
    };
    assert_eq!(legacy.validity, None);
    payload["gold"] = json!(0.0);
    payload["validity"] = json!({"gold":true,"abilities":false,"scores":false});
    let LivePayload::InGame(current) = roundtrip(&payload) else {
        panic!("expected a live snapshot")
    };
    let validity = current.validity.unwrap();
    assert!(validity.gold && !validity.abilities && !validity.scores);
    assert_eq!(current.gold, 0.0);
    // A malformed block is "not validated", never a reason to drop the
    // whole snapshot: the game stays in-game and its other fields usable.
    payload["validity"]["scores"] = json!("false");
    let LivePayload::InGame(malformed) =
        serde_json::from_value::<LivePayload>(payload.clone()).expect("the snapshot still parses")
    else {
        panic!("a malformed validity keeps the in-game variant")
    };
    assert_eq!(malformed.validity, None);
    assert_eq!(malformed.items, current.items);
}

/// The backend writes the three game.cfg HUD values as `null` when game.cfg
/// has no usable value (`host.rs::minimap_hud`). Such a snapshot must still
/// parse as in-game, or the main window drops its in-game state, and the
/// nulls must survive re-serialization.
#[test]
fn a_live_snapshot_with_null_hud_values_stays_in_game() {
    let (_, mut payload) = load_scenario("ingame-early")
        .into_iter()
        .find(|(event, _)| event == "live")
        .expect("ingame-early records a live event");
    // The recorded scenarios carry `hud: null`; this is the backend's shape
    // for a game.cfg without the three HUD keys.
    payload["hud"] = json!({
        "gameClientRectPx": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
        "flipMinimap": null,
        "minimapScaleMilli": null,
        "globalScaleMilli": null
    });
    let snapshot: LivePayload =
        serde_json::from_value(payload.clone()).expect("a snapshot with null HUD values parses");
    assert!(
        matches!(snapshot, LivePayload::InGame(_)),
        "null HUD values keep the in-game variant"
    );
    roundtrip::<LivePayload>(&payload);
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

/// The typed `loading-screen` snapshot must read the recorded sessions, not
/// merely survive a lossless roundtrip of nothing: the live scenario carries
/// ten placed players, the ended one an inactive snapshot without players.
#[test]
fn loading_screen_scenarios_decode_into_the_typed_snapshot() {
    use companion_ipc::{LoadingLifecycle, LoadingPresentation, LoadingReason};

    let snapshot = |scenario: &str| -> LoadingScreenSnapshot {
        let (_, payload) = load_scenario(scenario)
            .into_iter()
            .find(|(event, _)| event == "loading-screen")
            .unwrap_or_else(|| panic!("{scenario} records a loading-screen event"));
        serde_json::from_value(payload).expect("the snapshot deserializes")
    };

    for scenario in ["loading-live", "loadscreen"] {
        let live = snapshot(scenario);
        assert!(live.active);
        assert_eq!((live.generation, live.revision), (1, 2));
        assert_eq!(live.lifecycle, LoadingLifecycle::Loading);
        assert_eq!(live.presentation, LoadingPresentation::Visible);
        assert_eq!(live.reason, None);
        assert_eq!(live.mode.as_deref(), Some("CLASSIC"));
        assert_eq!(live.players.len(), 10);
        assert_eq!(live.players.iter().filter(|p| p.is_self).count(), 1);
        assert!(
            live.players.iter().any(|p| p.champ_kda.is_some()),
            "the profile fields are typed, not dropped"
        );
    }

    let ended = snapshot("loading-ended");
    assert!(!ended.active);
    assert_eq!(ended.lifecycle, LoadingLifecycle::Ended);
    assert_eq!(ended.presentation, LoadingPresentation::Hidden);
    assert_eq!(ended.reason, Some(LoadingReason::SessionEnded));
    assert!(ended.players.is_empty());
}
