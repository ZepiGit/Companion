//! The jungle route controller (`JungleRoute.create` of ui/jungle-route.js)
//! on hand-moved clocks: the cases of `ui/tests/jungle-route.test.mjs` that
//! look at the controller's snapshot itself. What the overlay shows for a
//! sequence of ticks and answers is pinned to the running page by the
//! panel's golden file (companion-overlay `tests/panel_jungle_route.rs`).

use companion_core::overlay::jungle_route::{
    Clocks, Controller, Gates, RouteRequest, Side, Status, Step,
};
use serde_json::{json, Value};

const FETCHED: f64 = 1_700_000_000_000.0;
const ON: Gates = Gates {
    enabled: true,
    master_enabled: true,
};
const START: Clocks = Clocks {
    wall_ms: 1_800_000_000_000.0,
    mono_ms: 5_000.0,
};

fn later(clocks: Clocks, ms: f64) -> Clocks {
    Clocks {
        wall_ms: clocks.wall_ms + ms,
        mono_ms: clocks.mono_ms + ms,
    }
}

/// A `live` payload of the own Lee Sin on Map 11, observed at `clocks`.
fn live(clocks: Clocks, game_time: f64) -> Value {
    json!({
        "inGame": true, "sessionKey": "lcd:42:1", "gameTime": game_time, "mode": "RIFT",
        "mapNumber": 11, "mapId": 11, "observedAtUnixMs": clocks.wall_ms, "events": [],
        "players": [
            { "key": "Me#EUW", "isMe": true, "championKey": "LeeSin", "team": "ORDER",
              "position": "JUNGLE", "spells": ["SummonerFlash", "SummonerSmite"] },
            { "key": "Enemy#EUW", "isMe": false, "championKey": "Diana", "team": "CHAOS",
              "spells": ["SummonerSmite", "SummonerFlash"] },
        ],
        "hud": { "gameClientRectPx": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
                 "gameForeground": true },
    })
}

fn route(steps: &[(i32, f64)], fetched_at: f64) -> Value {
    json!({
        "status": "ok", "source": "blitz-junglePaths", "fetchedAtUnixMs": fetched_at,
        "steps": steps.iter().map(|(camp, time)| json!({ "campId": camp, "expectedTime": time })).collect::<Vec<_>>(),
    })
}

const LEE_BLUE: [(i32, f64); 3] = [(4, 105.0), (3, 119.0), (13, 152.0)];

/// A controller that has asked for its route and got `answer`.
fn answered(answer: &Value) -> (Controller, RouteRequest) {
    let mut controller = Controller::new();
    let request = controller
        .observe(Some(&live(START, 100.0)), ON, START)
        .expect("a fresh tick of a Smite jungler asks for its route");
    controller.commit(request.id, Some(answer), START);
    (controller, request)
}

#[test]
fn the_request_names_the_champion_and_the_side() {
    let mut controller = Controller::new();
    let request = controller
        .observe(Some(&live(START, 100.0)), ON, START)
        .expect("a request");
    assert_eq!(request.champion_key, "LeeSin");
    assert_eq!(request.side, Side::Blue);
    assert_eq!(request.side.as_str(), "blue");
}

#[test]
fn initial_disabled_and_waiting_snapshots_are_empty() {
    let controller = Controller::new();
    let snapshot = controller.get(START);
    assert_eq!(snapshot.status, Status::Disabled);
    assert_eq!(snapshot.status.as_str(), "disabled");
    assert!(snapshot.session_key.is_none() && snapshot.steps.is_empty());
    // A tick of nobody is waiting for a game, not disabled.
    let mut waiting = Controller::new();
    assert!(waiting.observe(None, ON, START).is_none());
    assert_eq!(waiting.get(START).status.as_str(), "waiting_game");
    // Both gates must be on, and each one alone ends everything.
    for gates in [
        Gates {
            enabled: false,
            master_enabled: true,
        },
        Gates {
            enabled: true,
            master_enabled: false,
        },
    ] {
        let mut controller = Controller::new();
        assert!(controller
            .observe(Some(&live(START, 100.0)), gates, START)
            .is_none());
        assert_eq!(controller.get(START).status, Status::Disabled);
    }
}

#[test]
fn reading_the_snapshot_never_changes_the_session() {
    let (controller, _) = answered(&route(&LEE_BLUE, FETCHED));
    assert_eq!(controller.get(START).status, Status::Ready);
    // The evidence ran out: the snapshot is empty, but nothing was dropped.
    assert_eq!(
        controller.get(later(START, 1_500.0)).status,
        Status::WaitingGame
    );
    assert!(controller.get(later(START, 1_500.0)).steps.is_empty());
    assert_eq!(controller.get(START).status, Status::Ready);
}

#[test]
fn the_evidence_is_fresh_up_to_and_including_1200_ms_on_both_clocks() {
    let (controller, _) = answered(&route(&LEE_BLUE, FETCHED));
    // Only the arrival ages.
    let mono = |ms| Clocks {
        mono_ms: START.mono_ms + ms,
        ..START
    };
    assert_eq!(controller.get(mono(1_200.0)).status, Status::Ready);
    assert_eq!(controller.get(mono(1_201.0)).status, Status::WaitingGame);
    // Only the source ages; a source time in the future is no evidence.
    let wall = |ms| Clocks {
        wall_ms: START.wall_ms + ms,
        ..START
    };
    assert_eq!(controller.get(wall(1_200.0)).status, Status::Ready);
    assert_eq!(controller.get(wall(1_201.0)).status, Status::WaitingGame);
    assert_eq!(controller.get(wall(-1.0)).status, Status::WaitingGame);
}

#[test]
fn an_explicit_unavailable_keeps_its_source_time_and_every_failure_loses_it() {
    let unavailable = json!({
        "status": "unavailable", "source": "blitz-junglePaths",
        "fetchedAtUnixMs": FETCHED, "steps": [],
    });
    let (controller, _) = answered(&unavailable);
    let snapshot = controller.get(START);
    assert_eq!(snapshot.status, Status::Unavailable);
    assert_eq!(snapshot.fetched_at, Some(FETCHED));
    assert!(snapshot.steps.is_empty());
    // A failed call and a route nobody can use are unavailable without a time.
    for answer in [
        Value::Null,
        json!("route"),
        json!([]),
        route(&[(6, 90.0)], FETCHED),
        route(&[(4, -1.0)], FETCHED),
        route(&LEE_BLUE, 1.5),
        route(&[], FETCHED),
    ] {
        let (controller, _) = answered(&answer);
        let snapshot = controller.get(START);
        assert_eq!(snapshot.status, Status::Unavailable, "{answer}");
        assert_eq!(snapshot.fetched_at, None, "{answer}");
    }
    // An error of the host call is a `None` answer.
    let mut failed = Controller::new();
    let request = failed
        .observe(Some(&live(START, 100.0)), ON, START)
        .expect("a request");
    failed.commit(request.id, None, START);
    assert_eq!(failed.get(START).status, Status::Unavailable);
}

#[test]
fn a_timed_out_route_keeps_who_it_was_for_and_loses_its_steps() {
    let long = route(&[(4, 160.0), (3, 120.0)], FETCHED);
    let mut controller = Controller::new();
    let request = controller
        .observe(Some(&live(START, 205.0)), ON, START)
        .expect("a request");
    controller.commit(request.id, Some(&long), START);
    // The highest expected time counts, not the last step: 160 + 45 = 205.
    let snapshot = controller.get(START);
    assert_eq!(snapshot.status, Status::Ready);
    assert_eq!(
        snapshot.steps,
        [
            Step {
                camp_id: 4,
                expected_time: 160.0
            },
            Step {
                camp_id: 3,
                expected_time: 120.0
            },
        ]
    );
    let next = later(START, 1_000.0);
    controller.observe(Some(&live(next, 205.001)), ON, next);
    let snapshot = controller.get(next);
    assert_eq!(snapshot.status, Status::TimedOut);
    assert!(snapshot.steps.is_empty());
    assert_eq!(
        (
            snapshot.session_key.as_deref(),
            snapshot.player_key.as_deref(),
            snapshot.champion_key.as_deref(),
            snapshot.side,
            snapshot.fetched_at,
            snapshot.game_time,
        ),
        (
            Some("lcd:42:1"),
            Some("Me#EUW"),
            Some("LeeSin"),
            Some(Side::Blue),
            Some(FETCHED),
            Some(205.001)
        )
    );
}

#[test]
fn a_replayed_tick_asks_for_nothing_and_renews_nothing() {
    let (mut controller, _) = answered(&route(&LEE_BLUE, FETCHED));
    let replay = later(START, 1_000.0);
    // The same tuple with the source time it already had.
    let tick = live(START, 100.0);
    assert!(controller.observe(Some(&tick), ON, replay).is_none());
    assert!(controller.observe(Some(&tick), ON, replay).is_none());
    let snapshot = controller.get(replay);
    assert_eq!(snapshot.status, Status::Ready);
    assert_eq!(snapshot.game_time, Some(100.0));
    // 300 ms later the first arrival is 1300 ms old.
    assert_eq!(
        controller.get(later(START, 1_300.0)).status,
        Status::WaitingGame
    );
}

#[test]
fn a_game_clock_running_backwards_within_a_session_asks_again() {
    let (mut controller, first) = answered(&route(&LEE_BLUE, FETCHED));
    let next = later(START, 1_000.0);
    let request = controller
        .observe(Some(&live(next, 40.0)), ON, next)
        .expect("a rewind is a new request");
    assert_ne!(request.id, first.id);
    let snapshot = controller.get(next);
    assert_eq!(snapshot.status, Status::Loading);
    assert!(snapshot.steps.is_empty() && snapshot.fetched_at.is_none());
}

#[test]
fn an_answer_of_a_request_that_is_not_the_newest_changes_nothing() {
    let mut controller = Controller::new();
    let old = controller
        .observe(Some(&live(START, 100.0)), ON, START)
        .expect("a request");
    let off = Gates {
        enabled: false,
        master_enabled: true,
    };
    controller.observe(Some(&live(START, 100.0)), off, START);
    let new = controller
        .observe(Some(&live(later(START, 1.0), 101.0)), ON, later(START, 1.0))
        .expect("switching on again asks again");
    // The old request's route, as an answer and as an error, is dropped.
    controller.commit(old.id, Some(&route(&LEE_BLUE, FETCHED)), later(START, 1.0));
    assert_eq!(controller.get(later(START, 1.0)).status, Status::Loading);
    controller.commit(old.id, None, later(START, 1.0));
    assert_eq!(controller.get(later(START, 1.0)).status, Status::Loading);
    controller.commit(new.id, Some(&route(&LEE_BLUE, FETCHED)), later(START, 1.0));
    assert_eq!(controller.get(later(START, 1.0)).status, Status::Ready);
}
