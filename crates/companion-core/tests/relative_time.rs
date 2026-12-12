//! Golden test for the `relative_time` module: every case in
//! `tests/golden/relative_time.json` (recorded from the running `timeAgo` of
//! ui/dom.js with the ICU data of node, see
//! `tools/oracle/cases/relative_time.mjs`) must be reproduced in the language
//! the case ran in.

// The shared helpers also serve the numeric golden tests; this file needs only
// the loader.
mod common;

use common::{lang_of_code, load_golden};
use companion_core::relative_time::time_ago_in;

/// The pinned clock every case is relative to.
const ORACLE_NOW_MS: f64 = 1_700_000_000_000.0;

#[test]
fn the_relative_time_reproduces_the_js_golden_in_every_language() {
    let cases = load_golden("relative_time");
    assert_eq!(
        cases.len(),
        180,
        "five languages, the golden file is frozen"
    );
    let mut failures = Vec::new();
    for case in &cases {
        assert_eq!(case.function, "Date.__relativeTimeOracle");
        let args = case.args.as_array().expect("args is a JSON array");
        let lang = lang_of_code(args[0].as_str().expect("args[0] is the language"));
        let ts = args[1].as_f64().expect("args[1] is the timestamp");
        let actual = time_ago_in(ts, ORACLE_NOW_MS, lang);
        let expected = case.result.as_str().expect("a string result");
        if actual != expected {
            failures.push(format!("{}: {actual:?} != {expected:?}", case.id));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
