//! The matchup card (`renderLiveMatchups` → `mountMatchupsCard`): favored
//! opponents and counters of the lane, the role and the rank as the tag.
//! Each mount builds both sides anew; the signature gate keeps the
//! one-second ticks from mounting it again.

use companion_core::i18n::Lang;
use companion_core::live_board::MatchupsCard;
use companion_core::rec_model::MatchupSide;
use dioxus::prelude::*;

use crate::champs::detail::matchups::Side;
use crate::i18n_ctx;
use crate::remount::Remount;

/// One side of the grid: its verdict chip and the opponents listed under it.
#[component]
fn MatchupColumn(
    column_id: &'static str,
    list_id: &'static str,
    hidden: bool,
    chip_class: &'static str,
    label_key: &'static str,
    lang: Lang,
    renders: u64,
    side: Option<MatchupSide>,
) -> Element {
    rsx! {
        div { class: "live-matchup-side", id: column_id, hidden,
            span { class: chip_class, "data-i18n": label_key, {i18n_ctx::tr(lang, label_key).as_ref()} }
            div { id: list_id,
                if let Some(side) = side {
                    Remount { epoch: renders,
                        Side { side }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn MatchupsCardView(card: MatchupsCard, lang: Lang) -> Element {
    let favored = card.view.as_ref().map(|view| view.favored.clone());
    let counters = card.view.as_ref().map(|view| view.counters.clone());
    let meta = card
        .view
        .as_ref()
        .map(|view| view.meta.clone())
        .unwrap_or_default();
    let favored_hidden = favored.as_ref().is_some_and(|side| side.col_hidden);
    let counters_hidden = counters.as_ref().is_some_and(|side| side.col_hidden);
    rsx! {
        div { class: "live-card-title-row",
            h2 { "data-i18n": "rec.matchups", {i18n_ctx::tr(lang, "rec.matchups").as_ref()} }
            span { id: "live-matchup-meta", class: "tag", "{meta}" }
        }
        div { class: "live-matchup-grid",
            MatchupColumn {
                column_id: "live-col-favored",
                list_id: "live-favored",
                hidden: favored_hidden,
                chip_class: "verdict-chip verdict-favored",
                label_key: "live.favored",
                lang,
                renders: card.renders,
                side: favored,
            }
            div { class: "live-matchup-divider", "aria-hidden": "true" }
            MatchupColumn {
                column_id: "live-col-ctr",
                list_id: "live-counters",
                hidden: counters_hidden,
                chip_class: "verdict-chip verdict-unfavored",
                label_key: "live.counters",
                lang,
                renders: card.renders,
                side: counters,
            }
        }
    }
}
