//! The LP sparkline of the rank card (`lpSparklineV2`, ui/profile-view.js:1694):
//! the last 24 snapshots with a numeric LP, drawn over a 220x44 box.
//!
//! The model carries the geometry as typed shapes; the Dioxus component
//! renders exactly these attributes, and the golden cases record the same
//! attributes from the JS, so the constants live in one place.

use crate::format::{js_fixed, js_number_string};
use crate::profile::LpPoint;
use crate::profile_overview::replace_tokens;

const WIDTH: f64 = 220.0;
const HEIGHT: f64 = 44.0;
const PAD: f64 = 4.0;
/// The window of snapshots the curve shows.
const WINDOW: usize = 24;

/// One drawn shape of the sparkline.
#[derive(Debug, Clone, PartialEq)]
pub enum SparkShape {
    /// The filled area below the curve.
    Path { d: String },
    /// The curve itself.
    Polyline { points: String },
    /// The marker on the latest snapshot.
    Circle { cx: String, cy: String },
}

impl SparkShape {
    /// The SVG element name.
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Path { .. } => "path",
            Self::Polyline { .. } => "polyline",
            Self::Circle { .. } => "circle",
        }
    }

    /// Every attribute of the element, in the order the JS sets them.
    pub fn attrs(&self) -> Vec<(&'static str, String)> {
        let text = |value: &str| value.to_owned();
        match self {
            Self::Path { d } => vec![
                ("d", d.clone()),
                ("fill", text("var(--accent2)")),
                ("fill-opacity", text("0.12")),
                ("stroke", text("none")),
            ],
            Self::Polyline { points } => vec![
                ("points", points.clone()),
                ("fill", text("none")),
                ("stroke", text("currentColor")),
                ("stroke-width", text("2")),
                ("stroke-linecap", text("round")),
                ("stroke-linejoin", text("round")),
            ],
            Self::Circle { cx, cy } => vec![
                ("cx", cx.clone()),
                ("cy", cy.clone()),
                ("r", text("2.5")),
                ("fill", text("currentColor")),
            ],
        }
    }
}

/// The delta chip next to the sparkline label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaChip {
    pub class: &'static str,
    pub text: String,
}

/// The drawn series of one rank card.
#[derive(Debug, Clone, PartialEq)]
pub struct LpSparkline {
    /// The number of snapshots behind the curve (at most 24).
    pub count: usize,
    /// The LP change over the window; only known when both ends share a tier
    /// and a division, because raw LP is comparable within one division only.
    pub delta: Option<f64>,
    pub view_box: String,
    pub shapes: Vec<SparkShape>,
}

impl LpSparkline {
    /// The `profile.lp.window` label with the snapshot count.
    pub fn label(&self, t: &dyn Fn(&str) -> String) -> String {
        replace_tokens(&t("profile.lp.window"), &[("n", self.count.to_string())])
    }

    /// The accessible name of the chart: "Solo/Duo: last 10 snapshots".
    pub fn aria_label(&self, queue_label: &str, t: &dyn Fn(&str) -> String) -> String {
        format!("{queue_label}: {}", self.label(t))
    }

    /// The delta chip, absent when the window crosses a division or a tier.
    pub fn delta_chip(&self) -> Option<DeltaChip> {
        let delta = self.delta?;
        let (sign, class) = if delta > 0.0 {
            ("+", "lp-delta pos")
        } else if delta < 0.0 {
            ("\u{2212}", "lp-delta neg")
        } else {
            ("\u{b1}", "lp-delta")
        };
        Some(DeltaChip {
            class,
            text: format!("{sign}{} LP", js_number_string(delta.abs())),
        })
    }
}

/// `lpSparklineV2`: `None` below two numeric snapshots.
pub fn lp_sparkline(entries: &[LpPoint]) -> Option<LpSparkline> {
    let numeric: Vec<&LpPoint> = entries
        .iter()
        .filter(|entry| entry.lp.is_some_and(f64::is_finite))
        .collect();
    let rows = &numeric[numeric.len().saturating_sub(WINDOW)..];
    if rows.len() < 2 {
        return None;
    }
    let points: Vec<f64> = rows.iter().filter_map(|row| row.lp).collect();
    let min = points.iter().copied().fold(f64::INFINITY, f64::min);
    let max = points.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (max - min).max(1.0);
    let step = (WIDTH - PAD * 2.0) / (points.len() - 1) as f64;
    let xy: Vec<(f64, f64)> = points
        .iter()
        .enumerate()
        .map(|(index, lp)| {
            (
                PAD + index as f64 * step,
                HEIGHT - PAD - ((lp - min) / span) * (HEIGHT - PAD * 2.0),
            )
        })
        .collect();
    let fixed = |(x, y): &(f64, f64)| format!("{},{}", js_fixed(*x, 1), js_fixed(*y, 1));
    let line = xy.iter().map(fixed).collect::<Vec<_>>().join(" ");
    let (first_x, last) = (xy[0].0, xy[xy.len() - 1]);
    let area = format!(
        "M{} L{},{} L{},{} Z",
        xy.iter().map(fixed).collect::<Vec<_>>().join(" L"),
        js_fixed(last.0, 1),
        HEIGHT,
        js_fixed(first_x, 1),
        HEIGHT
    );
    let first = rows[0];
    let latest = rows[rows.len() - 1];
    // Raw LP restarts at every promotion and demotion, so two values are only
    // comparable inside one division. Apex tiers have no division (`None` on
    // both ends) and keep one LP scale.
    let comparable =
        !first.tier.is_empty() && first.tier == latest.tier && first.division == latest.division;
    let delta = comparable.then(|| latest.lp.unwrap_or_default() - first.lp.unwrap_or_default());
    Some(LpSparkline {
        count: rows.len(),
        delta,
        view_box: format!("0 0 {WIDTH} {HEIGHT}"),
        shapes: vec![
            SparkShape::Path { d: area },
            SparkShape::Polyline { points: line },
            SparkShape::Circle {
                cx: js_fixed(last.0, 1),
                cy: js_fixed(last.1, 1),
            },
        ],
    })
}
