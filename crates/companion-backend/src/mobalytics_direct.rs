//! Keyless Mobalytics adapter over the public widget GraphQL API.
//!
//! Endpoint (the only live host, verified 2026-09-08):
//!   POST https://extwidget.mobalytics.gg/lol-gql
//! The alternative hosts `widget.mobalytics.gg` and `mobalytics.gg/api` are dead
//! (Cloudflare 403 for every header combination). They are deliberately not used
//! as a fallback: a dead host is not a fallback.
//!
//! Auth: none. Headers are only `Content-Type` and `Accept: application/json`.
//! Shared client via `recommendations::http()` (12 s timeout, desktop UA).
//!
//! Contracts verified live. Each line below was checked with a POST against the
//! real endpoint, not carried over from old handoff sections:
//! * `champion(filters:{slug,role,rank,region,gameMode})`. Enums are UNQUOTED in
//!   the query text (`role:MID`, `rank:EmeraldPlus`). `Rolename ∈ TOP,JUNGLE,MID,
//!   ADC,SUPPORT`. `LolChampionRankFilter ∈ All,Iron,Bronze,Silver,Gold,
//!   Platinum,PlatinumPlus,EmeraldPlus,DiamondPlus,MasterPlus,GrandMaster,
//!   Challenger` (no GoldPlus or GrandMasterPlus; both return 422). `Region` accepts
//!   EUW/NA/KR/EUNE/BR/JP/LAN/LAS/OCE/TR/RU/SG/VN (WORLD/GLOBAL → 422).
//! * `build` returns `spells` (2 spell IDs, for example [4,32] in ARAM, null in
//!   ARENA), `skillOrder` (18 × 1..4, 1=Q..4=R), `skillMaxOrder`, and `items`
//!   buckets `Starter/Early/Core/FullBuild/Situational/FirstCore` with native Riot
//!   item IDs. There is no boots bucket, so boots are filtered out of all buckets
//!   through the allowlist `BOOTS_IDS`. It also returns `perks {IDs style subStyle}`
//!   (9 numbers = 4+2+3), `stats {wins matchCount}`, and `patch`. ARENA lags
//!   behind (16.9 vs. 16.17) and is passed through unchanged. ARENA also has
//!   `augmentOptions {augments {id wins pickRate matches}}`.
//! * `stats {tier}` on a champion returns the real tier letter (S/A/B/C/D).
//! * Unknown slug → 200 + `errors[BAD_REQUEST]` + `champion:null` → Err.
//! * `championsList(filters:{rank,region,elo})`: tier per role from
//!   `roleData[].champion.stats.tier`, numbers from `currentStats`
//!   (`winRate/pickRate/banRate/totalMatchCount`), `id` = native Riot ID.
//!   A role filter in the query returns 422, so roles are filtered client-side.
//!   `elo` overrides `rank` (elo:ALL with a rank changes nothing). That is why the
//!   SR tier path uses rank only (exact population, not the LOW/HIGH bucket).
//!   `elo:ARAM` returns bogus data that mirrors the SR numbers. Live check: Ziggs
//!   "ARAM" 51.18 % == SR 51.18 %, while the real ARAM build shows 50.38 %. So ARAM
//!   tier lists stay explicitly unsupported.
//! * `arenaChampionsList {items {id tier stats {winRate pickRate banRate
//!   totalMatches firstPlaceRate avgPlacement}}}`. The field is `items` (not
//!   `champions`). The counter is `totalMatches` (not `totalMatchCount`, which
//!   returns 422). There is no elo filter (422), and Arena has its own rank filter enum.
//! * `gameMode MAYHEM` does not exist (422). Mayhem fails before the request is sent.
//!
//! Error handling: the shared transport retries at most once, and only on
//! transient errors (5xx, timeout, connect). It also honors a Retry-After cooldown
//! and a 12 s timeout. 4xx and 429 are not retried right away. GQL `errors[]` with
//! null data → Err. Nothing is invented.

use anyhow::{anyhow, bail, Context as _};
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::data_dragon::ChampInfo;
use crate::game_context::role as moba_role;
use crate::recommendations::{http, provider_body, provider_request, tier_rank};

const GQL_ENDPOINT: &str = "https://extwidget.mobalytics.gg/lol-gql";

/// Boots item IDs (including tier 1), taken from the current Data Dragon item.json
/// (16.17.1, tags include "Boots"). Excludes the Arena namespace (223xxx) and
/// ordinal or demo items (1111, 550001). Mobalytics has no boots bucket of its own,
/// so boots are detected in Starter, Early, Core, and Situational (for example
/// 1001 "Boots" sits in Early, 3020 in Core).
///
/// This is the single shared boots list: Blitz imports it and filters out the
/// ids it cannot prove as boots from Data Dragon data in this repo (see
/// `recommendations/blitz.rs`). Add new boots here only, not in a provider-local
/// copy, so both providers stay in step.
pub(crate) const BOOTS_IDS: &[i64] = &[
    1001, 2422, 3005, 3006, 3008, 3009, 3010, 3013, 3020, 3047, 3111, 3117, 3158, 3168, 3170, 3171,
    3173, 3174, 3175, 3176,
];

/// Region values the widget endpoint accepts live (WORLD/GLOBAL → 422). GLOBAL is
/// left out of the filter, which means the global aggregate.
const REGIONS: &[&str] = &[
    "EUW", "NA", "KR", "EUNE", "BR", "JP", "LAN", "LAS", "OCE", "TR", "RU", "SG", "VN",
];

/// A rank filter: the `LolChampionRankFilter` value a query sends and the app
/// rank whose population that bucket covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rank {
    filter: &'static str,
    app: &'static str,
}

/// Canonical app rank (gold..challenger; "+" buckets mean that rank and higher,
/// default emerald) → `LolChampionRankFilter`. Mobalytics has exact and "Plus"
/// buckets but no GoldPlus (422). "gold" (really gold+) falls back to the only
/// superset bucket, "All", and is reported as "all". Grandmaster+ maps to the
/// exact "GrandMaster" (terminal bucket). The metadata names the bucket actually
/// queried in the app's own rank names, so the resolver compares it with the
/// requested rank like every other source's. Nothing is silently relabeled as
/// requested.
fn moba_rank(tier: &str) -> Rank {
    let (filter, app) = match tier.trim().to_ascii_lowercase().as_str() {
        "all" | "gold" => ("All", "all"),
        "platinum" => ("PlatinumPlus", "platinum"),
        "diamond" => ("DiamondPlus", "diamond"),
        "master" => ("MasterPlus", "master"),
        "grandmaster" => ("GrandMaster", "grandmaster"),
        "challenger" => ("Challenger", "challenger"),
        _ => ("EmeraldPlus", "emerald"),
    };
    Rank { filter, app }
}

/// Canonical app region → widget `Region` enum. GLOBAL (and anything unknown) is
/// left out of the filter. `region_actual` records that.
fn moba_region(region: &str) -> Option<&'static str> {
    let upper = region.trim().to_ascii_uppercase();
    REGIONS.iter().copied().find(|r| *r == upper)
}

/// Small values are percentages too: 0.5 % must become 0.005, not 0.5.
fn ratio(x: f64) -> f64 {
    x / 100.0
}

/// 1/2/3/4 → Q/W/E/R (same meaning as the established adapters). 0 and unknown
/// values are dropped rather than inventing phantom slots.
fn skill_letter(n: i64) -> Option<&'static str> {
    match n {
        1 => Some("Q"),
        2 => Some("W"),
        3 => Some("E"),
        4 => Some("R"),
        _ => None,
    }
}

/// Skill priority from the 18-entry order: the order in which the letters reach
/// their fifth skill point (established rule of the parsebot normalizer). For the
/// SR fixture this yields [Q,W,E], which matches the bundled skillMaxOrder [1,2,3].
fn skill_priority(order: &[&'static str]) -> Vec<&'static str> {
    let mut counts = HashMap::new();
    let mut maxed = Vec::new();
    for &letter in order {
        if letter == "R" {
            continue;
        }
        let count = counts.entry(letter).or_insert(0);
        *count += 1;
        if *count == 5 {
            maxed.push(letter);
        }
    }
    for &letter in order {
        if letter != "R" && !maxed.contains(&letter) {
            maxed.push(letter);
        }
    }
    maxed.truncate(3);
    maxed
}

/// Validates the slug. Only [A-Za-z0-9] is valid in the widget (slugs such as
/// "ahri" or "morgana"). Anything else is rejected before a request is built.
fn gql_slug(slug: &str) -> anyhow::Result<String> {
    let slug = slug.trim();
    anyhow::ensure!(
        !slug.is_empty() && slug.len() <= 60 && slug.bytes().all(|c| c.is_ascii_alphanumeric()),
        "Mobalytics: ungültiger Champion-Slug"
    );
    Ok(slug.to_ascii_lowercase())
}

/// Item ID list from a GQL field. `null` buckets, non-numbers, and the Arena
/// placeholder ID 0 are dropped.
fn ids_of(v: &Value) -> Vec<i64> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_i64().filter(|id| *id > 0))
                .collect()
        })
        .unwrap_or_default()
}

/// The common transport owns bounded retry and Retry-After cooldown.
async fn post_gql(payload: &str) -> anyhow::Result<Value> {
    let response = provider_request(
        GQL_ENDPOINT,
        http()
            .post(GQL_ENDPOINT)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .json(&json!({"query":payload})),
    )
    .await?;
    let body = provider_body(response).await?;
    serde_json::from_slice(&body).context("Mobalytics: schema: JSON response")
}

/// Checks the GQL envelope. A non-empty `errors[]` is a hard error. The widget
/// answers unknown slugs with 200 + BAD_REQUEST + null data. Returns the `data` object.
fn gql_data(v: &Value) -> anyhow::Result<&Value> {
    if let Some(errors) = v["errors"].as_array() {
        if let Some(first) = errors.first() {
            let message = first["message"]
                .as_str()
                .unwrap_or("unbekannter GQL-Fehler");
            bail!("Mobalytics: {message}");
        }
    }
    anyhow::ensure!(
        v["data"].is_object(),
        "Mobalytics: unerwartetes Antwortformat (data)"
    );
    Ok(&v["data"])
}

/// Context metadata the auto resolver needs for provenance and compatibility
/// decisions: the rank actually queried (not the requested one), the region
/// actually filtered, the mode, and the real population size. None of it is
/// mirrored from the request when the adapter actually queried something else.
/// `rank` is `None` where the query has no rank filter (ARAM, ARENA): that is
/// the whole population. The widget enum stays visible as `providerTier`.
fn context_metadata(
    queue: &str,
    rank: Option<Rank>,
    region_actual: &str,
    population: u64,
) -> Value {
    json!({
        "tier_actual": rank.map_or("all", |rank| rank.app),
        "providerTier": rank.map(|rank| rank.filter),
        "region_actual": region_actual,
        "queue_actual": queue,
        "population": population,
        "populationUnit": "matches",
        "access": "public_widget_gql",
    })
}

/// A rune page from `perks`: 9 numbers = 4 primary + 2 secondary + 3 shards.
/// Invalid perks (ARENA returns `[0]` or style 0) yield no page, not a phantom page.
fn rune_pages(perks: &Value) -> Vec<Value> {
    let ids = ids_of(&perks["IDs"]);
    if ids.len() < 9 {
        return Vec::new();
    }
    vec![json!({
        "runes": ids[0..4].to_vec(),
        "secondary": ids[4..6].to_vec(),
        "shards": ids[6..9].to_vec(),
        "pickRate": Value::Null,
        "winRate": Value::Null,
        "games": 0,
    })]
}

/// Normalizes a build response into the shared rec schema. `position` is the
/// already resolved canonical role (SR), or the mode (ARAM/ARENA). AUTO is
/// resolved beforehand from the tier populations. `rank` is the filter the query
/// sent, `None` for the modes without one. Pure and testable.
fn normalize_build(
    data: &Value,
    position: &str,
    queue: &str,
    rank: Option<Rank>,
    region_actual: &str,
) -> anyhow::Result<Value> {
    let build = &data["build"];
    if !build.is_object() {
        return Err(anyhow!("keine Build-Daten für diese Rolle/Modus"));
    }

    // Runes 4+2+3 (perks.IDs), spells as a set of 2, skill order 18 → letters.
    let pages = rune_pages(&build["perks"]);
    let spells = ids_of(&build["spells"]);
    let order: Vec<&str> = ids_of(&build["skillOrder"])
        .iter()
        .filter_map(|n| skill_letter(*n))
        .collect();
    let skills = if order.is_empty() {
        Value::Null
    } else {
        json!({
            "priority": skill_priority(&order),
            "order": order,
            "pickRate": Value::Null,
            "winRate": Value::Null,
        })
    };

    // Buckets: Starter → starter; Core → core; FullBuild + Situational → late
    // (minus Core/FirstCore/Boots, deduplicated). The Early bucket is dropped on
    // purpose, per the established schema decision (the shared schema has no
    // "early" field). Only its boots are harvested.
    let bucket = |name: &str| -> Vec<i64> {
        build["items"]
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|b| b["type"].as_str() == Some(name))
                    .map(|b| ids_of(&b["items"]))
            })
            .unwrap_or_default()
    };
    let starter = bucket("Starter");
    let early = bucket("Early");
    let core = bucket("Core");
    let full = bucket("FullBuild");
    let situational = bucket("Situational");
    let first_core = bucket("FirstCore");

    // Boots come from the allowlist across ALL buckets (order of appearance,
    // deduplicated). Mobalytics has no boots bucket of its own.
    let mut boots: Vec<i64> = Vec::new();
    for id in starter
        .iter()
        .chain(early.iter())
        .chain(core.iter())
        .chain(full.iter())
        .chain(situational.iter())
    {
        if BOOTS_IDS.contains(id) && !boots.contains(id) {
            boots.push(*id);
        }
    }

    if boots.iter().any(|id| !matches!(id, 1001 | 2422)) {
        boots.retain(|id| !matches!(id, 1001 | 2422));
    }
    let mut late: Vec<i64> = Vec::new();
    for id in full.iter().chain(situational.iter()) {
        if !late.contains(id)
            && !core.contains(id)
            && !first_core.contains(id)
            && !BOOTS_IDS.contains(id)
        {
            late.push(*id);
        }
    }

    // Nur in Arena ist 0 ein Platzhalter für fehlende Siege.
    let match_count = build["stats"]["matchCount"].as_i64().unwrap_or(0).max(0);
    let win_rate = build["stats"]["wins"]
        .as_f64()
        .filter(|wins| match_count > 0 && (0.0..=match_count as f64).contains(wins))
        .filter(|wins| queue != "ARENA" || *wins != 0.0)
        .map(|wins| wins / match_count as f64);

    let set = |ids: Vec<i64>| json!({ "ids": ids, "pickRate": Value::Null, "winRate": Value::Null, "games": 0 });
    let patch = build["patch"].as_str().unwrap_or("");

    let mut out = json!({
        "provider": "mobalytics",
        "championId": data["id"],
        "itemPopularity": [],
        "patch": if patch.is_empty() { None } else { Some(patch) },
        "position": position,
        "positions": [position],
        "tier": data["stats"]["tier"].as_str(),
        "stats": { "winRate": win_rate, "games": match_count },
        "runePages": pages,
        "spells": if spells.len() == 2 { vec![set(spells)] } else { Vec::new() },
        "skills": skills,
        "starter": if starter.is_empty() { Vec::new() } else { vec![set(starter)] },
        "boots": boots.into_iter().map(|id| set(vec![id])).collect::<Vec<_>>(),
        "core": if core.is_empty() { Vec::new() } else { vec![set(core)] },
        "late": late,
        "metadata": context_metadata(queue, rank, region_actual, match_count as u64),
    });

    crate::recommendations::strip_restricted_outcomes(&mut out, queue);
    Ok(out)
}

/// One SR tier row from a roleData row.
fn sr_tier_entry(champion_id: i64, role: &str, role_data: &Value) -> Option<Value> {
    let tier = role_data["champion"]["stats"]["tier"].as_str()?;
    let stats = &role_data["currentStats"];
    // A missing counter stays `null` so the Champs sample cutoff can tell an
    // unmeasured row from one that reports few games.
    let games = stats["totalMatchCount"].as_i64().map(|n| n.max(0));
    Some(json!({
        "championId": champion_id,
        "tier": tier,
        "winRate": ratio(stats["winRate"].as_f64()?),
        "pickRate": ratio(stats["pickRate"].as_f64().unwrap_or(0.0)),
        "banRate": ratio(stats["banRate"].as_f64().unwrap_or(0.0)),
        "games": games,
        "rank": 0,
        "position": role,
    }))
}

/// Normalizes the SR bulk tier list. Tier per role comes from
/// `roleData[].champion.stats.tier`. The top-level `tier` does not exist in the
/// schema (422). Numbers come from `currentStats`, and `games = totalMatchCount`.
/// The role filter is client-side. Without a role, each champion keeps only its
/// most played role (largest population), so no champion appears five times. The
/// semantics match the dpm normalizer. Rank = position by (tier letter, win rate).
/// Pure and testable.
fn normalize_sr_tier(
    data: &Value,
    role: Option<&str>,
    rank: Rank,
    region_actual: &str,
    champions: &HashMap<i64, ChampInfo>,
) -> anyhow::Result<Value> {
    let list = data["championsList"]["champions"]
        .as_array()
        .ok_or_else(|| anyhow!("unerwartetes Antwortformat (champions)"))?;
    let mut entries: Vec<Value> = Vec::new();
    let mut population: u64 = 0;
    let wanted = role.and_then(moba_role);
    for champion in list {
        let Some(id) = champion["id"].as_i64().filter(|id| *id > 0) else {
            continue;
        };
        let Some(rows) = champion["roleData"].as_array() else {
            continue;
        };
        let mut best: Option<(&Value, i64)> = None;
        for row in rows {
            let role_name = row["role"].as_str().unwrap_or("");
            let Some(canonical) = moba_role(role_name) else {
                continue;
            };
            let games = row["currentStats"]["totalMatchCount"].as_i64().unwrap_or(0);
            if let Some(w) = wanted {
                if canonical != w {
                    continue;
                }
                if let Some(entry) = sr_tier_entry(id, canonical, row) {
                    population += games.max(0) as u64;
                    entries.push(entry);
                }
            } else if best.is_none() || games > best.as_ref().map(|(_, g)| *g).unwrap_or(0) {
                best = Some((row, games));
            }
        }
        if role.is_none() || wanted.is_none() {
            if let Some((row, games)) = best {
                // Primary role of the champion (most games). One row.
                let role_name = row["role"].as_str().unwrap_or("");
                if let Some(canonical) = moba_role(role_name) {
                    if let Some(entry) = sr_tier_entry(id, canonical, row) {
                        population += games.max(0) as u64;
                        entries.push(entry);
                    }
                }
            }
        }
    }
    anyhow::ensure!(!entries.is_empty(), "keine Tier-Daten für diesen Filter");
    ensure_known_champion_ids(&entries, champions)?;
    sort_and_rank(&mut entries);
    Ok(json!({
        "source": "mobalytics",
        "queue": "SR",
        "position": role,
        "patch": "",
        "updated": "",
        "champions": entries,
        "metadata": context_metadata("SR", Some(rank), region_actual, population),
    }))
}

/// Arena tier list: field `items`, counter `totalMatches`. The real
/// `firstPlaceRate` and `avgPlacement` are kept as extra data per entry. Pure and testable.
fn normalize_arena_tier(
    data: &Value,
    region_actual: &str,
    champions: &HashMap<i64, ChampInfo>,
) -> anyhow::Result<Value> {
    let items = data["lol"]["arenaChampionsList"]["items"]
        .as_array()
        .ok_or_else(|| anyhow!("unerwartetes Antwortformat (arena items)"))?;
    let mut entries: Vec<Value> = Vec::new();
    let mut population: u64 = 0;
    for item in items {
        let Some(id) = item["id"].as_i64().filter(|id| *id > 0) else {
            continue;
        };
        let Some(tier) = item["tier"].as_str() else {
            continue;
        };
        let stats = &item["stats"];
        let games = stats["totalMatches"].as_i64().map(|n| n.max(0));
        population += games.unwrap_or(0) as u64;
        entries.push(json!({
            "championId": id,
            "tier": tier,
            "winRate": ratio(stats["winRate"].as_f64().unwrap_or(0.0)),
            "pickRate": ratio(stats["pickRate"].as_f64().unwrap_or(0.0)),
            "banRate": ratio(stats["banRate"].as_f64().unwrap_or(0.0)),
            "games": games,
            "rank": 0,
            "position": Value::Null,
            "firstPlaceRate": ratio(stats["firstPlaceRate"].as_f64().unwrap_or(0.0)),
            "avgPlacement": stats["avgPlacement"].as_f64().unwrap_or(0.0),
        }));
    }
    anyhow::ensure!(!entries.is_empty(), "keine Arena-Tier-Daten");
    ensure_known_champion_ids(&entries, champions)?;
    sort_and_rank(&mut entries);
    Ok(json!({
        "source": "mobalytics",
        "queue": "ARENA",
        "position": Value::Null,
        "patch": "",
        "updated": "",
        "champions": entries,
        "metadata": context_metadata("ARENA", None, region_actual, population),
    }))
}

/// Data integrity, shared by both tier normalizers: if the IDs do not match
/// the champion map at all, that is a broken response format, not an "empty
/// filter". An empty map (no Data Dragon yet) checks nothing.
fn ensure_known_champion_ids(
    entries: &[Value],
    champions: &HashMap<i64, ChampInfo>,
) -> anyhow::Result<()> {
    if !champions.is_empty() {
        let known = entries
            .iter()
            .filter(|e| champions.contains_key(&e["championId"].as_i64().unwrap_or(0)))
            .count();
        anyhow::ensure!(known > 0, "Champion-IDs passen nicht zur Data-Dragon-Map");
    }
    Ok(())
}

/// Assigns the tier rank. Sorted by (tier letter S..D, win rate descending,
/// games descending). `rank` = position + 1. Pure.
fn sort_and_rank(entries: &mut [Value]) {
    entries.sort_by(|a, b| {
        tier_rank(a["tier"].as_str().unwrap_or(""))
            .cmp(&tier_rank(b["tier"].as_str().unwrap_or("")))
            .then_with(|| {
                b["winRate"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .partial_cmp(&a["winRate"].as_f64().unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                b["games"]
                    .as_i64()
                    .unwrap_or(0)
                    .cmp(&a["games"].as_i64().unwrap_or(0))
            })
    });
    for (i, entry) in entries.iter_mut().enumerate() {
        entry["rank"] = json!(i as i64 + 1);
    }
}

/// A champion's primary role from the tier response (most games). It is the basis
/// of AUTO resolution for builds. Pure.
fn primary_role(champion: &Value) -> Option<&str> {
    let rows = champion["roleData"].as_array()?;
    let mut best: Option<(&Value, i64)> = None;
    for row in rows {
        let games = row["currentStats"]["totalMatchCount"].as_i64().unwrap_or(0);
        if best.is_none() || games > best.as_ref().map(|(_, g)| *g).unwrap_or(0) {
            best = Some((row, games));
        }
    }
    let (row, _) = best?;
    let role = row["role"].as_str()?;
    moba_role(role)
}

const BUILD_FIELDS: &str = "build { spells skillOrder skillMaxOrder items { type items } \
     perks { IDs style subStyle } stats { wins matchCount } patch }";

/// Build query (inline enums, live-verified form). `role` is omitted for ARAM and
/// ARENA. Leaving the role out means auto-primary, and both return real data.
/// `rank` and `region` are only used where they are proven to apply. ARAM rank
/// mirrors SR, and ARENA has its own filter enum, so both are left out there.
fn build_query(
    slug: &str,
    role: Option<&str>,
    rank: Option<&str>,
    region: Option<&str>,
    game_mode: &str,
) -> String {
    let mut filters = format!("slug: \"{slug}\"");
    if let Some(role) = role {
        filters.push_str(&format!(", role: {role}"));
    }
    if let Some(rank) = rank {
        filters.push_str(&format!(", rank: {rank}"));
    }
    if let Some(region) = region {
        filters.push_str(&format!(", region: {region}"));
    }
    filters.push_str(&format!(", gameMode: {game_mode}"));
    format!(
        "query {{ lol {{ champion(filters: {{ {filters} }}) {{ id {BUILD_FIELDS} stats {{ tier }} }} }} }}"
    )
}

/// Arena tier query: the dedicated arena list (field `items`, counter
/// `totalMatches`). There is no elo filter (422), so no rank or region is sent.
const ARENA_TIER_QUERY: &str = "query { lol { arenaChampionsList { items { id tier \
     stats { winRate pickRate banRate totalMatches firstPlaceRate avgPlacement } } } } }";

/// SR tier query: rank and region only. No `elo`, because it overrides rank and
/// degrades to LOW/HIGH buckets. Rank only returns the exact population. Tier per
/// role comes from roleData. The role filter runs client-side (a query filter
/// returns 422). The values come only from the allowlist mappings.
fn sr_tier_query(rank: &str, region: Option<&str>) -> String {
    let mut filters = format!("rank: {rank}");
    if let Some(region) = region {
        filters.push_str(&format!(", region: {region}"));
    }
    format!("query {{ lol {{ championsList(filters: {{ {filters} }}) {{ champions {{ id roleData {{ role champion {{ stats {{ tier }} }} currentStats {{ winRate pickRate banRate totalMatchCount }} }} }} }} }} }}")
}

/// Mobalytics recommendation build. `position` is the canonical role
/// (TOP/JUNGLE/MID/ADC/SUPPORT), AUTO (resolved through the most played role), or
/// the mode (ARAM/ARENA). Mayhem and unknown values return Err before any request
/// is sent. No silent substitute data.
pub(crate) async fn build(
    slug: &str,
    champion_id: i64,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let slug = gql_slug(slug)?;
    let pos = position.trim().to_ascii_uppercase();
    let region_filter = moba_region(region);
    let region_actual = region_filter.unwrap_or("GLOBAL");

    let (role, game_mode, queue, rank) = match pos.as_str() {
        "ARAM" => (None, "ARAM", "ARAM", None),
        "ARENA" => (None, "ARENA", "ARENA", None),
        "MAYHEM" => bail!("unsupported: Mobalytics MAYHEM"),
        "AUTO" => {
            // Resolve the primary role from the tier population of the same rank
            // filter. This costs one extra request. After that, lookups are exact per
            // role, as in the dpm AUTO path.
            let rank = moba_rank(tier);
            let list = post_gql(&sr_tier_query(rank.filter, region_filter))
                .await
                .with_context(|| {
                    format!("Mobalytics AUTO-Auflösung für Champion {champion_id} ({slug})")
                })?;
            let data = gql_data(&list)?;
            let champion = data["lol"]["championsList"]["champions"]
                .as_array()
                .and_then(|a| a.iter().find(|c| c["id"].as_i64() == Some(champion_id)))
                .ok_or_else(|| {
                    anyhow!("Mobalytics: Champion {champion_id} nicht in den Tier-Daten")
                })?;
            let role = primary_role(champion)
                .ok_or_else(|| {
                    anyhow!("Mobalytics: keine Rollen-Population für Champion {champion_id}")
                })?
                .to_string();
            (Some(role), "SUMMONER_RIFT", "SR", Some(rank))
        }
        role => {
            let Some(mapped) = moba_role(role) else {
                bail!("Mobalytics: unbekannte Rolle/Modus {role}");
            };
            (
                Some(mapped.to_string()),
                "SUMMONER_RIFT",
                "SR",
                Some(moba_rank(tier)),
            )
        }
    };

    let query = build_query(
        &slug,
        role.as_deref(),
        rank.map(|rank| rank.filter),
        if queue == "SR" { region_filter } else { None },
        game_mode,
    );
    let response = post_gql(&query)
        .await
        .with_context(|| format!("Mobalytics Build für Champion {champion_id} ({slug})"))?;
    let data = gql_data(&response)?;
    let champion = &data["lol"]["champion"];
    anyhow::ensure!(
        champion.is_object(),
        "keine Build-Daten für Champion {champion_id} ({slug})"
    );

    anyhow::ensure!(
        champion.get("id").and_then(Value::as_i64) == Some(champion_id),
        "context-mismatch: Mobalytics champion"
    );
    normalize_build(
        champion,
        if queue == "SR" {
            role.as_deref().unwrap_or("MID")
        } else {
            queue
        },
        queue,
        rank,
        if queue == "SR" {
            region_actual
        } else {
            "GLOBAL"
        },
    )
}

/// Mobalytics tier list. SR uses the rank-scoped bulk list (exact population,
/// real numbers, tier per role). ARENA uses the dedicated Arena list. ARAM is
/// deliberately unsupported: `elo:ARAM` mirrors the SR numbers live (Ziggs "ARAM"
/// 51.18 % == SR 51.18 %, real ARAM build 50.38 %). That data would be mislabeled
/// as ARAM meta, so the mode is rejected explicitly. Mayhem does not exist in the
/// widget (422).
pub(crate) async fn tier_list(
    queue: &str,
    role: Option<&str>,
    tier: &str,
    region: &str,
    champions: &HashMap<i64, ChampInfo>,
) -> anyhow::Result<Value> {
    let queue = queue.trim().to_ascii_uppercase();
    let region_filter = moba_region(region);
    let region_actual = region_filter.unwrap_or("GLOBAL");
    match queue.as_str() {
        "SR" => {
            let rank = moba_rank(tier);
            let query = sr_tier_query(rank.filter, region_filter);
            let response = post_gql(&query).await.context("Mobalytics Tier-Liste")?;
            let data = gql_data(&response)?;
            normalize_sr_tier(&data["lol"], role, rank, region_actual, champions)
        }
        "ARENA" => {
            let response = post_gql(ARENA_TIER_QUERY)
                .await
                .context("Mobalytics Arena-Tier-Liste")?;
            let data = gql_data(&response)?;
            normalize_arena_tier(data, "GLOBAL", champions)
        }
        "ARAM" => Err(anyhow!(
            "Mobalytics liefert keine ARAM-Tier-Liste (die ARAM-Kennzahlen des \
             Widgets spiegeln nachweislich die SR-Population wider)"
        )),
        other => Err(anyhow!("Mobalytics: unbekannter Modus {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_preserves_recipe_and_full_skill_sequence() {
        let fixture: Value =
            serde_json::from_str(include_str!("fixtures/mobalytics_gql_build.json")).unwrap();
        let out = normalize_build(
            &fixture["data"]["lol"]["champion"],
            "MID",
            "SR",
            Some(moba_rank("emerald")),
            "GLOBAL",
        )
        .unwrap();
        assert_eq!(out["spells"][0]["ids"], json!([4, 12]));
        assert_eq!(
            out["runePages"][0]["runes"],
            json!([8112, 8139, 8140, 8106])
        );
        assert_eq!(out["skills"]["order"].as_array().unwrap().len(), 18);
        assert_eq!(out["skills"]["priority"], json!(["Q", "W", "E"]));
        assert_eq!(
            out["boots"],
            json!([{"ids":[3020],"pickRate":null,"winRate":null,"games":0}])
        );
        assert_eq!(out["core"][0]["ids"], json!([3118, 3020, 4645]));
        assert!(out["spells"][0]["winRate"].is_null());
    }

    #[test]
    fn missing_wins_are_not_losses_and_basic_boots_never_become_late_items() {
        let mut data = json!({"build": {
            "stats": {"matchCount": 3},
            "items": [{"type": "FullBuild", "items": [1001, 3020, 2422, 4645]}]
        }});
        let normalize = |data: &Value| normalize_build(data, "MID", "SR", None, "GLOBAL").unwrap();
        let out = normalize(&data);
        assert_eq!(out["stats"], json!({"games": 3, "winRate": null}));
        assert_eq!(out["boots"][0]["ids"], json!([3020]));
        assert_eq!(out["late"], json!([4645]));
        data["build"]["stats"]["wins"] = json!(0);
        assert_eq!(normalize(&data)["stats"]["winRate"], 0.0);
        data["build"]["stats"]["matchCount"] = json!(-1);
        assert_eq!(
            normalize(&data)["stats"],
            json!({"games": 0, "winRate": null})
        );
    }

    #[test]
    fn role_filter_keeps_native_ids_and_small_percentages() {
        let data = json!({"championsList":{"champions":[{"id":103,"roleData":[
            {"role":"MID","champion":{"stats":{"tier":"S"}},"currentStats":{"winRate":51.0,"pickRate":0.5,"banRate":0.2,"totalMatchCount":2000}},
            {"role":"SUPPORT","champion":{"stats":{"tier":"D"}},"currentStats":{"winRate":40.0,"pickRate":0.01,"banRate":0.2,"totalMatchCount":40}}
        ]}]}});
        let out = normalize_sr_tier(
            &data,
            Some("MID"),
            moba_rank("emerald"),
            "GLOBAL",
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(out["champions"].as_array().unwrap().len(), 1);
        assert_eq!(out["champions"][0]["championId"], 103);
        assert_eq!(out["champions"][0]["pickRate"], 0.005);
        assert_eq!(out["champions"][0]["banRate"], 0.002);
        assert_eq!(out["champions"][0]["games"], 2000);
    }

    /// A row without its match counter reports no sample, not zero games.
    #[test]
    fn a_missing_match_counter_stays_unset_in_both_tier_lists() {
        let sr = json!({"championsList":{"champions":[{"id":103,"roleData":[
            {"role":"MID","champion":{"stats":{"tier":"S"}},"currentStats":{"winRate":51.0,"pickRate":0.5,"banRate":0.2}}
        ]}]}});
        let out = normalize_sr_tier(
            &sr,
            Some("MID"),
            moba_rank("emerald"),
            "GLOBAL",
            &HashMap::new(),
        )
        .unwrap();
        assert!(out["champions"][0]["games"].is_null());

        let arena = json!({"lol":{"arenaChampionsList":{"items":[
            {"id":103,"tier":"S","stats":{"winRate":51.0,"pickRate":0.5,"banRate":0.2}}
        ]}}});
        let out = normalize_arena_tier(&arena, "GLOBAL", &HashMap::new()).unwrap();
        assert!(out["champions"][0]["games"].is_null());
    }

    #[test]
    fn actual_arena_build_has_identity_and_no_item_or_augment_outcomes() {
        let raw: Value = serde_json::from_str(include_str!(
            "fixtures/provider-mobalytics-diana-arena-live.json"
        ))
        .unwrap();
        let value = normalize_build(
            &raw["data"]["lol"]["champion"],
            "ARENA",
            "ARENA",
            None,
            "GLOBAL",
        )
        .unwrap();
        assert_eq!(value["championId"], 131);
        assert!(value["core"][0].get("winRate").is_none());
        assert_eq!(value["itemPopularity"], json!([]));
    }

    #[test]
    fn bad_or_empty_results_cannot_become_recommendations() {
        assert!(gql_data(&json!({"errors":[{"message":"BAD_REQUEST"}],"data":null})).is_err());
        let all = moba_rank("all");
        assert!(normalize_build(&json!({"build":null}), "MID", "SR", Some(all), "GLOBAL").is_err());
        assert!(normalize_sr_tier(
            &json!({"championsList":{"champions":[]}}),
            None,
            all,
            "GLOBAL",
            &HashMap::new()
        )
        .is_err());
        assert!(gql_slug("ahri\") }").is_err());
    }

    /// The resolver compares `tier_actual` with the requested app rank (exact-tier
    /// score, the degraded-result check, donor pairing, the rank label), so it must
    /// be one of the app's rank names, never the widget enum. Only gold differs from
    /// the request: there is no GoldPlus bucket and "All" is what gets queried.
    #[test]
    fn metadata_names_the_queried_rank_in_the_apps_own_rank_names() {
        let app_ranks: Vec<&str> = companion_core::champs_model::RANK_OPTIONS
            .iter()
            .map(|option| option.value)
            .collect();
        for requested in &app_ranks {
            let actual = moba_rank(requested).app;
            let expected = if *requested == "gold" {
                "all"
            } else {
                requested
            };
            assert_eq!(actual, expected, "requested {requested}");
        }
        assert_eq!(moba_rank("unknown"), moba_rank("emerald"));

        let fixture: Value =
            serde_json::from_str(include_str!("fixtures/mobalytics_gql_build.json")).unwrap();
        let build = normalize_build(
            &fixture["data"]["lol"]["champion"],
            "MID",
            "SR",
            Some(moba_rank("emerald")),
            "EUW",
        )
        .unwrap();
        assert_eq!(build["metadata"]["tier_actual"], "emerald");
        assert_eq!(build["metadata"]["providerTier"], "EmeraldPlus");

        let data = json!({"championsList":{"champions":[{"id":103,"roleData":[
            {"role":"MID","champion":{"stats":{"tier":"S"}},"currentStats":{"winRate":51.0,"pickRate":0.5,"banRate":0.2,"totalMatchCount":2000}}
        ]}]}});
        let tiers =
            normalize_sr_tier(&data, None, moba_rank("gold"), "EUW", &HashMap::new()).unwrap();
        assert_eq!(tiers["metadata"]["tier_actual"], "all");
        assert_eq!(tiers["metadata"]["providerTier"], "All");

        let raw: Value = serde_json::from_str(include_str!(
            "fixtures/provider-mobalytics-diana-arena-live.json"
        ))
        .unwrap();
        let arena = normalize_build(
            &raw["data"]["lol"]["champion"],
            "ARENA",
            "ARENA",
            None,
            "GLOBAL",
        )
        .unwrap();
        assert_eq!(arena["metadata"]["tier_actual"], "all");
        assert!(arena["metadata"]["providerTier"].is_null());
    }

    #[tokio::test]
    #[ignore = "öffentliche Widget-Schnittstelle; expliziter Live-Smoke"]
    async fn live_widget_build_and_tier() {
        let build = build("Ahri", 103, "MID", "emerald", "EUW").await.unwrap();
        assert_eq!(build["position"], "MID");
        assert_eq!(build["metadata"]["region_actual"], "EUW");
        assert!(!build["core"].as_array().unwrap().is_empty());
        let tiers = tier_list("SR", Some("MID"), "emerald", "EUW", &HashMap::new())
            .await
            .unwrap();
        assert!(tiers["champions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["championId"] == 103));
    }
}
