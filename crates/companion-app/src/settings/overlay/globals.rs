//! The global section above the cards: the master switch with its status,
//! the preflight checklist, the move and preview buttons, the opacity, the
//! build-target hotkeys with their diagram, and the switch for the native
//! overlay renderer.

use companion_core::i18n::Lang;
use companion_core::overlay_cards::control::ActionKind;
use companion_core::overlay_cards::hold::Direction;
use companion_core::overlay_cards::model::{hotkey_selects, label, opacity};
use companion_core::overlay_cards::native;
use companion_core::overlay_cards::registry::build_keys;
use dioxus::prelude::*;

use crate::settings::text;
use crate::state::AppState;

use super::hold::KeyOption;
use super::{read_overlay, runtime, use_host, Disclosures};

/// The section `#overlay-globals`.
#[component]
pub fn Globals(hidden: bool, lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let mut disclosures = use_context::<Disclosures>().0;

    let (
        controls,
        flight,
        opacity_text,
        selects,
        hotkey_status,
        native_on,
        native_busy,
        native_status,
    ) = read_overlay(&state, |model, store, ctx| {
        (
            model.control.view(ctx.in_game),
            bound.then(|| model.preflight(store, ctx.fullscreen_hint)),
            opacity(store),
            hotkey_selects(store),
            model.hotkey_status,
            native::is_native(store.get(native::KEY)),
            model.native.is_busy(),
            model.native.status_key(),
        )
    });
    let hidden_mark = hidden.then_some("1");
    let toggle_busy = controls.toggle_busy.then_some("true");
    let (previous, next) = selects;

    let master_host = host.clone();
    let move_host = host.clone();
    let preview_host = host.clone();
    let opacity_host = host.clone();
    let previous_host = host.clone();
    let next_host = host.clone();
    let native_host = host;
    let (next_for_previous, previous_for_next) = (next.clone(), previous.clone());

    rsx! {
        section { class: "card overlay-globals", id: "overlay-globals", hidden, "data-search-hidden": hidden_mark,
            h2 { "data-i18n": "settings.preflight", {text(lang, "settings.preflight").into_owned()} }
            label { class: "switch-row", r#for: "overlay-master-toggle",
                input {
                    r#type: "checkbox",
                    role: "switch",
                    id: "overlay-master-toggle",
                    aria_describedby: "overlay-master-hint overlay-master-status",
                    aria_busy: toggle_busy,
                    checked: controls.toggle_checked,
                    disabled: controls.toggle_disabled,
                    onchange: move |event| {
                        let host = master_host.clone();
                        let desired = event.checked();
                        spawn(async move { runtime::change_master(&host, desired).await });
                    },
                }
                span { "data-i18n": "settings.overlay.master", {text(lang, "settings.overlay.master").into_owned()} }
            }
            p { class: "settings-hint", id: "overlay-master-hint", "data-i18n": "settings.overlay.masterHint",
                {text(lang, "settings.overlay.masterHint").into_owned()}
            }
            p {
                class: "settings-hint",
                id: "overlay-master-status",
                role: "status",
                aria_live: "polite",
                "data-i18n": controls.status_key,
                "data-error": controls.status_error.map(|error| error.to_string()),
                {text(lang, controls.status_key).into_owned()}
            }
            div { class: "overlay-preflight", id: "overlay-preflight",
                div { class: "preflight-row", id: "overlay-preflight-modules",
                    match &flight {
                        Some(flight) => rsx! {
                            span { class: flight.modules.chip_class(), "data-i18n": flight.modules.chip_key(), {text(lang, flight.modules.chip_key()).into_owned()} }
                            span { class: "preflight-text", {flight.modules.text(lang)} }
                        },
                        None => rsx! {
                            span { class: "state-chip" }
                            span { class: "preflight-text" }
                        },
                    }
                }
                div { class: "preflight-row", id: "overlay-preflight-hold",
                    match &flight {
                        Some(flight) => rsx! {
                            span { class: flight.hold.chip_class(), "data-i18n": flight.hold.chip_key(), {text(lang, flight.hold.chip_key()).into_owned()} }
                            span { class: "preflight-text", {flight.hold.text(lang)} }
                        },
                        None => rsx! {
                            span { class: "state-chip" }
                            span { class: "preflight-text" }
                        },
                    }
                    button {
                        r#type: "button",
                        class: "mini preflight-action",
                        id: "overlay-preflight-change",
                        "data-i18n": "settings.preflight.change",
                        hidden: flight.as_ref().is_some_and(|flight| flight.change_hidden),
                        onclick: move |_| {
                            // The first hold row opens with its card and takes the focus.
                            if let Some(flag) = disclosures.write().get_mut(0) {
                                *flag = true;
                            }
                            spawn(async move {
                                let _ = dioxus::document::eval(
                                    r#"await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
                                    const row = document.querySelector('.hold-row[data-panel="panel"]');
                                    row?.closest('[data-overlay-card]')?.scrollIntoView?.({ block: 'start' });
                                    row?.querySelector('.hold-mode')?.focus({ preventScroll: true });
                                    return null;"#,
                                )
                                .await;
                            });
                        },
                        {text(lang, "settings.preflight.change").into_owned()}
                    }
                }
                div { class: "preflight-row", id: "overlay-preflight-fullscreen",
                    match &flight {
                        Some(flight) => rsx! {
                            span { class: flight.fullscreen.chip_class(), "data-i18n": flight.fullscreen.chip_key(), {text(lang, flight.fullscreen.chip_key()).into_owned()} }
                            span { class: "preflight-text", {flight.fullscreen.text(lang)} }
                        },
                        None => rsx! {
                            span { class: "state-chip" }
                            span { class: "preflight-text" }
                        },
                    }
                }
                match &flight {
                    Some(flight) => rsx! {
                        div { class: flight.result_class(), id: "overlay-preflight-result", "data-i18n": flight.result_key(),
                            {text(lang, flight.result_key()).into_owned()}
                        }
                    },
                    None => rsx! { div { class: "preflight-status", id: "overlay-preflight-result" } },
                }
            }
            div { class: "btn-row", id: "ov-btn-row",
                button {
                    r#type: "button",
                    id: "ov-move",
                    "data-i18n": controls.move_key,
                    disabled: controls.move_disabled,
                    onclick: move |_| {
                        let host = move_host.clone();
                        spawn(async move { runtime::change_action(&host, ActionKind::Move).await });
                    },
                    {text(lang, controls.move_key).into_owned()}
                }
                button {
                    r#type: "button",
                    id: "ov-preview",
                    "data-i18n": controls.preview_key,
                    disabled: controls.preview_disabled,
                    onclick: move |_| {
                        let host = preview_host.clone();
                        spawn(async move { runtime::change_action(&host, ActionKind::Preview).await });
                    },
                    {text(lang, controls.preview_key).into_owned()}
                }
            }
            div { class: "settings-grid settings-control-block",
                label { r#for: "ov-alpha",
                    span { "data-i18n": "settings.opacity", {text(lang, "settings.opacity").into_owned()} }
                    " ("
                    span { id: "ov-alpha-val", "{opacity_text}" }
                    "%)"
                }
                input {
                    r#type: "range",
                    id: "ov-alpha",
                    min: "10",
                    max: "100",
                    step: "5",
                    value: "{opacity_text}",
                    oninput: move |event| {
                        let host = opacity_host.clone();
                        let value = event.value();
                        spawn(async move { runtime::change_opacity(&host, &value).await });
                    },
                }
            }
            h2 { "data-i18n": "settings.hotkeys.heading", {text(lang, "settings.hotkeys.heading").into_owned()} }
            p { class: "settings-hint", id: "build-hotkeys-hint", "data-i18n": "settings.hotkeys.hint", {text(lang, "settings.hotkeys.hint").into_owned()} }
            div { class: "hotkey-grid", aria_describedby: "build-hotkeys-hint",
                label { r#for: "build-hotkey-previous", "data-i18n": "settings.hotkeys.previous", {text(lang, "settings.hotkeys.previous").into_owned()} }
                select {
                    class: "lang-select",
                    id: "build-hotkey-previous",
                    aria_describedby: "build-hotkeys-hint build-hotkeys-status",
                    value: "{previous}",
                    onchange: move |event| {
                        let host = previous_host.clone();
                        let (previous, next) = (event.value(), next_for_previous.clone());
                        spawn(async move { runtime::change_hotkey(&host, &previous, &next, Direction::Previous).await });
                    },
                    for value in build_keys() {
                        KeyOption { key: "{value}", value: value.clone(), lang }
                    }
                }
                label { r#for: "build-hotkey-next", "data-i18n": "settings.hotkeys.next", {text(lang, "settings.hotkeys.next").into_owned()} }
                select {
                    class: "lang-select",
                    id: "build-hotkey-next",
                    aria_describedby: "build-hotkeys-hint build-hotkeys-status",
                    value: "{next}",
                    onchange: move |event| {
                        let host = next_host.clone();
                        let (previous, next) = (previous_for_next.clone(), event.value());
                        spawn(async move { runtime::change_hotkey(&host, &previous, &next, Direction::Next).await });
                    },
                    for value in build_keys() {
                        KeyOption { key: "{value}", value: value.clone(), lang }
                    }
                }
            }
            p {
                class: "settings-status",
                id: "build-hotkeys-status",
                role: "status",
                aria_live: "polite",
                "data-i18n": hotkey_status,
                {hotkey_status.map(|key| text(lang, key).into_owned()).unwrap_or_default()}
            }
            // Without a build target the diagram has nothing to cycle through
            // and its buttons stay off once the cards are bound.
            div { class: "hotkey-diagram",
                button { r#type: "button", class: "hk-chip", id: "hk-cycle-prev", "data-i18n": "settings.overlay.diagram.previous", disabled: bound,
                    {text(lang, "settings.overlay.diagram.previous").into_owned()}
                }
                span { class: "hk-chain", "data-i18n": "settings.overlay.diagram.chain", {text(lang, "settings.overlay.diagram.chain").into_owned()} }
                button { r#type: "button", class: "hk-chip", id: "hk-cycle-next", "data-i18n": "settings.overlay.diagram.next", disabled: bound,
                    {text(lang, "settings.overlay.diagram.next").into_owned()}
                }
            }
            p { class: "settings-hint hk-example", "data-i18n": "settings.overlay.diagram.example", {text(lang, "settings.overlay.diagram.example").into_owned()} }
            div { class: "overlay-renderer settings-control-block", id: "overlay-renderer",
                label { class: "switch-row", r#for: "overlay-renderer-native",
                    input {
                        r#type: "checkbox",
                        role: "switch",
                        id: "overlay-renderer-native",
                        aria_describedby: "overlay-renderer-hint overlay-renderer-status",
                        aria_busy: native_busy.then_some("true"),
                        checked: native_on,
                        disabled: native_busy,
                        onchange: move |event| {
                            let host = native_host.clone();
                            let desired = event.checked();
                            spawn(async move { runtime::change_native(&host, desired).await });
                        },
                    }
                    span { "data-i18n": "settings.overlay.native", {label("settings.overlay.native", lang).into_owned()} }
                }
                p { class: "settings-hint", id: "overlay-renderer-hint", "data-i18n": "settings.overlay.nativeHint",
                    {label("settings.overlay.nativeHint", lang).into_owned()}
                }
                p {
                    class: "settings-status",
                    id: "overlay-renderer-status",
                    role: "status",
                    aria_live: "polite",
                    "data-i18n": native_status,
                    {native_status.map(|key| label(key, lang).into_owned()).unwrap_or_default()}
                }
            }
        }
    }
}
