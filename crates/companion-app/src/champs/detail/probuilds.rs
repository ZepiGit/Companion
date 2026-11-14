//! The ProBuilds list of the page (`renderProBuilds` into `#rec-probuilds`):
//! six rows at first, the static toggle shows all of them, an accordion
//! detail per row and "★ Favorit" per match. The rows are the builds tab's
//! rows; the list is built when the answer renders, with the clock, the
//! language and the catalog of that moment.

use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::rec_model::ProArea;
use companion_ipc::payloads::ProBuildsResponse;
use dioxus::prelude::*;

use super::{actions, CardPaint, HideButton};
use crate::builds::probuilds_card::ProList;
use crate::builds::Shared;
use crate::i18n_ctx;
use crate::remount::Remount;
use crate::state::AppState;

#[component]
pub fn ProBuildsSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let detail = state.data.champs.detail.clone();
    let page = detail.page.read();
    let hidden = page.applied.is_hidden("probuilds");
    let area = page.pro.clone();
    let toggle = page.pro_toggle;
    let generation = page.pro_gen;
    drop(page);
    let expanded = toggle.is_some_and(|toggle| toggle.expanded);
    let toggle_hidden = toggle.is_none_or(|toggle| toggle.hidden());
    let toggle_detail = detail.clone();
    rsx! {
        div { class: "rec-section", "data-elem": "probuilds", hidden,
            HideButton { elem: "probuilds", lang }
            h3 { span { "data-i18n": "rec.probuilds", {i18n_ctx::tr(lang, "rec.probuilds").as_ref()} } }
            div { id: "rec-probuilds", class: if expanded { Some("is-expanded") } else { None },
                match area {
                    ProArea::Empty => rsx! {},
                    ProArea::Card(card) => rsx! { CardPaint { card, lang } },
                    ProArea::Ready { response, rendered_at_ms, lang: drawn } => rsx! {
                        Remount { epoch: generation,
                            ProRows { response: response.clone(), now_ms: rendered_at_ms, lang: drawn, expanded }
                        }
                    },
                }
            }
            button {
                "type": "button",
                id: "rec-probuilds-toggle",
                class: "mini pb-list-toggle",
                hidden: toggle_hidden,
                "aria-controls": "rec-probuilds",
                "aria-expanded": if expanded { "true" } else { "false" },
                onclick: move |_| {
                    let mut page = toggle_detail.page;
                    page.write().toggle_pro();
                    let collapsed = page.peek().pro_toggle.is_some_and(|toggle| !toggle.expanded);
                    if collapsed {
                        // Collapsing scrolls the list back to its top.
                        spawn(async {
                            let _ = dioxus::document::eval(
                                "const list = document.getElementById('rec-probuilds'); if (list) list.scrollTop = 0;",
                            )
                            .await;
                        });
                    }
                },
                span { "data-i18n": "rec.probuildsExpand", hidden: expanded, {i18n_ctx::tr(lang, "rec.probuildsExpand").as_ref()} }
                span { "data-i18n": "rec.probuildsCollapse", hidden: !expanded, {i18n_ctx::tr(lang, "rec.probuildsCollapse").as_ref()} }
            }
        }
    }
}

/// The rows of one answer. The headers take the catalog when the rows are
/// built and keep it; a row's detail takes the catalog of its first opening.
#[component]
fn ProRows(response: ProBuildsResponse, now_ms: u64, lang: Lang, expanded: bool) -> Element {
    let state = use_context::<AppState>();
    let assets = use_hook(|| Shared(Rc::new(state.data.static_data.state.peek().assets())));
    let snapshot: Shared<Assets> = assets.clone();
    let detail = state.data.champs.detail.clone();
    let open = *detail.pro_open.read();
    let matches = response.matches.clone();
    let favorite_state = state.clone();
    // A row's detail is built on its first opening with the catalog of then.
    let detail_state = state.clone();
    let favorites = matches.clone();
    rsx! {
        ProList {
            matches,
            now_ms,
            lang,
            assets: snapshot,
            detail_assets: move |_| Shared(Rc::new(detail_state.data.static_data.state.peek().assets())),
            generation: 0,
            expanded,
            open,
            on_toggle: move |index: usize| {
                let mut open = detail.pro_open;
                let next = if *open.peek() == Some(index) { None } else { Some(index) };
                open.set(next);
            },
            on_favorite: move |index: usize| {
                if let Some(m) = favorites.get(index) {
                    actions::save_pro_favorite(&favorite_state, m);
                }
            },
        }
    }
}
