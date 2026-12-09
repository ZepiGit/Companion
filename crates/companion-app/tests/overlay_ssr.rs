//! SSR oracle for the overlay settings. The golden file
//! `companion-core/tests/golden/overlay_cards.json` holds the DOM the real
//! ui/overlay-cards.js leaves in `#overlay-cards-host` as canonical lines (one
//! per node, attributes in name order); the components must render the same
//! tree, element for element, before and after the cards are bound.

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
/// below it.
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

/// The text content of a node.
fn text_content(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => out.push_str(text),
        Node::Element { children, .. } => {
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
fn retired_renderer_values_do_not_change_overlay_settings() {
    let expected = host_lines(&panel(vec![], bound));
    for value in ["webview", "native", "", "unexpected", "{not-json"] {
        let actual = host_lines(&panel(vec![("overlayRenderer_v1", value)], bound));
        assert_eq!(actual, expected, "retired renderer value {value:?}");
    }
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
    let itemdiff_row = find_row(&page, "itemdiff");
    assert_eq!(select_value_of(itemdiff_row, "hold-key"), "Tab");
    assert!(!has_class(itemdiff_row, "hold-mode"));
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

fn has_class(row: &Node, class: &str) -> bool {
    match row {
        Node::Element { children, .. } => children
            .iter()
            .any(|child| attr(child, "class") == Some(class)),
        Node::Text(_) => false,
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
fn the_jungle_settings_match_the_extended_golden_in_every_language() {
    for lang in ["en", "de", "es", "ko", "fr"] {
        for (state, setup) in [
            ("unbound", unbound as fn(&AppState, &AppHost)),
            ("bound", bound),
        ] {
            let html = panel(with_lang(lang), setup);
            let actual = card_texts(&html);
            let expected = golden(&format!("texts/{state}/{lang}"));
            let index = CARDS.iter().position(|card| card.id == "jungler").unwrap() + 1;
            assert_eq!(
                actual[index],
                expected[index].as_str().unwrap(),
                "{state}/{lang}: jungle text"
            );
            if lang == "en" {
                let tree = parse(&html);
                let control = find_node(&tree, "jungle-active-until-control").unwrap();
                let mut actual = Vec::new();
                lines(control, 4, &mut actual);
                let expected = lines_of(&golden(&format!("tree/{state}")));
                let start = expected
                    .iter()
                    .position(|line| line.contains("<div id=\"jungle-active-until-control\">"))
                    .unwrap();
                compare(
                    actual.clone(),
                    expected[start..start + actual.len()].to_vec(),
                    "minute control tree",
                );
            }
        }
    }
}

#[test]
fn the_jungle_minute_control_is_localized_and_follows_config_availability() {
    for (lang, label, whole, status) in [
        (
            "en",
            "Active until minute",
            "Whole game",
            "Tracker off from minute 15.",
        ),
        (
            "de",
            "Aktiv bis Minute",
            "Ganzes Spiel",
            "Tracker aus ab Minute 15.",
        ),
        (
            "es",
            "Activo hasta el minuto",
            "Toda la partida",
            "Rastreador desactivado desde el minuto 15.",
        ),
        (
            "ko",
            "활성 종료 시점 (분)",
            "게임 내내",
            "15분부터 추적기가 꺼집니다.",
        ),
    ] {
        let page = Page::with(with_lang(lang), |state, host| {
            bound(state, host);
            state.overlay.modify(|model| {
                let snapshot = json!({
                    "schemaVersion": 1, "revision": 9, "sessionKey": "game", "gameTime": 900,
                    "status": "time_limit", "reason": null,
                    "config": {"enabled": true, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15, "activeUntilMinute": 15},
                    "observedAtUnixMs": 0, "geometry": null, "jungler": null, "probability": null, "sighting": null
                });
                model.jungle.accept(&snapshot, 0.0);
            });
        });
        assert!(text_of_node(page.node("jungle-active-until-control")).contains(label));
        assert!(text_of_node(page.node("jungle-active-until")).contains(whole));
        assert_eq!(attr(page.node("jungle-active-until"), "value"), Some("15"));
        assert!(!has(page.node("jungle-active-until"), "disabled"));
        let body = companion_app::live::jungle_card::card_body(
            Some(&json!({"status": "time_limit", "config": {"activeUntilMinute": 15}})),
            None,
            match lang {
                "de" => companion_core::i18n::Lang::De,
                "es" => companion_core::i18n::Lang::Es,
                "ko" => companion_core::i18n::Lang::Ko,
                _ => companion_core::i18n::Lang::En,
            },
        );
        assert_eq!(body.detail, status);
        assert!(body.name.is_none());
    }
    let unknown = Page::with(Vec::new(), unbound);
    assert!(has(unknown.node("jungle-active-until"), "disabled"));
    let whole = Page::bound(Vec::new());
    assert_eq!(attr(whole.node("jungle-active-until"), "value"), Some(""));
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

// ---- W2 and preview texts, in every language ------------------------------------------------

/// The embedded translation catalog as shipped: the per-language tests read
/// `assets/i18n.json` directly, because the lookup falls back to English and
/// would hide a language that has no text of its own.
fn catalog() -> Value {
    serde_json::from_str(include_str!("../../companion-core/assets/i18n.json"))
        .expect("the embedded catalog parses")
}

/// One translation of the catalog, trimmed; empty when the key or the language
/// has none.
fn translated(catalog: &Value, key: &str, lang: &str) -> String {
    catalog[key][lang]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// `overlay-w2-contracts.test.mjs` "every W2 i18n key exists in en/de/es/ko and
/// reason codes never leak raw": the wards, item-diff and relic texts of the
/// overlay windows and the card keys of the settings page have a text in all
/// four languages, and a relic reason translates its code instead of echoing
/// it.
#[test]
fn every_w2_key_exists_in_the_four_languages() {
    use companion_core::i18n::{has_key, t, Lang};

    let catalog = catalog();
    for key in [
        "overlay.panel.wards",
        "overlay.panel.inhibitors",
        "overlay.panel.aramHeal",
        "overlay.inhibitors.limitations",
        "overlay.wards.hint",
        "overlay.wards.limitations",
        "overlay.wards.unknown",
        "overlay.wards.untrackable",
        "overlay.wards.used",
        "overlay.itemdiff.ally",
        "overlay.itemdiff.difference",
        "overlay.itemdiff.emptySlot",
        "overlay.itemdiff.enemy",
        "overlay.itemdiff.incomplete",
        "overlay.itemdiff.kills",
        "overlay.itemdiff.missingData",
        "overlay.itemdiff.trinket",
        "overlay.itemdiff.unknown",
        "overlay.itemdiff.value",
        "overlay.augments.pickRate",
        "relic.enable",
        "relic.enableHint",
        "relic.assumption",
        "relic.holdHint",
        "relic.calibrate",
        "relic.status.off",
        "relic.status.waiting",
        "relic.status.needs_calibration",
        "relic.status.tracking",
        "relic.status.unavailable",
        "relic.reason.calibrationRead",
        "relic.reason.capture",
        "relic.reason.clock",
        "relic.reason.context",
        "relic.reason.foreground",
        "relic.reason.geometry",
        "relic.reason.live",
        "relic.reason.master",
        "relic.reason.platform",
        "relic.reason.stale",
        "relic.reason.unknown",
        "settings.overlay.cards.augmentsDescription",
        "settings.overlay.cards.busy",
        "settings.overlay.cards.customize",
        "settings.overlay.cards.disabled",
        "settings.overlay.cards.enabled",
        "settings.overlay.cards.failed",
        "settings.overlay.cards.inhibitorsDescription",
        "settings.overlay.cards.inhibitorsIllustration",
        "settings.overlay.cards.itemdiffDescription",
        "settings.overlay.cards.itemsDescription",
        "settings.overlay.cards.junglerDescription",
        "settings.overlay.cards.junglerIllustration",
        "settings.overlay.cards.loadscreenDescription",
        "settings.overlay.cards.relicDescription",
        "settings.overlay.cards.relicIllustration",
        "settings.overlay.cards.skillsDescription",
        "settings.overlay.cards.timersDescription",
        "settings.overlay.cards.unknown",
        "settings.overlay.cards.wardsDescription",
        "settings.overlay.cards.wardsIllustration",
        "overlay.timer.lane.top",
        "overlay.timer.lane.mid",
        "overlay.timer.lane.bot",
        "minimap.help",
    ] {
        for lang in ["en", "de", "es", "ko"] {
            assert!(
                !translated(&catalog, key, lang).is_empty(),
                "{key}:{lang} has no text of its own"
            );
        }
        for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko] {
            assert_ne!(t(key, lang), key, "{key} is missing for {lang:?}");
            if let Some(code) = key.strip_prefix("relic.reason.") {
                assert_ne!(
                    t(key, lang),
                    code,
                    "{lang:?} echoes the raw reason code {code}"
                );
            }
        }
    }

    // The one rate label of the augments panel, in the words of the old dict,
    // and the unrated badge every other view still reads.
    assert_eq!(
        ["en", "de", "es", "ko"].map(|lang| translated(
            &catalog,
            "overlay.augments.pickRate",
            lang
        )),
        ["Pick Rate", "Pickrate", "Selección", "선택률"].map(str::to_owned)
    );
    assert!(
        has_key("overlay.augments.badgeUnrated"),
        "the unrated badge label stays for the other views"
    );
    // Only jungle camps can be started by hand, in both wordings of the page.
    assert!(translated(&catalog, "minimap.help", "en")
        .contains("Only jungle camps can be started manually"));
    assert!(translated(&catalog, "minimap.help", "de")
        .contains("Nur Jungle-Camps lassen sich manuell starten"));
    for lang in ["en", "de", "es", "ko"] {
        let help = translated(&catalog, "minimap.help", lang);
        assert!(
            !help.contains("click Start or their marker"),
            "{lang} still points at the removed relic Start button"
        );
        assert!(
            !help.contains("mit Start oder"),
            "{lang} still points at the removed relic Start button"
        );
    }
}

/// `settings-previews.test.mjs` "the shared preview grammar keys exist in
/// en/de/es/ko": every key of the preview grammar — the section, the anchors,
/// the legend columns and the sample tags — has a text in all four languages.
#[test]
fn every_preview_grammar_key_exists_in_the_four_languages() {
    use companion_core::i18n::{t, Lang};

    let catalog = catalog();
    for key in [
        "settings.preview",
        "settings.preview.anchor.aramHeal",
        "settings.preview.anchor.augments",
        "settings.preview.anchor.fullscreen",
        "settings.preview.anchor.inhibitors",
        "settings.preview.anchor.itemdiff",
        "settings.preview.anchor.items",
        "settings.preview.anchor.jungleRoute",
        "settings.preview.anchor.jungler",
        "settings.preview.anchor.loadscreen",
        "settings.preview.anchor.skills",
        "settings.preview.anchor.timers",
        "settings.preview.anchor.wards",
        "settings.preview.augments",
        "settings.preview.illustrative",
        "settings.preview.itemdiff",
        "settings.preview.items",
        "settings.preview.jungleRoute",
        "settings.preview.legend.alsoHere",
        "settings.preview.legend.decreases",
        "settings.preview.legend.difference",
        "settings.preview.legend.enemy",
        "settings.preview.legend.estimate",
        "settings.preview.legend.game",
        "settings.preview.legend.location",
        "settings.preview.legend.mayHide",
        "settings.preview.legend.next",
        "settings.preview.legend.ownWindow",
        "settings.preview.legend.progress",
        "settings.preview.legend.relic",
        "settings.preview.legend.start",
        "settings.preview.legend.tier",
        "settings.preview.loading",
        "settings.preview.next",
        "settings.preview.sampleTag",
        "settings.preview.skills",
        "settings.preview.timers",
        "settings.previewHide",
        "settings.previewSample",
    ] {
        for lang in ["en", "de", "es", "ko"] {
            assert!(
                !translated(&catalog, key, lang).is_empty(),
                "{key}:{lang} has no text of its own"
            );
        }
        for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko] {
            assert_ne!(t(key, lang), key, "{key} is missing for {lang:?}");
        }
    }

    // The legend column is x 14..80 at font size 10, which fits eleven Latin
    // characters; every language the column draws has to stay inside it.
    for key in [
        "settings.preview.legend.alsoHere",
        "settings.preview.legend.decreases",
        "settings.preview.legend.difference",
        "settings.preview.legend.enemy",
        "settings.preview.legend.estimate",
        "settings.preview.legend.game",
        "settings.preview.legend.location",
        "settings.preview.legend.mayHide",
        "settings.preview.legend.next",
        "settings.preview.legend.ownWindow",
        "settings.preview.legend.progress",
        "settings.preview.legend.relic",
        "settings.preview.legend.start",
        "settings.preview.legend.tier",
    ] {
        for lang in ["en", "de", "es"] {
            let label = translated(&catalog, key, lang);
            assert!(
                label.chars().count() <= 11,
                "{key}:{lang} overflows the legend column: {label}"
            );
        }
    }
}

/// `settings-previews.test.mjs` "all card keys exist in en/de/es/ko and no
/// language shows raw keys after I18N.apply and refresh": the language is a
/// signal, so a switch repaints the texts in place — the thirteen cards are
/// not built again (not one listener of the page is recreated), the German
/// texts are the German golden and no element shows its raw key.
#[test]
fn a_language_switch_repaints_the_cards_without_rebuilding_them() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use companion_core::i18n::{has_key, t, Lang};
    use dioxus::dioxus_core::Mutation;

    // The card family of the old page, exactly: the twenty keys of the cards
    // and nothing else, each with its own text in all four languages.
    let catalog = catalog();
    let mut card_keys: Vec<&str> = catalog
        .as_object()
        .expect("the catalog holds entries")
        .keys()
        .map(String::as_str)
        .filter(|key| key.starts_with("settings.overlay.cards."))
        .map(|key| key.trim_start_matches("settings.overlay.cards."))
        .collect();
    card_keys.sort_unstable();
    assert_eq!(
        card_keys,
        [
            "augmentsDescription",
            "busy",
            "customize",
            "disabled",
            "enabled",
            "failed",
            "inhibitorsDescription",
            "inhibitorsIllustration",
            "itemdiffDescription",
            "itemsDescription",
            "junglerDescription",
            "junglerIllustration",
            "loadscreenDescription",
            "relicDescription",
            "relicIllustration",
            "skillsDescription",
            "timersDescription",
            "unknown",
            "wardsDescription",
            "wardsIllustration",
        ]
    );
    for name in &card_keys {
        let key = format!("settings.overlay.cards.{name}");
        for lang in ["en", "de", "es", "ko"] {
            assert!(
                !translated(&catalog, &key, lang).is_empty(),
                "{key}:{lang} has no text of its own"
            );
        }
    }

    // The dynamic error, status and tooltip texts the mount does not show at
    // once: the English fallback does not count as a translation.
    const FEATURE_PREFIXES: [&str; 10] = [
        "settings.overlay.",
        "settings.windowMode.",
        "overlay.itemdiff.",
        "overlay.wards.",
        "overlay.inhibitors.",
        "overlay.panel.",
        "overlay.timer.lane.",
        "relic.",
        "jungleRoute.",
        "fullscreen.",
    ];
    let mut feature_keys: Vec<&str> = catalog
        .as_object()
        .expect("the catalog holds entries")
        .keys()
        .map(String::as_str)
        .filter(|key| {
            FEATURE_PREFIXES
                .iter()
                .any(|prefix| key.starts_with(prefix))
        })
        .collect();
    feature_keys.push("overlay.augments.pickRate");
    feature_keys.push("minimap.help");
    assert!(
        feature_keys.len() >= 100,
        "the feature surface of the page, found {}",
        feature_keys.len()
    );
    for key in feature_keys {
        for lang in ["en", "de", "es", "ko"] {
            assert!(
                !translated(&catalog, key, lang).is_empty(),
                "{key}:{lang} has no text of its own"
            );
        }
    }

    // The route and fullscreen texts are exactly these nineteen keys, and the
    // placeholders survive in every language.
    let mut w3: Vec<&str> = catalog
        .as_object()
        .expect("the catalog holds entries")
        .keys()
        .map(String::as_str)
        .filter(|key| key.starts_with("jungleRoute.") || key.starts_with("fullscreen."))
        .collect();
    w3.sort_unstable();
    assert_eq!(
        w3,
        [
            "fullscreen.already",
            "fullscreen.applied",
            "fullscreen.busy",
            "fullscreen.configFound",
            "fullscreen.configMissing",
            "fullscreen.description",
            "fullscreen.failed",
            "fullscreen.limit",
            "fullscreen.preview",
            "fullscreen.restart",
            "fullscreen.restoreConfirm",
            "fullscreen.restored",
            "jungleRoute.description",
            "jungleRoute.expected",
            "jungleRoute.fetched",
            "jungleRoute.geometryMissing",
            "jungleRoute.source",
            "jungleRoute.static",
            "jungleRoute.title",
        ]
    );
    for (key, token) in [
        ("jungleRoute.fetched", "{time}"),
        ("fullscreen.configFound", "{mode}"),
        ("fullscreen.failed", "{error}"),
    ] {
        for lang in ["en", "de", "es", "ko"] {
            assert!(
                translated(&catalog, key, lang).contains(token),
                "{key}:{lang} keeps {token}"
            );
        }
    }

    /// One rendered settings page that can switch its language after the
    /// render, with every listener it has created so far: a rebuilt element
    /// creates its listeners again, a repainted one does not.
    struct Repainting {
        dom: VirtualDom,
        created: Vec<String>,
    }

    impl Repainting {
        fn new<F: Fn() -> Element + Clone + 'static>(component: F) -> Self {
            let mut dom = VirtualDom::new_with_props(move |_| component(), ());
            let created = listeners(dom.rebuild_to_vec().edits);
            Self { dom, created }
        }

        fn html(&self) -> String {
            dioxus_ssr::render(&self.dom)
        }

        fn update(&mut self, change: impl FnOnce()) {
            self.dom.in_runtime(change);
            let edits = self.dom.render_immediate_to_vec().edits;
            self.created.extend(listeners(edits));
        }
    }

    fn listeners(edits: Vec<Mutation>) -> Vec<String> {
        edits
            .into_iter()
            .filter_map(|edit| match edit {
                Mutation::NewEventListener { name, .. } => Some(name),
                _ => None,
            })
            .collect()
    }

    let slot: Rc<RefCell<Option<AppState>>> = Rc::default();
    let mut page = Repainting::new({
        let slot = slot.clone();
        move || {
            let state = use_hook(AppState::new);
            {
                let mut prefs = state.prefs();
                prefs.set(PrefStore::with_snapshot("main", vec![("uiLang_v1", "en")]));
            }
            use_context_provider(|| state.clone());
            provide_diagnostic_log();
            use_context_provider(SettingsSignals::new);
            let host = AppHost::new(state.clone(), use_context::<DiagLog>());
            use_hook({
                let state = state.clone();
                let host = host.clone();
                move || bound(&state, &host)
            });
            slot.borrow_mut().replace(state);
            rsx! { OverlayPanel { hidden: Vec::new() } }
        }
    });

    let english_html = page.html();
    let english = card_texts(&english_html);
    let expected: Vec<String> = golden("texts/bound/en")
        .as_array()
        .expect("texts")
        .iter()
        .map(|text| text.as_str().expect("a text").to_owned())
        .collect();
    assert_eq!(english, expected, "the page starts in English");
    assert!(
        page.created.iter().any(|name| name.as_str() == "click"),
        "the cards are wired before the switch"
    );
    let created = page.created.len();

    page.update(|| {
        let slot = slot.borrow();
        let state = slot.as_ref().expect("the page rendered once");
        let mut prefs = state.prefs();
        let _ = prefs.write().set_item("uiLang_v1", "de");
    });
    assert_eq!(
        page.created.len(),
        created,
        "the switch rebuilds no element, so it creates no listener: {:?}",
        &page.created[created..]
    );

    let german_html = page.html();
    let german = card_texts(&german_html);
    assert_eq!(
        german.len(),
        english.len(),
        "the switch adds or drops no card"
    );
    // Every render computes its texts from the page's language: all thirteen
    // cards repaint their customize button in German.
    let customize = t("settings.overlay.cards.customize", Lang::De);
    assert_eq!(
        german_html
            .matches(&format!(">{customize}</button>"))
            .count(),
        CARDS.len(),
        "every card repaints its German label, found {} English ones",
        german_html
            .matches(&format!(
                ">{}</button>",
                t("settings.overlay.cards.customize", Lang::En)
            ))
            .count()
    );

    // The element trace is unchanged: the switch repaints the same tree instead
    // of building a new one, so nothing is remounted or collapsed on the way.
    fn trace(nodes: &[Node], depth: usize, out: &mut Vec<String>) {
        for node in nodes {
            if let Node::Element {
                name,
                attrs,
                children,
            } = node
            {
                let id = attrs
                    .iter()
                    .find(|(key, _)| key == "id")
                    .map(|(_, value)| value.as_str())
                    .unwrap_or_default();
                out.push(format!("{depth}:{name}#{id}"));
                trace(children, depth + 1, out);
            }
        }
    }
    let mut before = Vec::new();
    trace(&parse(&english_html), 0, &mut before);
    let mut after = Vec::new();
    trace(&parse(&german_html), 0, &mut after);
    if let Some(index) = after
        .iter()
        .zip(&before)
        .position(|(got, want)| got != want)
    {
        panic!(
            "element {index} differs after the switch: {} vs {}",
            after[index], before[index]
        );
    }
    assert_eq!(
        after.len(),
        before.len(),
        "the German page renders the same element count"
    );

    fn walk(nodes: &[Node], lang: Lang, seen: &mut usize) {
        for node in nodes {
            if let Node::Element {
                attrs, children, ..
            } = node
            {
                if let Some((_, key)) = attrs.iter().find(|(name, _)| name == "data-i18n") {
                    // Supplemental settings texts are resolved before the shared catalog.
                    assert!(
                        has_key(key)
                            || companion_core::overlay_cards::model::label(key, lang).as_ref()
                                != key.as_str(),
                        "data-i18n=\"{key}\" resolves to nothing in {lang:?}"
                    );
                    let text = text_of_node(node);
                    assert_ne!(
                        text.trim(),
                        key.trim(),
                        "the page still shows the raw key {key} in {lang:?}"
                    );
                    *seen += 1;
                }
                walk(children, lang, seen);
            }
        }
    }
    let mut seen = 0;
    walk(&parse(&german_html), Lang::De, &mut seen);
    assert!(seen >= 250, "the page carries its markers, found {seen}");
    for key in [
        "settings.overlay.cards.itemsDescription",
        "settings.preview.sampleTag",
    ] {
        assert!(
            german_html.contains(&format!(r#"data-i18n="{key}""#)),
            "the language pass reached {key}"
        );
        assert_ne!(t(key, Lang::De), key, "{key} is translated");
    }

    // The disclosure is a flag of the page, not of an element: with the items
    // details open, the switch keeps the node, its open state and its
    // aria-expanded — the old page's "without remounting or collapsing".
    let slot: Rc<RefCell<Option<AppState>>> = Rc::default();
    let mut cards = Repainting::new({
        let slot = slot.clone();
        move || {
            let state = use_hook(AppState::new);
            {
                let mut prefs = state.prefs();
                prefs.set(PrefStore::with_snapshot("main", vec![("uiLang_v1", "en")]));
            }
            use_context_provider(|| state.clone());
            provide_diagnostic_log();
            use_context_provider(SettingsSignals::new);
            use_context_provider(|| Disclosures(Signal::new(vec![true; CARDS.len()])));
            let host = AppHost::new(state.clone(), use_context::<DiagLog>());
            use_hook({
                let state = state.clone();
                let host = host.clone();
                move || bound(&state, &host)
            });
            slot.borrow_mut().replace(state.clone());
            let lang = state.lang();
            rsx! {
                for index in 0..CARDS.len() {
                    OverlayCard { key: "{index}", index, hidden: false, lang, bound: true }
                }
            }
        }
    });

    fn open_items(page: &Repainting) {
        let tree = parse(&page.html());
        let button = find_node(&tree, "overlay-card-items-customize")
            .expect("the items disclosure button renders");
        assert_eq!(
            attr(button, "aria-expanded"),
            Some("true"),
            "the items details stay expanded"
        );
        let details =
            find_node(&tree, "overlay-card-items-details").expect("the items details render");
        assert!(!has(details, "hidden"), "the open details are not hidden");
    }
    open_items(&cards);
    let created = cards.created.len();
    cards.update(|| {
        let slot = slot.borrow();
        let state = slot.as_ref().expect("the page rendered once");
        let mut prefs = state.prefs();
        let _ = prefs.write().set_item("uiLang_v1", "de");
    });
    assert_eq!(
        cards.created.len(),
        created,
        "the switch rebuilds no card element: {:?}",
        &cards.created[created..]
    );
    open_items(&cards);
}
