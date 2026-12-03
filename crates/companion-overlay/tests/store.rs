//! Oracle for `store::OverlayState`: one field per overlay event from
//! contract.md section 3, plus the receipt time `apply` records.
//!
//! `apply` is pure. These tests feed it events and read the fields back; they
//! never touch a clock of their own.

use std::time::Duration;

use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::store::{OverlayState, Received};
use serde_json::value::RawValue;
use serde_json::{json, Value};

fn event(name: EventName, payload: &str) -> AppEvent {
    AppEvent {
        name,
        payload: RawValue::from_string(payload.to_owned()).expect("payload is valid JSON"),
    }
}

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// A `relic-timers` snapshot of the shape ui/overlay.js accepts.
fn relic_snapshot(revision: u64) -> Value {
    json!({
        "schemaVersion": 1,
        "sessionKey": null,
        "revision": revision,
        "status": "off",
        "reason": null,
        "relics": (1..=4).map(|slot| json!({
            "id": format!("heal:{slot}"),
            "state": "unknown",
            "pickupGameTime": null,
            "nextSpawnGameTime": null,
            "assumption": null,
        })).collect::<Vec<_>>(),
        "observedAtUnixMs": null,
    })
}

fn relic_event(snapshot: &Value) -> AppEvent {
    event(EventName::RelicTimers, &snapshot.to_string())
}

fn relic_revision(state: &OverlayState) -> Option<u64> {
    state
        .relic_timers()
        .and_then(|relic| relic.value.raw["revision"].as_u64())
}

#[test]
fn a_fresh_store_has_received_nothing() {
    let state = OverlayState::new();
    assert!(state.live().is_none());
    assert!(state.locale().is_none());
    assert!(state.relic_timers().is_none());
    assert!(state.jungle_tracker().is_none());
    assert!(state.augment_selection().is_none());
    assert!(state.move_mode().is_none());
    assert!(state.overlay_control().is_none());
    assert!(state.global_key().is_none());
    assert!(state.loading_screen().is_none());
    assert!(state.app_storage_changed().is_none());
    assert!(state.prefs().get("overlayOpacity_v1").is_none());
}

#[test]
fn apply_records_each_overlay_event_with_its_receipt_time() {
    let mut state = OverlayState::new();
    // The augment consumer keeps nothing while the master switch is unknown.
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));

    let relic = relic_snapshot(3).to_string();
    let cases: [(EventName, &str, u64); 10] = [
        (EventName::Live, r#"{"inGame":false}"#, 1_000),
        (EventName::Locale, r#"{"locale":"de_DE"}"#, 1_100),
        (EventName::RelicTimers, &relic, 1_200),
        (EventName::JungleTracker, r#"{"revision":7}"#, 1_300),
        (
            EventName::AugmentSelection,
            r#"{"schemaVersion":1,"generation":1,"revision":1}"#,
            1_400,
        ),
        (EventName::MoveMode, r#"{"on":true}"#, 1_500),
        (
            EventName::OverlayControl,
            r#"{"enabled":true,"revision":2}"#,
            1_600,
        ),
        (EventName::GlobalKey, r#"{"key":"Tab","down":true}"#, 1_700),
        (EventName::LoadingScreen, r#"{"phase":"roster"}"#, 1_800),
        (
            EventName::AppStorageChanged,
            r#"{"key":"uiLang_v1","value":"de","sourceId":"main"}"#,
            1_900,
        ),
    ];

    for (name, payload, ms) in cases {
        state.apply(&event(name, payload), at(ms));
    }

    assert_eq!(state.live().map(Received::received_at), Some(at(1_000)));
    assert_eq!(state.locale().map(Received::received_at), Some(at(1_100)));
    assert_eq!(
        state.relic_timers().map(Received::received_at),
        Some(at(1_200))
    );
    assert_eq!(
        state.jungle_tracker().map(Received::received_at),
        Some(at(1_300))
    );
    assert_eq!(
        state.augment_selection().map(Received::received_at),
        Some(at(1_400))
    );
    assert_eq!(
        state.move_mode().map(Received::received_at),
        Some(at(1_500))
    );
    assert_eq!(
        state.overlay_control().map(Received::received_at),
        Some(at(1_600))
    );
    assert_eq!(
        state.global_key().map(Received::received_at),
        Some(at(1_700))
    );
    assert_eq!(
        state.loading_screen().map(Received::received_at),
        Some(at(1_800))
    );
    assert_eq!(
        state.app_storage_changed().map(Received::received_at),
        Some(at(1_900))
    );

    // The payload is kept as the event delivered it, not rebuilt.
    assert_eq!(
        state.locale().unwrap().value.locale.as_deref(),
        Some("de_DE")
    );
    assert_eq!(state.move_mode().unwrap().value.on, Some(true));
    assert_eq!(
        state.global_key().unwrap().value.key.as_deref(),
        Some("Tab")
    );
    assert_eq!(state.global_key().unwrap().value.down, Some(true));
    assert_eq!(state.overlay_control().unwrap().value.enabled, Some(true));
    assert_eq!(state.overlay_control().unwrap().value.revision, Some(2));
}

fn offer(revision: u64) -> AppEvent {
    event(
        EventName::AugmentSelection,
        &json!({ "schemaVersion": 1, "generation": 1, "revision": revision }).to_string(),
    )
}

#[test]
fn an_augment_snapshot_the_consumer_drops_renews_no_receipt() {
    // ui/overlay.js:901 — the listener hands the event to the consumer, whose
    // deadlines a dropped snapshot leaves alone; the receipt follows it.
    let mut state = OverlayState::new();
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    state.apply(&offer(5), at(100));
    state.apply(&offer(5), at(900));
    state.apply(&offer(4), at(950));
    assert_eq!(
        state.augment_selection().map(Received::received_at),
        Some(at(100)),
        "an equal and an older revision are dropped"
    );
    assert_eq!(
        state.augment_selection().unwrap().value.raw["revision"],
        json!(5)
    );
    state.apply(&offer(6), at(1_000));
    assert_eq!(
        state.augment_selection().map(Received::received_at),
        Some(at(1_000))
    );
}

#[test]
fn an_augment_snapshot_before_the_master_switch_is_known_is_not_kept() {
    // augment-selection.js:225 — the consumer is created disabled; a stream
    // that arrives first records its revision and buffers no cards.
    let mut state = OverlayState::new();
    state.apply(&offer(1), at(10));
    assert!(state.augment_selection().is_none());
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    state.apply(&offer(1), at(20));
    assert!(
        state.augment_selection().is_none(),
        "the revision was recorded, so the same one is not new"
    );
    state.apply(&offer(2), at(30));
    assert_eq!(
        state.augment_selection().map(Received::received_at),
        Some(at(30))
    );
}

#[test]
fn the_master_switch_tells_the_augment_consumer_in_event_order() {
    let mut state = OverlayState::new();
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    state.apply(&offer(1), at(10));
    assert!(
        state.augments().get(10.0).is_some(),
        "the consumer holds it"
    );
    // Off through an event: the offer is gone and the generation is closed.
    state.apply(
        &event(
            EventName::OverlayControl,
            r#"{"enabled":false,"revision":2}"#,
        ),
        at(20),
    );
    assert!(state.augments().get(20.0).is_none());
    state.apply(
        &event(
            EventName::OverlayControl,
            r#"{"enabled":true,"revision":3}"#,
        ),
        at(30),
    );
    state.apply(&offer(2), at(40));
    assert_eq!(
        state.augment_selection().map(Received::received_at),
        Some(at(10)),
        "the closed generation takes no more snapshots"
    );
}

#[test]
fn a_later_event_replaces_the_field_and_the_receipt_time() {
    let mut state = OverlayState::new();
    state.apply(&event(EventName::Locale, r#"{"locale":"en_US"}"#), at(100));
    state.apply(&event(EventName::Locale, r#"{"locale":"de_DE"}"#), at(500));

    let locale = state.locale().unwrap();
    assert_eq!(locale.value.locale.as_deref(), Some("de_DE"));
    assert_eq!(locale.received_at, at(500));
}

#[test]
fn only_a_higher_relic_revision_replaces_the_snapshot_and_its_receipt_time() {
    // ui/overlay.js:1023 — `s.revision <= relicHighwater` is dropped before
    // the state or the arrival time is touched.
    let mut state = OverlayState::new();
    state.apply(&relic_event(&relic_snapshot(5)), at(100));
    assert_eq!(relic_revision(&state), Some(5));

    for (revision, why) in [
        (5, "a duplicate"),
        (4, "an older revision"),
        (0, "revision 0"),
    ] {
        state.apply(&relic_event(&relic_snapshot(revision)), at(900));
        assert_eq!(
            state.relic_timers().unwrap().received_at,
            at(100),
            "{why} renews nothing"
        );
        assert_eq!(relic_revision(&state), Some(5), "{why} replaces nothing");
    }

    state.apply(&relic_event(&relic_snapshot(6)), at(1_200));
    assert_eq!(relic_revision(&state), Some(6));
    assert_eq!(state.relic_timers().unwrap().received_at, at(1_200));
}

#[test]
fn the_relic_highwater_is_the_highest_accepted_revision_not_the_last_one() {
    let mut state = OverlayState::new();
    let mut tracking = relic_snapshot(9);
    tracking["status"] = json!("tracking");
    state.apply(&relic_event(&tracking), at(100));
    // A snapshot that sets the stream off still raises the mark, so a late
    // revision 9 cannot bring the tracking state back.
    state.apply(&relic_event(&relic_snapshot(10)), at(200));
    state.apply(&relic_event(&tracking), at(300));
    assert_eq!(relic_revision(&state), Some(10));
    assert_eq!(state.relic_timers().unwrap().received_at, at(200));
}

#[test]
fn a_relic_snapshot_of_the_wrong_shape_is_dropped_and_raises_nothing() {
    // ui/overlay.js:1008 validRelicSnapshot, one defect at a time.
    type Damage = Box<dyn Fn(&mut Value)>;
    let defects: Vec<(&str, Damage)> = vec![
        ("an extra key", Box::new(|s| s["extra"] = json!(true))),
        (
            "a missing key",
            Box::new(|s| drop(s.as_object_mut().unwrap().remove("reason"))),
        ),
        (
            "schemaVersion 2",
            Box::new(|s| s["schemaVersion"] = json!(2)),
        ),
        (
            "a fractional revision",
            Box::new(|s| s["revision"] = json!(10.5)),
        ),
        (
            "a negative revision",
            Box::new(|s| s["revision"] = json!(-1)),
        ),
        (
            "a string revision",
            Box::new(|s| s["revision"] = json!("10")),
        ),
        (
            "an unsafe revision",
            Box::new(|s| s["revision"] = json!(9_007_199_254_740_992_u64)),
        ),
        (
            "an unknown status",
            Box::new(|s| s["status"] = json!("lost")),
        ),
        (
            "a numeric session key",
            Box::new(|s| s["sessionKey"] = json!(7)),
        ),
        ("a numeric reason", Box::new(|s| s["reason"] = json!(7))),
        (
            "a string observation",
            Box::new(|s| s["observedAtUnixMs"] = json!("1")),
        ),
        (
            "three rows",
            Box::new(|s| drop(s["relics"].as_array_mut().unwrap().pop())),
        ),
        (
            "a misnamed row",
            Box::new(|s| s["relics"][1]["id"] = json!("heal:9")),
        ),
        (
            "an unknown row state",
            Box::new(|s| s["relics"][0]["state"] = json!("maybe")),
        ),
        (
            "a string spawn time",
            Box::new(|s| s["relics"][2]["nextSpawnGameTime"] = json!("5")),
        ),
        (
            "an unknown assumption",
            Box::new(|s| s["relics"][3]["assumption"] = json!("guess")),
        ),
        (
            "an extra row key",
            Box::new(|s| s["relics"][0]["extra"] = json!(1)),
        ),
        ("an array", Box::new(|s| *s = json!([1, 2]))),
    ];
    for (why, damage) in defects {
        let mut state = OverlayState::new();
        state.apply(&relic_event(&relic_snapshot(5)), at(100));
        let mut snapshot = relic_snapshot(10);
        damage(&mut snapshot);
        state.apply(&relic_event(&snapshot), at(900));
        assert_eq!(relic_revision(&state), Some(5), "{why} replaces nothing");
        assert_eq!(state.relic_timers().unwrap().received_at, at(100), "{why}");

        // It did not raise the highwater either: revision 6 still lands.
        state.apply(&relic_event(&relic_snapshot(6)), at(1_000));
        assert_eq!(
            relic_revision(&state),
            Some(6),
            "{why} raised the highwater"
        );
    }
}

#[test]
fn a_relic_snapshot_with_numbers_the_js_accepts_is_taken() {
    // A whole number written with a fraction is still a safe integer in JS,
    // and a finite observation time is a number.
    let mut state = OverlayState::new();
    let mut snapshot = relic_snapshot(1);
    snapshot["observedAtUnixMs"] = json!(1_800_000_000_000_u64);
    snapshot["relics"][0]["pickupGameTime"] = json!(61.5);
    state.apply(
        &event(
            EventName::RelicTimers,
            &snapshot
                .to_string()
                .replace("\"revision\":1", "\"revision\":2.0"),
        ),
        at(100),
    );
    assert_eq!(
        state.relic_timers().unwrap().value.raw["revision"].as_f64(),
        Some(2.0)
    );
}

#[test]
fn an_event_the_overlay_does_not_consume_leaves_the_store_untouched() {
    let mut state = OverlayState::new();
    state.apply(&event(EventName::Locale, r#"{"locale":"de_DE"}"#), at(100));
    state.apply(
        &event(EventName::Status, r#"{"source":"lcu","state":"connected"}"#),
        at(200),
    );

    assert_eq!(state.locale().unwrap().received_at, at(100));
    assert!(state.live().is_none());
}

#[test]
fn app_storage_changed_feeds_the_pref_store() {
    let mut state = OverlayState::new();
    state.apply(
        &event(
            EventName::AppStorageChanged,
            r#"{"key":"overlayOpacity_v1","value":"70","sourceId":"main"}"#,
        ),
        at(100),
    );
    state.apply(
        &event(
            EventName::AppStorageChanged,
            r#"{"key":"uiLang_v1","value":"de","sourceId":"main"}"#,
        ),
        at(200),
    );

    assert_eq!(state.prefs().get("overlayOpacity_v1"), Some("70"));
    assert_eq!(state.prefs().get("uiLang_v1"), Some("de"));
    assert_eq!(
        state.app_storage_changed().unwrap().value.key.as_deref(),
        Some("uiLang_v1")
    );
}

/// The UI language is `I18N.getLang()` (ui/i18n.js:22): the stored
/// `uiLang_v1` while it is a language code, English otherwise. The client
/// `locale` event never becomes the UI language, so a German client with no
/// stored choice still reads English.
#[test]
fn the_ui_language_ignores_the_client_locale() {
    let mut state = OverlayState::new();
    state.apply(&event(EventName::Locale, r#"{"locale":"de_DE"}"#), at(100));
    assert_eq!(state.language(), "en", "no uiLang_v1: English");

    state.apply_storage_snapshot([("uiLang_v1", "ko")]);
    assert_eq!(state.language(), "ko", "a stored code wins");
}

#[test]
fn an_invalid_ui_language_value_reads_as_english() {
    for stored in ["xx", "de_DE", "DE", "", " de", "deutsch"] {
        let mut state = OverlayState::new();
        state.apply(&event(EventName::Locale, r#"{"locale":"de_DE"}"#), at(100));
        state.apply_storage_snapshot([("uiLang_v1", stored)]);
        assert_eq!(state.language(), "en", "{stored:?} is no language code");
    }
}

#[test]
fn a_ui_language_change_from_the_main_window_is_followed() {
    let mut state = OverlayState::new();
    state.apply_storage_snapshot([("uiLang_v1", "en")]);
    state.apply(
        &event(
            EventName::AppStorageChanged,
            r#"{"key":"uiLang_v1","value":"es","sourceId":"main"}"#,
        ),
        at(100),
    );
    assert_eq!(state.language(), "es");
}

#[test]
fn a_storage_snapshot_seeds_the_pref_store() {
    let mut state = OverlayState::new();
    state.apply_storage_snapshot([("overlayOpacity_v1", "40"), ("timers_v1", "0")]);

    assert_eq!(state.prefs().get("overlayOpacity_v1"), Some("40"));
    assert_eq!(state.prefs().get("timers_v1"), Some("0"));
}

#[test]
fn down_keys_follow_global_key_edges_and_reset_when_the_hold_config_changes() {
    let mut state = OverlayState::new();
    state.apply(
        &event(EventName::GlobalKey, r#"{"key":"Tab","down":true}"#),
        at(100),
    );
    state.apply(
        &event(EventName::GlobalKey, r#"{"key":"F8","down":true}"#),
        at(200),
    );
    assert!(state.down_keys().contains("Tab"));
    assert!(state.down_keys().contains("F8"));

    state.apply(
        &event(EventName::GlobalKey, r#"{"key":"Tab","down":false}"#),
        at(300),
    );
    assert!(!state.down_keys().contains("Tab"));
    assert!(state.down_keys().contains("F8"));

    // A missing key, or a payload that is not an edge, changes nothing.
    state.apply(&event(EventName::GlobalKey, r#"{"down":true}"#), at(400));
    assert!(state.down_keys().contains("F8"));

    // ui/overlay.js clears the down set when overlayHold_v1 changes: the
    // backend resets its poll and reports the baseline "no keys held".
    state.apply(
        &event(
            EventName::AppStorageChanged,
            r#"{"key":"overlayHold_v1","value":"{}","sourceId":"main"}"#,
        ),
        at(500),
    );
    assert!(state.down_keys().is_empty());
}

#[test]
fn the_master_switch_follows_the_revision_rule() {
    let mut state = OverlayState::new();
    assert!(!state.overlays_allowed());

    state.apply(
        &event(
            EventName::OverlayControl,
            r#"{"enabled":true,"revision":1}"#,
        ),
        at(100),
    );
    assert!(state.overlays_allowed());
    assert_eq!(state.overlay_control().unwrap().value.revision, Some(1));

    // An older reply must not override the newer event.
    state.apply(
        &event(
            EventName::OverlayControl,
            r#"{"enabled":false,"revision":1}"#,
        ),
        at(200),
    );
    assert!(state.overlays_allowed());

    state.apply(
        &event(
            EventName::OverlayControl,
            r#"{"enabled":false,"revision":2}"#,
        ),
        at(300),
    );
    assert!(!state.overlays_allowed());
}

#[test]
fn move_mode_requires_the_master_switch() {
    let mut state = OverlayState::new();
    state.apply(&event(EventName::MoveMode, r#"{"on":true}"#), at(100));
    // overlaysAllowed() && payload.on — without a snapshot the master is off.
    assert!(!state.moving());

    state.apply(
        &event(
            EventName::OverlayControl,
            r#"{"enabled":true,"revision":1}"#,
        ),
        at(200),
    );
    assert!(state.moving());

    state.apply(&event(EventName::MoveMode, r#"{"on":false}"#), at(300));
    assert!(!state.moving());
}

#[test]
fn the_revision_moves_with_a_change_and_not_with_a_frame_that_finds_nothing_to_do() {
    let mut state = OverlayState::new();
    assert_ne!(
        state.revision(),
        OverlayState::new().revision(),
        "two stores built apart never share a revision"
    );
    assert_eq!(
        state.clone().revision(),
        state.revision(),
        "a copy keeps it"
    );

    let before = state.revision();
    state.apply(&event(EventName::Live, r#"{"inGame":false}"#), at(100));
    assert_ne!(state.revision(), before, "an event changes the store");

    // What every frame does to the store, with nothing due and nothing new.
    let idle = state.revision();
    state.set_system_reduced_motion(false);
    state.set_window_origin(None);
    state.set_window_visible(true);
    state.set_loadscreen_shown(false);
    state.set_minimap_expiry(None);
    state.run_jungler(at(200));
    assert!(state.take_jungler_requests().is_empty());
    assert!(state.take_snapshot_requests().is_empty());
    assert!(state.take_route_requests().is_empty());
    assert_eq!(
        state.revision(),
        idle,
        "an idle frame leaves the store as it is"
    );

    state.set_loadscreen_shown(true);
    assert_ne!(
        state.revision(),
        idle,
        "the host showing the loadscreen is a change"
    );
}

#[test]
fn the_prefs_read_every_frame_follow_each_change_of_their_stored_value() {
    let mut state = OverlayState::new();
    let hold = |state: &OverlayState| {
        state
            .hold()
            .get("timers")
            .and_then(|entry| entry.key.clone())
    };
    assert_eq!(hold(&state), None);
    assert_eq!(state.relic_switch(), None);

    state.apply_storage_snapshot([
        (
            "overlayHold_v1",
            r#"{"timers":{"mode":"hold","key":"Tab"}}"#,
        ),
        ("relicTracker_v1", r#"{"enabled":true}"#),
        ("overlayPanelPos_v1", r#"{"skills":{"x":10,"y":20}}"#),
    ]);
    assert_eq!(hold(&state).as_deref(), Some("Tab"));
    assert_eq!(state.relic_switch(), Some(true));
    assert_eq!(state.panel_positions()["skills"]["x"], json!(10));

    // A change made in the main window.
    state.apply(
        &event(
            EventName::AppStorageChanged,
            r#"{"key":"overlayHold_v1","value":"{\"timers\":{\"mode\":\"hold\",\"key\":\"F1\"}}","sourceId":"main"}"#,
        ),
        at(100),
    );
    assert_eq!(hold(&state).as_deref(), Some("F1"));

    // The overlay's own write, and its roll-back when the host refuses it.
    let mutation = state
        .prefs_mut()
        .set_item("relicTracker_v1", r#"{"enabled":false}"#)
        .expect("a new value is a write");
    assert_eq!(state.relic_switch(), Some(false));
    state.prefs_mut().write_failed(&mutation.ticket);
    assert_eq!(state.relic_switch(), Some(true));

    state
        .prefs_mut()
        .set_item("minimapCalibration_v1", "not json");
    assert!(state.minimap_calibrations().corrupt);
    state.prefs_mut().remove_item("minimapCalibration_v1");
    assert!(!state.minimap_calibrations().corrupt);
}

#[test]
fn a_pref_read_every_frame_is_parsed_once_per_stored_value() {
    // The gates, the panel positions and the calibrations are read on every
    // frame; between two changes of the stored text they hand out the same
    // parsed value.
    let mut state = OverlayState::new();
    let first = state.minimap_calibrations();
    assert!(
        std::sync::Arc::ptr_eq(&first, &state.minimap_calibrations()),
        "the same stored text is parsed once"
    );

    state.apply(
        &event(
            EventName::AppStorageChanged,
            r#"{"key":"minimapCalibration_v1","value":"{\"11:Default:2560:1440:100:100:0\":{}}","sourceId":"main"}"#,
        ),
        at(100),
    );
    let second = state.minimap_calibrations();
    assert!(
        !std::sync::Arc::ptr_eq(&first, &second),
        "a new stored text is read again"
    );
    assert!(second
        .table()
        .contains_key("11:Default:2560:1440:100:100:0"));
    assert!(
        std::sync::Arc::ptr_eq(&second, &state.minimap_calibrations()),
        "and then it is parsed once, too"
    );
}
