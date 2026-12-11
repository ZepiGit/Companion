//! The lane matchup (`#draft-lane`: our pick against the lane opponent or
//! the bot duo, with the op.gg win rate and the heuristic verdict) and the
//! strip of the other known enemies (`#draft-enemies-wrap`).

use companion_core::draft_board::view::{EnemyChip, LaneSide, LaneView, WrCell};
use dioxus::prelude::*;

use super::teams::Img;
use crate::remount::Remount;

/// `draftWrCell`: the win rate and games, or a dash.
#[component]
fn WrCellView(cell: WrCell) -> Element {
    rsx! {
        span { class: "{cell.class}",
            strong { class: "draft-wr-pct", "{cell.pct}" }
            if let Some(games) = &cell.games {
                span { class: "draft-wr-games", "{games}" }
            }
        }
    }
}

#[component]
fn Side(side: LaneSide) -> Element {
    rsx! {
        div { class: if side.opponent { "draft-lane-side opp" } else { "draft-lane-side" },
            Img { img: side.icon.clone() }
            div { class: "draft-lane-copy",
                strong { class: "draft-lane-name", "{side.name}" }
                if let Some(role) = &side.role {
                    span { class: "draft-lane-role", "{role}" }
                }
            }
            if let Some(wr) = &side.wr {
                WrCellView { cell: wr.clone() }
            }
            if let Some(verdict) = &side.verdict {
                span { class: "draft-verdict",
                    span { class: "{verdict.chip.class}", title: "{verdict.chip_title}", "{verdict.chip.text}" }
                    for (index, phase) in verdict.phases.iter().enumerate() {
                        span { key: "{index}", class: "{phase.class}", "{phase.text}" }
                    }
                }
            }
        }
    }
}

/// `#draft-lane`.
#[component]
pub(crate) fn Lane(lane: Option<LaneView>, epoch: u64) -> Element {
    let Some(lane) = lane else {
        return rsx! {
            div { id: "draft-lane", class: "draft-lane", hidden: true }
        };
    };
    rsx! {
        div { id: "draft-lane", class: "draft-lane",
            Remount { epoch,
                Side { side: lane.me.clone() }
                span { class: "draft-lane-vs", "{lane.vs}" }
                for (index, side) in lane.opponents.iter().enumerate() {
                    Side { key: "{index}", side: side.clone() }
                }
            }
        }
    }
}

/// `#draft-enemies-wrap`: shown only with an enemy beyond the lane row.
#[component]
pub(crate) fn Enemies(chips: Option<Vec<EnemyChip>>, label: String, epoch: u64) -> Element {
    let Some(chips) = chips else {
        return rsx! {
            div { id: "draft-enemies-wrap", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "draft-enemies-wrap", class: "draft-block",
            span { class: "rec-sub", "data-i18n": "rec.enemies", "{label}" }
            div { id: "draft-enemies", class: "draft-enemies",
                Remount { epoch,
                    for (index, chip) in chips.iter().enumerate() {
                        div { key: "{index}", class: "{chip.class}",
                            Img { img: chip.icon.clone() }
                            span { class: "draft-enemy-name", "{chip.name}" }
                            if let Some(wr) = &chip.wr {
                                WrCellView { cell: wr.clone() }
                            }
                        }
                    }
                }
            }
        }
    }
}
