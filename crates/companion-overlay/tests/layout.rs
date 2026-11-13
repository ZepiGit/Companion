//! Oracle for `layout`: the start position of every movable panel, ported
//! from `ui/overlay.js` `applyPanelPositions` (:128-152).
//!
//! The decision per panel is the JS one: a saved `overlayPanelPos_v1` entry
//! wins and is clamped to the viewport, a panel that was never moved sits at
//! its HUD anchor (`PANEL_ANCHOR`, overlay.js:117-126), and a panel without
//! an anchor takes the old stack. All numbers are CSS px at 1920x1080 unless
//! the case says otherwise; the panel size is the JS fallback (160x60,
//! overlay.js:136-137) because the placeholder panels have no measured size
//! yet.

use companion_core::overlay::panels::PanelPos;
use companion_overlay::gate::Panel;
use companion_overlay::layout::{self, Stack};

/// The JS fallback panel size (overlay.js:136-137).
const SIZE: (f64, f64) = (160.0, 60.0);
const VIEW: (f64, f64) = (1920.0, 1080.0);

fn pos(x: f64, y: f64) -> PanelPos {
    PanelPos { x, y }
}

/// `applyPanelPositions` for one panel with no saved position: a fresh stack
/// is created the way the JS creates one per call.
fn start_of(panel: Panel) -> PanelPos {
    let mut stack = Stack::new(VIEW.0);
    layout::position(panel, None, SIZE, VIEW, &mut stack)
}

#[test]
fn anchored_panels_start_at_their_hud_anchor() {
    // The six anchors of ui/overlay.js:117-126, rounded and clamped at 1080p.
    let cases = [
        (Panel::Items, pos(1054.0, 766.0)),  // above the item slots
        (Panel::Skills, pos(640.0, 846.0)),  // above the skill bar
        (Panel::ItemDiff, pos(62.0, 168.0)), // below the scoreboard
        (Panel::Wards, pos(220.0, 684.0)),   // next to the chat
        (Panel::Timers, pos(40.0, 240.0)),   // timeline, left edge
        (Panel::Jungler, pos(710.0, 216.0)), // enemy jungler, top center
    ];
    for (panel, expected) in cases {
        assert_eq!(
            start_of(panel),
            expected,
            "{panel:?} must start at its HUD anchor"
        );
    }
}

#[test]
fn the_anchor_fractions_match_overlay_js() {
    // The fractions are the ported table; the rounding above hides a drifted
    // fraction only when it is far off. These pin the exact values.
    assert_eq!(
        layout::anchor_of(Panel::Timers),
        Some((40.0 / 1920.0, 240.0 / 1080.0))
    );
    assert_eq!(
        layout::anchor_of(Panel::ItemDiff),
        Some((62.0 / 1920.0, 168.0 / 1080.0))
    );
    assert_eq!(
        layout::anchor_of(Panel::Wards),
        Some((220.0 / 1920.0, 684.0 / 1080.0))
    );
    assert_eq!(
        layout::anchor_of(Panel::Skills),
        Some((640.0 / 1920.0, 846.0 / 1080.0))
    );
    assert_eq!(
        layout::anchor_of(Panel::Items),
        Some((1054.0 / 1920.0, 766.0 / 1080.0))
    );
    assert_eq!(layout::anchor_of(Panel::Jungler), Some((0.37, 0.2)));
    // Panels without an anchor take the stack, exactly like the JS `? a : stack`.
    assert_eq!(layout::anchor_of(Panel::JungleRoute), None);
    assert_eq!(layout::anchor_of(Panel::Inhibitors), None);
}

#[test]
fn a_saved_position_wins_over_the_anchor() {
    // overlay.js:140-141 — a saved entry is clamped and applied, never replaced
    // by the anchor. 300/200 is far from the timers anchor (40/240).
    let mut stack = Stack::new(VIEW.0);
    assert_eq!(
        layout::position(
            Panel::Timers,
            Some(pos(300.0, 200.0)),
            SIZE,
            VIEW,
            &mut stack
        ),
        pos(300.0, 200.0)
    );
}

#[test]
fn a_saved_position_is_clamped_on_all_four_edges() {
    // The monitor or resolution may have shrunk since the save
    // (overlay.js:109-112). Left and top clamp to 0, right and bottom to
    // view minus panel size.
    let mut stack = Stack::new(VIEW.0);
    let cases = [
        (pos(-50.0, -20.0), pos(0.0, 0.0), "off the top left"),
        (
            pos(1900.0, 100.0),
            pos(1760.0, 100.0),
            "past the right edge",
        ),
        (
            pos(100.0, 1050.0),
            pos(100.0, 1020.0),
            "past the bottom edge",
        ),
        (pos(2000.0, 2000.0), pos(1760.0, 1020.0), "past both edges"),
    ];
    for (saved, expected, what) in cases {
        assert_eq!(
            layout::position(Panel::Items, Some(saved), SIZE, VIEW, &mut stack),
            expected,
            "{what} must clamp back into the viewport"
        );
    }
}

#[test]
fn the_clamp_never_produces_a_negative_position_on_a_tiny_viewport() {
    // clampPanelPos keeps the panel on screen even when the panel is larger
    // than the viewport: max(0, view - panel) floors at 0.
    let mut stack = Stack::new(200.0);
    assert_eq!(
        layout::position(Panel::JungleRoute, None, SIZE, (200.0, 100.0), &mut stack),
        pos(40.0, 8.0)
    );
}

#[test]
fn an_unanchored_panel_takes_the_old_stack() {
    // overlay.js:132-133 — the stack starts at 62% width, 8px from the top.
    // JungleRoute has no anchor, so it is the one panel on the stack.
    assert_eq!(start_of(Panel::JungleRoute), pos(1190.0, 8.0));
}

#[test]
fn the_stack_advances_by_panel_height_plus_gap() {
    // overlay.js:147 — every stacked panel moves the next one down by its
    // height plus the old 4px gap (PANEL_GAP, overlay.js:97).
    let mut stack = Stack::new(VIEW.0);
    stack.advance(SIZE.1);
    assert_eq!(stack.y, 72.0);
}

#[test]
fn a_saved_position_does_not_advance_the_stack() {
    // overlay.js:147 — the stack only advances for panels that took a stack
    // slot, so a moved panel leaves the stack where it was.
    let mut stack = Stack::new(VIEW.0);
    layout::position(
        Panel::Items,
        Some(pos(300.0, 200.0)),
        SIZE,
        VIEW,
        &mut stack,
    );
    assert_eq!(stack.y, 8.0);
}

#[test]
fn an_anchored_panel_does_not_advance_the_stack() {
    let mut stack = Stack::new(VIEW.0);
    layout::position(Panel::Timers, None, SIZE, VIEW, &mut stack);
    assert_eq!(stack.y, 8.0);
}
