//! Panel position and hold helpers from `ui/shared.js` (`clampPanelPos` :917,
//! `holdConfigFor` :928, `panelHoldVisible` :938, `distinctHoldKeys` :943).
//!
//! The stored JSON keeps its keys: `overlayPanelPos_v1` is an object of panel
//! id to `{x, y}`, `overlayHold_v1` is an object of panel id to `{mode, key}`.
//! A missing or broken hold entry falls back to hold-on-Tab, the default the
//! user asked for.

use super::{js_max, js_min};
use crate::js_value::js_round;
use serde::{Deserialize, Serialize};
#[cfg(any(test, feature = "test-support"))]
use serde_json::json;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// A panel position in CSS pixels, the shape stored under `overlayPanelPos_v1`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct PanelPos {
    pub x: f64,
    pub y: f64,
}

/// One panel's hold-to-show config, the shape stored under `overlayHold_v1`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HoldConfig {
    pub mode: String,
    pub key: String,
}

/// ui/shared.js `clampPanelPos`. `Math.max(0, view - panel)` never goes
/// negative, so a panel larger than the viewport lands at 0. The arithmetic
/// follows JS: a NaN coordinate stays NaN, because `Math.min(NaN, x)` is NaN.
pub fn clamp_panel_pos(
    x: f64,
    y: f64,
    panel_w: f64,
    panel_h: f64,
    view_w: f64,
    view_h: f64,
) -> PanelPos {
    let max_x = js_max(0.0, view_w - panel_w);
    let max_y = js_max(0.0, view_h - panel_h);
    PanelPos {
        x: js_max(0.0, js_min(x, max_x)),
        y: js_max(0.0, js_min(y, max_y)),
    }
}

/// ui/shared.js `holdConfigFor`. Only the exact mode `"always"` is kept, except
/// itemdiff is always key-held. A missing entry or empty key defaults to Tab.
pub fn hold_config_for(all: Option<&Map<String, Value>>, panel_id: &str) -> HoldConfig {
    let entry = all.and_then(|m| m.get(panel_id)).and_then(Value::as_object);
    let mode = match entry.and_then(|e| e.get("mode")).and_then(Value::as_str) {
        Some("always") if panel_id != "itemdiff" => "always",
        _ => "hold",
    };
    let key = entry
        .and_then(|e| e.get("key"))
        .and_then(Value::as_str)
        .filter(|k| !k.is_empty())
        .unwrap_or("Tab");
    HoldConfig {
        mode: mode.to_string(),
        key: key.to_string(),
    }
}

/// ui/shared.js `panelHoldVisible`. `"always"` ignores the held keys.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
fn panel_hold_visible(cfg: &HoldConfig, down_keys: &BTreeSet<String>) -> bool {
    cfg.mode == "always" || down_keys.contains(&cfg.key)
}

/// ui/shared.js `distinctHoldKeys`. Only panels in hold mode contribute, and a
/// key shared by several panels appears once. The order follows the panel id
/// list, which is what the JS insertion order of the Set produces.
pub fn distinct_hold_keys(all: Option<&Map<String, Value>>, panel_ids: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut keys = Vec::new();
    for id in panel_ids {
        let cfg = hold_config_for(all, id);
        if cfg.mode == "hold" && seen.insert(cfg.key.clone()) {
            keys.push(cfg.key);
        }
    }
    keys
}

/// Reads one saved position out of an `overlayPanelPos_v1` object. A missing
/// panel or a non-numeric coordinate is `None`, so the caller falls back to its
/// anchor or stack (ui/overlay.js:131).
pub fn read_panel_pos(saved: &Map<String, Value>, panel_id: &str) -> Option<PanelPos> {
    let entry = saved.get(panel_id)?.as_object()?;
    Some(PanelPos {
        x: entry.get("x")?.as_f64()?,
        y: entry.get("y")?.as_f64()?,
    })
}

/// The pure placement decision of ui/overlay.js `applyPanelPositions` for one
/// panel: a saved position wins, an anchor applies only when the panel was
/// never moved, and everything is clamped to the viewport. The eight arguments
/// are the inputs of that one decision; folding them into a struct would hide
/// which of them the caller computed.
#[allow(clippy::too_many_arguments)]
pub fn place_panel(
    saved: Option<PanelPos>,
    anchor: Option<(f64, f64)>,
    panel_w: f64,
    panel_h: f64,
    view_w: f64,
    view_h: f64,
    stack_x: f64,
    stack_y: f64,
) -> PanelPos {
    if let Some(pos) = saved {
        return clamp_panel_pos(pos.x, pos.y, panel_w, panel_h, view_w, view_h);
    }
    if let Some((fx, fy)) = anchor {
        return clamp_panel_pos(
            js_round(view_w * fx),
            js_round(view_h * fy),
            panel_w,
            panel_h,
            view_w,
            view_h,
        );
    }
    clamp_panel_pos(stack_x, stack_y, panel_w, panel_h, view_w, view_h)
}

/// The six panels the user may move freely, by their storage ids (the keys
/// inside `overlayPanelPos_v1` and `overlayHold_v1`), in the order the
/// overlay paints them: a later panel lies above an earlier one and takes a
/// press that lands on both. This is the one authoritative list the web
/// editor and the native shell both derive from — `itemdiff` is deliberately
/// absent, because its values are bound to the scoreboard geometry and must
/// never become a free panel (its hold row stays). New placements may only
/// name these ids; anything else is ignored, never drawn.
pub const MOVABLE_PANEL_IDS: [&str; 6] = [
    "panel",
    "skills",
    "wards",
    "timers",
    "jungler",
    "jungle-route",
];

/// One movable panel: its id and the HUD anchor fraction of the 1920x1080
/// reference it starts at before it was ever moved (`PANEL_ANCHOR`,
/// overlay.js:117-126). `None` means the panel takes the stack instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovablePanelDef {
    pub id: &'static str,
    pub anchor: Option<(f64, f64)>,
}

/// [`MOVABLE_PANEL_IDS`] with their default anchors, in the same order.
pub const MOVABLE_PANELS: [MovablePanelDef; 6] = [
    MovablePanelDef {
        id: "panel",
        anchor: Some((1054.0 / 1920.0, 766.0 / 1080.0)), // above the item slots
    },
    MovablePanelDef {
        id: "skills",
        anchor: Some((640.0 / 1920.0, 846.0 / 1080.0)), // above the skill bar
    },
    MovablePanelDef {
        id: "wards",
        anchor: Some((220.0 / 1920.0, 684.0 / 1080.0)), // next to the chat
    },
    MovablePanelDef {
        id: "timers",
        anchor: Some((40.0 / 1920.0, 240.0 / 1080.0)), // timeline, left edge
    },
    MovablePanelDef {
        id: "jungler",
        anchor: Some((0.37, 0.2)), // enemy jungler, top center
    },
    // No anchor: the jungle route takes the stack until it is moved.
    MovablePanelDef {
        id: "jungle-route",
        anchor: None,
    },
];

/// Whether `id` is one of the six movable panels. Unknown ids and the fixed
/// layers (above all `itemdiff`) are not movable.
pub fn is_movable_panel(id: &str) -> bool {
    MOVABLE_PANEL_IDS.contains(&id)
}

/// The default anchor fraction of a movable panel, `None` for the stacked
/// panel and for every id that is not movable.
pub fn movable_anchor(id: &str) -> Option<(f64, f64)> {
    MOVABLE_PANELS
        .iter()
        .find(|panel| panel.id == id)
        .and_then(|panel| panel.anchor)
}

/// The z-order of the movable panels, back to front: unknown ids are
/// dropped, duplicates keep their first (backmost) place, and every movable
/// panel the input missed is appended in [`MOVABLE_PANEL_IDS`] order, so the
/// result always names each movable panel exactly once.
pub fn sanitize_panel_order(ids: &[&str]) -> Vec<&'static str> {
    let mut order: Vec<&'static str> = Vec::with_capacity(MOVABLE_PANEL_IDS.len());
    for id in ids {
        if let Some(known) = MOVABLE_PANEL_IDS.iter().find(|known| **known == *id) {
            if !order.contains(known) {
                order.push(known);
            }
        }
    }
    for id in MOVABLE_PANEL_IDS {
        if !order.contains(&id) {
            order.push(id);
        }
    }
    order
}

/// The JS fallback panel size (overlay.js:136-137): a panel that was never
/// measured yet is placed and clamped with this size.
pub const DEFAULT_PANEL_SIZE: (f64, f64) = (160.0, 60.0);

/// The old stack geometry (overlay.js:97, 132-133): it starts at 62% of the
/// viewport width, 8px from the top, and steps by the panel height plus a
/// 4px gap.
pub const PANEL_STACK_START_FX: f64 = 0.62;
pub const PANEL_STACK_TOP: f64 = 8.0;
pub const PANEL_GAP: f64 = 4.0;

/// The running stack position for panels without an anchor. The JS keeps one
/// `stackY` per `applyPanelPositions` call; a caller keeps one per pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelStack {
    /// The x every stacked panel takes (overlay.js:132, `startX`).
    pub x: f64,
    /// The y the next stacked panel takes (overlay.js:133, `stackY`).
    pub y: f64,
}

impl PanelStack {
    /// The stack of one placement pass for a viewport width.
    pub fn new(view_w: f64) -> Self {
        Self {
            x: js_round(view_w * PANEL_STACK_START_FX),
            y: PANEL_STACK_TOP,
        }
    }

    /// overlay.js:147 — a panel that took a stack slot moves the next one
    /// down by its height plus the gap.
    pub fn advance(&mut self, panel_h: f64) {
        self.y += panel_h + PANEL_GAP;
    }
}

/// The legacy placement decision for one movable panel, at scale 1: a saved
/// legacy position wins, then the panel's anchor, then the stack — and the
/// stack advances only for a panel that actually took a stack slot. This is
/// the decision the overlay made before placements existed; a normalized
/// [`PanelPlacement`] replaces it wholesale (see [`resolve_panel_position`]),
/// never a reinterpretation of the legacy `{x, y}` shape.
pub fn place_movable_panel(
    id: &str,
    saved: Option<PanelPos>,
    size: (f64, f64),
    view: (f64, f64),
    stack: &mut PanelStack,
) -> PanelPos {
    let anchor = movable_anchor(id);
    let pos = place_panel(
        saved, anchor, size.0, size.1, view.0, view.1, stack.x, stack.y,
    );
    if saved.is_none() && anchor.is_none() {
        stack.advance(size.1);
    }
    pos
}

/// The smallest scale a movable panel may take.
pub const MIN_PANEL_SCALE: f64 = 0.75;
/// The largest scale a movable panel may take.
pub const MAX_PANEL_SCALE: f64 = 1.5;
/// Scales live on a 0.05 grid between the bounds.
pub const PANEL_SCALE_STEP: f64 = 0.05;
/// The scale of a panel without an explicit placement.
pub const DEFAULT_PANEL_SCALE: f64 = 1.0;

/// Brings a raw scale onto the grid: a non-finite value means "no scale"
/// (the default), a finite one snaps to the nearest 0.05 step and clamps
/// into [`MIN_PANEL_SCALE`]..=[`MAX_PANEL_SCALE`]. Editor, renderer and
/// drag all clamp through here, so a stored value can never leave the grid.
pub fn clamp_panel_scale(raw: f64) -> f64 {
    if !raw.is_finite() {
        return DEFAULT_PANEL_SCALE;
    }
    let steps = (raw / PANEL_SCALE_STEP).round();
    let snapped = steps / 20.0;
    snapped.clamp(MIN_PANEL_SCALE, MAX_PANEL_SCALE)
}

/// The size a panel occupies when its unscaled (measured) size is drawn at
/// `scale`.
pub fn scaled_panel_size(size: (f64, f64), scale: f64) -> (f64, f64) {
    (size.0 * scale, size.1 * scale)
}

/// A movable panel's normalized placement: `u`/`v` are the share of the
/// remaining free space the panel's top-left corner takes on its axis
/// (`0` flush with the start edge, `1` flush with the far edge), and `scale`
/// is its draw scale. Shares, not pixels, are stored so the layout survives
/// a viewport or resolution change: at any viewport the free space is
/// `max(0, viewport - panel * scale)` per axis and the position is
/// `share * free`.
///
/// This is the one placement type: the profile document's placements
/// (`overlay::profiles::Placement` is an alias for it) and the shell's
/// session placements are both this shape. Unknown fields a newer build
/// wrote inside a placement object ride along in `extra` (flattened on
/// the wire) and are written back unchanged, so a targeted edit by this
/// build never strips data it does not understand.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PanelPlacement {
    pub u: f64,
    pub v: f64,
    pub scale: f64,
    /// Unknown placement fields, preserved verbatim.
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl PanelPlacement {
    /// The unit placement at scale 1: the panel owns its whole free run.
    pub fn identity() -> PanelPlacement {
        PanelPlacement {
            u: 1.0,
            v: 1.0,
            scale: 1.0,
            extra: Map::new(),
        }
    }

    /// Strict validity of a placement as stored: both shares finite inside
    /// `0..=1` and the scale a finite 0.05 step inside the clamp bounds.
    /// Unlike [`PanelPlacement::new`] this never clamps — a stored value
    /// off the grid is defective, not silently repaired. The error is the
    /// human-readable reason.
    pub fn validate(&self) -> Result<(), String> {
        for (axis, value) in [("u", self.u), ("v", self.v)] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(format!("{axis}={value} outside 0..=1"));
            }
        }
        let steps = (self.scale / PANEL_SCALE_STEP).round();
        if !self.scale.is_finite()
            || !(MIN_PANEL_SCALE..=MAX_PANEL_SCALE).contains(&self.scale)
            || (self.scale - steps * PANEL_SCALE_STEP).abs() > 1e-9
        {
            return Err(format!(
                "scale={} not a {PANEL_SCALE_STEP} step in {MIN_PANEL_SCALE}..={MAX_PANEL_SCALE}",
                self.scale
            ));
        }
        Ok(())
    }

    /// A placement from raw shares and a raw scale. `None` when a share is
    /// non-finite or outside `0..=1`, or the scale is non-finite — an invalid
    /// stored number rejects the whole placement instead of being guessed
    /// at. A finite scale is clamped and snapped by [`clamp_panel_scale`].
    pub fn new(u: f64, v: f64, scale: f64) -> Option<Self> {
        if !u.is_finite() || !(0.0..=1.0).contains(&u) {
            return None;
        }
        if !v.is_finite() || !(0.0..=1.0).contains(&v) {
            return None;
        }
        if !scale.is_finite() {
            return None;
        }
        Some(Self {
            u,
            v,
            scale: clamp_panel_scale(scale),
            extra: Map::new(),
        })
    }

    /// The same placement with its scale brought onto the grid; the shares
    /// are already valid by construction.
    pub fn with_scale(self, scale: f64) -> Self {
        Self {
            scale: clamp_panel_scale(scale),
            ..self
        }
    }
}

/// The position of a placement for an unscaled panel `size` in a `view`:
/// per axis `anteil * max(0, view - size * scale)`, rounded like an anchor
/// position. A panel larger than the viewport (at its scale) lands at 0 on
/// that axis.
pub fn placement_position(
    placement: PanelPlacement,
    size: (f64, f64),
    view: (f64, f64),
) -> PanelPos {
    let (scaled_w, scaled_h) = scaled_panel_size(size, placement.scale);
    let free_x = (view.0 - scaled_w).max(0.0);
    let free_y = (view.1 - scaled_h).max(0.0);
    PanelPos {
        x: js_round(placement.u * free_x),
        y: js_round(placement.v * free_y),
    }
}

/// The inverse of [`placement_position`]: the placement of a panel standing
/// at `pos`. The position is clamped with the scaled size first, so an
/// off-screen drop parks at the edge share; where the panel fills the whole
/// axis there is no free space to divide by and the share is 0.
pub fn placement_from_position(
    pos: PanelPos,
    size: (f64, f64),
    view: (f64, f64),
    scale: f64,
) -> PanelPlacement {
    let scale = clamp_panel_scale(scale);
    let (scaled_w, scaled_h) = scaled_panel_size(size, scale);
    let clamped = clamp_panel_pos(pos.x, pos.y, scaled_w, scaled_h, view.0, view.1);
    let free_x = (view.0 - scaled_w).max(0.0);
    let free_y = (view.1 - scaled_h).max(0.0);
    PanelPlacement {
        u: if free_x > 0.0 {
            clamped.x / free_x
        } else {
            0.0
        },
        v: if free_y > 0.0 {
            clamped.y / free_y
        } else {
            0.0
        },
        scale,
        extra: Map::new(),
    }
}

/// The one position decision both surfaces share: a valid placement for a
/// movable panel wins and yields its scale; anything else (no placement, or
/// an id that may not move) falls back to the legacy decision at scale 1 —
/// saved legacy position, then anchor, then stack. The stack advances only
/// on the legacy stack slot, exactly as [`place_movable_panel`].
pub fn resolve_panel_position(
    id: &str,
    placement: Option<PanelPlacement>,
    saved: Option<PanelPos>,
    size: (f64, f64),
    view: (f64, f64),
    stack: &mut PanelStack,
) -> (PanelPos, f64) {
    resolve_panel_position_with_legacy(id, placement, saved, size, view, stack, false)
}

/// [`resolve_panel_position`] with the factory-default choice: when
/// `ignore_legacy` stands (the profile document's factory marker, see
/// `overlay::profiles::EffectiveLayout::factory`), a panel without a
/// placement goes straight to its anchor or the stack — the saved legacy
/// `overlayPanelPos_v1` coordinates are ignored, never deleted, so
/// leaving factory mode brings the hand-moved positions back. A placement
/// still wins over both.
#[allow(clippy::too_many_arguments)]
pub fn resolve_panel_position_with_legacy(
    id: &str,
    placement: Option<PanelPlacement>,
    saved: Option<PanelPos>,
    size: (f64, f64),
    view: (f64, f64),
    stack: &mut PanelStack,
    ignore_legacy: bool,
) -> (PanelPos, f64) {
    if is_movable_panel(id) {
        if let Some(placement) = placement {
            let scale = placement.scale;
            return (placement_position(placement, size, view), scale);
        }
    }
    (
        place_movable_panel(
            id,
            if ignore_legacy { None } else { saved },
            size,
            view,
            stack,
        ),
        DEFAULT_PANEL_SCALE,
    )
}

/// Golden dispatcher. `fn_name` is the recorded call: a `LolData` method, or
/// the arrow wrapper the hold-visibility cases use.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn dispatch(fn_name: &str, args: &Value) -> Value {
    let args = args.as_array().expect("args is an array");
    if fn_name.contains("clampPanelPos") {
        let n = |i: usize| args[i].as_f64().unwrap_or(f64::NAN);
        let pos = clamp_panel_pos(n(0), n(1), n(2), n(3), n(4), n(5));
        return finite_or_null(json!({"x": pos.x, "y": pos.y}));
    }
    if fn_name.contains("holdConfigFor") {
        let all = args[0].as_object();
        let id = args[1].as_str().unwrap_or("");
        return json!(hold_config_for(all, id));
    }
    if fn_name.contains("panelHoldVisible") {
        let mode = args[0].as_str().unwrap_or("").to_string();
        let key = args[1].as_str().unwrap_or("").to_string();
        let down = args[2]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        return json!(panel_hold_visible(&HoldConfig { mode, key }, &down));
    }
    if fn_name.contains("distinctHoldKeys") {
        let all = args[0].as_object();
        let ids: Vec<String> = args[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        return json!(distinct_hold_keys(all, &ids));
    }
    panic!("no panel port dispatches {fn_name}");
}

/// JSON has no NaN. The golden file records a NaN result as null, so a
/// non-finite number becomes null on the way out.
#[cfg(any(test, feature = "test-support"))]
fn finite_or_null(value: Value) -> Value {
    match value {
        Value::Number(n) if n.as_f64().is_some_and(|v| !v.is_finite()) => Value::Null,
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, finite_or_null(v)))
                .collect(),
        ),
        Value::Array(list) => Value::Array(list.into_iter().map(finite_or_null).collect()),
        other => other,
    }
}
