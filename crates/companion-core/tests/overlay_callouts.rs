//! The voice callouts on their own: the pure part of
//! `tests/golden/overlay_callouts.json` (recorded from ui/jungle-tracker.js,
//! tools/oracle/cases/overlay_callouts.mjs) replayed against
//! `overlay::callouts`, and the voice an utterance is spoken with. The
//! page part of the golden runs through the overlay's store in the overlay
//! crate.

mod common;

use companion_core::overlay::callouts::{
    app_locale, lang_tag, matching_voice, speech_text, Callouts, Outcome, Utterance, MAX_AGE_MS,
    VOLUME,
};
use companion_core::overlay::jungler::validate_snapshot;
use companion_core::overlay::jungler_page::{Source, Speech};
use serde_json::{json, Value};

fn pure_cases(kind: &str) -> Vec<(String, Vec<Value>, Value)> {
    common::load_golden("overlay_callouts")
        .into_iter()
        .filter(|case| case.args[0] == "pure" && case.args[2] == kind)
        .map(|case| {
            let args = case.args.as_array().expect("args")[3..].to_vec();
            (case.id, args, case.result)
        })
        .collect()
}

fn outcome_name(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::None => "none",
        Outcome::Duplicate => "duplicate",
        Outcome::Hydrated => "hydrated",
        Outcome::Silent => "silent",
        Outcome::Disabled => "disabled",
        Outcome::Stale => "stale",
        Outcome::Unavailable => "unavailable",
        Outcome::Spoken(_) => "spoken",
        Outcome::Error(_) => "error",
    }
}

/// `getState()` of the page; `spoken` counts the utterances the engine took.
fn state_json(callouts: &Callouts, spoken: u64) -> Value {
    let (status, error) = match callouts.state() {
        Speech::Ready => ("ready", Value::Null),
        Speech::Unavailable => ("unavailable", json!("speechSynthesis unavailable")),
        Speech::Failed(error) => ("error", json!(error)),
    };
    json!({ "status": status, "error": error, "spoken": spoken })
}

/// The page sets the text, the language and the error handler on an
/// utterance, nothing else: volume, rate and pitch keep their defaults.
fn assert_utterance(actual: &Utterance, recorded: &Value, place: &str) {
    assert_eq!(recorded["call"], "speak", "{place}");
    let recorded = &recorded["utterance"];
    assert_eq!(recorded["text"], actual.text, "{place}: text");
    assert_eq!(recorded["assigned"]["lang"], actual.lang, "{place}: lang");
    assert_eq!(
        recorded["order"],
        json!(["lang", "onerror"]),
        "{place}: the page sets nothing else"
    );
    assert_eq!(actual.volume, VOLUME, "{place}: volume");
}

#[test]
fn every_place_is_spoken_as_the_page_speaks_it() {
    let cases = pure_cases("speechText");
    assert_eq!(cases.len(), 6);
    for (id, args, result) in cases {
        let lang = args[0].as_str().expect("lang");
        let places = args[1].as_array().expect("places");
        assert_eq!(
            places.len(),
            63,
            "{id}: 61 places, an unknown one, an empty one"
        );
        for (place, text) in places.iter().zip(result.as_array().expect("texts")) {
            let place = place.as_str().expect("place");
            assert_eq!(
                speech_text(place, lang),
                text.as_str().expect("text"),
                "{id}: {place}"
            );
        }
    }
}

#[test]
fn the_tags_and_the_window_are_the_pages() {
    let (_, _, table) = pure_cases("table").remove(0);
    for code in ["en", "es", "fr"] {
        assert_eq!(table["langTags"][code], lang_tag(code), "{code}");
        let template = table["templates"][code].as_str().expect("template");
        assert_eq!(
            speech_text("Nowhere", code),
            template.replace("{location}", "Nowhere"),
            "{code}"
        );
    }
    for code in ["de", "ko", "xx", ""] {
        assert_eq!(lang_tag(code), "en-US", "{code} falls back to English");
    }
    assert_eq!(table["maxAgeMs"].as_f64(), Some(MAX_AGE_MS));
}

#[test]
fn consider_reproduces_the_js_golden() {
    let cases = pure_cases("consider");
    assert_eq!(cases.len(), 10);
    for (id, args, result) in cases {
        let engine = args[0].as_str().expect("engine");
        let steps = args[1].as_array().expect("steps");
        let records = result.as_array().expect("records");
        let mut callouts = Callouts::new(engine != "missing");
        let mut spoken = 0;
        assert_eq!(
            state_json(&callouts, spoken),
            records[0]["state"],
            "{id}: start"
        );
        for (index, (step, record)) in steps.iter().zip(&records[1..]).enumerate() {
            let place = format!("{id} step {index}");
            let mut said = Vec::new();
            let (result, notified) = if step.get("error").is_some() {
                let notified = callouts.engine_error(step["error"].as_str());
                (Value::Null, notified)
            } else {
                let snapshot = validate_snapshot(&step["snapshot"]);
                let source = match step["source"].as_str() {
                    None | Some("event") => Source::Event,
                    Some(_) => Source::Snapshot,
                };
                let outcome = callouts.consider(
                    snapshot.as_ref(),
                    source,
                    step["allowed"].as_bool().unwrap_or(true),
                    step["lang"].as_str().unwrap_or("en"),
                    step["now"].as_f64().expect("now"),
                    |utterance| {
                        said.push(utterance.clone());
                        if engine == "throws" {
                            Err("no voice".to_owned())
                        } else {
                            Ok(())
                        }
                    },
                );
                let notified = outcome.notifies();
                if matches!(outcome, Outcome::Spoken(_)) {
                    spoken += 1;
                }
                (json!(outcome_name(&outcome)), notified)
            };
            assert_eq!(result, record["result"], "{place}: result");
            assert_eq!(
                json!(u32::from(notified)),
                record["notified"],
                "{place}: notified"
            );
            let calls = record["calls"].as_array().expect("calls");
            assert_eq!(said.len(), calls.len(), "{place}: engine calls {calls:?}");
            for (utterance, call) in said.iter().zip(calls) {
                assert_utterance(utterance, call, &place);
            }
            assert_eq!(
                state_json(&callouts, spoken),
                record["state"],
                "{place}: state"
            );
        }
    }
}

#[test]
fn a_sighting_exactly_ten_seconds_old_is_spoken_and_one_a_millisecond_older_is_not() {
    let snapshot = |stamp: f64| {
        json!({
            "sessionKey": "g1",
            "config": { "enabled": true, "calloutsEnabled": true },
            "sighting": { "timestamp": stamp, "reason": "appeared", "location": "Dragon Pit" },
        })
    };
    let mut callouts = Callouts::new(true);
    let at = 1_800_000_000_000.0;
    let fresh = callouts.consider(
        Some(&snapshot(1_800_000_000.0)),
        Source::Event,
        true,
        "en",
        at + MAX_AGE_MS,
        |_| Ok(()),
    );
    assert!(matches!(fresh, Outcome::Spoken(_)), "{fresh:?}");
    let stale = callouts.consider(
        Some(&snapshot(1_800_000_001.0)),
        Source::Event,
        true,
        "en",
        at + 1000.0 + MAX_AGE_MS + 1.0,
        |_| Ok(()),
    );
    assert_eq!(stale, Outcome::Stale);
}

// The voice: the utterance's exact tag, else the first voice of its
// language, else the user's UI language by the same rule, else the first.

#[test]
fn the_voice_of_the_utterances_language_and_region_wins() {
    let voices = ["de-DE", "en-GB", "en-US", "es-ES"];
    assert_eq!(matching_voice("en-US", "de-DE", &voices), Some(2));
    assert_eq!(matching_voice("es-ES", "en-US", &voices), Some(3));
}

#[test]
fn another_region_of_the_language_beats_the_ui_language() {
    let voices = ["de-DE", "en-GB", "fr-CA"];
    assert_eq!(matching_voice("en-US", "de-DE", &voices), Some(1));
    assert_eq!(matching_voice("fr-FR", "en-GB", &voices), Some(2));
}

#[test]
fn the_first_voice_of_the_language_wins_with_or_without_a_region() {
    assert_eq!(matching_voice("en-US", "", &["en-GB", "en"]), Some(0));
    assert_eq!(matching_voice("en-US", "", &["en", "en-GB"]), Some(0));
}

#[test]
fn without_a_voice_of_the_language_the_ui_language_decides() {
    let voices = ["ko-KR", "de-DE", "ja-JP"];
    assert_eq!(matching_voice("fr-FR", "de-AT", &voices), Some(1));
    assert_eq!(matching_voice("fr-FR", "ja-JP", &voices), Some(2));
}

#[test]
fn with_nothing_to_match_the_first_voice_speaks_and_without_voices_none() {
    assert_eq!(
        matching_voice("fr-FR", "pt-BR", &["ko-KR", "de-DE"]),
        Some(0)
    );
    assert_eq!(matching_voice("fr-FR", "", &[]), None);
    assert_eq!(matching_voice("not a tag", "", &["de-DE"]), Some(0));
}

#[test]
fn the_first_of_equal_voices_wins_and_tags_compare_without_case_or_script() {
    let voices = ["EN_us", "en-US", "zh-Hans-CN", "zh-CN"];
    assert_eq!(matching_voice("en-US", "", &voices), Some(0));
    assert_eq!(matching_voice("zh-CN", "", &voices), Some(2));
    assert_eq!(matching_voice("en", "", &["en-GB", "en-US"]), Some(0));
}

// The UI language: the name Windows looked up, as it is.

#[test]
fn the_ui_language_is_the_looked_up_name_trimmed() {
    assert_eq!(app_locale(Some("de-DE")), "de-DE");
    assert_eq!(app_locale(Some("fr")), "fr");
    assert_eq!(app_locale(Some(" es-MX ")), "es-MX");
    assert_eq!(app_locale(Some("es-AR")), "es-AR");
    assert_eq!(app_locale(Some("en-AU")), "en-AU");
}

#[test]
fn a_failed_lookup_falls_back_to_en_us() {
    assert_eq!(app_locale(None), "en-US");
    assert_eq!(app_locale(Some("")), "en-US");
    assert_eq!(app_locale(Some("1234")), "en-US");
}

#[test]
fn without_a_voice_of_the_utterances_language_the_user_ui_language_picks_among_the_others() {
    // A French callout, no French voice: the German UI language decides.
    let voices = ["ko-KR", "de-DE"];
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("de-DE")), &voices),
        Some(1)
    );
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("de")), &voices),
        Some(1)
    );
    // Korean UI: the Korean voice.
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("ko-KR")), &voices),
        Some(0)
    );
}

#[test]
fn an_unavailable_lookup_picks_with_en_us_and_not_with_nothing() {
    // No French voice; the fallback en-US prefers the English one over the
    // first enumerated.
    let voices = ["de-DE", "en-GB", "en-US"];
    assert_eq!(matching_voice("fr-FR", &app_locale(None), &voices), Some(2));
    assert_eq!(
        matching_voice("fr-FR", "", &voices),
        Some(0),
        "without any UI language the first voice speaks"
    );
}

#[test]
fn a_regional_ui_language_picks_its_own_region_then_the_first_of_its_language() {
    // A French callout without a French voice on an Australian system.
    let voices = ["en-GB", "en-AU"];
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("en-AU")), &voices),
        Some(1)
    );
    // Argentine system, no es-AR voice: the first Spanish one.
    let voices = ["es-ES", "es-MX"];
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("es-AR")), &voices),
        Some(0)
    );
    // Dari (prs-AF) has no voice of its language: the first voice.
    let voices = ["fa-IR", "en-US"];
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("prs-AF")), &voices),
        Some(0)
    );
}

#[test]
fn the_voice_rule_is_exact_tag_then_base_language_then_the_fallback() {
    // The exact tag wins even after a voice of the same language.
    let voices = ["en-GB", "en-AU", "en-US"];
    assert_eq!(matching_voice("en-US", "en-AU", &voices), Some(2));
    // Without it, the first voice of the same base language, whatever its
    // region and whatever the UI language.
    let voices = ["de-DE", "en-AU", "en", "en-GB"];
    assert_eq!(matching_voice("en-US", "en-GB", &voices), Some(1));
    // Nothing of the utterance's language: the old fallback, the UI
    // language by the same rule, then the first voice, none without voices.
    let voices = ["ko-KR", "es-ES", "es-AR"];
    assert_eq!(matching_voice("fr-FR", "es-AR", &voices), Some(2));
    assert_eq!(matching_voice("fr-FR", "es-MX", &voices), Some(1));
    assert_eq!(matching_voice("fr-FR", &app_locale(None), &voices), Some(0));
    assert_eq!(matching_voice("fr-FR", "en-US", &[]), None);
}
