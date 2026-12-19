//! The skill card (`renderSkillsInto($("live-skills"), rec, champ,
//! $("live-skill-head"))`): the statistics chip and the priority sentence in
//! the title row, the chain and the 18 × 4 grid, or the no-data card.

use companion_core::i18n::Lang;
use companion_core::live_board::{PanelView, SkillsHost};
use dioxus::prelude::*;
use std::rc::Rc;

use crate::champs::detail::skills::SkillGrid;
use crate::champs::detail::CardPaint;
use crate::i18n_ctx;
use crate::remount::Remount;

#[component]
pub(crate) fn SkillsCard(panel: Rc<PanelView>, lang: Lang, mark: Element) -> Element {
    let epoch = panel.renders;
    rsx! {
        div { class: "live-card-title-row",
            h2 {
                span { "data-i18n": "live.abilityOrder", {i18n_ctx::tr(lang, "live.abilityOrder").as_ref()} }
                {mark}
            }
            span { id: "live-skill-head", class: "skill-head-slot",
                Remount { epoch,
                    if let SkillsHost::Grid(skills) = &panel.skills {
                        if let Some((wr, games)) = &skills.head.chip {
                            div { class: "loadout-chip",
                                if let Some(wr) = wr {
                                    span { class: "wr", "{wr}" }
                                }
                                if let Some(games) = games {
                                    span { class: "games", "{games}" }
                                }
                            }
                        }
                        div { class: "skill-expl", "{skills.head.expl}" }
                    }
                }
            }
        }
        div { id: "live-skills",
            Remount { epoch,
                match panel.skills.clone() {
                    SkillsHost::Grid(skills) => rsx! { SkillGrid { skills } },
                    SkillsHost::Card(card) => rsx! { CardPaint { card, lang } },
                    SkillsHost::Empty => rsx! {},
                }
            }
        }
    }
}
