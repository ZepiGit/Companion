//! The two axes of a trend chart as the bundled Chart.js 4.5.1
//! (`ui/chart.umd.js`) lays them out: the chart area, the ticks the linear y
//! scale generates and keeps, and the labels the category x scale keeps.
//!
//! `makeTrendChart` hands the library explicit y bounds, a `${value}%` tick
//! callback, a 10px tick font and the layout padding; everything else is the
//! library's own decision at draw time on a canvas `.trend-canvas-wrap` makes
//! 205px high. The functions below follow the library's code for exactly this
//! configuration — the box layout (`layouts.update` with its fit passes), the
//! linear tick generation (`generateTicks` with `niceNum`, the bounds included,
//! the tick limit from the axis height), the label sizes, the auto-skip of both
//! axes and the paddings the outer x labels claim — so the drawn axes are the
//! old canvas's. Text is measured with the Helvetica advance widths: Helvetica
//! is the first family of the library's default font, and Arial and the Linux
//! fallbacks are metric-compatible with it.

use super::chart::Rect;
use crate::format::js_number_string;

/// The tick font size (`ticks.font.size`).
pub(crate) const TICK_FONT_SIZE: f64 = 10.0;
/// The size of the axis title (the library's default font size).
pub(crate) const TITLE_FONT_SIZE: f64 = 12.0;
/// `grid.tickLength`; it counts even where the grid is hidden (`drawTicks`).
pub const TICK_LENGTH: f64 = 8.0;
/// `ticks.padding`.
pub const TICK_PADDING: f64 = 3.0;
/// `title.padding` above and below the axis title.
pub(crate) const TITLE_PADDING: f64 = 4.0;
/// `ticks.autoSkipPadding`.
const AUTO_SKIP_PADDING: f64 = 3.0;
/// The default `maxTicksLimit` of a linear scale.
const MAX_TICKS_LIMIT: f64 = 11.0;
/// `grace: "3%"` of the y scale.
const GRACE: f64 = 3.0 / 100.0;

/// The line height of a font of `size` (`lineHeight: 1.2`).
pub(crate) fn line_height(size: f64) -> f64 {
    size * 1.2
}

/// Helvetica advance widths in 1/1000 em for printable ASCII.
fn advance(character: char) -> f64 {
    const WIDTHS: [u16; 95] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278,
        278, // ' '../
        556, 556, 556, 556, 556, 556, 556, 556, 556, 556, // 0-9
        278, 278, 584, 584, 584, 556, 1015, // :;<=>?@
        667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, // A-M
        722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, // N-Z
        278, 278, 278, 469, 556, 333, // [\]^_`
        556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, // a-m
        556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, // n-z
        334, 260, 334, 584, // {|}~
    ];
    let code = character as u32;
    if (32..127).contains(&code) {
        f64::from(WIDTHS[(code - 32) as usize])
    } else {
        556.0
    }
}

/// `ctx.measureText(text).width` in a Helvetica font of `size`.
pub(crate) fn text_width(text: &str, size: f64) -> f64 {
    text.chars().fold(0.0, |width, character| {
        width + advance(character) * size / 1000.0
    })
}

/// `Math.round`: halves go up.
fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// The category scale's fraction for label `index` of `count`: the first
/// label on the left edge, the last on the right one, a lone label on the
/// left edge. Both axes of the chart read their x positions from it.
pub(crate) fn category_fraction(count: usize, index: usize) -> f64 {
    let range = (count.saturating_sub(1) as f64).max(1.0);
    index as f64 / range
}

/// `almostEquals`.
fn almost_equals(x: f64, y: f64, epsilon: f64) -> bool {
    (x - y).abs() < epsilon
}

/// `niceNum`: 1, 2, 5 or 10 times a power of ten.
fn nice_num(range: f64) -> f64 {
    let rounded = js_round(range);
    let range = if almost_equals(range, rounded, range / 1000.0) {
        rounded
    } else {
        range
    };
    let nice_range = 10f64.powf(range.log10().floor());
    let fraction = range / nice_range;
    let nice = if fraction <= 1.0 {
        1.0
    } else if fraction <= 2.0 {
        2.0
    } else if fraction <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * nice_range
}

/// `_decimalPlaces`.
fn decimal_places(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let mut e = 1.0;
    let mut places = 0;
    while js_round(value * e) / e != value && places < 30 {
        e *= 10.0;
        places += 1;
    }
    places
}

/// `relativeLabelSize` on a vertical axis without rotation.
fn relative_label_size(value: f64, min_spacing: f64) -> f64 {
    let length = 0.75 * min_spacing * number_text(value).len() as f64;
    min_spacing.min(length)
}

/// `String(value)`: JS prints minus zero as `0`.
fn number_text(value: f64) -> String {
    js_number_string(if value == 0.0 { 0.0 } else { value })
}

/// `generateTicks` for the y scale of a trend chart: explicit `min` and `max`,
/// no step, no count, no precision, `bounds: "ticks"`, the bounds included.
/// `range` is the data range with the grace added.
fn generate_ticks(
    max_ticks: f64,
    min: f64,
    max: f64,
    max_digits: f64,
    range: (f64, f64),
) -> Vec<f64> {
    let (rmin, rmax) = range;
    if rmax.partial_cmp(&rmin) != Some(std::cmp::Ordering::Greater) {
        // Unreachable with the bounds `makeTrendChart` sets (they are at least
        // two points apart); kept so a flat range cannot divide by zero.
        return vec![min];
    }
    let max_spaces = max_ticks - 1.0;
    let min_spacing = (rmax - rmin) / (max_digits + 1.0);
    // No step option: the unit is 1.
    let mut spacing = nice_num((rmax - rmin) / max_spaces);
    let spaces = (rmax / spacing).ceil() - (rmin / spacing).floor();
    if spaces > max_spaces {
        spacing = nice_num(spaces * spacing / max_spaces);
    }
    let mut nice_min = (rmin / spacing).floor() * spacing;
    let mut nice_max = (rmax / spacing).ceil() * spacing;
    let mut num_spaces = (nice_max - nice_min) / spacing;
    num_spaces = if almost_equals(num_spaces, js_round(num_spaces), spacing / 1000.0) {
        js_round(num_spaces)
    } else {
        num_spaces.ceil()
    };
    let places = decimal_places(spacing).max(decimal_places(nice_min));
    let factor = 10f64.powi(places);
    nice_min = js_round(nice_min * factor) / factor;
    nice_max = js_round(nice_max * factor) / factor;

    let mut ticks = Vec::new();
    let mut j = 0.0;
    if nice_min != min {
        ticks.push(min);
        if nice_min < min {
            j += 1.0;
        }
        if almost_equals(
            js_round((nice_min + j * spacing) * factor) / factor,
            min,
            relative_label_size(min, min_spacing),
        ) {
            j += 1.0;
        }
    }
    while j < num_spaces {
        let tick = js_round((nice_min + j * spacing) * factor) / factor;
        if tick > max {
            break;
        }
        ticks.push(tick);
        j += 1.0;
    }
    if nice_max != max {
        match ticks.last_mut() {
            Some(last) if almost_equals(*last, max, relative_label_size(max, min_spacing)) => {
                *last = max;
            }
            _ => ticks.push(max),
        }
    } else {
        ticks.push(nice_max);
    }
    ticks
}

/// The auto-skip of `count` ticks on an axis of `length` whose margins add up
/// to `max_length`, with labels `tick_size` long along the axis: every
/// `spacing`-th tick from the first one stays.
fn auto_skip(count: usize, length: f64, max_length: f64, tick_size: f64) -> Vec<usize> {
    // `determineMaxTicks` (no offset on either axis).
    let limit = (length / tick_size + 1.0)
        .min(max_length / tick_size)
        .floor();
    let spacing = (count as f64 / limit).max(1.0).ceil();
    let mut kept = Vec::new();
    let mut next = 0.0;
    for index in 0..count {
        if index as f64 == next {
            kept.push(index);
            next = js_round(kept.len() as f64 * spacing);
        }
    }
    kept
}

/// The four sides of a box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sides {
    top: f64,
    right: f64,
    bottom: f64,
    left: f64,
}

impl Sides {
    fn max(self, other: Sides) -> Sides {
        Sides {
            top: self.top.max(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
            left: self.left.max(other.left),
        }
    }
}

/// The y scale after one `update`.
struct YFit {
    width: f64,
    ticks: Vec<(f64, String)>,
    padding: Sides,
}

/// The x scale after one `update`.
struct XFit {
    height: f64,
    ticks: Vec<usize>,
    padding: Sides,
}

/// What a trend chart hands the library.
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    /// The canvas size.
    pub width: f64,
    pub height: f64,
    /// `layout.padding` (the bottom is 0).
    pub padding_top: f64,
    pub padding_right: f64,
    pub padding_left: f64,
    pub labels: &'a [String],
    pub y_min: f64,
    pub y_max: f64,
    /// Whether the x axis shows its title.
    pub x_title: bool,
}

/// The axes the library drew.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub area: Rect,
    /// The y ticks with their labels, bottom to top.
    pub y_ticks: Vec<(f64, String)>,
    /// The indices of the x labels that show.
    pub x_ticks: Vec<usize>,
}

impl Input<'_> {
    /// `LinearScale.update` of the y scale.
    fn fit_y(&self, max_width: f64, max_height: f64, margins: Sides) -> YFit {
        let height = max_height;
        let (min, max) = (self.y_min, self.y_max);
        let change = GRACE * ((max - min) / 2.0);
        let range = (min + -change.abs(), max + change);
        let tick_line = line_height(TICK_FONT_SIZE);
        let max_ticks = MAX_TICKS_LIMIT
            .min((height / tick_line.min(40.0)).ceil())
            .max(2.0);
        let values = generate_ticks(max_ticks, min, max, height / tick_line, range);
        let max_length = height + margins.top + margins.bottom;
        let kept = auto_skip(
            values.len(),
            height,
            max_length,
            tick_line + AUTO_SKIP_PADDING,
        );
        let ticks: Vec<(f64, String)> = kept
            .into_iter()
            .map(|index| (values[index], format!("{}%", number_text(values[index]))))
            .collect();
        let widest = ticks
            .iter()
            .map(|(_, label)| text_width(label, TICK_FONT_SIZE))
            .fold(0.0, f64::max);
        let width = max_width.min(TICK_LENGTH + widest + 2.0 * TICK_PADDING);
        let half = if ticks.is_empty() {
            0.0
        } else {
            tick_line / 2.0
        };
        YFit {
            width,
            ticks,
            padding: Sides {
                top: half + TICK_PADDING,
                bottom: half + TICK_PADDING,
                ..Sides::default()
            },
        }
    }

    /// `CategoryScale.update` of the x scale.
    fn fit_x(&self, max_width: f64, max_height: f64, margins: Sides) -> XFit {
        let width = max_width;
        let count = self.labels.len();
        let widths: Vec<f64> = self
            .labels
            .iter()
            .map(|label| text_width(label, TICK_FONT_SIZE))
            .collect();
        let tick_line = line_height(TICK_FONT_SIZE);
        let widest = widths.iter().copied().fold(0.0, f64::max);
        let ticks = auto_skip(
            count,
            width,
            width + margins.left + margins.right,
            widest + AUTO_SKIP_PADDING,
        );
        let title = if self.x_title {
            line_height(TITLE_FONT_SIZE) + 2.0 * TITLE_PADDING
        } else {
            0.0
        };
        let label_height = if ticks.is_empty() { 0.0 } else { tick_line };
        let height = max_height.min(TICK_LENGTH + title + label_height + 2.0 * TICK_PADDING);
        // `_calculatePadding`: half of the first and the last kept label may
        // stick out beyond the first and the last tick.
        let pixel = |index: usize| category_fraction(count, index) * width;
        let (first, last) = match (ticks.first(), ticks.last()) {
            (Some(first), Some(last)) => (*first, *last),
            _ => {
                return XFit {
                    height,
                    ticks,
                    padding: Sides::default(),
                }
            }
        };
        let before = pixel(first);
        let after = width - pixel(last);
        let left =
            ((widths[first] / 2.0 - before + TICK_PADDING) * width / (width - before)).max(0.0);
        let right =
            ((widths[last] / 2.0 - after + TICK_PADDING) * width / (width - after)).max(0.0);
        XFit {
            height,
            ticks,
            padding: Sides {
                left,
                right,
                ..Sides::default()
            },
        }
    }

    /// `layouts.update`: the y box on the left, the x box at the bottom, fitted
    /// in the library's order (vertical, horizontal, vertical again when the
    /// height moved), then the paddings the boxes claimed.
    pub fn layout(&self) -> Layout {
        let padding = Sides {
            top: self.padding_top,
            right: self.padding_right,
            bottom: 0.0,
            left: self.padding_left,
        };
        let available_width = (self.width - (padding.left + padding.right)).max(0.0);
        let available_height = (self.height - (padding.top + padding.bottom)).max(0.0);
        // One vertical box.
        let v_box_max_width = available_width / 2.0;
        let h_box_max_height = available_height / 2.0;
        let mut max_padding = padding;
        let mut area = padding;
        let resize = |max_padding: Sides, area: Sides| {
            (
                (self.width
                    - (max_padding.left.max(area.left) + max_padding.right.max(area.right)))
                .max(0.0),
                (self.height
                    - (max_padding.top.max(area.top) + max_padding.bottom.max(area.bottom)))
                .max(0.0),
            )
        };
        let vertical_margins = |max_padding: Sides, area: Sides| Sides {
            top: area.top.max(max_padding.top),
            bottom: area.bottom.max(max_padding.bottom),
            ..Sides::default()
        };

        // The y box.
        let mut y = self.fit_y(
            v_box_max_width,
            available_height,
            vertical_margins(max_padding, area),
        );
        let mut y_size = y.width.max(0.0);
        area.left += y_size;
        max_padding = max_padding.max(y.padding);
        let (mut w, mut h) = resize(max_padding, area);

        // The x box.
        let x = self.fit_x(
            w,
            h_box_max_height,
            Sides {
                left: area.left.max(max_padding.left),
                right: area.right.max(max_padding.right),
                ..Sides::default()
            },
        );
        area.bottom += x.height.max(0.0);
        max_padding = max_padding.max(x.padding);
        let before = h;
        (w, h) = resize(max_padding, area);

        // The height moved: the y box fits again.
        if h != before {
            y = self.fit_y(v_box_max_width, h, vertical_margins(max_padding, area));
            area.left -= y_size;
            y_size = y.width.max(0.0);
            area.left += y_size;
            max_padding = max_padding.max(y.padding);
            (w, h) = resize(max_padding, area);
        }

        // `handleMaxPadding`: a side the boxes' paddings claimed more of grows.
        area.top += (max_padding.top - area.top).max(0.0);
        area.left += (max_padding.left - area.left).max(0.0);
        Layout {
            area: Rect {
                left: area.left,
                top: area.top,
                right: area.left + w,
                bottom: area.top + h,
            },
            y_ticks: y.ticks,
            x_ticks: x.ticks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| (*text).to_owned()).collect()
    }

    fn input<'a>(labels: &'a [String], y_min: f64, y_max: f64) -> Input<'a> {
        Input {
            width: 460.0,
            height: 205.0,
            padding_top: 22.0,
            padding_right: 8.0,
            padding_left: 2.0,
            labels,
            y_min,
            y_max,
            x_title: true,
        }
    }

    fn tick_labels(layout: &Layout) -> Vec<&str> {
        layout
            .y_ticks
            .iter()
            .map(|(_, label)| label.as_str())
            .collect()
    }

    #[test]
    fn text_is_measured_in_helvetica() {
        assert!((text_width("49%", 10.0) - 20.01).abs() < 1e-9);
        assert!((text_width("16.14", 10.0) - 25.02).abs() < 1e-9);
        assert!((text_width("2026-09-21", 10.0) - 51.14).abs() < 1e-9);
    }

    #[test]
    fn the_y_ticks_are_the_libraries() {
        let two = labels(&["16.14", "16.15"]);
        let low = input(&two, 0.0, 4.0).layout();
        assert_eq!(
            tick_labels(&low),
            ["0%", "0.5%", "1%", "1.5%", "2%", "2.5%", "3%", "3.5%", "4%"]
        );
        // The upper bound replaces the grid step next to it.
        let daily = input(&two, 0.0, 53.0).layout();
        assert_eq!(
            tick_labels(&daily),
            ["0%", "10%", "20%", "30%", "40%", "53%"]
        );
        let near = input(&two, 31.0, 39.0).layout();
        assert_eq!(
            tick_labels(&near),
            ["31%", "32%", "33%", "34%", "35%", "36%", "37%", "38%", "39%"]
        );
        let wide = input(&two, 38.0, 56.0).layout();
        assert_eq!(tick_labels(&wide), ["38%", "40%", "45%", "50%", "56%"]);
    }

    #[test]
    fn the_area_leaves_room_for_the_labels() {
        let two = labels(&["16.14", "16.15"]);
        let layout = input(&two, 49.0, 54.0).layout();
        let area = layout.area;
        assert!((area.left - 36.01).abs() < 1e-9, "{area:?}");
        assert_eq!(area.top, 22.0);
        assert!((area.right - 444.49).abs() < 1e-9, "{area:?}");
        assert!((area.bottom - 156.6).abs() < 1e-9, "{area:?}");
    }

    #[test]
    fn crowded_x_labels_keep_every_nth_from_the_first() {
        let patches: Vec<String> = (1..=40).map(|at| format!("16.{at}")).collect();
        let layout = input(&patches, 48.0, 54.0).layout();
        assert_eq!(layout.x_ticks, (0..40).step_by(3).collect::<Vec<_>>());
        let days: Vec<String> = (1..=30).map(|day| format!("2026-09-{day:02}")).collect();
        let layout = input(&days, 48.0, 54.0).layout();
        assert_eq!(layout.x_ticks, (0..30).step_by(4).collect::<Vec<_>>());
    }

    #[test]
    fn nice_numbers_are_one_two_or_five_times_a_power_of_ten() {
        assert_eq!(nice_num(0.74), 1.0);
        assert_eq!(nice_num(1.3), 2.0);
        assert_eq!(nice_num(4.2), 5.0);
        assert_eq!(nice_num(7.0), 10.0);
        assert_eq!(nice_num(0.0412), 0.05);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(2.5), 3.0);
    }
}
