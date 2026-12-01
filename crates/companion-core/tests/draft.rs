//! Golden test for the `draft` module: every case in `tests/golden/draft.json`
//! (recorded from ui/shared.js and ui/live-matchup.js by
//! `node tools/oracle/run.mjs`) must be reproduced by the Rust port. The file
//! holds the 60 cases of ui/tests/draft-intel.test.mjs, level-plan.test.mjs
//! and live-matchup.test.mjs plus extras for the paths those tests skip.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::draft;
use companion_core::draft::live_matchup::{self, LaneKind, LiveMatch, Slot};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Golden equality with the case id in the message, so a red run names its
/// offender; the numeric tolerance stays with `assert_json_close`.
fn assert_case(case_id: &str, actual: &Value, expected: &Value) {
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

fn to_json<T: serde::Serialize>(value: T) -> Value {
    serde_json::to_value(value).expect("serialisable result")
}

/// A string argument; JSON null stands for the JS `null`/`undefined` the
/// ported tests passed, which every position and role parameter reads as "".
fn str_arg(value: &Value) -> &str {
    match value {
        Value::Null => "",
        other => other.as_str().expect("string or null argument"),
    }
}

/// JS `Number(value)` for the advantage arguments of generateLevelPlan, whose
/// cases pass numbers, numeric strings and null.
fn number_arg(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Number(n) => n.as_f64().expect("finite number"),
        Value::String(s) => s.parse().unwrap_or(f64::NAN),
        other => panic!("unexpected advantage argument {other}"),
    }
}

/// The resolver the oracle bridge builds: a hasOwnProperty lookup over the
/// recorded name -> id map.
fn resolver(ids: &Value) -> impl Fn(&str) -> Option<i64> + '_ {
    move |name| ids.get(name).and_then(Value::as_i64)
}

/// Rebuilds the `{ ownId, hasLane, allies, opponents }` object the key cases
/// feed to LiveMatchup.key. The JS key ignores roles, so they stay empty.
fn match_from_json(value: &Value) -> LiveMatch {
    let slots = |key: &str| -> Vec<Slot> {
        value[key]
            .as_array()
            .expect("slot list")
            .iter()
            .map(|slot| Slot {
                id: slot["id"].as_i64().expect("slot id"),
                role: String::new(),
            })
            .collect()
    };
    LiveMatch {
        own_id: value["ownId"].as_i64().expect("ownId"),
        role: String::new(),
        kind: if value["hasLane"].as_bool().expect("hasLane") {
            LaneKind::SoloLane
        } else {
            LaneKind::NoLane
        },
        allies: slots("allies"),
        opponents: slots("opponents"),
    }
}

fn dispatch(function: &str, args: &[Value], case_id: &str) -> Value {
    match function {
        "LolData.deriveBotDuo" => to_json(draft::derive_bot_duo(&args[0])),
        "LolData.scopeMatchups" => to_json(draft::scope_matchups(&args[0], str_arg(&args[1]))),
        "LolData.matchupWinRates" => to_json(draft::matchup_win_rates(&args[0], str_arg(&args[1]))),
        "LolData.laneOpponents" => to_json(draft::lane_opponents(str_arg(&args[0]), &args[1])),
        "LolData.draftTraitRows" => to_json(draft::draft_trait_rows(&args[0])),
        "LolData.draftTraitCompare" => to_json(draft::draft_trait_compare(&args[0], &args[1])),
        "LolData.draftTeamKnown" => to_json(draft::draft_team_known(&args[0])),
        "LolData.draftTeamUnknown" => to_json(draft::draft_team_unknown(&args[0])),
        "LolData.matchupVerdictClass" => {
            Value::String(draft::matchup_verdict_class(args[0].as_str()).to_owned())
        }
        "LolData.normalizeDraftIntel" => to_json(draft::normalize_draft_intel(&args[0])),
        "LolData.trinketAdvice" => to_json(draft::trinket_advice(str_arg(&args[0]), &args[1])),
        "LolData.wardTips" => to_json(draft::ward_tips(str_arg(&args[0]), &args[1])),
        "LolData.generateLevelPlan" => to_json(draft::generate_level_plan(
            &args[0],
            number_arg(&args[1]),
            number_arg(&args[2]),
        )),
        "LolData.aggregateMatchupAdv" => to_json(draft::aggregate_matchup_adv(&args[0])),
        "LolData.gamePrediction" => to_json(draft::game_prediction(&args[0], &args[1])),
        "Date.__liveMatchupResolve" => {
            to_json(live_matchup::resolve(&args[0], &resolver(&args[1])))
        }
        "LiveMatchup.key" => match args[0] {
            Value::Null => to_json(live_matchup::key(None)),
            _ => to_json(live_matchup::key(Some(&match_from_json(&args[0])))),
        },
        other => panic!("case {case_id}: no Rust port dispatches {other}"),
    }
}

#[test]
fn draft_reproduces_the_js_golden() {
    let cases = load_golden("draft");
    assert!(
        cases.len() >= 170,
        "at least 170 draft cases, has {}",
        cases.len()
    );
    for case in &cases {
        let args = case.args.as_array().expect("args is a JSON array");
        let actual = dispatch(&case.function, args, &case.id);
        assert_case(&case.id, &actual, &case.result);
    }
}

/// The three JS test files hold 36 + 13 + 11 cases; the golden file must keep
/// at least one case per test (ids carry the 1-based test position).
#[test]
fn every_ported_js_test_has_a_golden_case() {
    let cases = load_golden("draft");
    for (prefix, count) in [
        ("draft-intel", 36),
        ("level-plan", 13),
        ("live-matchup", 11),
    ] {
        for n in 1..=count {
            let stem = format!("{prefix}-{n:02}");
            // "-07", "-07a" (one test, several inputs) or "-31-MID-tips".
            let found = cases.iter().any(|c| {
                c.id.strip_prefix(&stem).is_some_and(|rest| {
                    rest.is_empty()
                        || rest.starts_with('-')
                        || (rest.len() == 1 && rest.as_bytes()[0].is_ascii_lowercase())
                })
            });
            assert!(found, "no golden case for {stem}");
        }
    }
}

/// The case ids are unique, so a red run names exactly one offender.
#[test]
fn golden_case_ids_are_unique() {
    let cases = load_golden("draft");
    let mut seen = BTreeMap::new();
    for case in &cases {
        assert!(
            seen.insert(case.id.clone(), ()).is_none(),
            "duplicate id {}",
            case.id
        );
    }
}

/// Texts stay i18n keys: no returned string is a finished sentence.
#[test]
fn advice_results_are_keys_not_sentences() {
    let advice = draft::trinket_advice("middle", &json!({ "burst": 2 })).expect("advice");
    assert!(advice.reason_key.starts_with("draft.trinket.reason."));
    for tip in draft::ward_tips("top", &json!({ "engage": 2 })) {
        assert!(tip.starts_with("draft.ward."));
    }
    let prediction = draft::game_prediction(
        &json!({ "known": 5, "engage": 3 }),
        &json!({ "known": 5, "scaling": 4 }),
    )
    .expect("prediction");
    assert!(prediction.tip_key.starts_with("draft.pred.tip."));
}
