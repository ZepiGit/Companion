//! One hold row: the note about the hold-to-show behaviour and the two
//! selects of a panel — always visible, or only while a chosen key is held.
//! The values live in `overlayHold_v1`; the polled keys follow them (the
//! panel's effect watches the stored text).

use companion_core::i18n::Lang;
use companion_core::overlay_cards::hold::HoldDoc;
use companion_core::overlay_cards::model::key_label;
use companion_core::overlay_cards::registry::{
    card_index, mode_label_key, HOLD_KEYS, HOLD_MODES, HOLD_ROWS,
};
use companion_core::prefs::keys as K;
use dioxus::prelude::*;

use crate::settings::text;
use crate::state::AppState;

use super::host::AppHost;
use super::runtime;

/// The hold row of `panel`, with the note above it.
#[component]
pub fn HoldBlock(panel: &'static str, lang: Lang, bound: bool, key_only: bool) -> Element {
    let state = use_context::<AppState>();
    let host = super::use_host();
    let row = HOLD_ROWS
        .iter()
        .find(|row| row.panel == panel)
        .expect("every hold panel is in the registry");
    let card = card_index(row.card).expect("a hold row sits in a card");
    // The selects show their defaults until the cards are bound.
    let (mode, key) = if bound {
        let prefs = state.prefs();
        let store = prefs.read();
        let config = HoldDoc::read(store.get(K::OVERLAY_HOLD_V1)).0.config(panel);
        (config.mode, config.key)
    } else {
        // The defaults of an empty document, as the core reads them.
        let config = HoldDoc::read(None).0.config(panel);
        (config.mode, config.key)
    };
    let label_id = row.label_id();
    let key_disabled = !key_only && mode != "hold";

    let mode_host: AppHost = host.clone();
    let mode_key = key.clone();
    let key_host: AppHost = host;
    let key_mode = mode.clone();

    rsx! {
        p { class: "settings-hint", "data-i18n": if key_only { "overlay.hold.heading" } else { "overlay.hold.desc" }, {text(lang, if key_only { "overlay.hold.heading" } else { "overlay.hold.desc" }).into_owned()} }
        div { class: "hold-row", "data-panel": panel,
            span { class: "hold-name", id: "{label_id}", "data-i18n": row.title_key, {text(lang, row.title_key).into_owned()} }
            if !key_only {
                select {
                    class: "hold-mode",
                    aria_labelledby: "{label_id}",
                    value: "{mode}",
                    onchange: move |event| {
                        let host = mode_host.clone();
                        let mode = event.value();
                        let key = mode_key.clone();
                        dioxus::core::spawn_forever(async move { runtime::change_hold(&host, card, panel, &mode, &key).await });
                    },
                    for value in HOLD_MODES {
                        option { key: "{value}", value, "data-i18n": mode_label_key(value).unwrap_or_default(),
                            {text(lang, mode_label_key(value).unwrap_or_default()).into_owned()}
                        }
                    }
                }
            }
            select {
                class: "hold-key",
                aria_labelledby: "{label_id}",
                value: "{key}",
                disabled: key_disabled,
                onchange: move |event| {
                    let host = key_host.clone();
                    let key = event.value();
                    let mode = key_mode.clone();
                    dioxus::core::spawn_forever(async move { runtime::change_hold(&host, card, panel, &mode, &key).await });
                },
                for value in HOLD_KEYS {
                    KeyOption { key: "{value}", value, lang }
                }
            }
        }
    }
}

/// One option of a key select: the named keys have their own translation,
/// the rest show their name (the `data-i18n` attribute only where a
/// translation exists).
#[component]
pub fn KeyOption(value: String, lang: Lang) -> Element {
    let label = key_label(&value, lang);
    match companion_core::overlay_cards::registry::key_label_key(&value) {
        Some(key) => rsx! { option { value: "{value}", "data-i18n": key, {label} } },
        None => rsx! { option { value: "{value}", {label} } },
    }
}
