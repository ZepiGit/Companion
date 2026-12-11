//! The main-window jungle status card (`#jungle-live-card`).
//!
//! The danger class is the one `jungle-pulse.spec.js` reads. The pulse itself
//! lives in CSS. `.no-anim` and reduced motion stop it there; this module only
//! decides whether the card is the danger card. Estimates, not positions.

use crate::i18n_ctx;
use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::{anim_enabled, TabId};
use dioxus::prelude::*;
use serde_json::Value;

/// `mia >= 45` in `companion_core::overlay::jungler::derive_jungler_status`.
const MIA_DANGER_SECONDS: f64 = 45.0;

/// Whether the status is the danger status. Animation and reduced motion do
/// not change it; they only stop the pulse (`pulse_animates`).
fn danger_class(mia_seconds: f64) -> bool {
    mia_seconds >= MIA_DANGER_SECONDS
}

/// `#jungle-live-card`. Hidden until a tracker snapshot names a danger card.
#[component]
pub(crate) fn JungleCardHost() -> Element {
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
    let time_limit = is_time_limit(snapshot.as_ref());
    let hidden = !live_tab || (!time_limit && (kind == "none" || kind == "unseen"));
    let lang = state.lang_peek();
    let fresh = card_body(snapshot.as_ref(), status.as_ref(), lang);
    // `bindStatusCard` returns before touching the body while the tab is
    // hidden. The last active class and text stay until it is visible again.
    let mut held = use_signal(|| None::<HeldBody>);
    if live_tab {
        held.set(Some(HeldBody {
            class: class.to_owned(),
            body: fresh.clone(),
        }));
    }
    let shown = held.read().clone();
    let class = shown
        .as_ref()
        .map(|held| held.class.clone())
        .unwrap_or_else(|| class.to_owned());
    let body = shown.map(|held| held.body).unwrap_or(fresh);
    rsx! {
        section {
            class: "card full-width",
            id: "jungle-live-card",
            "aria-labelledby": "jungle-live-title",
            hidden,
            h2 { id: "jungle-live-title", "data-i18n": "jungle.live.title",
                {i18n_ctx::tr(lang, "jungle.live.title").as_ref()}
            }
            div { id: "jungle-live-body",
                div { class: "{class}", id: "jungle-live-status",
                    if let Some(name) = body.name.clone() {
                        span { class: "ov-jungler__name", "{name}" }
                    }
                    if let Some(chip) = body.chip.clone() {
                        span { class: "ov-jungler__chip", "{chip}" }
                    }
                    div { class: "ov-jungler__detail", "{body.detail}" }
                }
            }
        }
    }
}

/// The last body the card painted while the Live tab was active.
#[derive(Clone, PartialEq)]
struct HeldBody {
    class: String,
    body: CardBody,
}

/// The name, the MIA chip and the last-seen estimate the card shows.
#[derive(Clone, PartialEq)]
pub struct CardBody {
    pub name: Option<String>,
    pub chip: Option<String>,
    pub detail: String,
}

/// `buildJunglerBlock` for the main window: the champion, the described chip
/// and the last-seen line. An inactive tab gets nothing, so the caller keeps
/// the previous body.
pub fn card_body(
    snapshot: Option<&Value>,
    status: Option<&Value>,
    lang: companion_core::i18n::Lang,
) -> CardBody {
    if is_time_limit(snapshot) {
        return CardBody {
            name: None,
            chip: None,
            detail: i18n_ctx::tr(lang, "jungle.status.time_limit").replace(
                "{minute}",
                &snapshot
                    .and_then(|snapshot| snapshot["config"]["activeUntilMinute"].as_u64())
                    .map(|minute| minute.to_string())
                    .unwrap_or_default(),
            ),
        };
    }
    let described =
        status.map(|status| companion_core::overlay::jungler_page::describe(status, lang));
    let name = snapshot
        .map(jungler_of)
        .and_then(|jungler| jungler.get("champion"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    CardBody {
        name,
        chip: described
            .as_ref()
            .and_then(|described| described.chip.clone()),
        detail: described
            .map(|described| described.detail)
            .unwrap_or_default(),
    }
}

/// The pulse the main-window spec reads: opacity only, unless animation is off.
fn pulse_animates(animation_on: bool, reduced_motion: bool) -> bool {
    animation_on && !reduced_motion
}

/// The jungler object of a snapshot: the wrapped one, or the snapshot itself
/// when it already is the bare jungler object.
fn jungler_of(snapshot: &Value) -> &Value {
    snapshot.get("jungler").unwrap_or(snapshot)
}

/// Whether the snapshot is the time-limit pause.
fn is_time_limit(snapshot: Option<&Value>) -> bool {
    snapshot.is_some_and(|snapshot| snapshot["status"] == "time_limit")
}

/// The status the card paints. A snapshot that already carries a jungler
/// object uses that; a bare jungler object is itself.
fn card_status(snapshot: &Value) -> Value {
    let jungler = jungler_of(snapshot);
    companion_core::overlay::jungler::derive_jungler_status(jungler)
}

/// A tracker snapshot the card may draw. Missing `miaDuration` is not danger.
fn mia_seconds(snapshot: &Value) -> f64 {
    snapshot
        .get("jungler")
        .and_then(|jungler| jungler.get("miaDuration"))
        .or_else(|| snapshot.get("miaDuration"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use companion_core::i18n::Lang;
    use serde_json::json;

    use super::*;
    use crate::dom_tests::Page;
    use crate::settings::log::{provide_diagnostic_log, DiagLog};
    use crate::settings::overlay::{calibration::JunglerDetails, host::AppHost, runtime};
    use crate::state::AppState;

    #[test]
    fn jungle_refresh_renders_settings_and_the_live_card() {
        let handles = Rc::new(RefCell::new(None));
        let output = handles.clone();
        let mut page = Page::new(move || {
            let state = use_context_provider(|| {
                let state = AppState::new();
                let mut jungle = state.jungle;
                jungle.set(Some(json!({"jungler": {"miaDuration": 45}})));
                state
            });
            provide_diagnostic_log();
            let host = AppHost::new(state.clone(), use_context::<DiagLog>());
            output.replace(Some((state, host)));
            rsx! {
                JunglerDetails { lang: Lang::En, bound: true }
                JungleCardHost {}
            }
        });
        let (state, host) = handles.take().expect("mounted settings and live card");
        page.update(|| {
            state.prefs().write().set_item(PrefKeys::UI_ANIM_V1, "0");
        });
        // Neither change schedules the view that needs the explicit refresh:
        // the binder model is not a signal and the card peeks at animation.
        page.update(|| {
            runtime::with_ctx(&state, |model, _, _| model.settings.slider_input("20"));
        });
        let before = page.html();
        assert!(before.contains("id=\"jungle-lost-after-val\">15</span>"));
        assert!(before.contains("ov-jungler--pulse"));

        page.update(|| runtime::refresh_ui(&host, state.jungle));

        let after = page.html();
        assert!(after.contains("id=\"jungle-lost-after-val\">20</span>"));
        assert!(after.contains("ov-jungler--danger"));
        assert!(!after.contains("ov-jungler--pulse"));
    }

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

    fn hecarim(seconds: i64, location: &str) -> Value {
        json!({
            "jungler": {
                "champion": "Hecarim",
                "isMia": true,
                "miaDuration": seconds,
                "lastKnownLocation": location
            }
        })
    }

    #[test]
    fn the_active_card_names_the_enemy_in_the_ui_language() {
        let snap = hecarim(50, "bot");
        let status = card_status(&snap);
        let body = card_body(Some(&snap), Some(&status), companion_core::i18n::Lang::En);
        assert_eq!(body.name.as_deref(), Some("Hecarim"));
        assert_eq!(body.chip.as_deref(), Some("MIA 0:50"));
        assert_eq!(body.detail, "Last seen: bot");
        assert!(!body.detail.contains("jungle.panel."));
    }

    #[test]
    fn an_inactive_tab_keeps_the_previous_body() {
        let held = Rc::new(RefCell::new(None));
        let slot = held.clone();
        let mut page = Page::new(move || {
            let state = use_context_provider(|| {
                let mut state = AppState::new();
                state.jungle.set(Some(hecarim(20, "bot")));
                state
            });
            slot.replace(Some(state));
            rsx! { JungleCardHost {} }
        });
        let mut state = held.take().expect("mounted card");
        let first = page.html();
        assert!(first.contains("Last seen: bot"));
        page.update(|| {
            state.active_tab.set(TabId::Recs);
            state.jungle.set(Some(hecarim(50, "top")));
        });
        let hidden = page.html();
        assert!(
            hidden.contains("Last seen: bot"),
            "the hidden tab keeps the last body"
        );
        assert!(!hidden.contains("Last seen: top"));
        page.update(|| {
            state.active_tab.set(TabId::Live);
        });
        let back = page.html();
        assert!(back.contains("Last seen: top"));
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
