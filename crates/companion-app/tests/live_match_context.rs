//! The running match is shared state: the champion select writes it, and the
//! overlay preview of the settings reads it (`activeMatchContext ||
//! buildsDataContext()` of the old page). Browsing stays on Summoner's Rift
//! while the client sits in an Arena champion select with a build that only
//! Arena allows: the preview shows that build's Arena target, and the end of
//! the champion select takes the match away again.

#[path = "common/preview_support.rs"]
mod preview_support;

use companion_app::AppState;
use dioxus::prelude::*;
use preview_support::Page;
use serde_json::{json, Value};

/// The champ-select snapshot of an Arena (`queueId` 1700) or Rift draft
/// with Diana picked.
fn champ_select(seq: i64, queue: i64, game_mode: &str, map: i64) -> Value {
    json!({
        "seq": seq, "active": true, "championId": 131, "name": "Diana",
        "mode": if queue == 1700 { "ARENA" } else { "RIFT" }, "gameMode": game_mode,
        "queueId": queue, "mapId": map, "gameId": null, "gamePatch": null, "modeVariant": null,
        "contextGeneration": 4, "role": null, "position": null,
        "allies": [], "enemies": [], "enemyPositions": [],
    })
}

/// The settings preview bound, the catalogs loaded, the browse mode on Rift
/// and the pick's only build made of the Arena Ravenous Hydra.
fn page() -> Page {
    preview_support::page(
        json!({
            "default": { "builds": [{ "name": "Standard", "items": [], "off": [] }], "active": 0 },
            "perChamp": { "131": { "builds": [
                { "name": "Arena", "items": [223074], "off": [], "fav": true }
            ], "active": 0 } },
        })
        .to_string(),
        true,
    )
}

impl Page {
    fn run(&mut self, apply: impl FnOnce(&AppState)) {
        let state = self.state.clone();
        self.dom.in_scope(ScopeId::ROOT, || apply(&state));
        self.settle();
    }
}

#[test]
fn an_arena_champion_select_gives_the_preview_the_arena_target_while_browsing_rift() {
    let mut page = page();
    page.settle();
    assert_eq!(
        page.shown(),
        None,
        "browsing Rift, the Arena item is no target: the sample"
    );

    page.run(|state| state.live.gameflow(state, "ChampSelect"));
    page.run(|state| {
        state
            .live
            .champ_select(state, &champ_select(1, 1700, "CHERRY", 30))
    });
    assert_eq!(
        page.shown().as_deref(),
        Some("Ravenous Hydra"),
        "the Arena champ select decides the item rules"
    );
    let context = page
        .state
        .overlay
        .facts_peek()
        .match_context
        .expect("a match");
    assert_eq!(context.mode, companion_core::items::ItemMode::Arena);
    assert_eq!(context.champion_id, Some(131));
    assert_eq!(context.map_id, Some(30));

    // A "no game" marker without a game before it ends nothing.
    page.run(|state| state.board.live(state, &json!({ "inGame": false })));
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));

    // The end of the champ select ends the match.
    page.run(|state| {
        state
            .live
            .champ_select(state, &json!({ "seq": 2, "active": false }))
    });
    assert!(page.state.overlay.facts_peek().match_context.is_none());
    assert_eq!(page.shown(), None, "back to the browse rules");
}

#[test]
fn a_gameflow_outside_the_match_ends_it_and_an_older_snapshot_cannot_bring_it_back() {
    let mut page = page();
    page.settle();
    page.run(|state| state.live.gameflow(state, "ChampSelect"));
    page.run(|state| {
        state
            .live
            .champ_select(state, &champ_select(5, 1700, "CHERRY", 30))
    });
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));
    // The game starts: the match stays through the loading screen.
    page.run(|state| state.live.gameflow(state, "GameStart"));
    assert!(page.state.overlay.facts_peek().match_context.is_some());
    page.run(|state| state.live.gameflow(state, "Lobby"));
    assert!(page.state.overlay.facts_peek().match_context.is_none());
    assert_eq!(page.shown(), None);
    // A late snapshot of the old draft is older than the newest one seen.
    page.run(|state| {
        state
            .live
            .champ_select(state, &champ_select(4, 1700, "CHERRY", 30))
    });
    assert!(
        page.state.overlay.facts_peek().match_context.is_none(),
        "the seq rule drops it"
    );
    assert_eq!(page.shown(), None);
}

#[test]
fn a_running_game_writes_the_match_and_its_end_takes_it() {
    let mut page = page();
    page.settle();
    let live = json!({
        "inGame": true, "mode": "ARENA", "gameMode": "CHERRY", "queueId": 1700, "mapId": 30,
        "championId": 131, "champion": "Diana", "gold": 500.0, "items": [], "sessionKey": "s1",
    });
    page.run(|state| state.board.live(state, &live));
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));
    page.run(|state| state.board.live(state, &json!({ "inGame": false })));
    assert!(page.state.overlay.facts_peek().match_context.is_none());
    assert_eq!(page.shown(), None);
}
