//! The Appearance section (`#subtab-appear`): the motion and scaling card.
//! Terminal is the permanent design, so only the animation switch
//! (`uiAnim_v1`) and the window autoscale (`uiAutoscale_v1`) are settings;
//! the shell's theme effect applies both from the store. The companion pet
//! card joins this section with the pet surface.

use dioxus::prelude::*;

use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::{anim_enabled, autoscale_enabled};

use super::log::DiagLog;
use super::{hidden_at, join_card_text, text, Card, CardCtx};
use crate::state::AppState;
use crate::theme::ScaleOverride;

/// The searchable text of each card of this section, in DOM order.
pub fn card_texts(ctx: &CardCtx) -> Vec<String> {
    let t = |key| text(ctx.lang, key);
    vec![
        join_card_text(&[
            &t("settings.motion"),
            &t("settings.motionHint"),
            &t("settings.animations"),
            &t("settings.autoscale"),
            &t("settings.autoscaleHint"),
        ]),
        join_card_text(&[&t("pet.title"), &t("pet.hint"), &t("pet.on")]),
    ]
}

#[component]
pub fn AppearancePanel(hidden: Vec<bool>) -> Element {
    let state = use_context::<AppState>();
    let log = use_context::<DiagLog>();
    let lang = state.lang();
    let scale = use_context::<ScaleOverride>();
    let (anim_on, autoscale_on) = {
        let prefs = state.prefs();
        let store = prefs.read();
        (
            anim_enabled(store.get(PrefKeys::UI_ANIM_V1)),
            // The switch shows the value the theme applies, the `?scale`
            // override included.
            autoscale_enabled(scale.flag(), store.get(PrefKeys::UI_AUTOSCALE_V1)),
        )
    };
    let anim_state = state.clone();
    let scale_state = state.clone();
    let pet_state = state.clone();
    let pet_on = {
        companion_core::pet::Settings::read(state.prefs().read().get(PrefKeys::PET_SETTINGS_V1)).on
    };

    rsx! {
        Card { hidden: hidden_at(&hidden, 0),
            h2 { "data-i18n": "settings.motion", {text(lang, "settings.motion").as_ref()} }
            p { class: "settings-hint", "data-i18n": "settings.motionHint", {text(lang, "settings.motionHint").as_ref()} }
            label { class: "switch-row settings-control-block",
                input {
                    r#type: "checkbox",
                    id: "anim-toggle",
                    role: "switch",
                    checked: anim_on,
                    onchange: move |event| {
                        let on = event.checked();
                        anim_state.store_set(PrefKeys::UI_ANIM_V1, if on { "1" } else { "0" });
                        log.push(if on { "Animationen an." } else { "Animationen aus." });
                    },
                }
                span { "data-i18n": "settings.animations", {text(lang, "settings.animations").as_ref()} }
            }
            label { class: "switch-row",
                input {
                    r#type: "checkbox",
                    id: "autoscale-toggle",
                    role: "switch",
                    checked: autoscale_on,
                    onchange: move |event| {
                        let on = event.checked();
                        scale_state.store_set(PrefKeys::UI_AUTOSCALE_V1, if on { "1" } else { "0" });
                    },
                }
                span { "data-i18n": "settings.autoscale", {text(lang, "settings.autoscale").as_ref()} }
            }
            p { class: "settings-hint", "data-i18n": "settings.autoscaleHint", {text(lang, "settings.autoscaleHint").as_ref()} }
        }
        section { class: "card", id: "pet-settings-card", hidden: hidden_at(&hidden, 1),
            h2 { "data-i18n": "pet.title", {text(lang, "pet.title").as_ref()} }
            p { class: "settings-hint", "data-i18n": "pet.hint", {text(lang, "pet.hint").as_ref()} }
            label { class: "switch-row settings-control-block",
                input {
                    r#type: "checkbox",
                    id: "pet-on",
                    role: "switch",
                    checked: pet_on,
                    onchange: move |event| {
                        let on = event.checked();
                        let mut settings = companion_core::pet::Settings::read(pet_state.prefs().peek().get(PrefKeys::PET_SETTINGS_V1));
                        settings.on = on;
                        pet_state.store_set(PrefKeys::PET_SETTINGS_V1, &settings_json(&settings));
                    },
                }
                span { "data-i18n": "pet.on", {text(lang, "pet.on").as_ref()} }
            }
        }
    }
}

fn settings_json(settings: &companion_core::pet::Settings) -> String {
    format!(
        r#"{{"on":{},"freq":"{}","bubbles":{},"e1":{},"e4":{},"e5":{},"e6":{},"horizon":{},"reduce":"{}"}}"#,
        settings.on,
        settings.freq,
        settings.bubbles,
        settings.e1,
        settings.e4,
        settings.e5,
        settings.e6,
        settings.horizon,
        settings.reduce
    )
}
