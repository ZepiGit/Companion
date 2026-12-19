use std::collections::BTreeMap;

use companion_core::i18n::Lang;
use companion_core::items::{Acquisition, Item, ItemContext, ItemDb, ItemMode, Provenance};
use companion_core::live_board::synergy::{advice, tags};
use serde_json::json;

const PATCH: &str = "16.24.1";
const EVIDENCE: &str = include_str!("fixtures/augment-mechanics-16.24.json");

fn arena_rules() -> ItemContext {
    ItemContext {
        mode: ItemMode::Arena,
        map_id: Some(30),
        asset_version: Some(PATCH.to_owned()),
        mode_variant: None,
        champion_id: Some(103),
    }
}

fn item(id: i64, tags: &[&str], acquisition: Acquisition) -> Item {
    Item {
        name: format!("item-{id}"),
        gold: 2750,
        image: None,
        maps: [("30".to_owned(), json!(true))].into_iter().collect(),
        sr: false,
        from: Vec::new(),
        special_recipe: 0,
        is_final: true,
        purchasable: acquisition == Acquisition::Purchase,
        in_store: acquisition == Acquisition::Purchase,
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        consumable: false,
        required_champion: None,
        required_ally: None,
        mode_variant: None,
        acquisition,
        asset_version: PATCH.to_owned(),
        locale: "en_US".to_owned(),
        provenance: Provenance {
            schema: "fixture".to_owned(),
            data_dragon: "fixture".to_owned(),
            cdragon_patch: Some("16.24".to_owned()),
            plugin: Some("fixture".to_owned()),
            catalog: Some("fixture".to_owned()),
            variant_known: true,
            epicness: Some(9),
            required_level: Some(99),
        },
    }
}

fn db() -> ItemDb {
    let rows = [
        (
            444636,
            item(
                444636,
                &["AbilityHaste", "SpellDamage"],
                Acquisition::ArenaOffer,
            ),
        ),
        (
            447100,
            item(447100, &["AbilityHaste"], Acquisition::ArenaOffer),
        ),
        (223073, item(223073, &["Health"], Acquisition::Purchase)),
    ]
    .into_iter()
    .collect::<BTreeMap<_, _>>();
    ItemDb::from_parts(rows, BTreeMap::new())
        .with_versions(Some(PATCH.to_owned()), Some(PATCH.to_owned()))
}

#[test]
fn fixture_contains_only_checked_patch_mode_records() {
    let fixture: serde_json::Value = serde_json::from_str(EVIDENCE).expect("fixture JSON");
    assert_eq!(fixture["patch"], "16.24");
    assert_eq!(fixture["arena"]["back_to_basics"]["id"], 4);
    assert_eq!(fixture["arena"]["cant_touch_this"]["id"], 11);
    assert_eq!(fixture["arena"]["eureka"]["id"], 30);
    assert_eq!(fixture["arena"]["dashing"]["id"], 19);
    assert_eq!(fixture["mayhem"]["bread_and_butter"]["id"], 1103);
}

#[test]
fn tags_are_empty_for_unverified_mode_or_patch() {
    assert_eq!(tags("ARENA", PATCH, 30), &["AbilityHaste", "SpellDamage"]);
    assert!(tags("RIFT", PATCH, 30).is_empty());
    assert!(tags("ARENA", "16.23.1", 30).is_empty());
    assert!(tags("ARENA", PATCH, 9999).is_empty());
}

#[test]
fn back_to_basics_always_exposes_the_lockout_and_adds_a_marked_conflict() {
    let live = json!({"championId": 103, "items": []});
    let rules = arena_rules();
    for (mode, id) in [("ARENA", 4), ("MAYHEM", 1004)] {
        let unmarked = advice(mode, PATCH, id, &live, None, &rules, &[], Lang::En);
        assert_eq!(
            unmarked.risk.as_deref(),
            Some("Your Ultimate cannot be used.")
        );
    }

    let marked = advice("ARENA", PATCH, 4, &live, None, &rules, &[11], Lang::De);
    assert!(marked
        .risk
        .as_deref()
        .is_some_and(|text| text.contains("Konflikt")));
}

#[test]
fn eureka_uses_a_legal_ap_item_but_does_not_invent_one() {
    let live = json!({"championId": 103, "items": [{"id": 444636}]});
    let eureka_advice = advice(
        "ARENA",
        PATCH,
        30,
        &live,
        Some(&db()),
        &arena_rules(),
        &[],
        Lang::En,
    );
    assert!(eureka_advice.item.is_some());

    let no_items = json!({"championId": 103, "items": []});
    let no_items_advice = advice(
        "ARENA",
        PATCH,
        30,
        &no_items,
        Some(&db()),
        &arena_rules(),
        &[],
        Lang::En,
    );
    assert!(no_items_advice.item.is_none());
}

#[test]
fn dashing_is_bound_to_ahri_r_and_patch() {
    let live = json!({"championId": 103});
    let result = advice(
        "ARENA",
        PATCH,
        19,
        &live,
        None,
        &arena_rules(),
        &[],
        Lang::En,
    );
    assert!(result
        .interaction
        .as_deref()
        .is_some_and(|text| text.contains("Ahri") && text.contains('R')));
    for (champion, patch) in [(103, "16.25"), (99, PATCH)] {
        let live = json!({"championId": champion});
        assert!(advice(
            "ARENA",
            patch,
            19,
            &live,
            None,
            &arena_rules(),
            &[],
            Lang::En
        )
        .interaction
        .is_none());
    }
    for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko] {
        let interaction = advice("ARENA", PATCH, 19, &live, None, &arena_rules(), &[], lang)
            .interaction
            .unwrap();
        assert!(interaction.contains('R') && !interaction.contains("Spirit Rush"));
    }
}

#[test]
fn health_synergy_requires_a_legal_owned_health_item() {
    let db = db();
    for (items, expected) in [(vec![], false), (vec![444636], false), (vec![223073], true)] {
        let live = json!({"championId": 103, "players": [{"isMe": true, "items": items}]});
        let result = advice(
            "ARENA",
            PATCH,
            13,
            &live,
            Some(&db),
            &arena_rules(),
            &[],
            Lang::En,
        );
        assert_eq!(result.item.is_some(), expected);
    }
    let live = json!({"items": [223073]});
    let rules = ItemContext {
        mode: ItemMode::Rift,
        map_id: Some(11),
        ..arena_rules()
    };
    assert!(
        advice("ARENA", PATCH, 13, &live, Some(&db), &rules, &[], Lang::En)
            .item
            .is_none()
    );
}

#[test]
fn health_tradeoff_is_explicit_and_no_unverified_augment_is_claimed() {
    let live = json!({"championId": 103});
    let celestial = advice(
        "ARENA",
        PATCH,
        13,
        &live,
        None,
        &arena_rules(),
        &[],
        Lang::Es,
    );
    assert!(celestial
        .risk
        .as_deref()
        .is_some_and(|text| text.contains("reduce")));
    assert!(tags("ARENA", PATCH, 1325).is_empty());
    assert!(advice(
        "ARENA",
        PATCH,
        1325,
        &live,
        None,
        &arena_rules(),
        &[],
        Lang::En
    )
    .reason
    .is_none());
}

#[test]
fn mayhem_bread_and_haste_records_are_mode_bound() {
    let live = json!({"championId": 103});
    let bread = advice(
        "MAYHEM",
        PATCH,
        1103,
        &live,
        None,
        &arena_rules(),
        &[],
        Lang::Ko,
    );
    assert!(bread.reason.is_some());
    assert!(bread
        .ability
        .as_deref()
        .is_some_and(|text| text.ends_with(" Q")));
    assert!(advice(
        "ARENA",
        PATCH,
        1103,
        &live,
        None,
        &arena_rules(),
        &[],
        Lang::En
    )
    .reason
    .is_none());
}
