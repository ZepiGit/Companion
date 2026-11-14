//! One overlay card: the preview, the title, the description, the switch with
//! its status and the disclosure with the card's details. The card paints
//! what `companion_core::overlay_cards` says about its record; the switch
//! changes go through `runtime::change_card`.

use companion_core::i18n::Lang;
use companion_core::overlay_cards::card::status_text;
use companion_core::overlay_cards::control::ActionKind;
use companion_core::overlay_cards::model::{
    inline_preview_text, label, opacity_percent, overlay_bg_color, OverlayModel,
};
use companion_core::overlay_cards::registry::{CardDef, CARDS, PREFIX};
use companion_core::prefs::keys as K;
use dioxus::html::Key;
use dioxus::prelude::*;

use crate::settings::{focus_element, text};
use crate::state::AppState;

use super::calibration::{JunglerDetails, LoadingDetails};
use super::hold::HoldBlock;
use super::illustration::Illustration;
use super::{read_overlay, runtime, use_host, Disclosures};

/// The card at `index` of the registry.
#[component]
pub fn OverlayCard(index: usize, hidden: bool, lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let mut disclosures = use_context::<Disclosures>().0;
    let def: &'static CardDef = &CARDS[index];
    let open = disclosures.read().get(index).copied().unwrap_or(false);

    let (view, status, jungle) = read_overlay(&state, |model, _, ctx| {
        let view = model.card_view(index);
        let status = status_text(&view, lang);
        let jungle = (def.external && bound).then(|| model.settings_view(ctx));
        (view, status, jungle)
    });

    let busy_attr = view.busy.then_some("true");
    let error = view.error.to_string();
    let title_id = def.title_id();
    let description_id = def.description_id();
    let status_id = def.status_id();
    let details_id = def.details_id();
    let customize_id = def.customize_id();
    let described_by = def.described_by();
    // The jungler's switch belongs to the tracker settings: its state and its
    // lock come from the settings view, not from the card record.
    let (checked, disabled) = match &jungle {
        Some(view) => (view.enabled_checked, view.switches_disabled),
        None if def.external => (false, true),
        None => (view.checked, view.disabled),
    };
    let toggle_host = host.clone();
    let hidden_mark = hidden.then_some("1");

    let toggle = move |event: Event<FormData>| {
        let desired = event.checked();
        let host = toggle_host.clone();
        spawn(async move {
            if def.external {
                runtime::change_jungle(&host, serde_json::json!({ "enabled": desired })).await;
            } else {
                runtime::change_card(&host, index, desired).await;
            }
        });
    };

    let close_target = customize_id.clone();
    let close_details = details_id.clone();
    let customize_target = customize_id.clone();
    let customize_details = details_id.clone();

    rsx! {
        section {
            class: "card overlay-card",
            id: def.root_id(),
            "data-overlay-card": def.id,
            "data-state": view.state,
            "data-error": error,
            aria_labelledby: "{title_id}",
            aria_busy: if def.external { busy_attr } else { None },
            hidden,
            "data-search-hidden": hidden_mark,
            figure { class: "settings-preview", aria_labelledby: def.caption_id,
                Illustration { kind: def.kind, lang }
                figcaption { id: def.caption_id,
                    span { "data-i18n": "settings.preview.illustrative", {text(lang, "settings.preview.illustrative").into_owned()} }
                    " — "
                    span { "data-i18n": def.caption_key, {text(lang, def.caption_key).into_owned()} }
                }
            }
            h2 { id: "{title_id}", "data-i18n": def.title_key, {text(lang, def.title_key).into_owned()} }
            p { class: "overlay-card-description", id: "{description_id}", "data-i18n": def.description_key,
                {text(lang, def.description_key).into_owned()}
            }
            div { class: "overlay-card-actions",
                label { class: "switch-row", r#for: def.toggle_id,
                    input {
                        r#type: "checkbox",
                        role: "switch",
                        id: def.toggle_id,
                        aria_describedby: "{described_by}",
                        aria_labelledby: "{title_id}",
                        aria_busy: if def.external { None } else { busy_attr },
                        title: if !def.external && view.failed_title { Some(label(&format!("{PREFIX}failed"), lang).into_owned()) } else { None },
                        "data-i18n-title": if !def.external && view.failed_title { Some(format!("{PREFIX}failed")) } else { None },
                        checked,
                        disabled,
                        onchange: toggle,
                    }
                    span { "data-i18n": def.switch_key, {text(lang, def.switch_key).into_owned()} }
                }
                p { class: "overlay-card-status", id: "{status_id}", role: "status", aria_live: "polite", {status} }
                button {
                    r#type: "button",
                    class: "overlay-card-customize",
                    id: "{customize_id}",
                    "data-i18n": "settings.overlay.cards.customize",
                    aria_controls: "{details_id}",
                    aria_expanded: if open { "true" } else { "false" },
                    onclick: move |_| {
                        // Closing from inside the details hands the focus back first:
                        // a hidden element cannot keep it.
                        if open {
                            hand_focus_back(&customize_details, &customize_target);
                        }
                        let mut open_flags = disclosures.write();
                        if let Some(flag) = open_flags.get_mut(index) {
                            *flag = !open;
                        }
                    },
                    {label(&format!("{PREFIX}customize"), lang).into_owned()}
                }
            }
            if def.external {
                p { class: "settings-hint", id: "jungle-enabled-hint", "data-i18n": "jungle.enableHint",
                    {text(lang, "jungle.enableHint").into_owned()}
                }
                p {
                    class: "settings-hint",
                    id: "jungle-status",
                    role: "status",
                    aria_live: "polite",
                    {jungle.as_ref().map(|view| view.status.clone()).unwrap_or_default()}
                }
            }
            if let Some(hint) = def.hint {
                p { class: "settings-hint", id: hint.id, "data-i18n": hint.key, {text(lang, hint.key).into_owned()} }
            }
            div {
                class: "overlay-card-details",
                id: "{details_id}",
                hidden: !open,
                onkeydown: move |event| {
                    if event.key() == Key::Escape && open {
                        event.prevent_default();
                        event.stop_propagation();
                        let mut open_flags = disclosures.write();
                        if let Some(flag) = open_flags.get_mut(index) {
                            *flag = false;
                        }
                        focus_element(&close_target);
                        let _ = &close_details;
                    }
                },
                CardDetails { index, lang, bound }
            }
        }
    }
}

/// Moves the focus to the disclosure button when it sits inside the details
/// that are about to hide.
fn hand_focus_back(details_id: &str, button_id: &str) {
    let script = format!(
        "const details = document.getElementById({}); \
         if (details && details.contains(document.activeElement)) document.getElementById({})?.focus();",
        serde_json::to_string(details_id).expect("a string serializes"),
        serde_json::to_string(button_id).expect("a string serializes"),
    );
    let _ = dioxus::document::eval(&script);
}

/// The details of one card.
#[component]
fn CardDetails(index: usize, lang: Lang, bound: bool) -> Element {
    match CARDS[index].id {
        "items" => rsx! { ItemsDetails { lang, bound } },
        "skills" => rsx! { HoldBlock { panel: "skills", lang, bound } },
        "itemdiff" => rsx! { HoldBlock { panel: "itemdiff", lang, bound } },
        "timers" => rsx! { TimersDetails { lang, bound } },
        "inhibitors" => rsx! { InhibitorsDetails { lang, bound } },
        "augments" => rsx! {
            p { class: "settings-hint", id: "mayhem-status", role: "status", aria_live: "polite" }
        },
        "loadscreen" => rsx! { LoadingDetails { lang, bound } },
        "jungler" => rsx! { JunglerDetails { lang, bound } },
        "wards" => rsx! { WardsDetails { lang, bound } },
        "aram-heal" => rsx! { AramHealDetails { lang, bound } },
        "jungle-route" => rsx! { HoldBlock { panel: "jungle-route", lang, bound } },
        other => unreachable!("a card without details: {other}"),
    }
}

#[component]
fn ItemsDetails(lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let (mode, preview) = {
        let prefs = state.prefs();
        let store = prefs.read();
        let mode = store
            .get(K::OVERLAY_ITEM_MODE_V1)
            .filter(|mode| !mode.is_empty())
            .unwrap_or("name")
            .to_owned();
        // The preview box stays empty until the cards are bound. Without a
        // build target it shows a sample at the stored opacity.
        let preview = bound.then(|| {
            let percent = opacity_percent(&store);
            (
                overlay_bg_color(percent),
                inline_preview_text(&store, lang),
                text(lang, "settings.previewSample").into_owned(),
                companion_core::overlay_cards::loadscreen::js_number(percent),
            )
        });
        (mode, preview)
    };
    let choose = |value: &'static str| {
        let host = host.clone();
        move |event: Event<FormData>| {
            if event.checked() {
                let host = host.clone();
                spawn(async move { runtime::change_item_mode(&host, value).await });
            }
        }
    };
    rsx! {
        div { class: "mode-row",
            span { class: "mode-label", "data-i18n": "settings.itemDisplay", {text(lang, "settings.itemDisplay").into_owned()} }
            label { class: "switch-row",
                input { r#type: "radio", name: "ovitem", value: "name", checked: bound && mode == "name", onchange: choose("name") }
                span { "data-i18n": "settings.itemName", {text(lang, "settings.itemName").into_owned()} }
            }
            label { class: "switch-row",
                input { r#type: "radio", name: "ovitem", value: "icon", checked: bound && mode == "icon", onchange: choose("icon") }
                span { "data-i18n": "settings.itemIcon", {text(lang, "settings.itemIcon").into_owned()} }
            }
        }
        match preview {
            Some((background, _, sample, percent)) => rsx! {
                div { class: "ov-inline-preview", id: "overlay-inline-preview", style: "background-color: {background};",
                    div { class: "live-buy-target",
                        div { class: "live-buy-main",
                            div { class: "live-buy-name-row",
                                span { class: "ov-prev-name", "{sample}" }
                            }
                            div { class: "live-gold-track",
                                span { style: "transform: scaleX(0.6);" }
                            }
                        }
                    }
                    p { class: "settings-hint ov-prev-note", "★ {sample} · {percent}%" }
                }
            },
            None => rsx! { div { class: "ov-inline-preview", id: "overlay-inline-preview" } },
        }
        HoldBlock { panel: "panel", lang, bound }
    }
}

#[component]
fn TimersDetails(lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let disabled = bound
        && read_overlay(&state, |model: &OverlayModel, _, ctx| {
            !model.control.can_change(ActionKind::Move, ctx.in_game)
        });
    rsx! {
        button {
            r#type: "button",
            id: "minimap-mode",
            "data-i18n": "minimap.open",
            disabled,
            onclick: move |_| {
                let host = host.clone();
                spawn(async move { runtime::change_action(&host, ActionKind::Move).await });
            },
            {text(lang, "minimap.open").into_owned()}
        }
        HoldBlock { panel: "timers", lang, bound }
    }
}

#[component]
fn InhibitorsDetails(lang: Lang, bound: bool) -> Element {
    rsx! {
        p { class: "settings-hint", "data-i18n": "overlay.inhibitors.limitations", {text(lang, "overlay.inhibitors.limitations").into_owned()} }
        HoldBlock { panel: "inhibitors", lang, bound }
    }
}

#[component]
fn WardsDetails(lang: Lang, bound: bool) -> Element {
    rsx! {
        p { class: "settings-hint", "data-i18n": "overlay.wards.hint", {text(lang, "overlay.wards.hint").into_owned()} }
        p { class: "settings-hint", "data-i18n": "overlay.wards.limitations", {text(lang, "overlay.wards.limitations").into_owned()} }
        HoldBlock { panel: "wards", lang, bound }
    }
}

/// The heal card: the timing assumption, the hint that the numbers use the
/// timers hold, the calibration shortcut and the relic status. It has no hold
/// row of its own.
#[component]
fn AramHealDetails(lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let facts = state.overlay.facts();
    let (open_disabled, relic_status) = if bound {
        read_overlay(&state, |model, _, ctx| {
            (
                model.control.view(ctx.in_game).relic_open_disabled,
                model.relic.status_text(lang, ctx.now_ms),
            )
        })
    } else {
        (true, String::new())
    };
    let _ = facts;
    rsx! {
        p { class: "settings-hint", "data-i18n": "relic.assumption", {text(lang, "relic.assumption").into_owned()} }
        p { class: "settings-hint", "data-i18n": "relic.holdHint", {text(lang, "relic.holdHint").into_owned()} }
        button {
            r#type: "button",
            id: "relic-open-minimap",
            "data-i18n": "relic.calibrate",
            disabled: open_disabled,
            onclick: move |_| {
                let host = host.clone();
                spawn(async move { runtime::open_calibration(&host).await });
            },
            {text(lang, "relic.calibrate").into_owned()}
        }
        p { class: "settings-hint", id: "relic-status", role: "status", aria_live: "polite", {relic_status} }
    }
}
