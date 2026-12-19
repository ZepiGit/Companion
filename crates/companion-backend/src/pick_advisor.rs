//! Champ-select pick advisor: which champion to pick before the player's own pick
//! is locked. It combines three sources deterministically:
//!
//!   1. Own winrate (SQLite `matches` via rift_champion_performance). The pool is
//!      the champions the player has played, not the full roster. Scoring 160
//!      champions with one provider fetch each would exceed the scraper rate
//!      limits, so the advisor recommends from what the player can play.
//!   2. Heuristic matchup direction (draft_intel, offline, Data Dragon).
//!   3. OP.GG matchup consensus (the lane matchups of the fetch_synergies
//!      envelope), only for the top K of the offline ranking. Bounded network
//!      use; RecCache covers repeats.
//!
//! Read-only like the rest of this module: no LCU writes, the advisor only displays.

use crate::backend::Backend;
use crate::data_dragon::ChampInfo;
use crate::lock_ext::{LockExt, RwLockExt};
use crate::recommendations::normalize_region;
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Score weights, summing to 1.0. Constants on purpose, with no settings UI.
/// Tune them here based on usage feedback.
const W_OWN: f64 = 0.40;
const W_HEURISTIC: f64 = 0.25;
const W_META: f64 = 0.35;

/// Number of candidates that get a meta fetch after the offline ranking.
const META_TOP_K: usize = 10;

/// Number of suggestions the response returns.
const SUGGESTION_LIMIT: usize = 10;

/// Total score of a candidate. Each part is normalized to [0, 1]:
///   * `own_wr`: own winrate. Under 3 games it counts as neutral 0.5 (too little data).
///   * `heuristic`: matchup score in [-1, 1] from draft_intel. `None` (unknown)
///     counts as neutral 0.5.
///   * `meta_wr`: own op.gg winrate against the known enemies. `None` (no consensus
///     available) counts as neutral 0.5.
///
/// Pure and testable: no I/O.
fn score_candidate(
    own_wr: Option<f64>,
    own_games: i64,
    heuristic: Option<f64>,
    meta_wr: Option<f64>,
) -> f64 {
    let own_norm = match own_wr {
        Some(wr) if own_games >= 3 => wr.clamp(0.0, 1.0),
        _ => 0.5,
    };
    let heur_norm = heuristic.map_or(0.5, |h| ((h.clamp(-1.0, 1.0)) + 1.0) / 2.0);
    let meta_norm = meta_wr.map_or(0.5, |wr| wr.clamp(0.0, 1.0));
    W_OWN * own_norm + W_HEURISTIC * heur_norm + W_META * meta_norm
}

/// Rounds to three decimals for the response payload. Scores and winrates in
/// this response carry no more precision than that.
fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Verdict label for the UI chip, derived from the heuristic matchup score.
fn heuristic_label(score: Option<f64>) -> &'static str {
    match score {
        Some(s) if s > 0.0 => "FAVORED",
        Some(s) if s < 0.0 => "UNFAVORED",
        Some(_) => "EVEN",
        None => "UNKNOWN",
    }
}

/// Averages the own winrate against the known enemies from a matchup envelope.
/// `matchups` is the full lane-scoped list. `favored` and `counters` are the
/// capped top and bottom 8. Older cache entries only carry those two, so they
/// remain as a fallback. Each enemy counts once, using its first match. Returns
/// `None` when no enemy matches, rather than inventing a value.
pub(crate) fn meta_winrate_vs(envelope: &Value, enemy_ids: &[i64]) -> Option<f64> {
    let mut rates: Vec<f64> = Vec::new();
    let mut seen: Vec<i64> = Vec::new();
    for list in ["matchups", "favored", "counters"] {
        let Some(entries) = envelope[list].as_array() else {
            continue;
        };
        for entry in entries {
            let Some(id) = entry["championId"].as_i64() else {
                continue;
            };
            if !enemy_ids.contains(&id) || seen.contains(&id) {
                continue;
            }
            if let Some(rate) = entry["winRate"].as_f64() {
                rates.push(rate);
                seen.push(id);
            }
        }
    }
    if rates.is_empty() {
        None
    } else {
        Some(rates.iter().sum::<f64>() / rates.len() as f64)
    }
}

/// A champion candidate built from the player's own history, updated while scoring.
struct Candidate {
    champion_id: i64,
    games: i64,
    wins: Option<i64>,
    own_wr: Option<f64>,
    heuristic: Option<f64>,
    meta_wr: Option<f64>,
}

impl Candidate {
    fn score(&self) -> f64 {
        score_candidate(self.own_wr, self.games, self.heuristic, self.meta_wr)
    }
}

/// Orders candidates by score, descending, then by ascending champion_id on ties.
/// The tie-break matters: the neutral baseline of 0.5 is the normal case for new
/// champions. Without a fixed order, the list would depend on the DB row order
/// and could flip again after the meta enrichment.
fn compare_candidates(a: &Candidate, b: &Candidate) -> std::cmp::Ordering {
    b.score()
        .partial_cmp(&a.score())
        .unwrap_or(std::cmp::Ordering::Equal)
        .then_with(|| a.champion_id.cmp(&b.champion_id))
}

/// Builds offline candidates from aggregated Rift champion rows plus the heuristic.
/// Pure apart from the ChampMap reference, so it can be tested on its own.
fn build_candidates(
    performance: &[Value],
    enemy_ids: &[i64],
    map: &HashMap<i64, ChampInfo>,
) -> Vec<Candidate> {
    // The Rift query returns exactly one row per champion, with no other modes.
    performance
        .iter()
        .filter_map(|row| {
            let champion_id = row["championId"].as_i64().filter(|id| *id > 0)?;
            let games = row["games"].as_i64().filter(|games| *games > 0)?;
            // A winrate exists only when every result is filled in. Missing results
            // are unknown, not losses.
            let wins = row["wins"]
                .as_i64()
                .filter(|wins| (0..=games).contains(wins))
                .filter(|_| row["resultGames"].as_i64() == Some(games));
            Some(Candidate {
                champion_id,
                games,
                wins,
                own_wr: wins.map(|wins| wins as f64 / games as f64),
                heuristic: crate::draft_intel::advisor_matchup_score(champion_id, enemy_ids, map),
                meta_wr: None,
            })
        })
        .collect()
}

/// Command: top pick suggestions for the current champ select, before the
/// player's own pick. `enemy_ids` lists the known enemy picks. `position`, `tier`,
/// and `region` control the meta share. Response shape:
/// `{ suggestions: [{championId, name, score, ownWinRate, ownGames,
///    metaWinRate?, heuristic}], enemyKnown, poolSize }`
pub(crate) async fn get_pick_suggestions(
    backend: &Backend<'_>,
    enemy_ids: Vec<i64>,
    position: Option<String>,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    let storage = backend.storage;
    let app_state = backend.state;

    // Take the player's puuid from the last summoner event. Without an account there is no history.
    let puuid = {
        let runtime = app_state.runtime.lock_recover();
        runtime
            .summoner
            .as_ref()
            .and_then(|s| s["puuid"].as_str().map(String::from))
    }
    .unwrap_or_default();
    if puuid.is_empty() {
        return Err("Kein eingeloggter Account bekannt".into());
    }

    // The Rift query filters out other modes before champions are aggregated.
    // LIMIT -1 keeps the whole pool. Only the scoring limits the suggestions.
    let performance = storage.with_connection(|conn| {
        crate::match_history::rift_champion_performance(conn, &puuid, -1)
    })?;
    let enemy_known = !enemy_ids.is_empty();

    if !performance.is_empty() {
        crate::data_dragon::ensure(backend).await;
    }
    let mut candidates = {
        let map = backend.champions.read_recover();
        build_candidates(&performance, &enemy_ids, &map)
    };

    // Offline pre-ranking decides which candidates are worth a meta fetch.
    // Ties break on champion_id. Equal scores are the normal case for new champions,
    // and they must not depend on DB row order.
    candidates.sort_by(compare_candidates);

    // Meta enrichment (bounded): fetch the top K, one matchup fetch per candidate
    // (covered by RecCache). Only useful with known enemies.
    if enemy_known {
        let tier = tier.unwrap_or_else(|| "emerald".into());
        let region_norm = normalize_region(&region).to_string();
        let pos = position.unwrap_or_else(|| "AUTO".into());
        // Collect the slugs first. The ChampMap lock must NOT be held across an await.
        let slugs: Vec<(usize, String)> = {
            let map = backend.champions.read_recover();
            candidates
                .iter()
                .take(META_TOP_K)
                .enumerate()
                .filter_map(|(i, c)| {
                    map.get(&c.champion_id)
                        .filter(|info| !info.slug.is_empty())
                        .map(|info| (i, info.slug.clone()))
                })
                .collect()
        };
        let cache = backend.rec_cache;
        // Reads the persisted cache file off this thread on the first use.
        cache.ensure_loaded_async().await;
        // Enrich independent candidates with at most four requests in flight. The
        // index keeps each result matched to its candidate when responses arrive out
        // of order. Failed fetches stay as neutral meta values.
        let jobs = stream::iter(slugs)
            .map(|(index, slug)| {
                let (cache, pos, tier, region) = (cache, &pos, &tier, &region_norm);
                async move {
                    let matchups =
                        crate::recommendations::matchups_cached(cache, &slug, pos, tier, region)
                            .await;
                    (index, matchups)
                }
            })
            .buffer_unordered(4);
        futures_util::pin_mut!(jobs);
        while let Some((index, matchups)) = jobs.next().await {
            if let Some(matchups) = matchups {
                candidates[index].meta_wr = meta_winrate_vs(&matchups, &enemy_ids);
            }
        }
        // The meta share can change the order, so sort again. Use the same comparator
        // as above. Only then does the tie-break order stay stable after the meta round.
        candidates.sort_by(compare_candidates);
    }

    let suggestions: Vec<Value> = {
        let map = backend.champions.read_recover();
        candidates
            .iter()
            .take(SUGGESTION_LIMIT)
            .map(|c| {
                let mut m = serde_json::Map::new();
                m.insert("championId".into(), json!(c.champion_id));
                if let Some(info) = map.get(&c.champion_id) {
                    m.insert("name".into(), json!(info.name));
                }
                m.insert("score".into(), json!(round3(c.score())));
                if let Some(wr) = c.own_wr {
                    m.insert("ownWinRate".into(), json!(round3(wr)));
                }
                m.insert("ownGames".into(), json!(c.games));
                m.insert("ownWins".into(), json!(c.wins));
                if let Some(meta) = c.meta_wr {
                    m.insert("metaWinRate".into(), json!(round3(meta)));
                }
                m.insert("heuristic".into(), json!(heuristic_label(c.heuristic)));
                Value::Object(m)
            })
            .collect()
    };

    Ok(json!({
        "suggestions": suggestions,
        "enemyKnown": enemy_known,
        "poolSize": candidates.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_candidate_neutral_baseline_is_half() {
        // Everything unknown or too thin: each part is neutral 0.5, so the total is 0.5.
        let score = score_candidate(None, 0, None, None);
        assert!((score - 0.5).abs() < 1e-9);
        // Under 3 games the own winrate is ignored (confidence threshold).
        let thin = score_candidate(Some(1.0), 2, None, None);
        assert!((thin - 0.5).abs() < 1e-9);
    }

    #[test]
    fn score_candidate_orders_better_candidates_higher() {
        // A strong own winrate, a good matchup, and meta consensus beat the neutral score.
        let strong = score_candidate(Some(0.62), 25, Some(0.5), Some(0.55));
        let neutral = score_candidate(None, 0, None, None);
        let weak = score_candidate(Some(0.38), 25, Some(-0.5), Some(0.44));
        assert!(strong > neutral, "{strong} > {neutral}");
        assert!(neutral > weak, "{neutral} > {weak}");
    }

    #[test]
    fn score_candidate_clamps_out_of_range_inputs() {
        let clamped = score_candidate(Some(1.5), 10, Some(3.0), Some(-0.2));
        // own 1.0 * 0.4 + heur 1.0 * 0.25 + meta 0.0 * 0.35 = 0.65
        assert!((clamped - 0.65).abs() < 1e-9);
    }

    #[test]
    fn heuristic_labels_match_verdict_semantics() {
        assert_eq!(heuristic_label(Some(0.5)), "FAVORED");
        assert_eq!(heuristic_label(Some(-0.5)), "UNFAVORED");
        assert_eq!(heuristic_label(Some(0.0)), "EVEN");
        assert_eq!(heuristic_label(None), "UNKNOWN");
    }

    #[test]
    fn meta_winrate_only_counts_known_enemies_once() {
        let syn = json!({
            "favored": [
                { "championId": 1, "winRate": 0.6, "games": 100 },
                { "championId": 2, "winRate": 0.55, "games": 100 },
            ],
            "counters": [
                // Duplicate of favored[0]. It must NOT count twice.
                { "championId": 1, "winRate": 0.6, "games": 100 },
                { "championId": 3, "winRate": 0.4, "games": 100 },
            ],
        });
        // Enemies 1 and 3 are known: the mean of 0.6 and 0.4 is 0.5.
        let rate = meta_winrate_vs(&syn, &[1, 3]).unwrap();
        assert!((rate - 0.5).abs() < 1e-9);
        // No enemy in the lists means None, not an invented value.
        assert!(meta_winrate_vs(&syn, &[99]).is_none());
        // An empty response means None.
        assert!(meta_winrate_vs(&json!({}), &[1]).is_none());
    }

    #[test]
    fn meta_winrate_reads_full_matchup_list_before_truncated_sides() {
        // Enemy 7 appears only in the full lane list, not in the top or bottom 8.
        let syn = json!({
            "matchups": [
                { "championId": 7, "winRate": 0.52, "games": 900 },
                { "championId": 1, "winRate": 0.61, "games": 100 },
            ],
            "favored": [{ "championId": 1, "winRate": 0.6, "games": 100 }],
            "counters": [],
        });
        let rate = meta_winrate_vs(&syn, &[7]).unwrap();
        assert!((rate - 0.52).abs() < 1e-9);
        // The first match wins: enemy 1 counts with 0.61 from matchups, not again with 0.6 from favored.
        let rate = meta_winrate_vs(&syn, &[1]).unwrap();
        assert!((rate - 0.61).abs() < 1e-9);
    }

    #[test]
    fn equal_scores_order_by_champion_id_regardless_of_input() {
        // Two neutral candidates (score 0.5, the normal case for new champions) must
        // always appear in ascending champion_id. That holds whatever order
        // build_candidates returns and whether or not the sort runs before the meta enrichment.
        let mut ascending = build_candidates(
            &[
                json!({ "championId": 103, "games": 2, "wins": 1, "resultGames": 2 }),
                json!({ "championId": 22, "games": 2, "wins": 1, "resultGames": 2 }),
            ],
            &[],
            &HashMap::new(),
        );
        let mut descending = build_candidates(
            &[
                json!({ "championId": 22, "games": 2, "wins": 1, "resultGames": 2 }),
                json!({ "championId": 103, "games": 2, "wins": 1, "resultGames": 2 }),
            ],
            &[],
            &HashMap::new(),
        );
        for list in [&mut ascending, &mut descending] {
            list.sort_by(compare_candidates);
            assert_eq!(
                list.iter().map(|c| c.champion_id).collect::<Vec<_>>(),
                vec![22, 103],
                "Gleiche Scores ⇒ aufsteigende champion_id, unabhängig von der Eingangsreihenfolge"
            );
        }
        // Both sort_by calls use the same comparator, so equal scores keep their order after the meta round.
        let neutral = score_candidate(None, 0, None, None);
        assert_eq!(
            compare_candidates(
                &Candidate {
                    champion_id: 22,
                    games: 0,
                    wins: None,
                    own_wr: None,
                    heuristic: None,
                    meta_wr: Some(0.5)
                },
                &Candidate {
                    champion_id: 103,
                    games: 0,
                    wins: None,
                    own_wr: None,
                    heuristic: None,
                    meta_wr: None
                },
            ),
            std::cmp::Ordering::Less
        );
        assert!((ascending[0].score() - neutral).abs() < 1e-9);
    }

    #[test]
    fn aggregated_rift_rows_populate_and_rank_the_champion_pool() {
        let performance = [
            json!({"championId":103,"games":40,"wins":18,"resultGames":40}),
            json!({"championId":22,"games":10,"wins":8,"resultGames":10}),
        ];
        let mut candidates = build_candidates(&performance, &[], &HashMap::new());
        candidates.sort_by(compare_candidates);
        assert_eq!(
            candidates.iter().map(|c| c.champion_id).collect::<Vec<_>>(),
            vec![22, 103]
        );
        assert_eq!(candidates[0].games, 10);
        assert_eq!(candidates[0].wins, Some(8));
        assert_eq!(candidates[0].own_wr, Some(0.8));
        assert_eq!(candidates[1].games, 40);
        assert_eq!(candidates[1].wins, Some(18));
        assert_eq!(candidates[1].own_wr, Some(0.45));
    }

    #[test]
    fn incomplete_or_invalid_results_remain_unknown_not_losses() {
        let cases = [
            json!({"games":12,"wins":null,"resultGames":10}),
            json!({"games":12,"wins":8,"resultGames":10}),
            json!({"games":12,"wins":8}),
            json!({"games":12,"wins":8,"resultGames":13}),
            json!({"games":12,"wins":null,"resultGames":12}),
            json!({"games":12,"wins":-1,"resultGames":12}),
            json!({"games":12,"wins":13,"resultGames":12}),
        ];
        for mut row in cases {
            row["championId"] = json!(103);
            let performance = [
                row,
                json!({"championId":222,"games":10,"wins":0,"resultGames":10}),
                json!({"championId":22,"games":10,"wins":10,"resultGames":10}),
            ];
            let mut candidates = build_candidates(&performance, &[], &HashMap::new());
            candidates.sort_by(compare_candidates);
            assert_eq!(
                candidates.iter().map(|c| c.champion_id).collect::<Vec<_>>(),
                vec![22, 103, 222],
                "Unknown results must rank neutrally, not as wins or losses: {}",
                performance[0]
            );
            assert_eq!(candidates[0].own_wr, Some(1.0));
            assert_eq!(candidates[1].games, 12);
            assert_eq!(candidates[1].wins, None);
            assert_eq!(candidates[1].own_wr, None);
            assert_eq!(candidates[2].own_wr, Some(0.0));
        }
    }
}
