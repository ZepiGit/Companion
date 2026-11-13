//! Oracle for `drag`: the panel drag state machine, ported from the pointer
//! handlers of `ui/overlay.js` (:159-193).
//!
//! The machine is pure. The shell feeds it the egui pointer events; the case
//! numbers are the JS sequence `pointerdown` → `pointermove`… → `pointerup`.

use companion_core::overlay::panels::PanelPos;
use companion_overlay::drag::PanelDrag;
use companion_overlay::gate::Panel;

/// The JS fallback panel size (overlay.js:174-175).
const SIZE: (f64, f64) = (160.0, 60.0);
const VIEW: (f64, f64) = (1920.0, 1080.0);

fn pos(x: f64, y: f64) -> PanelPos {
    PanelPos { x, y }
}

#[test]
fn start_records_the_panel_the_grab_offset_and_the_position() {
    // overlay.js:162-168 — drag = { dx: clientX - rect.left, ... }; the panel
    // stays where it is until the first move.
    let mut drag = PanelDrag::new();
    assert!(drag.active().is_none(), "nothing is dragged before start");

    assert!(
        drag.start(Panel::Items, pos(100.0, 50.0), (130.0, 80.0)),
        "a drag on an idle machine starts"
    );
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
fn starting_a_second_drag_replaces_the_first() {
    // Each panel owns its drag variable in the JS; egui delivers one drag at
    // a time, and a pointerdown on another panel starts that panel's drag.
    let mut drag = PanelDrag::new();
    drag.start(Panel::Items, pos(100.0, 50.0), (130.0, 80.0));
    assert!(
        drag.start(Panel::Wards, pos(500.0, 400.0), (500.0, 400.0)),
        "the new drag wins"
    );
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
    let theme = Theme::terminal();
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
/// `set_overlay_move_mode` invoke.
#[derive(Default)]
struct RecordingShell {
    finished: Mutex<bool>,
}

impl companion_overlay::app::Shell for RecordingShell {
    fn save_panel_pos(&self, _mutation: companion_core::prefs::Mutation) {}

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

// The pointer → shell wiring: real egui input processing drives the drag
// machine, and the recording shell (which used to be a stub) carries the
// mutation the release saves.

/// The recording shell, now real: `save_panel_pos` keeps the stored map's
/// JSON so the test can read the saved position back.
#[derive(Default)]
struct RecordingPositionShell {
    saved: Mutex<Vec<(String, String)>>,
}

impl companion_overlay::app::Shell for RecordingPositionShell {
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

    fn finish_move_mode(&self) {}
}

/// A release at a pointer position no move frame has seen must save that
/// final position, not the previous frame's. The reviewer's case is even
/// sharper: the move and the release land in the SAME egui frame, where
/// `DRAGGED` is gone but `interact_pointer_pos` still carries the release
/// position.
#[test]
fn a_release_frame_saves_the_final_pointer_position() {
    let rect = egui::Rect::from_min_size(egui::pos2(50.0, 50.0), egui::vec2(160.0, 60.0));
    let view = (1920.0, 1080.0);
    let shared = Arc::new(Mutex::new(companion_overlay::store::OverlayState::new()));
    let recording = Arc::new(RecordingPositionShell::default());
    let recording_assert = Arc::clone(&recording);
    // The unsize coercion happens on the moved value.
    let shell: Arc<dyn companion_overlay::app::Shell> = recording;
    let mut app = companion_overlay::app::OverlayApp::new(
        companion_overlay::store::OverlayState::new(),
        true,
    )
    .with_shared(shared)
    .with_shell(shell);

    let ctx = egui::Context::default();
    let input_of = |events: Vec<egui::Event>, time: f64| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1920.0, 1080.0),
        )),
        events,
        time: Some(time),
        ..Default::default()
    };

    // Warmup: egui hit-tests against the widget rects of the PREVIOUS pass,
    // so the panel must have been interacted with once before the press.
    let mut output = ctx.run_ui(input_of(vec![], 0.0), |ui| {
        app.wire_drag(ui, rect, Panel::Items, view)
    });
    // A headless run never paints, so the texture updates are dropped.
    output.textures_delta.clear();

    // Press inside the panel starts the drag; the grab offset is
    // (80 - 50, 80 - 50) = (30, 30).
    let pressed = input_of(
        vec![egui::Event::PointerButton {
            pos: egui::pos2(80.0, 80.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        }],
        1.0,
    );
    let mut output = ctx.run_ui(pressed, |ui| app.wire_drag(ui, rect, Panel::Items, view));
    output.textures_delta.clear();

    // The pointer moves to (200, 100) and releases at (260, 160) in the
    // SAME frame — one pointer event frame never sees the release pos, so
    // only the release response still carries it.
    let moved_and_released = input_of(
        vec![
            egui::Event::PointerMoved(egui::pos2(200.0, 100.0)),
            egui::Event::PointerButton {
                pos: egui::pos2(260.0, 160.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            },
        ],
        2.0,
    );
    let mut output = ctx.run_ui(moved_and_released, |ui| {
        app.wire_drag(ui, rect, Panel::Items, view)
    });
    output.textures_delta.clear();

    // The release position is what gets saved: (260 - 30, 160 - 30).
    let saved = recording_assert
        .saved
        .lock()
        .expect("recording mutex poisoned");
    assert_eq!(saved.len(), 1, "one release saves one position");
    assert_eq!(saved[0].0, "overlayPanelPos_v1");
    let map: serde_json::Value =
        serde_json::from_str(&saved[0].1).expect("the saved map is valid JSON");
    assert_eq!(
        map["panel"],
        serde_json::json!({ "x": 230.0, "y": 130.0 }),
        "the release position (not the previous frame's) is saved"
    );
}
