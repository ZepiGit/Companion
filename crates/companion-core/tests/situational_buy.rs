//! Focused tests of the situational buy alternatives
//! (`companion_core::overlay::situational_buy`): the conservative rule
//! table over confirmed enemy inventories, threaded into the overlay
//! next-buy model and the live-board next-buy card. The catalog is the
//! checked-in raw Data Dragon 16.24.1 slice
//! (`fixtures/dd-item-16.24.1-slice.json`: the pinned items 3031, 3089,
//! 3072, 3153, 3143, 3075, 3033, 3165, 6609, 3036, 6694, 1055, 2140, 3047
//! plus their full component closure), built through the production
//! importer `ItemDb::from_data_dragon`. The only synthetic row is the
//! isolated `!consumable` case; the preview fixture is a trimmed catalog
//! without those rows.

use std::collections::BTreeMap;

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::items::{Acquisition, Item, ItemContext, ItemDb, ItemMode, Provenance};
use companion_core::live_board::next_buy::{update_gold_target, GoldInputs, NextBuyView};
use companion_core::overlay::next_buy::NextBuyModel;
use companion_core::overlay::situational_buy::{alternatives, SituationalSignal};
use companion_core::prefs::PrefStore;
use serde_json::{json, Value};

const PATCH: &str = "16.24.1";
const SLICE: &str = include_str!("fixtures/dd-item-16.24.1-slice.json");

/// The raw Data Dragon 16.24.1 slice through the production importer.
fn db() -> ItemDb {
    let data: Value = serde_json::from_str(SLICE).expect("the DD slice is JSON");
    ItemDb::from_data_dragon(&data, None, PATCH, "en_US")
        .expect("the DD slice normalizes")
        .with_versions(Some(PATCH.to_owned()), Some(PATCH.to_owned()))
}

// Data Dragon 16.24.1, en_US/item.json: the missing MR and penetration
// rows and their recipe closure (only importer inputs, not descriptions).
fn mr_db() -> ItemDb {
    let mut data: Value = serde_json::from_str(SLICE).unwrap();
    let added: Value = serde_json::from_str(r#"{
        "1006": {"name":"Rejuvenation Bead","tags":["HealthRegen"],"gold":{"base":300,"purchasable":true,"total":300,"sell":120},"maps":{"11":true,"12":true,"22":false,"30":false,"453":true},"into":["3109","3211","323109","3801"],"image":{"full":"1006.png"}},
        "1033": {"name":"Null-Magic Mantle","tags":["SpellBlock"],"gold":{"base":400,"purchasable":true,"total":400,"sell":280},"maps":{"11":true,"12":true,"22":false,"30":false,"453":true},"into":["1057","3140","323050","323190","3193","3050","3001","3211","2524","3155","3105","3111","3190","4632"],"image":{"full":"1033.png"}},
        "3065": {"name":"Spirit Visage","from":["3211","3067"],"tags":["Health","SpellBlock","HealthRegen","CooldownReduction","AbilityHaste"],"gold":{"base":650,"purchasable":true,"total":2700,"sell":1890},"maps":{"11":true,"12":true,"22":false,"30":false,"453":true},"image":{"full":"3065.png"}},
        "3135": {"name":"Void Staff","from":["4630","1026"],"tags":["MagicPenetration","SpellDamage"],"gold":{"base":1050,"purchasable":true,"total":3000,"sell":2100},"maps":{"11":true,"12":true,"22":false,"30":false,"453":true},"image":{"full":"3135.png"}},
        "3211": {"name":"Spectre's Cowl","from":["1028","1033","1006"],"tags":["Health","HealthRegen","SpellBlock"],"gold":{"base":150,"purchasable":true,"total":1250,"sell":875},"maps":{"11":true,"12":true,"22":false,"30":false,"453":true},"into":["2504","3065","6664"],"image":{"full":"3211.png"}},
        "4630": {"name":"Blighting Jewel","from":["1052"],"tags":["MagicPenetration","SpellDamage"],"gold":{"base":700,"purchasable":true,"total":1100,"sell":770},"maps":{"11":true,"12":true,"22":false,"30":false,"453":true},"into":["3135","3137"],"image":{"full":"4630.png"}}
    }"#).unwrap();
    for (id, row) in added.as_object().unwrap() {
        data["data"][id] = row.clone();
    }
    ItemDb::from_data_dragon(&data, None, PATCH, "en_US")
        .unwrap()
        .with_versions(Some(PATCH.to_owned()), Some(PATCH.to_owned()))
}

#[test]
fn magic_resistance_needs_two_enemies_an_ap_target_and_a_verified_remedy() {
    let db = mr_db();
    let mut snapshot = live(vec![
        enemy("E1", "CHAOS", &[3065]),
        enemy("E2", "CHAOS", &[3065]),
    ]);
    let alts = alternatives(&snapshot, &db, &context(), &[4630], &[], 3089);
    assert_eq!(ids(&alts), [3135]);
    assert_eq!(alts[0].net_cost, 1900);
    assert_eq!(alts[0].signal, SituationalSignal::EnemyMagicResist);
    assert!(alternatives(&snapshot, &db, &context(), &[], &[3137], 3089).is_empty());
    assert!(alternatives(&snapshot, &db, &context(), &[], &[], 3031).is_empty());
    let mut items = db.items().clone();
    items
        .get_mut(&3135)
        .unwrap()
        .tags
        .retain(|tag| tag != "MagicPenetration");
    let invalid = ItemDb::from_parts(items, db.name_index().clone());
    assert!(alternatives(&snapshot, &invalid, &context(), &[], &[], 3089).is_empty());
    snapshot["players"][1]["items"][0]["id"] = json!(3211);
    assert!(alternatives(&snapshot, &db, &context(), &[], &[], 3089).is_empty());
}

#[test]
fn arena_never_offers_a_situational_purchase_even_with_legal_item_rows() {
    let db = db();
    let mut items = db.items().clone();
    for item in items.values_mut() {
        item.maps.insert("30".to_owned(), json!(true));
        item.provenance.variant_known = true;
        item.provenance.catalog = Some(PATCH.to_owned());
    }
    let db = ItemDb::from_parts(items, db.name_index().clone());
    let arena = ItemContext {
        mode: ItemMode::Arena,
        map_id: Some(30),
        ..context()
    };
    for id in [3031, 3072, 3153, 3033] {
        assert!(db.can_price_item(id, Some(&arena)));
    }
    assert!(alternatives(&live(lifesteal_pair()), &db, &arena, &[], &[], 3031).is_empty());
}

fn profile_card(snapshot: &Value, rec: &Value) -> NextBuyView {
    let store = PrefStore::with_snapshot(
        "main",
        [("targetMode_v1", "manual"), ("flexTarget_v1", "3089")],
    );
    let mut view = NextBuyView::default();
    let rules = if snapshot["mode"] == "ARAM" {
        ItemContext {
            mode: ItemMode::Aram,
            map_id: Some(12),
            ..context()
        }
    } else {
        context()
    };
    let input = GoldInputs {
        assets: &Assets::default(),
        db: Some(&mr_db()),
        lang: Lang::En,
        live_champion: Some("Ahri"),
        context: &rules,
        owned: Some(&[]),
        gold: Some(2600.1),
        live: Some(snapshot),
        rec: Some(rec),
        team: &companion_core::live_board::team_facts(snapshot),
    };
    update_gold_target(&mut view, &store, &input);
    view
}

fn roster() -> Value {
    let mut players: Vec<_> = (0..10)
        .map(|i| {
            let mut player = enemy(&i.to_string(), if i < 5 { "ORDER" } else { "CHAOS" }, &[]);
            player["isMe"] = json!(i == 0);
            player
        })
        .collect();
    for player in &mut players[5..] {
        player["damageToChampions"] = json!({"physical":20, "magic":70, "true":10});
    }
    live(players)
}

#[test]
fn a_complete_enemy_profile_selects_only_matching_live_resistance_items() {
    let mut snapshot = roster();
    let mut rec = json!({"late":[3143,3065], "patchStatus":"current", "provenance":{"late":{"provider":"Example"}}});
    assert!(profile_card(&snapshot, &rec).alternatives.is_empty());
    snapshot["mode"] = json!("ARAM");
    snapshot["mapId"] = json!(12);
    snapshot["queueId"] = json!(450);
    snapshot["gameMode"] = json!("ARAM");
    let view = profile_card(&snapshot, &rec);
    assert_eq!(view.alternatives[0].item_id, 3065);
    assert!(view.alternatives[0].source.contains("Example"));
    assert!(view.alternatives[0].detail.contains("100"));
    rec["provenance"]["late"]["stale"] = json!(true);
    assert!(profile_card(&snapshot, &rec).alternatives.is_empty());
    rec["provenance"]["late"]["stale"] = json!(false);
    snapshot["players"][5]["damageToChampions"]["true"] = Value::Null;
    assert!(profile_card(&snapshot, &rec).alternatives.is_empty());
    for player in &mut snapshot["players"].as_array_mut().unwrap()[5..] {
        player["damageToChampions"] = json!({"physical":70, "magic":20, "true":10});
    }
    assert_eq!(profile_card(&snapshot, &rec).alternatives[0].item_id, 3143);
    snapshot["players"].as_array_mut().unwrap().pop();
    assert!(profile_card(&snapshot, &rec).alternatives.is_empty());
}

#[test]
fn frontline_estimates_require_allied_traits_role_and_version() {
    let mut snapshot = roster();
    snapshot["position"] = json!("UTILITY");
    snapshot["traitsSource"] = json!({"provider":"Data Dragon", "version":PATCH});
    for player in snapshot["players"].as_array_mut().unwrap() {
        player["damageToChampions"] = Value::Null;
        player["traits"] = json!({"frontline":false, "damage":"magic"});
    }
    let rec = json!({"late":[3065]});
    assert_eq!(
        profile_card(&snapshot, &rec).alternatives[0].reason_key,
        "live.buy.noFrontline"
    );
    snapshot["position"] = json!("ADC");
    assert!(profile_card(&snapshot, &rec).alternatives.is_empty());
    snapshot["position"] = json!("TOP");
    snapshot["players"][1]["traits"] = Value::Null;
    assert!(profile_card(&snapshot, &rec).alternatives.is_empty());
}

/// The real slice plus the one synthetic row: a final, full-price
/// `LifeSteal` item that is consumable, so the `!consumable` gate is
/// isolated (the real elixir 2140 also fails the gold gate and cannot
/// prove it alone).
fn db_with_consumable() -> ItemDb {
    let real = db();
    let mut items = real.items().clone();
    let maps = [("11", json!(true)), ("12", json!(true))]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect::<BTreeMap<String, Value>>();
    items.insert(
        9101,
        Item {
            name: "Test Elixir".to_owned(),
            gold: 3000,
            image: None,
            maps,
            sr: true,
            from: vec![],
            special_recipe: 0,
            is_final: true,
            purchasable: true,
            in_store: true,
            tags: vec!["Damage".to_owned(), "LifeSteal".to_owned()],
            consumable: true,
            required_champion: None,
            required_ally: None,
            mode_variant: None,
            acquisition: Acquisition::Purchase,
            asset_version: PATCH.to_owned(),
            locale: "en_US".to_owned(),
            provenance: Provenance {
                schema: "dd-item+cdragon-itemdata-v1".to_owned(),
                data_dragon: PATCH.to_owned(),
                cdragon_patch: None,
                plugin: None,
                catalog: None,
                variant_known: false,
                epicness: None,
                required_level: None,
            },
        },
    );
    ItemDb::from_parts(items, real.name_index().clone())
        .with_versions(Some(PATCH.to_owned()), Some(PATCH.to_owned()))
}

fn context() -> ItemContext {
    ItemContext {
        mode: ItemMode::Rift,
        map_id: Some(11),
        asset_version: Some(PATCH.to_owned()),
        mode_variant: None,
        champion_id: None,
    }
}

fn enemy(key: &str, team: &str, items: &[i64]) -> Value {
    json!({
        "key": key,
        "team": team,
        "isMe": false,
        "items": items.iter().enumerate().map(|(slot, id)| json!({"id": id, "count": 1, "slot": slot})).collect::<Vec<_>>(),
    })
}

fn live(players: Vec<Value>) -> Value {
    json!({"team": "ORDER", "players": players})
}

fn lifesteal_pair() -> Vec<Value> {
    vec![enemy("E1", "CHAOS", &[3072]), enemy("E2", "CHAOS", &[3153])]
}

fn armor_pair() -> Vec<Value> {
    vec![enemy("E1", "CHAOS", &[3143]), enemy("E2", "CHAOS", &[3075])]
}

fn ids(alts: &[companion_core::overlay::situational_buy::AlternativeBuy]) -> Vec<i64> {
    alts.iter().map(|alt| alt.item_id).collect()
}

fn run(
    players: Vec<Value>,
    target: i64,
    owned: &[i64],
    build: &[i64],
) -> Vec<companion_core::overlay::situational_buy::AlternativeBuy> {
    alternatives(&live(players), &db(), &context(), owned, build, target)
}

#[test]
fn crit_target_suggests_mortal_reminder_on_two_lifesteal_enemies() {
    let alts = run(lifesteal_pair(), 3031, &[], &[]);
    assert_eq!(ids(&alts), vec![3033]);
    assert_eq!(alts[0].signal, SituationalSignal::EnemyLifesteal);
    assert_eq!(alts[0].reason_key, "live.buy.enemyLifesteal");
    assert_eq!(alts[0].enemy_count, 2);
    assert_eq!(alts[0].net_cost, 3000);
    assert_eq!(alts[0].name, "Mortal Reminder");
}

#[test]
fn zero_charge_trinkets_preserve_finished_items_in_either_order() {
    let db = db();
    let mut snapshot = live(lifesteal_pair());
    let trinket = json!({"id":3340,"count":0,"slot":6});
    for player in snapshot["players"].as_array_mut().unwrap() {
        player["items"]
            .as_array_mut()
            .unwrap()
            .push(trinket.clone());
    }
    for _ in 0..2 {
        let alts = alternatives(&snapshot, &db, &context(), &[], &[], 3031);
        assert_eq!(ids(&alts), [3033]);
        assert_eq!(alts[0].enemy_count, 2);
        for player in snapshot["players"].as_array_mut().unwrap() {
            player["items"].as_array_mut().unwrap().reverse();
        }
    }
    snapshot["players"][0]["items"][0]["count"] = json!(0);
    assert!(alternatives(&snapshot, &db, &context(), &[], &[], 3031).is_empty());
}

#[test]
fn malformed_counts_still_disqualify_the_inventory() {
    let db = db();
    let mut snapshot = live(lifesteal_pair());
    for count in [json!(-1), json!("0"), json!(null), json!(0.5)] {
        snapshot["players"][0]["items"][0]["count"] = count;
        assert!(alternatives(&snapshot, &db, &context(), &[], &[], 3031).is_empty());
    }
}

#[test]
fn an_unnamed_alternative_uses_a_language_neutral_id() {
    let real = db();
    let mut items = real.items().clone();
    items.get_mut(&3033).unwrap().name.clear();
    let db = ItemDb::from_parts(items, real.name_index().clone())
        .with_versions(Some(PATCH.to_owned()), Some(PATCH.to_owned()));
    let alts = alternatives(&live(lifesteal_pair()), &db, &context(), &[], &[], 3031);
    assert_eq!(alts[0].name, "#3033");
}

#[test]
fn ap_target_suggests_morellonomicon() {
    let alts = run(lifesteal_pair(), 3089, &[], &[]);
    assert_eq!(ids(&alts), vec![3165]);
    assert_eq!(alts[0].signal, SituationalSignal::EnemyLifesteal);
}

#[test]
fn armor_enemies_suggest_lord_dominiks_on_crit_target() {
    let alts = run(armor_pair(), 3031, &[], &[]);
    assert_eq!(ids(&alts), vec![3036]);
    assert_eq!(alts[0].signal, SituationalSignal::EnemyArmor);
    assert_eq!(alts[0].reason_key, "live.buy.enemyArmor");
}

#[test]
fn noncrit_ad_target_gets_the_noncrit_remedies() {
    // 3072 Bloodthirster is the real slice's Damage-without-critical
    // final item (Damage, LifeSteal; no CriticalStrike tag).
    assert_eq!(ids(&run(lifesteal_pair(), 3072, &[], &[])), vec![6609]);
    assert_eq!(ids(&run(armor_pair(), 3072, &[], &[])), vec![6694]);
    let mut both = lifesteal_pair();
    both.extend(armor_pair().into_iter().map(|mut p| {
        p["key"] = json!(format!("{}b", p["key"].as_str().unwrap()));
        p
    }));
    let alts = run(both, 3072, &[], &[]);
    assert_eq!(
        ids(&alts),
        vec![6609, 6694],
        "wounds before armor, at most two"
    );
}

#[test]
fn both_rules_on_crit_target_never_show_3033_and_3036_together() {
    let mut both = lifesteal_pair();
    both.extend(vec![
        enemy("E3", "CHAOS", &[3143]),
        enemy("E4", "CHAOS", &[3075]),
    ]);
    assert_eq!(ids(&run(both, 3031, &[], &[])), vec![3033]);
}

#[test]
fn doran_blades_never_count_as_lifesteal_evidence() {
    let players = vec![enemy("E1", "CHAOS", &[1055]), enemy("E2", "CHAOS", &[1055])];
    assert!(run(players, 3031, &[], &[]).is_empty());
}

#[test]
fn elixirs_never_count_as_lifesteal_evidence() {
    let players = vec![enemy("E1", "CHAOS", &[2140]), enemy("E2", "CHAOS", &[2140])];
    assert!(run(players, 3031, &[], &[]).is_empty());
}

#[test]
fn a_final_consumable_never_counts_even_at_full_price() {
    // The isolated `!consumable` case: 9101 is final and priced like a
    // complete item, so only its consumable flag can refuse it.
    let players = vec![enemy("E1", "CHAOS", &[9101]), enemy("E2", "CHAOS", &[9101])];
    assert!(alternatives(
        &live(players),
        &db_with_consumable(),
        &context(),
        &[],
        &[],
        3031
    )
    .is_empty());
}

#[test]
fn steelcaps_never_count_as_armor_evidence() {
    let players = vec![enemy("E1", "CHAOS", &[3047]), enemy("E2", "CHAOS", &[3047])];
    assert!(run(players, 3031, &[], &[]).is_empty());
}

#[test]
fn one_enemy_with_two_lifesteal_items_is_only_one_enemy() {
    let players = vec![enemy("E1", "CHAOS", &[3072, 3153])];
    assert!(run(players, 3031, &[], &[]).is_empty());
}

#[test]
fn allies_and_components_give_no_evidence() {
    let allies = vec![enemy("A1", "ORDER", &[3072]), enemy("A2", "ORDER", &[3153])];
    assert!(run(allies, 3031, &[], &[]).is_empty());
    let components = vec![enemy("E1", "CHAOS", &[1001]), enemy("E2", "CHAOS", &[1001])];
    assert!(run(components, 3031, &[], &[]).is_empty());
}

#[test]
fn ambiguous_and_unknown_inventories_give_no_evidence() {
    let duplicated = vec![enemy("E1", "CHAOS", &[3072]), enemy("E1", "CHAOS", &[3153])];
    assert!(run(duplicated, 3031, &[], &[]).is_empty());
    let unknown = vec![
        json!({"key": "E1", "team": "CHAOS", "isMe": false, "items": null}),
        enemy("E2", "CHAOS", &[3153]),
    ];
    assert!(run(unknown, 3031, &[], &[]).is_empty());
}

#[test]
fn a_key_shared_across_teams_or_is_me_is_ambiguous_everywhere() {
    // The same key on an ally row: the enemy row carrying it no longer
    // counts, however eligible it looks on its own (keys are counted
    // across all players first).
    let shared = vec![
        enemy("E1", "CHAOS", &[3072]),
        enemy("E1", "ORDER", &[3153]),
        enemy("E2", "CHAOS", &[3153]),
    ];
    assert!(run(shared, 3031, &[], &[]).is_empty());
    // The same key again with `isMe` set: conflicting identity, no count.
    let mut self_row = enemy("E1", "CHAOS", &[3153]);
    self_row["isMe"] = json!(true);
    let conflicting = vec![
        enemy("E1", "CHAOS", &[3072]),
        self_row,
        enemy("E2", "CHAOS", &[3153]),
    ];
    assert!(run(conflicting, 3031, &[], &[]).is_empty());
}

#[test]
fn unknown_context_missing_team_unknown_target_and_patch_conflict_give_nothing() {
    let db = db();
    assert!(alternatives(
        &live(lifesteal_pair()),
        &db,
        &ItemContext::default(),
        &[],
        &[],
        3031,
    )
    .is_empty());
    let teamless = json!({"players": lifesteal_pair()});
    assert!(alternatives(&teamless, &db, &context(), &[], &[], 3031).is_empty());
    assert!(run(lifesteal_pair(), 999999, &[], &[]).is_empty());
    let mut conflicted = live(lifesteal_pair());
    conflicted["gamePatch"] = json!("15.9.1");
    assert!(alternatives(&conflicted, &db, &context(), &[], &[], 3031).is_empty());
}

#[test]
fn owned_planned_target_and_competing_items_block_the_candidate() {
    assert!(
        run(lifesteal_pair(), 3031, &[3033], &[]).is_empty(),
        "owned"
    );
    assert!(
        run(lifesteal_pair(), 3031, &[], &[3033]).is_empty(),
        "planned"
    );
    assert!(
        run(lifesteal_pair(), 3033, &[], &[]).is_empty(),
        "is the target"
    );
    assert!(
        run(lifesteal_pair(), 3031, &[3071], &[]).is_empty(),
        "penetration covered"
    );
    assert!(
        run(armor_pair(), 3031, &[3071], &[]).is_empty(),
        "penetration covered"
    );
    assert!(
        run(lifesteal_pair(), 3089, &[3075], &[]).is_empty(),
        "wound covered"
    );
    assert!(
        run(lifesteal_pair(), 3031, &[3036], &[]).is_empty(),
        "3036 covers 3033"
    );
}

#[test]
fn net_cost_prices_owned_components_independently() {
    // 1018 Cloak of Agility (600 g) is a direct component of the real
    // 3033 Mortal Reminder (3000 g): 3000 - 600 = 2400.
    let alts = run(lifesteal_pair(), 3031, &[1018], &[]);
    assert_eq!(ids(&alts), vec![3033]);
    assert_eq!(alts[0].net_cost, 2400);
}

#[test]
fn the_overlay_model_carries_alternatives_only_with_rows() {
    let store = PrefStore::with_snapshot(
        "overlay",
        [("targetMode_v1", "manual"), ("flexTarget_v1", "3031")],
    );
    let db = db();
    let mut payload = live(lifesteal_pair());
    payload["inGame"] = json!(true);
    payload["gold"] = json!(0);
    payload["items"] = json!([]);
    payload["champion"] = json!("Jinx");
    payload["queueId"] = json!(420);
    payload["gameMode"] = json!("CLASSIC");
    payload["mapId"] = json!(11);
    payload["assetVersion"] = json!(PATCH);
    let model = NextBuyModel::build(Some(&payload), Some(&db), &store);
    assert_eq!(model.alternatives.len(), 1);
    assert_eq!(model.alternatives[0].id, 3033);
    assert_eq!(model.alternatives[0].reason_key, "live.buy.enemyLifesteal");
    assert_eq!(model.alternatives[0].enemy_count, 2);
    // No signal: the primary target math is untouched and nothing joins it.
    let quiet = NextBuyModel::build(
        Some(&{
            let mut p = payload.clone();
            p["players"] = json!([]);
            p
        }),
        Some(&db),
        &store,
    );
    assert!(quiet.alternatives.is_empty());
    // Not in a game: hidden, and no stale alternatives.
    let mut out = payload.clone();
    out["inGame"] = json!(false);
    let hidden = NextBuyModel::build(Some(&out), Some(&db), &store);
    assert!(hidden.alternatives.is_empty());
    assert!(!hidden.emptied);
}

#[test]
fn the_live_board_card_shows_and_clears_alternatives() {
    let store = PrefStore::with_snapshot(
        "overlay",
        [("targetMode_v1", "manual"), ("flexTarget_v1", "3031")],
    );
    let db = db();
    let assets = Assets::default();
    let ctx = context();
    let snapshot = live(lifesteal_pair());
    let mut view = NextBuyView::default();
    let empty_team = Default::default();
    let input = GoldInputs {
        assets: &assets,
        db: Some(&db),
        lang: Lang::En,
        live_champion: Some("Jinx"),
        context: &ctx,
        owned: Some(&[]),
        gold: Some(0.0),
        live: Some(&snapshot),
        rec: None,
        team: &empty_team,
    };
    update_gold_target(&mut view, &store, &input);
    assert_eq!(view.alternatives.len(), 1);
    assert_eq!(view.alternatives[0].item_id, 3033);
    assert_eq!(view.alternatives[0].name, "Mortal Reminder");
    assert_eq!(view.alternatives[0].reason_key, "live.buy.enemyLifesteal");
    assert_eq!(view.alternatives[0].reason_id, "next-alt-reason-0");
    assert_eq!(view.alternatives[0].enemy_count, 2);
    assert_eq!(view.track.as_ref().unwrap().now, "0");
    let unknown = GoldInputs {
        gold: None,
        ..input
    };
    update_gold_target(&mut view, &store, &unknown);
    assert_eq!(view.gold, "Gold unknown");
    assert_eq!(view.alternatives[0].detail, "Gold unknown");
    assert!(view.progress.is_none() && view.track.is_none() && view.components.is_empty());
    assert!(view.alternatives[0].source.contains(PATCH));
    let missing = GoldInputs {
        owned: None,
        ..unknown
    };
    update_gold_target(&mut view, &store, &missing);
    assert!(view.inventory_unknown && view.row_hidden && view.target_net.is_none());
    assert!(view.alternatives.is_empty());
    let bare = GoldInputs {
        live: None,
        owned: Some(&[]),
        ..missing
    };
    update_gold_target(&mut view, &store, &bare);
    assert!(view.alternatives.is_empty());
}
