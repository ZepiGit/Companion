//! Shared helpers for the golden tests: load the oracle files and compare
//! their JSON against the Rust ports.

use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::Path;

/// One recorded case from `tests/golden/<module>.json`
/// (`node tools/oracle/run.mjs` writes id, fn, args, result in this order).
#[derive(Deserialize)]
pub struct GoldenCase {
    pub id: String,
    #[serde(rename = "fn")]
    pub function: String,
    pub args: Value,
    pub result: Value,
}

#[derive(Deserialize)]
pub struct GoldenFile {
    pub module: String,
    pub cases: Vec<GoldenCase>,
}

/// Reads the golden file of one module and checks its `module` field.
pub fn load_golden(module: &str) -> Vec<GoldenCase> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join(format!("{module}.json"));
    let text = fs::read_to_string(path).expect("golden file exists (node tools/oracle/run.mjs)");
    let file: GoldenFile =
        serde_json::from_str(&text).expect("golden file matches the oracle schema");
    assert_eq!(
        file.module, module,
        "golden file carries the wrong module field"
    );
    file.cases
}

/// Golden equality: numbers match within 1e-9 (the JS oracle prints doubles),
/// everything else — strings, bools, null, structure, object key sets — exact.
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
