//! Duo synergies and counters, with the deeplol fallback.

use super::*;
use crate::backend::Backend;
use serde_json::{json, Value};

/// Duo synergies and hard counters. op.gg is primary, the only provider with duo
/// win rates. If op.gg fails, the Deeplol KR matchups from the build payload take
/// over (labeled as context.region "KR"). With no data source at all, only the
/// stale cache remains. The origin is always shown.
pub async fn fetch_synergies(
    backend: &Backend<'_>,
    slug: String,
    position: String,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    let cache = backend.rec_cache;
    let tier = tier.unwrap_or_else(|| "emerald".into());
    let reg = normalize_region(&region);
    let key = format!("syn:{slug}:{position}:{tier}:{reg}");
    // Single-flight, same pattern as fetch_probuilds. The UI path coalesces.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cache_get(cache, &key) {
        return Ok(v);
    }
    match opgg_synergies(&slug, &position, &tier, reg).await {
        Ok(v) => {
            cache_put(cache, key, v.clone());
            Ok(v)
        }
        Err(opgg_error) => {
            // Deeplol KR fallback: the Deeplol path stores matchups under both the requested
            // and the actual position, so this lookup hits after AUTO resolutions too.
            let syn_key = format!("{AUTO_EPOCH}:syn-data:{slug}:{position}:{tier}:{reg}");
            if let Some(mut candidate) = cache_get_stale(cache, &syn_key).filter(|candidate| {
                candidate["matchups"]
                    .as_array()
                    .is_some_and(|rows| !rows.is_empty())
            }) {
                let fresh = candidate_fresh(&candidate);
                candidate["fallbackSource"] = json!("deeplol");
                if let Some(obj) = candidate.as_object_mut() {
                    obj.insert("stale".into(), json!(!fresh));
                }
                return Ok(candidate);
            }
            if let Some(mut stale) = cache_get_stale(cache, &key) {
                if let Some(obj) = stale.as_object_mut() {
                    obj.insert("stale".into(), json!(true));
                }
                return Ok(stale);
            }
            Err(format!("op.gg Synergien: {opgg_error}"))
        }
    }
}

/// Lane matchups with RecCache for the pick advisor (pick_advisor.rs), in the
/// envelope of fetch_synergies; `None` instead of a UI error text. The advisor
/// reads only the matchup lists, so it asks only for the lane's ranked response
/// and never for the duo-synergy page (see `opgg_matchups`). A synergy response
/// of the UI for the same champion, lane, rank and region carries the same
/// lists and is taken first. A missing matchup consensus leaves the candidate
/// score without a meta share.
pub(crate) async fn matchups_cached(
    cache: &RecCache,
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> Option<Value> {
    let synergies_key = format!("syn:{slug}:{position}:{tier}:{region}");
    {
        // A UI fetch of the same synergies still in flight is waited for, so
        // the two paths do not ask for the same lane in parallel.
        let synergies_lock = source_lock(&synergies_key);
        let _guard = synergies_lock.lock().await;
        if let Some(v) = cache_get(cache, &synergies_key) {
            return Some(v);
        }
    }
    // Its own key: an envelope without synergies must never answer the UI's
    // synergy request.
    let key = format!("matchups:{slug}:{position}:{tier}:{region}");
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cache_get(cache, &key) {
        return Some(v);
    }
    match opgg_matchups(slug, position, tier, region).await {
        Ok(v) => {
            cache_put(cache, key, v.clone());
            Some(v)
        }
        Err(_) => cache_get_stale(cache, &key).or_else(|| cache_get_stale(cache, &synergies_key)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_synergies() {
        let v = opgg_synergies("jinx", "ADC", "emerald", "GLOBAL")
            .await
            .expect("Synergien");
        assert!(
            !v["synergies"].as_array().unwrap().is_empty(),
            "keine Synergien"
        );
        assert!(
            !v["counters"].as_array().unwrap().is_empty(),
            "keine Counter"
        );
        assert!(
            v["counters"]
                .as_array()
                .unwrap()
                .iter()
                .all(|counter| counter["position"] == "ADC"),
            "Counter müssen den lane-scoped Endpoint-Kontext erhalten"
        );
    }

    #[test]
    fn synergy_response_matches_frontend_contract() {
        // Data contract with renderSynergies() in ui/main.js and
        // LolData.scopeMatchups() in ui/shared.js. Guards against renames or type
        // changes in the JSON that opgg_synergies() hands over.
        // The raw network test is ignored; this checks the normalized shape only.
        let synergies = json!([{
            "championId": 412, "position": "SUPPORT",
            "winRate": 0.545, "games": 3200
        }]);
        let favored = json!([{
            "championId": 81, "position": "ADC",
            "winRate": 0.583, "games": 2100
        }]);
        let counters = json!([{
            "championId": 236, "position": "ADC",
            "winRate": 0.441, "games": 1900
        }]);
        let out = matchup_envelope(
            "ADC",
            synergies.as_array().unwrap().clone(),
            [
                favored.as_array().unwrap().clone(),
                counters.as_array().unwrap().clone(),
            ]
            .concat(),
        );
        // Envelope: scopeMatchups reads .position, renderSynergies iterates
        // scoped.{synergies,counters}, and the draft board reads .matchups.
        assert!(out["position"].is_string(), "position fehlt/kein String");
        assert!(out["synergies"].is_array(), "synergies fehlt/kein Array");
        assert!(out["favored"].is_array(), "favored fehlt/kein Array");
        assert!(out["counters"].is_array(), "counters fehlt/kein Array");
        assert!(out["matchups"].is_array(), "matchups fehlt/kein Array");
        // Entries: the frontend's normalizeRole() expects item.position as a role
        // string (SUPPORT/ADC/…) and winRate as a fraction from 0 to 1 (pct()).
        for item in out["synergies"].as_array().unwrap() {
            assert!(item["championId"].is_i64(), "championId muss i64 sein");
            assert!(item["position"].is_string(), "position muss String sein");
            let rate = item["winRate"].as_f64().expect("winRate f64");
            assert!((0.0..=1.0).contains(&rate), "winRate Anteil 0..1: {rate}");
            assert!(item["games"].is_i64());
        }
        for item in out["favored"].as_array().unwrap() {
            assert!(item["championId"].is_i64());
            assert!(item["position"].is_string());
            assert!((0.0..=1.0).contains(&item["winRate"].as_f64().unwrap()));
            assert!(item["games"].is_i64());
        }
        for item in out["counters"].as_array().unwrap() {
            assert!(item["championId"].is_i64());
            // Counters keep their lane context. scopeMatchups filters on it strictly,
            // so a missing position silently drops the entry.
            assert!(item["position"].is_string());
            assert!((0.0..=1.0).contains(&item["winRate"].as_f64().unwrap()));
            assert!(item["games"].is_i64());
        }
    }
}
