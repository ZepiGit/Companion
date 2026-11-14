//! The LP sparkline under a rank card: the SVG of `lpSparklineV2` with its
//! label and delta chip. The geometry and the delta come from
//! `companion_core::profile_overview::lp_chart`; the shapes render with
//! exactly the attributes the model (and the recorded JS) carries.

use companion_core::i18n::Lang;
use companion_core::profile_overview::lp_chart::LpSparkline;
use dioxus::dioxus_core::Attribute;
use dioxus::prelude::*;

use crate::i18n_ctx;

/// `.lp-spark-wrap.rank-card-spark`: label and delta chip above the curve.
#[component]
pub fn LpSpark(spark: LpSparkline, queue_label: String, lang: Lang) -> Element {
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
                    SparkShapeNode { tag: shape.tag(), attrs: shape.attrs() }
                }
            }
        }
    }
}

/// One shape element with the attribute list of the model.
#[component]
fn SparkShapeNode(tag: &'static str, attrs: Vec<(&'static str, String)>) -> Element {
    let attributes: Vec<Attribute> = attrs
        .into_iter()
        .map(|(name, value)| Attribute::new(name, value, None, false))
        .collect();
    match tag {
        "path" => rsx! { path { ..attributes } },
        "polyline" => rsx! { polyline { ..attributes } },
        _ => rsx! { circle { ..attributes } },
    }
}
