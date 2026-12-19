//! probuildstats.com adapter: recent pro matches.

use super::*;
use crate::backend::Backend;
use serde_json::{json, Value};

// Probuild Stats now ships an empty Apollo cache. Its public feed uses the Riot
// champion ID, not the page slug, and shares the u.gg GraphQL endpoint.
const ENDPOINT: &str = "https://u.gg/api";
const MATCH_QUERY: &str = r#"query ChampionMatchList($championId: Int!) {
  getProChampionMatchList(championId: $championId, isOtp: false) {
    matchList {
      championId matchId win normalizedName currentTeam proLeague
      proInfo { officialName }
      totalKills totalDeaths totalAssists cs gold matchDuration matchTimestamp opponentChampionId
      summonerSpells statShards skillOrders finalBuild
      runes { perk0 perk1 perk2 perk3 perk4 perk5 primaryStyle subStyle }
      itemPath { itemId timestamp type }
    }
  }
}"#;

pub(crate) async fn fetch_probuilds(
    backend: &Backend<'_>,
    champion_id: i64,
) -> Result<Value, String> {
    let cache = backend.rec_cache;
    // Reads the persisted cache file off this thread on the first use.
    cache.ensure_loaded_async().await;
    let key = format!("pb:{champion_id}");
    // Single-flight: parallel calls for the same champion wait here. The cache check
    // below is the second check, after the wait.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cache_get(cache, &key) {
        return Ok(v);
    }
    let res = match probuildstats(champion_id).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(stale) = cache_get_stale_marked(cache, &key) {
                return Ok(stale);
            }
            return Err(format!("probuildstats: {e}"));
        }
    };
    cache_put(cache, key, res.clone());
    Ok(res)
}

async fn probuildstats(champion_id: i64) -> anyhow::Result<Value> {
    let request = http().post(ENDPOINT).json(&json!({
        "operationName": "ChampionMatchList",
        "query": MATCH_QUERY,
        "variables": { "championId": champion_id },
    }));
    let body = provider_body(provider_request(ENDPOINT, request).await?).await?;
    let response: Value = serde_json::from_slice(&body)?;
    parse_probuilds(&response, champion_id)
}

fn parse_probuilds(response: &Value, champion_id: i64) -> anyhow::Result<Value> {
    if let Some(error) = response["errors"].get(0) {
        let message = error["message"].as_str().unwrap_or("unbekannter Fehler");
        anyhow::bail!("GraphQL: {message}");
    }
    let match_list = response["data"]["getProChampionMatchList"]["matchList"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Match-Liste fehlt"))?;
    // Rows are checked one by one: a malformed or foreign row is skipped, and
    // only a list that yields nothing for this champion is rejected below.
    let matches: Vec<Value> = match_list
        .iter()
        .filter(|m| {
            champion_id > 0
                && m["championId"].as_i64() == Some(champion_id)
                && m["matchId"].as_i64().is_some_and(|id| id > 0)
        })
        .take(15)
        .map(|m| {
            let r = &m["runes"];
            // Item path: purchases only (type 1), in chronological order.
            let mut buys: Vec<(i64, i64)> = m["itemPath"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|e| e["type"].as_i64() == Some(1))
                        .filter_map(|e| Some((e["timestamp"].as_i64()?, e["itemId"].as_i64()?)))
                        .collect()
                })
                .unwrap_or_default();
            buys.sort_by_key(|(t, _)| *t);
            let item_path: Vec<i64> = buys.into_iter().map(|(_, id)| id).collect();
            // The skill order arrives as one string ("QWQEQ…") and is split per level.
            let skill_order: Vec<String> = m["skillOrders"]
                .as_str()
                .map(|s| s.chars().map(|c| c.to_string()).collect())
                .unwrap_or_default();
            json!({
                "matchId": m["matchId"],
                "win": m["win"],
                "name": m["proInfo"]["officialName"].as_str()
                    .or(m["normalizedName"].as_str()).unwrap_or("?"),
                "team": m["currentTeam"],
                "league": m["proLeague"],
                "kills": m["totalKills"],
                "deaths": m["totalDeaths"],
                "assists": m["totalAssists"],
                "cs": m["cs"],
                "gold": m["gold"],
                "durationSec": m["matchDuration"],
                "timestamp": m["matchTimestamp"],
                "opponentChampionId": m["opponentChampionId"],
                "spells": m["summonerSpells"],
                "runes": {
                    "primary": [r["perk0"], r["perk1"], r["perk2"], r["perk3"]],
                    "secondary": [r["perk4"], r["perk5"]],
                    "shards": m["statShards"],
                    "primaryStyle": r["primaryStyle"],
                    "subStyle": r["subStyle"],
                },
                "skillOrder": skill_order,
                // Empty item slots are reported as 0.
                "finalBuild": m["finalBuild"].as_array().map(|a| {
                    a.iter().filter_map(|x| x.as_i64()).filter(|&x| x > 0).collect::<Vec<_>>()
                }).unwrap_or_default(),
                "itemPath": item_path,
            })
        })
        .collect();

    // Never cache a foreign or malformed page as an empty result for this champion.
    anyhow::ensure!(
        match_list.is_empty() || !matches.is_empty(),
        "context-mismatch: keine Matches für Champion {champion_id}"
    );
    Ok(json!({ "source": "probuildstats.com", "matches": matches }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn champion_match_list_preserves_build_and_champion_context() {
        // Trimmed from the public ChampionMatchList responses for Ashe and Caitlyn.
        let response = json!({"data": {"getProChampionMatchList": {"matchList": [
            {"championId": 22, "matchId": 8078380935_i64, "normalizedName": "plaything"},
            {
                "championId": 51, "matchId": 8507357771_i64, "proInfo": {"officialName": "About"},
                "summonerSpells": [4, 21], "skillOrders": "QWEQQRQWQWRWW",
                "runes": {"perk0": 8008, "perk1": 8009, "perk2": 9103, "perk3": 8017},
                "finalBuild": [6676, 3031, 1086, 2031, 0, 0, 3363],
                "itemPath": [
                    {"itemId": 2055, "timestamp": 1103033, "type": 1},
                    {"itemId": 3031, "timestamp": 1102232, "type": 1}
                ]
            }
        ]}}});
        let result = parse_probuilds(&response, 51).expect("Caitlyn matches");
        let matches = result["matches"].as_array().expect("matches");
        assert_eq!(matches.len(), 1);
        let game = &matches[0];
        assert_eq!(game["matchId"], 8507357771_i64);
        assert_eq!(game["name"], "About");
        assert_eq!(game["spells"], json!([4, 21]));
        assert_eq!(game["runes"]["primary"], json!([8008, 8009, 9103, 8017]));
        assert_eq!(game["skillOrder"][1], "W");
        assert_eq!(game["finalBuild"], json!([6676, 3031, 1086, 2031, 3363]));
        assert_eq!(game["itemPath"], json!([3031, 2055]));
        assert!(parse_probuilds(&response, 222).is_err());
    }

    #[test]
    fn only_a_valid_empty_match_list_is_a_success() {
        let mut response = json!({"data": {"getProChampionMatchList": {"matchList": []}}});
        assert_eq!(
            parse_probuilds(&response, 51).unwrap()["matches"],
            json!([])
        );
        response["errors"] = json!([{"message": "query failed"}]);
        assert!(parse_probuilds(&response, 51).is_err());
        assert!(parse_probuilds(&json!({}), 51).is_err());
        let invalid = json!({"data": {"getProChampionMatchList": {
            "matchList": [{"championId": 51}]
        }}});
        assert!(parse_probuilds(&invalid, 51).is_err());
    }

    #[test]
    fn a_malformed_row_is_skipped_without_failing_the_list() {
        let response = json!({"data": {"getProChampionMatchList": {"matchList": [
            {"championId": null, "matchId": "x"},
            {"championId": 22, "matchId": null},
            {"championId": 51, "matchId": 0},
            {"championId": 51, "matchId": 8507357771_i64, "proInfo": {"officialName": "About"}}
        ]}}});
        let result = parse_probuilds(&response, 51).expect("the valid row survives");
        let matches = result["matches"].as_array().expect("matches");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0]["matchId"], 8507357771_i64);
        assert!(parse_probuilds(&response, 99).is_err());
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_probuilds() {
        for (champion, id) in [("Caitlyn", 51), ("Ashe", 22), ("Jinx", 222)] {
            let v = probuildstats(id).await.expect(champion);
            let m = v["matches"].as_array().unwrap();
            assert!(!m.is_empty(), "{champion}: keine Matches");
            assert!(m.len() <= 15);
            let first = &m[0];
            assert!(!first["name"].as_str().unwrap_or("").is_empty());
            assert_eq!(first["runes"]["primary"].as_array().unwrap().len(), 4);
            assert_eq!(first["runes"]["secondary"].as_array().unwrap().len(), 2);
            assert!(!first["skillOrder"].as_array().unwrap().is_empty());
            assert!(!first["finalBuild"].as_array().unwrap().is_empty());
            assert!(!first["itemPath"].as_array().unwrap().is_empty());
            assert_eq!(first["spells"].as_array().unwrap().len(), 2);
            let response: companion_ipc::payloads::ProBuildsResponse =
                serde_json::from_value(v).expect("Pro Builds wire payload");
            assert_eq!(response.source.as_deref(), Some("probuildstats.com"));
            assert_eq!(response.matches[0].runes.primary_slots().count(), 4);
            assert_eq!(response.matches[0].runes.secondary_ids().count(), 2);
        }

        let empty = probuildstats(-1)
            .await
            .expect("keine Treffer sind kein Providerfehler");
        assert!(empty["matches"].as_array().is_some_and(Vec::is_empty));
    }
}
