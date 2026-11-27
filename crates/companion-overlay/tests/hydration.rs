//! The start of the overlay process after the last publication of every
//! stream a panel reads: the state the host holds reaches the store although
//! no event brings it again, the way the page gets it.
//!
//! - storage and master switch: `storage_initialize` and `get_overlay_control`
//!   at the start (ui/storage.js:184, ui/overlay-control.js:55);
//! - client language and loading screen: `replay_runtime_snapshot`, which the
//!   host answers by publishing them again (ui/loadscreen.js:182-183);
//! - augment selection and heal relics: the snapshot calls of their consumers
//!   after they listen (ui/overlay.js:901-904, 1032-1046), answered behind the
//!   events the host sent before the answer;
//! - the enemy jungler's tracker: `tests/jungler_hydration.rs` and
//!   `panel_jungler.rs::a_game_that_is_already_running_shows_its_card_without_a_later_publication`.
//!
//! `live`, `move-mode` and `global-key` have no snapshot: the page only
//! listens to them, and so does the process.

#[path = "common/hangul_font.rs"]
mod hangul_font;
#[path = "common/wire_host.rs"]
mod wire_host;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::overlay::jungler_page::HydrationId;
use companion_core::prefs::Mutation;
use companion_ipc::events::{AppEvent, EventName};
use companion_ipc::protocol::session::{ClientSession, EventStream};
use companion_overlay::app::{commit_call, connect_consumers, receive_event, OverlayApp, Shell};
use companion_overlay::backend_pipe::PipeBackend;
use companion_overlay::hydration::{send, Call, OpenCalls, Snapshot};
use companion_overlay::preview::{FixturesDir, PreviewRuntime};
use companion_overlay::store::{millis, OverlayState, PageClock, WallClock};
use egui_kittest::Harness;
use serde_json::{json, Value};
use tokio::io::DuplexStream;
use wire_host::{host, play_queue, Met, Reply};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn runtime() -> PreviewRuntime {
    PreviewRuntime::load(&FixturesDir::new(
        repo_root().join("crates/companion-core/tests/fixtures/scenarios"),
    ))
    .expect("the preview runtime is recorded")
}

/// The payload of the first `name` event of the scenario's recorded round.
fn payload_of(scenario: &str, name: EventName) -> Value {
    let runtime = runtime();
    let event = runtime
        .scenario(scenario)
        .expect("recorded")
        .events()
        .iter()
        .find(|event| event.name == name)
        .expect("the round has the event")
        .clone();
    serde_json::from_str(event.payload.get()).expect("JSON")
}

fn event(name: EventName, payload: &Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(payload).expect("raw"),
    }
}

/// The page clock, moved by hand; the wall clock runs along with it from the
/// moment the browser preview recorded its round.
#[derive(Clone)]
struct Clock {
    micros: Arc<AtomicU64>,
    wall_base: f64,
}

impl Clock {
    fn new() -> Self {
        Self {
            micros: Arc::new(AtomicU64::new(1_000_000)),
            wall_base: runtime().wall_clock_ms(),
        }
    }

    fn advance(&self, ms: u64) {
        self.micros.fetch_add(ms * 1000, Ordering::SeqCst);
    }

    fn state(&self) -> OverlayState {
        let page = Arc::clone(&self.micros);
        let wall = Arc::clone(&self.micros);
        let base = self.wall_base;
        OverlayState::new()
            .with_page_clock(PageClock::from_fn(move || {
                page.load(Ordering::SeqCst) as f64 / 1e6
            }))
            .with_wall_clock(WallClock::from_fn(move || {
                base + (wall.load(Ordering::SeqCst) as f64 / 1e3 - 1000.0)
            }))
    }
}

/// Records the calls the store hands to its host.
#[derive(Default)]
struct Calls {
    snapshots: Mutex<Vec<Snapshot>>,
    jungler: Mutex<Vec<HydrationId>>,
}

impl Calls {
    fn snapshots(&self) -> Vec<Snapshot> {
        std::mem::take(&mut *self.snapshots.lock().expect("calls"))
    }
}

impl Shell for Calls {
    fn save_panel_pos(&self, _mutation: Mutation) {}

    fn finish_move_mode(&self) {}

    fn fetch_jungler_snapshot(&self, id: HydrationId) {
        self.jungler.lock().expect("calls").push(id);
    }

    fn fetch_snapshot(&self, request: Snapshot) {
        self.snapshots.lock().expect("calls").push(request);
    }
}

/// The page of `scenario` as it stands after its round, without the events
/// named in `left_out`: the publications the overlay process came too late
/// for.
fn started_after(
    scenario: &str,
    left_out: &[EventName],
    clock: &Clock,
    shell: &Calls,
) -> OverlayState {
    let runtime = runtime();
    let recorded = runtime.scenario(scenario).expect("recorded");
    let mut state = clock.state();
    state.apply_storage_snapshot(recorded.storage().iter().cloned());
    state.apply_control_snapshot(recorded.overlay_control());
    let items = runtime.catalog().expect("catalog").get();
    for event in recorded.events() {
        if !left_out.contains(&event.name) {
            receive_event(&mut state, event, items.as_deref(), shell);
        }
    }
    state
}

/// Calls the host for `request` the way the pipe shell does and plays the
/// event queue the way the event loop does: events and the answer in the
/// order the host sent them. `late` is how long the loop was busy before it
/// got to the queue: the time the call took, for the transport age.
async fn hydrate(
    session: &ClientSession<DuplexStream>,
    events: &mut EventStream,
    state: &mut OverlayState,
    request: Snapshot,
    shell: &Calls,
    late: impl FnOnce(),
) -> Met {
    let open = OpenCalls::default();
    send(
        session,
        &tokio::runtime::Handle::current(),
        &open,
        Call::Snapshot(request),
    );
    // The host has answered by the time the loop looks: everything it sent
    // is in the queue.
    tokio::time::sleep(Duration::from_millis(50)).await;
    late();
    let state = RefCell::new(state);
    play_queue(
        events,
        &open,
        |queued| receive_event(&mut state.borrow_mut(), &queued, None, shell),
        |call, answer| commit_call(&mut state.borrow_mut(), call, answer, shell),
    )
    .await
}

/// What the whole shell paints of `state` in a full-HD window at the
/// desktop's origin.
fn painted(state: OverlayState) -> Vec<&'static str> {
    let app = OverlayApp::new(state, true).with_catalog(runtime().catalog().expect("catalog"));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1920.0, 1080.0))
        .with_step_dt(0.05)
        .build_eframe(move |cc| {
            let dir = repo_root().join("crates/companion-app/assets/fonts");
            hangul_font::install_fonts(
                &cc.egui_ctx,
                std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font"),
                std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font"),
            );
            app
        });
    harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .expect("root viewport")
        .inner_rect = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1920.0, 1080.0),
    ));
    harness.run_steps(3);
    harness.state().painted().iter().copied().collect()
}

/// Applies every event the host has sent so far.
async fn take_published(events: &mut EventStream, state: &mut OverlayState, shell: &Calls) {
    while let Ok(Some(Ok(event))) =
        tokio::time::timeout(Duration::from_millis(100), events.next()).await
    {
        receive_event(state, &event, None, shell);
    }
}

#[tokio::test]
async fn the_storage_written_before_the_start_reaches_the_store_without_an_event() {
    let (session, _) = host(HashMap::from([(
        "storage_initialize",
        Reply::ok(json!({ "wards_v1": "1", "uiLang_v1": "de" })),
    )]))
    .await;
    let mut state = Clock::new().state();
    PipeBackend::new(session)
        .startup_into(&mut state)
        .await
        .expect("the start runs");

    assert_eq!(state.prefs().get("wards_v1"), Some("1"));
    assert_eq!(state.language(), "de");
}

#[tokio::test]
async fn a_master_switch_set_before_the_start_is_known_without_an_event() {
    let (session, _) = host(HashMap::from([(
        "get_overlay_control",
        Reply::ok(json!({ "enabled": true, "revision": 4 })),
    )]))
    .await;
    let mut state = Clock::new().state();
    assert!(!state.overlays_allowed(), "unknown until the snapshot");
    PipeBackend::new(session)
        .startup_into(&mut state)
        .await
        .expect("the start runs");

    assert!(state.overlays_allowed());
}

#[tokio::test]
async fn a_loading_screen_running_before_the_start_is_replayed_and_laid_out() {
    let loading = payload_of("loading-live", EventName::LoadingScreen);
    let (session, _) = host(HashMap::from([
        (
            "get_overlay_control",
            Reply::ok(json!({ "enabled": true, "revision": 1 })),
        ),
        (
            "replay_runtime_snapshot",
            Reply::ok(Value::Null).after(EventName::LoadingScreen, loading),
        ),
    ]))
    .await;
    let shell = Calls::default();
    let mut events = session.events().expect("the event stream");
    let mut state = Clock::new().state();
    PipeBackend::new(session.clone())
        .startup_into(&mut state)
        .await
        .expect("the start runs");
    take_published(&mut events, &mut state, &shell).await;

    let render = state
        .loadscreen()
        .render(&state.loadscreen_env(1920.0, 1080.0));
    assert!(!render.hidden, "{}", render.reason);
    assert_eq!(render.tracks.len(), 10, "every player has a track");
}

#[tokio::test]
async fn the_client_language_set_before_the_start_is_replayed() {
    let (session, _) = host(HashMap::from([(
        "replay_runtime_snapshot",
        Reply::ok(Value::Null).after(EventName::Locale, json!({ "locale": "de_DE" })),
    )]))
    .await;
    let shell = Calls::default();
    let mut events = session.events().expect("the event stream");
    let mut state = Clock::new().state();
    PipeBackend::new(session.clone())
        .startup_into(&mut state)
        .await
        .expect("the start runs");
    take_published(&mut events, &mut state, &shell).await;

    let locale = state
        .locale()
        .and_then(|locale| locale.value.locale.clone());
    assert_eq!(locale.as_deref(), Some("de_DE"));
}

#[tokio::test]
async fn an_offer_open_before_the_start_shows_its_plates_without_a_new_publication() {
    let clock = Clock::new();
    let shell = Calls::default();
    let mut state = started_after(
        "ingame-augment-choice",
        &[EventName::AugmentSelection],
        &clock,
        &shell,
    );
    assert!(
        !painted(state.clone()).contains(&"augment-badges"),
        "without the call the plates wait for the next publication"
    );

    connect_consumers(&mut state, &shell);
    let requests = shell.snapshots();
    let augments = requests
        .iter()
        .copied()
        .find(|request| matches!(request, Snapshot::Augments(_)))
        .expect("the augment consumer asks for its snapshot");
    let offer = payload_of("ingame-augment-choice", EventName::AugmentSelection);
    let (session, received) = host(HashMap::from([(
        "get_augment_selection_snapshot",
        Reply::ok(offer),
    )]))
    .await;
    let mut events = session.events().expect("the event stream");
    hydrate(&session, &mut events, &mut state, augments, &shell, || {}).await;

    assert_eq!(
        *received.lock().expect("log"),
        ["get_augment_selection_snapshot"]
    );
    assert!(painted(state).contains(&"augment-badges"));
}

#[test]
fn the_time_the_augment_call_took_is_taken_off_the_life_of_its_answer() {
    let clock = Clock::new();
    let shell = Calls::default();
    let mut state = started_after(
        "ingame-augment-choice",
        &[EventName::AugmentSelection],
        &clock,
        &shell,
    );
    state.connect_augments();
    let [request] = state.take_snapshot_requests()[..] else {
        panic!("one call");
    };
    // The answer comes 300 ms after the call: of the 1200 ms the snapshot's
    // evidence lives, 900 ms are left from its arrival.
    clock.advance(300);
    state.commit_snapshot(
        request,
        Ok(payload_of(
            "ingame-augment-choice",
            EventName::AugmentSelection,
        )),
    );
    assert_eq!(state.augment_transport(), Duration::from_millis(300));
    let arrived = millis(state.evidence_now());
    assert!(state.augments().is_visible(arrived + 899.0));
    assert!(!state.augments().is_visible(arrived + 900.0));

    clock.advance(899);
    assert!(
        painted(state.clone()).contains(&"augment-badges"),
        "899 ms after the arrival"
    );
    clock.advance(1);
    assert!(
        !painted(state).contains(&"augment-badges"),
        "900 ms after the arrival"
    );
}

/// The augment offer of the scenario, played against a host that sends its
/// answer and the event of the same revision in the order `reply` says; the
/// loop gets to the queue 300 ms after the call went out. Returns the store,
/// the order the loop met them in, and the moment it met them.
async fn augment_round(reply: impl FnOnce(Value) -> Reply) -> (OverlayState, Met, Duration, Clock) {
    let clock = Clock::new();
    let shell = Calls::default();
    let offer = payload_of("ingame-augment-choice", EventName::AugmentSelection);
    let mut state = started_after(
        "ingame-augment-choice",
        &[EventName::AugmentSelection],
        &clock,
        &shell,
    );
    state.connect_augments();
    let request = state.take_snapshot_requests()[0];
    let (session, _) = host(HashMap::from([(
        "get_augment_selection_snapshot",
        reply(offer),
    )]))
    .await;
    let mut events = session.events().expect("the event stream");
    let busy = clock.clone();
    let met = hydrate(
        &session,
        &mut events,
        &mut state,
        request,
        &shell,
        move || busy.advance(300),
    )
    .await;
    let arrived = state.evidence_now();
    (state, met, arrived, clock)
}

/// Whether the shell paints the plates `after` the arrival.
fn plates_at(state: &OverlayState, clock: &Clock, arrived: Duration, after: u64) -> bool {
    let now = state.evidence_now();
    let target = arrived + Duration::from_millis(after);
    clock.advance(millis(target.saturating_sub(now)) as u64);
    painted(state.clone()).contains(&"augment-badges")
}

#[tokio::test]
async fn an_augment_event_before_the_answer_is_taken_and_the_answer_is_its_repeat() {
    // ui/augment-selection.js:223-224: the event of revision R comes first
    // and is taken with no transport age; the answer of R behind it is a
    // repeat and changes nothing.
    let (state, met, arrived, clock) =
        augment_round(|offer| Reply::ok(offer.clone()).after(EventName::AugmentSelection, offer))
            .await;
    assert_eq!(met, ["event", "answer"]);
    assert!(state.augment_selection().is_some());
    assert_eq!(state.augment_transport(), Duration::ZERO, "the event's");
    let at = millis(arrived);
    assert!(state.augments().is_visible(at + 1199.0));
    assert!(!state.augments().is_visible(at + 1200.0));
    assert!(plates_at(&state, &clock, arrived, 1199));
    assert!(!plates_at(&state, &clock, arrived, 1200));
}

#[tokio::test]
async fn an_augment_answer_before_the_event_is_taken_with_its_transport_age() {
    // ui/augment-selection.js:253-254, 273-274: the answer of revision R comes
    // first and is taken with the 300 ms the call took deducted from its
    // lifetimes; the event of R behind it is a repeat.
    let (state, met, arrived, clock) =
        augment_round(|offer| Reply::ok(offer.clone()).then(EventName::AugmentSelection, offer))
            .await;
    assert_eq!(met, ["answer", "event"]);
    assert!(state.augment_selection().is_some());
    assert_eq!(
        state.augment_transport(),
        Duration::from_millis(300),
        "the answer's"
    );
    let at = millis(arrived);
    assert!(state.augments().is_visible(at + 899.0));
    assert!(!state.augments().is_visible(at + 900.0));
    assert!(plates_at(&state, &clock, arrived, 899));
    assert!(!plates_at(&state, &clock, arrived, 900));
}

/// The relic snapshot of the scenario at `revision`, told apart by the
/// spawn time of its first relic.
fn relic(revision: u64, next_spawn: f64) -> Value {
    let mut snapshot = payload_of("overlay-w2-relic", EventName::RelicTimers);
    snapshot["revision"] = json!(revision);
    snapshot["relics"][0]["nextSpawnGameTime"] = json!(next_spawn);
    snapshot
}

/// The relic round against a host that sends its answer and an event in the
/// order `reply` says. Returns the store, the order met, and the moment.
async fn relic_round(reply: Reply) -> (OverlayState, Met, Duration) {
    let clock = Clock::new();
    let shell = Calls::default();
    let mut state = started_after(
        "overlay-w2-relic",
        &[EventName::RelicTimers],
        &clock,
        &shell,
    );
    state.connect_relics();
    let request = state.take_snapshot_requests()[0];
    let (session, _) = host(HashMap::from([("get_relic_timers_snapshot", reply)])).await;
    let mut events = session.events().expect("the event stream");
    let busy = clock.clone();
    let met = hydrate(
        &session,
        &mut events,
        &mut state,
        request,
        &shell,
        move || busy.advance(300),
    )
    .await;
    let arrived = state.evidence_now();
    (state, met, arrived)
}

fn held_spawn(state: &OverlayState) -> f64 {
    state.relic_timers().expect("a snapshot is held").value.raw["relics"][0]["nextSpawnGameTime"]
        .as_f64()
        .expect("a spawn time")
}

#[tokio::test]
async fn a_relic_event_before_the_answer_of_its_revision_is_the_one_held() {
    // ui/overlay.js:1022-1029: the first of two equal revisions is accepted;
    // the page keeps no transport age for relics, the receipt is the moment
    // it is met.
    let (state, met, arrived) =
        relic_round(Reply::ok(relic(8, 300.0)).after(EventName::RelicTimers, relic(8, 400.0)))
            .await;
    assert_eq!(met, ["event", "answer"]);
    assert_eq!(held_spawn(&state), 400.0, "the event's");
    assert_eq!(state.relic_timers().expect("held").received_at(), arrived);
}

#[tokio::test]
async fn a_relic_answer_before_the_event_of_its_revision_is_the_one_held() {
    let (state, met, arrived) =
        relic_round(Reply::ok(relic(8, 300.0)).then(EventName::RelicTimers, relic(8, 400.0))).await;
    assert_eq!(met, ["answer", "event"]);
    assert_eq!(held_spawn(&state), 300.0, "the answer's");
    assert_eq!(state.relic_timers().expect("held").received_at(), arrived);
}

#[tokio::test]
async fn heal_numbers_counting_before_the_start_show_without_a_new_publication() {
    let clock = Clock::new();
    let shell = Calls::default();
    let mut state = started_after(
        "overlay-w2-relic",
        &[EventName::RelicTimers],
        &clock,
        &shell,
    );
    assert!(!painted(state.clone()).contains(&"aram-heal-timers"));

    connect_consumers(&mut state, &shell);
    let relics = shell
        .snapshots()
        .into_iter()
        .find(|request| matches!(request, Snapshot::Relics(_)))
        .expect("the relic consumer asks for its snapshot");
    let snapshot = payload_of("overlay-w2-relic", EventName::RelicTimers);
    let (session, received) = host(HashMap::from([(
        "get_relic_timers_snapshot",
        Reply::ok(snapshot),
    )]))
    .await;
    let mut events = session.events().expect("the event stream");
    hydrate(&session, &mut events, &mut state, relics, &shell, || {}).await;

    assert_eq!(
        *received.lock().expect("log"),
        ["get_relic_timers_snapshot"]
    );
    assert!(painted(state).contains(&"aram-heal-timers"));
}

#[test]
fn a_relic_switch_change_asks_again_and_only_the_newest_answer_counts() {
    let clock = Clock::new();
    let shell = Calls::default();
    let mut state = clock.state();
    let switch = event(
        EventName::AppStorageChanged,
        &json!({ "key": "relicTracker_v1", "value": "{\"enabled\":true}", "sourceId": "main" }),
    );
    // Before the consumer listens a change asks nothing.
    receive_event(&mut state, &switch, None, &shell);
    assert!(shell.snapshots().is_empty());

    state.connect_relics();
    let first = state.take_snapshot_requests();
    assert_eq!(first, [Snapshot::Relics(1)]);
    let off = event(
        EventName::AppStorageChanged,
        &json!({ "key": "relicTracker_v1", "value": "{\"enabled\":false}", "sourceId": "main" }),
    );
    receive_event(&mut state, &off, None, &shell);
    assert_eq!(shell.snapshots(), [Snapshot::Relics(2)]);

    let snapshot = |revision: u64| {
        let mut snapshot = payload_of("overlay-w2-relic", EventName::RelicTimers);
        snapshot["revision"] = json!(revision);
        snapshot
    };
    // The answer of the outdated call stays silent, even with a higher revision.
    state.commit_snapshot(Snapshot::Relics(1), Ok(snapshot(9)));
    assert!(state.relic_timers().is_none());
    state.commit_snapshot(Snapshot::Relics(2), Ok(snapshot(5)));
    assert_eq!(
        state.relic_timers().expect("accepted").value.raw["revision"],
        5
    );
    // A failed call leaves what is known.
    receive_event(&mut state, &switch, None, &shell);
    let [again] = shell.snapshots()[..] else {
        panic!("one call");
    };
    state.commit_snapshot(again, Err("offline".to_owned()));
    assert_eq!(state.relic_timers().expect("kept").value.raw["revision"], 5);
}

#[tokio::test]
async fn a_relic_event_queued_before_an_older_answer_stays() {
    let clock = Clock::new();
    let shell = Calls::default();
    let mut state = started_after(
        "overlay-w2-relic",
        &[EventName::RelicTimers],
        &clock,
        &shell,
    );
    state.connect_relics();
    let request = state.take_snapshot_requests()[0];
    let mut newer = payload_of("overlay-w2-relic", EventName::RelicTimers);
    newer["revision"] = json!(8);
    let mut older = newer.clone();
    older["revision"] = json!(7);
    let (session, _) = host(HashMap::from([(
        "get_relic_timers_snapshot",
        Reply::ok(older).after(EventName::RelicTimers, newer),
    )]))
    .await;
    let mut events = session.events().expect("the event stream");
    hydrate(&session, &mut events, &mut state, request, &shell, || {}).await;

    assert_eq!(
        state.relic_timers().expect("accepted").value.raw["revision"],
        8
    );
}
