//! Schema checks and mappings applied to every provider's normalized output.

use super::*;
use serde_json::{json, Value};
use std::collections::HashSet;

const OPGG_REGIONS: [&str; 13] = [
    "GLOBAL", "EUW", "NA", "KR", "EUNE", "JP", "BR", "LAN", "LAS", "OCE", "TR", "RU", "SG",
];

pub(crate) fn normalize_region(r: &Option<String>) -> &'static str {
    match r.as_deref().map(|s| s.trim()) {
        Some(s) => {
            let upper = s.to_ascii_uppercase();
            for &known in &OPGG_REGIONS {
                if known == upper {
                    return known;
                }
            }
            "GLOBAL"
        }
        None => "GLOBAL",
    }
}

pub(super) fn rec_queue(position: &str) -> &str {
    match position {
        "ARAM" | "ARENA" | "MAYHEM" => position,
        "AUTO" | "TOP" | "JUNGLE" | "MID" | "ADC" | "SUPPORT" => "SR",
        _ => "UNKNOWN",
    }
}

/// The display mode for a queue: SR reads as Rift, every other queue keeps
/// its own name as the mode.
fn mode_for_queue(queue: &str) -> &str {
    if queue == "SR" {
        "RIFT"
    } else {
        queue
    }
}

pub(super) fn rec_mode(position: &str) -> &str {
    mode_for_queue(rec_queue(position))
}

pub(super) fn valid_ids(value: &Value, minimum: usize, exact: bool) -> bool {
    value.as_array().is_some_and(|ids| {
        (if exact {
            ids.len() == minimum
        } else {
            ids.len() >= minimum
        }) && ids.iter().all(|id| id.as_i64().is_some_and(|id| id > 0))
    })
}

pub(super) fn section_present(value: &Value, section: &str) -> bool {
    if section == "trends" {
        return value[section]["status"] == "available";
    }
    if section == "skills" {
        return value[section]["priority"].as_array().is_some_and(|ids| {
            ids.len() == 3
                && ["Q", "W", "E"]
                    .iter()
                    .all(|key| ids.iter().any(|id| id == key))
        }) && value[section]["order"].as_array().is_some_and(|order| {
            !order.is_empty()
                && order
                    .iter()
                    .all(|key| matches!(key.as_str(), Some("Q" | "W" | "E" | "R")))
        });
    }
    value[section]
        .as_array()
        .is_some_and(|rows| !rows.is_empty())
}

/// Invalid rows are dropped one by one. Every genuinely compatible section stays
/// usable. Missing runes or trends must not wipe out existing items.
pub(super) fn sanitize_rec(value: &mut Value) -> anyhow::Result<()> {
    anyhow::ensure!(value.is_object(), "schema: no build object");
    if value["patch"].as_str().is_none_or(str::is_empty) {
        value["patch"] = Value::Null;
    }
    for section in ["core", "starter", "boots", "spells", "runePages"] {
        if let Some(rows) = value[section].as_array_mut() {
            rows.retain(|row| match section {
                "core" => valid_ids(&row["ids"], 2, false),
                "spells" => valid_ids(&row["ids"], 2, true),
                "runePages" => {
                    valid_ids(&row["runes"], 4, true)
                        && valid_ids(&row["secondary"], 2, true)
                        && valid_ids(&row["shards"], 3, true)
                }
                _ => valid_ids(&row["ids"], 1, false),
            });
        } else {
            value[section] = json!([]);
        }
    }
    let mut core_sets = HashSet::new();
    if let Some(rows) = value["core"].as_array_mut() {
        rows.retain(|row| core_sets.insert(sorted_ids(&row["ids"])));
    }
    if let Some(ids) = value["late"].as_array_mut() {
        ids.retain(|id| id.as_i64().is_some_and(|id| id > 0));
    } else {
        value["late"] = json!([]);
    }
    if !section_present(value, "skills") {
        value["skills"] = Value::Null;
    }
    if let Some(rows) = value["itemRecommendations"].as_array_mut() {
        rows.retain(|row| {
            row["id"].as_i64().is_some_and(|id| id > 0)
                && matches!(row["tier"].as_str(), Some("S" | "A" | "B" | "C" | "D"))
        });
    }
    anyhow::ensure!(
        REC_SECTIONS
            .iter()
            .any(|section| section_present(value, section))
            || section_present(value, "itemRecommendations"),
        "empty: no usable build sections"
    );
    Ok(())
}

pub(crate) fn patch_number(patch: &str) -> Option<(u32, u32)> {
    let mut parts = patch.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

pub(super) fn source_context(
    value: &Value,
    source: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> Value {
    let queue = rec_queue(position);
    // Adapters report their actual rank and region filters in metadata
    // (tier_actual/region_actual, canonical). When they are missing, the honest
    // population-independent defaults apply: Deeplol is fixed to KR, Blitz builds
    // are unfiltered by rank and region, and widget and SSR sources are global.
    let default_region = match source {
        "deeplol" => "KR",
        "blitz" | "mobalytics" | "lolalytics" => "GLOBAL",
        _ => region,
    };
    let default_tier = match source {
        "blitz" => "all",
        "deeplol" => deeplol_actual_tier(tier),
        _ if queue == "ARENA" => "all",
        _ => tier,
    };
    let actual = |key: &str, metadata_key: &str, fallback: &str| {
        value["context"][key]
            .as_str()
            .or_else(|| value["metadata"][metadata_key].as_str())
            .or_else(|| value[key].as_str())
            .unwrap_or(fallback)
            .to_string()
    };
    json!({
        "championId": value["championId"],
        "mode": rec_mode(position),
        "modeVariant": value["metadata"]["modeVariant"],
        "queue": actual("queue", "queue_actual", queue),
        "position": if queue == "SR" { value["position"].clone() } else { Value::Null },
        "role": if queue == "SR" { value["position"].clone() } else { Value::Null },
        "region": actual("region", "region_actual", default_region),
        "tier": actual("tier", "tier_actual", default_tier),
        "patch": value["patch"],
        "population": value["metadata"]["population"].as_str().unwrap_or(if queue == "SR" { "ranked-solo" } else { queue }),
    })
}

pub(super) fn section_applicable(queue: &str, section: &str) -> bool {
    !((matches!(queue, "ARENA" | "MAYHEM") && section == "runePages")
        || (queue == "ARENA" && section == "spells"))
}

/// What a candidate is scored for: one champion's build, or a whole tier
/// list. A build candidate must be for the requested champion; a tier list
/// carries every champion, so that check does not apply to it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CandidateKind {
    Build,
    TierList,
}

impl CandidateKind {
    pub(super) fn is_tier_list(self) -> bool {
        matches!(self, Self::TierList)
    }
}

// Also applied to stale entries and donor candidates before selection.
pub(super) fn candidate_compatible(value: &Value, requested: &Value, kind: CandidateKind) -> bool {
    if value["context"]["queue"] != requested["queue"] || value.get("fallbackMode").is_some() {
        return false;
    }
    let queue = requested["queue"].as_str().unwrap_or("UNKNOWN");
    if !matches!(queue, "SR" | "ARAM" | "ARENA" | "MAYHEM") {
        return false;
    }
    let mode = mode_for_queue(queue);
    if value["context"]["mode"] != mode {
        return false;
    }
    if kind == CandidateKind::Build
        && (requested["championId"].as_i64().is_none_or(|id| id <= 0)
            || value["championId"] != requested["championId"]
            || value["context"]["championId"] != requested["championId"])
    {
        return false;
    }
    if requested["modeVariant"] != value["context"]["modeVariant"] {
        return false;
    }
    if queue == "SR" {
        let role = requested["position"].as_str();
        if role == Some("AUTO") {
            return value["position"]
                .as_str()
                .is_some_and(|position| OPGG_POSITIONS.contains(&position));
        }
        if role.is_some() && value["context"]["position"] != requested["position"] {
            return false;
        }
    }
    true
}

// Defense in depth: Arena item outcomes and all augment outcomes never leave
// the backend. Champion win rates at the top level and in stats stay valid.
pub(crate) fn strip_restricted_outcomes(value: &mut Value, queue: &str) {
    let keys: &[&str] = if queue == "ARENA" {
        &[
            "starter",
            "boots",
            "core",
            "late",
            "prism",
            "itemPopularity",
            "itemRecommendations",
            "augments",
        ]
    } else {
        &["augments"]
    };
    fn strip(value: &mut Value) {
        match value {
            Value::Object(object) => {
                for key in [
                    "winRate",
                    "win_rate",
                    "wins",
                    "win",
                    "firstPlaceRate",
                    "avgPlacement",
                    "total_place",
                    "first_place",
                ] {
                    object.remove(key);
                }
                for child in object.values_mut() {
                    strip(child);
                }
            }
            Value::Array(rows) => {
                for row in rows {
                    strip(row);
                }
            }
            _ => {}
        }
    }
    for key in keys {
        if let Some(section) = value.get_mut(*key) {
            strip(section);
        }
    }
    if matches!(queue, "ARENA" | "MAYHEM") {
        value["runePages"] = json!([]);
    }
}

pub(super) fn describe_sections(value: &mut Value) {
    let queue = value["context"]["queue"]
        .as_str()
        .unwrap_or("UNKNOWN")
        .to_owned();
    let mut sections = serde_json::Map::new();
    for section in
        REC_SECTIONS
            .into_iter()
            .chain(["itemPopularity", "itemRecommendations", "trends"])
    {
        let state = if !section_applicable(&queue, section) {
            json!({"status":"not-applicable", "reason":"mode-has-no-section"})
        } else if section_present(value, section) {
            json!({"status":if value["stale"] == true { "stale" } else { "available" }})
        } else {
            json!({"status":"unavailable", "reason":if section == "itemPopularity" { "no_item_statistics" } else if section == "trends" { "mode-trends-unavailable" } else { "source-section-empty" }})
        };
        sections.insert(section.to_owned(), state);
    }
    value["sections"] = Value::Object(sections);
}

pub(super) fn rec_complete(value: &Value) -> bool {
    let queue = value["context"]["queue"].as_str().unwrap_or("");
    ["core", "starter", "skills", "spells", "runePages"]
        .iter()
        .filter(|section| section_applicable(queue, section))
        .all(|section| section_present(value, section))
}

pub(super) fn candidate_fresh(value: &Value) -> bool {
    candidate_fresh_at(value, now_secs())
}

pub(super) fn candidate_fresh_at(value: &Value, now: u64) -> bool {
    value["stale"] != true
        && value["fetchedAt"]
            .as_u64()
            .is_some_and(|time| now.saturating_sub(time) < TTL_SECS)
}

pub(super) fn same_population(left: &Value, right: &Value) -> bool {
    population_matches(
        left,
        right,
        &[
            "mode",
            "modeVariant",
            "queue",
            "position",
            "region",
            "tier",
            "population",
        ],
    )
}

/// Patch, champion and the named context fields agree. `same_population`
/// compares every field; a donor in an alt mode relaxes only the rank, so
/// it passes the list without `tier`.
pub(super) fn population_matches(left: &Value, right: &Value, fields: &[&str]) -> bool {
    let patch = patch_number(left["context"]["patch"].as_str().unwrap_or(""));
    patch.is_some()
        && patch == patch_number(right["context"]["patch"].as_str().unwrap_or(""))
        && left["championId"].as_i64().is_some_and(|id| id > 0)
        && left["championId"] == right["championId"]
        && fields
            .iter()
            .all(|key| left["context"][key] == right["context"][key])
}

/// Provider slugs: the lowercase Data-Dragon ID plus known deviations.
/// Candidates are tried in order; a 404 moves on to the next one.
pub(super) fn slug_candidates(slug: &str) -> Vec<String> {
    let s = slug.to_lowercase();
    let mut c = vec![s.clone()];
    match s.as_str() {
        "monkeyking" => c.push("wukong".into()),
        "renataglasc" => c.insert(0, "renata".into()),
        _ => {}
    }
    c
}

pub(super) fn rate_value(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

// The canonical tier value from the UI (gold|platinum|emerald|diamond|master|
// grandmaster|challenger|all) is mapped to each provider's own format. Unknown
// tier strings fall back to Emerald+ (the ranked solo/duo focus) instead of
// failing. Where a provider lacks a bucket, the nearest supported one is used,
// as documented per function.
//
// Rank order (ascending): gold < platinum < emerald < diamond < master <
// grandmaster < challenger. A "+" bucket means that rank and above.
pub(super) fn opgg_tier(t: &str) -> &'static str {
    // op.gg has its own bucket for every SR rank, including separate
    // Grandmaster and Challenger filters, so no downgrade is needed.
    match t {
        "all" => "all",
        "gold" => "gold_plus",
        "platinum" => "platinum_plus",
        "diamond" => "diamond_plus",
        "master" => "master_plus",
        "grandmaster" => "grandmaster",
        "challenger" => "challenger",
        _ => "emerald_plus",
    }
}

pub(super) fn blitz_tier(t: &str) -> &'static str {
    match t {
        // blitz has no real "all" bucket for solo queue builds and no ranks below
        // Platinum, so gold, platinum and all all map to Platinum+ (the widest
        // bucket available).
        "all" | "platinum" | "gold" => "PLATINUM+",
        "diamond" => "DIAMOND+",
        // blitz has no separate Grandmaster or Challenger filter, so the highest
        // bucket available is Master+.
        "master" | "grandmaster" | "challenger" => "MASTER+",
        _ => "EMERALD+",
    }
}

pub(super) fn deeplol_tier(t: &str) -> &'static str {
    match t {
        // "All" switches this API to the ARAM bucket. For SR, Emerald+ is the
        // widest verified bucket. The origin names emerald explicitly, never the
        // requested gold value.
        "all" | "gold" => "Emerald+",
        "platinum" => "Platinum+",
        "diamond" => "Diamond+",
        // deeplol has no separate Grandmaster or Challenger filter, so the
        // highest bucket available is Master+.
        "master" | "grandmaster" | "challenger" => "Master+",
        _ => "Emerald+",
    }
}

/// The canonical Deeplol rank that the requested bucket actually resolves to.
/// gold and all resolve to Emerald+, so the origin must say emerald, never gold.
pub(super) fn deeplol_actual_tier(tier: &str) -> &'static str {
    match deeplol_tier(tier) {
        "Emerald+" => "emerald",
        "Platinum+" => "platinum",
        "Diamond+" => "diamond",
        "Master+" => "master",
        _ => "emerald",
    }
}

pub(super) fn ids_vec(v: &Value) -> Vec<i64> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    x.as_i64()
                        .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The item IDs of a row in sorted order: the identity of an item set,
/// independent of the order it was bought in.
pub(super) fn sorted_ids(v: &Value) -> Vec<i64> {
    let mut ids = ids_vec(v);
    ids.sort_unstable();
    ids
}

/// Appends the IDs that are not already present, preserving first-seen order.
pub(super) fn append_unique_ids(target: &mut Vec<i64>, ids: Vec<i64>) {
    for id in ids {
        if !target.contains(&id) {
            target.push(id);
        }
    }
}

/// How many entries the favored/counters shortlists keep.
pub(super) const MATCHUP_TOP_N: usize = 8;

/// The top `MATCHUP_TOP_N` rows by win rate. Sorting references keeps the
/// stable tie order of the input without cloning the whole list first.
pub(super) fn top_by_win_rate(rows: &[Value], descending: bool) -> Vec<Value> {
    let mut ranked: Vec<&Value> = rows.iter().collect();
    ranked.sort_by(|a, b| {
        if descending {
            rate_value(&b["winRate"]).total_cmp(&rate_value(&a["winRate"]))
        } else {
            rate_value(&a["winRate"]).total_cmp(&rate_value(&b["winRate"]))
        }
    });
    ranked.into_iter().take(MATCHUP_TOP_N).cloned().collect()
}

/// Escapes the "+" of a provider tier bucket for use in a query string.
pub(super) fn plus_escaped(tier: &str) -> String {
    tier.replace('+', "%2B")
}

/// 1/2/3/4 -> Q/W/E/R
pub(crate) fn skill_letter(n: i64) -> &'static str {
    match n {
        1 => "Q",
        2 => "W",
        3 => "E",
        4 => "R",
        _ => "?",
    }
}

/// Tier letter → sort rank (S < A < B < C < D). Unknown tiers sort last, so
/// an unrated row never outranks a rated one.
pub(crate) fn tier_rank(tier: &str) -> u8 {
    match tier {
        "S" => 0,
        "A" => 1,
        "B" => 2,
        "C" => 3,
        "D" => 4,
        _ => 9,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// Partial responses keep their valid sections. A fully empty response is
    /// not a successful build.
    #[test]
    fn sanitize_rec_drops_invalid_rows_and_rejects_empty_results() {
        let mut partial = json!({
            "provider": "x", "patch": "16.17", "position": "MID",
            "runePages": [{ "runes": [1,2,3], "secondary": [4,5], "shards": [6,7,8] },
                          { "runes": [1,2,3,0], "secondary": [4,5], "shards": [6,7,8] }],
            "spells": [{ "ids": [4, 7] }, { "ids": [4] }],
            "core": [{ "ids": [1, 2] }, { "ids": [] }],
            "late": [3, 0, 5]
        });
        sanitize_rec(&mut partial).expect("partial bleibt gültig");
        assert_eq!(partial["runePages"].as_array().unwrap().len(), 0);
        assert_eq!(partial["spells"].as_array().unwrap().len(), 1);
        assert_eq!(partial["core"].as_array().unwrap().len(), 1);
        assert_eq!(partial["late"], json!([3, 5]));

        let mut empty = json!({ "provider": "x", "core": [] });
        assert!(sanitize_rec(&mut empty).is_err());
    }

    #[test]
    fn opgg_tier_mapping() {
        assert_eq!(opgg_tier("gold"), "gold_plus");
        assert_eq!(opgg_tier("platinum"), "platinum_plus");
        assert_eq!(opgg_tier("emerald"), "emerald_plus");
        assert_eq!(opgg_tier("diamond"), "diamond_plus");
        assert_eq!(opgg_tier("master"), "master_plus");
        assert_eq!(opgg_tier("grandmaster"), "grandmaster");
        assert_eq!(opgg_tier("challenger"), "challenger");
        assert_eq!(opgg_tier("all"), "all");
        // Unknown values, including leftover old provider or tier names, fall back to Emerald+
        assert_eq!(opgg_tier("unbekannt"), "emerald_plus");
        assert_eq!(opgg_tier("entfernter-alt-provider"), "emerald_plus");
    }

    #[test]
    fn blitz_tier_mapping() {
        // blitz has no bucket below Platinum and no real "all", so gold, platinum and all map to Platinum+.
        assert_eq!(blitz_tier("gold"), "PLATINUM+");
        assert_eq!(blitz_tier("platinum"), "PLATINUM+");
        assert_eq!(blitz_tier("all"), "PLATINUM+");
        assert_eq!(blitz_tier("emerald"), "EMERALD+");
        assert_eq!(blitz_tier("diamond"), "DIAMOND+");
        assert_eq!(blitz_tier("master"), "MASTER+");
        // No Grandmaster or Challenger filter, so the highest bucket is Master+.
        assert_eq!(blitz_tier("grandmaster"), "MASTER+");
        assert_eq!(blitz_tier("challenger"), "MASTER+");
        // Unknown values fall back to Emerald+.
        assert_eq!(blitz_tier("unbekannt"), "EMERALD+");
    }

    #[test]
    fn deeplol_tier_mapping() {
        assert_eq!(deeplol_tier("all"), "Emerald+");
        // There is no gold bucket, so Emerald+ is the widest SR bucket. Never "All",
        // which switches the API to ARAM. The provenance says emerald.
        assert_eq!(deeplol_tier("gold"), "Emerald+");
        assert_eq!(deeplol_tier("platinum"), "Platinum+");
        assert_eq!(deeplol_tier("emerald"), "Emerald+");
        assert_eq!(deeplol_tier("diamond"), "Diamond+");
        assert_eq!(deeplol_tier("master"), "Master+");
        // No Grandmaster or Challenger filter, so the highest bucket is Master+.
        assert_eq!(deeplol_tier("grandmaster"), "Master+");
        assert_eq!(deeplol_tier("challenger"), "Master+");
        // Unknown values fall back to Emerald+.
        assert_eq!(deeplol_tier("unbekannt"), "Emerald+");
    }

    #[test]
    fn arena_outcomes_are_removed_but_item_pick_rates_and_champion_stats_remain() {
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-opgg-diana-arena-live.json"
        ))
        .unwrap();
        let mut value = opgg_normalize(&raw, "ARENA");
        value["stats"] = json!({"winRate":0.53});
        strip_restricted_outcomes(&mut value, "ARENA");
        for key in ["core", "starter", "boots", "prism", "itemPopularity"] {
            for row in value[key].as_array().unwrap() {
                assert!(row.get("winRate").is_none());
            }
        }
        assert_eq!(value["stats"]["winRate"], 0.53);
        assert_eq!(value["itemPopularity"][0]["id"], 223089);
        assert_eq!(value["itemPopularity"][0]["pickRate"], 0.0846);
    }

    #[test]
    fn mayhem_and_arena_patch_age_and_unknown_patch_are_not_exempt() {
        for mode in ["MAYHEM", "ARENA"] {
            let requested = json!({"championId":131,"queue":mode,"position":mode});
            let mut value = json!({"championId":131,"patch":"16.9","position":mode,"fetchedAt":now_secs(),
                "context":{"championId":131,"queue":mode,"mode":mode,"position":null},"core":[{"ids":[1,2]}]});
            let result = choose_candidate(
                vec![value.clone()],
                &requested,
                CandidateKind::Build,
                Some((16, 19)),
            )
            .unwrap();
            assert_eq!(result["patchStatus"], "stale");
            assert_eq!(
                result["stale"], false,
                "fresh source on older patch is not an offline cache"
            );
            value["patch"] = json!("16.20");
            let ahead = choose_candidate(
                vec![value.clone()],
                &requested,
                CandidateKind::Build,
                Some((16, 19)),
            )
            .unwrap();
            assert_eq!(
                ahead["patchStatus"], "unknown",
                "newer source is neither older nor proven current"
            );
            assert_eq!(ahead["stale"], false);
            value["patch"] = Value::Null;
            assert_eq!(
                choose_candidate(
                    vec![value],
                    &requested,
                    CandidateKind::Build,
                    Some((16, 19))
                )
                .unwrap()["patchStatus"],
                "unknown"
            );
        }
    }

    #[test]
    fn normalize_region_mapping() {
        assert_eq!(normalize_region(&Some("euw".into())), "EUW");
        assert_eq!(normalize_region(&Some("KR".into())), "KR");
        assert_eq!(normalize_region(&Some("na".into())), "NA");
        assert_eq!(normalize_region(&Some("global".into())), "GLOBAL");
        assert_eq!(normalize_region(&Some("unknown_region".into())), "GLOBAL");
        assert_eq!(normalize_region(&None), "GLOBAL");
    }

    #[test]
    fn a_numeric_population_still_matches_the_population_type_of_other_providers() {
        // Some providers write the population as a sample-size number, others
        // as nothing. `population` is the population TYPE compared by
        // `same_population` and `donor_compatible`, so a numeric sample size
        // must fall back to the same type label as a missing population;
        // otherwise candidates of different providers stop filling each
        // other's missing sections.
        let numeric = json!({
            "championId": 103, "patch": "16.17", "position": "MID",
            "context": {}, "metadata": { "population": 12345 }
        });
        let plain = json!({
            "championId": 103, "patch": "16.17", "position": "MID",
            "context": {}, "metadata": {}
        });
        let base = json!({
            "championId": 103,
            "context": source_context(&numeric, "lolalytics", "MID", "emerald", "EUW"),
        });
        let donor = json!({
            "championId": 103,
            "context": source_context(&plain, "mobalytics", "MID", "emerald", "EUW"),
        });
        assert_eq!(base["context"]["population"], json!("ranked-solo"));
        assert!(same_population(&base, &donor));
    }
}
