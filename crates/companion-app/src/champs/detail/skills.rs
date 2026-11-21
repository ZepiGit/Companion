//! The skill order (`renderSkillsInto`): the statistics chip and the priority
//! sentence in the section header, the max-priority chain and the 18 × 4 grid.

use companion_core::i18n::Lang;
use companion_core::rec_model::{HostView, PrioItem, SkillsView};
use dioxus::prelude::*;

use super::{CardPaint, HideButton};
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::remount::Remount;
use crate::state::AppState;

#[component]
pub fn SkillsSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let hidden = page.applied.is_hidden("skills");
    let content = page.view.as_ref().map(|view| view.skills.clone());
    let data_state = page.sticky.data_state[4].clone();
    let generation = page.render_gen;
    drop(page);
    let head = match &content {
        Some(HostView::Content(skills)) => Some(skills.head.clone()),
        _ => None,
    };
    rsx! {
        section { class: "rec-section", "data-elem": "skills", hidden,
            HideButton { elem: "skills", lang }
            div { class: "rec-head",
                h3 { "data-i18n": "rec.skills", {i18n_ctx::tr(lang, "rec.skills").as_ref()} }
                span { id: "rec-skill-head", class: "skill-head-slot",
                    if let Some(head) = head {
                        if let Some((wr, games)) = head.chip.clone() {
                            div { class: "loadout-chip",
                                if let Some(wr) = wr {
                                    span { class: "wr", "{wr}" }
                                }
                                if let Some(games) = games {
                                    span { class: "games", "{games}" }
                                }
                            }
                        }
                        div { class: "skill-expl", "{head.expl}" }
                    }
                }
            }
            div { id: "rec-skills", "data-data-state": data_state,
                match content {
                    Some(HostView::Content(skills)) => rsx! {
                        Remount { epoch: generation,
                            SkillGrid { skills: skills.clone() }
                        }
                    },
                    Some(HostView::Card(card)) => rsx! { CardPaint { card, lang } },
                    _ => rsx! {},
                }
            }
        }
    }
}

#[component]
pub fn SkillGrid(skills: SkillsView) -> Element {
    rsx! {
        div { class: "loadout-skill",
            div { class: "loadout-skill-prio", "aria-label": "{skills.prio_aria}",
                for item in skills.prio.clone() {
                    match item {
                        PrioItem::Sep => rsx! { span { class: "sep", "aria-hidden": "true", "\u{203a}" } },
                        PrioItem::Icon { key, img } => rsx! {
                            span { class: "abil-k abil-{key.to_lowercase()}",
                                FallbackImg { class: String::new(), title: img.title.clone().unwrap_or_default(), primary: img.src.clone() }
                                b { "{key}" }
                            }
                        },
                        PrioItem::Key { key } => rsx! { span { class: "skill-key sk-{key}", "{key}" } },
                    }
                }
            }
            div { class: "loadout-skill-grid", role: "img", "aria-label": "{skills.grid_aria}",
                for row in skills.rows.clone() {
                    div {
                        match (row.head.clone(), row.key.clone()) {
                            (Some(img), Some(key)) => rsx! {
                                FallbackImg {
                                    class: "g-head".to_owned(),
                                    title: img.title.clone().unwrap_or_default(),
                                    primary: img.src.clone(),
                                    style: Some(format!("border-color: var(--sk-{});", key.to_lowercase())),
                                }
                            },
                            (Some(img), None) => rsx! {
                                FallbackImg { class: "g-head champ".to_owned(), title: img.title.clone().unwrap_or_default(), primary: img.src.clone() }
                            },
                            (None, Some(key)) => rsx! { span { class: "g-head-fallback rsk-{key}", "{key}" } },
                            (None, None) => rsx! { span { class: "g-head" } },
                        }
                        for (cell , taken) in row.cells.iter().cloned().zip(row.taken.iter().copied()) {
                            match row.key.clone() {
                                None => rsx! { span { class: "loadout-skill-lv", "{cell}" } },
                                Some(key) => rsx! {
                                    span { class: if taken { format!("rsm-cell on rsk-{key}") } else { "rsm-cell".to_owned() }, "{cell}" }
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}
