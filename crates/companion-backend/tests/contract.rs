//! Contract of the in-process backend: every command of `companion-ipc` is
//! callable by name with JSON arguments, the argument names are the ones the UI
//! (and its preview mock) send, and the event stream carries what the commands
//! publish.

use companion_backend::command_args;
use companion_backend::inproc::InProcBackend;
use companion_backend::relic_tracker::{self, RelicStatus};
use companion_backend::startup;
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName, EventName};
use futures_util::{Stream, StreamExt};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};
use std::pin::{pin, Pin};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

/// The number of commands `CommandName::ALL` carries; the enum, its `ALL`
/// table and the dispatch must agree with it.
const COMMAND_COUNT: usize = 65;

/// Commands the empty-arguments run must not execute: they write `game.cfg`
/// or reach the network, which a unit test has no business doing (the
/// league-client rule and a machine without internet). They still go through
/// the binding step (`every_command_binds_its_complete_valid_arguments`), and
/// the compiler guarantees their dispatch arm exists.
const NOT_EXECUTED: [CommandName; 8] = [
    CommandName::SetBorderlessWindowed,
    CommandName::RestoreGameConfig,
    CommandName::CheckUpdate,
    CommandName::GetMayhemTiers,
    CommandName::GetSeasonRanks,
    CommandName::GetItemDb,
    CommandName::GetStaticMeta,
    CommandName::GetDataDragonVersion,
];

/// Commands the UI may call with `{}`: no arguments, or only optional ones.
/// Every other command must refuse an empty object as an argument error.
const ACCEPTS_EMPTY_ARGUMENTS: [CommandName; 23] = [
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
    CommandName::GetDataDragonVersion,
];

/// Commands only the preview mock knows (the app version it reports is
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
fn every_command_is_listed_exactly_once() {
    assert_eq!(CommandName::ALL.len(), COMMAND_COUNT);
    let distinct: BTreeSet<_> = CommandName::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(distinct.len(), COMMAND_COUNT, "no command listed twice");
}

/// Every parameter of every command with a value that binds, in the spelling
/// the UI sends. One entry per command, no wildcard: a new command has to
/// bring its arguments here. Optional parameters are present, so a test can
/// take one out.
fn valid_args(cmd: CommandName) -> Value {
    use CommandName as C;
    match cmd {
        C::GetOverlayControl
        | C::GetLoadscreenEnabled
        | C::GetLoadscreenLiveEnabled
        | C::GetLoadscreenLiveOnlyEnabled
        | C::ReplayRuntimeSnapshot
        | C::CheckGameConfig
        | C::GetGameWindowMode
        | C::SetBorderlessWindowed
        | C::RestoreGameConfig
        | C::GetAugmentSelectionSnapshot
        | C::GetJungleTrackerSnapshot
        | C::DetectJungleTrackerCalibration
        | C::GetRelicTimersSnapshot
        | C::GetProfile
        | C::SyncMatchHistory
        | C::GetMayhemTiers
        | C::CheckUpdate
        | C::ExportSettings
        | C::GetDataDragonVersion => json!({}),
        C::SetOverlayControl | C::SetAugmentOverlayEnabled | C::SetRelicTrackerEnabled => {
            json!({ "enabled": true })
        }
        C::SetOverlayMoveMode
        | C::SetLoadscreenEnabled
        | C::SetLoadscreenLiveEnabled
        | C::SetLoadscreenLiveOnlyEnabled => json!({ "enable": true }),
        C::PreviewOverlay => json!({ "show": true }),
        C::SetMonitoredKeys => json!({ "keys": ["Tab", "Q"] }),
        C::PublishNativeOverlayMinimap => json!({
            "frame": {
                "evidenceBinding": {
                    "gameId": 1,
                    "sessionKey": "session",
                    "observedAtUnixMs": 1,
                    "gameClientRectPx": { "x": 0, "y": 0, "width": 100, "height": 100 }
                },
                "markers": []
            }
        }),
        C::ImportRunes => json!({
            "name": "page", "primaryStyle": 8000, "subStyle": 8100, "perks": [8005, 9111]
        }),
        C::ImportSpells => json!({ "spell1": 4, "spell2": 14 }),
        C::FetchChampionAugmentTiers => {
            json!({ "championId": 103, "mode": "arena", "modeVariant": "base" })
        }
        C::SetJungleTrackerConfig => json!({
            "config": {
                "enabled": true,
                "heatmapEnabled": true,
                "calloutsEnabled": false,
                "lostAfterSeconds": 20
            }
        }),
        C::GetJungleRoute => json!({ "championKey": "Ahri", "side": "red" }),
        C::GetMatchDetail | C::GetMatchTimeline | C::GetMatchDetails | C::GetMatchV5Timeline => {
            json!({ "gameId": 42 })
        }
        C::SearchSummoner => json!({ "query": "Zeptarus#EUW" }),
        C::GetProfileFor => json!({ "puuid": "puuid-1" }),
        C::GetSeasonRanks => json!({ "puuid": "puuid-1" }),
        C::GetCollection => json!({ "puuid": "puuid-1", "catalog": true }),
        C::GetCollectionAsset | C::OpenRelease | C::GetImage => {
            json!({ "url": "https://example.invalid/asset" })
        }
        C::GetMatchHistory => json!({ "limit": 20, "offset": 40, "queueId": 420 }),
        C::GetProfileStats => json!({ "puuid": "puuid-1", "limit": 50 }),
        C::GetRankHistory => json!({ "puuid": "puuid-1", "queue": "solo", "limit": 30 }),
        C::RiotBackfill => json!({ "region": "euw1", "count": 10 }),
        C::FetchRecommendations => json!({
            "slug": "ahri", "championId": 103, "position": "MID",
            "tier": "emerald_plus", "region": "euw", "modeVariant": "base"
        }),
        C::FetchSynergies => json!({
            "slug": "ahri", "position": "MID", "tier": "emerald_plus", "region": "euw"
        }),
        C::FetchChampionTrends => json!({
            "slug": "ahri", "position": "MID", "tier": "emerald_plus",
            "region": "euw", "championId": 103
        }),
        C::FetchTierList => json!({
            "queue": "SR", "role": "MID", "tier": "emerald_plus", "region": "euw"
        }),
        C::FetchProbuilds | C::FetchMayhemAugments => {
            json!({ "slug": "ahri", "championId": 103 })
        }
        C::GetDraftIntel => json!({
            "myChampionId": 103, "allyIds": [1, 2], "enemyIds": [3, 4]
        }),
        C::GetPickSuggestions => json!({
            "enemyIds": [3, 4], "position": "MID", "tier": "emerald_plus", "region": "euw"
        }),
        C::StorageInitialize => json!({
            "legacyEntries": { "uiLang_v1": "en" }, "legacyReadSucceeded": true
        }),
        C::StorageSet => json!({
            "key": "timers_v1", "value": "1", "sourceId": "main",
            "expected": { "value": null }
        }),
        C::StorageRemove => json!({ "key": "timers_v1", "sourceId": "main" }),
        C::ImportSettings => json!({ "jsonStr": "{}", "mode": "merge" }),
        C::GetItemDb | C::GetStaticMeta => json!({
            "locale": "de_DE", "withStatus": true, "allowFallback": false, "version": "16.19.1",
            "fallbackVersion": "16.18.1"
        }),
        C::GetPatchNotes => json!({ "family": "16.24", "lang": "de" }),
        C::OpenPatchNotes => json!({ "family": "16.24", "lang": "de", "target": "index" }),
    }
}

/// The binding step every command goes through, `invoke` included, with the
/// complete argument set: no command may refuse what the UI sends.
#[test]
fn every_command_binds_its_complete_valid_arguments() {
    for cmd in CommandName::ALL {
        let bound = command_args::bind(cmd, &valid_args(cmd));
        assert!(bound.is_ok(), "{cmd}: {bound:?}");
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
            // Not executed here (it writes `game.cfg` or reaches the
            // network), but its empty arguments still go through the
            // binding `invoke` uses, and must bind there.
            assert!(
                accepting.contains(&cmd),
                "{cmd}: a command that is not executed is listed as accepting empty arguments"
            );
            assert!(
                command_args::bind(cmd, &json!({})).is_ok(),
                "{cmd}: empty arguments must bind"
            );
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
        // The key the binding misses is one of the command's parameters.
        if let (true, Err(message)) = (argument_error, &outcome) {
            let key = message
                .strip_prefix("invalid args `")
                .and_then(|rest| rest.split('`').next())
                .unwrap();
            assert!(
                valid_args(cmd).get(key).is_some(),
                "{cmd}: reports `{key}`, which is not among its arguments"
            );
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
/// against. The list is the checked-in fixture `mock-command-args.json`
/// (a frozen export of the preview mock's handlers; its generator is no
/// longer in the repo). Each
/// name goes through the binding `invoke` uses, with the other parameters
/// valid: a required name must be the one an argument error reports when it is
/// missing, an optional name must change what the command is bound to.
#[test]
fn the_argument_names_of_the_preview_mock_bind_through_the_real_path() {
    let exported: Value =
        serde_json::from_str(include_str!("fixtures/mock-command-args.json")).unwrap();
    let mut checked = 0;
    let mut mock_only = BTreeSet::new();
    for handler in exported["handlers"].as_array().expect("handlers list") {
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
        mock_only.extend(
            commands
                .iter()
                .filter(|name| name.parse::<CommandName>().is_err())
                .copied(),
        );
        for name in handler["args"].as_array().unwrap() {
            let name = name.as_str().unwrap();
            // A handler that serves several commands reads the union of their
            // parameters, so a name has to belong to at least one of them.
            let owners: Vec<_> = known
                .iter()
                .filter(|cmd| valid_args(**cmd).get(name).is_some())
                .collect();
            if known.is_empty() {
                continue;
            }
            assert!(
                !owners.is_empty(),
                "the mock reads `{name}` for {commands:?}, which none of them binds"
            );
            for cmd in owners {
                assert_name_is_bound(*cmd, name);
                checked += 1;
            }
        }
    }
    assert_eq!(mock_only, BTreeSet::from(MOCK_ONLY));
    assert!(checked >= 20, "the mock export lists {checked} names only");
}

fn assert_name_is_bound(cmd: CommandName, name: &str) {
    let full = valid_args(cmd);
    let bound = command_args::bind(cmd, &full).unwrap_or_else(|e| panic!("{cmd}: {e}"));

    let mut without = full.clone();
    without.as_object_mut().unwrap().remove(name);
    match command_args::bind(cmd, &without) {
        // A required parameter: the error names it, in Tauri's wording.
        Err(message) => assert_eq!(
            message,
            format!(
                "invalid args `{name}` for command `{cmd}`: \
                 command {cmd} missing required key {name}"
            ),
            "{cmd}: `{name}` removed"
        ),
        // An optional parameter: leaving it out binds something else, and an
        // explicit null is the same as leaving it out.
        Ok(omitted) => {
            assert_ne!(
                format!("{omitted:?}"),
                format!("{bound:?}"),
                "{cmd}: `{name}` is read from the arguments but changes nothing"
            );
            let mut null = full.clone();
            null[name] = Value::Null;
            assert_eq!(
                format!("{:?}", command_args::bind(cmd, &null).unwrap()),
                format!("{omitted:?}"),
                "{cmd}: `{name}: null` is not the same as leaving it out"
            );
        }
    }
}

/// The dispatch runs on what the binding produced: the arguments of
/// `preview_overlay` are `show`, and `show` is what turns the preview on.
#[tokio::test]
async fn a_command_runs_on_the_arguments_it_was_bound_to() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    let state = backend.handle().backend().state;

    backend
        .invoke(
            CommandName::PreviewOverlay,
            valid_args(CommandName::PreviewOverlay),
        )
        .await
        .unwrap();
    assert!(state
        .overlay_preview
        .load(std::sync::atomic::Ordering::Acquire));

    backend
        .invoke(CommandName::PreviewOverlay, json!({ "show": false }))
        .await
        .unwrap();
    assert!(!state
        .overlay_preview
        .load(std::sync::atomic::Ordering::Acquire));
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
async fn storage_set_with_a_stale_expected_conflicts_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    startup::init_storage(&backend).expect("storage initializes in the config directory");

    backend
        .invoke(
            CommandName::StorageSet,
            json!({
                "key": "overlayProfiles_v1", "value": "winner", "sourceId": "overlay",
                "expected": { "value": null }
            }),
        )
        .await
        .expect("the first writer wins");

    // The loser carried the same expectation: the pinned conflict text for
    // exactly this key, and the winner's value stays stored.
    let conflict = backend
        .invoke(
            CommandName::StorageSet,
            json!({
                "key": "overlayProfiles_v1", "value": "loser", "sourceId": "main",
                "expected": { "value": null }
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(conflict, "storage-conflict: overlayProfiles_v1");

    let stored = backend
        .invoke(
            CommandName::StorageInitialize,
            json!({ "legacyEntries": {}, "legacyReadSucceeded": true }),
        )
        .await
        .unwrap();
    assert_eq!(stored["overlayProfiles_v1"], "winner");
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
    // The sink goes in before anything can publish.
    let neutral = [
        Task::LifecycleSink,
        Task::StorageInit,
        Task::Settings,
        Task::Caches,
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

/// A backend started through `startup::start` on a runtime nobody drives: the
/// tasks it spawns never run, so the only code that can react to an event is
/// what runs inside the publishing call. The config directory is a regular
/// file, so the storage init on the blocking pool fails at once and leaves the
/// trackers alone.
struct Started {
    backend: InProcBackend,
    _runtime: tokio::runtime::Runtime,
    _dir: tempfile::TempDir,
}

fn started_backend() -> Started {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config-is-a-file");
    std::fs::write(&config, b"").unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let backend = InProcBackend::headless(
        config,
        dir.path().join("cache"),
        "0.0.0-test",
        runtime.handle().clone(),
    );
    startup::start(&backend).expect("startup launches its tasks");
    Started {
        backend,
        _runtime: runtime,
        _dir: dir,
    }
}

/// What the LCU client does for a gameflow change: store the phase, then
/// publish it (`lcu_client::emit_runtime_event`).
fn lcu_gameflow(backend: &InProcBackend, phase: Option<&str>) {
    let view = backend.handle().backend();
    let payload = phase.map(|phase| json!({ "phase": phase }));
    view.state.runtime.lock().unwrap().gameflow = payload.clone();
    if let Some(payload) = payload {
        view.events
            .publish_sync(EventName::Gameflow, payload)
            .unwrap();
    }
}

/// The names of the events the stream holds right now, without waiting.
fn buffered(stream: &mut Pin<&mut impl Stream<Item = AppEvent>>) -> Vec<EventName> {
    buffered_events(stream)
        .into_iter()
        .map(|(name, _payload)| name)
        .collect()
}

/// Puts the relic tracker into a state a game end has something to reset: the
/// opt-in is on (a disabled tracker is settled and skips the reset) and the
/// tracker is unavailable. Returns the tracker's generation afterwards. It uses
/// its own database file, next to the config directory that fails to open.
fn relic_out_of_session(started: &Started) -> u64 {
    let backend = &started.backend;
    let view = backend.handle().backend();
    view.storage
        .initialize(&started._dir.path().join("relic.sqlite3"))
        .unwrap();
    relic_tracker::set_enabled(backend.handle(), true).unwrap();
    relic_tracker::invalidate(view.relic_tracker, "test");
    relic_tracker::generation(view.relic_tracker)
}

#[test]
fn a_terminal_phase_resets_the_relic_tracker_before_the_next_phase_replaces_it() {
    let started = started_backend();
    let backend = &started.backend;
    let before = relic_out_of_session(&started);
    let mut events = pin!(backend.subscribe());

    // No scheduling opportunity between the two publishes: a listener that
    // looked at the runtime phase later would find WaitingForStats.
    lcu_gameflow(backend, Some("EndOfGame"));
    lcu_gameflow(backend, Some("WaitingForStats"));

    let tracker = backend.handle().backend().relic_tracker;
    assert!(relic_tracker::generation(tracker) > before, "the reset ran");
    assert_eq!(
        relic_tracker::get_snapshot(tracker).status,
        RelicStatus::Waiting
    );
    assert_eq!(
        buffered(&mut events),
        [
            EventName::Gameflow,
            EventName::RelicTimers,
            EventName::Gameflow
        ],
        "the stream sees the phase, the reset it caused, then the next phase"
    );
}

#[test]
fn a_terminal_phase_resets_the_relic_tracker_before_a_disconnect_clears_it() {
    let started = started_backend();
    let backend = &started.backend;
    let before = relic_out_of_session(&started);

    lcu_gameflow(backend, Some("EndOfGame"));
    lcu_gameflow(backend, None);

    let tracker = backend.handle().backend().relic_tracker;
    assert!(relic_tracker::generation(tracker) > before, "the reset ran");
    assert_eq!(
        relic_tracker::get_snapshot(tracker).status,
        RelicStatus::Waiting
    );
}

#[test]
fn a_stale_terminal_phase_does_not_end_a_newer_session() {
    let started = started_backend();
    let backend = &started.backend;
    let before = relic_out_of_session(&started);
    let view = backend.handle().backend();

    // A late or replayed terminal event after the client moved on.
    view.state.runtime.lock().unwrap().gameflow = Some(json!({ "phase": "ChampSelect" }));
    view.events
        .publish_sync(EventName::Gameflow, json!({ "phase": "EndOfGame" }))
        .unwrap();

    assert_eq!(relic_tracker::generation(view.relic_tracker), before);
}

// Argument errors read exactly as Tauri's. The format strings come from the
// Tauri 2.11.2 sources (the version in Cargo.lock):
//   src/error.rs:59            `invalid args `{key}` for command `{command}`: {error}`
//   src/ipc/command.rs:99-102  a missing key: `command {command} missing required key {key}`
//   src/ipc/command.rs:134-143 an optional parameter takes a missing key or an
//                              explicit `null` as `None`
// The wrapper macro parses the parameters in declaration order and answers with
// the first failure (tauri-macros 2.6.2, command/wrapper.rs:417-421); the key is
// the parameter name in camelCase (wrapper.rs:507). The text after the colon of
// a type error is serde_json's own message for its `Value` deserializer
// (serde_json 1.0.150, src/value/de.rs:1387-1397 `invalid_type`; src/error.rs:470 words
// the unit value `null`), which is what Tauri
// hands the argument to as well.

async fn invoke_error(cmd: CommandName, args: Value) -> String {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    backend.invoke(cmd, args).await.unwrap_err()
}

#[tokio::test]
async fn a_missing_argument_is_reported_like_tauri() {
    assert_eq!(
        invoke_error(CommandName::SetOverlayControl, json!({})).await,
        "invalid args `enabled` for command `set_overlay_control`: \
         command set_overlay_control missing required key enabled"
    );
}

#[tokio::test]
async fn an_explicit_null_for_a_required_argument_names_the_argument() {
    assert_eq!(
        invoke_error(CommandName::SetOverlayControl, json!({ "enabled": null })).await,
        "invalid args `enabled` for command `set_overlay_control`: \
         invalid type: null, expected a boolean"
    );
}

#[tokio::test]
async fn a_wrongly_typed_argument_names_the_argument() {
    assert_eq!(
        invoke_error(CommandName::SetOverlayControl, json!({ "enabled": "yes" })).await,
        "invalid args `enabled` for command `set_overlay_control`: \
         invalid type: string \"yes\", expected a boolean"
    );
    assert_eq!(
        invoke_error(
            CommandName::GetMatchHistory,
            json!({ "limit": -1, "offset": 0 })
        )
        .await,
        "invalid args `limit` for command `get_match_history`: \
         invalid value: integer `-1`, expected u32"
    );
}

#[tokio::test]
async fn parameters_are_checked_in_declaration_order() {
    // `import_runes(name, primary_style, sub_style, perks)`: the first
    // parameter that fails is the one named, whatever else is wrong.
    for (args, key) in [
        (json!({}), "name"),
        (json!({ "name": "page" }), "primaryStyle"),
        (json!({ "name": "page", "primaryStyle": 8000 }), "subStyle"),
        (
            json!({ "name": "page", "primaryStyle": 8000, "subStyle": 8100 }),
            "perks",
        ),
    ] {
        assert_eq!(
            invoke_error(CommandName::ImportRunes, args).await,
            format!(
                "invalid args `{key}` for command `import_runes`: \
                 command import_runes missing required key {key}"
            )
        );
    }
    assert_eq!(
        invoke_error(CommandName::GetMatchHistory, json!({ "limit": "x" })).await,
        "invalid args `limit` for command `get_match_history`: \
         invalid type: string \"x\", expected u32"
    );
}

#[tokio::test]
async fn an_optional_argument_takes_a_missing_key_and_an_explicit_null_alike() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    // `get_profile_stats(puuid: Option<String>, limit: u32)` reads the local
    // database, which is not initialized here: the same error text for every
    // form that binds, and no argument error among them.
    let omitted = backend
        .invoke(CommandName::GetProfileStats, json!({ "limit": 5 }))
        .await;
    let null = backend
        .invoke(
            CommandName::GetProfileStats,
            json!({ "puuid": null, "limit": 5 }),
        )
        .await;
    assert_eq!(omitted, null);
    assert!(!omitted.unwrap_err().starts_with("invalid args"));
    assert_eq!(
        backend
            .invoke(
                CommandName::GetProfileStats,
                json!({ "puuid": 5, "limit": 5 })
            )
            .await
            .unwrap_err(),
        "invalid args `puuid` for command `get_profile_stats`: \
         invalid type: integer `5`, expected a string"
    );
}

#[tokio::test]
async fn arguments_that_are_not_an_object_have_no_keys() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    // Tauri looks keys up with `Value::get`, which finds nothing in an array:
    // a command without parameters does not care, one with parameters misses
    // its first key.
    assert!(backend
        .invoke(CommandName::GetOverlayControl, json!([1, 2]))
        .await
        .is_ok());
    assert_eq!(
        backend
            .invoke(CommandName::SetOverlayControl, json!([true]))
            .await
            .unwrap_err(),
        "invalid args `enabled` for command `set_overlay_control`: \
         command set_overlay_control missing required key enabled"
    );
}

/// The events the stream holds right now, in order, as `(name, payload)`.
fn buffered_events(
    stream: &mut Pin<&mut impl Stream<Item = AppEvent>>,
) -> Vec<(EventName, String)> {
    let mut cx = Context::from_waker(Waker::noop());
    let mut events = Vec::new();
    while let Poll::Ready(Some(event)) = stream.as_mut().poll_next(&mut cx) {
        // The failed storage init reports itself on the bus from its own thread.
        if event.name != EventName::Status {
            events.push((event.name, event.payload.get().to_owned()));
        }
    }
    events
}

/// More events than the bus channel holds (256 slots), published before the
/// consumer polls once. Nothing may be lost: a dropped `locale` is a language
/// that never changes, a dropped `global-key` edge is a user action.
const BURST: usize = 300;

#[test]
fn a_burst_of_synchronous_events_reaches_the_stream_whole_and_in_order() {
    let started = started_backend();
    let backend = &started.backend;
    let events = backend.handle().backend().events;
    let mut stream = pin!(backend.subscribe());

    events
        .publish_sync(EventName::Locale, json!({ "locale": "de_DE" }))
        .unwrap();
    for n in 0..BURST {
        events
            .publish_sync(EventName::Live, json!({ "n": n }))
            .unwrap();
    }

    let got = buffered_events(&mut stream);
    let mut expected = vec![(EventName::Locale, r#"{"locale":"de_DE"}"#.to_owned())];
    expected.extend((0..BURST).map(|n| (EventName::Live, format!(r#"{{"n":{n}}}"#))));
    assert_eq!(got.len(), expected.len(), "events were lost");
    assert_eq!(got, expected);
}

#[test]
fn a_burst_of_queued_events_reaches_the_stream_whole_and_in_order() {
    let started = started_backend();
    let backend = &started.backend;
    let events = backend.handle().backend().events;
    let mut stream = pin!(backend.subscribe());

    events
        .publish(
            EventName::MayhemTiers,
            json!({ "ready": true, "cached": true, "status": {}, "error": null }),
        )
        .unwrap();
    for n in 0..BURST {
        events
            .publish(
                EventName::AppStorageChanged,
                json!({ "key": "k", "value": n.to_string(), "sourceId": "burst" }),
            )
            .unwrap();
    }

    let got = buffered_events(&mut stream);
    assert_eq!(got.len(), BURST + 1, "events were lost");
    assert_eq!(got[0].0, EventName::MayhemTiers);
    for (n, (name, payload)) in got[1..].iter().enumerate() {
        assert_eq!(*name, EventName::AppStorageChanged);
        assert_eq!(
            payload,
            &format!(r#"{{"key":"k","value":"{n}","sourceId":"burst"}}"#)
        );
    }
}

#[test]
fn the_two_publish_paths_keep_one_order_in_the_stream() {
    let started = started_backend();
    let backend = &started.backend;
    let events = backend.handle().backend().events;
    let mut stream = pin!(backend.subscribe());

    // Alternating, past the channel size: the order is the publish order,
    // whichever path an event took.
    for n in 0..BURST {
        if n % 2 == 0 {
            events
                .publish_sync(EventName::Live, json!({ "n": n }))
                .unwrap();
        } else {
            events
                .publish(EventName::GlobalKey, json!({ "n": n }))
                .unwrap();
        }
    }

    let got = buffered_events(&mut stream);
    assert_eq!(got.len(), BURST);
    for (n, (name, payload)) in got.iter().enumerate() {
        let expected = if n % 2 == 0 {
            EventName::Live
        } else {
            EventName::GlobalKey
        };
        assert_eq!(
            (*name, payload.as_str()),
            (expected, format!(r#"{{"n":{n}}}"#).as_str())
        );
    }
}

#[test]
fn every_subscription_gets_every_event() {
    let started = started_backend();
    let backend = &started.backend;
    let events = backend.handle().backend().events;
    let mut first = pin!(backend.subscribe());
    let mut second = pin!(backend.subscribe());

    for n in 0..BURST {
        events
            .publish_sync(EventName::Live, json!({ "n": n }))
            .unwrap();
    }

    assert_eq!(buffered_events(&mut first).len(), BURST);
    assert_eq!(buffered_events(&mut second).len(), BURST);
}

#[test]
fn a_dropped_subscription_does_not_hold_events_back_from_the_others() {
    let started = started_backend();
    let backend = &started.backend;
    let events = backend.handle().backend().events;
    drop(backend.subscribe());
    let mut kept = pin!(backend.subscribe());

    events
        .publish_sync(EventName::Live, json!({ "n": 1 }))
        .unwrap();

    assert_eq!(buffered_events(&mut kept).len(), 1);
}

#[tokio::test]
async fn a_storage_listener_of_the_backend_sees_every_change_after_a_burst() {
    let dir = tempfile::tempdir().unwrap();
    let backend = backend_in(&dir);
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let listener = std::sync::Arc::clone(&seen);
    backend
        .handle()
        .on_app_storage_changed(move |payload| listener.lock().unwrap().push(payload.to_owned()));
    let events = backend.handle().backend().events;

    // The listener task has not run yet; the burst is more than the bus
    // channel holds, and unrelated events are among it.
    for n in 0..BURST {
        events
            .publish_sync(EventName::Live, json!({ "n": n }))
            .unwrap();
        events
            .publish(
                EventName::AppStorageChanged,
                json!({ "key": "k", "value": n.to_string(), "sourceId": "burst" }),
            )
            .unwrap();
    }
    for _ in 0..1000 {
        if seen.lock().unwrap().len() == BURST {
            break;
        }
        tokio::task::yield_now().await;
    }

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), BURST);
    assert_eq!(seen[0], r#"{"key":"k","value":"0","sourceId":"burst"}"#);
}
