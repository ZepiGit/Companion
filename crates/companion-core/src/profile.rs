//! Profile helpers from the top level of `ui/profile-view.js` plus the recap
//! aggregation of `ui/main.js:874` (`profileRecap`) and the compact number
//! format they use.
//!
//! Pure data derivations, no DOM, no clock: `seed_rank_history_from_ranked`
//! takes the capture instant as a parameter (the JS reads `Date.now()`), and
//! everything the JS derives through `LolData.normalizeContext(m)` arrives as
//! an explicit argument instead — the shared context rules are the `context`
//! module's contract, so this port takes the caller's `mode` and never
//! duplicates them. Unknown stays unknown: missing or negative stats are
//! `None`, never a best guess.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The JS reads `m.win` as `typeof m.win === "boolean"`; anything else (null,
/// strings, numbers) means "no result". Deserialisation stays lenient so the
/// golden rows can carry those shapes.
fn lenient_bool<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match Value::deserialize(deserializer)? {
        Value::Bool(win) => Some(win),
        _ => None,
    })
}

// ---- scalar guards ---------------------------------------------------------

/// ui/profile-view.js:591 `profileNumber`: finite and non-negative, else
/// unknown. JSON cannot carry NaN or Infinity, so the fail-closed matrix for
/// those lives in the tests.
pub fn profile_number(value: f64) -> Option<f64> {
    if value.is_finite() && value >= 0.0 {
        Some(value)
    } else {
        None
    }
}

/// ui/profile-view.js:612 `profileDurationMinutes`: only 1 min to 3 h carry a
/// rate.
pub fn profile_duration_minutes(seconds: f64) -> Option<f64> {
    profile_number(seconds)
        .filter(|_| (60.0..=10800.0).contains(&seconds))
        .map(|s| s / 60.0)
}

/// A complete (kills, deaths, assists) triple; partial input stays unknown.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct KdaTriple {
    #[serde(default)]
    pub kills: Option<f64>,
    #[serde(default)]
    pub deaths: Option<f64>,
    #[serde(default)]
    pub assists: Option<f64>,
}

/// ui/profile-view.js:600 `profileKda`: (k+a)/max(1,d), only complete triples.
pub fn profile_kda(m: &KdaTriple) -> Option<f64> {
    let k = profile_number(m.kills.unwrap_or(f64::NAN))?;
    let d = profile_number(m.deaths.unwrap_or(f64::NAN))?;
    let a = profile_number(m.assists.unwrap_or(f64::NAN))?;
    Some((k + a) / d.max(1.0))
}

/// ui/profile-view.js:605 `profileAggregateKda`: a stored kda wins, else the
/// totals scaled by the kda sample.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AggregateKda {
    #[serde(default)]
    pub kda: Option<f64>,
    #[serde(default)]
    pub kda_games: Option<i64>,
    #[serde(default)]
    pub games: Option<i64>,
    #[serde(default)]
    pub kills: Option<f64>,
    #[serde(default)]
    pub deaths: Option<f64>,
    #[serde(default)]
    pub assists: Option<f64>,
}

pub fn profile_aggregate_kda(c: &AggregateKda) -> Option<f64> {
    if let Some(kda) = c.kda {
        if profile_number(kda).is_some() {
            return Some(kda);
        }
    }
    let sample = c.kda_games.or(c.games);
    let sample = sample?;
    if sample <= 0 {
        return None;
    }
    let kda = profile_kda(&KdaTriple {
        kills: c.kills,
        deaths: c.deaths,
        assists: c.assists,
    })?;
    let _ = kda;
    let kills = c.kills?;
    let assists = c.assists?;
    let deaths = c.deaths?;
    let sample = sample as f64;
    // ((k + a) * sample) / max(1, deaths * sample)
    Some(((kills + assists) * sample) / (deaths * sample).max(1.0))
}

/// ui/profile-view.js:1663 `statsWinrate`: rounded percent, null without a
/// complete integer pair (games > 0, 0 <= wins <= games).
pub fn stats_winrate(wins: Option<f64>, games: Option<f64>) -> Option<i64> {
    let wins = wins?;
    let games = games?;
    let integer = |v: f64| v.is_finite() && v.fract() == 0.0;
    if !integer(games) || games <= 0.0 || !integer(wins) || wins < 0.0 || wins > games {
        return None;
    }
    Some(((wins / games) * 100.0).round() as i64)
}

/// ui/profile-view.js:1670 `winrateClass`: 55 and up is success, 45 and down
/// is danger, between is neutral. The leading space fits direct class
/// concatenation, like the JS.
pub fn winrate_class(wr: Option<i64>) -> String {
    match wr {
        None => String::new(),
        Some(wr) if wr >= 55 => " wr-good".to_string(),
        Some(wr) if wr <= 45 => " wr-bad".to_string(),
        Some(_) => String::new(),
    }
}

// ---- match rows ------------------------------------------------------------

/// One profile match row, exactly the fields the derivations read. Unknown
/// stays absent: every field is optional like in the JSON contract.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchRow {
    #[serde(default)]
    pub champion_id: Option<i64>,
    #[serde(default)]
    pub game_id: Option<i64>,
    #[serde(default)]
    pub queue_id: Option<i64>,
    #[serde(default)]
    pub game_mode: Option<String>,
    #[serde(default)]
    pub duration_sec: Option<f64>,
    #[serde(default)]
    pub kills: Option<f64>,
    #[serde(default)]
    pub deaths: Option<f64>,
    #[serde(default)]
    pub assists: Option<f64>,
    #[serde(default, deserialize_with = "lenient_bool")]
    pub win: Option<bool>,
    #[serde(default)]
    pub cs: Option<f64>,
    #[serde(default)]
    pub damage_dealt: Option<f64>,
    #[serde(default)]
    pub gold: Option<f64>,
}

/// ui/profile-view.js:1796 `championSummaryFromMatches`: most-played champions
/// over the local match window, deduped by gameId. Ties go to known wins, then
/// champion id; the sort is stable like the JS.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChampionSummary {
    pub champion_id: i64,
    pub games: i64,
    pub wins: Option<i64>,
    pub result_games: i64,
    pub kda_games: i64,
    pub k: f64,
    pub d: f64,
    pub a: f64,
    pub kda: Option<f64>,
}

pub fn champion_summary_from_matches(rows: Option<&[MatchRow]>) -> Vec<ChampionSummary> {
    let mut grouped: BTreeMap<i64, ChampionSummary> = BTreeMap::new();
    let mut seen: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for m in rows.unwrap_or(&[]) {
        let Some(id) = m.champion_id else { continue };
        if let Some(game_id) = m.game_id {
            if !seen.insert(game_id) {
                continue;
            }
        }
        let entry = grouped.entry(id).or_insert_with(|| ChampionSummary {
            champion_id: id,
            games: 0,
            wins: Some(0),
            result_games: 0,
            kda_games: 0,
            k: 0.0,
            d: 0.0,
            a: 0.0,
            kda: None,
        });
        entry.games += 1;
        if let Some(win) = m.win {
            entry.result_games += 1;
            if win {
                entry.wins = Some(entry.wins.unwrap_or(0) + 1);
            }
        }
        if let Some(kda) = profile_kda(&KdaTriple {
            kills: m.kills,
            deaths: m.deaths,
            assists: m.assists,
        }) {
            let _ = kda;
            entry.kda_games += 1;
            entry.k += m.kills.unwrap_or(0.0);
            entry.d += m.deaths.unwrap_or(0.0);
            entry.a += m.assists.unwrap_or(0.0);
        }
    }
    let mut out: Vec<ChampionSummary> = grouped.into_values().collect();
    for c in &mut out {
        c.wins = if c.result_games == c.games {
            c.wins
        } else {
            None
        };
        c.kda = if c.kda_games > 0 {
            Some((c.k + c.a) / c.d.max(1.0))
        } else {
            None
        };
    }
    out.sort_by(|x, y| {
        y.games
            .cmp(&x.games)
            .then_with(|| y.wins.unwrap_or(-1).cmp(&x.wins.unwrap_or(-1)))
            .then_with(|| x.champion_id.cmp(&y.champion_id))
    });
    out
}

// ---- rank history ----------------------------------------------------------

/// One LP snapshot (ui/profile-view.js:2216). `lp`, `division`, `wins` and
/// `losses` stay absent when the LCU rank does not carry them — nothing is
/// invented.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LpPoint {
    /// Empty while the snapshot has no rank (placement games): the
    /// `get_rank_history` mapper omits the field then.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tier: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub division: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wins: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub losses: Option<f64>,
    #[serde(default, alias = "capturedAt")]
    pub captured_at: Option<i64>,
}

/// The per-queue snapshot series keyed by "solo" and "flex".
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct LpHistory {
    #[serde(default)]
    pub solo: Vec<LpPoint>,
    #[serde(default)]
    pub flex: Vec<LpPoint>,
}

/// ui/profile-view.js:2216 `seedRankHistoryFromRanked`: merges the current LCU
/// rank into the snapshot series without inventing LP. `now` is the capture
/// instant in Unix seconds (the JS reads Date.now()/1000). Existing points are
/// copied, never mutated.
pub fn seed_rank_history_from_ranked(
    history: Option<&LpHistory>,
    ranked: &Value,
    now: i64,
) -> LpHistory {
    let mut out = match history {
        Some(history) => history.clone(),
        None => LpHistory::default(),
    };
    for (key, queue) in [("solo", &mut out.solo), ("flex", &mut out.flex)] {
        let Some(cur) = ranked.get(key) else { continue };
        // Non-objects (null, strings) and entries without a tier are skipped.
        let Some(tier) = cur
            .get("tier")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        let division = cur
            .get("division")
            .and_then(Value::as_str)
            .map(str::to_string);
        let lp = cur.get("lp").and_then(Value::as_f64);
        let wins = cur.get("wins").and_then(Value::as_f64);
        let losses = cur.get("losses").and_then(Value::as_f64);
        let same = queue.last().is_some_and(|last| {
            last.tier == tier
                && last.division == division
                && matches!((last.lp, lp), (Some(a), Some(b)) if a == b)
        });
        if same {
            continue;
        }
        queue.push(LpPoint {
            tier: tier.to_string(),
            division,
            lp,
            wins,
            losses,
            captured_at: Some(now),
        });
    }
    out
}

// ---- badges ----------------------------------------------------------------

/// ui/profile-view.js:2288 `matchBadges`: conservative chips from the player's
/// own row, at most two. `mode` is the caller's LolData.normalizeContext(m).mode.
pub fn match_badges(m: &MatchRow, mode: &str) -> Vec<&'static str> {
    // Rift thresholds do not apply to Arena or Mayhem economies, or to short
    // remakes.
    let Some(mins) = m.duration_sec.and_then(profile_duration_minutes) else {
        return Vec::new();
    };
    if (mode != "RIFT" && mode != "ARAM") || mins < 5.0 {
        return Vec::new();
    }
    let mut badges = Vec::new();
    if let Some(kda) = profile_kda(&KdaTriple {
        kills: m.kills,
        deaths: m.deaths,
        assists: m.assists,
    }) {
        let clutch = m.kills.unwrap_or(f64::NAN) + m.assists.unwrap_or(f64::NAN);
        if kda >= 4.0 && clutch >= 10.0 {
            badges.push("badge.highKda");
        }
    }
    if mode == "RIFT" {
        if let Some(cs) = profile_number(m.cs.unwrap_or(f64::NAN)) {
            if cs / mins >= 8.0 {
                badges.push("badge.csMaster");
            }
        }
        if let Some(damage) = profile_number(m.damage_dealt.unwrap_or(f64::NAN)) {
            if damage / mins >= 700.0 {
                badges.push("badge.goodDamage");
            }
        }
        if let Some(gold) = profile_number(m.gold.unwrap_or(f64::NAN)) {
            if gold / mins >= 450.0 {
                badges.push("badge.cashMoney");
            }
        }
    }
    badges.truncate(2);
    badges
}

// ---- recap (ui/main.js:874 profileRecap) -----------------------------------

/// Pure aggregation behind `profileRecap`: record, win rate, average KDA and
/// CS/min over all matches, plus the top three most played champions.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecapChamp {
    pub champion_id: Option<i64>,
    pub games: i64,
    pub wr: Option<i64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Recap {
    pub results: i64,
    pub wins: i64,
    pub wr: Option<i64>,
    /// The "12.50" style ratio string, None without a kda sample.
    pub ratio: Option<String>,
    /// The "25.0" style CS/min string, None without complete observations.
    pub cs_per_min: Option<String>,
    pub top: Vec<RecapChamp>,
}

/// `matches` and `modes` run in parallel: `modes[i]` is the
/// LolData.normalizeContext(matches[i]).mode of the caller.
pub fn profile_recap(matches: &[MatchRow], modes: &[&str]) -> Recap {
    let mut wins = 0_i64;
    let mut results = 0_i64;
    let mut kda_games = 0_i64;
    let mut k = 0.0_f64;
    let mut d = 0.0_f64;
    let mut a = 0.0_f64;
    let mut cs = 0.0_f64;
    let mut dur_sec = 0.0_f64;
    // (champion, (games, wins, results)) in first-seen order: the JS `Map`
    // iterates by insertion, and the stable sort below keeps that order on
    // equal game counts.
    let mut by_champ: Vec<(Option<i64>, (i64, i64, i64))> = Vec::new();
    for (m, mode) in matches
        .iter()
        .enumerate()
        .map(|(index, m)| (m, modes.get(index).copied().unwrap_or("")))
    {
        if let Some(win) = m.win {
            results += 1;
            if win {
                wins += 1;
            }
        }
        if profile_kda(&KdaTriple {
            kills: m.kills,
            deaths: m.deaths,
            assists: m.assists,
        })
        .is_some()
        {
            kda_games += 1;
            k += m.kills.unwrap_or(0.0);
            d += m.deaths.unwrap_or(0.0);
            a += m.assists.unwrap_or(0.0);
        }
        // Each stat uses only complete, matching observations; Arena economies
        // carry no CS rate.
        if profile_duration_minutes(m.duration_sec.unwrap_or(f64::NAN)).is_some()
            && profile_number(m.cs.unwrap_or(f64::NAN)).is_some()
            && mode != "ARENA"
        {
            cs += m.cs.unwrap_or(0.0);
            dur_sec += m.duration_sec.unwrap_or(0.0);
        }
        let index = match by_champ.iter().position(|(id, _)| *id == m.champion_id) {
            Some(index) => index,
            None => {
                by_champ.push((m.champion_id, (0, 0, 0)));
                by_champ.len() - 1
            }
        };
        let entry = &mut by_champ[index].1;
        entry.0 += 1;
        if let Some(win) = m.win {
            entry.2 += 1;
            if win {
                entry.1 += 1;
            }
        }
    }
    let wr = (results > 0).then(|| ((wins as f64 / results as f64) * 100.0).round() as i64);
    let ratio = (kda_games > 0).then(|| crate::format::js_fixed((k + a) / d.max(1.0), 2));
    let cs_per_min = (dur_sec > 0.0).then(|| crate::format::js_fixed(cs / (dur_sec / 60.0), 1));
    let mut top: Vec<RecapChamp> = by_champ
        .into_iter()
        .map(
            |(champion_id, (games, champ_wins, champ_results))| RecapChamp {
                champion_id,
                games,
                wr: (champ_results > 0)
                    .then(|| ((champ_wins as f64 / champ_results as f64) * 100.0).round() as i64),
            },
        )
        .collect();
    // Stable sort like the JS: ties keep first-seen order.
    top.sort_by_key(|c| std::cmp::Reverse(c.games));
    top.truncate(3);
    Recap {
        results,
        wins,
        wr,
        ratio,
        cs_per_min,
        top,
    }
}

// ---- teammates (ui/profile-view.js:1908) -----------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Teammate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub puuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub games: Option<i64>,
    /// `Some(None)` is the producer's explicit `"wins": null` (some shared
    /// games have no result), `None` a key it never wrote. The wire keeps the
    /// two apart; the readers take `.flatten()`.
    #[serde(
        default,
        deserialize_with = "present_or_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub wins: Option<Option<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_games: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_played_at: Option<f64>,
    /// The last known profile icon of the player; the card shows a monogram
    /// while it is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_icon_id: Option<i64>,
}

/// Reads a key that is present: its value, or `None` inside for `null`. The
/// `default` attribute covers the key that is not there at all, so a plain
/// `Option<Option<T>>` field (which serde reads `null` into the outer `None`)
/// keeps the two cases apart.
fn present_or_null<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

impl Teammate {
    /// The stable identity of ui/profile-view.js:1910: a real puuid wins over
    /// a Riot id; "#" marks an anonymised puuid.
    fn identity(&self) -> String {
        match self.puuid.as_deref() {
            Some(puuid) if !puuid.is_empty() && !puuid.starts_with('#') => format!("p:{puuid}"),
            _ => format!(
                "n:{}#{}",
                self.name.as_deref().unwrap_or_default(),
                self.tag_line.as_deref().unwrap_or_default()
            ),
        }
    }
}

/// The data derivation behind `teammatesCard`: at least two and at most 100
/// shared games, sorted by games, recency and identity, deduped, top four.
pub fn teammate_rows(rows: &[Teammate]) -> Vec<Teammate> {
    let mut picked: Vec<&Teammate> = rows
        .iter()
        .filter(|p| matches!(p.games, Some(games) if (2..=100).contains(&games)))
        .collect();
    picked.sort_by(|x, y| {
        y.games
            .cmp(&x.games)
            .then_with(|| {
                y.last_played_at
                    .unwrap_or(0.0)
                    .total_cmp(&x.last_played_at.unwrap_or(0.0))
            })
            .then_with(|| x.identity().cmp(&y.identity()))
    });
    let mut seen = std::collections::BTreeSet::new();
    picked
        .into_iter()
        .filter(|p| seen.insert(p.identity()))
        .take(4)
        .cloned()
        .collect()
}

// ---- self identity (ui/profile-view.js:1404) --------------------------------

/// The displayed account (displayedProfileData), not necessarily the logged-in
/// one.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileAccount {
    #[serde(default)]
    pub puuid: Option<String>,
    #[serde(default)]
    pub game_name: Option<String>,
    #[serde(default)]
    pub tag_line: Option<String>,
}

/// JS `\s+` for the Riot-id normalization: the ECMAScript \s set, which is not
/// char::is_whitespace() (U+FEFF in, U+0085 out).
fn strip_js_whitespace(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !matches!(
                c,
                '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
                    ..='\u{200A}'
                        | '\u{2028}'
                        | '\u{2029}'
                        | '\u{202F}'
                        | '\u{205F}'
                        | '\u{3000}'
                        | '\u{FEFF}'
            )
        })
        .collect()
}

fn value_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// ui/profile-view.js:1404 `findSelfParticipant`: puuid and participantId
/// outrank names, the champion fallback applies only when unambiguous. Returns
/// the index into `parts`.
pub fn find_self_participant(
    parts: &[Value],
    m: &Value,
    account: Option<&ProfileAccount>,
) -> Option<usize> {
    let m_puuid = value_str(m, "puuid");
    let account_puuid = account
        .and_then(|a| a.puuid.as_deref())
        .filter(|s| !s.is_empty());
    let puuid = m_puuid.or(account_puuid);
    if let Some(puuid) = puuid {
        if let Some(index) = parts
            .iter()
            .position(|p| value_str(p, "puuid") == Some(puuid))
        {
            return Some(index);
        }
    }
    if let Some(participant_id) = m.get("participantId").and_then(Value::as_i64) {
        if let Some(index) = parts.iter().position(|p| {
            p.get("participantId").and_then(Value::as_i64) == Some(participant_id)
                && (puuid.is_none()
                    || value_str(p, "puuid").is_none()
                    || value_str(p, "puuid") == puuid)
        }) {
            return Some(index);
        }
    }
    if let Some(account) = account {
        if let (Some(game_name), Some(tag_line)) =
            (account.game_name.as_deref(), account.tag_line.as_deref())
        {
            if !game_name.is_empty() && !tag_line.is_empty() {
                let riot_id =
                    strip_js_whitespace(&format!("{game_name}#{tag_line}")).to_lowercase();
                let by_name: Vec<usize> = parts
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        (puuid.is_none()
                            || value_str(p, "puuid").is_none()
                            || value_str(p, "puuid") == puuid)
                            && value_str(p, "name")
                                .map(|name| strip_js_whitespace(name).to_lowercase())
                                .as_deref()
                                == Some(riot_id.as_str())
                    })
                    .map(|(index, _)| index)
                    .collect();
                if by_name.len() == 1 {
                    return Some(by_name[0]);
                }
            }
        }
    }
    if puuid.is_some() && parts.iter().any(|p| value_str(p, "puuid").is_some()) {
        return None;
    }
    let champion_id = m.get("championId")?;
    if champion_id.is_null() {
        return None;
    }
    let candidates: Vec<usize> = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.get("championId") == Some(champion_id))
        .map(|(index, _)| index)
        .collect();
    if candidates.len() == 1 {
        Some(candidates[0])
    } else {
        None
    }
}

// ---- performance chart data (ui/profile-view.js:1974 perfChartV2) ----------

/// The latest fifty matches, oldest first; None without games.
pub fn perf_window(matches: &[MatchRow]) -> Option<Vec<MatchRow>> {
    if matches.is_empty() {
        return None;
    }
    let mut games: Vec<MatchRow> = matches.iter().take(50).cloned().collect();
    games.reverse();
    Some(games)
}

/// Contiguous (game index, value) runs; a missing value splits the line.
pub fn perf_segments(values: Vec<Option<f64>>) -> Vec<Vec<(f64, f64)>> {
    let mut segments: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut current: Vec<(f64, f64)> = Vec::new();
    for (index, value) in values.into_iter().enumerate() {
        match value {
            Some(value) => current.push((index as f64, value)),
            None => {
                if !current.is_empty() {
                    segments.push(std::mem::take(&mut current));
                }
            }
        }
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

/// (kmax, dmax): at least 1, the observed maximum, never a clamp.
pub fn perf_axes(games: &[MatchRow]) -> (f64, f64) {
    let kmax = games
        .iter()
        .filter_map(|g| {
            profile_kda(&KdaTriple {
                kills: g.kills,
                deaths: g.deaths,
                assists: g.assists,
            })
        })
        .fold(0.0_f64, f64::max)
        .ceil()
        .max(1.0);
    let dmax = games
        .iter()
        .filter_map(|g| profile_number(g.damage_dealt.unwrap_or(f64::NAN)))
        .fold(1.0_f64, f64::max);
    (kmax, dmax)
}

/// The y coordinate of ui/perfChartV2 (view box height 92, padding 4).
pub fn perf_y(value: f64, max: f64) -> f64 {
    92.0 - 4.0 - (value / max) * (92.0 - 8.0)
}

// ---- champion pool (ui/profile-view.js:2163) --------------------------------

/// The recent games of one champion in the pool detail: ranked queues only,
/// Mayhem and Arena modes excluded, five games at most.
pub fn pool_matches(champion_id: i64, matches: &[MatchRow]) -> Vec<MatchRow> {
    matches
        .iter()
        .filter(|m| {
            m.champion_id == Some(champion_id)
                && !pool_match_excluded(m.queue_id, m.game_mode.as_deref())
        })
        .take(5)
        .cloned()
        .collect()
}

/// The augment queues and modes the champion pool leaves out: the pool
/// aggregate of the backend skips them, and so does the list of recent games
/// in the detail panel.
pub fn pool_match_excluded(queue_id: Option<i64>, game_mode: Option<&str>) -> bool {
    const EXCLUDED_QUEUES: [i64; 5] = [1700, 1710, 1740, 2400, 3270];
    const EXCLUDED_MODES: [&str; 5] = ["CHERRY", "ARENA", "KIWI", "MAYHEM", "ARAM_MAYHEM"];
    queue_id.is_some_and(|q| EXCLUDED_QUEUES.contains(&q))
        || game_mode
            .is_some_and(|mode| EXCLUDED_MODES.contains(&mode.trim().to_uppercase().as_str()))
}

// ---- side teams (ui/profile-view.js:1183 mdSideTeams) -----------------------

/// The team label key of ui/profile-view.js:1213.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideTeamLabel {
    Unknown,
    Yours,
    Enemy,
    Numbered,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SideGroup {
    pub team_id: Option<i64>,
    /// Indices into `parts`, in input order.
    pub members: Vec<usize>,
    pub mine: bool,
    pub label: SideTeamLabel,
    /// Whether the JS renders a result chip for the team (a known team and
    /// arena, mine, or a game without a team of mine). A chip with an
    /// unknown result still exists, so `win` and `placement` alone cannot say.
    pub chip: bool,
    /// Only computed where the JS renders a result chip.
    pub win: Option<bool>,
    pub placement: Option<i64>,
}

/// The data derivation behind `mdSideTeams`: observed subteams (Arena) or
/// transport teams (Rift) grouped, the player's team first, unknown last.
pub fn side_teams(parts: &[Value], me: &Value, arena: bool) -> Vec<SideGroup> {
    let group_id = |p: &Value| -> Option<i64> {
        let key = if arena { "subteamId" } else { "teamId" };
        p.get(key).and_then(Value::as_i64).filter(|id| *id > 0)
    };
    let my_team = group_id(me);
    let mut grouped: BTreeMap<Option<i64>, Vec<usize>> = BTreeMap::new();
    for (index, p) in parts.iter().enumerate() {
        grouped.entry(group_id(p)).or_default().push(index);
    }
    let mut keys: Vec<Option<i64>> = grouped.keys().copied().collect();
    keys.sort_by(|a, b| {
        if let Some(my_team) = my_team {
            if *a == Some(my_team) {
                return std::cmp::Ordering::Less;
            }
            if *b == Some(my_team) {
                return std::cmp::Ordering::Greater;
            }
        }
        match (a, b) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, _) => std::cmp::Ordering::Greater,
            (_, None) => std::cmp::Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        }
    });
    keys.into_iter()
        .map(|id| {
            let members = &grouped[&id];
            let mine = id.is_some() && my_team == id;
            // Only known teams with arena, mine or no my-team context render a
            // result chip.
            let chip = id.is_some() && (arena || mine || my_team.is_none());
            let (win, placement) = if chip {
                let wins: Vec<Option<bool>> = members
                    .iter()
                    .map(|&i| parts[i].get("win").and_then(Value::as_bool))
                    .collect();
                let placements: Vec<Option<i64>> = members
                    .iter()
                    .map(|&i| parts[i].get("placement").and_then(Value::as_i64))
                    .collect();
                let win = if wins.iter().all(|w| *w == Some(true)) {
                    Some(true)
                } else if wins.iter().all(|w| *w == Some(false)) {
                    Some(false)
                } else {
                    None
                };
                let first = placements[0];
                let placement = first.filter(|p| *p > 0 && placements.iter().all(|q| *q == first));
                (win, placement)
            } else {
                (None, None)
            };
            let label = match id {
                None => SideTeamLabel::Unknown,
                Some(_) if mine => SideTeamLabel::Yours,
                Some(_)
                    if !arena
                        && my_team.is_some()
                        && grouped.len() == 2
                        && !grouped.contains_key(&None) =>
                {
                    SideTeamLabel::Enemy
                }
                Some(_) => SideTeamLabel::Numbered,
            };
            SideGroup {
                team_id: id,
                members: members.clone(),
                mine,
                label,
                chip,
                win,
                placement,
            }
        })
        .collect()
}

// ---- compact number format (ui/profile-view.js:335 fmtCompact) --------------

/// One compact band: from `min` the value divides by `divisor` and gains
/// `suffix`; `grouped` renders the plain grouped integer (the de ten-thousands
/// band) instead of a compact decimal.
struct CompactBand {
    min: f64,
    divisor: f64,
    max_frac: usize,
    grouped: bool,
    suffix: &'static str,
}

const fn compact_band(
    min: f64,
    divisor: f64,
    max_frac: usize,
    suffix: &'static str,
) -> CompactBand {
    CompactBand {
        min,
        divisor,
        max_frac,
        grouped: false,
        suffix,
    }
}

/// The CLDR compact-short table of the five app languages (ui/i18n.js LANGS),
/// pinned by the golden cases. The separators are the exact characters the
/// ICU output uses (U+00A0 before de/fr/es suffixes, "," decimal, "." de
/// grouping). Languages outside the table fall back to en, like I18N.
const BANDS_EN: [CompactBand; 4] = [
    compact_band(1e3, 1e3, 1, "K"),
    compact_band(1e6, 1e6, 1, "M"),
    compact_band(1e9, 1e9, 1, "B"),
    compact_band(1e12, 1e12, 1, "T"),
];
const BANDS_DE: [CompactBand; 3] = [
    CompactBand {
        min: 1e4,
        divisor: 1.0,
        max_frac: 0,
        grouped: true,
        suffix: "",
    },
    compact_band(1e6, 1e6, 1, "\u{a0}Mio."),
    compact_band(1e9, 1e9, 1, "\u{a0}Mrd."),
];
const BANDS_FR: [CompactBand; 3] = [
    compact_band(1e3, 1e3, 1, "\u{a0}k"),
    compact_band(1e6, 1e6, 1, "\u{a0}M"),
    compact_band(1e9, 1e9, 1, "\u{a0}Md"),
];
const BANDS_KO: [CompactBand; 4] = [
    compact_band(1e3, 1e3, 1, "천"),
    compact_band(1e4, 1e4, 1, "만"),
    compact_band(1e8, 1e8, 1, "억"),
    compact_band(1e12, 1e12, 1, "조"),
];
const BANDS_ES: [CompactBand; 3] = [
    compact_band(1e3, 1e3, 1, "\u{a0}mil"),
    compact_band(1e6, 1e6, 1, "\u{a0}M"),
    compact_band(1e9, 1e6, 0, "\u{a0}M"),
];

fn bands_for(lang: &str) -> &'static [CompactBand] {
    match lang {
        "de" => &BANDS_DE,
        "fr" => &BANDS_FR,
        "ko" => &BANDS_KO,
        "es" => &BANDS_ES,
        // "en" and every unknown language.
        _ => &BANDS_EN,
    }
}

fn decimal_separator(lang: &str) -> char {
    match lang {
        "de" | "fr" | "es" => ',',
        _ => '.',
    }
}

fn group_separator(lang: &str) -> char {
    match lang {
        "de" => '.',
        _ => ',',
    }
}

/// Rounds to `max_frac` fraction digits on the SHORTEST decimal form of the
/// double, ties up — that is what ICU does (e.g. 2050 -> "2.1K" although the
/// binary value is 2.0499...). Returns (scaled integer, fraction digits) with
/// trailing zeros trimmed.
fn round_shortest_half_up(v: f64, max_frac: usize) -> (i128, usize) {
    let text = format!("{v}");
    let (int_digits, frac_digits) = match text.split_once('.') {
        Some((int, frac)) => (int.to_string(), frac.to_string()),
        None => (text, String::new()),
    };
    let int_value: i128 = int_digits.parse().unwrap_or(0);
    if frac_digits.len() <= max_frac {
        let mut scaled = int_value * 10_i128.pow(max_frac as u32)
            + frac_digits.parse::<i128>().unwrap_or(0)
                * 10_i128.pow((max_frac - frac_digits.len()) as u32);
        let mut frac = max_frac;
        while frac > 0 && scaled % 10 == 0 {
            scaled /= 10;
            frac -= 1;
        }
        return (scaled, frac);
    }
    let keep: i128 = frac_digits[..max_frac].parse().unwrap_or(0);
    let rest = &frac_digits[max_frac..];
    let rest_value: i128 = rest.parse().unwrap_or(0);
    let threshold = 5_i128 * 10_i128.pow((rest.len() - 1) as u32);
    let mut scaled = int_value * 10_i128.pow(max_frac as u32) + keep;
    if rest_value >= threshold {
        scaled += 1;
    }
    let mut frac = max_frac;
    while frac > 0 && scaled % 10 == 0 {
        scaled /= 10;
        frac -= 1;
    }
    (scaled, frac)
}

fn format_scaled(scaled: i128, frac: usize, lang: &str, grouped: bool) -> String {
    let separator = decimal_separator(lang);
    let pow = 10_i128.pow(frac as u32);
    let int_part = (scaled / pow).abs();
    let int_text = if grouped {
        group_integer(int_part, group_separator(lang))
    } else {
        int_part.to_string()
    };
    if frac == 0 {
        int_text
    } else {
        let frac_text = format!("{:0width$}", scaled % pow, width = frac);
        format!("{int_text}{separator}{frac_text}")
    }
}

fn group_integer(int_part: i128, separator: char) -> String {
    let digits = int_part.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}

/// ui/profile-view.js:335 `fmtCompact`: the Intl compact-short format of the
/// app languages for one number. `value` arrives after the JS `Number(n) || 0`
/// coercion (NaN-like input collapses to 0, which the tests pin natively).
pub fn fmt_compact(value: f64, lang: &str) -> String {
    let v = if value.is_finite() && value != 0.0 {
        value
    } else {
        0.0
    };
    let sign = if v < 0.0 { "-" } else { "" };
    let magnitude = v.abs();
    let bands = bands_for(lang);
    // The last band whose minimum the value reaches, then bump while the
    // rounded value reaches the next band (999950 -> "1M").
    let mut index = bands
        .iter()
        .rposition(|band| band.min <= magnitude)
        .map(|i| i + 1)
        .unwrap_or(0);
    if index == 0 {
        // Below every band: the plain number, one fraction digit at most.
        let (scaled, frac) = round_shortest_half_up(magnitude, 1);
        return format!("{sign}{}", format_scaled(scaled, frac, lang, false));
    }
    loop {
        let band = &bands[index - 1];
        let (scaled, frac) = round_shortest_half_up(magnitude / band.divisor, band.max_frac);
        if index < bands.len() {
            let next_min_in_units = bands[index].min / band.divisor;
            let rounded = scaled as f64 / 10_u32.pow(frac as u32) as f64;
            if rounded >= next_min_in_units {
                index += 1;
                continue;
            }
        }
        let body = format_scaled(scaled, frac, lang, band.grouped);
        return format!("{sign}{body}{}", band.suffix);
    }
}
