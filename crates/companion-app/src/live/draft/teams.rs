//! The pick card and the two team grids (`#draft-pick-card`,
//! `#draft-their-team`, `#draft-my-team`): the champion squares of
//! `draftSquare` and the cells of `draftTeamCell`.

use companion_core::draft_board::view::{BoardLabels, ImgView, PickCardView, Square, TeamCell};
use dioxus::prelude::*;

use crate::image::FallbackImg;
use crate::remount::Remount;

/// An `img` of `imgEl`: no source means no `src` (and hidden).
#[component]
pub fn Img(img: ImgView) -> Element {
    rsx! {
        FallbackImg {
            class: img.class.clone().unwrap_or_default(),
            title: img.title.clone(),
            primary: img.src.clone(),
        }
    }
}

/// One champion square.
#[component]
pub(crate) fn SquareView(square: Square) -> Element {
    rsx! {
        div {
            class: "{square.class}",
            title: square.title.clone(),
            aria_label: square.aria_label.clone(),
            if let Some(text) = &square.text {
                "{text}"
            }
            if let Some(img) = &square.img {
                Img { img: img.clone() }
            }
            if let Some(state) = &square.state {
                span { class: "{state.class}", "{state.text}" }
            }
        }
    }
}

/// The card head with the prompt marker.
#[component]
fn CardHead(key_name: &'static str, title: String) -> Element {
    rsx! {
        div { class: "draft-card-head",
            span { class: "draft-card-head-prompt", "aria-hidden": "true", ">" }
            span { class: "rec-sub", "data-i18n": key_name, "{title}" }
        }
    }
}

/// `#draft-pick-card`: our pick, a different intent dimmed beside it, and the
/// win rate against the lane opponent.
#[component]
pub(crate) fn PickCard(pick: Option<PickCardView>, labels: BoardLabels, epoch: u64) -> Element {
    let Some(pick) = pick else {
        return rsx! {
            div { id: "draft-pick-card", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "draft-pick-card", class: "draft-block",
            CardHead { key_name: "draft.pick.title", title: labels.pick_title.clone() }
            div { class: "draft-pick-main",
                div { class: "draft-pick-square-row", id: "draft-pick-square-row",
                    Remount { epoch,
                        for (index, square) in pick.squares.iter().enumerate() {
                            SquareView { key: "{index}", square: square.clone() }
                        }
                    }
                }
                p { class: "draft-pick-sub", id: "draft-pick-sub", "{pick.sub}" }
            }
            if let Some(wr) = &pick.wr {
                div { class: "draft-pick-wr", id: "draft-pick-wr",
                    span { class: "draft-pick-wr-label", "data-i18n": "draft.wrVs", "{labels.wr_vs}" }
                    span { class: "{wr.value_class}", id: "draft-pick-wr-value", "{wr.value}" }
                    span { class: "draft-pick-wr-sub", id: "draft-pick-wr-sub", "{wr.sub}" }
                }
            } else {
                div { class: "draft-pick-wr", id: "draft-pick-wr", hidden: true }
            }
        }
    }
}

/// One team grid. Unknown enemy slots stay unknown; the own slot is marked.
#[component]
pub(crate) fn Team(
    id: &'static str,
    grid_id: &'static str,
    title_key: &'static str,
    title: String,
    cells: Option<Vec<TeamCell>>,
    epoch: u64,
) -> Element {
    let Some(cells) = cells else {
        return rsx! {
            div { id, class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id, class: "draft-block",
            CardHead { key_name: title_key, title }
            div { class: "draft-team-grid", id: grid_id,
                Remount { epoch,
                    for (index, cell) in cells.iter().enumerate() {
                        TeamCellView { key: "{index}", cell: cell.clone() }
                    }
                }
            }
        }
    }
}

#[component]
fn TeamCellView(cell: TeamCell) -> Element {
    rsx! {
        div { class: "{cell.class}",
            SquareView { square: cell.square.clone() }
            div { class: "{cell.name_class}",
                if let Some(role) = &cell.role {
                    span { class: "draft-lane-role", "{role}" }
                }
                span { class: "{cell.name.class}", "{cell.name.text}" }
            }
            if let Some(summoner) = &cell.summoner {
                div { class: "draft-team-summoner", title: "{summoner}", "{summoner}" }
            }
        }
    }
}
