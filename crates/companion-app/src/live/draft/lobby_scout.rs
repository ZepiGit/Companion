//! The lobby scout (`#sec-lobby-scout`): one row per teammate with a puuid,
//! its rank and win rate and its top mastery from `get_profile_for`. Every
//! row shows its own state (loading, no data, error, the profile).

use companion_core::draft_board::view::{BoardLabels, ScoutRowView};
use dioxus::prelude::*;

use super::comp::BlockHead;
use super::teams::Img;
use crate::remount::Remount;

/// `#sec-lobby-scout`.
#[component]
pub fn LobbyScout(rows: Option<Vec<ScoutRowView>>, labels: BoardLabels, epoch: u64) -> Element {
    let Some(rows) = rows else {
        return rsx! {
            div { id: "sec-lobby-scout", class: "draft-block", hidden: true }
        };
    };
    rsx! {
        div { id: "sec-lobby-scout", class: "draft-block",
            BlockHead {
                title_key: "scout.title",
                title: labels.scout_title.clone(),
                badge_key: "scout.live",
                badge: labels.scout_live.clone(),
            }
            div { id: "lobby-scout-list", class: "scout-list",
                Remount { epoch,
                    for (index, row) in rows.iter().enumerate() {
                        div { key: "{index}", class: "scout-row",
                            Img { img: row.icon.clone() }
                            strong { class: "scout-name", "{row.name}" }
                            span { class: if row.muted { "scout-stat muted" } else { "scout-stat" }, "{row.stat}" }
                            if let Some(mastery) = &row.mastery {
                                span { class: "scout-mastery", "{mastery}" }
                            }
                        }
                    }
                }
            }
        }
    }
}
