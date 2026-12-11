//! The rune card (`renderRunesInto($("live-runes"), rec, $("live-rune-head"))`):
//! the page tabs in the card's title row and the page that shows. A render
//! builds both hosts anew; a tab builds only the page anew.

use companion_core::i18n::Lang;
use companion_core::live_board::PanelView;
use dioxus::prelude::*;

use super::CardAction;
use crate::champs::detail::items::ViewImg;
use crate::champs::detail::runes::RunePage;
use crate::i18n_ctx;
use crate::remount::Remount;

#[component]
pub(crate) fn RunesCard(
    panel: PanelView,
    lang: Lang,
    on_action: EventHandler<CardAction>,
) -> Element {
    let runes = panel.runes.clone();
    let epoch = panel.runes_renders;
    rsx! {
        div { class: "live-card-title-row",
            h2 { "data-i18n": "live.runes", {i18n_ctx::tr(lang, "live.runes").as_ref()} }
            span { id: "live-rune-head", class: "rune-head-slot",
                Remount { epoch,
                    if let Some(tabs) = runes.tabs.clone() {
                        div { class: "rune-combos",
                            for (index , tab) in tabs.into_iter().enumerate() {
                                button {
                                    class: if index == runes.shown { "loadout-keychip active" } else { "loadout-keychip" },
                                    "type": "button",
                                    "aria-pressed": if index == runes.shown { "true" } else { "false" },
                                    onclick: move |_| on_action.call(CardAction::RunePage(index)),
                                    if let Some(icon) = tab.icon.clone() {
                                        ViewImg { img: icon }
                                    }
                                    if tab.wr.is_some() || tab.games.is_some() {
                                        div { class: "k-col",
                                            if let Some(wr) = tab.wr.clone() {
                                                span { class: "wr", "{wr}" }
                                            }
                                            if let Some(games) = tab.games.clone() {
                                                span { class: "games", "{games}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        div { id: "live-runes",
            if let Some(page) = runes.page.clone() {
                Remount { epoch: format!("{epoch}-{}", runes.builds),
                    RunePage { page }
                }
            }
        }
    }
}
