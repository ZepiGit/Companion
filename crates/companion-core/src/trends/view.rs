//! What `renderTrends` of `ui/trends.js` puts in `#champion-trends-content`
//! for an answer: the header, the three summary cards and a card per chart.
//!
//! The model keeps the answer as it came (`serde_json::Value`, `null` and
//! missing members apart) and reads it the way the JS does — `number`, `rate`
//! and `percent` decide what shows. Texts are made with the translator the
//! caller passes, so a language change repaints from the same answer.

use serde_json::Value;

use super::chart::{y_bounds, ChartSpec, MetricStyle, Tooltip, LENGTH_STYLE, METRICS};
use super::{ordinal, percent, rank_tone, tier_label, TrendsContext};
use crate::format::js_number_string;

/// `I18N.t`.
pub type Translate<'a> = &'a dyn Fn(&str) -> String;

/// `member` of an object, `Null` where it is missing.
fn member<'a>(value: &'a Value, name: &str) -> &'a Value {
    value.get(name).unwrap_or(&Value::Null)
}

/// JS truthiness of a JSON value.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

/// `number(value)`: a JSON number is always finite.
fn number(value: &Value) -> Option<f64> {
    value.as_f64()
}

/// `Number(value)` of a JSON member (`None` when the member is missing).
fn js_number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() {
                0.0
            } else {
                text.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Some(Value::Null) => 0.0,
        Some(Value::Bool(flag)) => f64::from(u8::from(*flag)),
        _ => f64::NAN,
    }
}

/// `String(value)` for a member the label template prints.
fn js_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(n)) => js_number_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(Value::Null) => "null".to_owned(),
        _ => "undefined".to_owned(),
    }
}

/// `rate(value)`: a number from 0 to 100.
fn rate_of(value: &Value) -> Option<f64> {
    number(value).filter(|rate| (0.0..=100.0).contains(rate))
}

fn percent_of(value: &Value) -> String {
    percent(number(value))
}

fn rank_of(point: &Value) -> Option<f64> {
    number(member(point, "rank")).filter(|rank| *rank > 0.0)
}

/// The labels of the game-length buckets (`0-25`, `25-30`, … `40+`).
fn length_label(point: &Value) -> String {
    let raw = point.get("game_length");
    let length = js_number(raw);
    if length == 0.0 {
        "0-25".to_owned()
    } else if length >= 40.0 {
        "40+".to_owned()
    } else {
        format!("{}-{}", js_string(raw), js_number_string(length + 5.0))
    }
}

/// `template(key, values)`: the translation with `{name}` replaced.
fn template(t: Translate<'_>, key: &str, name: &str, value: &str) -> String {
    t(key).replace(&format!("{{{name}}}"), value)
}

/// The answer is a page: `metrics` is there and `gameLength` is a list.
pub fn has_page_shape(data: &Value) -> bool {
    truthy(member(data, "metrics")) && member(data, "gameLength").is_array()
}

fn series<'a>(data: &'a Value, key: &str) -> &'a [Value] {
    member(member(data, "metrics"), key)
        .as_array()
        .map_or(&[], Vec::as_slice)
}

fn game_length(data: &Value) -> &[Value] {
    member(data, "gameLength")
        .as_array()
        .map_or(&[], Vec::as_slice)
}

/// Whether the answer has nothing to chart.
pub fn has_no_series(data: &Value) -> bool {
    METRICS
        .iter()
        .all(|metric| series(data, metric.key).is_empty())
        && game_length(data).is_empty()
}

/// One summary card: the current rate and the rank change arrow.
#[derive(Clone, Debug, PartialEq)]
pub struct SummaryCard {
    pub label: String,
    pub value: String,
    /// `up`, `down` or `neutral`.
    pub arrow_class: &'static str,
    pub arrow_text: String,
    pub arrow_label: String,
}

/// The rank and the rate at the right of a chart heading.
#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    pub rank: Option<RankView>,
    pub rate: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RankView {
    /// `good`, `neutral` or `bad`.
    pub tone: &'static str,
    pub text: String,
    /// ` / <population>`, empty without a population.
    pub population: String,
}

/// One chart card.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartCard {
    pub title: String,
    pub current: Option<Current>,
    pub description_id: String,
    /// The lines of the screen-reader data list.
    pub items: Vec<String>,
    pub spec: ChartSpec,
}

/// The page of one answer.
#[derive(Clone, Debug, PartialEq)]
pub struct DataView {
    pub icon: String,
    pub name: String,
    pub title: String,
    pub context_line: String,
    pub origin: String,
    pub summaries: Vec<SummaryCard>,
    pub charts: Vec<ChartCard>,
}

fn latest(points: &[Value]) -> Option<&Value> {
    points.last().filter(|point| !point.is_null())
}

fn summary_card(metric: &MetricStyle, data: &Value, t: Translate<'_>) -> SummaryCard {
    let points = series(data, metric.key);
    let shown = match latest(points) {
        Some(current) => percent_of(member(current, "rate")),
        None => percent_of(member(member(data, "summary"), metric.key)),
    };
    let delta = number(member(
        member(member(data, "summary"), "rankDelta"),
        metric.key,
    ));
    let improved = delta.is_some_and(|delta| delta < 0.0);
    let declined = delta.is_some_and(|delta| delta > 0.0);
    let count = delta.map_or(0.0, |delta| delta.trunc().abs());
    let count_text = js_number_string(count);
    let label_key = if delta.is_none() {
        "trends.rankUnavailable"
    } else if improved {
        "trends.rankImproved"
    } else if declined {
        "trends.rankDeclined"
    } else {
        "trends.rankUnchanged"
    };
    SummaryCard {
        label: t(metric.label_key),
        value: shown,
        arrow_class: if improved {
            "up"
        } else if declined {
            "down"
        } else {
            "neutral"
        },
        arrow_text: if improved {
            format!("▲ {count_text}")
        } else if declined {
            format!("▼ {count_text}")
        } else {
            "—".to_owned()
        },
        arrow_label: template(t, label_key, "count", &count_text),
    }
}

/// `Number(data.population || 0)`.
fn length_population(data: &Value) -> f64 {
    let population = member(data, "population");
    js_number(Some(if truthy(population) {
        population
    } else {
        &Value::Null
    }))
}

struct ChartInput<'a> {
    title: String,
    style: MetricStyle,
    points: &'a [Value],
    population: Option<f64>,
    game_length: bool,
    daily: bool,
}

fn chart_card(input: ChartInput<'_>, description_id: String, t: Translate<'_>) -> ChartCard {
    let ChartInput {
        title,
        style,
        points,
        population,
        game_length,
        daily,
    } = input;
    let metric_label = t(style.label_key);
    let labels: Vec<String> = points
        .iter()
        .map(|point| {
            if game_length {
                length_label(point)
            } else {
                js_string(point.get("version"))
            }
        })
        .collect();
    let values: Vec<Option<f64>> = points
        .iter()
        .map(|point| rate_of(member(point, "rate")))
        .collect();

    let current = latest(points).map(|current| {
        let rank = rank_of(current).map(|rank| RankView {
            tone: rank_tone(Some(rank), population),
            text: ordinal(Some(rank)),
            population: match population {
                Some(population) if population != 0.0 && !population.is_nan() => {
                    format!(" / {}", js_number_string(population))
                }
                _ => String::new(),
            },
        });
        Current {
            rank,
            rate: percent_of(member(current, "rate")),
        }
    });

    let average_name = t("trends.championAverage");
    let items = points
        .iter()
        .zip(&labels)
        .map(|(point, label)| {
            let average = match member(point, "average") {
                Value::Null => String::new(),
                value => format!(", {average_name} {}", percent_of(value)),
            };
            let rank = rank_of(point).map_or(String::new(), |rank| {
                format!(", #{}", js_number_string(rank))
            });
            format!(
                "{label}: {}{rank}{average}",
                percent_of(member(point, "rate"))
            )
        })
        .collect();

    let (y_min, y_max) = y_bounds(&values, game_length);
    let markers = points
        .iter()
        .map(|point| {
            let rank = rank_of(point);
            (rank.is_some() && rate_of(member(point, "rate")).is_some()).then(|| ordinal(rank))
        })
        .collect();
    let tooltips = points
        .iter()
        .map(|point| {
            let rank =
                rank_of(point).map_or(String::new(), |rank| format!(" · {}", ordinal(Some(rank))));
            Tooltip {
                label: format!(
                    "{metric_label}: {}{rank}",
                    percent_of(member(point, "rate"))
                ),
                // `afterLabel` reads the average's name at hover time.
                average: match member(point, "average") {
                    Value::Null => None,
                    value => Some(percent_of(value)),
                },
            }
        })
        .collect();

    ChartCard {
        title,
        current,
        description_id,
        items,
        spec: ChartSpec {
            style,
            dataset_label: metric_label,
            labels,
            values,
            y_min,
            y_max,
            x_title: t(if daily { "trends.date" } else { "trends.patch" }),
            x_title_shown: !game_length,
            padding_top: if game_length { 12.0 } else { 22.0 },
            markers,
            tooltips,
            baseline: game_length.then_some(50.0),
        },
    }
}

/// The page of `data` for the shown `context`; `icon` is the champion icon
/// URL as it was when the page was built, `first_description` the number the
/// description ids start after.
pub fn build(
    data: &Value,
    context: &TrendsContext,
    icon: &str,
    first_description: u64,
    t: Translate<'_>,
) -> DataView {
    let active: Vec<&MetricStyle> = METRICS
        .iter()
        .filter(|metric| !series(data, metric.key).is_empty())
        .collect();

    let name = context.name.clone();
    let first_string = |values: [Option<&str>; 3]| {
        values
            .into_iter()
            .flatten()
            .find(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let data_context = member(data, "context");
    let tier = first_string([
        member(data_context, "tier").as_str(),
        member(data, "tier").as_str(),
        context.tier.as_deref(),
    ]);
    let tier = tier.unwrap_or_default();
    let tier_text = if tier == "all" {
        t(tier_label("all"))
    } else {
        tier_label(&tier).to_owned()
    };
    let automatic = template(t, "trends.autoContext", "tier", &tier_text);
    let mode_label = if context.mode == "RIFT" {
        role_label(member(data, "position").as_str())
            .or_else(|| role_label(Some(&context.position)))
            .map(str::to_owned)
    } else {
        Some(t(mode_key(&context.mode)))
    };
    let region = first_string([
        member(data_context, "region").as_str(),
        member(data, "region").as_str(),
        context.region.as_deref(),
    ]);
    let mut details: Vec<String> = mode_label.clone().into_iter().collect();
    details.push(automatic);
    details.extend(region);
    let patch = member(data, "patch");
    if truthy(patch) {
        details.push(format!("{} {}", t("trends.patch"), js_string(Some(patch))));
    }
    if member(data, "seriesKind").as_str() == Some("daily") {
        details.push(t("trends.daily"));
    }
    details.retain(|part| !part.is_empty());

    let role = mode_label.unwrap_or_else(|| "undefined".to_owned());
    let population = number(member(data, "population"));
    let daily = member(data, "seriesKind").as_str() == Some("daily");
    let mut next = first_description;
    let mut id = || {
        next += 1;
        format!("trend-chart-description-{next}")
    };
    let mut charts: Vec<ChartCard> = active
        .iter()
        .map(|metric| {
            chart_card(
                ChartInput {
                    title: format!("{role} {name} {}", t(metric.label_key)),
                    style: **metric,
                    points: series(data, metric.key),
                    population,
                    game_length: false,
                    daily,
                },
                id(),
                t,
            )
        })
        .collect();
    if !game_length(data).is_empty() {
        charts.push(chart_card(
            ChartInput {
                title: format!("{role} {name} {}", t("trends.byGameLength")),
                style: LENGTH_STYLE,
                points: game_length(data),
                population: Some(length_population(data)),
                game_length: true,
                daily: false,
            },
            id(),
            t,
        ));
    }

    DataView {
        icon: icon.to_owned(),
        title: format!("{name} {}", t("champions.view.trends")),
        name,
        context_line: details.join(" · "),
        origin: t(if truthy(member(data, "stale")) {
            "trends.stale"
        } else {
            "trends.updated"
        }),
        summaries: active
            .iter()
            .map(|metric| summary_card(metric, data, t))
            .collect(),
        charts,
    }
}

/// How many description ids a page of `data` uses.
pub fn description_count(data: &Value) -> u64 {
    let metrics = METRICS
        .iter()
        .filter(|metric| !series(data, metric.key).is_empty())
        .count();
    (metrics + usize::from(!game_length(data).is_empty())) as u64
}

fn role_label(position: Option<&str>) -> Option<&'static str> {
    match position? {
        "TOP" => Some("Top"),
        "JUNGLE" => Some("Jungle"),
        "MID" => Some("Mid"),
        "ADC" => Some("ADC"),
        "SUPPORT" => Some("Support"),
        _ => None,
    }
}

/// `LolData.modeLabel`'s key.
fn mode_key(mode: &str) -> &'static str {
    match mode {
        "RIFT" => "queue.rift",
        "ARAM" => "queue.aram",
        "MAYHEM" => "queue.mayhem",
        "ARENA" => "queue.arena",
        _ => "queue.unknown",
    }
}
