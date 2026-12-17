//! The lifecycle of the `live` listener over real events of the seam
//! (`AppState::apply_event`): what it writes into the shared state the
//! overlay preview and the overlay process read — the running champion as
//! `currentChamp`, the skips of the last match cleared when a match starts,
//! the manual target returned to the build order once it (or a finished item
//! built from it) is carried — and the Mayhem card that only takes the picks
//! of the game it observed.

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::items::ItemDb;
use companion_core::prefs::keys as K;
use companion_ipc::{AppEvent, EventName};
use dioxus::prelude::*;
use serde_json::value::RawValue;
use serde_json::{json, Value};

use crate::state::AppState;

fn item_db() -> Rc<ItemDb> {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../../crates/companion-core/tests/fixtures/items-preview-16.18.1.json"
    ))
    .expect("the item fixture parses");
    Rc::new(
        ItemDb::from_data_dragon(
            &fixture["dataDragon"],
            Some(&fixture["evidence"]),
            "16.18.1",
            "en_US",
        )
        .expect("the fixture normalizes")
        .with_versions(Some("16.18.1".to_owned()), Some("16.18.1".to_owned())),
    )
}

/// The recorded in-game snapshot of a Rift Ahri game.
fn ahri(over: Value) -> Value {
    let scenario: Vec<(String, Value)> = serde_json::from_str(include_str!(
        "../../../../companion-core/tests/fixtures/scenarios/ingame-gold-short.json"
    ))
    .expect("the scenario parses");
    let mut live = scenario
        .into_iter()
        .find(|(name, payload)| name == "live" && payload["inGame"] == json!(true))
        .map(|(_, payload)| payload)
        .expect("an in-game snapshot");
    for (key, value) in over.as_object().cloned().unwrap_or_default() {
        live[key] = value;
    }
    live
}

fn event(name: EventName, payload: &Value) -> AppEvent {
    AppEvent {
        name,
        payload: RawValue::from_string(payload.to_string()).expect("valid JSON"),
    }
}

/// An app state inside a runtime, with the stored values and the item table.
fn with_state(stored: &[(&str, Value)], check: impl FnOnce(&AppState) + 'static) {
    type Slot = Rc<RefCell<Option<Box<dyn FnOnce(&AppState)>>>>;
    let slot: Slot = Rc::new(RefCell::new(Some(Box::new(check))));
    let stored: Vec<(String, String)> = stored
        .iter()
        .map(|(key, value)| {
            let text = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            ((*key).to_owned(), text)
        })
        .collect();
    let outcome: Rc<RefCell<Option<std::thread::Result<()>>>> = Rc::default();
    let result = outcome.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            if let Some(check) = slot.borrow_mut().take() {
                {
                    let mut prefs = state.prefs();
                    let mut store = prefs.write();
                    for (key, value) in &stored {
                        store.set_item(key, value);
                    }
                }
                state.board.set_item_db(Some(item_db()));
                state.board.setup(&state);
                let state = state.clone();
                *result.borrow_mut() = Some(std::panic::catch_unwind(
                    std::panic::AssertUnwindSafe(move || check(&state)),
                ));
            }
            rsx! {}
        },
        (),
    );
    dom.rebuild_in_place();
    let taken = outcome.borrow_mut().take();
    match taken {
        Some(Ok(())) => {}
        Some(Err(panic)) => std::panic::resume_unwind(panic),
        None => panic!("the check never ran"),
    }
}

fn stored(state: &AppState, key: &str) -> Option<String> {
    state.prefs().peek().get(key).map(str::to_owned)
}

fn builds() -> Value {
    json!({
        "default": { "builds": [{ "name": "Preview Build", "items": [6653, 3020, 3089], "off": [] }], "active": 0 },
        "perChamp": { "103": { "builds": [{ "name": "Preview Build", "items": [6653, 3020, 3089], "off": [], "fav": true }], "active": 0 } },
    })
}

#[test]
fn the_running_champion_becomes_the_stored_pick_before_the_gold_target() {
    with_state(
        &[
            (K::BUILDS_V2, builds()),
            (K::CURRENT_CHAMP, json!({ "id": 222, "name": "Jinx" })),
        ],
        |state| {
            state.apply_event(event(EventName::Live, &ahri(json!({}))));
            assert_eq!(
                stored(state, K::CURRENT_CHAMP).as_deref(),
                Some(r#"{"id":103,"name":"Ahri"}"#),
                "the live champion replaces the champ select's pick"
            );
            // The gold target was computed with the new pick: Ahri's build.
            let board = state.board.board.peek();
            assert!(!board.next.row_hidden);
            assert_eq!(board.next.name, "Liandry's Torment");
            assert_eq!(board.next.tag, "\u{2605} Preview Build");
            assert_eq!(board.hosts.champ, "Ahri");
        },
    );
}

#[test]
fn a_new_match_clears_the_skips_of_the_last_one() {
    with_state(
        &[(K::BUILDS_V2, builds()), (K::SKIPS_V1, json!([6653]))],
        |state| {
            state.apply_event(event(EventName::Live, &ahri(json!({}))));
            assert_eq!(
                stored(state, K::SKIPS_V1),
                None,
                "the start of the match clears them"
            );
            // A skip of this match survives its next tick.
            state.board.act(state, super::CardAction::Skip);
            assert_eq!(stored(state, K::SKIPS_V1).as_deref(), Some("[6653]"));
            state.apply_event(event(EventName::Live, &ahri(json!({ "gameTime": 70 }))));
            assert_eq!(stored(state, K::SKIPS_V1).as_deref(), Some("[6653]"));
            let next = state.board.board.peek().next.name.clone();
            assert_eq!(next, "Sorcerer's Shoes", "the skipped item is no target");
            // The next match starts without them.
            state.apply_event(event(EventName::Live, &json!({ "inGame": false })));
            state.apply_event(event(EventName::Live, &ahri(json!({ "sessionKey": "s2" }))));
            assert_eq!(stored(state, K::SKIPS_V1), None);
        },
    );
}

#[test]
fn buying_the_manual_target_returns_to_the_build_order() {
    with_state(
        &[
            (K::BUILDS_V2, builds()),
            (K::TARGET_MODE_V1, json!("manual")),
            (K::FLEX_TARGET_V1, json!(3089)),
        ],
        |state| {
            state.apply_event(event(EventName::Live, &ahri(json!({ "items": [] }))));
            assert_eq!(state.board.board.peek().next.name, "Rabadon's Deathcap");
            assert_eq!(stored(state, K::TARGET_MODE_V1).as_deref(), Some("manual"));
            state.apply_event(event(EventName::Live, &ahri(json!({ "items": [3089] }))));
            assert_eq!(stored(state, K::FLEX_TARGET_V1), None);
            assert_eq!(stored(state, K::TARGET_MODE_V1).as_deref(), Some("build"));
            assert_eq!(state.board.board.peek().next.name, "Liandry's Torment");
        },
    );
}

#[test]
fn a_finished_item_credits_its_recipe_tree_for_the_manual_target() {
    with_state(
        &[
            (K::BUILDS_V2, builds()),
            (K::TARGET_MODE_V1, json!("manual")),
            (K::FLEX_TARGET_V1, json!(1052)),
        ],
        |state| {
            state.apply_event(event(EventName::Live, &ahri(json!({ "items": [] }))));
            assert_eq!(stored(state, K::TARGET_MODE_V1).as_deref(), Some("manual"));
            // Liandry's Torment is built from the Amplifying Tome.
            state.apply_event(event(EventName::Live, &ahri(json!({ "items": [6653] }))));
            assert_eq!(stored(state, K::FLEX_TARGET_V1), None);
            assert_eq!(stored(state, K::TARGET_MODE_V1).as_deref(), Some("build"));
        },
    );
}

#[test]
fn the_mayhem_card_takes_only_the_picks_of_the_game_it_observed() {
    with_state(&[(K::MAYHEM_TIER_V1, json!("1"))], |state| {
        let game = json!({
            "inGame": true, "mode": "MAYHEM", "gameMode": "KIWI", "queueId": 2400, "mapId": 12,
            "championId": 103, "champion": "Ahri", "gold": 900.0, "items": [], "gameId": 101,
            "sessionKey": "s1", "contextGeneration": 1,
        });
        state.apply_event(event(EventName::Live, &game));
        state.apply_event(event(EventName::Live, &json!({ "inGame": false })));
        let picks = |game_id: i64, name: &str| {
            json!({ "mode": "mayhem", "gameId": game_id, "players": [
                { "name": "Zeptarus", "champion": "Ahri", "championId": 103, "local": true, "ids": [1041], "names": [name] }
            ] })
        };
        state.apply_event(event(EventName::AugmentPicks, &picks(99, "Another game")));
        assert!(state.board.board.peek().dashboard.is_hidden("live-mayhem"));
        state.apply_event(event(EventName::AugmentPicks, &picks(101, "Game A")));
        let board = state.board.board.peek();
        assert!(!board.dashboard.is_hidden("live-mayhem"));
        assert_eq!(
            board.mayhem.rows.last(),
            Some(&companion_core::live_board::MayhemRow::Picked(
                "Game A".to_owned()
            ))
        );
        drop(board);
        // A late answer of another game neither replaces nor hides them.
        state.apply_event(event(EventName::AugmentPicks, &picks(99, "Another game")));
        assert!(!state.board.board.peek().dashboard.is_hidden("live-mayhem"));
        state
            .board
            .tab_switched(state, companion_core::shell::TabId::Live);
        let board = state.board.board.peek();
        assert_eq!(
            board.mayhem.rows.last(),
            Some(&companion_core::live_board::MayhemRow::Picked(
                "Game A".to_owned()
            )),
            "the card draws the observed game's picks again"
        );
        drop(board);
        // A payload of the wrong shape is dropped at the seam.
        state.apply_event(event(
            EventName::AugmentPicks,
            &json!({ "mode": "mayhem", "gameId": "101" }),
        ));
        assert_eq!(state.board.board.peek().mayhem.renders, 2);
    });
}

#[test]
fn filled_rows_keep_their_epoch_across_an_identical_tick_and_a_gold_tick() {
    with_state(&[(K::BUILDS_V2, builds())], |state| {
        state.apply_event(event(EventName::Live, &ahri(json!({ "gold": 500 }))));
        let (components, then_epoch, affordable) = {
            let board = state.board.board.peek();
            assert!(
                !board.next.components.is_empty(),
                "the build fills the rows"
            );
            assert!(!board.next.then.is_empty(), "the build has a follow-up");
            (
                board.next.components_epoch,
                board.next.then_epoch,
                board
                    .next
                    .components
                    .iter()
                    .filter(|row| row.affordable)
                    .count(),
            )
        };
        state.apply_event(event(EventName::Live, &ahri(json!({ "gold": 500 }))));
        state.apply_event(event(EventName::Live, &ahri(json!({ "gold": 3000 }))));
        let board = state.board.board.peek();
        assert_eq!(board.next.components_epoch, components);
        assert_eq!(board.next.then_epoch, then_epoch);
        assert!(
            board
                .next
                .components
                .iter()
                .filter(|row| row.affordable)
                .count()
                > affordable,
            "the gold crossed a price without remounting the rows"
        );
    });
}

#[test]
fn an_identical_snapshot_does_not_wake_a_board_reader() {
    let seen = Rc::new(std::cell::Cell::new(0u32));
    let mark = seen.clone();
    let held: Rc<RefCell<Option<AppState>>> = Rc::default();
    let slot = held.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            let state = use_hook(AppState::new);
            if slot.borrow().is_none() {
                let mut prefs = state.prefs();
                prefs.write().set_item(K::BUILDS_V2, &builds().to_string());
                state.board.set_item_db(Some(item_db()));
                state.board.setup(&state);
                state.apply_event(event(EventName::Live, &ahri(json!({ "gold": 500 }))));
                *slot.borrow_mut() = Some(state.clone());
            }
            let _board = state.board.board.read();
            mark.set(mark.get() + 1);
            rsx! {}
        },
        (),
    );
    dom.rebuild_in_place();
    dom.render_immediate_to_vec();
    let mounted = seen.get();
    let state = held.borrow().clone().expect("the state");
    dom.in_runtime(|| {
        state.apply_event(event(EventName::Live, &ahri(json!({ "gold": 500 }))));
    });
    dom.render_immediate_to_vec();
    assert_eq!(seen.get(), mounted, "an identical snapshot wakes nobody");
    dom.in_runtime(|| {
        state.apply_event(event(EventName::Live, &ahri(json!({ "gold": 800 }))));
    });
    dom.render_immediate_to_vec();
    assert!(
        seen.get() > mounted,
        "a painted gold change wakes the reader"
    );
}

fn mayhem(champion: i64, game: i64) -> Value {
    json!({
        "inGame": true,
        "championId": champion,
        "champion": "Ahri",
        "gameMode": "ARAM",
        "queueId": 3270,
        "modeVariant": null,
        "gamePatch": "16.20.1",
        "gameId": game,
        "gold": 0,
        "items": [],
    })
}

fn envelope(champion: i64, name: &str, tier: Option<&str>) -> Value {
    json!({
        "metadataSchema": 3,
        "source": "blitz.gg",
        "sourcePopulation": "champion-mode",
        "mode": "mayhem",
        "modeVariant": null,
        "sourceVariant": null,
        "championId": champion,
        "scope": "champion-base-only",
        "applicability": "base-only",
        "sourcePatch": "16.20",
        "sourceGeneratedAtUnixSeconds": 900,
        "retrievedAtUnixSeconds": 1000,
        "evaluatedAtUnixSeconds": 1000,
        "ttlSeconds": 3600,
        "sourceMaxAgeSeconds": 172800,
        "dataVersion": "api-fixture-16.20",
        "sourceUrl": format!("https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id={champion}"),
        "status": "available",
        "scale": ["S", "A", "B", "C", "D"],
        "augments": [{ "id": 1038, "name": name, "tier": tier }],
    })
}

#[test]
fn champion_tiers_wait_for_the_visible_tab_and_resume_with_the_current_match() {
    use companion_core::shell::TabId;
    with_state(&[], |state| {
        state.board.now_override.set(Some(1_000_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        state.switch_tab(TabId::Profile);
        state.apply_event(event(EventName::Live, &mayhem(222, 43)));
        state.board.now_override.set(Some(1_061_000.0));
        state.apply_event(event(EventName::Live, &mayhem(222, 43)));
        assert_eq!(state.board.augment_asks.borrow().len(), 1);
        state.switch_tab(TabId::Live);
        state.apply_event(event(EventName::Live, &mayhem(222, 43)));
        let asks = state.board.augment_asks.borrow();
        assert_eq!(asks.len(), 2);
        assert_eq!(asks[1]["championId"], 222);
    });
}

#[test]
fn an_unknown_variant_still_asks_for_the_champion_basis() {
    with_state(&[], |state| {
        state.board.now_override.set(Some(1_000_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        let asks = state.board.augment_asks.borrow().clone();
        assert_eq!(
            asks.len(),
            1,
            "unknown variant must still request the champion-mode population"
        );
        assert_eq!(asks[0]["championId"], 103);
        assert_eq!(asks[0]["mode"], "mayhem");
        assert!(asks[0]["modeVariant"].is_null());
        state.board.champion_tiers_arrived(
            state,
            1,
            &envelope(103, "From Beginning To End", Some("S")),
        );
        let panel = &state.board.board.peek().panel;
        assert!(!panel.augments_hidden);
        assert_eq!(panel.augments[0].tier, "S");
        assert_eq!(panel.augments[0].name, "From Beginning To End");
    });
}

#[test]
fn a_late_champion_source_cannot_replace_the_current_unrated_row() {
    with_state(&[], |state| {
        state.board.now_override.set(Some(1_000_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        state.apply_event(event(EventName::Live, &mayhem(222, 43)));
        assert_eq!(state.board.augment_asks.borrow().len(), 2);
        state.board.champion_tiers_arrived(
            state,
            2,
            &envelope(222, "Current explicit unknown", None),
        );
        let panel = &state.board.board.peek().panel;
        assert_eq!(panel.augments[0].tier, "–");
        assert_eq!(panel.augments[0].name, "Current explicit unknown");
        state.board.champion_tiers_arrived(
            state,
            1,
            &envelope(103, "From Beginning To End", Some("S")),
        );
        let panel = &state.board.board.peek().panel;
        assert_eq!(panel.augments[0].tier, "–");
        assert_eq!(panel.augments[0].name, "Current explicit unknown");
        assert!(panel
            .augments
            .iter()
            .all(|row| row.name != "From Beginning To End"));
    });
}

#[test]
fn expired_or_unrated_champion_tiers_are_hidden_without_stale_rows() {
    with_state(&[], |state| {
        state.board.now_override.set(Some(1_000_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        let mut source = envelope(103, "Valid", Some("S"));
        source["augments"] = json!([
            { "id": 1038, "name": "Valid", "tier": "S" },
            { "id": 0, "name": "Invalid", "tier": "A" }
        ]);
        state.board.champion_tiers_arrived(state, 1, &source);
        assert_eq!(state.board.board.peek().panel.augments.len(), 1);
        state
            .board
            .now_override
            .set(Some(1_000_000.0 + 4_000_000.0));
        state.board.champion_tiers_arrived(state, 1, &source);
        let panel = &state.board.board.peek().panel;
        assert!(panel.augments_hidden);
        assert!(panel.augments.is_empty());
    });
}

#[test]
fn a_failed_champion_request_asks_again_on_the_next_tick() {
    with_state(&[], |state| {
        state.board.now_override.set(Some(1_000_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        assert_eq!(state.board.augment_asks.borrow().len(), 1);
        state.board.champion_tiers_failed(state, 1);
        assert_eq!(state.board.board.peek().panel.augment_state, None);
        assert!(state.board.board.peek().panel.augments_hidden);
        assert!(state.board.board.peek().panel.augments.is_empty());
        state.board.now_override.set(Some(1_059_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        assert_eq!(
            state.board.augment_asks.borrow().len(),
            1,
            "59 s is still inside the deadline"
        );
        state.board.now_override.set(Some(1_060_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        assert_eq!(
            state.board.augment_asks.borrow().len(),
            2,
            "the same context asks again after the error"
        );
    });
}

#[test]
fn a_source_refreshes_at_its_own_expiry_not_at_sixty_seconds() {
    with_state(&[], |state| {
        state.board.now_override.set(Some(1_000_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        state.board.champion_tiers_arrived(
            state,
            1,
            &envelope(103, "From Beginning To End", Some("S")),
        );
        state.board.now_override.set(Some(1_060_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        assert_eq!(
            state.board.augment_asks.borrow().len(),
            1,
            "an hour-long source is not asked again at 60 s"
        );
        state
            .board
            .now_override
            .set(Some(1_000_000.0 + 3_600_000.0));
        state.apply_event(event(EventName::Live, &mayhem(103, 42)));
        assert_eq!(
            state.board.augment_asks.borrow().len(),
            2,
            "the source is asked again once its ttl has passed"
        );
    });
}
