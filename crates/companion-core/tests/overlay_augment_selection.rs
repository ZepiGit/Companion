//! Golden tests for the augment selection consumer and the tier plates over
//! the cards: every case in `tests/golden/overlay_augment_selection.json` and
//! `overlay_augment_badges.json` (recorded from the running
//! `ui/augment-selection.js` and `ui/overlay.js` in jsdom by
//! `node tools/oracle/run.mjs`) must be reproduced by
//! `companion_core::overlay::augments`.
//!
//! A case is a setup and a list of ops; the golden result is the state after
//! each op. The replays below do what the pages do: an accepted event, the
//! master switch, a moving clock; the module under test only gets the data a
//! shell would hand it.

mod common;

use std::collections::BTreeMap;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::i18n::Lang;
use companion_core::overlay::augments::{
    badges, Badge, ChoiceRef, Controller, Env, Origin, PickRateColor, Source,
};
use companion_core::overlay_control::OverlayControl;
use serde_json::{json, Value};

fn args(case: &GoldenCase) -> &Vec<Value> {
    case.args.as_array().expect("args is a JSON array")
}

fn ops(case: &GoldenCase) -> &Vec<Value> {
    args(case)[2].as_array().expect("ops are an array")
}

fn number(value: &Value, key: &str) -> f64 {
    value[key]
        .as_f64()
        .unwrap_or_else(|| panic!("{key} is a number: {value}"))
}

fn check(cases: &[GoldenCase], minimum: usize, run: impl Fn(&GoldenCase) -> Value) {
    assert!(
        cases.len() >= minimum,
        "the golden file must record at least {minimum} cases, has {}",
        cases.len()
    );
    for case in cases {
        let actual = run(case);
        // Name the case before the comparison panics, so a red run points at it.
        std::panic::catch_unwind(|| assert_json_close(&actual, &case.result))
            .unwrap_or_else(|_| panic!("case {} diverges from the golden", case.id));
    }
}

/// The part of the current snapshot the consumers read, as the oracle records it.
fn current_of(controller: &Controller, now_ms: f64) -> Value {
    let Some(current) = controller.get(now_ms) else {
        return Value::Null;
    };
    let field = |key: &str| current.get(key).cloned().unwrap_or(Value::Null);
    let choices: Vec<Value> = current["choices"]
        .as_array()
        .expect("a kept snapshot has a choice list")
        .iter()
        .map(|choice| {
            json!({
                "slot": choice["slot"],
                "key": choice["key"],
                "hasCardRect": choice.get("cardRectPx").is_some_and(|rect| !rect.is_null()),
            })
        })
        .collect();
    json!({
        "generation": field("generation"),
        "revision": field("revision"),
        "phase": field("phase"),
        "dialogVisibility": field("dialogVisibility"),
        "offerId": field("offerId"),
        "matchSessionId": field("matchSessionId"),
        "championId": field("championId"),
        "mode": field("mode"),
        "modeVariant": field("modeVariant"),
        "uncertaintyReason": field("uncertaintyReason"),
        "hasGeometry": current.get("geometry").is_some_and(|geometry| !geometry.is_null()),
        "choices": choices,
    })
}

fn label(rated: Option<&str>) -> Value {
    rated.map_or(Value::Null, Value::from)
}

fn controller_state(
    controller: &Controller,
    now_ms: f64,
    held: &BTreeMap<String, ChoiceRef>,
    accepted: Option<bool>,
) -> Value {
    // The oracle's wall clock is 1000 s plus the elapsed milliseconds.
    let wall = 1000.0 + now_ms / 1000.0;
    let slots = controller.get(now_ms).map_or(0, |current| {
        current["choices"].as_array().map_or(0, Vec::len)
    });
    let ratings: Vec<Value> = (0..slots)
        .map(|slot| {
            let choice = controller.choice(slot).expect("a current choice");
            label(controller.rating(choice, wall))
        })
        .collect();
    let held: serde_json::Map<String, Value> = held
        .iter()
        .map(|(name, choice)| (name.clone(), label(controller.rating(*choice, wall))))
        .collect();
    json!({
        "accepted": accepted,
        "open": controller.is_open(),
        "visible": controller.is_visible(now_ms),
        "current": current_of(controller, now_ms),
        "ratings": ratings,
        "held": held,
    })
}

#[test]
fn the_selection_controller_reproduces_the_js_golden() {
    check(&load_golden("overlay_augment_selection"), 70, |case| {
        assert_eq!(case.function, "Date.__augmentSelectionOracle");
        let enabled = args(case)[1]["enabled"].as_bool() != Some(false);
        let mut controller = Controller::new(enabled);
        let mut now_ms = 0.0;
        let mut held: BTreeMap<String, ChoiceRef> = BTreeMap::new();
        let mut states = vec![controller_state(&controller, now_ms, &held, None)];
        for op in ops(case) {
            let mut accepted = None;
            match op["op"].as_str().expect("an op names itself") {
                "accept" => {
                    let transport = op["transportAge"].as_f64().unwrap_or(0.0);
                    accepted = Some(controller.accept(&op["payload"], now_ms, transport));
                }
                "enabled" => controller.set_enabled(
                    op["value"].as_bool().expect("a flag"),
                    op["authoritative"].as_bool().unwrap_or(true),
                ),
                "advance" => now_ms += number(op, "ms"),
                "hold" => {
                    let slot = number(op, "slot") as usize;
                    held.insert(
                        op["name"].as_str().expect("a name").to_owned(),
                        controller.choice(slot).expect("a choice to hold"),
                    );
                }
                other => panic!("no replay for the op {other}"),
            }
            states.push(controller_state(&controller, now_ms, &held, accepted));
        }
        Value::Array(states)
    });
}

/// The overlay page the oracle booted: the controller, the master switch, the
/// window and the clocks, moved by the same ops.
struct Page {
    controller: Controller,
    control: OverlayControl,
    storage: BTreeMap<String, String>,
    hidden: bool,
    moving: bool,
    origin: Option<(Value, Value)>,
    dpr: f64,
    width: f64,
    height: f64,
    /// The monotonic clock starts at one second; the wall clock at the pinned
    /// oracle time (`ORACLE_NOW_MS`).
    elapsed_ms: f64,
    /// When the page last drew, on the same line as `elapsed_ms`. The page
    /// rates the cards when it draws (an event of the stream, the master
    /// switch, the language, the Mayhem switch, move mode, the window), not
    /// while the clock merely passes a rating's own expiry.
    drawn_ms: f64,
}

const ORACLE_NOW_MS: f64 = 1_700_000_000_000.0;
const NEUTRAL: &str = "var(--fg, var(--text))";

impl Page {
    fn new(setup: &Value) -> Self {
        let storage = setup["storage"]
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(key, value)| {
                        (key.clone(), value.as_str().unwrap_or_default().to_owned())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let origin = setup
            .get("origin")
            .map(|origin| (origin["x"].clone(), origin["y"].clone()));
        let mut page = Self {
            // `create({ enabled: overlaysAllowed() })` while the switch is unknown.
            controller: Controller::new(false),
            control: OverlayControl::new(),
            storage,
            hidden: false,
            moving: false,
            origin: Some(origin.unwrap_or((json!(0), json!(0)))),
            dpr: setup["dpr"].as_f64().unwrap_or(1.0),
            width: setup["width"].as_f64().unwrap_or(1920.0),
            height: setup["height"].as_f64().unwrap_or(1080.0),
            elapsed_ms: 0.0,
            drawn_ms: 0.0,
        };
        // The page asks `get_overlay_control` on boot and the host says yes.
        page.control_event(&json!({ "enabled": true, "revision": 0 }));
        page
    }

    /// `overlayControl.onChange` of ui/overlay.js:910.
    fn control_event(&mut self, snapshot: &Value) {
        if self.control.accept(snapshot) {
            let allowed = self.control.is_enabled();
            if !allowed {
                self.moving = false;
            }
            self.controller
                .set_enabled(allowed, self.control.get().is_some());
            self.draw();
        }
    }

    /// The page draws now.
    fn draw(&mut self) {
        self.drawn_ms = self.elapsed_ms;
    }

    fn now_ms(&self) -> f64 {
        1000.0 + self.elapsed_ms
    }

    fn lang(&self) -> Lang {
        self.storage
            .get("uiLang_v1")
            .and_then(|code| Lang::from_code(code))
            .unwrap_or(Lang::En)
    }

    fn env(&self) -> Env {
        // `refreshOverlayOrigin`: both numbers finite, the ratio positive.
        let origin = self
            .origin
            .as_ref()
            .and_then(|(x, y)| Origin::new(x.as_f64()?, y.as_f64()?, self.dpr));
        Env {
            overlays_allowed: self.control.is_enabled(),
            window_hidden: self.hidden,
            moving: self.moving,
            origin,
            mayhem_enabled: self.storage.get("mayhemTier_v1").map(String::as_str) == Some("1"),
            viewport: (self.width, self.height),
            now_ms: self.now_ms(),
            wall_now_s: (ORACLE_NOW_MS + self.drawn_ms) / 1000.0,
            lang: self.lang(),
        }
    }

    fn apply(&mut self, op: &Value) {
        match op["op"].as_str().expect("an op names itself") {
            "emit" => match op["name"].as_str() {
                Some("augment-selection") => {
                    let now_ms = self.now_ms();
                    // A snapshot the consumer drops draws nothing.
                    if self.controller.accept(&op["payload"], now_ms, 0.0) {
                        self.draw();
                    }
                }
                other => panic!("no replay for the event {other:?}"),
            },
            "control" => self.control_event(&json!({
                "enabled": op["enabled"], "revision": op["revision"],
            })),
            "move" => {
                self.moving = self.control.is_enabled() && op["on"].as_bool() == Some(true);
                self.draw();
            }
            "storage" => {
                let key = op["key"].as_str().expect("a key");
                match op["value"].as_str() {
                    Some(value) => self.storage.insert(key.to_owned(), value.to_owned()),
                    None => self.storage.remove(key),
                };
                if matches!(key, "mayhemTier_v1" | "uiLang_v1") {
                    self.draw();
                }
            }
            "hidden" => {
                self.hidden = op["value"].as_bool().expect("a flag");
                self.draw();
            }
            "advance" => self.elapsed_ms += number(op, "ms"),
            "window" => {
                if let Some(dpr) = op["dpr"].as_f64() {
                    self.dpr = dpr;
                }
                if let Some(width) = op["width"].as_f64() {
                    self.width = width;
                }
                if let Some(height) = op["height"].as_f64() {
                    self.height = height;
                }
                if let Some(origin) = op.get("origin") {
                    self.origin = Some((origin["x"].clone(), origin["y"].clone()));
                }
                self.draw();
            }
            other => panic!("no replay for the op {other}"),
        }
    }
}

fn colour(color: PickRateColor) -> String {
    match color {
        PickRateColor::Neutral => NEUTRAL.to_owned(),
        PickRateColor::Rgb(r, g, b) => format!("rgb({r}, {g}, {b})"),
    }
}

/// A plate as the oracle read it off the DOM.
fn plate(badge: &Badge) -> Value {
    let m = &badge.metrics;
    let (source, pick_rate) = match &badge.source {
        Source::Blitz => ("Blitz".to_owned(), Value::Null),
        Source::PickRate {
            label,
            value,
            color,
        } => (
            format!("{label}{value}"),
            json!({ "label": label, "value": value, "color": colour(*color) }),
        ),
    };
    json!({
        "slot": badge.slot,
        "tier": badge.tier,
        "mode": badge.mode,
        "compact": badge.compact,
        "left": badge.left,
        "top": badge.top,
        "maxWidth": badge.max_width,
        "icon": m.icon,
        "tierFont": m.tier_font,
        "padding": m.padding,
        "gap": m.gap,
        "contextFont": m.context_font,
        "contextLine": m.context_line,
        "sourceFont": m.source_font,
        "sourceLine": m.source_line,
        "context": badge.context,
        "source": source,
        "pickRate": pick_rate,
    })
}

#[test]
fn the_tier_plates_reproduce_the_js_golden() {
    check(&load_golden("overlay_augment_badges"), 50, |case| {
        assert_eq!(case.function, "Date.__augmentBadgesOracle");
        let mut page = Page::new(&args(case)[1]);
        let mut states = Vec::new();
        for op in ops(case) {
            page.apply(op);
            let plates = badges(&page.controller, &page.env());
            states.push(json!({
                "hidden": plates.is_empty(),
                "badges": plates.iter().map(plate).collect::<Vec<_>>(),
            }));
        }
        Value::Array(states)
    });
}
