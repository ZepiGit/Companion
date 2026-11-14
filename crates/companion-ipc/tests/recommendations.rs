//! Roundtrip oracle for the payloads of the champion detail page:
//! `fetch_recommendations` and `fetch_synergies`. Each fixture deserializes
//! into the typed shape and serializes back to the same JSON — unknown keys
//! included (the UI types name only what the page reads) and explicit `null`
//! members included (the backend writes them for rates, counts, providers and
//! context fields it has no value for).
//!
//! The fixtures are output of the backend producer, not of the preview mock:
//! `recommendations::opgg_normalize` over `fixtures/opgg.json` (Rift bot lane,
//! the champion id set because the capture lacks the summary id) and over the
//! live op.gg captures of Diana in ARAM and Arena, `blitz_mayhem_normalize`
//! over the live Blitz Mayhem capture, each through the admission of
//! `build_candidate` (`source_context`, `strip_restricted_outcomes`,
//! `sanitize_rec`) and `choose_candidate`, plus the unavailable answer of
//! `fetch_recommendations` with a failure record. The synergies are
//! `matchup_envelope` over rows mapped like `opgg_synergies` maps the API (one
//! synergy without a position, one counter without win and games) and the
//! Deeplol KR matchups of `deeplol_normalize` as `fetch_synergies` serves them
//! after an op.gg failure. The writer ran once as a test in
//! `companion-backend` and was removed again.

#[allow(dead_code)]
mod common;

use common::{assert_json_close, repo_root};
use companion_ipc::payloads::recommendations::{
    MatchupEntry, RecommendationsPayload, SynergiesPayload,
};
use companion_ipc::Field;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let path = repo_root()
        .join("crates/companion-ipc/tests/fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is JSON: {error}"))
}

fn roundtrip<T: Serialize + DeserializeOwned>(payload: &Value) -> T {
    let typed: T = serde_json::from_value(payload.clone())
        .unwrap_or_else(|error| panic!("the payload deserializes: {error}"));
    let back = serde_json::to_value(&typed).expect("the typed payload serializes");
    assert_json_close(&back, payload);
    typed
}

const RECOMMENDATIONS: [&str; 6] = [
    "recommendations_rift.json",
    "recommendations_rift_older_patch.json",
    "recommendations_aram.json",
    "recommendations_arena.json",
    "recommendations_mayhem.json",
    "recommendations_unavailable.json",
];

#[test]
fn every_recommendation_fixture_roundtrips() {
    for name in RECOMMENDATIONS {
        let _: RecommendationsPayload = roundtrip(&fixture(name));
    }
}

#[test]
fn every_synergy_fixture_roundtrips() {
    for name in ["synergies_opgg.json", "synergies_deeplol.json"] {
        let _: SynergiesPayload = roundtrip(&fixture(name));
    }
}

#[test]
fn the_rift_answer_carries_what_the_page_reads() {
    let rec: RecommendationsPayload = roundtrip(&fixture("recommendations_rift.json"));
    assert_eq!(rec.champion_id.copied(), Some(222));
    assert_eq!(rec.position.as_deref(), Some("ADC"));
    assert_eq!(rec.patch_status.as_deref(), Some("current"));
    let pages = rec.rune_pages.value().expect("rune pages");
    assert_eq!(pages[0].runes.value().map(Vec::len), Some(4));
    assert_eq!(pages[0].secondary.value().map(Vec::len), Some(2));
    assert_eq!(pages[0].shards.value().map(Vec::len), Some(3));
    let skills = rec.skills.value().expect("skills");
    assert_eq!(skills.priority.value().map(Vec::len), Some(3));
    let context = rec.context.value().expect("a context");
    assert_eq!(context.queue.as_deref(), Some("SR"));
    assert!(matches!(context.mode_variant, Field::Null));
    assert_eq!(
        rec.sections
            .value()
            .and_then(|sections| sections.get("core"))
            .map(|state| state.status.as_str()),
        Some("available")
    );
}

#[test]
fn explicit_nulls_survive_where_the_producer_writes_them() {
    let unavailable: RecommendationsPayload =
        roundtrip(&fixture("recommendations_unavailable.json"));
    assert!(matches!(unavailable.provider, Field::Null));
    assert!(matches!(unavailable.patch, Field::Null));
    assert!(matches!(unavailable.skills, Field::Null));
    assert_eq!(unavailable.status.as_deref(), Some("unavailable"));

    let mayhem: RecommendationsPayload = roundtrip(&fixture("recommendations_mayhem.json"));
    assert!(matches!(mayhem.skills, Field::Null));
    let tiers = mayhem.item_recommendations.value().expect("item tiers");
    assert!(!tiers.is_empty());

    // Arena rows lose their win rate in the backend: the key is gone, not
    // `null`, and stays gone.
    let arena: RecommendationsPayload = roundtrip(&fixture("recommendations_arena.json"));
    let core = arena.core.value().expect("core rows");
    assert!(core.iter().all(|row| row.win_rate.is_absent()));

    let opgg: SynergiesPayload = roundtrip(&fixture("synergies_opgg.json"));
    let synergies = opgg.synergies.value().expect("synergies");
    assert!(matches!(synergies[1].position, Field::Null));
    let matchups = opgg.matchups.value().expect("matchups");
    assert!(matchups.iter().any(|row| matches!(row.games, Field::Null)));
}

#[test]
fn a_member_kept_back_stays_out_and_a_null_stays_null() {
    // A row with each member left out, one with each member null.
    let rows = json!({
        "championId": 103,
        "core": [{ "ids": [1] }, { "ids": [2], "winRate": null, "pickRate": null, "games": null }],
        "spells": [{ "ids": [4, 14], "games": null }],
        "runePages": [{ "runes": [8112], "secondary": null }],
        "skills": { "priority": ["Q"], "order": null },
        "context": { "championId": null, "tier": null },
        "sections": { "core": { "status": "available", "reason": null } },
        "provenance": { "core": { "provider": null } },
        "late": null,
        "itemRecommendations": [{ "id": 3089, "tier": null }],
    });
    let _: RecommendationsPayload = roundtrip(&rows);
    let entry: MatchupEntry = roundtrip(&json!({ "championId": null, "winRate": null }));
    assert!(matches!(entry.champion_id, Field::Null));
    assert!(entry.games.is_absent());
}

#[test]
fn the_preview_answer_loads() {
    // The preview mock's Ahri answer: no sections, no provenance, rows
    // without a pick rate.
    let preview = json!({
        "provider": "Preview", "championId": 103,
        "context": { "championId": 103, "queue": "SR", "position": "MID", "region": "GLOBAL", "tier": "emerald", "patch": "16.18.1" },
        "itemPopularity": [{ "id": 6653, "pickRate": 0.6, "metric": "item-pick-rate", "source": "preview-fixture" }],
        "position": "MID", "patch": "16.18.1",
        "runePages": [{ "runes": [8112, 8126, 8137, 8135], "secondary": [8009, 8014], "shards": [5005, 5008, 5011], "winRate": 0.538, "pickRate": 0.41, "games": 8200 }],
        "spells": [{ "ids": [4, 14], "pickRate": 0.68, "winRate": 0.534, "games": 12500 }],
        "skills": { "priority": ["Q", "W", "E"], "order": ["Q", "W", "E", "Q", "Q", "R"], "winRate": 0.52, "games": 12500 },
        "starter": [{ "ids": [1052], "winRate": 0.51, "games": 9000 }],
        "core": [{ "ids": [6653, 3020, 3089], "winRate": 0.54, "games": 8000 }],
        "boots": [{ "ids": [3020], "winRate": 0.52, "games": 6000 }],
        "prism": [], "late": [6653, 3089],
    });
    let rec: RecommendationsPayload = roundtrip(&preview);
    assert!(rec.sections.is_absent());
    assert!(rec.provenance.is_absent());
}
