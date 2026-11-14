//! The calibration tool of the minimap (`#minimap-tool`, the frame and its
//! target buttons) against the real page in the oracle: what it shows after
//! every op, what it stores in `minimapCalibration_v1` and
//! `minimapDuration_v1`, and when it ends move mode. Then the egui side: the
//! same steps through the painted widgets of the shell (inputs, select,
//! buttons, a press and a drag on the frame) store the same values.

mod minimap_replay;

use std::sync::atomic::Ordering;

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
    let theme = Theme::terminal();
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
    let theme = Theme::terminal();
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
fn the_tool_colours_and_measures_are_the_pages() {
    let html = std::fs::read_to_string(minimap_replay::repo_root().join("ui/overlay.html"))
        .expect("overlay.html");
    let rule = |selector: &str| {
        let start = html
            .find(&format!("{selector} {{"))
            .unwrap_or_else(|| panic!("rule {selector} is missing"));
        let body = &html[start..];
        body[..body.find('}').expect("rule ends")].to_owned()
    };
    let hex = |rule: &str, property: &str| {
        let start = rule
            .find(&format!("{property}:"))
            .unwrap_or_else(|| panic!("{property} is missing in {rule}"));
        let tail = &rule[start..];
        let hash = tail.find('#').expect("a hex colour");
        let text: String = tail[hash..]
            .chars()
            .take_while(|ch| *ch == '#' || ch.is_ascii_hexdigit())
            .collect();
        companion_overlay::theme::css_color(&text)
    };
    let palette = Theme::terminal().minimap;
    let panel = rule("#minimap-tool");
    assert_eq!(hex(&panel, "background"), palette.tool_fill);
    assert_eq!(hex(&panel, "border"), palette.tool_border);
    assert_eq!(hex(&panel, " color"), palette.tool_text);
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
    let controls = rule("#minimap-tool input, #minimap-tool select, #minimap-tool button");
    assert_eq!(hex(&controls, "background"), palette.control_fill);
    assert_eq!(hex(&controls, "border"), palette.control_border);
    let frame = rule(".minimap-calibration");
    assert_eq!(hex(&frame, "border"), palette.frame_border);
    assert!(frame.contains("2px dashed"));
    assert!(frame.contains("rgba(0,0,0,.08)"));
    assert_eq!(
        palette.frame_fill,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 20)
    );
    let handle = rule(".minimap-resize");
    assert_eq!(hex(&handle, "background"), palette.handle_fill);
    assert_eq!(hex(&handle, "border"), palette.handle_border);
    assert!(handle.contains("width: 24px; height: 24px"));
    assert_eq!(tool::HANDLE_SIZE, 24.0);
    let target = rule(".minimap-target");
    assert_eq!(hex(&target, "background"), palette.target_fill);
    assert_eq!(hex(&target, " color"), palette.target_text);
    assert_eq!(hex(&target, "border"), palette.target_border);
    assert!(target.contains("11px/1.3"));
    assert!(target.contains("padding: 2px 4px"));
}
