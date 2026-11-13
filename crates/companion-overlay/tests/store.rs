//! Oracle for `store::OverlayState`: one field per overlay event from
//! contract.md section 3, plus the receipt time `apply` records.
//!
//! `apply` is pure. These tests feed it events and read the fields back; they
//! never touch a clock of their own.

use std::time::Duration;

use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::store::{OverlayState, Received};
use serde_json::value::RawValue;

fn event(name: EventName, payload: &str) -> AppEvent {
    AppEvent {
        name,
        payload: RawValue::from_string(payload.to_owned()).expect("payload is valid JSON"),
    }
}

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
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

    let cases: [(EventName, &str, u64); 10] = [
        (EventName::Live, r#"{"inGame":false}"#, 1_000),
        (EventName::Locale, r#"{"locale":"de_DE"}"#, 1_100),
        (
            EventName::RelicTimers,
            r#"{"schemaVersion":1,"revision":3}"#,
            1_200,
        ),
        (EventName::JungleTracker, r#"{"revision":7}"#, 1_300),
        (EventName::AugmentSelection, r#"{"offerId":4}"#, 1_400),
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
