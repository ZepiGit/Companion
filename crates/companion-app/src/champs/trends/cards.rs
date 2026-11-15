//! The content of `#champion-trends-content`: a state box (loading, empty,
//! unavailable, failed) or the page of an answer — the header, the summary
//! cards and one card per chart. The markup keeps the ids, classes and roles
//! of `ui/trends.js`; the charts are SVG where the old page had a canvas.

use companion_core::i18n::Lang;
use companion_core::trends::page::{Content, Diagnostic, Message, MessageKind};
use companion_core::trends::view::{ChartCard, DataView, SummaryCard};
use dioxus::prelude::*;

use super::chart::TrendChart;
use crate::i18n_ctx;
use crate::image::FallbackImg;

/// What the content host shows for the page's content, in `lang` (the
/// language of the render that built it), with the charts laid out on a
/// canvas `width` wide.
#[component]
pub fn TrendsBody(content: Content, lang: Lang, width: f64, on_retry: EventHandler<()>) -> Element {
    match content {
        Content::Blank => rsx! {},
        Content::Message(message) => rsx! {
            StateBox { message, lang, on_retry }
        },
        Content::Data(shown) => {
            let view = shown.view(&|key: &str| i18n_ctx::tr(lang, key).into_owned());
            rsx! {
                DataPage { view, lang, width }
            }
        }
    }
}

/// `renderMessage`: the box with its text, the closed diagnostics and the
/// retry button.
#[component]
pub fn StateBox(message: Message, lang: Lang, on_retry: EventHandler<()>) -> Element {
    let t = |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let class = format!("trends-state {}", message.kind.class());
    let live = if message.kind == MessageKind::Error {
        "assertive"
    } else {
        "polite"
    };
    let diagnostic = message
        .diagnostic
        .as_ref()
        .map(|diagnostic| match diagnostic {
            Diagnostic::Raw(text) => text.clone(),
            Diagnostic::Invalid => format!("Error: {}", t("trends.invalid")),
        });
    let title = t(message.key);
    let summary = t("state.diagnostics");
    let retry = t("trends.retry");
    rsx! {
        div { class: "{class}", role: "status", "aria-live": "{live}",
            p { class: "trends-state-title", "{title}" }
            if let Some(text) = diagnostic {
                details { class: "data-provenance",
                    summary { "{summary}" }
                    pre { class: "provider-diagnostic", "{text}" }
                }
            }
            if message.retry {
                button {
                    class: "btn trends-retry",
                    "type": "button",
                    onclick: move |_| on_retry.call(()),
                    "{retry}"
                }
            }
        }
    }
}

/// `renderTrends`.
#[component]
fn DataPage(view: DataView, lang: Lang, width: f64) -> Element {
    let icon = Some(view.icon.clone()).filter(|icon| !icon.is_empty());
    rsx! {
        header { class: "trends-header",
            div { class: "trends-champion",
                FallbackImg {
                    class: "trends-champion-icon".to_owned(),
                    title: view.name.clone(),
                    primary: icon,
                }
                div { class: "trends-champion-copy",
                    h2 { class: "trends-title", "{view.title}" }
                    p { class: "trends-context", "{view.context_line}" }
                }
            }
            span { class: "tag origin", "{view.origin}" }
        }
        div { class: "trends-summary-grid",
            for (at , card) in view.summaries.iter().enumerate() {
                Summary { key: "{at}", card: card.clone() }
            }
        }
        for (at , chart) in view.charts.iter().enumerate() {
            ChartSection { key: "{at}", chart: chart.clone(), lang, width }
        }
    }
}

/// `metricSummaryCard`: the label, the current rate and the rank arrow.
#[component]
fn Summary(card: SummaryCard) -> Element {
    let arrow = format!("trends-summary-arrow {}", card.arrow_class);
    rsx! {
        div { class: "trends-summary-card",
            span { class: "trends-summary-label", "{card.label}" }
            strong { class: "trends-summary-value",
                "{card.value}"
                span {
                    class: "{arrow}",
                    title: "{card.arrow_label}",
                    "aria-label": "{card.arrow_label}",
                    "{card.arrow_text}"
                }
            }
        }
    }
}

/// `makeTrendChart`: the heading with the current rank and rate, the chart
/// and the screen-reader list of the same values.
#[component]
fn ChartSection(chart: ChartCard, lang: Lang, width: f64) -> Element {
    rsx! {
        section { class: "trend-chart-card",
            div { class: "trend-chart-heading",
                h3 { class: "trend-chart-title", "{chart.title}" }
                if let Some(current) = chart.current.clone() {
                    div { class: "trend-chart-current",
                        if let Some(rank) = current.rank.clone() {
                            strong { class: "trend-rank {rank.tone}", "{rank.text}" }
                            "{rank.population}"
                        }
                        span { class: "trend-current-rate", "{current.rate}" }
                    }
                }
            }
            div { class: "trend-canvas-wrap",
                TrendChart {
                    spec: chart.spec.clone(),
                    label: chart.title.clone(),
                    described_by: chart.description_id.clone(),
                    width,
                    painted: lang,
                }
            }
            ul { id: "{chart.description_id}", class: "trend-chart-data sr-only",
                for (at , item) in chart.items.iter().enumerate() {
                    li { key: "{at}", "{item}" }
                }
            }
        }
    }
}
