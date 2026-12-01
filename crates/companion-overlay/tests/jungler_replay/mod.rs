//! Replays the cases of `tests/golden/overlay_jungler_panel.json` (recorded
//! from the real overlay page in jsdom, tools/oracle/cases/overlay_jungler_panel.mjs)
//! through the production path of the shell: events through `receive_event`,
//! the window and the hidden flag through the store's own entry points, both
//! clocks by hand, and every timer and display refresh the page runs through
//! `OverlayState::run_jungler` at the moment it is due. Shared by the card's
//! and the layer's tests.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use companion_core::overlay::jungler_page::{
    Body, Canvas, Content, Detail, Draw, HydrationId, IconLookup, Level, PanelNode,
};
use companion_core::overlay::minimap_layer::Origin;
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::app::{receive_event, Shell};
use companion_overlay::store::{OverlayState, PageClock, WallClock};
use serde_json::{json, Value};

/// A display's refresh interval, the page oracle's `FRAME_MS`.
pub const FRAME_MS: f64 = 1000.0 / 60.0;

/// Both clocks, moved by hand. The monotonic one reads fractional
/// milliseconds: a display refresh does not land on a whole one.
#[derive(Clone)]
pub struct Clock {
    mono_ms: Arc<AtomicU64>,
    wall_ms: Arc<AtomicU64>,
}

impl Clock {
    pub fn new() -> Self {
        Self {
            mono_ms: Arc::new(AtomicU64::new(1_000.0_f64.to_bits())),
            wall_ms: Arc::new(AtomicU64::new(1_800_000_000_000.0_f64.to_bits())),
        }
    }

    /// Both clocks, the wall clock reading `wall_ms` at the start.
    pub fn with_wall(wall_ms: f64) -> Self {
        let clock = Self::new();
        clock.wall_ms.store(wall_ms.to_bits(), Ordering::SeqCst);
        clock
    }

    pub fn mono(&self) -> f64 {
        f64::from_bits(self.mono_ms.load(Ordering::SeqCst))
    }

    pub fn wall(&self) -> f64 {
        f64::from_bits(self.wall_ms.load(Ordering::SeqCst))
    }

    /// Both clocks move to `mono`.
    pub fn set_mono(&self, mono: f64) {
        let wall = self.wall() + (mono - self.mono());
        self.mono_ms.store(mono.to_bits(), Ordering::SeqCst);
        self.wall_ms.store(wall.to_bits(), Ordering::SeqCst);
    }

    pub fn page_clock(&self) -> PageClock {
        let ms = Arc::clone(&self.mono_ms);
        PageClock::from_fn(move || f64::from_bits(ms.load(Ordering::SeqCst)) / 1000.0)
    }

    pub fn wall_clock(&self) -> WallClock {
        let ms = Arc::clone(&self.wall_ms);
        WallClock::from_fn(move || f64::from_bits(ms.load(Ordering::SeqCst)))
    }
}

/// The host side: records the snapshot requests of the tracker.
#[derive(Default)]
pub struct Host {
    pub requests: std::sync::Mutex<Vec<HydrationId>>,
}

impl Shell for Host {
    fn save_panel_pos(&self, _mutation: companion_core::prefs::Mutation) {}

    fn finish_move_mode(&self) {}

    fn fetch_jungler_snapshot(&self, id: HydrationId) {
        self.requests.lock().expect("requests").push(id);
    }
}

impl Host {
    pub fn request(&self, call: u64) -> HydrationId {
        *self
            .requests
            .lock()
            .expect("requests")
            .get(call as usize)
            .unwrap_or_else(|| panic!("no snapshot request {call}"))
    }

    pub fn count(&self) -> usize {
        self.requests.lock().expect("requests").len()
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
        .join("../companion-core/tests/golden/overlay_jungler_panel.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("golden file")).expect("JSON");
    assert_eq!(golden["module"], "overlay_jungler_panel");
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

pub fn event(name: EventName, payload: Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(&payload).expect("payload serializes"),
    }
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

/// The store of a case's setup: both clocks by hand, the master switch on,
/// the stored values the case seeds, the speech engine it has.
pub fn state_of(setup: &Value, clock: &Clock) -> OverlayState {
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
    state.set_system_reduced_motion(setup["reducedMotion"].as_bool().unwrap_or(false));
    if setup["speech"].as_str() == Some("missing") {
        state.set_speaker(None);
    }
    state
}

/// One op of the oracle, except the ones that move time or the window, on
/// `state` through the entries the shell has.
pub fn apply_event_op(state: &mut OverlayState, clock: &Clock, host: &Host, op: &Value) {
    let mut receive = |name: EventName, payload: Value| {
        receive_event(state, &event(name, payload), None, host);
    };
    match op["op"].as_str().expect("op") {
        "snapshot" => {
            let mut payload = op["payload"].clone();
            // `true`: observed now; a number: that many ms before.
            let age = op["stamp"].as_f64().unwrap_or(0.0);
            payload["observedAtUnixMs"] = json!(clock.wall() - age);
            receive(EventName::JungleTracker, payload);
        }
        "live" => receive(
            EventName::Live,
            json!({
                "inGame": true, "gameTime": op["gameTime"], "sessionKey": "preview-jungle-route-blue",
                "observedAtUnixMs": clock.wall(),
            }),
        ),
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
        other => panic!("{other} is not an event op"),
    }
}

/// One case being replayed against a store of its own.
pub struct Run {
    pub state: OverlayState,
    pub clock: Clock,
    pub origin: Origin,
    pub icons: bool,
    pub host: Host,
    /// How often the card's children were replaced when the last snapshot
    /// was taken.
    rebuilds: u64,
}

impl Run {
    pub fn new(setup: &Value) -> Self {
        Self::with_clock(setup, Clock::new())
    }

    /// A run on clocks the caller set.
    pub fn with_clock(setup: &Value, clock: Clock) -> Self {
        let mut state = state_of(setup, &clock);
        let origin = origin_of(setup);
        // The catalogue knows every champion once the case says so.
        if setup["icons"].as_bool().unwrap_or(false) {
            state.set_icon_lookup(IconLookup::new(|id| Some(format!("champ:{id}"))));
        }
        state.set_window_origin(Some(origin));
        state.jungler_record(true);
        // The tracker listens and asks the host for its snapshot, as the page
        // does when it loads.
        state.connect_jungler();
        let host = Host::default();
        for id in state.take_jungler_requests() {
            host.fetch_jungler_snapshot(id);
        }
        // The page rendered while it started; the case counts from here.
        state.jungler_take_draws();
        let rebuilds = state.jungler().node().rebuilds;
        Self {
            state,
            clock,
            origin,
            icons: setup["icons"].as_bool().unwrap_or(false),
            host,
            rebuilds,
        }
    }

    /// The requests the tracker made on its own (a retry), sent to the host.
    fn send_requests(&mut self) {
        for id in self.state.take_jungler_requests() {
            self.host.fetch_jungler_snapshot(id);
        }
    }

    pub fn now(&self) -> Duration {
        self.state.evidence_now()
    }

    /// The frame of the window at this moment: the timers that are due and a
    /// fade that is due run.
    pub fn frame(&mut self) {
        let now = self.now();
        self.state.run_jungler(now);
        self.send_requests();
    }

    /// Both clocks move by `ms`; every timer of the page and, while a fade
    /// runs, every display refresh in between runs at its own moment.
    pub fn advance(&mut self, ms: f64) {
        let end = self.clock.mono() + ms;
        let mut steps = 0;
        loop {
            steps += 1;
            assert!(steps < 100_000, "the page asks for a frame that never runs");
            let now = self.clock.mono();
            let timer = self.state.jungler().next_timer_ms();
            let refresh = self
                .state
                .jungler()
                .animating()
                .then(|| ((now / FRAME_MS + 1e-9).floor() + 1.0) * FRAME_MS);
            let Some(next) = [timer, refresh]
                .into_iter()
                .flatten()
                .reduce(f64::min)
                .filter(|next| *next <= end)
            else {
                break;
            };
            self.clock.set_mono(next);
            self.frame();
        }
        self.clock.set_mono(end);
    }

    pub fn apply(&mut self, op: &Value) {
        match op["op"].as_str().expect("op") {
            "advance" => {
                let ms = op["ms"].as_f64().expect("ms");
                self.advance(ms);
            }
            "window" => {
                if let Some(origin) = op.get("origin") {
                    self.origin.x = origin["x"].as_f64().expect("x");
                    self.origin.y = origin["y"].as_f64().expect("y");
                }
                if let Some(dpr) = op["dpr"].as_f64() {
                    self.origin.scale = dpr;
                }
                self.state.set_window_origin(Some(self.origin));
            }
            "hydrate" => {
                let id = self.host.request(op["call"].as_u64().expect("call"));
                let wall = self.clock.wall();
                let mut payload = op["payload"].clone();
                payload["observedAtUnixMs"] = json!(wall - op["stamp"].as_f64().unwrap_or(0.0));
                for (key, age) in [("probability", "frameAge"), ("sighting", "sightingAge")] {
                    if payload[key].is_object() {
                        let age = op[age].as_f64().unwrap_or(0.0);
                        payload[key]["timestamp"] = json!((wall - age) / 1000.0);
                    }
                }
                self.state.commit_jungler_snapshot(id, Ok(payload));
                self.send_requests();
            }
            "hydrateFail" => {
                let id = self.host.request(op["call"].as_u64().expect("call"));
                self.state
                    .commit_jungler_snapshot(id, Err("offline".to_owned()));
                self.send_requests();
            }
            _ => {
                apply_event_op(&mut self.state, &self.clock, &self.host, op);
                self.send_requests();
            }
        }
    }

    /// Plays the first `count` ops of a case.
    pub fn play(&mut self, case: &Case, count: usize) {
        for op in &case.ops[..count] {
            self.apply(op);
        }
    }

    /// Whether the card was rebuilt since the last call.
    pub fn rebuilt(&mut self) -> bool {
        let rebuilds = self.state.jungler().node().rebuilds;
        let rebuilt = rebuilds != self.rebuilds;
        self.rebuilds = rebuilds;
        rebuilt
    }

    /// The card in the shape the oracle records.
    pub fn panel_json(&self) -> Value {
        panel_json(self.state.jungler().node())
    }

    /// The layer and its canvas element.
    pub fn heat_json(&self) -> Value {
        let page = self.state.jungler();
        let heat = page.heat();
        let (width, height) = page.backing();
        json!({
            "hidden": heat.hidden,
            "rect": heat.rect.map(|rect| json!({
                "left": rect.left, "top": rect.top, "width": rect.width, "height": rect.height,
            })),
            "canvasHidden": heat.canvas_hidden,
            "backing": [width, height],
            "respawnHidden": heat.respawn_hidden,
            "chip": heat.chip,
            "tagHidden": heat.tag_hidden,
            "tag": heat.tag,
        })
    }

    /// The canvas commands since the last call, in the oracle's shape.
    pub fn draws_json(&mut self) -> Value {
        draws_json(&self.state.jungler_take_draws())
    }
}

/// The card as the DOM carries it.
pub fn panel_json(node: &PanelNode) -> Value {
    json!({
        "hidden": node.hidden,
        "tree": node.content.as_ref().map(content_tree),
    })
}

fn element(tag: &str, class: Option<&str>, text: Option<&str>, children: Vec<Value>) -> Value {
    let mut found = serde_json::Map::new();
    found.insert("tag".into(), json!(tag));
    if let Some(class) = class {
        found.insert("class".into(), json!(class));
    }
    if let Some(text) = text.filter(|text| !text.is_empty()) {
        found.insert("text".into(), json!(text));
    }
    if !children.is_empty() {
        found.insert("children".into(), Value::Array(children));
    }
    Value::Object(found)
}

fn level_class(level: Level) -> &'static str {
    match level {
        Level::Muted => "ov-jungler ov-jungler--muted",
        Level::Safe => "ov-jungler ov-jungler--safe",
        Level::Info => "ov-jungler ov-jungler--info",
        Level::Warning => "ov-jungler ov-jungler--warning",
        Level::Danger => "ov-jungler ov-jungler--danger",
    }
}

/// The children of `#jungler` in the shape of the oracle's `treeOf`.
pub fn content_tree(content: &Content) -> Value {
    let mut children = vec![element(
        "div",
        Some("op-title"),
        Some(&content.title),
        vec![],
    )];
    match &content.body {
        Body::State { note, detail } => {
            children.push(element("div", Some("ov-jungler__note"), Some(note), vec![]));
            children.push(element(
                "div",
                Some("ov-jungler__detail"),
                Some(detail),
                vec![],
            ));
        }
        Body::Tracking(tracking) => {
            let card = &tracking.card;
            let mut inner = Vec::new();
            if let Some(head) = &card.head {
                let mut parts = Vec::new();
                if let Some(url) = &head.icon {
                    parts.push(json!({
                        "tag": "img", "class": "ov-jungler__icon", "src": url,
                    }));
                }
                parts.push(element(
                    "span",
                    Some("ov-jungler__name"),
                    Some(&head.name),
                    vec![],
                ));
                if let Some(chip) = &head.chip {
                    parts.push(element(
                        "span",
                        Some("ov-jungler__chip"),
                        Some(chip),
                        vec![],
                    ));
                }
                inner.push(element("div", Some("ov-jungler__head"), None, parts));
            }
            match &card.detail {
                Detail::Line(text) => inner.push(element(
                    "div",
                    Some("ov-jungler__detail"),
                    Some(text),
                    vec![],
                )),
                Detail::None(text) => {
                    inner.push(element("div", Some("ov-jungler__none"), Some(text), vec![]))
                }
            }
            children.push(element("div", Some(level_class(card.level)), None, inner));
            if let Some(strip) = &tracking.strip {
                let class = if strip.fresh {
                    "gank-sighting gank-sighting--fresh"
                } else {
                    "gank-sighting"
                };
                children.push(element(
                    "div",
                    Some(class),
                    Some(&format!("{} ", strip.seen)),
                    vec![element(
                        "span",
                        Some("gank-sighting__ago"),
                        Some(&strip.ago),
                        vec![],
                    )],
                ));
            }
            if let Some(note) = &tracking.estimate {
                children.push(element("div", Some("ov-jungler__note"), Some(note), vec![]));
            }
            if let Some(note) = &tracking.speech {
                let mut found = element(
                    "div",
                    Some("ov-jungler__note ov-jungler__note--error"),
                    Some(note),
                    vec![],
                );
                found["role"] = json!("status");
                children.push(found);
            }
        }
    }
    Value::Array(children)
}

/// The commands in the oracle's shape; a draw that repeats the one before it
/// at the same moment is the same image.
pub fn draws_json(draws: &[Draw]) -> Value {
    let mut out: Vec<Value> = Vec::new();
    for draw in draws {
        let shape = json!({
            "at": draw.at_ms,
            "transform": draw.transform,
            "clear": draw.clear,
            "blobs": draw.blobs.iter().map(|blob| json!({
                "x": blob.x, "y": blob.y, "radius": blob.radius, "color": blob.color, "alpha": blob.alpha,
            })).collect::<Vec<_>>(),
        });
        if out.last() != Some(&shape) {
            out.push(shape);
        }
    }
    Value::Array(out)
}

/// The canvas content as a list of blobs, for the tests that look at what is
/// on it.
pub fn canvas_blobs(canvas: Option<&Canvas>) -> usize {
    canvas.map_or(0, |canvas| canvas.blobs.len())
}

/// Golden equality for the commands: the moment a command ran at is a time
/// the shell reads in nanoseconds, so it matches to a tenth of a microsecond;
/// everything else is exact up to float noise.
pub fn assert_draws(actual: &Value, expected: &Value, place: &str) {
    let (Some(actual), Some(expected)) = (actual.as_array(), expected.as_array()) else {
        panic!("{place}: draws are lists");
    };
    assert_eq!(
        actual.len(),
        expected.len(),
        "{place}: {} draws vs {}: {} vs {}",
        actual.len(),
        expected.len(),
        summary(actual),
        summary(expected)
    );
    for (index, (left, right)) in actual.iter().zip(expected).enumerate() {
        let (a, b) = (left["at"].as_f64().unwrap(), right["at"].as_f64().unwrap());
        assert!(
            (a - b).abs() < 1e-4,
            "{place} draw {index}: at {a} vs {b} ({} vs {})",
            summary(actual),
            summary(expected)
        );
        for key in ["transform", "clear", "blobs"] {
            assert_close(
                &left[key],
                &right[key],
                &format!("{place} draw {index} {key}"),
            );
        }
    }
}

fn summary(draws: &[Value]) -> String {
    draws
        .iter()
        .map(|draw| {
            format!(
                "{:.2}:{}",
                draw["at"].as_f64().unwrap_or(f64::NAN),
                draw["blobs"].as_array().map_or(0, Vec::len)
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Golden equality: numbers within 1e-9, everything else exact; `path` names
/// the place of the first difference.
pub fn assert_close(actual: &Value, expected: &Value, path: &str) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().expect("number"), b.as_f64().expect("number"));
            assert!((a - b).abs() <= 1e-9, "{path}: {a} vs {b}");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}: {actual} vs {expected}");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                assert_close(x, y, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let mut left: Vec<&String> = a.keys().collect();
            let mut right: Vec<&String> = b.keys().collect();
            left.sort();
            right.sort();
            assert_eq!(left, right, "{path}: key sets differ");
            for (key, x) in a {
                assert_close(x, &b[key], &format!("{path}.{key}"));
            }
        }
        _ => assert_eq!(actual, expected, "{path}"),
    }
}

#[path = "../common/hangul_font.rs"]
pub mod hangul_font;

/// The fonts the overlay process installs, for a bare harness, with the
/// Hangul face behind them as on Windows.
pub fn install_test_fonts(ctx: &egui::Context) {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/companion-app/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    hangul_font::install_fonts(ctx, regular, bold);
}

/// The whole shell (`OverlayApp::ui` through eframe) on a golden case's
/// setup: the pipe side writes into the shared store, the window sits on the
/// desktop where the case's origin says, with its scale, and a frame reads the
/// store's clock like the window does.
pub struct Rig {
    pub harness: egui_kittest::Harness<'static, companion_overlay::app::OverlayApp>,
    pub shared: Arc<std::sync::Mutex<OverlayState>>,
    pub clock: Clock,
    /// The host the shell talks to: it records the tracker's requests.
    pub host: Arc<Host>,
    /// The images the shell shows; the test plays the host that delivers them.
    pub icons: companion_overlay::icons::IconCache,
}

impl Rig {
    /// `size` in points of the window.
    pub fn new(setup: &Value, size: egui::Vec2) -> Self {
        Self::build(setup, size, None)
    }

    /// A window whose catalogue is `catalog`, which the test fills when it
    /// likes.
    pub fn with_catalog(
        setup: &Value,
        size: egui::Vec2,
        catalog: companion_overlay::catalog::ItemCatalog,
    ) -> Self {
        Self::build(setup, size, Some(catalog))
    }

    fn build(
        setup: &Value,
        size: egui::Vec2,
        catalog: Option<companion_overlay::catalog::ItemCatalog>,
    ) -> Self {
        let clock = Clock::new();
        let mut state = state_of(setup, &clock);
        // The tracker listens at once, like the process does when its streams
        // are taken; its request leaves with the first frame.
        state.connect_jungler();
        let origin = origin_of(setup);
        let shared = Arc::new(std::sync::Mutex::new(state.clone()));
        let host = Arc::new(Host::default());
        let icons = companion_overlay::icons::IconCache::detached();
        let mut app = companion_overlay::app::OverlayApp::new(state, false)
            .with_icons(icons.clone())
            .with_shared(Arc::clone(&shared))
            .with_shell(Arc::clone(&host) as Arc<dyn Shell>)
            .with_reduced_motion(setup["reducedMotion"].as_bool().unwrap_or(false));
        if let Some(catalog) = catalog {
            app = app.with_catalog(catalog);
        }
        let mut harness = egui_kittest::Harness::builder()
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
        let mut rig = Self {
            harness,
            shared,
            clock,
            host,
            icons,
        };
        rig.harness.run_steps(2);
        rig
    }

    /// One op of the oracle on the shared store, then two frames. Time moves
    /// with `advance`, frame by frame at the moments the shell asks for.
    pub fn play(&mut self, op: &Value) {
        if op["op"] == "advance" {
            self.advance(op["ms"].as_f64().expect("ms"));
            return;
        }
        {
            let mut state = self.shared.lock().expect("state");
            apply_event_op(&mut state, &self.clock, &self.host, op);
        }
        self.harness.run_steps(2);
    }

    /// Plays the first `count` ops of a case.
    pub fn play_case(&mut self, case: &Case, count: usize) {
        for op in &case.ops[..count] {
            self.play(op);
        }
    }

    /// The window's loop: the clock moves to the moment the last frame asked
    /// for another, a frame runs there, and so on until `ms` are over. Returns
    /// the moments the frames ran at, every one of them a frame that was asked
    /// for.
    pub fn advance(&mut self, ms: f64) -> Vec<f64> {
        let end = self.clock.mono() + ms;
        let mut frames = Vec::new();
        for steps in 0..2_000 {
            assert!(steps < 1_999, "the shell keeps asking for frames at once");
            let delay = self.repaint_delay().as_secs_f64() * 1000.0;
            let next = self.clock.mono() + delay;
            if next >= end {
                break;
            }
            self.clock.set_mono(next);
            self.harness.step();
            frames.push(next);
        }
        self.clock.set_mono(end);
        frames
    }

    /// Whether a node with exactly this accessible label is on the screen.
    pub fn painted(&mut self, label: &str) -> bool {
        self.harness.run_steps(2);
        egui_kittest::kittest::Queryable::query_all_by_label(&self.harness, label)
            .next()
            .is_some()
    }

    /// The rectangle of the one node with this label, in points.
    pub fn rect_of(&self, label: &str) -> egui::Rect {
        egui_kittest::kittest::Queryable::get_by_label(&self.harness, label).rect()
    }

    /// How soon the last frame asked to be followed by another.
    pub fn repaint_delay(&self) -> Duration {
        self.harness
            .output()
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .expect("root viewport")
            .repaint_delay
    }
}
