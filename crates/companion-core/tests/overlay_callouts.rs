//! The voice callouts on their own: the pure part of
//! `tests/golden/overlay_callouts.json` (recorded from ui/jungle-tracker.js,
//! tools/oracle/cases/overlay_callouts.mjs) replayed against
//! `overlay::callouts`, and the voice the WebView picks for an utterance. The
//! page part of the golden runs through the overlay's store in the overlay
//! crate.

use std::path::PathBuf;

use companion_core::overlay::callouts::{
    app_locale, lang_tag, matching_voice, speech_text, Callouts, Outcome, Utterance,
    FALLBACK_APP_LOCALE, MAX_AGE_MS, VOLUME,
};
use companion_core::overlay::jungler::validate_snapshot;
use companion_core::overlay::jungler_page::{Source, Speech};
use serde_json::{json, Value};

fn golden() -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/overlay_callouts.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("golden file")).expect("JSON");
    assert_eq!(golden["module"], "overlay_callouts");
    golden["cases"].as_array().expect("cases").clone()
}

fn pure_cases(kind: &str) -> Vec<(String, Vec<Value>, Value)> {
    golden()
        .into_iter()
        .filter(|case| case["args"][0] == "pure" && case["args"][2] == kind)
        .map(|case| {
            let args = case["args"].as_array().expect("args")[3..].to_vec();
            (
                case["id"].as_str().expect("id").to_owned(),
                args,
                case["result"].clone(),
            )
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

/// `getState()` of the page.
fn state_json(callouts: &Callouts) -> Value {
    let (status, error) = match callouts.state() {
        Speech::Ready => ("ready", Value::Null),
        Speech::Unavailable => ("unavailable", json!("speechSynthesis unavailable")),
        Speech::Failed(error) => ("error", json!(error)),
    };
    json!({ "status": status, "error": error, "spoken": callouts.spoken() })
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
        assert_eq!(state_json(&callouts), records[0]["state"], "{id}: start");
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
            assert_eq!(state_json(&callouts), record["state"], "{place}: state");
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

// The voice: Chromium's GetMatchingVoice, which picked the WebView's voice
// for the page's `lang`.

#[test]
fn the_voice_of_the_utterances_language_and_region_wins() {
    let voices = ["de-DE", "en-GB", "en-US", "es-ES"];
    assert_eq!(matching_voice("en-US", "de-DE", &voices), Some(2));
    assert_eq!(matching_voice("es-ES", "en-US", &voices), Some(3));
}

#[test]
fn another_region_of_the_language_beats_the_application_language() {
    let voices = ["de-DE", "en-GB", "fr-CA"];
    assert_eq!(matching_voice("en-US", "de-DE", &voices), Some(1));
    assert_eq!(matching_voice("fr-FR", "en-GB", &voices), Some(2));
}

#[test]
fn a_voice_without_a_region_beats_one_of_another_region() {
    let voices = ["en-GB", "en"];
    assert_eq!(matching_voice("en-US", "", &voices), Some(1));
}

#[test]
fn without_a_voice_of_the_language_the_application_language_decides() {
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

// The application locale: what the shell handed WebView2 as its language.

#[test]
fn the_application_locale_is_the_user_default_ui_language() {
    // Resolved to the locale the WebView ships, as Chromium does.
    assert_eq!(app_locale(Some("de-DE")), "de");
    assert_eq!(app_locale(Some("fr")), "fr");
    assert_eq!(app_locale(Some(" es-MX ")), "es-MX");
    assert_eq!(app_locale(Some("es-AR")), "es-MX");
    // Canonicalized first: Dari is the Persian of Afghanistan.
    assert_eq!(app_locale(Some("prs-AF")), "fa");
    assert_eq!(app_locale(Some("en-AU")), "en-GB");
}

#[test]
fn a_failed_lookup_falls_back_to_chromiums_en_us() {
    assert_eq!(FALLBACK_APP_LOCALE, "en-US");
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
fn an_unavailable_lookup_scores_with_en_us_and_not_with_nothing() {
    // No French voice; the fallback en-US prefers the English one over the
    // first enumerated.
    let voices = ["de-DE", "en-GB", "en-US"];
    assert_eq!(matching_voice("fr-FR", &app_locale(None), &voices), Some(2));
    assert_eq!(
        matching_voice("fr-FR", "", &voices),
        Some(0),
        "without any locale the first voice speaks"
    );
    // Two equal voices for the utterance: the fallback decides between regions.
    let english = ["en-GB", "en-US"];
    assert_eq!(matching_voice("en", &app_locale(None), &english), Some(1));
}

#[test]
fn a_french_callout_without_a_french_voice_on_an_australian_system_takes_the_british_voice() {
    // Chromium resolves the UI language en-AU to the shipped en-GB, which
    // then outscores the Australian voice.
    let voices = ["en-AU", "en-GB"];
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("en-AU")), &voices),
        Some(1)
    );
    assert_eq!(
        matching_voice("fr-FR", "en-AU", &voices),
        Some(0),
        "the raw name would pick en-AU"
    );
}

#[test]
fn a_french_callout_without_a_french_voice_on_a_dari_system_takes_the_persian_voice() {
    // Windows names the UI language prs-AF; Chromium canonicalizes it to
    // fa-AF and resolves it to the shipped fa, which outscores en-US.
    let voices = ["fa-IR", "en-US"];
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("prs-AF")), &voices),
        Some(0)
    );
    assert_eq!(
        matching_voice("fr-FR", "en-US", &voices),
        Some(1),
        "an unresolved name would leave en-US"
    );
}

#[test]
fn a_french_callout_without_a_french_voice_on_an_argentine_system_takes_the_mexican_voice() {
    // Edge ships es-MX, which es-AR resolves to; Chromium's own es-419 would
    // score both Spanish voices alike and leave the first.
    let voices = ["es-ES", "es-MX"];
    assert_eq!(
        matching_voice("fr-FR", &app_locale(Some("es-AR")), &voices),
        Some(1)
    );
    assert_eq!(matching_voice("fr-FR", "es-419", &voices), Some(0));
}
