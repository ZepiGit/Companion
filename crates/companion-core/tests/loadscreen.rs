//! Golden test for the loading-screen tracks: every case in
//! `tests/golden/overlay_loadscreen.json` (recorded from the running
//! `ui/loadscreen.js` in jsdom by `node tools/oracle/run.mjs`) must be
//! reproduced by `companion_core::overlay::loadscreen`.
//!
//! A case is a window size, storage values and a list of ops; the golden
//! result is the rendered DOM after each op. The replay below does what the
//! script's listeners do: an accepted event, a changed `lsField_*` /
//! `uiLang_v1` / `loadingCalibration_v1` key, a master-switch change and a
//! resize render; every other op leaves the stage as it was.

mod common;

use std::collections::BTreeMap;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::overlay::loadscreen::{
    run_label, Calibration, Controller, Env, FieldSwitches, FlyIn, Render,
};
use serde_json::{json, Value};

/// The `Env` the script reads at render time.
struct Window {
    width: f64,
    height: f64,
    storage: BTreeMap<String, String>,
    enabled: bool,
}

impl Window {
    fn env(&self) -> Env {
        let get = |key: &str| self.storage.get(key).map(String::as_str);
        Env {
            width: self.width,
            height: self.height,
            calibration: Calibration::from_pref(get("loadingCalibration_v1")),
            fields: FieldSwitches::from_lookup(get),
            enabled: self.enabled,
        }
    }
}

/// The DOM the oracle captured, built from a `Render`: the same keys in the
/// same order (`kind` is the CSS class, `title` the tooltip key).
fn dom(render: &Render) -> Value {
    let tracks: Vec<Value> = render
        .tracks
        .iter()
        .map(|track| {
            let glyphs = track.run.as_ref().map(|run| {
                run.iter()
                    .map(|won| if *won { '+' } else { '.' })
                    .collect::<String>()
            });
            let aria = track
                .run
                .as_ref()
                .map(|run| run_label(run, |key| key.to_owned()));
            json!({
                "team": track.team,
                "slot": track.slot,
                "lane": track.lane,
                "left": track.left,
                "top": track.top,
                "height": track.height,
                "settled": track.settled,
                "delayMs": track.delay_ms,
                "fields": track.fields.iter().map(|field| json!({
                    "kind": field.kind.class(),
                    "text": field.text,
                    "title": field.kind.title_key(),
                })).collect::<Vec<_>>(),
                "run": glyphs,
                "aria": aria,
            })
        })
        .collect();
    json!({
        "hidden": render.hidden,
        "reason": render.reason,
        "scale": render.scale,
        "tracks": tracks,
    })
}

/// What the script's `render()` runs: the render and its effects on the
/// generation's `hasRenderedGeneration`.
fn render(controller: &mut Controller, window: &Window) -> Render {
    controller.render_event(&window.env(), 0.0)
}

fn replay(case: &GoldenCase) -> Value {
    let args = case.args.as_array().expect("args is a JSON array");
    let setup = &args[1];
    let mut window = Window {
        width: setup["width"].as_f64().expect("setup has a width"),
        height: setup["height"].as_f64().expect("setup has a height"),
        storage: setup["storage"]
            .as_object()
            .map(|entries| {
                entries
                    .iter()
                    .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_owned()))
                    .collect()
            })
            .unwrap_or_default(),
        enabled: true,
    };
    let mut controller = Controller::new();
    // Before the first render the stage is the markup's `hidden` div.
    let mut shown = Render {
        reason: String::new(),
        hidden: true,
        scale: None,
        tracks: Vec::new(),
    };
    let mut states = Vec::new();
    for op in args[2].as_array().expect("ops are a JSON array") {
        match op["op"].as_str().expect("an op has a name") {
            "emit" => {
                if controller.receive(&op["payload"]) {
                    shown = render(&mut controller, &window);
                }
            }
            "storage" => {
                let key = op["key"].as_str().unwrap().to_owned();
                match op["value"].as_str() {
                    Some(value) => window.storage.insert(key.clone(), value.to_owned()),
                    None => window.storage.remove(&key),
                };
                if key.starts_with("lsField_")
                    || key == "uiLang_v1"
                    || key == "loadingCalibration_v1"
                {
                    shown = render(&mut controller, &window);
                }
            }
            "enabled" => {
                window.enabled = op["value"].as_bool().unwrap();
                shown = render(&mut controller, &window);
            }
            "resize" => {
                window.width = op["width"].as_f64().unwrap();
                window.height = op["height"].as_f64().unwrap();
                shown = render(&mut controller, &window);
            }
            other => panic!("unknown oracle op {other}"),
        }
        states.push(dom(&shown));
    }
    Value::Array(states)
}

#[test]
fn loadscreen_reproduces_the_js_golden() {
    let cases = load_golden("overlay_loadscreen");
    assert!(
        cases.len() >= 40,
        "the golden file must record at least 40 cases, has {}",
        cases.len()
    );
    for case in &cases {
        assert_eq!(case.function, "Date.__loadscreenOracle");
        let actual = replay(case);
        // Name the case before the comparison panics, so a red run points at it.
        std::panic::catch_unwind(|| assert_json_close(&actual, &case.result))
            .unwrap_or_else(|_| panic!("case {} diverges from the golden", case.id));
    }
}

/// An older snapshot of a generation never replaces a newer one (the
/// revision rule of `receive`), pinned without the DOM: the controller's own
/// counters say what it kept.
#[test]
fn an_older_snapshot_never_replaces_a_newer_one() {
    let snapshot = |generation: u64, revision: u64, active: bool| json!({ "active": active, "generation": generation, "revision": revision, "players": [] });
    let mut controller = Controller::new();
    assert!(controller.receive(&snapshot(2, 3, true)));
    assert!(
        !controller.receive(&snapshot(2, 2, true)),
        "an older revision of the same generation is dropped"
    );
    assert!(
        !controller.receive(&snapshot(2, 3, true)),
        "a repeated revision is dropped"
    );
    assert!(
        !controller.receive(&snapshot(1, 9, true)),
        "an older generation is dropped whatever its revision"
    );
    assert_eq!((controller.generation(), controller.revision()), (2, 3));
    assert!(controller.receive(&snapshot(2, 4, true)));
    assert_eq!((controller.generation(), controller.revision()), (2, 4));
    assert!(controller.receive(&snapshot(3, 1, true)));
    assert_eq!(
        (controller.generation(), controller.revision()),
        (3, 1),
        "a newer generation restarts the revisions"
    );
}

/// A generation that saw an end stays dead until a newer one starts.
#[test]
fn an_ended_generation_stays_dead() {
    let snapshot = |generation: u64, revision: u64, active: bool| json!({ "active": active, "generation": generation, "revision": revision, "players": [] });
    let mut controller = Controller::new();
    assert!(controller.receive(&snapshot(2, 3, true)));
    assert!(controller.receive(&snapshot(2, 4, false)));
    assert!(
        !controller.receive(&snapshot(2, 5, true)),
        "an active packet of an ended generation is ignored"
    );
    assert!(controller.receive(&snapshot(3, 1, true)));
}

/// A roster the tracks can be laid out for: ten players with a role and rank.
fn roster_payload(generation: u64, revision: u64) -> Value {
    let roles = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];
    let players: Vec<Value> = (0..10)
        .map(|i| {
            json!({
                "team": if i < 5 { 1 } else { 2 },
                "slot": i % 5,
                "self": i == 2,
                "mainRole": roles[i % 5],
                "tier": "GOLD",
                "division": "II",
            })
        })
        .collect();
    json!({
        "active": true, "generation": generation, "revision": revision,
        "players": players,
    })
}

fn game_window() -> Env {
    Window {
        width: 1920.0,
        height: 1080.0,
        storage: BTreeMap::new(),
        enabled: true,
    }
    .env()
}

/// The first render of a generation that places tracks starts the fly-in at
/// its own time; the paint that follows only reads it.
#[test]
fn the_first_render_that_places_tracks_starts_the_fly_in_at_that_time() {
    let mut controller = Controller::new();
    assert!(controller.fly_in().is_none());
    assert!(controller.receive(&roster_payload(1, 1)));
    let render = controller.render_event(&game_window(), 12.5);

    assert!(render.tracks.iter().all(|track| !track.settled));
    let fly_in = controller.fly_in().expect("the first render started it");
    assert_eq!(fly_in.started(), 12.5);
    // Own team in the top row: slot 0 at once, the other team's slot 4 last.
    assert_eq!(fly_in.delay_ms(1, 0), Some(0));
    assert_eq!(fly_in.delay_ms(1, 1), Some(45));
    assert_eq!(fly_in.delay_ms(2, 4), Some(9 * 45));
    assert_eq!(fly_in.delay_ms(3, 0), None, "not a node of that render");
    assert!(fly_in.running(12.5));
    assert!(fly_in.running(12.5 + 0.8));
    assert!(!fly_in.running(12.5 + 0.9), "9 * 45 ms + 0.42 s are over");
}

/// A render replaces the page's nodes: whatever follows the first render of a
/// generation ends its fly-in for good, and only a new generation starts one.
#[test]
fn a_later_render_ends_the_fly_in_of_its_generation_for_good() {
    let mut controller = Controller::new();
    assert!(controller.receive(&roster_payload(1, 1)));
    controller.render_event(&game_window(), 1.0);
    assert!(controller.fly_in().is_some());

    // The same environment rendered again, a time far inside the animation.
    let again = controller.render_event(&game_window(), 1.1);
    assert!(controller.fly_in().is_none());
    assert!(again.tracks.iter().all(|track| track.settled));
    assert!(again.tracks.iter().all(|track| track.delay_ms.is_none()));

    // Neither another render nor a newer snapshot of the generation brings it back.
    controller.render_event(&game_window(), 1.2);
    assert!(controller.receive(&roster_payload(1, 2)));
    controller.render_event(&game_window(), 1.3);
    assert!(controller.fly_in().is_none());

    // The next generation does.
    assert!(controller.receive(&roster_payload(2, 1)));
    controller.render_event(&game_window(), 2.0);
    assert_eq!(controller.fly_in().map(FlyIn::started), Some(2.0));
}

/// A render that places no track neither starts the fly-in nor spends the
/// generation's first render (`hasRenderedGeneration` stays false).
#[test]
fn a_render_without_tracks_leaves_the_first_render_to_a_later_one() {
    let mut controller = Controller::new();
    assert!(controller.receive(&roster_payload(1, 1)));
    let mut off = game_window();
    off.enabled = false;
    assert!(controller.render_event(&off, 1.0).tracks.is_empty());
    assert!(controller.fly_in().is_none());

    let on = controller.render_event(&game_window(), 2.0);
    assert!(on.tracks.iter().all(|track| !track.settled));
    assert_eq!(controller.fly_in().map(FlyIn::started), Some(2.0));
}

/// An end removes the nodes the fly-in ran on.
#[test]
fn an_ended_generation_leaves_no_fly_in() {
    let mut controller = Controller::new();
    assert!(controller.receive(&roster_payload(1, 1)));
    controller.render_event(&game_window(), 1.0);
    assert!(controller.receive(&json!({
        "active": false, "generation": 1, "revision": 2, "players": [],
    })));
    assert!(controller.fly_in().is_none());
}
