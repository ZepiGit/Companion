//! SSR oracle for the trends view of the champion page. The ids, classes,
//! roles and aria attributes are the contract with `ui/trends.js` (the
//! Playwright specs and the stylesheet key on them). The recorded sequences of
//! the running JS (`tools/oracle/cases/trends_view.mjs`) are replayed through
//! the page model and painted; the markup must carry the classes the JS built
//! node for node, in the same numbers, and every text that is data (rates,
//! ranks, patches, names) in the same order. The chart is an SVG where the old
//! page had a canvas.

use std::collections::BTreeMap;

use companion_app::champs::trends::cards::TrendsBody;
use companion_core::format::js_number_string;
use companion_core::i18n::{t, Lang};
use companion_core::trends::chart::{LENGTH_STYLE, METRICS, VIEW_WIDTH};
use companion_core::trends::page::{Content, Env, TrendsPage};
use companion_core::trends::{TrendsChamp, TrendsNext};
use dioxus::prelude::*;
use serde_json::Value;

const TOKENS: &str = include_str!("../../../ui/tokens.css");
const GOLDEN: &str = include_str!("../../companion-core/tests/golden/trends_view.json");
const ICON: &str = "https://ddragon.example/img/champion/Aatrox.png";

fn render(content: Content, lang: Lang) -> String {
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            rsx! {
                TrendsBody { content: content.clone(), lang, width: VIEW_WIDTH, on_retry: move |_| {} }
            }
        },
        (),
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn champs() -> BTreeMap<i64, TrendsChamp> {
    BTreeMap::from([
        (
            103,
            TrendsChamp {
                name: "Ahri".to_owned(),
                slug: "ahri".to_owned(),
            },
        ),
        (
            266,
            TrendsChamp {
                name: "Aatrox".to_owned(),
                slug: "aatrox".to_owned(),
            },
        ),
    ])
}

/// Replays the steps of a recorded sequence that answer at once.
fn replay(spec: &Value) -> TrendsPage {
    let champs = champs();
    let mut page = TrendsPage::new();
    let mut hash = String::new();
    let data = spec.get("data").cloned();
    let stored = |key: &str| {
        spec.get("storageSeed")
            .and_then(|seed| seed.get(key))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let (stored_tier, stored_region) = (stored("recTier_v1"), stored("recRegion_v1"));
    for step in spec["steps"].as_array().expect("steps") {
        let env = Env {
            champs: &champs,
            input: "",
            lane: "AUTO",
            stored_tier: stored_tier.as_deref(),
            stored_region: stored_region.as_deref(),
            hash: &hash,
        };
        let outcome = if let Some(next) = step.get("set") {
            let next: TrendsNext = serde_json::from_value(next.clone()).expect("a context");
            Some(page.set_context(&next, &env))
        } else if step.get("open").is_some() {
            Some(page.open(&env, false))
        } else if let Some(tab) = step.get("click").and_then(Value::as_str) {
            if tab == "trends" {
                Some(page.open(&env, true))
            } else {
                let route = page.show_build(env.hash);
                Some(companion_core::trends::page::Step { fetch: None, route })
            }
        } else {
            None
        };
        if let Some(step) = outcome {
            if let Some(route) = step.route {
                hash = route;
            }
            if let (Some(request), Some(data)) = (step.fetch, data.clone()) {
                page.settled(&request, Ok(data), |_| ICON.to_owned());
            }
        }
    }
    page
}

/// The classes of the recorded tree with how often each appears, and the
/// texts that are data (no translated key in them) in document order.
fn walk(node: &Value, classes: &mut BTreeMap<String, usize>, texts: &mut Vec<String>) {
    if let Some(class) = node.get("c").and_then(Value::as_str) {
        *classes.entry(class.to_owned()).or_default() += 1;
    }
    let translated = |text: &str| {
        ["trends.", "champions.", "queue.", "state."]
            .iter()
            .any(|prefix| text.contains(prefix))
    };
    if node.get("t").and_then(Value::as_str) != Some("canvas") {
        if let Some(text) = node.get("x").and_then(Value::as_str) {
            if !text.is_empty() && !translated(text) {
                texts.push(text.to_owned());
            }
        }
        for child in node
            .get("k")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            walk(child, classes, texts);
        }
    }
}

/// The text of the markup in document order, tags dropped and entities decoded.
fn visible_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for character in html.chars() {
        match character {
            '<' => {
                in_tag = true;
                out.push('\u{1}');
            }
            '>' => in_tag = false,
            other if !in_tag => out.push(other),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// Whether `needles` appear in `haystack` one after the other.
fn in_order(haystack: &str, needles: &[String]) -> Result<(), String> {
    let mut from = 0;
    for needle in needles {
        match haystack[from..].find(needle.as_str()) {
            Some(at) => from += at + needle.len(),
            None => return Err(needle.clone()),
        }
    }
    Ok(())
}

fn golden_cases() -> Vec<Value> {
    let file: Value = serde_json::from_str(GOLDEN).expect("the golden parses");
    file["cases"].as_array().expect("cases").clone()
}

#[test]
fn the_markup_has_what_the_recorded_page_has() {
    let mut compared = 0;
    for case in golden_cases() {
        let spec = &case["args"][1];
        if spec.get("held").and_then(Value::as_bool) == Some(true) || spec.get("hash").is_some() {
            continue;
        }
        if spec["steps"].as_array().expect("steps").iter().any(|step| {
            step.get("answer").is_some()
                || step.get("retry").is_some()
                || step.get("hashchange").is_some()
        }) {
            continue;
        }
        let id = case["id"].as_str().expect("an id");
        let frames = case["result"]["frames"].as_array().expect("frames");
        let recorded = frames.last().expect("a frame")["content"]
            .as_array()
            .expect("content");
        let mut classes = BTreeMap::new();
        let mut texts = Vec::new();
        for node in recorded {
            walk(node, &mut classes, &mut texts);
        }
        let page = replay(spec);
        let html = render(page.content.clone(), Lang::En);
        for (class, wanted) in &classes {
            let found = html.matches(&format!(r#"class="{class}""#)).count();
            assert_eq!(
                found, *wanted,
                "{id}: class `{class}` appears {found} times, not {wanted}: {html}"
            );
        }
        let canvases = recorded
            .iter()
            .map(|node| node.to_string().matches("\"canvas\"").count())
            .sum::<usize>();
        assert_eq!(
            html.matches("<svg").count(),
            canvases,
            "{id}: a chart per canvas"
        );
        assert!(!html.contains("<canvas"), "{id}: no canvas");
        if let Err(missing) = in_order(&visible_text(&html), &texts) {
            panic!(
                "{id}: `{missing}` is missing or out of order in the text: {}",
                visible_text(&html)
            );
        }
        compared += 1;
    }
    assert!(
        compared >= 40,
        "the replayable sequences were compared: {compared}"
    );
}

/// The texts of the elements with `class`, in document order.
fn texts_of(html: &str, class: &str) -> Vec<String> {
    let marker = format!(r#"class="{class}""#);
    html.match_indices(&marker)
        .map(|(at, _)| {
            let rest = &html[at..];
            let start = rest.find('>').expect("the tag closes") + 1;
            let end = rest[start..].find('<').expect("the text ends") + start;
            rest[start..end].to_owned()
        })
        .collect()
}

#[test]
fn the_axes_carry_the_ticks_the_library_computed() {
    let mut compared = 0;
    for case in golden_cases() {
        let spec = &case["args"][1];
        let charts = case["result"]["charts"].as_array().expect("charts");
        // The replay drives the steps that answer at once.
        let replayable = spec["steps"].as_array().expect("steps").iter().all(|step| {
            step.get("answer").is_none()
                && step.get("retry").is_none()
                && step.get("hashchange").is_none()
        });
        if charts.is_empty()
            || !replayable
            || spec.get("held").and_then(Value::as_bool) == Some(true)
            || spec.get("hash").is_some()
        {
            continue;
        }
        let id = case["id"].as_str().expect("an id");
        let html = render(replay(spec).content, Lang::En);
        let recorded = |axis: &str| -> Vec<String> {
            charts
                .iter()
                .flat_map(|chart| {
                    chart["layout"][axis]
                        .as_array()
                        .expect("ticks")
                        .iter()
                        .map(|tick| tick["label"].as_str().expect("a label").to_owned())
                        .collect::<Vec<_>>()
                })
                .collect()
        };
        assert_eq!(
            texts_of(&html, "trend-axis-label trend-axis-y"),
            recorded("yTicks"),
            "{id}: the y ticks"
        );
        assert_eq!(
            texts_of(&html, "trend-axis-label trend-axis-x"),
            recorded("xTicks"),
            "{id}: the x labels"
        );
        compared += 1;
    }
    assert!(compared >= 25, "charts compared: {compared}");
}

fn ok_page() -> TrendsPage {
    let case = golden_cases()
        .into_iter()
        .find(|case| case["id"] == "rift-adc-data")
        .expect("the recorded Rift page");
    replay(&case["args"][1])
}

#[test]
fn the_chart_is_a_named_svg_with_a_list_of_the_same_values() {
    let html = render(ok_page().content, Lang::En);
    assert_eq!(
        html.matches("<svg").count(),
        4,
        "win, pick, ban and game length"
    );
    for id in 1..=4 {
        let list = format!(r#"id="trend-chart-description-{id}""#);
        assert!(html.contains(&list), "{list}");
        assert!(html.contains(&format!(
            r#"aria-describedby="trend-chart-description-{id}""#
        )));
    }
    assert!(html.contains(r#"role="img""#));
    assert!(
        html.contains(r#"aria-label="ADC Aatrox Win rate""#),
        "{html}"
    );
    assert!(html.contains(r#"class="trend-chart-data sr-only""#));
    assert!(html.contains(r#"class="trend-canvas-wrap""#));
}

#[test]
fn every_point_has_a_title_that_names_its_values() {
    let html = render(ok_page().content, Lang::En);
    // Two patches in each of the three rate charts and five buckets by length.
    assert_eq!(html.matches("<title>").count(), 2 * 3 + 5);
    assert_eq!(html.matches(r#"class="trend-dot""#).count(), 2 * 3 + 5);
    assert!(
        html.contains("<title>16.15\nWin rate: 52.00% · 10th</title>"),
        "{html}"
    );
    assert!(html.contains("<title>40+\nWin rate: 53.00% · 16th\nChampion average: 50.00%</title>"));
}

#[test]
fn a_gap_draws_no_point_and_no_rank_is_invented() {
    let case = golden_cases()
        .into_iter()
        .find(|case| case["id"] == "daily-arena-null-gaps")
        .expect("the recorded Arena page");
    let html = render(replay(&case["args"][1]).content, Lang::En);
    assert_eq!(html.matches("<svg").count(), 1);
    assert_eq!(
        html.matches(r#"class="trend-dot""#).count(),
        2,
        "the day without a rate has no point"
    );
    assert_eq!(
        html.matches(r#"class="trend-marker""#).count(),
        0,
        "no rank, no label"
    );
    assert!(html.contains("2026-09-22: —"));
    assert!(html.contains("2026-09-23: 0.00%"));
    assert!(!html.contains("#0") && !html.contains("0th") && !html.contains("null"));
}

#[test]
fn the_colours_come_from_tokens_and_equal_the_old_canvas() {
    let html = render(ok_page().content, Lang::En);
    for style in METRICS.iter().chain([&LENGTH_STYLE]) {
        assert!(
            html.contains(&format!("--series: var({})", style.token)),
            "{} draws with its token",
            style.token
        );
        let declaration = format!("{}: {};", style.token, style.fallback);
        assert!(
            TOKENS.contains(&declaration),
            "tokens.css defines `{declaration}`"
        );
    }
    for raw in ["#c8aa6e", "#52b6e8", "#d86c76", "#9b7cff"] {
        assert!(
            !html.contains(raw),
            "the markup carries no raw colour {raw}"
        );
    }
}

#[test]
fn the_y_axis_shows_the_recorded_bounds() {
    let html = render(ok_page().content, Lang::En);
    // The win rate chart runs 49..54 (two points around 51.80 and 52.00).
    for label in ["49%", "50%", "51%", "52%", "53%", "54%"] {
        assert!(html.contains(&format!(">{label}</text>")), "{label}");
    }
    // The game-length chart runs 0..100 and shows its 50% line.
    assert_eq!(html.matches(r#"class="trend-baseline""#).count(), 1);
}

/// The body paints in the language it is handed (the host hands it the
/// language of the render that built the content) and the numbers do not
/// depend on it.
#[test]
fn the_body_paints_in_the_language_it_is_handed() {
    let page = ok_page();
    let english = render(page.content.clone(), Lang::En);
    let german = render(page.content.clone(), Lang::De);
    assert_ne!(english, german);
    let label = t("trends.winRate", Lang::De).into_owned();
    assert_ne!(label, t("trends.winRate", Lang::En));
    assert!(german.contains(&label));
    assert!(!german.contains(&format!(">{}<", t("trends.winRate", Lang::En))));
    for number in ["52.00%", "10th", "16.14: 51.80%, #12"] {
        assert!(german.contains(number), "{number}");
    }
    assert!(german.contains(&js_number_string(44.0)));
}

#[test]
fn a_state_box_keeps_its_roles_and_its_retry() {
    let mut failed = TrendsPage::new();
    let champs = champs();
    let env = Env {
        champs: &champs,
        input: "",
        lane: "AUTO",
        stored_tier: None,
        stored_region: None,
        hash: "",
    };
    failed.set_context(
        &TrendsNext {
            champion_id: Some(266.0),
            position: Some("TOP".to_owned()),
            ..TrendsNext::default()
        },
        &env,
    );
    let request = failed.open(&env, false).fetch.expect("a request");
    let loading = render(failed.content.clone(), Lang::En);
    assert!(loading.contains(r#"class="trends-state loading""#));
    assert!(loading.contains(r#"role="status""#) && loading.contains(r#"aria-live="polite""#));
    assert!(!loading.contains("trends-retry"));

    failed.settled(&request, Err("OP.GG offline 503 <b>".to_owned()), |_| {
        String::new()
    });
    let error = render(failed.content.clone(), Lang::En);
    assert!(error.contains(r#"class="trends-state error""#));
    assert!(error.contains(r#"aria-live="assertive""#));
    assert!(error.contains(r#"class="btn trends-retry""#) && error.contains(r#"type="button""#));
    assert!(error.contains("<details") && !error.contains("<details open"));
    assert!(
        error.contains("OP.GG offline 503 &#60;b&#62;"),
        "the raw text is escaped: {error}"
    );
    // The failure text is the translated line, not the provider's text.
    assert!(error.contains(&format!(">{}<", t("trends.failed", Lang::En))));
}
