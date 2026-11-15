//! The bans of both teams (`#draft-bans`) and the own summoner spells
//! (`#draft-spells`).

use companion_core::draft_board::view::{BansView, BoardLabels, SpellsView, Square};
use dioxus::prelude::*;

use super::teams::{Img, SquareView};
use crate::remount::Remount;

/// One ban row: its label and the dimmed squares; an empty row hides.
#[component]
fn BanRow(
    id: &'static str,
    label_key: &'static str,
    label: String,
    squares: Vec<Square>,
    epoch: u64,
) -> Element {
    rsx! {
        div { class: "draft-bans-row", id, hidden: squares.is_empty(),
            span { class: "draft-bans-label", "data-i18n": label_key, "{label}" }
            Remount { epoch,
                for (index, square) in squares.iter().enumerate() {
                    SquareView { key: "{index}", square: square.clone() }
                }
            }
        }
    }
}

/// `#draft-bans`.
#[component]
pub fn Bans(bans: Option<BansView>, labels: BoardLabels, epoch: u64) -> Element {
    let Some(bans) = bans else {
        return rsx! {
            div { id: "draft-bans", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "draft-bans", class: "draft-block",
            BanRow { id: "draft-bans-mine", label_key: "draft.bans.mine", label: labels.bans_mine.clone(), squares: bans.mine.clone(), epoch }
            BanRow { id: "draft-bans-theirs", label_key: "draft.bans.theirs", label: labels.bans_theirs.clone(), squares: bans.theirs.clone(), epoch }
        }
    }
}

/// `#draft-spells`.
#[component]
pub fn Spells(spells: Option<SpellsView>, epoch: u64) -> Element {
    let Some(spells) = spells else {
        return rsx! {
            div { id: "draft-spells", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "draft-spells", class: "draft-block",
            span { class: "draft-spells-hint", "{spells.hint}" }
            Remount { epoch,
                for (index, icon) in spells.icons.iter().enumerate() {
                    Img { key: "{index}", img: icon.clone() }
                }
            }
        }
    }
}
