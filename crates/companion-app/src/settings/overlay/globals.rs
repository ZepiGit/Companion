//! The global section above the cards: the master switch with its status,
//! the preflight checklist, the move and preview buttons, the opacity, the
//! build-target hotkeys with their diagram.

use companion_core::i18n::Lang;
use companion_core::overlay_cards::control::ActionKind;
use companion_core::overlay_cards::hold::Direction;
use companion_core::overlay_cards::model::{hotkey_selects, opacity};
use companion_core::overlay_cards::preflight::Row;
use companion_core::overlay_cards::registry::build_keys;
use dioxus::prelude::*;

use crate::settings::text;
use crate::state::AppState;

use super::hold::KeyOption;
use super::preview::HotkeyDiagram;
use super::{read_overlay, runtime, use_host, Disclosures};

/// The chip and sentence of one preflight row, or the empty placeholders
/// while the cards are unbound.
fn preflight_spans(row: Option<Row>, lang: Lang) -> Element {
    match row {
        Some(row) => rsx! {
            span { class: row.chip_class(), "data-i18n": row.chip_key(), {text(lang, row.chip_key()).into_owned()} }
            span { class: "preflight-text", {row.text(lang)} }
        },
        None => rsx! {
            span { class: "state-chip" }
            span { class: "preflight-text" }
        },
    }
}

/// Rolls the first hold row into view and focuses its mode select (the
/// preflight change button).
const HOLD_ROW_SCRIPT: &str = r#"await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
const row = document.querySelector('.hold-row[data-panel="panel"]');
row?.closest('[data-overlay-card]')?.scrollIntoView?.({ block: 'start' });
row?.querySelector('.hold-mode')?.focus({ preventScroll: true });
return null;"#;

/// The section `#overlay-globals`.
#[component]
pub fn Globals(hidden: bool, lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let mut disclosures = use_context::<Disclosures>().0;

    let (controls, flight, opacity_text, selects, hotkey_status) =
        read_overlay(&state, |model, store, ctx| {
            (
                model.control.view(ctx.in_game),
                bound.then(|| model.preflight(store, ctx.fullscreen_hint)),
                opacity(store),
                hotkey_selects(store),
                model.hotkey_status,
            )
        });
    let hidden_mark = hidden.then_some("1");
    let toggle_busy = controls.toggle_busy.then_some("true");
    let (previous, next) = selects;

    let master_host = host.clone();
    let opacity_host = host.clone();

    rsx! {
        section { class: "card overlay-globals", id: "overlay-globals", hidden, "data-search-hidden": hidden_mark,
            div { class: "overlay-display",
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
                            dioxus::core::spawn_forever(async move { runtime::change_master(&host, desired).await });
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
                        {preflight_spans(flight.map(|flight| flight.modules), lang)}
                    }
                    div { class: "preflight-row", id: "overlay-preflight-hold",
                        {preflight_spans(flight.map(|flight| flight.hold), lang)}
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
                                    let _ = dioxus::document::eval(HOLD_ROW_SCRIPT).await;
                                });
                            },
                            {text(lang, "settings.preflight.change").into_owned()}
                        }
                    }
                    div { class: "preflight-row", id: "overlay-preflight-fullscreen",
                        {preflight_spans(flight.map(|flight| flight.fullscreen), lang)}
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
                    ActionButton { id: "ov-move", label_key: controls.move_key, disabled: controls.move_disabled, kind: ActionKind::Move, lang }
                    ActionButton { id: "ov-preview", label_key: controls.preview_key, disabled: controls.preview_disabled, kind: ActionKind::Preview, lang }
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
                            dioxus::core::spawn_forever(async move { runtime::change_opacity(&host, &value).await });
                        },
                    }
                }
            }
            div { class: "overlay-hotkeys",
                h2 { "data-i18n": "settings.hotkeys.heading", {text(lang, "settings.hotkeys.heading").into_owned()} }
                p { class: "settings-hint", id: "build-hotkeys-hint", "data-i18n": "settings.hotkeys.hint", {text(lang, "settings.hotkeys.hint").into_owned()} }
                div { class: "hotkey-grid", aria_describedby: "build-hotkeys-hint",
                    HotkeySelect { id: "build-hotkey-previous", label_key: "settings.hotkeys.previous", value: previous.clone(), other: next.clone(), direction: Direction::Previous, lang }
                    HotkeySelect { id: "build-hotkey-next", label_key: "settings.hotkeys.next", value: next, other: previous, direction: Direction::Next, lang }
                }
                p {
                    class: "settings-status",
                    id: "build-hotkeys-status",
                    role: "status",
                    aria_live: "polite",
                    "data-i18n": hotkey_status,
                    {hotkey_status.map(|key| text(lang, key).into_owned()).unwrap_or_default()}
                }
                HotkeyDiagram { lang, bound }
            }
        }
    }
}

/// One of the paired control buttons (move / preview): asks for the
/// opposite of the shown state.
#[component]
fn ActionButton(
    id: &'static str,
    label_key: &'static str,
    disabled: bool,
    kind: ActionKind,
    lang: Lang,
) -> Element {
    let host = use_host();
    rsx! {
        button {
            r#type: "button",
            id,
            "data-i18n": label_key,
            disabled,
            onclick: move |_| {
                let host = host.clone();
                dioxus::core::spawn_forever(async move { runtime::change_action(&host, kind).await });
            },
            {text(lang, label_key).into_owned()}
        }
    }
}

/// One build-hotkey select with its label: `other` is the value the sibling
/// select shows, `direction` the select that changed.
#[component]
fn HotkeySelect(
    id: &'static str,
    label_key: &'static str,
    value: String,
    other: String,
    direction: Direction,
    lang: Lang,
) -> Element {
    let host = use_host();
    rsx! {
        label { r#for: id, "data-i18n": label_key, {text(lang, label_key).into_owned()} }
        select {
            class: "lang-select",
            id,
            aria_describedby: "build-hotkeys-hint build-hotkeys-status",
            value: "{value}",
            onchange: move |event| {
                let host = host.clone();
                let other = other.clone();
                let changed = event.value();
                dioxus::core::spawn_forever(async move {
                    let (previous, next) = match direction {
                        Direction::Previous => (changed, other),
                        Direction::Next => (other, changed),
                    };
                    runtime::change_hotkey(&host, &previous, &next, direction).await
                });
            },
            for value in build_keys() {
                KeyOption { key: "{value}", value: value.clone(), lang }
            }
        }
    }
}
