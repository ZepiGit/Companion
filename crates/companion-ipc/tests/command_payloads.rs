//! Roundtrip oracle for the typed command payloads of the Champs tab: the
//! tier list, the Mayhem pools and a champion's Mayhem augments, plus the
//! `mayhem-tiers` event. Each fixture must deserialize and re-serialize to the
//! same JSON — unknown keys included, because the UI types only name the
//! fields it reads, and explicit `null` members included, because the backend
//! writes them for rates and context fields it has no value for.
//!
//! The fixtures are output of the backend parsers, not of the preview mock.
//! The tier lists are `lolalytics_direct::normalize_tier` over
//! `lolalytics_mid_tier.html` and `lolalytics_aram_tier.html`, run through
//! `recommendations::choose_candidate` (rows trimmed). The pools are
//! `MayhemTiers::apply_refresh` + `snapshot` over the Svelte card fixture of
//! `mayhem.rs` plus a card with description and top champions from the
//! `augment_tiers.rs` tests; the champion list is `parse_mayhem_champion_cards`
//! over `MAYHEM_CHAMP_FIXTURE`. The pages carry no row without a usable rate,
//! so three rows were edited before parsing (Amumu on mid: win rate 101.5 and
//! pick rate null; Syndra: pick rate missing; the first ARAM row: tier 0 and
//! no rates) — `win_rate` and `percentage` turn those into `null`.

// The shared helpers serve every oracle file; this one needs only two of them.
#[allow(dead_code)]
mod common;

use common::{fixture_in, roundtrip};

use companion_ipc::{
    Field, MayhemChampionAugmentsPayload, MayhemTiersEventPayload, MayhemTiersPayload, TierEntry,
    TierListPayload,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

const FIXTURES: &str = "crates/companion-ipc/tests/fixtures";

#[test]
fn the_ranked_tier_list_roundtrips() {
    let list: TierListPayload = roundtrip(&fixture_in(FIXTURES, "tier_list_sr.json"));
    assert_eq!(list.queue.as_deref(), Some("SR"));
    assert_eq!(list.position.as_deref(), Some("MID"));
    assert_eq!(list.region.as_deref(), Some("GLOBAL"));
    assert_eq!(list.tier.as_deref(), Some("emerald"));
    assert_eq!(list.patch.as_deref(), Some("16.17"));
    assert_eq!(list.stale.copied(), Some(false));
    assert_eq!(list.champions.len(), 5);
    assert_eq!(list.champions[0].champion_id, 134);
    assert_eq!(list.champions[0].tier.as_deref(), Some("S"));
    assert_eq!(list.champions[0].win_rate.copied(), Some(0.5215));
}

#[test]
fn a_rate_the_provider_does_not_serve_stays_a_null_member() {
    let list: TierListPayload = roundtrip(&fixture_in(FIXTURES, "tier_list_sr.json"));
    // Syndra: the pick rate is missing from the provider row.
    assert_eq!(list.champions[0].pick_rate, Field::Null);
    assert_eq!(list.champions[0].pick_rate.copied(), None);
    // Amumu is unrated and carries neither rate.
    let amumu = &list.champions[3];
    assert_eq!(amumu.champion_id, 32);
    assert_eq!(amumu.tier, None);
    assert_eq!(
        (&amumu.win_rate, &amumu.pick_rate),
        (&Field::Null, &Field::Null)
    );
    let back = serde_json::to_value(amumu).expect("the row serializes");
    assert_eq!(back["winRate"], Value::Null);
    assert!(back.as_object().unwrap().contains_key("pickRate"));
}

#[test]
fn the_stale_provider_list_with_unrated_rows_roundtrips() {
    let list: TierListPayload = roundtrip(&fixture_in(FIXTURES, "tier_list_aram_stale.json"));
    assert_eq!(
        list.stale.copied(),
        Some(true),
        "the offline marker survives the typing"
    );
    assert_eq!(list.patch.as_deref(), Some("16.17"));
    assert_eq!(list.position, None);
    assert_eq!(list.queue.as_deref(), Some("ARAM"));
    assert_eq!(
        list.champions[2].tier, None,
        "an unrated row keeps its null tier"
    );
    assert_eq!(list.champions[2].win_rate, Field::Null);
    assert!(
        list.extra.contains_key("context"),
        "fields the UI does not read stay in the payload"
    );
}

#[test]
fn the_mayhem_pools_roundtrip() {
    let pools: MayhemTiersPayload = roundtrip(&fixture_in(FIXTURES, "mayhem_tiers.json"));
    assert_eq!(pools.aram.len(), 4);
    assert_eq!(pools.arena.len(), 4);
    let unrated = pools.aram.iter().find(|card| card.tier.is_none());
    assert_eq!(
        unrated.and_then(|card| card.name.as_deref()),
        Some("No honest tier"),
        "an unrated augment keeps its null tier"
    );
    let described = pools
        .aram
        .iter()
        .find(|card| card.id == Some(1004))
        .expect("the card with a description");
    assert_eq!(
        described.description.as_deref(),
        Some("Gain increased Ability Damage.")
    );
    assert_eq!(
        described.top_champions.as_deref(),
        Some(&["Ryze".to_owned(), "Taliyah".to_owned()][..])
    );
    let status = pools
        .status
        .value()
        .expect("the snapshot carries the pool status");
    assert!(status.aram.error.is_none() && status.arena.error.is_none());
}

#[test]
fn a_pool_error_marks_the_pools_as_partial() {
    // The partial snapshot is the healthy one with the arena pool failed:
    // derived here instead of stored as a second copy of the whole payload.
    let mut partial = fixture_in(FIXTURES, "mayhem_tiers.json");
    partial["arena"] = json!([]);
    partial["arenaUpdated"] = json!(0);
    partial["status"]["arena"]["ready"] = json!(false);
    partial["status"]["arena"]["error"] = json!("blitz.gg: HTTP 503");
    partial["metadata"]
        .as_object_mut()
        .expect("the metadata object")
        .remove("arena");
    let partial: MayhemTiersPayload = roundtrip(&partial);
    let status = partial
        .status
        .value()
        .expect("the snapshot carries a status");
    assert_eq!(status.arena.error.as_deref(), Some("blitz.gg: HTTP 503"));
    assert!(status.aram.error.is_none());
    assert!(
        partial.to_pools().pool_error,
        "one failing pool reads as partial"
    );
    assert_eq!(partial.to_pools().aram.len(), 4);
    assert!(partial.arena.is_empty());

    let healthy: MayhemTiersPayload = roundtrip(&fixture_in(FIXTURES, "mayhem_tiers.json"));
    assert!(!healthy.to_pools().pool_error);
    assert_eq!(healthy.to_pools().aram.len(), 4);
}

#[test]
fn a_champions_mayhem_augments_roundtrip() {
    let list: MayhemChampionAugmentsPayload =
        roundtrip(&fixture_in(FIXTURES, "mayhem_champion_augments.json"));
    assert_eq!(list.champion_id.copied(), Some(103));
    assert_eq!(list.slug.as_deref(), Some("ahri"));
    assert_eq!(list.mode.as_deref(), Some("aram-mayhem"));
    assert_eq!(list.augments.len(), 5);
    assert_eq!(
        list.augments[0].id, None,
        "a card without an id keeps a null id"
    );
    assert_eq!(list.augments[4].tier, None);
    assert_eq!(
        list.augments[1].top_champions.as_deref(),
        Some(&["Ryze".to_owned(), "Taliyah".to_owned()][..])
    );
}

#[test]
fn the_mayhem_tiers_events_roundtrip() {
    let event: MayhemTiersEventPayload =
        roundtrip(&fixture_in(FIXTURES, "mayhem_tiers_event.json"));
    assert!(event.ready);
    assert!(!event.cached);
    assert_eq!(
        event.status.arena.error.as_deref(),
        Some("blitz.gg: HTTP 503")
    );
    assert!(event.error.is_none());

    let failed: MayhemTiersEventPayload =
        roundtrip(&fixture_in(FIXTURES, "mayhem_tiers_event_error.json"));
    assert!(!failed.ready);
    assert!(failed
        .error
        .as_deref()
        .is_some_and(|message| message.contains("Arena: blitz.gg: HTTP 503")));
}

/// Every member that may be absent keeps its three states through the typing:
/// left out, `null`, and a value.
#[test]
fn absent_null_and_value_survive_for_every_optional_member() {
    fn each_state<T>(base: &Value, member: &str, value: Value)
    where
        T: Serialize + DeserializeOwned + std::fmt::Debug,
    {
        let mut absent = base.clone();
        absent.as_object_mut().unwrap().remove(member);
        let mut null = base.clone();
        null[member] = Value::Null;
        let mut valued = base.clone();
        valued[member] = value;
        for (state, payload) in [("absent", absent), ("null", null), ("value", valued)] {
            let typed: T = serde_json::from_value(payload.clone())
                .unwrap_or_else(|error| panic!("{member} {state}: {error}"));
            let back = serde_json::to_value(&typed).expect("serializes");
            assert_eq!(
                back.get(member),
                payload.get(member),
                "{member} {state} must come back as it went in"
            );
        }
    }

    let tier_list = fixture_in(FIXTURES, "tier_list_sr.json");
    for (member, value) in [
        ("source", json!("op.gg")),
        ("queue", json!("SR")),
        ("region", json!("EUW")),
        ("tier", json!("gold")),
        ("stale", json!(true)),
    ] {
        each_state::<TierListPayload>(&tier_list, member, value);
    }
    let row = tier_list["champions"][1].clone();
    for (member, value) in [("winRate", json!(0.51)), ("pickRate", json!(0.07))] {
        each_state::<TierEntry>(&row, member, value);
    }
    let pools = fixture_in(FIXTURES, "mayhem_tiers.json");
    each_state::<MayhemTiersPayload>(&pools, "status", pools["status"].clone());
    let card = pools["aram"][0].clone();
    each_state::<companion_ipc::MayhemAugment>(&card, "pickRate", json!(0.12));
    let champion = fixture_in(FIXTURES, "mayhem_champion_augments.json");
    for (member, value) in [
        ("source", json!("blitz.gg")),
        ("mode", json!("aram-mayhem")),
        ("championId", json!(222)),
        ("slug", json!("jinx")),
    ] {
        each_state::<MayhemChampionAugmentsPayload>(&champion, member, value);
    }
}

#[test]
fn the_preview_mock_shapes_parse() {
    // tools/preview/mock-bootstrap.js answers with thinner payloads: no
    // context, no stale flag, augments without description or top champions.
    let list: TierListPayload = serde_json::from_value(json!({
        "source": "Preview", "queue": "SR", "position": "ALL", "patch": "16.17.1",
        "champions": [{ "championId": 103, "tier": "S", "winRate": 0.56, "pickRate": 0.18, "games": 12000, "rank": 1 }],
    }))
    .expect("the mock tier list parses");
    assert_eq!(list.stale, Field::Absent);
    assert_eq!(list.champions[0].pick_rate.copied(), Some(0.18));

    let pools: MayhemTiersPayload = serde_json::from_value(json!({
        "aram": [
            { "id": 1001, "name": "Critical Missile", "tier": "S", "icon": "", "description": "d", "topChampions": ["Jinx"] },
            { "id": 1003, "name": "Recursion", "tier": "S", "icon": "", "description": "no top champions" },
        ],
        "arena": [],
    }))
    .expect("the mock pools parse");
    assert_eq!(pools.status, Field::Absent);
    assert_eq!(pools.aram[1].top_champions, None);
    assert!(!pools.to_pools().pool_error);

    let champion: MayhemChampionAugmentsPayload = serde_json::from_value(json!({
        "source": "blitz.gg", "mode": "aram-mayhem", "championId": 0, "slug": "ahri",
        "augments": [{ "id": 2002, "name": "Preview Gold A", "tier": "A", "icon": "", "description": null, "topChampions": [] }],
    }))
    .expect("the mock champion augments parse");
    assert_eq!(champion.augments[0].description, None);
}

#[test]
fn payload_rows_convert_into_the_core_model() {
    let list: TierListPayload = roundtrip(&fixture_in(FIXTURES, "tier_list_aram_stale.json"));
    let rows = list.to_rows();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].champion_id, 200);
    assert_eq!(rows[0].tier.as_deref(), Some("S"));
    assert_eq!(rows[2].tier, None);
    assert_eq!(rows[0].win_rate, Some(0.6515000000000001));
    assert_eq!(
        (rows[2].win_rate, rows[2].pick_rate),
        (None, None),
        "a null rate reads as no rate"
    );

    let pools: MayhemTiersPayload = roundtrip(&fixture_in(FIXTURES, "mayhem_tiers.json"));
    let converted = pools.to_pools();
    assert_eq!(converted.aram[1].name.as_deref(), Some("Back To Basics"));
    assert_eq!(converted.aram[1].top_champions, ["Ryze", "Taliyah"]);
    assert!(converted.aram[0].top_champions.is_empty());
    let champion: MayhemChampionAugmentsPayload =
        roundtrip(&fixture_in(FIXTURES, "mayhem_champion_augments.json"));
    assert_eq!(champion.to_entries().len(), 5);
}
