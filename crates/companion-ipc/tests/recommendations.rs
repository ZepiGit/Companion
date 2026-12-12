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

use common::{fixture_in, roundtrip};
use companion_ipc::payloads::recommendations::{
    MatchupEntry, RecommendationsPayload, SynergiesPayload,
};
use companion_ipc::Field;
use serde_json::json;

const FIXTURES: &str = "crates/companion-ipc/tests/fixtures";

const RECOMMENDATIONS: [&str; 5] = [
    "recommendations_rift.json",
    "recommendations_aram.json",
    "recommendations_arena.json",
    "recommendations_mayhem.json",
    "recommendations_unavailable.json",
];

#[test]
fn every_recommendation_fixture_roundtrips() {
    for name in RECOMMENDATIONS {
        let _: RecommendationsPayload = roundtrip(&fixture_in(FIXTURES, name));
    }
    // The older-patch Rift answer differs from the current one only in its
    // patch status and one diagnostics entry; derived here instead of
    // stored as a second copy of the whole payload.
    let mut older = fixture_in(FIXTURES, "recommendations_rift.json");
    older["patchStatus"] = json!("stale");
    older["diagnostics"] = json!([{
        "provider": "lolalytics",
        "status": "unavailable",
        "reason": "timeout",
        "observedAt": 1794664329,
    }]);
    let _: RecommendationsPayload = roundtrip(&older);
}

#[test]
fn every_synergy_fixture_roundtrips() {
    for name in ["synergies_opgg.json", "synergies_deeplol.json"] {
        let _: SynergiesPayload = roundtrip(&fixture_in(FIXTURES, name));
    }
}

#[test]
fn the_rift_answer_carries_what_the_page_reads() {
    let rec: RecommendationsPayload = roundtrip(&fixture_in(FIXTURES, "recommendations_rift.json"));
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
fn the_aram_answer_carries_its_mode_specific_fields() {
    let rec: RecommendationsPayload = roundtrip(&fixture_in(FIXTURES, "recommendations_aram.json"));
    assert_eq!(rec.champion_id.copied(), Some(131));
    assert_eq!(rec.position.as_deref(), Some("ARAM"));
    assert_eq!(
        rec.patch_status.as_deref(),
        Some("unknown"),
        "the ARAM capture names no current patch"
    );
    let context = rec.context.value().expect("a context");
    assert_eq!(context.queue.as_deref(), Some("ARAM"));
    assert_eq!(rec.core.value().map(Vec::len), Some(3));
    let provenance = rec.provenance.value().expect("provenance per section");
    assert_eq!(provenance.len(), 9);
    assert_eq!(
        provenance["core"].queue.as_deref(),
        Some("ARAM"),
        "every section's provenance names the mode it was fetched for"
    );
    let trends = rec.extra.get("trends").expect("the embedded trends");
    assert_eq!(trends["status"], json!("available"));
    assert_eq!(trends["source"], json!("op.gg"));
}

#[test]
fn explicit_nulls_survive_where_the_producer_writes_them() {
    let unavailable: RecommendationsPayload =
        roundtrip(&fixture_in(FIXTURES, "recommendations_unavailable.json"));
    assert!(matches!(unavailable.provider, Field::Null));
    assert!(matches!(unavailable.patch, Field::Null));
    assert!(matches!(unavailable.skills, Field::Null));
    assert_eq!(unavailable.status.as_deref(), Some("unavailable"));

    let mayhem: RecommendationsPayload =
        roundtrip(&fixture_in(FIXTURES, "recommendations_mayhem.json"));
    assert!(matches!(mayhem.skills, Field::Null));
    let tiers = mayhem.item_recommendations.value().expect("item tiers");
    assert!(!tiers.is_empty());

    // Arena rows lose their win rate in the backend: the key is gone, not
    // `null`, and stays gone.
    let arena: RecommendationsPayload =
        roundtrip(&fixture_in(FIXTURES, "recommendations_arena.json"));
    let core = arena.core.value().expect("core rows");
    assert!(core.iter().all(|row| row.win_rate.is_absent()));

    let opgg: SynergiesPayload = roundtrip(&fixture_in(FIXTURES, "synergies_opgg.json"));
    let synergies = opgg.synergies.value().expect("synergies");
    assert!(matches!(synergies[1].position, Field::Null));
    let matchups = opgg.matchups.value().expect("matchups");
    assert!(matchups.iter().any(|row| matches!(row.games, Field::Null)));

    // The Deeplol fallback only stands in when its matchups are non-empty;
    // the origin is labeled, never silent.
    let deeplol: SynergiesPayload = roundtrip(&fixture_in(FIXTURES, "synergies_deeplol.json"));
    assert_eq!(deeplol.fallback_source, Field::Value("deeplol".to_owned()));
    assert_eq!(deeplol.matchups.value().map(Vec::len), Some(1));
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
    // The preview mock's Ahri answer has no sections and no provenance.
    // Mirrors the mock's Ahri answer (`recommendation` in
    // `tools/preview/mock-bootstrap.js`, the non-Jinx MID branch); the patch
    // is the stand-in for the Data Dragon version the mock reads at runtime.
    let preview = json!({
        "provider": "Preview", "championId": 103,
        "context": { "championId": 103, "queue": "SR", "position": "MID", "region": "GLOBAL", "tier": "emerald", "patch": "16.18.1" },
        "itemPopularity": [
            { "id": 6653, "pickRate": 0.6, "metric": "item-pick-rate", "source": "preview-fixture" },
            { "id": 3089, "pickRate": 0.5, "metric": "item-pick-rate", "source": "preview-fixture" },
            { "id": 3020, "pickRate": 0.4, "metric": "item-pick-rate", "source": "preview-fixture" },
            { "id": 3135, "pickRate": 0.3, "metric": "item-pick-rate", "source": "preview-fixture" },
        ],
        "position": "MID", "patch": "16.18.1",
        "runePages": [
            { "runes": [8112, 8126, 8137, 8135], "secondary": [8009, 8014], "shards": [5005, 5008, 5011], "winRate": 0.538, "pickRate": 0.41, "games": 8200 },
            { "runes": [8005, 8009, 9104, 8014], "secondary": [8126, 8137], "shards": [5005, 5008, 5011], "winRate": 0.512, "pickRate": 0.33, "games": 6100 },
        ],
        "spells": [
            { "ids": [4, 14], "pickRate": 0.68, "winRate": 0.534, "games": 12500 },
            { "ids": [4, 12], "pickRate": 0.27, "winRate": 0.549, "games": 4970 },
        ],
        "skills": { "priority": ["Q", "W", "E"], "order": ["Q", "W", "E", "Q", "Q", "R"], "winRate": 0.52, "games": 12500 },
        "starter": [{ "ids": [1052], "winRate": 0.51, "games": 9000 }],
        "core": [
            { "ids": [6653, 3020, 3089], "winRate": 0.54, "games": 8000 },
            { "ids": [3003, 3020, 3089], "winRate": 0.517, "games": 4300 },
        ],
        "boots": [{ "ids": [3020], "winRate": 0.52, "games": 6000 }],
        "prism": [], "late": [6653, 3089],
    });
    let rec: RecommendationsPayload = roundtrip(&preview);
    assert!(rec.sections.is_absent());
    assert!(rec.provenance.is_absent());
}

#[test]
fn sources_roundtrip_when_present_and_stay_absent_on_old_answers() {
    // An older cache entry carries no `sources` at all: the field stays
    // absent (and out of `extra`), so the answer re-serializes unchanged.
    let old: RecommendationsPayload = roundtrip(&fixture_in(FIXTURES, "recommendations_rift.json"));
    assert!(old.sources.is_absent());
    assert!(
        !old.extra.contains_key("sources"),
        "sources is a named field, not an extra"
    );

    // A populated `sources` roundtrips row by row, explicit nulls included.
    let mut with_sources = fixture_in(FIXTURES, "recommendations_rift.json");
    with_sources["sources"] = json!([
        {
            "provider": "op.gg", "championId": 222, "mode": "RIFT", "modeVariant": null,
            "queue": "SR", "position": "ADC", "region": "EUW", "tier": "emerald",
            "patch": "16.19", "stale": false, "core": [3071, 3156, 3031],
        },
        {
            "provider": "lolalytics", "championId": 222, "mode": "RIFT", "modeVariant": null,
            "queue": "SR", "position": "ADC", "region": "GLOBAL", "tier": "emerald",
            "patch": null, "stale": true, "core": [3071, 3031],
        },
    ]);
    let rec: RecommendationsPayload = roundtrip(&with_sources);
    let rows = rec.sources.value().expect("sources");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].provider.as_deref(), Some("op.gg"));
    assert_eq!(rows[0].champion_id.copied(), Some(222));
    assert!(matches!(rows[0].mode_variant, Field::Null));
    assert_eq!(rows[0].stale.copied(), Some(false));
    assert_eq!(
        rows[0].core.value().map(Vec::as_slice),
        Some([3071, 3156, 3031].as_slice())
    );
    assert_eq!(rows[1].provider.as_deref(), Some("lolalytics"));
    assert!(matches!(rows[1].patch, Field::Null));
    assert_eq!(rows[1].stale.copied(), Some(true));
    assert_eq!(rows[1].core.value().map(Vec::len), Some(2));
}
