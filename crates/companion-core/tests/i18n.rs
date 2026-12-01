//! Golden test for the `i18n` module: every case in
//! `tests/golden/i18n.json` (recorded from the running JS) must be
//! reproduced by the Rust port. The count test pins the embedded catalog
//! against the recorded DICT size.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::i18n::{self, Dictionary, Entry, Lang};
use serde_json::Value;

/// The lookup dictionary of the golden cases. The oracle sandbox extends the
/// real DICT with two synthetic entries to pin the lang -> en fallback (no
/// real entry misses a language, verified at export time); the same entries
/// extend the embedded catalog here, so the recorded fallback results are
/// reproduced against the same data.
fn oracle_dictionary() -> Dictionary {
    let mut dict = Dictionary::from_export(include_str!("../assets/i18n.json"));
    dict.insert(
        "oracle.onlyEn",
        Entry::new(Some("Fallback works"), None, None, None),
    );
    dict.insert(
        "oracle.nullDe",
        Entry::new(
            Some("English only"),
            None,
            Some("Solo inglés"),
            Some("영어만"),
        ),
    );
    dict
}

#[test]
fn i18n_reproduces_the_js_golden() {
    let cases = load_golden("i18n");
    // Porting contract (ticket 19): 60 keys x 5 languages plus the unknown
    // key, the missing-language fallbacks, baguettify and the count case.
    assert!(
        cases.len() >= 300,
        "the golden file must record at least 300 cases, has {}",
        cases.len()
    );
    let dict = oracle_dictionary();
    for case in &cases {
        // All i18n cases record through the FixedDate bridge (see cases/i18n.mjs).
        assert_eq!(
            case.function, "Date.__i18nOracle",
            "i18n golden cases record the oracle dispatcher"
        );
        let actual = dispatch(&dict, case);
        assert_json_close(&actual, &case.result);
    }
}

/// Maps the oracle op in args[0] to its Rust port. New golden cases extend
/// this match.
fn dispatch(dict: &Dictionary, case: &common::GoldenCase) -> Value {
    let args = case.args.as_array().expect("args is a JSON array");
    let op = args
        .first()
        .and_then(Value::as_str)
        .expect("args[0] names the oracle op");
    match op {
        "t" => {
            let key = args.get(1).and_then(Value::as_str).expect("t takes a key");
            // A null language is storage without uiLang_v1; an unknown code
            // would make the JS getLang fall back to English the same way.
            let lang = args
                .get(2)
                .and_then(Value::as_str)
                .and_then(Lang::from_code)
                .unwrap_or(Lang::En);
            Value::String(dict.t(key, lang).into_owned())
        }
        "baguettify" => Value::String(i18n::baguettify(
            args.get(1)
                .and_then(Value::as_str)
                .expect("baguettify takes a string"),
        )),
        // The count case records the real DICT size, so it compares against
        // the embedded catalog, not the extended one.
        "keyCount" => Value::from(i18n::key_count()),
        other => panic!("case {}: no Rust port dispatches {other}", case.id),
    }
}

#[test]
fn embedded_catalog_matches_the_recorded_dict_size() {
    // The DICT size recorded from ui/i18n.js must equal the key count of the
    // embedded export and of the parsed catalog; otherwise the export was
    // not regenerated after a dictionary change.
    let cases = load_golden("i18n");
    let case = cases
        .iter()
        .find(|c| c.id == "dict-key-count")
        .expect("the golden records the DICT size");
    let recorded = case
        .result
        .as_u64()
        .expect("the count case records a number");
    let asset: Value =
        serde_json::from_str(include_str!("../assets/i18n.json")).expect("assets/i18n.json parses");
    let exported = asset.as_object().expect("the export holds an object").len() as u64;
    assert_eq!(exported, recorded, "assets/i18n.json drifted from the DICT");
    assert_eq!(
        i18n::key_count() as u64,
        recorded,
        "catalog drifted from the DICT"
    );
}

#[test]
fn the_public_lookup_uses_the_embedded_catalog() {
    // The free function t() must serve exactly the embedded keys: the
    // synthetic oracle keys are not part of the export.
    assert_eq!(
        i18n::t("champions.customize", Lang::De),
        "Anpassen",
        "the embedded catalog serves the public lookup"
    );
    assert_eq!(i18n::t("oracle.onlyEn", Lang::En), "oracle.onlyEn");
}
