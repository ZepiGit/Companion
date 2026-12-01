//! Replays the cases of `tests/golden/overlay_jungle_route_panel.json`
//! (recorded from the real overlay page in jsdom,
//! tools/oracle/cases/overlay_jungle_route_panel.mjs) through the production
//! path of the shell: events through `receive_event`, the host's answers
//! through `commit_jungle_route`, both clocks by hand, and the view a frame
//! paints. Shared by the replay and by the tests that look at the painted
//! window.

#![allow(dead_code)]

#[path = "../minimap_replay/mod.rs"]
mod minimap_replay;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use companion_core::overlay::jungle_route::{RouteRequest, RouteView, RING_BORDER_PX};
use companion_core::overlay::minimap_layer::Origin;
use companion_core::prefs::Mutation;
use companion_ipc::events::EventName;
use companion_overlay::app::{receive_event, OverlayApp, Shell};
use companion_overlay::jungle_route::{self, RingClock};
use companion_overlay::store::OverlayState;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use serde_json::{json, Value};

pub use minimap_replay::{assert_close, event, install_test_fonts, HandClock};

/// The host side: records the route requests.
#[derive(Default)]
pub struct Host {
    pub requests: Mutex<Vec<RouteRequest>>,
}

impl Shell for Host {
    fn save_panel_pos(&self, _mutation: Mutation) {}

    fn finish_move_mode(&self) {}

    fn fetch_jungle_route(&self, request: RouteRequest) {
        self.requests.lock().expect("requests").push(request);
    }
}

impl Host {
    pub fn request(&self, call: u64) -> RouteRequest {
        self.requests
            .lock()
            .expect("requests")
            .get(call as usize)
            .unwrap_or_else(|| panic!("no route request {call}"))
            .clone()
    }
}

pub struct Case {
    pub id: String,
    pub setup: Value,
    pub ops: Vec<Value>,
    pub snapshots: Vec<Value>,
}

pub fn cases() -> Vec<Case> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../companion-core/tests/golden/overlay_jungle_route_panel.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("golden file")).expect("JSON");
    assert_eq!(golden["module"], "overlay_jungle_route_panel");
    golden["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .map(|case| {
            let args = case["args"].as_array().expect("args");
            Case {
                id: case["id"].as_str().expect("id").to_owned(),
                setup: args[1].clone(),
                ops: args[2].as_array().expect("ops").clone(),
                snapshots: case["result"].as_array().expect("result").clone(),
            }
        })
        .collect()
}

pub fn case(id: &str) -> Case {
    cases()
        .into_iter()
        .find(|case| case.id == id)
        .unwrap_or_else(|| panic!("no golden case {id}"))
}

/// The store of a case's setup: both clocks by hand, the master switch on,
/// the stored values the case seeds.
pub fn state_of(setup: &Value, clock: &HandClock) -> OverlayState {
    let mut state = OverlayState::new()
        .with_page_clock(clock.page_clock())
        .with_wall_clock(clock.wall_clock());
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 0 }));
    let mut storage = vec![
        ("itemProgress_v1".to_owned(), "0".to_owned()),
        ("skills_v1".to_owned(), "0".to_owned()),
    ];
    if let Some(stored) = setup["storage"].as_object() {
        for (key, value) in stored {
            storage.retain(|(existing, _)| existing != key);
            storage.push((
                key.clone(),
                value.as_str().expect("string value").to_owned(),
            ));
        }
    }
    state.apply_storage_snapshot(storage);
    state
}

/// The window's place on the desktop: at the corner unless the case says
/// otherwise; a coordinate the oracle could not write (NaN) reads as null.
pub fn origin_of(setup: &Value) -> Origin {
    let coordinate = |value: &Value| value.as_f64().unwrap_or(f64::NAN);
    let (x, y) = match setup.get("origin") {
        Some(origin) => (coordinate(&origin["x"]), coordinate(&origin["y"])),
        None => (0.0, 0.0),
    };
    Origin {
        x,
        y,
        scale: setup["dpr"].as_f64().unwrap_or(1.0),
    }
}

/// One op of the oracle on `state`, the way the shell meets it. The window's
/// own moves (`window`) are the caller's.
pub fn apply_op(state: &mut OverlayState, clock: &HandClock, host: &Arc<Host>, op: &Value) {
    let mut receive = |name: EventName, payload: Value| {
        receive_event(state, &event(name, payload), None, &**host);
    };
    match op["op"].as_str().expect("op") {
        "live" => {
            let mut payload = op["payload"].clone();
            // `true`: observed now; a number: that many ms before.
            let age = op["stamp"].as_f64().unwrap_or(0.0);
            payload["observedAtUnixMs"] = json!(clock.unix_now() as f64 - age);
            receive(EventName::Live, payload);
        }
        "storage" => receive(
            EventName::AppStorageChanged,
            json!({ "key": op["key"], "value": op["value"], "sourceId": "main" }),
        ),
        "control" => receive(
            EventName::OverlayControl,
            json!({ "enabled": op["enabled"], "revision": op["revision"] }),
        ),
        "move" => receive(EventName::MoveMode, json!({ "on": op["on"] })),
        "key" => receive(
            EventName::GlobalKey,
            json!({ "key": op["key"], "down": op["down"] }),
        ),
        "hidden" => state.set_window_visible(!op["value"].as_bool().expect("flag")),
        "advance" => clock.advance(op["ms"].as_u64().expect("ms")),
        "advanceMono" => clock.advance_mono(op["ms"].as_u64().expect("ms")),
        "resolve" => {
            let id = host.request(op["call"].as_u64().expect("call")).id;
            state.commit_jungle_route(id, Ok(op["response"].clone()));
        }
        "reject" => {
            let id = host.request(op["call"].as_u64().expect("call")).id;
            state.commit_jungle_route(id, Err("offline".to_owned()));
        }
        other => panic!("unknown op {other}"),
    }
}

/// One case being replayed against a store of its own.
pub struct Run {
    pub state: OverlayState,
    pub clock: HandClock,
    pub host: Arc<Host>,
    pub origin: Origin,
    pub ring: RingClock,
    /// How many requests the snapshots have reported.
    reported: usize,
}

impl Run {
    pub fn new(setup: &Value) -> Self {
        let clock = HandClock::new();
        Self {
            state: state_of(setup, &clock),
            clock,
            host: Arc::new(Host::default()),
            origin: origin_of(setup),
            ring: RingClock::default(),
            reported: 0,
        }
    }

    pub fn apply(&mut self, op: &Value) {
        if op["op"] == "window" {
            if let Some(origin) = op.get("origin") {
                self.origin.x = origin["x"].as_f64().expect("x");
                self.origin.y = origin["y"].as_f64().expect("y");
            }
            if let Some(dpr) = op["dpr"].as_f64() {
                self.origin.scale = dpr;
            }
            return;
        }
        apply_op(&mut self.state, &self.clock, &self.host, op);
    }

    /// Plays the first `count` ops of a case.
    pub fn play(&mut self, case: &Case, count: usize) {
        self.play_from(case, 0, count);
    }

    /// Plays the ops `from..to` of a case.
    pub fn play_from(&mut self, case: &Case, from: usize, to: usize) {
        for op in &case.ops[from..to] {
            self.apply(op);
        }
    }

    /// The route of this moment, and whether the ring is a new element.
    pub fn view(&mut self) -> (Option<RouteView>, bool) {
        let now = self.state.evidence_now();
        let view = jungle_route::view(&self.state, now, Some(self.origin));
        let animates = jungle_route::ring_animates(&self.state, false);
        let restarted = self.ring.observe(view.as_ref(), animates, now);
        (view, restarted)
    }

    /// The requests made since the last call, in the oracle's shape.
    pub fn new_requests(&mut self) -> Vec<Value> {
        let requests = self.host.requests.lock().expect("requests");
        let fresh = requests[self.reported..]
            .iter()
            .map(|request| json!({ "championKey": request.champion_key, "side": request.side.as_str() }))
            .collect();
        self.reported = requests.len();
        fresh
    }
}

/// The list in the shape the oracle records.
pub fn panel_json(view: &RouteView) -> Value {
    let texts = &view.texts;
    json!({
        "title": texts.title,
        "static": texts.static_line,
        "rows": texts.rows.iter().map(|row| json!({
            "campId": row.camp_id,
            "number": row.number.to_string(),
            "name": row.name,
            "time": row.time,
        })).collect::<Vec<_>>(),
        "meta": [texts.source, texts.fetched],
        "note": texts.note,
    })
}

/// The path in the shape the oracle records, colours as the script writes them.
pub fn layer_json(view: &RouteView) -> Value {
    let Some(path) = view.path() else {
        return Value::Null;
    };
    json!({
        "links": path.links.iter().map(|link| json!({
            "x1": link.from.x, "y1": link.from.y, "x2": link.to.x, "y2": link.to.y,
            "stroke": link.tone.css(), "width": link.width,
        })).collect::<Vec<_>>(),
        "dots": path.dots.iter().map(|dot| json!({
            "step": dot.step, "x": dot.at.x, "y": dot.at.y, "radius": dot.radius,
            "fill": dot.tone.css(),
        })).collect::<Vec<_>>(),
        "digits": path.digits.iter().map(|digit| json!({
            "text": digit.text, "x": digit.at.x, "y": digit.at.y, "font": digit.font,
            "outline": digit.outline,
        })).collect::<Vec<_>>(),
        "ring": {
            "left": path.ring.left, "top": path.ring.top, "size": path.ring.size,
            // jsdom writes the colour of `border` with its alpha rounded.
            "border": format!("{}px solid rgba(255, 148, 23, 0.471)", RING_BORDER_PX),
            "from": path.ring.scale0,
        },
    })
}

/// The whole shell (`OverlayApp::ui` through eframe) on a golden case's
/// setup: the pipe side writes into the shared store, the window sits on the
/// desktop where the case's origin says, with its scale.
pub struct Rig {
    pub harness: Harness<'static, OverlayApp>,
    pub shared: Arc<Mutex<OverlayState>>,
    pub clock: HandClock,
    pub host: Arc<Host>,
}

impl Rig {
    /// `size` in points of the window.
    pub fn new(setup: &Value, size: egui::Vec2) -> Self {
        let clock = HandClock::new();
        let state = state_of(setup, &clock);
        let origin = origin_of(setup);
        let shared = Arc::new(Mutex::new(state.clone()));
        let host = Arc::new(Host::default());
        let app = OverlayApp::new(state, false)
            .with_shared(Arc::clone(&shared))
            .with_shell(Arc::clone(&host) as Arc<dyn Shell>)
            // Pinned: without the seam the app asks the operating system, and a
            // Windows runner with "show animations" switched off asked for no
            // frames and turned the ring case red.
            .with_reduced_motion(false);
        let mut harness = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(origin.scale as f32)
            .build_eframe(move |cc| {
                install_test_fonts(&cc.egui_ctx);
                app
            });
        let scale = origin.scale as f32;
        harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .expect("root viewport")
            .inner_rect = Some(egui::Rect::from_min_size(
            egui::pos2(origin.x as f32 / scale, origin.y as f32 / scale),
            size,
        ));
        Self {
            harness,
            shared,
            clock,
            host,
        }
    }

    /// One op of the oracle on the shared store, then two frames.
    pub fn play(&mut self, op: &Value) {
        {
            let mut state = self.shared.lock().expect("state");
            apply_op(&mut state, &self.clock, &self.host, op);
        }
        self.harness.run_steps(2);
    }

    /// Plays the first `count` ops of a case.
    pub fn play_case(&mut self, case: &Case, count: usize) {
        for op in &case.ops[..count] {
            self.play(op);
        }
    }

    /// Whether a node with exactly this accessible label is on the screen.
    pub fn painted(&mut self, label: &str) -> bool {
        self.harness.run_steps(2);
        self.harness.query_all_by_label(label).next().is_some()
    }

    /// The rectangle of the one node with this label, in points.
    pub fn rect_of(&self, label: &str) -> egui::Rect {
        self.harness.get_by_label(label).rect()
    }

    /// How soon the last frame asked to be followed by another.
    pub fn repaint_delay(&self) -> std::time::Duration {
        self.harness
            .output()
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .expect("root viewport")
            .repaint_delay
    }
}
