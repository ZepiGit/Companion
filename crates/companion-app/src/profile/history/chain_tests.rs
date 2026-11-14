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
        HistoryBody::Matches { rows, .. } => rows.iter().map(|row| row.game_id).collect(),
        _ => Vec::new(),
    }
}

/// A host whose history was built over `live`, like the overview opening.
fn mounted(live_rows: Vec<HistoryRow>) -> (FakeHost, u64) {
    let host = FakeHost::new();
    let mount = host.history.borrow_mut().begin_host(live_rows);
    (host, mount)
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
    let (host, mount) = mounted(live(&[(1, 420)]));
    let backend = Script::default().answer("get_match_history", vec![ok(rows(&[5], 420))]);
    host.history.borrow_mut().end_host(mount);
    wait_immediate(fill_history(&host, &backend, mount));
    assert_eq!(host.history.borrow().body, HistoryBody::Pending);
    // A rebuilt host is a new page: the answer of the old host is dropped too.
    let (host, old) = mounted(live(&[(1, 420)]));
    let newer = host.history.borrow_mut().begin_host(live(&[(2, 420)]));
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
    let (host, mount) = mounted(live(&[(1, 420)]));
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
    host.history.borrow_mut().end_host(rebuilt);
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
    let newer = host.history.borrow_mut().begin_host(Vec::new());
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
    let (host, mount) = mounted(Vec::new());
    host.history.borrow_mut().end_host(mount);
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
    match host.history.borrow().panels.get(&id) {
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
                host.history.borrow_mut().open_panel(7),
                "{id}: nothing cached yet"
            );
        }
        let backend = Script::default()
            .answer("get_match_detail", vec![answer_of(&spec["lcu"])])
            .answer("get_match_details", vec![answer_of(&spec["db"])]);
        wait_immediate(load_detail(&host, &backend, 7));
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
        host.history
            .borrow_mut()
            .panels
            .insert(id, PanelLoad::Loading);
        let backend = Script::default().answer(
            "get_match_detail",
            vec![ok(json!({ "gameId": id, "participants": [] }))],
        );
        wait_immediate(load_detail(&host, &backend, id));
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
        !state.open_panel(52),
        "the newest detail is cached: no request"
    );
    assert!(state.open_panel(1), "the evicted detail is fetched again");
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
