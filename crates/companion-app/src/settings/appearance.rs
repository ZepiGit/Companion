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
    vec![join_card_text(&[
        &t("settings.motion"),
        &t("settings.motionHint"),
        &t("settings.animations"),
        &t("settings.autoscale"),
        &t("settings.autoscaleHint"),
    ])]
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
    // The progression the stored bond proves: derived from the record's
    // counts and flags alone, so the card reads the same state the machine
    // writes and a preview button can offer only what stands earned.
    let pet_progress = {
        companion_core::pet::Bond::read(state.prefs().read().get(PrefKeys::PET_BOND_V1)).progress()
    };
    let preview_allowed = pet_on && !state.in_game_peek();
    let earned_count = pet_progress.earned().count();
    let progress_total = pet_progress.states.len();
    let progress_stage = stage_label(lang, pet_progress.stage);
    let progress_next = match pet_progress.next() {
        Some(next) => {
            let label = milestone_label(lang, &next.milestone);
            let meals = need_meals_text(lang, next.meals_remaining);
            if next.touch_missing && next.meals_remaining > 0 {
                let touch = need_touch_text(lang);
                format!("{label}: {meals} {touch}")
            } else if next.touch_missing {
                format!("{label}: {}", touch_hint(lang))
            } else if next.meals_remaining > 0 {
                format!("{label}: {meals}")
            } else {
                label
            }
        }
        None => progress_text(lang, "pet.progress.complete", &progress_stage),
    };
    let progress_badge = pet_progress.is_earned("sharedMeals50");
    let happy_badge = companion_core::pet::frame("happy0");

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
            div { class: "pet-progress",
                h3 { class: "pet-progress-stage",
                    "{progress_stage}"
                    if progress_badge {
                        span {
                            class: "pet-progress-badge",
                            "aria-hidden": "true",
                            style: "display: inline-block; width: 1px; height: 1px; margin-left: 8px; box-shadow: {happy_badge}",
                        }
                    }
                }
                p { class: "settings-hint", "{progress_next}" }
                p { class: "settings-hint", "{earned_count} / {progress_total}" }
                ul { class: "pet-progress-list",
                    for row in pet_preview_rows(&pet_progress, lang, preview_allowed, state.pet_preview) {
                        {row}
                    }
                }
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

/// A progression line through the catalog, or its fallback while the key
/// has no entry yet: a missing translation must never reach the card as a
/// raw key, so the milestone id or the stage word stands in until the
/// catalog carries the line.
fn progress_text(lang: companion_core::i18n::Lang, key: &'static str, fallback: &str) -> String {
    if companion_core::i18n::has_key(key) {
        text(lang, key).into_owned()
    } else {
        fallback.to_owned()
    }
}

/// The line of one milestone: its catalog text (`pet.accepted` and
/// `pet.petted` today), or its stable id while the progress keys wait on
/// the catalog.
fn milestone_label(
    lang: companion_core::i18n::Lang,
    milestone: &companion_core::pet::Milestone,
) -> String {
    progress_text(lang, milestone.i18n_key, milestone.id)
}

/// The line of a bond stage, or the stage word while `pet.stage.*` has no
/// catalog entries.
fn stage_label(lang: companion_core::i18n::Lang, stage: &str) -> String {
    let key = match stage {
        "skeptical" => "pet.stage.skeptical",
        "familiar" => "pet.stage.familiar",
        "tame" => "pet.stage.tame",
        "connected" => "pet.stage.connected",
        _ => "pet.stage.stranger",
    };
    progress_text(lang, key, stage)
}

/// What the touch-bound next step still needs, in the words of the first
/// touch's own line until `pet.progress.touchHint` lands.
fn touch_hint(lang: companion_core::i18n::Lang) -> String {
    progress_text(lang, "pet.progress.touchHint", &text(lang, "pet.petted"))
}

/// The meals a milestone still needs, as a condition ("2 more accepted
/// meals"), never a bare number.
fn need_meals_text(lang: companion_core::i18n::Lang, remaining: u32) -> String {
    progress_text(
        lang,
        "pet.progress.need.meals",
        &format!("{remaining} more accepted meals"),
    )
    .replace("{n}", &remaining.to_string())
}

/// The touch a milestone still needs, as the continuation of the meals
/// condition ("… and a first touch").
fn need_touch_text(lang: companion_core::i18n::Lang) -> String {
    progress_text(lang, "pet.progress.need.touch", "and a first touch")
}

/// One keyboard-reachable row per earned milestone that unlocks a preview:
/// a check that is text, not colour alone, and a real button. The button
/// puts the request into the Rust signal the pet host reads
/// (`AppState::pet_preview`) — nothing is written to the page here; the
/// host plays it at the next stand, shows its static frame under a drawing
/// that never moves, and keeps it waiting through a walk. A preview earns
/// nothing: it writes no count and records no flag. While the pet is off
/// or a match runs, the button stands disabled.
fn pet_preview_rows(
    progress: &companion_core::pet::BondProgress,
    lang: companion_core::i18n::Lang,
    allowed: bool,
    preview: Signal<Option<crate::pet::PreviewRequest>>,
) -> Vec<Element> {
    progress
        .states
        .iter()
        .filter(|state| state.earned && state.milestone.preview.is_some())
        .map(|state| {
            let request = state
                .milestone
                .preview
                .map(crate::pet::PreviewRequest::from_preview);
            let label = milestone_label(lang, &state.milestone);
            let button = progress_text(lang, "pet.progress.preview", &label);
            rsx! {
                li { class: "pet-progress-row",
                    span { "✓ " }
                    span { "{label}" }
                    button {
                        r#type: "button",
                        disabled: !allowed,
                        onclick: move |_| {
                            let mut preview = preview;
                            preview.set(request);
                        },
                        "{button}"
                    }
                }
            }
        })
        .collect()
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
    use crate::settings::appearance::{
        milestone_label, need_meals_text, need_touch_text, stage_label,
    };
    use companion_core::i18n::Lang;
    use companion_core::pet::MILESTONES;

    /// No progression label reaches the card as a raw catalog key: every
    /// milestone and stage resolves to words (or, while its key waits on
    /// the catalog, to its id or stage word), never to `pet.…`.
    #[test]
    fn progress_labels_never_show_a_raw_key() {
        for milestone in MILESTONES {
            let label = milestone_label(Lang::En, milestone);
            assert!(!label.is_empty(), "{}", milestone.id);
            assert!(!label.contains("pet."), "{label}");
            assert!(!label.contains("pet.progress"), "{label}");
        }
        for stage in ["stranger", "skeptical", "familiar", "tame", "connected"] {
            let label = stage_label(Lang::En, stage);
            assert!(!label.is_empty() && !label.contains("pet."), "{label}");
        }
        // An unknown stage word falls back to the stranger line, never to
        // a raw key: the stage comes from the core bond, so anything else
        // is the stranger it has not warmed to yet.
        assert_eq!(stage_label(Lang::En, "no-such-stage"), "Stranger");
        // The two confirmations resolve through the catalog today.
        assert_eq!(milestone_label(Lang::En, &MILESTONES[0]), "Grass accepted.");
        assert_eq!(
            milestone_label(Lang::De, &MILESTONES[0]),
            "Gras angenommen."
        );
    }

    /// The next condition is words in every shipped language, with the
    /// count substituted — never the bare number the card showed before.
    #[test]
    fn the_next_condition_reads_as_words_in_every_language() {
        for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko] {
            let meals = need_meals_text(lang, 2);
            assert!(meals.contains('2'), "{meals}");
            assert!(!meals.contains("{n}"), "{meals}");
            assert!(!meals.contains("pet.progress"), "{meals}");
            let touch = need_touch_text(lang);
            assert!(
                !touch.is_empty() && !touch.contains("pet.progress"),
                "{touch}"
            );
        }
        assert_eq!(need_meals_text(Lang::En, 2), "2 more accepted meals");
        assert_eq!(need_touch_text(Lang::En), "and a first touch");
        assert_eq!(
            need_meals_text(Lang::De, 2),
            "2 weitere angenommene Mahlzeiten"
        );
    }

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
