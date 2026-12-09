//! Golden tests for the overlay cards of the settings page: every case of
//! `tests/golden/overlay_cards.json` (recorded from the running
//! ui/overlay-cards.js by `node tools/oracle/run.mjs`, see
//! tools/oracle/cases/overlay_cards.mjs) must be reproduced by the ports in
//! `companion_core::overlay_cards`.
//!
//! The recorded specs are replayed op by op against the pure state machines;
//! the observation after every op is compared to the DOM projection the
//! oracle took from the real script.

mod common;

use common::{load_golden, GoldenCase};
use companion_core::i18n::{t, Lang};
use companion_core::overlay_cards::card::{status_text, CardRecord, CardView};
use companion_core::overlay_cards::illustration::{illustration, Content, Kind, Shape};
use companion_core::overlay_cards::registry::{
    build_keys, key_label_key, mode_label_key, storage_switch, CardDef, CARDS, FULLSCREEN,
    HOLD_KEYS, HOLD_MODES, HOLD_ROWS, OVERLAY_PANELS,
};
use serde_json::{json, Value};

fn cases(prefix: &str) -> Vec<GoldenCase> {
    load_golden("overlay_cards")
        .into_iter()
        .filter(|case| case.id.starts_with(prefix))
        .collect()
}

fn one(id: &str) -> Value {
    load_golden("overlay_cards")
        .into_iter()
        .find(|case| case.id == id)
        .unwrap_or_else(|| panic!("golden case {id} exists"))
        .result
}

/// Compares a replay with the recorded observations step by step and names
/// the first step that differs, with only the differing keys.
fn assert_replay(id: &str, actual: Vec<Value>, expected: &Value) {
    let expected = expected
        .as_array()
        .unwrap_or_else(|| panic!("{id}: the golden is a list"));
    assert_eq!(actual.len(), expected.len(), "{id}: number of observations");
    for (step, (got, want)) in actual.iter().zip(expected).enumerate() {
        if !json_close(got, want) {
            let diff = differing(got, want);
            panic!(
                "{id}: step {step} differs\n  actual:   {}\n  expected: {}",
                diff.0, diff.1
            );
        }
    }
}

/// Equality of two JSON values where a number is its value: the JS side
/// prints 15 for what a Rust f64 holds as 15.0.
fn json_close(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_close(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| json_close(v, w)))
        }
        _ => a == b,
    }
}

/// The parts of two values that differ, as compact JSON.
fn differing(actual: &Value, expected: &Value) -> (String, String) {
    match (actual, expected) {
        (Value::Object(a), Value::Object(b)) => {
            let mut left = serde_json::Map::new();
            let mut right = serde_json::Map::new();
            for key in a.keys().chain(b.keys()) {
                let (x, y) = (
                    a.get(key).unwrap_or(&Value::Null),
                    b.get(key).unwrap_or(&Value::Null),
                );
                if !json_close(x, y) {
                    let (dx, dy) = differing(x, y);
                    left.insert(
                        key.clone(),
                        serde_json::from_str(&dx).unwrap_or(Value::Null),
                    );
                    right.insert(
                        key.clone(),
                        serde_json::from_str(&dy).unwrap_or(Value::Null),
                    );
                }
            }
            (
                Value::Object(left).to_string(),
                Value::Object(right).to_string(),
            )
        }
        _ => (actual.to_string(), expected.to_string()),
    }
}

fn lang_of(code: &str) -> Lang {
    Lang::from_code(code).expect("a known language")
}

fn opt(value: Option<&str>) -> Value {
    value.map_or(Value::Null, |text| json!(text))
}

// ---- registry ---------------------------------------------------------------

#[test]
fn the_registry_reproduces_the_js_golden() {
    let golden = one("registry/definitions");
    let rows: Vec<Value> = CARDS
        .iter()
        .map(|card: &CardDef| {
            json!({
                "id": card.id, "titleKey": card.title_key, "descriptionKey": card.description_key,
                "toggleId": card.toggle_id, "rootId": card.root_id(), "titleId": card.title_id(),
                "captionId": card.caption_id, "captionKey": card.caption_key,
                "switchKey": card.switch_key,
                "hint": card.hint.map(|hint| json!({ "id": hint.id, "key": hint.key })),
                "detailsId": card.details_id(), "customizeId": card.customize_id(),
            })
        })
        .collect();
    assert_eq!(Value::Array(rows), golden["cards"], "card definitions");

    let hold_rows: Vec<Value> = HOLD_ROWS
        .iter()
        .map(|row| {
            json!({
                "panel": row.panel, "labelId": row.label_id(), "titleKey": row.title_key,
                "card": row.card,
            })
        })
        .collect();
    assert_eq!(Value::Array(hold_rows), golden["holdRows"], "hold rows");

    let panels: Vec<Value> = OVERLAY_PANELS
        .iter()
        .map(|panel| json!({ "id": panel.id, "nameKey": panel.name_key, "movable": panel.movable }))
        .collect();
    assert_eq!(Value::Array(panels), golden["panels"], "overlay panels");

    let mut grid: Vec<&str> = CARDS.iter().map(|card| card.id).collect();
    grid.push("fullscreen");
    assert_eq!(json!(grid), golden["gridOrder"], "grid order");

    let proxies: Vec<Value> = FULLSCREEN
        .proxies
        .iter()
        .map(|proxy| {
            json!({
                "id": proxy.id, "key": proxy.key, "cls": proxy.class,
                "describedBy": proxy.described_by,
            })
        })
        .collect();
    assert_eq!(
        json!({
            "id": FULLSCREEN.root_id, "titleKey": FULLSCREEN.title_key,
            "titleId": FULLSCREEN.title_id, "captionId": FULLSCREEN.caption_id,
            "proxies": proxies,
        }),
        golden["fullscreen"],
        "the fullscreen info card"
    );
}

/// The storage key and default of every storage-backed card, as the builtin
/// registrations of ui/overlay-cards.js name them. The golden rows do not
/// carry them, so a renamed key would only show up in a stored-state replay.
#[test]
fn every_storage_card_owns_the_key_the_old_page_writes() {
    let expected = [
        ("items", "itemProgress_v1", true),
        ("skills", "skills_v1", true),
        ("itemdiff", "itemdiff_v1", true),
        ("timers", "timers_v1", true),
        ("inhibitors", "inhibitors_v1", true),
        ("augments", "mayhemTier_v1", false),
        ("wards", "wards_v1", false),
        ("jungle-route", "jungleRoute_v1", false),
    ];
    let actual: Vec<(&str, &str, bool)> = CARDS
        .iter()
        .filter_map(|card| storage_switch(card).map(|(key, default_on)| (card.id, key, default_on)))
        .collect();
    assert_eq!(actual, expected);
}

/// The numbers of the changelog (Build 34/35): 11 card definitions, 12 grid
/// children, 8 hold rows, 11 disclosures.
#[test]
fn the_registry_counts_are_pinned() {
    let golden = one("registry/definitions");
    assert_eq!(CARDS.len(), 11);
    assert_eq!(
        CARDS.len() + 1,
        12,
        "grid children: the cards and the fullscreen card"
    );
    assert_eq!(HOLD_ROWS.len(), 8);
    assert_eq!(
        CARDS.iter().filter(|card| card.has_details()).count(),
        11,
        "disclosures"
    );
    assert_eq!(
        json!({
            "definitions": CARDS.len(), "gridChildren": CARDS.len() + 1,
            "holdRows": HOLD_ROWS.len(),
            "disclosures": CARDS.iter().filter(|card| card.has_details()).count(),
        }),
        golden["counts"]
    );
}

#[test]
fn the_select_options_reproduce_the_js_golden() {
    let golden = one("registry/definitions");
    let options = |values: Vec<(String, Option<&'static str>)>| -> Value {
        Value::Array(
            values
                .into_iter()
                .map(|(value, key)| json!({ "value": value, "key": opt(key) }))
                .collect(),
        )
    };
    assert_eq!(
        options(
            HOLD_KEYS
                .iter()
                .map(|value| ((*value).to_owned(), key_label_key(value)))
                .collect()
        ),
        golden["holdKeys"]
    );
    assert_eq!(
        options(
            HOLD_MODES
                .iter()
                .map(|value| ((*value).to_owned(), mode_label_key(value)))
                .collect()
        ),
        golden["holdModes"]
    );
    assert_eq!(
        options(
            build_keys()
                .into_iter()
                .map(|value| {
                    let key = key_label_key(&value);
                    (value, key)
                })
                .collect()
        ),
        golden["buildKeys"]
    );
}

// ---- illustrations ----------------------------------------------------------

/// The canonical lines of an illustration, in the format of the oracle:
/// attributes in name order, one line per node, text nodes as JSON strings.
fn svg_lines(kind: Kind, lang: Lang) -> Vec<String> {
    fn quote(text: &str) -> String {
        serde_json::to_string(text).expect("a string serializes")
    }
    let mut out = vec![
        r#"<svg aria-hidden="true" class="overlay-card-illustration" focusable="false" viewBox="0 0 280 120">"#
            .to_owned(),
    ];
    for shape in &illustration(kind).shapes {
        let mut attrs: Vec<(&str, String)> = match shape {
            Shape::Rect {
                x,
                y,
                width,
                height,
                class,
            } => vec![
                ("x", x.to_string()),
                ("y", y.to_string()),
                ("width", width.to_string()),
                ("height", height.to_string()),
                ("class", (*class).to_owned()),
            ],
            Shape::Line {
                x1,
                y1,
                x2,
                y2,
                class,
            } => vec![
                ("x1", x1.to_string()),
                ("y1", y1.to_string()),
                ("x2", x2.to_string()),
                ("y2", y2.to_string()),
                ("class", (*class).to_owned()),
            ],
            Shape::Circle { cx, cy, r, class } => vec![
                ("cx", cx.to_string()),
                ("cy", cy.to_string()),
                ("r", r.to_string()),
                ("class", (*class).to_owned()),
            ],
            Shape::Path { d, class } => {
                vec![("d", (*d).to_owned()), ("class", (*class).to_owned())]
            }
            Shape::Text {
                x,
                y,
                class,
                anchor,
                content,
            } => {
                let mut attrs = vec![
                    ("x", x.to_string()),
                    ("y", y.to_string()),
                    ("class", (*class).to_owned()),
                    ("text-anchor", (*anchor).to_owned()),
                ];
                if let Content::Key(key) = content {
                    attrs.push(("data-i18n", (*key).to_owned()));
                }
                attrs
            }
        };
        attrs.sort_by(|a, b| a.0.cmp(b.0));
        let tag = match shape {
            Shape::Rect { .. } => "rect",
            Shape::Line { .. } => "line",
            Shape::Circle { .. } => "circle",
            Shape::Path { .. } => "path",
            Shape::Text { .. } => "text",
        };
        let rendered: String = attrs
            .iter()
            .map(|(name, value)| format!(" {name}={}", quote(value)))
            .collect();
        out.push(format!("  <{tag}{rendered}>"));
        if let Shape::Text { content, .. } = shape {
            let text = match content {
                Content::Literal(text) => (*text).to_owned(),
                Content::Key(key) => t(key, lang).into_owned(),
            };
            if !text.is_empty() {
                out.push(format!("    {}", quote(&text)));
            }
        }
    }
    out
}

#[test]
fn every_illustration_reproduces_the_js_golden() {
    let golden = cases("illustration/");
    assert_eq!(golden.len(), Kind::ALL.len(), "twelve previews");
    for kind in Kind::ALL {
        let id = format!("illustration/{}", kind.id());
        let case = golden
            .iter()
            .find(|case| case.id == id)
            .unwrap_or_else(|| panic!("golden case {id}"));
        let expected: Vec<String> = case
            .result
            .as_array()
            .expect("lines")
            .iter()
            .map(|line| line.as_str().expect("a line").to_owned())
            .collect();
        assert_eq!(svg_lines(kind, Lang::En), expected, "{id}");
    }
}

/// Every node carries one `preview-` class and no colour attribute: the
/// colours live in ui/overlay-cards.css, never in the markup.
#[test]
fn illustrations_use_token_classes_and_stay_inside_the_safe_area() {
    for kind in Kind::ALL {
        for shape in &illustration(kind).shapes {
            let class = match shape {
                Shape::Rect { class, .. }
                | Shape::Line { class, .. }
                | Shape::Circle { class, .. }
                | Shape::Path { class, .. }
                | Shape::Text { class, .. } => *class,
            };
            let previews = class
                .split_whitespace()
                .filter(|name| name.starts_with("preview-"))
                .count();
            assert_eq!(previews, 1, "{kind:?}: {class}");
            assert_ne!(class, "preview-line");
            if let Shape::Rect {
                x,
                y,
                width,
                height,
                ..
            } = shape
            {
                assert!(
                    *x >= 0.0 && *y >= 0.0 && x + width <= 276.0 && y + height <= 116.0,
                    "{kind:?}: {shape:?}"
                );
            }
        }
    }
}

// ---- record: the switch state machine of one card -------------------------------

fn bool_or_null(value: &Value) -> Option<bool> {
    value.as_bool()
}

/// The DOM projection the oracle records for one card.
fn project_card(view: &CardView, lang: Lang) -> Value {
    json!({
        "state": view.state,
        "error": view.error.to_string(),
        "rootBusy": if view.external && view.busy { json!("true") } else { Value::Null },
        "toggle": {
            "checked": view.checked,
            "disabled": view.disabled,
            "busy": if !view.external && view.busy { json!("true") } else { Value::Null },
            "title": if view.failed_title { json!(t("settings.overlay.cards.failed", lang)) } else { Value::Null },
            "titleKey": if view.failed_title { json!("settings.overlay.cards.failed") } else { Value::Null },
        },
        "status": status_text(view, lang),
    })
}

#[test]
fn the_switch_state_machine_reproduces_the_js_golden() {
    let golden = cases("record/");
    assert!(golden.len() >= 14, "the oracle records the machine's paths");
    for case in golden {
        let spec = &case.args[1];
        let mut lang = lang_of(spec["lang"].as_str().unwrap_or("en"));
        let mut value = bool_or_null(&spec["initial"]);
        let bound = spec["bind"] != json!(false);
        let mut record = CardRecord::default();
        if bound {
            record.refresh(value, false, false);
        }
        let mut pending = false;
        let mut views = vec![project_card(&record.view(None), lang)];
        for op in spec["ops"].as_array().expect("ops") {
            match op["op"].as_str().expect("an op") {
                "change" if bound => pending |= record.begin_change(),
                "resolve" if pending => {
                    let outcome = op["value"].as_bool().ok_or(());
                    record.finish_change(outcome, || value);
                    pending = false;
                }
                "reject" if pending => {
                    record.finish_change(Err(()), || value);
                    pending = false;
                }
                "read" => {
                    value = bool_or_null(&op["value"]);
                    if bound {
                        record.refresh(value, true, false);
                    }
                }
                "refresh" if bound => record.refresh(value, false, false),
                "lang" => lang = lang_of(op["lang"].as_str().expect("a language")),
                _ => {}
            }
            views.push(project_card(&record.view(None), lang));
        }
        assert_replay(&case.id, views, &case.result);
    }
}

// ---- controls: master switch, move and preview, the move-mode event ------------------

use companion_core::overlay_cards::control::{ActionKind, ActionTicket, ControlModel};
use companion_core::overlay_control::SaveTicket;

fn project_controls(model: &ControlModel, in_game: bool, lang: Lang, calls: &[&str]) -> Value {
    let view = model.view(in_game);
    json!({
        "toggle": {
            "checked": view.toggle_checked, "disabled": view.toggle_disabled,
            "busy": if view.toggle_busy { json!("true") } else { Value::Null },
            "title": null, "titleKey": null,
        },
        "statusKey": view.status_key, "statusText": t(view.status_key, lang),
        "statusError": view.status_error.unwrap_or(false).to_string(),
        "preview": { "disabled": view.preview_disabled, "key": view.preview_key },
        "move": { "disabled": view.move_disabled, "key": view.move_key },
        "minimap": view.minimap_disabled, "relicOpen": view.relic_open_disabled,
        "calls": calls,
    })
}

#[test]
fn the_master_and_action_machine_reproduces_the_js_golden() {
    let golden = cases("controls/");
    assert!(golden.len() >= 20);
    for case in golden {
        let spec = &case.args[1];
        let mut lang = lang_of(spec["lang"].as_str().unwrap_or("en"));
        let mut model = ControlModel::new();
        // The page starts with an accepted snapshot unless the case says the
        // state is unknown.
        match spec.get("control") {
            Some(Value::Null) => {}
            Some(snapshot) => {
                model
                    .control
                    .accept(&json!({ "enabled": true, "revision": 0 }));
                model.control.accept(snapshot);
            }
            None => {
                model
                    .control
                    .accept(&json!({ "enabled": true, "revision": 0 }));
            }
        }
        model.bind();
        let mut in_game = false;
        let mut calls: Vec<&str> = Vec::new();
        let mut master: Option<SaveTicket> = None;
        let mut action: Option<ActionTicket> = None;
        let start_action = |model: &mut ControlModel,
                            kind: ActionKind,
                            in_game: bool,
                            calls: &mut Vec<&str>,
                            slot: &mut Option<ActionTicket>| {
            if let Some(ticket) = model.begin_action(kind, in_game) {
                calls.push(ticket.kind.command());
                *slot = Some(ticket);
            }
        };
        let mut views = vec![project_controls(&model, in_game, lang, &calls)];
        for op in spec["ops"].as_array().expect("ops") {
            match op["op"].as_str().expect("an op") {
                "control" => {
                    model.accept(&op["payload"]);
                }
                "master" => {
                    if let Some(ticket) = model.begin_master() {
                        calls.push("set_overlay_control");
                        master = Some(ticket);
                    }
                }
                "settle-master" => {
                    if let Some(ticket) = master.take() {
                        let result = match op["error"].as_str() {
                            Some(error) => Err(error.to_owned()),
                            None => Ok(op["value"].clone()),
                        };
                        let _ = model.finish_master(ticket, result);
                    }
                }
                "action" => {
                    let kind = if op["kind"] == "preview" {
                        ActionKind::Preview
                    } else {
                        ActionKind::Move
                    };
                    start_action(&mut model, kind, in_game, &mut calls, &mut action);
                }
                "preview" => start_action(
                    &mut model,
                    ActionKind::Preview,
                    in_game,
                    &mut calls,
                    &mut action,
                ),
                "move" | "minimap" => start_action(
                    &mut model,
                    ActionKind::Move,
                    in_game,
                    &mut calls,
                    &mut action,
                ),
                // The heal card's proxy leaves an open move mode alone.
                "relic-open" if !model.move_on() => start_action(
                    &mut model,
                    ActionKind::Move,
                    in_game,
                    &mut calls,
                    &mut action,
                ),
                "settle-action" => {
                    if let Some(ticket) = action.take() {
                        let result = match op["error"].as_str() {
                            Some(error) => Err(error.to_owned()),
                            None => Ok(()),
                        };
                        model.finish_action(ticket, result);
                    }
                }
                "move-mode" => model.move_mode(&op["payload"]),
                // The page reads the running game only when it repaints, so
                // the buttons keep their last state until the next event.
                "game" => {
                    in_game = op["value"].as_bool().unwrap_or(false);
                    views.push(views.last().cloned().expect("a first view"));
                    continue;
                }
                "lang" => lang = lang_of(op["lang"].as_str().expect("a language")),
                _ => {}
            }
            views.push(project_controls(&model, in_game, lang, &calls));
        }
        assert_replay(&case.id, views, &case.result);
    }
}

// ---- relic: the heal card --------------------------------------------------------------

use companion_core::overlay_cards::relic::RelicState;

#[test]
fn the_heal_relic_card_reproduces_the_js_golden() {
    const ORACLE_NOW: f64 = 1_700_000_000_000.0;
    let golden = cases("relic/");
    assert!(golden.len() >= 16);
    for case in golden {
        let spec = &case.args[1];
        let mut lang = lang_of(spec["lang"].as_str().unwrap_or("en"));
        let mut now = ORACLE_NOW;
        let mut relic = RelicState::default();
        let mut record = CardRecord::default();
        let mut control = ControlModel::new();
        control
            .control
            .accept(&json!({ "enabled": true, "revision": 0 }));
        control.bind();
        // The listener is registered first and the getter follows: an event
        // before the reply lands first, and the reply goes through the same
        // accept rule. Without `delay` the reply is already in.
        record.refresh(relic.enabled(), false, false);
        let deliver = |relic: &mut RelicState, record: &mut CardRecord, snapshot: &Value| -> bool {
            let accepted = relic.accept(snapshot);
            if accepted {
                record.refresh(relic.enabled(), true, false);
            }
            accepted
        };
        // The status line repaints on a taken snapshot, on a live tick and on
        // a refresh, not when the clock merely moves.
        let mut painted = relic.status_text(lang, now);
        let hydration = spec.get("initial").cloned().unwrap_or(Value::Null);
        let delayed = spec["delay"] == json!(true);
        if !delayed && deliver(&mut relic, &mut record, &hydration) {
            painted = relic.status_text(lang, now);
        }
        let project =
            |painted: &str, record: &CardRecord, control: &ControlModel, lang: Lang| -> Value {
                let mut card = project_card(&record.view(None), lang);
                let fields = card.as_object_mut().expect("an object");
                fields.insert("relicStatus".to_owned(), json!(painted));
                fields.insert(
                    "relicOpen".to_owned(),
                    json!(!control.can_change(ActionKind::Move, false)),
                );
                card
            };
        let mut pending = false;
        let mut views = vec![project(&painted, &record, &control, lang)];
        for op in spec["ops"].as_array().expect("ops") {
            match op["op"].as_str().expect("an op") {
                "event" | "hydrate" => {
                    if deliver(&mut relic, &mut record, &op["snapshot"]) {
                        painted = relic.status_text(lang, now);
                    }
                }
                "setter" => pending |= record.begin_change(),
                "settle" if pending => {
                    let before = relic.highwater();
                    let outcome = match op["error"].as_str() {
                        Some(_) => relic.write_result(None),
                        None => relic.write_result(Some(&op["snapshot"])),
                    };
                    record.finish_change(outcome.ok_or(()), || relic.enabled());
                    pending = false;
                    // The setter's reply goes through the accept rule, which
                    // repaints the status when it took the snapshot.
                    if relic.highwater() != before {
                        painted = relic.status_text(lang, now);
                    }
                }
                "now" => now = op["ms"].as_f64().expect("a time"),
                "live" => painted = relic.status_text(lang, now),
                "refresh" => {
                    record.refresh(relic.enabled(), false, false);
                    painted = relic.status_text(lang, now);
                }
                "lang" => {
                    lang = lang_of(op["lang"].as_str().expect("a language"));
                    painted = relic.status_text(lang, now);
                }
                _ => {}
            }
            views.push(project(&painted, &record, &control, lang));
        }
        assert_replay(&case.id, views, &case.result);
    }
}

// ---- loadscreen: the window switch and the live switches ----------------------------

use companion_core::overlay_cards::loadscreen::{self, LiveView, LiveWrite, LoadscreenModel};

fn project_switch(checked: bool, disabled: bool, busy: bool, titled: bool, lang: Lang) -> Value {
    json!({
        "checked": checked, "disabled": disabled,
        "busy": if busy { json!("true") } else { Value::Null },
        "title": if titled { json!(t("settings.overlay.cards.failed", lang)) } else { Value::Null },
        "titleKey": if titled { json!("settings.overlay.cards.failed") } else { Value::Null },
    })
}

fn project_loadscreen(
    record: &CardRecord,
    view: &LiveView,
    events: &[bool],
    calls: &[String],
    lang: Lang,
) -> Value {
    let mut card = project_card(&record.view(None), lang);
    let fields = card.as_object_mut().expect("an object");
    fields.insert(
        "live".to_owned(),
        project_switch(
            view.live_checked,
            view.live_disabled,
            view.busy,
            view.live_title,
            lang,
        ),
    );
    fields.insert(
        "only".to_owned(),
        project_switch(
            view.only_checked,
            view.only_disabled,
            view.busy,
            view.only_title,
            lang,
        ),
    );
    fields.insert("events".to_owned(), json!(events));
    fields.insert("calls".to_owned(), json!(calls));
    card
}

#[test]
fn the_loading_screen_card_reproduces_the_js_golden() {
    let golden = cases("loadscreen/");
    assert!(golden.len() >= 15);
    for case in golden {
        let spec = &case.args[1];
        let mut lang = lang_of(spec["lang"].as_str().unwrap_or("en"));
        let mut model = LoadscreenModel::default();
        let mut record = CardRecord::default();
        let mut calls: Vec<String> = Vec::new();
        let mut events: Vec<bool> = Vec::new();
        // The binding reads every card, then starts the live hydration and the
        // window switch's hydration; both replies arrive before the first look.
        record.refresh(model.enabled, false, false);
        if model.begin_live_hydration() {
            calls.push("get_loadscreen_live_enabled".to_owned());
            calls.push("get_loadscreen_live_only_enabled".to_owned());
            let live = &spec["live"];
            let reply = match live.get("error").and_then(Value::as_str) {
                Some(error) => Err(error),
                None => Ok((&live[0], &live[1])),
            };
            model.finish_live_hydration(&mut record, reply);
        }
        if let Some(number) = model.begin_enabled_hydration() {
            calls.push("get_loadscreen_enabled".to_owned());
            let enabled = &spec["enabled"];
            let reply = match enabled.get("error").and_then(Value::as_str) {
                Some(error) => Err(error),
                None => Ok(enabled),
            };
            model.finish_enabled_hydration(&mut record, number, reply);
        }
        let mut window: Option<bool> = None;
        let mut live_write: Option<LiveWrite> = None;
        let mut views = vec![project_loadscreen(
            &record,
            &model.live_view(),
            &events,
            &calls,
            lang,
        )];
        for op in spec["ops"].as_array().expect("ops") {
            match op["op"].as_str().expect("an op") {
                "change-ls" => {
                    if record.begin_change() {
                        model.begin_enabled_write();
                        let desired = op["checked"].as_bool().expect("a state");
                        calls.push(format!("set_loadscreen_enabled:{desired}"));
                        window = Some(desired);
                    }
                }
                "settle-ls" => {
                    if let Some(desired) = window.take() {
                        let outcome = if op["error"].is_null() {
                            model.enabled_confirmed(desired);
                            Ok(desired)
                        } else {
                            Err(())
                        };
                        record.finish_change(outcome, || model.enabled);
                    }
                }
                "change-live" => {
                    let parent = op["which"] == "live";
                    let desired = op["checked"].as_bool().expect("a state");
                    if let Some(write) = model.begin_live_change(parent, desired) {
                        calls.push(format!("{}:{desired}", write.command()));
                        live_write = Some(write);
                    }
                }
                "settle-live" => {
                    if let Some(write) = live_write.take() {
                        let result = match op["error"].as_str() {
                            Some(error) => Err(error.to_owned()),
                            None => Ok(()),
                        };
                        model.finish_live_change(&mut record, write, result);
                        events.extend(model.take_events());
                    }
                }
                "refresh" => record.refresh(model.enabled, false, false),
                "lang" => lang = lang_of(op["lang"].as_str().expect("a language")),
                _ => {}
            }
            views.push(project_loadscreen(
                &record,
                &model.live_view(),
                &events,
                &calls,
                lang,
            ));
        }
        assert_replay(&case.id, views, &case.result);
    }
}

// ---- calibration: the loading-screen controls ------------------------------------------------

/// What the browser does to a range input's value on assignment: clamp it and
/// snap it to the step grid from the minimum.
fn sanitize_range(text: &str, range: loadscreen::Range) -> String {
    let value: f64 = text.parse().expect("a number");
    let clamped = value.clamp(range.min, range.max);
    let snapped = range.min + ((clamped - range.min) / range.step).round() * range.step;
    loadscreen::js_number(snapped)
}

fn preview_lines(calibration: &companion_core::overlay::loadscreen::Calibration) -> Vec<String> {
    let mut out = vec![format!(
        "<svg aria-hidden=\"true\" focusable=\"false\" id=\"ls-calibration-preview\" viewBox=\"{}\">",
        loadscreen::PREVIEW_VIEW_BOX
    )];
    for rect in loadscreen::preview(calibration) {
        let stroke = rect
            .stroke
            .map_or(String::new(), |stroke| format!(" stroke=\"{stroke}\""));
        out.push(format!(
            "  <rect fill=\"{}\" height=\"{}\"{stroke} width=\"{}\" x=\"{}\" y=\"{}\">",
            rect.fill, rect.height, rect.width, rect.x, rect.y
        ));
    }
    out
}

fn calibration_view(stored: &mut Option<String>) -> (Value, [String; 3], bool) {
    // A text that does not parse is removed on its first read.
    if companion_core::overlay_cards::is_corrupt_json(stored.as_deref()) {
        *stored = None;
    }
    let c = loadscreen::read(stored.as_deref());
    let inputs = [
        loadscreen::js_number(c.scale),
        loadscreen::js_number(c.x),
        loadscreen::js_number(c.y),
    ];
    let view = json!({
        "on": c.enabled,
        "inputs": inputs,
        "outputs": [loadscreen::output_text(c.scale), loadscreen::output_text(c.x), loadscreen::output_text(c.y)],
        "preview": preview_lines(&c),
        "stored": stored,
    });
    (view, inputs, c.enabled)
}

#[test]
fn the_loading_screen_calibration_reproduces_the_js_golden() {
    let golden = cases("calibration/");
    assert!(golden.len() >= 12);
    for case in golden {
        let spec = &case.args[1];
        let mut stored: Option<String> = spec["values"]["loadingCalibration_v1"]
            .as_str()
            .map(str::to_owned);
        let (first, mut inputs, mut on) = calibration_view(&mut stored);
        let mut views = vec![first];
        for op in spec["ops"].as_array().expect("ops") {
            let mut save = false;
            match op["op"].as_str().expect("an op") {
                "on" => {
                    on = op["checked"].as_bool().expect("a state");
                    save = true;
                }
                "input" => {
                    let (index, range) = match op["key"].as_str().expect("a key") {
                        "scale" => (0, loadscreen::SCALE),
                        "x" => (1, loadscreen::OFFSET),
                        _ => (2, loadscreen::OFFSET),
                    };
                    inputs[index] = sanitize_range(op["value"].as_str().expect("a value"), range);
                    save = true;
                }
                "reset" => stored = None,
                "remote" => stored = op["value"].as_str().map(str::to_owned),
                _ => {}
            }
            if save {
                let number = |text: &String| text.parse::<f64>().expect("a number");
                stored = Some(loadscreen::save_text(
                    on,
                    number(&inputs[0]),
                    number(&inputs[1]),
                    number(&inputs[2]),
                ));
            }
            let (view, next_inputs, next_on) = calibration_view(&mut stored);
            inputs = next_inputs;
            on = next_on;
            views.push(view);
        }
        assert_replay(&case.id, views, &case.result);
    }
}

// ---- hold rows, hotkeys, polled keys ---------------------------------------------------------

use companion_core::overlay_cards::hold::{
    build_hotkeys, hold_rows, hotkey_change, monitored_keys, select_value, Direction, HoldDoc,
    MonitorSync,
};
use std::collections::BTreeMap;

#[test]
fn the_keys_handed_to_the_backend_at_the_binding_reproduce_the_js_golden() {
    let golden = cases("monitor/bind-");
    assert!(golden.len() >= 12);
    for case in golden {
        let values = &case.args[1]["values"];
        let mut hold = values["overlayHold_v1"].as_str().map(str::to_owned);
        let mut hotkeys_text = values["buildHotkeys_v1"].as_str().map(str::to_owned);
        // A corrupt value is removed on its first read.
        let (doc, corrupt) = HoldDoc::read(hold.as_deref());
        if corrupt {
            hold = None;
        }
        if companion_core::overlay_cards::is_corrupt_json(hotkeys_text.as_deref()) {
            hotkeys_text = None;
        }
        let hotkeys = build_hotkeys(hotkeys_text.as_deref());
        let rows: Vec<Value> = hold_rows(&doc)
            .iter()
            .map(|row| json!({ "panel": row.panel, "mode": row.mode, "key": row.key, "keyDisabled": row.key_disabled }))
            .collect();
        let actual = json!({
            "keys": [monitored_keys(&doc, &hotkeys)],
            "holdStored": hold, "hotkeysStored": hotkeys_text, "rows": rows,
            "selects": [select_value(&hotkeys.0), select_value(&hotkeys.1)],
        });
        assert_eq!(actual, case.result, "{}", case.id);
    }
}

/// Which storage keys move the polled list.
fn polled(key: &str) -> bool {
    key == "overlayHold_v1" || key == "buildHotkeys_v1"
}

fn keys_of(store: &BTreeMap<String, String>) -> Vec<String> {
    let (doc, _) = HoldDoc::read(store.get("overlayHold_v1").map(String::as_str));
    monitored_keys(
        &doc,
        &build_hotkeys(store.get("buildHotkeys_v1").map(String::as_str)),
    )
}

#[test]
fn the_polled_keys_follow_the_storage_and_go_out_only_when_they_change() {
    let case = &cases("monitor/signature")[0];
    let mut store: BTreeMap<String, String> = BTreeMap::new();
    let mut sync = MonitorSync::default();
    let mut sent: Vec<Vec<String>> = sync.update(&keys_of(&store)).into_iter().collect();
    let mut steps = Vec::new();
    for op in case.args[1]["ops"].as_array().expect("ops") {
        let key = op["key"].as_str().expect("a key");
        match op["value"].as_str() {
            Some(value) => store.insert(key.to_owned(), value.to_owned()),
            None => store.remove(key),
        };
        if polled(key) {
            sent.extend(sync.update(&keys_of(&store)));
        }
        steps.push(json!(sent));
    }
    assert_eq!(Value::Array(steps), case.result);
}

#[test]
fn itemdiff_always_mode_still_polls_its_key_after_a_change() {
    let (doc, _) = HoldDoc::read(Some(r#"{"itemdiff":{"mode":"always","key":"X"}}"#));
    let mut sync = MonitorSync::default();
    assert_eq!(
        sync.update(&monitored_keys(&doc, &build_hotkeys(None))),
        Some(vec!["Tab".to_owned(), "X".to_owned()])
    );
    let changed = doc.with_row("itemdiff", "always", "V").unwrap();
    let (doc, _) = HoldDoc::read(Some(&changed));
    assert_eq!(
        sync.update(&monitored_keys(&doc, &build_hotkeys(None))),
        Some(vec!["Tab".to_owned(), "V".to_owned()])
    );
    assert_eq!(doc.config("itemdiff").mode, "hold");
}

#[test]
fn a_failed_push_goes_out_again_with_the_same_keys() {
    let mut sync = MonitorSync::default();
    let keys = vec!["Tab".to_owned()];
    assert_eq!(sync.update(&keys), Some(keys.clone()));
    assert_eq!(sync.update(&keys), None, "an unchanged list stays home");
    sync.failed(&keys);
    assert_eq!(
        sync.update(&keys),
        Some(keys.clone()),
        "the failure forgets the list"
    );
    // A newer list that replaced the failed one is not forgotten by a late failure.
    let newer = vec!["Tab".to_owned(), "C".to_owned()];
    assert_eq!(sync.update(&newer), Some(newer.clone()));
    sync.failed(&keys);
    assert_eq!(sync.update(&newer), None);
}

#[test]
fn a_hold_row_change_writes_the_document_like_the_js() {
    let golden = cases("hold/");
    assert!(golden.len() >= 8);
    for case in golden {
        let spec = &case.args[1];
        let mut hold: Option<String> = spec["values"]["overlayHold_v1"].as_str().map(str::to_owned);
        let (_, corrupt) = HoldDoc::read(hold.as_deref());
        if corrupt {
            hold = None;
        }
        let mut sync = MonitorSync::default();
        let mut sent: Vec<Vec<String>> = {
            let (doc, _) = HoldDoc::read(hold.as_deref());
            sync.update(&monitored_keys(&doc, &build_hotkeys(None)))
                .into_iter()
                .collect()
        };
        let mut steps = Vec::new();
        for op in spec["ops"].as_array().expect("ops") {
            let (doc, _) = HoldDoc::read(hold.as_deref());
            let config = doc.config(op["panel"].as_str().expect("a panel"));
            let value = op["value"].as_str().expect("a value");
            let (mode, key) = if op["select"] == "mode" {
                (value, config.key.as_str())
            } else {
                (config.mode.as_str(), value)
            };
            if let Some(text) = doc.with_row(op["panel"].as_str().expect("a panel"), mode, key) {
                hold = Some(text);
            }
            let (doc, _) = HoldDoc::read(hold.as_deref());
            sent.extend(sync.update(&monitored_keys(&doc, &build_hotkeys(None))));
            let rows: Vec<Value> = hold_rows(&doc)
                .iter()
                .map(|row| json!([row.mode, row.key, row.key_disabled]))
                .collect();
            steps.push(json!({ "stored": hold, "rows": rows, "keys": sent }));
        }
        let expected: Vec<Value> = case.result.as_array().expect("steps").iter()
            .map(|step| json!({ "stored": step["stored"], "rows": step["rows"], "keys": step["keys"] }))
            .collect();
        assert_replay(&case.id, steps, &Value::Array(expected));
    }
}

#[test]
fn the_hotkey_selects_reproduce_the_js_golden() {
    let golden = cases("hotkeys/");
    assert!(golden.len() >= 6);
    for case in golden {
        let spec = &case.args[1];
        let mut stored: Option<String> = spec["values"]["buildHotkeys_v1"]
            .as_str()
            .map(str::to_owned);
        let lang = lang_of(spec["lang"].as_str().unwrap_or("en"));
        let mut sync = MonitorSync::default();
        let keys = |stored: &Option<String>| {
            monitored_keys(&HoldDoc::read(None).0, &build_hotkeys(stored.as_deref()))
        };
        let mut sent: Vec<Vec<String>> = sync.update(&keys(&stored)).into_iter().collect();
        let mut steps = Vec::new();
        for op in spec["ops"].as_array().expect("ops") {
            let (previous, next) = build_hotkeys(stored.as_deref());
            let (mut previous, mut next) = (select_value(&previous), select_value(&next));
            let direction = if op["which"] == "previous" {
                Direction::Previous
            } else {
                Direction::Next
            };
            let value = op["value"].as_str().expect("a value").to_owned();
            match direction {
                Direction::Previous => previous = value,
                Direction::Next => next = value,
            }
            let change = hotkey_change(&previous, &next, direction);
            stored = Some(change.text.clone());
            sent.extend(sync.update(&keys(&stored)));
            let (previous, next) = build_hotkeys(stored.as_deref());
            steps.push(json!({
                "previous": select_value(&previous), "next": select_value(&next),
                "stored": stored, "statusKey": change.status_key(),
                "status": t(change.status_key(), lang), "keys": sent,
            }));
        }
        assert_replay(&case.id, steps, &case.result);
    }
}

// ---- jungle: proposals, the merged calibration, the controller ---------------------------------------

use companion_core::overlay_cards::jungle::{
    confidence_percent, merge_calibration, validate_proposal, ClientRect, Controller, Inputs,
    JungleSettings, LiveContext, SetTicket,
};

#[test]
fn calibration_proposals_reproduce_the_js_golden() {
    let golden = cases("jungle/proposal-");
    assert!(golden.len() >= 14);
    for case in golden {
        let actual = match validate_proposal(&case.args[1]["value"]) {
            Some(proposal) => json!({
                "valid": {
                    "layoutKey": proposal.layout_key,
                    "rect": { "x": proposal.x, "y": proposal.y, "width": proposal.width, "height": proposal.height },
                    "confidence": proposal.confidence,
                },
                "percent": confidence_percent(proposal.confidence),
            }),
            None => json!({ "valid": null, "percent": null }),
        };
        assert!(
            json_close(&actual, &case.result),
            "{}: {actual} vs {}",
            case.id,
            case.result
        );
    }
}

#[test]
fn merged_calibrations_reproduce_the_js_golden() {
    let golden = cases("jungle/merge-");
    assert!(golden.len() >= 14);
    for case in golden {
        let spec = &case.args[1];
        let rect = &spec["rect"];
        let proposal = validate_proposal(&json!({
            "layoutKey": spec["layoutKey"], "rect": rect, "confidence": 0.9,
        }))
        .expect("a valid proposal");
        let merged = merge_calibration(&spec["all"], &proposal);
        let keys: Vec<&String> = merged.as_object().expect("an object").keys().collect();
        assert_eq!(
            json!({ "text": merged.to_string(), "keys": keys }),
            case.result,
            "{}",
            case.id
        );
    }
}

const ORACLE_NOW_MS: f64 = 1_700_000_000_000.0;

fn project_controller(controller: &Controller, now: f64) -> Value {
    json!({
        "current": controller.get().map(|s| json!({
            "revision": s.revision, "status": s.status, "reason": s.reason,
            "sessionKey": s.session_key, "gameTime": s.game_time, "config": s.config.to_value(),
            "observedAtUnixMs": s.observed_at_unix_ms,
        })),
        "error": controller.error(), "configError": controller.config_error(),
        "pending": controller.is_pending(),
        "effective": controller.effective_config().map(|config| config.to_value()),
        "live": controller.is_game_live(now),
    })
}

#[test]
fn the_tracker_controller_reproduces_the_js_golden() {
    let golden = cases("jungle/controller-");
    assert!(golden.len() >= 14);
    for case in golden {
        let spec = &case.args[1];
        let mut now = spec["now"].as_f64().unwrap_or(ORACLE_NOW_MS);
        let mut controller = Controller::default();
        let mut tickets: Vec<(String, SetTicket)> = Vec::new();
        let mut saved: Vec<Value> = Vec::new();
        let mut settled = serde_json::Map::new();
        let mut views = vec![project_controller(&controller, now)];
        for op in spec["ops"].as_array().expect("ops") {
            let mut extra = Value::Null;
            match op["op"].as_str().expect("an op") {
                "event" | "snapshot" => {
                    extra = json!({ "accepted": controller.accept(&op["snapshot"], now) })
                }
                "connect" => match op["load"]["error"].as_str() {
                    Some(error) => controller.hydrate(Err(error), now),
                    None => controller.hydrate(Ok(&op["load"]["snapshot"]), now),
                },
                "set" => {
                    let id = op["id"].as_str().expect("an id").to_owned();
                    match controller.begin_set(&op["patch"]) {
                        Ok(ticket) => {
                            saved.push(ticket.config.to_value());
                            tickets.push((id, ticket));
                        }
                        Err(message) => {
                            settled.insert(id, json!({ "ok": false, "message": message }));
                        }
                    }
                    extra = json!({ "synchronous": saved.len() });
                }
                "settle" => {
                    let index = op["index"].as_u64().expect("an index") as usize;
                    let (id, ticket) = tickets[index].clone();
                    let reply = match op["error"].as_str() {
                        Some(error) => Err(error.to_owned()),
                        None => Ok(&op["snapshot"]),
                    };
                    let outcome = controller.finish_set(&ticket, reply, now);
                    settled.insert(
                        id,
                        match outcome {
                            Ok(()) => json!({ "ok": true, "revision": controller.get().map(|s| s.revision) }),
                            Err(message) => json!({ "ok": false, "message": message }),
                        },
                    );
                }
                "now" => now = op["ms"].as_f64().expect("a time"),
                _ => {}
            }
            let mut view = project_controller(&controller, now);
            let fields = view.as_object_mut().expect("an object");
            fields.insert("extra".to_owned(), extra);
            fields.insert("settled".to_owned(), Value::Object(settled.clone()));
            fields.insert("savedConfigs".to_owned(), json!(saved));
            views.push(view);
        }
        assert_replay(&case.id, views, &case.result);
    }
}

// ---- jungle: the settings binder -------------------------------------------------------------------------------

fn live_context(spec: &Value) -> Option<LiveContext> {
    if !spec.is_object() {
        return None;
    }
    let rect = &spec["clientRect"];
    Some(LiveContext {
        layout_key: spec["layoutKey"].as_str().map(str::to_owned),
        client_rect: ClientRect::new(
            rect["x"].as_f64()?,
            rect["y"].as_f64()?,
            rect["width"].as_f64()?,
            rect["height"].as_f64()?,
        ),
        live_session_key: spec["liveSessionKey"].clone(),
        game_id: spec["gameId"].clone(),
    })
}

/// The snapshot the oracle's save stub answers with: the defaults of its
/// snapshot builder, the saved config, a revision above 100 and the status
/// the backend derives from `enabled`.
fn save_reply(config: &Value, saves: usize) -> Value {
    json!({
        "schemaVersion": 1, "revision": 100 + saves, "sessionKey": null,
        "status": if config["enabled"] == json!(true) { "waiting_game" } else { "disabled" },
        "reason": null, "config": config, "observedAtUnixMs": 0,
        "geometry": null, "jungler": null, "probability": null, "sighting": null,
    })
}

#[test]
fn the_tracker_settings_reproduce_the_js_golden() {
    let golden = cases("jungle/settings-");
    assert!(golden.len() >= 25);
    for case in golden {
        let spec = &case.args[1];
        let mut lang = lang_of(spec["lang"].as_str().unwrap_or("en"));
        let mut controller = Controller::default();
        let mut settings = JungleSettings::default();
        let mut record = CardRecord::default();
        let now = ORACLE_NOW_MS;
        let initial = spec.get("initial").cloned().unwrap_or_else(|| {
            json!({
                "schemaVersion": 1, "revision": 0, "sessionKey": null, "gameTime": null, "status": "disabled",
                "reason": null,
                "config": { "enabled": false, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
                "observedAtUnixMs": 0, "geometry": null, "jungler": null, "probability": null, "sighting": null,
            })
        });
        controller.hydrate(Ok(&initial), now);
        let mut in_game = spec["state"]["inGame"] == json!(true);
        let mut can_open = spec["state"]
            .get("canOpen")
            .is_none_or(|v| v == &json!(true));
        let mut speech = spec["state"]
            .get("speech")
            .is_none_or(|v| v == &json!(true));
        let mut live = live_context(&spec["context"]);
        let mut calibration: Option<String> = spec["values"]["minimapCalibration_v1"]
            .as_str()
            .map(str::to_owned);
        let mut flush_fails = false;
        let mut opened = 0u32;
        let mut saves: Vec<Value> = Vec::new();
        let mut held: Vec<SetTicket> = Vec::new();
        let mut detect: Option<companion_core::overlay_cards::jungle::CalContext> = None;
        let auto_save = spec["autoSave"] != json!(false);
        record.refresh(controller.enabled(), false, false);

        macro_rules! inputs {
            () => {
                Inputs {
                    controller: &controller,
                    in_game,
                    can_open,
                    live: live.as_ref(),
                    speech,
                    now_ms: now,
                    lang,
                }
            };
        }
        // The controller notified its listeners: the card refreshes like a
        // confirmed update, then the binder renders.
        macro_rules! render {
            () => {{
                record.refresh(controller.enabled(), true, controller.is_pending());
                settings.render(&inputs!());
            }};
        }
        macro_rules! observe {
            () => {{
                let inputs = inputs!();
                let view = settings.view(&inputs);
                let card = record.view(Some(companion_core::overlay_cards::card::External {
                    pending: controller.is_pending(),
                    failed: controller.config_error().is_some() || controller.error().is_some(),
                }));
                let node = |checked: bool| json!({ "checked": checked, "disabled": view.switches_disabled });
                json!({
                    "enabled": node(view.enabled_checked), "heatmap": node(view.heatmap_checked), "callouts": node(view.callouts_checked),
                    "lost": {
                        "value": view.lost_value.clone().unwrap_or_else(|| "15".to_owned()),
                        "disabled": view.lost_disabled,
                        "text": view.lost_text.clone().unwrap_or_else(|| "15".to_owned()),
                    },
                    "status": view.status, "calloutsStatus": view.callouts_status,
                    "open": view.open_disabled, "detect": view.detect_disabled,
                    "calStatus": view.calibration_status,
                    "proposalHidden": view.proposal_hidden, "proposalText": view.proposal_text.clone(),
                    "confirm": view.confirm_disabled,
                    "card": {
                        "state": card.state, "error": card.error.to_string(),
                        "rootBusy": if card.busy { json!("true") } else { Value::Null },
                        "toggle": { "checked": view.enabled_checked, "disabled": view.switches_disabled, "busy": null, "title": null, "titleKey": null },
                        "status": status_text(&card, lang),
                    },
                    "opened": opened, "saves": saves, "calibration": calibration,
                })
            }};
        }
        // The first render runs at the binding.
        render!();
        let mut views = vec![observe!()];
        for op in spec["ops"].as_array().expect("ops") {
            match op["op"].as_str().expect("an op") {
                "snapshot" => {
                    controller.accept(&op["snapshot"], now);
                    render!();
                }
                "toggle" => {
                    let patch = match op["which"].as_str().expect("a switch") {
                        "enabled" => json!({ "enabled": op["checked"] }),
                        "heatmap" => json!({ "heatmapEnabled": op["checked"] }),
                        _ => json!({ "calloutsEnabled": op["checked"] }),
                    };
                    commit(
                        &mut controller,
                        &patch,
                        now,
                        &mut saves,
                        &mut held,
                        auto_save,
                    );
                    render!();
                }
                "save-settle" => {
                    let ticket = held[op["index"].as_u64().expect("an index") as usize].clone();
                    let reply = match op["error"].as_str() {
                        Some(error) => Err(error.to_owned()),
                        None => Ok(&op["snapshot"]),
                    };
                    let _ = controller.finish_set(&ticket, reply, now);
                    render!();
                }
                "lost-input" => settings.slider_input(op["value"].as_str().expect("a value")),
                "lost-change" => {
                    settings.slider_change();
                    let value: f64 = op["value"]
                        .as_str()
                        .expect("a value")
                        .parse()
                        .expect("a number");
                    commit(
                        &mut controller,
                        &json!({ "lostAfterSeconds": value }),
                        now,
                        &mut saves,
                        &mut held,
                        auto_save,
                    );
                    render!();
                }
                "open" => {
                    if !settings.view(&inputs!()).open_disabled {
                        opened += 1;
                    }
                }
                "detect" => {
                    if !settings.view(&inputs!()).detect_disabled {
                        detect = settings.begin_detect(&inputs!());
                    }
                    render!();
                }
                "detect-settle" => {
                    if let Some(context) = detect.take() {
                        let reply = match op["error"].as_str() {
                            Some(error) => Err(error.to_owned()),
                            None => Ok(&op["value"]),
                        };
                        let inputs = inputs!();
                        settings.finish_detect(&inputs, &context, reply);
                    }
                    render!();
                }
                "confirm" => {
                    if !settings.view(&inputs!()).confirm_disabled {
                        if let Some(chosen) = settings.begin_confirm(&inputs!()) {
                            let all: Value = calibration
                                .as_deref()
                                .and_then(|text| serde_json::from_str(text).ok())
                                .unwrap_or_else(|| json!({}));
                            let merged = merge_calibration(&all, &chosen);
                            // The write lands in the store first; a failing
                            // flush rolls it back.
                            let before = calibration.clone();
                            calibration = Some(merged.to_string());
                            let result = if flush_fails {
                                calibration = before;
                                Err("disk".to_owned())
                            } else {
                                Ok(())
                            };
                            settings.finish_confirm(lang, &chosen, result);
                        }
                    }
                    render!();
                }
                "discard" => {
                    settings.discard();
                    render!();
                }
                "context" => {
                    live = live_context(&op["value"]);
                    render!();
                }
                "game" => {
                    in_game = op["inGame"].as_bool().unwrap_or(in_game);
                    can_open = op["canOpen"].as_bool().unwrap_or(can_open);
                    speech = op["speech"].as_bool().unwrap_or(speech);
                    render!();
                }
                "live" => render!(),
                "flush-fail" => flush_fails = op["on"] == json!(true),
                "lang" => {
                    lang = lang_of(op["lang"].as_str().expect("a language"));
                    render!();
                }
                _ => {}
            }
            views.push(observe!());
        }
        assert_replay(&case.id, views, &case.result);
    }
}

/// `commit(patch)`: save a patch through the controller; the oracle's stub
/// either answers at once or holds the reply.
fn commit(
    controller: &mut Controller,
    patch: &Value,
    now: f64,
    saves: &mut Vec<Value>,
    held: &mut Vec<SetTicket>,
    auto_save: bool,
) {
    let Ok(ticket) = controller.begin_set(patch) else {
        return;
    };
    let config = ticket.config.to_value();
    saves.push(config.clone());
    held.push(ticket.clone());
    if auto_save {
        let reply = save_reply(&config, held.len());
        let _ = controller.finish_set(&ticket, Ok(&reply), now);
    }
}

#[test]
fn jungle_minute_limit_is_optional_and_strictly_validated() {
    use companion_core::overlay::jungler::{build_config, normalize_config};
    assert_eq!(
        companion_core::overlay::jungler::active_until_options(Some(60)).collect::<Vec<_>>(),
        vec![5, 8, 10, 12, 14, 15, 20, 25, 30, 60]
    );
    assert_eq!(
        companion_core::overlay::jungler::active_until_options(Some(6)).collect::<Vec<_>>(),
        vec![5, 6, 8, 10, 12, 14, 15, 20, 25, 30]
    );
    let whole = build_config(&json!({}), None).unwrap();
    assert!(whole.get("activeUntilMinute").is_none());
    assert!(
        build_config(&json!({"activeUntilMinute": null}), Some(&whole))
            .unwrap()
            .get("activeUntilMinute")
            .is_none()
    );
    for minute in [5, 15, 60] {
        let config = build_config(&json!({"activeUntilMinute": minute}), Some(&whole)).unwrap();
        assert_eq!(config["activeUntilMinute"], minute);
        let mut controller = Controller::default();
        controller.hydrate(Ok(&save_reply(&config, 0)), 0.0);
        assert_eq!(
            controller.effective_config().unwrap().active_until_minute,
            Some(minute as u16)
        );
        let cleared = controller
            .begin_set(&json!({"activeUntilMinute": null}))
            .unwrap();
        assert_eq!(cleared.config.active_until_minute, None);
    }
    for invalid in [json!(4), json!(61), json!(5.5), json!("15"), json!(true)] {
        assert!(build_config(&json!({"activeUntilMinute": invalid}), Some(&whole)).is_err());
        let mut raw = whole.clone();
        raw["activeUntilMinute"] = invalid;
        assert!(normalize_config(&raw).is_none());
    }
}

// ---- the model: preflight and the card texts ---------------------------------------------------------------------

use companion_core::overlay_cards::model::{OverlayModel, ViewCtx};
use companion_core::prefs::PrefStore;

fn store_with(lang: &str, values: &Value) -> PrefStore {
    let mut entries: Vec<(String, String)> = vec![("uiLang_v1".to_owned(), lang.to_owned())];
    if let Some(map) = values.as_object() {
        for (key, value) in map {
            entries.push((
                key.clone(),
                value.as_str().expect("a stored string").to_owned(),
            ));
        }
    }
    PrefStore::with_snapshot("main", entries)
}

fn default_snapshot() -> Value {
    json!({
        "schemaVersion": 1, "revision": 0, "sessionKey": null, "gameTime": null, "status": "disabled",
        "reason": null,
        "config": { "enabled": false, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
        "observedAtUnixMs": 0, "geometry": null, "jungler": null, "probability": null, "sighting": null,
    })
}

fn relic_off() -> Value {
    let relics: Vec<Value> = (1..=4)
        .map(|i| json!({ "id": format!("heal:{i}"), "state": "unknown", "pickupGameTime": null, "nextSpawnGameTime": null, "assumption": null }))
        .collect();
    json!({
        "schemaVersion": 1, "revision": 0, "sessionKey": null, "status": "off", "reason": null,
        "observedAtUnixMs": null, "relics": relics,
    })
}

/// The page as main.js leaves it after the binding with every default.
fn bound_model(
    store: &PrefStore,
    ctx: &ViewCtx,
    loadscreen: bool,
    jungle: Option<Value>,
) -> OverlayModel {
    let mut model = OverlayModel::new();
    model
        .control
        .control
        .accept(&json!({ "enabled": true, "revision": 0 }));
    model
        .jungle
        .hydrate(Ok(&jungle.unwrap_or_else(default_snapshot)), ctx.now_ms);
    model.bind(store, ctx);
    model.relic_snapshot(&relic_off(), store);
    if let Some(number) = model.loadscreen.begin_enabled_hydration() {
        let reply = json!(loadscreen);
        model
            .loadscreen
            .finish_enabled_hydration(&mut model.records[6], number, Ok(&reply));
    }
    model.confirmed_update(6, store);
    model
}

fn quiet_ctx(lang: Lang) -> ViewCtx<'static> {
    ViewCtx {
        lang,
        now_ms: ORACLE_NOW_MS,
        in_game: false,
        fullscreen_hint: false,
        live: None,
        speech: true,
        config_status: "",
    }
}

#[test]
fn jungle_settings_text_matches_the_extended_golden_in_every_language() {
    for case in cases("texts/") {
        let code = case.id.rsplit('/').next().unwrap();
        let store = store_with(code, &json!({}));
        let ctx = quiet_ctx(lang_of(code));
        let mut model = if case.id.contains("/bound/") {
            bound_model(&store, &ctx, true, None)
        } else {
            OverlayModel::new()
        };
        if case.id.contains("/bound/") {
            model.loadscreen.begin_live_hydration();
            model
                .loadscreen
                .finish_live_hydration(&mut model.records[6], Ok((&json!(true), &json!(true))));
        }
        let index = CARDS.iter().position(|card| card.id == "jungler").unwrap() + 1;
        assert_eq!(
            model.texts(&store, &ctx)[index],
            case.result[index].as_str().unwrap(),
            "{}: jungle text",
            case.id
        );
    }
}

#[test]
fn the_card_texts_reproduce_the_js_golden() {
    let golden = cases("texts/");
    assert_eq!(golden.len(), 10, "five languages, unbound and bound");
    for case in golden {
        let lang_code = case.id.rsplit('/').next().expect("a language");
        let lang = lang_of(lang_code);
        let store = store_with(lang_code, &json!({}));
        let ctx = quiet_ctx(lang);
        let model = if case.id.contains("/bound/") {
            let mut model = bound_model(&store, &ctx, true, None);
            // The live switches were hydrated too.
            model.loadscreen.begin_live_hydration();
            model
                .loadscreen
                .finish_live_hydration(&mut model.records[6], Ok((&json!(true), &json!(true))));
            model
        } else {
            OverlayModel::new()
        };
        let texts = model.texts(&store, &ctx);
        let expected: Vec<&str> = case
            .result
            .as_array()
            .expect("texts")
            .iter()
            .map(|t| t.as_str().expect("a text"))
            .collect();
        assert_eq!(texts.len(), expected.len(), "{}", case.id);
        for (index, (got, want)) in texts.iter().zip(&expected).enumerate() {
            assert_eq!(got, want, "{}: card {index}", case.id);
        }
    }
}

#[test]
fn the_preflight_reproduces_the_js_golden() {
    let golden = cases("preflight/");
    assert!(golden.len() >= 14);
    for case in golden {
        let spec = &case.args[1];
        let lang = lang_of(spec["lang"].as_str().unwrap_or("en"));
        let store = store_with(spec["lang"].as_str().unwrap_or("en"), &spec["values"]);
        let ctx = ViewCtx {
            fullscreen_hint: spec["fullscreen"] == json!(true),
            ..quiet_ctx(lang)
        };
        let jungle = (spec["jungle"] == json!(true)).then(|| {
            let mut snapshot = default_snapshot();
            snapshot["config"]["enabled"] = json!(true);
            snapshot["status"] = json!("waiting_game");
            snapshot["revision"] = json!(1);
            snapshot
        });
        let mut model = OverlayModel::new();
        match spec.get("control") {
            Some(Value::Null) => {}
            Some(snapshot) => {
                model
                    .control
                    .control
                    .accept(&json!({ "enabled": true, "revision": 0 }));
                model.control.control.accept(snapshot);
            }
            None => {
                model
                    .control
                    .control
                    .accept(&json!({ "enabled": true, "revision": 0 }));
            }
        }
        model
            .jungle
            .hydrate(Ok(&jungle.unwrap_or_else(default_snapshot)), ctx.now_ms);
        model.bind(&store, &ctx);
        model.relic_snapshot(&relic_off(), &store);
        if let Some(number) = model.loadscreen.begin_enabled_hydration() {
            let reply = spec.get("loadscreen").cloned().unwrap_or(json!(true));
            model
                .loadscreen
                .finish_enabled_hydration(&mut model.records[6], number, Ok(&reply));
        }
        let flight = model.preflight(&store, ctx.fullscreen_hint);
        let row = |row: &companion_core::overlay_cards::preflight::Row| {
            json!({
                "chip": row.chip_class(), "chipText": t(row.chip_key(), lang), "chipKey": row.chip_key(), "text": row.text(lang),
            })
        };
        let actual = json!({
            "modules": row(&flight.modules), "hold": row(&flight.hold), "fullscreen": row(&flight.fullscreen),
            "changeHidden": flight.change_hidden,
            "result": { "cls": flight.result_class(), "key": flight.result_key(), "text": t(flight.result_key(), lang) },
        });
        assert_eq!(actual, case.result, "{}", case.id);
    }
}

// ---- the settings preview ---------------------------------------------------------------------

use companion_core::items::{ItemContext, ItemDb};
use companion_core::overlay_cards::preview::Page;
use std::rc::Rc;

const ITEM_VERSION: &str = "16.18.1";

/// The preview catalog of the Playwright overlay specs, normalized like the
/// oracle's `LolData.normalizeItemData`.
fn preview_items() -> Rc<ItemDb> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/items-preview-16.18.1.json");
    let fixture: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the preview catalog exists"))
            .expect("the preview catalog is JSON");
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        ITEM_VERSION,
        "en_US",
    )
    .expect("the preview catalog normalizes")
    .with_versions(Some(ITEM_VERSION.to_owned()), Some(ITEM_VERSION.to_owned()));
    Rc::new(db)
}

/// What the oracle reads from the DOM, from the model's frame and diagram.
fn preview_observation(model: &OverlayModel, lang: Lang) -> Value {
    let painted = model.preview.frame().paint(lang);
    let diagram = model.preview.diagram().paint(lang);
    let status_key = model.hotkey_status;
    let can_cycle = model.preview.frame().can_cycle;
    json!({
        "hidden": false,
        "text": painted.text(),
        "background": painted.background,
        "icon": painted.icon,
        "name": painted.name,
        "total": painted.total,
        "scale": painted.scale,
        "components": painted.components.iter().map(|row| json!({
            "affordable": row.affordable, "icon": row.icon, "title": row.name,
            "name": row.name, "missing": row.missing, "label": row.label,
            "now": row.now.to_string(), "width": row.width,
        })).collect::<Vec<_>>(),
        "note": painted.note,
        "prevDisabled": !can_cycle,
        "nextDisabled": !can_cycle,
        "statusKey": status_key,
        "status": status_key.map(|key| t(key, lang).into_owned()).unwrap_or_default(),
        "chainKey": diagram.chain_default.then_some("settings.overlay.diagram.chain"),
        "chainText": diagram.chain_default.then(|| t("settings.overlay.diagram.chain", lang).into_owned()),
        "chips": diagram.chips.iter().map(|chip| json!({
            "on": chip.on, "icon": chip.icon, "name": chip.name,
        })).collect::<Vec<_>>(),
        "exampleKey": diagram.example_default.then_some("settings.overlay.diagram.example"),
        "example": diagram.example,
        "previewTarget": model.preview.dataset_target().map(|id| id.to_string()),
    })
}

#[test]
fn the_settings_preview_reproduces_the_js_golden() {
    let golden = cases("preview/");
    assert!(golden.len() >= 25, "the populated preview cases are there");
    let db = preview_items();
    for case in golden {
        let wire = &case.args[1];
        let mut lang = lang_of(wire["lang"].as_str().unwrap_or("en"));
        let mut store = store_with(lang.code(), &wire["values"]);
        let mut model = OverlayModel::new();
        let mut page = Page::default();
        if wire["items"] == json!(true) {
            page.db = Some(db.clone());
        }
        model.set_preview_page(page.clone());
        model.bind(&store, &quiet_ctx(lang));
        let mut steps = vec![preview_observation(&model, lang)];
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
                    model.set_preview_page(page.clone());
                }
                "gold" => model.gold_target(op["gold"].as_f64().unwrap_or(0.0), &store),
                "inline" => model.render_preview(&store),
                "cycle" => {
                    // A disabled button takes no click.
                    if model.preview.frame().can_cycle {
                        model.cycle_preview(op["dir"].as_i64().expect("a direction"), &store);
                    }
                }
                "store" => {
                    let key = op["key"].as_str().expect("a key");
                    match op["value"].as_str() {
                        Some(value) => store.set_item(key, value),
                        None => store.remove_item(key),
                    };
                    model.storage_changed(key, &store);
                }
                "lang" => lang = lang_of(op["code"].as_str().expect("a language")),
                other => panic!("unknown op {other}"),
            }
            steps.push(preview_observation(&model, lang));
        }
        let expected: Vec<Value> = case
            .result
            .as_array()
            .expect("steps")
            .iter()
            .map(|step| step["view"].clone())
            .collect();
        assert_replay(&case.id, steps, &Value::Array(expected));
    }
}

// ---- the mounted registry ids (ticket 78, gap 46) --------------------------------------------

/// Ticket 78, gap 46: mounting the old page created the global section and
/// twelve grid children, and the old case asserted that no two of the ids it
/// collected were equal (`new Set(ids).size`). The order and the counts are
/// pinned by the registry goldens; this scan adds the uniqueness over every
/// id the registry hands to the markup, the consent hint and the fullscreen
/// proxies included.
#[test]
fn every_id_the_registry_mounts_is_unique() {
    let mut ids: Vec<String> = Vec::new();
    for card in CARDS.iter() {
        ids.push(card.toggle_id.to_owned());
        ids.push(card.root_id());
        ids.push(card.title_id());
        ids.push(card.description_id());
        ids.push(card.status_id());
        ids.push(card.customize_id());
        ids.push(card.details_id());
        ids.push(card.caption_id.to_owned());
        if let Some(hint) = card.hint {
            ids.push(hint.id.to_owned());
        }
    }
    // The jungler card is bound by the tracker settings, so its hint and
    // status do not come from a `CardDef`; they are still ids of the page.
    ids.extend(["jungle-enabled-hint", "jungle-status"].map(str::to_owned));
    for row in HOLD_ROWS.iter() {
        ids.push(row.label_id());
    }
    ids.push(FULLSCREEN.root_id.to_owned());
    ids.push(FULLSCREEN.title_id.to_owned());
    ids.push(FULLSCREEN.caption_id.to_owned());
    for proxy in FULLSCREEN.proxies.iter() {
        ids.push(proxy.id.to_owned());
    }

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for id in &ids {
        *counts.entry(id.clone()).or_insert(0) += 1;
    }
    let duplicates: Vec<&String> = counts
        .iter()
        .filter(|(_, count)| **count > 1)
        .map(|(id, _)| id)
        .collect();
    assert!(duplicates.is_empty(), "ids mounted twice: {duplicates:?}");
    assert_eq!(ids.len(), counts.len());
}
