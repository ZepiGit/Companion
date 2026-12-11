//! The performance chart above the match list (`perfChartV2`,
//! ui/profile-view.js:1974): the raw KDA on the left axis and the champion
//! damage on the right, one dot per game, the line broken wherever a game has
//! no value. No relative axis, no clamping, and no zero baseline for unknown
//! values; a measured 0 still counts.

use super::data::HistoryRow;
use super::{SvgShape, UNKNOWN};
use crate::assets_url::Assets;
use crate::format::{js_fixed, js_number_string};
use crate::profile::{
    fmt_compact, perf_segments, perf_window, perf_y, profile_kda, profile_number, MatchRow,
};

const WIDTH: f64 = 600.0;
const HEIGHT: f64 = 92.0;

/// The chart of one match selection.
#[derive(Debug, Clone, PartialEq)]
pub struct PerfChart {
    /// The series that have a value, damage first: the swatch class
    /// (`dmg`, `kda`) and the translation key of the label.
    pub legend: Vec<(&'static str, &'static str)>,
    /// The five labels of the left axis (the KDA), top to bottom.
    pub left: Vec<String>,
    /// The five labels of the right axis (the damage), top to bottom.
    pub right: Vec<String>,
    pub shapes: Vec<SvgShape>,
    /// The champion names (or the unknown label) of the last five games.
    pub labels: Vec<String>,
}

fn x(index: usize, games: usize) -> String {
    js_fixed(
        8.0 + (index as f64 * (WIDTH - 16.0)) / games.saturating_sub(1).max(1) as f64,
        1,
    )
}

fn y(value: f64, max: f64) -> String {
    js_fixed(perf_y(value, max), 1)
}

/// The dots of one series and, per unbroken run of two or more games, its
/// line. A dot of the KDA series wears the result of its game.
fn series(
    games: &[MatchRow],
    values: &[Option<f64>],
    max: f64,
    name: &'static str,
    color: &str,
) -> Vec<SvgShape> {
    let mut shapes = Vec::new();
    for segment in perf_segments(values.to_vec()) {
        let mut points = Vec::new();
        for (index, value) in &segment {
            let index = *index as usize;
            let (cx, cy) = (x(index, games.len()), y(*value, max));
            let result_color = match games[index].win {
                Some(true) => "var(--state-success)",
                Some(false) => "var(--state-danger)",
                None => "var(--muted)",
            };
            shapes.push(SvgShape::new(
                "circle",
                &[
                    ("cx", &cx),
                    ("cy", &cy),
                    ("r", "2"),
                    ("fill", if name == "kda" { result_color } else { color }),
                    ("data-series", name),
                    ("data-value", &js_number_string(*value)),
                    ("data-game-index", &index.to_string()),
                ],
            ));
            points.push(format!("{cx},{cy}"));
        }
        if segment.len() > 1 {
            shapes.push(SvgShape::new(
                "polyline",
                &[
                    ("points", &points.join(" ")),
                    ("data-series", name),
                    ("fill", "none"),
                    ("stroke", color),
                    ("stroke-width", "2"),
                    ("stroke-linejoin", "round"),
                ],
            ));
        }
    }
    shapes
}

/// `perfChartV2`: the latest fifty games, oldest first; `None` without games.
pub fn perf_chart(
    matches: &[HistoryRow],
    assets: &Assets,
    lang: &str,
    t: &dyn Fn(&str) -> String,
) -> Option<PerfChart> {
    let rows: Vec<MatchRow> = matches.iter().map(HistoryRow::match_row).collect();
    let games = perf_window(&rows)?;
    let kdas: Vec<Option<f64>> = games
        .iter()
        .map(|game| profile_kda(&game.kda_triple()))
        .collect();
    let damages: Vec<Option<f64>> = games
        .iter()
        .map(|game| game.damage_dealt.and_then(profile_number))
        .collect();
    let has_kda = kdas.iter().any(Option::is_some);
    let has_damage = damages.iter().any(Option::is_some);
    // The axes of `perf_axes`, read off the series above instead of
    // recomputing them: the KDA maximum (at least 1, never a clamp) and the
    // damage maximum (at least 1, from the measured values only).
    let kmax = kdas
        .iter()
        .filter_map(|kda| *kda)
        .fold(0.0_f64, f64::max)
        .ceil()
        .max(1.0);
    let dmax = damages
        .iter()
        .filter_map(|damage| *damage)
        .fold(1.0_f64, f64::max);

    let mut legend = Vec::new();
    if has_damage {
        legend.push(("dmg", "profile.perf.damage"));
    }
    if has_kda {
        legend.push(("kda", "profile.perf.kdaRaw"));
    }

    let mut shapes: Vec<SvgShape> = [4.0, HEIGHT / 2.0, HEIGHT - 4.0]
        .iter()
        .map(|line| SvgShape::guide(WIDTH, &js_number_string(*line)))
        .collect();
    shapes.extend(series(&games, &damages, dmax, "damage", "var(--gold)"));
    shapes.extend(series(&games, &kdas, kmax, "kda", "var(--accent2)"));

    let fractions = [1.0, 0.75, 0.5, 0.25, 0.0];
    let unknown = || UNKNOWN.to_owned();
    let left = fractions
        .iter()
        .map(|fraction| {
            if has_kda {
                js_fixed(kmax * fraction, 1)
            } else {
                unknown()
            }
        })
        .collect();
    let right = fractions
        .iter()
        .map(|fraction| {
            if has_damage {
                fmt_compact((dmax * fraction).round(), lang)
            } else {
                unknown()
            }
        })
        .collect();
    let labels = games
        .iter()
        .skip(games.len().saturating_sub(5))
        .map(|game| {
            game.champion_id
                .and_then(|id| assets.champ_by_id(id))
                .map_or_else(|| t("champ.unknown"), |champ| champ.name.clone())
        })
        .collect();
    Some(PerfChart {
        legend,
        left,
        right,
        shapes,
        labels,
    })
}
