//! Champ-Select Pick-Advisor (Phase 4): „Wen soll ich picken?" — bevor der
//! eigene Pick steht, aus drei Quellen deterministisch kombiniert:
//!
//!   1. Eigene Winrate (SQLite `matches` via rift_champion_performance) — der Pool
//!      sind die selbst gespielten Champions, KEIN Vollkatalog: 160 Champions
//!      mit je einem Provider-Fetch zu bewerten wäre gegen die Scraper-
//!      Ratenlimits unverhältnismäßig; der Advisor empfiehlt aus dem, was der
//!      Spieler kann.
//!   2. Heuristische Matchup-Richtung (draft_intel, offline, Data Dragon).
//!   3. OP.GG-Matchup-Konsens (fetch_synergies-Daten) — nur für die Top-K
//!      der Offline-Wertung (bounded Netzwerk; RecCache deckt Wiederholungen).
//!
//! Read-only wie alles hier: keine LCU-Schreibzugriffe, der Advisor zeigt nur.

use crate::data_dragon::{ChampInfo, ChampMap};
use crate::lock_ext::{LockExt, RwLockExt};
use crate::recommendations::{normalize_region, RecCache};
use crate::state::AppState;
use crate::storage::Storage;
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use tauri::{AppHandle, Manager};

/// Score-Gewichte (Summe 1.0). Startwerte der Phase-4-Abstimmung — bewusst
/// Konstanten ohne Settings-UI; Tuning nach Nutzungsfeedback direkt hier.
const W_OWN: f64 = 0.40;
const W_HEURISTIC: f64 = 0.25;
const W_META: f64 = 0.35;

/// Wieviele Kandidaten nach der Offline-Wertung einen Meta-Fetch bekommen.
const META_TOP_K: usize = 10;

/// Wieviele Vorschläge die Antwort trägt.
const SUGGESTION_LIMIT: usize = 10;

/// Reiner Gesamt-Score eines Kandidaten. Alle Anteile normiert auf [0,1]:
///   * `own_wr` — eigene Winrate; unter 3 Spielen neutral 0.5 (zu wenig Daten).
///   * `heuristic` — Matchup-Score [-1,1] aus draft_intel; `None` (unbekannt)
///     zählt neutral 0.5.
///   * `meta_wr` — eigene op.gg-Winrate gegen die bekannten Gegner; `None`
///     (kein Konsens verfügbar) zählt neutral 0.5.
///
/// Rein und testbar — keinerlei I/O.
pub(crate) fn score_candidate(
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

/// Verdikt-Label aus dem heuristischen Matchup-Score (fürs UI-Chip).
pub(crate) fn heuristic_label(score: Option<f64>) -> &'static str {
    match score {
        Some(s) if s > 0.0 => "FAVORED",
        Some(s) if s < 0.0 => "UNFAVORED",
        Some(_) => "EVEN",
        None => "UNKNOWN",
    }
}

/// Aus einer Synergie-Antwort die eigene mittlere Winrate gegen die BEKANNTEN
/// Gegner ziehen. `matchups` ist die volle lane-gescopte Liste (seit dem
/// Draft-Board), favored/counters die gekappten Top/Bottom-8 — aeltere
/// Cache-Eintraege tragen nur letztere, deshalb bleiben sie als Rueckfall.
/// Ein Gegner zaehlt genau einmal (erste Fundstelle). Fehlt jeder Treffer:
/// `None` (nichts erfinden). Rein und testbar.
pub(crate) fn meta_winrate_vs(synergies: &Value, enemy_ids: &[i64]) -> Option<f64> {
    let mut rates: Vec<f64> = Vec::new();
    let mut seen: Vec<i64> = Vec::new();
    for list in ["matchups", "favored", "counters"] {
        let Some(entries) = synergies[list].as_array() else {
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

/// Kandidat aus der eigenen Historie (Zwischenstand der Bewertung).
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

/// Ordnung der Kandidatenliste: Score absteigend, bei identischem Score
/// aufsteigende champion_id. Der Tie-Break ist keine Kosmetik: die Neutral-
/// Baseline 0.5 ist für neue Champions der Normalfall, und ohne feste
/// Folgeordnung stünde die UI-Liste zufällig je nach DB-Eingangsreihenfolge —
/// und drehte sich nach der Meta-Anreicherung ein zweites Mal sichtbar.
/// Rein und testbar.
fn compare_candidates(a: &Candidate, b: &Candidate) -> std::cmp::Ordering {
    b.score()
        .partial_cmp(&a.score())
        .unwrap_or(std::cmp::Ordering::Equal)
        .then_with(|| a.champion_id.cmp(&b.champion_id))
}

/// Offline-Kandidaten aus aggregierten Rift-Champion-Zeilen + Heuristik bauen. Rein bis auf
/// die ChampMap-Referenz — separat testbar.
fn build_candidates(
    performance: &[Value],
    enemy_ids: &[i64],
    map: &HashMap<i64, ChampInfo>,
) -> Vec<Candidate> {
    // Die Rift-Abfrage liefert genau eine Zeile pro Champion, ohne fremde Modi.
    performance
        .iter()
        .filter_map(|row| {
            let champion_id = row["championId"].as_i64().filter(|id| *id > 0)?;
            let games = row["games"].as_i64().filter(|games| *games > 0)?;
            // Nur vollständig belegte Ergebnisse haben eine gemeinsame WR.
            // Fehlende Ergebnisse sind unbekannt, nicht automatisch Niederlagen.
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

/// Tauri-Command: Top-Pick-Vorschläge für den laufenden Champ Select (vor dem
/// eigenen Pick). `enemy_ids` = bekannte Gegner-Picks; `position`/`tier`/
/// `region` steuern den Meta-Anteil. Antwort:
/// `{ suggestions: [{championId, name, score, ownWinRate, ownGames,
///    metaWinRate?, heuristic}], enemyKnown, poolSize }`
#[tauri::command]
pub async fn get_pick_suggestions(
    app: AppHandle,
    enemy_ids: Vec<i64>,
    position: Option<String>,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    let storage = app.state::<Storage>();
    let app_state = app.state::<AppState>();

    // Eigene puuid aus dem letzten summoner-Event — ohne Account keine Historie.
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

    // Die eigene Rift-Abfrage filtert fremde Modi vor der Champion-Aggregation.
    // LIMIT -1 erhält den ganzen Pool; erst die Bewertung begrenzt Vorschläge.
    let performance = storage.with_connection(|conn| {
        crate::match_history::rift_champion_performance(conn, &puuid, -1)
    })?;
    let enemy_known = !enemy_ids.is_empty();

    let mut candidates = {
        let champs = app.state::<ChampMap>();
        let map = champs.read_recover();
        build_candidates(&performance, &enemy_ids, &map)
    };

    // Offline-Vorwertung: bestimmt, welche Kandidaten den Meta-Fetch wert sind.
    // Tie-Break via champion_id: gleiche Scores (Neutral-Baseline 0.5 ist bei
    // neuen Champions der Normalfall) dürfen nicht von der DB-Eingangsreihen-
    // folge abhängen — deterministische UI-Liste.
    candidates.sort_by(compare_candidates);

    // Meta-Anreicherung (bounded): Top-K nachladen, je Kandidat EIN Synergien-
    // Fetch (RecCache-gedeckt). Nur mit bekannten Gegnern sinnvoll.
    if enemy_known {
        let tier = tier.unwrap_or_else(|| "emerald".into());
        let region_norm = normalize_region(&region).to_string();
        let pos = position.unwrap_or_else(|| "AUTO".into());
        // Slugs vorab sammeln — die ChampMap-Sperre darf NICHT über await leben.
        let slugs: Vec<(usize, String)> = {
            let champs = app.state::<ChampMap>();
            let map = champs.read_recover();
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
        let cache = app.state::<RecCache>();
        // Unabhängige Kandidaten wie beim Ladebildschirm mit höchstens vier
        // Requests anreichern. Der Index hält die Zuordnung trotz anderer
        // Antwortreihenfolge stabil; Fehler bleiben neutrale Meta-Werte.
        let jobs = stream::iter(slugs)
            .map(|(index, slug)| {
                let (cache, pos, tier, region) = (&*cache, &pos, &tier, &region_norm);
                async move {
                    let synergies =
                        crate::recommendations::synergies_cached(cache, &slug, pos, tier, region)
                            .await;
                    (index, synergies)
                }
            })
            .buffer_unordered(4);
        futures_util::pin_mut!(jobs);
        while let Some((index, synergies)) = jobs.next().await {
            if let Some(syn) = synergies {
                candidates[index].meta_wr = meta_winrate_vs(&syn, &enemy_ids);
            }
        }
        // Meta-Anteil kann die Ordnung ändern → final neu sortieren. Gleicher
        // Komparator wie oben: nur so bleibt die Tie-Break-Folge über die
        // Meta-Runde stabil.
        candidates.sort_by(compare_candidates);
    }

    let suggestions: Vec<Value> = {
        let champs = app.state::<ChampMap>();
        let map = champs.read_recover();
        candidates
            .iter()
            .take(SUGGESTION_LIMIT)
            .map(|c| {
                let mut m = serde_json::Map::new();
                m.insert("championId".into(), json!(c.champion_id));
                if let Some(info) = map.get(&c.champion_id) {
                    m.insert("name".into(), json!(info.name));
                }
                m.insert("score".into(), json!((c.score() * 1000.0).round() / 1000.0));
                if let Some(wr) = c.own_wr {
                    m.insert("ownWinRate".into(), json!((wr * 1000.0).round() / 1000.0));
                }
                m.insert("ownGames".into(), json!(c.games));
                m.insert("ownWins".into(), json!(c.wins));
                if let Some(meta) = c.meta_wr {
                    m.insert(
                        "metaWinRate".into(),
                        json!((meta * 1000.0).round() / 1000.0),
                    );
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

// ---- Tests (reine Wertung, kein I/O) --------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_candidate_neutral_baseline_is_half() {
        // Alles unbekannt/zu dünn ⇒ jeder Anteil neutral 0.5 ⇒ Gesamt 0.5.
        let score = score_candidate(None, 0, None, None);
        assert!((score - 0.5).abs() < 1e-9);
        // Unter 3 Spielen zählt die eigene WR nicht (Vertrauensschwelle).
        let thin = score_candidate(Some(1.0), 2, None, None);
        assert!((thin - 0.5).abs() < 1e-9);
    }

    #[test]
    fn score_candidate_orders_better_candidates_higher() {
        // Starke eigene WR + gutes Matchup + Meta-Konsens schlägt Neutral.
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
                // Duplikat von favored[0] — darf NICHT doppelt zählen.
                { "championId": 1, "winRate": 0.6, "games": 100 },
                { "championId": 3, "winRate": 0.4, "games": 100 },
            ],
        });
        // Gegner 1 + 3 bekannt: Mittel aus 0.6 und 0.4 = 0.5.
        let rate = meta_winrate_vs(&syn, &[1, 3]).unwrap();
        assert!((rate - 0.5).abs() < 1e-9);
        // Kein Gegner in den Listen ⇒ None (nichts erfinden).
        assert!(meta_winrate_vs(&syn, &[99]).is_none());
        // Leere Antwort ⇒ None.
        assert!(meta_winrate_vs(&json!({}), &[1]).is_none());
    }

    #[test]
    fn meta_winrate_reads_full_matchup_list_before_truncated_sides() {
        // Gegner 7 steht NUR in der vollen Lane-Liste (typischer Fall: weder
        // Top- noch Bottom-8). Vorher: None trotz vorhandener Daten.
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
        // Erste Fundstelle gewinnt: Gegner 1 zaehlt mit 0.61 aus matchups,
        // nicht noch einmal mit 0.6 aus favored.
        let rate = meta_winrate_vs(&syn, &[1]).unwrap();
        assert!((rate - 0.61).abs() < 1e-9);
    }

    #[test]
    fn equal_scores_order_by_champion_id_regardless_of_input() {
        // Zwei Neutral-Kandidaten (Score 0.5, der Normalfall für neue
        // Champions) müssen immer in aufsteigender champion_id erscheinen —
        // egal in welcher Reihenfolge build_candidates liefert und egal ob
        // vor oder nach der Meta-Anreicherung sortiert wird.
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
        // Identischer Komparator an beiden sort_by-Stellen ⇒ nach der Meta-
        // Runde dreht sich die Folge gleicher Scores nicht mehr um.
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
