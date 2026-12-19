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
        "{AUTO_EPOCH}:tier-source:v3:{source}:{queue}:{}:{tier}:{region}",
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
fn patch_is_stale(value: &Value, current: Option<(u32, u32)>) -> bool {
    patch_number(value["patch"].as_str().unwrap_or(""))
        .zip(current)
        .is_some_and(|(source, current)| source.0 == current.0 && source.1 < current.1)
}

struct TierRequest<'a> {
    queue: &'a str,
    role: Option<&'a str>,
    tier: &'a str,
    region: &'a str,
    current: Option<(u32, u32)>,
}

async fn tier_candidate(
    cache: &RecCache,
    source: &str,
    request: &TierRequest<'_>,
    champions: &HashMap<i64, crate::data_dragon::ChampInfo>,
) -> Option<Value> {
    let TierRequest {
        queue,
        role,
        tier,
        region,
        current,
    } = *request;
    let key = tier_source_key(source, queue, role, tier, region);
    if let Some(value) = cache_get(cache, &key) {
        if candidate_fresh(&value) && !patch_is_stale(&value, current) {
            return Some(value);
        }
    }
    let fetch = async {
        match source {
            "aramkit" if queue == "MAYHEM" && tier == "all" && region == "GLOBAL" => {
                let html = get_text("https://aramkit.com/en-US/champions").await?;
                let (patch, path) = aramkit_version(&html)
                    .ok_or_else(|| anyhow::anyhow!("schema: ARAMKit Mayhem release"))?;
                let url =
                    format!("https://data.aramkit.com/{path}/stats/all/champion-rankings.json");
                normalize_aramkit(&get_json(&url).await?, patch)
            }
            "blitz" => {
                let raw = get_json(&blitz_tier_url(queue, tier, region)?).await?;
                normalize_blitz_tier_list(&raw, queue, role, tier, region)
            }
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
    // Reads the persisted cache file off this thread on the first use.
    cache.ensure_loaded_async().await;
    let queue = tier_queue(&queue).map_err(|error| error.to_string())?;
    let role = if queue == "SR" {
        tier_role(role.as_deref()).map_err(|error| error.to_string())?
    } else {
        None
    };
    let tier = if matches!(queue, "ARAM" | "MAYHEM" | "ARENA") {
        "all"
    } else {
        trends_tier(tier.as_deref())
    };
    let reg = if queue == "SR" {
        normalize_region(&region)
    } else {
        "GLOBAL"
    };
    let requested = json!({"queue":queue,"position":role,"tier":tier,"region":reg});
    let key = format!(
        "{AUTO_EPOCH}:tier:v3:{queue}:{}:{tier}:{reg}",
        role.unwrap_or("ALL")
    );
    // Single-flight before the auto_cached check: waiters re-check the cache
    // inside the lock instead of fetching again.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    let current = current_patch(cache).await;
    if let Some(value) = auto_cached(cache, &key, &requested, CandidateKind::TierList)
        .filter(|value| !patch_is_stale(value, current))
    {
        return Ok(value);
    }
    let request = TierRequest {
        queue,
        role,
        tier,
        region: reg,
        current,
    };
    let empty = HashMap::new();
    let mut candidates = Vec::new();
    if queue == "MAYHEM" {
        candidates.extend(tier_candidate(cache, "aramkit", &request, &empty).await);
    }
    if candidates.is_empty() {
        candidates.extend(tier_candidate(cache, "blitz", &request, &empty).await);
    }
    let complete = |value: &Value| {
        candidate_fresh(value)
            && value["context"]["region"] == reg
            && value["context"]["tier"] == tier
            && value["champions"]
                .as_array()
                .is_some_and(|rows| rows.len() >= 20)
    };
    // Blitz exposes lane and patch data and actual top-four counts. Other
    // providers remain fallbacks, never donors for a different population.
    if queue != "MAYHEM"
        && !candidates.iter().any(|value| {
            complete(value)
                && current.is_none_or(|patch| {
                    patch_number(value["patch"].as_str().unwrap_or("")) == Some(patch)
                })
        })
    {
        crate::data_dragon::ensure(backend).await;
        let map = backend.champions.read_recover().clone();
        let (opgg, lola) = futures_util::join!(
            async {
                if queue == "ARENA" {
                    None
                } else {
                    tier_candidate(cache, "opgg", &request, &map).await
                }
            },
            tier_candidate(cache, "lolalytics", &request, &map)
        );
        candidates.extend(opgg.into_iter().chain(lola));
        if !candidates.iter().any(complete) {
            candidates.extend(tier_candidate(cache, "mobalytics", &request, &map).await);
        }
    }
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
        "MAYHEM" | "ARAM-MAYHEM" | "ARAM_MAYHEM" => Ok("MAYHEM"),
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
    tier_code(tier)
}

fn tier_code(tier: u64) -> Option<&'static str> {
    match tier {
        1 => Some("S"),
        2 => Some("A"),
        3 => Some("B"),
        4 => Some("C"),
        5 => Some("D"),
        _ => None,
    }
}

fn blitz_query(queue: &str) -> anyhow::Result<&'static str> {
    match queue {
        "MAYHEM" => Ok("aram_mayhem_champions"),
        "ARENA" => Ok("arena_champions"),
        "SR" | "ARAM" => Ok("champion_postmatch_stats"),
        _ => anyhow::bail!("unsupported Blitz queue"),
    }
}

fn blitz_region(region: &str) -> &str {
    if region == "GLOBAL" {
        "WORLD"
    } else {
        region
    }
}

fn blitz_rank_bucket(tier: &str) -> anyhow::Result<&'static str> {
    match tier {
        "platinum" | "emerald" | "diamond" | "master" => Ok(blitz_tier(tier)),
        "grandmaster" => Ok("GRANDMASTER"),
        "challenger" => Ok("CHALLENGER"),
        _ => anyhow::bail!("unsupported Blitz tier"),
    }
}

fn blitz_tier_url(queue: &str, tier: &str, region: &str) -> anyhow::Result<String> {
    let mut url = reqwest::Url::parse(&format!(
        "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/{}",
        blitz_query(queue)?
    ))?;
    if matches!(queue, "SR" | "ARAM") {
        let mut query = url.query_pairs_mut();
        if queue == "SR" {
            query
                .append_pair("queue_id", "RANKED_SOLO_5X5")
                .append_pair("tier", blitz_rank_bucket(tier)?);
        } else {
            anyhow::ensure!(tier == "all", "unsupported Blitz ARAM tier");
            query.append_pair("queue_id", "HOWLING_ABYSS_ARAM");
        }
        query.append_pair("region", blitz_region(region)).append_pair(
            "columns",
            "champion_id,individual_position,role_pct_games,games,previous_patch_stats,patch,champion_ban_rate,lane_win_rate,pick_rate,win_rate,champion_role_tier_filtered,region,tier,queue_id",
        );
    } else if queue == "ARENA" {
        anyhow::ensure!(
            tier == "all" && region == "GLOBAL",
            "unsupported Blitz Arena filters"
        );
    }
    Ok(url.into())
}

// The all-skill roster is published under a versioned path in the Mayhem page.
fn aramkit_version(html: &str) -> Option<(&str, &str)> {
    if !html.contains("ARAM Mayhem") {
        return None;
    }
    let (_, versions) = html.split_once(r#"aramKitDataVersions:{latest:""#)?;
    let (patch, versions) = versions.split_once('"')?;
    patch_number(patch)?;
    let versions = versions.strip_prefix(r#",versions:[{version:""#)?;
    let (version, versions) = versions.split_once(r#"",dataPath:""#)?;
    let (path, _) = versions.split_once('"')?;
    let suffix = path
        .strip_prefix("data/")?
        .strip_prefix(patch)?
        .strip_prefix('-')?;
    (version == patch
        && !suffix.is_empty()
        && suffix.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'))
    .then_some((patch, path))
}

fn normalize_aramkit(raw: &Value, patch: &str) -> anyhow::Result<Value> {
    let rows = raw["rows"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("schema: ARAMKit roster"))?;
    let mut champions = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(id) = row["id"].as_i64().filter(|id| *id > 0) else {
            continue;
        };
        let Some(games) = row["sampleCount"].as_u64().filter(|n| *n > 0) else {
            continue;
        };
        let Some(tier) = row["tier"]
            .as_str()
            .filter(|t| matches!(*t, "S" | "A" | "B" | "C" | "D"))
        else {
            continue;
        };
        champions.push(json!({"championId":id, "tier":tier, "games":games,
            "rank":row["rank"].as_u64().filter(|n| *n > 0), "winRate":fraction(&row["winRate"]),
            "pickRate":fraction(&row["pickRate"])}));
    }
    anyhow::ensure!(!champions.is_empty(), "empty: ARAMKit Mayhem roster");
    Ok(
        json!({"source":"aramkit.com", "queue":"MAYHEM", "position":null, "patch":patch,
        "champions":champions, "metadata":{"queue_actual":"MAYHEM", "tier_actual":"all", "region_actual":"GLOBAL"}}),
    )
}

fn fraction(value: &Value) -> Option<f64> {
    value.as_f64().filter(|v| (0.0..=1.0).contains(v))
}

fn optional_fraction(row: &Value, stats: &Value, names: &[&str]) -> Option<f64> {
    names
        .iter()
        .find_map(|name| fraction(&stats[*name]).or_else(|| fraction(&row[*name])))
}

fn optional_count(row: &Value, stats: &Value, names: &[&str]) -> Option<u64> {
    names.iter().find_map(|name| {
        stats[*name]
            .as_u64()
            .or_else(|| row[*name].as_u64())
            .or_else(|| {
                stats[*name]
                    .as_i64()
                    .filter(|value| *value >= 0)
                    .map(|value| value as u64)
            })
            .or_else(|| {
                row[*name]
                    .as_i64()
                    .filter(|value| *value >= 0)
                    .map(|value| value as u64)
            })
    })
}

fn add_optional_mayhem_stats(entry: &mut Value, row: &Value, stats: &Value) {
    let Some(fields) = entry.as_object_mut() else {
        return;
    };
    let fields_to_rates: [(&str, &[&str]); 4] = [
        ("winRate", &["win_rate", "champion_win_rate"]),
        ("pickRate", &["pick_rate"]),
        ("banRate", &["champion_ban_rate", "ban_rate"]),
        ("laneWinRate", &["lane_win_rate"]),
    ];
    for (name, source_names) in fields_to_rates {
        if let Some(value) = optional_fraction(row, stats, source_names) {
            fields.insert(name.to_owned(), json!(value));
        }
    }
    if let Some(games) = optional_count(row, stats, &["games", "num_games"]) {
        fields.insert("games".to_owned(), json!(games));
    }
}

fn normalize_blitz_tier_list(
    raw: &Value,
    queue: &str,
    role: Option<&str>,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    anyhow::ensure!(
        raw["meta"]["query"] == blitz_query(queue)? && raw["meta"]["game"] == "lol",
        "context-mismatch: Blitz tier list"
    );
    let rows = raw["data"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("schema: Blitz roster"))?;
    let patch = rows
        .first()
        .and_then(|row| row["patch"].as_str())
        .filter(|patch| patch_number(patch).is_some())
        .ok_or_else(|| anyhow::anyhow!("schema: Blitz patch"))?;
    let mut entries = Vec::new();
    for row in rows {
        anyhow::ensure!(row["patch"] == patch, "context-mismatch: Blitz patch");
        let Some(id) = row["champion_id"]
            .as_i64()
            .or_else(|| row["champion_id"].as_str().and_then(|id| id.parse().ok()))
            .filter(|id| *id > 0)
        else {
            continue;
        };
        let stats = &row["stats"];
        let entry = if matches!(queue, "ARENA" | "MAYHEM") {
            let Some(letter) = tier_letter(stats) else {
                continue;
            };
            if queue == "MAYHEM" {
                // The current champion roster usually has tiers only. Preserve
                // optional provider metrics when a response includes them; never
                // turn missing statistics into zeroes.
                let mut entry = json!({"championId":id, "tier":letter});
                add_optional_mayhem_stats(&mut entry, row, stats);
                entry
            } else {
                json!({"championId":id, "tier":letter,
                    "avgPlacement":stats["avg_placement"].as_f64().filter(|v| *v >= 1.0),
                    "firstPlaceRate":fraction(&stats["top_1_percent"]),
                    "top4Rate":fraction(&stats["top_4_percent"]),
                    "pickRate":fraction(&stats["pick_rate"]), "banRate":fraction(&stats["ban_rate"]),
                    "appearances":stats["num_duos"].as_u64(), "games":stats["num_games"].as_u64()})
            }
        } else {
            let ranked = queue == "SR";
            anyhow::ensure!(
                row["queue_id"] == (if ranked { 420 } else { 450 })
                    && row["region"] == blitz_region(region)
                    && row["tier"]
                        == (if ranked {
                            blitz_rank_bucket(tier)?
                        } else {
                            "ALL"
                        }),
                "context-mismatch: Blitz population"
            );
            let position = match row["individual_position"].as_str() {
                Some("ALL") if !ranked => None,
                Some(pos) if ranked && pos != "ALL" => tier_role(Some(pos))?,
                _ => continue,
            };
            // The all-role view compares established lanes, not every observed
            // off-role pick. A lane filter explicitly asks for that lane instead.
            if ranked
                && role.is_none()
                && !fraction(&row["role_pct_games"]).is_some_and(|p| p >= 0.1)
            {
                continue;
            }
            if role.is_some() && role != position {
                continue;
            }
            let Some(games) = row["games"].as_u64().filter(|n| *n > 0) else {
                continue;
            };
            let Some(letter) = row["champion_role_tier_filtered"]
                .as_u64()
                .and_then(tier_code)
            else {
                continue;
            };
            let win = fraction(&row["win_rate"]);
            let previous = &row["previous_patch_stats"];
            let change = win
                .zip(fraction(&previous["win_rate"]))
                .filter(|_| {
                    previous["games"].as_u64().is_some_and(|n| n > 0)
                        && previous["patch"]
                            .as_str()
                            .and_then(patch_number)
                            .is_some_and(|p| Some(p) < patch_number(patch))
                })
                .map(|(current, old)| current - old);
            json!({"championId":id, "tier":letter, "position":position, "games":games,
                "winRate":win, "pickRate":fraction(&row["pick_rate"]),
                "banRate":fraction(&row["champion_ban_rate"]), "laneWinRate":fraction(&row["lane_win_rate"]),
                "winRateChange":change})
        };
        entries.push(entry);
    }
    anyhow::ensure!(!entries.is_empty(), "empty: Blitz roster");
    entries.sort_by(|a, b| {
        let grade = |v: &Value| tier_rank(v["tier"].as_str().unwrap_or_default());
        grade(a).cmp(&grade(b)).then_with(|| {
            if queue == "ARENA" {
                let placement = |v: &Value| v["avgPlacement"].as_f64().unwrap_or(f64::INFINITY);
                placement(a).total_cmp(&placement(b))
            } else {
                b["winRate"]
                    .as_f64()
                    .partial_cmp(&a["winRate"].as_f64())
                    .unwrap_or(std::cmp::Ordering::Equal)
            }
        })
    });
    // Blitz supplies grades, not ordinal ranks. Keep the provider order stable
    // when the user searches or sorts the table by another metric.
    for (index, entry) in entries.iter_mut().enumerate() {
        entry["rank"] = json!(index + 1);
    }
    let global = matches!(queue, "MAYHEM" | "ARENA");
    Ok(
        json!({"source":"blitz.gg", "queue":queue, "position":role, "patch":patch,
        "updated":raw["meta"]["generated_at"], "champions":entries,
        "metadata":{"queue_actual":queue, "tier_actual":if queue == "SR" { tier } else { "all" },
            "region_actual":if global { "GLOBAL" } else { region }}}),
    )
}

fn normalized_tier_entry(champion: &Value, stats: &Value, position: Option<&str>) -> Option<Value> {
    let champion_id = champion["id"].as_i64().filter(|id| *id > 0)?;
    let tier = tier_letter(stats)?;
    // A missing counter stays `null`: the Champs sample cutoff keeps rows
    // without a measured sample, but drops rows that really report few games.
    let reported_games = stats["play"].as_i64().map(|play| play.max(0));
    let games = reported_games.unwrap_or(0);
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
        "games": reported_games,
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
            &TierRequest {
                queue: "SR",
                role: Some("ADC"),
                tier: "emerald",
                region: "EUW",
                current: None,
            },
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
    fn blitz_ranked_keeps_role_samples_separate_and_excludes_incidental_lanes() {
        let row = |position: &str, games: u64, share: f64, tier: u64| {
            json!({"champion_id":22,"patch":"16.24","queue_id":420,"region":"EUW",
                "tier":"DIAMOND+","individual_position":position,"role_pct_games":share,
                "games":games,"champion_role_tier_filtered":tier})
        };
        let raw = json!({"meta":{"game":"lol","query":"champion_postmatch_stats"},
            "data":[row("ALL",5731,1.0,3),row("JUNGLE",3,0.00052,5),
                    row("UTILITY",531,0.09265,5),row("BOTTOM",5093,0.88868,2)]});
        let list = |role| normalize_blitz_tier_list(&raw, "SR", role, "diamond", "EUW").unwrap();
        let all = list(None);
        assert_eq!(all["champions"].as_array().unwrap().len(), 1);
        assert_eq!(all["champions"][0]["position"], "ADC");
        assert_eq!(all["champions"][0]["games"], 5093);
        assert_eq!(all["champions"][0]["rank"], 1);
        assert_eq!(list(Some("SUPPORT"))["champions"][0]["games"], 531);
    }

    #[ignore = "uses the live Blitz statistics endpoints"]
    #[tokio::test]
    async fn live_blitz_tier_samples() {
        for (queue, tier, region) in [
            ("SR", "diamond", "EUW"),
            ("SR", "emerald", "GLOBAL"),
            ("ARAM", "all", "GLOBAL"),
            ("ARENA", "all", "GLOBAL"),
            ("MAYHEM", "all", "GLOBAL"),
        ] {
            let url = blitz_tier_url(queue, tier, region).unwrap();
            let raw = get_json(&url).await.unwrap();
            let list = normalize_blitz_tier_list(&raw, queue, None, tier, region).unwrap();
            let rows = list["champions"].as_array().unwrap();
            let ashe = rows
                .iter()
                .find(|r| r["championId"] == 22 && (queue != "SR" || r["position"] == "ADC"))
                .unwrap();
            assert_eq!(rows[0]["rank"], 1);
            let sample = raw["data"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| {
                    (r["champion_id"] == 22 || r["champion_id"] == "22")
                        && (queue != "SR" || r["individual_position"] == "BOTTOM")
                })
                .unwrap();
            if queue == "ARENA" {
                assert_eq!(ashe["appearances"], sample["stats"]["num_duos"]);
            } else if queue != "MAYHEM" {
                assert_eq!(ashe["games"], sample["games"]);
                assert_eq!(ashe["winRate"], sample["win_rate"]);
            }
            println!(
                "{queue} {tier} {region} {} rows; first {}; Ashe {ashe}",
                rows.len(),
                rows[0]
            );
            if queue == "SR" {
                use companion_core::champs_model::{qualify_tier_rows, tier_table};
                let payload: companion_ipc::TierListPayload = serde_json::from_value(list).unwrap();
                let mut roster = payload.to_rows();
                qualify_tier_rows(&mut roster);
                let table = tier_table(
                    &roster,
                    "Ashe",
                    &|id| (id == 22).then(|| "Ashe".into()),
                    false,
                );
                let adc = table.rows.iter().find(|row| row.position == "ADC").unwrap();
                assert_eq!(adc.games.replace(',', ""), sample["games"].to_string());
                let rank = adc.rank.parse::<usize>().unwrap();
                assert_eq!(roster[rank - 1].champion_id, 22);
                assert_eq!(roster[rank - 1].position.as_deref(), Some("ADC"));
                println!(
                    "Champs: #{} Ashe ADC · {} matches · {} WR",
                    adc.rank, adc.games, adc.win_rate
                );
            }
        }
    }

    #[test]
    fn blitz_mayhem_tier_list_preserves_provider_statistics_when_present() {
        let raw = json!({"data":[{"champion_id":"103","patch":"16.24","stats":{"tier":1,"win_rate":0.531,"pick_rate":0.021,"champion_ban_rate":0.004,"games":12345}}],"meta":{"game":"lol","query":"aram_mayhem_champions"}});
        let out = normalize_blitz_tier_list(&raw, "MAYHEM", None, "all", "GLOBAL").unwrap();
        let row = &out["champions"][0];
        assert_eq!(row["championId"], 103);
        assert_eq!(row["tier"], "S");
        assert_eq!(row["winRate"], 0.531);
        assert_eq!(row["pickRate"], 0.021);
        assert_eq!(row["banRate"], 0.004);
        assert_eq!(row["games"], 12345);
    }

    #[test]
    fn blitz_mayhem_tier_list_does_not_synthesize_missing_statistics() {
        let raw = json!({"data":[{"champion_id":"103","patch":"16.24","stats":{"tier":1}}],"meta":{"game":"lol","query":"aram_mayhem_champions"}});
        let out = normalize_blitz_tier_list(&raw, "MAYHEM", None, "all", "GLOBAL").unwrap();
        let row = &out["champions"][0];
        assert_eq!(row["tier"], "S");
        assert!(row.get("winRate").is_none());
        assert!(row.get("pickRate").is_none());
        assert!(row.get("banRate").is_none());
        assert!(row.get("games").is_none());
    }

    #[test]
    fn mayhem_patch_is_stale_when_current_patch_moves_forward() {
        let value = json!({"patch":"16.23", "fetchedAt": now_secs(), "stale":false});
        assert!(patch_is_stale(&value, Some((16, 24))));
        assert!(!patch_is_stale(&value, Some((16, 23))));
        assert!(!patch_is_stale(&value, None));
    }

    #[test]
    fn blitz_arena_exposes_placement_and_appearance_metrics() {
        let raw = json!({"data":[{"champion_id":"102","patch":"16.24","stats":{"tier":1,"avg_placement":3.22,"top_1_percent":0.23,"top_4_percent":0.716,"pick_rate":0.0074,"ban_rate":0.078,"num_duos":20666,"num_games":19270}}], "meta":{"game":"lol","query":"arena_champions"}});
        let out = normalize_blitz_tier_list(&raw, "ARENA", None, "all", "GLOBAL").unwrap();
        let row = &out["champions"][0];
        assert_eq!(row["avgPlacement"], 3.22);
        assert_eq!(row["firstPlaceRate"], 0.23);
        assert_eq!(row["top4Rate"], 0.716);
        assert_eq!(row["appearances"], 20666);
        assert_eq!(row["games"], 19270);
        assert!(row.get("winRate").is_none());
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

    /// A row without the provider's sample counter has no measured sample:
    /// it stays in the Champs list, while a row that reports few games does
    /// not.
    #[test]
    fn a_row_without_a_sample_counter_survives_the_champs_cutoff() {
        use companion_core::champs_model::qualify_tier_rows;
        let champion = |id: i64, rank: i64, play: Option<i64>| {
            let mut stats = json!({
                "win_rate": 0.53, "pick_rate": 0.12, "tier_data": { "tier": 1, "rank": rank }
            });
            if let Some(play) = play {
                stats["play"] = json!(play);
            }
            json!({ "id": id, "average_stats": stats })
        };
        let raw = json!({
            "data": [champion(22, 1, None), champion(51, 2, Some(40)), champion(81, 3, Some(800))],
            "meta": { "version": "16.24" }
        });
        let out = normalize_tier_list(&raw, "ARAM", None).expect("tier list");
        assert!(out["champions"][0]["games"].is_null());
        let payload: companion_ipc::TierListPayload = serde_json::from_value(out).unwrap();
        let mut roster = payload.to_rows();
        assert_eq!(roster[0].games, None);
        qualify_tier_rows(&mut roster);
        assert_eq!(
            roster
                .iter()
                .map(|row| (row.champion_id, row.rank))
                .collect::<Vec<_>>(),
            [(22, Some(1)), (81, Some(2))]
        );
    }

    #[test]
    fn tier_list_queue_and_role_inputs_are_whitelisted() {
        assert_eq!(tier_queue("ranked").unwrap(), "SR");
        assert_eq!(tier_queue("aram").unwrap(), "ARAM");
        assert_eq!(tier_queue("aram-mayhem").unwrap(), "MAYHEM");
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
