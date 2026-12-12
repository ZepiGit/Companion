//! Champion notebook acceptance sequences (feature 05): the visible summary
//! follows only the accepted draft state — switching enemies swaps the
//! matchup section, switching champion or ending the draft drops every
//! text, and the general texts show even with no visible enemy.

use companion_core::notes::{
    ChampionId, ChampionNotesDocument, NoteContext, MAX_DOCUMENT_BYTES, MAX_FIELD_CHARS,
};
use serde_json::json;

fn fixture() -> ChampionNotesDocument {
    ChampionNotesDocument::parse(&json!({
        "103": {
            "build": "Ludens first",
            "strategy": "Track the jungler",
            "matchups": { "86": "vs Garen: poke early", "157": "vs Yasuo: respect knock-up" }
        },
        "222": { "build": "Kraken first" }
    }))
    .expect("fixture parses")
}

fn context(own: ChampionId, enemies: &[ChampionId]) -> NoteContext {
    NoteContext::new(own, enemies.iter().copied()).expect("positive own id")
}

#[test]
fn champion_a_against_x_shows_general_texts_and_only_xs_section() {
    let visible = fixture().visible_for(&context(103, &[86]));
    assert_eq!(visible.build.as_deref(), Some("Ludens first"));
    assert_eq!(visible.strategy.as_deref(), Some("Track the jungler"));
    assert_eq!(visible.matchups.len(), 1);
    assert_eq!(visible.matchups[0].enemy_id, 86);
    assert_eq!(visible.matchups[0].text, "vs Garen: poke early");
}

#[test]
fn switching_the_visible_enemy_from_x_to_y_swaps_the_section() {
    let document = fixture();
    let against_x = document.visible_for(&context(103, &[86]));
    let against_y = document.visible_for(&context(103, &[157]));
    assert_eq!(against_x.matchups[0].text, "vs Garen: poke early");
    assert_eq!(against_y.matchups[0].text, "vs Yasuo: respect knock-up");
    // The general texts survive the switch; the old section must not linger.
    assert_eq!(against_y.build.as_deref(), Some("Ludens first"));
    assert!(against_y
        .matchups
        .iter()
        .all(|m| m.text != "vs Garen: poke early"));
}

#[test]
fn switching_champion_a_to_b_shows_bs_notes_and_never_as() {
    let visible = fixture().visible_for(&context(222, &[86]));
    assert_eq!(visible.build.as_deref(), Some("Kraken first"));
    assert_eq!(visible.strategy, None);
    assert!(visible.matchups.is_empty());
}

#[test]
fn unknown_or_hidden_enemies_invent_no_section() {
    // 999 is not a noted matchup; hidden/unpicked slots contribute no id at
    // all (`visible_enemy_ids` drops them), so only the general texts show.
    let visible = fixture().visible_for(&context(103, &[999]));
    assert_eq!(visible.build.as_deref(), Some("Ludens first"));
    assert!(visible.matchups.is_empty());

    let no_enemy_visible_yet = fixture().visible_for(&context(103, &[]));
    assert_eq!(no_enemy_visible_yet.build.as_deref(), Some("Ludens first"));
    assert!(no_enemy_visible_yet.matchups.is_empty());
}

#[test]
fn an_ended_or_inactive_draft_has_no_context_and_shows_nothing() {
    // The host clears the context when the draft ends (game start, dodge);
    // a missing context is the only "ended" state and yields no summary.
    assert!(NoteContext::new(0, []).is_none());
    assert!(NoteContext::new(103, []).is_some());
    let document = fixture();
    assert!(document.visible_for(&context(1, &[86])).is_empty());
}

#[test]
fn a_replayed_older_draft_state_cannot_resurrect_old_text() {
    // Matching derives from the context handed in *now*: replaying the old
    // context (same champion, enemy gone) shows no stale matchup section.
    let document = fixture();
    let current = document.visible_for(&context(103, &[157]));
    assert_eq!(current.matchups.len(), 1);
    let after_enemy_gone = document.visible_for(&context(103, &[]));
    assert!(after_enemy_gone.matchups.is_empty());
}

#[test]
fn round_trip_through_the_stored_string_is_stable() {
    let document = fixture();
    let stored = document.to_json_string().unwrap();
    assert!(stored.len() <= MAX_DOCUMENT_BYTES);
    let reparsed = ChampionNotesDocument::parse_str(&stored).unwrap();
    assert_eq!(reparsed, document);
}

#[test]
fn the_bounds_are_the_documented_ones() {
    assert_eq!(MAX_FIELD_CHARS, 2_000);
    assert_eq!(MAX_DOCUMENT_BYTES, 1024 * 1024);
    let err = ChampionNotesDocument::empty()
        .set_strategy(103, Some(&"x".repeat(MAX_FIELD_CHARS + 1)))
        .unwrap_err();
    assert_eq!(err.code(), "field_too_long");
}
