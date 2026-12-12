//! Bounded snapshot of the already-fetched candidates for the build source
//! comparison (`07-build-source-comparison`): `fetch_recommendations` reads
//! this before `choose_candidate` consumes the candidate list, because after
//! the choice the independent per-provider rows can no longer be rebuilt
//! from the merged answer.
//!
//! A row carries only the candidate's own context labels and the ordered
//! ids of its first valid core build — at most three ids, no rates, no raw
//! provider objects and no additional fetch: the comparison renders from
//! data the resolution already paid for, and opening it never asks a
//! provider again. Region, tier and patch travel as labels of the row; they
//! never gate the comparison (op.gg EUW against Lolalytics GLOBAL is a
//! legitimate pairing). Compatibility itself stays with
//! `candidate_compatible` here and with the core comparison re-check.

use super::*;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Hard bound of the wire rows: at most five unique providers.
pub(super) const MAX_SOURCE_ROWS: usize = 5;
/// The core ids a row may carry: the first picks of the first valid core
/// build, in source order.
const MAX_CORE_IDS: usize = 3;

/// The provider identity of a candidate ("provider", else "source"): the
/// row a comparison entry belongs to. Without a name there is no honest
/// label, so the candidate contributes no row.
fn provider_of(value: &Value) -> Option<String> {
    value
        .get("provider")
        .or_else(|| value.get("source"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|provider| !provider.is_empty())
        .map(str::to_owned)
}

/// The positive ids of the first core row that passes
/// `valid_ids(ids, 2, false)`, in source order, capped at `MAX_CORE_IDS`.
/// A truncated row still names the source's first picks; the comparison
/// compares exactly these bounded prefixes.
fn core_ids(value: &Value) -> Option<Vec<i64>> {
    let rows = value["core"].as_array()?;
    let row = rows.iter().find(|row| valid_ids(&row["ids"], 2, false))?;
    let mut ids: Vec<i64> = row["ids"]
        .as_array()?
        .iter()
        .filter_map(Value::as_i64)
        .filter(|id| *id > 0)
        .collect();
    ids.truncate(MAX_CORE_IDS);
    (!ids.is_empty()).then_some(ids)
}

/// The comparison rows of the candidates that are compatible with
/// `requested` (`candidate_compatible` — champion, mode, variant, queue
/// and the resolved lane; never region, tier or patch), deduplicated by
/// provider in the order the resolver fetched them. A candidate without a
/// valid core build contributes no row.
pub(super) fn source_rows(candidates: &[Value], requested: &Value) -> Vec<Value> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut rows = Vec::new();
    for value in candidates {
        if rows.len() >= MAX_SOURCE_ROWS {
            break;
        }
        if !candidate_compatible(value, requested, CandidateKind::Build) {
            continue;
        }
        let Some(provider) = provider_of(value) else {
            continue;
        };
        if seen.contains(&provider) {
            continue;
        }
        let Some(core) = core_ids(value) else {
            continue;
        };
        seen.insert(provider.clone());
        let context = &value["context"];
        let text = |key: &str| context[key].clone();
        rows.push(json!({
            "provider": provider,
            "championId": context["championId"].clone(),
            "mode": text("mode"),
            "modeVariant": text("modeVariant"),
            "queue": text("queue"),
            // The resolved lane for AUTO, null for modes with no lane.
            "position": text("position"),
            "region": text("region"),
            "tier": text("tier"),
            "patch": value["patch"].clone(),
            // Keep the source timestamp so a resolved comparison can re-evaluate
            // this row when the composed cache is delivered later.
            "fetchedAt": value["fetchedAt"].clone(),
            "stale": !candidate_fresh(value),
            "core": core,
        }));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    use companion_core::rec_model::{
        source_comparison, ComparisonStatus, ComparisonView, RenderCtx,
    };
    use companion_core::shell::Mode;

    fn comparison(value: &Value, mode: Mode) -> ComparisonView {
        source_comparison(
            &RenderCtx {
                assets: &Default::default(),
                db: &Default::default(),
                lang: companion_core::i18n::Lang::En,
                mode,
                rec_pos: value["position"].as_str().unwrap(),
            },
            value,
        )
    }

    #[test]
    fn non_rift_sources_reach_the_comparison_without_a_lane() {
        for (queue, mode, fixture) in [
            (
                "ARAM",
                Mode::Aram,
                include_str!("../fixtures/provider-opgg-diana-aram-live.json"),
            ),
            (
                "ARENA",
                Mode::Arena,
                include_str!("../fixtures/provider-opgg-diana-arena-live.json"),
            ),
            (
                "MAYHEM",
                Mode::Mayhem,
                include_str!("../fixtures/provider-blitz-diana-mayhem-live.json"),
            ),
        ] {
            let raw = serde_json::from_str(fixture).unwrap();
            let (mut value, provider, expected) = if queue == "MAYHEM" {
                (
                    blitz_mayhem_normalize(&raw, 131).unwrap(),
                    "blitz",
                    ComparisonStatus::Empty,
                )
            } else {
                (
                    opgg_normalize(&raw, queue),
                    "opgg",
                    ComparisonStatus::Single,
                )
            };
            value["context"] = source_context(&value, provider, queue, "all", "GLOBAL");
            sanitize_rec(&mut value).unwrap();
            value["fetchedAt"] = json!(now_secs());
            let requested = json!({"championId":131,"mode":queue,"position":queue,"queue":queue,"tier":"all","region":"GLOBAL"});
            let candidates = vec![value];
            let rows = source_rows(&candidates, &requested);
            let mut answer =
                choose_candidate(candidates, &requested, CandidateKind::Build, None).unwrap();
            if !rows.is_empty() {
                answer["sources"] = Value::Array(rows);
            }
            assert_eq!(comparison(&answer, mode).status, expected, "{queue}");
            if queue == "MAYHEM" {
                assert_eq!(answer["core"], json!([]));
                assert!(answer.get("sources").is_none());
            } else {
                assert_eq!(answer["sources"][0].get("position"), Some(&Value::Null));
            }
        }
    }

    fn requested() -> Value {
        json!({"championId":131,"mode":"RIFT","modeVariant":null,"queue":"SR","position":"MID","tier":"emerald","region":"EUW"})
    }

    fn candidate(provider: &str, region: &str, core: &[i64]) -> Value {
        json!({
            "provider": provider, "championId": 131, "patch": "16.19", "position": "MID",
            "context": {"championId":131,"mode":"RIFT","queue":"SR","position":"MID","region":region,"tier":"emerald","patch":"16.19","modeVariant":null,"population":"ranked-solo"},
            "fetchedAt": now_secs(),
            "core": [{ "ids": core, "games": 900 }],
            "starter": [{ "ids": [1001, 1002, 1003, 1004] }],
            "boots": [{ "ids": [3009] }],
            "spells": [{ "ids": [4, 7] }],
            "runePages": [{ "runes": [8112, 8126, 8138, 8143], "secondary": [8106, 8102], "shards": [5008, 5005, 5007] }],
            "skills": { "priority": ["Q","W","E"], "order": ["Q","W","E","R"] },
            "late": [3071, 3156, 3031, 3089]
        })
    }

    #[test]
    fn cached_comparison_expires_a_non_donor_without_aging_the_build() {
        let cache = RecCache::default();
        let request = requested();
        let now = now_secs();
        let mut base = candidate("op.gg", "EUW", &[3071, 3156]);
        base["fetchedAt"] = json!(now);
        let mut other = candidate("lolalytics", "GLOBAL", &[3071, 3156]);
        other["fetchedAt"] = json!(now - TTL_SECS / 2);
        let mut offline = candidate("deeplol", "KR", &[3071, 3031]);
        offline["stale"] = json!(true);
        let candidates = vec![base, other, offline];
        let rows = source_rows(&candidates, &request);
        let mut answer =
            choose_candidate(candidates, &request, CandidateKind::Build, None).unwrap();
        answer["sources"] = Value::Array(rows);
        cache_put_resolved(&cache, "compare".into(), answer);
        let at =
            |time| auto_cached_at(&cache, "compare", &request, CandidateKind::Build, time).unwrap();
        let expires = now + TTL_SECS / 2;
        let before = at(expires - 1);
        let view = comparison(&before, Mode::Rift);
        assert!(view.agree && view.rows[2].stale);
        let after = at(expires);
        let view = comparison(&after, Mode::Rift);
        assert_eq!(view.status, ComparisonStatus::Single);
        assert!(view.rows[1].stale && !view.rows[0].stale);
        assert_eq!(after["fetchedAt"], now);
        assert_eq!(after["stale"], false);
        assert!(after["sources"][1].get("fetchedAt").is_none());
    }

    #[test]
    fn rows_keep_their_own_region_tier_and_patch_labels() {
        let rows = source_rows(
            &[
                candidate("op.gg", "EUW", &[3071, 3156]),
                candidate("lolalytics", "GLOBAL", &[3071, 3031]),
            ],
            &requested(),
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["provider"], "op.gg");
        assert_eq!(rows[0]["region"], "EUW");
        assert_eq!(rows[1]["provider"], "lolalytics");
        assert_eq!(
            rows[1]["region"], "GLOBAL",
            "a foreign population is labeled, not excluded"
        );
        assert_eq!(rows[0]["patch"], "16.19");
        assert_eq!(rows[0]["stale"], false);
    }

    #[test]
    fn core_is_bounded_to_three_ids_and_the_row_is_rate_free() {
        let rows = source_rows(&[candidate("op.gg", "EUW", &[3071, 3156])], &requested());
        assert_eq!(rows[0]["core"], json!([3071, 3156]));

        let rows = source_rows(
            &[candidate("op.gg", "EUW", &[3071, 3156, 3031, 3089])],
            &requested(),
        );
        assert_eq!(
            rows[0]["core"],
            json!([3071, 3156, 3031]),
            "a core row keeps at most three ordered ids"
        );
        let wire = serde_json::to_string(&rows[0]).expect("serializes");
        for forbidden in [
            "winRate",
            "pickRate",
            "games",
            "sections",
            "runePages",
            "spells",
            "skills",
            "starter",
            "boots",
            "late",
            "partial",
        ] {
            assert!(
                !wire.contains(forbidden),
                "no {forbidden} in a source row: {wire}"
            );
        }
    }

    #[test]
    fn incompatible_and_duplicate_candidates_leave_no_row() {
        let mut other_champ = candidate("mobalytics", "GLOBAL", &[3071, 3156]);
        other_champ["championId"] = json!(53);
        other_champ["context"]["championId"] = json!(53);
        let mut other_lane = candidate("deeplol", "KR", &[3071, 3156]);
        other_lane["position"] = json!("TOP");
        other_lane["context"]["position"] = json!("TOP");
        let rows = source_rows(
            &[
                candidate("op.gg", "EUW", &[3071, 3156]),
                candidate("op.gg", "EUW", &[3031, 3089]),
                other_champ,
                other_lane,
            ],
            &requested(),
        );
        assert_eq!(
            rows.len(),
            1,
            "one row per provider, compatible candidates only"
        );
        assert_eq!(
            rows[0]["core"],
            json!([3071, 3156]),
            "the first row of a provider wins"
        );
    }

    #[test]
    fn stale_candidates_stay_visible_with_their_status() {
        let mut stale = candidate("op.gg", "EUW", &[3071, 3156]);
        stale["fetchedAt"] = json!(now_secs().saturating_sub(2 * TTL_SECS));
        let rows = source_rows(&[stale], &requested());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["stale"], true);
        assert_eq!(rows[0]["core"], json!([3071, 3156]));
    }

    #[test]
    fn a_candidate_without_a_valid_core_leaves_no_row() {
        let mut empty = candidate("op.gg", "EUW", &[3071, 3156]);
        empty["core"] = json!([{ "ids": [0, -1] }]);
        assert!(source_rows(&[empty], &requested()).is_empty());

        let mut single = candidate("op.gg", "EUW", &[3071]);
        single["core"] = json!([{ "ids": [3071] }]);
        assert!(
            source_rows(&[single], &requested()).is_empty(),
            "a core build needs at least two ids"
        );
    }
}
