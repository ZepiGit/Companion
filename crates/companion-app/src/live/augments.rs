//! The live-tab augment list (`renderLiveMayhem` in `ui/main.js`).
//!
//! A snapshot is shown only for the running game of the same champion. A
//! snapshot of another game, or one that arrives after the game ended, does
//! not replace the list. This is the main-window list, not the overlay badges.

use dioxus::prelude::*;
use serde_json::Value;

/// Whether `snapshot` belongs to the game the live event named.
pub fn same_game(snapshot: &Value, game_id: i64, champion_id: i64, in_game: bool) -> bool {
    if !in_game || game_id <= 0 || champion_id <= 0 {
        return false;
    }
    let mode_ok = snapshot.get("championId").and_then(Value::as_i64) == Some(champion_id);
    let session = snapshot
        .get("matchSessionId")
        .and_then(Value::as_str)
        .unwrap_or("");
    mode_ok && session == format!("{game_id}:{champion_id}")
}

/// `#live-augments`. Hidden until a snapshot of this game is accepted.
#[component]
pub fn AugmentHost() -> Element {
    let shown = use_signal(|| false);
    rsx! {
        section {
            class: "card",
            id: "live-augments",
            hidden: !shown(),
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
        assert!(same_game(&snap, 9, 222, true));
        assert!(!same_game(&snap, 8, 222, true));
        assert!(!same_game(&snap, 9, 103, true));
        assert!(!same_game(&snap, 9, 222, false));
    }
}
