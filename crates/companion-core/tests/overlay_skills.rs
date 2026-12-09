//! Golden test for the skill order model: every case in
//! `tests/golden/overlay_skills.json` (recorded by running the real
//! `renderSkills` of ui/overlay.js with the readers of ui/shared.js and
//! ui/i18n.js, see `tools/oracle/cases/overlay_skills.mjs`) must be
//! reproduced by `companion_core::overlay::skills`, except for the intentional
//! differences named by `deviation` below.
//!
//! The champion table of a case reaches the model through
//! `ChampionTable::from_meta`, the same constructor the overlay process uses
//! for the host's `get_static_meta` reply.

mod common;

use common::{assert_json_close, load_golden, prefs_of, GoldenCase};
use companion_core::overlay::skills::{ChampionTable, Line, SkillsModel, View};
use serde_json::{json, Value};

/// The `get_static_meta` reply for `LolData.champs`; `None` while the JS has no
/// champion table.
fn champions_of(spec: &Value) -> Option<ChampionTable> {
    let champs = spec["champs"].as_object()?;
    let meta = json!({ "champions": champs });
    Some(ChampionTable::from_meta(&meta).expect("the reply has a champion object"))
}

/// What the fake `#skills` box of the oracle holds, from the Rust model.
fn panel_json(model: &SkillsModel) -> Value {
    match &model.view {
        View::Hidden => json!({
            "hidden": true, "title": null, "keys": [], "line": null, "bold": null
        }),
        View::Shown(skills) => {
            let keys: Vec<Value> = skills
                .keys
                .iter()
                .map(|key| json!({ "key": key.key.to_string(), "next": key.next, "max": key.max }))
                .collect();
            let (line, bold) = match &skills.line {
                Line::Maxed(text) => (text.clone(), Value::Null),
                Line::Next { label, key } => (format!("{label}{key}"), json!(key.to_string())),
            };
            json!({
                "hidden": false, "title": skills.title, "keys": keys, "line": line, "bold": bold
            })
        }
    }
}

fn run(case: &GoldenCase) -> Value {
    assert_eq!(case.function, "Date.__skillsOracle", "case {}", case.id);
    let spec = &case.args[0];
    let mut prefs = prefs_of(spec);
    // The JS redraws on every tick; the model is stateless, so only the store
    // after the last change and the last tick matter.
    let steps = spec["steps"].as_array().expect("steps");
    for step in steps {
        for (key, value) in step["store"].as_object().into_iter().flatten() {
            match value.as_str() {
                Some(value) => prefs.set_item(key, value),
                None => prefs.remove_item(key),
            };
        }
    }
    let live = steps.last().map(|step| &step["live"]);
    panel_json(&SkillsModel::build(
        live,
        champions_of(spec).as_ref(),
        &prefs,
    ))
}

/// The cases where the JS draws something its own comments call wrong. The
/// Rust model does not copy them; the expected value here is what it shows
/// instead, and the golden file keeps what the JS does.
fn deviation(id: &str, cases: &[GoldenCase]) -> Option<Value> {
    let result_of = |wanted: &str| {
        cases
            .iter()
            .find(|case| case.id == wanted)
            .map(|case| case.result.clone())
            .unwrap_or_else(|| panic!("golden file is missing {wanted}"))
    };
    match id {
        // An empty or multi-letter entry passes `"QWER".includes(next)`, so
        // the JS draws "Next: " with nothing behind it where its comment says
        // the panel hides on a gap.
        "gap-hides-the-panel" | "entry-with-two-letters" => Some(result_of("not-in-game")),
        // The signature that decides whether the box is rebuilt leaves the
        // language out and `onI18nApply` does not redraw this panel, so the
        // JS keeps the old language until the next level-up.
        "stale-language-after-the-switch" => Some(result_of("language-de-next")),
        // Per-key ranks name the earliest missing entry, including deviating builds.
        "q-maxed-mid-game" | "one-point-left" => next_deviation(result_of(id), 'R'),
        "w-and-e-maxed" | "r-maxed-at-three" | "short-order-is-maxed-at-its-length" => {
            next_deviation(result_of(id), 'Q')
        }
        "all-points-spent-below-the-caps" => next_deviation(result_of(id), 'E'),
        "gap-trailing-empties-after-the-last-point" => Some(result_of("not-in-game")),
        _ => None,
    }
}

fn next_deviation(mut expected: Value, next: char) -> Option<Value> {
    let letter = next.to_string();
    for key in expected["keys"].as_array_mut().expect("shown keys") {
        key["next"] = json!(key["key"] == letter);
    }
    expected["line"] = json!(format!("Next: {letter}"));
    expected["bold"] = json!(letter);
    Some(expected)
}

#[test]
fn the_skills_model_reproduces_the_js_golden() {
    let cases = load_golden("overlay_skills");
    assert!(
        cases.len() >= 100,
        "the golden file records at least 100 cases, has {}",
        cases.len()
    );
    // Every divergence is named, not just the first.
    let diverging: Vec<&str> = cases
        .iter()
        .filter(|case| {
            let actual = run(case);
            let expected = deviation(&case.id, &cases).unwrap_or_else(|| case.result.clone());
            std::panic::catch_unwind(|| assert_json_close(&actual, &expected)).is_err()
        })
        .map(|case| case.id.as_str())
        .collect();
    assert!(
        diverging.is_empty(),
        "cases diverge from the golden: {diverging:?}"
    );
}

#[test]
fn a_deviation_names_a_case_where_the_js_really_differs() {
    // A deviation that equals the JS result is no deviation: it would hide a
    // case the model could simply reproduce.
    let cases = load_golden("overlay_skills");
    for id in [
        "gap-hides-the-panel",
        "entry-with-two-letters",
        "stale-language-after-the-switch",
        "q-maxed-mid-game",
        "one-point-left",
        "w-and-e-maxed",
        "r-maxed-at-three",
        "short-order-is-maxed-at-its-length",
        "all-points-spent-below-the-caps",
        "gap-trailing-empties-after-the-last-point",
    ] {
        let case = cases
            .iter()
            .find(|case| case.id == id)
            .unwrap_or_else(|| panic!("golden file is missing {id}"));
        let expected = deviation(id, &cases).expect("a named deviation");
        assert_ne!(case.result, expected, "{id} no longer differs from the JS");
    }
}

/// Cases the port must keep; a dropped case fails here instead of silently
/// shrinking the golden file.
const REQUIRED_CASES: [&str; 14] = [
    "level-one-takes-q",
    "preview-ingame-early",
    "every-skill-maxed",
    "q-maxed-mid-game",
    "short-order-is-maxed-at-its-length",
    "not-in-game",
    "no-saved-order",
    "order-of-another-champion",
    "mode-variant-saved-only",
    "saved-variant-key-absent",
    "champion-wukong-by-name",
    "later-champion-wins-a-shared-name",
    "language-de-next",
    "language-regional-code-is-english",
];

#[test]
fn the_golden_file_keeps_the_named_cases() {
    let cases = load_golden("overlay_skills");
    for id in REQUIRED_CASES {
        assert!(
            cases.iter().any(|case| case.id == id),
            "golden file is missing {id}"
        );
    }
}
