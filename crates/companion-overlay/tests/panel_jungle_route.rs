//! The static jungle route: the list `#jungle-route` and the path
//! `#jungle-route-minimap` with its ring.
//!
//! First the production path of the shell against the real page in the oracle
//! (`tests/golden/overlay_jungle_route_panel.json`): the list, the path, the
//! requests and the ring's restarts after every op. Then the colours and the
//! ring's animation against Chromium (`tests/golden/overlay_theme.json`), and
//! the egui side: the shell paints exactly those texts where the model puts
//! them, in a window of any size, and keeps repainting only while the ring
//! moves.

mod common;
mod jungle_route_replay;

use std::time::Duration;

use common::{overlay_element, ring_golden};
use companion_core::overlay::jungle_route::{At, RouteView, RING_BORDER_PX};
use companion_overlay::jungle_route::{
    ring_animates, ring_pose, RingClock, RingPose, RING_FRAME, RING_PERIOD,
};
use companion_overlay::panels::jungle_route as route_panel;
use companion_overlay::panels::PanelCtx;
use companion_overlay::store::OverlayState;
use companion_overlay::theme::{css_color, Theme};
use egui_kittest::Harness;
use jungle_route_replay::{
    assert_close, case, cases, install_test_fonts, layer_json, panel_json, Rig, Run,
};
use serde_json::{json, Value};

#[test]
fn the_route_reproduces_the_js_golden() {
    let cases = cases();
    assert!(cases.len() >= 50, "the golden holds {} cases", cases.len());
    let mut checked = 0;
    for case in cases {
        let mut run = Run::new(&case.setup);
        for (index, (op, expected)) in case.ops.iter().zip(&case.snapshots).enumerate() {
            let place = format!("{} op {index} ({})", case.id, op["op"]);
            run.apply(op);
            let (view, restarted) = run.view();
            let requests = run.new_requests();
            // The page draws at its own events; a bare clock move that lands
            // on a boundary leaves it as it was, while a frame shows the moment.
            if op["check"].as_bool() == Some(false) {
                continue;
            }
            let layer = view.as_ref().map_or(Value::Null, layer_json);
            assert_close(
                &view.as_ref().map_or(Value::Null, panel_json),
                &expected["panel"],
                &format!("{place} panel"),
            );
            assert_close(&layer, &expected["layer"], &format!("{place} layer"));
            assert_close(
                &json!(requests),
                &expected["requests"],
                &format!("{place} requests"),
            );
            let ring = if layer.is_null() {
                Value::Null
            } else {
                json!(restarted)
            };
            assert_eq!(ring, expected["ringRestarted"], "{place} ringRestarted");
            checked += 1;
        }
    }
    assert!(checked > 150, "the golden replays {checked} snapshots");
}

#[test]
fn an_answer_of_an_older_request_is_dropped_whether_it_is_a_route_or_an_error() {
    // Two sessions, so two requests; the first one's answers arrive last.
    for stale_is_error in [false, true] {
        let golden = case("a-late-answer-of-the-old-session-stays-silent");
        let mut run = Run::new(&golden.setup);
        run.play(&golden, 3);
        let (old, new) = (run.host.request(0), run.host.request(1));
        assert_ne!(old.id, new.id, "every request has an identity of its own");
        let answer = if stale_is_error {
            Err("offline".to_owned())
        } else {
            Ok(
                json!({ "status": "unavailable", "source": "blitz-junglePaths", "fetchedAtUnixMs": null, "steps": [] }),
            )
        };
        run.state.commit_jungle_route(old.id, answer);
        // Neither an `unavailable` nor a failure of the old request ends the
        // new one: it is still loading, and its own answer shows.
        let route = golden.ops[4]["response"].clone();
        run.state.commit_jungle_route(new.id, Ok(route));
        let (view, _) = run.view();
        let view = view.expect("the newest request's route shows");
        assert_eq!(view.texts.rows.len(), 3, "stale error: {stale_is_error}");
    }
}

#[test]
fn a_session_change_discards_the_old_route() {
    let golden = case("a-new-session-replaces-a-ready-route");
    let mut run = Run::new(&golden.setup);
    run.play(&golden, 2);
    assert!(run.view().0.is_some(), "the first session's route shows");
    run.play_from(&golden, 2, 4);
    // Between the new session's tick and its answer there is no route at all.
    assert!(run.view().0.is_none(), "the old route is gone");
    assert_eq!(run.host.requests.lock().unwrap().len(), 2);
}

#[test]
fn the_language_is_validated_like_the_pages() {
    // `uiLang_v1` that is no language code is English, not the key or an
    // empty string (`I18N.getLang`); a code is spoken.
    let english = case("language-xx");
    let mut run = Run::new(&english.setup);
    run.play(&english, 2);
    let title = run.view().0.expect("route").texts.title;
    assert_eq!(title, "Recommended jungle route");
    let german = case("language-de");
    let mut run = Run::new(&german.setup);
    run.play(&german, 2);
    assert_ne!(run.view().0.expect("route").texts.title, title);
}

#[test]
fn the_route_stays_apart_from_the_enemy_tracker() {
    // tests/preview/jungle-route.spec.js: the route reads and changes nothing
    // of the enemy jungler tracker, and opts nobody in.
    let golden = case("blue-route-appears-with-the-answer");
    let mut run = Run::new(&golden.setup);
    run.play(&golden, 2);
    assert!(run.view().0.is_some());
    assert!(run.state.jungle_tracker().is_none());
    assert_eq!(run.state.prefs().get("jungleTracker_v1"), None);
    // The only call the route made to the host is its own request.
    assert_eq!(run.host.requests.lock().unwrap().len(), 1);
}

#[test]
fn the_route_never_claims_progress() {
    // tests/preview/jungle-route.spec.js: no word of a finished or current
    // step on the panel, in any language.
    for id in [
        "language-de",
        "language-es",
        "language-ko",
        "blue-route-appears-with-the-answer",
    ] {
        let golden = case(id);
        let mut run = Run::new(&golden.setup);
        run.play(&golden, 2);
        let text = panel_json(&run.view().0.expect("route"))
            .to_string()
            .to_lowercase();
        for word in [
            "done",
            "completed",
            "current",
            "erledigt",
            "aktuell",
            "\u{2713}",
        ] {
            assert!(!text.contains(word), "{id}: the panel says {word}");
        }
    }
}

#[test]
fn the_colours_are_what_the_overlay_document_computes() {
    let theme = Theme::overlay();
    let palette = theme.jungle_route;
    let pairs = [
        ("jungle_route.border", theme.line),
        ("jungle_route.static_rule", theme.line),
        ("jungle_route.meta_rule", theme.line),
        ("jungle_route.background", theme.plate(55.0)),
        ("jungle_route.text", theme.plate_text),
        ("jungle_route.name", theme.plate_text),
        ("jungle_route.title", palette.title),
        ("jungle_route.static", palette.static_line),
        ("jungle_route.number", palette.number),
        ("jungle_route.time", palette.time),
        ("jungle_route.meta", palette.meta),
        ("jungle_route.note", theme.warn),
        ("jungle_route.link_first", palette.first),
        ("jungle_route.dot_first", palette.first),
        ("jungle_route.ring", palette.first),
        ("jungle_route.link_other", palette.other),
        ("jungle_route.dot_other", palette.other),
        ("jungle_route.digit", palette.digit),
        ("jungle_route.digit_outline", palette.digit_outline),
    ];
    for (key, color) in pairs {
        assert_eq!(
            color,
            overlay_element(key),
            "{key} differs from the computed overlay document"
        );
    }
    // The two tones are what the script writes as strings.
    use companion_core::overlay::jungle_route::Tone;
    assert_eq!(css_color("#ff941778"), palette.first);
    assert_eq!(Tone::First.css(), "rgba(255,148,23,0.47058823529411764)");
    assert_eq!(Tone::Other.css(), "rgba(255,255,255,0.47058823529411764)");
}

#[test]
fn the_ring_keyframes_are_what_chromium_interpolates() {
    let animated = ring_golden("animated");
    assert_eq!(animated["animationName"], "jungle-route-ring");
    assert_eq!(animated["duration"], "1s");
    assert_eq!(animated["timing"], "ease-out");
    assert_eq!(animated["iterations"], "infinite");
    assert_eq!(RING_PERIOD, Duration::from_secs(1));
    assert_eq!(animated["border"], format!("{RING_BORDER_PX}px"));
    let scale0 = animated["scale0"].as_f64().expect("scale0");
    let samples = animated["samples"].as_array().expect("samples");
    assert!(samples.len() > 20);
    for sample in samples {
        let ms = sample["milliseconds"].as_f64().expect("time");
        let pose = ring_pose(ms / 1000.0, scale0);
        // Chromium prints the matrix and the opacity with six digits.
        assert!(
            (pose.scale - sample["scale"].as_f64().unwrap()).abs() < 2e-6,
            "scale at {ms} ms: {} vs {}",
            pose.scale,
            sample["scale"]
        );
        assert!(
            (pose.opacity - sample["opacity"].as_f64().unwrap()).abs() < 2e-6,
            "opacity at {ms} ms: {} vs {}",
            pose.opacity,
            sample["opacity"]
        );
    }
}

#[test]
fn the_ring_stands_still_when_the_animation_is_off() {
    // `uiAnim_v1 = "0"` (`html.no-anim`) and the system's reduced motion both
    // leave the element without an animation: full box, fully opaque.
    for run in ["noAnim", "reducedMotion"] {
        let golden = ring_golden(run);
        assert_eq!(golden["animationName"], "none", "{run}");
        assert_eq!(golden["running"], false, "{run}");
        let still = RingPose::STILL;
        assert_eq!(
            golden["still"]["scale"].as_f64(),
            Some(still.scale),
            "{run}"
        );
        assert_eq!(
            golden["still"]["opacity"].as_f64(),
            Some(still.opacity),
            "{run}"
        );
    }
    let mut state = OverlayState::new();
    assert!(ring_animates(&state, false), "animations are on by default");
    assert!(
        !ring_animates(&state, true),
        "reduced motion stops the ring"
    );
    state.apply_storage_snapshot([("uiAnim_v1", "0")]);
    assert!(
        !ring_animates(&state, false),
        "uiAnim_v1 = 0 stops the ring"
    );
    state.apply_storage_snapshot([("uiAnim_v1", "1")]);
    assert!(ring_animates(&state, false));
    let clock = RingClock::default();
    assert_eq!(
        clock.pose(Duration::from_millis(300), 0.7, false),
        RingPose::STILL
    );
    assert_ne!(
        clock.pose(Duration::from_millis(300), 0.7, true),
        RingPose::STILL
    );
}

#[test]
fn the_animation_restarts_only_with_a_new_ring() {
    let golden = case("ticks-keep-the-path-and-never-refetch");
    let mut run = Run::new(&golden.setup);
    run.play(&golden, 2);
    let (view, _) = run.view();
    let started = run.state.evidence_now();
    assert!(view.is_some());
    run.clock.advance(400);
    let later = run.state.evidence_now();
    // The same route again keeps the animation where it is.
    assert!(!run.ring.observe(view.as_ref(), true, later));
    assert_eq!(
        (run.ring.phase(later) * 1000.0).round() as u64,
        400,
        "{started:?} to {later:?}"
    );
    // The path gone and back is a new ring; so is another route.
    assert!(!run.ring.observe(None, true, later));
    assert!(run.ring.observe(view.as_ref(), true, later));
    assert_eq!(run.ring.phase(later), 0.0);
    // One period later the animation is at its start again.
    let after = later + RING_PERIOD;
    assert!(run.ring.phase(after) < 1e-9);
}

#[test]
fn the_ring_starts_again_when_the_animation_is_switched_back_on() {
    // ui/theme.js removes `html.no-anim`, so `animation: none` goes away and the
    // animation begins at its first keyframe, however long the ring stood there.
    let browser = ring_golden("reEnabled");
    assert_eq!(browser["running"], true);
    assert_eq!(
        browser["beginsAtFirstKeyframe"], true,
        "Chromium begins the animation again instead of resuming it"
    );
    let golden = case("blue-route-appears-with-the-answer");
    let mut run = Run::new(&golden.setup);
    run.apply(&json!({ "op": "storage", "key": "uiAnim_v1", "value": "0" }));
    run.play(&golden, 2);
    let (view, _) = run.view();
    let view = view.expect("the route shows while the ring stands still");
    let scale0 = view.path().expect("a path").ring.scale0;
    run.clock.advance(750);
    run.view();
    let off = run.state.evidence_now();
    assert_eq!(run.ring.pose(off, scale0, false), RingPose::STILL);
    run.apply(&json!({ "op": "storage", "key": "uiAnim_v1", "value": "1" }));
    let (_, restarted) = run.view();
    assert!(!restarted, "the element stays, only its animation begins");
    let on = run.state.evidence_now();
    let pose = run.ring.pose(on, scale0, true);
    assert_eq!(pose, ring_pose(0.0, scale0));
    assert_eq!(pose.opacity, 1.0);
    run.clock.advance(250);
    run.view();
    let later = run.state.evidence_now();
    assert!((run.ring.phase(later) - 0.25).abs() < 1e-9);
    // The same for the system's reduced-motion preference.
    let started = run.ring.phase(later);
    run.ring.observe(Some(&view), false, later);
    run.clock.advance(500);
    let after = run.state.evidence_now();
    run.ring.observe(Some(&view), true, after);
    assert_eq!(run.ring.phase(after), 0.0, "was at {started}");
}

/// A window of `size` in which the shell has played `count` ops of a case.
fn shell_after(id: &str, count: usize, size: (f32, f32)) -> Rig {
    let golden = case(id);
    let mut rig = Rig::new(&golden.setup, egui::vec2(size.0, size.1));
    rig.play_case(&golden, count);
    rig
}

const TITLE: &str = "Recommended jungle route";

#[test]
fn the_shell_paints_the_blue_route() {
    let mut rig = shell_after("blue-route-appears-with-the-answer", 2, (1920.0, 1080.0));
    assert!(rig.painted(TITLE));
    assert!(rig.painted("Static recommendation \u{2014} no camp completion tracking"));
    for row in [
        "1 Red buff Expected 1:45",
        "2 Raptors Expected 1:59",
        "3 Gromp Expected 2:32",
    ] {
        assert!(rig.painted(row), "{row}");
    }
    assert!(rig.painted("Source: Blitz junglePaths"));
    // The source time is the fetch time of the answer, never "now".
    assert!(rig.painted("Fetched (UTC): 2026-10-16T00:00:00.000Z"));
    assert!(
        !rig.painted("panel:jungle-route"),
        "no placeholder behind the route"
    );
}

#[test]
fn the_shell_paints_the_korean_route() {
    // The Hangul title and rows reach a face of the fallback chain instead of
    // a missing glyph.
    let golden = case("language-ko");
    let mut run = Run::new(&golden.setup);
    run.play(&golden, 2);
    let title = run.view().0.expect("route").texts.title;
    assert_ne!(title, TITLE, "the title is Korean");
    let mut rig = shell_after("language-ko", 2, (1920.0, 1080.0));
    assert!(rig.painted(&title), "{title}");
}

#[test]
fn the_shell_paints_the_red_route() {
    let mut rig = shell_after("red-route-appears-with-the-answer", 2, (1920.0, 1080.0));
    for row in [
        "1 Red buff Expected 1:45",
        "2 Raptors Expected 1:59",
        "3 Gromp Expected 2:32",
    ] {
        assert!(rig.painted(row), "{row}");
    }
    let golden = case("red-route-appears-with-the-answer");
    assert_eq!(golden.snapshots[1]["panel"]["rows"][0]["campId"], 10);
    assert_eq!(golden.snapshots[1]["panel"]["rows"][2]["campId"], 14);
}

#[test]
fn without_smite_there_is_no_route_and_no_request() {
    let mut rig = shell_after("no-smite-no-request", 3, (1920.0, 1080.0));
    assert!(!rig.painted(TITLE));
    assert!(!rig.painted("panel:jungle-route"));
    assert!(rig.host.requests.lock().unwrap().is_empty());
}

#[test]
fn the_route_leaves_with_its_evidence_and_returns_with_the_next_tick() {
    let golden = case("the-route-ends-with-the-live-evidence-and-returns-with-a-tick");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 2);
    assert!(rig.painted("1 Red buff Expected 1:45"));
    // The boundary itself is still fresh; a millisecond later it is gone.
    rig.play(&golden.ops[2]);
    assert!(rig.painted("1 Red buff Expected 1:45"));
    rig.play(&golden.ops[3]);
    assert!(!rig.painted("1 Red buff Expected 1:45"));
    rig.play(&golden.ops[4]);
    assert!(rig.painted("1 Red buff Expected 1:45"));
}

#[test]
fn move_mode_shows_the_frame_and_the_hidden_window_nothing() {
    let golden = case("move-mode-and-a-hidden-window-show-no-route");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 2);
    assert!(rig.painted("1 Red buff Expected 1:45"));
    // Move mode: the shell's frame with the panel's name, not the route.
    rig.play(&golden.ops[2]);
    assert!(!rig.painted("1 Red buff Expected 1:45"));
    assert!(rig.painted(TITLE), "the move chrome carries the panel name");
    rig.play(&golden.ops[3]);
    assert!(rig.painted("1 Red buff Expected 1:45"));
    rig.play(&golden.ops[4]);
    assert!(!rig.painted("1 Red buff Expected 1:45"));
    assert!(!rig.painted(TITLE));
    rig.play(&golden.ops[5]);
    assert!(rig.painted("1 Red buff Expected 1:45"));
}

#[test]
fn the_panel_is_placed_with_its_measured_size() {
    // No saved position: the stack column at 62 % of the width, 8 px down. A
    // window too narrow for the panel clamps it by the size it really has.
    let wide = {
        let rig = shell_after("blue-route-appears-with-the-answer", 2, (1920.0, 1080.0));
        rig.rect_of("1 Red buff Expected 1:45")
    };
    assert!((wide.left() - (1190.0 + 10.0)).abs() < 0.01, "{wide:?}");
    let narrow = {
        let rig = shell_after("blue-route-appears-with-the-answer", 2, (700.0, 600.0));
        rig.rect_of("1 Red buff Expected 1:45")
    };
    // The row spans the content width; plate padding and border are 10 px a
    // side, and the plate ends at the window's edge (its size rounded up).
    let right_edge = narrow.right() + 10.0;
    assert!(
        right_edge <= 700.0 + 0.01,
        "the plate sticks out: {right_edge}"
    );
    assert!(
        right_edge > 700.0 - 1.5,
        "the plate is clamped to the edge: {right_edge}"
    );
    assert!((narrow.width() - wide.width()).abs() < 0.01);
}

#[test]
fn the_ring_asks_for_frames_only_while_it_moves() {
    let golden = case("blue-route-appears-with-the-answer");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 2);
    rig.harness.run_steps(3);
    assert!(
        rig.repaint_delay() <= RING_FRAME,
        "an animating ring wants a frame every {RING_FRAME:?}, not {:?}",
        rig.repaint_delay()
    );
    // With `uiAnim_v1 = "0"` the ring stands still and the shell is back to
    // its idle tick (or the next evidence expiry).
    rig.play(&json!({ "op": "storage", "key": "uiAnim_v1", "value": "0" }));
    rig.harness.run_steps(3);
    assert!(
        rig.repaint_delay() > Duration::from_millis(100),
        "a still ring needs no frames: {:?}",
        rig.repaint_delay()
    );
    // Without a route there is nothing to animate either.
    rig.play(&json!({ "op": "storage", "key": "uiAnim_v1", "value": "1" }));
    rig.harness.run_steps(3);
    assert!(rig.repaint_delay() <= RING_FRAME);
    rig.play(&json!({ "op": "advance", "ms": 1300 }));
    rig.harness.run_steps(3);
    assert!(rig.repaint_delay() > Duration::from_millis(100));
}

/// A dark square under the painted route, as the game would show it.
const GAME: &str = "#1d2a24";

fn plate_snapshot(name: &str, view: &RouteView, size: egui::Vec2) {
    let theme = Theme::overlay();
    let view = view.clone();
    let mut harness = Harness::builder()
        .with_size(size)
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, css_color(GAME));
            let ctx = PanelCtx {
                theme: &theme,
                language: "en",
                scale: 1.0,
            };
            route_panel::paint(ui, &view, &ctx, 55.0);
        });
    harness.run();
    harness.snapshot(name);
}

/// The path with its points moved by `offset`, so the minimap sits in a small
/// canvas, and the ring at `phase` of its animation (`None`: standing still).
fn path_snapshot(name: &str, view: &RouteView, offset: (f64, f64), phase: Option<f64>, size: f32) {
    let theme = Theme::overlay();
    let mut view = view.clone();
    for point in view.points.iter_mut().flatten() {
        *point = At {
            x: point.x - offset.0,
            y: point.y - offset.1,
        };
    }
    let path = view.path().expect("a path");
    let pose = match phase {
        Some(phase) => ring_pose(phase, path.ring.scale0),
        None => RingPose::STILL,
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size, size))
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, css_color(GAME));
            route_panel::paint_path(ui, &path, pose, &theme);
        });
    harness.run();
    harness.snapshot(name);
}

fn view_of(id: &str, count: usize) -> RouteView {
    let golden = case(id);
    let mut run = Run::new(&golden.setup);
    run.play(&golden, count);
    run.view().0.expect("the case ends with a route on screen")
}

#[test]
fn snapshot_panel_blue() {
    plate_snapshot(
        "jungle_route_panel_blue",
        &view_of("blue-route-appears-with-the-answer", 2),
        egui::vec2(360.0, 200.0),
    );
}

#[test]
fn snapshot_panel_red() {
    plate_snapshot(
        "jungle_route_panel_red",
        &view_of("red-route-appears-with-the-answer", 2),
        egui::vec2(360.0, 200.0),
    );
}

#[test]
fn snapshot_panel_german() {
    plate_snapshot(
        "jungle_route_panel_german",
        &view_of("language-de", 2),
        egui::vec2(360.0, 230.0),
    );
}

#[test]
fn snapshot_panel_six_steps() {
    plate_snapshot(
        "jungle_route_panel_six_steps",
        &view_of("a-six-step-route-keeps-its-order", 2),
        egui::vec2(360.0, 260.0),
    );
}

#[test]
fn snapshot_panel_without_minimap_position() {
    let view = view_of("an-invalid-saved-frame-blocks-every-fallback", 2);
    assert!(view.texts.note.is_some() && view.points.is_none());
    plate_snapshot("jungle_route_panel_note", &view, egui::vec2(360.0, 220.0));
}

#[test]
fn snapshot_path_blue_mid_pulse() {
    path_snapshot(
        "jungle_route_path_blue",
        &view_of("blue-route-appears-with-the-answer", 2),
        (1560.0, 880.0),
        Some(0.5),
        260.0,
    );
}

#[test]
fn snapshot_path_red_still() {
    path_snapshot(
        "jungle_route_path_red_still",
        &view_of("red-route-appears-with-the-answer", 2),
        (1560.0, 760.0),
        None,
        260.0,
    );
}

#[test]
fn snapshot_path_single_step() {
    path_snapshot(
        "jungle_route_path_single_step",
        &view_of("a-single-step-has-no-link", 2),
        (1660.0, 920.0),
        Some(0.0),
        160.0,
    );
}

#[test]
fn the_minimap_publish_carries_the_markers_and_never_the_route() {
    use companion_overlay::bridge_frame;

    // overlay-w3-integration.test.mjs: the native minimap publish
    // (`publish_native_overlay_minimap`) is the marker frame of
    // ui/overlay.js:1128-1139. A route that shows on the same tick adds no
    // field to it and does not make the bridge send the frame again.
    let golden = case("blue-route-appears-with-the-answer");
    let mut setup = golden.setup.clone();
    setup["storage"]["timers_v1"] = json!("1");
    // The setup stores every value as the JSON text the prefs store holds.
    setup["storage"]["overlayHold_v1"] = json!(
        "{\"jungle-route\":{\"mode\":\"always\",\"key\":\"Tab\"},\"timers\":{\"mode\":\"always\",\"key\":\"Tab\"}}"
    );
    let mut run = Run::new(&setup);
    let binding = json!({
        "gameId": 900041,
        "sessionKey": "preview-jungle-route-blue",
        "observedAtUnixMs": 1_800_000_000_000i64,
        "gameClientRectPx": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
    });
    let mut tick = golden.ops[0].clone();
    tick["payload"]["evidenceBinding"] = binding.clone();
    run.apply(&tick);

    // The tick alone publishes the marker frame, with the live binding.
    let now = run.state.evidence_now();
    let before = bridge_frame::payload(&run.state, now).expect("a bound tick publishes");
    assert_eq!(
        before,
        json!({ "evidenceBinding": binding, "markers": [] }),
        "the frame of the tick"
    );
    // The event published this frame already (the pipe loop renders inside
    // the event); an unchanged frame is not sent a second time, which proves
    // the tick's frame went out with the event.
    assert_eq!(
        run.state
            .minimap_publisher_mut()
            .offer(Some(before.clone())),
        None,
        "the frame of the tick went out with the event and is not repeated"
    );

    // The route's answer arrives on the same tick.
    run.play_from(&golden, 1, 2);
    let (view, _) = run.view();
    let view = view.expect("the route shows");
    assert!(view.path().is_some(), "the minimap path is on screen");

    let after = bridge_frame::payload(&run.state, now).expect("still bound");
    assert_eq!(after, before, "a showing route adds nothing to the publish");
    let mut keys: Vec<&str> = after
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["evidenceBinding", "markers"],
        "only the frame's own two fields"
    );
    assert_eq!(
        run.state.minimap_publisher_mut().offer(Some(after)),
        None,
        "the route adds no frame to the publish"
    );
}
