//! The load chains of the match history against the scripted backend of
//! `profile::test_support`: which list a fill shows and where it came from,
//! that a superseded fill never renders (`Ok` and `Err` alike), what the two
//! sync buttons do, how a detail panel ends, and how often the session asks
//! for a timeline. The expectations of the sync notes, the detail outcomes
//! and the timeline requests are the recorded answers of the running JS
//! (`tools/oracle/cases/profile_history.mjs`), read from its golden file.

use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_history::source::{HistoryNote, HistorySource};
use futures_util::future::join_all;
use serde_json::{json, Value};

use super::backfill::{run_backfill, run_sync};
use super::state::{
    ensure_timeline, ensure_timeline_v5, fill_history, load_detail, on_match_history, HistoryBody,
    PanelLoad, TimelineView,
};
use crate::profile::state::{ProfileHost, ProfileView};
use crate::profile::test_support::{err, ok, wait_immediate, Answer, FakeHost, Script};

const GOLDEN: &str = include_str!("../../../../companion-core/tests/golden/profile_history.json");

/// The recorded result of one golden case.
fn golden(id: &str) -> Value {
    let file: Value = serde_json::from_str(GOLDEN).expect("the golden file parses");
    file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("the golden file records `{id}`"))["result"]
        .clone()
}

/// The arguments the recorded JS passed to its n-th backend call.
fn golden_args(id: &str) -> Value {
    let case: Value = serde_json::from_str(GOLDEN).expect("the golden file parses");
    case["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("the golden file records `{id}`"))["args"][1]
        .clone()
}

fn rows(ids: &[i64], queue_id: i64) -> Value {
    json!(ids
        .iter()
        .map(|id| json!({ "gameId": id, "queueId": queue_id, "championId": 222, "win": true }))
        .collect::<Vec<_>>())
}

fn live(ids: &[(i64, i64)]) -> Vec<HistoryRow> {
    HistoryRow::from_values(
        &ids.iter()
            .map(|(id, queue)| json!({ "gameId": id, "queueId": queue }))
            .collect::<Vec<_>>(),
    )
}

fn shown_ids(host: &FakeHost) -> Vec<Option<i64>> {
    match &host.history.borrow().body {
        HistoryBody::Matches { rows, .. } => rows.iter().map(|row| row.game_id.get()).collect(),
        _ => Vec::new(),
    }
}

/// A history component on the page over `live`, like the overview opening:
/// the host number it will end with and the build its first fill carries.
fn mounted_host(live_rows: Vec<HistoryRow>) -> (FakeHost, u64, u64) {
    let host = FakeHost::new();
    let (number, build) = {
        let mut history = host.history.borrow_mut();
        let number = history.begin_host(live_rows);
        (number, history.current_build())
    };
    (host, number, build)
}

fn mounted(live_rows: Vec<HistoryRow>) -> (FakeHost, u64) {
    let (host, _, build) = mounted_host(live_rows);
    (host, build)
}

#[test]
fn the_store_wins_over_the_client_window() {
    // ui/main.js:1366 — the stored matches carry the view; the live window is
    // only the fallback. The recap, the chart and the list share the choice.
    let (host, mount) = mounted(live(&[(9, 420), (8, 420)]));
    let backend = Script::default().answer("get_match_history", vec![ok(rows(&[1, 2, 3], 420))]);
    wait_immediate(fill_history(&host, &backend, mount));
    assert_eq!(shown_ids(&host), [Some(1), Some(2), Some(3)]);
    let history = host.history.borrow();
    assert!(matches!(
        history.body,
        HistoryBody::Matches {
            source: HistorySource::Stored,
            ..
        }
    ));
    assert_eq!(history.note, HistoryNote::Stored(3));
}

#[test]
fn an_empty_or_failed_store_falls_back_to_the_client_window() {
    for (label, answer) in [
        ("an empty store", ok(json!([]))),
        ("a null answer", ok(Value::Null)),
        ("a malformed answer", ok(json!({ "rows": [] }))),
        ("a failed store", err("db locked")),
    ] {
        let (host, mount) = mounted(live(&[(9, 420), (8, 440)]));
        let backend = Script::default().answer("get_match_history", vec![answer]);
        wait_immediate(fill_history(&host, &backend, mount));
        assert_eq!(shown_ids(&host), [Some(9), Some(8)], "{label}");
        assert_eq!(host.history.borrow().note, HistoryNote::Live, "{label}");
    }
}

#[test]
fn the_queue_filter_reaches_the_store_and_the_client_window() {
    // golden `fill-live-filtered-by-queue` and `fill-queue-filter-sent-to-store`.
    let (host, mount) = mounted(live(&[(1, 420), (2, 440), (3, 420)]));
    host.history.borrow_mut().queue_id = Some(420);
    let backend = Script::default().answer("get_match_history", vec![ok(json!([]))]);
    wait_immediate(fill_history(&host, &backend, mount));
    assert_eq!(shown_ids(&host), [Some(1), Some(3)]);
    assert_eq!(
        backend.calls_of("get_match_history"),
        [json!({ "limit": 100, "offset": 0, "queueId": 420 })]
    );
    assert_eq!(
        golden("fill-live-filtered-by-queue")["calls"][0]["args"],
        json!({ "limit": 100, "offset": 0, "queueId": 420 }),
        "the running JS asks the store the same way"
    );
}

#[test]
fn nothing_anywhere_shows_the_empty_state_and_clears_the_note() {
    let (host, mount) = mounted(Vec::new());
    host.history.borrow_mut().note = HistoryNote::Live;
    let backend = Script::default().answer("get_match_history", vec![ok(json!([]))]);
    wait_immediate(fill_history(&host, &backend, mount));
    let history = host.history.borrow();
    assert_eq!(history.body, HistoryBody::Empty);
    assert_eq!(history.note, HistoryNote::Cleared);
}

#[test]
fn a_host_starts_empty_until_its_first_fill() {
    // `renderHistory` leaves `.history-body` empty until the store answered.
    let (host, _) = mounted(live(&[(1, 420)]));
    assert_eq!(host.history.borrow().body, HistoryBody::Pending);
    assert_eq!(host.history.borrow().note, HistoryNote::Cleared);
}

/// Two fills of one host; the first answer is parked, the second arrives
/// first. Only the newest fill may render — whatever the old answer was.
fn overtaken(first: Answer, expect_first_rows: bool) {
    let (host, mount) = mounted(Vec::new());
    let backend = Script::default().answer(
        "get_match_history",
        vec![first, Answer::Now(Ok(rows(&[7], 440)))],
    );
    let mut old = Box::pin(fill_history(&host, &backend, mount));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(
        std::future::Future::poll(old.as_mut(), &mut cx).is_pending(),
        "the old fill waits for its answer"
    );
    wait_immediate(fill_history(&host, &backend, mount));
    assert_eq!(shown_ids(&host), [Some(7)]);
    // The old answer arrives late.
    wait_immediate(old);
    assert_eq!(
        shown_ids(&host),
        [Some(7)],
        "a late {} answer must not replace the newer list",
        if expect_first_rows { "Ok" } else { "Err" }
    );
}

#[test]
fn a_superseded_fill_never_renders() {
    overtaken(Answer::Parked(Ok(rows(&[1, 2], 420))), true);
    overtaken(Answer::Parked(Err("late failure".to_owned())), false);
}

#[test]
fn a_fill_for_a_host_that_left_the_page_renders_nothing() {
    let (host, number, build) = mounted_host(live(&[(1, 420)]));
    let backend = Script::default().answer("get_match_history", vec![ok(rows(&[5], 420))]);
    host.history.borrow_mut().end_host(number);
    wait_immediate(fill_history(&host, &backend, build));
    assert_eq!(host.history.borrow().body, HistoryBody::Pending);
    // A rebuilt bar is a new build: the answer of the old one is dropped too.
    let (host, old) = mounted(live(&[(1, 420)]));
    let newer = host.history.borrow_mut().rebuild(live(&[(2, 420)]));
    assert_ne!(old, newer);
    let backend = Script::default().answer("get_match_history", vec![ok(rows(&[5], 420))]);
    wait_immediate(fill_history(&host, &backend, old));
    assert_eq!(host.history.borrow().body, HistoryBody::Pending);
}

#[test]
fn the_match_history_event_rebuilds_the_list_of_the_own_overview_only() {
    let own = || {
        serde_json::from_value(json!({
            "puuid": "own", "matches": [{ "gameId": 11, "queueId": 420 }],
        }))
        .expect("a profile")
    };
    let (host, number, mount) = mounted_host(live(&[(1, 420)]));
    host.history.borrow_mut().note = HistoryNote::Live;
    // A foreign profile on show: the event must not make it jump.
    host.with_state(|state| {
        state.view = ProfileView::Foreign;
        state.own_data = Some(own());
    });
    assert_eq!(on_match_history(&host), None);
    assert_eq!(host.history.borrow().note, HistoryNote::Live);
    // The own profile on show, its overview on the page: rebuilt.
    host.with_state(|state| state.view = ProfileView::Own);
    let rebuilt = on_match_history(&host).expect("the own overview is rebuilt");
    assert_ne!(rebuilt, mount);
    assert_eq!(host.history.borrow().body, HistoryBody::Pending);
    assert_eq!(host.history.borrow().note, HistoryNote::Cleared);
    let backend = Script::default().answer("get_match_history", vec![ok(json!([]))]);
    wait_immediate(fill_history(&host, &backend, rebuilt));
    assert_eq!(
        shown_ids(&host),
        [Some(11)],
        "the new window is the own profile's"
    );
    // The overview left the page (another sub-tab): nothing to rebuild.
    host.history.borrow_mut().end_host(number);
    assert_eq!(on_match_history(&host), None);
}

fn answer_of(spec: &Value) -> Answer {
    if spec.get("reject").is_some() {
        err(spec["error"].as_str().unwrap_or_default())
    } else {
        ok(spec.clone())
    }
}

/// `I18N.t` of the recorded JS: the key, and the `{n}` the count texts take.
fn recorded_translator(key: &str) -> String {
    match key {
        "history.syncedN" | "history.riotBackfillDone" | "history.stored" => format!("{key}{{n}}"),
        other => other.to_owned(),
    }
}

/// Replays one recorded sync or backfill case: the commands and arguments the
/// JS sent, the note it ended with, and that the busy flag is released.
fn replay_run(id: &str, riot: bool) {
    let spec = &golden_args(id);
    let expected = golden(id);
    let (host, mount) = mounted(Vec::new());
    let (command, answers) = if riot {
        ("riot_backfill", answer_of(&spec["answer"]))
    } else {
        ("sync_match_history", answer_of(&spec["answer"]))
    };
    let stored = spec.get("stored").cloned().unwrap_or_else(|| json!([]));
    let backend = Script::default()
        .answer(command, vec![answers])
        .answer("get_match_history", vec![ok(stored)]);
    let region = spec["storage"]["recRegion_v1"].as_str();
    if let Some(region) = region {
        host.with_store(|store| store.set_item("recRegion_v1", region));
    }
    if riot {
        wait_immediate(run_backfill(&host, &backend, mount));
    } else {
        wait_immediate(run_sync(&host, &backend, mount));
    }
    let calls: Vec<Value> = backend
        .calls
        .borrow()
        .iter()
        .map(|(name, args)| json!({ "command": name, "args": args }))
        .collect();
    assert_eq!(
        json!(calls),
        expected["calls"],
        "{id}: the commands and arguments"
    );
    // The recorded JS answers `I18N.t` with the key, plus `{n}` for the
    // counts, so the note it ended with names the tokens it substituted.
    let note = host.history.borrow().note.text(&recorded_translator);
    let last = expected["notes"]
        .as_array()
        .expect("notes")
        .last()
        .expect("a note");
    assert_eq!(json!(note), *last, "{id}: the note the bar ends with");
    assert_eq!(
        host.history.borrow().run,
        None,
        "{id}: the buttons are free again"
    );
}

#[test]
fn every_recorded_sync_run_ends_the_same_way() {
    let file: Value = serde_json::from_str(GOLDEN).expect("the golden file parses");
    let mut checked = 0;
    for case in file["cases"].as_array().expect("cases") {
        let op = case["args"][0].as_str().unwrap_or_default();
        if op == "sync" || op == "backfill" {
            replay_run(case["id"].as_str().expect("an id"), op == "backfill");
            checked += 1;
        }
    }
    assert!(checked >= 20, "the recorded runs: {checked}");
}

#[test]
fn a_second_run_is_ignored_while_one_holds_the_flag() {
    let (host, mount) = mounted(Vec::new());
    let backend = Script::default().answer("sync_match_history", vec![ok(json!({ "synced": 1 }))]);
    assert!(host
        .history
        .borrow_mut()
        .begin_run(super::state::SyncKind::Lcu, mount));
    wait_immediate(run_sync(&host, &backend, mount));
    wait_immediate(run_backfill(&host, &backend, mount));
    assert!(
        backend.calls.borrow().is_empty(),
        "neither button runs while one is busy"
    );
    assert!(host
        .history
        .borrow()
        .busy(super::state::SyncKind::Lcu, mount));
    assert!(
        !host
            .history
            .borrow()
            .busy(super::state::SyncKind::Riot, mount),
        "only the clicked button shows busy"
    );
    host.history.borrow_mut().end_run();
}

#[test]
fn a_rebuilt_bar_has_fresh_buttons_while_the_run_goes_on() {
    let (host, old) = mounted(Vec::new());
    host.history
        .borrow_mut()
        .begin_run(super::state::SyncKind::Lcu, old);
    let newer = host.history.borrow_mut().rebuild(Vec::new());
    assert!(
        !host
            .history
            .borrow()
            .busy(super::state::SyncKind::Lcu, newer),
        "the new bar's button is not the one that was clicked"
    );
}

#[test]
fn the_note_of_a_finished_run_needs_a_page() {
    let (host, number, mount) = mounted_host(Vec::new());
    host.history.borrow_mut().end_host(number);
    let backend = Script::default().answer(
        "sync_match_history",
        vec![ok(json!({ "error": "disconnected" }))],
    );
    wait_immediate(run_sync(&host, &backend, mount));
    assert_eq!(
        host.history.borrow().note,
        HistoryNote::Cleared,
        "`$(\"history-note\")` finds no element once the overview left"
    );
}

#[test]
fn the_riot_key_stays_out_of_every_command() {
    // The bar knows whether a key is set, never what it is.
    let (host, mount) = mounted(Vec::new());
    host.with_store(|store| {
        store.set_item("riotApiKey_v1", "RGAPI-secret");
        store.set_item("recRegion_v1", "EUW");
    });
    let backend = Script::default().answer("riot_backfill", vec![ok(json!({ "synced": 0 }))]);
    wait_immediate(run_backfill(&host, &backend, mount));
    let sent = serde_json::to_string(&*backend.calls.borrow()).expect("calls serialize");
    assert!(
        !sent.contains("RGAPI") && !sent.contains("secret"),
        "{sent}"
    );
    assert_eq!(
        backend.calls_of("riot_backfill"),
        [json!({ "region": "EUW", "count": 100 })]
    );
}

// How a detail panel ends, in the terms of the recorded JS panel.

fn panel_kind(host: &FakeHost, id: i64) -> Vec<String> {
    match host.history.borrow().panels.get(&id).map(|slot| &slot.load) {
        None => Vec::new(),
        Some(PanelLoad::Loading) => vec!["loading".to_owned()],
        Some(PanelLoad::Unavailable) => vec!["note:profile.detail.notAvailable".to_owned()],
        Some(PanelLoad::Failed(error)) => {
            vec!["card:error".to_owned(), format!("diagnostic:{error}")]
        }
        Some(PanelLoad::Ready(detail)) => {
            if detail
                .participants
                .as_ref()
                .is_some_and(|parts| !parts.is_empty())
            {
                vec!["md-main".to_owned(), "md-side".to_owned()]
            } else {
                vec!["note:profile.match.noDetail".to_owned()]
            }
        }
    }
}

fn recorded_panel(result: &Value) -> Vec<String> {
    result["panel"]
        .as_array()
        .expect("panel")
        .iter()
        .map(|node| {
            if let Some(card) = node.get("card") {
                format!("card:{}", card["kind"].as_str().expect("a kind"))
            } else if let Some(text) = node.get("diagnostic") {
                format!("diagnostic:{}", text.as_str().expect("text"))
            } else if node["cls"] == "match-detail-note" {
                format!("note:{}", node["text"].as_str().expect("text"))
            } else {
                node["cls"].as_str().expect("a class").to_owned()
            }
        })
        .collect()
}

#[test]
fn every_recorded_detail_outcome_ends_the_same_way() {
    let file: Value = serde_json::from_str(GOLDEN).expect("the golden file parses");
    let mut checked = 0;
    for case in file["cases"].as_array().expect("cases") {
        if case["args"][0] != "detailOutcome" {
            continue;
        }
        let id = case["id"].as_str().expect("an id");
        let spec = &case["args"][1];
        let host = FakeHost::new();
        let connected = spec["connected"] != json!(false);
        if connected {
            assert!(
                host.history.borrow_mut().open_panel(7).is_some(),
                "{id}: nothing cached yet"
            );
        }
        let request = host
            .history
            .borrow()
            .panels
            .get(&7)
            .map_or(0, |slot| slot.request);
        let backend = Script::default()
            .answer("get_match_detail", vec![answer_of(&spec["lcu"])])
            .answer("get_match_details", vec![answer_of(&spec["db"])]);
        wait_immediate(load_detail(&host, &backend, 7, request));
        let commands: Vec<String> = backend
            .calls
            .borrow()
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        let result = &case["result"];
        assert_eq!(json!(commands), result["calls"], "{id}: the commands run");
        assert_eq!(
            panel_kind(&host, 7),
            recorded_panel(result),
            "{id}: the panel"
        );
        assert_eq!(
            json!(host.history.borrow().cached_detail_ids()),
            result["cached"],
            "{id}: the session cache (written even when the panel is gone)"
        );
        checked += 1;
    }
    assert!(checked >= 8, "the recorded outcomes: {checked}");
}

#[test]
fn a_cached_detail_opens_without_a_request_and_the_cache_keeps_fifty() {
    let host = FakeHost::new();
    for id in 1..=52_i64 {
        let request = host
            .history
            .borrow_mut()
            .open_panel(id)
            .expect("nothing cached yet");
        let backend = Script::default().answer(
            "get_match_detail",
            vec![ok(json!({ "gameId": id, "participants": [] }))],
        );
        wait_immediate(load_detail(&host, &backend, id, request));
    }
    let kept = host.history.borrow().cached_detail_ids();
    assert_eq!(kept.len(), 50);
    assert_eq!(
        json!(kept),
        golden("detail-cache-evicts-oldest"),
        "the recorded JS keeps the same fifty"
    );
    let mut state = host.history.borrow_mut();
    assert!(
        state.open_panel(52).is_none(),
        "the newest detail is cached: no request"
    );
    assert!(
        state.open_panel(1).is_some(),
        "the evicted detail is fetched again"
    );
}

// How often the session asks for a timeline.

#[test]
fn concurrent_panels_of_one_game_ask_for_its_timeline_once() {
    // golden `timeline-cache-concurrent-fetches-once` (and the Riot twin).
    for (riot, id) in [
        (false, "timeline-cache-concurrent-fetches-once"),
        (true, "timeline-v5-concurrent-fetches-once"),
    ] {
        let host = FakeHost::new();
        let command = if riot {
            "get_match_v5_timeline"
        } else {
            "get_match_timeline"
        };
        let backend = Script::default().answer(
            command,
            vec![Answer::Parked(Ok(json!({ "participants": {} })))],
        );
        if riot {
            wait_immediate(join_all([
                ensure_timeline_v5(&host, &backend, 7),
                ensure_timeline_v5(&host, &backend, 7),
            ]));
        } else {
            wait_immediate(join_all([
                ensure_timeline(&host, &backend, 7),
                ensure_timeline(&host, &backend, 7),
                ensure_timeline(&host, &backend, 7),
            ]));
        }
        let recorded = golden(id);
        assert_eq!(
            backend.calls.borrow().len(),
            recorded["calls"].as_u64().expect("a count") as usize,
            "{id}"
        );
        let kept = if riot {
            host.history.borrow().cached_timeline_v5_ids()
        } else {
            host.history.borrow().cached_timeline_ids()
        };
        assert_eq!(json!(kept), recorded["keys"], "{id}");
    }
}

#[test]
fn a_failed_timeline_leaves_no_entry_and_the_next_panel_asks_again() {
    // golden `timeline-cache-failure-then-retry-asks-again`.
    let host = FakeHost::new();
    let backend = Script::default().answer("get_match_timeline", vec![err("boom"), err("boom")]);
    wait_immediate(ensure_timeline(&host, &backend, 7));
    assert_eq!(host.history.borrow().timeline(7), TimelineView::Failed);
    assert!(host.history.borrow().cached_timeline_ids().is_empty());
    wait_immediate(ensure_timeline(&host, &backend, 7));
    let recorded = golden("timeline-cache-failure-then-retry-asks-again");
    assert_eq!(
        backend.calls.borrow().len(),
        recorded["calls"].as_u64().expect("a count") as usize
    );
    assert_eq!(
        json!(host.history.borrow().cached_timeline_ids()),
        recorded["keys"]
    );
}

#[test]
fn a_failed_riot_timeline_is_cached_as_not_available() {
    // golden `timeline-v5-failure-is-cached-as-null`: the Riot budget is not
    // spent twice on a game that already failed.
    let host = FakeHost::new();
    let backend = Script::default().answer("get_match_v5_timeline", vec![err("boom"), err("boom")]);
    wait_immediate(ensure_timeline_v5(&host, &backend, 7));
    wait_immediate(ensure_timeline_v5(&host, &backend, 7));
    let recorded = golden("timeline-v5-failure-is-cached-as-null");
    assert_eq!(
        backend.calls.borrow().len(),
        recorded["calls"].as_u64().expect("a count") as usize
    );
    assert_eq!(
        json!(host.history.borrow().cached_timeline_v5_ids()),
        recorded["keys"]
    );
    assert_eq!(
        host.history.borrow().timeline_v5(7),
        TimelineView::Ready(None)
    );
}

#[test]
fn the_timeline_caches_keep_fifty_games_in_insertion_order() {
    for (riot, id) in [
        (false, "timeline-cache-evicts-oldest"),
        (true, "timeline-v5-cache-evicts-oldest"),
    ] {
        let host = FakeHost::new();
        for game_id in 1..=52_i64 {
            let command = if riot {
                "get_match_v5_timeline"
            } else {
                "get_match_timeline"
            };
            let backend =
                Script::default().answer(command, vec![ok(json!({ "participants": {} }))]);
            if riot {
                wait_immediate(ensure_timeline_v5(&host, &backend, game_id));
            } else {
                wait_immediate(ensure_timeline(&host, &backend, game_id));
            }
        }
        let kept = if riot {
            host.history.borrow().cached_timeline_v5_ids()
        } else {
            host.history.borrow().cached_timeline_ids()
        };
        assert_eq!(json!(kept), golden(id)["keys"], "{id}");
    }
}

#[test]
fn a_game_without_a_timeline_is_cached_as_not_available() {
    let host = FakeHost::new();
    let backend = Script::default().answer("get_match_timeline", vec![ok(Value::Null)]);
    wait_immediate(ensure_timeline(&host, &backend, 7));
    assert_eq!(host.history.borrow().timeline(7), TimelineView::Ready(None));
    wait_immediate(ensure_timeline(&host, &backend, 7));
    assert_eq!(
        backend.calls.borrow().len(),
        1,
        "a `null` answer stays cached"
    );
}

// A `match-history` event rebuilds the bar and the list of the page; what the
// bar does afterwards belongs to the new build.

/// The page after the event: the host stays, the build is a new one, and the
/// first fill of the new build is answered.
fn after_the_event(live_rows: Vec<HistoryRow>) -> (FakeHost, u64, u64, u64) {
    let (host, number, first) = mounted_host(live_rows);
    host.with_state(|state| {
        state.view = ProfileView::Own;
        state.own_data = Some(
            serde_json::from_value(json!({
                "puuid": "own", "matches": [{ "gameId": 11, "queueId": 420 }, { "gameId": 12, "queueId": 450 }],
            }))
            .expect("a profile"),
        );
    });
    let rebuilt = on_match_history(&host).expect("the own overview is rebuilt");
    assert_ne!(rebuilt, first, "the event starts a new build");
    let backend = Script::default().answer("get_match_history", vec![ok(json!([]))]);
    wait_immediate(fill_history(&host, &backend, rebuilt));
    assert_eq!(shown_ids(&host), [Some(11), Some(12)]);
    (host, number, first, rebuilt)
}

#[test]
fn after_the_event_a_queue_change_still_updates_the_list() {
    let (host, _, first, rebuilt) = after_the_event(live(&[(1, 420)]));
    // The filter belongs to the build on the page: the bar asks the state, and
    // a new list does not make a new bar.
    let build = host.history.borrow_mut().change_queue(Some(450));
    assert_eq!(build, rebuilt);
    let backend = Script::default().answer("get_match_history", vec![ok(json!([]))]);
    wait_immediate(fill_history(&host, &backend, build));
    assert_eq!(shown_ids(&host), [Some(12)], "the new window, filtered");
    assert_eq!(host.history.borrow().note, HistoryNote::Live);
    assert_eq!(
        backend.calls_of("get_match_history"),
        [json!({ "limit": 100, "offset": 0, "queueId": 450 })]
    );
    // The token the bar held before the event is the one that gets rejected.
    let stale = Script::default().answer("get_match_history", vec![ok(rows(&[99], 450))]);
    wait_immediate(fill_history(&host, &stale, first));
    assert_eq!(shown_ids(&host), [Some(12)]);
}

#[test]
fn after_the_event_sync_and_backfill_still_reload_list_note_and_source() {
    for riot in [false, true] {
        let (host, _, _, _) = after_the_event(live(&[(1, 420)]));
        host.with_store(|store| store.set_item("recRegion_v1", "EUW"));
        let build = host.history.borrow().current_build();
        let command = if riot {
            "riot_backfill"
        } else {
            "sync_match_history"
        };
        let backend = Script::default()
            .answer(command, vec![ok(json!({ "synced": 2 }))])
            .answer("get_match_history", vec![ok(rows(&[21, 22], 420))]);
        if riot {
            wait_immediate(run_backfill(&host, &backend, build));
        } else {
            wait_immediate(run_sync(&host, &backend, build));
        }
        assert_eq!(shown_ids(&host), [Some(21), Some(22)], "riot={riot}");
        let history = host.history.borrow();
        assert!(matches!(
            history.body,
            HistoryBody::Matches {
                source: HistorySource::Stored,
                ..
            }
        ));
        assert_eq!(
            history.note,
            HistoryNote::Stored(2),
            "the source note follows the new list"
        );
        assert_eq!(history.run, None);
    }
}

#[test]
fn the_unmount_after_an_event_still_leaves_the_page() {
    let (host, number, _, rebuilt) = after_the_event(live(&[(1, 420)]));
    host.history.borrow_mut().end_host(number);
    assert!(
        !host.history.borrow().is_mounted(),
        "the host number outlives the rebuild"
    );
    let backend = Script::default().answer("get_match_history", vec![ok(rows(&[5], 420))]);
    wait_immediate(fill_history(&host, &backend, rebuilt));
    assert_eq!(
        shown_ids(&host),
        [Some(11), Some(12)],
        "nothing renders after the unmount"
    );
}

#[test]
fn the_late_unmount_of_an_older_component_leaves_a_newer_one_standing() {
    // The overview opened twice (a sub-tab round trip): the drop of the first
    // component runs after the second one mounted.
    let host = FakeHost::new();
    let old = host.history.borrow_mut().begin_host(Vec::new());
    let new = host.history.borrow_mut().begin_host(Vec::new());
    host.history.borrow_mut().end_host(old);
    assert!(host.history.borrow().is_mounted());
    host.history.borrow_mut().end_host(new);
    assert!(!host.history.borrow().is_mounted());
}

// A detail answer belongs to the panel that asked for it.

fn detail_with(players: usize) -> Value {
    json!({
        "gameId": 7,
        "participants": (1..=players).map(|id| json!({ "participantId": id })).collect::<Vec<_>>(),
    })
}

fn players_of(host: &FakeHost, id: i64) -> Option<usize> {
    match host.history.borrow().panels.get(&id).map(|slot| &slot.load) {
        Some(PanelLoad::Ready(detail)) => detail.participants.value().map(Vec::len),
        _ => None,
    }
}

fn stale_detail(first: Answer, expect: &str) {
    let (host, _) = mounted(live(&[(1, 420)]));
    let backend = Script::default().answer(
        "get_match_detail",
        vec![first, Answer::Now(Ok(detail_with(3)))],
    );
    // The first panel asks…
    let request = host.history.borrow_mut().open_panel(7).expect("a request");
    let mut old = Box::pin(load_detail(&host, &backend, 7, request));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(old.as_mut(), &mut cx).is_pending());
    // …the list is rebuilt and the same game is opened again: a panel of its own.
    host.history.borrow_mut().rebuild(Vec::new());
    let second = host
        .history
        .borrow_mut()
        .open_panel(7)
        .expect("a new request");
    assert_ne!(request, second);
    wait_immediate(load_detail(&host, &backend, 7, second));
    assert_eq!(
        players_of(&host, 7),
        Some(3),
        "the new panel has its answer"
    );
    // The first answer arrives late.
    wait_immediate(old);
    assert_eq!(
        players_of(&host, 7),
        Some(3),
        "a late {expect} must not touch the new panel"
    );
}

#[test]
fn a_stale_detail_success_or_error_never_reaches_a_panel_opened_later() {
    stale_detail(Answer::Parked(Ok(detail_with(1))), "success");
    stale_detail(Answer::Parked(Err("LCU down".to_owned())), "error");
}

#[test]
fn a_stale_success_still_fills_the_cache_but_not_a_panel_that_is_still_loading() {
    let (host, _) = mounted(live(&[(1, 420)]));
    let backend = Script::default().answer(
        "get_match_detail",
        vec![
            Answer::Parked(Ok(detail_with(1))),
            Answer::Parked(Ok(detail_with(3))),
        ],
    );
    let first = host.history.borrow_mut().open_panel(7).expect("a request");
    let mut old = Box::pin(load_detail(&host, &backend, 7, first));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(old.as_mut(), &mut cx).is_pending());
    host.history.borrow_mut().rebuild(Vec::new());
    let second = host
        .history
        .borrow_mut()
        .open_panel(7)
        .expect("a new request");
    let mut newer = Box::pin(load_detail(&host, &backend, 7, second));
    assert!(std::future::Future::poll(newer.as_mut(), &mut cx).is_pending());
    // The old success lands while the new panel still waits for its own.
    wait_immediate(old);
    assert_eq!(
        host.history.borrow().cached_detail_ids(),
        [7],
        "the success is cached for the next open"
    );
    assert!(
        matches!(
            host.history.borrow().panels.get(&7).map(|slot| &slot.load),
            Some(PanelLoad::Loading)
        ),
        "the panel of the newer request keeps waiting"
    );
    wait_immediate(newer);
    assert_eq!(players_of(&host, 7), Some(3));
}

// The panels on the page own what they show; the cache only saves requests.

fn timeline_with_skill(slot: i64) -> Value {
    json!({ "participants": { "1": { "skills": [{ "t": 1, "slot": slot }] } } })
}

#[test]
fn evicting_a_game_from_the_cache_never_empties_a_finished_panel() {
    let host = FakeHost::new();
    let backend = Script::default().answer("get_match_timeline", vec![ok(timeline_with_skill(1))]);
    wait_immediate(ensure_timeline(&host, &backend, 1));
    assert!(matches!(
        host.history.borrow().timeline(1),
        TimelineView::Ready(Some(_))
    ));
    for game_id in 2..=52_i64 {
        let backend = Script::default().answer(
            "get_match_timeline",
            vec![ok(json!({ "participants": {} }))],
        );
        wait_immediate(ensure_timeline(&host, &backend, game_id));
    }
    assert!(
        !host.history.borrow().cached_timeline_ids().contains(&1),
        "game 1 left the reuse cache"
    );
    assert!(
        matches!(
            host.history.borrow().timeline(1),
            TimelineView::Ready(Some(_))
        ),
        "the panel on the page keeps its timeline"
    );
}

#[test]
fn evicting_a_pending_game_still_delivers_to_its_panel() {
    for riot in [false, true] {
        let host = FakeHost::new();
        let command = if riot {
            "get_match_v5_timeline"
        } else {
            "get_match_timeline"
        };
        let backend =
            Script::default().answer(command, vec![Answer::Parked(Ok(timeline_with_skill(1)))]);
        let mut pending: std::pin::Pin<Box<dyn std::future::Future<Output = ()>>> = if riot {
            Box::pin(ensure_timeline_v5(&host, &backend, 1))
        } else {
            Box::pin(ensure_timeline(&host, &backend, 1))
        };
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(pending.as_mut().poll(&mut cx).is_pending());
        // Fifty other games fill the cache while game 1 is on its way.
        for game_id in 2..=51_i64 {
            let other = Script::default().answer(command, vec![ok(json!({ "participants": {} }))]);
            if riot {
                wait_immediate(ensure_timeline_v5(&host, &other, game_id));
            } else {
                wait_immediate(ensure_timeline(&host, &other, game_id));
            }
        }
        let cached = if riot {
            host.history.borrow().cached_timeline_v5_ids()
        } else {
            host.history.borrow().cached_timeline_ids()
        };
        assert!(
            !cached.contains(&1),
            "the pending request lost its cache place (riot={riot})"
        );
        wait_immediate(pending);
        let delivered = if riot {
            matches!(
                host.history.borrow().timeline_v5(1),
                TimelineView::Ready(Some(_))
            )
        } else {
            matches!(
                host.history.borrow().timeline(1),
                TimelineView::Ready(Some(_))
            )
        };
        assert!(
            delivered,
            "the completion reaches the panel that waits (riot={riot})"
        );
    }
}

// A timeline answer belongs to the request that asked for it. When the cache
// evicted a game while its request was on the way and the panel was built
// again, the late answer of the first request meets the second one's panel and
// cache entry: it must change neither.

/// What the late first request answers.
#[derive(Clone, Copy, Debug)]
enum Late {
    Success,
    Nothing,
    Failure,
}

/// One timeline request of the skill (`riot` false) or the Riot kind.
fn ask<'a>(
    riot: bool,
    host: &'a FakeHost,
    backend: &'a Script,
    game_id: i64,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + 'a>> {
    if riot {
        Box::pin(ensure_timeline_v5(host, backend, game_id))
    } else {
        Box::pin(ensure_timeline(host, backend, game_id))
    }
}

/// The first request of game 1 is parked, fifty other games evict it, the
/// history is rebuilt and game 1 opened again: the second request completes
/// first, then the first one answers late. Returns what the panel shows and
/// whether the cache still holds the second answer.
fn late_first_timeline(riot: bool, late: Late) -> (Value, Value, bool) {
    let command = if riot {
        "get_match_v5_timeline"
    } else {
        "get_match_timeline"
    };
    let tagged = |tag: &str| json!({ "participants": { tag: {} } });
    let first = match late {
        Late::Success => Answer::Parked(Ok(tagged("first"))),
        Late::Nothing => Answer::Parked(Ok(Value::Null)),
        Late::Failure => Answer::Parked(Err("LCU down".to_owned())),
    };
    let host = FakeHost::new();
    let backend = Script::default().answer(command, vec![first, ok(tagged("second"))]);
    let mut a = ask(riot, &host, &backend, 1);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(a.as_mut().poll(&mut cx).is_pending());
    for game_id in 2..=51_i64 {
        let other = Script::default().answer(command, vec![ok(json!({ "participants": {} }))]);
        wait_immediate(ask(riot, &host, &other, game_id));
    }
    host.history.borrow_mut().rebuild(Vec::new());
    // Panel B: the cache lost game 1, so it asks again.
    wait_immediate(ask(riot, &host, &backend, 1));
    let shown = |host: &FakeHost| {
        let history = host.history.borrow();
        if riot {
            serde_json::to_value(match history.timeline_v5(1) {
                TimelineView::Ready(Some(timeline)) => Some((*timeline).clone()),
                _ => None,
            })
        } else {
            serde_json::to_value(match history.timeline(1) {
                TimelineView::Ready(Some(timeline)) => Some((*timeline).clone()),
                _ => None,
            })
        }
        .expect("a timeline serializes")
    };
    let before = shown(&host);
    wait_immediate(a);
    let after = shown(&host);
    // The cache hands the second answer to the next panel: no new request.
    let asked = backend.calls_of(command).len();
    wait_immediate(ask(riot, &host, &backend, 1));
    let reused = backend.calls_of(command).len() == asked;
    (before, after, reused)
}

#[test]
fn a_late_first_timeline_never_replaces_the_panel_of_the_second_request() {
    for riot in [false, true] {
        for late in [Late::Success, Late::Nothing, Late::Failure] {
            let (before, after, reused) = late_first_timeline(riot, late);
            assert_eq!(
                before["participants"]
                    .as_object()
                    .map(|map| map.keys().next().cloned()),
                Some(Some("second".to_owned())),
                "the second request filled the panel (riot={riot}, {late:?})"
            );
            assert_eq!(
                before, after,
                "the panel kept its answer (riot={riot}, {late:?})"
            );
            assert!(
                reused,
                "the cache kept the second answer (riot={riot}, {late:?})"
            );
        }
    }
}
