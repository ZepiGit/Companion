//! Shared helpers for the roundtrip oracles: locate the repository root, load
//! the scenario, fixture and golden files, deserialize-and-reserialize a
//! payload identically, compare JSON the way the companion-core golden tests
//! do, and stand in for a backend event pump. (`assert_json_close` mirrors
//! `companion-core/tests/common`; that helper is test-local and cannot be
//! imported across crates.) Test binaries that use only some of these keep
//! the module behind `#[allow(dead_code)]`.

use companion_ipc::AppEvent;
use futures_core::Stream;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll};

/// Repository root, resolved from this crate's manifest dir so the tests run
/// regardless of the working directory cargo was invoked from.
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// All scenario fixture file names (sorted, without extension). The scenarios
/// live in the companion-core fixtures: recorded `[event name, payload]`
/// arrays that drive the preview UI.
pub fn scenario_names() -> Vec<String> {
    let dir = repo_root().join("crates/companion-core/tests/fixtures/scenarios");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("scenario fixture directory exists")
        .map(|entry| entry.expect("scenario directory entry is readable").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .map(|path| {
            path.file_stem()
                .expect("scenario file has a stem")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// One scenario: an array of `[event name, payload]` pairs.
pub fn load_scenario(name: &str) -> Vec<(String, Value)> {
    let path = repo_root()
        .join("crates/companion-core/tests/fixtures/scenarios")
        .join(format!("{name}.json"));
    let text = fs::read_to_string(&path).expect("scenario fixture is readable");
    serde_json::from_str(&text).expect("scenario fixture is an array of [name, payload] pairs")
}

/// Golden equality: numbers match within 1e-9 (the fixtures carry doubles the
/// JSON writers print differently), everything else — strings, bools, null,
/// structure, object key sets — exact. A missing or extra key is a failure:
/// the typed payload must reproduce the recorded shape, not a subset.
pub fn assert_json_close(actual: &Value, expected: &Value) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (
                a.as_f64().expect("finite JSON number"),
                b.as_f64().expect("finite JSON number"),
            );
            assert!((a - b).abs() <= 1e-9, "number differs: {a} vs {b}");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(
                a.len(),
                b.len(),
                "array length differs: {actual} vs {expected}"
            );
            for (x, y) in a.iter().zip(b) {
                assert_json_close(x, y);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(
                a.len(),
                b.len(),
                "object key set differs: {actual} vs {expected}"
            );
            for (key, x) in a {
                let y = b
                    .get(key)
                    .unwrap_or_else(|| panic!("object key {key} missing on the expected side"));
                assert_json_close(x, y);
            }
        }
        _ => assert_eq!(actual, expected, "JSON values differ"),
    }
}

/// Load one JSON fixture: `name` inside the directory `relative_dir`, both
/// resolved against the repository root.
pub fn fixture_in(relative_dir: &str, name: &str) -> Value {
    let path = repo_root().join(relative_dir).join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is JSON: {error}"))
}

/// One recorded case (`cases` entry with this `id`) of a golden file, as its
/// `result`. The goldens are recorded by `tools/oracle/run.mjs`.
pub fn golden_case(relative_path: &str, id: &str) -> Value {
    let path = repo_root().join(relative_path);
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{relative_path}: {error}"));
    let file: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{relative_path}: {error}"));
    file["cases"]
        .as_array()
        .expect("cases array")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("fixture {id} is recorded"))["result"]
        .clone()
}

/// Deserializes `payload` into the typed shape, re-serializes it and requires
/// the same JSON, then returns the typed value for the caller's assertions.
pub fn roundtrip<T>(payload: &Value) -> T
where
    T: Serialize + DeserializeOwned,
{
    let typed: T = serde_json::from_value(payload.clone()).unwrap_or_else(|error| {
        panic!("payload deserializes into the typed shape: {error}: {payload}")
    });
    let back = serde_json::to_value(&typed).expect("typed payload serializes");
    assert_json_close(&back, payload);
    typed
}

/// A fixed event source for `serve`; the tests need no stream combinator
/// crate, so a `VecDeque` stands in for the backend's real event pump.
pub struct FixedEvents(pub VecDeque<AppEvent>);

impl FixedEvents {
    pub fn new(events: impl IntoIterator<Item = AppEvent>) -> Self {
        Self(events.into_iter().collect())
    }
}

impl Stream for FixedEvents {
    type Item = AppEvent;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<AppEvent>> {
        Poll::Ready(self.get_mut().0.pop_front())
    }
}
