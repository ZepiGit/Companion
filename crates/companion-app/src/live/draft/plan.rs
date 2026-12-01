//! The right analysis column (`#draft-lane-plan-col`): trinket and ward tips
//! (`#draft-trinket`) and the level-by-level plan (`#draft-level-plan`),
//! which carries the heuristic badge of the old markup.

use companion_core::draft_board::view::{BoardLabels, PlanCell, TrinketView};
use dioxus::prelude::*;

use super::comp::BlockHead;

/// `#draft-trinket`.
#[component]
fn Trinket(trinket: Option<TrinketView>, labels: BoardLabels) -> Element {
    let Some(trinket) = trinket else {
        return rsx! {
            div { id: "draft-trinket", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "draft-trinket", class: "draft-block",
            span { class: "rec-sub", "data-i18n": "draft.trinket.title", "{labels.trinket_title}" }
            div {
                id: "draft-trinket-advice",
                class: "draft-trinket-advice",
                hidden: trinket.advice.is_none(),
                if let Some((name, reason)) = &trinket.advice {
                    span { class: "draft-trinket-name", "{name}" }
                    span { class: "draft-trinket-reason", "{reason}" }
                }
            }
            ul { id: "draft-ward-tips", class: "draft-ward-tips", hidden: trinket.tips.is_empty(),
                for (index, tip) in trinket.tips.iter().enumerate() {
                    li { key: "{index}", class: "draft-ward-tip", "{tip}" }
                }
            }
        }
    }
}

/// `#draft-level-plan`: one cell per level, the action in the title.
#[component]
fn LevelPlan(plan: Option<Vec<PlanCell>>, labels: BoardLabels) -> Element {
    let Some(cells) = plan else {
        return rsx! {
            div { id: "draft-level-plan", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "draft-level-plan", class: "draft-block",
            BlockHead {
                title_key: "draft.plan.title",
                title: labels.plan_title.clone(),
                badge_key: "draft.plan.heuristic",
                badge: labels.plan_heuristic.clone(),
            }
            div { id: "draft-level-plan-row", class: "draft-plan-row",
                for cell in cells.iter() {
                    div { key: "{cell.level}", class: "{cell.class}", title: "{cell.title}",
                        span { class: "draft-plan-lvl", "{cell.level}" }
                    }
                }
            }
        }
    }
}

/// `#draft-lane-plan-col`: shown while the trinket or the plan has content.
#[component]
pub fn LanePlanColumn(
    shown: bool,
    trinket: Option<TrinketView>,
    plan: Option<Vec<PlanCell>>,
    labels: BoardLabels,
) -> Element {
    rsx! {
        div { class: "draft-column", id: "draft-lane-plan-col", hidden: !shown,
            Trinket { trinket, labels: labels.clone() }
            LevelPlan { plan, labels }
        }
    }
}
