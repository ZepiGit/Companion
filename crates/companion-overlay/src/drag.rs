//! The panel drag state machine, ported from the pointer handlers of
//! `ui/overlay.js` (:159-193).
//!
//! Pure: the shell feeds the egui pointer events in, the machine answers with
//! clamped positions. Writing `overlayPanelPos_v1` at the end is the shell's
//! job (`AppStorage.setItem`, overlay.js:185-189).

use companion_core::overlay::panels::{clamp_panel_pos, PanelPos};

use crate::gate::Panel;

/// One drag: the grabbed panel, the grab offset between pointer and panel
/// origin (JS `drag.dx`/`drag.dy`), and the panel's current position.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Active {
    panel: Panel,
    grab: (f64, f64),
    pos: PanelPos,
}

/// Whether a panel is currently being dragged, and where it stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelDrag {
    active: Option<Active>,
}

impl PanelDrag {
    pub fn new() -> Self {
        Self::default()
    }

    /// `pointerdown` (overlay.js:162-168). Starts a drag for `panel` from its
    /// current position; the grab offset keeps the panel anchored under the
    /// pointer. A new start replaces an active drag, matching the JS where
    /// every panel owns its own `drag` variable.
    ///
    /// Returns whether a drag is active afterwards.
    pub fn start(&mut self, panel: Panel, panel_pos: PanelPos, pointer: (f64, f64)) -> bool {
        self.active = Some(Active {
            panel,
            grab: (pointer.0 - panel_pos.x, pointer.1 - panel_pos.y),
            pos: panel_pos,
        });
        self.active.is_some()
    }

    /// The dragged panel, if any.
    pub fn active(&self) -> Option<Panel> {
        self.active.as_ref().map(|active| active.panel)
    }

    /// The current position of the dragged panel, if any.
    pub fn pos(&self) -> Option<PanelPos> {
        self.active.as_ref().map(|active| active.pos)
    }

    /// `pointermove` (overlay.js:169-181): the panel follows the pointer at
    /// the grab offset, clamped to the viewport with the shared
    /// `clampPanelPos`. `None` while nothing is dragged.
    pub fn move_to(
        &mut self,
        pointer: (f64, f64),
        size: (f64, f64),
        view: (f64, f64),
    ) -> Option<PanelPos> {
        let active = self.active.as_mut()?;
        let pos = clamp_panel_pos(
            pointer.0 - active.grab.0,
            pointer.1 - active.grab.1,
            size.0,
            size.1,
            view.0,
            view.1,
        );
        active.pos = pos;
        Some(pos)
    }

    /// `pointerup`/`pointercancel` (overlay.js:182-193): ends the drag and
    /// hands the panel plus its final position to the shell, which saves it
    /// under `overlayPanelPos_v1`. A second end without a start is `None`.
    pub fn end(&mut self) -> Option<(Panel, PanelPos)> {
        let active = self.active.take()?;
        Some((active.panel, active.pos))
    }
}
