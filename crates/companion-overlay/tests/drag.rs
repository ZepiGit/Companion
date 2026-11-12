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
