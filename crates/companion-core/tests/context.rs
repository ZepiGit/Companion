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
/// keeps the fixture itself the two-sided admission contract. The fixture's
/// only copy lives next to this file since the cutover (1474460); the JS
/// counterpart is gone with `ui/`, the golden keeps it pinned.
#[test]
fn frontend_backend_share_mode_cases() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/mode-context.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let actual = serde_json::to_value(context::normalize_context(&case["input"])).unwrap();
        for (key, expected) in case["expected"].as_object().unwrap() {
            assert_eq!(&actual[key], expected, "{} field {key}", case["input"]);
        }
    }
}

/// The queue-less Rift admission normalises the game name like the JS does
/// (`gameMode.trim().toUpperCase()`, ui/shared.js:36): a case- or
/// whitespace-variant "classic" on map 11 must still admit RIFT.
#[test]
fn a_queue_less_classic_admits_rift_regardless_of_case_and_whitespace() {
    for raw in ["CLASSIC", "classic", " classic ", "Classic"] {
        let input = serde_json::json!({ "queueId": null, "gameMode": raw, "mapId": 11 });
        let context = context::normalize_context(&input);
        assert_eq!(
            context.mode, "RIFT",
            "gameMode {raw:?} lost its Rift admission"
        );
    }
    // The map gate still holds: without map 11 the same name stays unknown.
    let input = serde_json::json!({ "queueId": null, "gameMode": "classic", "mapId": 12 });
    assert_eq!(context::normalize_context(&input).mode, "UNKNOWN");
}

/// The Practice Tool reports `PRACTICETOOL` on map 11 without a queue id (as
/// observed in the live client). It is a Summoner's Rift game, so it admits
/// RIFT and keeps the Rift-only position; the queue and map gates still hold.
#[test]
fn a_queue_less_practice_tool_on_the_rift_admits_rift() {
    for raw in ["PRACTICETOOL", "practicetool", " PracticeTool "] {
        let input = serde_json::json!({
            "queueId": null, "gameMode": raw, "mapId": 11, "position": "bottom"
        });
        let context = context::normalize_context(&input);
        assert_eq!(context.mode, "RIFT", "gameMode {raw:?} not admitted");
        assert_eq!(context.role, Some("ADC"));
        assert!(context.runes_applicable);
    }
    for input in [
        serde_json::json!({ "queueId": null, "gameMode": "PRACTICETOOL", "mapId": 12 }),
        serde_json::json!({ "queueId": null, "gameMode": "PRACTICETOOL", "mapId": null }),
        serde_json::json!({ "queueId": 99999, "gameMode": "PRACTICETOOL", "mapId": 11 }),
    ] {
        assert_eq!(
            context::normalize_context(&input).mode,
            "UNKNOWN",
            "{input}"
        );
    }
}

/// JS numbers are doubles: `Number.isInteger(420.0)` is true, so a
/// float-backed queue id must normalise like the integer one.
#[test]
fn a_float_backed_queue_id_counts_as_an_integer() {
    let input = serde_json::json!({ "queueId": 420.0, "gameMode": "CLASSIC", "mapId": 11.0 });
    let context = context::normalize_context(&input);
    assert_eq!(context.mode, "RIFT");
    assert_eq!(context.queue_id, Some(420));
    assert_eq!(context.map_id, Some(11));
}
