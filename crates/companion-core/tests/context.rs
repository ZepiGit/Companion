//! Golden test for the `context` module: every case in
//! `tests/golden/context.json` (recorded from the running JS) must be
//! reproduced by the Rust port.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::context;
use serde_json::{json, Value};

#[test]
fn context_reproduces_the_js_golden() {
    let cases = load_golden("context");
    // Porting contract (ticket 10): at least eight recorded cases, covering
    // spaces, punctuation, case folding, umlauts and the empty string.
    // Ticket 11 added the normalizeRole section (alias table, champ-select
    // spellings, null and pass-through) and the normalizeContext section
    // (every mode-context.json entry, the augmentMode inputs and the
    // default-argument call).
    assert!(
        cases.len() >= 8,
        "the golden file must record at least 8 cases, has {}",
        cases.len()
    );
    for case in &cases {
        let actual = dispatch(case);
        assert_json_close(&actual, &case.result);
    }
}

/// Maps `fn` to its Rust port. New golden cases extend this match.
fn dispatch(case: &common::GoldenCase) -> Value {
    let args = case.args.as_array().expect("args is a JSON array");
    match case.function.as_str() {
        "LolData.normalize" => {
            let s = args
                .first()
                .and_then(Value::as_str)
                .expect("normalize takes one string");
            Value::String(context::normalize(s))
        }
        // JS String(value || ""): a null argument behaves like the empty
        // string, so the golden case records the null path.
        "LolData.normalizeRole" => {
            let s = match args.first().unwrap_or(&Value::Null) {
                Value::String(s) => s.as_str(),
                Value::Null => "",
                other => panic!("normalizeRole takes one string or null, got {other}"),
            };
            Value::String(context::normalize_role(s))
        }
        // JS default parameter `input = {}` when called without arguments.
        "LolData.normalizeContext" => {
            let empty = json!({});
            let input = args.first().unwrap_or(&empty);
            serde_json::to_value(context::normalize_context(input)).expect("GameContext serializes")
        }
        other => panic!("case {}: no Rust port dispatches {other}", case.id),
    }
}

/// The shared mode contract, moved from `src-tauri/src/game_context.rs`
/// (`frontend_backend_share_mode_cases`): every entry of the fixture that the
/// JS contract test (`ui/tests/shared.test.mjs`, "Frontend und Backend
/// verwenden denselben Modusvertrag") also reads must hold field-by-field.
/// The golden file pins the same inputs against the full JS output; this test
/// keeps the fixture itself the two-sided admission contract. The fixture is
/// read from its single source under src-tauri so both crates share one file.
#[test]
fn frontend_backend_share_mode_cases() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../../src-tauri/src/fixtures/mode-context.json"
    ))
    .unwrap();
    for case in cases.as_array().unwrap() {
        let actual = serde_json::to_value(context::normalize_context(&case["input"])).unwrap();
        for (key, expected) in case["expected"].as_object().unwrap() {
            assert_eq!(&actual[key], expected, "{} field {key}", case["input"]);
        }
    }
}
