//! Public Lolalytics Qwik data, with no key and no challenge bypass.
//! As of 2026-09-08, /robots.txt allows reference use, and /terms/ returns 404.
//! This is not an official API and carries no redistribution terms. The cache
//! and selection logic live in the recommendations module. Only requested pages are
//! fetched, never individual roster lookups.

use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

use crate::data_dragon::ChampInfo;

const MAX_PAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_NODES: usize = 200_000;
const GRADES: [&str; 15] = [
    "S+", "S", "S-", "A+", "A", "A-", "B+", "B", "B-", "C+", "C", "C-", "D+", "D", "D-",
];
// The full ordinal table was checked against the public site module
// /build/q-CxnnKQm9.js. It was not estimated from rank or win rate.
const BUILD_FIELDS: &[&str] = &[
    "header",
    "graph",
    "summary",
    "analysed",
    "avgWr",
    "nav",
    "builtBootSet3",
    "builtItemSet3",
    "spells",
    "startSet",
    "startItem",
    "boots",
    "skillOrder",
    "skill6",
    "skill10",
    "skill12",
    "skill15",
    "skill18",
    "item",
    "item3",
    "item4",
    "item5",
    "item6",
    "prismatic",
    "enemy_h",
    "enemy",
    "response",
];
const CONTEXT_FIELDS: &[&str] = &[
    "path", "cid", "champion", "page", "mode", "lane", "tier", "region", "patch", "status",
];

/// Lolalytics' unknown-item sentinel in id lists.
const UNKNOWN_ITEM_ID: i64 = 9999;

struct Page {
    context: Value,
    data: Value,
}

/// Qwik stores edges as base36 strings, but primitive pool strings are literal.
/// A literal "123" must NOT be dereferenced again. Only statistics roots are
/// read: no QRL execution, DOM references, or player leaderboards. Cycles and
/// expanding graphs fail after a bounded number of steps.
struct Graph<'a> {
    pool: &'a [Value],
    active: HashSet<usize>,
    remaining: usize,
}

impl<'a> Graph<'a> {
    fn reference(&mut self, value: &Value) -> Result<Value> {
        let raw = value
            .as_str()
            .context("lolalytics: schema_drift: reference")?;
        let raw = raw.strip_suffix('!').unwrap_or(raw);
        ensure!(
            !raw.is_empty()
                && raw
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase()),
            "lolalytics: schema_drift: invalid reference"
        );
        let index = usize::from_str_radix(raw, 36).context("lolalytics: reference overflow")?;
        self.resolve(index)
    }

    fn resolve(&mut self, index: usize) -> Result<Value> {
        ensure!(
            self.remaining > 0 && self.active.len() < 64,
            "lolalytics: graph limit"
        );
        self.remaining -= 1;
        ensure!(self.active.insert(index), "lolalytics: cyclic graph");
        let value = self
            .pool
            .get(index)
            .context("lolalytics: reference out of bounds")?;
        let out = match value {
            Value::Array(values) => Value::Array(
                values
                    .iter()
                    .map(|v| self.reference(v))
                    .collect::<Result<_>>()?,
            ),
            Value::Object(values) => {
                let mut out = Map::new();
                for (key, reference) in values {
                    out.insert(key.clone(), self.reference(reference)?);
                }
                Value::Object(out)
            }
            Value::String(s) if s == "\u{1}" => Value::Null,
            Value::String(s) if s.chars().next().is_some_and(char::is_control) => {
                bail!("lolalytics: unsupported serialized type")
            }
            other => other.clone(),
        };
        self.active.remove(&index);
        Ok(out)
    }

    fn fields(&mut self, index: usize, keys: &[&str]) -> Result<Value> {
        let object = self.pool[index]
            .as_object()
            .context("lolalytics: object expected")?;
        let mut out = Map::new();
        for key in keys {
            if let Some(reference) = object.get(*key) {
                out.insert((*key).to_owned(), self.reference(reference)?);
            }
        }
        Ok(Value::Object(out))
    }
}

fn attribute<'a>(mut tag: &'a str, name: &str) -> Option<&'a str> {
    // A small hand-written attribute lexer instead of a regex. It accepts quoted
    // and unquoted values and whitespace around '=', but not neighbouring
    // data-type attributes.
    while !tag.is_empty() {
        tag = tag.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '<');
        let end = tag
            .find(|c: char| c.is_ascii_whitespace() || c == '=' || c == '>')
            .unwrap_or(tag.len());
        let key = &tag[..end];
        tag = tag[end..].trim_start();
        if !tag.starts_with('=') {
            if tag.is_empty() || tag.starts_with('>') {
                return None;
            }
            continue;
        }
        tag = tag[1..].trim_start();
        let quote = tag.as_bytes().first().copied()?;
        let (value, rest) = if quote == b'\'' || quote == b'"' {
            let after = &tag[1..];
            let end = after.find(quote as char)?;
            (&after[..end], &after[end + 1..])
        } else {
            let end = tag
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .unwrap_or(tag.len());
            (&tag[..end], &tag[end..])
        };
        if key == name {
            return Some(value);
        }
        tag = rest;
    }
    None
}

fn has_keys(value: &Value, keys: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|v| keys.iter().all(|k| v.contains_key(*k)))
}

fn parse_page(html: &str, tier_list: bool) -> Result<Page> {
    ensure!(html.len() <= MAX_PAGE_BYTES, "lolalytics: page too large");
    let mut tail = html;
    while let Some(start) = tail.find("<script") {
        tail = &tail[start + 7..];
        let tag_end = tail.find('>').context("lolalytics: truncated script tag")?;
        let is_qwik = attribute(&tail[..tag_end], "type") == Some("qwik/json");
        tail = &tail[tag_end + 1..];
        let end = tail
            .find("</script>")
            .context("lolalytics: truncated script")?;
        if is_qwik {
            let root: Value =
                serde_json::from_str(&tail[..end]).context("lolalytics: invalid Qwik JSON")?;
            let pool = root["objs"]
                .as_array()
                .context("lolalytics: missing object pool")?;
            let context = pool
                .iter()
                .position(|v| has_keys(v, &["path", "mode", "region", "status"]));
            let data = pool.iter().position(|v| {
                if tier_list {
                    has_keys(v, &["queue", "fields", "cid", "analysed"])
                } else {
                    has_keys(v, &["header", "builtBootSet3", "response"])
                        || has_keys(v, &["header", "builtItemSet3", "response"])
                }
            });
            if let (Some(context), Some(data)) = (context, data) {
                let mut graph = Graph {
                    pool,
                    active: HashSet::new(),
                    remaining: MAX_NODES,
                };
                let context = graph.fields(context, CONTEXT_FIELDS)?;
                let keys = if tier_list {
                    &["queue", "cid", "analysed", "avgWr", "response"][..]
                } else {
                    BUILD_FIELDS
                };
                let data = graph.fields(data, keys)?;
                ensure!(
                    context["status"] == 200 && data["response"]["valid"] == true,
                    "lolalytics: no_data"
                );
                return Ok(Page { context, data });
            }
        }
        tail = &tail[end + 9..];
    }
    bail!("lolalytics: schema_drift: missing statistics graph")
}

fn slug(input: &str) -> Result<String> {
    let slug: String = input
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    ensure!(
        !slug.is_empty() && slug.len() <= 64,
        "lolalytics: invalid champion slug"
    );
    Ok(if slug == "monkeyking" {
        "wukong".into()
    } else {
        slug
    })
}

fn lane(position: &str) -> Result<Option<&'static str>> {
    match position.trim().to_ascii_uppercase().as_str() {
        "" | "AUTO" | "ALL" => Ok(None),
        "TOP" => Ok(Some("top")),
        "JUNGLE" => Ok(Some("jungle")),
        "MID" | "MIDDLE" => Ok(Some("middle")),
        "ADC" | "BOT" | "BOTTOM" => Ok(Some("bottom")),
        "SUPPORT" | "UTILITY" => Ok(Some("support")),
        _ => bail!("lolalytics: unsupported_context: role {position}"),
    }
}

fn canonical_lane(lane: &str) -> Option<&'static str> {
    match lane {
        "top" => Some("TOP"),
        "jungle" => Some("JUNGLE"),
        "middle" => Some("MID"),
        "bottom" => Some("ADC"),
        "support" => Some("SUPPORT"),
        _ => None,
    }
}

fn mode(queue: &str) -> Result<(&'static str, i64)> {
    match queue.trim().to_ascii_uppercase().as_str() {
        "SR" | "RANKED" => Ok(("ranked", 420)),
        "ARAM" => Ok(("aram", 450)),
        "ARENA" => Ok(("arena", 1750)),
        _ => bail!("lolalytics: unsupported_context: queue {queue}"),
    }
}

fn rank(tier: &str) -> Result<&'static str> {
    match tier {
        "all" => Ok("all"),
        "gold" => Ok("gold_plus"),
        "platinum" => Ok("platinum_plus"),
        "emerald" => Ok("emerald_plus"),
        "diamond" => Ok("diamond_plus"),
        "master" => Ok("master_plus"),
        "grandmaster" => Ok("grandmaster_plus"),
        "challenger" => Ok("challenger"),
        _ => bail!("lolalytics: unsupported_context: rank {tier}"),
    }
}

fn region_code(region: &str) -> Result<&'static str> {
    match region.to_ascii_uppercase().as_str() {
        "GLOBAL" | "WORLD" | "ALL" | "" => Ok("all"),
        "NA" => Ok("na"),
        "EUW" => Ok("euw"),
        "EUNE" => Ok("eune"),
        "KR" => Ok("kr"),
        "JP" => Ok("jp"),
        "BR" => Ok("br"),
        "LAN" => Ok("lan"),
        "LAS" => Ok("las"),
        "OCE" => Ok("oce"),
        "TR" => Ok("tr"),
        "RU" => Ok("ru"),
        "SG" => Ok("sg"),
        _ => bail!("lolalytics: unsupported_context: region {region}"),
    }
}

async fn fetch(url: reqwest::Url) -> Result<String> {
    // Identifies itself honestly as the product. It does not imitate bots that are
    // explicitly blocked. Uses the shared bounded transport. Never bypasses a challenge.
    let mut response = crate::recommendations::provider_request(
        url.as_str(),
        crate::recommendations::http().get(url.clone()).header(
            reqwest::header::USER_AGENT,
            "LoLCompanion/0.2 (public statistics reference)",
        ),
    )
    .await?;
    ensure!(
        response.content_length().unwrap_or(0) <= MAX_PAGE_BYTES as u64,
        "lolalytics: page too large"
    );
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            body.len() + chunk.len() <= MAX_PAGE_BYTES,
            "lolalytics: page too large"
        );
        body.extend_from_slice(&chunk);
    }
    String::from_utf8(body).context("lolalytics: non-UTF8 response")
}

fn request_url(path: &str, lane: Option<&str>, tier: &str, region: &str) -> Result<reqwest::Url> {
    let mut url = reqwest::Url::parse(&format!("https://lolalytics.com{path}"))?;
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("tier", rank(tier)?)
            .append_pair("region", region_code(region)?);
        if let Some(lane) = lane {
            query.append_pair("lane", lane);
        }
    }
    Ok(url)
}

fn check_context(
    page: &Page,
    queue: &str,
    requested_lane: Option<&str>,
    tier: &str,
    region: &str,
) -> Result<()> {
    let (mode, _) = mode(queue)?;
    ensure!(
        page.context["mode"] == mode,
        "lolalytics: unsupported_context: queue changed"
    );
    ensure!(
        page.context["tier"] == rank(tier)?,
        "lolalytics: unsupported_context: rank changed"
    );
    ensure!(
        page.context["region"] == region_code(region)?,
        "lolalytics: unsupported_context: region changed"
    );
    if let Some(lane) = requested_lane {
        ensure!(
            page.context["lane"] == lane,
            "lolalytics: unsupported_context: lane changed"
        );
    }
    Ok(())
}

fn metadata(page: &Page, queue: &str) -> Result<Value> {
    let kind = match queue {
        "ARAM" => "ARAM",
        "ARENA" => "ARENA",
        _ => "ranked-solo",
    };
    let tier = page.context["tier"]
        .as_str()
        .context("lolalytics: missing rank")?;
    let region = page.context["region"]
        .as_str()
        .context("lolalytics: missing region")?;
    let population = page.data["analysed"]
        .as_u64()
        .filter(|n| *n > 0)
        .context("lolalytics: empty population")?;
    Ok(json!({
        "tier_actual": tier.strip_suffix("_plus").unwrap_or(tier), "providerTier": tier,
        "region_actual": if region == "all" { "GLOBAL".into() } else { region.to_ascii_uppercase() },
        "queue_actual": queue, "population": population, "populationKind": kind,
        "populationUnit": "champion_observations",
        "averageWinRate": percentage(&page.data["avgWr"]),
        "access": "public_html", "statisticsScope": "provider_population",
    }))
}

fn percentage(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v / 100.0)
}

fn win_rate(value: &Value) -> Option<f64> {
    percentage(value).filter(|v| *v <= 1.0)
}

fn ids(value: &Value) -> Vec<i64> {
    if let Some(values) = value.as_array() {
        return values
            .iter()
            .filter_map(Value::as_i64)
            .filter(|v| *v > 0 && *v != UNKNOWN_ITEM_ID)
            .collect();
    }
    if let Some(id) = value.as_i64() {
        return if id > 0 && id != UNKNOWN_ITEM_ID {
            vec![id]
        } else {
            vec![]
        };
    }
    value
        .as_str()
        .unwrap_or("")
        .split('_')
        .filter_map(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0 && *id != UNKNOWN_ITEM_ID)
        .collect()
}

fn rows(value: &Value, limit: usize, minimum_ids: usize) -> Vec<Value> {
    let mut seen = HashSet::new();
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let row = row.as_array()?;
            let item_ids = ids(row.first()?);
            if item_ids.len() < minimum_ids {
                return None;
            }
            let games = row.get(3)?.as_u64().filter(|n| *n > 0)?;
            let mut key = item_ids.clone();
            key.sort_unstable();
            if !seen.insert(key) {
                return None;
            }
            Some(json!({ "ids": item_ids, "winRate": win_rate(row.get(1)?),
            "pickRate": percentage(row.get(2)?), "games": games }))
        })
        .take(limit)
        .collect()
}

// The public item table counts purchases (duplicates possible), not mutually
// exclusive builds. Keep the observed rate, including values above 100%.
fn item_popularity(value: &Value) -> Vec<Value> {
    let mut seen = HashSet::new();
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row[0]
                .as_i64()
                .filter(|id| *id > 0 && *id != UNKNOWN_ITEM_ID)?;
            let pick_rate = percentage(&row[2])?;
            let games = row[3].as_u64()?;
            if !seen.insert(id) {
                return None;
            }
            Some(json!({"id":id,"pickRate":pick_rate,"games":games,
            "metric":"buy-rate","source":"lolalytics:item"}))
        })
        .collect()
}

fn skill_order(value: &Value) -> Vec<&'static str> {
    let text = value
        .as_str()
        .map(str::to_owned)
        .or_else(|| value.as_u64().map(|v| v.to_string()))
        .unwrap_or_default();
    if text.is_empty() || text.len() > 18 || !text.bytes().all(|b| (b'1'..=b'4').contains(&b)) {
        return vec![];
    }
    text.bytes()
        .map(|b| crate::recommendations::skill_letter(i64::from(b - b'0')))
        .collect()
}

fn skills(data: &Value) -> Value {
    let priority = data["summary"]["pick"]["skillpriority"]["id"]
        .as_str()
        .or_else(|| data["skillOrder"][0][0].as_str())
        .unwrap_or("");
    let priority: Vec<String> =
        if priority.len() == 3 && ['Q', 'W', 'E'].iter().all(|c| priority.contains(*c)) {
            priority.chars().map(|c| c.to_string()).collect()
        } else {
            vec![]
        };
    // The fullest order actually delivered wins. Lolalytics currently delivers only
    // levels 1–15. R@16, E@17, and E@18 are NOT filled in.
    let summary = &data["summary"]["pick"]["skillorder"];
    let mut order = skill_order(&summary["id"]);
    let mut wr = win_rate(&summary["wr"]);
    let mut games = summary["n"].as_u64();
    let mut pr = None;
    for key in ["skill18", "skill15", "skill12", "skill10", "skill6"] {
        let row = &data[key][0];
        let candidate = skill_order(&row[0]);
        if !candidate.is_empty() && candidate.len() >= order.len() {
            order = candidate;
            wr = win_rate(&row[1]);
            pr = percentage(&row[2]);
            games = row[3].as_u64();
            break;
        }
    }
    json!({ "priority": priority, "order": order, "winRate": wr, "pickRate": pr, "games": games,
        "metadata": { "orderLevels": order.len(), "statisticsScope": "skill_order" } })
}

fn rune_pages(data: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for kind in ["pick", "win"] {
        let rune = &data["summary"][kind]["runes"];
        let primary = ids(&rune["set"]["pri"]);
        let secondary = ids(&rune["set"]["sec"]);
        let shards = ids(&rune["set"]["mod"]);
        if primary.len() != 4 || secondary.len() != 2 || shards.len() != 3 {
            continue;
        }
        if out.iter().any(|v: &Value| {
            v["runes"] == json!(primary)
                && v["secondary"] == json!(secondary)
                && v["shards"] == json!(shards)
        }) {
            continue;
        }
        // summary.runes.n/wr are keystone aggregates, not the sample for the full
        // 9-rune page. Reporting them as page-level precision would be misleading.
        out.push(
            json!({ "runes": primary, "secondary": secondary, "shards": shards,
            "winRate": null, "pickRate": null, "games": null,
            "metadata": { "statisticsScope": "keystone", "keystoneGames": rune["n"],
                "keystoneWinRate": win_rate(&rune["wr"]), "selection": kind } }),
        );
    }
    out
}

fn tier_from_grade(grade: &str) -> Option<&str> {
    GRADES.contains(&grade).then(|| &grade[..1])
}

fn normalize_build(page: &Page, champion_id: i64, queue: &str) -> Result<Value> {
    let data = &page.data;
    let header = &data["header"];
    ensure!(
        header["cid"] == champion_id && page.context["cid"] == champion_id,
        "lolalytics: champion mismatch"
    );
    if queue != "ARENA" {
        ensure!(
            header["queue"] == mode(queue)?.1,
            "lolalytics: queue mismatch"
        );
    }
    let position = if queue == "SR" {
        canonical_lane(header["lane"].as_str().unwrap_or(""))
            .context("lolalytics: unresolved lane")?
    } else {
        queue
    };
    let games = header["n"]
        .as_u64()
        .filter(|v| *v > 0)
        .context("lolalytics: no_data")?;
    let mut meta = metadata(page, queue)?;
    meta["grade"] = header["tier"].clone();
    meta["games"] = json!(games);
    let core_key = if queue == "ARENA" {
        "builtItemSet3"
    } else {
        "builtBootSet3"
    };
    let core = rows(&data[core_key], 4, 2);
    let starter = rows(
        &data[if queue == "ARENA" {
            "startItem"
        } else {
            "startSet"
        }],
        3,
        1,
    );
    ensure!(
        !core.is_empty() || !starter.is_empty(),
        "lolalytics: no_data: item builds"
    );
    let runes = rune_pages(data);
    let spells = rows(&data["spells"], 2, 2);
    let skills = skills(data);
    let boots = if queue == "ARENA" {
        // Arena has no boots bucket of its own. Keep only real starter rows with
        // known Arena boot IDs, and leave their statistics unchanged.
        rows(&data["startItem"], usize::MAX, 1)
            .into_iter()
            .filter(|v| {
                matches!(
                    v["ids"][0].as_i64(),
                    Some(223006 | 223008 | 223009 | 223020 | 223047 | 223111 | 223158)
                )
            })
            .take(3)
            .collect::<Vec<_>>()
    } else {
        rows(&data["boots"], 3, 1)
    };
    let mut late = Vec::new();
    for key in ["item3", "item4", "item5", "item6"] {
        for row in rows(&data[key], 8, 1) {
            for id in ids(&row["ids"]) {
                if !late.contains(&id) {
                    late.push(id);
                }
            }
        }
    }
    let positions = if queue == "SR" {
        data["nav"]["lanes"]
            .as_object()
            .into_iter()
            .flat_map(|v| v.iter())
            .filter(|(_, v)| v.as_f64().is_some_and(|n| n > 0.0))
            .filter_map(|(k, _)| canonical_lane(k).map(str::to_owned))
            .collect::<Vec<_>>()
    } else {
        vec![queue.to_owned()]
    };
    let mut out = json!({
        "provider": "lolalytics", "championId": champion_id, "patch": page.context["patch"],
        "position": position, "positions": positions, "runePages": runes, "spells": spells,
        "skills": skills, "starter": starter, "boots": boots, "core": core, "late": late,
        "itemPopularity": item_popularity(&data["item"]),
        "tier": tier_from_grade(header["tier"].as_str().unwrap_or("")),
        "games": games, "winRate": win_rate(&header["wr"]), "pickRate": percentage(&header["pr"]),
        "metadata": meta,
    });
    if queue == "ARENA" {
        out["prism"] = json!(rows(&data["prismatic"], 4, 1));
    }
    if queue == "SR" && data["enemy_h"] == json!(["id", "wr", "d1", "d2", "pr", "n"]) {
        let source_lane = header["lane"].as_str().unwrap_or("");
        let matchups: Vec<Value> = data["enemy"][source_lane].as_array().into_iter().flatten()
            .filter_map(|row| {
                let id = row[0].as_i64().filter(|v| *v > 0)?;
                let games = row[5].as_u64().filter(|n| *n >= 100)?;
                Some(json!({ "championId": id, "winRate": win_rate(&row[1]), "games": games,
                    "position": position, "provenance": { "provider": "lolalytics", "patch": page.context["patch"],
                        "queue": queue, "region": meta["region_actual"], "tier": meta["tier_actual"],
                        "endpoint": page.context["path"] } }))
            }).collect();
        out["matchups"] = json!(matchups);
    }
    crate::recommendations::strip_restricted_outcomes(&mut out, queue);
    Ok(out)
}

fn normalize_tier(
    page: &Page,
    queue: &str,
    role: Option<&str>,
    champions: &HashMap<i64, ChampInfo>,
) -> Result<Value> {
    ensure!(
        page.data["queue"] == mode(queue)?.1,
        "lolalytics: tier queue mismatch"
    );
    let roster = page.data["cid"]
        .as_object()
        .filter(|v| !v.is_empty())
        .context("lolalytics: empty roster")?;
    let mut entries = Vec::with_capacity(roster.len());
    for (id, row) in roster {
        let id = id
            .parse::<i64>()
            .context("lolalytics: invalid champion id")?;
        ensure!(id > 0, "lolalytics: invalid champion id");
        let code = row["tier"]
            .as_u64()
            .filter(|n| *n <= 15)
            .context("lolalytics: unknown tier code")?;
        let grade = code
            .checked_sub(1)
            .and_then(|v| GRADES.get(v as usize))
            .copied();
        let position = if queue == "SR" {
            canonical_lane(row["lane"].as_str().unwrap_or(""))
        } else {
            None
        };
        if let Some(role) = role {
            ensure!(
                position == canonical_lane(role),
                "lolalytics: row lane mismatch"
            );
        }
        let name = champions.get(&id).map(|c| c.name.as_str());
        // Rare off-role picks have tier=0 and rank=0. They are not D. The full roster
        // is kept, and the UI and resolver may treat unrated rows separately.
        entries.push(json!({ "championId": id, "name": name, "position": position,
            "tier": grade.and_then(tier_from_grade), "rank": row["rank"],
            "games": row["games"], "winRate": win_rate(&row["wr"]), "pickRate": percentage(&row["pr"]),
            "banRate": percentage(&row["br"]), "metadata": { "grade": grade, "gradeCode": code } }));
    }
    entries.sort_by_key(|v| v["rank"].as_u64().filter(|r| *r > 0).unwrap_or(u64::MAX));
    Ok(json!({ "source": "lolalytics", "queue": queue,
        "position": if queue == "SR" { role.and_then(canonical_lane) } else { None },
        "patch": page.context["patch"], "champions": entries, "metadata": metadata(page, queue)? }))
}

pub(crate) async fn build(
    slug_input: &str,
    champion_id: i64,
    position: &str,
    tier: &str,
    region: &str,
) -> Result<Value> {
    let slug = slug(slug_input)?;
    let upper = position.trim().to_ascii_uppercase();
    let queue = match upper.as_str() {
        "ARAM" => "ARAM",
        "ARENA" => "ARENA",
        "MAYHEM" => bail!("lolalytics: unsupported_context: MAYHEM"),
        _ => "SR",
    };
    let lane = if queue == "SR" { lane(position)? } else { None };
    let mode_path = match queue {
        "ARAM" => "aram/",
        "ARENA" => "arena/",
        _ => "",
    };
    let url = request_url(
        &format!("/lol/{slug}/{mode_path}build/"),
        lane,
        tier,
        region,
    )?;
    let html = fetch(url).await?;
    let page = parse_page(&html, false)?;
    check_context(&page, queue, lane, tier, region)?;
    normalize_build(&page, champion_id, queue)
}

pub(crate) async fn trends(
    slug_input: &str,
    queue: &str,
    region: &str,
    champion_id: Option<i64>,
) -> Result<Value> {
    ensure!(queue == "ARENA", "unsupported: trend mode");
    let slug = slug(slug_input)?;
    let html = fetch(request_url(
        &format!("/lol/{slug}/arena/build/"),
        None,
        "all",
        region,
    )?)
    .await?;
    let page = parse_page(&html, false)?;
    check_context(&page, queue, None, "all", region)?;
    normalize_trends(&page, region, champion_id)
}

fn normalize_trends(page: &Page, region: &str, champion_id: Option<i64>) -> Result<Value> {
    let actual_id = page.context["cid"].as_i64().filter(|id| *id > 0);
    ensure!(
        actual_id.is_some()
            && actual_id == page.data["header"]["cid"].as_i64()
            && champion_id.is_none_or(|id| Some(id) == actual_id),
        "context-mismatch: trend champion"
    );
    let dates = page.data["graph"]["dates"]
        .as_array()
        .context("schema: trend dates")?;
    let mut metrics = Map::new();
    for (source, target) in [("wr", "winRate"), ("pr", "pickRate"), ("br", "banRate")] {
        let points: Vec<Value> = dates
            .iter()
            .enumerate()
            .filter_map(|(i, date)| {
                let date = date.as_str()?;
                let rate = page.data["graph"][source]["all"][i]
                    .as_f64()
                    .filter(|v| v.is_finite() && (0.0..=100.0).contains(v));
                Some(json!({"version":date,"date":date,"rate":rate,"rank":null,
                "games":page.data["graph"]["n"]["all"][i].as_u64()}))
            })
            .collect();
        metrics.insert(target.to_owned(), json!(points));
    }
    ensure!(!dates.is_empty(), "empty: daily trends");
    Ok(
        json!({"status":"available","source":"lolalytics","patch":page.context["patch"],
        "championId":page.context["cid"],"mode":"ARENA","position":null,"seriesKind":"daily","rateUnit":"percent",
        "metrics":metrics,"gameLength":[],"population":null,
        "context":{"championId":page.context["cid"],"mode":"ARENA","queue":"ARENA","role":null,"position":null,"tier":"all","region":region,"patch":page.context["patch"]},
        "sections":{"trends":{"status":"available"}},"metadata":{"population":"all-ranks","smoothing":"none"}}),
    )
}

pub(crate) async fn tier_list(
    queue: &str,
    role: Option<&str>,
    tier: &str,
    region: &str,
    champions: &HashMap<i64, ChampInfo>,
) -> Result<Value> {
    let (mode, _) = mode(queue)?;
    let queue = match mode {
        "aram" => "ARAM",
        "arena" => "ARENA",
        _ => "SR",
    };
    let role = if queue == "SR" {
        lane(role.unwrap_or("ALL"))?
    } else {
        None
    };
    let path = match queue {
        "ARAM" => "/lol/tierlist/aram/",
        "ARENA" => "/lol/tierlist/arena/",
        _ => "/lol/tierlist/",
    };
    let html = fetch(request_url(path, role, tier, region)?).await?;
    let page = parse_page(&html, true)?;
    check_context(&page, queue, role, tier, region)?;
    normalize_tier(&page, queue, role, champions)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: &str = include_str!("fixtures/lolalytics_sr_build.html");
    const ARAM: &str = include_str!("fixtures/lolalytics_aram_build.html");
    const ARENA: &str = include_str!("fixtures/lolalytics_arena_build.html");

    #[test]
    fn actual_arena_items_preserve_purchase_counts_without_item_outcomes() {
        let raw: Value = serde_json::from_str(include_str!(
            "fixtures/provider-lolalytics-diana-arena-live.json"
        ))
        .unwrap();
        let page = Page {
            context: raw["context"].clone(),
            data: raw["data"].clone(),
        };
        let value = normalize_build(&page, 131, "ARENA").unwrap();
        assert_eq!(value["itemPopularity"][0]["id"], 220000);
        assert!((value["itemPopularity"][0]["pickRate"].as_f64().unwrap() - 6.435).abs() < 1e-9);
        assert_eq!(value["itemPopularity"][0]["metric"], "buy-rate");
        assert!(value["core"][0].get("winRate").is_none());
        assert!(value["winRate"].as_f64().is_some());
    }

    #[test]
    fn arena_trends_validate_requested_champion_against_both_source_ids() {
        let raw: Value = serde_json::from_str(include_str!(
            "fixtures/provider-lolalytics-diana-arena-live.json"
        ))
        .unwrap();
        let mut page = Page {
            context: raw["context"].clone(),
            data: raw["data"].clone(),
        };
        assert!(normalize_trends(&page, "GLOBAL", Some(2)).is_err());
        let value = normalize_trends(&page, "GLOBAL", Some(131)).unwrap();
        assert_eq!(value["context"]["tier"], "all");
        assert_eq!(value["metrics"]["winRate"][0]["date"], "2026-09-23");
        page.data["header"]["cid"] = json!(2);
        assert!(normalize_trends(&page, "GLOBAL", Some(131)).is_err());
    }

    #[test]
    fn absent_runes_do_not_discard_real_build_sections() {
        let mut page = parse_page(SR, false).unwrap();
        page.data["summary"] = Value::Null;
        let value = normalize_build(&page, 103, "SR").unwrap();
        assert_eq!(value["runePages"], json!([]));
        assert!(!value["core"].as_array().unwrap().is_empty());
    }

    #[test]
    fn qwik_literals_are_not_references_and_graphs_are_bounded() {
        let pool = vec![json!({"id":"1"}), json!("123")];
        let mut graph = Graph {
            pool: &pool,
            active: HashSet::new(),
            remaining: 10,
        };
        assert_eq!(graph.resolve(0).unwrap()["id"], "123");
        let pool = vec![json!({"loop":"0"})];
        let mut graph = Graph {
            pool: &pool,
            active: HashSet::new(),
            remaining: 10,
        };
        assert!(graph.resolve(0).is_err());
        let pool = vec![json!({"missing":"z"})];
        let mut graph = Graph {
            pool: &pool,
            active: HashSet::new(),
            remaining: 10,
        };
        assert!(graph.resolve(0).is_err());
    }

    #[test]
    fn sr_build_preserves_ids_duplicates_and_partial_skill_order() {
        let page = parse_page(SR, false).unwrap();
        let build = normalize_build(&page, 103, "SR").unwrap();
        assert_eq!(build["position"], "MID");
        assert_eq!(
            build["runePages"][0]["runes"],
            json!([8112, 8139, 8140, 8106])
        );
        assert_eq!(build["runePages"][0]["secondary"], json!([8226, 8210]));
        assert_eq!(build["runePages"][0]["shards"], json!([5005, 5008, 5001]));
        assert!(build["runePages"][0]["winRate"].is_null());
        assert_eq!(build["spells"][0]["ids"], json!([4, 14]));
        assert_eq!(build["starter"][0]["ids"], json!([1056, 2003, 2003]));
        assert_eq!(build["core"][0]["ids"], json!([3118, 3020, 4645]));
        assert_eq!(build["skills"]["priority"], json!(["Q", "W", "E"]));
        assert_eq!(build["skills"]["order"].as_array().unwrap().len(), 15);
        assert_eq!(build["tier"], "A");
        assert_eq!(build["metadata"]["grade"], "A+");
        assert_eq!(build["metadata"]["region_actual"], "GLOBAL");
        assert!(build["matchups"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["position"] == "MID" && m["games"].as_u64().unwrap() >= 100));
        assert!(normalize_build(&page, 62, "SR").is_err());
        assert!(normalize_build(&page, 103, "ARAM").is_err());
    }

    #[test]
    fn supported_modes_do_not_invent_missing_arena_runes_spells_or_priority() {
        let aram = normalize_build(&parse_page(ARAM, false).unwrap(), 103, "ARAM").unwrap();
        assert_eq!(aram["position"], "ARAM");
        assert_eq!(aram["spells"][0]["ids"], json!([4, 32]));
        let arena = normalize_build(&parse_page(ARENA, false).unwrap(), 103, "ARENA").unwrap();
        assert_eq!(arena["position"], "ARENA");
        assert_eq!(arena["runePages"], json!([]));
        assert_eq!(arena["spells"], json!([]));
        assert_eq!(arena["skills"]["priority"], json!([]));
        assert_eq!(arena["core"][0]["ids"], json!([223020, 220004, 220004]));
        assert_eq!(arena["prism"][0]["ids"], json!([447108]));
    }

    #[test]
    fn tier_hydration_contains_full_roster_in_each_queue() {
        let fixtures = [
            ("SR", include_str!("fixtures/lolalytics_sr_tier.html")),
            ("ARAM", include_str!("fixtures/lolalytics_aram_tier.html")),
            ("ARENA", include_str!("fixtures/lolalytics_arena_tier.html")),
        ];
        for (queue, fixture) in fixtures {
            let page = parse_page(fixture, true).unwrap();
            let tier = normalize_tier(&page, queue, None, &HashMap::new()).unwrap();
            let roster = tier["champions"].as_array().unwrap();
            let unique: HashSet<_> = roster
                .iter()
                .map(|v| v["championId"].as_i64().unwrap())
                .collect();
            assert_eq!(unique.len(), 173);
            assert_eq!(roster.len(), 173);
            assert!(unique.contains(&62) && unique.contains(&103) && unique.contains(&950));
            assert_eq!(tier["queue"], queue);
            assert!(roster
                .iter()
                .all(|v| ["S", "A", "B", "C", "D"].contains(&v["tier"].as_str().unwrap())));
        }
    }

    #[test]
    fn role_and_population_filters_are_not_silently_relabelled() {
        let page =
            parse_page(include_str!("fixtures/lolalytics_filtered_tier.html"), true).unwrap();
        check_context(&page, "SR", Some("middle"), "gold", "NA").unwrap();
        assert!(check_context(&page, "SR", Some("middle"), "emerald", "NA").is_err());
        assert!(check_context(&page, "SR", Some("middle"), "gold", "GLOBAL").is_err());
        let tier = normalize_tier(&page, "SR", Some("middle"), &HashMap::new()).unwrap();
        assert_eq!(tier["metadata"]["providerTier"], "gold_plus");
        assert_eq!(tier["metadata"]["population"], 6783901);
        let page = parse_page(include_str!("fixtures/lolalytics_mid_tier.html"), true).unwrap();
        let tier = normalize_tier(&page, "SR", Some("middle"), &HashMap::new()).unwrap();
        let amumu = tier["champions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["championId"] == 32)
            .unwrap();
        assert!(amumu["tier"].is_null());
        assert_eq!(amumu["metadata"]["gradeCode"], 0);
    }

    #[test]
    fn off_role_build_and_source_18_level_order_are_preserved() {
        let mut page = parse_page(
            include_str!("fixtures/lolalytics_support_build.html"),
            false,
        )
        .unwrap();
        let build = normalize_build(&page, 103, "SR").unwrap();
        assert_eq!(build["position"], "SUPPORT");
        assert!(build["tier"].is_null());
        page.data["skill18"] = json!([[213114121242233433u64, 59.7, 57.1, 100602]]);
        assert_eq!(skills(&page.data)["order"].as_array().unwrap().len(), 18);
    }

    #[test]
    fn malformed_or_empty_pages_and_unsupported_modes_fail_closed() {
        for html in [
            "<html>Challenge</html>",
            "<script type=qwik/json>{",
            "<script type='qwik/json'>{\"objs\":[]}</script>",
        ] {
            assert!(parse_page(html, true).is_err());
        }
        let mut page = parse_page(SR, false).unwrap();
        page.data["builtBootSet3"] = json!([]);
        let partial = normalize_build(&page, 103, "SR").unwrap();
        assert!(partial["core"].as_array().unwrap().is_empty());
        assert!(!partial["starter"].as_array().unwrap().is_empty());
        assert!(mode("MAYHEM").is_err());
        assert_eq!(slug("MonkeyKing").unwrap(), "wukong");
        assert_eq!(slug("AurelionSol").unwrap(), "aurelionsol");
        assert_eq!(slug("Kai'Sa").unwrap(), "kaisa");
    }
}
