//! The read-only notebook summary inside the draft board: the own champion's
//! general texts plus exactly the matchup sections of the currently visible
//! enemies, as the accepted draft state (`NoteContext`) matched them in
//! `companion_core::notes`.
//!
//! Rendering rules: nothing at all when no note matches (no placeholder);
//! the general texts also show with no visible enemy; a matchup section
//! appears only for an enemy id the host resolved from the accepted draft
//! state — hidden or unpicked slots never invent one. Each text shows a
//! one-line summary with the full text behind a native `<details>`, so
//! reading it needs no script and never moves focus. Editing happens in the
//! Champions tab: the button fires `on_edit` and the host navigates.

use companion_core::i18n::Lang;
use companion_core::notes::{ChampionId, VisibleNotes};
use dioxus::prelude::*;

use crate::i18n_ctx;

/// One-line summary of a note text: its first non-empty line, truncated.
fn summary_line(text: &str) -> String {
    const MAX_SUMMARY_CHARS: usize = 90;
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    if line.chars().count() > MAX_SUMMARY_CHARS {
        let cut: String = line.chars().take(MAX_SUMMARY_CHARS).collect();
        format!("{cut}…")
    } else {
        line.to_owned()
    }
}

/// The enemy heading for a matchup section: the catalog name when the host
/// resolved one, else `#<id>`.
fn enemy_heading(labels: &[(ChampionId, String)], enemy_id: ChampionId) -> String {
    labels
        .iter()
        .find(|(id, _)| *id == enemy_id)
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| format!("#{enemy_id}"))
}

/// One note text as compact summary + expandable full text. The full text is
/// RSX text only, line breaks preserved, long tokens wrapped.
#[component]
fn NoteText(heading: String, text: String) -> Element {
    let summary = summary_line(&text);
    rsx! {
        div { class: "notes-summary-field",
            strong { "{heading}" }
            details { class: "notes-summary-details",
                summary { class: "notes-summary-line", "{summary}" }
                div { class: "notes-text", style: "white-space: pre-wrap; overflow-wrap: anywhere;", "{text}" }
            }
        }
    }
}

/// The notebook summary of the current draft context. Renders nothing when
/// `visible` is empty.
///
/// * `enemy_labels` — `(id, name)` pairs the host resolved for the visible
///   enemies (catalog names), in any order.
/// * `on_edit` — jumps to the notebook editor (host-owned navigation).
#[component]
pub fn NoteSummary(
    visible: VisibleNotes,
    enemy_labels: Vec<(ChampionId, String)>,
    lang: Lang,
    on_edit: Callback<()>,
) -> Element {
    let build_heading = i18n_ctx::tr(lang, "notes.build").into_owned();
    let strategy_heading = i18n_ctx::tr(lang, "notes.strategy").into_owned();
    rsx! {
        if !visible.is_empty() {
        section { class: "card draft-notes", id: "draft-notes",
            div { class: "live-card-title-row",
                h3 { span { "data-i18n": "notes.summaryTitle", {i18n_ctx::tr(lang, "notes.summaryTitle").as_ref()} } }
                button {
                    id: "draft-notes-edit",
                    onclick: move |_| on_edit.call(()),
                    span { "data-i18n": "notes.edit", {i18n_ctx::tr(lang, "notes.edit").as_ref()} }
                }
            }
            if let Some(build) = &visible.build {
                NoteText { heading: build_heading, text: build.clone() }
            }
            if let Some(strategy) = &visible.strategy {
                NoteText { heading: strategy_heading, text: strategy.clone() }
            }
            for matchup in &visible.matchups {
                NoteText {
                    heading: enemy_heading(&enemy_labels, matchup.enemy_id),
                    text: matchup.text.clone(),
                }
            }
        }
        }
    }
}
