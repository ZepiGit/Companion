//! The pure draft state of the interactive overlay editor.
//!
//! The editor edits a copy: nothing here writes. A drag, a scale change or a
//! reorder only mutates this draft; the caller persists it (one document
//! write, through its own queue) when the user saves, and drops it whole on
//! cancel. Geometry enters as caller-measured values — the unscaled panel
//! size and the (simulated or real) viewport — so the same draft logic runs
//! over the settings preview and can be asserted without a window.

use super::panels::{
    clamp_panel_pos, is_movable_panel, placement_from_position, sanitize_panel_order,
    scaled_panel_size, PanelPlacement, PanelPos, DEFAULT_PANEL_SCALE, MOVABLE_PANEL_IDS,
};
use std::collections::BTreeMap;

/// One drag in progress: the panel, the grab offset between pointer and
/// panel origin, and the placement the panel had when the drag began (`None`
/// when it had none — cancel then removes the draft entry again instead of
/// restoring one).
#[derive(Clone, Debug, PartialEq)]
struct EditorDrag {
    id: &'static str,
    grab: (f64, f64),
    before: Option<PanelPlacement>,
}

/// The editor's working copy: per-panel placements, the z-order (back to
/// front) of the six movable panels, the selection and the drag in flight.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditorDraft {
    placements: BTreeMap<&'static str, PanelPlacement>,
    order: Vec<&'static str>,
    selected: Option<&'static str>,
    drag: Option<EditorDrag>,
}

impl EditorDraft {
    /// A draft that inherits everything: no explicit placements, the default
    /// z-order, nothing selected.
    pub fn new() -> Self {
        Self {
            placements: BTreeMap::new(),
            order: sanitize_panel_order(&[]),
            selected: None,
            drag: None,
        }
    }

    /// A draft seeded from stored placements and a stored order. Entries for
    /// ids that may not move are dropped (never drawn, never movable — above
    /// all `itemdiff`); the order goes through [`sanitize_panel_order`], so
    /// unknown or duplicated ids cannot corrupt the z-list and a missing
    /// movable panel rejoins at the front in default order. A stored
    /// placement whose scale is off-grid is clamped onto the grid.
    pub fn seeded(placements: BTreeMap<&'static str, PanelPlacement>, order: &[&str]) -> Self {
        let mut draft = Self::new();
        for (id, placement) in placements {
            if is_movable_panel(id) {
                let scale = placement.scale;
                draft.placements.insert(id, placement.with_scale(scale));
            }
        }
        draft.order = sanitize_panel_order(order);
        draft
    }

    /// The explicit placements, by panel id. A panel without an entry
    /// inherits (legacy position, anchor, then stack).
    pub fn placements(&self) -> &BTreeMap<&'static str, PanelPlacement> {
        &self.placements
    }

    /// The panel's explicit placement, if it has one.
    pub fn placement(&self, id: &str) -> Option<PanelPlacement> {
        self.placements.get(id).cloned()
    }

    /// The z-order, back to front: the last entry is drawn on top and takes
    /// a press that lands on several panels.
    pub fn order(&self) -> &[&'static str] {
        &self.order
    }

    /// The selected panel, if any.
    pub fn selected(&self) -> Option<&'static str> {
        self.selected
    }

    /// Whether the draft differs from a fresh inheriting draft in placements
    /// or order — the "unsaved changes" the editor reports before it lets a
    /// target switch or a close through quietly.
    pub fn is_dirty(&self) -> bool {
        !self.placements.is_empty() || self.order.as_slice() != sanitize_panel_order(&[]).as_slice()
    }

    /// Selects a movable panel. Anything else (unknown id, `itemdiff`, a
    /// fixed layer) is refused and leaves the selection unchanged.
    pub fn select(&mut self, id: &str) -> bool {
        let Some(id) = MOVABLE_PANEL_IDS.iter().find(|known| **known == id) else {
            return false;
        };
        self.selected = Some(id);
        true
    }

    /// Starts a drag on a movable panel standing at `pos` (the caller
    /// resolved it: placement, legacy position, anchor or stack) with the
    /// pointer at `pointer`. The placement the panel had is remembered so a
    /// cancel restores it exactly; the grab selects the panel. Returns
    /// `false` for a panel that may not move, without touching the draft.
    pub fn begin_drag(&mut self, id: &str, pos: PanelPos, pointer: (f64, f64)) -> bool {
        let Some(id) = MOVABLE_PANEL_IDS.iter().find(|known| **known == id) else {
            return false;
        };
        let before = self.placements.get(id).cloned();
        self.drag = Some(EditorDrag {
            id,
            grab: (pointer.0 - pos.x, pointer.1 - pos.y),
            before,
        });
        self.selected = Some(id);
        true
    }

    /// The placement the drag currently implies for its panel, if a drag is
    /// running. The pointer follows at the grab offset, clamped with the
    /// scaled size, then inverted to shares — the same arithmetic the native
    /// drop uses, so preview and game agree.
    pub fn drag_placement(
        &self,
        pointer: (f64, f64),
        size: (f64, f64),
        view: (f64, f64),
    ) -> Option<PanelPlacement> {
        let drag = self.drag.as_ref()?;
        let scale = self
            .placements
            .get(drag.id)
            .map_or(DEFAULT_PANEL_SCALE, |p| p.scale);
        let (scaled_w, scaled_h) = scaled_panel_size(size, scale);
        let pos = clamp_panel_pos(
            pointer.0 - drag.grab.0,
            pointer.1 - drag.grab.1,
            scaled_w,
            scaled_h,
            view.0,
            view.1,
        );
        Some(placement_from_position(pos, size, view, scale))
    }

    /// Ends the drag at `pointer`, committing the placement it implies.
    /// `None` when no drag is running. The caller persists the draft; this
    /// only lands the value in it.
    pub fn finish_drag(
        &mut self,
        pointer: (f64, f64),
        size: (f64, f64),
        view: (f64, f64),
    ) -> Option<PanelPlacement> {
        let placement = self.drag_placement(pointer, size, view)?;
        let id = self.drag.as_ref()?.id;
        self.placements.insert(id, placement.clone());
        self.drag = None;
        Some(placement)
    }

    /// Aborts the drag: the panel goes back to the placement it had when the
    /// grab began — or to inheriting again when it had none. Nothing the
    /// aborted drag implied reaches the draft.
    pub fn cancel_drag(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        match drag.before {
            Some(placement) => {
                self.placements.insert(drag.id, placement);
            }
            None => {
                self.placements.remove(drag.id);
            }
        }
    }

    /// Whether a drag is running.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The panel being dragged, if any.
    pub fn dragging(&self) -> Option<&'static str> {
        self.drag.as_ref().map(|drag| drag.id)
    }

    /// Puts a panel's scale on the grid, keeping its shares: the panel grows
    /// or shrinks around the same remaining-space fractions. A panel without
    /// an entry first gets one from where it stands (`pos`, resolved by the
    /// caller at its current `scale`), so scaling never teleports it. The
    /// size and viewport are the editor's measured ones.
    pub fn set_scale(
        &mut self,
        id: &str,
        scale: f64,
        pos: PanelPos,
        size: (f64, f64),
        view: (f64, f64),
        current_scale: f64,
    ) -> bool {
        let Some(id) = MOVABLE_PANEL_IDS.iter().find(|known| **known == id) else {
            return false;
        };
        let base = self
            .placements
            .get(id)
            .cloned()
            .unwrap_or_else(|| placement_from_position(pos, size, view, current_scale));
        self.placements.insert(id, base.with_scale(scale));
        true
    }

    /// Nudges a panel by a pixel delta (the arrow keys), resolved against
    /// where it stands (`pos`, caller-resolved at its current scale). The
    /// result is clamped into the viewport before it becomes shares, so a
    /// nudge past an edge parks at the edge instead of leaving the panel
    /// off-screen. A panel without an entry gets one from `pos` first.
    pub fn nudge(
        &mut self,
        id: &str,
        delta: (f64, f64),
        pos: PanelPos,
        size: (f64, f64),
        view: (f64, f64),
        scale: f64,
    ) -> bool {
        let Some(id) = MOVABLE_PANEL_IDS.iter().find(|known| **known == id) else {
            return false;
        };
        let (scaled_w, scaled_h) = scaled_panel_size(size, scale);
        let moved = clamp_panel_pos(
            pos.x + delta.0,
            pos.y + delta.1,
            scaled_w,
            scaled_h,
            view.0,
            view.1,
        );
        let placement = placement_from_position(moved, size, view, scale);
        self.placements.insert(id, placement);
        true
    }

    /// Moves a panel one step toward the front (drawn later, hit-tested
    /// first). At the front already, nothing changes and `false` returns.
    pub fn bring_forward(&mut self, id: &str) -> bool {
        self.step(id, 1)
    }

    /// Moves a panel one step toward the back. At the back already, nothing
    /// changes and `false` returns.
    pub fn send_backward(&mut self, id: &str) -> bool {
        self.step(id, -1)
    }

    fn step(&mut self, id: &str, delta: isize) -> bool {
        let Some(at) = self.order.iter().position(|known| *known == id) else {
            return false;
        };
        let to = at as isize + delta;
        if to < 0 || to as usize >= self.order.len() {
            return false;
        }
        self.order.swap(at, to as usize);
        true
    }

    /// Drops a panel's explicit placement: it inherits again (legacy
    /// position, anchor, stack). `false` when the panel had no entry or may
    /// not move.
    pub fn reset_panel(&mut self, id: &str) -> bool {
        if !is_movable_panel(id) {
            return false;
        }
        self.placements.remove(id).is_some()
    }

    /// Back to a fresh inheriting draft: no placements, default order, no
    /// selection, no drag. (Resetting one stored target to factory defaults
    /// is the persistence layer's document edit, not this draft's.)
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}
