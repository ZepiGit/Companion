//! Shared helpers for the roundtrip oracles: locate the repository root, load
//! the scenario, fixture and golden files, deserialize-and-reserialize a
//! payload identically, compare JSON the way the companion-core golden tests
//! do (`assert_json_close` is that crate's own file, included by path), and
//! stand in for a backend event pump. Test binaries that use only some of
//! these keep the module behind `#[allow(dead_code)]`.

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

#[path = "../../../companion-core/tests/common/json_close.rs"]
mod json_close;
pub use json_close::assert_json_close;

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

/// Load one JSON fixture: `name` inside the directory `relative_dir`, both
/// resolved against the repository root.
pub fn fixture_in(relative_dir: &str, name: &str) -> Value {
    let path = repo_root().join(relative_dir).join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is JSON: {error}"))
}

/// One recorded case (`cases` entry with this `id`) of a golden file, as its
/// `result`.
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
