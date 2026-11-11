//! Golden test for the `context` module: every case in
//! `tests/golden/context.json` (recorded from the running JS) must be
//! reproduced by the Rust port.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::context;
use serde_json::Value;

#[test]
fn context_reproduces_the_js_golden() {
    let cases = load_golden("context");
    // Porting contract (ticket 10): at least eight recorded cases, covering
    // spaces, punctuation, case folding, umlauts and the empty string.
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
        other => panic!("case {}: no Rust port dispatches {other}", case.id),
    }
}
