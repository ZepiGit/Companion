//! The pick advisor (`#sec-pick-advisor`): before the own pick, the ranked
//! suggestions of `get_pick_suggestions`. A row is a button: a click, Enter
//! or Space selects its champion and opens the Champions tab.

use companion_core::draft_board::view::{AdvisorRow, AdvisorView, BoardLabels};
use companion_core::i18n::Lang;
use dioxus::prelude::*;

use super::teams::Img;
use crate::remount::Remount;
use crate::state_card::StateCard;

/// The heading with its suggestion badge and the hint.
#[component]
fn AdvisorHead(labels: BoardLabels) -> Element {
    rsx! {
        div { class: "draft-block-head",
            span { class: "rec-sub", "data-i18n": "advisor.title", "{labels.advisor_title}" }
            span { class: "draft-badge", "data-i18n": "advisor.badge", "{labels.advisor_badge}" }
        }
        p { class: "settings-hint", "data-i18n": "advisor.hint", "{labels.advisor_hint}" }
    }
}

#[component]
fn Row(row: AdvisorRow, index: usize, on_pick: Callback<usize>) -> Element {
    rsx! {
        div {
            class: "pick-advisor-row",
            role: "button",
            tabindex: "0",
            onclick: move |_| on_pick.call(index),
            onkeydown: move |event: KeyboardEvent| {
                let key = event.key();
                if key == Key::Enter || key == Key::Character(" ".to_owned()) {
                    event.prevent_default();
                    on_pick.call(index);
                }
            },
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
pub fn PickAdvisor(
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
            AdvisorHead { labels: labels.clone() }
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
