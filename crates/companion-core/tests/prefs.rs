//! Golden test for the `prefs` module: every scenario in
//! `tests/golden/prefs.json` (recorded from the running ui/storage.js) must
//! be reproduced by the Rust `PrefStore`. Plus the contract-key count test
//! and the typed read/write round trips.

mod common;

use common::{check, load_golden};
use companion_core::prefs::{
    hold_config_for, keys, BuildHotkeys, HoldConfig, HoldMode, LoadingCalibration, OverlayHold,
    OverlayHoldEntry, PrefStore, RemoteChange, StorageChange, WriteCommand, WriteTicket,
    WRITE_FAILURE_MESSAGE,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

#[test]
fn a_foreign_confirmation_invalidates_only_its_keys_snapshot_even_at_the_same_value() {
    let mut store = PrefStore::with_snapshot("main", [("profile", "old")]);
    let old = store.key_revision("profile");
    let other = store.key_revision("other");
    let confirmation = RemoteChange {
        key: "profile".into(),
        value: Some("old".into()),
        source_id: "overlay".into(),
    };
    assert_eq!(store.apply_remote_change(&confirmation), None);
    assert_ne!(store.key_revision("profile"), old);
    assert_eq!(store.key_revision("other"), other);
}

#[test]
fn progress_requires_explicit_opt_in_and_rolls_back_failed_writes() {
    let mut store = PrefStore::new("main");
    assert!(!store.live_progress());
    for value in ["0", "true", " 1", "01", ""] {
        let corrupt = PrefStore::with_snapshot("main", [(keys::LIVE_PROGRESS_V1, value)]);
        assert!(!corrupt.live_progress());
    }
    let enable = store.set_item(keys::LIVE_PROGRESS_V1, "1").unwrap();
    assert!(store.live_progress());
    store.write_failed(&enable.ticket);
    assert!(!store.live_progress());
    let mut restored = PrefStore::with_snapshot("main", [(keys::LIVE_PROGRESS_V1, "1")]);
    assert!(restored.live_progress());
    let disable = restored.set_item(keys::LIVE_PROGRESS_V1, "0").unwrap();
    assert!(!restored.live_progress());
    restored.write_failed(&disable.ticket);
    assert!(restored.live_progress());
}

#[test]
fn prefs_reproduce_the_storage_js_golden() {
    // Porting contract (ticket 19): snapshot load, write-through, remote
    // changes, own echoes, pending-write priority and failed-write rollback.
    check(&load_golden("prefs"), 14, |case| {
        // All prefs scenarios record through the FixedDate bridge (see
        // cases/prefs.mjs).
        assert_eq!(
            case.function, "Date.__prefsOracle",
            "prefs golden cases record the oracle dispatcher"
        );
        dispatch(case)
    });
}

/// Replays the scenario (config + op list) against the Rust store and builds
/// the same observation the JS harness recorded: backend calls, change log,
/// persistence-error keys, get results and the flush failure message.
fn dispatch(case: &common::GoldenCase) -> Value {
    let args = case.args.as_array().expect("args is a JSON array");
    let config = &args[0];
    let ops = args[1].as_array().expect("args[1] lists the ops");
    let source_id = config["sourceId"].as_str().expect("config names sourceId");
    let snapshot: BTreeMap<String, String> =
        serde_json::from_value(config["snapshot"].clone()).expect("snapshot is a string map");
    let write_failure = config["writeFailure"].as_str();
    let remote_during_init: Option<RemoteChange> =
        serde_json::from_value(config["remoteDuringInit"].clone()).expect("init change parses");

    let mut store = PrefStore::with_snapshot(source_id, snapshot);
    // The init invoke of the JS harness: the legacy store reads empty and
    // succeeds, so the handshake carries an empty entry map.
    let mut calls = vec![json!({
        "command": "storage_initialize",
        "args": { "legacyEntries": {}, "legacyReadSucceeded": true },
    })];
    let mut changes: Vec<Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut gets = Map::new();
    let mut flush_error: Option<String> = None;
    let mut issued: Vec<WriteTicket> = Vec::new();
    let mut failures = 0u32;

    for op in ops {
        let op = op.as_array().expect("op is an array");
        let name = op[0].as_str().expect("op names the operation");
        match name {
            "init" => {
                // The JS harness dispatches this change inside
                // storage_initialize; it is buffered until the snapshot is
                // loaded and then applied — op order does the same here.
                if let Some(remote) = &remote_during_init {
                    record_change(&mut changes, store.apply_remote_change(remote));
                }
            }
            "setItem" => {
                let key = op[1].as_str().expect("setItem takes a key");
                let value = op[2].as_str().expect("setItem takes a string value");
                if let Some(mutation) = store.set_item(key, value) {
                    record_change(&mut changes, Some(mutation.change));
                    calls.push(call_record(&mutation.write, source_id));
                    issued.push(mutation.ticket);
                }
            }
            "removeItem" => {
                let key = op[1].as_str().expect("removeItem takes a key");
                if let Some(mutation) = store.remove_item(key) {
                    record_change(&mut changes, Some(mutation.change));
                    calls.push(call_record(&mutation.write, source_id));
                    issued.push(mutation.ticket);
                }
            }
            "get" => {
                let key = op[1].as_str().expect("get takes a key");
                gets.insert(
                    key.to_owned(),
                    store.get(key).map(Value::from).unwrap_or(Value::Null),
                );
            }
            "remote" => {
                let payload: RemoteChange =
                    serde_json::from_value(op[1].clone()).expect("remote payload parses");
                record_change(&mut changes, store.apply_remote_change(&payload));
            }
            "flush" => {
                // The serial write queue drains in issue order; the
                // configured failures hit the oldest completions first.
                for ticket in issued.drain(..) {
                    let fails = match write_failure {
                        Some("all") => true,
                        Some("first") => {
                            failures += 1;
                            failures == 1
                        }
                        _ => false,
                    };
                    let change = if fails {
                        store.write_failed(&ticket)
                    } else {
                        store.write_succeeded(&ticket);
                        None
                    };
                    record_change(&mut changes, change);
                }
                let drained = store.take_write_errors();
                if !drained.is_empty() {
                    errors.extend(drained);
                    flush_error = Some(WRITE_FAILURE_MESSAGE.to_owned());
                }
            }
            other => panic!("case {}: no dispatcher for op {other}", case.id),
        }
    }

    json!({
        "calls": calls,
        "changes": changes,
        "errors": errors,
        "gets": gets,
        "flushError": flush_error,
    })
}

fn call_record(write: &WriteCommand, source_id: &str) -> Value {
    match write {
        WriteCommand::Set { key, value } => json!({
            "command": write.command(),
            "args": { "key": key, "value": value, "sourceId": source_id },
        }),
        WriteCommand::Remove { key } => json!({
            "command": write.command(),
            "args": { "key": key, "sourceId": source_id },
        }),
    }
}

fn record_change(changes: &mut Vec<Value>, change: Option<StorageChange>) {
    if let Some(change) = change {
        changes.push(json!([change.key, change.old_value, change.new_value]));
    }
}

#[test]
fn every_contract_key_exists_exactly_once() {
    // contract.md section 4, spelled as in the table. Sorted equality with a
    // duplicate-free list proves each key is declared exactly once.
    let contract = [
        "timers_v1",
        "inhibitors_v1",
        "skills_v1",
        "itemdiff_v1",
        "wards_v1",
        "jungleRoute_v1",
        "mayhemTier_v1",
        "itemProgress_v1",
        "overlayOpacity_v1",
        "overlayHold_v1",
        "overlayItemMode_v1",
        "targetMode_v1",
        "buildHotkeys_v1",
        "overlayPanelPos_v1",
        "overlayRenderer_v1",
        "minimapCalibration_v1",
        "minimapDuration_v1",
        "loadingCalibration_v1",
        "lsField_<field>",
        "jungleTracker_v1",
        "relicTracker_v1",
        "riotApiKey_v1",
        "parsebotApiKey_v1",
        "uiLang_v1",
        "recRegion_v1",
        "recTier_v1",
        "recProvider_v1",
        "mode_v1",
        "locale_v1",
        "builds_v2",
        "skips_v1",
        "skillOrder_v1",
        "flexTarget_v1",
        "currentChamp",
        "lastChamp_v1",
        "favChamps_v1",
        "quickPickOpen_v1",
        "liveLayout_v1",
        "liveHidden_v1",
        "settingsSubtab_v3",
        "recElem_<elem>_v1",
        "onboarded_v1",
        "uiAnim_v1",
        "uiAutoscale_v1",
        "uiTheme_v1",
        "uiVariant_v1",
        "themeTight_v1",
        "profile_own_account_v1",
        "profile_favorites_v1",
        "profile_recent_accounts_v1",
        "profile_cache_v1_<puuid>",
        "petSettings_v1",
        "petBond_v1",
        "minimizeTray_v1",
        "autoStart_v1",
        "patchSeen_v1",
        "championNotes_v1",
        "overlayProfiles_v1",
        "liveProgress_v1",
    ];
    assert_eq!(contract.len(), 59, "the preference catalog lists 59 keys");
    let mut catalog: Vec<&str> = keys::KEYS.to_vec();
    catalog.sort_unstable();
    let mut expected: Vec<&str> = contract.to_vec();
    expected.sort_unstable();
    assert_eq!(catalog, expected, "the key catalog must match contract.md");

    // The parametric families build the exact runtime spellings.
    assert_eq!(keys::ls_field("summary"), "lsField_summary");
    assert_eq!(keys::rec_elem("builds"), "recElem_builds_v1");
    assert_eq!(
        companion_core::rec_model::element_key("builds"),
        "recElem_builds_v1",
        "the recommendation switches use the registry's key"
    );
    assert_eq!(keys::profile_cache("puuid-1"), "profile_cache_v1_puuid-1");
}

#[test]
fn live_progress_is_strictly_opt_in() {
    let mut store = PrefStore::new("test-window");
    assert!(!store.live_progress());
    store.set_item(keys::LIVE_PROGRESS_V1, "yes");
    assert!(!store.live_progress());
    store.set_item(keys::LIVE_PROGRESS_V1, "1");
    assert!(store.live_progress());
}

#[test]
fn retired_renderer_values_load_unchanged_from_old_snapshots() {
    for value in ["webview", "native", "", "unexpected", "{not-json"] {
        let store = PrefStore::with_snapshot("test-window", [(keys::OVERLAY_RENDERER_V1, value)]);
        assert_eq!(store.get(keys::OVERLAY_RENDERER_V1), Some(value));
        assert_eq!(
            store.entries().collect::<Vec<_>>(),
            [(keys::OVERLAY_RENDERER_V1, value)]
        );
    }
}

#[test]
fn desktop_shell_switches_are_off_until_written() {
    // Both switches are off until written (the tray and autostart shells
    // read them); an absent key must read as off, and the spelling is the
    // contract.
    assert_eq!(keys::MINIMIZE_TRAY_V1, "minimizeTray_v1");
    assert_eq!(keys::AUTO_START_V1, "autoStart_v1");

    let mut store = PrefStore::new("test-window");
    for key in [keys::MINIMIZE_TRAY_V1, keys::AUTO_START_V1] {
        assert_eq!(store.get_bool(key), None, "absent reads as the default");
        let mutation = store.set_item(key, "1").expect("the switch writes");
        assert_eq!(
            mutation.write,
            WriteCommand::Set {
                key: key.to_owned(),
                value: "1".to_owned()
            }
        );
        assert_eq!(store.get_bool(key), Some(true));
    }
}

fn change(value: Option<&str>, source_id: &str) -> RemoteChange {
    RemoteChange {
        key: keys::OVERLAY_OPACITY_V1.to_owned(),
        value: value.map(str::to_owned),
        source_id: source_id.to_owned(),
    }
}

/// The answer to a write and the write's own echo reach the store on separate
/// paths. When the answer comes first, the late echo belongs to that write: it
/// must not retire the next write, whose value still wins over a foreign
/// change until it is persisted.
#[test]
fn a_late_echo_of_a_confirmed_write_keeps_the_next_write_pending() {
    let key = keys::OVERLAY_OPACITY_V1;
    let mut store = PrefStore::with_snapshot("main", [(key, "55")]);
    let first = store.set_item(key, "60").expect("a write").ticket;
    let second = store.set_item(key, "80").expect("a write").ticket;
    store.write_succeeded(&first);
    assert_eq!(store.apply_remote_change(&change(Some("60"), "main")), None);
    assert_eq!(
        store.apply_remote_change(&change(Some("90"), "other-window")),
        None,
        "the second write is still on its way"
    );
    assert_eq!(store.get(key), Some("80"));
    // Its echo arrives before its answer this time: the echo retires it and
    // the answer finds nothing left to do.
    assert_eq!(store.apply_remote_change(&change(Some("80"), "main")), None);
    store.write_succeeded(&second);
    let foreign = store.apply_remote_change(&change(Some("90"), "other-window"));
    assert_eq!(
        foreign.and_then(|change| change.new_value).as_deref(),
        Some("90")
    );
    // A removal and its echo settle the same way.
    let removal = store.remove_item(key).expect("a removal").ticket;
    store.write_succeeded(&removal);
    assert_eq!(store.apply_remote_change(&change(None, "main")), None);
    let restored = store.apply_remote_change(&change(Some("70"), "other-window"));
    assert_eq!(
        restored.and_then(|change| change.new_value).as_deref(),
        Some("70")
    );
}

/// An own echo whose value is not the one the oldest pending write stores
/// belongs to no pending write (one abandoned before the host answered still
/// lands): the pending write keeps its priority.
#[test]
fn an_own_echo_of_another_value_leaves_the_pending_write_alone() {
    let key = keys::OVERLAY_OPACITY_V1;
    let mut store = PrefStore::with_snapshot("main", [(key, "55")]);
    let abandoned = store.set_item(key, "60").expect("a write").ticket;
    assert_eq!(
        store.write_failed(&abandoned),
        Some(StorageChange {
            key: key.to_owned(),
            old_value: Some("60".to_owned()),
            new_value: Some("55".to_owned()),
        })
    );
    store.set_item(key, "80").expect("a write");
    assert_eq!(store.apply_remote_change(&change(Some("60"), "main")), None);
    assert_eq!(
        store.apply_remote_change(&change(Some("90"), "other-window")),
        None,
        "the write of 80 is still pending"
    );
    assert_eq!(store.get(key), Some("80"));
}

/// A conflict rolls the ticket back like a failure but records nothing:
/// the losing writer adopts the winner's value from a fresh snapshot
/// instead of treating the loss as a storage failure.
#[test]
fn a_conflict_rolls_back_without_recording_a_failure() {
    let key = keys::OVERLAY_PROFILES_V1;
    let mut store = PrefStore::with_snapshot("main", [(key, "mine")]);
    let ticket = store.set_item(key, "ours").expect("a write").ticket;
    assert_eq!(
        store.write_conflict(&ticket),
        Some(StorageChange {
            key: key.to_owned(),
            old_value: Some("ours".to_owned()),
            new_value: Some("mine".to_owned()),
        })
    );
    assert_eq!(store.get(key), Some("mine"));
    assert!(store.take_write_errors().is_empty());
    // The winner's value then arrives like a foreign change (the snapshot
    // adoption the app does after a conflict).
    let adopted = store.apply_remote_change(&RemoteChange {
        key: key.to_owned(),
        value: Some("theirs".to_owned()),
        source_id: "overlay".to_owned(),
    });
    assert_eq!(
        adopted.and_then(|change| change.new_value).as_deref(),
        Some("theirs")
    );
}

#[test]
fn entries_list_the_visible_map_in_key_order() {
    let mut store = PrefStore::with_snapshot("test-window", [("b", "2"), ("a", "1")]);
    store.set_item("c", "3");
    store.remove_item("b");
    assert_eq!(
        store.entries().collect::<Vec<_>>(),
        vec![("a", "1"), ("c", "3")]
    );
}

#[test]
fn typed_reads_round_trip_the_documented_shapes() {
    let mut store = PrefStore::new("test-window");

    store.set_item(keys::TIMERS_V1, "1");
    assert_eq!(store.get_bool(keys::TIMERS_V1), Some(true));
    assert_eq!(store.get_bool(keys::WARDS_V1), None);
    store.set_item(keys::SKILLS_V1, "on");
    assert_eq!(
        store.get_bool(keys::SKILLS_V1),
        None,
        "only \"1\"/\"0\" are bools"
    );

    store.set_item(keys::OVERLAY_OPACITY_V1, "55");
    assert_eq!(store.get_number(keys::OVERLAY_OPACITY_V1), Some(55.0));
    assert_eq!(store.get_number(keys::MINIMAP_DURATION_V1), None);

    // The shape ui/shared.js `loadingCalibration()` reads and
    // ui/loading-view.js writes: the switch plus scale/x/y in percent.
    let calibration = LoadingCalibration {
        enabled: true,
        scale: 80.0,
        x: -12.5,
        y: 3.25,
    };
    store.set_item(
        keys::LOADING_CALIBRATION_V1,
        &serde_json::to_string(&calibration).expect("the calibration serializes"),
    );
    assert_eq!(
        store.get_json::<LoadingCalibration>(keys::LOADING_CALIBRATION_V1),
        Some(calibration)
    );
    assert_eq!(
        store.get(keys::LOADING_CALIBRATION_V1),
        Some(r#"{"enabled":true,"scale":80.0,"x":-12.5,"y":3.25}"#)
    );
    // A value written with fields missing reads with the reader's defaults
    // (scale 100 %, no offset), not with zeros.
    store.set_item(keys::LOADING_CALIBRATION_V1, r#"{"enabled":true}"#);
    assert_eq!(
        store.get_json::<LoadingCalibration>(keys::LOADING_CALIBRATION_V1),
        Some(LoadingCalibration {
            enabled: true,
            scale: 100.0,
            x: 0.0,
            y: 0.0,
        })
    );

    // A corrupt value reads as None and the store does not mutate on read
    // (the remove-on-corrupt of readJSON stays a UI decision).
    store.set_item(keys::RELIC_TRACKER_V1, "{not json");
    assert_eq!(store.get_json::<Value>(keys::RELIC_TRACKER_V1), None);
    assert_eq!(store.get(keys::RELIC_TRACKER_V1), Some("{not json"));
}

#[test]
fn hold_and_hotkey_defaults_match_the_ui_helpers() {
    let mut hold: OverlayHold = BTreeMap::new();
    // A missing or corrupt entry defaults to hold on Tab.
    assert_eq!(
        hold_config_for(&hold, "timers"),
        HoldConfig {
            mode: HoldMode::Hold,
            key: "Tab".to_owned()
        }
    );
    hold.insert(
        "timers".to_owned(),
        OverlayHoldEntry {
            mode: Some("always".to_owned()),
            key: None,
        },
    );
    assert_eq!(hold_config_for(&hold, "timers").mode, HoldMode::Always);
    assert_eq!(hold_config_for(&hold, "timers").key, "Tab");

    let hotkeys = BuildHotkeys {
        previous: "Tab".to_owned(),
        next: "Tab".to_owned(),
    };
    assert_eq!(hotkeys.normalized().next, "");
    let hotkeys = BuildHotkeys {
        previous: "Tab".to_owned(),
        next: "F2".to_owned(),
    };
    assert_eq!(hotkeys.normalized().next, "F2");
}
