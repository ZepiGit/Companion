//! The matchup card of the page (`#sec-matchups`, `renderSynergies`): favored
//! opponents and counters, at most four per side, the role and the rank as
//! the tag.

use companion_core::i18n::Lang;
use companion_core::rec_model::MatchupSide;
use dioxus::prelude::*;

use super::items::ViewImg;
use super::HideButton;
use crate::i18n_ctx;
use crate::state::AppState;

#[component]
pub fn MatchupsSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let hidden = page.applied.is_hidden("matchups");
    let view = page.matchups.clone();
    let generation = page.matchups_gen;
    drop(page);
    let meta = view
        .as_ref()
        .map(|view| view.meta.clone())
        .unwrap_or_default();
    let favored = view.as_ref().map(|view| view.favored.clone());
    let counters = view.as_ref().map(|view| view.counters.clone());
    rsx! {
        div { class: "rec-section", id: "sec-matchups", "data-elem": "matchups", hidden,
            HideButton { elem: "matchups", lang }
            div { class: "live-card-title-row",
                h3 { "data-i18n": "rec.matchups", {i18n_ctx::tr(lang, "rec.matchups").as_ref()} }
                span { id: "rec-matchup-meta", class: "tag", "{meta}" }
            }
            div { class: "live-matchup-grid",
                div {
                    class: "live-matchup-side",
                    id: "rec-col-favored",
                    hidden: favored.as_ref().is_some_and(|side| side.col_hidden),
                    span { class: "verdict-chip verdict-favored", "data-i18n": "live.favored", {i18n_ctx::tr(lang, "live.favored").as_ref()} }
                    div { id: "rec-favored",
                        if let Some(side) = favored.clone() {
                            for generation in [generation] {
                                Side { key: "{generation}", side: side.clone() }
                            }
                        }
                    }
                }
                div { class: "live-matchup-divider", "aria-hidden": "true" }
                div {
                    class: "live-matchup-side",
                    id: "rec-col-ctr",
                    hidden: counters.as_ref().is_some_and(|side| side.col_hidden),
                    span { class: "verdict-chip verdict-unfavored", "data-i18n": "live.counters", {i18n_ctx::tr(lang, "live.counters").as_ref()} }
                    div { id: "rec-counters",
                        if let Some(side) = counters.clone() {
                            for generation in [generation] {
                                Side { key: "{generation}", side: side.clone() }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Side(side: MatchupSide) -> Element {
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
