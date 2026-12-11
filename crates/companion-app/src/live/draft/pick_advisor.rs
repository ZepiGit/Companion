//! The pick advisor (`#sec-pick-advisor`): before the own pick, the ranked
//! suggestions of `get_pick_suggestions`. A row is a button: a click, Enter
//! or Space selects its champion and opens the Champions tab.

use companion_core::draft_board::view::{AdvisorRow, AdvisorView, BoardLabels};
use companion_core::i18n::Lang;
use dioxus::prelude::*;

use super::comp::BlockHead;
use super::teams::Img;
use crate::remount::Remount;
use crate::state_card::StateCard;

#[component]
fn Row(row: AdvisorRow, index: usize, on_pick: Callback<usize>) -> Element {
    rsx! {
        div {
            class: "pick-advisor-row",
            role: "button",
            tabindex: "0",
            onclick: move |_| on_pick.call(index),
            Img { img: row.icon.clone() }
            span { class: "pick-advisor-name", "{row.name}" }
            span { class: "pick-advisor-bar",
                span { class: "pick-advisor-fill", style: "width: {row.fill};" }
            }
            for (position, stat) in row.stats.iter().enumerate() {
                span { key: "{position}", class: "{stat.class}", "{stat.text}" }
            }
            if let Some(chip) = &row.chip {
                span { class: "{chip.class}", "{chip.text}" }
            }
        }
    }
}

/// `#sec-pick-advisor`.
#[component]
pub(crate) fn PickAdvisor(
    advisor: Option<AdvisorView>,
    labels: BoardLabels,
    lang: Lang,
    epoch: u64,
    on_pick: Callback<usize>,
) -> Element {
    let Some(advisor) = advisor else {
        return rsx! {
            div { id: "sec-pick-advisor", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "sec-pick-advisor", class: "draft-block",
            BlockHead {
                title_key: "advisor.title",
                title: labels.advisor_title.clone(),
                badge_key: "advisor.badge",
                badge: labels.advisor_badge.clone(),
            }
            p { class: "settings-hint", "data-i18n": "advisor.hint", "{labels.advisor_hint}" }
            div { id: "pick-advisor-list", class: "pick-advisor-list",
                match advisor {
                    AdvisorView::Loading => rsx! {
                        StateCard {
                            kind: "loading".to_owned(),
                            title_key: "state.loading".to_owned(),
                            body_key: Some("advisor.loading".to_owned()),
                            lang,
                        }
                    },
                    AdvisorView::Rows(rows) => rsx! {
                        Remount { epoch,
                            for (index, row) in rows.iter().enumerate() {
                                Row { key: "{index}", row: row.clone(), index, on_pick }
                            }
                        }
                    },
                }
            }
        }
    }
}
