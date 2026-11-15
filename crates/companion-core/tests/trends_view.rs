//! Golden test of the trends page: the sequences recorded from the running
//! `ui/trends.js` (`tools/oracle/cases/trends_view.mjs`) are replayed through
//! `trends::page::TrendsPage`, and after every step the rendered content, the
//! route, the fetches and the deep-link hand-offs must be the ones the JS
//! left. The charts are compared with what the recorded Chart.js config
//! carries (labels, rates with their gaps, y bounds, rank markers, tooltip
//! lines, the 50% line) and with the axes the bundled Chart.js computed from it
//! on the old canvas (chart area, the y ticks and the x labels it keeps).

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;

use common::{assert_json_close, load_golden};
use companion_core::trends::chart::{
    ChartSpec, LINE_WIDTH, PADDING_LEFT, PADDING_RIGHT, POINT_HOVER_RADIUS, POINT_RADIUS, TENSION,
    VIEW_HEIGHT, VIEW_WIDTH,
};
use companion_core::trends::page::{Content, Diagnostic, Env, Request, Settled, Step, TrendsPage};
use companion_core::trends::route::parse_deep_link;
use companion_core::trends::view::DataView;
use companion_core::trends::{TrendsChamp, TrendsNext};
use serde_json::{json, Map, Value};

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

/// `I18N.t` of the harness: the key itself.
fn identity(key: &str) -> String {
    key.to_owned()
}

fn icon(id: i64) -> String {
    format!("champion-{id}.png")
}

// ---- the rendered tree --------------------------------------------------------

fn node(tag: &str, class: Option<&str>) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("t".into(), json!(tag));
    if let Some(class) = class {
        out.insert("c".into(), json!(class));
    }
    out
}

fn with(mut out: Map<String, Value>, key: &str, value: Value) -> Map<String, Value> {
    out.insert(key.into(), value);
    out
}

fn text_node(text: &str) -> Value {
    json!({ "x": text })
}

fn leaf(tag: &str, class: Option<&str>, text: &str) -> Value {
    Value::Object(with(node(tag, class), "x", json!(text)))
}

fn tree_of_message(message: &companion_core::trends::page::Message) -> Value {
    let class = format!("trends-state {}", message.kind.class());
    let live = if message.kind == companion_core::trends::page::MessageKind::Error {
        "assertive"
    } else {
        "polite"
    };
    let mut kids = vec![leaf("p", Some("trends-state-title"), message.key)];
    if let Some(diagnostic) = &message.diagnostic {
        let text = match diagnostic {
            Diagnostic::Raw(text) => text.clone(),
            Diagnostic::Invalid => "Error: trends.invalid".to_owned(),
        };
        kids.push(Value::Object(with(
            node("details", Some("data-provenance")),
            "k",
            json!([
                leaf("summary", None, "state.diagnostics"),
                leaf("pre", Some("provider-diagnostic"), &text)
            ]),
        )));
    }
    if message.retry {
        kids.push(Value::Object(with(
            with(
                node("button", Some("btn trends-retry")),
                "p",
                json!({ "type": "button" }),
            ),
            "x",
            json!("trends.retry"),
        )));
    }
    let tag = with(
        with(
            node("div", Some(&class)),
            "a",
            json!({ "aria-live": live, "role": "status" }),
        ),
        "k",
        Value::Array(kids),
    );
    Value::Object(tag)
}

fn tree_of_data(view: &DataView) -> Vec<Value> {
    let header = Value::Object(with(
        node("header", Some("trends-header")),
        "k",
        json!([
            {
                "t": "div", "c": "trends-champion",
                "k": [
                    { "t": "img", "c": "trends-champion-icon", "p": { "src": view.icon, "alt": view.name } },
                    { "t": "div", "c": "trends-champion-copy", "k": [
                        leaf("h2", Some("trends-title"), &view.title),
                        leaf("p", Some("trends-context"), &view.context_line),
                    ] },
                ],
            },
            leaf("span", Some("tag origin"), &view.origin),
        ]),
    ));
    let cards: Vec<Value> = view
        .summaries
        .iter()
        .map(|card| {
            json!({
                "t": "div", "c": "trends-summary-card",
                "k": [
                    leaf("span", Some("trends-summary-label"), &card.label),
                    {
                        "t": "strong", "c": "trends-summary-value", "x": card.value,
                        "k": [{
                            "t": "span",
                            "c": format!("trends-summary-arrow {}", card.arrow_class),
                            "a": { "aria-label": card.arrow_label },
                            "p": { "title": card.arrow_label },
                            "x": card.arrow_text,
                        }],
                    },
                ],
            })
        })
        .collect();
    let mut out = vec![
        header,
        json!({ "t": "div", "c": "trends-summary-grid", "k": cards }),
    ];
    for chart in &view.charts {
        let mut current = Vec::new();
        if let Some(shown) = &chart.current {
            if let Some(rank) = &shown.rank {
                current.push(leaf(
                    "strong",
                    Some(&format!("trend-rank {}", rank.tone)),
                    &rank.text,
                ));
                current.push(text_node(&rank.population));
            }
            current.push(leaf("span", Some("trend-current-rate"), &shown.rate));
        }
        let mut heading = vec![leaf("h3", Some("trend-chart-title"), &chart.title)];
        if chart.current.is_some() {
            heading.push(json!({ "t": "div", "c": "trend-chart-current", "k": current }));
        }
        out.push(json!({
            "t": "section", "c": "trend-chart-card",
            "k": [
                { "t": "div", "c": "trend-chart-heading", "k": heading },
                { "t": "div", "c": "trend-canvas-wrap", "k": [{
                    "t": "canvas",
                    "a": { "aria-describedby": chart.description_id, "aria-label": chart.title, "role": "img" },
                    "p": { "height": 205 },
                }] },
                {
                    "t": "ul", "c": "trend-chart-data sr-only", "p": { "id": chart.description_id },
                    "k": chart.items.iter().map(|item| leaf("li", None, item)).collect::<Vec<_>>(),
                },
            ],
        }));
    }
    out
}

/// The recorded tree leaves out a node's `k` when it has no children.
fn without_empty_children(value: Value) -> Value {
    match value {
        Value::Array(items) => {
            Value::Array(items.into_iter().map(without_empty_children).collect())
        }
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(key, child)| !(key == "k" && child.as_array().is_some_and(Vec::is_empty)))
                .map(|(key, child)| (key, without_empty_children(child)))
                .collect(),
        ),
        other => other,
    }
}

fn content_tree(page: &TrendsPage) -> Value {
    without_empty_children(content_tree_raw(page))
}

fn content_tree_raw(page: &TrendsPage) -> Value {
    match &page.content {
        Content::Blank => json!([]),
        Content::Message(message) => json!([tree_of_message(message)]),
        Content::Data(shown) => Value::Array(tree_of_data(&shown.view(&identity))),
    }
}

// ---- the chart config ---------------------------------------------------------

/// The axes at canvas `width`, as the oracle records what Chart.js laid out.
fn layout_at(spec: &ChartSpec, width: f64) -> Value {
    let layout = spec.layout_at(width);
    let area = layout.area;
    json!({
        "size": [width, VIEW_HEIGHT],
        "area": [area.left, area.top, area.right, area.bottom],
        "yTicks": layout.y_ticks.iter().map(|(value, label)| json!({ "value": value, "label": label })).collect::<Vec<_>>(),
        "xTicks": layout.x_ticks.iter().map(|index| json!({ "index": index, "label": spec.labels[*index] })).collect::<Vec<_>>(),
    })
}

/// The harness's other language: the key marked with the language code.
fn spanish(key: &str) -> String {
    format!("es:{key}")
}

fn described(spec: &ChartSpec, widths: &[f64]) -> Value {
    let markers: Vec<Value> = spec
        .markers
        .iter()
        .enumerate()
        .filter_map(|(index, text)| {
            text.as_ref()
                .map(|text| json!({ "index": index, "text": text }))
        })
        .collect();
    let ticks: Vec<String> = [0.0, 1.0, 12.5, 50.0, 100.0]
        .iter()
        .map(|value| format!("{}%", companion_core::format::js_number_string(*value)))
        .collect();
    let mut out = json!({
        "layout": layout_at(spec, VIEW_WIDTH),
        "type": "line",
        "labels": spec.labels,
        "data": spec.values,
        "spanGaps": false,
        "datasetLabel": spec.dataset_label,
        "borderColor": spec.style.fallback,
        "backgroundColor": format!("{}20", spec.style.fallback),
        "borderWidth": LINE_WIDTH,
        "pointRadius": POINT_RADIUS,
        "pointHoverRadius": POINT_HOVER_RADIUS,
        "fill": true,
        "tension": TENSION,
        "layoutPadding": { "top": spec.padding_top, "right": PADDING_RIGHT, "left": PADDING_LEFT },
        "xTitle": { "display": spec.x_title_shown, "text": spec.x_title },
        "xGrid": false,
        "yMin": spec.y_min,
        "yMax": spec.y_max,
        "yTicks": ticks,
        "legend": false,
        "markers": markers,
        "baseline": spec.baseline.map(|at| json!({ "at": at })),
        "tooltips": spec.tooltips.iter().map(|tip| json!({ "label": tip.label, "after": tip.after(&identity) })).collect::<Vec<_>>(),
        // A hover after a switch to the harness's other language: the point's
        // line stays, the average's name is read anew.
        "hoverTooltips": spec.tooltips.iter().map(|tip| json!({ "label": tip.label, "after": tip.after(&spanish) })).collect::<Vec<_>>(),
    });
    if !widths.is_empty() {
        out["layoutsByWidth"] = widths
            .iter()
            .map(|width| {
                (
                    companion_core::format::js_number_string(*width),
                    layout_at(spec, *width),
                )
            })
            .collect::<Map<String, Value>>()
            .into();
    }
    out
}

/// The members of a recorded chart config this port draws from; the rest of
/// the recorded config is canvas drawing detail (fonts, dash pattern).
fn recorded_chart(recorded: &Value) -> Value {
    let mut chart = recorded.clone();
    let object = chart.as_object_mut().expect("a chart object");
    object.remove("marker");
    let baseline = match object.get("baseline") {
        Some(Value::Object(line)) => {
            assert_eq!(line["from"], json!([0, 50]), "the line sits at 50%");
            assert_eq!(line["to"], json!([100, 50]));
            Some(json!({ "at": 50.0 }))
        }
        _ => None,
    };
    object.insert("baseline".into(), baseline.unwrap_or(Value::Null));
    chart
}

// ---- the replay -----------------------------------------------------------------

struct Replay {
    page: TrendsPage,
    champs: BTreeMap<i64, TrendsChamp>,
    stored_tier: Option<String>,
    stored_region: Option<String>,
    hash: String,
    input: String,
    requests: Vec<Request>,
    tab_switches: Vec<Value>,
    role_changes: Vec<Value>,
    champion_changes: Vec<Value>,
    answer_now: Option<Value>,
    /// With the champion page around the view (`outer`): the champion it shows
    /// (`recChampId`) and the champions it started to load.
    outer: Option<Outer>,
}

#[derive(Default)]
struct Outer {
    shown: Option<i64>,
    rec_loads: Vec<i64>,
}

/// The page around the controller, borrowed field by field so the page itself
/// can be called with it.
macro_rules! env {
    ($replay:expr) => {
        Env {
            champs: &$replay.champs,
            input: &$replay.input,
            lane: "AUTO",
            stored_tier: $replay.stored_tier.as_deref(),
            stored_region: $replay.stored_region.as_deref(),
            hash: &$replay.hash,
        }
    };
}

impl Replay {
    fn apply(&mut self, step: Step) {
        if let Some(route) = step.route {
            self.hash = route;
        }
        if let Some(request) = step.fetch {
            self.requests.push(request.clone());
            if let Some(data) = self.answer_now.clone() {
                // The answer arrives before the next step: the JS awaits it in `settle`.
                self.page.settled(&request, Ok(data), icon);
            }
        }
    }

    /// The steps of one call: the routes in order, the fetches out, and only
    /// then the answers (the JS awaits them after the call returned), so a
    /// load a later step of the same call replaced is stale when it answers.
    fn apply_all(&mut self, steps: Vec<Step>) {
        let mut asked = Vec::new();
        for step in steps {
            if let Some(route) = step.route {
                self.hash = route;
            }
            if let Some(request) = step.fetch {
                self.requests.push(request.clone());
                asked.push(request);
            }
        }
        if let Some(data) = self.answer_now.clone() {
            for request in asked {
                self.page.settled(&request, Ok(data.clone()), icon);
            }
        }
    }

    fn restore(&mut self) {
        let Some(link) = parse_deep_link(&self.hash) else {
            return;
        };
        if let Some(shown) = self.outer.as_ref().map(|outer| outer.shown) {
            let restored = self.page.restore_in_page(&link, &env!(self), shown);
            if let Some((handoff, steps)) = restored {
                self.tab_switches.push(json!("recs"));
                self.role_changes.push(json!([handoff.role, false]));
                if let Some((id, name)) = handoff.select {
                    self.champion_changes.push(json!([id, name]));
                    // `selectChampion` loads the champion and names it in the search box.
                    let outer = self.outer.as_mut().expect("the champion page");
                    outer.shown = Some(id);
                    outer.rec_loads.push(id);
                    self.input = name;
                }
                self.apply_all(steps);
            }
            return;
        }
        let restored = self.page.restore(&link, &env!(self));
        if let Some((handoff, step)) = restored {
            self.tab_switches.push(json!("recs"));
            self.role_changes.push(json!([handoff.role, false]));
            if let Some((id, name)) = handoff.select {
                self.champion_changes.push(json!([id, name]));
                self.input = name;
            }
            self.apply(step);
        }
    }

    fn frame(&self, step: &str) -> Value {
        let mut frame = json!({
            "step": step,
            "hash": self.hash,
            "busy": if self.page.busy { "true" } else { "false" },
            "panelHidden": !self.page.is_active(),
            "buildHidden": self.page.is_active(),
            "invokes": self.requests.iter().map(|request| serde_json::to_value(&request.args).expect("args")).collect::<Vec<_>>(),
            "tabSwitches": self.tab_switches,
            "roleChanges": self.role_changes,
            "championChanges": self.champion_changes,
            "content": content_tree(&self.page),
        });
        if let Some(outer) = &self.outer {
            frame["recLoads"] = json!(outer.rec_loads);
        }
        frame
    }
}

fn run(spec: &Value) -> Value {
    let storage = spec.get("storageSeed");
    let stored = |key: &str| {
        storage
            .and_then(|seed| seed.get(key))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let held = spec.get("held").and_then(Value::as_bool).unwrap_or(false);
    let mut replay = Replay {
        page: TrendsPage::new(),
        champs: champs(),
        stored_tier: stored("recTier_v1"),
        stored_region: stored("recRegion_v1"),
        hash: spec
            .get("hash")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        input: String::new(),
        requests: Vec::new(),
        tab_switches: Vec::new(),
        role_changes: Vec::new(),
        champion_changes: Vec::new(),
        answer_now: if held {
            None
        } else {
            spec.get("data").cloned()
        },
        outer: spec.get("outer").map(|outer| Outer {
            shown: outer["shown"]["id"].as_i64(),
            rec_loads: Vec::new(),
        }),
    };
    if let Some(name) = spec
        .get("outer")
        .and_then(|outer| outer["shown"]["name"].as_str())
    {
        replay.input = name.to_owned();
    }
    let mut frames = Vec::new();
    if spec.get("hash").is_some() {
        replay.restore();
        frames.push(replay.frame("init"));
    }
    for step in spec["steps"].as_array().expect("steps") {
        let name = step
            .as_object()
            .and_then(|step| step.keys().next())
            .expect("a step")
            .clone();
        if let Some(next) = step.get("set") {
            let next: TrendsNext = serde_json::from_value(next.clone()).expect("a context");
            let outcome = replay.page.set_context(&next, &env!(replay));
            replay.apply(outcome);
        }
        if step.get("open").is_some() {
            let outcome = replay.page.open(&env!(replay), false);
            replay.apply(outcome);
        }
        if let Some(tab) = step.get("click").and_then(Value::as_str) {
            if tab == "trends" {
                let outcome = replay.page.open(&env!(replay), true);
                replay.apply(outcome);
            } else {
                let route = replay.page.show_build(&replay.hash);
                replay.apply(Step { fetch: None, route });
            }
        }
        if step.get("retry").is_some() {
            let request = replay.page.load(&env!(replay));
            replay.apply(Step {
                fetch: request,
                route: None,
            });
        }
        if let Some(answer) = step.get("answer") {
            let index = answer[0].as_u64().expect("a call number") as usize;
            let request = replay.requests[index].clone();
            let result = match answer[1].get("ok") {
                Some(data) => Ok(data.clone()),
                None => Err(answer[1]["err"].as_str().expect("an error text").to_owned()),
            };
            let settled = replay.page.settled(&request, result, icon);
            assert!(matches!(settled, Settled::Dropped | Settled::Rendered));
        }
        if let Some(hash) = step.get("hashchange").and_then(Value::as_str) {
            replay.hash = hash.to_owned();
            replay.restore();
        }
        frames.push(replay.frame(&name));
    }
    let widths: Vec<f64> = spec
        .get("widths")
        .and_then(Value::as_array)
        .map(|widths| widths.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    // The library's charts are destroyed when the build panel comes back; the
    // old page stays in the hidden panel without them.
    let charts: Vec<Value> = match &replay.page.content {
        Content::Data(shown) if replay.page.is_active() => shown
            .view(&identity)
            .charts
            .iter()
            .map(|chart| described(&chart.spec, &widths))
            .collect(),
        _ => Vec::new(),
    };
    json!({ "frames": frames, "charts": charts })
}

/// The recorded `aria-busy` of a panel nobody wrote yet is missing; the markup
/// carries `false`.
fn recorded_frames(recorded: &Value) -> Value {
    let mut recorded = recorded.clone();
    for frame in recorded["frames"].as_array_mut().expect("frames") {
        if frame["busy"].is_null() {
            frame["busy"] = json!("false");
        }
    }
    recorded["charts"] = Value::Array(
        recorded["charts"]
            .as_array()
            .expect("charts")
            .iter()
            .map(recorded_chart)
            .collect(),
    );
    recorded
}

#[test]
fn the_page_reproduces_the_recorded_sequences() {
    let cases = load_golden("trends_view");
    assert!(cases.len() >= 60, "the oracle records many sequences");
    for case in &cases {
        let spec = &case.args[1];
        let actual = run(spec);
        let expected = recorded_frames(&case.result);
        let frames = expected["frames"].as_array().expect("frames");
        let got = actual["frames"].as_array().expect("frames");
        assert_eq!(got.len(), frames.len(), "{}: one frame per step", case.id);
        for (index, (got, want)) in got.iter().zip(frames).enumerate() {
            assert_eq_value(&format!("{} frame {index}", case.id), got, want);
        }
        assert_eq_value(
            &format!("{} charts", case.id),
            &actual["charts"],
            &expected["charts"],
        );
    }
}

fn assert_eq_value(what: &str, actual: &Value, expected: &Value) {
    if std::panic::catch_unwind(|| assert_json_close(actual, expected)).is_err() {
        panic!("{what} differs\n actual:   {actual}\n expected: {expected}");
    }
}
