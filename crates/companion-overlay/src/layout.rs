//! Panel start positions, ported from `ui/overlay.js` `applyPanelPositions`
//! (:128-152) and the `PANEL_ANCHOR` table (:117-126).
//!
//! Pure: one call is one panel's position decision of the JS loop. The saved
//! `overlayPanelPos_v1` entry wins, a panel that was never moved sits at its
//! HUD anchor as a fraction of the viewport, and a panel without an anchor
//! takes the old stack. Everything goes through
//! `companion_core::overlay::panels::clamp_panel_pos`, so a panel never ends
//! up off-screen after a monitor or resolution change.
//!
//! Sizes and positions are CSS px, the space the JS works in. In the egui
//! shell that is the logical point space of the window; the host's `Window`
//! messages carry physical pixels and stay in `window`.

use companion_core::overlay::panels::{place_panel, PanelPos};

use crate::gate::Panel;

/// The JS fallback panel size (overlay.js:136-137): the placeholder panels
/// have no measured size yet, so the shell uses the same default.
pub const DEFAULT_PANEL_SIZE: (f64, f64) = (160.0, 60.0);

/// Old stack geometry (overlay.js:97, 132-133): start at 62% of the viewport
/// width, 8px from the top, with the 4px gap of the old vertical stack.
pub const STACK_START_FX: f64 = 0.62;
pub const STACK_TOP: f64 = 8.0;
pub const PANEL_GAP: f64 = 4.0;

/// The running stack position for panels without an anchor. The JS keeps one
/// `stackY` per `applyPanelPositions` call; the shell keeps one per frame.
#[derive(Clone, Copy, Debug)]
pub struct Stack {
    /// The x every stacked panel takes (overlay.js:132, `startX`).
    pub x: f64,
    /// The y the next stacked panel takes (overlay.js:133, `stackY`).
    pub y: f64,
}

impl Stack {
    /// The stack of one `applyPanelPositions` call for a viewport width.
    pub fn new(view_w: f64) -> Self {
        Self {
            x: js_round(view_w * STACK_START_FX),
            y: STACK_TOP,
        }
    }

    /// overlay.js:147 — a panel that took a stack slot moves the next one
    /// down by its height plus the gap.
    pub fn advance(&mut self, panel_h: f64) {
        self.y += panel_h + PANEL_GAP;
    }
}

/// The `PANEL_ANCHOR` entry of a panel, as fractions of the 1920x1080
/// reference (overlay.js:117-126). `hold_id` is the JS table's key.
pub fn anchor_of(panel: Panel) -> Option<(f64, f64)> {
    match panel.hold_id() {
        "timers" => Some((40.0 / 1920.0, 240.0 / 1080.0)), // Timeline, left edge
        "itemdiff" => Some((62.0 / 1920.0, 168.0 / 1080.0)), // Below the scoreboard
        "wards" => Some((220.0 / 1920.0, 684.0 / 1080.0)), // Next to the chat
        "skills" => Some((640.0 / 1920.0, 846.0 / 1080.0)), // Above the skill bar
        "panel" => Some((1054.0 / 1920.0, 766.0 / 1080.0)), // Above the item slots
        "jungler" => Some((0.37, 0.2)),                    // Enemy jungler, top center
        _ => None,
    }
}

/// One decision of `applyPanelPositions` (overlay.js:134-151): saved wins,
/// then the anchor, then the stack. The stack only advances when a panel
/// actually took a stack slot (no saved position, no anchor).
///
/// `size` is the panel size in CSS px; the shell passes
/// [`DEFAULT_PANEL_SIZE`] until the panel tickets measure real sizes.
pub fn position(
    panel: Panel,
    saved: Option<PanelPos>,
    size: (f64, f64),
    view: (f64, f64),
    stack: &mut Stack,
) -> PanelPos {
    let anchor = anchor_of(panel);
    let pos = place_panel(
        saved, anchor, size.0, size.1, view.0, view.1, stack.x, stack.y,
    );
    // overlay.js:147 — the stack advances only for its own slots. A saved or
    // anchored panel leaves the next stacked panel where it is.
    if saved.is_none() && anchor.is_none() {
        stack.advance(size.1);
    }
    pos
}

/// JS `Math.round`: half towards positive infinity, and NaN stays NaN. The
/// stack start uses the same rounding as the anchors.
fn js_round(value: f64) -> f64 {
    if value.is_nan() {
        return f64::NAN;
    }
    (value + 0.5).floor()
}
