//! The shell side of the static jungle route: which gates open it, and the
//! ring's animation.
//!
//! What shows is `companion_core::overlay::jungle_route` (pinned to the
//! running page by `tests/golden/overlay_jungle_route_panel.json`). The age of
//! the live evidence is the gate's (`Panel::freshness` on the store's one
//! monotonic clock and its wall clock); this module combines it with the
//! store's switches the way `renderJungleRoute` does.
//!
//! The ring is the one moving part. In the page it is a CSS animation of
//! ui/jungle-route.css (`jungle-route-ring 1s ease-out infinite`) that
//! starts when its element is built and is switched off by `html.no-anim`
//! (`uiAnim_v1 = "0"`) and by `prefers-reduced-motion`; here [`RingClock`]
//! keeps that start and [`ring_pose`] the keyframes.

use std::time::Duration;

use companion_core::overlay::jungle_route::{self, RouteView, ViewInput};
use companion_core::overlay::minimap_layer::Origin;
use companion_core::prefs::keys;

use crate::app::{gate_input_for, lang_of};
use crate::gate::{Panel, PanelGate};
use crate::store::OverlayState;

/// `animation: jungle-route-ring 1s`.
pub const RING_PERIOD: Duration = Duration::from_secs(1);

/// How often a frame is due while the ring moves: the compositor of the page
/// draws the animation at the display's refresh rate, 60 Hz.
pub const RING_FRAME: Duration = Duration::from_micros(16_667);

/// `@keyframes jungle-route-ring { to { opacity: 0.25 } }`.
const RING_END_OPACITY: f64 = 0.25;

/// The route of this moment: the list and the minimap path, or `None` while
/// both stay empty (`renderJungleRoute`, ui/overlay.js:1098).
pub fn view(state: &OverlayState, now: Duration, origin: Option<Origin>) -> Option<RouteView> {
    let mut input = gate_input_for(state, Panel::JungleRoute, now);
    // Move mode is the view's own condition: no route shows while it is on,
    // and the shell draws the panel's frame instead.
    input.moving = false;
    let visible = PanelGate::new().visible(Panel::JungleRoute, &input);
    let snapshot = state.jungle_route(now);
    let calibrations = state.minimap_calibrations();
    jungle_route::view(&ViewInput {
        snapshot: &snapshot,
        live: state.live().map(|live| live.value.raw.as_ref()),
        calibrations: &calibrations,
        origin,
        visible,
        moving: state.moving(),
        clock_backwards: state.live_clock_backwards(),
        lang: lang_of(&state.language()),
    })
}

/// Whether the ring moves: `html.no-anim` (`uiAnim_v1` is `"0"`) and the
/// system's reduced-motion preference both switch the animation off
/// (ui/jungle-route.css).
pub fn ring_animates(state: &OverlayState, reduced_motion: bool) -> bool {
    state.prefs().get(keys::UI_ANIM_V1) != Some("0") && !reduced_motion
}

/// When the animation of the ring began. The page builds the ring's element
/// when the route's content changes (or the path shows again after it was
/// gone) and keeps it while the content stays the same, so a one-second
/// live tick does not restart the animation. Switching the animation back on
/// (`html.no-anim` removed, reduced motion off) drops `animation: none` from
/// the element that stays, and a new animation begins at its first keyframe.
#[derive(Clone, Debug, Default)]
pub struct RingClock {
    built: Option<RouteView>,
    started: Duration,
    /// Whether the animation was on at the frame before.
    animating: bool,
}

impl RingClock {
    /// Looks at the route of this frame and at whether the animation is on;
    /// returns whether the ring is a new element since the frame before.
    pub fn observe(&mut self, view: Option<&RouteView>, animates: bool, now: Duration) -> bool {
        let switched_on = animates && !self.animating;
        self.animating = animates;
        match view.filter(|view| view.points.is_some()) {
            None => {
                self.built = None;
                false
            }
            Some(view) if self.built.as_ref() == Some(view) => {
                if switched_on {
                    self.started = now;
                }
                false
            }
            Some(view) => {
                self.built = Some(view.clone());
                self.started = now;
                true
            }
        }
    }

    /// How far into its period the animation is, in `[0, 1)`.
    pub fn phase(&self, now: Duration) -> f64 {
        let elapsed = now.saturating_sub(self.started);
        (elapsed.as_secs_f64() / RING_PERIOD.as_secs_f64()).fract()
    }

    /// The ring at `now`: where the animation is, or the still ring when it
    /// does not move.
    pub fn pose(&self, now: Duration, scale0: f64, animates: bool) -> RingPose {
        if animates {
            ring_pose(self.phase(now), scale0)
        } else {
            RingPose::STILL
        }
    }
}

/// The ring at one moment: its scale against the full box and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingPose {
    pub scale: f64,
    pub opacity: f64,
}

impl RingPose {
    /// The ring without an animation: the full box, opaque.
    pub const STILL: Self = Self {
        scale: 1.0,
        opacity: 1.0,
    };
}

/// The keyframes at `phase` of the period: from `scale(scale0)` at full
/// opacity to `scale(1)` at a quarter, eased by `ease-out`.
pub fn ring_pose(phase: f64, scale0: f64) -> RingPose {
    let progress = ease_out(phase.clamp(0.0, 1.0));
    RingPose {
        scale: scale0 + (1.0 - scale0) * progress,
        opacity: 1.0 + (RING_END_OPACITY - 1.0) * progress,
    }
}

/// `ease-out` is `cubic-bezier(0, 0, 0.58, 1)`: the curve's y for the point
/// where its x is `x`.
fn ease_out(x: f64) -> f64 {
    const X2: f64 = 0.58;
    let curve_x = |t: f64| 3.0 * (1.0 - t) * t * t * X2 + t * t * t;
    let curve_y = |t: f64| 3.0 * (1.0 - t) * t * t + t * t * t;
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for _ in 0..60 {
        let mid = (low + high) / 2.0;
        if curve_x(mid) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve_y((low + high) / 2.0)
}
