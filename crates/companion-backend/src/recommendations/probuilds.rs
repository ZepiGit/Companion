//! probuildstats.com adapter: recent pro matches.

use super::*;
use crate::backend::Backend;
use serde_json::{json, Value};

/// Recent pro matches on a champion (probuildstats.com; probuilds.net is gone).
/// The page embeds its Apollo GraphQL cache in the SSR HTML. The full match list
/// comes from there, including runes, spells, skill order and the timestamped item path.
pub async fn fetch_probuilds(
    backend: &Backend<'_>,
    slug: String,
    champion_id: i64,
) -> Result<Value, String> {
    let cache = backend.rec_cache;
    let key = format!("pb:{champion_id}");
    // Single-flight: parallel calls for the same champion wait here. The cache check
    // below is the second check, after the wait.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cache_get(cache, &key) {
        return Ok(v);
    }
    let res = match probuildstats(&slug, champion_id).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(mut stale) = cache_get_stale(cache, &key) {
                if let Some(obj) = stale.as_object_mut() {
                    obj.insert("stale".into(), json!(true));
                }
                return Ok(stale);
            }
            return Err(format!("probuildstats: {e}"));
        }
    };
    cache_put(cache, key, res.clone());
    Ok(res)
}

async fn probuildstats(slug: &str, champion_id: i64) -> anyhow::Result<Value> {
    // Slug candidates are tried in the same order as for the other slug providers.
    let mut html = None;
    for cand in slug_candidates(slug) {
        let url = format!("https://probuildstats.com/champion/{cand}");
        if let Ok(text) = get_text(&url).await {
            html = Some(text);
            break;
        }
    }
    let html = html.ok_or_else(|| anyhow::anyhow!("Seite nicht erreichbar"))?;

    // Extract the Apollo cache that the SSR HTML embeds as window.__APOLLO_STATE__.
    let idx = html
        .find("window.__APOLLO_STATE__")
        .ok_or_else(|| anyhow::anyhow!("Apollo-State nicht gefunden (Layout geändert?)"))?;
    let start = html[idx..]
        .find('{')
        .map(|i| idx + i)
        .ok_or_else(|| anyhow::anyhow!("Apollo-State unlesbar"))?;
    let end = html[start..]
        .find("</script>")
        .map(|i| start + i)
        .ok_or_else(|| anyhow::anyhow!("Apollo-State unlesbar"))?;
    let txt = html[start..end].trim().trim_end_matches(';');
    let state: Value = serde_json::from_str(txt)?;

    let root = state["ROOT_QUERY"]
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("ROOT_QUERY fehlt"))?;
    let match_list = root
        .iter()
        .find(|(k, _)| k.starts_with("getProChampionMatchList"))
        .map(|(_, v)| &v["matchList"])
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow::anyhow!("Match-Liste fehlt"))?;

    let matches: Vec<Value> = match_list
        .iter()
        .filter(|m| m["championId"].as_i64() == Some(champion_id) || champion_id == 0)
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

    // An empty match list is a valid result. Only transport and parser errors
    // take the error path; the UI renders empty lists on purpose.
    Ok(json!({ "source": "probuildstats.com", "matches": matches }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_probuilds() {
        let v = probuildstats("jinx", 222).await.expect("probuildstats");
        let m = v["matches"].as_array().unwrap();
        assert!(!m.is_empty(), "keine Matches");
        let first = &m[0];
        assert!(!first["name"].as_str().unwrap_or("").is_empty());
        assert_eq!(first["runes"]["primary"].as_array().unwrap().len(), 4);
        assert_eq!(first["runes"]["secondary"].as_array().unwrap().len(), 2);
        assert!(!first["skillOrder"].as_array().unwrap().is_empty());
        assert!(!first["finalBuild"].as_array().unwrap().is_empty());
        assert!(!first["itemPath"].as_array().unwrap().is_empty());
        assert_eq!(first["spells"].as_array().unwrap().len(), 2);

        let empty = probuildstats("jinx", -1)
            .await
            .expect("keine Treffer sind kein Providerfehler");
        assert!(empty["matches"].as_array().is_some_and(Vec::is_empty));
    }
}
