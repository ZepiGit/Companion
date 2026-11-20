//! SSR oracle for the draft board and the champ select part of the topbar.
//! The golden file `companion-core/tests/golden/draft_board.json` holds, after
//! every step of every recorded case, the DOM the old ui/main.js left in
//! `#live-draft` and in the four banner nodes, as canonical lines. Each case
//! is replayed through the session (`draft_board::script`) and the components
//! must render the same tree after every step: the board from the step's view,
//! the topbar from the step's session and the Champs page inputs it read.

use companion_app::live::DraftBoard;
use companion_app::topbar::Topbar;
use companion_app::AppState;
use companion_core::assets_url::StaticMeta;
use companion_core::draft_board::script::{oracle_assets, run, ScriptStep};
use companion_core::i18n::Lang;
use companion_core::prefs::PrefStore;
use dioxus::prelude::*;
use serde_json::Value;

fn golden() -> Vec<Value> {
    let text = include_str!("../../companion-core/tests/golden/draft_board.json");
    let file: Value = serde_json::from_str(text).expect("the golden parses");
    file["cases"].as_array().expect("cases").clone()
}

// ---- canonical lines of a rendered tree -----------------------------------------------------

const BOOLEAN: [&str; 7] = [
    "hidden", "disabled", "checked", "open", "selected", "required", "readonly",
];
const VOID: [&str; 3] = ["input", "br", "img"];

#[derive(Debug, Clone)]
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

type Open = (String, Vec<(String, String)>, Vec<Node>);

/// A parser for what dioxus-ssr writes: quoted or bare attribute values,
/// self-closing void elements, entities in text, comments skipped.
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
        if chars[at..].starts_with(&['<', '!', '-', '-']) {
            let rest: String = chars[at..].iter().collect();
            let end = rest.find("-->").expect("a closed comment");
            at += rest[..end + 3].chars().count();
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
        at += 1;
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
    while let Some((name, attrs, children)) = stack.pop() {
        push(
            &mut stack,
            &mut roots,
            Node::Element {
                name,
                attrs,
                children,
            },
        );
    }
    roots
}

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

fn is_hidden(attrs: &[(String, String)]) -> bool {
    attrs
        .iter()
        .any(|(key, value)| key == "hidden" && value != "false")
}

/// The oracle's canonical form: attributes in name order, a boolean attribute
/// without a value, the children of a hidden element below the root left
/// out, whitespace-only text dropped.
fn lines(node: &Node, depth: usize, root: bool, out: &mut Vec<String>) {
    let pad = "  ".repeat(depth);
    match node {
        Node::Text(text) => {
            if !text.trim().is_empty() {
                out.push(format!("{pad}{}", serde_json::to_string(text).unwrap()));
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
                    if value != "false" {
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
                    if BOOLEAN.contains(key) {
                        format!(" {key}")
                    } else {
                        format!(" {key}={}", serde_json::to_string(value).unwrap())
                    }
                })
                .collect();
            out.push(format!("{pad}<{name}{rendered}>"));
            if is_hidden(attrs) && !root {
                return;
            }
            for child in merged(children) {
                lines(&child, depth + 1, false, out);
            }
        }
    }
}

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

fn lines_of(html: &str, ids: &[&str]) -> Vec<String> {
    let tree = parse(html);
    let mut out = Vec::new();
    for id in ids {
        let node = find(&tree, id).unwrap_or_else(|| panic!("#{id} renders"));
        lines(node, 0, true, &mut out);
    }
    out
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| line.as_str().expect("a line").to_owned())
        .collect()
}

fn compare(case: &str, step: &str, what: &str, actual: &[String], expected: &[String]) {
    if let Some(index) = actual
        .iter()
        .zip(expected)
        .position(|(got, want)| got != want)
    {
        let from = index.saturating_sub(4);
        panic!(
            "{case} {step} {what}: line {index} differs\n  actual:   {}\n  expected: {}\n  before:   {:#?}",
            actual[index],
            expected[index],
            &expected[from..index]
        );
    }
    assert_eq!(
        actual.len(),
        expected.len(),
        "{case} {step} {what}: number of lines\n{actual:#?}"
    );
}

// ---- rendering ------------------------------------------------------------------------------

fn render<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let mut dom = VirtualDom::new_with_props(move |_| component(), ());
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn board_html(step: &ScriptStep) -> String {
    let view = step.board.clone();
    let lang = step.lang;
    render(move || {
        rsx! { DraftBoard { view: view.clone(), lang, on_pick: Callback::new(|_| {}) } }
    })
}

/// The topbar over an app state that holds the step's session, the oracle's
/// catalog and the Champs page inputs of the step.
fn topbar_html(step: &ScriptStep) -> String {
    let step = step.clone();
    render(move || {
        let state = use_hook(AppState::new);
        let lang = step.lang;
        {
            let mut prefs = state.prefs();
            let entries: Vec<(&str, &str)> = if lang == Lang::En {
                Vec::new()
            } else {
                vec![("uiLang_v1", lang.code())]
            };
            prefs.set(PrefStore::with_snapshot("main", entries));
            let assets = oracle_assets();
            let mut catalogs = state.data.static_data.state;
            catalogs.write().meta =
                companion_app::data::static_data::CatalogState::Ready(StaticMeta {
                    version: assets.version.clone().unwrap_or_default(),
                    champions: assets.champs.clone().unwrap_or_default(),
                    spells: assets.spells.clone().unwrap_or_default(),
                    ..StaticMeta::default()
                });
            let mut session = state.live.session;
            session.set(step.session.clone());
            let mut rec_pos = state.data.champs.rec_pos;
            rec_pos.set(step.rec_pos.clone());
            let mut page = state.data.champs.detail.page;
            page.write().last_syn = step.browse_synergies.clone();
            page.write().last_rec = step.browse_recommendation.clone();
            // The champ select's pick is the banner pick (`bannerChamp`).
            if let Some((id, name)) = step.session.banner_pick() {
                if let Some(id) = id.as_i64().filter(|id| *id != 0) {
                    let mut banner = state.data.champion.banner;
                    banner.set(Some(companion_app::data::champion::ChampionPick {
                        id,
                        name: name.as_str().unwrap_or_default().to_owned(),
                    }));
                }
            }
        }
        use_context_provider(|| state.clone());
        rsx! { Topbar {} }
    })
}

#[test]
fn the_board_renders_the_dom_of_the_old_page_after_every_step() {
    let assets = oracle_assets();
    let cases = golden();
    assert!(cases.len() >= 45);
    for case in &cases {
        let id = case["id"].as_str().expect("an id");
        let steps = run(&case["args"][0], &assets);
        let recorded = case["result"].as_array().expect("steps");
        for (step, record) in steps.iter().zip(recorded) {
            let label = record["step"].as_str().expect("a label");
            let actual = lines_of(&board_html(step), &["live-draft"]);
            compare(id, label, "board", &actual, &strings(&record["board"]));
        }
    }
}

#[test]
fn the_topbar_renders_the_banner_of_the_old_page_after_every_step() {
    let assets = oracle_assets();
    for case in &golden() {
        let id = case["id"].as_str().expect("an id");
        let steps = run(&case["args"][0], &assets);
        let recorded = case["result"].as_array().expect("steps");
        for (step, record) in steps.iter().zip(recorded) {
            let label = record["step"].as_str().expect("a label");
            let actual = lines_of(
                &topbar_html(step),
                &["champ", "champ-vs", "banner-matchup", "phase"],
            );
            compare(id, label, "banner", &actual, &strings(&record["banner"]));
        }
    }
}

/// Every `data-i18n` label of the board speaks the language of the page.
#[test]
fn every_label_of_the_board_is_translated_in_every_language() {
    let assets = oracle_assets();
    for (id, at_least) in [("draft-active-full-analysis", 14), ("prepick-advisor", 5)] {
        let case = golden()
            .into_iter()
            .find(|case| case["id"] == id)
            .expect("the case");
        let steps = run(&case["args"][0], &assets);
        let mut step = steps.last().expect("a step").clone();
        for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko, Lang::Fr] {
            step.lang = lang;
            step.board.labels = companion_core::draft_board::view::BoardLabels::new(lang);
            let html = board_html(&step);
            let tree = parse(&html);
            let mut checked = 0;
            fn walk(node: &Node, lang: Lang, checked: &mut usize) {
                if let Node::Element {
                    attrs, children, ..
                } = node
                {
                    if let Some((_, key)) = attrs.iter().find(|(name, _)| name == "data-i18n") {
                        let text: String = children
                            .iter()
                            .filter_map(|child| match child {
                                Node::Text(text) => Some(text.as_str()),
                                Node::Element { .. } => None,
                            })
                            .collect();
                        assert_eq!(
                            text,
                            companion_core::i18n::t(key, lang),
                            "{key} in {lang:?}"
                        );
                        *checked += 1;
                    }
                    for child in children {
                        walk(child, lang, checked);
                    }
                }
            }
            for node in &tree {
                walk(node, lang, &mut checked);
            }
            assert!(
                checked >= at_least,
                "{id}: the labels were found ({checked})"
            );
        }
    }
}
