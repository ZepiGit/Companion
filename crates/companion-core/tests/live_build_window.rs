//! The expected build window of the performance card: the player's own
//! earlier purchase times of the same completed item, filtered to the same
//! context, as an interquartile range from five games on. The catalog is the
//! checked-in raw Data Dragon 16.24.1 slice through the production importer.

use companion_core::items::{ItemContext, ItemDb, ItemMode};
use companion_core::live_board::build_window::{
    candidates, classify, item_events, purchase_time, quartiles, window, BuildWindow, ItemEvent,
    WindowKey, WindowRequest, WindowStatus, WindowVerdict, MIN_GAMES, TIMELINE_SAMPLE,
};
use companion_core::live_board::performance::{
    ProgressInputs, ProgressLine, ProgressState, TargetFact,
};
use companion_core::patch::PatchFamily;
use companion_core::profile_history::data::{HistoryRow, Timeline};
use serde_json::{json, Value};

const PATCH: &str = "16.24.1";
const SLICE: &str = include_str!("fixtures/dd-item-16.24.1-slice.json");
const ME: &str = "puuid-me";
/// Infinity Edge, Blade of the Ruined King: completed items in the slice.
const IE: i64 = 3031;
const BOTRK: i64 = 3153;
/// Doran's Blade and B. F. Sword: never a completed item.
const DORAN: i64 = 1055;
const BF: i64 = 1038;

fn db() -> ItemDb {
    let data: Value = serde_json::from_str(SLICE).expect("the DD slice is JSON");
    ItemDb::from_data_dragon(&data, None, PATCH, "en_US")
        .expect("the DD slice normalizes")
        .with_versions(Some(PATCH.to_owned()), Some(PATCH.to_owned()))
}

fn rules() -> ItemContext {
    ItemContext {
        mode: ItemMode::Rift,
        map_id: Some(11),
        asset_version: Some(PATCH.to_owned()),
        mode_variant: None,
        champion_id: Some(1),
    }
}

fn key() -> WindowKey {
    WindowKey {
        account: ME.to_owned(),
        champion_id: 1,
        queue_id: 420,
        role: "TOP",
        patch: PatchFamily {
            major: 16,
            minor: 24,
        },
    }
}

fn request() -> WindowRequest {
    WindowRequest {
        ticket: 1,
        key: key(),
        game_id: Some(500),
        started_at_ms: 1_000_000.0,
    }
}

/// One stored history row of the own account in the exact context.
fn row(game_id: i64, created_at: f64) -> Value {
    json!({
        "gameId": game_id, "puuid": ME, "participantId": 3, "championId": 1,
        "queueId": 420, "gameMode": "CLASSIC", "position": "TOP",
        "gameVersion": "16.24.735.1234", "createdAt": created_at,
    })
}

fn rows(values: &[Value]) -> Vec<HistoryRow> {
    HistoryRow::from_values(values)
}

fn ids(request: &WindowRequest, values: &[Value]) -> Vec<i64> {
    candidates(&rows(values), request)
        .iter()
        .map(|c| c.game_id)
        .collect()
}

/// A timeline answer of participant 3 with these `(ms, item, kind)` events.
fn timeline(events: &[(i64, i64, &str)]) -> Timeline {
    let items: Vec<Value> = events
        .iter()
        .map(|(t, id, kind)| json!({"t": t, "itemId": id, "kind": kind}))
        .collect();
    serde_json::from_value(json!({"participants": {"3": {"items": items, "skills": []}}}))
        .expect("timeline parses")
}

/// A game whose first completed item is Infinity Edge at `sec` seconds.
fn ie_game(sec: i64) -> Vec<ItemEvent> {
    item_events(
        &timeline(&[(60_000, DORAN, "buy"), (sec * 1000, IE, "buy")]),
        3,
    )
}

fn ie_window(games: &[Vec<ItemEvent>]) -> Option<BuildWindow> {
    window(games.iter().map(Vec::as_slice), &db(), &rules(), 1, IE)
}

#[test]
fn purchase_times_arrive_in_ms_and_leave_in_seconds() {
    let bought = item_events(&timeline(&[(754_500, IE, "buy")]), 3);
    assert_eq!(
        bought,
        [ItemEvent {
            at_sec: 754.5,
            item_id: IE,
            sale: false,
        }]
    );
    // Another participant's events are not the player's purchases.
    assert!(item_events(&timeline(&[(754_500, IE, "buy")]), 4).is_empty());
}

#[test]
fn quartiles_interpolate_between_real_purchase_times() {
    assert_eq!(
        quartiles(&[500.0, 100.0, 300.0, 200.0, 400.0]),
        Some((200.0, 400.0))
    );
    assert_eq!(
        quartiles(&[100.0, 200.0, 300.0, 400.0]),
        Some((175.0, 325.0))
    );
    assert_eq!(quartiles(&[600.0]), Some((600.0, 600.0)));
    assert_eq!(quartiles(&[]), None);
}

#[test]
fn four_games_give_no_window_and_five_give_one() {
    let four: Vec<_> = [800, 900, 1000, 1100].into_iter().map(ie_game).collect();
    assert_eq!(MIN_GAMES, 5);
    assert!(ie_window(&four).is_none());
    let mut five = four;
    five.push(ie_game(1200));
    let found = ie_window(&five).expect("five valid games");
    assert_eq!(found.games, 5);
    assert_eq!((found.q1_sec, found.q3_sec), (900.0, 1100.0));
    assert_eq!(found.ordinal, 1);
    assert_eq!(found.item_name, "Infinity Edge");
}

#[test]
fn only_the_same_item_at_the_same_full_item_ordinal_counts() {
    let mut games: Vec<_> = [800, 900, 1000, 1100].into_iter().map(ie_game).collect();
    // Here IE is the second completed item: no evidence for the first.
    games.push(item_events(
        &timeline(&[(600_000, BOTRK, "buy"), (1_300_000, IE, "buy")]),
        3,
    ));
    assert!(ie_window(&games).is_none());
    let second = window(games.iter().map(Vec::as_slice), &db(), &rules(), 2, IE);
    assert!(
        second.is_none(),
        "one game is no window for the second item"
    );
}

#[test]
fn sales_and_components_do_not_count_as_completed_purchases() {
    let sold = item_events(
        &timeline(&[(500_000, IE, "sell"), (900_000, BOTRK, "buy")]),
        3,
    );
    assert_eq!(purchase_time(&sold, &db(), &rules(), 1, BOTRK), Some(900.0));
    let games: Vec<_> = (0..5)
        .map(|i| item_events(&timeline(&[(500_000 + i, IE, "sell")]), 3))
        .collect();
    assert!(ie_window(&games).is_none());
    // Components never count as completed items.
    let parts = item_events(&timeline(&[(300_000, BF, "buy"), (900_000, IE, "buy")]), 3);
    assert_eq!(purchase_time(&parts, &db(), &rules(), 1, IE), Some(900.0));
}

#[test]
fn a_sale_changes_only_subsequent_full_item_ordinals() {
    let (db, rules) = (db(), rules());
    let bloodthirster = 3072;
    let events = item_events(
        &timeline(&[
            (200_000, IE, "buy"),
            (400_000, BOTRK, "buy"),
            (500_000, IE, "sell"),
            (600_000, bloodthirster, "buy"),
        ]),
        3,
    );
    for (id, ordinal, time) in [(IE, 1, 200.0), (BOTRK, 2, 400.0), (bloodthirster, 2, 600.0)] {
        assert_eq!(purchase_time(&events, &db, &rules, ordinal, id), Some(time));
    }
}

#[test]
fn a_component_sale_does_not_change_the_full_item_ordinal() {
    let events = item_events(
        &timeline(&[
            (100_000, BF, "buy"),
            (200_000, BOTRK, "buy"),
            (300_000, BF, "sell"),
            (400_000, IE, "buy"),
        ]),
        3,
    );
    assert_eq!(purchase_time(&events, &db(), &rules(), 2, IE), Some(400.0));
}

#[test]
fn a_repurchase_counts_once_at_the_earliest_matching_time_per_game() {
    let events = item_events(
        &timeline(&[
            (200_000, IE, "buy"),
            (300_000, IE, "sell"),
            (400_000, IE, "buy"),
        ]),
        3,
    );
    let games = vec![events; 5];
    assert!(ie_window(&games[..4]).is_none());
    let first = ie_window(&games).unwrap();
    assert_eq!((first.games, first.q1_sec, first.q3_sec), (5, 200.0, 200.0));
    assert_eq!(purchase_time(&games[0], &db(), &rules(), 2, IE), None);
}

#[test]
fn a_row_of_another_account_is_dropped() {
    let mut foreign = row(2, 10.0);
    foreign["puuid"] = json!("puuid-other");
    let mut missing = row(3, 10.0);
    missing.as_object_mut().unwrap().remove("puuid");
    assert_eq!(ids(&request(), &[row(1, 10.0), foreign, missing]), [1]);
}

#[test]
fn a_duplicated_game_counts_once() {
    assert_eq!(
        ids(&request(), &[row(1, 20.0), row(1, 20.0), row(2, 10.0)]),
        [1, 2]
    );
}

#[test]
fn the_running_game_and_later_games_are_excluded() {
    let running = row(500, 10.0);
    let later = row(4, 2_000_000.0);
    let mut undated = row(5, 0.0);
    undated.as_object_mut().unwrap().remove("createdAt");
    assert_eq!(
        ids(
            &request(),
            &[running, later, undated, row(6, 1_000_000.0), row(1, 10.0)]
        ),
        [1]
    );
}

#[test]
fn another_patch_family_or_no_patch_is_dropped() {
    let mut older = row(2, 10.0);
    older["gameVersion"] = json!("16.23.700.1");
    let mut none = row(3, 10.0);
    none.as_object_mut().unwrap().remove("gameVersion");
    let mut junk = row(4, 10.0);
    junk["gameVersion"] = json!("latest");
    assert_eq!(ids(&request(), &[row(1, 10.0), older, none, junk]), [1]);
}

#[test]
fn champion_queue_mode_and_role_must_match_exactly() {
    let mut champion = row(2, 10.0);
    champion["championId"] = json!(2);
    let mut queue = row(3, 10.0);
    queue["queueId"] = json!(440);
    let mut aram = row(4, 10.0);
    aram["gameMode"] = json!("ARAM");
    let mut role = row(5, 10.0);
    role["position"] = json!("MIDDLE");
    let mut no_role = row(6, 10.0);
    no_role.as_object_mut().unwrap().remove("position");
    assert_eq!(
        ids(
            &request(),
            &[row(1, 10.0), champion, queue, aram, role, no_role]
        ),
        [1]
    );
}

#[test]
fn the_timeline_sample_is_the_most_recent_candidates() {
    let many: Vec<Value> = (1..=14).map(|i| row(i, i as f64)).collect();
    let picked = ids(&request(), &many);
    assert_eq!(picked.len(), TIMELINE_SAMPLE);
    assert_eq!(picked, (5..=14).rev().collect::<Vec<i64>>());
}

#[test]
fn classification_needs_the_whole_observed_interval_on_one_side() {
    let w = BuildWindow {
        item_id: IE,
        item_name: "Infinity Edge".into(),
        ordinal: 1,
        q1_sec: 900.0,
        q3_sec: 1100.0,
        games: 5,
    };
    assert_eq!(classify(&w, 800.0, 850.0), Some(WindowVerdict::Earlier));
    assert_eq!(classify(&w, 950.0, 1000.0), Some(WindowVerdict::Within));
    assert_eq!(classify(&w, 900.0, 1100.0), Some(WindowVerdict::Within));
    assert_eq!(classify(&w, 1150.0, 1200.0), Some(WindowVerdict::Later));
    assert_eq!(classify(&w, 850.0, 950.0), None, "straddles Q1");
    assert_eq!(classify(&w, 1050.0, 1150.0), None, "straddles Q3");
}

// ---- the state: requests, stale answers and the rendered line ----------------

fn live(time: f64, items: &[i64]) -> Value {
    let items: Vec<Value> = items
        .iter()
        .map(|id| json!({"id": id, "count": 1}))
        .collect();
    json!({
        "inGame": true, "gameTime": time, "sessionKey": "live:1", "contextGeneration": 1,
        "gameId": 500, "queueId": 420, "gamePatch": "16.24.1", "observedAtUnixMs": 1_000_000.0 + time * 1000.0,
        "mode": "RIFT", "modeVariant": null, "team": "ORDER", "championId": 1,
        "validity": {"gold": true, "abilities": false, "scores": false}, "gold": 500.0,
        "players": [
          {"key":"me", "team":"ORDER", "isMe":true, "position":"TOP", "championId":1,
           "champion":"Aatrox", "level":9, "items": items}
        ]
    })
}

fn observe(state: &mut ProgressState, tick: &Value, db: &ItemDb, rules: &ItemContext) -> bool {
    state.observe(
        tick,
        &ProgressInputs {
            db,
            rules,
            target: Some(TargetFact::new(db, rules, IE, 3500.0)),
            skill_order: None,
        },
    )
}

fn rederive(state: &mut ProgressState, db: &ItemDb, rules: &ItemContext) -> bool {
    state.rederive(&ProgressInputs {
        db,
        rules,
        target: Some(TargetFact::new(db, rules, IE, 3500.0)),
        skill_order: None,
    })
}

fn window_lines(state: &ProgressState) -> Vec<companion_core::live_board::performance::WindowLine> {
    state
        .view()
        .map(|view| {
            view.lines
                .into_iter()
                .filter_map(|line| match line {
                    ProgressLine::BuildWindow(line) => Some(line),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Five matching games with IE as first completed item at 800..1200 s.
fn history() -> Vec<HistoryRow> {
    rows(&(1..=5).map(|i| row(i, i as f64)).collect::<Vec<_>>())
}

fn answer_all(state: &mut ProgressState, request: &WindowRequest) -> usize {
    let picked = state.window_history(request, &history());
    let mut added = 0;
    for candidate in &picked {
        let sec = 700 + candidate.game_id * 100;
        let tl = timeline(&[(sec * 1000, IE, "buy")]);
        added += usize::from(state.window_timeline(request.ticket, candidate.game_id, &tl));
    }
    added
}

#[test]
fn the_window_line_appears_before_the_purchase_and_classifies_it_after() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[DORAN]), &db, &rules);
    let request = state.window_request().expect("confirmed Rift context");
    assert_eq!(request.key, key());
    assert_eq!(request.game_id, Some(500));
    assert_eq!(request.started_at_ms, 1_000_000.0);
    assert!(state.window_request().is_none(), "one request per context");
    assert!(
        window_lines(&state).is_empty(),
        "no line before the answers"
    );
    assert_eq!(answer_all(&mut state, &request), 5);
    assert!(rederive(&mut state, &db, &rules));
    let lines = window_lines(&state);
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (lines[0].window.q1_sec, lines[0].window.q3_sec),
        (900.0, 1100.0)
    );
    assert_eq!(lines[0].window.games, 5);
    assert_eq!(lines[0].status, WindowStatus::Pending { now_sec: 840.0 });
    // Still missing at 860 s, owned at 880 s: earlier than the window.
    observe(&mut state, &live(860.0, &[DORAN]), &db, &rules);
    observe(&mut state, &live(880.0, &[DORAN, IE]), &db, &rules);
    let lines = window_lines(&state);
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0].status,
        WindowStatus::Observed {
            from_sec: 860.0,
            to_sec: 880.0,
            verdict: Some(WindowVerdict::Earlier),
        }
    );
}

#[test]
fn an_observation_gap_across_the_window_bound_gets_no_verdict() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(850.0, &[DORAN]), &db, &rules);
    let request = state.window_request().unwrap();
    answer_all(&mut state, &request);
    observe(&mut state, &live(950.0, &[DORAN, IE]), &db, &rules);
    assert_eq!(
        window_lines(&state)[0].status,
        WindowStatus::Observed {
            from_sec: 850.0,
            to_sec: 950.0,
            verdict: None,
        }
    );
}

#[test]
fn four_answered_games_show_no_line() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[DORAN]), &db, &rules);
    let request = state.window_request().unwrap();
    let picked = state.window_history(&request, &history());
    for candidate in picked.iter().take(4) {
        let tl = timeline(&[(900_000, IE, "buy")]);
        assert!(state.window_timeline(request.ticket, candidate.game_id, &tl));
    }
    rederive(&mut state, &db, &rules);
    assert!(window_lines(&state).is_empty());
    assert!(
        state.view().is_some(),
        "the card keeps the observed progress"
    );
}

#[test]
fn a_repeated_or_foreign_timeline_answer_counts_once() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[DORAN]), &db, &rules);
    let request = state.window_request().unwrap();
    state.window_history(&request, &history());
    let tl = timeline(&[(900_000, IE, "buy")]);
    assert!(state.window_timeline(request.ticket, 1, &tl));
    assert!(!state.window_timeline(request.ticket, 1, &tl), "duplicate");
    assert!(
        !state.window_timeline(request.ticket, 99, &tl),
        "not a candidate"
    );
    let mut tagged = tl.clone();
    tagged.game_id = Some(2).into();
    assert!(
        !state.window_timeline(request.ticket, 3, &tagged),
        "tagged for game 2"
    );
    assert!(
        state.window_history(&request, &history()).is_empty(),
        "history answered once"
    );
}

#[test]
fn answers_after_the_game_ended_or_for_the_previous_game_are_ignored() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[DORAN]), &db, &rules);
    let first = state.window_request().unwrap();
    state.end();
    assert!(state.window_history(&first, &history()).is_empty());
    assert!(!state.window_current(first.ticket));

    // The next game, same context: a new ticket; the old answers stay out.
    let mut next = live(30.0, &[]);
    next["gameId"] = json!(501);
    next["sessionKey"] = json!("live:2");
    observe(&mut state, &next, &db, &rules);
    let second = state.window_request().expect("a new game asks again");
    assert_ne!(first.ticket, second.ticket);
    assert!(state.window_history(&first, &history()).is_empty());
    let picked = state.window_history(&second, &history());
    let tl = timeline(&[(900_000, IE, "buy")]);
    assert!(!state.window_timeline(first.ticket, picked[0].game_id, &tl));
    assert!(state.window_timeline(second.ticket, picked[0].game_id, &tl));
}

#[test]
fn a_component_target_does_not_create_a_power_spike() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    observe(&mut state, &live(840.0, &[]), &db, &rules);
    assert!(state
        .view()
        .unwrap()
        .lines
        .iter()
        .any(|line| matches!(line, ProgressLine::Spike(_))));
    state.rederive(&ProgressInputs {
        db: &db,
        rules: &rules,
        target: Some(TargetFact::new(&db, &rules, BF, 1300.0)),
        skill_order: None,
    });
    assert!(!state
        .view()
        .unwrap()
        .lines
        .iter()
        .any(|line| matches!(line, ProgressLine::Spike(_))));
    assert!(state.current_summary().unwrap().spike.is_none());
}

#[test]
fn a_late_tick_cannot_reopen_an_ended_game_or_issue_another_read() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[]), &db, &rules);
    state.window_request().expect("the first history read");
    state.end();
    observe(&mut state, &live(850.0, &[IE]), &db, &rules);
    assert_eq!((state.view(), state.window_request()), (None, None));
    assert_eq!(state.current_summary().unwrap().observed_at_sec, 840.0);
}

#[test]
fn a_legal_item_table_of_another_patch_family_gives_no_window() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[]), &db, &rules);
    let request = state.window_request().unwrap();
    answer_all(&mut state, &request);
    rederive(&mut state, &db, &rules);
    assert_eq!(window_lines(&state).len(), 1);

    // Keep the table, its rows and the item context mutually compatible:
    // only the live game's patch family differs from the table's family.
    let patch = "16.23.1";
    let mut data: Value = serde_json::from_str(SLICE).unwrap();
    data["version"] = json!(patch);
    let other = ItemDb::from_data_dragon(&data, None, patch, "en_US")
        .unwrap()
        .with_versions(Some(patch.into()), Some(patch.into()));
    let other_rules = ItemContext {
        asset_version: Some(patch.into()),
        ..rules
    };
    let games = vec![ie_game(900); 5];
    assert!(window(games.iter().map(Vec::as_slice), &other, &other_rules, 1, IE).is_some());
    rederive(&mut state, &other, &other_rules);
    assert!(window_lines(&state).is_empty());
}

#[test]
fn an_account_change_drops_the_window() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[DORAN]), &db, &rules);
    let request = state.window_request().unwrap();
    answer_all(&mut state, &request);
    rederive(&mut state, &db, &rules);
    assert_eq!(window_lines(&state).len(), 1);
    state.bind_account("puuid-other");
    assert!(!state.window_current(request.ticket));
    assert!(window_lines(&state).is_empty());
}

#[test]
fn no_request_while_the_card_is_off_outside_the_rift_or_with_a_variant() {
    let (db, rules) = (db(), rules());
    let mut off = ProgressState::default();
    off.bind_account(ME);
    observe(&mut off, &live(840.0, &[DORAN]), &db, &rules);
    assert!(off.window_request().is_none());

    for (mode, game_mode, queue) in [
        ("ARAM", "ARAM", 450),
        ("MAYHEM", "KIWI", 2400),
        ("ARENA", "CHERRY", 1700),
    ] {
        let mut state = ProgressState::new(true);
        state.bind_account(ME);
        let mut tick = live(840.0, &[DORAN]);
        tick["mode"] = json!(mode);
        tick["gameMode"] = json!(game_mode);
        tick["queueId"] = json!(queue);
        observe(&mut state, &tick, &db, &rules);
        assert!(state.view().is_some(), "{mode} tick accepted");
        assert!(state.window_request().is_none(), "{mode}");
        assert!(window_lines(&state).is_empty(), "{mode}");
    }

    let mut variant = ProgressState::new(true);
    variant.bind_account(ME);
    let mut tick = live(840.0, &[DORAN]);
    tick["modeVariant"] = json!("project_jade");
    observe(&mut variant, &tick, &db, &rules);
    assert!(
        variant.window_request().is_none(),
        "no stored game proves a variant"
    );

    let mut unbound = ProgressState::new(true);
    observe(&mut unbound, &live(840.0, &[DORAN]), &db, &rules);
    assert!(unbound.window_request().is_none(), "no account, no history");

    let mut no_patch = ProgressState::new(true);
    no_patch.bind_account(ME);
    let mut tick = live(840.0, &[DORAN]);
    tick["gamePatch"] = json!(null);
    observe(&mut no_patch, &tick, &db, &rules);
    assert!(
        no_patch.window_request().is_none(),
        "no patch family, no window"
    );
}

#[test]
fn missing_date_and_conflicting_queue_cannot_start_a_read() {
    let (db, rules) = (db(), rules());
    for (field, value) in [("observedAtUnixMs", Value::Null), ("queueId", json!(450))] {
        let mut state = ProgressState::new(true);
        state.bind_account(ME);
        let mut tick = live(840.0, &[DORAN]);
        tick[field] = value;
        observe(&mut state, &tick, &db, &rules);
        assert!(state.window_request().is_none(), "{field}");
    }
}

#[test]
fn changing_role_clears_the_line_before_another_history_answer() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[DORAN]), &db, &rules);
    let first = state.window_request().unwrap();
    answer_all(&mut state, &first);
    rederive(&mut state, &db, &rules);
    assert_eq!(window_lines(&state).len(), 1);
    let mut tick = live(850.0, &[DORAN]);
    tick["players"][0]["position"] = json!("MIDDLE");
    observe(&mut state, &tick, &db, &rules);
    assert!(window_lines(&state).is_empty());
    assert!(!state.window_current(first.ticket));
    let next = state.window_request().unwrap();
    assert_eq!(next.key.role, "MID");
    assert_eq!(answer_all(&mut state, &next), 0);
    assert!(
        state.window_request().is_none(),
        "no retries after an empty answer"
    );
}

#[test]
fn the_purchase_and_next_target_share_one_line_and_one_history_read() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[DORAN]), &db, &rules);
    let request = state.window_request().unwrap();
    for candidate in state.window_history(&request, &history()) {
        let tl = timeline(&[(900_000, IE, "buy"), (1_500_000, BOTRK, "buy")]);
        state.window_timeline(request.ticket, candidate.game_id, &tl);
    }
    let next = ProgressInputs {
        db: &db,
        rules: &rules,
        target: Some(TargetFact::new(&db, &rules, BOTRK, 3200.0)),
        skill_order: None,
    };
    state.observe(&live(880.0, &[IE]), &next);
    let lines = window_lines(&state);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].window.item_id, IE);
    assert!(matches!(
        lines[0].status,
        WindowStatus::Observed {
            verdict: Some(WindowVerdict::Earlier),
            ..
        }
    ));
    state.observe(&live(890.0, &[IE]), &next);
    let lines = window_lines(&state);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].window.item_id, BOTRK);
    assert_eq!(lines[0].window.ordinal, 2);
    assert!(state.window_request().is_none());
    let variant = ItemContext {
        mode_variant: Some("explicit".into()),
        ..rules.clone()
    };
    state.rederive(&ProgressInputs {
        rules: &variant,
        ..next
    });
    assert!(window_lines(&state).is_empty());
    assert!(!state.window_current(request.ticket));
    assert!(state.window_request().is_none());
}

#[test]
fn switching_the_card_off_drops_the_line_and_its_requests() {
    let (db, rules) = (db(), rules());
    let mut state = ProgressState::new(true);
    state.bind_account(ME);
    observe(&mut state, &live(840.0, &[DORAN]), &db, &rules);
    let request = state.window_request().unwrap();
    state.set_enabled(false);
    assert!(!state.window_current(request.ticket));
    assert!(state.view().is_none());
}
