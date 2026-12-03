//! The enemy jungler's status card `#jungler`.
//!
//! First the production path of the shell against the real page in the oracle
//! (`tests/golden/overlay_jungler_panel.json`): the card's children and the
//! moments the page rebuilds them after every op. Then the colours and the two
//! CSS animations against Chromium (`tests/golden/overlay_theme.json`), and the
//! egui side: the shell paints the card where the model puts it, in the
//! states the tracker has, and keeps repainting only while something moves.

mod common;
mod jungler_replay;

use common::{jungler_golden, overlay_element};
use companion_core::overlay::jungler_page::{glow_opacity, strip_glow};
use companion_overlay::theme::Theme;
use jungler_replay::{assert_close, cases, Run};

#[test]
fn the_card_reproduces_the_js_golden() {
    let mut checked = 0;
    for case in cases() {
        let mut run = Run::new(&case.setup);
        for (index, (op, expected)) in case.ops.iter().zip(&case.snapshots).enumerate() {
            let place = format!("{} op {index} ({})", case.id, op["op"]);
            run.apply(op);
            let rebuilt = run.rebuilt();
            run.draws_json();
            assert_close(
                &run.panel_json(),
                &expected["panel"],
                &format!("{place} panel"),
            );
            assert_eq!(rebuilt, expected["rebuilt"], "{place} rebuilt");
            assert_eq!(
                run.host.count(),
                expected["hydrationCalls"].as_u64().unwrap() as usize,
                "{place} snapshot requests"
            );
            checked += 1;
        }
    }
    assert!(checked > 250, "the golden replays {checked} snapshots");
}

#[test]
fn the_colours_are_what_the_overlay_document_computes() {
    let palette = Theme::overlay().jungler;
    let colour = overlay_element;
    for (name, found, expected) in [
        ("plate_border", palette.plate_border, "jungler.plate_border"),
        ("title", palette.title, "jungler.title"),
        ("title_rule", palette.title_rule, "jungler.title_rule"),
        ("icon_border", palette.icon_border, "jungler.icon_border"),
        ("name", palette.name, "jungler.name"),
        ("detail", palette.detail, "jungler.detail"),
        ("none", palette.none, "jungler.none"),
        ("note", palette.note, "jungler.note"),
        ("note_error", palette.note_error, "jungler.note_error"),
        ("strip_rule", palette.strip_rule, "jungler.strip_rule"),
        ("strip", palette.strip, "jungler.strip"),
        ("strip_ago", palette.strip_ago, "jungler.strip_ago"),
        ("muted_border", palette.muted_border, "jungler.muted_border"),
        (
            "muted_background",
            palette.muted_background,
            "jungler.muted_background",
        ),
        ("muted_text", palette.muted_text, "jungler.muted_text"),
        ("glow", palette.glow, "jungler.glow"),
        (
            "heat_tag_fill",
            palette.heat_tag_fill,
            "jungler.heat_tag_fill",
        ),
        ("heat_tag", palette.heat_tag, "jungler.heat_tag"),
        (
            "heat_chip_fill",
            palette.heat_chip_fill,
            "jungler.heat_chip_fill",
        ),
        ("heat_chip", palette.heat_chip, "jungler.heat_chip"),
    ] {
        assert_eq!(found, colour(expected), "{name}");
    }
    for (name, level) in [
        ("warning", palette.warning),
        ("danger", palette.danger),
        ("info", palette.info),
        ("safe", palette.safe),
    ] {
        assert_eq!(
            level.border,
            colour(&format!("jungler.{name}_border")),
            "{name} border"
        );
        assert_eq!(
            level.top,
            colour(&format!("jungler.{name}_gradient.top")),
            "{name} top"
        );
        assert_eq!(
            level.bottom,
            colour(&format!("jungler.{name}_gradient.bottom")),
            "{name} bottom"
        );
        assert_eq!(
            level.chip,
            colour(&format!("jungler.{name}_chip")),
            "{name} chip"
        );
        assert_eq!(
            level.chip_border,
            colour(&format!("jungler.{name}_chip_border")),
            "{name} chip border"
        );
    }
}

#[test]
fn the_glow_keyframes_are_what_chromium_interpolates() {
    let golden = jungler_golden("glow");
    // The facts the curve rests on: what the stylesheet sets.
    assert_eq!(golden["animationName"], "jungle-pulse");
    assert_eq!(golden["duration"], "1s");
    assert_eq!(golden["direction"], "alternate");
    assert_eq!(golden["iterations"], "infinite");
    assert_eq!(golden["timing"], "ease-in-out");
    assert_eq!(
        golden["boxShadow"],
        "rgba(255, 59, 71, 0.45) 0px 0px 14px 0px"
    );
    assert_eq!(
        golden["inset"],
        serde_json::json!(["-1px", "-1px", "-1px", "-1px"])
    );
    assert_eq!(golden["position"], "relative");
    assert_eq!(golden["pointerEvents"], "none");
    assert_eq!(golden["animatedProperties"], serde_json::json!(["opacity"]));
    let samples = golden["samples"].as_array().expect("samples");
    assert!(samples.len() > 30, "{} samples", samples.len());
    for sample in samples {
        let (ms, expected) = (
            sample["milliseconds"].as_f64().unwrap(),
            sample["opacity"].as_f64().unwrap(),
        );
        let found = glow_opacity(ms);
        assert!(
            (found - expected).abs() < 2e-6,
            "{ms} ms: {found} vs {expected}"
        );
    }
}

#[test]
fn the_strip_pulse_is_what_chromium_interpolates() {
    let golden = jungler_golden("strip");
    assert_eq!(golden["animationName"], "jungle-sighting-pulse");
    assert_eq!(golden["duration"], "1.2s");
    assert_eq!(golden["iterations"], "2");
    assert_eq!(golden["timing"], "ease-in-out");
    let palette = Theme::overlay().jungler;
    let samples = golden["samples"].as_array().expect("samples");
    assert!(samples.len() > 30, "{} samples", samples.len());
    for sample in samples {
        let ms = sample["milliseconds"].as_f64().unwrap();
        let rgba: Vec<f64> = sample["rgba"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_f64().unwrap())
            .collect();
        // The background is the strip's colour at 0.18 of the animation.
        let alpha = 0.18 * strip_glow(ms);
        assert!(
            (alpha - rgba[3]).abs() < 1.5e-3,
            "{ms} ms: {alpha} vs {}",
            rgba[3]
        );
        // The colour itself never changes, only how much of it shows.
        if rgba[3] > 0.0 {
            assert_eq!(
                (rgba[0] as u8, rgba[1] as u8, rgba[2] as u8),
                (245, 196, 81),
                "{ms} ms"
            );
        }
    }
    // At its brightest the pulse is that colour at 0.18.
    assert_eq!(
        palette.strip_pulse,
        egui::Color32::from_rgba_unmultiplied(245, 196, 81, (0.18_f32 * 255.0).round() as u8)
    );
}

#[test]
fn reduced_motion_leaves_the_card_without_a_glow_or_a_pulse() {
    let golden = jungler_golden("reducedMotion");
    assert_eq!(golden["glow"]["animationName"], "none");
    assert_eq!(golden["glow"]["still"]["opacity"], 0.0);
    assert_eq!(golden["strip"]["animationName"], "none");
    assert_eq!(golden["strip"]["still"], serde_json::json!([0, 0, 0, 0]));
}

/// The overlay document's stylesheet has no rule that stops these two
/// animations under `html.no-anim` (the rule of ui/style.css is not loaded
/// there), so the page's card keeps pulsing when `uiAnim_v1` is `"0"`. The
/// shell lets the card stand still then, like the route's ring.
#[test]
fn the_page_keeps_pulsing_without_animations_where_the_card_stands_still() {
    let golden = jungler_golden("noAnim");
    assert_eq!(golden["glow"]["animationName"], "jungle-pulse");
    assert_eq!(golden["glow"]["running"], true);
    assert_eq!(golden["strip"]["running"], true);
}

// ---------------------------------------------------------------------------
// The egui side.

use std::collections::BTreeMap;
use std::time::Duration;

use companion_core::overlay::item_diff::view::AssetVersions;
use companion_core::overlay::jungler_page::{
    Body, Card, Content, Detail, Head, Level, Strip, Tracking,
};
use companion_core::overlay::skills::ChampionTable;
use companion_overlay::catalog::ItemCatalog;
use companion_overlay::jungler::{PulseClock, PULSE_FRAME};
use companion_overlay::panels::jungler::{self as card_panel, Boxes, CardIcon, Pulse};
use companion_overlay::panels::PanelCtx;
use companion_overlay::theme::css_color;
use egui_kittest::Harness;
use jungler_replay::{case, install_test_fonts, Rig};
use serde_json::{json, Value};

const TITLE: &str = "Enemy jungler";

fn rig_after(id: &str, ops: usize) -> Rig {
    let golden = case(id);
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, ops);
    rig
}

/// The card the page built after `ops` of a golden case.
fn content_after(id: &str, ops: usize) -> Content {
    let golden = case(id);
    let mut run = Run::new(&golden.setup);
    run.play(&golden, ops);
    run.state
        .jungler()
        .node()
        .content
        .clone()
        .unwrap_or_else(|| panic!("{id}: the card has no children after {ops} ops"))
}

#[test]
fn the_shell_paints_the_card_in_every_state() {
    for (id, ops, labels) in [
        (
            "status-spotted",
            1,
            vec![
                TITLE,
                "Hecarim",
                "Spotted",
                "Dragon Pit",
                "Heatmap is an estimate, not observed.",
            ],
        ),
        (
            "status-mia-danger",
            1,
            vec![TITLE, "Hecarim", "MIA 1:02", "Last seen: Red Krugs"],
        ),
        (
            "status-mia-warning",
            1,
            vec!["MIA 0:20", "Last seen: Blue Raptors"],
        ),
        ("status-dead", 1, vec!["Dead", "Respawns in 32s"]),
        (
            "status-dead-respawn-unknown",
            1,
            vec!["Dead", "Respawn time unknown"],
        ),
        ("status-fading", 1, vec!["8s ago", "Last seen: Top River"]),
        ("status-unseen", 1, vec!["Hecarim", "No sightings yet"]),
        (
            "status-no-jungler-identified",
            1,
            vec!["No enemy jungler identified"],
        ),
        (
            "state-needs_calibration-with-a-reason",
            1,
            vec!["Needs minimap calibration", "No saved frame for this HUD"],
        ),
        (
            "state-unsupported",
            1,
            vec![
                "Unsupported map or mode",
                "The tracker only supports Summoner's Rift.",
            ],
        ),
        (
            "the-strip-runs-from-the-local-receipt",
            1,
            vec!["Enemy jungler \u{2014} Dragon Pit 0s ago"],
        ),
        (
            "a-missing-speech-engine-is-reported-while-callouts-are-on",
            1,
            vec!["Voice callouts unavailable: this system has no speech synthesis."],
        ),
    ] {
        let mut rig = rig_after(id, ops);
        for label in labels {
            assert!(rig.painted(label), "{id}: {label}");
        }
    }
}

#[test]
fn a_tracker_that_shows_nothing_leaves_the_card_out() {
    for id in [
        "state-disabled-shows-nothing",
        "state-waiting_game-shows-nothing",
        "state-unavailable-shows-nothing",
    ] {
        let mut rig = rig_after(id, 1);
        assert!(!rig.painted(TITLE), "{id}");
    }
    // The tracker turned off, and the game clock standing still for 15 s.
    let mut rig = rig_after("a-snapshot-turning-the-tracker-off-clears-the-card", 1);
    assert!(rig.painted(TITLE));
    rig.play(&json!({
        "op": "snapshot", "stamp": true,
        "payload": {
            "schemaVersion": 1, "revision": 2, "sessionKey": "g1", "gameTime": 600, "status": "tracking", "reason": null,
            "config": { "enabled": false, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
            "observedAtUnixMs": 0, "geometry": null, "jungler": null, "probability": null, "sighting": null,
        },
    }));
    assert!(!rig.painted(TITLE), "the tracker is off");
    let mut rig = rig_after(
        "the-game-is-over-after-15-seconds-without-a-moving-clock",
        1,
    );
    assert!(rig.painted(TITLE));
    rig.play(&json!({ "op": "advance", "ms": 15006 }));
    assert!(!rig.painted(TITLE), "the game counts as over");
}

#[test]
fn the_card_follows_the_hold_key() {
    let golden = case("the-hold-key-opens-and-closes-the-card");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    let shown = [false, true, false, false, true];
    for (index, expected) in shown.into_iter().enumerate() {
        rig.play(&golden.ops[index]);
        assert_eq!(rig.painted(TITLE), expected, "after op {index}");
    }
}

#[test]
fn the_master_switch_hides_the_card() {
    let golden = case("the-master-switch-hides-and-restores-the-card");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    assert!(rig.painted(TITLE));
    rig.play(&golden.ops[1]);
    assert!(!rig.painted(TITLE), "the master switch is off");
    rig.play(&golden.ops[2]);
    assert!(rig.painted(TITLE));
}

#[test]
fn a_hidden_window_paints_no_card() {
    let golden = case("a-hidden-window-skips-the-live-render-and-comes-back-with-one");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    assert!(rig.painted("Hecarim"));
    rig.play(&golden.ops[1]);
    assert!(!rig.painted("Hecarim"), "the window is hidden");
    rig.play(&golden.ops[2]);
    assert!(!rig.painted("Hecarim"));
    rig.play(&golden.ops[3]);
    assert!(rig.painted("Hecarim"));
}

#[test]
fn move_mode_keeps_the_card_as_it_was_and_the_next_render_follows_it() {
    let golden = case("move-mode-keeps-the-card-as-it-was-and-ends-with-a-render");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    assert!(rig.painted("8s ago"));
    rig.play(&golden.ops[1]);
    assert!(rig.painted("8s ago"), "the card keeps what it showed");
    // The new snapshot, three seconds and a live tick wait for the end of the mode.
    for index in 2..6 {
        rig.play(&golden.ops[index]);
    }
    assert!(rig.painted("8s ago"));
    assert!(
        !rig.painted("Spotted"),
        "what arrived in the mode is not rendered"
    );
    rig.play(&golden.ops[6]);
    assert!(rig.painted("Spotted"), "the mode ended with a render");
    assert!(!rig.painted("8s ago"));
}

#[test]
fn an_empty_card_shows_its_name_in_move_mode() {
    let golden = case("move-mode-on-an-empty-card-and-the-card-appearing-after-it");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    // The shell's placeholder carries the panel name (and no card content).
    assert!(rig.painted(TITLE));
    assert!(!rig.painted("Hecarim"));
    rig.play(&golden.ops[1]);
    assert!(
        !rig.painted("Hecarim"),
        "a snapshot in the mode renders no card"
    );
    rig.play(&golden.ops[2]);
    assert!(rig.painted("Hecarim"));
}

#[test]
fn the_language_is_validated_like_the_pages() {
    let golden = case("the-language-of-the-texts-is-the-pages");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    assert!(
        rig.painted("Gegnerischer Jungler"),
        "the stored language is German"
    );
    for index in 1..=3 {
        rig.play(&golden.ops[index]);
    }
    // Korean paints through the Hangul face behind the families; the title
    // and the chip are the page's own words.
    rig.play(&golden.ops[4]);
    rig.play(&golden.ops[5]);
    assert!(rig.painted("적 정글러"), "the stored language is Korean");
    assert!(rig.painted("8s 전"));
    for index in [6, 7] {
        rig.play(&golden.ops[index]);
    }
    // `de_DE` is no language code: English, like `I18N.getLang()`.
    assert!(rig.painted(TITLE));
    assert!(rig.painted("Voice callouts unavailable: this system has no speech synthesis."));
    assert!(!rig.painted("Gegnerischer Jungler"));
}

#[test]
fn the_card_is_placed_where_the_page_puts_it() {
    // No saved position: the panel's anchor, 37 % of the width and 20 % of the
    // height of the window; the title sits inside the plate's border and
    // padding (Chromium: plate at 710/216, title at 720/224).
    let mut rig = rig_after("status-spotted", 1);
    rig.painted(TITLE);
    let title = rig.rect_of(TITLE);
    assert!((title.left() - 720.0).abs() < 0.6, "{title:?}");
    assert!((title.top() - 224.0).abs() < 0.6, "{title:?}");
    // A panel the user dragged has its saved place, clamped by its real size.
    let golden = case("status-spotted");
    let mut setup = golden.setup.clone();
    setup["storage"]["overlayPanelPos_v1"] = json!(r#"{"jungler":{"x":100,"y":300}}"#);
    let mut rig = Rig::new(&setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 1);
    rig.painted(TITLE);
    let title = rig.rect_of(TITLE);
    assert!((title.left() - 110.0).abs() < 0.6, "{title:?}");
    assert!((title.top() - 308.0).abs() < 0.6, "{title:?}");
}

#[test]
fn the_card_asks_for_frames_only_while_something_moves() {
    // A danger card glows, and asks for a frame every `PULSE_FRAME`.
    let mut rig = rig_after("status-mia-danger", 1);
    rig.harness.run_steps(3);
    assert!(
        rig.repaint_delay() <= PULSE_FRAME,
        "a glowing card wants a frame every {PULSE_FRAME:?}, not {:?}",
        rig.repaint_delay()
    );
    // Without animations (`uiAnim_v1 = "0"`) it stands still: the shell is
    // back at its idle tick.
    rig.play(&json!({ "op": "storage", "key": "uiAnim_v1", "value": "0" }));
    rig.harness.run_steps(3);
    assert!(
        rig.repaint_delay() > Duration::from_millis(100),
        "a still card needs no frames: {:?}",
        rig.repaint_delay()
    );
    // And it starts again when they are on.
    rig.play(&json!({ "op": "storage", "key": "uiAnim_v1", "value": "1" }));
    rig.harness.run_steps(3);
    assert!(rig.repaint_delay() <= PULSE_FRAME);
    // A card without a glow and without a fresh strip has nothing to animate.
    let rig = rig_after("status-spotted", 1);
    assert!(
        rig.repaint_delay() > Duration::from_millis(100),
        "{:?}",
        rig.repaint_delay()
    );
    // Hidden by its hold, a danger card is not on the screen: no frames.
    let golden = case("status-mia-danger");
    let mut setup = golden.setup.clone();
    setup["storage"] = json!({});
    let mut rig = Rig::new(&setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 1);
    rig.harness.run_steps(3);
    assert!(
        rig.repaint_delay() > Duration::from_millis(100),
        "{:?}",
        rig.repaint_delay()
    );
    // Reduced motion leaves it standing still as well.
    let golden = case("status-mia-danger");
    let mut setup = golden.setup.clone();
    setup["reducedMotion"] = json!(true);
    let mut rig = Rig::new(&setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 1);
    rig.harness.run_steps(3);
    assert!(
        rig.repaint_delay() > Duration::from_millis(100),
        "{:?}",
        rig.repaint_delay()
    );
}

#[test]
fn a_glowing_card_asks_for_thirty_frames_a_second() {
    let mut rig = rig_after("status-mia-danger", 1);
    // Past the heat layer's fade: from here on only the glow asks for frames.
    rig.advance(1000.0);
    let frames = rig.advance(2000.0);
    assert!(frames.len() >= 58, "{} frames in 2 s", frames.len());
    for pair in frames.windows(2) {
        assert!(pair[1] - pair[0] >= 33.0, "frames at {pair:?}");
    }
}

#[test]
fn the_glow_follows_the_clock_at_every_frame() {
    let mut run = Run::new(&case("status-mia-danger").setup);
    run.apply(&case("status-mia-danger").ops[0]);
    let node = run.state.jungler().node().clone();
    let content = node.content.clone().expect("a card");
    let mut clock = PulseClock::default();
    let frame_ms = PULSE_FRAME.as_secs_f64() * 1000.0;
    // Two seconds of frames, a full up-and-down of the glow: each frame shows
    // the curve at its own moment, not one step further per frame.
    for k in 0..60 {
        let now = node.built_at_ms + f64::from(k) * frame_ms;
        clock.observe(&node, true, now);
        let glow = clock.pulse(&content, true, now).glow;
        assert_eq!(
            glow,
            glow_opacity(now - node.built_at_ms) as f32,
            "frame {k}"
        );
    }
}

#[test]
fn the_fresh_strip_pulses_twice_and_then_stops_asking_for_frames() {
    let mut rig = rig_after("the-strip-runs-from-the-local-receipt", 1);
    rig.harness.run_steps(3);
    assert!(
        rig.repaint_delay() <= PULSE_FRAME,
        "{:?}",
        rig.repaint_delay()
    );
    // The page rebuilds the card every second, which starts the pulse over,
    // and builds it without `--fresh` once the sighting is five seconds old:
    // from then on there is no pulse to run.
    rig.play(&json!({ "op": "advance", "ms": 6500 }));
    rig.harness.run_steps(3);
    assert!(
        rig.repaint_delay() > Duration::from_millis(100),
        "{:?}",
        rig.repaint_delay()
    );
}

#[test]
fn the_pulse_begins_where_the_page_built_the_card() {
    let mut run = Run::new(&case("status-mia-danger").setup);
    let mut clock = PulseClock::default();
    let play = |run: &mut Run| run.apply(&case("status-mia-danger").ops[0]);
    play(&mut run);
    let built = run.state.jungler().node().built_at_ms;
    clock.observe(run.state.jungler().node(), true, built + 400.0);
    assert_eq!(clock.started_ms(), built);
    // The same card a second later is the same animation.
    clock.observe(run.state.jungler().node(), true, built + 1400.0);
    assert_eq!(clock.started_ms(), built);
    // A render builds new elements: the animations begin over.
    run.clock.set_mono(run.clock.mono() + 2000.0);
    run.apply(&json!({ "op": "key", "key": "Shift", "down": true }));
    let rebuilt = run.state.jungler().node().built_at_ms;
    assert!(rebuilt > built);
    clock.observe(run.state.jungler().node(), true, rebuilt + 10.0);
    assert_eq!(clock.started_ms(), rebuilt);
}

#[test]
fn animations_switched_back_on_begin_at_their_first_keyframe() {
    let mut run = Run::new(&case("status-mia-danger").setup);
    run.apply(&case("status-mia-danger").ops[0]);
    let node = run.state.jungler().node().clone();
    let content = node.content.clone().expect("a card");
    let mut clock = PulseClock::default();
    clock.observe(&node, true, node.built_at_ms + 100.0);
    // Off: nothing glows, whatever time it is.
    clock.observe(&node, false, node.built_at_ms + 5000.0);
    assert_eq!(
        clock.pulse(&content, false, node.built_at_ms + 5000.0),
        Pulse::STILL
    );
    // On again 700 ms later: the glow is at its first keyframe, not 5.7 s in.
    let back = node.built_at_ms + 5700.0;
    clock.observe(&node, true, back);
    assert_eq!(clock.started_ms(), back);
    assert!(clock.pulse(&content, true, back).glow < 1e-6);
    assert!(clock.pulse(&content, true, back + 500.0).glow > 0.4);
}

// -- Layout against the page ---------------------------------------------

/// A rectangle as `[x, y, width, height]`.
type Box4 = [f64; 4];

#[derive(Default)]
struct BoxSet {
    plate: Box4,
    title: Box4,
    card: Option<Box4>,
    head: Option<Box4>,
    icon: Option<Box4>,
    name: Option<Box4>,
    chip: Option<Box4>,
    detail: Option<Box4>,
    strip: Option<Box4>,
    notes: Vec<Box4>,
    /// A state that is not tracking: its note and detail.
    state: bool,
}

fn of_rect(rect: egui::Rect) -> Box4 {
    [
        f64::from(rect.left()),
        f64::from(rect.top()),
        f64::from(rect.width()),
        f64::from(rect.height()),
    ]
}

fn of_json(value: &Value) -> Option<Box4> {
    value.as_object()?;
    Some(["x", "y", "width", "height"].map(|key| value[key].as_f64().expect("number")))
}

impl BoxSet {
    /// What Chromium measured in one state.
    fn from_page(boxes: &Value) -> Self {
        let notes: Vec<Box4> = boxes["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(of_json)
            .collect();
        let tracking = of_json(&boxes["card"]).is_some();
        Self {
            plate: of_json(&boxes["plate"]).unwrap(),
            title: of_json(&boxes["title"]).unwrap(),
            card: of_json(&boxes["card"]),
            head: of_json(&boxes["head"]),
            icon: of_json(&boxes["icon"]),
            name: of_json(&boxes["name"]),
            chip: of_json(&boxes["chip"]),
            detail: of_json(&boxes["detail"]).or_else(|| of_json(&boxes["none"])),
            strip: of_json(&boxes["strip"]),
            notes,
            state: !tracking,
        }
    }

    /// What the painter places.
    fn from_painter(boxes: &Boxes) -> Self {
        let state = boxes.card.is_none();
        let mut notes: Vec<Box4> = boxes.state_note.iter().map(|r| of_rect(*r)).collect();
        notes.extend(boxes.notes.iter().map(|r| of_rect(*r)));
        Self {
            plate: of_rect(boxes.plate),
            title: of_rect(boxes.title),
            card: boxes.card.map(of_rect),
            head: boxes.head.map(of_rect),
            icon: boxes.icon.map(of_rect),
            name: boxes.name.map(of_rect),
            chip: boxes.chip.map(of_rect),
            detail: boxes.detail.or(boxes.state_detail).map(of_rect),
            strip: boxes.strip.map(of_rect),
            notes,
            state,
        }
    }

    /// The distances between the elements that do not depend on how tall a
    /// line of text is (the page's fonts are not the overlay's here).
    fn relations(&self) -> BTreeMap<String, f64> {
        let right = |b: &Box4| b[0] + b[2];
        let bottom = |b: &Box4| b[1] + b[3];
        let middle = |b: &Box4| b[1] + b[3] / 2.0;
        let mut found = BTreeMap::new();
        let mut put = |name: &str, value: f64| {
            found.insert(name.to_owned(), (value * 100.0).round() / 100.0);
        };
        put("title_left", self.title[0] - self.plate[0]);
        let mut last_bottom;
        if self.state {
            let (note, detail) = (self.notes[0], self.detail.unwrap());
            put("note_gap", note[1] - bottom(&self.title));
            put("detail_gap", detail[1] - bottom(&note));
            put("note_left", note[0] - self.plate[0]);
            last_bottom = bottom(&detail);
        } else {
            let card = self.card.unwrap();
            put("card_left", card[0] - self.plate[0]);
            put("card_right", right(&self.plate) - right(&card));
            put("card_gap", card[1] - bottom(&self.title));
            let detail = self.detail.unwrap();
            put("detail_left", detail[0] - card[0]);
            put("card_bottom", bottom(&card) - bottom(&detail));
            if let Some(head) = self.head {
                put("head_left", head[0] - card[0]);
                put("head_top", head[1] - card[1]);
                put("detail_gap", detail[1] - bottom(&head));
                if let Some(icon) = self.icon {
                    put("icon_width", icon[2]);
                    put("icon_height", icon[3]);
                    put("icon_left", icon[0] - head[0]);
                    put("icon_middle", middle(&icon) - middle(&head));
                }
                let name = self.name.unwrap();
                put("name_left", name[0] - head[0]);
                put("name_middle", middle(&name) - middle(&head));
                if let Some(chip) = self.chip {
                    put("chip_right", right(&card) - right(&chip) - 13.0 + 13.0);
                    put("chip_middle", middle(&chip) - middle(&head));
                }
            } else {
                put("detail_top", detail[1] - card[1]);
            }
            last_bottom = bottom(&card);
            if let Some(strip) = self.strip {
                put("strip_gap", strip[1] - last_bottom);
                put("strip_left", strip[0] - self.plate[0]);
                last_bottom = bottom(&strip);
            }
            for (index, note) in self.notes.iter().enumerate() {
                put(&format!("note{index}_gap"), note[1] - last_bottom);
                last_bottom = bottom(note);
            }
        }
        put("plate_bottom", bottom(&self.plate) - last_bottom);
        found
    }
}

/// A tracking card with the elements the page's state has.
fn tracking(
    level: Level,
    chip: Option<&str>,
    detail: &str,
    strip: bool,
    estimate: bool,
    speech: bool,
) -> Content {
    Content {
        title: TITLE.to_owned(),
        body: Body::Tracking(Tracking {
            card: Card {
                level,
                head: Some(Head {
                    icon: Some("champ:120".to_owned()),
                    name: "Hecarim".to_owned(),
                    chip: chip.map(str::to_owned),
                }),
                detail: Detail::Line(detail.to_owned()),
            },
            strip: strip.then(|| Strip {
                seen: "Enemy jungler \u{2014} Dragon Pit".to_owned(),
                ago: "1s ago".to_owned(),
                fresh: true,
            }),
            estimate: estimate.then(|| "Heatmap is an estimate, not observed.".to_owned()),
            speech: speech.then(|| {
                "Voice callouts unavailable: this system has no speech synthesis.".to_owned()
            }),
        }),
    }
}

fn state(note: &str, detail: &str) -> Content {
    Content {
        title: TITLE.to_owned(),
        body: Body::State {
            note: note.to_owned(),
            detail: detail.to_owned(),
        },
    }
}

/// The boxes the painter places for `content`, with the icon's box there.
fn painted_boxes(content: &Content) -> (Boxes, egui::Vec2) {
    let found = std::rc::Rc::new(std::cell::RefCell::new(None));
    let sink = std::rc::Rc::clone(&found);
    let content = content.clone();
    let theme = Theme::overlay();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            let boxes = card_panel::boxes(ui, &content, &CardIcon::Pending, &theme);
            let size = card_panel::plate_size(ui, &content, &CardIcon::Pending, &theme);
            *sink.borrow_mut() = Some((boxes, size));
        });
    harness.run();
    let result = found.borrow().clone().expect("the harness ran the card");
    result
}

#[test]
fn the_card_has_the_boxes_the_page_has() {
    let golden = jungler_golden("boxes");
    for (name, content) in [
        (
            "warning",
            tracking(
                Level::Warning,
                Some("MIA 0:20"),
                "Last seen: Blue Raptors",
                true,
                true,
                true,
            ),
        ),
        (
            "danger",
            tracking(
                Level::Danger,
                Some("MIA 1:02"),
                "Last seen: Red Krugs",
                true,
                true,
                true,
            ),
        ),
        (
            "info",
            tracking(Level::Info, Some("Spotted"), "Dragon Pit", true, true, true),
        ),
        (
            "safe",
            tracking(
                Level::Safe,
                Some("Dead"),
                "Respawns in 32s",
                true,
                false,
                true,
            ),
        ),
        (
            "muted",
            tracking(Level::Muted, None, "No sightings yet", true, false, true),
        ),
        (
            "needs_calibration",
            state(
                "Needs minimap calibration",
                "Preview: no minimap frame saved for this HUD layout",
            ),
        ),
        (
            "unsupported",
            state(
                "Unsupported map or mode",
                "The tracker only supports Summoner's Rift.",
            ),
        ),
    ] {
        let page = BoxSet::from_page(&golden[name]).relations();
        let (boxes, _) = painted_boxes(&content);
        let ours = BoxSet::from_painter(&boxes).relations();
        for (relation, value) in &page {
            let found = ours
                .get(relation)
                .unwrap_or_else(|| panic!("{name}: no {relation}"));
            assert!(
                (found - value).abs() < 0.02,
                "{name} {relation}: {found} vs the page's {value}"
            );
        }
    }
}

#[test]
fn the_card_is_as_wide_as_its_widest_element_between_190_and_320() {
    let theme = Theme::overlay();
    let measure = |content: &Content| painted_boxes(content).1;
    // The page's plate is 340 wide for a text that does not fit (Chromium:
    // 320 of content and 20 of plate); a short card is 190 plus the plate.
    let long = state(
        "Needs minimap calibration",
        "Preview: no minimap frame saved for this HUD layout and a good deal more text than fits",
    );
    assert!((measure(&long).x - 340.0).abs() < 0.01);
    let short = state("A", "B");
    assert!((measure(&short).x - 210.0).abs() < 0.01);
    // The name and the chip share the card's width; a long name breaks.
    let mut crowded = tracking(
        Level::Info,
        Some("Spotted"),
        "Dragon Pit",
        false,
        false,
        false,
    );
    if let Body::Tracking(tracking) = &mut crowded.body {
        tracking.card.head.as_mut().unwrap().name = "A".repeat(40);
    }
    let (boxes, size) = painted_boxes(&crowded);
    assert!((size.x - 340.0).abs() < 0.01, "{size:?}");
    assert!(
        boxes.name.unwrap().height() > 20.0,
        "the name wraps: {:?}",
        boxes.name
    );
    let _ = theme;
}

// -- Pictures --------------------------------------------------------------

/// A dark square under the painted card, as the game would show it.
const GAME: &str = "#1d2a24";

fn card_snapshot(name: &str, content: &Content, icon: CardIcon, pulse: Pulse) {
    let theme = Theme::overlay();
    let content = content.clone();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 280.0))
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, css_color(GAME));
            // The plate sits inside the picture, where the glow has room.
            let mut inner =
                ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect().shrink(24.0)));
            let ctx = PanelCtx {
                theme: &theme,
                language: "en",
                scale: 1.0,
            };
            card_panel::paint(&mut inner, &content, &icon, &ctx, 55.0, pulse);
        });
    harness.run();
    harness.snapshot(name);
}

/// One picture per test: a harness that takes a snapshot hands its result to
/// whoever drops it, so two pictures in one test would need merging.
macro_rules! card_picture {
    ($test:ident, $name:expr, $id:expr, $ops:expr, $icon:expr, $pulse:expr) => {
        #[test]
        fn $test() {
            card_snapshot(
                concat!("jungler_card_", $name),
                &content_after($id, $ops),
                $icon,
                $pulse,
            );
        }
    };
}

const GLOW: Pulse = Pulse {
    glow: 0.7,
    strip: 0.0,
};
const STRIP: Pulse = Pulse {
    glow: 0.0,
    strip: 0.8,
};

card_picture!(
    a_warning_card,
    "warning",
    "status-mia-warning",
    1,
    CardIcon::Pending,
    Pulse::STILL
);
card_picture!(
    a_danger_card_with_its_glow,
    "danger_glow",
    "status-mia-danger",
    1,
    CardIcon::Pending,
    GLOW
);
card_picture!(
    a_danger_card_standing_still,
    "danger_still",
    "status-mia-danger",
    1,
    CardIcon::Pending,
    Pulse::STILL
);
card_picture!(
    a_safe_card,
    "safe",
    "status-dead",
    1,
    CardIcon::Pending,
    Pulse::STILL
);
card_picture!(
    an_info_card,
    "info",
    "status-spotted",
    1,
    CardIcon::None,
    Pulse::STILL
);
card_picture!(
    a_muted_card,
    "muted",
    "status-unseen",
    1,
    CardIcon::None,
    Pulse::STILL
);
card_picture!(
    a_card_without_a_jungler,
    "none",
    "status-no-jungler-identified",
    1,
    CardIcon::None,
    Pulse::STILL
);
card_picture!(
    a_card_with_a_pulsing_strip,
    "strip",
    "the-strip-runs-from-the-local-receipt",
    1,
    CardIcon::None,
    STRIP
);
card_picture!(
    a_state_that_is_not_tracking,
    "state_note",
    "state-needs_calibration-with-a-reason",
    1,
    CardIcon::None,
    Pulse::STILL
);
card_picture!(
    a_german_card_with_a_speech_note,
    "german_speech",
    "the-language-of-the-texts-is-the-pages",
    2,
    CardIcon::None,
    Pulse::STILL
);

#[test]
fn the_switch_is_the_snapshots_config_and_not_a_stored_value() {
    let golden = case("status-spotted");
    // The stored config says off, the snapshot says on: the card shows.
    let mut setup = golden.setup.clone();
    setup["storage"]["jungleTracker_v1"] = json!(
        r#"{"enabled":false,"heatmapEnabled":true,"calloutsEnabled":true,"lostAfterSeconds":15}"#
    );
    let mut rig = Rig::new(&setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 1);
    assert!(rig.painted(TITLE), "the snapshot's config decides");
    // The other way round.
    let mut setup = golden.setup.clone();
    setup["storage"]["jungleTracker_v1"] = json!(
        r#"{"enabled":true,"heatmapEnabled":true,"calloutsEnabled":true,"lostAfterSeconds":15}"#
    );
    let mut rig = Rig::new(&setup, egui::vec2(1920.0, 1080.0));
    let mut op = golden.ops[0].clone();
    op["payload"]["config"]["enabled"] = json!(false);
    rig.play(&op);
    assert!(
        !rig.painted(TITLE),
        "a tracker the snapshot turns off shows nothing"
    );
}

#[test]
fn the_glow_is_the_boxs_shadow_blurred_by_half_the_blur_and_only_outside() {
    use companion_overlay::panels::jungler::glow_image;
    let palette = Theme::overlay().jungler;
    let strength = f32::from(palette.glow.a()) / 255.0;
    let (width, height) = (100.0, 40.0);
    let image = glow_image(egui::vec2(width, height), 1.0, palette.glow);
    // The reach of the glow is three deviations on each side.
    assert_eq!(image.size, [142, 82]);
    let alpha = |x: f32, y: f32| f32::from(image.pixels[y as usize * 142 + x as usize].a()) / 255.0;
    // Inside the box nothing: an outer shadow is clipped where the box is.
    assert_eq!(alpha(21.0 + 50.0, 21.0 + 20.0), 0.0);
    // Just outside an edge, in the middle of it, a blurred edge is half as
    // strong as the shadow (Chromium: the Gaussian of 7 px at a box's edge).
    let edge = alpha(20.0, 21.0 + 20.0);
    assert!((edge - strength * 0.4715).abs() < 0.01, "{edge}");
    // Two deviations out it is 2.3 % of it, and far out nothing.
    let out = alpha(21.0 - 14.0 - 1.0, 21.0 + 20.0);
    assert!((out - strength * 0.0228).abs() < 0.01, "{out}");
    assert!(alpha(0.0, 0.0) < 0.005);
}

// -- The icon, the hydration and the width in move mode ----------------------

/// The catalogue learns Hecarim, the champion of the golden cases.
fn hecarim_is_known(catalog: &ItemCatalog) {
    let table = ChampionTable::from_meta(&json!({ "champions": { "120": { "slug": "Hecarim" } } }))
        .expect("a champion table");
    catalog.set_champions(table);
    catalog.note_asset_versions(AssetVersions {
        item_version: None,
        version: Some("16.18.1".to_owned()),
        meta_version: None,
    });
}

/// The catalogue forgets him again (another table replaces it).
fn hecarim_is_forgotten(catalog: &ItemCatalog) {
    catalog.set_champions(ChampionTable::from_meta(&json!({ "champions": {} })).expect("a table"));
}

const HECARIM_ICON: &str =
    "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Hecarim.png";
/// The icon box (28 px and its border) and the gap in front of the name.
const ICON_SHIFT: f32 = 38.0;

fn name_left(rig: &mut Rig) -> f32 {
    rig.painted("Hecarim");
    rig.rect_of("Hecarim").left()
}

#[test]
fn a_catalogue_that_arrives_between_two_renders_gives_the_built_card_no_icon() {
    let golden = case("status-spotted");
    let catalog = ItemCatalog::new();
    let mut rig = Rig::with_catalog(&golden.setup, egui::vec2(1920.0, 1080.0), catalog.clone());
    // The page builds the card before the catalogue knows the champion.
    rig.play_case(&golden, 1);
    let plain = name_left(&mut rig);
    hecarim_is_known(&catalog);
    rig.harness.run_steps(3);
    assert_eq!(
        name_left(&mut rig),
        plain,
        "the catalogue's completion renders nothing"
    );
    // Entering move mode freezes the card as the page built it.
    let moving = case("move-mode-keeps-the-card-as-it-was-and-ends-with-a-render");
    rig.play(&moving.ops[1]);
    assert_eq!(name_left(&mut rig), plain, "the frozen card has no icon");
    // The next render of the card asks again: now it has one.
    rig.play(&json!({ "op": "move", "on": false }));
    assert_eq!(name_left(&mut rig), plain + ICON_SHIFT);
}

#[test]
fn a_card_built_with_its_icon_keeps_it_whatever_the_catalogue_does_next() {
    let golden = case("status-spotted");
    let catalog = ItemCatalog::new();
    hecarim_is_known(&catalog);
    let mut rig = Rig::with_catalog(&golden.setup, egui::vec2(1920.0, 1080.0), catalog.clone());
    rig.play_case(&golden, 1);
    let with_icon = name_left(&mut rig);
    hecarim_is_forgotten(&catalog);
    rig.harness.run_steps(3);
    assert_eq!(name_left(&mut rig), with_icon, "nothing renders the card");
    rig.play(&json!({ "op": "move", "on": true }));
    assert_eq!(
        name_left(&mut rig),
        with_icon,
        "the frozen card keeps its icon"
    );
    // The next render builds a card the catalogue no longer has an icon for.
    rig.play(&json!({ "op": "move", "on": false }));
    assert_eq!(name_left(&mut rig), with_icon - ICON_SHIFT);
}

#[test]
fn an_image_that_fails_to_load_hides_the_box_the_page_built() {
    let golden = case("status-spotted");
    let catalog = ItemCatalog::new();
    hecarim_is_known(&catalog);
    let mut rig = Rig::with_catalog(&golden.setup, egui::vec2(1920.0, 1080.0), catalog);
    rig.play_case(&golden, 1);
    let boxed = name_left(&mut rig);
    // Still on its way: the box stays and nothing is asked again.
    rig.harness.run_steps(3);
    assert_eq!(name_left(&mut rig), boxed);
    // The image fails (`icon.hidden = true` of the page's error handler).
    rig.icons.deliver(HECARIM_ICON, Err("refused".to_owned()));
    rig.harness.run_steps(3);
    assert_eq!(name_left(&mut rig), boxed - ICON_SHIFT);
}

fn short_state(note: &str) -> Value {
    json!({
        "op": "snapshot", "stamp": true,
        "payload": {
            "schemaVersion": 1, "revision": 1, "sessionKey": "g1", "gameTime": 600, "status": "loading_icons",
            "reason": note,
            "config": { "enabled": true, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
            "observedAtUnixMs": 0, "geometry": null, "jungler": null, "probability": null, "sighting": null,
        },
    })
}

#[test]
fn a_filled_card_is_as_narrow_as_its_content_in_move_mode_and_190_wide_otherwise() {
    let golden = jungler_golden("moveBoxes");
    // The page: 190 px of content box (210 with the plate) outside the mode,
    // the content's own width (but at least 90 px) in it.
    let compact = &golden["compact"];
    let (normal, moving) = (
        compact["normal"]["plate"]["width"].as_f64().unwrap(),
        compact["moving"]["plate"]["width"].as_f64().unwrap(),
    );
    assert_eq!(normal, 210.0);
    assert!(moving < normal - 20.0 && moving >= 110.0, "{moving}");
    let wide = &golden["wide"];
    assert_eq!(
        wide["normal"]["plate"]["width"],
        wide["moving"]["plate"]["width"]
    );
    // The same content in the shell.
    let setup =
        json!({ "storage": { "overlayHold_v1": r#"{"jungler":{"mode":"always","key":"Tab"}}"# } });
    let mut rig = Rig::new(&setup, egui::vec2(1920.0, 1080.0));
    rig.play(&short_state("Wait"));
    assert!(rig.painted(TITLE));
    rig.play(&json!({ "op": "move", "on": true }));
    rig.harness.run_steps(3);
    let boxes = rig.harness.state().panel_boxes().to_vec();
    let (_, card) = boxes
        .iter()
        .find(|(panel, _)| *panel == companion_overlay::gate::Panel::Jungler)
        .expect("the card is on screen in move mode");
    let ours = f64::from(card.width());
    // Its width is the content's: the note of the state, 90 px at least, and
    // the plate's 20 px around it; not the 190 of the normal plate.
    let content = Content {
        title: TITLE.to_owned(),
        body: Body::State {
            note: "Loading champion icons".to_owned(),
            detail: "Wait".to_owned(),
        },
    };
    let narrow = card_panel_size(&content, 0.0).x;
    assert!(
        (ours - f64::from(narrow.max(110.0))).abs() < 1.5,
        "{ours} vs {narrow}"
    );
    assert!(ours < 210.0 - 20.0, "{ours}");
    assert!((card_panel_size(&content, 190.0).x - 210.0).abs() < 0.01);
    // A card wider than 190 is the same in both.
    assert_eq!(
        card_panel_size(
            &tracking(Level::Info, Some("Spotted"), "Dragon Pit", true, true, true),
            190.0
        )
        .x,
        card_panel_size(
            &tracking(Level::Info, Some("Spotted"), "Dragon Pit", true, true, true),
            90.0
        )
        .x
    );
}

/// The plate of `content` with a `min-width` of the content box.
fn card_panel_size(content: &Content, min_width: f32) -> egui::Vec2 {
    let found = std::rc::Rc::new(std::cell::RefCell::new(None));
    let sink = std::rc::Rc::clone(&found);
    let content = content.clone();
    let theme = Theme::overlay();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            *sink.borrow_mut() = Some(card_panel::plate_size_with(
                ui,
                &content,
                &CardIcon::None,
                &theme,
                min_width,
            ));
        });
    harness.run();
    let size = found.borrow().expect("the harness ran the card");
    size
}

#[test]
fn a_game_that_is_already_running_shows_its_card_without_a_later_publication() {
    // The process asks the host for the tracker's snapshot once it listens;
    // the host replays no `jungle-tracker` event, so the answer is all there is.
    let golden = case("status-mia-danger");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    assert_eq!(rig.host.count(), 1, "the first frame sent the request");
    assert!(!rig.painted(TITLE), "nothing is known yet");
    let id = rig.host.request(0);
    let mut payload = golden.ops[0]["payload"].clone();
    payload["observedAtUnixMs"] = json!(rig.clock.wall());
    payload["probability"]["timestamp"] = json!(rig.clock.wall() / 1000.0);
    rig.shared
        .lock()
        .unwrap()
        .commit_jungler_snapshot(id, Ok(payload));
    assert!(
        rig.painted("MIA 1:02"),
        "the hydrated snapshot is on the screen"
    );
    assert_eq!(rig.host.count(), 1, "it is not asked for again");
}

#[test]
fn a_failed_request_is_sent_again_by_the_frame_after_5_seconds() {
    let golden = case("status-mia-danger");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    let id = rig.host.request(0);
    rig.shared
        .lock()
        .unwrap()
        .commit_jungler_snapshot(id, Err("offline".to_owned()));
    rig.advance(4900.0);
    assert_eq!(rig.host.count(), 1);
    rig.advance(300.0);
    assert_eq!(rig.host.count(), 2, "the retry went out");
}

#[test]
fn a_tracker_that_has_not_answered_yet_paints_no_card_and_asks_once() {
    // `jungle.status.loading`: no snapshot means no game and no card — neither
    // a loading plate nor a stand-in note — while the one request is out. The
    // display model of waiting, stale, unavailable and tracking starts from an
    // answer; the empty one is none of them.
    let mut rig = Rig::new(&json!({}), egui::vec2(1920.0, 1080.0));
    assert!(!rig.painted(TITLE), "no snapshot, no card");
    assert!(
        !rig.painted("No enemy jungler identified"),
        "and no stand-in for a tracking card"
    );
    assert_eq!(rig.host.count(), 1, "the first frame asked once");
    rig.advance(1_000.0);
    assert!(!rig.painted(TITLE), "a second of waiting builds no card");
    assert_eq!(
        rig.host.count(),
        1,
        "the pending answer is not asked for again"
    );
}
