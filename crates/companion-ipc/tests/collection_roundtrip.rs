//! Roundtrip tests for the payloads of the collection and pool commands. The
//! fixtures under `tests/fixtures/profile/` are written by the producers' own
//! tests in `companion-backend` (`game_watcher.rs` for `get_collection`,
//! `match_history.rs` for the `championPerformance` rows of
//! `get_profile_stats`): those tests fail when the producers drift from the
//! files, so what is read here is what the backend writes. The preview
//! fixture of the Live Suite is pinned the same way. Every payload
//! deserializes into the typed shape and serializes back to the same JSON, key
//! sets and explicit `null`s included.

// The scenario helpers of the shared module are not used by this oracle.
#[allow(dead_code)]
mod common;

use common::{assert_json_close, repo_root};
use companion_ipc::{
    ChampionPerformance, Collection, GetCollectionArgs, GetCollectionAssetArgs, InventoryEntry,
    ProfileStatsPayload,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;

fn producer_fixture(name: &str) -> Value {
    let path = repo_root()
        .join("crates/companion-ipc/tests/fixtures/profile")
        .join(name);
    serde_json::from_str(&fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}")))
        .expect("the fixture parses")
}

/// The preview mock's collection (tools/preview/fixtures.js), as the oracle
/// of the collection page recorded it.
fn preview_collection() -> Value {
    let path = repo_root().join("crates/companion-core/tests/golden/profile_collection.json");
    let file: Value = serde_json::from_str(&fs::read_to_string(path).expect("the golden exists"))
        .expect("the golden parses");
    file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == "fixture-collection")
        .expect("the fixture is recorded")["result"]
        .clone()
}

fn roundtrip<T>(payload: &Value) -> T
where
    T: Serialize + DeserializeOwned + std::fmt::Debug,
{
    let typed: T = serde_json::from_value(payload.clone()).unwrap_or_else(|error| {
        panic!("payload deserializes into the typed shape: {error}: {payload}")
    });
    let back = serde_json::to_value(&typed).expect("typed payload serializes");
    assert_json_close(&back, payload);
    typed
}

#[test]
fn the_producer_answer_with_metadata_roundtrips() {
    let collection: Collection = roundtrip(&producer_fixture("collection.json"));
    assert_eq!(collection.total_skins.get(), Some(7));
    assert_eq!(collection.owned_skins().len(), 4);
    let first = &collection.owned_skins()[0];
    assert_eq!(first.skin_id.get(), Some(103014));
    assert_eq!(first.rarity.as_str(), Some("epic"));
    assert_eq!(first.chromas.get(), Some(2), "the measured chroma count");
    assert!(
        collection.owned_skins()[1].chromas.is_missing(),
        "no count, no key"
    );
    assert_eq!(collection.catalog.value().map(Vec::len), Some(6));
    assert_eq!(collection.icon_list().len(), 2);
    assert!(
        matches!(&collection.icon_list()[0], InventoryEntry::Item(item) if item.img.is_some()),
        "an icon the metadata knows carries its CDragon path"
    );
    let wards = collection.ward_list();
    assert_eq!(wards.len(), 3);
    assert_eq!(wards[0].group(), Some("Harrowing 2012"));
    assert!(
        wards[1].img().is_none(),
        "no path: the page fetches the emblem"
    );
    assert_eq!(wards[2].id(), Some(99), "an unknown id stays a bare entry");
    assert_eq!(wards[2].name(), None);
    assert!(!collection.is_empty());
}

#[test]
fn the_producer_answer_without_metadata_roundtrips() {
    let collection: Collection = roundtrip(&producer_fixture("collection_offline.json"));
    assert!(
        collection.catalog.is_missing(),
        "no catalog without metadata"
    );
    assert!(collection
        .owned_skins()
        .iter()
        .all(|skin| skin.name.is_missing()
            && skin.rarity.is_missing()
            && skin.chromas.is_missing()));
    assert_eq!(collection.total_skins.get(), Some(0));
}

#[test]
fn no_client_is_an_empty_object_not_an_error() {
    let collection: Collection = roundtrip(&producer_fixture("collection_empty.json"));
    assert!(collection.is_empty());
    assert!(serde_json::from_value::<Collection>(json!({"icons": []}))
        .expect("a collection")
        .icon_list()
        .is_empty());
    assert!(
        !serde_json::from_value::<Collection>(json!({"icons": []}))
            .expect("a collection")
            .is_empty(),
        "a key that names a section is not an empty answer"
    );
}

#[test]
fn the_preview_fixture_roundtrips_with_bare_and_enriched_icons() {
    let collection: Collection = roundtrip(&preview_collection());
    let icons = collection.icon_list();
    assert!(icons
        .iter()
        .any(|icon| matches!(icon, InventoryEntry::Id(23))));
    assert!(icons
        .iter()
        .any(|icon| matches!(icon, InventoryEntry::Item(item) if item.img.is_some())));
    assert_eq!(collection.owned_skins().len(), 6);
    assert_eq!(collection.catalog.value().map(Vec::len), Some(11));
}

#[test]
fn an_unknown_key_and_a_wrong_typed_section_survive_the_roundtrip_as_they_read() {
    // A key no type knows is kept (the snapshot cache and later backends add
    // keys); a section of the wrong type reads as absent, so the page does not
    // fail on it.
    let with_extra: Collection = roundtrip(&json!({"skins": [], "futureSection": [1, 2]}));
    assert_eq!(with_extra.extra["futureSection"], json!([1, 2]));
    let wrong: Collection =
        serde_json::from_value(json!({"skins": "x", "icons": [1]})).expect("a lenient read");
    assert!(wrong.owned_skins().is_empty());
    assert_eq!(wrong.icon_list().len(), 1);
}

#[test]
fn an_explicit_null_stays_a_null_and_a_missing_key_stays_missing() {
    let payload = json!({
        "skins": [
            {"skinId": 1001, "championId": 1, "num": 1, "name": null},
            {"skinId": 1002, "championId": 1, "num": 2}
        ],
        "wards": [{"id": 5, "name": null, "group": null, "img": null}, 7]
    });
    let collection: Collection = roundtrip(&payload);
    assert!(!collection.owned_skins()[0].name.is_missing());
    assert!(collection.owned_skins()[1].name.is_missing());
}

#[test]
fn the_arguments_match_the_calls_the_old_ui_makes() {
    // `invoke("get_collection", { puuid: validPuuid(puuid) ?? null, catalog: withCatalog || null })`.
    let own = serde_json::to_value(GetCollectionArgs {
        puuid: None,
        catalog: None,
    })
    .expect("args serialize");
    assert_eq!(own, json!({"puuid": null, "catalog": null}));
    let other = serde_json::to_value(GetCollectionArgs {
        puuid: Some("abc".to_owned()),
        catalog: Some(true),
    })
    .expect("args serialize");
    assert_eq!(other, json!({"puuid": "abc", "catalog": true}));
    // `invoke("get_collection_asset", { url })`.
    let asset = serde_json::to_value(GetCollectionAssetArgs {
        url: "https://cdn.communitydragon.org/latest/ward/1".to_owned(),
    })
    .expect("args serialize");
    assert_eq!(
        asset,
        json!({"url": "https://cdn.communitydragon.org/latest/ward/1"})
    );
}

#[test]
fn the_pool_rows_of_the_producer_roundtrip_with_their_explicit_null() {
    let rows = producer_fixture("champion_performance.json");
    let typed: Vec<ChampionPerformance> = roundtrip(&rows);
    assert_eq!(typed.len(), 2);
    assert!(
        !typed[0].wins.is_missing() && typed[0].wins.get().is_none(),
        "an unknown result is an explicit null, apart from a missing key"
    );
    assert!(typed[1].kda.is_missing(), "no triple, no kda key");
    assert_eq!(typed[1].wins.get(), Some(1.0));
    assert_eq!(typed[0].kda.get(), Some(6.33));
}

#[test]
fn the_stats_payload_carries_the_typed_pool_rows_next_to_the_other_aggregates() {
    let preview = {
        let path = repo_root().join("crates/companion-core/tests/golden/profile_payloads.json");
        let file: Value =
            serde_json::from_str(&fs::read_to_string(path).expect("the golden exists"))
                .expect("the golden parses");
        file["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .find(|case| case["id"] == "profile-stats")
            .expect("the stats fixture is recorded")["result"]
            .clone()
    };
    let stats: ProfileStatsPayload = roundtrip(&preview);
    assert_eq!(stats.champion_performance.len(), 4);
    let ids: Vec<_> = stats
        .champion_performance
        .iter()
        .map(|row| row.champion_id.get())
        .collect();
    assert_eq!(ids, [Some(15), Some(222), Some(40), Some(51)]);
}
