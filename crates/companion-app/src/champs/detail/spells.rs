//! The summoner spells (`renderSpellsInto`): one framed row per pair with the
//! icons, the names, the win rate and the game count.

use companion_core::i18n::Lang;
use companion_core::rec_model::HostView;
use dioxus::prelude::*;

use super::items::{ViewImg, WrGames};
use super::{CardPaint, HideButton};
use crate::i18n_ctx;
use crate::state::AppState;

#[component]
pub(crate) fn SpellsSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let hidden = page.applied.is_hidden("spells");
    let content = page.view.as_ref().map(|view| view.spells.clone());
    let rows_class = page.sticky.spell_rows;
    let generation = page.render_gen;
    drop(page);
    rsx! {
        section { class: "rec-section", "data-elem": "spells", hidden,
            HideButton { elem: "spells", lang }
            h3 { "data-i18n": "rec.spells", {i18n_ctx::tr(lang, "rec.spells").as_ref()} }
            div {
                id: "rec-spells",
                class: if rows_class { Some("loadout-spellrows") } else { None },
                match content {
                    Some(HostView::Content(rows)) => rsx! {
                        for (index , row) in rows.into_iter().enumerate() {
                            div { key: "{generation}-{index}", class: "spell-row loadout-spells",
                                div { class: "spell-icons",
                                    for img in row.icons.clone() {
                                        ViewImg { img }
                                    }
                                }
                                if let Some(label) = row.label.clone() {
                                    span { class: "spell-label", "{label}" }
                                }
                                WrGames { wr: row.wr.clone(), games: row.games.clone() }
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
