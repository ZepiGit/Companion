use companion_core::items::ItemDb;
use companion_core::live_board::facts::{
    gold, inventory_known, item_delta, role_opponent, team_facts, team_values, Channel,
};
use serde_json::{json, Value};

fn db() -> ItemDb {
    let raw = serde_json::from_str(include_str!("fixtures/dd-item-16.24.1-slice.json")).unwrap();
    ItemDb::from_data_dragon(&raw, None, "16.24.1", "en_US")
        .unwrap()
        .with_versions(Some("16.24.1".into()), Some("16.24.1".into()))
}

fn player(team: &str, key: &str, me: bool, position: Option<&str>, items: Value) -> Value {
    json!({
        "team": team,
        "key": key,
        "isMe": me,
        "position": position,
        "items": items
    })
}

fn aram() -> Value {
    let mut players = Vec::new();
    for i in 0..5 {
        players.push(player("ORDER", &format!("a{i}"), i == 0, None, json!([])));
    }
    for i in 0..5 {
        players.push(player("CHAOS", &format!("b{i}"), false, None, json!([])));
    }
    json!({
        "inGame": true,
        "mode": "ARAM",
        "gameMode": "ARAM",
        "queueId": 450,
        "mapId": 12,
        "team": "ORDER",
        "players": players
    })
}

#[test]
fn team_values_deduplicate_roster_keys_and_require_known_bags() {
    let db = db();
    let mut live = aram();
    live["players"][0]["items"] = json!([
        {"id": 3072, "count": 2, "slot": 0},
        {"id": 1001, "count": 1, "slot": 1}
    ]);
    assert_eq!(team_values(&live, &db), Some((7_100.0, 0.0)));

    live["players"][1]["items"] = Value::Null;
    assert_eq!(team_values(&live, &db), None);
    live["players"][1]["items"] = json!([]);
    live["players"][1]["key"] = json!("b0");
    assert_eq!(team_values(&live, &db), None);
}

#[test]
fn item_delta_uses_role_pair_on_rift_and_rejects_ambiguous_pairs() {
    let db = db();
    let mut live = json!({
        "inGame": true,
        "mode": "RIFT",
        "gameMode": "CLASSIC",
        "queueId": 420,
        "mapId": 11,
        "team": "ORDER",
        "players": [
            player("ORDER", "me", true, Some("BOTTOM"), json!([{"id": 3072, "count": 1, "slot": 0}])),
            player("CHAOS", "enemy", false, Some("ADC"), json!([])),
        ]
    });
    assert_eq!(
        role_opponent(&live).and_then(|player| player["key"].as_str()),
        Some("enemy")
    );
    assert_eq!(item_delta(&live, &db), Some(3400.0));

    live["players"].as_array_mut().unwrap().push(player(
        "CHAOS",
        "enemy2",
        false,
        Some("ADC"),
        json!([]),
    ));
    assert!(role_opponent(&live).is_none());
    assert!(item_delta(&live, &db).is_none());
}

#[test]
fn a_lane_without_an_opponent_is_unknown_not_a_panic() {
    let live = json!({
        "inGame": true,
        "mode": "RIFT",
        "gameMode": "CLASSIC",
        "queueId": 420,
        "mapId": 11,
        "team": "ORDER",
        "players": [
            player("ORDER", "me", true, Some("TOP"), json!([])),
            player("CHAOS", "enemy", false, Some("ADC"), json!([])),
        ]
    });
    assert!(role_opponent(&live).is_none());
    assert!(item_delta(&live, &db()).is_none());
}

#[test]
fn gold_validity_and_inventory_presence_never_turn_unknown_into_zero() {
    let mut live = aram();
    live["gold"] = json!(2399.5);
    assert_eq!(gold(&live), Some(2399.5));
    live["validity"] = json!({"gold": false});
    assert_eq!(gold(&live), None);
    live["validity"] = json!({"gold": true});
    assert_eq!(gold(&live), Some(2399.5));
    assert!(inventory_known(&live));
    live["players"][0]["items"] = Value::Null;
    assert!(!inventory_known(&live));
}

#[test]
fn partial_channels_are_omitted_for_the_whole_side_without_a_dominant_claim() {
    let mut live = aram();
    for player in live["players"].as_array_mut().unwrap() {
        player["damageEstimate"] = json!({"physical":1, "magic":3, "true":8});
        if player["team"] == "ORDER" {
            player["damageToChampions"] = json!({"physical":8, "magic":2, "true":9});
        }
    }
    live["players"][0]["damageToChampions"]["true"] = Value::Null;
    live["players"][9]["damageEstimate"]["true"] = Value::Null;
    let [ally, enemy] = team_facts(&live).sides;
    for (side, estimated, percentages) in [(ally, false, [80, 20, 0]), (enemy, true, [25, 75, 0])] {
        let damage = side.damage.unwrap();
        assert_eq!(damage.estimated, estimated);
        assert_eq!(damage.available, [true, true, false]);
        assert_eq!(damage.percentages, percentages);
        assert_eq!(side.dominant, None);
        assert!(!side.true_heavy);
    }
}

#[test]
fn class_damage_profile_requires_five_traits_and_four_same_channels() {
    let mut live = aram();
    for (i, player) in live["players"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        player["traits"] =
            json!({"frontline": i == 0, "damage": if i < 4 { "physical" } else { "magic" }});
    }
    let facts = team_facts(&live);
    assert_eq!(facts.sides[0].class_dominant, Some(Channel::Physical));
    live["players"][4]["traits"]["damage"] = json!("hybrid");
    assert_eq!(team_facts(&live).sides[0].class_dominant, None);
}
