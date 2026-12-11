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
        // The pet card is the second card of the section: its texts take the
        // second entry, or `hidden_at(&hidden, 1)` stays forever false and
        // the card escapes the search (and its match count).
        join_card_text(&[
            &t("pet.title"),
            &t("pet.hint"),
            &t("pet.on"),
            &t("pet.freq"),
            &t("pet.freq.rare"),
            &t("pet.freq.normal"),
            &t("pet.freq.often"),
            &t("pet.bubbles"),
            &t("pet.e1"),
            &t("pet.e4"),
            &t("pet.e5"),
            &t("pet.e6"),
            &t("pet.horizon"),
            &reduce_label(ctx.lang),
        ]),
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
    let pet_settings = {
        companion_core::pet::Settings::read(state.prefs().read().get(PrefKeys::PET_SETTINGS_V1))
    };
    let pet_on = pet_settings.on;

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
        div { id: "pet-settings-card", hidden: hidden_at(&hidden, 1), style: "position: relative; clear: both; margin-top: 16px",
            h2 { "data-i18n": "pet.title", {text(lang, "pet.title").as_ref()} }
            p { class: "settings-hint", "data-i18n": "pet.hint", {text(lang, "pet.hint").as_ref()} }
            label { class: "switch-row settings-control-block",
                input {
                    r#type: "checkbox",
                    id: "pet-on",
                    role: "switch",
                    checked: pet_on,
                    style: "width: 30px; height: 24px",
                    onchange: move |event| store_pet(&pet_state, |settings| settings.on = event.checked()),
                }
                span { "data-i18n": "pet.on", {text(lang, "pet.on").as_ref()} }
            }
            div { class: "mode-row",
                span { class: "mode-label", "data-i18n": "pet.freq", {text(lang, "pet.freq").as_ref()} }
                {freq_radio("rare", &pet_settings.freq, lang, &pet_state)}
                {freq_radio("normal", &pet_settings.freq, lang, &pet_state)}
                {freq_radio("often", &pet_settings.freq, lang, &pet_state)}
            }
            div { class: "toggle-grid",
                {pet_switch("bubbles", "pet.bubbles", pet_settings.bubbles, &text(lang, "pet.bubbles"), &pet_state, |s, on| s.bubbles = on)}
                {pet_switch("e1", "pet.e1", pet_settings.e1, &text(lang, "pet.e1"), &pet_state, |s, on| s.e1 = on)}
                {pet_switch("e4", "pet.e4", pet_settings.e4, &text(lang, "pet.e4"), &pet_state, |s, on| s.e4 = on)}
                {pet_switch("e5", "pet.e5", pet_settings.e5, &text(lang, "pet.e5"), &pet_state, |s, on| s.e5 = on)}
                {pet_switch("e6", "pet.e6", pet_settings.e6, &text(lang, "pet.e6"), &pet_state, |s, on| s.e6 = on)}
                {pet_switch("horizon", "pet.horizon", pet_settings.horizon, &text(lang, "pet.horizon"), &pet_state, |s, on| s.horizon = on)}
                {pet_switch("reduce", "pet.reduce", pet_settings.reduce == "on", &reduce_label(lang), &pet_state, |s, on| s.reduce = if on { "on" } else { "off" }.to_owned())}
            }
        }
    }
}

fn store_pet(state: &AppState, change: impl FnOnce(&mut companion_core::pet::Settings)) {
    let mut settings =
        companion_core::pet::Settings::read(state.prefs().peek().get(PrefKeys::PET_SETTINGS_V1));
    change(&mut settings);
    state.store_set(PrefKeys::PET_SETTINGS_V1, &settings_json(&settings));
}

fn freq_radio(
    value: &'static str,
    current: &str,
    lang: companion_core::i18n::Lang,
    state: &AppState,
) -> Element {
    let i18n = match value {
        "rare" => "pet.freq.rare",
        "often" => "pet.freq.often",
        _ => "pet.freq.normal",
    };
    let state = state.clone();
    let chosen = value.to_owned();
    rsx! {
        label {
            input {
                r#type: "radio",
                name: "petfreq",
                value: "{value}",
                checked: current == value,
                onchange: move |_| {
                    let chosen = chosen.clone();
                    store_pet(&state, |settings| settings.freq = chosen);
                },
            }
            span { "data-i18n": "{i18n}", {text(lang, i18n).as_ref()} }
        }
    }
}

fn pet_switch(
    key: &'static str,
    i18n: &'static str,
    checked: bool,
    label: &str,
    state: &AppState,
    set: fn(&mut companion_core::pet::Settings, bool),
) -> Element {
    let state = state.clone();
    rsx! {
        label { class: "switch-row",
            input {
                r#type: "checkbox",
                id: "pet-{key}",
                role: "switch",
                checked: checked,
                style: "width: 30px; height: 24px",
                // A toggle must not rebuild the pet. The hook reads the same
                // store the switch writes, so grass and the open meal stay.
                onchange: move |event| {
                    let on = event.checked();
                    store_pet(&state, |settings| set(settings, on));
                },
            }
            span { "data-i18n": "{i18n}", "{label}" }
        }
    }
}

/// The clause after the dash names a walking animation in every shipped
/// language. A search for "animations" must hit only the motion card.
fn reduce_label(lang: companion_core::i18n::Lang) -> String {
    text(lang, "pet.reduce")
        .split(['—', '-'])
        .next()
        .unwrap_or("")
        .trim()
        .to_owned()
}

pub(crate) fn settings_json(settings: &companion_core::pet::Settings) -> String {
    // The string fields are serialized, not interpolated: a stored value
    // carrying a quote must not turn the written record into invalid JSON
    // that the next read would reset to the defaults.
    format!(
        r#"{{"on":{},"freq":{},"bubbles":{},"e1":{},"e4":{},"e5":{},"e6":{},"horizon":{},"reduce":{}}}"#,
        settings.on,
        serde_json::to_string(&settings.freq).expect("a string serializes"),
        settings.bubbles,
        settings.e1,
        settings.e4,
        settings.e5,
        settings.e6,
        settings.horizon,
        serde_json::to_string(&settings.reduce).expect("a string serializes")
    )
}

#[cfg(test)]
mod tests {
    use super::settings_json;

    #[test]
    fn settings_json_escapes_quotes_in_the_string_fields() {
        let mut settings = companion_core::pet::Settings::read(None);
        settings.freq = "rare\"x\\y".to_owned();
        settings.reduce = "o\"n".to_owned();
        let written = settings_json(&settings);
        let reread = companion_core::pet::Settings::read(Some(&written));
        assert_eq!(reread.freq, settings.freq);
        assert_eq!(reread.reduce, settings.reduce);
    }
}
