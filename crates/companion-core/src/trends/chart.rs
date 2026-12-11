//! One trend chart: the inputs `makeTrendChart` of `ui/trends.js` hands to
//! the chart library ([`ChartSpec`]), and the SVG coordinates the new view
//! draws from them ([`Geometry`]).
//!
//! The spec is what the JS computes — labels, the rates with their gaps, the
//! y bounds, the rank markers, the tooltip lines, the 50% line — and the golden
//! pins it to the recorded Chart.js config. The geometry is what the library
//! makes of that config at draw time on a responsive canvas as wide as its
//! container and 205px high: the chart area, the y ticks and the x labels it
//! keeps come from [`super::layout`] (the golden pins them to what the bundled
//! Chart.js computed, at several widths), the points sit where its scales put
//! them, and the curve follows its `splineCurve` with the dataset tension.

use super::layout::{line_height, Input, TICK_LENGTH, TICK_PADDING, TITLE_PADDING};
use super::view::Translate;
use crate::format::js_number_string;

/// The canvas width before the container is measured: the old canvas at the
/// 1080x720 window. Once measured, the chart lays out at the container's width.
pub const VIEW_WIDTH: f64 = 460.0;
/// The canvas height (`.trend-canvas-wrap` is 205px high).
pub const VIEW_HEIGHT: f64 = 205.0;
/// `tension` of the dataset.
pub const TENSION: f64 = 0.28;
/// `pointRadius` of the dataset.
pub const POINT_RADIUS: f64 = 3.5;
/// `pointHoverRadius` of the dataset.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub const POINT_HOVER_RADIUS: f64 = 5.5;
/// `borderWidth` of the dataset.
pub const LINE_WIDTH: f64 = 2.0;
/// `layout.padding` right and left.
pub const PADDING_RIGHT: f64 = 8.0;
pub const PADDING_LEFT: f64 = 2.0;

/// The look of one series: its colour comes from a design token, the hex value
/// is the colour the old canvas drew (the fallback when the token is missing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetricStyle {
    /// `winRate`, `pickRate`, `banRate`; empty for the game-length chart.
    pub key: &'static str,
    pub label_key: &'static str,
    /// The custom property in `ui/tokens.css`.
    pub token: &'static str,
    pub fallback: &'static str,
}

/// `METRICS` of `ui/trends.js`.
pub const METRICS: [MetricStyle; 3] = [
    MetricStyle {
        key: "winRate",
        label_key: "trends.winRate",
        token: "--trend-win",
        fallback: "#c8aa6e",
    },
    MetricStyle {
        key: "pickRate",
        label_key: "trends.pickRate",
        token: "--trend-pick",
        fallback: "#52b6e8",
    },
    MetricStyle {
        key: "banRate",
        label_key: "trends.banRate",
        token: "--trend-ban",
        fallback: "#d86c76",
    },
];

/// The win rate by game length: its own colour.
pub const LENGTH_STYLE: MetricStyle = MetricStyle {
    key: "",
    label_key: "trends.winRate",
    token: "--trend-length",
    fallback: "#9b7cff",
};

/// One tooltip: the line of the point and the average below it.
///
/// The library calls the tooltip callbacks at hover time. The point's line is
/// built from the metric label `makeTrendChart` captured at render; the
/// average line reads its name (`trends.championAverage`) at hover, in the
/// language of that moment, so only the rate of the average is kept here.
#[derive(Clone, Debug, PartialEq)]
pub struct Tooltip {
    pub label: String,
    /// The champion average as a percent text, when the point has one.
    pub average: Option<String>,
}

impl Tooltip {
    /// `afterLabel` at hover time, with `t` translating in the current language.
    pub fn after(&self, t: Translate<'_>) -> String {
        self.average.as_ref().map_or(String::new(), |rate| {
            format!("{}: {rate}", t("trends.championAverage"))
        })
    }
}

/// What `makeTrendChart` gives the chart library.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartSpec {
    pub style: MetricStyle,
    /// The dataset label: the translated metric name.
    pub dataset_label: String,
    pub labels: Vec<String>,
    /// The rate of each point; a gap (`null`) where the rate is missing or out
    /// of range.
    pub values: Vec<Option<f64>>,
    pub y_min: f64,
    pub y_max: f64,
    /// The translated x axis title and whether it shows.
    pub x_title: String,
    pub x_title_shown: bool,
    /// `layout.padding.top`.
    pub padding_top: f64,
    /// The rank label above each point (`afterDatasetsDraw`).
    pub markers: Vec<Option<String>>,
    pub tooltips: Vec<Tooltip>,
    /// The line at 50%, drawn on the game-length chart.
    pub baseline: Option<f64>,
}

/// A rectangle of the view box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// One y axis label with its grid line.
#[derive(Clone, Debug, PartialEq)]
pub struct YTick {
    pub value: f64,
    pub y: f64,
    pub label: String,
}

/// One x axis label.
#[derive(Clone, Debug, PartialEq)]
pub struct XLabel {
    pub index: usize,
    pub x: f64,
    pub text: String,
}

/// One drawn point: its position and the rank label above it. The text of its
/// `<title>` is the tooltip at hover time ([`ChartSpec::tooltip_text`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub marker: Option<String>,
}

/// A run of points without a gap: the curve through them and the area under it
/// (both empty for a lone point).
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub line: String,
    pub area: String,
}

/// The coordinates of one chart in the view box.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    /// The chart area.
    pub plot: Rect,
    pub y_ticks: Vec<YTick>,
    pub x_labels: Vec<XLabel>,
    /// The top edge of the x labels.
    pub x_label_top: f64,
    /// The centre of the axis title.
    pub x_title: Option<(f64, f64)>,
    pub baseline_y: Option<f64>,
    pub segments: Vec<Segment>,
    pub dots: Vec<Dot>,
}

/// The y bounds of `makeTrendChart`: the rate charts frame the observed rates
/// with two points of margin, the game-length chart stays 0 to 100.
pub fn y_bounds(values: &[Option<f64>], game_length: bool) -> (f64, f64) {
    super::axis_bounds(values, game_length)
}

/// The y value on the axis of a plot: `min` at the bottom, `max` at the top
/// (the linear scale's `getPixelForValue` on a vertical axis).
pub fn y_position(plot: &Rect, y_min: f64, y_max: f64, value: f64) -> f64 {
    let span = y_max - y_min;
    if span <= 0.0 {
        return plot.bottom;
    }
    plot.top + (1.0 - (value - y_min) / span) * (plot.bottom - plot.top)
}

/// The x value of label `index` of `count` (the category scale's
/// `getPixelForValue`: the first label on the left edge, the last on the right
/// one, a lone label on the left edge).
pub fn x_position(plot: &Rect, count: usize, index: usize) -> f64 {
    let range = (count.saturating_sub(1) as f64).max(1.0);
    plot.left + index as f64 / range * (plot.right - plot.left)
}

/// A number for an SVG attribute: two decimals at most, no trailing zeros.
pub fn coord(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    js_number_string(if rounded == 0.0 { 0.0 } else { rounded })
}

/// `splineCurve` of Chart.js: the control point before and after `current`,
/// where a missing neighbour is `current` itself.
fn control_points(
    previous: Option<(f64, f64)>,
    current: (f64, f64),
    next: Option<(f64, f64)>,
) -> ((f64, f64), (f64, f64)) {
    let previous = previous.unwrap_or(current);
    let next = next.unwrap_or(current);
    let d01 = (current.0 - previous.0).hypot(current.1 - previous.1);
    let d12 = (next.0 - current.0).hypot(next.1 - current.1);
    let total = d01 + d12;
    let (s01, s12) = if total == 0.0 {
        (0.0, 0.0)
    } else {
        (d01 / total, d12 / total)
    };
    let (fa, fb) = (TENSION * s01, TENSION * s12);
    let (dx, dy) = (next.0 - previous.0, next.1 - previous.1);
    (
        (current.0 - fa * dx, current.1 - fa * dy),
        (current.0 + fb * dx, current.1 + fb * dy),
    )
}

fn clamp_to(plot: &Rect, point: (f64, f64)) -> (f64, f64) {
    (
        point.0.clamp(plot.left, plot.right),
        point.1.clamp(plot.top, plot.bottom),
    )
}

fn segment_paths(plot: &Rect, points: &[(f64, f64)]) -> Segment {
    if points.len() < 2 {
        return Segment {
            line: String::new(),
            area: String::new(),
        };
    }
    let controls: Vec<_> = (0..points.len())
        .map(|at| {
            let (before, after) = control_points(
                at.checked_sub(1).map(|i| points[i]),
                points[at],
                points.get(at + 1).copied(),
            );
            (clamp_to(plot, before), clamp_to(plot, after))
        })
        .collect();
    let mut line = format!("M{} {}", coord(points[0].0), coord(points[0].1));
    for at in 0..points.len() - 1 {
        let (from, to) = (controls[at].1, controls[at + 1].0);
        line.push_str(&format!(
            "C{} {} {} {} {} {}",
            coord(from.0),
            coord(from.1),
            coord(to.0),
            coord(to.1),
            coord(points[at + 1].0),
            coord(points[at + 1].1)
        ));
    }
    let (first, last) = (points[0], points[points.len() - 1]);
    let area = format!(
        "{line}L{} {}L{} {}Z",
        coord(last.0),
        coord(plot.bottom),
        coord(first.0),
        coord(plot.bottom)
    );
    Segment { line, area }
}

impl ChartSpec {
    /// What the library lays out for this chart on a canvas `width` wide.
    pub fn layout_at(&self, width: f64) -> super::layout::Layout {
        Input {
            width,
            height: VIEW_HEIGHT,
            padding_top: self.padding_top,
            padding_right: PADDING_RIGHT,
            padding_left: PADDING_LEFT,
            labels: &self.labels,
            y_min: self.y_min,
            y_max: self.y_max,
            x_title: self.x_title_shown,
        }
        .layout()
    }

    /// What the library lays out for this chart before its container is measured.
    #[cfg(test)]
    pub fn layout(&self) -> super::layout::Layout {
        self.layout_at(VIEW_WIDTH)
    }

    /// The coordinates of this chart before its container is measured.
    #[cfg(test)]
    pub fn geometry(&self) -> Geometry {
        self.geometry_at(VIEW_WIDTH)
    }

    /// The coordinates of this chart on a canvas `width` wide.
    pub fn geometry_at(&self, width: f64) -> Geometry {
        let layout = self.layout_at(width);
        let plot = layout.area;
        let count = self.labels.len();
        let x_of = |index: usize| x_position(&plot, count, index);
        let y_of = |value: f64| y_position(&plot, self.y_min, self.y_max, value);

        let y_ticks = layout
            .y_ticks
            .into_iter()
            .map(|(value, label)| YTick {
                value,
                y: y_of(value),
                label,
            })
            .collect();

        let x_labels = layout
            .x_ticks
            .into_iter()
            .map(|index| XLabel {
                index,
                x: x_of(index),
                text: self.labels[index].clone(),
            })
            .collect();

        let mut segments = Vec::new();
        let mut run: Vec<(f64, f64)> = Vec::new();
        let mut dots = Vec::new();
        for (index, value) in self.values.iter().enumerate() {
            match value {
                Some(value) => {
                    let (x, y) = (x_of(index), y_of(*value));
                    run.push((x, y));
                    dots.push(Dot {
                        index,
                        x,
                        y,
                        marker: self.markers.get(index).cloned().flatten(),
                    });
                }
                None => {
                    if !run.is_empty() {
                        segments.push(segment_paths(&plot, &run));
                        run.clear();
                    }
                }
            }
        }
        if !run.is_empty() {
            segments.push(segment_paths(&plot, &run));
        }

        Geometry {
            plot,
            y_ticks,
            x_labels,
            x_label_top: plot.bottom + TICK_LENGTH + TICK_PADDING,
            // The x box ends at the bottom of the canvas; the title sits in the
            // middle of its line above the title padding.
            x_title: self.x_title_shown.then(|| {
                (
                    (plot.left + plot.right) / 2.0,
                    VIEW_HEIGHT - TITLE_PADDING - line_height(super::layout::TITLE_FONT_SIZE) / 2.0,
                )
            }),
            baseline_y: self.baseline.map(y_of),
            segments,
            dots,
        }
    }

    /// The native tooltip of a point, as the library shows it at hover time:
    /// the axis label as the title, then the point's line and, when there is
    /// one, the average line in the language `t` translates into.
    pub fn tooltip_text(&self, index: usize, t: Translate<'_>) -> String {
        let title = self.labels.get(index).cloned().unwrap_or_default();
        match self.tooltips.get(index) {
            Some(tip) => match tip.after(t) {
                after if after.is_empty() => format!("{title}\n{}", tip.label),
                after => format!("{title}\n{}\n{after}", tip.label),
            },
            None => title,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(values: Vec<Option<f64>>, y_min: f64, y_max: f64) -> ChartSpec {
        let labels: Vec<String> = (0..values.len()).map(|at| format!("16.{at}")).collect();
        ChartSpec {
            style: METRICS[0],
            dataset_label: "Win rate".to_owned(),
            markers: vec![None; values.len()],
            tooltips: labels
                .iter()
                .map(|label| Tooltip {
                    label: format!("{label} line"),
                    average: None,
                })
                .collect(),
            labels,
            values,
            y_min,
            y_max,
            x_title: "Patch".to_owned(),
            x_title_shown: true,
            padding_top: 22.0,
            baseline: None,
        }
    }

    #[test]
    fn the_y_axis_runs_from_the_bottom_bound_to_the_top_bound() {
        let plot = Rect {
            left: 40.0,
            top: 20.0,
            right: 500.0,
            bottom: 180.0,
        };
        assert_eq!(y_position(&plot, 48.0, 56.0, 48.0), 180.0);
        assert_eq!(y_position(&plot, 48.0, 56.0, 56.0), 20.0);
        assert_eq!(y_position(&plot, 48.0, 56.0, 52.0), 100.0);
        // A flat axis puts everything on the bottom line instead of dividing by zero.
        assert_eq!(y_position(&plot, 50.0, 50.0, 50.0), 180.0);
    }

    #[test]
    fn the_grid_has_the_ticks_of_the_library() {
        let geometry = spec(vec![Some(51.8), Some(52.0)], 49.0, 54.0).geometry();
        let labels: Vec<&str> = geometry
            .y_ticks
            .iter()
            .map(|tick| tick.label.as_str())
            .collect();
        assert_eq!(labels, ["49%", "50%", "51%", "52%", "53%", "54%"]);
        // Bottom to top, the first one on the bottom line, the last on the top one.
        assert!((geometry.y_ticks[0].y - geometry.plot.bottom).abs() < 1e-9);
        assert!((geometry.y_ticks[5].y - geometry.plot.top).abs() < 1e-9);
    }

    #[test]
    fn a_point_sits_at_the_height_of_its_rate() {
        let chart = spec(vec![Some(49.0), Some(56.0), Some(52.0)], 48.0, 56.0);
        let geometry = chart.geometry();
        let [low, high, mid] = [&geometry.dots[0], &geometry.dots[1], &geometry.dots[2]];
        let span = geometry.plot.bottom - geometry.plot.top;
        assert!((low.y - (geometry.plot.bottom - span / 8.0)).abs() < 1e-9);
        assert_eq!(high.y, geometry.plot.top);
        assert!((mid.y - (geometry.plot.top + span / 2.0)).abs() < 1e-9);
        // The points follow the labels from the left edge to the right edge.
        assert!(low.x < high.x && high.x < mid.x);
        assert_eq!(low.x, geometry.plot.left);
        assert!((mid.x - geometry.plot.right).abs() < 1e-9);
    }

    #[test]
    fn a_gap_splits_the_curve_and_a_lone_point_has_none() {
        let chart = spec(
            vec![
                Some(50.0),
                Some(51.0),
                None,
                Some(52.0),
                None,
                Some(53.0),
                Some(54.0),
            ],
            49.0,
            55.0,
        );
        let geometry = chart.geometry();
        assert_eq!(geometry.dots.len(), 5, "the gap draws no point");
        assert_eq!(geometry.segments.len(), 3);
        assert!(geometry.segments[0].line.starts_with('M'));
        assert!(geometry.segments[0].area.ends_with('Z'));
        assert!(
            geometry.segments[1].line.is_empty(),
            "one point has no curve"
        );
        assert!(geometry.segments[1].area.is_empty());
        let indices: Vec<usize> = geometry.dots.iter().map(|dot| dot.index).collect();
        assert_eq!(indices, vec![0, 1, 3, 5, 6]);
    }

    #[test]
    fn the_curve_never_leaves_the_plot() {
        let chart = spec(
            vec![Some(50.0), Some(54.9), Some(50.1), Some(55.0), Some(49.0)],
            49.0,
            55.0,
        );
        let geometry = chart.geometry();
        let line = &geometry.segments[0].line;
        let numbers: Vec<f64> = line
            .replace(['M', 'C'], " ")
            .split_whitespace()
            .map(|number| number.parse().expect("a coordinate"))
            .collect();
        for pair in numbers.chunks(2) {
            assert!(pair[0] >= geometry.plot.left - 0.01 && pair[0] <= geometry.plot.right + 0.01);
            assert!(pair[1] >= geometry.plot.top - 0.01 && pair[1] <= geometry.plot.bottom + 0.01);
        }
    }

    #[test]
    fn crowded_labels_thin_out_from_the_first_one() {
        let few = spec(vec![Some(50.0); 3], 49.0, 55.0).geometry();
        assert_eq!(few.x_labels.len(), 3);
        let many = spec(vec![Some(50.0); 40], 49.0, 55.0).geometry();
        assert!(many.x_labels.len() < 40);
        assert_eq!(many.x_labels.first().map(|label| label.index), Some(0));
        let gaps: Vec<usize> = many
            .x_labels
            .windows(2)
            .map(|pair| pair[1].index - pair[0].index)
            .collect();
        assert!(
            gaps.iter().all(|gap| *gap == gaps[0]),
            "evenly thinned: {gaps:?}"
        );
        // A kept label sits on its point.
        let at = &many.x_labels[1];
        assert_eq!(at.x, x_position(&many.plot, 40, at.index));
    }

    #[test]
    fn a_single_point_sits_on_the_left_edge() {
        let geometry = spec(vec![Some(50.0)], 49.0, 52.0).geometry();
        let plot = geometry.plot;
        assert_eq!(geometry.dots[0].x, plot.left);
        assert!(geometry.segments[0].line.is_empty());
    }

    #[test]
    fn the_baseline_and_the_axis_title_follow_the_spec() {
        let mut chart = spec(vec![Some(49.0), Some(52.0)], 0.0, 100.0);
        chart.baseline = Some(50.0);
        chart.x_title_shown = false;
        let geometry = chart.geometry();
        let at = geometry.baseline_y.expect("a baseline");
        assert!(
            (at - (geometry.plot.top + (geometry.plot.bottom - geometry.plot.top) / 2.0)).abs()
                < 1e-9
        );
        assert!(geometry.x_title.is_none());
        chart.x_title_shown = true;
        assert!(chart.geometry().x_title.is_some());
    }

    #[test]
    fn a_point_names_its_label_and_its_lines_in_its_title() {
        let mut chart = spec(vec![Some(50.0), Some(51.0)], 49.0, 52.0);
        chart.tooltips[1].average = Some("50.00%".to_owned());
        let english = |key: &str| {
            assert_eq!(key, "trends.championAverage");
            "Champion average".to_owned()
        };
        assert_eq!(chart.tooltip_text(0, &english), "16.0\n16.0 line");
        assert_eq!(
            chart.tooltip_text(1, &english),
            "16.1\n16.1 line\nChampion average: 50.00%"
        );
        // The average's name is read at hover time; the point's line was built
        // at render.
        let spanish = |_: &str| "Promedio".to_owned();
        assert_eq!(
            chart.tooltip_text(1, &spanish),
            "16.1\n16.1 line\nPromedio: 50.00%"
        );
    }

    #[test]
    fn the_layout_follows_the_canvas_width() {
        let chart = spec(vec![Some(50.0); 16], 48.0, 53.0);
        let narrow = chart.geometry_at(464.0);
        let wide = chart.geometry_at(465.0);
        assert_eq!(narrow.x_labels.len(), 8, "every second label at 464");
        assert_eq!(wide.x_labels.len(), 16, "all labels at 465");
        assert!(wide.plot.right > narrow.plot.left);
        assert_eq!(chart.geometry(), chart.geometry_at(VIEW_WIDTH));
    }

    #[test]
    fn coordinates_print_short() {
        assert_eq!(coord(12.0), "12");
        assert_eq!(coord(12.345), "12.35");
        assert_eq!(coord(-0.001), "0");
    }
}
