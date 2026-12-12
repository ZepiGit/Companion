//! The oracle's canonical DOM lines over what dioxus-ssr writes: a parser
//! for the rendered HTML and the line form of the golden files (attributes in
//! name order, boolean attributes without a value, the children of a hidden
//! element below the root left out, whitespace-only text dropped).

#![allow(dead_code)]

use serde_json::Value;

// ---- canonical lines of a rendered tree -----------------------------------------------------

pub const BOOLEAN: [&str; 7] = [
    "hidden", "disabled", "checked", "open", "selected", "required", "readonly",
];
const VOID: [&str; 3] = ["input", "br", "img"];

#[derive(Debug, Clone)]
pub enum Node {
    Element {
        name: String,
        attrs: Vec<(String, String)>,
        children: Vec<Node>,
    },
    Text(String),
}

pub fn decode(text: &str) -> String {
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
pub fn parse(html: &str) -> Vec<Node> {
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

/// Adjacent text nodes are one text node in the DOM.
pub fn merged(nodes: &[Node]) -> Vec<Node> {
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

pub fn lines_of(html: &str, ids: &[&str]) -> Vec<String> {
    let tree = parse(html);
    let mut out = Vec::new();
    for id in ids {
        let node = find(&tree, id).unwrap_or_else(|| panic!("#{id} renders"));
        lines(node, 0, true, &mut out);
    }
    out
}

/// The occurrences of `needle`, to count repeated elements.
pub fn count(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

/// The value of `name="..."` inside one tag, if the tag has it.
pub fn attr_of<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!(" {name}=\"");
    let start = tag.find(&marker)? + marker.len();
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

/// `text` escaped the way dioxus-ssr writes it into text and attributes.
pub fn html_escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// The `cases` of a golden file's JSON text.
pub fn golden_cases(text: &str) -> Vec<Value> {
    let file: Value = serde_json::from_str(text).expect("the golden parses");
    file["cases"].as_array().expect("cases").clone()
}

pub fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| line.as_str().expect("a line").to_owned())
        .collect()
}

pub fn compare(case: &str, step: &str, what: &str, actual: &[String], expected: &[String]) {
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
