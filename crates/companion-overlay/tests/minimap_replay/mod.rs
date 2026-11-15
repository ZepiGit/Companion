//! Replays the cases of `tests/golden/overlay_minimap.json` (recorded from
//! the real overlay page in jsdom, tools/oracle/cases/overlay_minimap.mjs)
//! through the production path of the shell: every event enters through
//! `receive_event`, every tool action through `minimap::apply_tool_action`,
//! the frame's expiry render through `bridge_frame::on_frame`, both clocks are
//! the store's hand-moved clocks, and the views are the ones `OverlayApp::ui`
//! paints. Three test binaries share it, each comparing its own slice of the
//! snapshots, so each uses a part of the helpers.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::i18n::{t, Lang};
use companion_core::prefs::Mutation;
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::app::{receive_event, OverlayApp, Shell};
use companion_overlay::bridge_frame;
use companion_overlay::minimap::{self, Field, LayerView, Origin, ToolAction, ToolView};
use companion_overlay::store::{OverlayState, PageClock, WallClock};
use companion_overlay::theme::Theme;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use serde_json::{json, Value};

#[path = "../common/hangul_font.rs"]
pub mod hangul_font;

/// Both clocks, moved by hand and apart from each other; they start where
/// the oracle's clocks start.
#[derive(Clone)]
pub struct HandClock {
    monotonic_ms: Arc<AtomicU64>,
    unix_ms: Arc<AtomicU64>,
}

impl HandClock {
    pub fn new() -> Self {
        Self {
            monotonic_ms: Arc::new(AtomicU64::new(1_000)),
            unix_ms: Arc::new(AtomicU64::new(1_800_000_000_000)),
        }
    }

    pub fn advance(&self, ms: u64) {
        self.monotonic_ms.fetch_add(ms, Ordering::SeqCst);
        self.unix_ms.fetch_add(ms, Ordering::SeqCst);
    }

    pub fn advance_unix(&self, ms: u64) {
        self.unix_ms.fetch_add(ms, Ordering::SeqCst);
    }

    /// Only the monotonic clock moves: evidence arrives later than its
    /// source time says.
    pub fn advance_mono(&self, ms: u64) {
        self.monotonic_ms.fetch_add(ms, Ordering::SeqCst);
    }

    pub fn unix_now(&self) -> u64 {
        self.unix_ms.load(Ordering::SeqCst)
    }

    pub fn page_clock(&self) -> PageClock {
        let ms = Arc::clone(&self.monotonic_ms);
        PageClock::from_fn(move || ms.load(Ordering::SeqCst) as f64 / 1000.0)
    }

    pub fn wall_clock(&self) -> WallClock {
        let ms = Arc::clone(&self.unix_ms);
        WallClock::from_fn(move || ms.load(Ordering::SeqCst) as f64)
    }
}

/// The host side: records every publish, finish and write, and refuses
/// publishes while told to (the bridge's `evidence_obsolete`).
#[derive(Default)]
pub struct Recorder {
    pub frames: Mutex<Vec<Value>>,
    pub finished: AtomicUsize,
    pub writes: Mutex<Vec<Mutation>>,
    pub reject: AtomicBool,
    pub refused: AtomicBool,
}

impl Shell for Recorder {
    fn save_panel_pos(&self, mutation: Mutation) {
        self.writes.lock().expect("writes").push(mutation);
    }

    fn finish_move_mode(&self) {
        self.finished.fetch_add(1, Ordering::SeqCst);
    }

    fn publish_minimap(&self, frame: Value) {
        self.frames.lock().expect("frames").push(frame);
        if self.reject.load(Ordering::SeqCst) {
            self.refused.store(true, Ordering::SeqCst);
        }
    }
}

/// One golden case.
pub struct Case {
    pub id: String,
    pub setup: Value,
    pub ops: Vec<Value>,
    pub snapshots: Vec<Value>,
}

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn cases() -> Vec<Case> {
    let path = repo_root().join("crates/companion-core/tests/golden/overlay_minimap.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("golden file")).expect("JSON");
    assert_eq!(golden["module"], "overlay_minimap");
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

/// One case by its id.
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

/// One case being replayed.
pub struct Replay {
    pub state: OverlayState,
    pub clock: HandClock,
    pub shell: Arc<Recorder>,
    pub origin: Origin,
}

impl Replay {
    pub fn new(setup: &Value) -> Self {
        let clock = HandClock::new();
        let mut state = OverlayState::new()
            .with_page_clock(clock.page_clock())
            .with_wall_clock(clock.wall_clock());
        state.apply_control_snapshot(
            &json!({ "enabled": setup["master"].as_bool().unwrap_or(true), "revision": 0 }),
        );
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
        let origin = Origin {
            x: setup["origin"]["x"].as_f64().unwrap_or(0.0),
            y: setup["origin"]["y"].as_f64().unwrap_or(0.0),
            scale: setup["dpr"].as_f64().unwrap_or(1.0),
        };
        Self {
            state,
            clock,
            shell: Arc::new(Recorder::default()),
            origin,
        }
    }

    pub fn now(&self) -> Duration {
        self.state.evidence_now()
    }

    /// Applies one op of the oracle, then lets a frame run: it renders when
    /// the evidence ran out (the page's expiry timer), and a refused publish
    /// clears the bridge memory afterwards, as the rejected promise does.
    pub fn apply(&mut self, op: &Value) {
        apply_op(&mut self.state, &self.clock, &self.shell, self.origin, op);
    }

    pub fn layer(&self) -> LayerView {
        minimap::layer_view(&self.state, self.now(), Some(self.origin))
    }

    pub fn tool(&self) -> Option<ToolView> {
        minimap::tool_view(&self.state, Some(self.origin))
    }

    pub fn lang(&self) -> Lang {
        Lang::from_code(&self.state.language()).unwrap_or(Lang::En)
    }

    pub fn published(&self) -> Vec<Value> {
        self.shell.frames.lock().expect("frames").clone()
    }
}

/// One op of the oracle on `state`, the way the shell meets it: events
/// through `receive_event`, tool actions through `apply_tool_action`, the
/// clocks by hand; then a frame (`on_frame`), the rejection of a refused
/// publish and the host's confirmation of every write.
pub fn apply_op(
    state: &mut OverlayState,
    clock: &HandClock,
    shell: &Arc<Recorder>,
    origin: Origin,
    op: &Value,
) {
    let stamped = |payload: &Value| {
        let mut payload = payload.clone();
        if op["stamp"].as_bool() == Some(true) {
            payload["observedAtUnixMs"] = json!(clock.unix_now());
        }
        payload
    };
    let receive = |state: &mut OverlayState, name: EventName, payload: Value| {
        receive_event(state, &event(name, payload), None, &**shell);
    };
    let act = |state: &mut OverlayState, action: ToolAction| {
        let now = state.evidence_now();
        minimap::apply_tool_action(state, action, now, Some(origin), &**shell);
    };
    match op["op"].as_str().expect("op") {
        "live" => receive(state, EventName::Live, stamped(&op["payload"])),
        "relic" => receive(state, EventName::RelicTimers, stamped(&op["payload"])),
        "storage" => receive(
            state,
            EventName::AppStorageChanged,
            json!({ "key": op["key"], "value": op["value"], "sourceId": "main" }),
        ),
        "key" => receive(
            state,
            EventName::GlobalKey,
            json!({ "key": op["key"], "down": op["down"] }),
        ),
        "move" => receive(state, EventName::MoveMode, json!({ "on": op["on"] })),
        "master" => receive(
            state,
            EventName::OverlayControl,
            json!({ "enabled": op["enabled"], "revision": op["revision"] }),
        ),
        "advance" => clock.advance(op["ms"].as_u64().expect("ms")),
        "advanceWall" => clock.advance_unix(op["ms"].as_u64().expect("ms")),
        "rejectPublish" => shell
            .reject
            .store(op["value"].as_bool().expect("flag"), Ordering::SeqCst),
        "click" => act(
            state,
            match op["id"].as_str().expect("id") {
                "minimap-save" => ToolAction::Save,
                "minimap-anchor" => ToolAction::Anchor,
                "minimap-start" => ToolAction::Start,
                "minimap-clear" => ToolAction::Clear,
                "minimap-finish" => ToolAction::Finish,
                other => panic!("no button {other}"),
            },
        ),
        "select" => act(state, ToolAction::Select(text(&op["value"]))),
        "input" => {
            let value = text(&op["value"]);
            let action = match op["id"].as_str().expect("id") {
                "minimap-x" => ToolAction::Field(Field::X, value),
                "minimap-y" => ToolAction::Field(Field::Y, value),
                "minimap-width" => ToolAction::Field(Field::Width, value),
                "minimap-height" => ToolAction::Field(Field::Height, value),
                "minimap-duration" => ToolAction::Duration(value),
                other => panic!("no input {other}"),
            };
            act(state, action);
        }
        "target" => act(state, ToolAction::Target(text(&op["id"]))),
        "pointer" => {
            let (x, y) = (op["x"].as_f64().expect("x"), op["y"].as_f64().expect("y"));
            let action = match op["type"].as_str().expect("type") {
                "pointerdown" => ToolAction::PointerDown {
                    x,
                    y,
                    resize: op["resize"].as_bool() == Some(true),
                },
                "pointermove" => ToolAction::PointerMove { x, y },
                "pointerup" => ToolAction::PointerUp,
                other => panic!("no pointer event {other}"),
            };
            act(state, action);
        }
        other => panic!("unknown op {other}"),
    }
    let now = state.evidence_now();
    bridge_frame::on_frame(state, now, &**shell);
    if shell.refused.swap(false, Ordering::SeqCst) {
        state.minimap_publisher_mut().rejected();
    }
    // The host confirms every write at once.
    let confirmed: Vec<Mutation> = shell.writes.lock().expect("writes").drain(..).collect();
    for mutation in confirmed {
        state.prefs_mut().write_succeeded(&mutation.ticket);
    }
}

fn text(value: &Value) -> String {
    value.as_str().expect("text").to_owned()
}

fn hex(color: egui::Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
}

/// The layer view in the shape the oracle records, with the colours the
/// shell paints with.
pub fn layer_json(view: &LayerView, theme: &Theme) -> Value {
    let host = |host: &companion_core::overlay::minimap_layer::LayerHost| json!({ "left": host.left, "top": host.top, "width": host.width, "height": host.height });
    json!({
        "markers": view.markers.iter().map(|m| json!({
            "id": m.id, "text": m.text, "source": m.source, "kind": m.kind, "title": m.title,
            "left": m.left, "top": m.top,
        })).collect::<Vec<_>>(),
        "inhibitors": view.inhibitors.as_ref().map(|layer| json!({
            "host": host(&layer.host),
            "spans": layer.spans.iter().map(|s| json!({
                "key": s.key, "text": s.label, "left": s.left, "top": s.top, "width": s.width,
                "transform": s.transform, "fontSize": s.font_px,
                "color": hex(theme.minimap.inhibitor_text),
                "shadow": { "offsets": s.shadow, "color": hex(theme.minimap.inhibitor_shadow) },
            })).collect::<Vec<_>>(),
        })),
        "heals": view.heals.as_ref().map(|layer| json!({
            "host": host(&layer.host),
            "spans": layer.spans.iter().map(|s| json!({
                "id": s.id, "text": s.label, "left": s.left, "top": s.top, "fontSize": s.font_px,
                "color": s.color.to_uppercase(),
                "shadow": { "offsets": s.shadow, "color": hex(theme.minimap.heal_outline) },
            })).collect::<Vec<_>>(),
        })),
    })
}

/// The tool view in the shape the oracle records.
pub fn tool_json(view: Option<&ToolView>, lang: Lang) -> Value {
    let Some(view) = view else {
        return Value::Null;
    };
    let off = !view.inputs_enabled;
    json!({
        "status": {
            "key": view.status,
            "text": view.status.map(|key| t(key, lang).into_owned()).unwrap_or_default(),
        },
        "options": view.options.iter().map(|o| json!({ "value": o.value, "label": o.label })).collect::<Vec<_>>(),
        "value": view.selected.clone().unwrap_or_default(),
        "fields": view.fields,
        "fieldsDisabled": [off, off, off, off],
        "saveDisabled": off,
        "anchorDisabled": off,
        "startHidden": !view.manual,
        "startDisabled": !view.manual,
        "durationHidden": !view.manual,
        "duration": view.duration,
        "frame": view.frame.map(|frame| json!({
            "left": frame.left, "top": frame.top, "width": frame.width, "height": frame.height,
            "label": t("minimap.frame", lang),
        })),
        "targets": view.targets.iter().map(|b| json!({
            "id": b.id, "label": b.label, "left": b.left, "top": b.top,
        })).collect::<Vec<_>>(),
    })
}

/// Golden equality: numbers within 1e-9, everything else exact; `path`
/// names the place of the first difference.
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

/// Plays every case and hands each checked snapshot with the replay's state
/// to `check`. Ops marked `check: false` move the clock to a moment the page
/// does not render at; the comparison waits for the next op.
pub fn replay_all(mut check: impl FnMut(&Case, usize, &Replay, &Value)) -> usize {
    let mut checked = 0;
    for case in cases() {
        let mut replay = Replay::new(&case.setup);
        for (index, op) in case.ops.iter().enumerate() {
            replay.apply(op);
            if op["check"].as_bool() == Some(false) {
                continue;
            }
            check(&case, index, &replay, &case.snapshots[index]);
            checked += 1;
        }
    }
    checked
}

/// The frames the page published up to and including op `index`.
pub fn published_until(case: &Case, index: usize) -> Vec<Value> {
    case.snapshots[..=index]
        .iter()
        .flat_map(|snapshot| {
            snapshot["published"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

/// The `set_overlay_move_mode` calls up to and including op `index`.
pub fn finished_until(case: &Case, index: usize) -> usize {
    case.snapshots[..=index]
        .iter()
        .map(|snapshot| snapshot["finished"].as_array().map_or(0, Vec::len))
        .sum()
}

/// The fonts of the panel tests; a test that paints Korean asks for the
/// Hangul face first (`hangul_font::enable`).
pub fn install_test_fonts(ctx: &egui::Context) {
    let dir = repo_root().join("ui/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    hangul_font::install_fonts(ctx, regular, bold);
}

/// The whole shell (`OverlayApp::ui` through eframe) on a golden case's
/// setup: the pipe side writes into the shared store, the window sits on
/// the desktop where the case's origin says, with its scale, and the
/// minimap layer takes that origin from the viewport egui reports.
pub struct ShellRig {
    pub harness: Harness<'static, OverlayApp>,
    pub shared: Arc<Mutex<OverlayState>>,
    pub clock: HandClock,
    pub shell: Arc<Recorder>,
    pub origin: Origin,
}

impl ShellRig {
    /// `size` in points of the window.
    pub fn new(setup: &Value, size: egui::Vec2) -> Self {
        let replay = Replay::new(setup);
        let origin = replay.origin;
        let shared = Arc::new(Mutex::new(replay.state.clone()));
        let shell = Arc::clone(&replay.shell);
        let app = OverlayApp::new(replay.state, false)
            .with_shared(Arc::clone(&shared))
            .with_shell(Arc::clone(&shell) as Arc<dyn Shell>);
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
            clock: replay.clock,
            shell,
            origin,
        }
    }

    /// One op of the oracle on the shared store, then two frames.
    pub fn play(&mut self, op: &Value) {
        {
            let mut state = self.shared.lock().expect("state");
            apply_op(&mut state, &self.clock, &self.shell, self.origin, op);
        }
        self.harness.run_steps(2);
    }

    /// Plays the first `count` ops of a case.
    pub fn play_case(&mut self, case: &Case, count: usize) {
        for op in &case.ops[..count] {
            self.play(op);
        }
    }

    pub fn painted(&mut self, label: &str) -> bool {
        self.harness.run_steps(2);
        self.harness.query_all_by_label(label).next().is_some()
    }

    /// The centre of the one node with this label, in points.
    pub fn centre_of(&self, label: &str) -> egui::Pos2 {
        self.harness.get_by_label(label).rect().center()
    }
}
