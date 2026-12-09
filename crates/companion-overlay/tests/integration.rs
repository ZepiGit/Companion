//! The overlay as one program, the native counterparts of the integration
//! cases of `ui/tests/overlay-w2-integration.test.mjs` and
//! `ui/tests/overlay-w3-integration.test.mjs`: the order the process asks the
//! host in at the start, panels that read the same evidence, and the master
//! switch over every surface at once.

#[path = "common/hangul_font.rs"]
mod hangul_font;
#[path = "common/wire_host.rs"]
mod wire_host;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::overlay::jungler_page::HydrationId;
use companion_core::prefs::Mutation;
use companion_ipc::events::{AppEvent, EventName};
use companion_ipc::protocol::session::{ClientSession, Ordered};
use companion_overlay::app::{connect_consumers, receive_event, OverlayApp, Shell};
use companion_overlay::backend_pipe::PipeBackend;
use companion_overlay::catalog::ItemCatalog;
use companion_overlay::hydration::{self, Snapshot};
use companion_overlay::preview::{FixturesDir, PreviewRuntime};
use companion_overlay::store::{OverlayState, PageClock, WallClock};
use egui_kittest::Harness;
use serde_json::{json, Value};
use tokio::io::DuplexStream;
use wire_host::host;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn runtime() -> PreviewRuntime {
    PreviewRuntime::load(&FixturesDir::new(
        repo_root().join("crates/companion-core/tests/fixtures/scenarios"),
    ))
    .expect("the preview runtime is recorded")
}

fn event(name: EventName, payload: &Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(payload).expect("raw"),
    }
}

/// A shell that sends the snapshot calls over the session, the way the pipe
/// shell of the binary does, and drops the answers.
struct SessionShell {
    session: ClientSession<DuplexStream>,
    open: hydration::OpenCalls,
}

impl Shell for SessionShell {
    fn save_panel_pos(&self, _mutation: Mutation) {}

    fn finish_move_mode(&self) {}

    fn fetch_jungler_snapshot(&self, id: HydrationId) {
        hydration::send(
            &self.session,
            &tokio::runtime::Handle::current(),
            &self.open,
            hydration::Call::Jungler(id),
        );
    }

    fn fetch_snapshot(&self, request: Snapshot) {
        hydration::send(
            &self.session,
            &tokio::runtime::Handle::current(),
            &self.open,
            hydration::Call::Snapshot(request),
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_asks_the_host_in_the_order_the_page_boots() {
    // The page loads its storage, learns the master switch, has the runtime
    // replayed (ui/storage.js, ui/overlay-control.js, ui/loadscreen.js), then
    // its consumers listen and ask for their snapshots: the tracker, whose
    // script loads before overlay.js, the augment selection and the heal
    // relics (ui/overlay.js:901, 1039). The three getters race: each write
    // runs on its own task, so only their multiset is part of the contract.
    let (session, received) = host(HashMap::new()).await;
    let backend = PipeBackend::new(session.clone());
    let mut state = OverlayState::new();
    backend
        .startup_into(&mut state)
        .await
        .expect("the start runs");
    let prelude = vec![
        "storage_initialize".to_owned(),
        "get_overlay_control".to_owned(),
        "replay_runtime_snapshot".to_owned(),
    ];
    assert_eq!(*received.lock().expect("log"), prelude);
    let mut events = session
        .events()
        .expect("the stream is taken before the consumers ask");
    let shell = SessionShell {
        session: session.clone(),
        open: hydration::OpenCalls::default(),
    };
    connect_consumers(&mut state, &shell);
    let open = shell.open.clone();
    for _ in 0..3 {
        let item = tokio::time::timeout(Duration::from_secs(5), events.next_ordered())
            .await
            .expect("a getter answers")
            .expect("the stream stays open")
            .expect("the host answered");
        let Ordered::Response { id, outcome } = item else {
            panic!("a getter's answer is a response, not an event");
        };
        let (_call, outcome) = open
            .answered(id, outcome)
            .expect("the response is one of the open calls");
        assert!(outcome.is_ok(), "{outcome:?}");
    }
    assert!(open.is_empty(), "every getter was answered");
    let prelude_len = prelude.len();
    let mut expected = prelude;
    expected.extend([
        "get_jungle_tracker_snapshot".to_owned(),
        "get_augment_selection_snapshot".to_owned(),
        "get_relic_timers_snapshot".to_owned(),
    ]);
    let mut observed = received.lock().expect("log").clone();
    expected[prelude_len..].sort();
    observed[prelude_len..].sort();
    assert_eq!(observed, expected);
}

/// The page clock, moved by hand; the wall clock runs along with it from the
/// moment the browser preview recorded its round.
#[derive(Clone)]
struct Clock {
    micros: Arc<AtomicU64>,
    wall_base: f64,
}

impl Clock {
    fn new(runtime: &PreviewRuntime) -> Self {
        Self {
            micros: Arc::new(AtomicU64::new(1_000_000)),
            wall_base: runtime.wall_clock_ms(),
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

    fn wall_ms(&self) -> f64 {
        self.wall_base + (self.micros.load(Ordering::SeqCst) as f64 / 1e3 - 1000.0)
    }
}

/// The host of the frame: nothing leaves.
struct Quiet;

impl Shell for Quiet {
    fn save_panel_pos(&self, _mutation: Mutation) {}

    fn finish_move_mode(&self) {}
}

/// The whole shell over the store the pipe loop writes, with the round of a
/// preview scenario played into it.
struct Rig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    clock: Clock,
    catalog: ItemCatalog,
}

impl Rig {
    fn new(scenario: &str) -> Self {
        let runtime = runtime();
        let clock = Clock::new(&runtime);
        let catalog = runtime.catalog().expect("catalog");
        let mut state = clock.state();
        runtime
            .play_into(scenario, &mut state, &catalog, Duration::from_secs(1))
            .expect("the scenario plays");
        let shared = Arc::new(Mutex::new(state.clone()));
        let app = OverlayApp::new(state, true)
            .with_shared(Arc::clone(&shared))
            .with_catalog(catalog.clone())
            .with_inline_loadscreen();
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
        Self {
            harness,
            shared,
            clock,
            catalog,
        }
    }

    /// An event of the pipe loop, then two frames.
    fn feed(&mut self, name: EventName, payload: Value) {
        {
            let mut state = self.shared.lock().expect("state");
            let items = self.catalog.get();
            receive_event(&mut state, &event(name, &payload), items.as_deref(), &Quiet);
        }
        self.harness.run_steps(2);
    }

    fn painted(&self) -> Vec<&'static str> {
        self.harness.state().painted().iter().copied().collect()
    }

    /// The timeline's quiet markers and opened rows, as text.
    fn timeline(&self) -> Vec<String> {
        let state = self.harness.state();
        let timeline = state.timeline(state.state().evidence_now(), 1080.0);
        timeline
            .axis
            .iter()
            .flat_map(|axis| {
                axis.quiets.iter().map(|quiet| quiet.text.clone()).chain(
                    axis.events
                        .iter()
                        .map(|row| format!("{} {}", row.value, row.label)),
                )
            })
            .collect()
    }

    /// The labels of the inhibitor layer over the minimap.
    fn inhibitor_labels(&self) -> Vec<String> {
        let state = self.harness.state().state();
        let origin = Some(companion_core::overlay::minimap_layer::Origin {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
        });
        companion_overlay::minimap::layer_view(state, state.evidence_now(), origin)
            .inhibitors
            .map(|layer| layer.spans.into_iter().map(|span| span.label).collect())
            .unwrap_or_default()
    }

    fn storage(&mut self, key: &str, value: &str) {
        self.feed(
            EventName::AppStorageChanged,
            json!({ "key": key, "value": value, "sourceId": "main" }),
        );
    }

    fn live_of(&self, scenario: &str) -> Value {
        let runtime = runtime();
        let live = runtime
            .scenario(scenario)
            .expect("recorded")
            .events()
            .iter()
            .find(|event| event.name == EventName::Live)
            .expect("a live event")
            .clone();
        let mut live: Value = serde_json::from_str(live.payload.get()).expect("JSON");
        live["observedAtUnixMs"] = json!(self.clock.wall_ms());
        live
    }
}

#[test]
fn one_inhibitor_kill_stands_on_the_layer_and_the_timeline_and_its_switch_takes_both() {
    // overlay-w2-integration.test.mjs:220 and :291 — the layer and the
    // timeline row come from one model with one deadline; `inhibitors_v1`
    // takes both and leaves the dragon row of the timers.
    let mut rig = Rig::new("overlay-w2-inhib-sr");
    let mut live = rig.live_of("overlay-w2-inhib-sr");
    let game_time = live["gameTime"].as_f64().expect("game time");
    live["events"].as_array_mut().expect("events").push(
        json!({ "id": 99, "name": "DragonKill", "time": game_time - 50.0, "dragon": "Infernal",
            "inhib": "", "killerTeam": "ORDER", "inhibTeam": null, "inhibLane": null }),
    );
    rig.feed(EventName::Live, live.clone());

    let painted = rig.painted();
    assert!(
        painted.contains(&"inhibitor-timers") && painted.contains(&"timers"),
        "{painted:?}"
    );
    let labels = rig.inhibitor_labels();
    assert!(!labels.is_empty());
    let rows = rig.timeline();
    for label in &labels {
        assert!(
            rows.iter()
                .any(|row| row.starts_with(label.as_str()) && row.contains("INHIBITOR")),
            "the layer's {label} stands on the timeline too: {rows:?}"
        );
    }
    assert!(rows.iter().any(|row| row.contains("DRAGON")), "{rows:?}");

    rig.storage("inhibitors_v1", "0");
    assert!(!rig.painted().contains(&"inhibitor-timers"));
    let rows = rig.timeline();
    assert!(
        rows.iter().all(|row| !row.contains("INHIBITOR")),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|row| row.contains("DRAGON")),
        "the dragon row stays: {rows:?}"
    );

    rig.storage("inhibitors_v1", "1");
    assert!(rig.painted().contains(&"inhibitor-timers"));
    assert_eq!(rig.inhibitor_labels(), labels);
}

#[test]
fn the_master_switch_takes_every_surface_and_gives_them_back_with_their_evidence() {
    // overlay-control.spec.js:9 and overlay-w2-integration.test.mjs:117 —
    // off empties the window at once; on gives back what needs no fresh
    // evidence at once and the rest with the next tick.
    let mut rig = Rig::new("overlay-w2-inhib-sr");
    rig.feed(EventName::GlobalKey, json!({ "key": "Tab", "down": true }));
    let before = rig.painted();
    assert!(!before.contains(&"itemdiff"), "no scoreboard geometry");
    assert!(
        before.contains(&"panel") && before.contains(&"inhibitor-timers"),
        "{before:?}"
    );

    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": false, "revision": 5 }),
    );
    assert!(rig.painted().is_empty(), "{:?}", rig.painted());

    rig.clock.advance(1201);
    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": true, "revision": 6 }),
    );
    let back = rig.painted();
    assert!(
        back.contains(&"panel") && !back.contains(&"itemdiff"),
        "{back:?}"
    );
    assert!(
        !back.contains(&"inhibitor-timers"),
        "the old evidence is past its lifetime"
    );

    let live = rig.live_of("overlay-w2-inhib-sr");
    rig.feed(EventName::Live, live);
    assert_eq!(rig.painted(), before);
}

#[test]
fn after_the_master_switch_the_plates_wait_for_a_new_generation() {
    // overlay-control.spec.js:9 — off hides the plates; a snapshot of the
    // generation that was on screen does not bring them back, a new one does.
    let mut rig = Rig::new("ingame-augment-choice");
    assert!(rig.painted().contains(&"augment-badges"));
    let runtime = runtime();
    let offer = runtime
        .scenario("ingame-augment-choice")
        .expect("recorded")
        .events()
        .iter()
        .find(|event| event.name == EventName::AugmentSelection)
        .expect("an offer")
        .clone();
    let offer: Value = serde_json::from_str(offer.payload.get()).expect("JSON");

    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": false, "revision": 5 }),
    );
    assert!(!rig.painted().contains(&"augment-badges"));
    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": true, "revision": 6 }),
    );
    let mut same = offer.clone();
    same["revision"] = json!(offer["revision"].as_u64().expect("revision") + 1);
    rig.feed(EventName::AugmentSelection, same);
    assert!(
        !rig.painted().contains(&"augment-badges"),
        "the stopped generation stays stopped"
    );

    let mut next = offer.clone();
    next["generation"] = json!(offer["generation"].as_u64().expect("generation") + 1);
    rig.feed(EventName::AugmentSelection, next);
    assert!(rig.painted().contains(&"augment-badges"));
}

#[test]
fn the_master_switch_takes_the_loadscreen_tracks_and_gives_them_back() {
    // overlay-control.spec.js:9 — the loadscreen's stage hides and returns
    // with the switch.
    let mut rig = Rig::new("loading-live");
    assert!(rig.painted().contains(&"loadscreen"));
    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": false, "revision": 5 }),
    );
    assert!(!rig.painted().contains(&"loadscreen"));
    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": true, "revision": 6 }),
    );
    assert!(rig.painted().contains(&"loadscreen"));
}
