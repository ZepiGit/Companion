//! The sidebar cards of the overview (most played, recently played with) and
//! the recap section (`mostPlayedCard`, `teammatesCard`, ui/profile-view.js:1826
//! and :1908; `profileRecap`, ui/main.js:874).
//!
//! The models hold the observed values and compose the texts through a
//! caller-supplied translator; unknown stays unknown (`–`), never a guess.

use serde_json::Value;

#[cfg(any(test, feature = "test-support"))]
use crate::context::normalize_context;
use crate::format::js_fixed;
use crate::profile::{
    champion_summary_from_matches, profile_kda, profile_recap, stats_winrate, teammate_rows,
    KdaTriple, MatchRow, Recap, RecapChamp, Teammate,
};
use crate::profile_history::data::HistoryRow;
use crate::profile_history::row::game_context;
use crate::profile_overview::replace_tokens;

/// The dash that stands for an unknown value.
const UNKNOWN: &str = "\u{2013}";

/// The profile match rows of a payload as typed rows. A row the typed form
/// cannot read stays a default row: it still counts as a game, with every
/// statistic unknown.
pub fn match_rows(values: &[Value]) -> Vec<MatchRow> {
    values
        .iter()
        .map(|value| serde_json::from_value(value.clone()).unwrap_or_default())
        .collect()
}

fn win_direction(wr: Option<i64>) -> &'static str {
    match wr {
        None => "",
        Some(wr) if wr >= 50 => "wr-up",
        Some(_) => "wr-down",
    }
}

fn percent_text(wr: Option<i64>) -> String {
    wr.map_or_else(|| UNKNOWN.to_owned(), |wr| format!("{wr}%"))
}

/// The two queue tabs of the card: queue id and the translation key of the
/// short label (the long `queue.*` labels overflow the segment control).
pub const MOST_PLAYED_QUEUES: [(i64, &str); 2] = [(420, "profile.solo"), (440, "profile.flex")];

/// One row of the most-played list.
#[derive(Debug, Clone, PartialEq)]
pub struct MostPlayedRow {
    pub champion_id: i64,
    pub games: i64,
    /// The games with a complete (kills, deaths, assists) triple.
    pub kda_games: i64,
    pub kda: Option<f64>,
    pub wr: Option<i64>,
}

impl MostPlayedRow {
    /// `wr-up` from 50 percent, `wr-down` below, nothing for an unknown record.
    pub fn wr_class(&self) -> &'static str {
        win_direction(self.wr)
    }

    pub fn wr_text(&self) -> String {
        percent_text(self.wr)
    }

    /// `5.00 KDA · 1 of 2 · 2 games`: the sample is named when only part of
    /// the games carry a complete KDA.
    pub fn kda_text(&self, t: &dyn Fn(&str) -> String) -> String {
        let kda = self
            .kda
            .map_or_else(|| UNKNOWN.to_owned(), |kda| js_fixed(kda, 2));
        let sample = if self.kda_games < self.games {
            let tokens = [
                ("n", self.kda_games.to_string()),
                ("total", self.games.to_string()),
            ];
            format!(
                " \u{b7} {}",
                replace_tokens(&t("profile.stats.sample"), &tokens)
            )
        } else {
            String::new()
        };
        let games = replace_tokens(&t("profile.games"), &[("n", self.games.to_string())]);
        format!("{kda} {}{sample} \u{b7} {games}", t("profile.kda"))
    }
}

/// The top five champions of one queue over the match window: most games
/// first, ties by known wins, then champion id.
pub fn most_played_rows(matches: &[MatchRow], queue_id: i64) -> Vec<MostPlayedRow> {
    let in_queue: Vec<MatchRow> = matches
        .iter()
        .filter(|row| row.queue_id == Some(queue_id))
        .cloned()
        .collect();
    champion_summary_from_matches(Some(&in_queue))
        .into_iter()
        .take(5)
        .map(|summary| MostPlayedRow {
            champion_id: summary.champion_id,
            games: summary.games,
            kda_games: summary.kda_games,
            kda: summary.kda,
            wr: stats_winrate(
                summary.wins.map(|wins| wins as f64),
                Some(summary.games as f64),
            ),
        })
        .collect()
}

/// The client window named in the card header: at most 100 games, and the
/// snapshot variant while the profile comes from the offline copy.
pub fn window_label(cached: bool, matches_len: usize, t: &dyn Fn(&str) -> String) -> String {
    let key = if cached {
        "profile.window.cachedClient"
    } else {
        "profile.window.client"
    };
    replace_tokens(&t(key), &[("n", matches_len.min(100).to_string())])
}

/// The local window named in the teammate card header; empty while the
/// window size is unknown.
pub fn teammate_window_label(games: Option<i64>, t: &dyn Fn(&str) -> String) -> String {
    match games {
        Some(games) if games >= 0 => {
            replace_tokens(&t("profile.window.local"), &[("n", games.to_string())])
        }
        _ => String::new(),
    }
}

/// One row of the teammate list.
#[derive(Debug, Clone, PartialEq)]
pub struct TeammateRowModel {
    /// The stable identity (a real puuid, else the Riot id).
    pub key: String,
    /// `Name #TAG`, the name alone without a tag, `–` without a name.
    pub name: String,
    pub icon_id: Option<i64>,
    /// The first letter, shown while no profile icon is known.
    pub monogram: String,
    pub games: i64,
    pub wr: Option<i64>,
}

impl TeammateRowModel {
    pub fn games_text(&self, t: &dyn Fn(&str) -> String) -> String {
        replace_tokens(&t("profile.mates.games"), &[("n", self.games.to_string())])
    }

    /// `60% win rate`, `–` for an unknown record.
    pub fn wr_text(&self, t: &dyn Fn(&str) -> String) -> String {
        self.wr.map_or_else(
            || UNKNOWN.to_owned(),
            |wr| format!("{wr}% {}", t("profile.winrate")),
        )
    }

    pub fn wr_class(&self) -> &'static str {
        win_direction(self.wr)
    }
}

/// The rows of the teammate card: shared games within the window (2 to 100),
/// most games first, deduplicated, at most four.
pub fn teammate_card_rows(rows: &[Teammate]) -> Vec<TeammateRowModel> {
    teammate_rows(rows)
        .into_iter()
        .map(|player| {
            let name = player.name.as_deref().filter(|name| !name.is_empty());
            let games = player.games.unwrap_or_default();
            let tag = player.tag_line.as_deref().filter(|tag| !tag.is_empty());
            let label = name.unwrap_or(UNKNOWN);
            TeammateRowModel {
                key: player
                    .puuid
                    .clone()
                    .filter(|puuid| !puuid.is_empty())
                    .unwrap_or_else(|| format!("{label}#{}", tag.unwrap_or_default())),
                name: tag.map_or_else(|| label.to_owned(), |tag| format!("{label} #{tag}")),
                icon_id: player.profile_icon_id,
                monogram: crate::profile_overview::js_trim(name.unwrap_or("?"))
                    .chars()
                    .next()
                    .map(|letter| letter.to_uppercase().collect())
                    .unwrap_or_default(),
                games,
                wr: stats_winrate(player.wins.flatten(), Some(games as f64)),
            }
        })
        .collect()
}

/// The recap of a match selection: record, win rate, average KDA and CS/min,
/// and the three most played champions.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapModel {
    pub total: usize,
    pub results: i64,
    pub wins: i64,
    pub losses: i64,
    pub wr: Option<i64>,
    /// The `12.50` style ratio; unknown without a complete KDA triple.
    pub ratio: Option<String>,
    pub kda_games: i64,
    /// The `25.0` style rate; unknown without a complete observation.
    pub cs_per_min: Option<String>,
    pub top: Vec<RecapChamp>,
}

impl RecapModel {
    /// The one-line summary: observed values only, no trend claims. It names
    /// the top champion only when its name is known.
    pub fn summary(&self, top_name: Option<&str>, t: &dyn Fn(&str) -> String) -> String {
        let key = if top_name.is_some() {
            "profile.recapSummary"
        } else {
            "profile.recapSummaryNoChamp"
        };
        let number =
            |value: Option<i64>| value.map_or_else(|| UNKNOWN.to_owned(), |v| v.to_string());
        let top = self.top.first();
        let tokens = [
            ("n", self.total.to_string()),
            ("wr", number(self.wr)),
            (
                "kda",
                self.ratio.clone().unwrap_or_else(|| UNKNOWN.to_owned()),
            ),
            ("champ", top_name.unwrap_or_default().to_owned()),
            ("games", top.map_or(0, |champ| champ.games).to_string()),
            ("cwr", number(top.and_then(|champ| champ.wr))),
        ];
        replace_tokens(&t(key), &tokens)
    }
}

/// `profileRecap`: aggregates the raw match rows. The mode of every row (the
/// Arena economy carries no CS rate) comes from the shared context rules.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn recap_model(rows: &[Value]) -> RecapModel {
    let matches = match_rows(rows);
    let modes: Vec<&str> = rows.iter().map(|row| normalize_context(row).mode).collect();
    recap_of(&matches, &modes)
}

/// `profileRecap` over the typed rows of the match history: the same
/// aggregation, with the mode of every row from the shared context rules.
pub fn recap_model_of_rows(rows: &[HistoryRow]) -> RecapModel {
    let matches: Vec<MatchRow> = rows.iter().map(HistoryRow::match_row).collect();
    let modes: Vec<&str> = rows
        .iter()
        .map(|row| game_context(row.queue_id.get(), row.game_mode.as_deref(), None).mode)
        .collect();
    recap_of(&matches, &modes)
}

fn recap_of(matches: &[MatchRow], modes: &[&str]) -> RecapModel {
    let Recap {
        results,
        wins,
        wr,
        ratio,
        cs_per_min,
        top,
    } = profile_recap(matches, modes);
    let kda_games = matches
        .iter()
        .filter(|row| {
            profile_kda(&KdaTriple {
                kills: row.kills,
                deaths: row.deaths,
                assists: row.assists,
            })
            .is_some()
        })
        .count() as i64;
    RecapModel {
        total: matches.len(),
        results,
        wins,
        losses: results - wins,
        wr,
        ratio,
        kda_games,
        cs_per_min,
        top,
    }
}
