//! The champion pool sub-tab of the profile (`championPoolView` and
//! `championPoolDetail` of ui/profile-view.js): one row per champion of the
//! aggregate `get_profile_stats` sends, and, once a row is opened, its detail
//! panel with the mastery, the averages, the recent games on that champion
//! and the shortcut to the builds.
//!
//! Data in, data out: the clock and the language arrive as arguments, the icon
//! catalog as [`Assets`], and every text the UI translates is composed through
//! a caller-supplied translator. The golden cases
//! (`tools/oracle/cases/profile_pool.mjs`) record the running JS, so the
//! Dioxus tab and the tests drive the very same functions.
//!
//! Unknown stays unknown: a measurement the backend left out shows `–`, a
//! rate needs its own sample, and a win rate needs a complete integer pair.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::assets_url::Assets;
use crate::format::{js_fixed, js_number_string};
use crate::profile::{
    fmt_compact, pool_match_excluded, profile_aggregate_kda, profile_number, stats_winrate,
    winrate_class, AggregateKda,
};
use crate::profile_history::data::{int, num, HistoryRow};
use crate::profile_history::field::Field;
use crate::profile_history::row::{champion_icon, game_context, match_result, queue_label};
use crate::profile_history::time::profile_time_ago;
use crate::profile_history::Icon;
use crate::profile_overview::replace_tokens;

const UNKNOWN: &str = "\u{2013}";

/// One row of `championPerformance` (`champion_performance_rows` of the
/// backend). The backend leaves a measurement out when no game measured it and
/// writes an explicit `null` for `wins` when some result is unknown; both read
/// as unknown, and both survive a round trip. Fields no type here knows are
/// kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionPerformance {
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub champion_id: Field<i64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub games: Field<f64>,
    /// `null` when not every game of the champion has a known result.
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub wins: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub result_games: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub kda_games: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub cs_games: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub damage_games: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub gold_games: Field<f64>,
    /// The averages over the games with a complete kills, deaths and assists.
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub kills: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub deaths: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub assists: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub kda: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub cs_per_min: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub damage_per_min: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub gold_per_min: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ChampionPerformance {
    /// `Number(c?.games) || 0`: only a measured, positive game count lists the
    /// champion.
    pub fn game_count(&self) -> f64 {
        self.games.get().filter(|games| *games > 0.0).unwrap_or(0.0)
    }

    /// `profileAggregateKda`: a stored ratio wins, else the averages scaled by
    /// the sample. A sample that is no integer is no sample (`Number.isInteger`).
    fn kda_ratio(&self) -> Option<f64> {
        let integral = |value: f64| {
            if value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0 {
                value as i64
            } else {
                0
            }
        };
        profile_aggregate_kda(&AggregateKda {
            kda: self.kda.get(),
            kda_games: self.kda_games.get().map(integral),
            games: self.games.get().map(integral),
            kills: self.kills.get(),
            deaths: self.deaths.get(),
            assists: self.assists.get(),
        })
    }

    fn win_rate(&self) -> Option<i64> {
        stats_winrate(self.wins.get(), self.games.get())
    }
}

/// What the profile knows about the mastery of one champion
/// (`displayedProfileData.mastery`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mastery {
    pub champion_id: i64,
    pub level: Option<i64>,
    pub points: Option<i64>,
}

/// What the views need besides the data: the icon catalog, the language code
/// of the compact numbers and the relative times, and the clock.
#[derive(Clone, Copy)]
pub struct PoolEnv<'a> {
    pub assets: &'a Assets,
    pub lang: &'a str,
    /// `Date.now()` in ms.
    pub now_ms: f64,
}

/// `profileMetricSample`: the sample of a rate, named when it is smaller than
/// the games of the row.
fn metric_sample(count: Option<f64>, total: f64, t: &dyn Fn(&str) -> String) -> String {
    match count {
        Some(count) if count.fract() == 0.0 && count < total => format!(
            " \u{b7} {}",
            replace_tokens(
                &t("profile.stats.sample"),
                &[
                    ("n", js_number_string(count)),
                    ("total", js_number_string(total))
                ],
            )
        ),
        _ => String::new(),
    }
}

/// One row of the pool list.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolRowView {
    pub champion_id: i64,
    /// The index of the row in the list the view was built from, so the panel
    /// of this row reads its numbers there.
    pub source: usize,
    /// `champ-pool-row-<id>`.
    pub row_id: String,
    /// `champ-pool-detail-<id>`, the panel the row controls.
    pub detail_id: String,
    pub icon: Icon,
    pub name: String,
    /// `4.9 KDA · 7.4 CS/min · 812 DPM`, each rate with the sample it names.
    pub summary: String,
    /// The win rate in percent; `None` without a complete integer pair.
    pub wr: Option<i64>,
    /// The class suffix of the win rate, with its leading space (`winrateClass`).
    pub wr_class: String,
    /// `6W - 4L`, or `–`.
    pub record: String,
}

/// The rows of `championPoolView`: the champions with at least one game, in
/// the order the backend sent them. An empty list is the empty state.
pub fn pool_rows(
    rows: &[ChampionPerformance],
    env: &PoolEnv<'_>,
    t: &dyn Fn(&str) -> String,
) -> Vec<PoolRowView> {
    rows.iter()
        .enumerate()
        .filter(|(_, row)| row.game_count() > 0.0)
        .filter_map(|(source, row)| {
            let champion_id = row.champion_id.get()?;
            let games = row.games.get().unwrap_or(0.0);
            let icon = champion_icon(env.assets, Some(champion_id));
            let name = if icon.title.is_empty() {
                t("champ.unknown")
            } else {
                icon.title.clone()
            };
            let mut parts = vec![format!(
                "{} {}{}",
                row.kda_ratio()
                    .map_or_else(|| UNKNOWN.to_owned(), |kda| js_fixed(kda, 1)),
                t("profile.kda"),
                metric_sample(row.kda_games.get(), games, t)
            )];
            if let Some(cs) = row.cs_per_min.get().and_then(profile_number) {
                parts.push(format!(
                    "{} {}{}",
                    js_fixed(cs, 1),
                    t("profile.csmin"),
                    metric_sample(row.cs_games.get(), games, t)
                ));
            }
            if let Some(damage) = row.damage_per_min.get().and_then(profile_number) {
                parts.push(format!(
                    "{} {}{}",
                    damage.round(),
                    t("profile.dpm"),
                    metric_sample(row.damage_games.get(), games, t)
                ));
            }
            let wr = row.win_rate();
            let record = match (wr, row.wins.get()) {
                (Some(_), Some(wins)) => format!(
                    "{}{} - {}{}",
                    js_number_string(wins),
                    t("profile.wins"),
                    js_number_string(games - wins),
                    t("profile.losses")
                ),
                _ => UNKNOWN.to_owned(),
            };
            Some(PoolRowView {
                champion_id,
                source,
                row_id: format!("champ-pool-row-{champion_id}"),
                detail_id: format!("champ-pool-detail-{champion_id}"),
                icon,
                name,
                summary: parts.join(" \u{b7} "),
                wr,
                wr_class: winrate_class(wr),
                record,
            })
        })
        .collect()
}

/// Whether a key pressed on a row opens or closes it: Enter and Space, never
/// the repeats of a held key. A key that toggles is also cancelled.
pub fn row_key_toggles(key: &str, repeating: bool) -> bool {
    !repeating && (key == "Enter" || key == " ")
}

/// The mastery badge of a panel: `M7`, with the points in its tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MasteryBadge {
    pub text: String,
    pub title: String,
}

/// The win rate box of a panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WinRateBox {
    pub percent: i64,
    /// The class suffix, with its leading space.
    pub class: String,
    /// `6W 4L`.
    pub record: String,
}

/// One average of a panel: the value and its label (with the sample).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatItem {
    pub value: String,
    pub label: String,
}

/// One of the recent games of a panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolMatch {
    /// `win`, `loss` or `unknown`.
    pub state: &'static str,
    pub result: String,
    pub queue: String,
    pub kda: String,
    pub when: String,
    pub title: String,
}

/// What the builds shortcut selects: the champion and the name the champion
/// field shows — empty while the catalog does not know the champion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildsTarget {
    pub champion_id: i64,
    pub name: String,
}

/// Everything one detail panel paints.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolDetailView {
    pub detail_id: String,
    pub mastery: Option<MasteryBadge>,
    pub wr: Option<WinRateBox>,
    pub stats_label: String,
    pub stats: Vec<StatItem>,
    pub matches_label: String,
    pub matches: Vec<PoolMatch>,
    /// The text of the empty list; shown when there is no recent game.
    pub no_matches: String,
    pub builds_label: String,
    pub builds_aria: String,
    pub builds_target: BuildsTarget,
}

/// `championPoolDetail`: the panel of one row. Everything comes from data the
/// tab already holds — the aggregate row, the profile's mastery list and the
/// client's match window; nothing is fetched.
pub fn pool_detail(
    row: &ChampionPerformance,
    mastery: &[Mastery],
    matches: &[HistoryRow],
    env: &PoolEnv<'_>,
    t: &dyn Fn(&str) -> String,
) -> PoolDetailView {
    let champion_id = row.champion_id.get().unwrap_or_default();
    let champion = env.assets.champ_by_id(champion_id);
    let champion_name = champion.map(|champ| champ.name.clone());
    let display_name = champion_name.clone().unwrap_or_else(|| t("champ.unknown"));
    let games = row.game_count();

    let mastery = mastery
        .iter()
        .find(|entry| entry.champion_id == champion_id)
        .map(|entry| MasteryBadge {
            text: format!("M{}", entry.level.unwrap_or(0)),
            title: format!(
                "{} \u{b7} {}",
                t("profile.mastery"),
                fmt_compact(entry.points.unwrap_or(0) as f64, env.lang)
            ),
        });

    let wr = row
        .win_rate()
        .zip(row.wins.get())
        .map(|(percent, wins)| WinRateBox {
            percent,
            class: winrate_class(Some(percent)),
            record: format!(
                "{}{} {}{}",
                js_number_string(wins),
                t("profile.wins"),
                js_number_string(games - wins),
                t("profile.losses")
            ),
        });

    let measured = |value: Field<f64>| value.get().and_then(profile_number);
    let triple = [row.kills, row.deaths, row.assists]
        .map(|value| measured(value).map_or_else(|| UNKNOWN.to_owned(), js_number_string))
        .join("/");
    let ratio = row
        .kda_ratio()
        .map_or_else(|| UNKNOWN.to_owned(), |kda| js_fixed(kda, 1));
    let mut stats = vec![StatItem {
        value: format!("{triple} \u{b7} {ratio}"),
        label: format!(
            "{}{}",
            t("profile.kda"),
            metric_sample(row.kda_games.get(), games, t)
        ),
    }];
    if let Some(cs) = measured(row.cs_per_min) {
        stats.push(StatItem {
            value: js_fixed(cs, 1),
            label: format!(
                "{}{}",
                t("profile.csmin"),
                metric_sample(row.cs_games.get(), games, t)
            ),
        });
    }
    for (value, label, sample) in [
        (row.damage_per_min, "profile.dpm", row.damage_games),
        (row.gold_per_min, "profile.gpm", row.gold_games),
    ] {
        if let Some(rate) = measured(value) {
            stats.push(StatItem {
                value: js_number_string(rate.round()),
                label: format!("{}{}", t(label), metric_sample(sample.get(), games, t)),
            });
        }
    }

    let recent = matches
        .iter()
        .filter(|game| {
            game.champion_id.get() == Some(champion_id)
                && !pool_match_excluded(game.queue_id.get(), game.game_mode.as_deref())
        })
        .take(5)
        .map(|game| {
            let context = game_context(
                game.queue_id.get(),
                game.game_mode.as_deref(),
                game.position.as_deref(),
            );
            let (state, result) =
                match_result(game.win.get(), game.placement.get(), context.mode, t);
            let queue = queue_label(game, &context, t);
            let part = |value: Field<f64>| {
                measured(value).map_or_else(|| UNKNOWN.to_owned(), js_number_string)
            };
            let kda = format!(
                "{}/{}/{}",
                part(game.kills),
                part(game.deaths),
                part(game.assists)
            );
            PoolMatch {
                state: state.class(),
                result,
                title: format!("{queue} \u{b7} {kda}"),
                queue,
                kda,
                when: profile_time_ago(game.created_at.get(), env.now_ms, env.lang),
            }
        })
        .collect();

    PoolDetailView {
        detail_id: format!("champ-pool-detail-{champion_id}"),
        mastery,
        wr,
        stats_label: t("profile.pool.stats"),
        stats,
        matches_label: replace_tokens(
            &t("profile.pool.matches"),
            &[("champ", display_name.clone())],
        ),
        matches: recent,
        no_matches: t("profile.pool.noMatches"),
        builds_label: t("profile.pool.openBuilds"),
        builds_aria: format!(
            "{}: {}",
            t("profile.pool.openBuilds"),
            champion_name.clone().unwrap_or_default()
        )
        .trim()
        .to_owned(),
        builds_target: BuildsTarget {
            champion_id,
            name: champion_name.unwrap_or_default(),
        },
    }
}
