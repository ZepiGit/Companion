//! The matchup card (`renderLiveMatchups` → `mountMatchupsCard`): favored
//! opponents and counters of the lane, the role and the rank as the tag.
//! Each mount builds both sides anew; the signature gate keeps the
//! one-second ticks from mounting it again.

use companion_core::i18n::Lang;
use companion_core::live_board::MatchupsCard;
use dioxus::prelude::*;

use crate::champs::detail::matchups::Side;
use crate::i18n_ctx;
use crate::remount::Remount;

#[component]
pub fn MatchupsCardView(card: MatchupsCard, lang: Lang) -> Element {
    let view = card.view.clone();
    let meta = view
        .as_ref()
        .map(|view| view.meta.clone())
        .unwrap_or_default();
    let favored_hidden = view.as_ref().is_some_and(|view| view.favored.col_hidden);
    let counters_hidden = view.as_ref().is_some_and(|view| view.counters.col_hidden);
    rsx! {
        div { class: "live-card-title-row",
            h2 { "data-i18n": "rec.matchups", {i18n_ctx::tr(lang, "rec.matchups").as_ref()} }
            span { id: "live-matchup-meta", class: "tag", "{meta}" }
        }
        div { class: "live-matchup-grid",
            div { class: "live-matchup-side", id: "live-col-favored", hidden: favored_hidden,
                span { class: "verdict-chip verdict-favored", "data-i18n": "live.favored", {i18n_ctx::tr(lang, "live.favored").as_ref()} }
                div { id: "live-favored",
                    if let Some(view) = view.clone() {
                        Remount { epoch: card.renders,
                            Side { side: view.favored.clone() }
                        }
                    }
                }
            }
            div { class: "live-matchup-divider", "aria-hidden": "true" }
            div { class: "live-matchup-side", id: "live-col-ctr", hidden: counters_hidden,
                span { class: "verdict-chip verdict-unfavored", "data-i18n": "live.counters", {i18n_ctx::tr(lang, "live.counters").as_ref()} }
                div { id: "live-counters",
                    if let Some(view) = view {
                        Remount { epoch: card.renders,
                            Side { side: view.counters.clone() }
                        }
                    }
                }
            }
        }
    }
}
