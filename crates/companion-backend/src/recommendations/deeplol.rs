//! deeplol.gg adapter (KR dataset): builds, matchups and the Data Dragon version list.

use super::*;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Canonical position and Deeplol's lane key for it. One table feeds both
/// lookup directions; unknown values pass through unchanged.
const DEEPLOL_LANES: [(&str, &str); 5] = [
    ("TOP", "Top"),
    ("JUNGLE", "Jungle"),
    ("MID", "Middle"),
    ("ADC", "Bot"),
    ("SUPPORT", "Supporter"),
];

fn deeplol_lane(p: &str) -> &str {
    DEEPLOL_LANES
        .iter()
        .find(|(position, _)| *position == p)
        .map(|(_, lane)| *lane)
        .unwrap_or(p)
}

fn deeplol_lane_back(l: &str) -> &str {
    DEEPLOL_LANES
        .iter()
        .find(|(_, lane)| *lane == l)
        .map(|(position, _)| *position)
        .unwrap_or(l)
}

/// Candidate game versions as "Major.Minor", newest first (at most two).
/// deeplol often lags Data Dragon by hours to a day after a patch, so the
/// previous version serves as the fallback.
pub(super) async fn game_version_candidates(cache: &RecCache) -> anyhow::Result<Vec<String>> {
    game_version_candidates_from(
        cache,
        get_json("https://ddragon.leagueoflegends.com/api/versions.json"),
    )
    .await
}

const VERSION_LIST_KEY: &str = "auto:v3:ddg:versions";

/// Successful lists stay fresh for 1 h; failures never refresh or serve an expired list.
/// `fetch` is awaited only on a cache miss.
async fn game_version_candidates_from(
    cache: &RecCache,
    fetch: impl std::future::Future<Output = anyhow::Result<Value>>,
) -> anyhow::Result<Vec<String>> {
    if let Some(value) = cache_get(cache, VERSION_LIST_KEY) {
        if let Ok(versions) = serde_json::from_value::<Vec<String>>(value) {
            if !versions.is_empty() {
                return Ok(versions);
            }
        }
    }
    let v = fetch.await?;
    let mut out: Vec<String> = Vec::new();
    for s in v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str())
    {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() >= 2 {
            let mm = format!("{}.{}", parts[0], parts[1]);
            if !out.contains(&mm) {
                out.push(mm);
                if out.len() == 2 {
                    break;
                }
            }
        }
    }
    anyhow::ensure!(!out.is_empty(), "keine Patch-Version");
    cache_put(cache, VERSION_LIST_KEY.to_string(), json!(out));
    Ok(out)
}

pub(super) async fn deeplol(
    cache: &RecCache,
    champion_id: i64,
    position: &str,
    tier: &str,
) -> anyhow::Result<Value> {
    // Patch fallback: if the current version fails (deeplol not updated yet), retry
    // with the previous version. Otherwise every champion comes back empty for
    // hours after each patch.
    let mut last = anyhow::anyhow!("keine Patch-Version");
    for ver in game_version_candidates(cache).await? {
        match deeplol_at(champion_id, position, tier, &ver).await {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

async fn deeplol_at(
    champion_id: i64,
    position: &str,
    tier: &str,
    ver: &str,
) -> anyhow::Result<Value> {
    let dtier = plus_escaped(deeplol_tier(tier));
    let v = get_json(&format!(
        "https://b2c-api-cdn.deeplol.gg/champion/build?platform_id=KR&champion_id={champion_id}&game_version={ver}&tier={dtier}"
    ))
    .await?;
    let mut value = deeplol_normalize(&v, position, ver, tier)?;
    anyhow::ensure!(
        v["champion_id"].as_i64().is_none_or(|id| id == champion_id),
        "context-mismatch: deeplol champion"
    );
    value["championId"] = json!(champion_id);
    Ok(value)
}

/// Normalizes a deeplol `champion/build` response into the shared schema.
/// Pure (no network), so it is testable with fixtures.
fn deeplol_normalize(v: &Value, position: &str, ver: &str, tier: &str) -> anyhow::Result<Value> {
    let lanes = v["build_by_lane"]
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("unerwartetes Antwortformat"))?;

    // Available SR lanes (Aram excluded). The response only contains lanes that were played.
    let mut available: Vec<(&String, &Value)> =
        lanes.iter().filter(|(k, _)| k.as_str() != "Aram").collect();
    available.sort_by_key(|(_, l)| -(l["games"].as_i64().unwrap_or(0)));
    anyhow::ensure!(!available.is_empty(), "keine Lane-Daten");

    let want = deeplol_lane(position);
    let (lane_name, lane) = available
        .iter()
        .find(|(k, _)| position != "AUTO" && k.as_str() == want)
        .or_else(|| (position == "AUTO").then(|| available.first()).flatten())
        .ok_or_else(|| anyhow::anyhow!("keine Daten für die angefragte Lane"))?;

    let lst = lane["build_lst"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("keine Builds"))?;
    // lst[0] is used below. An empty list would panic on network data.
    anyhow::ensure!(!lst.is_empty(), "leere Build-Liste");

    // Rune pages from the top builds. main_build and sub_build carry the tree ID
    // at position 0.
    let mut rune_pages = Vec::new();
    for e in lst.iter().take(2) {
        let r = &e["rune"];
        let main = ids_vec(&r["main_build"]);
        let sub = ids_vec(&r["sub_build"]);
        if main.len() >= 2 {
            rune_pages.push(json!({
                "runes": main[1..].to_vec(),
                "secondary": if sub.len() >= 2 { sub[1..].to_vec() } else { vec![] },
                "shards": ids_vec(&r["stat_build"]),
                "pickRate": rate_value(&e["pick_rate"]),
                "winRate": if rate_value(&r["win_rate"]) > 0.0 { rate_value(&r["win_rate"]) } else { rate_value(&e["win_rate"]) },
                "games": e["games"].as_i64().unwrap_or(0),
            }));
        }
    }

    let top = &lst[0];
    let full_build = ids_vec(&top["item"]["build"]);
    let core: Vec<Value> = lst
        .iter()
        .take(3)
        .map(|e| {
            let ids = ids_vec(&e["item"]["build"]);
            json!({
                "ids": ids.iter().take(3).collect::<Vec<_>>(),
                "pickRate": rate_value(&e["pick_rate"]),
                "winRate": rate_value(&e["win_rate"]),
                "games": e["games"].as_i64().unwrap_or(0),
            })
        })
        .collect();
    let late: Vec<i64> = full_build.iter().skip(3).cloned().collect();

    let spells: Vec<Value> = lst
        .iter()
        .take(2)
        .map(|e| {
            json!({
                "ids": ids_vec(&e["spell"]["build"]),
                "pickRate": rate_value(&e["spell"]["pick_rate"]),
                "winRate": rate_value(&e["spell"]["win_rate"]),
            })
        })
        .collect();

    let skills = {
        let s = &top["skill"];
        let prio: Vec<&str> = ids_vec(&s["build"])
            .iter()
            .map(|&n| skill_letter(n))
            .collect();
        let order: Vec<&str> = ids_vec(&s["detail"])
            .iter()
            .map(|&n| skill_letter(n))
            .collect();
        json!({
            "priority": prio,
            "order": order,
            "pickRate": rate_value(&s["pick_rate"]),
            "winRate": rate_value(&s["win_rate"]),
        })
    };

    let starter = vec![json!({
        "ids": ids_vec(&top["start_item"]["build"]),
        "pickRate": rate_value(&top["start_item"]["pick_rate"]),
        "winRate": rate_value(&top["start_item"]["win_rate"]),
    })];
    let boots = top["boots"]["item"]
        .as_i64()
        .map(|id| {
            vec![json!({
                "ids": [id],
                "pickRate": rate_value(&top["boots"]["pick_rate"]),
                "winRate": rate_value(&top["boots"]["win_rate"]),
            })]
        })
        .unwrap_or_default();

    // Sample size: the sum of lane games is the real population size (never
    // averaged). Deeplol does not provide champion-wide header values here.
    let lanes_sum: i64 = available
        .iter()
        .map(|(_, lane)| lane["games"].as_i64().unwrap_or(0))
        .sum();
    let actual_deeplol_tier = deeplol_actual_tier(tier);

    let positions: Vec<&str> = available
        .iter()
        .map(|(k, _)| deeplol_lane_back(k))
        .collect();

    let mut value = json!({
        "provider": "deeplol",
        "patch": ver,
        "position": deeplol_lane_back(lane_name),
        "positions": positions,
        "runePages": rune_pages,
        "spells": spells,
        "skills": skills,
        "starter": starter,
        "boots": boots,
        "core": core,
        "late": late,
        "matchupData": deeplol_matchups(&v["match_up"], position),
    });
    value["metadata"] = json!({"region_actual":"KR", "tier_actual": actual_deeplol_tier, "queue_actual":"SR", "population": lanes_sum});
    Ok(value)
}

/// Minimum games for a Deeplol matchup or synergy row to be reported.
const DEEPLOL_MIN_MATCHUP_GAMES: i64 = 150;

/// Deeplol KR matchups from the same build payload. Here `win_rate` is the
/// champion's own win rate against that opponent. strong_against is favorable,
/// weak_against is unfavorable. favored is the top 8 strong, counters the top 8
/// weak, and matchups the full deduplicated list sorted by games descending.
/// Synergy partners come as numeric IDs; the consumer joins them via the ChampMap
/// and drops IDs it cannot map. Pure and testable with fixtures.
fn deeplol_matchups(match_up: &Value, _position: &str) -> Value {
    let entry = |row: &Value| {
        json!({
            "championId": row["enemy_champion_id"],
            "winRate": rate_value(&row["win_rate"]),
            "matchRate": rate_value(&row["match_rate"]),
            "games": row["games"],
        })
    };
    let rows = |key: &str| -> Vec<Value> {
        match_up[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| {
                row["games"].as_i64().unwrap_or(0) >= DEEPLOL_MIN_MATCHUP_GAMES
                    && row["enemy_champion_id"].as_i64().is_some_and(|id| id > 0)
            })
            .map(entry)
            .collect()
    };
    let mut strong = rows("strong_against");
    strong.sort_by(|a, b| rate_value(&b["winRate"]).total_cmp(&rate_value(&a["winRate"])));
    let mut weak = rows("weak_against");
    weak.sort_by(|a, b| rate_value(&a["winRate"]).total_cmp(&rate_value(&b["winRate"])));

    let mut matchups: Vec<Value> = strong.iter().chain(weak.iter()).cloned().collect();
    matchups.sort_by(|a, b| rate_value(&b["games"]).total_cmp(&rate_value(&a["games"])));
    let mut seen = HashSet::new();
    matchups.retain(|row| row["championId"].as_i64().is_some_and(|id| seen.insert(id)));

    // Every favored/counters row also stands in the deduplicated matchups
    // list, so no further filtering can remove rows here.
    let favored = top_by_win_rate(&strong, true);
    let counters = top_by_win_rate(&weak, false);

    let synergies: Vec<Value> = match_up["synergy_champion"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| {
            row["teams"].as_i64().is_some_and(|id| id > 0)
                && row["games"].as_i64().unwrap_or(0) >= DEEPLOL_MIN_MATCHUP_GAMES
        })
        .map(|row| {
            json!({
                "championId": row["teams"],
                "position": deeplol_lane_back(row["lane"].as_str().unwrap_or("")),
                "winRate": rate_value(&row["win_rate"]),
                "pickRate": rate_value(&row["pick_rate"]),
                "games": row["games"],
            })
        })
        .collect();

    json!({"synergies": synergies, "favored": favored, "counters": counters, "matchups": matchups})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock_ext::LockExt;
    use serde_json::{json, Value};

    const DEEPLOL_FIXTURE: &str = include_str!("../fixtures/deeplol.json");

    #[test]
    fn fixture_deeplol_normalize() {
        let v: Value = serde_json::from_str(DEEPLOL_FIXTURE).unwrap();
        let out = deeplol_normalize(&v, "ADC", "14.13", "emerald").expect("deeplol normalize");
        assert_eq!(out["metadata"]["region_actual"], "KR");
        assert_eq!(out["metadata"]["tier_actual"], "emerald");
        assert_rec(&out, "deeplol/fixture");
        assert_eq!(out["provider"], "deeplol");
        assert_eq!(out["position"], "ADC");
        assert_eq!(out["boots"][0]["ids"][0], 3006);
    }

    /// An empty deeplol `build_lst` must return an error instead of panicking.
    #[test]
    fn deeplol_empty_build_lst_does_not_panic() {
        let mut v: Value = serde_json::from_str(DEEPLOL_FIXTURE).unwrap();
        v["build_by_lane"]["Bot"]["build_lst"] = json!([]);
        let out = deeplol_normalize(&v, "ADC", "14.13", "emerald");
        assert!(
            out.is_err(),
            "leere build_lst muss Err liefern, nicht paniken"
        );
    }

    #[tokio::test]
    async fn version_list_cache_rolls_over_after_one_hour() {
        let cache = RecCache::default();
        let calls = std::cell::Cell::new(0);
        let old = game_version_candidates_from(&cache, async {
            calls.set(calls.get() + 1);
            Ok(json!(["16.18.2", "16.18.1", "16.17.1", "16.16.1"]))
        })
        .await
        .unwrap();
        assert_eq!(old, vec!["16.18", "16.17"]);
        let fetch_new = || async {
            calls.set(calls.get() + 1);
            Ok(json!(["16.19.1", "16.18.2", "16.17.1"]))
        };
        assert_eq!(
            game_version_candidates_from(&cache, fetch_new())
                .await
                .unwrap(),
            old
        );
        assert_eq!(current_patch(&cache).await, Some((16, 18)));
        assert_eq!(calls.get(), 1);

        cache
            .map
            .lock_recover()
            .get_mut(VERSION_LIST_KEY)
            .unwrap()
            .0 = now_secs() - TTL_SECS;
        assert_eq!(
            game_version_candidates_from(&cache, fetch_new())
                .await
                .unwrap(),
            vec!["16.19", "16.18"]
        );
        assert_eq!(current_patch(&cache).await, Some((16, 19)));
        assert_eq!(calls.get(), 2);
    }

    #[tokio::test]
    async fn version_list_fetch_failure_does_not_extend_freshness() {
        let cache = RecCache::default();
        let fail = || async { Err(anyhow::anyhow!("versions unavailable")) };
        assert!(game_version_candidates_from(&cache, fail()).await.is_err());
        assert!(!cache.map.lock_recover().contains_key(VERSION_LIST_KEY));
        game_version_candidates_from(&cache, async { Ok(json!(["16.18.1", "16.17.1"])) })
            .await
            .unwrap();
        cache
            .map
            .lock_recover()
            .get_mut(VERSION_LIST_KEY)
            .unwrap()
            .0 = now_secs() - TTL_SECS;
        let expired = cache.map.lock_recover()[VERSION_LIST_KEY].clone();
        assert!(game_version_candidates_from(&cache, fail()).await.is_err());
        assert_eq!(cache.map.lock_recover()[VERSION_LIST_KEY], expired);
        assert!(cache_get(&cache, VERSION_LIST_KEY).is_none());
        assert!(
            game_version_candidates_from(&cache, async { Ok(json!([])) })
                .await
                .is_err()
        );
        assert_eq!(cache.map.lock_recover()[VERSION_LIST_KEY], expired);
        assert_eq!(
            game_version_candidates_from(&cache, async { Ok(json!(["16.19.1", "16.18.1"])) })
                .await
                .unwrap(),
            vec!["16.19", "16.18"]
        );
    }

    /// The live deeplol lane key is "Middle", not "Mid". Both directions must
    /// match it, or MID falls into the most-played fallback and gets the wrong label.
    #[test]
    fn deeplol_lane_maps_middle_both_directions() {
        assert_eq!(deeplol_lane("MID"), "Middle");
        assert_eq!(deeplol_lane_back("Middle"), "MID");
        assert_eq!(deeplol_lane("TOP"), "Top");
        assert_eq!(deeplol_lane_back("Top"), "TOP");
        assert_eq!(deeplol_lane("ADC"), "Bot");
        assert_eq!(deeplol_lane_back("Bot"), "ADC");
        assert_eq!(deeplol_lane("SUPPORT"), "Supporter");
        assert_eq!(deeplol_lane_back("Supporter"), "SUPPORT");
    }

    /// gold and all must never map to "All", which switches the API to ARAM. The
    /// provenance must name the Emerald+ bucket actually requested as emerald, never gold.
    #[test]
    fn deeplol_gold_maps_to_emerald_bucket_and_context() {
        assert_eq!(deeplol_tier("gold"), "Emerald+");
        assert_eq!(deeplol_tier("all"), "Emerald+");
        assert_eq!(deeplol_actual_tier("gold"), "emerald");
        assert_eq!(deeplol_actual_tier("all"), "emerald");
        assert_eq!(deeplol_actual_tier("diamond"), "diamond");
        assert_eq!(deeplol_actual_tier("challenger"), "master");
    }

    /// Deeplol matchups: a minimum-games guard, no KR-free numbers, favored is
    /// the top 8 strong matchups and counters the top 8 weak ones.
    #[test]
    fn deeplol_matchups_guards_and_envelope() {
        let payload = json!({
            "strong_against": [
                { "enemy_champion_id": 1, "games": 200, "win_rate": 0.6, "match_rate": 0.1 },
                { "enemy_champion_id": 2, "games": 20, "win_rate": 0.9, "match_rate": 0.1 },
                { "enemy_champion_id": 3, "games": 0, "win_rate": 0.9, "match_rate": 0.1 }
            ],
            "weak_against": [
                { "enemy_champion_id": 4, "games": 300, "win_rate": 0.4, "match_rate": 0.2 }
            ],
            "synergy_champion": [
                { "teams": 5, "lane": "Bot", "games": 400, "win_rate": 0.55, "pick_rate": 0.1, "synergy": 0.02 },
                { "teams": 0, "lane": "Top", "games": 900, "win_rate": 0.55, "pick_rate": 0.1, "synergy": 0.02 }
            ]
        });
        let out = deeplol_matchups(&payload, "MID");
        let ids = |key: &str| {
            out[key]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|row| row["championId"].as_i64())
                .collect::<Vec<_>>()
        };
        // ID 2 is below the 150-game guard; ID 3 has no games.
        assert_eq!(ids("favored"), vec![1]);
        assert_eq!(ids("counters"), vec![4]);
        assert_eq!(ids("matchups"), vec![4, 1]);
        // Synergy ID 0 cannot be mapped and is dropped; partner 5 stays.
        assert_eq!(ids("synergies"), vec![5]);
        assert_eq!(out["synergies"][0]["position"], "ADC");
        // ARAM always has an empty match_up, so no rows may be invented.
        let aram = deeplol_matchups(&json!({}), "ARAM");
        assert_eq!(aram["matchups"], json!([]));
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_deeplol() {
        let v = deeplol(&RecCache::default(), 222, "AUTO", "emerald")
            .await
            .expect("deeplol Abruf");
        assert_rec(&v, "deeplol");
        assert_eq!(v["position"], "ADC");
    }
}
