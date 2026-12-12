//! The fullscreen card: information only, no switch, no hold row and no
//! disclosure. Its three buttons stand for the buttons of the game-config
//! card and run the same flow when clicked; nothing writes `game.cfg` before
//! a click.

use companion_core::i18n::Lang;
use companion_core::overlay_cards::illustration::Kind;
use companion_core::overlay_cards::registry::FULLSCREEN;
use dioxus::prelude::*;

use crate::settings::app::{start_config_action, use_config_gate};
use crate::settings::game_config::ConfigAction;
use crate::settings::{text, SettingsSignals};
use crate::state::AppState;

use super::card::PreviewFigure;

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

    rsx! {
        section {
            class: "card overlay-card",
            id: FULLSCREEN.root_id,
            "data-overlay-card": "fullscreen",
            "data-overlay-info": "true",
            aria_labelledby: FULLSCREEN.title_id,
            hidden,
            "data-search-hidden": hidden_mark,
            h3 { id: FULLSCREEN.title_id, "data-i18n": FULLSCREEN.title_key, {text(lang, FULLSCREEN.title_key).into_owned()} }
            p { class: "overlay-card-description", "data-i18n": "fullscreen.description", {text(lang, "fullscreen.description").into_owned()} }
            PreviewFigure { kind: Kind::Fullscreen, caption_id: FULLSCREEN.caption_id, caption_key: "fullscreen.preview", lang }
            p { class: "settings-hint", id: "fullscreen-limit", "data-i18n": "fullscreen.limit", {text(lang, "fullscreen.limit").into_owned()} }
            p { class: "settings-hint", id: "fullscreen-restart", "data-i18n": "fullscreen.restart", {text(lang, "fullscreen.restart").into_owned()} }
            div { class: "settings-actions settings-control-block",
                // Each proxy stands for the game-config button of its action, in
                // registry order; the pairing is written out so a registry edit
                // cannot silently reassign an action.
                for (proxy, action) in [
                    (FULLSCREEN.proxies[0], ConfigAction::Check),
                    (FULLSCREEN.proxies[1], ConfigAction::Apply),
                    (FULLSCREEN.proxies[2], ConfigAction::Restore),
                ] {
                    {
                        let state = state.clone();
                        let gate = gate.clone();
                        rsx! {
                            button {
                                key: "{proxy.id}",
                                r#type: "button",
                                class: proxy.class,
                                id: proxy.id,
                                "data-i18n": proxy.key,
                                aria_describedby: proxy.described_by,
                                aria_busy: busy_attr,
                                disabled: !(bound && !busy),
                                onclick: move |_| start_config_action(state.clone(), signals, gate.clone(), action),
                                {text(lang, proxy.key).into_owned()}
                            }
                        }
                    }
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
