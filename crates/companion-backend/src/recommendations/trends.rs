//! Champion trend series (op.gg, Lolalytics) and their cache identity.

use super::*;
use crate::backend::Backend;
use serde_json::{json, Value};

fn trends_role(position: &str) -> anyhow::Result<&'static str> {
    match position.trim().to_ascii_uppercase().as_str() {
        "TOP" => Ok("top"),
        "JUNGLE" => Ok("jungle"),
        "MID" | "MIDDLE" => Ok("mid"),
        "ADC" | "BOTTOM" | "BOT" => Ok("adc"),
        "SUPPORT" | "UTILITY" => Ok("support"),
        "AUTO" => anyhow::bail!("eine konkrete Rolle wird benötigt"),
        "ARAM" | "ARENA" => anyhow::bail!("Trends sind nur für Summoner's Rift verfügbar"),
        other => anyhow::bail!("unbekannte Rolle: {other}"),
    }
}

pub(super) fn trends_tier(tier: Option<&str>) -> &'static str {
    let tier = tier.unwrap_or("emerald").trim().to_ascii_lowercase();
    companion_core::champs_model::RANK_OPTIONS
        .iter()
        .find(|option| option.value == tier)
        .map(|option| option.value)
        .unwrap_or("emerald")
}

pub(super) fn trends_slug(slug: &str) -> anyhow::Result<String> {
    let normalized = slug.trim().to_ascii_lowercase();
    anyhow::ensure!(
        !normalized.is_empty()
            && normalized.len() <= 64
            && normalized
                .chars()
                .all(|character| character.is_ascii_alphanumeric()),
        "ungültiger Champion-Slug"
    );
    Ok(normalized)
}

fn unavailable_trends(mode: &str, reason: &str) -> Value {
    let status = if matches!(
        reason,
        "mode-trends-unavailable" | "unsupported" | "empty" | "source-context-unverified"
    ) {
        "unavailable"
    } else {
        "error"
    };
    json!({"status":status,"reason":reason,"mode":mode,"position":null,"patch":null,
        "metrics":{"winRate":[],"pickRate":[],"banRate":[]},"gameLength":[],
        "sections":{"trends":{"status":status,"reason":reason}}})
}

pub(super) fn opgg_api_trends(raw: &Value, position: &str) -> Value {
    let data = &raw["data"];
    // Provider rates arrive as fractions in 0..=1; anything else is dropped.
    let valid_rate = |row: &Value| {
        row["rate"]
            .as_f64()
            .filter(|rate| rate.is_finite() && (0.0..=1.0).contains(rate))
    };
    let mut metrics = serde_json::Map::new();
    for (source, target) in [("win", "winRate"), ("pick", "pickRate"), ("ban", "banRate")] {
        let mut points: Vec<Value> = data["trends"][source]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                let version = row["version"].as_str()?;
                let rate = valid_rate(row)?;
                Some(json!({"version":version,"rate":rate*100.0,"rank":row["rank"].as_u64()}))
            })
            .collect();
        points.sort_by_key(|row| patch_number(row["version"].as_str().unwrap_or("")));
        metrics.insert(target.to_owned(), json!(points));
    }
    if metrics
        .values()
        .all(|rows| rows.as_array().is_none_or(Vec::is_empty))
    {
        return unavailable_trends(rec_mode(position), "mode-trends-unavailable");
    }
    let game_length: Vec<Value> = data["game_lengths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let length = row["game_length"].as_u64()?;
            let rate = valid_rate(row)?;
            Some(json!({"game_length":length,"rate":rate*100.0,
            "average":row["average"].as_f64().map(|rate|rate*100.0),"rank":row["rank"].as_u64()}))
        })
        .collect();
    json!({"status":"available","source":"op.gg","championId":data["summary"]["id"],
        "mode":rec_mode(position),"position":if rec_queue(position)=="SR" { Some(position) } else { None },
        "patch":raw["meta"]["version"],"seriesKind":"patch","rateUnit":"percent",
        "summary":{"winRate":metrics["winRate"].as_array().and_then(|rows|rows.last()).map(|row| &row["rate"]),
            "pickRate":metrics["pickRate"].as_array().and_then(|rows|rows.last()).map(|row| &row["rate"]),
            "banRate":metrics["banRate"].as_array().and_then(|rows|rows.last()).map(|row| &row["rate"])},
        "metrics":metrics,"gameLength":game_length,"population":data["trends"]["total_position_rank"],
        "sections":{"trends":{"status":"available"}}})
}

fn trends_cache_key(
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
    champion_id: i64,
) -> String {
    // Arena's public graph is all-rank regardless of the requested rank.
    let actual_tier = if position == "ARENA" { "all" } else { tier };
    format!("{AUTO_EPOCH}:trends:v2:{slug}:{champion_id}:{position}:{actual_tier}:{region}")
}

fn validate_trend_champion(value: &Value, champion_id: i64) -> anyhow::Result<()> {
    anyhow::ensure!(
        champion_id > 0 && value["championId"].as_i64() == Some(champion_id),
        "context-mismatch: trend champion"
    );
    anyhow::ensure!(
        value["context"]["championId"].is_null()
            || value["context"]["championId"].as_i64() == Some(champion_id),
        "context-mismatch: trend context champion"
    );
    Ok(())
}

fn cached_trends(cache: &RecCache, key: &str, champion_id: i64) -> Option<Value> {
    cache_get(cache, key).filter(|value| validate_trend_champion(value, champion_id).is_ok())
}

fn checked_opgg_api_trends(raw: &Value, position: &str, champion_id: i64) -> anyhow::Result<Value> {
    let actual_id = raw["data"]["summary"]["id"].as_i64().filter(|id| *id > 0);
    anyhow::ensure!(
        actual_id == Some(champion_id),
        "context-mismatch: OP.GG trend champion"
    );
    let mut value = opgg_api_trends(raw, position);
    value["championId"] = json!(actual_id);
    Ok(value)
}

/// The population op.gg series were read from: the champion the response
/// proved, the mode with its lane, and the rank and region asked for.
fn trends_context(
    champion_id: &Value,
    position: &str,
    tier: &str,
    region: &str,
    patch: &Value,
) -> Value {
    let lane = (rec_queue(position) == "SR").then_some(position);
    json!({"championId":champion_id,"mode":rec_mode(position),"queue":rec_queue(position),
        "role":lane,"position":lane,"tier":tier,"region":region,"patch":patch})
}

/// A downloaded op.gg response, identity-checked and carrying the context of
/// the population it was read from.
fn api_trends_with_context(
    raw: &Value,
    position: &str,
    tier: &str,
    region: &str,
    champion_id: i64,
) -> anyhow::Result<Value> {
    let mut value = checked_opgg_api_trends(raw, position, champion_id)?;
    value["context"] = trends_context(
        &raw["data"]["summary"]["id"],
        position,
        tier,
        region,
        &raw["meta"]["version"],
    );
    Ok(value)
}

/// The series of an op.gg build already in the cache. The build of the same
/// champion, position, rank and region was read from the very endpoint the
/// series come from and keeps them under `trends`, so while it is fresh the
/// Trends tab takes them from there instead of downloading the page a second
/// time. An AUTO build is cached under its requested position and counts for
/// lane it resolved to.
/// Lock order: callers hold the trends key lock and this takes the build key
/// lock second; never take them in the opposite order.
async fn build_trends(
    cache: &RecCache,
    champion_id: i64,
    position: &str,
    tier: &str,
    region: &str,
) -> Option<Value> {
    let requested = |position: &str| {
        json!({"championId":champion_id,"queue":rec_queue(position),"position":position,
            "tier":tier,"region":region,"modeVariant":null})
    };
    let exact = requested(position);
    let exact_key = recommendation_cache_key(Some("opgg"), &exact);
    // A build of this position already in flight is waited for, so both views
    // share its one download.
    let build_lock = source_lock(&exact_key);
    let _guard = build_lock.lock().await;
    let mut builds = vec![(exact_key, exact)];
    if rec_queue(position) == "SR" {
        let auto = requested("AUTO");
        builds.push((recommendation_cache_key(Some("opgg"), &auto), auto));
    }
    builds.into_iter().find_map(|(key, requested)| {
        let build = cache_get(cache, &key)?;
        let usable = candidate_fresh(&build)
            && candidate_compatible(&build, &requested, false)
            && build["position"] == position
            && build["trends"]["status"] == "available";
        usable.then(|| {
            let mut trends = build["trends"].clone();
            trends["championId"] = json!(champion_id);
            let context = trends_context(
                &trends["championId"],
                position,
                tier,
                region,
                &trends["patch"],
            );
            trends["context"] = context;
            trends
        })
    })
}

/// Historical champion metrics for the Trends subtab of the Champions tab.
///
/// A champion ID is required: OP.GG series are only accepted after the numeric
/// response identity has been verified against it, so a request without one is
/// rejected before any fetch. Arena uses the all-rank population of the public
/// Lolalytics daily series; requested ranks do not trigger separate requests.
pub async fn fetch_champion_trends(
    backend: &Backend<'_>,
    slug: String,
    position: String,
    tier: Option<String>,
    region: Option<String>,
    champion_id: Option<i64>,
) -> Result<Value, String> {
    let cache = backend.rec_cache;
    let champion_id = match champion_id {
        Some(id) if id > 0 => id,
        Some(_) => return Err("context-mismatch: invalid champion ID".into()),
        None => return Err("context-mismatch: missing champion ID".into()),
    };
    let position = position.to_ascii_uppercase();
    if matches!(position.as_str(), "ARAM" | "ARENA" | "MAYHEM") {
        let slug = trends_slug(&slug).map_err(|error| error.to_string())?;
        let tier = trends_tier(tier.as_deref());
        let reg = normalize_region(&region);
        let key = trends_cache_key(&slug, &position, tier, reg, champion_id);
        let request_lock = source_lock(&key);
        let _guard = request_lock.lock().await;
        if let Some(value) = cached_trends(cache, &key, champion_id) {
            return Ok(value);
        }
        let fetched = if position == "MAYHEM" {
            Ok(unavailable_trends("MAYHEM", "mode-trends-unavailable"))
        } else if position == "ARENA" {
            crate::lolalytics_direct::trends(&slug, &position, reg, Some(champion_id)).await
        } else if let Some(trends) = build_trends(cache, champion_id, &position, tier, reg).await {
            Ok(trends)
        } else {
            let url = opgg_mode_url(&position, &slug, opgg_tier(tier), reg);
            get_json(&url)
                .await
                .and_then(|raw| api_trends_with_context(&raw, &position, tier, reg, champion_id))
        };
        let result =
            fetched.unwrap_or_else(|error| unavailable_trends(&position, failure_reason(&error)));
        if result["status"] == "available" {
            cache_put(cache, key, result.clone());
        }
        return Ok(result);
    }
    let role = trends_role(&position).map_err(|error| format!("OP.GG Trends: {error}"))?;
    let slug = trends_slug(&slug).map_err(|error| format!("OP.GG Trends: {error}"))?;
    let requested_tier = trends_tier(tier.as_deref());
    let provider_tier = opgg_tier(requested_tier);
    let reg = normalize_region(&region);
    let api_position = role.to_ascii_uppercase();
    let key = trends_cache_key(&slug, &api_position, provider_tier, reg, champion_id);
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cached_trends(cache, &key, champion_id) {
        return Ok(v);
    }

    let fetched = if let Some(trends) =
        build_trends(cache, champion_id, &api_position, requested_tier, reg).await
    {
        Ok(trends)
    } else {
        opgg_fetch(&slug, &api_position, provider_tier, reg)
            .await
            .and_then(|raw| {
                api_trends_with_context(&raw, &api_position, requested_tier, reg, champion_id)
            })
    };
    let trends = match fetched {
        Ok(v) => v,
        Err(error) => {
            if let Some(mut stale) = cache_get_stale(cache, &key)
                .filter(|value| validate_trend_champion(value, champion_id).is_ok())
            {
                if let Some(obj) = stale.as_object_mut() {
                    obj.insert("stale".into(), json!(true));
                }
                return Ok(stale);
            }
            return Err(format!("OP.GG Trends: {error}"));
        }
    };
    cache_put(cache, key, trends.clone());
    Ok(trends)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn aram_raw_fixture() -> Value {
        serde_json::from_str(include_str!(
            "../fixtures/provider-opgg-diana-aram-live.json"
        ))
        .unwrap()
    }

    #[test]
    fn trends_role_rejects_non_ranked_modes() {
        assert_eq!(trends_role("ADC").unwrap(), "adc");
        assert_eq!(trends_role("bottom").unwrap(), "adc");
        assert!(trends_role("AUTO").is_err());
        assert!(trends_role("ARAM").is_err());
    }

    #[test]
    fn trends_inputs_are_canonical_and_url_safe() {
        assert_eq!(trends_tier(Some(" Diamond ")), "diamond");
        assert_eq!(trends_tier(Some("veraltet")), "emerald");
        assert_eq!(trends_tier(None), "emerald");
        assert_eq!(trends_slug(" Aatrox ").unwrap(), "aatrox");
        assert!(trends_slug("aatrox?region=evil").is_err());
        assert!(trends_slug("../aatrox").is_err());
        assert!(trends_slug("").is_err());
    }

    #[test]
    fn aram_api_trends_keep_mode_and_observed_percent_scale() {
        let raw = aram_raw_fixture();
        let value = opgg_api_trends(&raw, "ARAM");
        assert_eq!(value["mode"], "ARAM");
        assert!(value["position"].is_null());
        assert!(
            (value["metrics"]["winRate"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["rate"]
                .as_f64()
                .unwrap()
                - 48.48)
                .abs()
                < 1e-8
        );
        assert_eq!(
            opgg_api_trends(&json!({"data":{}}), "ARENA")["status"],
            "unavailable"
        );
    }

    #[test]
    fn trend_identity_rejects_wrong_raw_and_cached_champions() {
        let raw = aram_raw_fixture();
        assert!(checked_opgg_api_trends(&raw, "ARAM", 2).is_err());
        let accepted = checked_opgg_api_trends(&raw, "ARAM", 131).unwrap();
        assert_eq!(accepted["championId"], 131);
        let mut malformed = raw;
        malformed["data"]["summary"]["id"] = Value::Null;
        assert!(checked_opgg_api_trends(&malformed, "ARAM", 131).is_err());
        let cache = RecCache::default();
        let key = trends_cache_key("diana", "ARAM", "all", "GLOBAL", 131);
        let mut wrong = accepted.clone();
        wrong["championId"] = json!(2);
        cache_put(&cache, key.clone(), wrong);
        assert!(cached_trends(&cache, &key, 131).is_none());
        cache_put(&cache, key.clone(), accepted);
        assert_eq!(cached_trends(&cache, &key, 131).unwrap()["championId"], 131);
    }

    /// The Trends tab takes the series of a fresh op.gg build of the same
    /// champion, position, rank and region from the cache, exactly as the
    /// download of that response would give them. An AUTO build counts for the
    /// lane it resolved to; another lane, rank or a stale build does not count.
    #[tokio::test]
    async fn trends_come_from_a_fresh_cached_build_of_the_same_population() {
        let raw = aram_raw_fixture();
        let cache = RecCache::default();
        let cache_build = |requested: &str, actual: &str, fetched_at: u64| {
            let mut build = opgg_normalize(&raw, actual);
            build["context"] = source_context(&build, "opgg", requested, "emerald", "EUW");
            build["fetchedAt"] = json!(fetched_at);
            build["stale"] = json!(false);
            let request = json!({"championId":131,"position":requested,"tier":"emerald",
                "region":"EUW","modeVariant":null});
            cache_put(
                &cache,
                recommendation_cache_key(Some("opgg"), &request),
                build,
            );
        };
        let downloaded = |position: &str| {
            let mut value = checked_opgg_api_trends(&raw, position, 131).unwrap();
            value["context"] = trends_context(
                &raw["data"]["summary"]["id"],
                position,
                "emerald",
                "EUW",
                &raw["meta"]["version"],
            );
            value
        };

        cache_build("AUTO", "MID", now_secs());
        cache_build("TOP", "TOP", now_secs() - 2 * TTL_SECS);
        cache_build("ARAM", "ARAM", now_secs());
        let mid = build_trends(&cache, 131, "MID", "emerald", "EUW").await;
        assert_eq!(mid, Some(downloaded("MID")));
        assert_eq!(mid.unwrap()["context"]["role"], "MID");
        let aram = build_trends(&cache, 131, "ARAM", "emerald", "EUW").await;
        assert_eq!(aram, Some(downloaded("ARAM")));
        assert!(aram.unwrap()["context"]["role"].is_null());
        assert!(build_trends(&cache, 131, "TOP", "emerald", "EUW")
            .await
            .is_none());
        assert!(build_trends(&cache, 131, "JUNGLE", "emerald", "EUW")
            .await
            .is_none());
        assert!(build_trends(&cache, 131, "MID", "diamond", "EUW")
            .await
            .is_none());
        assert!(build_trends(&cache, 2, "MID", "emerald", "EUW")
            .await
            .is_none());
    }

    /// A request without a champion ID is rejected before any fetch: the
    /// guard runs before slug/role handling, cache lookup and network on
    /// the Rift path and on the mode paths alike.
    #[tokio::test]
    async fn trends_without_a_champion_id_are_rejected_before_any_fetch() {
        let parts = crate::inproc::StandaloneParts::default();
        let backend = parts.backend();
        for position in ["MID", "ARAM", "ARENA"] {
            let result = fetch_champion_trends(
                &backend,
                "ahri".to_owned(),
                position.to_owned(),
                None,
                None,
                None,
            )
            .await;
            assert_eq!(
                result,
                Err("context-mismatch: missing champion ID".to_owned()),
                "{position}"
            );
        }
    }

    #[test]
    fn arena_rank_changes_reuse_only_the_actual_all_rank_population() {
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-lolalytics-diana-arena-live.json"
        ))
        .unwrap();
        let cache = RecCache::default();
        let value = json!({"championId":raw["context"]["cid"],"mode":"ARENA",
            "context":{"championId":raw["context"]["cid"],"tier":raw["context"]["tier"]},
            "dates":raw["data"]["graph"]["dates"]});
        let emerald_key = trends_cache_key("diana", "ARENA", "emerald", "GLOBAL", 131);
        cache_put(&cache, emerald_key, value);
        let diamond_key = trends_cache_key("diana", "ARENA", "diamond", "GLOBAL", 131);
        let cached = cached_trends(&cache, &diamond_key, 131)
            .expect("same source population survives requested rank change");
        assert_eq!(cached["context"]["tier"], "all");
        assert_eq!(cached["dates"][0], "2026-09-23");
        let other_champion = trends_cache_key("diana", "ARENA", "diamond", "GLOBAL", 2);
        assert!(cached_trends(&cache, &other_champion, 2).is_none());
        let other_region = trends_cache_key("diana", "ARENA", "diamond", "KR", 131);
        assert!(cached_trends(&cache, &other_region, 131).is_none());
    }
}
