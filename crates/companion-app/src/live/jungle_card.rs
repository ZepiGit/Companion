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

/// Whether the status is the danger status. Animation and reduced motion do
/// not change it; they only stop the pulse (`pulse_animates`).
pub fn danger_class(mia_seconds: f64) -> bool {
    mia_seconds >= MIA_DANGER_SECONDS
}

/// `#jungle-live-card`. Hidden until a tracker snapshot names a danger card.
#[component]
pub fn JungleCardHost() -> Element {
    let state = use_context::<crate::state::AppState>();
    let live_tab = *state.active_tab.read() == TabId::Live;
    let snapshot = state.jungle.read().clone();
    let status = snapshot.as_ref().map(card_status);
    let mia = snapshot.as_ref().map(mia_seconds).unwrap_or(0.0);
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
    let danger = danger_class(mia);
    let pulse = pulse_animates(animation_on, reduced);
    let class = match (danger, pulse) {
        (true, true) => "ov-jungler ov-jungler--danger ov-jungler--pulse",
        (true, false) => "ov-jungler ov-jungler--danger",
        _ => "ov-jungler",
    };
    let kind = status
        .as_ref()
        .and_then(|value| value.get("kind"))
        .and_then(Value::as_str)
        .unwrap_or("none");
    let hidden = !live_tab || kind == "none" || kind == "unseen";
    rsx! {
        section {
            class: "card full-width",
            id: "jungle-live-card",
            "aria-labelledby": "jungle-live-title",
            hidden,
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

/// The status the card paints. A snapshot that already carries a jungler
/// object uses that; a bare jungler object is itself.
pub fn card_status(snapshot: &Value) -> Value {
    let jungler = snapshot.get("jungler").unwrap_or(snapshot);
    companion_core::overlay::jungler::derive_jungler_status(jungler)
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
        assert!(danger_class(45.0));
        assert!(pulse_animates(true, false));
        assert!(danger_class(45.0), "animation off keeps the danger class");
        assert!(!pulse_animates(false, false));
        assert!(danger_class(45.0), "reduced motion keeps the danger class");
        assert!(!pulse_animates(true, true));
        assert!(!danger_class(44.0));
    }

    #[test]
    fn a_seen_jungler_with_no_mia_stays_visible() {
        let snap =
            serde_json::json!({"jungler": {"location": "bot", "miaDuration": 0, "isDead": false}});
        let status = card_status(&snap);
        assert_eq!(status.get("kind").and_then(Value::as_str), Some("spotted"));
        let kind = status.get("kind").and_then(Value::as_str).unwrap_or("none");
        assert!(kind != "none" && kind != "unseen");
    }
}
