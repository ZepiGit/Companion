//! Panel start positions, ported from `ui/overlay.js` `applyPanelPositions`
//! (:128-152) and the `PANEL_ANCHOR` table (:117-126).
//!
//! Pure: one call is one panel's position decision of the JS loop. The saved
//! `overlayPanelPos_v1` entry wins, a panel that was never moved sits at its
//! HUD anchor as a fraction of the viewport, and a panel without an anchor
//! takes the old stack. The placement arithmetic itself lives in
//! `companion_core::overlay::panels` — the movable ids, their anchors, the
//! stack geometry and the normalized placements are core's, shared with the
//! web editor; this module only translates its [`Panel`]s to core ids.
//!
//! Sizes and positions are CSS px, the space the JS works in. In the egui
//! shell that is the logical point space of the window; the host's `Window`
//! messages carry physical pixels and stay in `window`.

use companion_core::overlay::panels::{
    place_movable_panel, resolve_panel_position, resolve_panel_position_with_legacy,
    PanelPlacement, PanelPos, PanelStack,
};

use crate::gate::Panel;

/// The running stack position for panels without an anchor, core's
/// [`PanelStack`] under the name the shell has always used.
pub type Stack = PanelStack;

/// The JS fallback panel size (overlay.js:136-137), core's
/// [`DEFAULT_PANEL_SIZE`](companion_core::overlay::panels::DEFAULT_PANEL_SIZE):
/// the placeholder panels have no measured size yet, so the shell uses the
/// same default.
pub use companion_core::overlay::panels::DEFAULT_PANEL_SIZE;

/// The `PANEL_ANCHOR` entry of a panel, as fractions of the 1920x1080
/// reference (overlay.js:117-126). `hold_id` is the JS table's key, and the
/// table itself is core's movable registry.
pub fn anchor_of(panel: Panel) -> Option<(f64, f64)> {
    companion_core::overlay::panels::movable_anchor(panel.hold_id())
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
    place_movable_panel(panel.hold_id(), saved, size, view, stack)
}

/// The shared decision with placements: a normalized placement for a movable
/// panel wins and carries its scale; otherwise the legacy decision at scale
/// 1 runs exactly as [`position`]. The returned scale is the one the shell
/// draws the panel at — the unscaled `size` stays the measured content size,
/// so the same numbers the editor previewed are the numbers painted here.
pub fn position_scaled(
    panel: Panel,
    placement: Option<PanelPlacement>,
    saved: Option<PanelPos>,
    size: (f64, f64),
    view: (f64, f64),
    stack: &mut Stack,
) -> (PanelPos, f64) {
    resolve_panel_position(panel.hold_id(), placement, saved, size, view, stack)
}

/// [`position_scaled`] with the factory choice: `ignore_legacy` (the
/// effective layout's factory marker) sends a panel without a placement
/// straight to its anchor or the stack, ignoring its saved legacy
/// coordinates without deleting them.
#[allow(clippy::too_many_arguments)]
pub fn position_scaled_with_legacy(
    panel: Panel,
    placement: Option<PanelPlacement>,
    saved: Option<PanelPos>,
    size: (f64, f64),
    view: (f64, f64),
    stack: &mut Stack,
    ignore_legacy: bool,
) -> (PanelPos, f64) {
    resolve_panel_position_with_legacy(
        panel.hold_id(),
        placement,
        saved,
        size,
        view,
        stack,
        ignore_legacy,
    )
}
