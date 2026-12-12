//! blitz.gg adapter: builds, Mayhem item tiers and champion augment tiers.

use super::*;
use crate::backend::Backend;
use crate::mobalytics_direct::BOOTS_IDS;
use serde_json::{json, Value};
use std::collections::HashMap;

// The app's own sources only provide the global mode pool (mayhem.rs and the
// blitz aggregate pages), with no champion context. Champion-specific ARAM
// Mayhem augments come from the read-only SSR page
// blitz.gg/lol/champions/{slug}/aram-mayhem (Svelte SSR, like mayhem.rs).
// The page has three rarity sections (Prismatic/Gold/Silver). Each section has
// div.augment cards with <img class=augment-img>, <img class=tier-icon
// src=.../tier-{s,a,b,c,d}.svg> and <span class=name>. Win and pick rates are
// not served there, only the tier per augment.

/// Parses the same bounded, decoy-safe cards as the augment provider. Names with
/// conflicting tiers stay explicitly unknown.
fn parse_mayhem_champion_cards(html: &str) -> Vec<Value> {
    let mut entries =
        crate::augment_tiers::parse_champion_tiers(html, "mayhem").unwrap_or_default();
    // Names listed with conflicting tiers stay unknown. One source cannot rate
    // the same card as both S and B.
    let mut seen: HashMap<String, Option<String>> = HashMap::new();
    for entry in &entries {
        let key = entry["name"].as_str().unwrap_or("").to_ascii_lowercase();
        let tier = entry["tier"].as_str().map(str::to_owned);
        seen.entry(key)
            .and_modify(|previous| {
                if *previous != tier {
                    *previous = None;
                }
            })
            .or_insert(tier);
    }
    for entry in &mut entries {
        let key = entry["name"].as_str().unwrap_or("").to_ascii_lowercase();
        entry["tier"] = json!(seen.get(&key).and_then(Option::as_deref));
    }
    entries.sort_by(|a, b| {
        tier_rank(a["tier"].as_str().unwrap_or(""))
            .cmp(&tier_rank(b["tier"].as_str().unwrap_or("")))
            .then_with(|| a["name"].as_str().cmp(&b["name"].as_str()))
    });
    entries.dedup_by(|a, b| a["name"] == b["name"]);
    entries
}

/// Command: champion-specific ARAM Mayhem augment tiers.
/// `slug` is the Data-Dragon slug (e.g. "MissFortune", "BelVeth"). blitz uses the
/// same slug in lowercase. A 404 is returned as an error carrying the 404 status
/// (the champion has no Mayhem page, e.g. the sample size is too small); callers
/// classify that error text as "no data for this champion".
pub(crate) async fn fetch_mayhem_augments(
    backend: &Backend<'_>,
    slug: String,
    champion_id: i64,
) -> Result<Value, String> {
    let cache = backend.rec_cache;
    let slug_lower = slug.trim().to_lowercase();
    if slug_lower.is_empty()
        || !slug_lower
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return Err("ungültiger Champion-Slug".into());
    }
    let key = format!("mayhem-champ:{champion_id}:{slug_lower}");
    if let Some(v) = cache_get(cache, &key).filter(|cached| {
        cached["championId"] == champion_id
            && cached["slug"] == slug_lower
            && cached["mode"] == "aram-mayhem"
    }) {
        return Ok(v);
    }
    let url = format!("https://blitz.gg/lol/champions/{slug_lower}/aram-mayhem");
    let response = http()
        .get(&url)
        .send()
        .await
        .map_err(|error| format!("blitz.gg Mayhem: {error}"))?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(format!(
            "blitz.gg: keine Mayhem-Daten für {slug_lower} (404)"
        ));
    }
    if !status.is_success() {
        return Err(format!("blitz.gg Mayhem: HTTP {status}"));
    }
    let html = response
        .text()
        .await
        .map_err(|error| format!("blitz.gg Mayhem: HTML nicht lesbar: {error}"))?;
    let augments = parse_mayhem_champion_cards(&html);
    if augments.is_empty() {
        return Err(format!(
            "blitz.gg: keine Augment-Karten für {slug_lower} gefunden"
        ));
    }
    let result = json!({
        "source": "blitz.gg",
        "mode": "aram-mayhem",
        "championId": champion_id,
        "slug": slug_lower,
        "augments": augments,
    });
    cache_put(cache, key, result.clone());
    Ok(result)
}

/// Champion id of one blitz row: the API sends it as a number or as a numeric
/// string depending on the endpoint; both forms mean the same id.
fn blitz_champion_id(row: &Value) -> Option<i64> {
    row["champion_id"]
        .as_i64()
        .or_else(|| row["champion_id"].as_str().and_then(|s| s.parse().ok()))
}

/// Appends up to `take` rows' item ids to `late`, in row order, skipping ids
/// already collected. Used for both late-item sources, which differ only in
/// the row limit.
fn push_unique_ids(late: &mut Vec<i64>, rows: &[Value], take: usize) {
    for x in rows.iter().take(take) {
        for id in blitz_ids(x, "itemIds") {
            if !late.contains(&id) {
                late.push(id);
            }
        }
    }
}

pub(super) fn blitz_mayhem_normalize(raw: &Value, champion_id: i64) -> anyhow::Result<Value> {
    anyhow::ensure!(
        raw["meta"]["query"] == "aram_mayhem_champion",
        "context-mismatch: Blitz mode"
    );
    let row = raw["data"]
        .as_array()
        .and_then(|rows| {
            rows.iter()
                .find(|row| blitz_champion_id(row) == Some(champion_id))
        })
        .ok_or_else(|| anyhow::anyhow!("context-mismatch: Blitz champion"))?;
    let mut items: Vec<Value> = row["data"]["items"].as_object().into_iter().flatten().filter_map(|(id, item)| {
        let id = id.parse::<i64>().ok().filter(|id| *id > 0)?;
        // Public TierIcon (nIXzKzVX2.js): [s,a,b,c,d,none][tier-1].
        let code = item["tier"].as_u64()?;
        let tier = code.checked_sub(1).and_then(|index| ["S","A","B","C","D"].get(index as usize)).copied()?;
        Some(json!({"id":id,"tier":tier,"sourceTier":code,"metric":"provider-tier",
            "source":"blitz:aram_mayhem_champion","patch":row["patch"],"championId":champion_id,"mode":"MAYHEM"}))
    }).collect();
    items.sort_by_key(|item| (item["sourceTier"].as_u64(), item["id"].as_i64()));
    anyhow::ensure!(!items.is_empty(), "empty: Mayhem item recommendations");
    Ok(
        json!({"provider":"blitz.gg","championId":champion_id,"position":"MAYHEM","positions":["MAYHEM"],
        "patch":row["patch"].as_str().filter(|patch| !patch.is_empty()),"itemRecommendations":items,"itemPopularity":[],
        "core":[],"starter":[],"boots":[],"late":[],"runePages":[],"spells":[],"skills":null,
        "metadata":{"queue_actual":"MAYHEM","modeVariant":null,"region_actual":"GLOBAL","tier_actual":"all",
            "population":"champion-item-tiers","statisticsScope":"provider-tier","sourceDate":row["dt"],
            "endpoint":"https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion"}}),
    )
}

pub(super) async fn blitz_mayhem(champion_id: i64) -> anyhow::Result<Value> {
    let url = format!("https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id={champion_id}");
    blitz_mayhem_normalize(&get_json(&url).await?, champion_id)
}

fn blitz_pos(p: &str) -> &str {
    match p {
        "ADC" => "BOT",
        other => other,
    }
}

fn blitz_pos_back(p: &str) -> &str {
    match p {
        "BOT" | "BOTTOM" => "ADC",
        "MIDDLE" => "MID",
        "UTILITY" => "SUPPORT",
        other => other,
    }
}

/// itemIds arrive either as a CSV string or as an array, depending on the field. Both become Vec<i64>.
fn blitz_ids(x: &Value, key: &str) -> Vec<i64> {
    if let Some(s) = x[key].as_str() {
        s.split(',').filter_map(|p| p.trim().parse().ok()).collect()
    } else {
        ids_vec(&x[key])
    }
}

/// Shared boots ids Blitz does not treat as boots yet. They are in the shared
/// list (`crate::mobalytics_direct::BOOTS_IDS`, the single place new boots are
/// added), but the Data Dragon item data in this repo (the 16.18.1 preview
/// catalogs) carries no "Boots" tag and no recipe out of a Boots-tagged item
/// for them, so Blitz must not guess. Remove an id here only with such proof.
const BLITZ_UNPROVEN_BOOTS_IDS: &[i64] = &[2422, 3013, 3168, 3170, 3171, 3173, 3174, 3176];

/// Whether Blitz treats an item id as boots. Blitz has no separate boots
/// breakdown, so boots are detected from the item paths. This is the shared
/// list minus the unproven ids above: Blitz's former nine ids plus the ids
/// proven as boots from the Data Dragon data in this repo (3005 and 3008 via
/// 1001 "into", 3175 via 3020 "into"). Unknown ids are not treated as boots.
fn blitz_is_boots(id: i64) -> bool {
    BOOTS_IDS.contains(&id) && !BLITZ_UNPROVEN_BOOTS_IDS.contains(&id)
}

pub(super) async fn blitz(
    champion_id: i64,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let btier = blitz_tier(tier).replace('+', "%2B");
    let mut role_region = if region == "GLOBAL" { "WORLD" } else { region };
    let pos = if position == "AUTO" {
        let mut found = None;
        for request_region in [role_region, "WORLD"]
            .into_iter()
            .take(if role_region == "WORLD" { 1 } else { 2 })
        {
            let v = get_json(&format!(
                "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/champion_postmatch_stats?queue_id=RANKED_SOLO_5X5&tier={btier}&region={request_region}&columns=champion_id%2Cindividual_position%2Crole_pct_games%2Cis_most_popular_role%2Cgames&champion_id={champion_id}"
            )).await;
            let Ok(v) = v else { continue };
            let row = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| {
                    row["individual_position"]
                        .as_str()
                        .is_some_and(|role| OPGG_POSITIONS.contains(&blitz_pos_back(role)))
                })
                .max_by_key(|row| {
                    (
                        row["is_most_popular_role"] == true,
                        row["games"].as_u64().unwrap_or(0),
                    )
                });
            if let Some(role) = row.and_then(|row| row["individual_position"].as_str()) {
                found = Some(blitz_pos(blitz_pos_back(role)).to_string());
                role_region = request_region;
                break;
            }
        }
        found.ok_or_else(|| anyhow::anyhow!("keine Blitz-Rolle verfügbar"))?
    } else {
        blitz_pos(position).to_string()
    };

    // The Standard build tier is NOT a rank. Neither the region nor the rank of
    // the role request is applied as a filter to the global builds.
    let v = get_json(&format!(
        "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/champion_builds_tags?champion_id={champion_id}&queue_id=RANKED_SOLO_5X5&build_tier=Standard&individual_position={pos}"
    )).await?;
    let mut value = blitz_normalize(&v, &pos)?;
    anyhow::ensure!(
        v["data"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(|row| {
                let id = blitz_champion_id(row);
                id.is_none_or(|id| id == champion_id)
                    && row["queue_id"]
                        .as_str()
                        .is_none_or(|queue| queue == "RANKED_SOLO_5X5")
            })),
        "context-mismatch: blitz champion or mode"
    );
    value["championId"] = json!(champion_id);
    value["metadata"] = json!({"region_actual":"GLOBAL", "tier_actual":"all", "queue_actual":"SR", "roleRegion":role_region, "roleTier":tier});
    Ok(value)
}

/// Normalizes a blitz response (`champion_builds_tags`) into the shared schema.
/// Pure (no network), so it is testable with fixtures. `pos` is the blitz lane
/// ("TOP".."BOT"), mapped back for the position field.
fn blitz_normalize(v: &Value, pos: &str) -> anyhow::Result<Value> {
    let builds: &[Value] = v["data"].as_array().map(Vec::as_slice).unwrap_or_default();
    let b = builds
        .iter()
        .max_by_key(|b| b["games"].as_i64().unwrap_or(0))
        .ok_or_else(|| anyhow::anyhow!("kein Build für diese Lane"))?;

    // Rebuild the rune page. The keystone (its own field) sets the primary tree.
    // runes[].index: 0-2 are primary rows, 3-4 are secondary rows.
    let keystone = b["keystone"]
        .as_array()
        .and_then(|a| a.iter().max_by_key(|k| k["games"].as_i64().unwrap_or(0)));
    let (ks_id, primary_tree) = keystone
        .map(|k| {
            (
                k["keystone_id"].as_i64().unwrap_or(0),
                k["treeId"].as_i64().unwrap_or(0),
            )
        })
        .unwrap_or((0, 0));

    let runes: &[Value] = b["runes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let top_at = |idx: i64, tree: Option<i64>| -> Option<i64> {
        runes
            .iter()
            .filter(|r| r["index"].as_i64() == Some(idx))
            .filter(|r| tree.is_none_or(|t| r["treeId"].as_i64() == Some(t)))
            .max_by_key(|r| r["games"].as_i64().unwrap_or(0))
            .and_then(|r| r["runeId"].as_i64())
    };
    let mut page_runes = vec![ks_id];
    for idx in 0..3 {
        if let Some(id) = top_at(idx, Some(primary_tree)) {
            page_runes.push(id);
        }
    }
    // Secondary tree: the tree (not the primary one) with the most games under index 3+4
    let mut tree_games: HashMap<i64, i64> = HashMap::new();
    for r in runes
        .iter()
        .filter(|r| matches!(r["index"].as_i64(), Some(3) | Some(4)))
    {
        let t = r["treeId"].as_i64().unwrap_or(0);
        if t != primary_tree {
            *tree_games.entry(t).or_insert(0) += r["games"].as_i64().unwrap_or(0);
        }
    }
    let sec_tree = tree_games
        .into_iter()
        .max_by_key(|(_, g)| *g)
        .map(|(t, _)| t);
    let mut secondary = Vec::new();
    if let Some(t) = sec_tree {
        for idx in [3, 4] {
            if let Some(id) = top_at(idx, Some(t)) {
                secondary.push(id);
            }
        }
    }
    // Shards: the most popular choice per slot
    let shard = |key: &str| -> Option<i64> {
        b["shards"][key]
            .as_array()
            .and_then(|a| a.iter().max_by_key(|s| s["games"].as_i64().unwrap_or(0)))
            .and_then(|s| {
                s["shard_id"]
                    .as_str()
                    .and_then(|x| x.parse().ok())
                    .or_else(|| s["shard_id"].as_i64())
            })
    };
    let shards: Vec<i64> = ["offenseShard", "flexShard", "defenseShard"]
        .iter()
        .filter_map(|k| shard(k))
        .collect();

    let rate_rows = |arr: &Value, ids_key: &str, n: usize| -> Vec<Value> {
        arr.as_array()
            .map(|a| {
                let mut rows: Vec<&Value> = a.iter().collect();
                rows.sort_by_key(|x| -(x["games"].as_i64().unwrap_or(0)));
                rows.iter()
                    .take(n)
                    .map(|x| {
                        let ids = blitz_ids(x, ids_key);
                        json!({
                            "ids": ids,
                            "pickRate": rate_value(&x["pick_rate"]),
                            "winRate": rate_value(&x["win_rate"]),
                            "games": x["games"].as_i64().unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    // Skill order: numbers become letters. Priority is the order in which the
    // skills (excluding R) reach their fifth point.
    let skills = b["skillOrders"]
        .as_array()
        .and_then(|a| a.iter().max_by_key(|s| s["games"].as_i64().unwrap_or(0)))
        .map(|s| {
            let order: Vec<i64> = ids_vec(&s["skillOrder"]);
            let letters: Vec<&str> = order.iter().map(|&n| skill_letter(n)).collect();
            let mut counts: HashMap<i64, i64> = HashMap::new();
            let mut priority = Vec::new();
            for &n in &order {
                if n == 4 {
                    continue;
                }
                let c = counts.entry(n).or_insert(0);
                *c += 1;
                if *c == 5 {
                    priority.push(skill_letter(n));
                }
            }
            // Backfill for skills without a fifth point (short games): ordered by
            // observed points, descending, not in a fixed Q/W/E sequence.
            let mut rest: Vec<i64> = [1, 2, 3]
                .into_iter()
                .filter(|&n| !priority.contains(&skill_letter(n)))
                .collect();
            rest.sort_by_key(|n| -counts.get(n).copied().unwrap_or(0));
            for n in rest {
                priority.push(skill_letter(n));
            }
            json!({
                "priority": priority,
                "order": letters,
                "pickRate": rate_value(&s["pick_rate"]),
                "winRate": rate_value(&s["win_rate"]),
            })
        })
        .unwrap_or(Value::Null);

    // Situational and late items: options after the core (top core path)
    let mut late: Vec<i64> = Vec::new();
    if let Some(sit) = b["situationalItems"].as_array() {
        push_unique_ids(&mut late, sit, 8);
    }
    if late.is_empty() {
        if let Some(core_top) = b["coreItems"]
            .as_array()
            .and_then(|a| a.iter().max_by_key(|x| x["games"].as_i64().unwrap_or(0)))
            .and_then(|x| x["itemIds"].as_str())
        {
            if let Some(opts) = b["itemsAfterCore"][core_top]["1"].as_array() {
                push_unique_ids(&mut late, opts, 6);
            }
        }
    }

    // Boots: unlike op.gg, blitz has no dedicated boots field. Boots sit inside
    // the item paths. Collect known boot IDs from core and situational items and
    // take the rates of the strongest match. These are approximate: they are the
    // rates of the item row, not of the boots alone. Keep the top two by games.
    let mut boots_by_id: HashMap<i64, (i64, f64, f64)> = HashMap::new();
    for src in ["coreItems", "situationalItems"] {
        if let Some(rows) = b[src].as_array() {
            for x in rows {
                let games = x["games"].as_i64().unwrap_or(0);
                for id in blitz_ids(x, "itemIds") {
                    if blitz_is_boots(id) {
                        let e = boots_by_id.entry(id).or_insert((
                            games,
                            rate_value(&x["win_rate"]),
                            rate_value(&x["pick_rate"]),
                        ));
                        if games > e.0 {
                            *e = (
                                games,
                                rate_value(&x["win_rate"]),
                                rate_value(&x["pick_rate"]),
                            );
                        }
                    }
                }
            }
        }
    }
    let mut boots: Vec<Value> = boots_by_id
        .into_iter()
        .map(|(id, (games, wr, pr))| json!({ "ids": [id], "pickRate": pr, "winRate": wr, "games": games }))
        .collect();
    // Sort by games, descending. ID is the deterministic tiebreaker.
    boots.sort_by(|a, b| {
        b["games"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["games"].as_i64().unwrap_or(0))
            .then(
                a["ids"][0]
                    .as_i64()
                    .unwrap_or(0)
                    .cmp(&b["ids"][0].as_i64().unwrap_or(0)),
            )
    });
    boots.truncate(2);

    Ok(json!({
        "provider": "blitz.gg",
        "patch": b["patch"].as_str().unwrap_or(""),
        "position": blitz_pos_back(pos),
        "positions": OPGG_POSITIONS,
        "runePages": [{
            "runes": page_runes,
            "secondary": secondary,
            "shards": shards,
            "pickRate": rate_value(&b["pick_rate"]),
            "winRate": rate_value(&b["win_rate"]),
            "games": b["games"].as_i64().unwrap_or(0),
        }],
        "spells": rate_rows(&b["summonerSpells"], "summonerSpellIds", 2),
        "skills": skills,
        "starter": rate_rows(&b["startingItems"], "itemIds", 2),
        "boots": boots,
        "core": rate_rows(&b["coreItems"], "itemIds", 4),
        "late": late,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const BLITZ_FIXTURE: &str = include_str!("../fixtures/blitz.json");

    #[test]
    fn fixture_blitz_normalize() {
        let v: Value = serde_json::from_str(BLITZ_FIXTURE).unwrap();
        let out = blitz_normalize(&v, "BOT").expect("blitz normalize");
        assert_rec(&out, "blitz/fixture");
        assert_eq!(out["provider"], "blitz.gg");
        assert_eq!(out["position"], "ADC");
        // blitz derives the boots from the item paths: 3006 sits in the core path
        // "3153,3006,3031", not in a hard-coded empty list.
        let boots = out["boots"].as_array().expect("boots fehlt");
        assert!(!boots.is_empty(), "blitz: Stiefel nicht abgeleitet");
        assert_eq!(boots[0]["ids"][0], 3006);
    }

    /// The shared boots list also covers ids Blitz did not know before: 3005 and
    /// 3008 build out of the Boots-tagged 1001, and the tier-3 boot 3175 builds
    /// out of the Boots-tagged 3020 (Data Dragon "into" lists in the preview
    /// catalog). Such an id inside a core item path must land in the boots bucket.
    #[test]
    fn blitz_recognizes_newly_proven_boots_ids() {
        for id in [3005, 3008, 3175] {
            let mut v: Value = serde_json::from_str(BLITZ_FIXTURE).unwrap();
            v["data"][0]["coreItems"][0]["itemIds"] = json!(format!("3153,{id},3031"));
            let out = blitz_normalize(&v, "BOT").expect("blitz normalize");
            let boots = out["boots"].as_array().expect("boots fehlt");
            assert_eq!(boots.len(), 1, "id {id}");
            assert_eq!(boots[0]["ids"][0].as_i64(), Some(id), "id {id}");
        }
    }

    /// An unknown id, and a shared-list id Blitz cannot prove as boots from the
    /// Data Dragon data in this repo, must not land in the boots bucket either.
    #[test]
    fn blitz_rejects_unknown_and_unproven_boots_ids() {
        for id in [9999, 2422, 3013, 3168, 3170, 3171, 3173, 3174, 3176] {
            let mut v: Value = serde_json::from_str(BLITZ_FIXTURE).unwrap();
            v["data"][0]["coreItems"][0]["itemIds"] = json!(format!("3153,{id},3031"));
            let out = blitz_normalize(&v, "BOT").expect("blitz normalize");
            let boots = out["boots"].as_array().expect("boots fehlt");
            assert!(boots.is_empty(), "id {id} must not be treated as boots");
        }
    }

    #[test]
    fn late_items_accept_csv_and_array_item_ids() {
        // Core items arrive as a CSV string, situational items as an array;
        // the late-item collector must accept both forms.
        let rows = json!([
            { "itemIds": "3153,3006" },
            { "itemIds": [3031, 3153] }
        ]);
        let mut late = Vec::new();
        push_unique_ids(&mut late, rows.as_array().unwrap(), 2);
        assert_eq!(late, vec![3153, 3006, 3031]);
    }

    /// The blitz role vocabulary: the API answers with MIDDLE, BOTTOM and UTILITY.
    /// The reverse mapping must know all three, or AUTO search filters out every row.
    #[test]
    fn blitz_pos_back_maps_live_role_vocabulary() {
        assert_eq!(blitz_pos_back("MIDDLE"), "MID");
        assert_eq!(blitz_pos_back("BOTTOM"), "ADC");
        assert_eq!(blitz_pos_back("UTILITY"), "SUPPORT");
        assert_eq!(blitz_pos_back("JUNGLE"), "JUNGLE");
        assert_eq!(blitz_pos("ADC"), "BOT");
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_blitz() {
        let v = blitz(222, "AUTO", "emerald", "EUW")
            .await
            .expect("blitz Abruf");
        assert_rec(&v, "blitz");
    }

    const MAYHEM_CHAMP_FIXTURE: &str = r##"
      <nav><img src="/tier-icon/tier-s.svg"><span class="name">Nav-Decoy</span></nav>
      <section class="card-container augments">
        <div class="rarity"><span class="rarity-name">Prismatic Augments</span>
          <div class="augments-grid">
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container" style="--tier-color: var(--tier1)">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/goliath_large.webp" alt="Goliath" class="augment-img"/>
                  <img src="https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-s.svg" alt="Tier 1" class="tier-icon"/>
                </div>
                <div class="info"><span class="name type-caption--bold">Goliath</span></div>
              </div>
            </div>
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container" style="--tier-color: var(--tier2)">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/tapdancer_large.webp" alt="Tap Dancer" class="augment-img"/>
                  <img src="https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-a.svg" alt="Tier 2" class="tier-icon"/>
                </div>
                <div class="info"><span class="name type-caption--bold">Tap Dancer</span></div>
              </div>
            </div>
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container" style="--tier-color: var(--tier1)">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/goliath_large.webp" alt="Goliath" class="augment-img"/>
                  <img src="https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-s.svg" alt="Tier 1" class="tier-icon"/>
                </div>
                <div class="info"><span class="name type-caption--bold">Goliath</span></div>
              </div>
            </div>
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/mystery_large.webp" class="augment-img"/>
                </div>
                <div class="info"><span class="name type-caption--bold">No Tier Augment</span></div>
              </div>
            </div>
          </div>
        </div>
        <div class="rarity"><span class="rarity-name">Gold Augments</span>
          <div class="augments-grid">
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container" style="--tier-color: var(--tier3)">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/scopiestweapons_large.webp" alt="Scopiest Weapons" class="augment-img"/>
                  <img src="https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-b.svg" alt="Tier 3" class="tier-icon"/>
                </div>
                <div class="info"><span class="name type-caption--bold">Scopiest Weapons</span></div>
              </div>
            </div>
          </div>
        </div>
      </section>
      <div class="augment card-container aggregat-widget">
        <div class="img-container"><img src="https://cdn/x.webp"/></div>
        <h4 class="name">Aggregat Decoy</h4>
        <img src="/tier-icon/tier-a.svg"/>
      </div>
    "##;

    #[test]
    fn parses_blitz_champ_augments_and_ignores_decoys() {
        let parsed = parse_mayhem_champion_cards(MAYHEM_CHAMP_FIXTURE);
        // An augment without its own tier is kept but left unrated.
        // The nav decoy and the aggregate widget must not be picked up.
        let names: Vec<&str> = parsed.iter().map(|a| a["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            vec![
                "Goliath",
                "Tap Dancer",
                "Scopiest Weapons",
                "No Tier Augment"
            ],
            "{names:?}"
        );
        assert_eq!(parsed[0]["tier"], "S");
        assert_eq!(parsed[1]["tier"], "A");
        assert_eq!(parsed[2]["tier"], "B");
        assert!(
            parsed[3]["tier"].is_null(),
            "missing card tier cannot borrow from following widget"
        );
        assert!(parsed[0]["icon"].as_str().unwrap().starts_with("https://"));
        // The aggregate widget with card-container must not parse.
        assert!(!names.contains(&"Aggregat Decoy"));
    }

    #[test]
    fn mayhem_champion_unranked_card_does_not_borrow_following_widget_or_script_tier() {
        let html = r#"<div class="augment"><span class="name">Unrated</span></div>
          <script><div class="augment"><span class="name">Fake</span><img class="tier-icon" src="/tier-s.svg"></div></script>
          <div class="augment card-container"><img class="tier-icon" src="/tier-s.svg"></div>"#;
        let entries = parse_mayhem_champion_cards(html);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["name"], "Unrated");
        assert!(entries[0]["tier"].is_null());
    }

    #[test]
    fn mayhem_champ_entry_matches_hub_renderer_contract() {
        // Data contract with renderMayhemHubTab() in ui/main.js (augment grid and
        // augment deep dive). The parser returns only {name, tier, icon}. winRate and
        // pickRate are deliberately not part of the schema, and the frontend shows "–".
        let entries = parse_mayhem_champion_cards(MAYHEM_CHAMP_FIXTURE);
        assert!(!entries.is_empty(), "Fixture muss parsen");
        for entry in &entries {
            // The renderer uses a.name and an optional S..D tier (null shows "–").
            // a.icon is used only for https:// URLs; anything else gets the symbol fallback.
            assert!(entry["name"].is_string(), "name fehlt/kein String");
            assert!(
                entry["tier"].is_null()
                    || matches!(entry["tier"].as_str(), Some("S" | "A" | "B" | "C" | "D")),
                "tier muss S..D oder null sein (Frontend zeigt dann „–“), ist {:?}",
                entry["tier"]
            );
            assert!(entry["icon"].is_string(), "icon fehlt/kein String");
            let url = entry["icon"].as_str().unwrap_or_default();
            assert!(
                url.is_empty() || url.starts_with("https://"),
                "icon muss leer ODER https-URL sein, ist {url}"
            );
            // Explicitly negative: the schema must not carry invented stats.
            assert!(
                entry.get("winRate").is_none(),
                "Per-Champion-Schema enthaelt kein winRate — das duerfen nur erfundene Zahlen sein"
            );
            assert!(
                entry.get("pickRate").is_none(),
                "Per-Champion-Schema enthaelt kein pickRate"
            );
        }
    }

    #[test]
    fn sorts_by_tier_then_name() {
        let parsed = parse_mayhem_champion_cards(MAYHEM_CHAMP_FIXTURE);
        let ranks: Vec<u8> = parsed
            .iter()
            .map(|a| tier_rank(a["tier"].as_str().unwrap_or("")))
            .collect();
        assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "{ranks:?}");
    }

    #[test]
    fn genuine_mayhem_item_tiers_are_not_builds_or_purchase_statistics() {
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-blitz-diana-mayhem-live.json"
        ))
        .unwrap();
        let mut value = blitz_mayhem_normalize(&raw, 131).unwrap();
        assert!(blitz_mayhem_normalize(&raw, 2).is_err());
        assert_eq!(value["itemPopularity"], json!([]));
        assert_eq!(value["core"], json!([]));
        assert_eq!(value["itemRecommendations"][0]["tier"], "S");
        assert_eq!(
            value["itemRecommendations"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["tier"],
            "D"
        );
        value["context"] = source_context(&value, "blitz", "MAYHEM", "emerald", "EUW");
        sanitize_rec(&mut value).unwrap();
        describe_sections(&mut value);
        assert_eq!(value["sections"]["runePages"]["status"], "not-applicable");
        assert_eq!(
            value["sections"]["itemRecommendations"]["status"],
            "available"
        );
        assert_eq!(value["sections"]["core"]["status"], "unavailable");
    }
}
