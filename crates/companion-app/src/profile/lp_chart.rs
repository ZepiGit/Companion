//! The LP sparkline under a rank card: the SVG of `lpSparklineV2` with its
//! label and delta chip. The geometry and the delta come from
//! `companion_core::profile_overview::lp_chart`; the shapes render with
//! exactly the attributes the model (and the recorded JS) carries.

use companion_core::i18n::Lang;
use companion_core::profile_history::SvgShape;
use companion_core::profile_overview::lp_chart::LpSparkline;
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::profile::history::ShapeNode;

/// `.lp-spark-wrap.rank-card-spark`: label and delta chip above the curve.
#[component]
pub(crate) fn LpSpark(spark: LpSparkline, queue_label: String, lang: Lang) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let label = spark.label(&t);
    let aria = spark.aria_label(&queue_label, &t);
    let chip = spark.delta_chip();
    rsx! {
        div { class: "lp-spark-wrap rank-card-spark",
            div { class: "lp-spark-head",
                span { class: "lp-spark-label", "{label}" }
                if let Some(chip) = chip {
                    span { class: "{chip.class}", "{chip.text}" }
                }
            }
            svg {
                class: "lp-sparkline",
                view_box: "{spark.view_box}",
                preserve_aspect_ratio: "none",
                role: "img",
                "aria-label": "{aria}",
                for shape in spark.shapes.iter() {
                    ShapeNode {
                        shape: SvgShape {
                            tag: shape.tag(),
                            attrs: shape.attrs(),
                        },
                    }
                }
            }
        }
    }
}
