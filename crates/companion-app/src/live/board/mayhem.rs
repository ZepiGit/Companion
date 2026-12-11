//! The Mayhem card (`renderLiveMayhem`, `renderPickedAugments`): the offer of
//! the running game with the Blitz tiers, or the picked augments after it.

use companion_core::i18n::Lang;
use companion_core::live_board::{MayhemRow, MayhemView};
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::remount::Remount;

#[component]
pub(crate) fn MayhemCard(hidden: bool, view: MayhemView, lang: Lang) -> Element {
    rsx! {
        section { class: "card", id: "live-mayhem", hidden,
            h2 {
                span { "data-i18n": "live.mayhemTitle", {i18n_ctx::tr(lang, "live.mayhemTitle").as_ref()} }
                " "
                span { id: "live-mayhem-mode", class: "tag", "{view.mode}" }
            }
            p { class: "settings-hint", "data-i18n": "live.augments.offer", {i18n_ctx::tr(lang, "live.augments.offer").as_ref()} }
            div { id: "live-mayhem-list", class: "mayhem-list",
                Remount { epoch: view.rows_epoch,
                    for row in view.rows.iter() {
                        match row {
                            MayhemRow::Hint(text) => rsx! { p { class: "settings-hint", "{text}" } },
                            MayhemRow::Head(text) => rsx! { div { class: "mayhem-champ-tiers-head", "{text}" } },
                            MayhemRow::Offer { tier, name, scope } => rsx! {
                                div { class: "maug-row",
                                    span { class: "tier-badge", "{tier}" }
                                    span { class: "maug-name", "{name}" }
                                    if let Some(scope) = scope {
                                        span { class: "settings-hint", "{scope}" }
                                    }
                                }
                            },
                            MayhemRow::Picked(name) => rsx! { div { class: "maug-row", "{name}" } },
                            MayhemRow::Sources { summary, base, rating } => rsx! {
                                details { class: "data-provenance",
                                    summary { "{summary}" }
                                    p { class: "settings-hint", "{base}" }
                                    if let Some(rating) = rating {
                                        p { "{rating}" }
                                    }
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}
