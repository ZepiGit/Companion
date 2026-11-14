//! One trend chart: the inputs `makeTrendChart` of `ui/trends.js` hands to
//! the chart library ([`ChartSpec`]), and the SVG coordinates the new view
//! draws from them ([`Geometry`]).
//!
//! The spec is what the JS computes — labels, the rates with their gaps, the
//! y bounds, the rank markers, the tooltip lines, the 50% line — and the golden
//! pins it to the recorded Chart.js config. The geometry is this port's own:
//! Chart.js lays the canvas out at draw time, so the axes, the grid, the
//! curve (`splineCurve` with the dataset tension) and the point positions are
//! derived here over a fixed view box.

use crate::format::js_number_string;

/// The width of the view box; the SVG scales to its container.
pub const VIEW_WIDTH: f64 = 560.0;
/// The height of the view box (the `205` of the canvas).
pub const VIEW_HEIGHT: f64 = 205.0;
/// `tension` of the dataset.
pub const TENSION: f64 = 0.28;
/// `pointRadius` of the dataset.
pub const POINT_RADIUS: f64 = 3.5;
/// `pointHoverRadius` of the dataset.
pub const POINT_HOVER_RADIUS: f64 = 5.5;
/// `borderWidth` of the dataset.
pub const LINE_WIDTH: f64 = 2.0;
/// `layout.padding` right and left.
pub const PADDING_RIGHT: f64 = 8.0;
pub const PADDING_LEFT: f64 = 2.0;
/// The first and the last point sit this far inside the plot: the rank label
/// above a point is wider than the point and must not run over the axis labels.
pub const POINT_INSET: f64 = 16.0;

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

/// One tooltip: the line of the point and the average line below it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tooltip {
    pub label: String,
    pub after: String,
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

/// One drawn point: its position, the text of its `<title>` and the rank label
/// above it.
#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub title: String,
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
    pub plot: Rect,
    pub y_ticks: Vec<YTick>,
    pub x_labels: Vec<XLabel>,
    /// The x position and baseline of the axis title.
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

/// The y value on the axis of a plot: `min` at the bottom, `max` at the top.
pub fn y_position(plot: &Rect, y_min: f64, y_max: f64, value: f64) -> f64 {
    let span = y_max - y_min;
    if span <= 0.0 {
        return plot.bottom;
    }
    plot.bottom - (value - y_min) / span * (plot.bottom - plot.top)
}

/// Grid values of the y axis: the multiples of a 1, 2 or 5 step inside the
/// bounds, at most six intervals.
pub fn y_tick_values(y_min: f64, y_max: f64) -> Vec<f64> {
    let span = y_max - y_min;
    if span <= 0.0 {
        return vec![y_min];
    }
    let raw = span / 5.0;
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|factor| factor * magnitude)
        .find(|step| *step >= raw - 1e-12)
        .unwrap_or(magnitude * 10.0);
    let first = (y_min / step - 1e-9).ceil() as i64;
    let last = (y_max / step + 1e-9).floor() as i64;
    (first..=last)
        .map(|k| ((k as f64) * step * 1e6).round() / 1e6)
        .collect()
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

/// How many labels to skip so the kept ones do not touch: every `step`-th,
/// counted from the last point (the newest patch always shows).
fn label_step(labels: &[String], plot_width: f64) -> usize {
    if labels.len() < 2 {
        return 1;
    }
    let widest = labels
        .iter()
        .map(|label| label.chars().count() as f64 * 5.6)
        .fold(0.0, f64::max);
    let spacing = plot_width / (labels.len() - 1) as f64;
    ((widest + 8.0) / spacing).ceil().max(1.0) as usize
}

impl ChartSpec {
    /// The coordinates of this chart in the view box.
    pub fn geometry(&self) -> Geometry {
        let tick_values = y_tick_values(self.y_min, self.y_max);
        let tick_labels: Vec<String> = tick_values
            .iter()
            .map(|value| format!("{}%", js_number_string(*value)))
            .collect();
        let widest_tick = tick_labels
            .iter()
            .map(|label| label.chars().count())
            .max()
            .unwrap_or(2) as f64;
        let bottom_reserved = 18.0 + if self.x_title_shown { 15.0 } else { 0.0 };
        let plot = Rect {
            left: PADDING_LEFT + widest_tick * 6.0 + 6.0,
            top: self.padding_top,
            right: VIEW_WIDTH - PADDING_RIGHT,
            bottom: VIEW_HEIGHT - bottom_reserved,
        };
        let count = self.labels.len();
        let (first, last) = (plot.left + POINT_INSET, plot.right - POINT_INSET);
        let x_of = |index: usize| {
            if count < 2 {
                (plot.left + plot.right) / 2.0
            } else {
                first + (last - first) * index as f64 / (count - 1) as f64
            }
        };
        let y_of = |value: f64| y_position(&plot, self.y_min, self.y_max, value);

        let y_ticks = tick_values
            .iter()
            .zip(tick_labels)
            .map(|(value, label)| YTick {
                value: *value,
                y: y_of(*value),
                label,
            })
            .collect();

        let step = label_step(&self.labels, last - first);
        let x_labels = (0..count)
            .filter(|index| (count - 1 - index).is_multiple_of(step))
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
                        title: self.tooltip_text(index),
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
            x_title: self
                .x_title_shown
                .then(|| ((plot.left + plot.right) / 2.0, VIEW_HEIGHT - 3.0)),
            baseline_y: self.baseline.map(y_of),
            segments,
            dots,
        }
    }

    /// The native tooltip of a point, as the library shows it: the axis label
    /// as the title, then the point's line and, when there is one, the average
    /// line.
    pub fn tooltip_text(&self, index: usize) -> String {
        let title = self.labels.get(index).cloned().unwrap_or_default();
        match self.tooltips.get(index) {
            Some(tip) if !tip.after.is_empty() => {
                format!("{title}\n{}\n{}", tip.label, tip.after)
            }
            Some(tip) => format!("{title}\n{}", tip.label),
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
                    after: String::new(),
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
    fn the_grid_steps_in_one_two_or_five() {
        assert_eq!(
            y_tick_values(49.0, 54.0),
            vec![49.0, 50.0, 51.0, 52.0, 53.0, 54.0]
        );
        assert_eq!(
            y_tick_values(0.0, 100.0),
            vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]
        );
        assert_eq!(y_tick_values(0.0, 4.0), vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(y_tick_values(0.0, 2.0), vec![0.0, 0.5, 1.0, 1.5, 2.0]);
        assert_eq!(y_tick_values(30.0, 44.0), vec![30.0, 35.0, 40.0]);
        for (low, high) in [(0.0, 7.0), (12.0, 40.0), (97.0, 100.0), (0.0, 0.3)] {
            let ticks = y_tick_values(low, high);
            assert!(ticks.len() <= 7, "{low}..{high}: {ticks:?}");
            assert!(ticks.iter().all(|tick| (low..=high).contains(tick)));
        }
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
        assert_eq!(low.x, geometry.plot.left + POINT_INSET);
        assert_eq!(mid.x, geometry.plot.right - POINT_INSET);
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
    fn the_newest_label_always_shows_and_crowded_labels_thin_out() {
        let few = spec(vec![Some(50.0); 3], 49.0, 55.0).geometry();
        assert_eq!(few.x_labels.len(), 3);
        let many = spec(vec![Some(50.0); 40], 49.0, 55.0).geometry();
        assert!(many.x_labels.len() < 40);
        assert_eq!(many.x_labels.last().map(|label| label.index), Some(39));
        let gaps: Vec<usize> = many
            .x_labels
            .windows(2)
            .map(|pair| pair[1].index - pair[0].index)
            .collect();
        assert!(
            gaps.iter().all(|gap| *gap == gaps[0]),
            "evenly thinned: {gaps:?}"
        );
    }

    #[test]
    fn a_single_point_is_centered() {
        let geometry = spec(vec![Some(50.0)], 49.0, 52.0).geometry();
        let plot = geometry.plot;
        assert_eq!(geometry.dots[0].x, (plot.left + plot.right) / 2.0);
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
        chart.tooltips[1].after = "Champion average: 50.00%".to_owned();
        let geometry = chart.geometry();
        assert_eq!(geometry.dots[0].title, "16.0\n16.0 line");
        assert_eq!(
            geometry.dots[1].title,
            "16.1\n16.1 line\nChampion average: 50.00%"
        );
    }

    #[test]
    fn coordinates_print_short() {
        assert_eq!(coord(12.0), "12");
        assert_eq!(coord(12.345), "12.35");
        assert_eq!(coord(-0.001), "0");
    }
}
