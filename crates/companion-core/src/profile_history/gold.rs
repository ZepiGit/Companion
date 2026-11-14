//! The gold curve of a match (`appendGoldPanel`, ui/profile-view.js:1099): the
//! player's gold over time as a line chart with a marker on every kill, drawn
//! from the Riot V5 timeline. It exists only with V5 data; without a Riot key
//! or a backfill there are no gold frames, and the panel is left out.

use super::data::{GoldPoint, V5Participant};
use super::SvgShape;
use crate::format::js_fixed;
use crate::profile::fmt_compact;

const WIDTH: f64 = 600.0;
const HEIGHT: f64 = 110.0;

/// `goldAt`: the gold at the second `t`, interpolated between the frames
/// (they sit on a one-minute grid and kills fall between them); `None`
/// before the first frame and after the last.
pub fn gold_at(gold: &[GoldPoint], t: f64) -> Option<f64> {
    let mut previous: Option<&GoldPoint> = None;
    for point in gold {
        let at = point.t.get().unwrap_or(0.0);
        if at == t {
            return point.g.get();
        }
        if at > t {
            let previous = previous?;
            let span = match at - previous.t.get().unwrap_or(0.0) {
                span if span == 0.0 || span.is_nan() => 1.0,
                span => span,
            };
            let fraction = (t - previous.t.get().unwrap_or(0.0)) / span;
            let before = previous.g.get().unwrap_or(0.0);
            return Some((before + fraction * (point.g.get().unwrap_or(0.0) - before)).round());
        }
        previous = Some(point);
    }
    None
}

/// `fmtMinutes`: whole minutes, not translated.
pub fn fmt_minutes(seconds: f64) -> String {
    format!("{} min", (seconds / 60.0).round())
}

/// The gold curve of one player.
#[derive(Debug, Clone, PartialEq)]
pub struct GoldCurve {
    pub shapes: Vec<SvgShape>,
    /// The accessible summary: how many frames the curve has.
    pub aria: String,
    /// The label under the left end of the axis: the length of the game.
    pub minutes: String,
    /// The label under the right end: the most gold reached.
    pub peak: String,
}

/// The curve of the player the V5 timeline holds; `None` without at least two
/// frames. A frame without a time or an amount draws at zero.
pub fn gold_curve(
    participant: &V5Participant,
    lang: &str,
    t: &dyn Fn(&str) -> String,
) -> Option<GoldCurve> {
    let gold = participant.gold.as_deref().filter(|gold| gold.len() >= 2)?;
    let tmax = gold
        .iter()
        .fold(1.0_f64, |max, point| max.max(point.t.get().unwrap_or(0.0)));
    let gmax = gold
        .iter()
        .fold(1.0_f64, |max, point| max.max(point.g.get().unwrap_or(0.0)));
    let x = |t: f64| js_fixed(6.0 + (t / tmax) * (WIDTH - 12.0), 1);
    let y = |g: f64| js_fixed(HEIGHT - 6.0 - (g / gmax) * (HEIGHT - 14.0), 1);

    let line = |y: &str| SvgShape::guide(WIDTH, y);
    let mut shapes = vec![
        line("2"),
        line(&crate::format::js_number_string(HEIGHT - 2.0)),
    ];
    let points: Vec<String> = gold
        .iter()
        .map(|point| {
            format!(
                "{},{}",
                x(point.t.get().unwrap_or(0.0)),
                y(point.g.get().unwrap_or(0.0))
            )
        })
        .collect();
    shapes.push(SvgShape::new(
        "polyline",
        &[
            ("points", &points.join(" ")),
            ("fill", "none"),
            ("stroke", "var(--gold)"),
            ("stroke-width", "2.5"),
            ("stroke-linecap", "round"),
            ("stroke-linejoin", "round"),
        ],
    ));
    // Kill markers: circles on the curve at the event time, with the gold
    // interpolated.
    for event in participant.events.iter().flatten() {
        if event.kind.as_deref() != Some("kill") || event.victim_id.get().is_none() {
            continue;
        }
        let at = event.t.get().unwrap_or(0.0);
        let Some(amount) = gold_at(gold, at) else {
            continue;
        };
        shapes.push(SvgShape::new(
            "circle",
            &[
                ("cx", &x(at)),
                ("cy", &y(amount)),
                ("r", "3.5"),
                ("fill", "var(--state-success)"),
                ("stroke", "var(--bg)"),
                ("stroke-width", "1.5"),
            ],
        ));
    }
    Some(GoldCurve {
        shapes,
        aria: format!(
            "{}: {} {}",
            t("profile.match.goldCurve"),
            gold.len(),
            t("profile.match.goldPoints")
        ),
        minutes: fmt_minutes(tmax),
        peak: fmt_compact(gmax, lang),
    })
}
