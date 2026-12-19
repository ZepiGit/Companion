//! Roundtrip oracle for the champion select payloads: the `champ-select`
//! event, `get_draft_intel` and `get_pick_suggestions`. Each fixture
//! deserializes into the typed shape and serializes back to the same JSON,
//! unknown keys and explicit `null` members included.
//!
//! The fixtures under `fixtures/draft/` are output of the backend producers,
//! not of the preview mock: `lcu_client::handle_lcu_event` over LCU session
//! events (a Rift pick phase with a hover, an unrevealed and an unknown
//! enemy, a teammate without a disclosed identity; the same draft before the
//! own lock; the `Delete` that ends it; an ARAM draft with a bench), stamped
//! with `seq` by the runtime event path, `draft_intel::get_draft_intel` (with
//! an unknown enemy, and for an unknown own champion) and
//! `pick_advisor::get_pick_suggestions` over a stored match history. The
//! writer ran once as a test in `companion-backend` and was removed again.

#[allow(dead_code)]
mod common;

use common::{fixture_in, load_scenario, roundtrip, scenario_names};
use companion_ipc::{ChampSelectSnapshot, DraftIntelPayload, Field, PickSuggestionsPayload};
use serde_json::json;

const DRAFT: &str = "crates/companion-ipc/tests/fixtures/draft";

#[test]
fn every_champ_select_fixture_of_the_producer_roundtrips() {
    for name in [
        "champ_select_rift.json",
        "champ_select_prepick.json",
        "champ_select_ended.json",
        "champ_select_aram.json",
    ] {
        roundtrip::<ChampSelectSnapshot>(&fixture_in(DRAFT, name));
    }
}

#[test]
fn the_snapshot_keeps_absent_null_and_values_apart() {
    let rift: ChampSelectSnapshot = roundtrip(&fixture_in(DRAFT, "champ_select_rift.json"));
    assert_eq!(rift.champion_id, Field::Value(103));
    assert_eq!(rift.role, Field::Value("MID".to_owned()));
    // The queue does not know its game yet: written as null.
    assert_eq!(rift.game_id, Field::Null);
    assert_eq!(rift.mode_variant, Field::Null);
    let my_team = rift.my_team.value().expect("the own team");
    // A cell without a disclosed identity carries no puuid key at all.
    assert_eq!(my_team[1].puuid, Field::Absent);
    assert_eq!(my_team[0].puuid, Field::Value("ally-garen".to_owned()));
    // The ally list writes the missing identity as null.
    let allies = rift.allies.value().expect("allies");
    assert_eq!(allies[1].puuid, Field::Null);
    // An unknown champion has no name.
    let enemies = rift.enemies.value().expect("enemies");
    assert_eq!(enemies[2].name, Field::Null);
    assert!(rift.seq.copied().is_some_and(|seq| seq > 0));

    // Before the own lock the snapshot carries the hover as the pick intent:
    // the own cell has no champion yet, its intent points at the hovered one,
    // and the single pick action is in progress but not completed.
    let prepick: ChampSelectSnapshot = roundtrip(&fixture_in(DRAFT, "champ_select_prepick.json"));
    assert_eq!(
        prepick.champion_id,
        Field::Value(84),
        "the snapshot names the hovered champion before the lock"
    );
    let own_team = prepick.my_team.value().expect("the own team");
    let own = own_team
        .iter()
        .find(|cell| matches!(cell.is_local, Field::Value(true)))
        .expect("the local cell");
    assert_eq!(own.champion_id, Field::Value(0), "no lock yet");
    assert_eq!(own.champion_pick_intent, Field::Value(84));
    let actions = prepick.actions.value().expect("the pick actions");
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].completed, Field::Value(false));
    assert_eq!(actions[0].is_in_progress, Field::Value(true));

    let ended: ChampSelectSnapshot = roundtrip(&fixture_in(DRAFT, "champ_select_ended.json"));
    assert_eq!(ended.active, Field::Value(false));
    assert_eq!(ended.name, Field::Absent, "the end carries no name");
    assert_eq!(ended.game_mode, Field::Null);
    assert_eq!(ended.timer, Field::Absent);
    assert!(ended.seq.copied() > rift.seq.copied());

    let aram: ChampSelectSnapshot = roundtrip(&fixture_in(DRAFT, "champ_select_aram.json"));
    assert_eq!(aram.mode, Field::Value("ARAM".to_owned()));
    assert_eq!(aram.position, Field::Null, "no lanes outside Rift");
    assert_eq!(aram.game_patch, Field::Value("16.18".to_owned()));
}

#[test]
fn the_preview_snapshots_roundtrip_too() {
    // The scenarios the Live Suite runs: the reduced champ-select fixtures of
    // the preview, the full draft board, the empty one and the ended one.
    let mut seen = 0;
    for scenario in scenario_names() {
        for (event, payload) in load_scenario(&scenario) {
            if event == "champ-select" {
                roundtrip::<ChampSelectSnapshot>(&payload);
                seen += 1;
            }
        }
    }
    assert!(
        seen >= 8,
        "the champ-select scenarios are recorded ({seen})"
    );
}

#[test]
fn the_intel_fixtures_of_the_producer_roundtrip() {
    let intel: DraftIntelPayload = roundtrip(&fixture_in(DRAFT, "draft_intel_rift.json"));
    let enemy = intel.enemy.value().expect("the enemy traits");
    assert_eq!(enemy.unknown.copied(), Some(1.0));
    assert_eq!(intel.matchups.value().map(Vec::len), Some(2));
    let unknown: DraftIntelPayload = roundtrip(&fixture_in(DRAFT, "draft_intel_unknown.json"));
    assert_eq!(unknown.matchups.value().map(Vec::len), Some(0));
    // The preview mock writes a null name for every matchup.
    let mock = json!({
        "heuristic": true,
        "ally": { "engage": 1, "known": 3, "unknown": 0 },
        "enemy": { "engage": 1, "known": 3, "unknown": 0 },
        "matchups": [{ "championId": 157, "name": null, "verdict": "FAVORED", "early": 1, "late": 0 }],
        "warnings": ["comp.noAp"],
        "candidates": [{"championId": 99, "warnings": []}],
    });
    let typed: DraftIntelPayload = roundtrip(&mock);
    assert_eq!(typed.extra["candidates"][0]["championId"], 99);
    assert_eq!(typed.extra["candidates"][0]["warnings"], json!([]));
    assert_eq!(
        typed.matchups.value().expect("matchups")[0].name,
        Field::Null
    );
}

#[test]
fn the_pick_suggestions_of_the_producer_roundtrip() {
    let answer: PickSuggestionsPayload = roundtrip(&fixture_in(DRAFT, "pick_suggestions.json"));
    let suggestions = answer.suggestions.value().expect("suggestions");
    assert_eq!(suggestions.len(), 3);
    // Without known enemies there is no meta win rate: the key is left out.
    assert_eq!(suggestions[0].meta_win_rate, Field::Absent);
    assert_eq!(answer.enemy_known, Field::Value(false));
    // The preview answer leaves the own win rate out of a thin record.
    let mock = json!({
        "suggestions": [
            { "championId": 40, "name": "Janna", "score": 0.44, "ownGames": 2, "ownWins": 1, "heuristic": "UNFAVORED" },
            { "championId": 103, "score": 0.5, "ownWinRate": null, "ownGames": null, "metaWinRate": 0.55 },
        ],
        "enemyKnown": true,
        "poolSize": 12,
    });
    let typed: PickSuggestionsPayload = roundtrip(&mock);
    let rows = typed.suggestions.value().expect("rows");
    assert_eq!(rows[0].own_win_rate, Field::Absent);
    assert_eq!(rows[1].own_win_rate, Field::Null);
}
