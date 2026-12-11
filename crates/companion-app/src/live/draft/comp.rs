//! The team composition (`#draft-comp`): the backend's warnings, the
//! heuristic forecast and the trait comparison. The block carries the
//! heuristic badge of the old markup.

use companion_core::draft_board::view::{BoardLabels, CompView};
use dioxus::prelude::*;

/// A heading with its badge (`.draft-block-head`).
#[component]
pub(crate) fn BlockHead(
    title_key: &'static str,
    title: String,
    badge_key: &'static str,
    badge: String,
) -> Element {
    rsx! {
        div { class: "draft-block-head",
            span { class: "rec-sub", "data-i18n": title_key, "{title}" }
            span { class: "draft-badge", "data-i18n": badge_key, "{badge}" }
        }
    }
}

/// `#draft-comp`.
#[component]
pub(crate) fn Comp(comp: Option<CompView>, labels: BoardLabels) -> Element {
    let Some(comp) = comp else {
        return rsx! {
            div { id: "draft-comp", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "draft-comp", class: "draft-block",
            BlockHead {
                title_key: "draft.teamTraits",
                title: labels.team_traits.clone(),
                badge_key: "draft.heuristic",
                badge: labels.heuristic.clone(),
            }
            div { id: "draft-comp-warnings", class: "comp-warning-list",
                for (index, warning) in comp.warnings.iter().enumerate() {
                    div { key: "{index}", class: "comp-warning", "{warning}" }
                }
            }
            if let Some(prediction) = &comp.prediction {
                div { id: "draft-prediction", class: "draft-pred",
                    div { id: "draft-prediction-row", class: "draft-pred-row",
                        for (index, chip) in prediction.chips.iter().enumerate() {
                            span { key: "{index}", class: "{chip.class}", "{chip.text}" }
                        }
                    }
                    div { id: "draft-prediction-tip", class: "draft-pred-tip", "{prediction.tip}" }
                }
            } else {
                div { id: "draft-prediction", class: "draft-pred", hidden: true }
            }
            if let Some(cells) = &comp.traits {
                div { id: "draft-traits", class: "draft-trait-compare",
                    for (index, cell) in cells.iter().enumerate() {
                        div { key: "{index}", class: "draft-trait-cell", title: "{cell.title}",
                            span { class: "{cell.ally.class}", "{cell.ally.text}" }
                            span { class: "draft-trait-name", "{cell.name}" }
                            span { class: "{cell.enemy.class}", "{cell.enemy.text}" }
                        }
                    }
                }
            } else {
                div { id: "draft-traits", class: "draft-trait-compare", hidden: true }
            }
        }
    }
}
