//! Golden test for the timeline model: every case in
//! `tests/golden/overlay_timeline.json` (recorded by running the real
//! `renderTimers` of ui/overlay.js with the real `timerRowsData` of
//! ui/minimap-timers.js and `InhibitorTimers.model`, see
//! `tools/oracle/cases/overlay_timeline.mjs`) must be reproduced by
//! `companion_core::overlay::timeline`.
//!
//! The two group decisions are inputs of the model and given by the case; the
//! decisions themselves belong to the shell and are checked against
//! `overlay_timeline_gates.json` in the overlay crate.

mod common;

use common::{assert_json_close, load_golden, prefs_of, GoldenCase};
use companion_core::i18n::ui_lang;
use companion_core::overlay::timeline::{
    build, clock_ran_backwards, Timeline, TimelineInput, Tone,
};
use companion_core::prefs::PrefStore;
use serde_json::{json, Value};

/// What the fake `#timers` of the oracle holds, from the Rust model.
fn project(timeline: &Timeline) -> Value {
    let Some(axis) = &timeline.axis else {
        return json!({ "hidden": true });
    };
    let quiets: Vec<Value> = axis
        .quiets
        .iter()
        .map(|quiet| {
            json!({ "y": quiet.y, "markY": quiet.y, "markCls": Tone::Plain.class(), "text": quiet.text })
        })
        .collect();
    let events: Vec<Value> = axis
        .events
        .iter()
        .map(|row| {
            json!({
                "cls": row.tone.class(),
                "markCls": row.tone.class(),
                "y": row.y,
                "height": row.height,
                "markY": row.mark_y,
                "lbl": row.label,
                "val": row.value,
            })
        })
        .collect();
    json!({
        "hidden": false,
        "height": axis.height,
        "grid": axis.grid,
        "nowLabel": axis.now_label,
        "quiets": quiets,
        "events": events,
    })
}

fn run(case: &GoldenCase) -> Value {
    assert_eq!(case.function, "Date.__timelineOracle", "case {}", case.id);
    let spec = &case.args[0];
    let lives = spec["lives"].as_array().expect("lives");
    // The `live` listener decides the clock direction at each event; the last
    // payload is the one the axis is built from.
    let mut previous: Option<&Value> = None;
    let mut clock_backwards = false;
    for live in lives {
        clock_backwards = clock_ran_backwards(previous, Some(live));
        previous = Some(live);
    }
    let prefs = prefs_of(spec);
    let timeline = build(&TimelineInput {
        live: lives.last(),
        timers_open: spec["timers"].as_bool().expect("timers decision"),
        inhibitors_open: spec["inhibitors"].as_bool().expect("inhibitors decision"),
        clock_backwards,
        lang: ui_lang(&prefs),
        view_height: spec["innerHeight"].as_f64().unwrap_or(1080.0),
    });
    project(&timeline)
}

#[test]
fn the_timeline_model_reproduces_the_js_golden() {
    let cases = load_golden("overlay_timeline");
    assert!(
        cases.len() >= 120,
        "the golden file records at least 120 cases, has {}",
        cases.len()
    );
    // Every divergence is named, not just the first.
    let diverging: Vec<&str> = cases
        .iter()
        .filter(|case| {
            let actual = run(case);
            std::panic::catch_unwind(|| assert_json_close(&actual, &case.result)).is_err()
        })
        .map(|case| case.id.as_str())
        .collect();
    assert!(
        diverging.is_empty(),
        "cases diverge from the golden: {diverging:?}"
    );
}

/// Cases the port must keep; a dropped case fails here instead of silently
/// shrinking the golden file.
const REQUIRED_CASES: [&str; 14] = [
    "dragon-quiet",
    "dragon-soon",
    "dragon-exactly-30-s-is-an-event",
    "inhibitors-sr",
    "inhibitor-expires-at-300-s",
    "inhibitor-one-second-before-expiry",
    "inhibitors-aram-mid-only",
    "death-ally",
    "death-enemy",
    "death-with-objective-and-inhibitor",
    "group-timers-only",
    "group-inhibitors-only",
    "gate-clock-runs-backwards",
    "height-720",
];

#[test]
fn the_golden_file_keeps_the_named_cases() {
    let cases = load_golden("overlay_timeline");
    for id in REQUIRED_CASES {
        assert!(
            cases.iter().any(|case| case.id == id),
            "golden file is missing {id}"
        );
    }
}

#[test]
fn the_objective_labels_follow_the_ui_language() {
    // A drake at 6:40 and a baron at 8:20 of a game at 10:00: both stay quiet
    // markers, the dragon with 1:40 left and the baron with 4:20.
    let live = json!({
        "inGame": true, "gameMode": "CLASSIC", "gameTime": 600, "team": "ORDER",
        "events": [
            { "id": 1, "name": "DragonKill", "time": 400, "dragon": "Fire", "killerTeam": "ORDER" },
            { "id": 2, "name": "BaronKill", "time": 500 },
        ],
    });
    let quiets = |code: &str| {
        let prefs = PrefStore::with_snapshot("overlay", [("uiLang_v1", code)]);
        let timeline = build(&TimelineInput {
            live: Some(&live),
            timers_open: true,
            inhibitors_open: false,
            clock_backwards: false,
            lang: ui_lang(&prefs),
            view_height: 1080.0,
        });
        let axis = timeline.axis.expect("the axis is shown");
        axis.quiets
            .into_iter()
            .map(|quiet| quiet.text)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        quiets("en"),
        ["1:40 DRAGON", "4:20 BARON"].map(str::to_owned)
    );
    assert_eq!(
        quiets("de"),
        ["1:40 DRACHE", "4:20 BARON"].map(str::to_owned)
    );
    assert_eq!(
        quiets("es"),
        ["1:40 DRAGÓN", "4:20 BARÓN"].map(str::to_owned)
    );
    assert_eq!(
        quiets("ko"),
        ["1:40 드래곤", "4:20 바론"].map(str::to_owned)
    );
}

#[test]
fn a_missing_payload_has_no_timeline() {
    let timeline = build(&TimelineInput {
        live: None,
        timers_open: true,
        inhibitors_open: true,
        clock_backwards: false,
        lang: ui_lang(&PrefStore::new("overlay")),
        view_height: 1080.0,
    });
    assert_eq!(timeline, Timeline { axis: None });
}

#[test]
fn the_clock_check_reads_the_two_payloads_like_the_listener() {
    let at = |session: Value, time: Value| json!({ "sessionKey": session, "gameTime": time });
    let backwards = |a: &Value, b: &Value| clock_ran_backwards(Some(a), Some(b));
    assert!(backwards(
        &at(json!("s"), json!(900)),
        &at(json!("s"), json!(899))
    ));
    assert!(!backwards(
        &at(json!("s"), json!(900)),
        &at(json!("s"), json!(900))
    ));
    assert!(!backwards(
        &at(json!("s"), json!(900)),
        &at(json!("t"), json!(10))
    ));
    assert!(!backwards(
        &at(json!("s"), json!("900")),
        &at(json!("s"), json!(10))
    ));
    assert!(!clock_ran_backwards(None, Some(&at(json!("s"), json!(10)))));
    assert!(!clock_ran_backwards(
        Some(&Value::Null),
        Some(&at(json!("s"), json!(10)))
    ));
}
