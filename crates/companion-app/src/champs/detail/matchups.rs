//! The matchup card of the page (`#sec-matchups`, `renderSynergies`): favored
//! opponents and counters, at most four per side, the role and the rank as
//! the tag.

use companion_core::i18n::Lang;
use companion_core::rec_model::MatchupSide;
use dioxus::prelude::*;

use super::items::ViewImg;
use super::HideButton;
use crate::i18n_ctx;
use crate::remount::Remount;
use crate::state::AppState;

#[component]
pub(crate) fn MatchupsSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let hidden = page.applied.is_hidden("matchups");
    let view = page.matchups.clone();
    let generation = page.matchups_gen;
    drop(page);
    let (meta, favored, counters) = match view {
        Some(view) => (view.meta, Some(view.favored), Some(view.counters)),
        None => (String::new(), None, None),
    };
    rsx! {
        div { class: "rec-section", id: "sec-matchups", "data-elem": "matchups", hidden,
            HideButton { elem: "matchups", lang }
            div { class: "live-card-title-row",
                h3 { "data-i18n": "rec.matchups", {i18n_ctx::tr(lang, "rec.matchups").as_ref()} }
                span { id: "rec-matchup-meta", class: "tag", "{meta}" }
            }
            div { class: "live-matchup-grid",
                MatchupColumn {
                    col_id: "rec-col-favored",
                    list_id: "rec-favored",
                    chip_class: "verdict-chip verdict-favored",
                    chip_key: "live.favored",
                    side: favored,
                    generation,
                    lang,
                }
                div { class: "live-matchup-divider", "aria-hidden": "true" }
                MatchupColumn {
                    col_id: "rec-col-ctr",
                    list_id: "rec-counters",
                    chip_class: "verdict-chip verdict-unfavored",
                    chip_key: "live.counters",
                    side: counters,
                    generation,
                    lang,
                }
            }
        }
    }
}

/// One side of the matchup grid: the verdict chip and the list, hidden when
/// the side has no rows to show.
#[component]
fn MatchupColumn(
    col_id: &'static str,
    list_id: &'static str,
    chip_class: &'static str,
    chip_key: &'static str,
    side: Option<MatchupSide>,
    generation: u64,
    lang: Lang,
) -> Element {
    let hidden = side.as_ref().is_some_and(|side| side.col_hidden);
    rsx! {
        div {
            class: "live-matchup-side",
            id: col_id,
            hidden,
            span { class: chip_class, "data-i18n": "{chip_key}", {i18n_ctx::tr(lang, chip_key).as_ref()} }
            div { id: list_id,
                if let Some(side) = side {
                    Remount { epoch: generation,
                        Side { side }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn Side(side: MatchupSide) -> Element {
    rsx! {
        div { class: "live-matchup-list",
            for row in side.rows {
                div { class: "live-matchup-row",
                    ViewImg { img: row.img.clone() }
                    span { class: "live-matchup-copy",
                        span { class: "live-matchup-name", "{row.name}" }
                        span { class: "live-matchup-games", "{row.games}" }
                    }
                    span { class: "live-matchup-wr", "{row.wr}" }
                }
            }
        }
    }
}
