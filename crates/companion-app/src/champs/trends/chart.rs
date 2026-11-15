//! One trend chart as an SVG: grid, axis labels, the curve over its area, the
//! points with their tooltip and the rank above them. The coordinates come
//! from `companion_core::trends::chart`, laid out like the old responsive
//! canvas at the width of the container and 205px high; colours come from the
//! design tokens through `--series` (the stylesheet draws the rest).
//!
//! Everything the chart shows is in the language of the render that built it,
//! except the average line of a point's tooltip: the library reads its name
//! at hover time, so the `<title>` follows the current language there.

use companion_core::i18n::Lang;
use companion_core::trends::chart::{coord, ChartSpec, Geometry, POINT_RADIUS, VIEW_HEIGHT};
use companion_core::trends::layout::{TICK_LENGTH, TICK_PADDING};
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::state::AppState;

/// The text of an SVG `<title>`: the characters that would open markup are
/// escaped, the line breaks stay.
pub fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// The `<title>` of a point. Dioxus has no SVG `title` element (an element
/// built through the DOM API lands in the HTML namespace and gives no tooltip
/// and no name), so the markup is set as the circle's content, where the
/// browser parses it as SVG.
pub fn point_title_markup(text: &str) -> String {
    format!("<title>{}</title>", escape_text(text))
}

/// The SVG of `spec` on a canvas `width` wide, named `label` and described by
/// the list with `described_by`. `painted` is the language of the render; the
/// tooltips' average line takes the current one (the painted one where the
/// chart is drawn outside the app, as in the markup tests).
#[component]
pub fn TrendChart(
    spec: ChartSpec,
    label: String,
    described_by: String,
    width: f64,
    painted: Lang,
) -> Element {
    let hover = try_use_context::<AppState>().map_or(painted, |state| state.lang());
    let geometry: Geometry = spec.geometry_at(width);
    let plot = geometry.plot;
    let series = format!("--series: var({})", spec.style.token);
    let view_box = format!("0 0 {} {}", coord(width), coord(VIEW_HEIGHT));
    let hover_text = |key: &str| i18n_ctx::tr(hover, key).into_owned();
    let radius = coord(POINT_RADIUS);
    let title_at = geometry.x_title;
    let axis_title = spec.x_title.clone();
    rsx! {
        svg {
            class: "trend-chart",
            view_box: "{view_box}",
            width: "{coord(width)}",
            height: "{coord(VIEW_HEIGHT)}",
            role: "img",
            "aria-label": "{label}",
            "aria-describedby": "{described_by}",
            style: "{series}",
            // A grid line per tick, with the tick mark left of the area and the
            // label right-aligned before it, as the library draws them.
            for tick in geometry.y_ticks.iter() {
                g { key: "y{tick.label}",
                    line {
                        class: "trend-grid",
                        x1: "{coord(plot.left - TICK_LENGTH)}",
                        x2: "{coord(plot.right)}",
                        y1: "{coord(tick.y)}",
                        y2: "{coord(tick.y)}",
                    }
                    text {
                        class: "trend-axis-label trend-axis-y",
                        x: "{coord(plot.left - TICK_LENGTH - TICK_PADDING)}",
                        y: "{coord(tick.y)}",
                        "{tick.label}"
                    }
                }
            }
            if let Some(at) = geometry.baseline_y {
                line {
                    class: "trend-baseline",
                    x1: "{coord(plot.left)}",
                    x2: "{coord(plot.right)}",
                    y1: "{coord(at)}",
                    y2: "{coord(at)}",
                }
            }
            for label in geometry.x_labels.iter() {
                text {
                    key: "x{label.index}",
                    class: "trend-axis-label trend-axis-x",
                    x: "{coord(label.x)}",
                    y: "{coord(geometry.x_label_top)}",
                    "{label.text}"
                }
            }
            if let Some((x, y)) = title_at {
                text {
                    class: "trend-axis-label trend-axis-title",
                    x: "{coord(x)}",
                    y: "{coord(y)}",
                    "{axis_title}"
                }
            }
            for (at , segment) in geometry.segments.iter().enumerate() {
                if !segment.line.is_empty() {
                    g { key: "s{at}",
                        path { class: "trend-area", d: "{segment.area}" }
                        path { class: "trend-line", d: "{segment.line}" }
                    }
                }
            }
            for dot in geometry.dots.iter() {
                circle {
                    key: "d{dot.index}",
                    class: "trend-dot",
                    cx: "{coord(dot.x)}",
                    cy: "{coord(dot.y)}",
                    r: "{radius}",
                    dangerous_inner_html: "{point_title_markup(&spec.tooltip_text(dot.index, &hover_text))}",
                }
                if let Some(marker) = dot.marker.clone() {
                    text {
                        key: "m{dot.index}",
                        class: "trend-marker",
                        x: "{coord(dot.x)}",
                        y: "{coord(dot.y - 8.0)}",
                        "{marker}"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_cannot_open_markup() {
        assert_eq!(
            escape_text(r#"16.15 <b>&"x"'"#),
            "16.15 &lt;b&gt;&amp;&quot;x&quot;&#39;"
        );
        assert_eq!(
            point_title_markup("16.15\nWin rate: 52.00%"),
            "<title>16.15\nWin rate: 52.00%</title>"
        );
        assert_eq!(
            point_title_markup("</title><script>"),
            "<title>&lt;/title&gt;&lt;script&gt;</title>"
        );
    }
}
