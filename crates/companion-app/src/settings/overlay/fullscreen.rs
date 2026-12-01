//! The fullscreen card: information only, no switch, no hold row and no
//! disclosure. Its three buttons stand for the buttons of the game-config
//! card and run the same flow when clicked; nothing writes `game.cfg` before
//! a click.

use companion_core::i18n::Lang;
use companion_core::overlay_cards::illustration::Kind;
use companion_core::overlay_cards::registry::{Proxy, FULLSCREEN};
use dioxus::prelude::*;

use crate::settings::app::{start_config_action, use_config_gate};
use crate::settings::game_config::ConfigAction;
use crate::settings::{text, SettingsSignals};
use crate::state::AppState;

use super::illustration::Illustration;

/// The info card `#overlay-card-fullscreen`.
#[component]
pub fn FullscreenCard(hidden: bool, lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let signals = use_context::<SettingsSignals>();
    let gate = use_config_gate();
    let busy = *signals.config_busy.read();
    let status = signals.config_status.read().render(lang);
    let busy_attr = busy.then_some("true");
    let hidden_mark = hidden.then_some("1");
    let actions = [
        ConfigAction::Check,
        ConfigAction::Apply,
        ConfigAction::Restore,
    ];

    rsx! {
        section {
            class: "card overlay-card",
            id: FULLSCREEN.root_id,
            "data-overlay-card": "fullscreen",
            "data-overlay-info": "true",
            aria_labelledby: FULLSCREEN.title_id,
            hidden,
            "data-search-hidden": hidden_mark,
            figure { class: "settings-preview", aria_labelledby: FULLSCREEN.caption_id,
                Illustration { kind: Kind::Fullscreen, lang }
                figcaption { id: FULLSCREEN.caption_id,
                    span { "data-i18n": "settings.preview.illustrative", {text(lang, "settings.preview.illustrative").into_owned()} }
                    " — "
                    span { "data-i18n": "fullscreen.preview", {text(lang, "fullscreen.preview").into_owned()} }
                }
            }
            h3 { id: FULLSCREEN.title_id, "data-i18n": FULLSCREEN.title_key, {text(lang, FULLSCREEN.title_key).into_owned()} }
            p { class: "overlay-card-description", "data-i18n": "fullscreen.description", {text(lang, "fullscreen.description").into_owned()} }
            p { class: "settings-hint", id: "fullscreen-limit", "data-i18n": "fullscreen.limit", {text(lang, "fullscreen.limit").into_owned()} }
            p { class: "settings-hint", id: "fullscreen-restart", "data-i18n": "fullscreen.restart", {text(lang, "fullscreen.restart").into_owned()} }
            div { class: "settings-actions settings-control-block",
                for (proxy, action) in FULLSCREEN.proxies.into_iter().zip(actions) {
                    {proxy_button(proxy, action, lang, bound && !busy, busy_attr, state.clone(), signals, gate.clone())}
                }
            }
            p {
                class: "overlay-card-status",
                id: "fullscreen-action-status",
                role: "status",
                aria_live: "polite",
                aria_busy: busy_attr,
                {status}
            }
        }
    }
}

/// One proxy button. It is off until the cards are bound and while the real
/// button is busy; its click is the click of the real button.
#[allow(clippy::too_many_arguments)]
fn proxy_button(
    proxy: Proxy,
    action: ConfigAction,
    lang: Lang,
    enabled: bool,
    busy: Option<&'static str>,
    state: AppState,
    signals: SettingsSignals,
    gate: std::rc::Rc<companion_core::settings_model::BusyGate>,
) -> Element {
    rsx! {
        button {
            key: "{proxy.id}",
            r#type: "button",
            class: proxy.class,
            id: proxy.id,
            "data-i18n": proxy.key,
            aria_describedby: proxy.described_by,
            aria_busy: busy,
            disabled: !enabled,
            onclick: move |_| start_config_action(state.clone(), signals, gate.clone(), action),
            {text(lang, proxy.key).into_owned()}
        }
    }
}
