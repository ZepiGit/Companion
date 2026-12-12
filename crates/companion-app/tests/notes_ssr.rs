//! SSR oracle for the champion notebook (feature 05): the editor in the
//! champs detail page and the read-only summary in the draft board.
//!
//! The summary is driven by `companion_core::notes::VisibleNotes` matched
//! from the accepted draft context, so these cases pin the spec's switching
//! behaviour at the render seam: A against X shows only X's section, the
//! general texts show with no visible enemy, a missing note renders
//! nothing, and note text is always inert text.

#[path = "common/ssr_render.rs"]
mod ssr_render;

use companion_app::champs::detail::notes::{ChampionNotesEditor, NotesEdit, SaveResult};
use companion_app::live::draft::note_summary::NoteSummary;
use companion_core::i18n::Lang;
use companion_core::notes::{ChampionNote, ChampionNotesDocument, NoteContext};
use dioxus::prelude::*;
use ssr_render::render;

fn catalog() -> Vec<(i64, String)> {
    vec![
        (86, "Garen".to_owned()),
        (103, "Ahri".to_owned()),
        (157, "Yasuo".to_owned()),
    ]
}

fn stored_note() -> ChampionNote {
    ChampionNotesDocument::empty()
        .set_build(103, Some("Ludens first\nsecond line"))
        .unwrap()
        .set_strategy(103, Some("Track the jungler"))
        .unwrap()
        .set_matchup(103, 86, Some("vs Garen: poke early"))
        .unwrap()
        .set_matchup(103, 157, Some("vs Yasuo: respect knock-up"))
        .unwrap()
        .get(103)
        .unwrap()
}

fn editor_html(stored: Option<ChampionNote>, malformed: bool) -> String {
    let enemies = catalog();
    render(move || {
        rsx! {
            ChampionNotesEditor {
                champion_id: 103,
                stored: stored.clone(),
                malformed,
                enemies: enemies.clone(),
                lang: Lang::En,
                on_apply: Callback::new(|_: NotesEdit| -> SaveResult {
                    panic!("rendering the notebook must not submit an edit")
                }),
            }
        }
    })
}

fn summary_html(own: i64, enemies: &[i64]) -> String {
    let document = ChampionNotesDocument::empty()
        .set_build(103, Some("Ludens first"))
        .unwrap()
        .set_matchup(103, 86, Some("vs Garen: poke early"))
        .unwrap()
        .set_matchup(103, 157, Some("vs Yasuo: respect knock-up"))
        .unwrap();
    let context = NoteContext::new(own, enemies.iter().copied()).unwrap();
    let visible = document.visible_for(&context);
    let enemy_labels = catalog();
    render(move || {
        rsx! {
            NoteSummary {
                visible: visible.clone(),
                enemy_labels: enemy_labels.clone(),
                lang: Lang::En,
                on_edit: Callback::new(|_: ()| {}),
            }
        }
    })
}

#[test]
fn the_editor_shows_the_stored_note_with_its_matchup_headings() {
    let html = editor_html(Some(stored_note()), false);
    assert!(html.contains("champion-notes"), "{html}");
    assert!(html.contains("Ludens first"), "{html}");
    assert!(html.contains("second line"), "{html}");
    assert!(html.contains("Track the jungler"), "{html}");
    assert!(html.contains("Garen"), "{html}");
    assert!(html.contains("vs Garen: poke early"), "{html}");
    assert!(html.contains("Yasuo"), "{html}");
    assert!(html.contains("vs Yasuo: respect knock-up"), "{html}");
}

#[test]
fn the_editor_offers_a_new_note_when_none_is_stored() {
    let html = editor_html(None, false);
    assert!(html.contains("champion-notes"), "{html}");
    assert!(html.contains("note-new"), "{html}");
}

#[test]
fn a_malformed_stored_value_offers_no_form() {
    let html = editor_html(None, true);
    assert!(html.contains("notes-malformed"), "{html}");
    assert!(!html.contains("<textarea"), "{html}");
}

#[test]
fn note_text_renders_as_inert_text_not_markup() {
    let note = ChampionNotesDocument::empty()
        .set_build(103, Some("<script>alert(1)</script>"))
        .unwrap()
        .get(103)
        .unwrap();
    let html = editor_html(Some(note), false);
    assert!(html.contains("&#60;script&#62;"), "{html}");
    assert!(!html.contains("<script>alert"), "{html}");
}

#[test]
fn the_summary_shows_general_text_and_only_the_matching_enemy_section() {
    let against_garen = summary_html(103, &[86]);
    assert!(against_garen.contains("draft-notes"), "{against_garen}");
    assert!(against_garen.contains("Ludens first"), "{against_garen}");
    assert!(against_garen.contains("Garen"), "{against_garen}");
    assert!(
        against_garen.contains("vs Garen: poke early"),
        "{against_garen}"
    );
    assert!(!against_garen.contains("vs Yasuo"), "{against_garen}");

    let against_yasuo = summary_html(103, &[157]);
    assert!(
        against_yasuo.contains("vs Yasuo: respect knock-up"),
        "{against_yasuo}"
    );
    assert!(!against_yasuo.contains("vs Garen"), "{against_yasuo}");
}

#[test]
fn the_summary_shows_general_text_without_a_visible_enemy() {
    let html = summary_html(103, &[]);
    assert!(html.contains("Ludens first"), "{html}");
    assert!(!html.contains("vs Garen"), "{html}");
}

#[test]
fn the_summary_renders_nothing_for_another_champion() {
    let html = summary_html(222, &[86]);
    assert!(!html.contains("draft-notes"), "{html}");
    assert!(!html.contains("Ludens"), "{html}");
}
