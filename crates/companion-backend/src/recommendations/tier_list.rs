//! Mode-specific tier lists and their normalization.

use super::*;
use crate::backend::Backend;
use crate::lock_ext::RwLockExt;
use serde_json::{json, Value};
use std::collections::HashMap;

/// The cache key of one source's tier list for one role.
fn tier_source_key(
    source: &str,
    queue: &str,
    role: Option<&str>,
    tier: &str,
    region: &str,
) -> String {
    format!(
        "{AUTO_EPOCH}:tier-source:{source}:{queue}:{}:{tier}:{region}",
        role.unwrap_or("ALL")
    )
}

/// The roles a Rift tier list is asked for: all roles together, then each one.
const SR_TIER_ROLES: [Option<&str>; 6] = [
    None,
    Some("TOP"),
    Some("JUNGLE"),
    Some("MID"),
    Some("ADC"),
    Some("SUPPORT"),
];

/// Checks a source's normalized tier list against the request and stamps its
/// context and fetch time. `None` when the answer does not fit the request.
fn accepted_tier_list(
    mut value: Value,
    source: &str,
    queue: &str,
    role: Option<&str>,
    tier: &str,
    region: &str,
) -> Option<Value> {
    let valid = value["queue"] == queue
        && value["champions"].as_array().is_some_and(|rows| {
            !rows.is_empty()
                && rows
                    .iter()
                    .all(|row| row["championId"].as_i64().is_some_and(|id| id > 0))
        })
        && role.is_none_or(|role| value["position"] == role);
    if !valid {
        return None;
    }
    value["context"] = source_context(
        &value,
        source,
        if queue == "SR" {
            role.unwrap_or("AUTO")
        } else {
            queue
        },
        tier,
        region,
    );
    value["fetchedAt"] = json!(now_secs());
    value["stale"] = json!(false);
    Some(value)
}

/// The op.gg Rift document holds every role (the URL has none), so one
/// download fills the other roles' entries too instead of being fetched again
/// for each role the user opens.
fn cache_opgg_sibling_roles(
    cache: &RecCache,
    raw: &Value,
    requested: Option<&str>,
    tier: &str,
    region: &str,
) {
    for role in SR_TIER_ROLES.into_iter().filter(|role| *role != requested) {
        let accepted = normalize_tier_list(raw, "SR", role)
            .ok()
            .and_then(|value| accepted_tier_list(value, "opgg", "SR", role, tier, region));
        if let Some(value) = accepted {
            cache_put(
                cache,
                tier_source_key("opgg", "SR", role, tier, region),
                value,
            );
        }
    }
}

/// Tier lists keep the full population. No row from another region or patch
/// bucket is mixed in.
async fn tier_candidate(
    cache: &RecCache,
    source: &str,
    queue: &str,
    role: Option<&str>,
    tier: &str,
    region: &str,
    champions: &HashMap<i64, crate::data_dragon::ChampInfo>,
) -> Option<Value> {
    let key = tier_source_key(source, queue, role, tier, region);
    if let Some(value) = cache_get(cache, &key) {
        if candidate_fresh(&value) {
            return Some(value);
        }
    }
    let fetch = async {
        match source {
            "mobalytics" => {
                crate::mobalytics_direct::tier_list(queue, role, tier, region, champions).await
            }
            "lolalytics" => {
                crate::lolalytics_direct::tier_list(queue, role, tier, region, champions).await
            }
            "opgg" => {
                let mode = match queue {
                    "SR" => "ranked",
                    "ARAM" => "aram",
                    "ARENA" => "arena",
                    _ => anyhow::bail!("nicht unterstützte Queue"),
                };
                let url = format!("https://lol-api-champion.op.gg/api/{region}/champions/{mode}");
                let url = if queue == "ARENA" {
                    url
                } else {
                    format!("{url}?tier={}", opgg_tier(tier))
                };
                let raw = get_json(&url).await?;
                if queue == "SR" {
                    cache_opgg_sibling_roles(cache, &raw, role, tier, region);
                }
                normalize_tier_list(&raw, queue, role)
            }
            _ => anyhow::bail!("unbekannte interne Tier-Quelle"),
        }
    };
    if let Ok(Ok(value)) = tokio::time::timeout(SOURCE_TIMEOUT, fetch).await {
        if let Some(value) = accepted_tier_list(value, source, queue, role, tier, region) {
            cache_put(cache, key, value.clone());
            return Some(value);
        }
    }
    cache_get_stale_marked(cache, &key)
}

pub(crate) async fn fetch_tier_list(
    backend: &Backend<'_>,
    queue: String,
    role: Option<String>,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    let cache = backend.rec_cache;
    let queue = tier_queue(&queue).map_err(|error| error.to_string())?;
    let role = if queue == "SR" {
        tier_role(role.as_deref()).map_err(|error| error.to_string())?
    } else {
        None
    };
    let tier = trends_tier(tier.as_deref());
    let reg = normalize_region(&region);
    let requested = json!({"queue":queue,"position":role,"tier":tier,"region":reg});
    let key = format!(
        "{AUTO_EPOCH}:tier:{queue}:{}:{tier}:{reg}",
        role.unwrap_or("ALL")
    );
    // Single-flight before the auto_cached check: waiters re-check the cache
    // inside the lock instead of fetching again.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(value) = auto_cached(cache, &key, &requested, CandidateKind::TierList) {
        return Ok(value);
    }
    crate::data_dragon::ensure(backend).await;
    let map = backend.champions.read_recover().clone();
    let (opgg, lola) = futures_util::join!(
        tier_candidate(cache, "opgg", queue, role, tier, reg, &map),
        tier_candidate(cache, "lolalytics", queue, role, tier, reg, &map)
    );
    let mut candidates: Vec<Value> = opgg.into_iter().chain(lola).collect();
    if !candidates.iter().any(|value| {
        candidate_fresh(value)
            && value["context"]["region"] == reg
            && value["context"]["tier"] == tier
            && value["champions"]
                .as_array()
                .is_some_and(|rows| rows.len() >= 20)
    }) {
        candidates.extend(tier_candidate(cache, "mobalytics", queue, role, tier, reg, &map).await);
    }
    let current = current_patch(cache).await;
    let mut result = choose_candidate(candidates, &requested, CandidateKind::TierList, current)
        .ok_or_else(|| {
            "Keine kompatible Tier-Liste verfügbar (alle Quellen fehlgeschlagen)".to_string()
        })?;
    result["resolvedAt"] = json!(now_secs());
    if result["stale"] != true {
        cache_put(cache, key, result.clone());
    }
    Ok(result)
}

fn tier_queue(queue: &str) -> anyhow::Result<&'static str> {
    match queue.trim().to_ascii_uppercase().as_str() {
        "SR" | "RANKED" => Ok("SR"),
        "ARAM" => Ok("ARAM"),
        "ARENA" => Ok("ARENA"),
        _ => anyhow::bail!("unbekannte Queue: {queue}"),
    }
}

fn tier_role(role: Option<&str>) -> anyhow::Result<Option<&'static str>> {
    match role.unwrap_or("ALL").trim().to_ascii_uppercase().as_str() {
        "" | "ALL" | "AUTO" => Ok(None),
        "TOP" => Ok(Some("TOP")),
        "JUNGLE" => Ok(Some("JUNGLE")),
        "MID" | "MIDDLE" => Ok(Some("MID")),
        "ADC" | "BOTTOM" | "BOT" => Ok(Some("ADC")),
        "SUPPORT" | "UTILITY" => Ok(Some("SUPPORT")),
        other => anyhow::bail!("unbekannte Rolle: {other}"),
    }
}

fn tier_letter(stats: &Value) -> Option<&'static str> {
    let tier = stats["tier_data"]["tier"]
        .as_u64()
        .or_else(|| stats["tier"].as_u64())?;
    match tier {
        1 => Some("S"),
        2 => Some("A"),
        3 => Some("B"),
        4 => Some("C"),
        5 => Some("D"),
        _ => None,
    }
}

fn normalized_tier_entry(champion: &Value, stats: &Value, position: Option<&str>) -> Option<Value> {
    let champion_id = champion["id"].as_i64().filter(|id| *id > 0)?;
    let tier = tier_letter(stats)?;
    let games = stats["play"].as_i64().unwrap_or(0).max(0);
    let win_rate = stats["win_rate"].as_f64().unwrap_or_else(|| {
        let wins = rate_value(&stats["win"]);
        if games > 0 {
            wins / games as f64
        } else {
            0.0
        }
    });
    let rank = stats["tier_data"]["rank"]
        .as_i64()
        .or_else(|| stats["rank"].as_i64())
        .unwrap_or(0)
        .max(0);
    Some(json!({
        "championId": champion_id,
        "tier": tier,
        "winRate": win_rate,
        "pickRate": rate_value(&stats["pick_rate"]),
        "games": games,
        "rank": rank,
        "position": position,
    }))
}

fn normalized_stats<'a>(champion: &'a Value, queue: &str, role: Option<&str>) -> Option<&'a Value> {
    if queue == "SR" {
        if let Some(role) = role {
            return champion["positions"]
                .as_array()?
                .iter()
                .find(|position| position["name"].as_str() == Some(role))
                .map(|position| &position["stats"]);
        }
    }
    champion
        .get("average_stats")
        .filter(|stats| stats.is_object())
}

fn normalize_tier_list(raw: &Value, queue: &str, role: Option<&str>) -> anyhow::Result<Value> {
    let champions = raw["data"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("unerwartetes Antwortformat"))?;
    let position = (queue == "SR").then_some(role).flatten();
    let mut entries: Vec<Value> = champions
        .iter()
        .filter(|champion| champion["is_rip"].as_bool() != Some(true))
        .filter_map(|champion| {
            let stats = normalized_stats(champion, queue, role)?;
            normalized_tier_entry(champion, stats, position)
        })
        .collect();
    entries.sort_by(|a, b| {
        tier_rank(a["tier"].as_str().unwrap_or(""))
            .cmp(&tier_rank(b["tier"].as_str().unwrap_or("")))
            .then_with(|| {
                let a_rank = a["rank"]
                    .as_i64()
                    .filter(|rank| *rank > 0)
                    .unwrap_or(i64::MAX);
                let b_rank = b["rank"]
                    .as_i64()
                    .filter(|rank| *rank > 0)
                    .unwrap_or(i64::MAX);
                a_rank.cmp(&b_rank)
            })
            .then_with(|| rate_value(&b["winRate"]).total_cmp(&rate_value(&a["winRate"])))
    });
    anyhow::ensure!(!entries.is_empty(), "keine Tier-Daten für diesen Filter");

    Ok(json!({
        "source": "op.gg",
        "queue": queue,
        "position": position,
        "patch": raw["meta"]["version"].as_str().unwrap_or(""),
        "updated": raw["meta"]["cached_at"]
            .as_str()
            .or_else(|| raw["meta"]["analyzed_at"].as_str())
            .unwrap_or(""),
        "champions": entries,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// One op.gg Rift download serves every role: after the TOP list was
    /// fetched, the ADC list comes from the cache without a second download.
    #[tokio::test]
    async fn one_opgg_rift_download_serves_the_other_roles_from_the_cache() {
        let raw = json!({
            "data": [
                {
                    "id": 222,
                    "is_rip": false,
                    "average_stats": { "play": 9999, "win_rate": 0.5, "pick_rate": 0.1, "tier": 1, "rank": 1 },
                    "positions": [
                        { "name": "TOP", "stats": { "play": 10, "win_rate": 0.1, "pick_rate": 0.01, "tier_data": { "tier": 5, "rank": 50 } } },
                        { "name": "ADC", "stats": { "play": 800, "win_rate": 0.53, "pick_rate": 0.12, "tier_data": { "tier": 1, "rank": 2 } } }
                    ]
                }
            ],
            "meta": { "version": "16.15", "cached_at": "2026-08-01 17:02:33" }
        });
        let cache = RecCache::default();
        cache_opgg_sibling_roles(&cache, &raw, Some("TOP"), "emerald", "EUW");
        // The requested role is the caller's own entry; it is not written here.
        assert!(cache_get(
            &cache,
            &tier_source_key("opgg", "SR", Some("TOP"), "emerald", "EUW")
        )
        .is_none());
        // A role without rows in the document gets no entry.
        assert!(cache_get(
            &cache,
            &tier_source_key("opgg", "SR", Some("MID"), "emerald", "EUW")
        )
        .is_none());
        let value = tier_candidate(
            &cache,
            "opgg",
            "SR",
            Some("ADC"),
            "emerald",
            "EUW",
            &HashMap::new(),
        )
        .await
        .expect("served from the cache");
        assert_eq!(value["position"], "ADC");
        assert_eq!(value["stale"], false);
        assert_eq!(value["champions"][0]["winRate"], 0.53);
        assert_eq!(
            value,
            accepted_tier_list(
                normalize_tier_list(&raw, "SR", Some("ADC")).unwrap(),
                "opgg",
                "SR",
                Some("ADC"),
                "emerald",
                "EUW"
            )
            .map(|mut fresh| {
                fresh["fetchedAt"] = value["fetchedAt"].clone();
                fresh
            })
            .unwrap()
        );
        let all = cache_get(
            &cache,
            &tier_source_key("opgg", "SR", None, "emerald", "EUW"),
        )
        .expect("all roles");
        assert!(all["position"].is_null());
        assert_eq!(all["champions"][0]["winRate"], 0.5);
    }

    #[test]
    fn tier_list_ranked_uses_only_the_selected_role_stats() {
        let raw = json!({
            "data": [
                {
                    "id": 222,
                    "is_rip": false,
                    "average_stats": { "play": 9999, "win_rate": 0.9, "pick_rate": 0.9, "tier": 1, "rank": 1 },
                    "positions": [
                        { "name": "TOP", "stats": { "play": 10, "win_rate": 0.1, "pick_rate": 0.01, "tier_data": { "tier": 5, "rank": 50 } } },
                        { "name": "ADC", "stats": { "play": 800, "win_rate": 0.53, "pick_rate": 0.12, "tier_data": { "tier": 1, "rank": 2 } } }
                    ]
                },
                {
                    "id": 81,
                    "is_rip": false,
                    "average_stats": { "play": 5000, "win_rate": 0.7, "pick_rate": 0.2, "tier": 1, "rank": 1 },
                    "positions": [
                        { "name": "MID", "stats": { "play": 500, "win_rate": 0.51, "pick_rate": 0.02, "tier_data": { "tier": 2, "rank": 10 } } }
                    ]
                }
            ],
            "meta": { "version": "16.15", "cached_at": "2026-08-01 17:02:33" }
        });
        let out = normalize_tier_list(&raw, "SR", Some("ADC")).expect("ranked tier list");
        let champions = out["champions"].as_array().unwrap();
        assert_eq!(champions.len(), 1, "MID-only champion must be filtered out");
        assert_eq!(champions[0]["championId"], 222);
        assert_eq!(champions[0]["tier"], "S");
        assert_eq!(champions[0]["winRate"], 0.53);
        assert_eq!(champions[0]["games"], 800);
        assert_eq!(champions[0]["position"], "ADC");
        assert_eq!(out["patch"], "16.15");
    }

    #[test]
    fn tier_list_aram_uses_average_stats_without_position() {
        let raw = json!({
            "data": [{
                "id": 22,
                "is_rip": false,
                "average_stats": {
                    "play": 1200, "win_rate": 0.497, "pick_rate": 0.08,
                    "tier": 3, "rank": 77,
                    "tier_data": { "tier": 3, "rank": 77 }
                },
                "positions": null
            }],
            "meta": { "version": "16.15", "analyzed_at": "2026-08-01T10:00:00+02:00" }
        });
        let out = normalize_tier_list(&raw, "ARAM", None).expect("aram tier list");
        let champion = &out["champions"][0];
        assert_eq!(champion["tier"], "B");
        assert!(champion["position"].is_null());
        assert_eq!(out["position"], Value::Null);
        assert_eq!(out["updated"], "2026-08-01T10:00:00+02:00");
    }

    #[test]
    fn tier_list_arena_computes_rate_and_skips_retired_entries() {
        let raw = json!({
            "data": [
                {
                    "id": 86,
                    "is_rip": false,
                    "average_stats": {
                        "win": 40, "play": 100, "pick_rate": 0.12,
                        "tier": 2, "rank": 9,
                        "tier_data": { "tier": 2, "rank": 9 }
                    }
                },
                { "id": 60086, "is_rip": true, "average_stats": null }
            ],
            "meta": { "version": "16.15", "cached_at": "2026-08-01 17:26:33" }
        });
        let out = normalize_tier_list(&raw, "ARENA", None).expect("arena tier list");
        let champions = out["champions"].as_array().unwrap();
        assert_eq!(champions.len(), 1);
        assert_eq!(champions[0]["championId"], 86);
        assert_eq!(champions[0]["tier"], "A");
        assert_eq!(champions[0]["winRate"], 0.4);
        assert!(champions[0]["position"].is_null());
    }

    #[test]
    fn tier_list_response_matches_frontend_contract() {
        // Data contract with the tier-list view in the app: renaming or
        // removing a field breaks the renderer. The test checks our normalized
        // shape, not the raw op.gg reply.
        let raw = json!({
            "data": [{
                "id": 222,
                "is_rip": false,
                "average_stats": {
                    "play": 800, "win_rate": 0.53, "pick_rate": 0.12,
                    "tier_data": { "tier": 1, "rank": 2 }
                },
                "positions": [
                    { "name": "ADC", "stats": {
                        "play": 800, "win_rate": 0.53, "pick_rate": 0.12,
                        "tier_data": { "tier": 1, "rank": 2 }
                    } }
                ]
            }],
            "meta": { "version": "16.15", "cached_at": "2026-08-01 17:02:33" }
        });
        let out = normalize_tier_list(&raw, "SR", Some("ADC")).expect("tier list");
        // Fields the tier-list view reads directly:
        // tierListData.{champions,position,queue,source}, plus patch and updated for meta.
        for field in ["champions", "position", "queue", "source"] {
            assert!(
                out.get(field).is_some(),
                "Frontend-Vertragsfeld fehlt: {field}"
            );
        }
        assert_eq!(out["queue"], "SR");
        assert_eq!(out["position"], "ADC");
        assert!(out["source"].is_string());
        let entry = &out["champions"][0];
        assert!(entry["championId"].is_i64(), "championId muss Zahl sein");
        // Letter tier: renderTierList filters strictly on S, A, B, C and D.
        assert!(
            matches!(entry["tier"].as_str(), Some("S" | "A" | "B" | "C" | "D")),
            "tier muss Buchstabe S..D sein, ist {:?}",
            entry["tier"]
        );
        assert!(entry["winRate"].is_f64(), "winRate muss f64 sein");
        let rate = entry["winRate"].as_f64().unwrap();
        assert!(
            (0.0..=1.0).contains(&rate),
            "winRate als Anteil 0..1 (Frontend rechnet pct()), ist {rate}"
        );
        assert!(entry["rank"].is_i64());
        assert!(entry["games"].is_i64());
    }

    #[test]
    fn tier_list_queue_and_role_inputs_are_whitelisted() {
        assert_eq!(tier_queue("ranked").unwrap(), "SR");
        assert_eq!(tier_queue("aram").unwrap(), "ARAM");
        assert_eq!(tier_role(Some("bottom")).unwrap(), Some("ADC"));
        assert_eq!(tier_role(Some("utility")).unwrap(), Some("SUPPORT"));
        assert!(tier_queue("custom-url").is_err());
        assert!(tier_role(Some("ROAM")).is_err());
    }

    #[ignore = "hits live op.gg tier-list endpoints; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn live_tier_lists_are_mode_specific() {
        let (ranked, aram) = futures_util::future::join(
            get_json(
                "https://lol-api-champion.op.gg/api/GLOBAL/champions/ranked?tier=emerald_plus",
            ),
            get_json("https://lol-api-champion.op.gg/api/GLOBAL/champions/aram?tier=emerald_plus"),
        )
        .await;
        let arena = get_json("https://lol-api-champion.op.gg/api/GLOBAL/champions/arena")
            .await
            .expect("Arena tier endpoint");
        let ranked = normalize_tier_list(&ranked.expect("SR tier endpoint"), "SR", Some("ADC"))
            .expect("SR normalize");
        let aram = normalize_tier_list(&aram.expect("ARAM tier endpoint"), "ARAM", None)
            .expect("ARAM normalize");
        let arena = normalize_tier_list(&arena, "ARENA", None).expect("Arena normalize");
        assert!(!ranked["champions"].as_array().unwrap().is_empty());
        assert!(!aram["champions"].as_array().unwrap().is_empty());
        assert!(!arena["champions"].as_array().unwrap().is_empty());
        assert_eq!(ranked["position"], "ADC");
        assert!(aram["position"].is_null());
        assert!(arena["position"].is_null());
        assert_ne!(ranked["champions"], aram["champions"]);
        assert_ne!(aram["champions"], arena["champions"]);
    }
}
