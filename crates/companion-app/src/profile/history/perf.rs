//! The performance chart of a match selection (`perfChartV2`): the raw KDA on
//! the left axis, the champion damage on the right, one dot per game. The
//! geometry is `companion_core::profile_history::perf`; this paints it.

use companion_core::i18n::Lang;
use companion_core::profile_history::perf::PerfChart;
use dioxus::prelude::*;

use super::ShapeNode;
use crate::i18n_ctx;

/// `.perf-block`: legend, axis note, the two axes around the SVG, and the
/// champions of the last five games under it.
#[component]
pub fn PerfBlock(chart: PerfChart, lang: Lang) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let aria = format!("{}: {}", t("profile.perf.title"), t("profile.perf.axes"));
    rsx! {
        div { class: "perf-block",
            div { class: "perf-legend",
                for (swatch, key) in chart.legend.iter().copied() {
                    span { key: "{swatch}", class: "perf-legend-item",
                        span { class: "perf-swatch {swatch}", "aria-hidden": "true" }
                        span { {t(key)} }
                    }
                }
            }
            div { class: "perf-axes-note", {t("profile.perf.axes")} }
            div { class: "perf-grid",
                div { class: "perf-ax left",
                    for (index, label) in chart.left.iter().enumerate() {
                        span { key: "{index}", "{label}" }
                    }
                }
                svg {
                    class: "perf-svg",
                    view_box: "0 0 600 92",
                    preserve_aspect_ratio: "none",
                    role: "img",
                    "aria-label": "{aria}",
                    for (index, shape) in chart.shapes.iter().cloned().enumerate() {
                        ShapeNode { key: "{index}", shape }
                    }
                }
                div { class: "perf-ax right",
                    for (index, label) in chart.right.iter().enumerate() {
                        span { key: "{index}", "{label}" }
                    }
                }
            }
            div { class: "perf-labels",
                for (index, label) in chart.labels.iter().enumerate() {
                    span { key: "{index}", "{label}" }
                }
            }
        }
    }
}
