//! op.gg adapter: ranked and mode builds, the Mayhem page, synergies and matchups.

use super::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) const OPGG_POSITIONS: [&str; 5] = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];

pub(super) async fn opgg_fetch(
    slug: &str,
    pos: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let mut last = anyhow::anyhow!("kein Slug-Kandidat");
    for cand in slug_candidates(slug) {
        match get_json(&format!(
            "https://lol-api-champion.op.gg/api/{region}/champions/ranked/{cand}/{pos}?tier={tier}"
        ))
        .await
        {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// The ranked response of one lane and that lane. AUTO queries once with any
/// lane, reads the most played lane from the response (summary.positions is
/// champion-wide), then queries again if needed. `tier` is op.gg's own bucket.
async fn opgg_lane(
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<(String, Value)> {
    let mut pos = if position == "AUTO" { "MID" } else { position }.to_string();
    let mut v = opgg_fetch(slug, &pos, tier, region).await?;
    if position == "AUTO" {
        let best = v["data"]["summary"]["positions"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|p| p["name"].as_str())
            .map(String::from);
        if let Some(best) = best {
            if best != pos {
                pos = best;
                v = opgg_fetch(slug, &pos, tier, region).await?;
            }
        }
    }
    Ok((pos, v))
}

pub(super) async fn opgg(
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let (pos, v) = opgg_lane(slug, position, opgg_tier(tier), region).await?;
    Ok(opgg_normalize(&v, &pos))
}

/// Builds the op.gg ARAM and Arena mode endpoints in one place. Mayhem has
/// no classic API endpoint; it is read from the public page instead.
pub(super) fn opgg_mode_url(position: &str, cand: &str, tier: &str, region: &str) -> String {
    match position {
        "ARENA" => format!("https://lol-api-champion.op.gg/api/{region}/champions/arena/{cand}"),
        _ => format!(
            "https://lol-api-champion.op.gg/api/{region}/champions/aram/{cand}/none?tier={tier}"
        ),
    }
}

/// ARAM, Arena and Mayhem via the op.gg champion API (mode in the path, not a lane).
pub(super) async fn opgg_aram(
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let tier = opgg_tier(tier);
    let mut last = anyhow::anyhow!("kein Slug-Kandidat");
    for cand in slug_candidates(slug) {
        let region_attempts = if position == "ARENA" && region != "GLOBAL" {
            2
        } else {
            1
        };
        for request_region in [region, "GLOBAL"].into_iter().take(region_attempts) {
            let url = opgg_mode_url(position, &cand, tier, request_region);
            match get_json(&url).await {
                Ok(v) => {
                    let mut value = opgg_normalize(&v, position);
                    value["metadata"] = json!({"region_actual":request_region,
                        "tier_actual":if position == "ARENA" { "all" } else { tier.strip_suffix("_plus").unwrap_or(tier) },
                        "queue_actual":position, "endpoint":url});
                    return Ok(value);
                }
                Err(e) => last = e,
            }
        }
    }
    Err(last)
}

// The current Mayhem API mode is not published (422); the public website
// publishes recommendation rows in Next Flight. Decode JSON only, never JS.
fn flight_values(html: &str) -> anyhow::Result<BTreeMap<String, Value>> {
    anyhow::ensure!(html.len() <= 8 * 1024 * 1024, "schema: page too large");
    let mut flight = String::new();
    let marker = "self.__next_f.push(";
    for part in html.split(marker).skip(1) {
        let Some(end) = part.find("</script>") else {
            continue;
        };
        let encoded = part[..end]
            .trim()
            .trim_end_matches(';')
            .trim_end_matches(')');
        if let Ok(value) = serde_json::from_str::<Value>(encoded) {
            if let Some(text) = value[1].as_str() {
                flight.push_str(text);
            }
        }
    }
    let mut values = BTreeMap::new();
    for line in flight.lines() {
        if let Some((id, data)) = line.split_once(':') {
            if let Ok(value) = serde_json::from_str::<Value>(data) {
                values.insert(id.to_owned(), value);
            }
        }
    }
    anyhow::ensure!(!values.is_empty(), "schema: missing public Flight data");
    Ok(values)
}

fn walk_flight(
    value: &Value,
    values: &BTreeMap<String, Value>,
    depth: usize,
    budget: &mut usize,
    visit: &mut impl FnMut(&Value),
) {
    if depth > 48 || *budget == 0 {
        return;
    }
    *budget -= 1;
    visit(value);
    match value {
        Value::Array(rows) => {
            for row in rows {
                walk_flight(row, values, depth + 1, budget, visit);
            }
        }
        Value::Object(object) => {
            for child in object.values() {
                walk_flight(child, values, depth + 1, budget, visit);
            }
        }
        Value::String(reference) => {
            let id = reference
                .strip_prefix("$L")
                .or_else(|| reference.strip_prefix('$'));
            if let Some(target) = id.and_then(|id| values.get(id)) {
                walk_flight(target, values, depth + 1, budget, visit);
            }
        }
        _ => {}
    }
}

fn parse_opgg_mayhem_page(html: &str, slug: &str) -> anyhow::Result<Value> {
    let values = flight_values(html)?;
    let mut patch = None;
    let mut region = None;
    let mut champion_id = None;
    let mut champion_key = false;
    let mut source_mode = None;
    let mut rows: BTreeMap<String, Value> = BTreeMap::new();
    let mut budget = 200_000;
    // The first pass collects page identity and inline rows only; it does not
    // follow $L references. The per-row walks below resolve them against the
    // full values map.
    let inline_values = BTreeMap::new();
    for value in values.values() {
        walk_flight(value, &inline_values, 0, &mut budget, &mut |value| {
            if value["main"] == "modes" && value["sub"] == "aram_mayhem" {
                patch = value["params"]["game_patch_version"]
                    .as_str()
                    .map(str::to_owned);
                region = value["params"]["game_region"]
                    .as_str()
                    .map(str::to_ascii_uppercase);
            }
            if value["championKey"] == slug {
                champion_key = true;
            }
            if value["championName"] == slug {
                source_mode = value["type"].as_str().map(str::to_owned);
            }
            if value["key"] == slug {
                champion_id = value["champion_id"]
                    .as_i64()
                    .or_else(|| value["id"].as_i64());
            }
            if let Some(array) = value.as_array() {
                if let Some(key) = array.get(2).and_then(Value::as_str) {
                    if ["core_items_", "starter_items_", "boots_"]
                        .iter()
                        .any(|prefix| key.starts_with(prefix))
                    {
                        rows.entry(key.to_owned()).or_insert_with(|| value.clone());
                    }
                }
            }
        });
    }
    anyhow::ensure!(budget > 0, "schema: Flight traversal limit");
    anyhow::ensure!(
        champion_key && champion_id.is_some() && patch.is_some(),
        "context-mismatch: Mayhem page identity"
    );
    anyhow::ensure!(
        source_mode.as_deref() == Some("aram_mayhem"),
        "source-context-unverified: Mayhem page uses a different statistical source mode"
    );
    let mut out = json!({"provider":"op.gg", "championId":champion_id, "patch":patch,
        "position":"MAYHEM", "positions":["MAYHEM"], "core":[], "starter":[], "boots":[],
        "runePages":[], "spells":[], "skills":null, "late":[], "itemPopularity":[],
        "metadata":{"modeVariant":null, "queue_actual":"MAYHEM", "region_actual":region,
            "tier_actual":"all", "population":"provider-recommendation", "statisticsScope":"recommendation",
            "access":"public_html", "sourceMode":source_mode, "queueId":null}});
    for (key, row) in rows {
        let mut ids = Vec::new();
        let mut budget = 20_000;
        walk_flight(&row, &values, 0, &mut budget, &mut |value| {
            if value["metaType"] == "item" {
                if let Some(id) = value["metaId"].as_i64().filter(|id| *id > 0) {
                    ids.push(id);
                }
            }
        });
        anyhow::ensure!(budget > 0, "schema: Flight row traversal limit");
        let section = if key.starts_with("core_items_") {
            "core"
        } else if key.starts_with("starter_items_") {
            "starter"
        } else {
            "boots"
        };
        if !ids.is_empty() {
            let rows = out[section].as_array_mut().expect("initialized section");
            let mut identity = ids.clone();
            identity.sort_unstable();
            if !rows.iter().any(|row| sorted_ids(&row["ids"]) == identity) {
                rows.push(json!({"ids":ids, "pickRate":null, "winRate":null, "games":null}));
            }
        }
    }
    sanitize_rec(&mut out)?;
    Ok(out)
}

pub(super) async fn opgg_mayhem_page(
    slug: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let slug = trends_slug(slug)?;
    let url = format!(
        "https://op.gg/lol/modes/aram-mayhem/{slug}/build?region={}&tier={}",
        region.to_ascii_lowercase(),
        opgg_tier(tier)
    );
    let html = get_text(&url).await?;
    let mut value = parse_opgg_mayhem_page(&html, &slug)?;
    value["metadata"]["endpoint"] = json!(url);
    Ok(value)
}

/// Merges item orders into builds, then prefers the most distinct alternatives.
/// A later relaxed pass still returns up to four useful variants when Mayhem
/// data is thin.
fn distinct_item_builds(arr: &Value, limit: usize) -> Vec<Value> {
    let Some(entries) = arr.as_array() else {
        return Vec::new();
    };

    let mut grouped: BTreeMap<Vec<i64>, Value> = BTreeMap::new();
    for entry in entries {
        let ids = ids_vec(&entry["ids"]);
        if ids.is_empty() {
            continue;
        }
        let mut canonical = sorted_ids(&entry["ids"]);
        canonical.dedup();
        if canonical.len() != ids.len() {
            continue;
        }
        // Buy orders can share the same matches. Never sum them: each item set
        // keeps only its largest single row.
        let games = entry["play"].as_u64();
        let replace = grouped
            .get(&canonical)
            .is_none_or(|old| games > old["games"].as_u64());
        if replace {
            let win_rate = entry["win"]
                .as_f64()
                .zip(games)
                .filter(|(wins, games)| *games > 0 && *wins >= 0.0 && *wins <= *games as f64)
                .map(|(wins, games)| wins / games as f64);
            grouped.insert(
                canonical,
                json!({"ids":ids, "games":games,
                "pickRate":entry["pick_rate"], "winRate":win_rate}),
            );
        }
    }
    let mut candidates: Vec<Value> = grouped.into_values().collect();
    candidates.sort_by(|a, b| {
        b["games"]
            .as_u64()
            .cmp(&a["games"].as_u64())
            .then_with(|| a["ids"].to_string().cmp(&b["ids"].to_string()))
    });

    // Weigh popularity against distinctness. A build that differs clearly from
    // the ones already chosen beats a more popular near-twin, but never a
    // multiple of its games.
    let mut selected: Vec<Value> = Vec::new();
    while selected.len() < limit {
        let mut best: Option<(f64, i64, Value)> = None;
        for candidate in &candidates {
            let candidate_ids = ids_vec(&candidate["ids"]);
            let overlap = selected
                .iter()
                .map(|chosen| {
                    let chosen_ids = ids_vec(&chosen["ids"]);
                    let shared = candidate_ids
                        .iter()
                        .filter(|id| chosen_ids.contains(id))
                        .count();
                    let min_len = candidate_ids.len().min(chosen_ids.len()).max(1);
                    shared as f64 / min_len as f64
                })
                .fold(0.0_f64, f64::max);
            // A subset or superset of a chosen build is the same item set.
            if overlap >= 1.0 {
                continue;
            }
            let games = candidate["games"].as_i64().unwrap_or(0);
            let score = games as f64 * (1.0 - overlap);
            let better = match &best {
                None => true,
                Some((best_score, best_games, _)) => {
                    score > *best_score + 1e-9
                        || ((score - *best_score).abs() <= 1e-9 && games > *best_games)
                }
            };
            if better {
                best = Some((score, games, candidate.clone()));
            }
        }
        match best {
            Some((_, _, candidate)) => selected.push(candidate),
            None => break,
        }
    }
    selected.sort_by(|left, right| {
        right["games"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&left["games"].as_i64().unwrap_or(0))
    });
    selected
}

/// Own win rate of a provider row; a missing play count reads as one game.
fn win_rate_of(win: &Value, play: &Value) -> f64 {
    rate_value(win) / rate_value(play).max(1.0)
}

/// Normalizes an op.gg response (`data` + `meta`) into the shared schema.
/// Used by ranked (opgg) and by ARAM/Arena/Mayhem (opgg_aram).
pub(super) fn opgg_normalize(v: &Value, position: &str) -> Value {
    let d = &v["data"];
    let is_mode = position == "ARAM" || position == "ARENA" || position == "MAYHEM";
    let positions: Vec<String> = if is_mode {
        vec![position.to_string()]
    } else {
        let p: Vec<String> = d["summary"]["positions"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x["name"].as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if p.is_empty() {
            OPGG_POSITIONS.iter().map(|s| s.to_string()).collect()
        } else {
            p
        }
    };

    // Rune pages: top two by games, each using the most popular concrete build
    let rune_pages: Vec<Value> = d["rune_pages"]
        .as_array()
        .map(|a| {
            a.iter()
                .take(2)
                .filter_map(|p| {
                    let b = p["builds"].as_array()?.first()?;
                    Some(json!({
                        "runes": ids_vec(&b["primary_rune_ids"]),
                        "secondary": ids_vec(&b["secondary_rune_ids"]),
                        "shards": ids_vec(&b["stat_mod_ids"]),
                        "pickRate": rate_value(&p["pick_rate"]),
                        "winRate": win_rate_of(&p["win"], &p["play"]),
                        "games": p["play"].as_i64().unwrap_or(0),
                    }))
                })
                .collect()
        })
        .unwrap_or_default();

    let top_rates = |arr: &Value, n: usize| -> Vec<Value> {
        arr.as_array()
            .map(|a| {
                a.iter()
                    .take(n)
                    .map(|x| {
                        json!({
                            "ids": ids_vec(&x["ids"]),
                            "pickRate": rate_value(&x["pick_rate"]),
                            "winRate": win_rate_of(&x["win"], &x["play"]),
                            "games": x["play"].as_i64().unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    // Skill priority and most popular concrete order (fallback: mastery build)
    let skills = {
        let m = d["skill_masteries"].as_array().and_then(|a| a.first());
        let order_from = |v: &Value| -> Vec<String> {
            v.as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut order = order_from(
            &d["skills"]
                .as_array()
                .and_then(|a| a.first())
                .map(|s| s["order"].clone())
                .unwrap_or(Value::Null),
        );
        if order.is_empty() {
            if let Some(m) = m {
                order = order_from(
                    &m["builds"]
                        .as_array()
                        .and_then(|a| a.first())
                        .map(|b| b["order"].clone())
                        .unwrap_or(Value::Null),
                );
            }
        }
        m.map(|m| {
            json!({
                "priority": m["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>()).unwrap_or_default(),
                "order": order,
                "pickRate": rate_value(&m["pick_rate"]),
                "winRate": win_rate_of(&m["win"], &m["play"]),
            })
        })
        .unwrap_or(Value::Null)
    };

    // Late items: single options, deduplicated
    let mut late: Vec<i64> = Vec::new();
    if let Some(arr) = d["last_items"].as_array() {
        for x in arr.iter().take(8) {
            append_unique_ids(&mut late, ids_vec(&x["ids"]));
        }
    }

    let item_popularity: Vec<Value> = d["last_items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let ids = row["ids"].as_array().filter(|ids| ids.len() == 1)?;
            let id = ids[0].as_i64().filter(|id| *id > 0)?;
            let rate = row["pick_rate"]
                .as_f64()
                .filter(|rate| rate.is_finite() && *rate >= 0.0)?;
            Some(json!({"id":id,"pickRate":rate,"games":row["play"].as_u64(),
                "metric":"last-item-pick-rate","source":"op.gg:last_items"}))
        })
        .collect();
    let mut out = json!({
        "provider": "op.gg",
        "championId": d["summary"]["id"],
        "patch": v["meta"]["version"].as_str().filter(|patch| !patch.is_empty()),
        "position": position,
        "positions": positions,
        "runePages": rune_pages,
        "spells": top_rates(&d["summoner_spells"], 2),
        "skills": skills,
        "starter": top_rates(&d["starter_items"], 2),
        "boots": top_rates(&d["boots"], 2),
        "core": distinct_item_builds(&d["core_items"], 4),
        "prism": top_rates(&d["prism_items"], 3),
        "late": late,
        "itemPopularity": item_popularity,
        "trends": opgg_api_trends(v, position),
    });
    strip_restricted_outcomes(&mut out, position);
    out
}

pub(super) async fn opgg_synergies(
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let tier = opgg_tier(tier);
    // Synergies need a concrete lane. AUTO resolves it from the lane's ranked
    // response, which then also carries the matchups. A named lane is queried
    // only once the synergy page exists, so a page that is missing or cooled
    // down costs the UI path one request, not two.
    let (pos, resolved_main) = if position == "AUTO" {
        let (pos, main) = opgg_lane(slug, position, tier, region).await?;
        (pos, Some(main))
    } else {
        (position.to_string(), None)
    };
    let v = {
        let mut res = Err(anyhow::anyhow!("kein Slug-Kandidat"));
        for cand in slug_candidates(slug) {
            res = get_json(&format!(
                "https://lol-api-champion.op.gg/api/{region}/champions/ranked/{cand}/{pos}/synergies?tier={tier}"
            ))
            .await;
            if res.is_ok() {
                break;
            }
        }
        res?
    };
    let synergies: Vec<Value> = v["data"]
        .as_array()
        .map(|a| {
            a.iter()
                // Keep the minimum games low. A high threshold would leave
                // unpopular champions with no synergies at all.
                .filter(|s| s["play"].as_i64().unwrap_or(0) >= 50)
                .map(|s| {
                    json!({
                        "championId": s["synergy_champion_id"],
                        "position": s["synergy_position"],
                        "winRate": rate_value(&s["win_rate"]),
                        "games": s["play"],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let synergies = top_by_win_rate(&synergies, true);
    let main = match resolved_main {
        Some(main) => main,
        None => opgg_lane(slug, &pos, tier, region).await?.1,
    };
    Ok(matchup_envelope(
        &pos,
        synergies,
        lane_matchups(&main, &pos),
    ))
}

/// The matchup envelope alone, from the lane's ranked response. The separate
/// duo-synergy page is not asked for: a caller that reads only the matchups
/// would pay one more request for it, and its failure (no duo data for the
/// lane, a cooled-down URL) would throw the matchups away with it.
pub(super) async fn opgg_matchups(
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let (pos, main) = opgg_lane(slug, position, opgg_tier(tier), region).await?;
    Ok(matchup_envelope(
        &pos,
        Vec::new(),
        lane_matchups(&main, &pos),
    ))
}

/// The lane's matchups from its ranked response (`data.counters`): the own win
/// rate against each opponent. Both matchup sides come from this one
/// lane-scoped dataset (highest own win rate is favored, lowest is counter),
/// which keeps the frontend from showing team synergies as opponents.
fn lane_matchups(main: &Value, pos: &str) -> Vec<Value> {
    main["data"]["counters"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    json!({
                        "championId": c["champion_id"],
                        // The endpoint is lane-scoped. Keep the context so both
                        // renderers reject stale or wrong roles.
                        "position": pos,
                        "winRate": win_rate_of(&c["win"], &c["play"]),
                        "games": c["play"],
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Response envelope for the synergy and matchup query. `matchups` is the FULL
/// lane-scoped list, sorted by games descending. `favored` (top 8 by win rate)
/// and `counters` (bottom 8 by win rate) are derived from it. The full list stays
/// in the envelope on purpose: the draft board shows the win rate against the
/// specific lane opponent, which is usually in neither top nor bottom 8. Pure and
/// testable.
pub(super) fn matchup_envelope(
    pos: &str,
    synergies: Vec<Value>,
    mut matchups: Vec<Value>,
) -> Value {
    let favored = top_by_win_rate(&matchups, true);
    let counters = top_by_win_rate(&matchups, false);
    matchups.sort_by(|a, b| rate_value(&b["games"]).total_cmp(&rate_value(&a["games"])));

    json!({
        "source": "op.gg", "position": pos,
        "synergies": synergies, "favored": favored, "counters": counters,
        "matchups": matchups,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const OPGG_FIXTURE: &str = include_str!("../fixtures/opgg.json");
    const OPGG_MAYHEM_FIXTURE: &str = include_str!("../fixtures/opgg_aram_mayhem.json");
    const OPGG_ARAM_FIXTURE: &str = include_str!("../fixtures/opgg_aram.json");
    const OPGG_ARENA_FIXTURE: &str = include_str!("../fixtures/opgg_arena.json");

    #[test]
    fn fixture_opgg_normalize() {
        let v: Value = serde_json::from_str(OPGG_FIXTURE).unwrap();
        let out = opgg_normalize(&v, "ADC");
        assert_rec(&out, "opgg/fixture");
        assert_eq!(out["provider"], "op.gg");
        assert_eq!(out["position"], "ADC");
        assert_eq!(out["patch"], "14.13");
        // op.gg supplies the boots directly.
        assert_eq!(out["boots"][0]["ids"][0], 3006);
    }

    /// Arena responses keep their prismatic items while the rune pages stay
    /// empty, because Arena has no rune pages.
    #[test]
    fn opgg_normalize_arena_maps_prism_and_empty_runes() {
        let fixture = json!({
            "data": {
                "core_items": [{
                    "ids": [3078, 3047],
                    "pick_rate": 0.24,
                    "win": 144,
                    "play": 240
                }],
                "prism_items": [{
                    "ids": [447104],
                    "pick_rate": 0.18,
                    "win": 108,
                    "play": 180
                }],
                "skills": [{ "order": ["Q", "E", "W"] }],
                "skill_masteries": [{
                    "ids": ["Q", "E", "W"],
                    "pick_rate": 0.52,
                    "win": 312,
                    "play": 600,
                    "builds": []
                }]
            },
            "meta": { "version": "16.17" }
        });

        let out = opgg_normalize(&fixture, "ARENA");

        assert_eq!(out["prism"][0]["ids"][0], 447104);
        assert_eq!(out["runePages"], json!([]));
        assert_eq!(out["skills"]["order"], json!(["Q", "E", "W"]));
    }

    /// Without a top-level skills order, the most popular mastery build
    /// supplies it instead of leaving the order empty.
    #[test]
    fn skill_order_falls_back_to_the_mastery_build() {
        let fixture = json!({
            "data": {
                "skill_masteries": [{
                    "ids": ["Q", "E", "W"],
                    "pick_rate": 0.52,
                    "win": 312,
                    "play": 600,
                    "builds": [{ "order": ["Q", "W", "E", "Q"] }]
                }]
            },
            "meta": { "version": "16.17" }
        });

        let out = opgg_normalize(&fixture, "MID");

        assert_eq!(out["skills"]["order"], json!(["Q", "W", "E", "Q"]));
        assert_eq!(out["skills"]["priority"], json!(["Q", "E", "W"]));
    }

    #[test]
    fn distinct_item_builds_keep_observed_samples_instead_of_summing_overlaps() {
        let rows = json!([
            {"ids":[1,2,3],"play":100,"win":60,"pick_rate":0.4},
            {"ids":[3,2,1],"play":90,"win":45,"pick_rate":0.3},
            {"ids":[1,2,3],"play":100,"win":60,"pick_rate":0.4}
        ]);
        let builds = distinct_item_builds(&rows, 4);
        assert_eq!(
            builds,
            vec![json!({"ids":[1,2,3],"games":100,"winRate":0.6,"pickRate":0.4})]
        );
    }

    #[test]
    fn distinct_item_builds_picks_visibly_different_sets() {
        let fixture: Value = serde_json::from_str(OPGG_MAYHEM_FIXTURE).unwrap();
        let builds = distinct_item_builds(&fixture["data"]["core_items"], 4);

        for (index, build) in builds.iter().enumerate() {
            let ids = ids_vec(&build["ids"]);
            for earlier in &builds[..index] {
                let earlier_ids = ids_vec(&earlier["ids"]);
                let shared = ids.iter().filter(|id| earlier_ids.contains(id)).count();
                assert!(
                    shared < ids.len().min(earlier_ids.len()),
                    "{ids:?} duplicates {earlier_ids:?}"
                );
            }
        }
    }

    #[test]
    fn distinct_item_builds_fills_limit_when_data_is_thin() {
        let thin = json!([
            { "ids": [1, 2], "play": 12, "win": 7, "pick_rate": 0.12 },
            { "ids": [1, 3], "play": 10, "win": 5, "pick_rate": 0.10 },
            { "ids": [1, 4], "play": 8, "win": 4, "pick_rate": 0.08 }
        ]);

        assert_eq!(distinct_item_builds(&thin, 4).len(), 3);
    }

    /// Variants stay as observed single rows, never summed samples.
    #[test]
    fn deduplicated_variants_retain_one_actual_source_row() {
        for fixture in [OPGG_ARAM_FIXTURE, OPGG_ARENA_FIXTURE, OPGG_MAYHEM_FIXTURE] {
            let raw: Value = serde_json::from_str(fixture).unwrap();
            for build in distinct_item_builds(&raw["data"]["core_items"], 4) {
                assert!(raw["data"]["core_items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["ids"] == build["ids"]
                        && row["play"] == build["games"]
                        && row["pick_rate"] == build["pickRate"]));
            }
        }
    }

    /// The overlap gate (`overlap >= 1.0`) is the only place that drops
    /// permutations and subsets or supersets of an already chosen build. Without
    /// it, selection fills the limit with the same item build, which is the
    /// reported bug. The fixtures do not catch this, because a disjoint candidate
    /// with a positive score always remains there.
    #[test]
    fn distinct_item_builds_never_repeats_the_same_item_picture() {
        let overlapping = json!([
            { "ids": [1, 2, 3], "play": 100, "win": 60, "pick_rate": 0.50 },
            // A pure reordering of the first row's items merges into that row.
            { "ids": [3, 2, 1], "play": 90, "win": 40, "pick_rate": 0.45 },
            // A subset and a superset of the same item build are both rejected.
            { "ids": [1, 2], "play": 80, "win": 30, "pick_rate": 0.40 },
            { "ids": [1, 2, 3, 4], "play": 70, "win": 35, "pick_rate": 0.35 },
            { "ids": [5, 6, 7], "play": 10, "win": 6, "pick_rate": 0.05 }
        ]);

        let builds = distinct_item_builds(&overlapping, 4);

        // The limit is 4 but only two distinct item builds exist. Show two builds
        // rather than padding the list with duplicates.
        assert_eq!(builds.len(), 2, "kein Auffüllen mit Dubletten: {builds:?}");
        assert_eq!(builds[0]["games"], 100);
        assert_eq!(builds[0]["pickRate"], 0.50);
        assert_eq!(ids_vec(&builds[1]["ids"]), vec![5, 6, 7]);
    }

    #[test]
    fn opgg_normalize_aram_and_arena_keep_mode_position() {
        let aram: Value = serde_json::from_str(OPGG_ARAM_FIXTURE).unwrap();
        let arena: Value = serde_json::from_str(OPGG_ARENA_FIXTURE).unwrap();

        let aram_out = opgg_normalize(&aram, "ARAM");
        assert_eq!(aram_out["position"], "ARAM");
        assert_eq!(aram_out["positions"], json!(["ARAM"]));
        assert_eq!(aram_out["core"].as_array().map(Vec::len), Some(4));

        let arena_out = opgg_normalize(&arena, "ARENA");
        assert_eq!(arena_out["position"], "ARENA");
        assert_eq!(arena_out["positions"], json!(["ARENA"]));
        assert_eq!(arena_out["core"].as_array().map(Vec::len), Some(4));
        // Prismatic stays a flat item list on purpose, with no item orders.
        assert_eq!(arena_out["prism"][0]["ids"][0], 447103);
    }

    #[test]
    fn opgg_normalize_mayhem_keeps_four_distinct_builds() {
        let fixture: Value = serde_json::from_str(OPGG_MAYHEM_FIXTURE).unwrap();
        let out = opgg_normalize(&fixture, "MAYHEM");

        assert_eq!(out["position"], "MAYHEM");
        assert_eq!(out["positions"], json!(["MAYHEM"]));
        assert_eq!(out["core"].as_array().map(Vec::len), Some(4));
        assert_eq!(out["core"][0]["ids"], json!([773074, 773153, 773065]));
    }

    #[tokio::test]
    #[ignore = "live public mode source; run explicitly when the provider contract changes"]
    async fn live_opgg_mayhem_endpoint_contract() {
        // The route alone does not prove the mode: the page declares type:aram.
        // Do not expect builds from the empty legacy classic API.
        let error = opgg_mayhem_page("diana", "all", "GLOBAL")
            .await
            .expect_err("ordinary ARAM recommendations must fail Mayhem admission");
        assert_eq!(failure_reason(&error), "source-context-unverified");
    }

    #[tokio::test]
    #[ignore = "live op.gg endpoint; run explicitly when the provider contract changes"]
    async fn live_opgg_aram_and_arena_core_is_distinct() {
        for mode in ["ARAM", "ARENA"] {
            let out = opgg_aram("olaf", mode, "emerald", "GLOBAL")
                .await
                .unwrap_or_else(|error| panic!("{mode} liefert Olaf-Daten: {error}"));
            let core = out["core"].as_array().expect("core fehlt");
            assert!(core.len() >= 2, "{mode}: nur {} Build(s)", core.len());
            for (index, build) in core.iter().enumerate() {
                for earlier in &core[..index] {
                    assert_ne!(
                        ids_vec(&build["ids"]),
                        ids_vec(&earlier["ids"]),
                        "{mode}: doppeltes Itembild"
                    );
                }
            }
        }
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_opgg() {
        let v = opgg("jinx", "AUTO", "emerald", "GLOBAL")
            .await
            .expect("op.gg Abruf");
        assert_rec(&v, "opgg");
        assert_eq!(v["position"], "ADC");
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_opgg_modes() {
        for (position, label) in [("ARAM", "ARAM"), ("ARENA", "Arena")] {
            let v = opgg_aram("caitlyn", position, "emerald_plus", "GLOBAL")
                .await
                .unwrap_or_else(|err| panic!("op.gg {label}: {err}"));
            assert!(
                v["core"].as_array().is_some_and(|items| !items.is_empty()),
                "{label}: Core-Items leer"
            );
            assert!(!v["skills"].is_null(), "{label}: Skills fehlen");
        }
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_opgg_skill_order_fallback() {
        // op.gg has no top-level "skills" field, so Anivia's skill order must not come back empty.
        let v = opgg("anivia", "MID", "emerald", "GLOBAL")
            .await
            .expect("op.gg Anivia");
        assert!(
            !v["skills"]["order"].as_array().unwrap().is_empty(),
            "Skill-Order leer trotz Fallback"
        );
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_slug_fallback_wukong() {
        // The Data Dragon ID "MonkeyKing" must fall back to "wukong" at the op.gg slug provider.
        let v = opgg("MonkeyKing", "AUTO", "emerald", "GLOBAL")
            .await
            .expect("op.gg Wukong");
        assert_rec(&v, "opgg/wukong");
    }

    /// The advisor's envelope comes from the lane's ranked response alone: each
    /// opponent of `data.counters` keeps the lane and the own win rate against
    /// it, and the advisor reads its meta win rate from that without any
    /// duo-synergy data.
    #[test]
    fn lane_matchups_give_the_advisor_its_meta_win_rate_without_synergies() {
        let main = json!({"data":{"counters":[
            {"champion_id": 7, "win": 52, "play": 100},
            {"champion_id": 1, "win": 30, "play": 75}
        ]}});
        let envelope = matchup_envelope("MID", Vec::new(), lane_matchups(&main, "MID"));
        assert_eq!(envelope["synergies"], json!([]));
        assert_eq!(
            envelope["matchups"],
            json!([
                {"championId": 7, "position": "MID", "winRate": 0.52, "games": 100},
                {"championId": 1, "position": "MID", "winRate": 0.4, "games": 75}
            ])
        );
        let rate = crate::pick_advisor::meta_winrate_vs(&envelope, &[1, 7]).unwrap();
        assert!((rate - 0.46).abs() < 1e-9);
    }

    #[test]
    fn matchup_envelope_sorts_with_missing_win_rates_without_panicking() {
        // A missing win rate reads as 0.0 through `f`, and `total_cmp` also
        // orders a genuine NaN instead of aborting the sort on it.
        let rows = vec![
            json!({"championId": 1, "winRate": 0.5, "games": 10}),
            json!({"championId": 2, "winRate": null, "games": 20}),
            json!({"championId": 3, "winRate": 0.7, "games": 30}),
        ];
        let out = matchup_envelope("MID", rows.clone(), rows);
        assert_eq!(out["favored"].as_array().unwrap().len(), 3);
        assert_eq!(out["matchups"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn matchup_envelope_keeps_full_lane_list_beyond_top_and_bottom_eight() {
        // 20 lane matchups with strictly rising win rates: favored takes the 8
        // highest, counters the 8 lowest. The four middle entries (IDs 9..=12) are
        // in neither list and only reachable through `matchups`. That is the usual
        // lane opponent on the draft board.
        let all: Vec<Value> = (1..=20)
            .map(|i| {
                json!({
                    "championId": i, "position": "MID",
                    "winRate": 0.40 + (i as f64) * 0.01,
                    "games": 100 * (21 - i),
                })
            })
            .collect();
        let out = matchup_envelope("MID", Vec::new(), all);
        let ids = |key: &str| -> Vec<i64> {
            out[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["championId"].as_i64().unwrap())
                .collect()
        };
        assert_eq!(ids("favored"), vec![20, 19, 18, 17, 16, 15, 14, 13]);
        assert_eq!(ids("counters"), vec![1, 2, 3, 4, 5, 6, 7, 8]);
        let full = ids("matchups");
        assert_eq!(full.len(), 20, "volle Lane-Liste bleibt erhalten");
        // Sorted by games, descending: ID 1 has the most games.
        assert_eq!(full[0], 1);
        for mid in 9..=12 {
            assert!(!ids("favored").contains(&mid) && !ids("counters").contains(&mid));
            assert!(full.contains(&mid), "Lane-Gegner {mid} nur ueber matchups");
        }
    }

    #[test]
    fn current_mayhem_page_cannot_relabel_aram_recommendations() {
        let page = include_str!("../fixtures/provider-opgg-diana-mayhem-page.html");
        let error = parse_opgg_mayhem_page(page, "diana").unwrap_err();
        assert_eq!(failure_reason(&error), "source-context-unverified");
        assert!(parse_opgg_mayhem_page(page, "olaf").is_err());
    }

    #[test]
    fn legacy_empty_mayhem_is_not_substituted_with_aram() {
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-opgg-diana-mayhem-classic-empty.json"
        ))
        .unwrap();
        let mut value = opgg_normalize(&raw, "MAYHEM");
        assert!(sanitize_rec(&mut value).is_err());
        assert_eq!(value["patch"], "16.15");
    }
}
