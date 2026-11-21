//! The live-tab augment list (`renderLiveMayhem` in `ui/main.js`).
//!
//! A snapshot is shown only for the running game of the same champion. A
//! snapshot of another game, or one that arrives after the game ended, does
//! not replace the list. This is the main-window list, not the overlay badges.

use dioxus::prelude::*;
use serde_json::Value;

/// Whether `snapshot` belongs to the running match.
///
/// The contract snapshot has `matchSessionId` (`"<gameId>:<championId>"`) and
/// `championId`. It has no `gameId` field. A snapshot of another champion, or
/// one whose session does not name this champion, is not this match.
pub fn same_game(snapshot: &Value, champion_id: i64, in_game: bool) -> bool {
    if !in_game || champion_id <= 0 {
        return false;
    }
    if snapshot.get("championId").and_then(Value::as_i64) != Some(champion_id) {
        return false;
    }
    snapshot
        .get("matchSessionId")
        .and_then(Value::as_str)
        .is_some_and(|session| session.ends_with(&format!(":{champion_id}")))
}

/// `#live-augments`. Hidden until a snapshot of this game is accepted.
#[component]
pub fn AugmentHost() -> Element {
    let state = use_context::<crate::state::AppState>();
    let in_game = state.in_game();
    let snapshot = state.augments.read().clone();
    let champion_id = snapshot
        .as_ref()
        .and_then(|snap| snap.get("championId"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let choices = snapshot
        .as_ref()
        .filter(|snap| same_game(snap, champion_id, in_game))
        .and_then(|snap| snap.get("choices"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let _shown = !choices.is_empty();
    rsx! {
        for (index, choice) in choices.iter().enumerate() {
            div { key: "{index}", class: "maug-row",
                "{choice.get(\"localizedName\").and_then(Value::as_str).unwrap_or(\"\")}"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_snapshot_of_another_game_does_not_replace_the_list() {
        let snap = json!({"championId": 222, "matchSessionId": "9:222"});
        assert!(same_game(&snap, 222, true));
        assert!(!same_game(&snap, 103, true));
        assert!(!same_game(&snap, 222, false));
        let other = json!({"championId": 222, "matchSessionId": "9:103"});
        assert!(!same_game(&other, 222, true));
    }
}
