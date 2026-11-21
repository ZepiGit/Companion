//! The main-window jungle status card (`#jungle-live-card`).
//!
//! The danger class is the one `jungle-pulse.spec.js` reads. The pulse itself
//! lives in CSS. `.no-anim` and reduced motion stop it there; this module only
//! decides whether the card is the danger card. Estimates, not positions.

use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::{anim_enabled, TabId};
use dioxus::prelude::*;
use serde_json::Value;

/// `mia >= 45` in `companion_core::overlay::jungler::derive_jungler_status`.
const MIA_DANGER_SECONDS: f64 = 45.0;

/// Whether the status card carries `ov-jungler--danger`.
///
/// The class is omitted when animation is off (`uiAnim_v1`) or the user asked
/// for reduced motion, so the glow the spec reads under `.no-anim` is absent.
pub fn danger_class(mia_seconds: f64, animation_on: bool, reduced_motion: bool) -> bool {
    mia_seconds >= MIA_DANGER_SECONDS && animation_on && !reduced_motion
}

/// `#jungle-live-card`. Hidden until a tracker snapshot names a danger card.
#[component]
pub fn JungleCardHost() -> Element {
    let state = use_context::<crate::state::AppState>();
    let live_tab = *state.active_tab.read() == TabId::Live;
    let mia = state.jungle.read().as_ref().map(mia_seconds).unwrap_or(0.0);
    let animation_on = anim_enabled(state.prefs().peek().get(PrefKeys::UI_ANIM_V1));
    let mut reduced_flag = use_signal(|| false);
    let asked = use_hook(|| std::cell::Cell::new(false));
    if !asked.get() {
        asked.set(true);
        use_effect(move || {
            spawn(async move {
                let reply = dioxus::document::eval(
                    r#"return window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches === true;"#,
                )
                .await;
                if let Ok(serde_json::Value::Bool(flag)) = reply {
                    reduced_flag.set(flag);
                }
            });
        });
    }
    let reduced = *reduced_flag.read();
    let danger = danger_class(mia, animation_on, reduced);
    let class = if danger {
        "ov-jungler ov-jungler--danger"
    } else {
        "ov-jungler"
    };
    rsx! {
        section {
            class: "card full-width",
            id: "jungle-live-card",
            "aria-labelledby": "jungle-live-title",
            hidden: !live_tab || mia <= 0.0,
            h2 { id: "jungle-live-title", "Enemy jungler" }
            div { id: "jungle-live-body",
                div { class, id: "jungle-live-status" }
            }
        }
    }
}

/// The pulse the main-window spec reads: opacity only, unless animation is off.
pub fn pulse_animates(animation_on: bool, reduced_motion: bool) -> bool {
    animation_on && !reduced_motion
}

/// A tracker snapshot the card may draw. Missing `miaDuration` is not danger.
pub fn mia_seconds(snapshot: &Value) -> f64 {
    snapshot
        .get("jungler")
        .and_then(|jungler| jungler.get("miaDuration"))
        .or_else(|| snapshot.get("miaDuration"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_window_card_shares_the_pulse_and_drops_it_when_animation_is_off() {
        assert!(danger_class(45.0, true, false));
        assert!(pulse_animates(true, false));
        assert!(!danger_class(45.0, false, false), ".no-anim");
        assert!(!pulse_animates(false, false));
        assert!(!danger_class(45.0, true, true), "reduced motion");
        assert!(!danger_class(44.0, true, false));
    }
}
