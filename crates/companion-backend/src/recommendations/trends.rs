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
    match tier
        .unwrap_or("emerald")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "all" => "all",
        "gold" => "gold",
        "platinum" => "platinum",
        "diamond" => "diamond",
        "master" => "master",
        "grandmaster" => "grandmaster",
        "challenger" => "challenger",
        _ => "emerald",
    }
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

/// Reads a JSON list starting at its opening bracket. The scanner handles strings
/// and escape sequences, so ISO timestamps and later provider fields do not
/// throw off the bracket matching.
fn json_array_at(payload: &str, start: usize) -> anyhow::Result<(usize, Vec<Value>)> {
    let bytes = payload.as_bytes();
    anyhow::ensure!(
        bytes.get(start) == Some(&b'['),
        "Trends-Liste beginnt nicht mit '['"
    );
    let mut depth = 0_i32;
    let mut quoted = false;
    let mut escaped = false;
    for index in start..bytes.len() {
        let byte = bytes[index];
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
            continue;
        }
        match byte {
            b'"' => quoted = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    let array: Vec<Value> = serde_json::from_str(&payload[start..=index])?;
                    return Ok((index + 1, array));
                }
            }
            _ => {}
        }
    }
    anyhow::bail!("Trends-Datenliste ist nicht abgeschlossen")
}

/// Collects all JSON arrays behind a `data` key. Unlike the earlier WIP, the
/// mapping does not depend on object field order, or on the three trend cards
/// happening to be the first matching arrays in the RSC stream. The page holds
/// unrelated `data` blocks too: one that does not decode (an escaped quote in a
/// string survives the unescaping as `\\"`) is skipped, not allowed to hide the
/// trend series around it. Selection validates every array it takes anyway.
fn data_arrays(payload: &str) -> Vec<Vec<Value>> {
    let marker = "\"data\"";
    let mut arrays = Vec::new();
    let mut from = 0;
    while let Some(relative) = payload.get(from..).and_then(|rest| rest.find(marker)) {
        let key_end = from + relative + marker.len();
        let Some(colon_relative) = payload[key_end..].find(':') else {
            break;
        };
        let colon = key_end + colon_relative;
        if !payload[key_end..colon].chars().all(char::is_whitespace) {
            from = key_end;
            continue;
        }
        let start = payload[colon + 1..]
            .find(|character: char| !character.is_whitespace())
            .map(|relative| colon + 1 + relative);
        let Some(start) = start else { break };
        if payload.as_bytes().get(start) != Some(&b'[') {
            from = start;
            continue;
        }
        match json_array_at(payload, start) {
            Ok((end, array)) => {
                arrays.push(array);
                from = end;
            }
            // Past the bracket only: a later `data` key, even one inside the
            // undecodable block, is still looked at.
            Err(_) => from = start + 1,
        }
    }
    arrays
}

fn json_number(payload: &str, key: &str) -> anyhow::Result<f64> {
    let marker = format!("\"{key}\"");
    let key_end = payload
        .find(&marker)
        .map(|index| index + marker.len())
        .ok_or_else(|| anyhow::anyhow!("Trends-Feld fehlt: {key}"))?;
    let colon = payload[key_end..]
        .find(':')
        .map(|relative| key_end + relative)
        .ok_or_else(|| anyhow::anyhow!("Trends-Feld {key} hat keinen Wert"))?;
    anyhow::ensure!(
        payload[key_end..colon].chars().all(char::is_whitespace),
        "Trends-Feld {key} ist ungültig"
    );
    let start = payload[colon + 1..]
        .find(|character: char| !character.is_whitespace())
        .map(|relative| colon + 1 + relative)
        .ok_or_else(|| anyhow::anyhow!("Trends-Feld {key} hat keinen Wert"))?;
    let end = payload[start..]
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
        .map(|index| start + index)
        .unwrap_or(payload.len());
    let number = payload[start..end]
        .parse::<f64>()
        .map_err(|error| anyhow::anyhow!("Trends-Feld {key} ist ungültig: {error}"))?;
    anyhow::ensure!(number.is_finite(), "Trends-Feld {key} ist nicht endlich");
    Ok(number)
}

fn trend_rate(point: &Value, field: &str) -> anyhow::Result<f64> {
    let value = point[field]
        .as_f64()
        .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
        .ok_or_else(|| anyhow::anyhow!("Trends-Punkt enthält ungültiges {field}"))?;
    Ok(value)
}

fn trend_rank(point: &Value) -> anyhow::Result<u64> {
    point["rank"]
        .as_u64()
        .filter(|rank| *rank > 0)
        .ok_or_else(|| anyhow::anyhow!("Trends-Punkt enthält keinen gültigen Rang"))
}

fn normalize_patch_series(points: &[Value]) -> anyhow::Result<Vec<Value>> {
    anyhow::ensure!(!points.is_empty(), "leere Patch-Trendserie");
    points
        .iter()
        .map(|point| {
            let version = point["version"]
                .as_str()
                .filter(|version| {
                    !version.is_empty()
                        && version.len() <= 24
                        && version.chars().all(|character| {
                            character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
                        })
                })
                .ok_or_else(|| anyhow::anyhow!("Trends-Punkt enthält keinen gültigen Patch"))?;
            Ok(json!({
                "version": version,
                "rate": trend_rate(point, "rate")?,
                "rank": trend_rank(point)?,
            }))
        })
        .collect()
}

fn normalize_game_length(points: &[Value]) -> anyhow::Result<Vec<Value>> {
    anyhow::ensure!(!points.is_empty(), "leere Spieldauer-Trendserie");
    let mut normalized: Vec<Value> = points
        .iter()
        .map(|point| {
            let game_length = point["game_length"]
                .as_u64()
                .ok_or_else(|| anyhow::anyhow!("Trends-Punkt enthält keine gültige Spieldauer"))?;
            Ok(json!({
                "game_length": game_length,
                "rate": trend_rate(point, "rate")?,
                "average": trend_rate(point, "average")?,
                "rank": trend_rank(point)?,
            }))
        })
        .collect::<anyhow::Result<_>>()?;
    normalized.sort_by_key(|point| point["game_length"].as_u64().unwrap_or(u64::MAX));
    let buckets: Vec<u64> = normalized
        .iter()
        .filter_map(|point| point["game_length"].as_u64())
        .collect();
    anyhow::ensure!(
        buckets == [0, 25, 30, 35, 40],
        "unerwartete OP.GG-Spieldauer-Buckets: {buckets:?}"
    );
    Ok(normalized)
}

fn take_series_near(
    candidates: &mut Vec<Vec<Value>>,
    current_rate: f64,
    metric: &str,
) -> anyhow::Result<Vec<Value>> {
    let (index, distance) = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, points)| {
            let rate = points.last()?.get("rate")?.as_f64()?;
            Some((index, (rate - current_rate).abs()))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .ok_or_else(|| anyhow::anyhow!("OP.GG lieferte keine {metric}-Trendserie"))?;
    // Summary values have more decimal places than the chart points. 0.05
    // covers that rounding without matching an unrelated series.
    anyhow::ensure!(
        distance <= 0.05,
        "OP.GG-{metric}-Trendserie passt nicht zum aktuellen Wert"
    );
    Ok(candidates.remove(index))
}

fn parse_opgg_trends(page: &str, role: &str) -> anyhow::Result<Value> {
    // The values sit in Next/RSC string literals, so the HTML escapes them as \".
    // The trend data itself has no nested JSON strings. After this bounded
    // normalization, serde_json can read the arrays without loss.
    let payload = page.replace(r#"\""#, "\"");
    let win_summary = json_number(&payload, "rateWin")?;
    let pick_summary = json_number(&payload, "ratePick")?;
    let ban_summary = json_number(&payload, "rateBan")?;
    for (name, rate) in [
        ("Winrate", win_summary),
        ("Pickrate", pick_summary),
        ("Bannrate", ban_summary),
    ] {
        anyhow::ensure!((0.0..=100.0).contains(&rate), "ungültige {name}: {rate}");
    }

    let arrays = data_arrays(&payload);
    let mut patch_candidates: Vec<Vec<Value>> = arrays
        .iter()
        .filter_map(|points| normalize_patch_series(points).ok())
        .collect();
    let game_length = arrays
        .iter()
        .find_map(|points| normalize_game_length(points).ok())
        .ok_or_else(|| {
            anyhow::anyhow!("OP.GG lieferte keine vollständige Spieldauer-Trendserie")
        })?;
    let win_rate = take_series_near(&mut patch_candidates, win_summary, "Winrate")?;
    let pick_rate = take_series_near(&mut patch_candidates, pick_summary, "Pickrate")?;
    let ban_rate = take_series_near(&mut patch_candidates, ban_summary, "Bannrate")?;
    let patch = win_rate
        .last()
        .and_then(|point| point["version"].as_str())
        .ok_or_else(|| anyhow::anyhow!("OP.GG lieferte keinen aktuellen Patch"))?;
    Ok(json!({
        "source": "op.gg",
        "patch": patch,
        "position": role.to_ascii_uppercase(),
        "summary": {
            "winRate": win_summary,
            "pickRate": pick_summary,
            "banRate": ban_summary,
            "rankDelta": {
                "winRate": json_number(&payload, "trendsDiffWin")?,
                "pickRate": json_number(&payload, "trendsDiffPick")?,
                "banRate": json_number(&payload, "trendsDiffBan")?
            }
        },
        "metrics": { "winRate": win_rate, "pickRate": pick_rate, "banRate": ban_rate },
        "gameLength": game_length
    }))
}

async fn opgg_role_population(role: &str, tier: &str, region: &str) -> anyhow::Result<usize> {
    let data = get_json(&format!(
        "https://lol-api-champion.op.gg/api/{region}/champions/ranked?tier={tier}"
    ))
    .await?;
    let champions = data["data"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("OP.GG-Rollenpopulation hat ein unerwartetes Format"))?;
    let role = role.to_ascii_uppercase();
    Ok(champions
        .iter()
        .filter(|champion| {
            champion["positions"].as_array().is_some_and(|positions| {
                positions
                    .iter()
                    .any(|position| position["name"].as_str() == Some(role.as_str()))
            })
        })
        .count())
}

async fn opgg_champion_trends(
    slug: &str,
    role: &str,
    requested_tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let provider_tier = opgg_tier(requested_tier);
    let mut last = anyhow::anyhow!("kein Slug-Kandidat");
    let reg_lower = region.to_lowercase();
    for candidate in slug_candidates(slug) {
        let url = format!(
            "https://op.gg/lol/champions/{candidate}/trends/{role}?region={reg_lower}&tier={provider_tier}"
        );
        match get_text(&url)
            .await
            .and_then(|page| parse_opgg_trends(&page, role))
        {
            Ok(mut trends) => {
                // The page gives the rank but not the role size. If this extra request
                // fails, the historical series are still usable. On success, the
                // denominator is guaranteed to be above zero and comes from the same
                // tier and region context.
                if let Ok(population) = opgg_role_population(role, provider_tier, region).await {
                    if population > 0 {
                        trends["population"] = json!(population);
                    }
                }
                trends["tier"] = json!(requested_tier);
                trends["region"] = json!(region);
                return Ok(trends);
            }
            Err(error) => last = error,
        }
    }
    Err(last)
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
    let mut metrics = serde_json::Map::new();
    for (source, target) in [("win", "winRate"), ("pick", "pickRate"), ("ban", "banRate")] {
        let mut points: Vec<Value> = data["trends"][source]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                let version = row["version"].as_str()?;
                let rate = row["rate"]
                    .as_f64()
                    .filter(|rate| rate.is_finite() && (0.0..=1.0).contains(rate))?;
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
            let rate = row["rate"]
                .as_f64()
                .filter(|rate| rate.is_finite() && (0.0..=1.0).contains(rate))?;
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
    champion_id: Option<i64>,
) -> String {
    // Arena's public graph is all-rank regardless of the requested rank.
    let actual_tier = if position == "ARENA" { "all" } else { tier };
    format!(
        "{AUTO_EPOCH}:trends:v2:{slug}:{}:{position}:{actual_tier}:{region}",
        champion_id.unwrap_or(0)
    )
}

fn validate_trend_champion(value: &Value, champion_id: Option<i64>) -> anyhow::Result<()> {
    if let Some(champion_id) = champion_id {
        anyhow::ensure!(
            champion_id > 0 && value["championId"].as_i64() == Some(champion_id),
            "context-mismatch: trend champion"
        );
        anyhow::ensure!(
            value["context"]["championId"].is_null()
                || value["context"]["championId"].as_i64() == Some(champion_id),
            "context-mismatch: trend context champion"
        );
    }
    Ok(())
}

fn cached_trends(cache: &RecCache, key: &str, champion_id: Option<i64>) -> Option<Value> {
    cache_get(cache, key).filter(|value| validate_trend_champion(value, champion_id).is_ok())
}

fn checked_opgg_api_trends(
    raw: &Value,
    position: &str,
    champion_id: Option<i64>,
) -> anyhow::Result<Value> {
    let actual_id = raw["data"]["summary"]["id"].as_i64().filter(|id| *id > 0);
    anyhow::ensure!(
        actual_id.is_some() && champion_id.is_none_or(|id| Some(id) == actual_id),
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

/// The series of an op.gg build already in the cache. The build of the same
/// champion, position, rank and region was read from the very endpoint the
/// series come from and keeps them under `trends`, so while it is fresh the
/// Trends tab takes them from there instead of downloading the page a second
/// time. An AUTO build is cached under its requested position and counts for
/// the lane it resolved to. Without a champion ID there is no build to match.
async fn build_trends(
    cache: &RecCache,
    champion_id: Option<i64>,
    position: &str,
    tier: &str,
    region: &str,
) -> Option<Value> {
    let champion_id = champion_id?;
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
/// With a champion ID, OP.GG series are only accepted after the numeric response
/// identity has been verified. Callers without an ID use the public Rift SSR path
/// in a separate cache namespace. Arena uses the all-rank population of the public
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
    if champion_id.is_some_and(|id| id <= 0) {
        return Err("context-mismatch: invalid champion ID".into());
    }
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
            crate::lolalytics_direct::trends(&slug, &position, reg, champion_id).await
        } else if let Some(trends) = build_trends(cache, champion_id, &position, tier, reg).await {
            Ok(trends)
        } else {
            let url = opgg_mode_url(&position, &slug, opgg_tier(tier), reg);
            get_json(&url).await.and_then(|raw| {
                let mut value = checked_opgg_api_trends(&raw, &position, champion_id)?;
                value["context"] = trends_context(
                    &raw["data"]["summary"]["id"],
                    &position,
                    tier,
                    reg,
                    &raw["meta"]["version"],
                );
                Ok(value)
            })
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
    } else if champion_id.is_some() {
        opgg_fetch(&slug, &api_position, provider_tier, reg)
            .await
            .and_then(|raw| {
                let mut value = checked_opgg_api_trends(&raw, &api_position, champion_id)?;
                value["context"] = trends_context(
                    &raw["data"]["summary"]["id"],
                    &api_position,
                    requested_tier,
                    reg,
                    &raw["meta"]["version"],
                );
                Ok(value)
            })
    } else {
        opgg_champion_trends(&slug, role, requested_tier, reg).await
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

    #[test]
    fn trends_parser_normalizes_all_four_series() {
        let page = r#"
          \"rateWin\":52.08,\"ratePick\":6.84,\"rateBan\":1.06,
          \"trendsDiffWin\":-4,\"trendsDiffPick\":5,\"trendsDiffBan\":6,
          \"data\":[{\"rank\":1,\"rate\":88.0,\"version\":\"16.15\"}],
          \"data\":[{\"rate\":1.86,\"rank\":25,\"version\":\"16.14\"},{\"rank\":31,\"version\":\"16.15\",\"rate\":1.06}],
          \"data\":[{\"version\":\"16.14\",\"rate\":51.82,\"rank\":13,\"created_at\":\"2026-07-27T22:38:14+09:00\"},{\"rate\":52.08,\"version\":\"16.15\",\"rank\":9,\"provider_html\":\"<b>ignored</b>\"}],
          \"data\":[{\"version\":\"16.14\",\"rate\":9.33,\"rank\":5},{\"version\":\"16.15\",\"rate\":6.84,\"rank\":10}],
          \"data\":[{\"game_length\":40,\"rate\":55.1,\"average\":50,\"rank\":3},{\"game_length\":0,\"rate\":50.9,\"average\":50,\"rank\":17},{\"game_length\":30,\"rate\":53.2,\"average\":50,\"rank\":6},{\"game_length\":25,\"rate\":52.99,\"average\":50,\"rank\":5},{\"game_length\":35,\"rate\":54.0,\"average\":50,\"rank\":4}]
        "#;
        let trends = parse_opgg_trends(page, "adc").expect("Trends-Fixture");
        assert_eq!(trends["source"], "op.gg");
        assert_eq!(trends["patch"], "16.15");
        assert_eq!(trends["position"], "ADC");
        assert_eq!(trends["summary"]["winRate"], 52.08);
        assert_eq!(trends["summary"]["rankDelta"]["winRate"], -4.0);
        assert_eq!(trends["metrics"]["winRate"].as_array().unwrap().len(), 2);
        assert_eq!(trends["metrics"]["pickRate"][1]["rank"], 10);
        assert_eq!(trends["metrics"]["banRate"][1]["rate"], 1.06);
        assert_eq!(trends["gameLength"].as_array().unwrap().len(), 5);
        assert_eq!(trends["gameLength"][0]["game_length"], 0);
        assert_eq!(trends["gameLength"][4]["game_length"], 40);
        assert!(trends["metrics"]["winRate"][1]
            .get("provider_html")
            .is_none());
        assert!(trends["metrics"]["winRate"][0].get("created_at").is_none());
    }

    /// Unrelated `data` blocks with an escaped quote in a string do not decode
    /// after the unescaping. They neither fail the page nor hide the series
    /// before and after them.
    #[test]
    fn trends_parser_skips_data_blocks_that_do_not_decode() {
        let page = r#"
          \"rateWin\":52.08,\"ratePick\":6.84,\"rateBan\":1.06,
          \"trendsDiffWin\":-4,\"trendsDiffPick\":5,\"trendsDiffBan\":6,
          \"data\":[{\"label\":\"say \\\"hi\\\"\"}],
          \"data\":[{\"rate\":1.86,\"rank\":25,\"version\":\"16.14\"},{\"rank\":31,\"version\":\"16.15\",\"rate\":1.06}],
          \"data\":[{\"version\":\"16.14\",\"rate\":51.82,\"rank\":13},{\"rate\":52.08,\"version\":\"16.15\",\"rank\":9}],
          \"data\":[{\"title\":\"a \\\"quoted\\\" word\",\"items\":[1,2]}],
          \"data\":[{\"version\":\"16.14\",\"rate\":9.33,\"rank\":5},{\"version\":\"16.15\",\"rate\":6.84,\"rank\":10}],
          \"data\":[{\"game_length\":40,\"rate\":55.1,\"average\":50,\"rank\":3},{\"game_length\":0,\"rate\":50.9,\"average\":50,\"rank\":17},{\"game_length\":30,\"rate\":53.2,\"average\":50,\"rank\":6},{\"game_length\":25,\"rate\":52.99,\"average\":50,\"rank\":5},{\"game_length\":35,\"rate\":54.0,\"average\":50,\"rank\":4}]
        "#;
        let trends = parse_opgg_trends(page, "adc").expect("the series around the blocks parse");
        assert_eq!(trends["metrics"]["winRate"][1]["rate"], 52.08);
        assert_eq!(trends["metrics"]["pickRate"][1]["rank"], 10);
        assert_eq!(trends["metrics"]["banRate"][1]["rate"], 1.06);
        assert_eq!(trends["gameLength"].as_array().unwrap().len(), 5);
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
    fn trends_parser_rejects_missing_or_malformed_series() {
        let missing = r#"
          \"rateWin\":52,\"ratePick\":7,\"rateBan\":1,
          \"trendsDiffWin\":0,\"trendsDiffPick\":0,\"trendsDiffBan\":0,
          \"data\":[{\"version\":\"16.15\",\"rate\":52,\"rank\":1}],
          \"data\":[{\"version\":\"16.15\",\"rate\":7,\"rank\":2}],
          \"data\":[{\"version\":\"16.15\",\"rate\":1,\"rank\":3}]
        "#;
        assert!(parse_opgg_trends(missing, "top").is_err());

        let malformed = r#"
          \"rateWin\":152,\"ratePick\":7,\"rateBan\":1,
          \"trendsDiffWin\":0,\"trendsDiffPick\":0,\"trendsDiffBan\":0
        "#;
        assert!(parse_opgg_trends(malformed, "top").is_err());
    }

    #[ignore = "hits live OP.GG Trends pages; run explicitly with `cargo test live_champion_trends -- --ignored`"]
    #[tokio::test]
    async fn live_champion_trends_top_and_adc_match_contract() {
        for (slug, role, expected_position) in [("aatrox", "top", "TOP"), ("jinx", "adc", "ADC")] {
            let trends = opgg_champion_trends(slug, role, "emerald", "GLOBAL")
                .await
                .expect("live OP.GG Trends contract");
            assert_eq!(trends["source"], "op.gg");
            assert_eq!(trends["position"], expected_position);
            assert_eq!(trends["region"], "GLOBAL");
            assert_eq!(trends["tier"], "emerald");
            assert!(trends["population"].as_u64().unwrap_or(0) > 0);
            assert_eq!(trends["gameLength"].as_array().unwrap().len(), 5);
            for metric in ["winRate", "pickRate", "banRate"] {
                assert!(trends["metrics"][metric].as_array().unwrap().len() >= 2);
            }
        }
    }

    #[test]
    fn aram_api_trends_keep_mode_and_observed_percent_scale() {
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-opgg-diana-aram-live.json"
        ))
        .unwrap();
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
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-opgg-diana-aram-live.json"
        ))
        .unwrap();
        assert!(checked_opgg_api_trends(&raw, "ARAM", Some(2)).is_err());
        let accepted = checked_opgg_api_trends(&raw, "ARAM", Some(131)).unwrap();
        assert_eq!(accepted["championId"], 131);
        let mut malformed = raw;
        malformed["data"]["summary"]["id"] = Value::Null;
        assert!(checked_opgg_api_trends(&malformed, "ARAM", Some(131)).is_err());
        let cache = RecCache::default();
        let key = trends_cache_key("diana", "ARAM", "all", "GLOBAL", Some(131));
        let mut wrong = accepted.clone();
        wrong["championId"] = json!(2);
        cache_put(&cache, key.clone(), wrong);
        assert!(cached_trends(&cache, &key, Some(131)).is_none());
        cache_put(&cache, key.clone(), accepted);
        assert_eq!(
            cached_trends(&cache, &key, Some(131)).unwrap()["championId"],
            131
        );
    }

    /// The Trends tab takes the series of a fresh op.gg build of the same
    /// champion, position, rank and region from the cache, exactly as the
    /// download of that response would give them. An AUTO build counts for the
    /// lane it resolved to; another lane, rank or a stale build does not count.
    #[tokio::test]
    async fn trends_come_from_a_fresh_cached_build_of_the_same_population() {
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-opgg-diana-aram-live.json"
        ))
        .unwrap();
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
            let mut value = checked_opgg_api_trends(&raw, position, Some(131)).unwrap();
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
        let mid = build_trends(&cache, Some(131), "MID", "emerald", "EUW").await;
        assert_eq!(mid, Some(downloaded("MID")));
        assert_eq!(mid.unwrap()["context"]["role"], "MID");
        let aram = build_trends(&cache, Some(131), "ARAM", "emerald", "EUW").await;
        assert_eq!(aram, Some(downloaded("ARAM")));
        assert!(aram.unwrap()["context"]["role"].is_null());
        assert!(build_trends(&cache, Some(131), "TOP", "emerald", "EUW")
            .await
            .is_none());
        assert!(build_trends(&cache, Some(131), "JUNGLE", "emerald", "EUW")
            .await
            .is_none());
        assert!(build_trends(&cache, Some(131), "MID", "diamond", "EUW")
            .await
            .is_none());
        assert!(build_trends(&cache, Some(2), "MID", "emerald", "EUW")
            .await
            .is_none());
        assert!(build_trends(&cache, None, "MID", "emerald", "EUW")
            .await
            .is_none());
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
        let emerald_key = trends_cache_key("diana", "ARENA", "emerald", "GLOBAL", Some(131));
        cache_put(&cache, emerald_key, value);
        let diamond_key = trends_cache_key("diana", "ARENA", "diamond", "GLOBAL", Some(131));
        let cached = cached_trends(&cache, &diamond_key, Some(131))
            .expect("same source population survives requested rank change");
        assert_eq!(cached["context"]["tier"], "all");
        assert_eq!(cached["dates"][0], "2026-09-23");
        let other_champion = trends_cache_key("diana", "ARENA", "diamond", "GLOBAL", Some(2));
        assert!(cached_trends(&cache, &other_champion, Some(2)).is_none());
        let other_region = trends_cache_key("diana", "ARENA", "diamond", "KR", Some(131));
        assert!(cached_trends(&cache, &other_region, Some(131)).is_none());
    }
}
