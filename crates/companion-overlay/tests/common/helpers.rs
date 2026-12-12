//! Plumbing every overlay test binary used to copy for itself: the repo
//! root, the `AppEvent` builder, the hand-moved clocks, the golden-case
//! loader and comparison, the seeded storage of a case, the preview item
//! catalog and the test-font installation. Each test file is its own
//! crate, so the copies drifted apart (a clock starting at 5 s here, 1 s
//! there); the differences that matter are parameters now, and the rest
//! is written once.

// Every test binary that includes this module uses a different subset of it.
#![allow(dead_code, unused_imports)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::items::ItemDb;
use companion_core::overlay::minimap_layer::Origin;
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::overlay::panels::PanelPos;
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::preview::{FixturesDir, PreviewRuntime, Scenario};
use companion_overlay::store::{OverlayState, PageClock, WallClock};
use companion_overlay::theme::{install_overlay_fonts_from, SystemFaces};
use serde_json::Value;

/// The repository root, from the overlay crate's manifest.
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// One event with a serialized JSON payload.
pub fn event(name: EventName, payload: Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(&payload).expect("payload serializes"),
    }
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

/// One golden case: its setup, the ops that play it and the snapshots
/// the oracle recorded after each op.
#[derive(Clone)]
pub struct Case {
    pub id: String,
    pub setup: Value,
    pub ops: Vec<Value>,
    pub snapshots: Vec<Value>,
}

/// The cases of the golden file at `path`, whose module must be `module`.
pub fn golden_cases(path: PathBuf, module: &str) -> Vec<Case> {
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("golden file")).expect("JSON");
    assert_eq!(golden["module"], module);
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

/// One case by its id, copied out of the cached cases.
pub fn golden_case(cases: &[Case], id: &str) -> Case {
    cases
        .iter()
        .find(|case| case.id == id)
        .cloned()
        .unwrap_or_else(|| panic!("no golden case {id}"))
}

/// The storage a case seeds: the two defaults, replaced by whatever the
/// case's `storage` object says.
pub fn seeded_storage(setup: &Value) -> Vec<(String, String)> {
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
    storage
}

/// Both clocks, moved by hand and apart from each other. They start
/// where the oracle's clocks start; [`Self::at_mono`] is for the rig
/// whose monotonic clock starts at a few seconds so an age never hides
/// behind a zero.
#[derive(Clone)]
pub struct HandClock {
    monotonic_ms: Arc<AtomicU64>,
    unix_ms: Arc<AtomicU64>,
}

impl HandClock {
    pub fn new() -> Self {
        Self::starting_at(1_000, 1_800_000_000_000)
    }

    /// A clock whose monotonic half reads `monotonic_ms` at the start.
    pub fn at_mono(monotonic_ms: u64) -> Self {
        Self::starting_at(monotonic_ms, 1_800_000_000_000)
    }

    pub fn starting_at(monotonic_ms: u64, unix_ms: u64) -> Self {
        Self {
            monotonic_ms: Arc::new(AtomicU64::new(monotonic_ms)),
            unix_ms: Arc::new(AtomicU64::new(unix_ms)),
        }
    }

    pub fn advance(&self, ms: u64) {
        self.advance_mono(ms);
        self.advance_unix(ms);
    }

    pub fn advance_duration(&self, by: Duration) {
        self.advance(by.as_millis() as u64);
    }

    /// Only the monotonic clock moves: evidence arrives later than its
    /// source time says.
    pub fn advance_mono(&self, ms: u64) {
        self.monotonic_ms.fetch_add(ms, Ordering::SeqCst);
    }

    pub fn advance_mono_duration(&self, by: Duration) {
        self.advance_mono(by.as_millis() as u64);
    }

    pub fn advance_unix(&self, ms: u64) {
        self.unix_ms.fetch_add(ms, Ordering::SeqCst);
    }

    pub fn advance_unix_duration(&self, by: Duration) {
        self.advance_unix(by.as_millis() as u64);
    }

    /// The wall clock steps back (a clock correction); the monotonic one
    /// does not.
    pub fn step_wall_back(&self, ms: u64) {
        self.unix_ms.fetch_sub(ms, Ordering::SeqCst);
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

/// The page clock, moved by hand in microseconds; the wall clock runs
/// along with it from the moment the browser preview recorded its
/// round. [`Self::new`] takes that wall base from the recorded runtime;
/// [`Self::starting_at`] is for a rig that already loaded it.
#[derive(Clone)]
pub struct MicrosClock {
    micros: Arc<AtomicU64>,
    wall_base: f64,
}

impl MicrosClock {
    pub fn new() -> Self {
        Self::starting_at(preview_runtime().wall_clock_ms())
    }

    pub fn starting_at(wall_base: f64) -> Self {
        Self {
            micros: Arc::new(AtomicU64::new(1_000_000)),
            wall_base,
        }
    }

    pub fn advance(&self, ms: u64) {
        self.micros.fetch_add(ms * 1000, Ordering::SeqCst);
    }

    pub fn state(&self) -> OverlayState {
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

    pub fn wall_ms(&self) -> f64 {
        self.wall_base + (self.micros.load(Ordering::SeqCst) as f64 / 1e3 - 1000.0)
    }
}

/// The fonts the panel tests install: the product's embedded faces, with
/// the Hangul face behind them as on Windows.
pub fn install_test_fonts(ctx: &egui::Context) {
    install_overlay_fonts_from(
        ctx,
        None,
        SystemFaces {
            hangul: Some(super::hangul_font::hangul_test_font().into()),
            ..SystemFaces::default()
        },
    );
}

/// The embedded faces only, without the Hangul face: the rigs that test
/// evidence ages and the loadscreen, which never painted Hangul.
pub fn install_test_fonts_plain(ctx: &egui::Context) {
    install_overlay_fonts_from(ctx, None, SystemFaces::default());
}

/// The preview catalog of `crates/companion-core/tests/fixtures`.
pub fn preview_fixture() -> Value {
    let path = repo_root().join("crates/companion-core/tests/fixtures/items-preview-16.18.1.json");
    serde_json::from_str(&std::fs::read_to_string(&path).expect("preview catalog exists"))
        .expect("preview catalog is JSON")
}

/// The preview catalog's items, serialized the way the host answers.
pub fn preview_items() -> Value {
    let fixture = preview_fixture();
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        "16.18.1",
        "en_US",
    )
    .expect("catalog normalizes");
    serde_json::to_value(db.items()).expect("items serialize")
}

/// The preview catalog as an item table, pushed through the reply shape
/// `get_item_db` answers with; `meta` is the `get_static_meta` reply the
/// table is bound to, when the rig has one.
pub fn preview_item_db(meta: Option<&Value>) -> ItemDb {
    let reply = preview_items();
    item_db_from_replies(&reply, meta).expect("the reply is an item table")
}

/// The recorded preview runtime of the browser scenarios, read and parsed
/// once per test binary.
pub fn preview_runtime() -> &'static PreviewRuntime {
    static RUNTIME: std::sync::LazyLock<PreviewRuntime> = std::sync::LazyLock::new(|| {
        PreviewRuntime::load(&FixturesDir::new(
            repo_root().join("crates/companion-core/tests/fixtures/scenarios"),
        ))
        .expect("the preview runtime is recorded")
    });
    &RUNTIME
}

/// The JS fallback panel size (overlay.js:174-175).
pub const SIZE: (f64, f64) = (160.0, 60.0);
pub const VIEW: (f64, f64) = (1920.0, 1080.0);

pub fn pos(x: f64, y: f64) -> PanelPos {
    PanelPos { x, y }
}

/// The clock the catalog's retry backoff reads, moved by the test.
pub struct TestClock(Mutex<Duration>);

impl TestClock {
    pub fn at(start: Duration) -> Arc<Self> {
        Arc::new(Self(Mutex::new(start)))
    }

    pub fn advance(&self, by: Duration) {
        *self.0.lock().expect("clock") += by;
    }
}

impl companion_overlay::catalog::Clock for TestClock {
    fn now(&self) -> Duration {
        *self.0.lock().expect("clock")
    }
}

/// The answer of `get_data_dragon_version` of a host whose item answer is
/// `items`: the manifest it names, else 16.18.1.
pub fn manifest_like(items: &Result<Value, String>) -> Result<Value, String> {
    let named = items
        .as_ref()
        .ok()
        .and_then(|reply| reply["manifestVersion"].as_str())
        .unwrap_or("16.18.1");
    Ok(serde_json::json!({
        "manifestVersion": named, "manifestStale": false, "manifestRecheckAfterMs": 21_600_000,
    }))
}

/// A square PNG of one colour inside a 2 px dark border, base64, the way
/// `get_image` answers.
pub fn png_of(edge: u32, color: [u8; 4]) -> String {
    use base64::Engine;
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, edge, edge);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        let pixels: Vec<u8> = (0..edge * edge)
            .flat_map(|index| {
                let (x, y) = (index % edge, index / edge);
                if x < 2 || y < 2 || x + 2 >= edge || y + 2 >= edge {
                    [0x2a, 0x2a, 0x2a, 0xff]
                } else {
                    color
                }
            })
            .collect();
        writer.write_image_data(&pixels).expect("png data");
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The dark game square the minimap snapshots paint under the layer.
pub const GAME: &str = "#1d2a24";

/// The window's place on the desktop in a jungler or jungle-route case: at
/// the corner unless the case says otherwise; a coordinate the oracle could
/// not write (NaN) reads as null.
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

/// A preview scenario with its `live` payload edited by `edit`.
pub fn edited_scenario(scenario: &str, edit: impl FnOnce(&mut Value)) -> Scenario {
    let path = repo_root()
        .join("crates/companion-core/tests/fixtures/scenarios")
        .join(format!("{scenario}.json"));
    let mut pairs: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("scenario exists"))
            .expect("scenario is JSON");
    let live = pairs
        .iter_mut()
        .find(|pair| pair[0] == "live")
        .expect("every scenario has a live event");
    edit(&mut live[1]);
    Scenario::parse(scenario, &serde_json::to_string(&pairs).expect("pairs"))
        .expect("the edited scenario parses")
}
