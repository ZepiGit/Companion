//! Shared helpers for the golden tests: load the oracle files and compare
//! their JSON against the Rust ports.
//!
//! Every test binary includes this module as its own `mod common`, so a helper
//! is dead in the binaries that do not use it even though the tree uses it.
#![allow(dead_code)]

use companion_core::prefs::PrefStore;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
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

/// Golden equality with the case id in the message, so a red run names its
/// offender; the numeric tolerance stays with `assert_json_close`.
pub fn assert_case(case_id: &str, actual: &Value, expected: &Value) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_json_close(actual, expected);
    }));
    if let Err(panic) = result {
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        panic!("case {case_id} diverges: {message}");
    }
}

/// Runs every recorded case through the port and compares it with the golden;
/// the case id reaches the panic message through `assert_case`.
pub fn check(cases: &[GoldenCase], minimum: usize, run: impl Fn(&GoldenCase) -> Value) {
    assert!(
        cases.len() >= minimum,
        "the golden file must record at least {minimum} cases, has {}",
        cases.len()
    );
    for case in cases {
        assert_case(&case.id, &run(case), &case.result);
    }
}

/// The `store` half of an oracle case as a pref snapshot for `overlay`.
pub fn prefs_of(spec: &Value) -> PrefStore {
    let store: BTreeMap<String, String> = spec["store"]
        .as_object()
        .map(|store| {
            store
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().expect("raw string").to_owned()))
                .collect()
        })
        .unwrap_or_default();
    PrefStore::with_snapshot("overlay", store)
}
