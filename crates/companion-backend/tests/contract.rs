//! Contract of the in-process backend: every command of `companion-ipc` is
//! callable by name with JSON arguments, the argument names are the ones the UI
//! (and its preview mock) send, and the event stream carries what the commands
//! publish.

use companion_backend::inproc::{argument_names, InProcBackend};
use companion_backend::startup;
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName, EventName};
use futures_util::{Stream, StreamExt};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};
use std::pin::pin;
use std::time::Duration;

/// `src-tauri/src/main.rs` and `commands.rs` register this many commands; the
/// enum, its `ALL` table and the dispatch must agree with it.
const COMMAND_COUNT: usize = 62;

/// Commands the empty-arguments run must not execute: they write `game.cfg`
/// or reach the network, which a unit test has no business doing (the
/// league-client rule and a machine without internet). They still go through
/// `argument_names`, and the compiler guarantees their dispatch arm exists.
const NOT_EXECUTED: [CommandName; 7] = [
    CommandName::SetBorderlessWindowed,
    CommandName::RestoreGameConfig,
    CommandName::CheckUpdate,
    CommandName::GetMayhemTiers,
    CommandName::GetSeasonRanks,
    CommandName::GetItemDb,
    CommandName::GetStaticMeta,
];

/// Commands the UI may call with `{}`: no arguments, or only optional ones.
/// Every other command must refuse an empty object as an argument error.
const ACCEPTS_EMPTY_ARGUMENTS: [CommandName; 22] = [
    CommandName::GetOverlayControl,
    CommandName::GetLoadscreenEnabled,
    CommandName::GetLoadscreenLiveEnabled,
    CommandName::GetLoadscreenLiveOnlyEnabled,
    CommandName::ReplayRuntimeSnapshot,
    CommandName::CheckGameConfig,
    CommandName::GetGameWindowMode,
    CommandName::SetBorderlessWindowed,
    CommandName::RestoreGameConfig,
    CommandName::GetAugmentSelectionSnapshot,
    CommandName::GetJungleTrackerSnapshot,
    CommandName::DetectJungleTrackerCalibration,
    CommandName::GetRelicTimersSnapshot,
    CommandName::GetProfile,
    CommandName::SyncMatchHistory,
    CommandName::GetMayhemTiers,
    CommandName::CheckUpdate,
    CommandName::ExportSettings,
    CommandName::GetSeasonRanks,
    CommandName::GetCollection,
    CommandName::GetItemDb,
    CommandName::GetStaticMeta,
];

/// Commands only the preview mock knows (the Tauri app version it reports is
/// not a Rust command).
const MOCK_ONLY: [&str; 1] = ["get_app_version"];

fn backend_in(dir: &tempfile::TempDir) -> InProcBackend {
    InProcBackend::headless(
        dir.path().join("config"),
        dir.path().join("cache"),
        "0.0.0-test",
        tokio::runtime::Handle::current(),
    )
}

async fn next_event(stream: &mut (impl Stream<Item = AppEvent> + Unpin)) -> AppEvent {
    tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("an event arrives within five seconds")
        .expect("the event stream stays open")
}

fn payload(event: &AppEvent) -> Value {
    serde_json::from_str(event.payload.get()).expect("event payloads are JSON")
}

#[test]
fn the_dispatch_covers_every_command_of_the_ipc_crate() {
    assert_eq!(CommandName::ALL.len(), COMMAND_COUNT);
    let distinct: BTreeSet<_> = CommandName::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(distinct.len(), COMMAND_COUNT, "no command listed twice");
    // `argument_names` is an exhaustive match over the same dispatch table; a
    // variant without an arm would not compile, and one with a wrong argument
    // struct shows up in the tests below.
    for cmd in CommandName::ALL {
        let names = argument_names(cmd);
        assert!(
            names.iter().all(|name| !name.contains('_')),
            "{cmd}: argument names are camelCase, got {names:?}"
        );
    }
}

#[tokio::test]
async fn every_command_with_empty_arguments_gives_a_result_or_an_argument_error() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    let accepting: HashSet<_> = ACCEPTS_EMPTY_ARGUMENTS.iter().copied().collect();
    let mut executed = 0;
    for cmd in CommandName::ALL {
        if NOT_EXECUTED.contains(&cmd) {
            continue;
        }
        executed += 1;
        let outcome = backend.invoke(cmd, json!({})).await;
        if let Err(message) = &outcome {
            assert!(
                !message.contains("unknown command"),
                "{cmd} is not dispatched: {message}"
            );
        }
        let argument_error =
            matches!(&outcome, Err(message) if message.starts_with("invalid args"));
        assert_eq!(
            argument_error,
            !accepting.contains(&cmd),
            "{cmd}: expected an argument error exactly when it has required arguments, got {outcome:?}"
        );
        // The field the binding misses is one the command lists as its own.
        if let Err(message) = &outcome {
            if let Some(missing) = message.split("missing field `").nth(1) {
                let missing = missing.split('`').next().unwrap();
                assert!(
                    argument_names(cmd).contains(&missing),
                    "{cmd}: binds `{missing}` but lists {:?}",
                    argument_names(cmd)
                );
            }
        }
    }
    assert_eq!(executed, COMMAND_COUNT - NOT_EXECUTED.len());
}

#[tokio::test]
async fn null_arguments_count_as_an_empty_object() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    let control = backend
        .invoke(CommandName::GetOverlayControl, Value::Null)
        .await
        .unwrap();
    assert_eq!(control, json!({ "enabled": true, "revision": 0 }));
}

#[tokio::test]
async fn an_argument_must_be_the_camel_case_name_tauri_accepts() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    // Tauri renames `my_champion_id` to `myChampionId`; the snake_case spelling
    // is not an argument of the command.
    let accepted = backend
        .invoke(
            CommandName::GetDraftIntel,
            json!({ "myChampionId": 103, "allyIds": [], "enemyIds": [] }),
        )
        .await;
    assert!(accepted.is_ok(), "{accepted:?}");
    let refused = backend
        .invoke(
            CommandName::GetDraftIntel,
            json!({ "my_champion_id": 103, "ally_ids": [], "enemy_ids": [] }),
        )
        .await
        .unwrap_err();
    assert!(refused.starts_with("invalid args"), "{refused}");
    assert!(refused.contains("get_draft_intel"), "{refused}");
    assert!(refused.contains("myChampionId"), "{refused}");
}

#[tokio::test]
async fn non_object_arguments_are_an_argument_error() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    let error = backend
        .invoke(CommandName::GetOverlayControl, json!([1, 2]))
        .await
        .unwrap_err();
    assert!(error.starts_with("invalid args"), "{error}");
}

#[tokio::test]
async fn a_command_error_keeps_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    let error = backend
        .invoke(
            CommandName::SetLoadscreenLiveOnlyEnabled,
            json!({ "enable": true }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error,
        "Die Ladebildschirm-Ansicht im Live-Tab muss zuerst aktiviert werden."
    );
}

/// The names the preview mock reads are the contract the UI was written
/// against. The list comes from `tools/oracle/export-command-args.mjs`.
#[test]
fn the_argument_names_of_the_preview_mock_are_accepted() {
    let exported: Value =
        serde_json::from_str(include_str!("fixtures/mock-command-args.json")).unwrap();
    let handlers = exported["handlers"].as_array().expect("handlers list");
    let mut checked = 0;
    let mut unmatched = BTreeSet::new();
    for handler in handlers {
        let commands: Vec<&str> = handler["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        let known: Vec<CommandName> = commands
            .iter()
            .filter_map(|name| name.parse().ok())
            .collect();
        unmatched.extend(
            commands
                .iter()
                .filter(|name| name.parse::<CommandName>().is_err())
                .copied(),
        );
        for name in handler["args"].as_array().unwrap() {
            let name = name.as_str().unwrap();
            // A handler that serves several commands reads the union of their
            // arguments, so each name must belong to at least one of them.
            if known.is_empty() {
                continue;
            }
            assert!(
                known.iter().any(|cmd| argument_names(*cmd).contains(&name)),
                "the mock reads `{name}` for {commands:?}; the backend accepts {:?}",
                known
                    .iter()
                    .map(|cmd| (cmd.as_str(), argument_names(*cmd)))
                    .collect::<Vec<_>>()
            );
            checked += 1;
        }
    }
    assert_eq!(unmatched, BTreeSet::from(MOCK_ONLY));
    assert!(checked >= 20, "the mock export lists {checked} names only");
}

/// Every command the mock serves exists in the backend and the other way
/// round, so a command added on one side shows up here.
#[test]
fn the_preview_mock_and_the_backend_serve_the_same_commands() {
    let exported: Value =
        serde_json::from_str(include_str!("fixtures/mock-command-args.json")).unwrap();
    let in_mock: BTreeSet<&str> = exported["handlers"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|handler| handler["commands"].as_array().unwrap())
        .map(|name| name.as_str().unwrap())
        .filter(|name| !MOCK_ONLY.contains(name))
        .collect();
    let in_backend: BTreeSet<&str> = CommandName::ALL.iter().map(|cmd| cmd.as_str()).collect();
    assert_eq!(in_mock, in_backend);
}

#[tokio::test]
async fn storage_set_reaches_the_event_stream_with_the_same_key() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    startup::init_storage(&backend).expect("storage initializes in the config directory");
    let mut events = pin!(backend.subscribe());

    backend
        .invoke(
            CommandName::StorageSet,
            json!({ "key": "uiLang_v1", "value": "de", "sourceId": "contract-test" }),
        )
        .await
        .expect("storage_set succeeds");

    let event = next_event(&mut events).await;
    assert_eq!(event.name, EventName::AppStorageChanged);
    assert_eq!(
        payload(&event),
        json!({ "key": "uiLang_v1", "value": "de", "sourceId": "contract-test" })
    );

    // The value went through to SQLite, not only to the stream.
    let stored = backend
        .invoke(
            CommandName::StorageInitialize,
            json!({ "legacyEntries": {}, "legacyReadSucceeded": true }),
        )
        .await
        .unwrap();
    assert_eq!(stored["uiLang_v1"], "de");
}

#[tokio::test]
async fn the_master_switch_persists_and_publishes_through_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    startup::init_storage(&backend).unwrap();
    let mut events = pin!(backend.subscribe());

    let control = backend
        .invoke(CommandName::SetOverlayControl, json!({ "enabled": false }))
        .await
        .unwrap();
    assert_eq!(control, json!({ "enabled": false, "revision": 1 }));
    assert_eq!(
        backend
            .invoke(CommandName::GetOverlayControl, json!({}))
            .await
            .unwrap(),
        control
    );

    let mut seen = Vec::new();
    while !seen.contains(&EventName::OverlayControl) {
        seen.push(next_event(&mut events).await.name);
    }
    let settings = std::fs::read_to_string(dir.path().join("config").join("settings.json"))
        .expect("the switch is persisted in the config directory");
    assert!(
        settings.contains("\"overlaysEnabled\": false"),
        "{settings}"
    );
}

#[tokio::test]
async fn the_event_stream_delivers_events_in_publish_order() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    startup::init_storage(&backend).unwrap();
    let mut events = pin!(backend.subscribe());
    for value in ["1", "2", "3"] {
        backend
            .invoke(
                CommandName::StorageSet,
                json!({ "key": "timers_v1", "value": value, "sourceId": "order" }),
            )
            .await
            .unwrap();
    }
    for value in ["1", "2", "3"] {
        assert_eq!(payload(&next_event(&mut events).await)["value"], value);
    }
}

/// Startup order is data, so it is checked without launching a watcher (which
/// would reach for Data Dragon).
#[test]
fn startup_launches_the_neutral_tasks_first_and_the_windows_ones_last() {
    use startup::Task;
    let plan = startup::plan();
    let neutral = [
        Task::StorageInit,
        Task::GameflowListener,
        Task::Settings,
        Task::Caches,
        Task::MayhemPreload,
        Task::GameWatcher,
    ];
    assert_eq!(&plan[..neutral.len()], &neutral);
    if cfg!(windows) {
        assert_eq!(
            &plan[neutral.len()..],
            &[
                Task::HoldKeyPoller,
                Task::AugmentObserver,
                Task::NativeOverlayBridge
            ]
        );
    } else {
        assert_eq!(plan.len(), neutral.len(), "no Win32 task off Windows");
    }
}
