//! SSR oracle for the overlay settings. The golden file
//! `companion-core/tests/golden/overlay_cards.json` holds the DOM the real
//! ui/overlay-cards.js leaves in `#overlay-cards-host` as canonical lines (one
//! per node, attributes in name order); the components must render the same
//! tree, element for element, before and after the cards are bound. What the
//! page leaves to the native overlay switch (a new row) is cut out on both
//! sides.

use companion_app::settings::log::{provide_diagnostic_log, DiagLog};
use companion_app::settings::overlay::card::{OverlayCard, TIMER_ENTRY};
use companion_app::settings::overlay::host::AppHost;
use companion_app::settings::overlay::runtime;
use companion_app::settings::overlay::{Disclosures, OverlayPanel};
use companion_app::settings::SettingsSignals;
use companion_app::AppState;
use companion_core::overlay_cards::control::ActionKind;
use companion_core::overlay_cards::registry::CARDS;
use companion_core::prefs::PrefStore;
use dioxus::prelude::*;
use serde_json::{json, Value};

fn golden(id: &str) -> Value {
    let text = include_str!("../../companion-core/tests/golden/overlay_cards.json");
    let file: Value = serde_json::from_str(text).expect("the golden parses");
    file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("golden case {id}"))["result"]
        .clone()
}

fn lines_of(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| line.as_str().expect("a line").to_owned())
        .collect()
}

// ---- canonical lines of a rendered tree -----------------------------------------------------

const BOOLEAN: [&str; 7] = [
    "hidden", "disabled", "checked", "open", "selected", "required", "readonly",
];
const VOID: [&str; 2] = ["input", "br"];

#[derive(Debug)]
enum Node {
    Element {
        name: String,
        attrs: Vec<(String, String)>,
        children: Vec<Node>,
    },
    Text(String),
}

fn decode(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(end) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let entity = &after[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix('#')
                .and_then(|number| match number.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => number.parse().ok(),
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// An element whose closing tag has not been read yet: name, attributes, children.
type Open = (String, Vec<(String, String)>, Vec<Node>);

/// A parser for what dioxus-ssr writes: quoted or bare attribute values,
/// self-closing void elements, entities in text.
fn parse(html: &str) -> Vec<Node> {
    let chars: Vec<char> = html.chars().collect();
    let mut at = 0;
    let mut stack: Vec<Open> = Vec::new();
    let mut roots: Vec<Node> = Vec::new();
    let push = |stack: &mut Vec<Open>, roots: &mut Vec<Node>, node: Node| match stack.last_mut() {
        Some(top) => top.2.push(node),
        None => roots.push(node),
    };
    while at < chars.len() {
        if chars[at] != '<' {
            let start = at;
            while at < chars.len() && chars[at] != '<' {
                at += 1;
            }
            let text: String = chars[start..at].iter().collect();
            push(&mut stack, &mut roots, Node::Text(decode(&text)));
            continue;
        }
        if chars[at + 1] == '/' {
            let end = chars[at..]
                .iter()
                .position(|c| *c == '>')
                .expect("a closing tag")
                + at;
            let (name, attrs, children) = stack.pop().expect("an open element");
            push(
                &mut stack,
                &mut roots,
                Node::Element {
                    name,
                    attrs,
                    children,
                },
            );
            at = end + 1;
            continue;
        }
        // An opening tag: name, then attributes up to `>` or `/>`.
        at += 1;
        let name_start = at;
        while at < chars.len() && !chars[at].is_whitespace() && chars[at] != '>' && chars[at] != '/'
        {
            at += 1;
        }
        let name: String = chars[name_start..at].iter().collect();
        let mut attrs = Vec::new();
        loop {
            while at < chars.len() && chars[at].is_whitespace() {
                at += 1;
            }
            if chars[at] == '>' || chars[at] == '/' {
                break;
            }
            let key_start = at;
            while at < chars.len()
                && !chars[at].is_whitespace()
                && chars[at] != '='
                && chars[at] != '>'
                && chars[at] != '/'
            {
                at += 1;
            }
            let key: String = chars[key_start..at].iter().collect();
            let mut value = String::new();
            if chars[at] == '=' {
                at += 1;
                if chars[at] == '"' {
                    at += 1;
                    let start = at;
                    while chars[at] != '"' {
                        at += 1;
                    }
                    value = decode(&chars[start..at].iter().collect::<String>());
                    at += 1;
                } else {
                    let start = at;
                    while at < chars.len()
                        && !chars[at].is_whitespace()
                        && chars[at] != '>'
                        && chars[at] != '/'
                    {
                        at += 1;
                    }
                    value = chars[start..at].iter().collect();
                }
            }
            attrs.push((key, value));
        }
        let self_closing = chars[at] == '/';
        if self_closing {
            at += 1;
        }
        at += 1; // the '>'
        if self_closing || VOID.contains(&name.as_str()) {
            push(
                &mut stack,
                &mut roots,
                Node::Element {
                    name,
                    attrs,
                    children: Vec::new(),
                },
            );
        } else {
            stack.push((name, attrs, Vec::new()));
        }
    }
    roots
}

fn quote(text: &str) -> String {
    serde_json::to_string(text).expect("a string serializes")
}

/// Adjacent text nodes are one text node in the DOM.
fn merged(nodes: &[Node]) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    for node in nodes {
        match (node, out.last_mut()) {
            (Node::Text(next), Some(Node::Text(last))) => last.push_str(next),
            (Node::Text(text), _) => out.push(Node::Text(text.clone())),
            (
                Node::Element {
                    name,
                    attrs,
                    children,
                },
                _,
            ) => out.push(Node::Element {
                name: name.clone(),
                attrs: attrs.clone(),
                children: merged(children),
            }),
        }
    }
    out
}

/// The oracle's canonical form. A boolean attribute is present or absent; the
/// others keep their value; `selected` on an option is state, not markup.
fn lines(node: &Node, depth: usize, out: &mut Vec<String>) {
    let pad = "  ".repeat(depth);
    match node {
        Node::Text(text) => {
            if !text.is_empty() {
                out.push(format!("{pad}{}", quote(text)));
            }
        }
        Node::Element {
            name,
            attrs,
            children,
        } => {
            let mut shown: Vec<(&str, &str)> = Vec::new();
            for (key, value) in attrs {
                // The real page's DOM does not reflect `decoding`.
                if key == "decoding" {
                    continue;
                }
                if BOOLEAN.contains(&key.as_str()) {
                    if value != "false" && !(name == "option" && key == "selected") {
                        shown.push((key, ""));
                    }
                } else {
                    shown.push((key, value));
                }
            }
            shown.sort_by(|a, b| a.0.cmp(b.0));
            let rendered: String = shown
                .iter()
                .map(|(key, value)| {
                    if BOOLEAN.contains(key) && value.is_empty() {
                        format!(" {key}")
                    } else {
                        format!(" {key}={}", quote(value))
                    }
                })
                .collect();
            out.push(format!("{pad}<{name}{rendered}>"));
            for child in merged(children) {
                lines(&child, depth + 1, out);
            }
        }
    }
}

/// The canonical lines of the first element named by `id` and everything
/// below it, with the native-overlay row cut out.
fn host_lines(html: &str) -> Vec<String> {
    fn find<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
        for node in nodes {
            if let Node::Element {
                attrs, children, ..
            } = node
            {
                if attrs.iter().any(|(key, value)| key == "id" && value == id) {
                    return Some(node);
                }
                if let Some(found) = find(children, id) {
                    return Some(found);
                }
            }
        }
        None
    }
    let tree = parse(html);
    let host = find(&tree, "overlay-cards-host").expect("the card host renders");
    let mut out = Vec::new();
    lines(host, 0, &mut out);
    cut_native_row(out)
}

/// Drops the lines of `#overlay-renderer`, the native switch the old page
/// does not have, and of everything below it.
fn cut_native_row(all: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip: Option<usize> = None;
    for line in all {
        let depth = line.len() - line.trim_start().len();
        if let Some(cut) = skip {
            if depth > cut {
                continue;
            }
            skip = None;
        }
        if line.trim_start().starts_with('<') && line.contains("id=\"overlay-renderer\"") {
            skip = Some(depth);
            continue;
        }
        out.push(line);
    }
    out
}

// ---- rendering ------------------------------------------------------------------------------------

fn render<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let mut dom = VirtualDom::new_with_props(move |_| component(), ());
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// The settings context the panel reads: the state (seeded with stored
/// values), the log and the settings signals.
fn panel(
    entries: Vec<(&'static str, &'static str)>,
    setup: impl Fn(&AppState, &AppHost) + Clone + 'static,
) -> String {
    render(move || {
        let state = use_hook(AppState::new);
        {
            let mut prefs = state.prefs();
            prefs.set(PrefStore::with_snapshot("main", entries.clone()));
        }
        use_context_provider(|| state.clone());
        provide_diagnostic_log();
        use_context_provider(SettingsSignals::new);
        let host = AppHost::new(state.clone(), use_context::<DiagLog>());
        setup(&state, &host);
        rsx! { OverlayPanel { hidden: Vec::new() } }
    })
}

fn unbound(_: &AppState, _: &AppHost) {}

/// The page after the binding with every default and a webview that speaks,
/// like the page the golden comes from.
fn bound(state: &AppState, host: &AppHost) {
    bound_without_speech(state, host);
    state.overlay.set_facts(|facts| facts.speech = true);
}

/// The page after the binding with every default: the master on, the
/// loading-screen switches on, the heal relic off, the tracker disabled. The
/// speech probe has not answered.
fn bound_without_speech(state: &AppState, host: &AppHost) {
    state.overlay.modify(|model| {
        model.control.control.accept(&json!({ "enabled": true, "revision": 0 }));
        model.jungle.hydrate(
            Ok(&json!({
                "schemaVersion": 1, "revision": 0, "sessionKey": null, "gameTime": null, "status": "disabled",
                "reason": null,
                "config": { "enabled": false, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
                "observedAtUnixMs": 0, "geometry": null, "jungler": null, "probability": null, "sighting": null,
            })),
            0.0,
        );
    });
    runtime::bind(host);
    let relics: Vec<Value> = (1..=4)
        .map(|i| json!({ "id": format!("heal:{i}"), "state": "unknown", "pickupGameTime": null, "nextSpawnGameTime": null, "assumption": null }))
        .collect();
    let off = json!({
        "schemaVersion": 1, "revision": 0, "sessionKey": null, "status": "off", "reason": null,
        "observedAtUnixMs": null, "relics": relics,
    });
    let prefs = state.prefs();
    state.overlay.modify(|model| {
        model.relic_snapshot(&off, &prefs.peek());
        if let Some(number) = model.loadscreen.begin_enabled_hydration() {
            let reply = json!(true);
            let companion_core::overlay_cards::model::OverlayModel {
                loadscreen,
                records,
                ..
            } = model;
            loadscreen.finish_enabled_hydration(&mut records[6], number, Ok(&reply));
        }
        model.loadscreen.begin_live_hydration();
        let companion_core::overlay_cards::model::OverlayModel {
            loadscreen,
            records,
            ..
        } = model;
        loadscreen.finish_live_hydration(&mut records[6], Ok((&json!(true), &json!(true))));
        model.confirmed_update(6, &prefs.peek());
    });
}

fn compare(actual: Vec<String>, expected: Vec<String>, what: &str) {
    let first = actual
        .iter()
        .zip(&expected)
        .position(|(got, want)| got != want);
    if let Some(index) = first {
        let from = index.saturating_sub(3);
        panic!(
            "{what}: line {index} differs\n  actual:   {}\n  expected: {}\n  before:   {:?}",
            actual[index],
            expected[index],
            &actual[from..index]
        );
    }
    assert_eq!(actual.len(), expected.len(), "{what}: number of lines");
}

#[test]
fn the_unbound_panel_renders_the_tree_of_the_old_page() {
    let html = panel(Vec::new(), unbound);
    let actual = host_lines(&html);
    assert!(
        actual.len() > 1300,
        "the whole tree renders: {} lines",
        actual.len()
    );
    compare(actual, lines_of(&golden("tree/unbound")), "unbound tree");
}

#[test]
fn the_bound_panel_renders_the_tree_of_the_old_page() {
    let html = panel(Vec::new(), bound);
    let actual = host_lines(&html);
    assert!(
        actual.len() > 1300,
        "the whole tree renders: {} lines",
        actual.len()
    );
    compare(actual, lines_of(&golden("tree/bound")), "bound tree");
}

// ---- texts ---------------------------------------------------------------------------------------

/// The text content of a node, the native-overlay row left out.
fn text_content(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => out.push_str(text),
        Node::Element {
            attrs, children, ..
        } => {
            if attrs
                .iter()
                .any(|(key, value)| key == "id" && value == "overlay-renderer")
            {
                return;
            }
            for child in children {
                text_content(child, out);
            }
        }
    }
}

/// The text of every `section.card` of the host, in DOM order.
fn card_texts(html: &str) -> Vec<String> {
    fn collect(node: &Node, out: &mut Vec<String>) {
        if let Node::Element {
            name,
            attrs,
            children,
        } = node
        {
            let is_card = name == "section"
                && attrs.iter().any(|(key, value)| {
                    key == "class" && value.split_whitespace().any(|c| c == "card")
                });
            if is_card {
                let mut text = String::new();
                text_content(node, &mut text);
                out.push(text);
                return;
            }
            for child in children {
                collect(child, out);
            }
        }
    }
    let mut out = Vec::new();
    for node in &parse(html) {
        collect(node, &mut out);
    }
    out
}

fn with_lang(lang: &'static str) -> Vec<(&'static str, &'static str)> {
    vec![("uiLang_v1", lang)]
}

#[test]
fn every_card_says_what_the_old_page_says_in_every_language() {
    for lang in ["en", "de", "es", "ko", "fr"] {
        for (state, setup) in [
            ("unbound", unbound as fn(&AppState, &AppHost)),
            ("bound", bound),
        ] {
            let html = panel(with_lang(lang), setup);
            let actual = card_texts(&html);
            let expected: Vec<String> = golden(&format!("texts/{state}/{lang}"))
                .as_array()
                .expect("texts")
                .iter()
                .map(|text| text.as_str().expect("a text").to_owned())
                .collect();
            assert_eq!(
                actual.len(),
                expected.len(),
                "{state}/{lang}: thirteen cards"
            );
            for (index, (got, want)) in actual.iter().zip(&expected).enumerate() {
                assert_eq!(got, want, "{state}/{lang}: card {index}");
            }
        }
    }
}

// ---- states ---------------------------------------------------------------------------------------

fn find_node<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
    for node in nodes {
        if let Node::Element {
            attrs, children, ..
        } = node
        {
            if attrs.iter().any(|(key, value)| key == "id" && value == id) {
                return Some(node);
            }
            if let Some(found) = find_node(children, id) {
                return Some(found);
            }
        }
    }
    None
}

fn attr<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    match node {
        Node::Element { attrs, .. } => attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str()),
        Node::Text(_) => None,
    }
}

fn has(node: &Node, name: &str) -> bool {
    attr(node, name).is_some_and(|value| value != "false")
}

fn text_of_node(node: &Node) -> String {
    let mut text = String::new();
    text_content(node, &mut text);
    text
}

/// Renders the bound panel over stored values and looks things up by id.
struct Page {
    tree: Vec<Node>,
}

impl Page {
    fn bound(entries: Vec<(&'static str, &'static str)>) -> Self {
        Self {
            tree: parse(&panel(entries, bound)),
        }
    }

    fn with(entries: Vec<(&'static str, &'static str)>, setup: fn(&AppState, &AppHost)) -> Self {
        Self {
            tree: parse(&panel(entries, setup)),
        }
    }

    fn node(&self, id: &str) -> &Node {
        find_node(&self.tree, id).unwrap_or_else(|| panic!("#{id} renders"))
    }
}

#[test]
fn stored_switch_values_decide_each_switch_with_the_getters_of_the_old_page() {
    // Default-on switches are off only at "0"; default-off ones are on only at "1".
    let page = Page::bound(vec![
        ("itemProgress_v1", "0"),
        ("skills_v1", "garbage"),
        ("timers_v1", "0"),
        ("mayhemTier_v1", "1"),
        ("wards_v1", "true"),
        ("jungleRoute_v1", "1"),
    ]);
    let expected = [
        ("item-progress-toggle", false),
        ("skills-toggle", true),
        ("itemdiff-toggle", true),
        ("timers-toggle", false),
        ("inhibitors-toggle", true),
        ("mayhem-toggle", true),
        ("wards-toggle", false),
        ("jungle-route-toggle", true),
    ];
    for (id, on) in expected {
        assert_eq!(has(page.node(id), "checked"), on, "#{id}");
    }
    assert_eq!(
        attr(page.node("overlay-card-timers"), "data-state"),
        Some("disabled")
    );
    assert_eq!(
        text_of_node(page.node("overlay-card-timers-status")),
        "Disabled"
    );
    // The checklist counts what is on: skills, item difference, inhibitors,
    // augments, the route and the loading screen.
    assert_eq!(
        text_of_node(page.node("overlay-preflight-modules")),
        "OK6 overlay modules enabled"
    );
}

#[test]
fn stored_details_decide_the_rows_the_slider_and_the_radios() {
    let page = Page::bound(vec![
        (
            "overlayHold_v1",
            r#"{"skills":{"mode":"always","key":"X"},"timers":{"mode":"hold","key":"V"}}"#,
        ),
        ("overlayOpacity_v1", "75"),
        ("overlayItemMode_v1", "icon"),
        ("lsField_kda", "0"),
        ("buildHotkeys_v1", r#"{"previous":"F5","next":"F6"}"#),
        ("overlayRenderer_v1", "native"),
        (
            "loadingCalibration_v1",
            r#"{"enabled":true,"scale":150,"x":12.5,"y":-20}"#,
        ),
    ]);
    // A row in "always" mode shows its key but cannot change it.
    let skills_row = find_row(&page, "skills");
    assert_eq!(select_value_of(skills_row, "hold-mode"), "always");
    assert_eq!(select_value_of(skills_row, "hold-key"), "X");
    assert!(has(select_of(skills_row, "hold-key"), "disabled"));
    let timers_row = find_row(&page, "timers");
    assert_eq!(select_value_of(timers_row, "hold-key"), "V");
    assert!(!has(select_of(timers_row, "hold-key"), "disabled"));
    assert_eq!(attr(page.node("ov-alpha"), "value"), Some("75"));
    assert_eq!(text_of_node(page.node("ov-alpha-val")), "75");
    assert!(text_of_node(page.node("overlay-inline-preview")).ends_with("· 75%"));
    assert_eq!(
        attr(page.node("overlay-inline-preview"), "style"),
        Some("background-color: rgba(0, 0, 0, 0.75);")
    );
    let radios = radios(&page);
    assert_eq!(
        radios,
        [("name".to_owned(), false), ("icon".to_owned(), true)]
    );
    assert!(!has(field_input(&page, "kda"), "checked"));
    assert!(has(field_input(&page, "rank"), "checked"));
    assert_eq!(
        attr(page.node("build-hotkey-previous"), "value"),
        Some("F5")
    );
    assert_eq!(attr(page.node("build-hotkey-next"), "value"), Some("F6"));
    assert!(has(page.node("overlay-renderer-native"), "checked"));
    assert!(has(page.node("ls-calibration-on"), "checked"));
    assert_eq!(
        attr(page.node("ls-calibration-scale"), "value"),
        Some("150")
    );
    assert_eq!(text_of_node(page.node("ls-calibration-x-value")), "12.5%");
    assert_eq!(text_of_node(page.node("ls-calibration-y-value")), "-20%");
}

/// The nodes of a hold row by panel id.
fn find_row<'a>(page: &'a Page, panel: &str) -> &'a Node {
    fn walk<'a>(nodes: &'a [Node], panel: &str) -> Option<&'a Node> {
        for node in nodes {
            if let Node::Element { children, .. } = node {
                if attr(node, "class") == Some("hold-row")
                    && attr(node, "data-panel") == Some(panel)
                {
                    return Some(node);
                }
                if let Some(found) = walk(children, panel) {
                    return Some(found);
                }
            }
        }
        None
    }
    walk(&page.tree, panel).unwrap_or_else(|| panic!("the {panel} hold row renders"))
}

fn select_of<'a>(row: &'a Node, class: &str) -> &'a Node {
    match row {
        Node::Element { children, .. } => children
            .iter()
            .find(|child| attr(child, "class") == Some(class))
            .unwrap_or_else(|| panic!("a {class} select")),
        Node::Text(_) => panic!("an element"),
    }
}

fn select_value_of(row: &Node, class: &str) -> String {
    attr(select_of(row, class), "value")
        .unwrap_or_default()
        .to_owned()
}

fn radios(page: &Page) -> Vec<(String, bool)> {
    fn walk(nodes: &[Node], out: &mut Vec<(String, bool)>) {
        for node in nodes {
            if let Node::Element { children, .. } = node {
                if attr(node, "name") == Some("ovitem") {
                    out.push((
                        attr(node, "value").unwrap_or_default().to_owned(),
                        has(node, "checked"),
                    ));
                }
                walk(children, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(&page.tree, &mut out);
    out
}

fn field_input<'a>(page: &'a Page, field: &str) -> &'a Node {
    fn walk<'a>(nodes: &'a [Node], field: &str) -> Option<&'a Node> {
        for node in nodes {
            if let Node::Element { children, .. } = node {
                if attr(node, "data-field") == Some(field) {
                    return Some(node);
                }
                if let Some(found) = walk(children, field) {
                    return Some(found);
                }
            }
        }
        None
    }
    walk(&page.tree, field).expect("a loading field switch")
}

#[test]
fn a_card_in_the_middle_of_a_write_shows_the_confirmed_state_busy_and_locked() {
    let page = Page::with(Vec::new(), |state, host| {
        bound(state, host);
        state.overlay.modify(|model| {
            model.records[0].begin_change();
            model.records[1].begin_change();
            model.records[1].finish_change(Err(()), || Some(true));
        });
    });
    let busy = page.node("item-progress-toggle");
    assert!(has(busy, "checked") && has(busy, "disabled"));
    assert_eq!(attr(busy, "aria-busy"), Some("true"));
    assert_eq!(
        attr(page.node("overlay-card-items"), "data-state"),
        Some("busy")
    );
    assert_eq!(
        text_of_node(page.node("overlay-card-items-status")),
        "Saving… — Enabled"
    );
    // A failed write keeps the confirmed state and puts the failure on the switch.
    let failed = page.node("skills-toggle");
    assert!(has(failed, "checked") && !has(failed, "disabled"));
    assert_eq!(attr(failed, "title"), Some("Could not save this setting."));
    assert_eq!(
        attr(failed, "data-i18n-title"),
        Some("settings.overlay.cards.failed")
    );
    assert_eq!(
        attr(page.node("overlay-card-skills"), "data-error"),
        Some("true")
    );
    assert_eq!(
        text_of_node(page.node("overlay-card-skills-status")),
        "Enabled — Could not save this setting."
    );
}

#[test]
fn the_master_state_decides_the_status_the_buttons_and_the_checklist() {
    let page = Page::with(Vec::new(), |state, host| {
        bound(state, host);
        state.overlay.modify(|model| {
            model
                .control
                .accept(&json!({ "enabled": false, "revision": 2 }));
            model.control.move_mode(&json!({ "on": true }));
        });
    });
    assert!(!has(page.node("overlay-master-toggle"), "checked"));
    assert_eq!(
        text_of_node(page.node("overlay-master-status")),
        "Overlays off · Live views remain available"
    );
    assert!(has(page.node("ov-move"), "disabled") && has(page.node("ov-preview"), "disabled"));
    assert_eq!(
        text_of_node(page.node("ov-move")),
        "Move overlay",
        "a master that is off cancels the move mode"
    );
    assert_eq!(
        attr(page.node("overlay-preflight-result"), "class"),
        Some("preflight-status off")
    );

    let page = Page::with(Vec::new(), |state, host| {
        bound(state, host);
        state
            .overlay
            .modify(|model| model.control.move_mode(&json!({ "on": true })));
    });
    assert_eq!(text_of_node(page.node("ov-move")), "Save position");
}

/// The node `id` inside the node `parent` of a rendered tree.
fn node_in<'a>(tree: &'a [Node], parent: &str, id: &str) -> &'a Node {
    let parent_node = find_node(tree, parent).unwrap_or_else(|| panic!("#{parent} renders"));
    match parent_node {
        Node::Element { children, .. } => {
            find_node(children, id).unwrap_or_else(|| panic!("#{id} renders inside #{parent}"))
        }
        Node::Text(_) => panic!("#{parent} is an element"),
    }
}

fn timers_index() -> usize {
    CARDS
        .iter()
        .position(|card| card.id == "timers")
        .expect("the timers card is in the registry")
}

/// The timers card with its details opened or closed the way the customize
/// button of the page flips them: the disclosure signal is the panel's, here set
/// by the test.
fn timers_card(open: bool, setup: impl Fn(&AppState, &AppHost) + Clone + 'static) -> Vec<Node> {
    let index = timers_index();
    parse(&render(move || {
        let state = use_hook(AppState::new);
        {
            let mut prefs = state.prefs();
            prefs.set(PrefStore::with_snapshot("main", Vec::<(&str, &str)>::new()));
        }
        use_context_provider(|| state.clone());
        provide_diagnostic_log();
        use_context_provider(SettingsSignals::new);
        let host = AppHost::new(state.clone(), use_context::<DiagLog>());
        setup(&state, &host);
        let mut flags = vec![false; CARDS.len()];
        flags[index] = open;
        use_context_provider(|| Disclosures(Signal::new(flags)));
        let lang = state.lang();
        rsx! { OverlayCard { index, hidden: false, lang, bound: true } }
    }))
}

#[test]
fn the_timers_entry_opens_and_closes_only_the_companion_move_mode() {
    // Closed, like the details of the old page: the entry sits in the timers
    // card of the settings surface, but only the card shows.
    let closed = timers_card(false, bound);
    let details = find_node(&closed, "overlay-card-timers-details").expect("the timers details");
    assert!(has(details, "hidden"), "the details start closed");
    let entry = node_in(&closed, "overlay-card-timers-details", "minimap-mode");
    assert_eq!(text_of_node(entry), "Minimap & manual timers");

    // Opened through the disclosure the customize button flips: the entry shows,
    // it is ready, and it asks for the Companion's own move mode — the same
    // action as `#ov-move`, not the preview and not a control of the game.
    let opened = timers_card(true, bound);
    let details = find_node(&opened, "overlay-card-timers-details").expect("the timers details");
    assert!(!has(details, "hidden"), "the details are open");
    let entry = node_in(&opened, "overlay-card-timers-details", "minimap-mode");
    assert!(
        !has(entry, "disabled"),
        "the bound master lets the entry act"
    );
    assert_eq!(TIMER_ENTRY, ActionKind::Move);
    assert_eq!(TIMER_ENTRY.command(), "set_overlay_move_mode");
    assert_eq!(TIMER_ENTRY.args(true), json!({ "enable": true }));

    // The mode the entry opened is the Companion's move mode on the control
    // row: the move button asks to save, the preview stays off.
    let moving = Page::with(Vec::new(), |state, host| {
        bound(state, host);
        state
            .overlay
            .modify(|model| model.control.move_mode(&json!({ "on": true })));
    });
    assert_eq!(text_of_node(moving.node("ov-move")), "Save position");
    assert_eq!(text_of_node(moving.node("ov-preview")), "Show preview");

    // Closing it again returns to the previous surface: the move button reads
    // the way it did before the entry was used.
    let back = Page::with(Vec::new(), |state, host| {
        bound(state, host);
        state
            .overlay
            .modify(|model| model.control.move_mode(&json!({ "on": true })));
        state
            .overlay
            .modify(|model| model.control.move_mode(&json!({ "on": false })));
    });
    assert_eq!(text_of_node(back.node("ov-move")), "Move overlay");
    assert_eq!(text_of_node(back.node("ov-preview")), "Show preview");
}

#[test]
fn the_heal_card_follows_the_relic_snapshot_and_the_jungler_card_the_tracker() {
    let page = Page::with(Vec::new(), |state, host| {
        bound(state, host);
        let relics: Vec<Value> = (1..=4)
            .map(|i| json!({ "id": format!("heal:{i}"), "state": "unknown", "pickupGameTime": null, "nextSpawnGameTime": null, "assumption": null }))
            .collect();
        let waiting = json!({
            "schemaVersion": 1, "revision": 3, "sessionKey": null, "status": "waiting", "reason": "not_foreground",
            "observedAtUnixMs": null, "relics": relics,
        });
        let prefs = state.prefs();
        state.overlay.modify(|model| {
            model.relic_snapshot(&waiting, &prefs.peek());
            let mut tracker = json!({
                "schemaVersion": 1, "revision": 5, "sessionKey": null, "gameTime": null, "status": "waiting_game",
                "reason": null,
                "config": { "enabled": true, "heatmapEnabled": false, "calloutsEnabled": true, "lostAfterSeconds": 20 },
                "observedAtUnixMs": 0, "geometry": null, "jungler": null, "probability": null, "sighting": null,
            });
            tracker["revision"] = json!(5);
            model.jungle.accept(&tracker, 0.0);
            model.confirmed_update(9, &prefs.peek());
            model.confirmed_update(7, &prefs.peek());
        });
    });
    assert!(has(page.node("relic-enabled"), "checked"));
    assert_eq!(
        text_of_node(page.node("relic-status")),
        "Waiting for a supported match — Game window is not visible in the foreground."
    );
    let jungle = page.node("jungle-enabled");
    assert!(has(jungle, "checked") && !has(jungle, "disabled"));
    assert!(!has(page.node("jungle-heatmap"), "checked"));
    assert_eq!(attr(page.node("jungle-lost-after"), "value"), Some("20"));
    assert_eq!(text_of_node(page.node("jungle-lost-after-val")), "20");
}

#[test]
fn the_spoken_callouts_are_unavailable_until_the_webview_says_it_can_speak() {
    // The probe has not answered (or the webview cannot speak): the hint shows
    // and the slider stays locked, although the callouts are on.
    let page = Page::with(Vec::new(), bound_without_speech);
    assert!(has(page.node("jungle-callouts"), "checked"));
    assert_eq!(
        text_of_node(page.node("jungle-callouts-status")),
        "Voice callouts are spoken in the overlay window; check that this system provides a speech voice."
    );
    assert!(has(page.node("jungle-lost-after"), "disabled"));
    let page = Page::bound(Vec::new());
    assert_eq!(text_of_node(page.node("jungle-callouts-status")), "");
    assert!(!has(page.node("jungle-lost-after"), "disabled"));
}

#[test]
fn the_search_hides_cards_by_their_position_and_keeps_the_markup() {
    let html = render(|| {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        provide_diagnostic_log();
        use_context_provider(SettingsSignals::new);
        let mut hidden = vec![false; 13];
        hidden[0] = true;
        hidden[3] = true;
        hidden[12] = true;
        rsx! { OverlayPanel { hidden } }
    });
    let tree = parse(&html);
    for (id, expect) in [
        ("overlay-globals", true),
        ("overlay-card-items", false),
        ("overlay-card-itemdiff", true),
        ("overlay-card-jungle-route", false),
        ("overlay-card-fullscreen", true),
    ] {
        let node = find_node(&tree, id).unwrap_or_else(|| panic!("#{id}"));
        assert_eq!(has(node, "hidden"), expect, "#{id}");
        assert_eq!(
            attr(node, "data-search-hidden"),
            expect.then_some("1"),
            "#{id}"
        );
    }
}

#[test]
fn the_fullscreen_card_is_information_only_and_its_buttons_wait_for_the_binding() {
    let unbound_page = Page::with(Vec::new(), unbound);
    let card = unbound_page.node("overlay-card-fullscreen");
    assert_eq!(attr(card, "data-overlay-info"), Some("true"));
    for id in [
        "fullscreen-check",
        "fullscreen-apply-borderless",
        "fullscreen-restore",
    ] {
        assert!(
            has(unbound_page.node(id), "disabled"),
            "#{id} is off before the binding"
        );
    }
    let page = Page::bound(Vec::new());
    for id in [
        "fullscreen-check",
        "fullscreen-apply-borderless",
        "fullscreen-restore",
    ] {
        assert!(!has(page.node(id), "disabled"), "#{id}");
    }
    // No switch, no hold row, no disclosure.
    let mut inputs = 0;
    fn count(node: &Node, inputs: &mut usize) {
        if let Node::Element { name, children, .. } = node {
            if ["input", "select"].contains(&name.as_str()) {
                *inputs += 1;
            }
            for child in children {
                count(child, inputs);
            }
        }
    }
    count(card, &mut inputs);
    assert_eq!(inputs, 0);
}

#[test]
fn every_illustration_node_has_one_preview_class_and_no_colour_attribute() {
    let tree = parse(&panel(Vec::new(), unbound));
    fn walk(node: &Node, svgs: &mut usize) {
        if let Node::Element {
            name,
            attrs,
            children,
        } = node
        {
            if name == "svg"
                && attrs
                    .iter()
                    .any(|(key, value)| key == "class" && value == "overlay-card-illustration")
            {
                *svgs += 1;
                assert!(attrs
                    .iter()
                    .any(|(key, value)| key == "aria-hidden" && value == "true"));
                assert!(attrs
                    .iter()
                    .any(|(key, value)| key == "focusable" && value == "false"));
                for child in children {
                    if let Node::Element { name, attrs, .. } = child {
                        let class = attrs
                            .iter()
                            .find(|(key, _)| key == "class")
                            .map(|(_, value)| value.as_str())
                            .unwrap_or("");
                        assert_eq!(
                            class
                                .split_whitespace()
                                .filter(|c| c.starts_with("preview-"))
                                .count(),
                            1,
                            "{name} {class}"
                        );
                        for forbidden in ["style", "fill", "stroke", "stroke-dasharray"] {
                            assert!(
                                !attrs.iter().any(|(key, _)| key == forbidden),
                                "{name} carries {forbidden}"
                            );
                        }
                    }
                }
            }
            for child in children {
                walk(child, svgs);
            }
        }
    }
    let mut svgs = 0;
    for node in &tree {
        walk(node, &mut svgs);
    }
    assert_eq!(svgs, 12, "eleven cards and the fullscreen card");
}

// ---- the populated preview ------------------------------------------------------------------------

fn find_class<'a>(nodes: &'a [Node], class: &str) -> Option<&'a Node> {
    for node in nodes {
        if let Node::Element {
            attrs, children, ..
        } = node
        {
            if attrs
                .iter()
                .any(|(key, value)| key == "class" && value.split(' ').any(|part| part == class))
            {
                return Some(node);
            }
            if let Some(found) = find_class(children, class) {
                return Some(found);
            }
        }
    }
    None
}

fn node_lines(node: &Node) -> Vec<String> {
    let mut out = Vec::new();
    lines(node, 0, &mut out);
    out
}

/// The preview box, a separator, the diagram, its example and the status line,
/// like the oracle's `previewLines`.
fn preview_lines(html: &str) -> Vec<String> {
    let tree = parse(html);
    let mut out = node_lines(find_node(&tree, "overlay-inline-preview").expect("the preview box"));
    out.push("--".to_owned());
    out.extend(node_lines(
        find_class(&tree, "hotkey-diagram").expect("the diagram"),
    ));
    out.extend(node_lines(
        find_class(&tree, "hk-example").expect("the example"),
    ));
    out.extend(node_lines(
        find_node(&tree, "build-hotkeys-status").expect("the status"),
    ));
    out
}

/// The oracle's preview case replayed into the model, then rendered.
fn preview_page(id: &str) -> Vec<String> {
    use companion_core::items::{ItemContext, ItemDb};
    use companion_core::overlay_cards::preview::Page;
    use std::rc::Rc;

    let text = include_str!("../../companion-core/tests/golden/overlay_cards.json");
    let file: Value = serde_json::from_str(text).expect("the golden parses");
    let case = file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("golden case {id}"));
    let wire = case["args"][1].clone();
    let expected = lines_of(
        &case["result"]
            .as_array()
            .expect("steps")
            .last()
            .expect("a step")["lines"],
    );

    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/companion-core/tests/fixtures/items-preview-16.18.1.json"
    ))
    .expect("the preview catalog");
    let db = Rc::new(
        ItemDb::from_data_dragon(
            &fixture["dataDragon"],
            Some(&fixture["evidence"]),
            "16.18.1",
            "en_US",
        )
        .expect("the catalog normalizes")
        .with_versions(Some("16.18.1".to_owned()), Some("16.18.1".to_owned())),
    );
    // The stored values are static strings for the panel's snapshot.
    let leak = |text: &str| -> &'static str { Box::leak(text.to_owned().into_boxed_str()) };
    let mut entries: Vec<(&'static str, &'static str)> = wire["values"]
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(key, value)| (leak(key), leak(value.as_str().expect("a stored string"))))
                .collect()
        })
        .unwrap_or_default();
    entries.push(("uiLang_v1", leak(wire["lang"].as_str().unwrap_or("en"))));
    let html = panel(entries, move |state, host| {
        bound(state, host);
        let mut page = Page::default();
        if wire["items"] == json!(true) {
            page.db = Some(db.clone());
        }
        let prefs = state.prefs();
        let store = prefs.peek().clone();
        state
            .overlay
            .modify(|model| model.set_preview_page(page.clone()));
        for op in wire["ops"].as_array().expect("ops") {
            match op["op"].as_str().expect("an op") {
                "page" => {
                    let patch = &op["page"];
                    if let Some(owned) = patch.get("owned") {
                        page.owned = owned
                            .as_array()
                            .expect("ids")
                            .iter()
                            .filter_map(Value::as_i64)
                            .collect();
                    }
                    if let Some(builds) = patch.get("builds") {
                        page.builds_context = ItemContext::from_json(builds);
                    }
                    if let Some(context) = patch.get("match") {
                        page.match_context =
                            (!context.is_null()).then(|| ItemContext::from_json(context));
                    }
                    if let Some(champion) = patch.get("recChampId") {
                        page.champion_id = champion.as_i64();
                    }
                    if let Some(live) = patch.get("liveChampion") {
                        page.live_champion = live.as_str().map(str::to_owned);
                    }
                    state
                        .overlay
                        .modify(|model| model.set_preview_page(page.clone()));
                }
                "gold" => {
                    let gold = op["gold"].as_f64().unwrap_or(0.0);
                    state
                        .overlay
                        .modify(|model| model.gold_target(gold, &store));
                }
                "inline" => state.overlay.modify(|model| model.render_preview(&store)),
                "cycle" => {
                    if state.overlay.peek(|model| model.preview.frame().can_cycle) {
                        let direction = op["dir"].as_i64().expect("a direction");
                        runtime::cycle_preview(host, direction);
                    }
                }
                other => panic!("the SSR replay has no op {other}"),
            }
        }
    });
    let actual = preview_lines(&html);
    compare(actual, expected, id);
    Vec::new()
}

#[test]
fn the_populated_preview_renders_the_dom_of_the_old_page() {
    for id in [
        "preview/build-target",
        "preview/gold-and-progress",
        "preview/components-owned",
        "preview/favorite-and-hold-note",
        "preview/a-recipe-with-one-component-twice",
        "preview/cycle-forward-and-wrap",
        "preview/a-live-tick-replaces-the-preview-but-the-cycle-goes-on",
        "preview/everything-bought",
        "preview/a-lost-target-keeps-the-example-line",
        "preview/language-de",
        "preview/language-ko",
    ] {
        preview_page(id);
    }
}
