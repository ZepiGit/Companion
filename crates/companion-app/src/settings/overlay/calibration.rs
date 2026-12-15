//! The two calibration surfaces of the overlay settings: the loading-screen
//! card's details with its manual grid calibration, and the jungler card's
//! details with the minimap frame proposal. Both only show and propose; the
//! writes happen on the user's click.

use companion_core::i18n::Lang;
use companion_core::overlay_cards::loadscreen::{
    self, js_number, output_text, OFFSET, PREVIEW_VIEW_BOX, SCALE,
};
use companion_core::overlay_cards::model::{label, OverlayModel};
use companion_core::prefs::keys as K;
use dioxus::prelude::*;

use crate::settings::text;
use crate::state::AppState;

use super::hold::HoldBlock;
use super::{read_overlay, runtime, use_host};

/// The five fields of the loading screen that can be switched off.
const FIELDS: [&str; 5] = ["rank", "champwr", "form", "kda", "role"];

/// The details of the loading-screen card.
#[component]
pub fn LoadingDetails(lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let (live, calibration, fields) = {
        let live = read_overlay(&state, |model: &OverlayModel, _, _| {
            model.loadscreen.live_view()
        });
        let prefs = state.prefs();
        let store = prefs.read();
        let calibration = loadscreen::read(store.get(K::LOADING_CALIBRATION_V1));
        let switches =
            companion_core::overlay::loadscreen::FieldSwitches::from_lookup(|key| store.get(key));
        let fields: Vec<bool> = [
            switches.rank,
            switches.champwr,
            switches.form,
            switches.kda,
            switches.role,
        ]
        .into_iter()
        .collect();
        (live, calibration, fields)
    };
    let live_on = host.clone();
    let only_on = host.clone();
    let save_enabled = {
        let state = state.clone();
        move |event: Event<FormData>| {
            let current = current_calibration(&state);
            write_calibration(&state, event.checked(), current.scale, current.x, current.y);
        }
    };
    let save_number = |index: usize| {
        let state = state.clone();
        move |event: Event<FormData>| {
            let Ok(value) = event.value().parse::<f64>() else {
                return;
            };
            let current = current_calibration(&state);
            let (scale, x, y) = match index {
                0 => (value, current.x, current.y),
                1 => (current.scale, value, current.y),
                _ => (current.scale, current.x, value),
            };
            write_calibration(&state, current.enabled, scale, x, y);
        }
    };
    let reset_state = state.clone();
    let live_busy = live.busy.then_some("true");

    rsx! {
        p { class: "settings-hint", "data-i18n": "settings.loadscreenHint", {text(lang, "settings.loadscreenHint").into_owned()} }
        div { class: "ls-fields",
            for (index, field) in FIELDS.iter().enumerate() {
                label { key: "{field}", class: "switch-row sub",
                    input {
                        r#type: "checkbox",
                        role: "switch",
                        class: "ls-field",
                        "data-field": *field,
                        checked: bound && fields[index],
                        onchange: {
                            let host = host.clone();
                            move |event: Event<FormData>| {
                                let host = host.clone();
                                let on = event.checked();
                                dioxus::core::spawn_forever(async move { runtime::change_loading_field(&host, field, on).await });
                            }
                        },
                    }
                    span { "data-i18n": "settings.ls.{field}", {label(&format!("settings.ls.{field}"), lang).into_owned()} }
                }
            }
        }
        label { class: "switch-row", r#for: "ls-live-toggle",
            input {
                r#type: "checkbox",
                role: "switch",
                id: "ls-live-toggle",
                aria_describedby: "ls-live-desc",
                aria_busy: live_busy,
                title: if live.live_title { Some(text(lang, "settings.overlay.cards.failed").into_owned()) } else { None },
                "data-i18n-title": if live.live_title { Some("settings.overlay.cards.failed") } else { None },
                checked: bound && live.live_checked,
                disabled: !bound || live.live_disabled,
                onchange: move |event| {
                    let host = live_on.clone();
                    let desired = event.checked();
                    dioxus::core::spawn_forever(async move { runtime::change_live_switch(&host, true, desired).await });
                },
            }
            span { "data-i18n": "settings.loadscreenLiveDesc", {text(lang, "settings.loadscreenLiveDesc").into_owned()} }
        }
        p { class: "settings-hint", id: "ls-live-desc", "data-i18n": "settings.loadscreenLiveHint", {text(lang, "settings.loadscreenLiveHint").into_owned()} }
        div { class: "ls-fields",
            label { class: "switch-row", r#for: "ls-live-only-toggle",
                input {
                    r#type: "checkbox",
                    role: "switch",
                    id: "ls-live-only-toggle",
                    aria_describedby: "ls-live-only-desc",
                    aria_busy: live_busy,
                    title: if live.only_title { Some(text(lang, "settings.overlay.cards.failed").into_owned()) } else { None },
                    "data-i18n-title": if live.only_title { Some("settings.overlay.cards.failed") } else { None },
                    checked: bound && live.only_checked,
                    disabled: !bound || live.only_disabled,
                    onchange: move |event| {
                        let host = only_on.clone();
                        let desired = event.checked();
                        dioxus::core::spawn_forever(async move { runtime::change_live_switch(&host, false, desired).await });
                    },
                }
                span { "data-i18n": "settings.loadscreenLiveOnlyDesc", {text(lang, "settings.loadscreenLiveOnlyDesc").into_owned()} }
            }
        }
        p { class: "settings-hint", id: "ls-live-only-desc", "data-i18n": "settings.loadscreenLiveOnlyHint", {text(lang, "settings.loadscreenLiveOnlyHint").into_owned()} }
        details { class: "loading-calibration",
            summary { "data-i18n": "calibration.title", {text(lang, "calibration.title").into_owned()} }
            p { class: "settings-hint", "data-i18n": "calibration.hint", {text(lang, "calibration.hint").into_owned()} }
            label { class: "switch-row", r#for: "ls-calibration-on",
                input {
                    r#type: "checkbox",
                    role: "switch",
                    id: "ls-calibration-on",
                    checked: calibration.enabled,
                    onchange: save_enabled,
                }
                span { "data-i18n": "calibration.enable", {text(lang, "calibration.enable").into_owned()} }
            }
            div { class: "calibration-controls",
                {control("scale", "calibration.scale", SCALE, calibration.scale, lang, save_number(0))}
                {control("x", "calibration.x", OFFSET, calibration.x, lang, save_number(1))}
                {control("y", "calibration.y", OFFSET, calibration.y, lang, save_number(2))}
            }
            svg { "aria-hidden": "true", "focusable": "false", id: "ls-calibration-preview", view_box: PREVIEW_VIEW_BOX,
                for (index, cell) in loadscreen::preview(&calibration).into_iter().enumerate() {
                    rect {
                        key: "{index}",
                        x: "{cell.x}",
                        y: "{cell.y}",
                        width: "{cell.width}",
                        height: "{cell.height}",
                        fill: cell.fill,
                        stroke: cell.stroke,
                    }
                }
            }
            p { class: "settings-hint", "data-i18n": "calibration.preview", {text(lang, "calibration.preview").into_owned()} }
            button {
                r#type: "button",
                id: "ls-calibration-reset",
                "data-i18n": "calibration.reset",
                onclick: move |_| {
                    reset_state.with_store(|store| store.remove_item(K::LOADING_CALIBRATION_V1));
                },
                {text(lang, "calibration.reset").into_owned()}
            }
        }
    }
}

/// One slider of the calibration: its label, the range input and the percent
/// readout.
fn control(
    name: &'static str,
    key: &'static str,
    range: loadscreen::Range,
    value: f64,
    lang: Lang,
    oninput: impl FnMut(Event<FormData>) + 'static,
) -> Element {
    rsx! {
        label { r#for: "ls-calibration-{name}", "data-i18n": key, {text(lang, key).into_owned()} }
        input {
            r#type: "range",
            id: "ls-calibration-{name}",
            min: js_number(range.min),
            max: js_number(range.max),
            step: js_number(range.step),
            value: js_number(value),
            oninput,
        }
        output { "for": "ls-calibration-{name}", id: "ls-calibration-{name}-value", {output_text(value)} }
    }
}

/// The calibration the page currently shows (the stored one, clamped).
fn current_calibration(state: &AppState) -> companion_core::overlay::loadscreen::Calibration {
    let prefs = state.prefs();
    let store = prefs.peek();
    loadscreen::read(store.get(K::LOADING_CALIBRATION_V1))
}

/// `save()` of the calibration block: the switch and the three numbers go
/// into `loadingCalibration_v1` together, and the preview follows the store.
fn write_calibration(state: &AppState, enabled: bool, scale: f64, x: f64, y: f64) {
    state.store_set(
        K::LOADING_CALIBRATION_V1,
        &loadscreen::save_text(enabled, scale, x, y),
    );
}

/// The details of the jungler card: heatmap and callout switches, the lost
/// timeout, the minimap calibration with its proposal, and the hold row.
#[component]
pub fn JunglerDetails(lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let view = bound.then(|| read_overlay(&state, |model, _, ctx| model.settings_view(ctx)));
    let host_for = |patch_key: &'static str| {
        let host = host.clone();
        move |event: Event<FormData>| {
            let host = host.clone();
            let patch = serde_json::json!({ patch_key: event.checked() });
            dioxus::core::spawn_forever(async move { runtime::change_jungle(&host, patch).await });
        }
    };
    let heatmap = host_for("heatmapEnabled");
    let callouts = host_for("calloutsEnabled");
    let slide = {
        let state = state.clone();
        move |event: Event<FormData>| {
            state
                .overlay
                .modify(|model| model.settings.slider_input(&event.value()));
        }
    };
    let commit = {
        let host = host.clone();
        let state = state.clone();
        move |event: Event<FormData>| {
            let Ok(value) = event.value().parse::<f64>() else {
                return;
            };
            state.overlay.modify(|model| model.settings.slider_change());
            let host = host.clone();
            let patch = serde_json::json!({ "lostAfterSeconds": value });
            dioxus::core::spawn_forever(async move { runtime::change_jungle(&host, patch).await });
        }
    };
    let (switches_disabled, heatmap_on, callouts_on, lost_value, lost_text, lost_disabled) =
        match &view {
            Some(view) => (
                view.switches_disabled,
                view.heatmap_checked,
                view.callouts_checked,
                view.lost_value.clone().unwrap_or_else(|| "15".to_owned()),
                view.lost_text.clone().unwrap_or_else(|| "15".to_owned()),
                view.lost_disabled,
            ),
            None => (true, false, false, "15".to_owned(), "15".to_owned(), true),
        };
    let active_until = bound
        .then(|| {
            read_overlay(&state, |model, _, _| {
                model
                    .jungle
                    .effective_config()
                    .and_then(|config| config.active_until_minute)
            })
        })
        .flatten();
    let minute_options = companion_core::overlay::jungler::active_until_options(active_until);
    let until_value = active_until
        .map(|minute| minute.to_string())
        .unwrap_or_default();
    let until_host = host.clone();
    let change_until = move |event: Event<FormData>| {
        let value = event.value();
        let minute = if value.is_empty() {
            None
        } else {
            let Ok(minute) = value.parse::<u16>() else {
                return;
            };
            Some(minute)
        };
        let host = until_host.clone();
        dioxus::core::spawn_forever(async move {
            runtime::change_jungle(&host, serde_json::json!({"activeUntilMinute": minute})).await
        });
    };
    let open_host = host.clone();
    let detect_host = host.clone();
    let confirm_host = host.clone();
    let discard_state = state.clone();
    let proposal_hidden = view.as_ref().is_none_or(|view| view.proposal_hidden);

    rsx! {
        label { class: "switch-row", r#for: "jungle-heatmap",
            input {
                r#type: "checkbox",
                role: "switch",
                id: "jungle-heatmap",
                aria_describedby: "jungle-heatmap-hint",
                checked: heatmap_on,
                disabled: switches_disabled,
                onchange: heatmap,
            }
            span { "data-i18n": "jungle.heatmap", {text(lang, "jungle.heatmap").into_owned()} }
        }
        p { class: "settings-hint", id: "jungle-heatmap-hint", "data-i18n": "jungle.heatmapHint", {text(lang, "jungle.heatmapHint").into_owned()} }
        label { class: "switch-row", r#for: "jungle-callouts",
            input {
                r#type: "checkbox",
                role: "switch",
                id: "jungle-callouts",
                aria_describedby: "jungle-callouts-hint jungle-callouts-status",
                checked: callouts_on,
                disabled: switches_disabled,
                onchange: callouts,
            }
            span { "data-i18n": "jungle.callouts", {text(lang, "jungle.callouts").into_owned()} }
        }
        p { class: "settings-hint", id: "jungle-callouts-hint", "data-i18n": "jungle.calloutsHint", {text(lang, "jungle.calloutsHint").into_owned()} }
        p { class: "settings-hint", id: "jungle-callouts-status", role: "status", aria_live: "polite",
            {view.as_ref().map(|view| view.callouts_status.clone()).unwrap_or_default()}
        }
        div { class: "jungle-slider-row",
            label { r#for: "jungle-lost-after", "data-i18n": "jungle.lostAfter", {text(lang, "jungle.lostAfter").into_owned()} }
            span {
                span { id: "jungle-lost-after-val", "{lost_text}" }
                " s"
            }
        }
        input {
            r#type: "range",
            id: "jungle-lost-after",
            aria_describedby: "jungle-lost-after-hint",
            min: "10",
            max: "30",
            step: "5",
            value: "{lost_value}",
            disabled: lost_disabled,
            oninput: slide,
            onchange: commit,
        }
        p { class: "settings-hint", id: "jungle-lost-after-hint", "data-i18n": "jungle.lostAfterHint", {text(lang, "jungle.lostAfterHint").into_owned()} }
        div { id: "jungle-active-until-control",
            label { r#for: "jungle-active-until", "data-i18n": "jungle.activeUntil",
                {text(lang, "jungle.activeUntil").into_owned()}
            }
            select { id: "jungle-active-until", value: "{until_value}",
                disabled: switches_disabled, onchange: change_until,
                option { value: "", "data-i18n": "jungle.wholeGame",
                    {text(lang, "jungle.wholeGame").into_owned()}
                }
                for minute in minute_options {
                    option { key: "{minute}", value: "{minute}", "{minute}" }
                }
            }
        }
        h4 { "data-i18n": "jungle.calibration.title", {text(lang, "jungle.calibration.title").into_owned()} }
        p { class: "settings-hint", "data-i18n": "jungle.calibration.hint", {text(lang, "jungle.calibration.hint").into_owned()} }
        div { class: "settings-actions",
            button {
                r#type: "button",
                id: "jungle-open-minimap",
                "data-i18n": "jungle.calibration.open",
                disabled: view.as_ref().is_none_or(|view| view.open_disabled),
                onclick: move |_| {
                    let host = open_host.clone();
                    dioxus::core::spawn_forever(async move {
                        runtime::change_action(&host, companion_core::overlay_cards::control::ActionKind::Move).await
                    });
                },
                {text(lang, "jungle.calibration.open").into_owned()}
            }
            button {
                r#type: "button",
                id: "jungle-detect",
                "data-i18n": "jungle.detect.button",
                disabled: view.as_ref().is_none_or(|view| view.detect_disabled),
                onclick: move |_| {
                    let host = detect_host.clone();
                    dioxus::core::spawn_forever(async move { runtime::detect_calibration(&host).await });
                },
                {text(lang, "jungle.detect.button").into_owned()}
            }
        }
        p { class: "settings-hint", id: "jungle-calibration-status", role: "status", aria_live: "polite",
            {view.as_ref().map(|view| view.calibration_status.clone()).unwrap_or_default()}
        }
        div { class: "jungle-proposal", id: "jungle-proposal", hidden: proposal_hidden,
            p { id: "jungle-proposal-text", {view.as_ref().map(|view| view.proposal_text.clone()).unwrap_or_default()} }
            div { class: "settings-actions",
                button {
                    r#type: "button",
                    id: "jungle-confirm",
                    "data-i18n": "jungle.detect.confirm",
                    disabled: view.as_ref().is_some_and(|view| view.confirm_disabled),
                    onclick: move |_| {
                        let host = confirm_host.clone();
                        dioxus::core::spawn_forever(async move { runtime::confirm_calibration(&host).await });
                    },
                    {text(lang, "jungle.detect.confirm").into_owned()}
                }
                button {
                    r#type: "button",
                    id: "jungle-discard",
                    "data-i18n": "jungle.detect.discard",
                    onclick: move |_| {
                        discard_state.overlay.modify(|model| model.settings.discard());
                    },
                    {text(lang, "jungle.detect.discard").into_owned()}
                }
            }
        }
        HoldBlock { panel: "jungler", lang, bound, key_only: false }
    }
}
