use companion_core::items::ItemDb;
use companion_core::live_board::aram::{aram_view, AramView, NeedKind};
use companion_core::live_board::facts::team_facts;
use companion_core::overlay::item_diff::{compute_priced, ItemDiffLive};
use serde_json::{json, Value};

fn db() -> ItemDb {
    let raw = serde_json::from_str(include_str!("fixtures/dd-item-16.24.1-slice.json")).unwrap();
    ItemDb::from_data_dragon(&raw, None, "16.24.1", "en_US")
        .unwrap()
        .with_versions(Some("16.24.1".into()), Some("16.24.1".into()))
}

fn live() -> Value {
    let players = (0..10)
        .map(|i| {
            json!({
                "team": if i < 5 { "CHAOS" } else { "ORDER" },
                "key": format!("p{i}"), "isMe": i == 0, "items": []
            })
        })
        .collect::<Vec<_>>();
    json!({
        "inGame": true, "mode": "ARAM", "gameMode": "ARAM", "queueId": 450,
        "mapId": 12, "gamePatch": "16.24.1", "team": "CHAOS", "players": players
    })
}

fn view(live: &Value, db: Option<&ItemDb>) -> AramView {
    aram_view(live, db, &team_facts(live)).unwrap()
}

#[test]
fn no_aram_reactions_in_other_queues_or_after_game_end() {
    for (field, value) in [
        ("inGame", json!(false)),
        ("mode", json!("MAYHEM")),
        ("queueId", json!(2400)),
        ("queueId", json!(3270)),
        ("queueId", json!(1700)),
        ("queueId", json!(99999)),
    ] {
        let mut game = live();
        game[field] = value;
        assert_eq!(aram_view(&game, None, &team_facts(&game)), None);
    }
}

#[test]
fn item_delta_is_the_overlay_value_not_gold_and_requires_ten_known_bags() {
    let db = db();
    let mut game = live();
    game["gold"] = json!(9999);
    game["players"][5]["items"] = json!([{"id":3072,"count":1,"slot":0}]);
    for (count, expected) in [(0, -3400.0), (1, 0.0), (2, 3400.0)] {
        game["players"][0]["items"] = json!([{"id":3072,"count":count,"slot":0}]);
        let raw: ItemDiffLive = serde_json::from_value(game.clone()).unwrap();
        let overlay = compute_priced(&raw, &|id| Some(db.item(id as i64)?.gold as f64)).unwrap();
        let value = view(&game, Some(&db)).value.unwrap();
        assert_eq!(value.delta, expected);
        assert_eq!(Some(value.delta), overlay.delta);
        assert_eq!(value.own, overlay.left.known_value);
        assert_eq!(value.enemy, overlay.right.known_value);
    }
    game["gamePatch"] = json!("16.25.1");
    let stale = view(&game, Some(&db)).value.unwrap();
    assert!(stale.patch_conflict);
    assert_eq!(stale.delta, 3400.0);
    for invalid in [Value::Null, json!([{"id":9999999,"count":1,"slot":0}])] {
        game["players"][1]["items"] = invalid;
        assert!(view(&game, Some(&db)).value.is_none());
    }
    game["players"][1]["items"] = json!([]);
    game["players"].as_array_mut().unwrap().pop();
    assert!(view(&game, Some(&db)).value.is_none());
}

#[test]
fn evidence_counts_carriers_and_coverage_is_unknown_if_one_ally_is_unpriced() {
    let db = db();
    let mut game = live();
    game["players"][5]["items"] = json!([
        {"id":3072,"count":1,"slot":0}, {"id":3153,"count":1,"slot":1}
    ]);
    assert!(view(&game, Some(&db)).needs.is_empty());
    game["players"][6]["items"] = json!([{"id":3153,"count":1,"slot":0}]);
    let need = view(&game, Some(&db)).needs[0];
    assert_eq!(need.kind, NeedKind::EnemyLifesteal);
    assert_eq!(need.n, 2);
    assert!(!need.estimated);
    assert_eq!(need.covered, Some(false));
    game["players"][1]["items"] = json!([{"id":3165,"count":1,"slot":0}]);
    assert_eq!(view(&game, Some(&db)).needs[0].covered, Some(true));
    game["players"][4]["items"] = Value::Null;
    assert_eq!(view(&game, Some(&db)).needs[0].covered, None);
    game["players"][4]["items"] = json!([]);
    game["players"][1]["items"][0]["count"] = json!(0);
    assert_eq!(view(&game, Some(&db)).needs[0].covered, Some(false));
    game["players"][6]["key"] = json!("p5");
    assert!(view(&game, Some(&db)).needs.is_empty());
}

// https://www.murderbridge.com/champion/{slug}/stats/ — 16.15.1, retrieved 2026-12-17.
// Games; physical, magical, true to champions; healed, taken, self mitigated, CC.
const SAMPLES: [(&str, u32, [f64; 7]); 12] = [
    (
        "jinx",
        23274,
        [
            26927.22, 1117.31, 390.55, 4055.92, 23721.11, 10863.25, 25.69,
        ],
    ),
    (
        "ashe",
        22857,
        [23205.38, 4389.62, 457.81, 3848.25, 23096.43, 11734.2, 46.51],
    ),
    (
        "ezreal",
        24307,
        [22342.39, 11434.5, 375.1, 5243.27, 25118.3, 12684.56, 1.0],
    ),
    (
        "sona",
        10098,
        [
            2154.52, 12596.91, 449.33, 14286.91, 23748.68, 15911.65, 16.3,
        ],
    ),
    (
        "soraka",
        9834,
        [774.46, 8454.3, 296.54, 30055.92, 22484.2, 13567.23, 60.42],
    ),
    (
        "aatrox",
        5166,
        [
            25613.98, 2258.32, 1029.1, 17067.74, 43406.87, 46559.52, 21.28,
        ],
    ),
    (
        "leona",
        9359,
        [6070.32, 12315.31, 992.43, 6273.55, 46576.32, 66718.9, 61.4],
    ),
    (
        "nautilus",
        15663,
        [5669.11, 11747.6, 895.09, 4997.06, 43490.42, 74060.31, 89.49],
    ),
    (
        "ornn",
        7702,
        [8443.38, 11335.29, 937.23, 7239.33, 54933.85, 70035.4, 47.2],
    ),
    (
        "xerath",
        21726,
        [539.44, 30546.89, 689.11, 1544.67, 18925.83, 8754.06, 33.91],
    ),
    (
        "ziggs",
        20998,
        [797.48, 30802.74, 782.38, 1737.61, 21113.78, 8557.23, 26.04],
    ),
    (
        "velkoz",
        20276,
        [611.23, 25505.82, 6771.37, 2358.59, 21232.52, 9875.8, 37.36],
    ),
];

fn estimate(player: &mut Value, index: usize) {
    let (slug, games, [physical, magic, pure, healed, taken, mitigated, cc]) = SAMPLES[index];
    player["championKey"] = json!(slug);
    player["damageEstimate"] = json!({
        "source":"MurderBridge", "mode":"ARAM", "sourcePatch":"16.15.1", "games":games,
        "physical":physical, "magic":magic, "true":pure, "healed":healed,
        "damageTaken":taken, "selfMitigated":mitigated, "cc":cc
    });
}

#[test]
fn estimates_only_supply_both_damage_profiles_without_item_prices() {
    let mut game = live();
    for (slot, sample) in [0, 1, 2, 3, 11, 4, 6, 7, 9, 10].into_iter().enumerate() {
        let player = &mut game["players"][slot];
        player["damageToChampions"] = Value::Null;
        estimate(player, sample);
    }
    let facts = team_facts(&game);
    for side in &facts.sides {
        assert_eq!(side.damage.map(|share| share.estimated), Some(true));
        assert_eq!(side.stale, Some(true));
    }
    let reaction = aram_view(&game, None, &facts).unwrap();
    assert!(reaction.value.is_none());
    assert_eq!(reaction.needs[0].kind, NeedKind::EnemyHealing);
    assert_eq!(reaction.needs[0].covered, None);
}

#[test]
fn mixed_availability_chooses_one_source_per_side() {
    let mut game = live();
    for (i, player) in game["players"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        player["damageToChampions"] = json!({"physical":60,"magic":35,"true":5});
        player["damageEstimate"] = json!({"physical":20,"magic":70,"true":10});
        if i == 9 {
            player["damageToChampions"] = Value::Null;
        }
    }
    let [ally, enemy] = team_facts(&game).sides;
    let observed = ally.damage.unwrap();
    let estimated = enemy.damage.unwrap();
    assert!(!observed.estimated);
    assert_eq!(observed.percentages, [60, 35, 5]);
    assert!(estimated.estimated);
    assert_eq!(estimated.percentages, [20, 70, 10]);
    assert_eq!(
        ally.dominant,
        Some(companion_core::live_board::Channel::Physical)
    );
    assert_eq!(
        enemy.dominant,
        Some(companion_core::live_board::Channel::Magic)
    );
}

#[test]
fn public_samples_distinguish_healing_frontline_initiation_and_high_damage_ratio() {
    let mut game = live();
    for (i, player) in game["players"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        estimate(player, i);
    }
    for i in 0..SAMPLES.len() {
        // Four fixed reference champions, swapping one row to isolate each signal.
        for (slot, sample) in (0..5).filter(|sample| *sample != i).take(4).enumerate() {
            estimate(&mut game["players"][slot], sample);
        }
        estimate(&mut game["players"][4], i);
        let facts = team_facts(&game);
        let side = &facts.sides[0];
        let kit = side.kit.as_ref().unwrap();
        assert_eq!(side.stale, Some(true));
        assert_eq!(side.source_patch.as_deref(), Some("16.15.1"));
        assert_eq!(kit.heal, if i <= 5 { 2 } else { 1 });
        assert_eq!(kit.heal_top, i <= 4);
        assert_eq!(kit.frontline, u8::from((5..=8).contains(&i)));
        assert_eq!(kit.engage, u8::from((6..=8).contains(&i)));
        assert_eq!(kit.poke, u8::from(i >= 9));
    }
}

#[test]
fn inventory_precedes_estimates_and_partial_stats_remove_only_the_affected_side() {
    let mut game = live();
    let db = db();
    for (slot, sample) in [0, 1, 2, 3, 11, 4, 6, 7, 9, 10].into_iter().enumerate() {
        estimate(&mut game["players"][slot], sample);
    }
    let kinds = |game: &Value, db: Option<&ItemDb>| {
        view(game, db)
            .needs
            .into_iter()
            .map(|n| n.kind)
            .collect::<Vec<_>>()
    };
    use NeedKind::*;
    assert_eq!(
        kinds(&game, None),
        [EnemyHealing, NoOwnFrontline, EnemyEngage]
    );
    for slot in [5, 6] {
        game["players"][slot]["items"] = json!([
            {"id":3072,"count":1,"slot":0}, {"id":3143,"count":1,"slot":1}
        ]);
    }
    assert_eq!(
        kinds(&game, Some(&db)),
        [EnemyLifesteal, EnemyArmor, EnemyHealing]
    );
    game["players"][5]["damageEstimate"]["games"] = json!(499);
    assert_eq!(kinds(&game, None), [NoOwnFrontline]);
    game["players"][5]["damageEstimate"]["games"] = json!(500);
    estimate(&mut game["players"][5], 5);
    assert_eq!(kinds(&game, None), [NoOwnFrontline, EnemyEngage, EnemyPoke]);
    game["players"][0]["damageEstimate"]["cc"] = Value::Null;
    assert_eq!(kinds(&game, None), [EnemyEngage, EnemyPoke]);
}
