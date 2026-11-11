//! Shared helpers for the roundtrip oracle: locate the repository root, load
//! the scenario fixtures, and compare JSON the way the companion-core golden
//! tests do. (`assert_json_close` mirrors `companion-core/tests/common`; that
//! helper is test-local and cannot be imported across crates.)

use serde_json::Value;
use std::fs;
use std::path::PathBuf;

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
