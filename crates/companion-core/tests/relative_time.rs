//! Golden test for the `relative_time` module: every case in
//! `tests/golden/relative_time.json` (recorded from the running `timeAgo` of
//! ui/dom.js with the ICU data of node, see
//! `tools/oracle/cases/relative_time.mjs`) must be reproduced in the language
//! the case ran in.

// The shared helpers also serve the numeric golden tests; this file needs only
// the loader.
#[allow(dead_code)]
mod common;

use common::load_golden;
use companion_core::format;
use companion_core::i18n::Lang;
use companion_core::relative_time::time_ago_in;

/// The pinned clock every case is relative to.
const ORACLE_NOW_MS: f64 = 1_700_000_000_000.0;

fn lang_of(code: &str) -> Lang {
    Lang::from_code(code).unwrap_or_else(|| panic!("a UI language code, got {code}"))
}

#[test]
fn the_relative_time_reproduces_the_js_golden_in_every_language() {
    let cases = load_golden("relative_time");
    assert!(cases.len() >= 150, "five languages, has {}", cases.len());
    let mut failures = Vec::new();
    for case in &cases {
        assert_eq!(case.function, "Date.__relativeTimeOracle");
        let args = case.args.as_array().expect("args is a JSON array");
        let lang = lang_of(args[0].as_str().expect("args[0] is the language"));
        let ts = args[1].as_f64().expect("args[1] is the timestamp");
        let actual = time_ago_in(ts, ORACLE_NOW_MS, lang);
        let expected = case.result.as_str().expect("a string result");
        if actual != expected {
            failures.push(format!("{}: {actual:?} != {expected:?}", case.id));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_language_is_covered_by_the_golden() {
    let cases = load_golden("relative_time");
    for code in ["en", "de", "fr", "ko", "es"] {
        let prefix = format!("{code}-");
        assert!(
            cases
                .iter()
                .filter(|case| case.id.starts_with(&prefix))
                .count()
                >= 30,
            "{code} has its own cases"
        );
    }
}

#[test]
fn english_stays_the_string_the_format_module_pins() {
    for case in load_golden("relative_time") {
        let args = case.args.as_array().expect("args is a JSON array");
        if args[0] != "en" {
            continue;
        }
        let ts = args[1].as_f64().expect("a timestamp");
        assert_eq!(
            time_ago_in(ts, ORACLE_NOW_MS, Lang::En),
            format::time_ago(ts, ORACLE_NOW_MS),
            "{}",
            case.id
        );
    }
}
