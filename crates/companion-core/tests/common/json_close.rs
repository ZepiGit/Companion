//! JSON comparison shared by the golden and roundtrip tests of
//! companion-core and companion-ipc. Each crate's `tests/common/mod.rs`
//! includes this file (companion-ipc through `#[path]`), so there is one copy
//! without a test-support API.

use serde_json::Value;

/// Golden equality: numbers match within 1e-9 (the JS oracle and the JSON
/// writers print doubles differently), everything else — strings, bools,
/// null, structure, object key sets — exact. A missing or extra key is a
/// failure: the Rust side must reproduce the recorded shape, not a subset.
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
