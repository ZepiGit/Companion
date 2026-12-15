//! What the overlay process does while nothing consumes its work: consumers
//! whose switch is off ask the host nothing, a hidden window without a bridge
//! binding schedules no minimap wake and builds no frame, and each of them
//! starts the moment its switch or binding is there (positive controls).

mod common;

use std::sync::Mutex;
use std::time::Duration;

use common::event;
use common::helpers::HandClock;
use companion_core::overlay::jungle_route::{RouteRequest, Status};
use companion_core::overlay::jungler_page::HydrationId;
use companion_ipc::events::EventName;
use companion_overlay::app::{connect_consumers, receive_event, OverlayApp, Shell};
use companion_overlay::hydration::Snapshot;
use companion_overlay::store::OverlayState;
use serde_json::{json, Value};

#[derive(Default)]
struct Calls {
    trackers: Mutex<Vec<HydrationId>>,
    routes: Mutex<Vec<RouteRequest>>,
    snapshots: Mutex<Vec<Snapshot>>,
    frames: Mutex<Vec<Value>>,
}

impl Shell for Calls {
    fn fetch_jungle_route(&self, request: RouteRequest) {
        self.routes.lock().expect("calls").push(request);
    }
    fn fetch_jungler_snapshot(&self, id: HydrationId) {
        self.trackers.lock().expect("calls").push(id);
    }
    fn fetch_snapshot(&self, request: Snapshot) {
        self.snapshots.lock().expect("calls").push(request);
    }
    fn publish_minimap(&self, frame: Value) {
        self.frames.lock().expect("calls").push(frame);
    }
}

impl Calls {
    fn trackers(&self) -> Vec<HydrationId> {
        std::mem::take(&mut *self.trackers.lock().expect("calls"))
    }
    fn routes(&self) -> Vec<RouteRequest> {
        std::mem::take(&mut *self.routes.lock().expect("calls"))
    }
    fn snapshots(&self) -> Vec<Snapshot> {
        std::mem::take(&mut *self.snapshots.lock().expect("calls"))
    }
}

fn storage_change(key: &str, value: &str) -> companion_ipc::events::AppEvent {
    event(
        EventName::AppStorageChanged,
        json!({ "key": key, "value": value, "sourceId": "main" }),
    )
}

fn rift(clock: &HandClock) -> Value {
    json!({
        "inGame": true, "gameMode": "CLASSIC", "mapNumber": 11, "mapId": 11,
        "queueId": 420, "mapTerrain": "Default", "gameId": 12, "sessionKey": "first",
        "gameTime": 20, "observedAtUnixMs": clock.unix_now(), "position": "JUNGLE",
        "players": [{"isMe": true, "key": "me", "championKey": "LeeSin",
            "team": "ORDER", "spells": ["SummonerSmite", "SummonerFlash"]}]
    })
}

fn arena() -> Value {
    json!({"inGame": true, "gameMode": "CHERRY", "queueId": 1700, "mapId": 30})
}

fn aram() -> Value {
    json!({"inGame": true, "gameMode": "ARAM", "mapId": 12, "queueId": 450,
        "mapNumber": 12, "gameId": 13, "mapTerrain": "Default"})
}

fn enabled(clock: &HandClock) -> OverlayState {
    let mut state = OverlayState::new()
        .with_page_clock(clock.page_clock())
        .with_wall_clock(clock.wall_clock());
    state.apply_control_snapshot(&json!({"enabled": true, "revision": 1}));
    state
}

#[test]
fn consumers_with_their_switch_off_ask_the_host_nothing() {
    let shell = Calls::default();
    let clock = HandClock::new();
    let mut state = enabled(&clock);
    connect_consumers(&mut state, &shell);
    for live in [rift(&clock), arena(), aram()] {
        receive_event(&mut state, &event(EventName::Live, live), None, &shell);
    }
    assert!(shell.trackers().is_empty());
    assert!(shell.routes().is_empty());
    assert!(
        shell.snapshots().is_empty(),
        "no augment and no relic call while both switches are off"
    );
}

#[test]
fn each_activation_asks_once_and_only_in_an_eligible_game() {
    let shell = Calls::default();
    let mut state = enabled(&HandClock::new());
    connect_consumers(&mut state, &shell);
    receive_event(&mut state, &event(EventName::Live, arena()), None, &shell);

    receive_event(
        &mut state,
        &storage_change("mayhemTier_v1", "1"),
        None,
        &shell,
    );
    let asked = shell.snapshots();
    assert!(matches!(asked[..], [Snapshot::Augments(_)]), "{asked:?}");

    receive_event(
        &mut state,
        &storage_change("mayhemTier_v1", "0"),
        None,
        &shell,
    );
    receive_event(
        &mut state,
        &storage_change("mayhemTier_v1", "1"),
        None,
        &shell,
    );
    let resumed = shell.snapshots();
    assert!(matches!(resumed[..], [Snapshot::Augments(_)]));
    assert_ne!(
        asked, resumed,
        "the first response cannot satisfy the new activation"
    );
    receive_event(&mut state, &event(EventName::Live, arena()), None, &shell);
    assert!(shell.snapshots().is_empty());

    receive_event(
        &mut state,
        &storage_change("relicTracker_v1", r#"{"enabled":true}"#),
        None,
        &shell,
    );
    assert!(shell.snapshots().is_empty(), "no relics in Arena");
    receive_event(&mut state, &event(EventName::Live, aram()), None, &shell);
    assert_eq!(shell.snapshots(), [Snapshot::Relics(1)]);
    receive_event(
        &mut state,
        &storage_change("relicTracker_v1", r#"{"enabled":false}"#),
        None,
        &shell,
    );
    assert!(shell.snapshots().is_empty(), "stopping is not a request");
    receive_event(
        &mut state,
        &storage_change("relicTracker_v1", r#"{"enabled":true}"#),
        None,
        &shell,
    );
    assert_eq!(shell.snapshots(), [Snapshot::Relics(2)]);
}

#[test]
fn a_switch_flipped_before_the_start_asks_nothing_until_the_start() {
    let shell = Calls::default();
    let mut state = enabled(&HandClock::new());
    receive_event(&mut state, &event(EventName::Live, arena()), None, &shell);
    receive_event(
        &mut state,
        &storage_change("mayhemTier_v1", "1"),
        None,
        &shell,
    );
    assert!(shell.snapshots().is_empty());
    connect_consumers(&mut state, &shell);
    assert!(matches!(shell.snapshots()[..], [Snapshot::Augments(_)]));
}

#[test]
fn tracker_retry_and_route_follow_visibility_master_profile_and_session() {
    let clock = HandClock::new();
    let shell = Calls::default();
    let mut state = enabled(&clock);
    state.apply_storage_snapshot([
        ("jungleTracker_v1", r#"{"enabled":true}"#),
        ("jungleRoute_v1", "1"),
    ]);
    connect_consumers(&mut state, &shell);
    receive_event(&mut state, &event(EventName::Live, arena()), None, &shell);
    assert!(shell.trackers().is_empty() && shell.routes().is_empty());
    state.set_window_visible(false);
    receive_event(
        &mut state,
        &event(EventName::Live, rift(&clock)),
        None,
        &shell,
    );
    assert!(shell.trackers().is_empty() && shell.routes().is_empty());
    state.set_window_visible(true);
    let first = state.take_jungler_requests()[0];
    let route = state.take_route_requests().remove(0);
    state.commit_jungler_snapshot(first, Err("offline".into()));
    assert!(state.jungler().next_retry_ms().is_some());
    let hidden = storage_change(
        "overlayProfiles_v1",
        r#"{"defaultLayout":{"hidden":["jungler","jungle-route"]}}"#,
    );
    receive_event(&mut state, &hidden, None, &shell);
    assert!(state.jungler_wake(state.evidence_now()).is_none());
    state.commit_jungle_route(route.id, Err("late".into()));
    assert_eq!(
        state.jungle_route(state.evidence_now()).status,
        Status::Disabled
    );
    clock.advance(6000);
    state.run_jungler(state.evidence_now());
    receive_event(
        &mut state,
        &event(EventName::Live, rift(&clock)),
        None,
        &shell,
    );
    assert!(shell.trackers().is_empty() && shell.routes().is_empty());
    receive_event(
        &mut state,
        &storage_change("overlayProfiles_v1", "{}"),
        None,
        &shell,
    );
    let resumed = shell.trackers()[0];
    assert_ne!(first, resumed);
    assert_ne!(route.id, shell.routes()[0].id);
    receive_event(
        &mut state,
        &event(
            EventName::OverlayControl,
            json!({"enabled":false,"revision":2}),
        ),
        None,
        &shell,
    );
    receive_event(
        &mut state,
        &event(
            EventName::OverlayControl,
            json!({"enabled":true,"revision":3}),
        ),
        None,
        &shell,
    );
    let current = shell.trackers()[0];
    assert_ne!(resumed, current);
    assert_eq!(shell.routes().len(), 1);
    state.commit_jungler_snapshot(resumed, Err("stale".into()));
    assert_eq!(state.jungler().next_retry_ms(), None);
    state.commit_jungler_snapshot(current, Err("offline".into()));
    clock.advance(5001);
    state.run_jungler(state.evidence_now());
    assert_eq!(state.take_jungler_requests().len(), 1);
    receive_event(
        &mut state,
        &event(EventName::Live, json!({"inGame":false})),
        None,
        &shell,
    );
    assert!(state.jungler_wake(state.evidence_now()).is_none());
    assert!(shell.trackers().is_empty() && shell.routes().is_empty());
}

#[test]
fn disabled_panels_and_unbound_minimap_have_no_idle_or_evidence_timer() {
    let clock = HandClock::new();
    let mut state = enabled(&clock);
    let shell = Calls::default();
    state.apply_storage_snapshot([
        ("itemProgress_v1", "0"),
        ("skills_v1", "0"),
        ("itemdiff_v1", "0"),
        ("timers_v1", "0"),
        ("inhibitors_v1", "0"),
    ]);
    connect_consumers(&mut state, &shell);
    receive_event(
        &mut state,
        &event(EventName::Live, rift(&clock)),
        None,
        &shell,
    );
    let now = state.evidence_now();
    assert!(state.minimap_expiry().is_none());
    assert_eq!(
        OverlayApp::new(state.clone(), false).repaint_after(now),
        Duration::MAX
    );
    receive_event(&mut state, &storage_change("timers_v1", "1"), None, &shell);
    assert!(state.minimap_expiry().is_some());
    assert!(OverlayApp::new(state, false).repaint_after(now) < Duration::MAX);
}

fn hidden_state(binding: bool, shell: &Calls) -> OverlayState {
    let mut state = OverlayState::new();
    state.set_window_visible(false);
    let mut live = json!({ "inGame": false });
    if binding {
        live["evidenceBinding"] = json!({ "gameId": 1 });
    }
    receive_event(&mut state, &event(EventName::Live, live), None, shell);
    state
}

#[test]
fn a_hidden_window_without_a_bridge_binding_has_no_minimap_wake() {
    let mut off = hidden_state(false, &Calls::default());
    off.set_minimap_expiry(Some(Duration::from_millis(1201)));
    let app = OverlayApp::new(off, false);
    assert_eq!(app.repaint_after(Duration::from_secs(1)), Duration::MAX);

    let mut on = hidden_state(true, &Calls::default());
    on.set_minimap_expiry(Some(Duration::from_millis(1201)));
    let app = OverlayApp::new(on, false);
    assert_eq!(
        app.repaint_after(Duration::from_secs(1)),
        Duration::from_millis(201),
        "the bridge's expiry publish still wakes the hidden window"
    );
}

#[test]
fn a_hidden_window_without_a_bridge_binding_builds_and_publishes_no_frame() {
    let unbound = Calls::default();
    let mut off = hidden_state(false, &unbound);
    companion_overlay::bridge_frame::after_event(&mut off, Duration::from_secs(1), &unbound);
    assert!(unbound.frames.lock().expect("calls").is_empty());
    assert_eq!(off.minimap_expiry(), None);

    let bound = Calls::default();
    let _on = hidden_state(true, &bound);
    let frames = bound.frames.lock().expect("calls");
    assert_eq!(frames.len(), 1, "the bound bridge still gets its frame");
    assert_eq!(frames[0]["markers"], json!([]));
}
