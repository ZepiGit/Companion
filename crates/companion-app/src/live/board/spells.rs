//! The spell card (`renderLiveSpellCombos`): the two most played combos.

use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::live_board::PanelView;
use dioxus::prelude::*;

use crate::champs::detail::items::ViewImg;
use crate::i18n_ctx;
use crate::remount::Remount;

#[component]
pub(crate) fn SpellsCard(panel: Rc<PanelView>, lang: Lang, mark: Element) -> Element {
    rsx! {
        h2 {
            span { "data-i18n": "live.spells", {i18n_ctx::tr(lang, "live.spells").as_ref()} }
            " "
            span { class: "tag", "data-i18n": "live.topCombos", {i18n_ctx::tr(lang, "live.topCombos").as_ref()} }
            {mark}
        }
        div { id: "live-spells",
            Remount { epoch: panel.renders,
                if !panel.spells.is_empty() {
                    div { class: "live-spell-list",
                        for combo in &panel.spells {
                            div { class: if combo.active { "live-spell-combo active" } else { "live-spell-combo" },
                                div { class: "live-spell-icons",
                                    for img in &combo.icons {
                                        ViewImg { img: img.clone() }
                                    }
                                }
                                div { class: "live-spell-copy",
                                    span { class: "live-spell-name", "{combo.names}" }
                                    span { class: "live-spell-note", "{combo.note}" }
                                }
                                div { class: "live-spell-stats",
                                    if let Some(pick) = &combo.pick {
                                        span { class: "live-spell-pick", "{pick}" }
                                    }
                                    if let Some(wr) = &combo.wr {
                                        span { class: "live-spell-wr", "{wr}" }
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
