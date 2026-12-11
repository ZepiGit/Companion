//! Augment picks from the two end-of-game layouts. Reads known fields only;
//! the raw body (tokens, chat passwords) stays inside the parser.
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerPicks {
    pub name: String,
    pub champion: String,
    pub champion_id: i64,
    pub local: bool,
    pub ids: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AugmentPicks {
    pub mode: &'static str,
    pub game_id: i64,
    pub players: Vec<PlayerPicks>,
}

impl AugmentPicks {
    pub fn to_json(&self) -> Value {
        json!({
            "mode": self.mode,
            "gameId": self.game_id,
            "players": self.players.iter().map(|player| json!({
                "name": player.name,
                "champion": player.champion,
                "championId": player.champion_id,
                "local": player.local,
                "ids": player.ids,
            })).collect::<Vec<_>>(),
        })
    }
}

fn nonzero(ids: impl IntoIterator<Item = i64>) -> Vec<i64> {
    ids.into_iter().filter(|id| *id > 0).collect()
}

fn stat_ids(stats: &Value) -> Vec<i64> {
    nonzero((1..=6).map(|slot| {
        stats
            .get(format!("PLAYER_AUGMENT_{slot}"))
            .or_else(|| stats.get(format!("playerAugment{slot}")))
            .and_then(Value::as_i64)
            .unwrap_or(0)
    }))
}

fn player_name(player: &Value) -> String {
    player
        .get("riotIdGameName")
        .or_else(|| player.get("summonerName"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn player_picks(player: &Value, ids: Vec<i64>) -> PlayerPicks {
    PlayerPicks {
        name: player_name(player),
        champion: player
            .get("championName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        champion_id: player
            .get("championId")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        local: player.get("isLocalPlayer") == Some(&Value::Bool(true)),
        ids,
    }
}

/// Mayhem reads `PLAYER_AUGMENT_1..6` from `/lol-end-of-game/v1/eog-stats-block`.
/// Arena reads `augmentPlatformIds` from `/lol-end-of-game/v1/gameclient-eog-stats-block`.
/// Zero slots are dropped. Returns `None` when nothing matches; no IDs are invented.
pub fn picks_from_eog(body: &Value) -> Option<AugmentPicks> {
    if let Some(players) = body
        .get("statsBlock")
        .and_then(|block| block.get("players"))
        .and_then(Value::as_array)
    {
        let parsed: Vec<PlayerPicks> = players
            .iter()
            .filter_map(|player| {
                let ids = player
                    .get("augmentPlatformIds")
                    .and_then(Value::as_array)
                    .map(|ids| nonzero(ids.iter().filter_map(Value::as_i64)))
                    .unwrap_or_default();
                if ids.is_empty() {
                    return None;
                }
                Some(player_picks(player, ids))
            })
            .collect();
        if !parsed.is_empty() {
            return Some(AugmentPicks {
                mode: "arena",
                game_id: body.get("gameId").and_then(Value::as_i64).unwrap_or(0),
                players: parsed,
            });
        }
    }

    let teams = body.get("teams").and_then(Value::as_array)?;
    let mut parsed = Vec::new();
    for team in teams {
        for player in team
            .get("players")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let ids = player.get("stats").map(stat_ids).unwrap_or_default();
            if ids.is_empty() {
                continue;
            }
            parsed.push(player_picks(player, ids));
        }
    }
    if parsed.is_empty() {
        return None;
    }
    Some(AugmentPicks {
        mode: "mayhem",
        game_id: body.get("gameId").and_then(Value::as_i64).unwrap_or(0),
        players: parsed,
    })
}

/// Names come from the English catalog. Unknown IDs stay `null` rather than guessed.
pub async fn with_catalog_names(mut picks: Value) -> Value {
    if let Some(catalog) = crate::augment_catalog::entries().await {
        attach_names(&mut picks, &crate::augment_catalog::names_by_id(&catalog));
    }
    picks
}

fn attach_names(picks: &mut Value, names: &HashMap<i64, String>) {
    let Some(players) = picks.get_mut("players").and_then(Value::as_array_mut) else {
        return;
    };
    for player in players {
        let Some(ids) = player.get("ids").and_then(Value::as_array) else {
            continue;
        };
        let resolved: Vec<Value> = ids
            .iter()
            .map(|id| {
                id.as_i64()
                    .and_then(|id| names.get(&id))
                    .map(|name| Value::String(name.clone()))
                    .unwrap_or(Value::Null)
            })
            .collect();
        player["names"] = Value::Array(resolved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mayhem_eog_keeps_nonzero_slots_and_local_player() {
        let body = json!({
            "gameId": 7992645476_i64,
            "multiUserChatPassword": "do-not-leak",
            "teams": [{
                "players": [
                    {
                        "isLocalPlayer": true,
                        "riotIdGameName": "Zeptarus",
                        "championName": "Zaahen",
                        "championId": 904,
                        "stats": {
                            "PLAYER_AUGMENT_1": 1152,
                            "PLAYER_AUGMENT_2": 1181,
                            "PLAYER_AUGMENT_3": 1315,
                            "PLAYER_AUGMENT_4": 0,
                            "playerAugment1": 1152
                        }
                    },
                    {
                        "riotIdGameName": "GardSamJa",
                        "championName": "Heimerdinger",
                        "championId": 74,
                        "stats": { "PLAYER_AUGMENT_1": 1180, "PLAYER_AUGMENT_2": 0 }
                    }
                ]
            }]
        });
        let picks = picks_from_eog(&body).unwrap();
        assert_eq!(picks.mode, "mayhem");
        assert_eq!(picks.game_id, 7992645476);
        assert_eq!(picks.players[0].ids, vec![1152, 1181, 1315]);
        assert!(picks.players[0].local);
        assert!(!picks.to_json().to_string().contains("do-not-leak"));
    }

    #[test]
    fn mayhem_eog_reads_camel_case_slots_without_uppercase_keys() {
        let body = json!({
            "gameId": 7,
            "teams": [{
                "players": [{
                    "championName": "Jinx",
                    "championId": 222,
                    "stats": {
                        "playerAugment1": 1152,
                        "playerAugment2": 0,
                        "playerAugment3": 1315
                    }
                }]
            }]
        });
        let picks = picks_from_eog(&body).unwrap();
        assert_eq!(picks.mode, "mayhem");
        assert_eq!(picks.players[0].ids, vec![1152, 1315]);
    }

    #[test]
    fn arena_eog_reads_platform_ids_not_mayhem_slots() {
        let body = json!({
            "gameId": 7992632550_i64,
            "gameMode": "CHERRY",
            "queueId": 1740,
            "statsBlock": {
                "players": [
                    { "championName": "Kled", "championId": 240, "augmentPlatformIds": [52, 171, 41] },
                    { "championName": "Ornn", "championId": 516, "augmentPlatformIds": [388, 0, 193] }
                ]
            }
        });
        let picks = picks_from_eog(&body).unwrap();
        assert_eq!(picks.mode, "arena");
        assert_eq!(picks.players[0].ids, vec![52, 171, 41]);
        assert_eq!(picks.players[1].ids, vec![388, 193]);
    }

    #[test]
    fn arena_local_identity_requires_explicit_evidence() {
        let mut body = json!({"gameId":42,"statsBlock":{"players":[
            {"championId":131,"augmentPlatformIds":[41]},
            {"championId":131,"augmentPlatformIds":[52],"isLocalPlayer":true}
        ]}});
        let picks = picks_from_eog(&body).unwrap();
        assert!(!picks.players[0].local);
        assert!(picks.players[1].local);
        body["statsBlock"]["players"][1]["isLocalPlayer"] = Value::Null;
        assert!(picks_from_eog(&body)
            .unwrap()
            .players
            .iter()
            .all(|player| !player.local));
    }

    #[test]
    fn empty_or_unrelated_body_is_not_an_offer() {
        assert!(picks_from_eog(
            &json!({"teams": [{"players": [{"stats": {"PLAYER_AUGMENT_1": 0}}]}]})
        )
        .is_none());
        assert!(picks_from_eog(&json!({"phase": "Lobby"})).is_none());
    }

    #[test]
    fn catalog_names_attach_without_inventing_misses() {
        let mut picks = json!({"players": [{"ids": [1152, 999999]}]});
        let names = HashMap::from([(1152, "Steel Your Heart".to_string())]);
        attach_names(&mut picks, &names);
        assert_eq!(picks["players"][0]["names"][0], "Steel Your Heart");
        assert!(picks["players"][0]["names"][1].is_null());
    }
}
