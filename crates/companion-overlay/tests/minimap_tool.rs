//! The calibration tool of the minimap (`#minimap-tool`, the frame and its
//! target buttons) against the real page in the oracle: what it shows after
//! every op, what it stores in `minimapCalibration_v1` and
//! `minimapDuration_v1`, and when it ends move mode. Then the egui side: the
//! same steps through the painted widgets of the shell (inputs, select,
//! buttons, a press and a drag on the frame) store the same values.

mod common;
mod minimap_replay;

use std::sync::atomic::Ordering;

use common::overlay_element;
use companion_core::i18n::{t, Lang};
use companion_core::prefs::keys;
use companion_overlay::minimap::{self, Origin};
use companion_overlay::panels::minimap_tool::{self as tool, ToolTexts};
use companion_overlay::panels::PanelCtx;
use companion_overlay::theme::Theme;
use egui::accesskit::Role;
use egui_kittest::kittest::{by, NodeT, Queryable};
use egui_kittest::Harness;
use minimap_replay::{
    assert_close, case, finished_until, install_test_fonts, replay_all, tool_json, Replay, ShellRig,
};
use serde_json::Value;

#[test]
fn the_tool_reproduces_the_js_golden() {
    let checked = replay_all(|case, index, replay, snapshot| {
        let at = format!("{} op {index}", case.id);
        assert_close(
            &tool_json(replay.tool().as_ref(), replay.lang()),
            &snapshot["tool"],
            &format!("{at} tool"),
        );
        let stored = |key| {
            replay
                .state
                .prefs()
                .get(key)
                .map_or(Value::Null, |value| Value::String(value.to_owned()))
        };
        assert_eq!(
            stored(keys::MINIMAP_CALIBRATION_V1),
            snapshot["storage"]["calibration"],
            "{at} minimapCalibration_v1"
        );
        assert_eq!(
            stored(keys::MINIMAP_DURATION_V1),
            snapshot["storage"]["duration"],
            "{at} minimapDuration_v1"
        );
        assert_eq!(
            replay.shell.finished.load(Ordering::SeqCst),
            finished_until(case, index),
            "{at} set_overlay_move_mode"
        );
    });
    assert!(checked > 200, "the golden replays {checked} snapshots");
}

fn en(key: &str) -> String {
    t(key, Lang::En).into_owned()
}

/// The shell after the first `count` ops of a golden case.
fn rig_after(id: &str, count: usize, size: (f32, f32)) -> ShellRig {
    let golden = case(id);
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(size.0, size.1));
    rig.play_case(&golden, count);
    rig
}

fn stored(rig: &ShellRig, key: &str) -> Option<String> {
    rig.shared
        .lock()
        .expect("state")
        .prefs()
        .get(key)
        .map(str::to_owned)
}

fn type_into(rig: &mut ShellRig, label: &str, text: &str) {
    rig.harness
        .get(by().label(label).role(Role::TextInput))
        .set_text_value_accesskit(text);
    rig.harness.run_steps(2);
}

fn click(rig: &mut ShellRig, label: &str, role: Role) {
    rig.harness.get(by().label(label).role(role)).click();
    rig.harness.run_steps(3);
}

#[test]
fn the_tool_opens_in_move_mode_only() {
    let golden = case("tool-master-off-hides-everything");
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    assert!(!rig.painted(&en("minimap.title")));
    rig.play(&golden.ops[1]);
    assert!(rig.painted(&en("minimap.title")));
    assert!(rig.painted(&en("minimap.help")));
    assert!(rig.painted(&en("minimap.needCalibration")));
    assert!(
        rig.painted(&en("minimap.frame")),
        "the unsaved frame to move"
    );
    assert!(rig.painted(&en("minimap.resize")));
    // The master switch ends move mode, and switching back does not resume it.
    rig.play(&golden.ops[2]);
    assert!(!rig.painted(&en("minimap.title")));
    rig.play(&golden.ops[3]);
    assert!(!rig.painted(&en("minimap.title")));
    rig.play(&golden.ops[4]);
    assert!(rig.painted(&en("minimap.title")));
}

#[test]
fn the_tool_paints_its_korean_texts() {
    let golden = case("tool-master-off-hides-everything");
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    rig.play(&serde_json::json!({ "op": "storage", "key": "uiLang_v1", "value": "ko" }));
    rig.play(&golden.ops[1]);
    for key in ["minimap.title", "minimap.help", "minimap.resize"] {
        let korean = t(key, Lang::Ko).into_owned();
        assert_ne!(korean, en(key), "{key} has a Korean text");
        assert!(rig.painted(&korean), "{korean}");
    }
}

#[test]
fn typed_frame_values_are_saved_for_this_hud_layout() {
    // The steps of `tool-map11-save-frame`, through the painted inputs.
    let golden = case("tool-map11-save-frame");
    let mut rig = rig_after("tool-map11-save-frame", 2, (1920.0, 1080.0));
    assert_eq!(
        rig.harness
            .get(by().label("X").role(Role::TextInput))
            .value()
            .as_deref(),
        Some("1520"),
        "the default frame, 400 px from the bottom right"
    );
    type_into(&mut rig, "X", "1600");
    assert!(
        !rig.painted(&en("minimap.frame")),
        "a frame that leaves the client is not drawn"
    );
    type_into(&mut rig, "Width", "300");
    type_into(&mut rig, "Height", "300");
    type_into(&mut rig, "Y", "750");
    assert!(rig.painted(&en("minimap.frame")));
    click(&mut rig, &en("minimap.save"), Role::Button);
    assert!(rig.painted(&en("minimap.saved")));
    assert_eq!(
        stored(&rig, keys::MINIMAP_CALIBRATION_V1).map(Value::String),
        Some(golden.snapshots[6]["storage"]["calibration"].clone())
    );
    // The saved frame is a reference now: the baron marker appears.
    rig.play(&golden.ops[7]);
    rig.play(&golden.ops[8]);
    assert!(rig.painted("4:19"));
}

#[test]
fn a_target_button_starts_its_camp_with_the_typed_duration() {
    // `manual-camp-order`: a saved frame, 30 s stored from an earlier start.
    let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let duration = en("minimap.duration");
    assert_eq!(
        rig.harness
            .get(by().label(&duration).role(Role::TextInput))
            .value()
            .as_deref(),
        Some("30")
    );
    click(&mut rig, "Blue Wolves", Role::Button);
    assert!(rig.painted("M 0:30"));
    assert!(rig.painted(&en("minimap.manual")));
    type_into(&mut rig, &duration, "60");
    click(&mut rig, "Red Wolves", Role::Button);
    assert!(rig.painted("M 1:00"));
    assert_eq!(
        stored(&rig, keys::MINIMAP_DURATION_V1).as_deref(),
        Some("60")
    );
    click(&mut rig, &en("minimap.clear"), Role::Button);
    assert!(!rig.painted("M 1:00"));
}

#[test]
fn the_start_button_needs_a_whole_duration() {
    let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let duration = en("minimap.duration");
    type_into(&mut rig, &duration, "4000");
    click(&mut rig, &en("minimap.start"), Role::Button);
    assert!(rig.painted(&en("minimap.startMissing")));
    type_into(&mut rig, &duration, "45");
    click(&mut rig, &en("minimap.start"), Role::Button);
    assert!(rig.painted("M 0:45"), "the selected first camp");
    assert_eq!(
        stored(&rig, keys::MINIMAP_DURATION_V1).as_deref(),
        Some("45")
    );
}

#[test]
fn the_frame_moves_and_resizes_under_the_pointer() {
    // `tool-drag-and-resize` at a window scale of 1.5: the pointer moves in
    // points, the frame in physical pixels.
    let golden = case("tool-drag-and-resize");
    let mut rig = rig_after("tool-drag-and-resize", 2, (1280.0, 720.0));
    let field = |rig: &ShellRig, label: &str| {
        rig.harness
            .get(by().label(label).role(Role::TextInput))
            .value()
            .unwrap_or_default()
    };
    // The oracle presses at (1100, 500); in a window a target button may
    // sit there and would own the press, so the same moves start from a
    // free spot in the frame's top-left corner.
    let press = egui::pos2(1030.0, 470.0);
    assert!(
        free_of_targets(&rig, press),
        "the press lands on the frame itself"
    );
    rig.harness.drag_at(press);
    rig.harness.run_steps(2);
    rig.harness.hover_at(press - egui::vec2(100.0, 50.0));
    rig.harness.run_steps(2);
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("1370".into(), "605".into())
    );
    rig.harness.hover_at(press + egui::vec2(200.0, 400.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(press + egui::vec2(200.0, 400.0));
    rig.harness.run_steps(2);
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("1540".into(), "700".into()),
        "kept inside the client"
    );
    // The handle in the bottom-right corner resizes.
    let handle = rig.centre_of(&en("minimap.resize"));
    rig.harness.drag_at(handle);
    rig.harness.run_steps(2);
    rig.harness.hover_at(handle - egui::vec2(200.0, 200.0));
    rig.harness.run_steps(2);
    assert_eq!(field(&rig, "Width"), "80");
    rig.harness.hover_at(handle + egui::vec2(200.0, 200.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(handle + egui::vec2(200.0, 200.0));
    rig.harness.run_steps(2);
    assert_eq!(
        field(&rig, "Width"),
        "380",
        "no wider than the client allows"
    );
    click(&mut rig, &en("minimap.save"), Role::Button);
    assert_eq!(
        stored(&rig, keys::MINIMAP_CALIBRATION_V1).map(Value::String),
        Some(golden.snapshots[10]["storage"]["calibration"].clone())
    );
}

#[test]
fn set_location_places_the_selected_target_where_the_frame_is_pressed() {
    let golden = case("tool-anchor-pick");
    let mut rig = rig_after("tool-anchor-pick", 2, (1920.0, 1080.0));
    // The target select.
    rig.harness
        .get(by().label(&en("minimap.target")).role(Role::ComboBox))
        .click();
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Blue Inhibitor R").click();
    rig.harness.run_steps(2);
    assert!(
        !rig.painted(&en("minimap.start")),
        "an inhibitor only calibrates; it never starts"
    );
    click(&mut rig, &en("minimap.anchor"), Role::Button);
    assert!(rig.painted(&en("minimap.pickAnchor")));
    rig.harness.drag_at(egui::pos2(1710.0, 1010.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(egui::pos2(1710.0, 1010.0));
    rig.harness.run_steps(2);
    assert!(rig.painted(&en("minimap.saved")));
    assert_eq!(
        stored(&rig, keys::MINIMAP_CALIBRATION_V1).map(Value::String),
        Some(golden.snapshots[5]["storage"]["calibration"].clone())
    );
    assert!(
        rig.painted("Blue Inhibitor R"),
        "the placed target has a button on the frame"
    );
}

/// Whether `at` lies outside every button on the frame (targets and the
/// resize handle).
fn free_of_targets(rig: &ShellRig, at: egui::Pos2) -> bool {
    rig.harness
        .query_all(by().role(Role::Button))
        .all(|node| !node.rect().contains(at))
}

/// The shell of `tool-anchor-pick` with "Set location" pressed for the
/// selected blue bottom inhibitor, before anything is placed.
fn locating_rig() -> ShellRig {
    let golden = case("tool-anchor-pick");
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 4);
    assert!(rig.painted(&en("minimap.pickAnchor")));
    rig
}

#[test]
fn a_click_on_a_target_while_locating_places_nothing() {
    // The page's targets live in a layer of their own: their press never
    // reaches the frame's pointerdown (ui/minimap-timers.js:203-264). The
    // click selects the target and, for a camp, tries to start it; picking
    // goes on.
    let mut rig = locating_rig();
    let before = stored(&rig, keys::MINIMAP_CALIBRATION_V1);
    click(&mut rig, "Blue Wolves", Role::Button);
    assert_eq!(
        stored(&rig, keys::MINIMAP_CALIBRATION_V1),
        before,
        "no point was written where the target sits"
    );
    let tool = rig.shared.lock().expect("state").minimap_tool().clone();
    assert!(tool.locating(), "still picking");
    assert!(tool.draft().expect("a draft").anchors.is_empty());
    let view = tool.view(None, None, Lang::En);
    assert_eq!(view.selected.as_deref(), Some("jungle:OrderWolves1"));
    // Without a duration the start is refused, as the page refuses it.
    assert_eq!(view.status, Some("minimap.startMissing"));
}

#[test]
fn a_drag_that_starts_on_a_target_does_not_move_the_frame() {
    let golden = case("tool-anchor-pick");
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 2);
    let field = |rig: &ShellRig, label: &str| {
        rig.harness
            .get(by().label(label).role(Role::TextInput))
            .value()
            .unwrap_or_default()
    };
    let start = rig.centre_of("Dragon");
    rig.harness.drag_at(start);
    rig.harness.run_steps(2);
    rig.harness.hover_at(start - egui::vec2(150.0, 120.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(start - egui::vec2(150.0, 120.0));
    rig.harness.run_steps(2);
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("1640".into(), "800".into()),
        "the frame stays where it was"
    );
    assert!(!rig.shared.lock().expect("state").minimap_tool().dragging());
}

#[test]
fn a_press_and_its_release_in_one_batch_still_place_the_point() {
    // The page places on pointerdown; a quick click whose press and release
    // reach the window in the same frame is a press all the same.
    let golden = case("tool-anchor-pick");
    let mut rig = locating_rig();
    let at = egui::pos2(1710.0, 1010.0);
    let events = &mut rig.harness.input_mut().events;
    events.push(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        events.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    rig.harness.step();
    rig.harness.run_steps(2);
    assert_eq!(
        stored(&rig, keys::MINIMAP_CALIBRATION_V1).map(Value::String),
        Some(golden.snapshots[5]["storage"]["calibration"].clone())
    );
    assert!(rig.painted(&en("minimap.saved")));
    assert!(
        !rig.shared.lock().expect("state").minimap_tool().dragging(),
        "the release ended the press"
    );
}

/// A whole gesture in a single batch of input: the press at `from`, the
/// pointer on to `to`, past egui's click threshold, and the release there.
/// A window that renders on demand hears a quick drag like this in one
/// frame.
fn gesture_in_one_batch(rig: &mut ShellRig, from: egui::Pos2, to: egui::Pos2) {
    let threshold = rig
        .harness
        .ctx
        .options(|options| options.input_options.max_click_dist);
    assert!(from.distance(to) > threshold, "not a click");
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let events = &mut rig.harness.input_mut().events;
    events.push(egui::Event::PointerMoved(from));
    events.push(button(from, true));
    events.push(egui::Event::PointerMoved(from.lerp(to, 0.5)));
    events.push(egui::Event::PointerMoved(to));
    events.push(button(to, false));
    rig.harness.step();
    rig.harness.run_steps(2);
}

fn field(rig: &ShellRig, label: &str) -> String {
    rig.harness
        .get(by().label(label).role(Role::TextInput))
        .value()
        .unwrap_or_default()
}

/// A frame much smaller than its target buttons, so that every button
/// reaches out of it, and a panel placeholder lying under the part of the
/// first such button that is outside the frame. Returns that point.
///
/// The page's targets are above the panels (`z-index: 21`,
/// `pointer-events: auto`, ui/overlay.html:315-317), whole boxes and not only
/// the part on the frame.
fn panel_under_a_protruding_target(rig: &mut ShellRig) -> egui::Pos2 {
    for (label, text) in [
        ("X", "1000"),
        ("Y", "500"),
        ("Width", "64"),
        ("Height", "64"),
    ] {
        type_into(rig, label, text);
    }
    let frame = rig.harness.get_by_label(&en("minimap.frame")).rect();
    let outside = rig
        .harness
        .query_all(by().role(Role::Button))
        .map(|node| node.rect())
        .filter(|rect| rect.intersects(frame) && !frame.contains_rect(*rect))
        .find_map(|rect| {
            let step = 2.0;
            let mut y = rect.top() + 1.0;
            while y < rect.bottom() {
                let mut x = rect.left() + 1.0;
                while x < rect.right() {
                    let at = egui::pos2(x, y);
                    if !frame.contains(at) {
                        return Some(at);
                    }
                    x += step;
                }
                y += step;
            }
            None
        })
        .expect("a target reaches out of the small frame");
    // The timeline's placeholder (90 x 22) with the point inside it.
    let corner = outside - egui::vec2(20.0, 8.0);
    rig.shared.lock().expect("state").prefs_mut().set_item(
        keys::OVERLAY_PANEL_POS_V1,
        &format!(r#"{{"timers":{{"x":{},"y":{}}}}}"#, corner.x, corner.y),
    );
    rig.harness.run_steps(2);
    outside
}

/// A point on the frame that no button covers (targets, resize handle) and a
/// panel placeholder under it, saved there. The frame is the page's own
/// element above the panels: a press on the bare part is the frame's.
fn panel_under_the_bare_frame(rig: &mut ShellRig) -> egui::Pos2 {
    let frame = rig.harness.get_by_label(&en("minimap.frame")).rect();
    let buttons: Vec<egui::Rect> = rig
        .harness
        .query_all(by().role(Role::Button))
        .map(|node| node.rect().expand(4.0))
        .collect();
    let mut bare = None;
    let mut y = frame.top() + 40.0;
    'scan: while y < frame.bottom() - 40.0 {
        let mut x = frame.left() + 40.0;
        while x < frame.right() - 40.0 {
            let at = egui::pos2(x, y);
            if !buttons.iter().any(|rect| rect.contains(at)) {
                bare = Some(at);
                break 'scan;
            }
            x += 5.0;
        }
        y += 5.0;
    }
    let at = bare.expect("a bare part of the frame");
    // The timeline's placeholder (90 x 22) with the point inside it.
    let corner = at - egui::vec2(20.0, 8.0);
    rig.shared.lock().expect("state").prefs_mut().set_item(
        keys::OVERLAY_PANEL_POS_V1,
        &format!(r#"{{"timers":{{"x":{},"y":{}}}}}"#, corner.x, corner.y),
    );
    rig.harness.run_steps(2);
    at
}

#[test]
fn a_whole_gesture_on_the_bare_frame_over_a_panel_moves_the_frame_only() {
    let golden = case("tool-anchor-pick");
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 2);
    let at = panel_under_the_bare_frame(&mut rig);
    let panels = stored(&rig, keys::OVERLAY_PANEL_POS_V1);
    let frame = (field(&rig, "X"), field(&rig, "Y"));

    gesture_in_one_batch(&mut rig, at, at - egui::vec2(100.0, 50.0));
    assert_ne!(
        (field(&rig, "X"), field(&rig, "Y")),
        frame,
        "the frame followed the pointer"
    );
    assert_eq!(
        stored(&rig, keys::OVERLAY_PANEL_POS_V1),
        panels,
        "the panel under the frame was neither dragged nor saved"
    );
}

#[test]
fn a_split_gesture_on_the_bare_frame_over_a_panel_moves_the_frame_only() {
    let golden = case("tool-anchor-pick");
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 2);
    let at = panel_under_the_bare_frame(&mut rig);
    let panels = stored(&rig, keys::OVERLAY_PANEL_POS_V1);
    let frame = (field(&rig, "X"), field(&rig, "Y"));
    let to = at - egui::vec2(100.0, 50.0);

    rig.harness.hover_at(at);
    rig.harness.run_steps(1);
    rig.harness.drag_at(at);
    rig.harness.run_steps(2);
    rig.harness.hover_at(to);
    rig.harness.run_steps(2);
    rig.harness.drop_at(to);
    rig.harness.run_steps(2);
    assert_ne!((field(&rig, "X"), field(&rig, "Y")), frame);
    assert_eq!(stored(&rig, keys::OVERLAY_PANEL_POS_V1), panels);
}

#[test]
fn a_press_on_the_part_of_a_target_outside_the_frame_is_not_the_panels() {
    let golden = case("tool-anchor-pick");
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 2);
    let at = panel_under_a_protruding_target(&mut rig);
    let before = stored(&rig, keys::OVERLAY_PANEL_POS_V1);
    gesture_in_one_batch(&mut rig, at, at + egui::vec2(60.0, 40.0));
    assert_eq!(
        stored(&rig, keys::OVERLAY_PANEL_POS_V1),
        before,
        "the target is above the panel: the panel was not dragged or saved"
    );
}

#[test]
fn a_target_press_over_a_panel_is_the_targets_when_the_gesture_is_split_too() {
    let golden = case("tool-anchor-pick");
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play_case(&golden, 2);
    let at = panel_under_a_protruding_target(&mut rig);
    let before = stored(&rig, keys::OVERLAY_PANEL_POS_V1);
    rig.harness.hover_at(at);
    rig.harness.run_steps(1);
    rig.harness.drag_at(at);
    rig.harness.run_steps(2);
    rig.harness.hover_at(at + egui::vec2(60.0, 40.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(at + egui::vec2(60.0, 40.0));
    rig.harness.run_steps(2);
    assert_eq!(stored(&rig, keys::OVERLAY_PANEL_POS_V1), before);
}

#[test]
fn a_press_that_moves_on_in_its_batch_still_places_the_point() {
    // The page places on pointerdown, where the press landed; the moves and
    // the release after it change nothing.
    let golden = case("tool-anchor-pick");
    let mut rig = locating_rig();
    let at = egui::pos2(1710.0, 1010.0);
    gesture_in_one_batch(&mut rig, at, at + egui::vec2(-60.0, -40.0));
    assert_eq!(
        stored(&rig, keys::MINIMAP_CALIBRATION_V1).map(Value::String),
        Some(golden.snapshots[5]["storage"]["calibration"].clone())
    );
    assert!(rig.painted(&en("minimap.saved")));
    assert!(!rig.shared.lock().expect("state").minimap_tool().dragging());
}

#[test]
fn a_drag_inside_one_batch_still_moves_and_resizes_the_frame() {
    // The same moves as the frame test above, each heard in a single frame.
    let mut rig = rig_after("tool-drag-and-resize", 2, (1280.0, 720.0));
    let press = egui::pos2(1030.0, 470.0);
    assert!(free_of_targets(&rig, press));
    gesture_in_one_batch(&mut rig, press, press - egui::vec2(100.0, 50.0));
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("1370".into(), "605".into())
    );
    assert!(!rig.shared.lock().expect("state").minimap_tool().dragging());
    let handle = rig.centre_of(&en("minimap.resize"));
    gesture_in_one_batch(&mut rig, handle, handle - egui::vec2(200.0, 200.0));
    assert_eq!(field(&rig, "Width"), "80");
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("1370".into(), "605".into()),
        "the handle resizes; it does not move"
    );
    assert!(!rig.shared.lock().expect("state").minimap_tool().dragging());
}

#[test]
fn a_drag_inside_one_batch_from_beside_the_frame_leaves_it_alone() {
    let mut rig = rig_after("tool-drag-and-resize", 2, (1280.0, 720.0));
    let frame = rig
        .harness
        .get(by().label(&en("minimap.frame")).role(Role::Group))
        .rect();
    let start = egui::pos2(frame.left() - 20.0, frame.top() + 20.0);
    gesture_in_one_batch(&mut rig, start, start + egui::vec2(60.0, 40.0));
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("1520".into(), "680".into())
    );
    assert!(!rig.shared.lock().expect("state").minimap_tool().dragging());
}

#[test]
fn a_press_just_outside_the_frame_is_not_its() {
    // The page hit-tests the frame's box exactly; egui would also hand the
    // frame a press within its interaction radius outside it.
    let mut rig = rig_after("tool-drag-and-resize", 2, (1280.0, 720.0));
    let frame = rig
        .harness
        .get(by().label(&en("minimap.frame")).role(Role::Group))
        .rect();
    let start = egui::pos2(frame.left() - 3.0, frame.center().y);
    rig.harness.drag_at(start);
    rig.harness.run_steps(2);
    rig.harness.hover_at(start + egui::vec2(60.0, 40.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(start + egui::vec2(60.0, 40.0));
    rig.harness.run_steps(2);
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("1520".into(), "680".into())
    );
}

#[test]
fn a_drag_inside_one_batch_from_a_target_leaves_the_frame_alone() {
    // A target lies above the frame, so the press is the target's even
    // though the pointer is over bare frame by the end of the batch.
    let mut rig = locating_rig();
    let before = stored(&rig, keys::MINIMAP_CALIBRATION_V1);
    let start = rig.centre_of("Blue Wolves");
    let end = start + egui::vec2(0.0, 60.0);
    assert!(free_of_targets(&rig, end));
    gesture_in_one_batch(&mut rig, start, end);
    assert_eq!(stored(&rig, keys::MINIMAP_CALIBRATION_V1), before);
    let tool = rig.shared.lock().expect("state").minimap_tool().clone();
    assert!(tool.locating(), "still picking");
    assert!(tool.draft().expect("a draft").anchors.is_empty());
    assert!(!tool.dragging());
}

#[test]
fn a_drag_inside_one_batch_from_the_tool_panel_leaves_the_frame_alone() {
    // With the frame under the tool panel, a press on the panel is the
    // panel's (`z-index: 30` above the frame's 20).
    let mut rig = rig_after("tool-anchor-pick", 2, (1920.0, 1080.0));
    type_into(&mut rig, "X", "0");
    type_into(&mut rig, "Y", "0");
    let frame = rig
        .harness
        .get(by().label(&en("minimap.frame")).role(Role::Group))
        .rect();
    let start = egui::pos2(200.0, 24.0);
    assert!(frame.contains(start), "the press lies over the frame");
    assert_eq!(
        rig.harness.ctx.layer_id_at(start).map(|layer| layer.order),
        Some(egui::Order::Foreground),
        "and under the tool panel"
    );
    gesture_in_one_batch(&mut rig, start, start + egui::vec2(100.0, 100.0));
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("0".into(), "0".into())
    );
    assert!(!rig.shared.lock().expect("state").minimap_tool().dragging());
}

fn primary(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// A spot on bare frame 2 pt left of a target and one 2 pt inside it: 4 pt
/// apart, short of egui's click threshold.
fn beside_and_onto(rig: &ShellRig, label: &str) -> (egui::Pos2, egui::Pos2) {
    let target = rig.harness.get_by_label(label).rect();
    let start = egui::pos2(target.left() - 2.0, target.center().y);
    let end = egui::pos2(target.left() + 2.0, target.center().y);
    assert!(free_of_targets(rig, start) && !free_of_targets(rig, end));
    rig.harness.ctx.options(|options| {
        assert!(start.distance(end) < options.input_options.max_click_dist);
    });
    (start, end)
}

/// The press at `from` and the pointer on to `to` in one frame, the release
/// there in the same frame or, `split`, in the next one.
fn slide(rig: &mut ShellRig, from: egui::Pos2, to: egui::Pos2, split: bool) {
    let events = &mut rig.harness.input_mut().events;
    events.push(egui::Event::PointerMoved(from));
    events.push(primary(from, true));
    events.push(egui::Event::PointerMoved(to));
    if split {
        rig.harness.step();
    }
    rig.harness.input_mut().events.push(primary(to, false));
    rig.harness.step();
    rig.harness.run_steps(2);
}

/// The locating rig after a press at `start`: the selected inhibitor is
/// placed there, and no target was clicked.
fn assert_placed_at_the_press(rig: &ShellRig, start: egui::Pos2) {
    let tool = rig.shared.lock().expect("state").minimap_tool().clone();
    let anchors = tool.draft().expect("a draft").anchors.clone();
    assert_eq!(anchors.len(), 1, "the point is placed");
    let (key, point) = &anchors[0];
    assert_eq!(key, "inhib:T1:R");
    assert_close(
        &serde_json::json!([point.x, point.y]),
        &serde_json::json!([
            (f64::from(start.x) - 1640.0) / 280.0,
            (f64::from(start.y) - 800.0) / 280.0
        ]),
        "where the press went down",
    );
    let view = tool.view(None, None, Lang::En);
    assert_eq!(
        view.selected.as_deref(),
        Some("inhib:T1:R"),
        "the target was not clicked"
    );
}

#[test]
fn a_press_beside_a_target_that_slides_onto_it_in_one_batch_is_the_frames() {
    // Short of the click threshold, so egui calls it a click of the target
    // where the pointer ended. The page's press went down on the frame and
    // places the point there; no target hears a click it did not start.
    let mut rig = locating_rig();
    let (start, end) = beside_and_onto(&rig, "Blue Wolves");
    slide(&mut rig, start, end, false);
    assert_placed_at_the_press(&rig, start);
}

#[test]
fn a_press_beside_a_target_that_slides_onto_it_and_is_released_a_frame_later_is_the_frames() {
    // The same gesture with the release in the next frame: the press is
    // still the frame's when the click arrives.
    let mut rig = locating_rig();
    let (start, end) = beside_and_onto(&rig, "Blue Wolves");
    slide(&mut rig, start, end, true);
    assert_placed_at_the_press(&rig, start);
}

#[test]
fn a_press_beside_a_target_that_slides_onto_it_starts_no_camp() {
    // `manual-camp-order` keeps 30 s from an earlier start, so a click of
    // the target would start "M 0:30".
    for split in [false, true] {
        let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
        let (start, end) = beside_and_onto(&rig, "Blue Wolves");
        slide(&mut rig, start, end, split);
        assert!(!rig.painted("M 0:30"), "no camp started (split: {split})");
    }
}

#[test]
fn a_press_on_a_target_released_a_frame_later_starts_its_camp() {
    // The press the target owns stays its own until the release.
    let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let target = rig.centre_of("Blue Wolves");
    slide(&mut rig, target, target + egui::vec2(2.0, 0.0), true);
    assert!(rig.painted("M 0:30"));
}

#[test]
fn a_target_activated_without_the_pointer_starts_its_camp() {
    // Keyboard and accessibility clicks press no pointer; egui's click
    // stands. An earlier pointer click on the frame is over with its
    // release and claims nothing of it.
    let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let (on_frame, _) = beside_and_onto(&rig, "Blue Wolves");
    let events = &mut rig.harness.input_mut().events;
    events.push(egui::Event::PointerMoved(on_frame));
    events.push(primary(on_frame, true));
    events.push(primary(on_frame, false));
    rig.harness.step();
    rig.harness.run_steps(2);
    rig.harness
        .get(by().label("Blue Wolves").role(Role::Button))
        .click_accesskit();
    rig.harness.run_steps(3);
    assert!(rig.painted("M 0:30"));
}

#[test]
fn a_press_where_targets_overlap_is_the_later_ones() {
    // "River camp" comes after "Dragon" and lies above it, as the later
    // button does in the DOM; a press where both are gets the River camp.
    let mut rig = rig_after("tool-anchor-pick", 2, (1920.0, 1080.0));
    let dragon = rig.harness.get_by_label("Dragon").rect();
    let river = rig
        .harness
        .query_all_by_label("River camp")
        .map(|node| node.rect())
        .find(|rect| rect.intersects(dragon))
        .expect("a River camp button over the Dragon");
    let both = dragon.intersect(river);
    assert!(both.is_positive(), "the two buttons overlap");
    let at = both.center();
    let events = &mut rig.harness.input_mut().events;
    events.push(egui::Event::PointerMoved(at));
    events.push(primary(at, true));
    events.push(primary(at, false));
    rig.harness.step();
    rig.harness.run_steps(2);
    let tool = rig.shared.lock().expect("state").minimap_tool().clone();
    let view = tool.view(None, None, Lang::En);
    // The river camp by the dragon pit.
    assert_eq!(view.selected.as_deref(), Some("jungle:DragonEelCamp"));
}

/// How many manual camps of `manual-camp-order`'s stored 30 s are running.
fn camps(rig: &mut ShellRig) -> usize {
    rig.harness.run_steps(2);
    rig.harness.query_all_by_label("M 0:30").count()
}

/// Pushes `events` and runs one frame.
fn frame_with(rig: &mut ShellRig, events: &[egui::Event]) {
    rig.harness.input_mut().events.extend_from_slice(events);
    rig.harness.step();
}

#[test]
fn a_target_clicks_whatever_the_pointer_did_between_press_and_release_on_it() {
    // The page's `click` (ui/minimap-timers.js:250) fires when press and
    // release land on the same button, however far apart and however long
    // the press; egui's own click ends at 6 pt and 0.8 s.
    let rig_ = || rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let mut rig = rig_();
    let target = rig.harness.get_by_label("Blue Wolves").rect();
    let from = egui::pos2(target.left() + 6.0, target.center().y);
    let to = from + egui::vec2(10.0, 0.0);
    assert!(target.contains(to) && to.distance(from) > 6.0);
    for split in [false, true] {
        let mut rig = rig_();
        slide(&mut rig, from, to, split);
        assert_eq!(
            camps(&mut rig),
            1,
            "10 pt within the button (split: {split})"
        );
    }
    // Held for a second: four frames of 0.25 s.
    let at = target.center();
    frame_with(
        &mut rig,
        &[egui::Event::PointerMoved(at), primary(at, true)],
    );
    rig.harness.run_steps(4);
    frame_with(&mut rig, &[primary(at, false)]);
    assert_eq!(camps(&mut rig), 1, "held past egui's click duration");
}

#[test]
fn a_target_press_released_beside_it_clicks_nothing() {
    // 4 pt from the press, inside egui's click distance, but off the button.
    let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let target = rig.harness.get_by_label("Blue Wolves").rect();
    let from = egui::pos2(target.right() - 2.0, target.center().y);
    let to = egui::pos2(target.right() + 2.0, target.center().y);
    assert!(free_of_targets(&rig, to), "the release lies on bare frame");
    frame_with(
        &mut rig,
        &[egui::Event::PointerMoved(from), primary(from, true)],
    );
    frame_with(
        &mut rig,
        &[egui::Event::PointerMoved(to), primary(to, false)],
    );
    assert_eq!(camps(&mut rig), 0);
}

fn selected(rig: &ShellRig) -> Option<String> {
    rig.shared
        .lock()
        .expect("state")
        .minimap_tool()
        .view(None, None, Lang::En)
        .selected
}

#[test]
fn a_release_without_its_press_clicks_nothing() {
    // The press went down outside the window, or its click is already done.
    let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let blue = rig.centre_of("Blue Wolves");
    frame_with(
        &mut rig,
        &[egui::Event::PointerMoved(blue), primary(blue, false)],
    );
    assert_eq!(camps(&mut rig), 0, "a release alone");
    frame_with(&mut rig, &[primary(blue, true)]);
    frame_with(&mut rig, &[primary(blue, false)]);
    assert_eq!(camps(&mut rig), 1, "a whole click");
    rig.harness
        .get(by().label("Red Wolves").role(Role::Button))
        .click_accesskit();
    assert_eq!(camps(&mut rig), 2);
    assert_eq!(selected(&rig).as_deref(), Some("jungle:ChaosWolves1"));
    frame_with(&mut rig, &[primary(blue, false)]);
    rig.harness.run_steps(2);
    assert_eq!(
        selected(&rig).as_deref(),
        Some("jungle:ChaosWolves1"),
        "a second release over Blue Wolves clicks nothing"
    );
}

#[test]
fn a_press_after_a_cancellation_in_the_same_batch_holds() {
    // Focus lost and a press within one frame: the new press drags the
    // frame.
    let mut rig = rig_after("tool-drag-and-resize", 2, (1280.0, 720.0));
    let press = egui::pos2(1030.0, 470.0);
    frame_with(
        &mut rig,
        &[
            egui::Event::WindowFocused(false),
            egui::Event::PointerMoved(press),
            primary(press, true),
        ],
    );
    rig.harness.run_steps(2);
    rig.harness.hover_at(press - egui::vec2(100.0, 50.0));
    rig.harness.run_steps(2);
    assert_eq!(
        (field(&rig, "X"), field(&rig, "Y")),
        ("1370".into(), "605".into())
    );
}

/// "Blue Wolves" pressed with the pointer, then `cancel` before any release.
/// The press is over: "Red Wolves" starts its camp from the accessibility
/// tree, and a release over "Blue Wolves" afterwards starts nothing.
fn assert_the_press_is_cancelled_by(cancel: impl FnOnce(&mut ShellRig)) {
    let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let blue = rig.centre_of("Blue Wolves");
    frame_with(
        &mut rig,
        &[egui::Event::PointerMoved(blue), primary(blue, true)],
    );
    cancel(&mut rig);
    rig.harness.run_steps(2);
    rig.harness
        .get(by().label("Red Wolves").role(Role::Button))
        .click_accesskit();
    rig.harness.run_steps(2);
    assert_eq!(camps(&mut rig), 1, "Red Wolves started without the pointer");
    assert_eq!(selected(&rig).as_deref(), Some("jungle:ChaosWolves1"));
    frame_with(
        &mut rig,
        &[egui::Event::PointerMoved(blue), primary(blue, false)],
    );
    assert_eq!(camps(&mut rig), 1, "the cancelled press clicks nothing");
}

#[test]
fn a_lost_focus_cancels_the_press() {
    assert_the_press_is_cancelled_by(|rig| frame_with(rig, &[egui::Event::WindowFocused(false)]));
}

#[test]
fn the_end_of_move_mode_cancels_the_press() {
    assert_the_press_is_cancelled_by(|rig| {
        rig.play(&serde_json::json!({ "op": "move", "on": false }));
        assert!(!rig.painted(&en("minimap.title")), "the tool is gone");
        rig.play(&serde_json::json!({ "op": "move", "on": true }));
        assert!(rig.painted("Blue Wolves"));
    });
}

#[test]
fn a_frame_that_goes_away_cancels_the_press() {
    assert_the_press_is_cancelled_by(|rig| {
        let width = field(rig, "Width");
        type_into(rig, "Width", "10");
        assert!(!rig.painted("Blue Wolves"), "no frame, no targets");
        type_into(rig, "Width", &width);
        assert!(rig.painted("Blue Wolves"));
    });
}

fn xy(rig: &ShellRig) -> (String, String) {
    (field(rig, "X"), field(rig, "Y"))
}

fn is_dragging(rig: &ShellRig) -> bool {
    rig.shared.lock().expect("state").minimap_tool().dragging()
}

/// `tool-drag-and-resize` with the frame held: pressed on a free spot and
/// moved by (−100, −50), which puts it at 1370/605. Returns the press point.
fn dragging_rig() -> (ShellRig, egui::Pos2) {
    let mut rig = rig_after("tool-drag-and-resize", 2, (1280.0, 720.0));
    let press = egui::pos2(1030.0, 470.0);
    assert!(free_of_targets(&rig, press));
    rig.harness.drag_at(press);
    rig.harness.run_steps(2);
    rig.harness.hover_at(press - egui::vec2(100.0, 50.0));
    rig.harness.run_steps(2);
    assert_eq!(xy(&rig), ("1370".into(), "605".into()));
    assert!(is_dragging(&rig));
    (rig, press)
}

#[test]
fn a_lost_focus_ends_a_frame_drag() {
    // Like the page's `pointercancel` (ui/minimap-timers.js:280).
    let (mut rig, press) = dragging_rig();
    frame_with(&mut rig, &[egui::Event::WindowFocused(false)]);
    assert!(!is_dragging(&rig), "ended in the frame of the focus loss");
    rig.harness.hover_at(press - egui::vec2(150.0, 80.0));
    rig.harness.run_steps(2);
    assert_eq!(xy(&rig), ("1370".into(), "605".into()));
}

#[test]
fn a_lost_focus_ends_a_frame_drag_where_it_comes_in_the_batch() {
    // What follows the cancellation in the same frame belongs to a new
    // gesture: a move moves nothing, nor does a press on a target with a move
    // after it.
    let target_press = |rig: &ShellRig| rig.centre_of("Blue Wolves");
    for with_press in [false, true] {
        let (mut rig, press) = dragging_rig();
        let mut events = vec![egui::Event::WindowFocused(false)];
        if with_press {
            let target = target_press(&rig);
            events.extend([egui::Event::PointerMoved(target), primary(target, true)]);
        }
        events.push(egui::Event::PointerMoved(press - egui::vec2(150.0, 80.0)));
        frame_with(&mut rig, &events);
        rig.harness.run_steps(2);
        assert_eq!(
            xy(&rig),
            ("1370".into(), "605".into()),
            "with a press: {with_press}"
        );
        assert!(!is_dragging(&rig), "with a press: {with_press}");
    }
}

#[test]
fn a_release_away_from_the_last_move_takes_the_frame_there() {
    // The browser moves the pointer to the release point before its
    // pointerup.
    let (mut rig, press) = dragging_rig();
    frame_with(&mut rig, &[primary(press - egui::vec2(60.0, 30.0), false)]);
    rig.harness.run_steps(2);
    assert_eq!(xy(&rig), ("1430".into(), "635".into()));
    assert!(!is_dragging(&rig));
}

#[test]
fn a_frame_drag_goes_on_while_the_pointer_is_outside_the_window() {
    // The page captures the pointer (ui/minimap-timers.js:263-280); winit
    // reports the captured cursor leaving the client, egui's `PointerGone`,
    // and keeps sending its moves.
    let (mut rig, press) = dragging_rig();
    frame_with(&mut rig, &[egui::Event::PointerGone]);
    frame_with(
        &mut rig,
        &[egui::Event::PointerMoved(egui::pos2(1300.0, 800.0))],
    );
    let end = press - egui::vec2(60.0, 30.0);
    frame_with(&mut rig, &[egui::Event::PointerMoved(end)]);
    frame_with(&mut rig, &[primary(end, false)]);
    rig.harness.run_steps(2);
    assert_eq!(
        xy(&rig),
        ("1430".into(), "635".into()),
        "moved by the whole gesture"
    );
    assert!(!is_dragging(&rig));
}

#[test]
fn a_target_press_lives_through_the_pointer_leaving_the_window() {
    // Released back on the button, the page clicks it; released outside,
    // there is no button under the release and no click.
    for (release, clicks) in [(None, 1), (Some(egui::pos2(2000.0, 500.0)), 0)] {
        let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
        let blue = rig.centre_of("Blue Wolves");
        let release = release.unwrap_or(blue);
        frame_with(
            &mut rig,
            &[egui::Event::PointerMoved(blue), primary(blue, true)],
        );
        frame_with(&mut rig, &[egui::Event::PointerGone]);
        frame_with(
            &mut rig,
            &[egui::Event::PointerMoved(release), primary(release, false)],
        );
        assert_eq!(camps(&mut rig), clicks, "released at {release:?}");
    }
}

#[test]
fn the_end_of_move_mode_ends_a_frame_drag() {
    // The button is still down when the tool comes back; only a new press
    // drags the frame again.
    let (mut rig, press) = dragging_rig();
    rig.play(&serde_json::json!({ "op": "move", "on": false }));
    assert!(!rig.painted(&en("minimap.title")), "the tool is gone");
    rig.play(&serde_json::json!({ "op": "move", "on": true }));
    assert!(rig.painted(&en("minimap.frame")));
    let before = xy(&rig);
    let away = press - egui::vec2(150.0, 80.0);
    frame_with(&mut rig, &[egui::Event::PointerMoved(away)]);
    rig.harness.run_steps(2);
    assert_eq!(xy(&rig), before, "the old press moves nothing");
    assert!(!is_dragging(&rig));
    frame_with(&mut rig, &[primary(away, false)]);
    assert_fresh_press_drags(&mut rig);
}

#[test]
fn a_frame_that_goes_away_ends_its_drag() {
    let (mut rig, press) = dragging_rig();
    let width = field(&rig, "Width");
    type_into(&mut rig, "Width", "10");
    assert!(!rig.painted(&en("minimap.frame")), "no frame");
    type_into(&mut rig, "Width", &width);
    assert!(rig.painted(&en("minimap.frame")));
    let before = xy(&rig);
    let away = press - egui::vec2(150.0, 80.0);
    frame_with(&mut rig, &[egui::Event::PointerMoved(away)]);
    rig.harness.run_steps(2);
    assert_eq!(xy(&rig), before, "the old press moves nothing");
    assert!(!is_dragging(&rig));
    frame_with(&mut rig, &[primary(away, false)]);
    assert_fresh_press_drags(&mut rig);
}

/// A new press on a free spot of the frame, moved by 20 pt, moves it by
/// 30 pixels at the rig's scale of 1.5.
fn assert_fresh_press_drags(rig: &mut ShellRig) {
    let frame = rig
        .harness
        .get(by().label(&en("minimap.frame")).role(Role::Group))
        .rect();
    let spot = frame.left_top() + egui::vec2(12.0, 12.0);
    assert!(free_of_targets(rig, spot));
    let x: i64 = field(rig, "X").parse().expect("a number");
    rig.harness.drag_at(spot);
    rig.harness.run_steps(2);
    rig.harness.drop_at(spot + egui::vec2(20.0, 0.0));
    rig.harness.run_steps(2);
    assert_eq!(field(rig, "X"), (x + 30).to_string(), "a fresh press drags");
}

#[test]
fn target_clicks_of_one_batch_apply_in_their_order() {
    // Red Wolves comes after Blue Wolves in the target list; clicked first,
    // it does not have the last word.
    let mut rig = rig_after("manual-camp-order", 2, (1920.0, 1080.0));
    let (red, blue) = (rig.centre_of("Red Wolves"), rig.centre_of("Blue Wolves"));
    frame_with(
        &mut rig,
        &[
            egui::Event::PointerMoved(red),
            primary(red, true),
            primary(red, false),
            egui::Event::PointerMoved(blue),
            primary(blue, true),
            primary(blue, false),
        ],
    );
    rig.harness.run_steps(2);
    assert_eq!(selected(&rig).as_deref(), Some("jungle:OrderWolves1"));
    assert_eq!(camps(&mut rig), 2);
}

#[test]
fn every_target_click_of_a_batch_is_reported_in_its_order() {
    let (view, _) = tool_after("manual-camp-order", 2, (0.0, 0.0));
    let centre = |id: &str| {
        let target = view
            .targets
            .iter()
            .find(|target| target.id == id)
            .expect("the target is on the frame");
        egui::pos2(target.left as f32, target.top as f32)
    };
    let (red, blue) = (centre("jungle:ChaosWolves1"), centre("jungle:OrderWolves1"));
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let out = std::rc::Rc::clone(&seen);
    let theme = Theme::overlay();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1920.0, 1080.0))
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            let ctx = PanelCtx {
                theme: &theme,
                language: "en",
                scale: 1.0,
            };
            out.borrow_mut()
                .extend(tool::paint_frame(ui, &view, false, &ctx));
        });
    harness.run();
    seen.borrow_mut().clear();
    for at in [red, blue, red] {
        harness.input_mut().events.extend([
            egui::Event::PointerMoved(at),
            primary(at, true),
            primary(at, false),
        ]);
    }
    harness.step();
    let clicked: Vec<_> = seen
        .borrow()
        .iter()
        .filter_map(|action| match action {
            minimap::ToolAction::Target(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        clicked,
        [
            "jungle:ChaosWolves1",
            "jungle:OrderWolves1",
            "jungle:ChaosWolves1"
        ]
    );
}

#[test]
fn done_ends_move_mode_through_the_host() {
    let mut rig = rig_after("tool-map12-measured", 2, (2560.0, 1440.0));
    assert!(
        !rig.painted(&en("minimap.start")),
        "relics are calibration points only"
    );
    click(&mut rig, &en("minimap.finish"), Role::Button);
    assert_eq!(rig.shell.finished.load(Ordering::SeqCst), 1);
}

#[test]
fn without_a_layout_the_frame_controls_are_disabled() {
    let mut rig = rig_after("tool-layout-key-resets-the-draft", 8, (1920.0, 1080.0));
    assert!(rig.painted(&en("minimap.needGame")));
    for label in [en("minimap.save"), en("minimap.anchor")] {
        let node = rig.harness.get(by().label(&label).role(Role::Button));
        assert!(node.accesskit_node().is_disabled(), "{label}");
    }
    let x = rig.harness.get(by().label("X").role(Role::TextInput));
    assert!(x.accesskit_node().is_disabled());
}

/// The tool after a golden case's ops, seen from a window at `origin`.
fn tool_after(id: &str, count: usize, origin: (f64, f64)) -> (minimap::ToolView, ToolTexts) {
    let golden = case(id);
    let mut replay = Replay::new(&golden.setup);
    for op in &golden.ops[..count] {
        replay.apply(op);
    }
    let view = minimap::tool_view(
        &replay.state,
        Some(Origin {
            x: origin.0,
            y: origin.1,
            scale: 1.0,
        }),
    )
    .expect("move mode");
    let tool = replay.state.minimap_tool();
    let texts = ToolTexts {
        fields: minimap::Field::ALL.map(|field| tool.field_text(field).to_owned()),
        duration: tool.duration_text().to_owned(),
    };
    (view, texts)
}

#[test]
fn snapshot_tool_panel() {
    let (view, texts) = tool_after("manual-camp-start-missing", 4, (0.0, 0.0));
    let theme = Theme::overlay();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 560.0))
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            let ctx = PanelCtx {
                theme: &theme,
                language: "en",
                scale: 1.0,
            };
            tool::paint_panel(ui, &view, &texts, &ctx);
        });
    harness.run();
    harness.snapshot("minimap_tool_panel");
}

#[test]
fn snapshot_tool_frame() {
    // The saved Map11 frame with its sixteen target buttons.
    let (view, _) = tool_after("tool-anchor-pick", 2, (1600.0, 760.0));
    assert_eq!(view.targets.len(), 16);
    let theme = Theme::overlay();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 360.0))
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            // The game's minimap under the frame.
            ui.painter().rect_filled(
                ui.max_rect(),
                0.0,
                companion_overlay::theme::css_color("#1d2a24"),
            );
            let ctx = PanelCtx {
                theme: &theme,
                language: "en",
                scale: 1.0,
            };
            tool::paint_frame(ui, &view, false, &ctx);
        });
    harness.run();
    harness.snapshot("minimap_tool_frame");
}

#[test]
fn the_tool_colours_are_what_the_overlay_document_computes() {
    // `tests/golden/overlay_theme.json`: the real tool of the overlay page in
    // move mode, with its frame and target buttons, read in Chromium.
    let palette = Theme::overlay().minimap;
    for (key, colour) in [
        ("minimap.tool_fill", palette.tool_fill),
        ("minimap.tool_border", palette.tool_border),
        ("minimap.tool_text", palette.tool_text),
        ("minimap.control_fill", palette.control_fill),
        ("minimap.control_border", palette.control_border),
        ("minimap.control_text", palette.tool_text),
        ("minimap.input_fill", palette.control_fill),
        ("minimap.input_border", palette.control_border),
        ("minimap.frame_border", palette.frame_border),
        ("minimap.frame_fill", palette.frame_fill),
        ("minimap.handle_fill", palette.handle_fill),
        ("minimap.handle_border", palette.handle_border),
        ("minimap.target_fill", palette.target_fill),
        ("minimap.target_text", palette.target_text),
        ("minimap.target_border", palette.target_border),
    ] {
        assert_eq!(colour, overlay_element(key), "{key}");
    }
}

#[test]
fn the_tool_measures_are_the_pages() {
    // The rules of the deleted `ui/overlay.html`, frozen by Ticket 63.
    let html = std::fs::read_to_string(
        minimap_replay::repo_root()
            .join("crates/companion-overlay/tests/fixtures/legacy-overlay.css"),
    )
    .expect("the frozen overlay rules");
    let rule = |selector: &str| {
        let start = html
            .find(&format!("{selector} {{"))
            .unwrap_or_else(|| panic!("rule {selector} is missing"));
        let body = &html[start..];
        body[..body.find('}').expect("rule ends")].to_owned()
    };
    let panel = rule("#minimap-tool");
    for measure in [
        "left: 18px",
        "top: 18px",
        "width: 340px",
        "padding: 14px",
        "13px/1.45",
    ] {
        assert!(panel.contains(measure), "{measure}");
    }
    assert_eq!(
        (
            tool::TOOL_LEFT,
            tool::TOOL_TOP,
            tool::TOOL_WIDTH,
            tool::TOOL_PADDING,
            tool::TOOL_FONT
        ),
        (18.0, 18.0, 340.0, 14.0, 13.0)
    );
    assert!(rule(".minimap-calibration").contains("2px dashed"));
    let handle = rule(".minimap-resize");
    assert!(handle.contains("width: 24px; height: 24px"));
    assert_eq!(tool::HANDLE_SIZE, 24.0);
    let target = rule(".minimap-target");
    assert!(target.contains("11px/1.3"));
    assert!(target.contains("padding: 2px 4px"));
}
