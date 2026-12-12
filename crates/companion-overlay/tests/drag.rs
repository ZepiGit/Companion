//! Oracle for `drag`: the panel drag state machine, ported from the pointer
//! handlers of `ui/overlay.js` (:159-193).
//!
//! The machine is pure. The shell feeds it the egui pointer events; the case
//! numbers are the JS sequence `pointerdown` → `pointermove`… → `pointerup`.

mod common;

use common::helpers::{pos, SIZE, VIEW};
use companion_overlay::drag::PanelDrag;
use companion_overlay::gate::Panel;

#[test]
fn start_records_the_panel_the_grab_offset_and_the_position() {
    // overlay.js:162-168 — drag = { dx: clientX - rect.left, ... }; the panel
    // stays where it is until the first move.
    let mut drag = PanelDrag::new();
    assert!(drag.active().is_none(), "nothing is dragged before start");

    drag.start(Panel::Items, pos(100.0, 50.0), (130.0, 80.0));
    assert_eq!(drag.active(), Some(Panel::Items));
    assert_eq!(drag.pos(), Some(pos(100.0, 50.0)));
}

#[test]
fn the_panel_follows_the_pointer_minus_the_grab_offset() {
    // overlay.js:169-181 — pos = clamp(clientX - dx, clientY - dy). The grab
    // point inside the panel stays under the pointer.
    let mut drag = PanelDrag::new();
    drag.start(Panel::Items, pos(100.0, 50.0), (130.0, 80.0));

    assert_eq!(
        drag.move_to((250.0, 130.0), SIZE, VIEW),
        Some(pos(220.0, 100.0)),
        "the pointer moved 120/50, so the panel moves 120/50"
    );
    assert_eq!(drag.pos(), Some(pos(220.0, 100.0)));
}

#[test]
fn a_move_is_clamped_into_the_viewport() {
    // overlay.js:170-178 — the same clampPanelPos as the saved positions.
    let mut drag = PanelDrag::new();
    drag.start(Panel::Items, pos(100.0, 50.0), (130.0, 80.0));

    // Pointer far past the bottom right corner: the panel parks at the edge.
    assert_eq!(
        drag.move_to((4000.0, 4000.0), SIZE, VIEW),
        Some(pos(1760.0, 1020.0))
    );
    // And past the top left corner it parks at the origin.
    assert_eq!(
        drag.move_to((-500.0, -500.0), SIZE, VIEW),
        Some(pos(0.0, 0.0))
    );
}

#[test]
fn end_returns_the_final_position_and_resets_the_machine() {
    // overlay.js:182-193 — pointerup saves the position, and the next
    // pointerdown starts a new drag.
    let mut drag = PanelDrag::new();
    drag.start(Panel::Items, pos(100.0, 50.0), (130.0, 80.0));
    drag.move_to((250.0, 130.0), SIZE, VIEW);

    assert_eq!(
        drag.end(),
        Some((Panel::Items, pos(220.0, 100.0))),
        "the shell saves exactly this position"
    );
    assert!(drag.active().is_none());
    assert!(drag.pos().is_none());
    assert_eq!(drag.end(), None, "a second end without start does nothing");
}

#[test]
fn a_move_without_start_is_ignored() {
    // overlay.js:170 — `if (!drag) return`.
    let mut drag = PanelDrag::new();
    assert_eq!(drag.move_to((250.0, 130.0), SIZE, VIEW), None);
}

#[test]
fn a_scaled_drag_preserves_its_scale_and_unscaled_size() {
    // A panel drawn at 1.5x drops back with the same scale and its measured
    // (unscaled) size — moving it must not reset how big it is drawn.
    let mut drag = PanelDrag::new();
    drag.start_scaled(Panel::Items, pos(100.0, 50.0), (130.0, 80.0), 1.5, SIZE);
    assert_eq!(drag.scale(), Some(1.5));
    // The clamp runs on the scaled box the shell hands in (240x90 here).
    assert_eq!(
        drag.move_to((4000.0, 4000.0), (240.0, 90.0), VIEW),
        Some(pos(1680.0, 990.0))
    );
    assert_eq!(
        drag.end_scaled(),
        Some((Panel::Items, pos(1680.0, 990.0), 1.5, SIZE))
    );
    assert_eq!(drag.scale(), None);
}

#[test]
fn an_unscaled_start_drags_at_the_default_scale() {
    let mut drag = PanelDrag::new();
    drag.start(Panel::Wards, pos(10.0, 10.0), (20.0, 20.0));
    assert_eq!(drag.scale(), Some(1.0));
    assert_eq!(drag.end(), Some((Panel::Wards, pos(10.0, 10.0))));
}

#[test]
fn starting_a_second_drag_replaces_the_first() {
    // Each panel owns its drag variable in the JS; egui delivers one drag at
    // a time, and a pointerdown on another panel starts that panel's drag.
    let mut drag = PanelDrag::new();
    drag.start(Panel::Items, pos(100.0, 50.0), (130.0, 80.0));
    drag.start(Panel::Wards, pos(500.0, 400.0), (500.0, 400.0));
    assert_eq!(drag.active(), Some(Panel::Wards));
    assert_eq!(drag.pos(), Some(pos(500.0, 400.0)));
}

// The move-mode chrome the shell paints around a dragged panel. These cases
// are the egui counterparts of the JS assertions on `dataset.placeholder` and
// the `ov-move` button text.

use companion_overlay::app as shell;
use companion_overlay::theme::Theme;
use egui_kittest::{kittest::Queryable, Harness};
use std::sync::{Arc, Mutex};

/// The move-mode hint of one movable panel: a dashed frame and the panel
/// name, in the UI language (overlay.js:251-259, the placeholder with the
/// `⠿ <name>` text).
#[test]
fn move_mode_shows_the_panel_name_in_its_placeholder() {
    let theme = Theme::overlay();
    // The hint glyph (braille) rides on the app's JetBrains Mono install;
    // kittest's default fonts have no braille, so the test loads the same
    // files the shell does.
    let rect = egui::Rect::from_min_size(egui::pos2(40.0, 20.0), egui::vec2(160.0, 60.0));
    let mut harness = Harness::new_ui(|ui| {
        shell::paint_move_chrome(ui, rect, Panel::Jungler, &theme, "de");
    });
    harness.run();

    // The JS test matches only the title inside the placeholder text
    // (overlay-w3-integration.test.mjs:354), so the accessible label is the
    // panel name; the drag-handle dots are painted, not typed.
    let node = harness.get_by_label("Gegnerischer Jungler");
    assert!(
        node.rect().width() > 0.0,
        "the placeholder hint must have a visible rect"
    );
}

/// A shell that records the finish call, the way the JS test watches the
/// `set_overlay_move_mode` invoke, and the positions saved for it.
#[derive(Default)]
struct RecordingShell {
    finished: Mutex<bool>,
    saved: Mutex<Vec<(String, String)>>,
}

impl companion_overlay::app::Shell for RecordingShell {
    fn save_panel_pos(&self, mutation: companion_core::prefs::Mutation) {
        match &mutation.write {
            companion_core::prefs::WriteCommand::Set { key, value } => {
                self.saved
                    .lock()
                    .expect("recording mutex poisoned")
                    .push((key.clone(), value.clone()));
            }
            companion_core::prefs::WriteCommand::Remove { .. } => {}
        }
    }

    fn finish_move_mode(&self) {
        *self.finished.lock().expect("recording mutex poisoned") = true;
    }
}

/// The "Fertig" button of move mode carries the settings card's
/// "Save position" label (overlay-cards.js:779) and ends the mode
/// (`set_overlay_move_mode(false)`, ui/overlay.js:1127).
#[test]
fn the_finish_button_clicks_the_shell() {
    let shell = Arc::new(RecordingShell::default());
    let assert_shell = Arc::clone(&shell);
    // The unsize coercion happens on the moved value; the closure borrows
    // the trait object afterwards (it runs for several frames).
    let shell_dyn: Arc<dyn companion_overlay::app::Shell> = shell;
    let mut harness = Harness::new_ui(move |ui| {
        shell::paint_finish_button(ui, "en", Some(&shell_dyn));
    });
    harness.run();

    let button = harness.get_by_label("Save position");
    button.click();
    harness.run();

    assert!(
        *assert_shell
            .finished
            .lock()
            .expect("recording mutex poisoned"),
        "the click must end move mode through the shell"
    );
}

/// A panel standing on a placement paints — and hit-tests — at its scaled
/// size: the move-mode box of a 1.5x panel is 1.5 times the box of the same
/// panel unscaled, at the placement's shares.
#[test]
fn a_placed_panel_paints_at_its_scaled_size() {
    use companion_core::overlay::panels::PanelPlacement;
    use companion_ipc::events::EventName;
    use std::time::Duration;

    fn skills_box(scaled: bool) -> egui::Rect {
        let mut state = companion_overlay::store::OverlayState::new();
        state.apply_control_snapshot(&serde_json::json!({ "enabled": true, "revision": 1 }));
        let shared = Arc::new(Mutex::new(state.clone()));
        let mut app =
            companion_overlay::app::OverlayApp::new(state, true).with_shared(Arc::clone(&shared));
        if scaled {
            app = app.with_panel_placement(
                Panel::Skills,
                PanelPlacement {
                    u: 0.0,
                    v: 0.0,
                    scale: 1.5,
                    extra: Default::default(),
                },
            );
        }
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 720.0))
            .with_step_dt(0.05)
            .build_eframe(move |cc| {
                common::install_test_fonts(&cc.egui_ctx);
                app
            });
        shared.lock().expect("state").apply(
            &common::event(EventName::MoveMode, serde_json::json!({ "on": true })),
            Duration::ZERO,
        );
        harness.run_steps(3);
        harness
            .state()
            .panel_boxes()
            .iter()
            .find(|(panel, _)| *panel == Panel::Skills)
            .map(|(_, rect)| *rect)
            .expect("skills is shown in move mode")
    }

    let plain = skills_box(false);
    let scaled = skills_box(true);
    assert_eq!(
        scaled.min,
        egui::Pos2::ZERO,
        "share 0/0 is the top-left corner"
    );
    assert!(
        (f64::from(scaled.width()) / f64::from(plain.width()) - 1.5).abs() < 0.01,
        "width scales by the placement scale: {} vs {}",
        scaled.width(),
        plain.width()
    );
    assert!(
        (f64::from(scaled.height()) / f64::from(plain.height()) - 1.5).abs() < 0.01,
        "height scales by the placement scale: {} vs {}",
        scaled.height(),
        plain.height()
    );
}

// The pointer → shell wiring: real egui input processing drives the drag
// machine, and the recording shell (which used to be a stub) carries the
// mutation the release saves.

/// A release at a pointer position no move frame has seen must save that
/// final position, not the previous frame's. The reviewer's case is even
/// sharper: the move and the release land in the SAME egui frame, where
/// `DRAGGED` is gone but `interact_pointer_pos` still carries the release
/// position.
#[test]
fn a_release_frame_saves_the_final_pointer_position() {
    let mut rig = DragRig::new();
    rig.frame(vec![]);
    // Press inside the panel starts the drag; the grab offset is
    // (80 - 50, 80 - 50) = (30, 30).
    rig.frame(vec![press(80.0, 80.0)]);
    // The pointer moves to (200, 100) and releases at (260, 160) in the
    // SAME frame — one pointer event frame never sees the release pos, so
    // only the release response still carries it.
    rig.frame(vec![moved(200.0, 100.0), release(260.0, 160.0)]);

    // The release position is what gets saved: (260 - 30, 160 - 30).
    assert_eq!(
        rig.saves(),
        vec![(230.0, 130.0)],
        "the release position (not the previous frame's) is saved"
    );
    let saved = rig.saved.saved.lock().expect("recording mutex poisoned");
    assert_eq!(saved.len(), 1, "one release saves one position");
    assert_eq!(saved[0].0, "overlayPanelPos_v1");
}

/// The shell of the gesture cases: a store the frame writes the saved
/// position into, and a shell that records what leaves for the host.
struct DragRig {
    ctx: egui::Context,
    app: companion_overlay::app::OverlayApp,
    saved: Arc<RecordingShell>,
    time: f64,
    /// The panels of every frame, in DOM order.
    slots: Vec<(Panel, egui::Rect)>,
}

impl DragRig {
    fn new() -> Self {
        let shared = Arc::new(Mutex::new(companion_overlay::store::OverlayState::new()));
        let saved = Arc::new(RecordingShell::default());
        let shell: Arc<dyn companion_overlay::app::Shell> = saved.clone();
        let app = companion_overlay::app::OverlayApp::new(
            companion_overlay::store::OverlayState::new(),
            true,
        )
        .with_shared(shared)
        .with_shell(shell);
        Self {
            ctx: egui::Context::default(),
            app,
            saved,
            time: 0.0,
            slots: vec![(Panel::Items, PANEL)],
        }
    }

    fn input(&mut self, events: Vec<egui::Event>) -> egui::RawInput {
        self.time += 1.0;
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1920.0, 1080.0),
            )),
            events,
            time: Some(self.time),
            ..Default::default()
        }
    }

    /// One frame with `events`, in which the panels are wired.
    fn frame(&mut self, events: Vec<egui::Event>) {
        let input = self.input(events);
        let (app, slots) = (&mut self.app, &self.slots);
        let mut output = self
            .ctx
            .run_ui(input, |ui| app.wire_drag(ui, slots, (1920.0, 1080.0)));
        output.textures_delta.clear();
    }

    /// One frame with `events` in which move mode is over: nobody wires the
    /// panels.
    fn frame_without_drag(&mut self, events: Vec<egui::Event>) {
        let input = self.input(events);
        let mut output = self.ctx.run_ui(input, |_| {});
        output.textures_delta.clear();
    }

    /// The positions saved so far, in order, as `(x, y)` of the `panel` entry.
    fn saves(&self) -> Vec<(f64, f64)> {
        self.saved
            .saved
            .lock()
            .expect("recording mutex poisoned")
            .iter()
            .map(|(_, value)| {
                let map: serde_json::Value = serde_json::from_str(value).expect("saved map");
                (
                    map["panel"]["x"].as_f64().expect("x"),
                    map["panel"]["y"].as_f64().expect("y"),
                )
            })
            .collect()
    }
}

const PANEL: egui::Rect = egui::Rect {
    min: egui::pos2(50.0, 50.0),
    max: egui::pos2(210.0, 110.0),
};

fn press(x: f32, y: f32) -> egui::Event {
    button(x, y, true)
}

fn release(x: f32, y: f32) -> egui::Event {
    button(x, y, false)
}

fn button(x: f32, y: f32, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: egui::pos2(x, y),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    }
}

fn moved(x: f32, y: f32) -> egui::Event {
    egui::Event::PointerMoved(egui::pos2(x, y))
}

/// The browser starts the drag at `pointerdown`; egui decides a drag once per
/// frame at the last pointer position and drops the candidates when the
/// release is in the same batch, so a whole gesture in one batch used to
/// vanish. The panel belongs to whoever pressed on it.
#[test]
fn a_whole_gesture_in_one_batch_moves_the_panel_and_saves_it() {
    let mut rig = DragRig::new();
    rig.frame(vec![]);
    // Grab at (80, 80), 30 px inside the panel; drag far past the click
    // threshold and let go, all in one batch.
    rig.frame(vec![
        moved(80.0, 80.0),
        press(80.0, 80.0),
        moved(200.0, 100.0),
        release(260.0, 160.0),
    ]);
    assert_eq!(rig.saves(), vec![(230.0, 130.0)]);
}

#[test]
fn a_gesture_split_across_frames_drags_the_same() {
    let mut rig = DragRig::new();
    rig.frame(vec![moved(80.0, 80.0)]);
    rig.frame(vec![press(80.0, 80.0)]);
    rig.frame(vec![moved(200.0, 100.0)]);
    assert_eq!(
        rig.saves(),
        vec![],
        "nothing is saved while the button is down"
    );
    rig.frame(vec![release(200.0, 100.0)]);
    assert_eq!(rig.saves(), vec![(170.0, 70.0)]);
}

#[test]
fn a_press_and_move_in_one_batch_and_the_release_in_the_next() {
    let mut rig = DragRig::new();
    rig.frame(vec![press(80.0, 80.0), moved(300.0, 200.0)]);
    rig.frame(vec![release(300.0, 200.0)]);
    assert_eq!(rig.saves(), vec![(270.0, 170.0)]);
}

#[test]
fn two_gestures_in_one_batch_save_one_position_each() {
    let mut rig = DragRig::new();
    rig.frame(vec![
        press(80.0, 80.0),
        moved(100.0, 90.0),
        release(100.0, 90.0),
        press(100.0, 90.0),
        moved(160.0, 130.0),
        release(160.0, 130.0),
    ]);
    // The second press reads the panel's box where the first drop left it
    // (`getBoundingClientRect` at the press, overlay.js:164): the grab offset
    // is (100 - 70, 90 - 60), so the second drop is (160 - 30, 130 - 30).
    assert_eq!(rig.saves(), vec![(70.0, 60.0), (130.0, 100.0)]);
}

#[test]
fn a_second_press_outside_the_original_box_grabs_the_dropped_panel() {
    // The first gesture carries the panel far away; the second press lies on
    // it there, where nothing was before the batch began.
    let mut rig = DragRig::new();
    rig.frame(vec![
        press(80.0, 80.0),
        moved(300.0, 200.0),
        release(550.0, 430.0),
        press(550.0, 420.0),
        moved(580.0, 450.0),
        release(600.0, 470.0),
    ]);
    // Dropped at (520, 400); grabbed 30 right and 20 below its corner;
    // dropped again at (600 - 30, 470 - 20).
    assert_eq!(rig.saves(), vec![(520.0, 400.0), (570.0, 450.0)]);
}

#[test]
fn a_press_where_the_panel_stood_before_the_first_gesture_is_nobodys() {
    let mut rig = DragRig::new();
    rig.frame(vec![
        press(80.0, 80.0),
        release(550.0, 430.0),
        // The old place is empty now.
        press(80.0, 80.0),
        release(300.0, 300.0),
    ]);
    assert_eq!(rig.saves(), vec![(520.0, 400.0)]);
}

#[test]
fn the_press_decides_the_owner_not_where_the_pointer_ends() {
    let mut rig = DragRig::new();
    // Pressed beside the panel and dragged over it: nothing of the panel.
    rig.frame(vec![
        press(20.0, 20.0),
        moved(100.0, 80.0),
        release(100.0, 80.0),
    ]);
    assert_eq!(rig.saves(), vec![]);
    // Pressed on the panel and let go far away: the panel's.
    rig.frame(vec![
        press(80.0, 80.0),
        moved(900.0, 700.0),
        release(900.0, 700.0),
    ]);
    assert_eq!(rig.saves(), vec![(870.0, 670.0)]);
}

#[test]
fn a_press_belongs_to_the_panel_on_top() {
    let mut rig = DragRig::new();
    let above = egui::Rect::from_min_size(egui::pos2(100.0, 70.0), egui::vec2(160.0, 60.0));
    rig.slots = vec![(Panel::Items, PANEL), (Panel::Skills, above)];
    rig.frame(vec![
        press(120.0, 80.0),
        moved(130.0, 90.0),
        release(130.0, 90.0),
    ]);
    let saved = rig.saved.saved.lock().expect("recording mutex poisoned");
    assert_eq!(saved.len(), 1, "one press, one panel");
    let map: serde_json::Value = serde_json::from_str(&saved[0].1).expect("saved map");
    assert_eq!(map["skills"], serde_json::json!({ "x": 110.0, "y": 80.0 }));
    assert!(map.get("panel").is_none(), "the panel below is left alone");
}

#[test]
fn lost_focus_ends_the_drag_where_it_stands() {
    // `pointercancel` runs `endDrag` too.
    let mut rig = DragRig::new();
    rig.frame(vec![
        press(80.0, 80.0),
        moved(200.0, 100.0),
        egui::Event::WindowFocused(false),
        // What follows belongs to a new gesture, not to the cancelled drag.
        moved(500.0, 500.0),
        release(500.0, 500.0),
    ]);
    assert_eq!(rig.saves(), vec![(170.0, 70.0)]);
}

#[test]
fn a_pointer_that_leaves_the_window_keeps_its_drag() {
    // `setPointerCapture`: the drag goes on outside the window.
    let mut rig = DragRig::new();
    rig.frame(vec![press(80.0, 80.0), moved(200.0, 100.0)]);
    rig.frame(vec![egui::Event::PointerGone]);
    assert_eq!(rig.saves(), vec![], "leaving does not end it");
    rig.frame(vec![moved(300.0, 150.0), release(300.0, 150.0)]);
    assert_eq!(rig.saves(), vec![(270.0, 120.0)]);
}

#[test]
fn a_release_that_never_comes_ends_at_the_next_press() {
    let mut rig = DragRig::new();
    rig.frame(vec![press(80.0, 80.0), moved(200.0, 100.0)]);
    // The button went up outside everything we hear; the next press (on
    // nothing) is where the old drag ends, at the place it had reached.
    rig.frame(vec![press(900.0, 900.0)]);
    assert_eq!(rig.saves(), vec![(170.0, 70.0)]);
    rig.frame(vec![moved(1000.0, 1000.0), release(1000.0, 1000.0)]);
    assert_eq!(rig.saves().len(), 1, "the new press owned nothing");
}

#[test]
fn a_pass_without_the_panels_lets_the_press_go() {
    // Move mode ends between the press and the release: nothing sees the
    // rest of the gesture, and the drag is over at the next pass.
    let mut rig = DragRig::new();
    rig.frame(vec![press(80.0, 80.0), moved(200.0, 100.0)]);
    rig.frame_without_drag(vec![moved(600.0, 600.0)]);
    rig.frame(vec![moved(700.0, 700.0), release(700.0, 700.0)]);
    assert_eq!(
        rig.saves(),
        vec![(170.0, 70.0)],
        "saved where the last pass that saw the press left it"
    );
}
