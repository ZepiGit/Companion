//! The shell side of the enemy jungler: when the card's two CSS animations
//! began, and how far they are.
//!
//! What the card and the layer show, and every timer and decision of the
//! fade, is `companion_core::overlay::jungler_page` (pinned to the running
//! page by `tests/golden/overlay_jungler_panel.json`); the store renders the
//! page at the moments the page does. The curves of the two animations are the
//! core's too, compared with what Chromium interpolates
//! (`tests/golden/overlay_theme.json`, `jungler`).
//!
//! The animations are the one moving part. In the page the glow of a danger
//! card and the pulse of a fresh strip are CSS animations of elements the
//! page builds at every render, so they begin again with every render; here
//! [`PulseClock`] keeps that start. `uiAnim_v1 = "0"` and the system's
//! reduced-motion preference leave the card standing still (the page itself
//! only follows reduced motion on this card), and switching animations back
//! on starts them from their first keyframe, like the route's ring.

use std::time::Duration;

use companion_core::overlay::jungler_page::{glow_opacity, strip_glow, Content, PanelNode};

use crate::panels::jungler::Pulse;

/// How often a frame is due while the card pulses: 30 Hz at most, like the
/// heat layer's fade. A danger card glows for as long as the jungler stays
/// missing, most of a game, and each frame repaints the whole overlay over the
/// running game. The glow is read from the clock at every frame, so each frame
/// shows the curve where it stands at that moment, whatever the frame rate.
pub const PULSE_FRAME: Duration = Duration::from_micros(33_334);

/// When the animations of the card began.
#[derive(Clone, Debug, Default)]
pub struct PulseClock {
    /// How often the page had rebuilt the card when the clock last looked.
    rebuilds: Option<u64>,
    started_ms: f64,
    /// Whether the animations were on at the frame before.
    animating: bool,
}

impl PulseClock {
    /// Looks at the card of this frame and at whether animations are on.
    pub fn observe(&mut self, node: &PanelNode, animates: bool, now_ms: f64) {
        let switched_on = animates && !self.animating;
        self.animating = animates;
        if self.rebuilds != Some(node.rebuilds) {
            // A new element: its animations begin where the page built it.
            self.rebuilds = Some(node.rebuilds);
            self.started_ms = node.built_at_ms;
        } else if switched_on {
            self.started_ms = now_ms;
        }
    }

    /// The moment the animations of the card's elements began.
    #[cfg(any(test, feature = "test-support"))]
    pub fn started_ms(&self) -> f64 {
        self.started_ms
    }

    /// How far the two animations are at `now_ms`.
    pub fn pulse(&self, content: &Content, animates: bool, now_ms: f64) -> Pulse {
        if !animates {
            return Pulse::STILL;
        }
        let elapsed = now_ms - self.started_ms;
        let (glow, strip) = (glow_opacity(elapsed) as f32, strip_glow(elapsed) as f32);
        Pulse {
            glow: if is_danger(content) { glow } else { 0.0 },
            strip: if has_fresh_strip(content) { strip } else { 0.0 },
        }
    }

    /// Whether something moves and a frame is due soon.
    pub fn moves(&self, content: &Content, animates: bool, now_ms: f64) -> bool {
        animates && content.animates_at(now_ms - self.started_ms)
    }
}

fn is_danger(content: &Content) -> bool {
    use companion_core::overlay::jungler_page::{Body, Level};
    matches!(&content.body, Body::Tracking(tracking) if tracking.card.level == Level::Danger)
}

fn has_fresh_strip(content: &Content) -> bool {
    use companion_core::overlay::jungler_page::Body;
    matches!(&content.body, Body::Tracking(tracking) if tracking.strip.as_ref().is_some_and(|strip| strip.fresh))
}
