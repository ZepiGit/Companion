//! The build variants (`renderBuildVariantsInto` for `#rec-variants-list`):
//! one card per core row, the chosen one pressed; "Save as build" takes the
//! chosen variant.

use companion_core::i18n::Lang;
use companion_core::rec_model::HostView;
use dioxus::prelude::*;

use super::items::{IconRow, StatPaint};
use super::{actions, CardPaint, HideButton};
use crate::i18n_ctx;
use crate::state::AppState;

#[component]
pub fn VariantsSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let detail = state.data.champs.detail.clone();
    let page = detail.page.read();
    let hidden = page.applied.is_hidden("variants");
    let content = page.view.as_ref().map(|view| view.variants.clone());
    let selected = page.view.as_ref().map_or(0, |view| view.selected);
    let adopt_hidden = page.view.as_ref().is_none_or(|view| view.adopt_hidden);
    let data_state = page.sticky.data_state[0].clone();
    let selected_core = page.sticky.selected_core.clone();
    let generation = page.render_gen;
    drop(page);
    let adopt_state = state.clone();
    rsx! {
        section { class: "rec-section", id: "rec-variants-sec", "data-elem": "variants", hidden,
            HideButton { elem: "variants", lang }
            div { class: "rec-head",
                h3 { "data-i18n": "rec.variants", {i18n_ctx::tr(lang, "rec.variants").as_ref()} }
                button {
                    id: "rec-adopt",
                    class: "adopt-primary",
                    hidden: adopt_hidden,
                    "data-i18n": "rec.adopt",
                    onclick: move |_| actions::save_as_build(&adopt_state),
                    {i18n_ctx::tr(lang, "rec.adopt").as_ref()}
                }
            }
            div {
                id: "rec-variants-list",
                class: "build-variant-list",
                "data-data-state": data_state,
                "data-selected-core": selected_core,
                match content {
                    Some(HostView::Content(variants)) => rsx! {
                        for (index , card) in variants.cards.into_iter().enumerate() {
                            button {
                                key: "{generation}-{index}",
                                class: if index == selected { "build-variant primary" } else { "build-variant" },
                                "type": "button",
                                "aria-pressed": if index == selected { "true" } else { "false" },
                                onclick: {
                                    let detail = detail.clone();
                                    move |_| {
                                        let mut page = detail.page;
                                        let mut page = page.write();
                                        let page = &mut *page;
                                        if let Some(view) = page.view.as_mut() {
                                            view.select(&mut page.sticky, index);
                                        }
                                    }
                                },
                                span { class: "build-variant-head",
                                    span { class: "build-variant-name", "{card.name}" }
                                    if let Some(stat) = card.stat.clone() {
                                        StatPaint { stat }
                                    }
                                }
                                IconRow { parts: card.icons.clone() }
                            }
                        }
                    },
                    Some(HostView::Card(card)) => rsx! { CardPaint { card, lang } },
                    _ => rsx! {},
                }
            }
        }
    }
}
