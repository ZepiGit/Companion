//! The build source comparison disclosure under the recommendation
//! header (`07-build-source-comparison`): one compact disclosure with a
//! chip per compatible source — provider and its context labels (region,
//! tier, patch) over at most three core items, each marked shared ✓ or
//! differing ≠, so agreement never rests on color alone. The view is
//! rebuilt from the answer the page already holds (`last_rec` of the
//! running load — the sequence guard of the chain decides which answer
//! that is), never from a new request: opening the disclosure cannot
//! fetch a provider again.
//!
//! With fewer than two comparable rows the disclosure stays a one-line
//! status. A stale row keeps its chip and its status word; it shows no
//! items and proves nothing. A row that merely is absent is not drawn
//! at all.

use companion_core::i18n::Lang;
use companion_core::rec_model::{
    source_comparison, ComparedToken, ComparisonHint, ComparisonStatus, ComparisonView, RenderCtx,
};
use dioxus::prelude::*;

use super::items::ViewImg;
use super::{item_db, with_inputs};
use crate::i18n_ctx;
use crate::state::AppState;

/// One row's status word from the existing catalogs: the stale word of
/// the meta line.
fn status_words(row: &companion_core::rec_model::SourceRowView, lang: Lang) -> String {
    if row.stale {
        i18n_ctx::tr(lang, "rec.metaStale").into_owned()
    } else {
        String::new()
    }
}

/// One compared token: its icon (or text, for icons without a source)
/// plus the agreement glyph beside it.
#[component]
fn ComparedTokenPaint(token: ComparedToken, lang: Lang) -> Element {
    let (glyph, key) = if token.shared {
        ("\u{2713}", "rec.sources.shared")
    } else {
        ("\u{2260}", "rec.sources.differing")
    };
    let spoken = i18n_ctx::tr(lang, key);
    rsx! {
        span {
            class: if token.shared {
                "src-cmp-token is-shared"
            } else {
                "src-cmp-token is-differing"
            },
            title: "{token.text}",
            span { class: "src-cmp-mark", "aria-hidden": "true", "{glyph}" }
            span { class: "sr-only", "{spoken}" }
            match token.img.clone().filter(|img| img.src.is_some()) {
                Some(img) => rsx! { ViewImg { img } },
                None => rsx! { span { class: "src-cmp-text", "{token.text}" } },
            }
        }
    }
}

/// The comparison view painted: the status line for a single source, the
/// disclosure for a compared one.
#[component]
pub(crate) fn SourceComparisonPaint(view: ComparisonView, lang: Lang) -> Element {
    match view.status {
        ComparisonStatus::Empty => rsx! {},
        ComparisonStatus::Single => {
            let line = view
                .rows
                .iter()
                .map(|row| {
                    let mut text = row.provider.clone();
                    if !row.context.is_empty() {
                        text.push_str(" \u{b7} ");
                        text.push_str(&row.context);
                    }
                    let words = status_words(row, lang);
                    if !words.is_empty() {
                        text.push_str(" \u{b7} ");
                        text.push_str(&words);
                    }
                    text
                })
                .collect::<Vec<_>>()
                .join("   ");
            rsx! {
                div { class: "src-cmp-status", id: "rec-source-comparison", "{line}" }
            }
        }
        ComparisonStatus::Compared => {
            // The disclosure's own title, from the catalog — the provider
            // names stand in the chips below, not joined into the summary
            // line. The summary glyph carries the verdict at a glance.
            let summary = i18n_ctx::tr(lang, "rec.sources.title").into_owned();
            let (glyph, key) = if view.agree {
                ("\u{2713}", "rec.sources.coreIdentical")
            } else if view.order_only {
                ("\u{2248}", "rec.sources.coreOrderOnly")
            } else {
                ("\u{2260}", "rec.sources.coreDiffers")
            };
            let result_label = i18n_ctx::tr(lang, key);
            rsx! {
                details { class: "src-cmp", id: "rec-source-comparison",
                    summary {
                        "{summary} "
                        span { class: "src-cmp-mark", "aria-hidden": "true", "{glyph}" }
                        span { class: "sr-only", "{result_label}" }
                    }
                    div { class: "src-cmp-chips",
                        for (index , row) in view.rows.iter().enumerate() {
                            {
                                let words = status_words(row, lang);
                                rsx! {
                                    div { class: "src-cmp-chip",
                                        span { class: "src-cmp-provider", "{row.provider}" }
                                        if !row.context.is_empty() {
                                            span { class: "src-cmp-context", " \u{b7} {row.context}" }
                                        }
                                        if !words.is_empty() {
                                            span { class: "src-cmp-status-word", " \u{b7} {words}" }
                                        }
                                        if let Some(Some(cell)) = view.core.get(index) {
                                            span { class: "src-cmp-items",
                                                for token in cell.iter() {
                                                    ComparedTokenPaint { token: token.clone(), lang }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if !view.hints.is_empty() {
                        div { class: "src-cmp-hints",
                            for hint in view.hints.iter() {
                                {
                                    let glyph = match hint {
                                        ComparisonHint::CoreOrderOnly => "\u{2248}",
                                        ComparisonHint::CoreDiffers => "\u{2260}",
                                    };
                                    let label = i18n_ctx::tr(lang, hint.label_key()).into_owned();
                                    rsx! {
                                        span { class: "src-cmp-hint",
                                            span { "aria-hidden": "true", "{glyph} " }
                                            "{label} "
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The disclosure of the running load: the view of the answer the chain
/// currently holds, built with the catalogs of this moment. Without an
/// answer (or without `sources` in it) nothing renders.
#[component]
pub(crate) fn SourceComparison(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let detail = state.data.champs.detail.clone();
    let rec = {
        let page = detail.page.read();
        page.last_rec.clone()
    };
    let Some(rec) = rec else {
        return rsx! {};
    };
    let assets = state.data.static_data.assets();
    let db = item_db(&state).unwrap_or_default();
    let view = with_inputs(&state, &db, &assets, |inputs| {
        source_comparison(
            &RenderCtx {
                assets: inputs.assets,
                db: inputs.db,
                lang: inputs.lang,
                mode: inputs.mode,
                rec_pos: inputs.rec_pos,
            },
            &rec,
        )
    });
    rsx! { SourceComparisonPaint { view, lang } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::rec_model::{ComparedToken, ComparisonHint, SourceRowView};

    fn token(text: &str, shared: bool) -> ComparedToken {
        ComparedToken {
            img: None,
            text: text.to_owned(),
            shared,
        }
    }

    fn row(provider: &str, context: &str, stale: bool, compared: bool) -> SourceRowView {
        SourceRowView {
            provider: provider.to_owned(),
            context: context.to_owned(),
            stale,
            compared,
        }
    }

    fn render(view: ComparisonView) -> String {
        let mut dom = VirtualDom::new_with_props(
            move |_| {
                rsx! { SourceComparisonPaint { view: view.clone(), lang: Lang::En } }
            },
            (),
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn a_compared_view_marks_shared_and_differing_tokens() {
        let view = ComparisonView {
            status: ComparisonStatus::Compared,
            rows: vec![
                row("op.gg", "EUW \u{b7} emerald \u{b7} 16.19", false, true),
                row(
                    "lolalytics",
                    "GLOBAL \u{b7} emerald \u{b7} 16.19",
                    false,
                    true,
                ),
            ],
            core: vec![
                Some(vec![
                    token("Spear of Shojin", true),
                    token("Sterak's Gage", false),
                ]),
                Some(vec![
                    token("Spear of Shojin", true),
                    token("Black Cleaver", false),
                ]),
            ],
            agree: false,
            order_only: false,
            hints: vec![ComparisonHint::CoreDiffers],
        };
        let html = render(view);
        assert!(
            html.contains("<details"),
            "compared sources disclose: {html}"
        );
        assert!(
            html.contains("Build sources compared"),
            "the disclosure carries the catalog title: {html}"
        );
        assert!(
            !html.contains("op.gg \u{b7} lolalytics"),
            "the summary is the title, not joined provider names: {html}"
        );
        assert!(html.contains("op.gg"), "both providers named: {html}");
        assert!(html.contains("EUW"), "the row's own region label: {html}");
        assert!(html.contains("GLOBAL"), "the global label stays: {html}");
        assert!(
            html.contains("src-cmp-chip"),
            "one chip per provider: {html}"
        );
        assert!(
            html.contains("is-shared"),
            "the shared token is marked: {html}"
        );
        assert!(
            html.contains("is-differing"),
            "the differing token is marked: {html}"
        );
        assert!(
            html.contains("\u{2260}"),
            "a glyph beside the color: {html}"
        );
        assert!(
            html.contains("Spear of Shojin"),
            "the token text alternative: {html}"
        );
        let summary = html.split_once("</summary>").unwrap().0;
        assert!(summary.contains("Core items differ"), "{html}");
        assert_eq!(html.matches("In all compared builds").count(), 2);
        assert_eq!(html.matches("Not in every compared build").count(), 2);
    }

    #[test]
    fn identical_cores_have_a_spoken_verdict_even_without_a_hint() {
        let html = render(ComparisonView {
            status: ComparisonStatus::Compared,
            rows: vec![
                row("op.gg", "EUW", false, true),
                row("lolalytics", "GLOBAL", false, true),
            ],
            core: vec![Some(vec![token("Boots", true), token("Cloak", true)]); 2],
            agree: true,
            ..Default::default()
        });
        let summary = html.split_once("</summary>").unwrap().0;
        assert!(
            summary.contains("Same core items in the same order"),
            "{html}"
        );
        assert_eq!(html.matches("In all compared builds").count(), 4);
    }

    #[test]
    fn a_single_source_is_a_status_line_without_a_disclosure() {
        let view = ComparisonView {
            status: ComparisonStatus::Single,
            rows: vec![row("op.gg", "EUW \u{b7} emerald", true, false)],
            core: Vec::new(),
            agree: false,
            order_only: false,
            hints: Vec::new(),
        };
        let html = render(view);
        assert!(
            !html.contains("<details"),
            "one source claims nothing: {html}"
        );
        assert!(html.contains("op.gg"), "the one source is named: {html}");
        assert!(
            html.contains("Offline Cache"),
            "the stale word of the meta line: {html}"
        );
    }

    #[test]
    fn without_sources_nothing_renders() {
        let html = render(ComparisonView::default());
        assert!(
            !html.contains("src-cmp"),
            "an old answer shows no comparison: {html}"
        );
    }
}
