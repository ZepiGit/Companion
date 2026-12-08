//! The shell side of the minimap layer and its calibration tool: which
//! gates open the three kinds of numbers, where the overlay window sits on
//! the desktop, and what a user action on the tool does to the store.
//!
//! The decisions are the gate's (`Panel::freshness` for the age of the
//! evidence, on the store's one monotonic clock and its wall clock) and
//! `companion_core`'s (`minimap_layer`, `minimap_tool`); this module only
//! combines them the way `renderObservedMinimapLayers` and the marker view
//! of ui/minimap-timers.js do.

use std::time::Duration;

pub use companion_core::overlay::minimap_layer::{LayerView, Origin};
pub use companion_core::overlay::minimap_tool::{Field, ToolView};

use companion_core::overlay::minimap_layer::{
    FrameGates, LayerInput, MinimapFrame, CALIBRATION_KEY,
};
use companion_core::overlay::minimap_tool::DURATION_KEY;

use crate::app::{gate_input_for, lang_of, Shell};
use crate::gate::{Panel, PanelGate};
use crate::store::OverlayState;

/// What the user did on the tool.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolAction {
    /// Typing into one of the four frame inputs.
    Field(Field, String),
    /// Typing into the duration input.
    Duration(String),
    /// A choice in the target select.
    Select(String),
    /// "Save frame".
    Save,
    /// "Set location".
    Anchor,
    /// "Start" for the selected camp.
    Start,
    /// "Clear manual timers".
    Clear,
    /// "Done": move mode ends.
    Finish,
    /// A target button on the frame.
    Target(String),
    /// A press on the frame, in CSS pixels of the window; `resize` on its
    /// handle.
    PointerDown {
        x: f64,
        y: f64,
        resize: bool,
    },
    PointerMove {
        x: f64,
        y: f64,
    },
    PointerUp,
}

/// The gates of the layer at `now`. None opens while the window is hidden.
pub(crate) struct Gates {
    /// The marker frame: master switch and `timers_v1`, the timers hold
    /// (move mode opens it) and its evidence, fresh strictly below the TTL;
    /// `visible: !document.hidden` (ui/minimap-timers.js:308).
    pub frame: FrameGates,
    /// The inhibitor layer: master, `inhibitors_v1`, the inhibitors hold and
    /// fresh live evidence.
    pub inhibitors_open: bool,
    /// The heal layer: master, the timers hold and fresh live and relic
    /// evidence. It has no storage switch: the capture opt-in is the
    /// backend's tracking status (ui/overlay.js:1081).
    pub heals_open: bool,
}

pub(crate) fn gates(state: &OverlayState, now: Duration) -> Gates {
    let gate = PanelGate::new();
    let minimap = gate_input_for(state, Panel::Minimap, now);
    let mut frame = FrameGates::of(
        state.overlays_allowed(),
        minimap.switch_on,
        state.moving(),
        gate.hold_visible(&minimap),
        gate.evidence_fresh(Panel::Minimap, &minimap),
    );
    frame.visible = !minimap.window_hidden;
    let mut inhibitors = gate_input_for(state, Panel::Inhibitors, now);
    // Move mode is judged by the layer itself (no observed numbers there).
    inhibitors.moving = false;
    let relics = gate_input_for(state, Panel::Relics, now);
    Gates {
        frame,
        inhibitors_open: gate.visible(Panel::Inhibitors, &inhibitors),
        // The hidden document is out of the observed layers' `base`
        // (ui/overlay.js:1073); the inhibitors' `visible` already says so.
        heals_open: relics.master_enabled
            && !relics.window_hidden
            && gate.hold_visible(&relics)
            && gate.evidence_fresh(Panel::Relics, &relics),
    }
}

/// The marker frame of this moment, without changing the controller.
pub(crate) fn peek_frame(state: &OverlayState, now: Duration) -> MinimapFrame {
    let calibrations = state.minimap_calibrations();
    state.minimap().peek(gates(state, now).frame, &calibrations)
}

/// The three layers of one frame.
pub fn layer_view(state: &OverlayState, now: Duration, origin: Option<Origin>) -> LayerView {
    let gates = gates(state, now);
    let calibrations = state.minimap_calibrations();
    let frame = state.minimap().peek(gates.frame, &calibrations);
    LayerView::build(&LayerInput {
        live: state.live().map(|live| live.value.raw.as_ref()),
        relic: state.relic_timers().map(|relic| relic.value.raw.as_ref()),
        calibrations: &calibrations,
        origin,
        moving: state.moving(),
        clock_backwards: state.live_clock_backwards(),
        frame: &frame,
        inhibitors_open: gates.inhibitors_open,
        heals_open: gates.heals_open,
        lang: lang_of(&state.language()),
    })
}

/// The calibration tool, open while move mode is on and the window is not
/// hidden (ui/minimap-timers.js:283).
pub fn tool_view(state: &OverlayState, origin: Option<Origin>) -> Option<ToolView> {
    (state.moving() && state.window_visible()).then(|| {
        state.minimap_tool().view(
            state.live().map(|live| live.value.raw.as_ref()),
            origin,
            lang_of(&state.language()),
        )
    })
}

/// The overlay window's client origin on the desktop and its scale, from
/// the viewport egui reports (points times pixels per point). `None` until
/// the platform has placed the window.
pub fn origin_of(ctx: &egui::Context) -> Option<Origin> {
    let scale = f64::from(ctx.pixels_per_point());
    let inner = ctx.input(|input| input.viewport().inner_rect)?;
    Some(Origin {
        // The window sits on whole physical pixels.
        x: (f64::from(inner.min.x) * scale).round(),
        y: (f64::from(inner.min.y) * scale).round(),
        scale,
    })
}

/// One user action on the tool, applied to the store at `now`. Writes go
/// through the pref store and the shell's write chain; an action the page
/// answers with a render publishes like an event does.
pub fn apply_tool_action(
    state: &mut OverlayState,
    action: ToolAction,
    now: Duration,
    origin: Option<Origin>,
    shell: &dyn Shell,
) {
    // The tool and its frame exist only in move mode.
    if !state.moving() {
        return;
    }
    let live = state.live().map(|live| live.value.raw.clone());
    let live = live.as_deref();
    let calibrations = state.minimap_calibrations();
    let fresh = || {
        let input = gate_input_for(state, Panel::Minimap, now);
        PanelGate::new().evidence_fresh(Panel::Minimap, &input)
    };
    let mut stored_frame = None;
    let mut stored_duration = None;
    let mut renders = false;
    match action {
        ToolAction::Field(field, text) => state.minimap_tool_mut().input_field(field, &text),
        ToolAction::Duration(text) => state.minimap_tool_mut().input_duration(&text, live),
        ToolAction::Select(id) => state.minimap_tool_mut().select(&id),
        ToolAction::Save => {
            stored_frame = state.minimap_tool_mut().save_button(live, &calibrations)
        }
        ToolAction::Anchor => state.minimap_tool_mut().anchor_mode(),
        ToolAction::Start => {
            let fresh = fresh();
            let (tool, controller) = state.minimap_parts_mut();
            stored_duration = tool.start_selected(live, controller, &calibrations, fresh);
        }
        ToolAction::Clear => {
            state.minimap_mut().clear_manual();
            renders = true;
        }
        ToolAction::Finish => shell.finish_move_mode(),
        ToolAction::Target(id) => {
            let fresh = fresh();
            let (tool, controller) = state.minimap_parts_mut();
            stored_duration = tool.click_target(&id, live, controller, &calibrations, fresh);
        }
        ToolAction::PointerDown { x, y, resize } => {
            stored_frame =
                state
                    .minimap_tool_mut()
                    .pointer_down(x, y, resize, live, origin, &calibrations);
        }
        ToolAction::PointerMove { x, y } => {
            state.minimap_tool_mut().pointer_move(x, y, live, origin);
        }
        ToolAction::PointerUp => state.minimap_tool_mut().pointer_up(),
    }
    for (key, value) in [
        (CALIBRATION_KEY, stored_frame),
        (DURATION_KEY, stored_duration),
    ] {
        let Some(value) = value else {
            continue;
        };
        renders = true;
        if let Some(mutation) = state.prefs_mut().set_item(key, &value) {
            shell.save_pref(mutation);
        }
    }
    if renders {
        crate::bridge_frame::after_event(state, now, shell);
    }
}
