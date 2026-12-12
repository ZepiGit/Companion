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

use companion_core::js_round;
use companion_core::overlay::panels::{place_panel, PanelPos};

use crate::gate::Panel;

/// The JS fallback panel size (overlay.js:136-137): the placeholder panels
/// have no measured size yet, so the shell uses the same default.
pub(crate) const DEFAULT_PANEL_SIZE: (f64, f64) = (160.0, 60.0);

/// Old stack geometry (overlay.js:132-133): start at 62% of the viewport
/// width, 8px from the top. The JS moves each further stacked panel down by
/// its height plus a 4px gap (overlay.js:97, 147); of the movable panels only
/// the jungle route has no anchor, so it is the one panel on the stack and
/// always takes its first slot.
const STACK_START_FX: f64 = 0.62;
const STACK_TOP: f64 = 8.0;

/// The `PANEL_ANCHOR` entry of a panel, as fractions of the 1920x1080
/// reference (overlay.js:117-126). `hold_id` is the JS table's key.
pub fn anchor_of(panel: Panel) -> Option<(f64, f64)> {
    match panel.hold_id() {
        "timers" => Some((40.0 / 1920.0, 240.0 / 1080.0)), // Timeline, left edge
        "wards" => Some((220.0 / 1920.0, 684.0 / 1080.0)), // Next to the chat
        "skills" => Some((640.0 / 1920.0, 846.0 / 1080.0)), // Above the skill bar
        "panel" => Some((1054.0 / 1920.0, 766.0 / 1080.0)), // Above the item slots
        "jungler" => Some((0.37, 0.2)),                    // Enemy jungler, top center
        _ => None,
    }
}

/// One decision of `applyPanelPositions` (overlay.js:134-151): saved wins,
/// then the anchor, then the first slot of the old stack.
///
/// `size` is the panel size in CSS px; the shell passes
/// [`DEFAULT_PANEL_SIZE`] until the panel tickets measure real sizes.
pub fn position(
    panel: Panel,
    saved: Option<PanelPos>,
    size: (f64, f64),
    view: (f64, f64),
) -> PanelPos {
    let stack_x = js_round(view.0 * STACK_START_FX);
    place_panel(
        saved,
        anchor_of(panel),
        size.0,
        size.1,
        view.0,
        view.1,
        stack_x,
        STACK_TOP,
    )
}
