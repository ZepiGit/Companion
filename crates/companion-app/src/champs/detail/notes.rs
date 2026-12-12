//! The champion notebook editor of the champs detail page: the user's own
//! build, strategy and matchup texts for the champion in view.
//!
//! This component owns only the draft state; persistence is the host's job.
//! Every mutation leaves as a [`NotesEdit`] through `on_apply`, bound to the
//! champion (and enemy) the draft was started for — a save can never land
//! under a different champion than the one whose fields are on screen. The
//! host re-reads the current stored document, applies the edit through
//! `companion_core::notes` and writes it via the store queue; a failed
//! write comes back as `save_error` and the draft stays on screen,
//! correctable, next to the untouched stored note.
//!
//! Drafts are held in the window: switching the viewed champion stashes the
//! general draft under its champion and an open matchup draft under its
//! `(champion, enemy)`, restoring both on return, and cancelling is the
//! explicit discard. Nothing is written per keystroke.
//!
//! All texts render as RSX text only (line breaks preserved, long tokens
//! wrapped): no HTML or Markdown execution of note content. The editor is
//! present even when recommendations are offline or errored — it depends on
//! the stored note, never on a provider answer.

use std::collections::BTreeMap;

use companion_core::i18n::Lang;
use companion_core::notes::{
    ChampionId, ChampionNote, NoteError, MAX_FIELD_CHARS, MAX_MATCHUPS_PER_CHAMPION,
};
use dioxus::prelude::*;

use crate::i18n_ctx;

/// One notebook mutation, fully keyed: the host applies it to the freshly
/// read stored document, so concurrent state is merged, never overwritten
/// blind. `None` text removes the field (whitespace-only arrives as `None`).
#[derive(Debug, Clone, PartialEq)]
pub enum NotesEdit {
    General {
        champion_id: ChampionId,
        build: Option<String>,
        strategy: Option<String>,
    },
    Matchup {
        champion_id: ChampionId,
        enemy_id: ChampionId,
        text: Option<String>,
    },
    RemoveChampion {
        champion_id: ChampionId,
    },
}

/// The matchup form that is open: a new matchup (enemy still to pick) or the
/// edit of the stored matchup against one enemy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchupForm {
    New,
    Edit(ChampionId),
}

/// An open matchup form kept per `(champion, enemy)`: switching the viewed
/// champion stashes the form with its enemy and text, and returning to the
/// champion restores it — an unfinished matchup draft is never silently
/// lost. `enemy` is `None` for a new matchup whose enemy is not picked yet.
#[derive(Debug, Clone, PartialEq)]
struct MatchupDraft {
    form: MatchupForm,
    enemy: Option<ChampionId>,
    text: String,
}

/// The stash key of an open matchup form: its champion and its enemy (the
/// edit form's enemy, or the picked one of a new matchup).
fn matchup_stash_key(
    champion: ChampionId,
    form: MatchupForm,
    enemy: Option<ChampionId>,
) -> (ChampionId, Option<ChampionId>) {
    (
        champion,
        enemy.or(match form {
            MatchupForm::Edit(enemy_id) => Some(enemy_id),
            MatchupForm::New => None,
        }),
    )
}

/// Which note a delete confirmation is armed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeleteTarget {
    Champion,
    Matchup(ChampionId),
}

fn blank_to_none(text: &str) -> Option<String> {
    if text.chars().all(char::is_whitespace) {
        None
    } else {
        Some(text.to_owned())
    }
}

fn char_count(text: &str) -> usize {
    text.chars().count()
}

/// The enemy display name from the catalog pairs, falling back to `#<id>`.
fn enemy_label(enemies: &[(ChampionId, String)], enemy_id: ChampionId) -> String {
    enemies
        .iter()
        .find(|(id, _)| *id == enemy_id)
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| format!("#{enemy_id}"))
}

/// The notebook section under the champion head.
///
/// * `champion_id` — the viewed champion the drafts are bound to.
/// * `stored` — the stored note of that champion (`None` = none yet).
/// * `malformed` — the stored value failed validation: show the warning and
///   offer no form at all, so a foreign value is never overwritten blind.
/// * `enemies` — the champion catalog as `(id, name)` pairs for the enemy
///   picker and the matchup headings, ascending by id.
/// * `save_error` — the last rejected write; the draft stays editable.
/// * `save_pending` — the host's write for this champion is in flight: the
///   form closes only when it falls, and only without an error.
/// * `on_apply` — fires one keyed [`NotesEdit`] per confirmed mutation.
#[component]
pub fn ChampionNotesEditor(
    champion_id: ChampionId,
    stored: Option<ChampionNote>,
    malformed: bool,
    enemies: Vec<(ChampionId, String)>,
    lang: Lang,
    save_error: Option<NoteError>,
    save_pending: bool,
    on_apply: Callback<NotesEdit>,
) -> Element {
    let tr = |key: &str| i18n_ctx::tr(lang, key).into_owned();

    // Drafts start from the stored note. `draft_owner` records which champion
    // the on-screen drafts belong to; the save handlers refuse to fire for
    // any other champion, so a late click can never write the wrong key.
    let mut draft_owner = use_signal(|| champion_id);
    let mut draft_build = use_signal(String::new);
    let mut draft_strategy = use_signal(String::new);
    // General drafts kept per champion while the wizard looks elsewhere.
    let mut stash = use_signal(BTreeMap::<ChampionId, (String, String)>::new);
    let mut editing_general = use_signal(|| false);
    let mut matchup_form = use_signal(|| None::<MatchupForm>);
    let mut draft_enemy = use_signal(|| None::<ChampionId>);
    let mut draft_matchup = use_signal(String::new);
    let mut confirm_delete = use_signal(|| None::<DeleteTarget>);
    // Matchup drafts kept per (champion, enemy) with their open form state,
    // beside the general stash: a champion switch never loses one.
    let mut matchup_stash =
        use_signal(BTreeMap::<(ChampionId, Option<ChampionId>), MatchupDraft>::new);

    // (The stash key of the open matchup form is `matchup_stash_key` below.)

    // Champion switch: stash this champion's drafts and close every form.
    // The general draft loads from the stash at the next opening; an open
    // matchup form is restored at once on return, enemy and text included.
    // `use_reactive!`, not a memo over the prop: a memo recomputes only
    // when a signal it read is written, and props are plain values — it
    // would keep the first champion forever.
    {
        use_effect(use_reactive!(|champion_id| {
            let current = champion_id;
            if draft_owner() == current {
                return;
            }
            let previous = draft_owner();
            if *editing_general.peek() {
                stash.write().insert(
                    previous,
                    (draft_build.peek().clone(), draft_strategy.peek().clone()),
                );
            }
            if let Some(form) = *matchup_form.peek() {
                let draft = MatchupDraft {
                    form,
                    enemy: *draft_enemy.peek(),
                    text: draft_matchup.peek().clone(),
                };
                let key = matchup_stash_key(previous, form, draft.enemy);
                matchup_stash.write().insert(key, draft);
            }
            draft_owner.set(current);
            draft_build.set(String::new());
            draft_strategy.set(String::new());
            editing_general.set(false);
            matchup_form.set(None);
            draft_enemy.set(None);
            draft_matchup.set(String::new());
            confirm_delete.set(None);
            let restored = {
                let mut drafts = matchup_stash.write();
                let key = drafts.keys().find(|(owner, _)| *owner == current).copied();
                key.and_then(|key| drafts.remove(&key))
            };
            if let Some(draft) = restored {
                matchup_form.set(Some(draft.form));
                draft_enemy.set(draft.enemy);
                draft_matchup.set(draft.text);
            }
        }));
    }
    // A completed save closes the form: the host's `save_pending` fell
    // without an error, so the write is confirmed. A rejected one leaves
    // the form open with the draft intact for correction. Reactive like
    // the switch above: both props arrive as plain values.
    {
        let mut was_pending = use_signal(|| false);
        let mut pending_owner = use_signal(|| None::<ChampionId>);
        use_effect(use_reactive!(|save_pending, save_error| {
            if save_pending {
                was_pending.set(true);
                pending_owner.set(Some(draft_owner()));
                return;
            }
            if !was_pending() {
                return;
            }
            was_pending.set(false);
            // A save that settled after a champion switch belongs to the
            // champion it started for: it must not close (or unstash) the
            // forms of the champion now in view.
            let owner = *pending_owner.peek();
            pending_owner.set(None);
            if owner != Some(draft_owner()) {
                return;
            }
            if save_error.is_none() {
                let owner = owner.expect("a pending save has its owner");
                stash.write().remove(&owner);
                if let Some(form) = *matchup_form.peek() {
                    matchup_stash.write().remove(&matchup_stash_key(
                        owner,
                        form,
                        *draft_enemy.peek(),
                    ));
                }
                editing_general.set(false);
                matchup_form.set(None);
                draft_enemy.set(None);
                draft_matchup.set(String::new());
                confirm_delete.set(None);
            }
        }));
    }

    let stored_note = stored.unwrap_or_default();
    let has_note = !stored_note.is_empty();
    let stored_build = stored_note.build.clone().unwrap_or_default();
    let stored_strategy = stored_note.strategy.clone().unwrap_or_default();
    let build_len = char_count(&draft_build.read());
    let strategy_len = char_count(&draft_strategy.read());
    let matchup_len = char_count(&draft_matchup.read());
    let build_over = build_len > MAX_FIELD_CHARS;
    let strategy_over = strategy_len > MAX_FIELD_CHARS;
    let matchup_over = matchup_len > MAX_FIELD_CHARS;
    let owner_matches = *draft_owner.read() == champion_id;
    let editing = *editing_general.read();
    let error_text = save_error.as_ref().map(|e| error_hint(lang, e));

    let open_general = {
        let stash_map = stash.read().clone();
        let (build, strategy) = stash_map
            .get(&champion_id)
            .cloned()
            .unwrap_or_else(|| (stored_build.clone(), stored_strategy.clone()));
        move |_: MouseEvent| {
            if *draft_owner.read() != champion_id {
                return;
            }
            draft_build.set(build.clone());
            draft_strategy.set(strategy.clone());
            editing_general.set(true);
        }
    };

    rsx! {
        section { class: "card champion-notes", id: "champion-notes",
            h3 { span { "data-i18n": "notes.title", {tr("notes.title")} } }
            if malformed {
                p { class: "notes-malformed",
                    span { "data-i18n": "notes.malformed", {tr("notes.malformed")} }
                }
            } else if editing {
                // -- general draft form -------------------------------------
                label { r#for: "note-build",
                    span { "data-i18n": "notes.build", {tr("notes.build")} }
                    " "
                    span { class: "notes-counter", "{build_len} / {MAX_FIELD_CHARS}" }
                }
                textarea {
                    id: "note-build",
                    rows: "4",
                    value: "{draft_build}",
                    oninput: move |event| draft_build.set(event.value()),
                }
                label { r#for: "note-strategy",
                    span { "data-i18n": "notes.strategy", {tr("notes.strategy")} }
                    " "
                    span { class: "notes-counter", "{strategy_len} / {MAX_FIELD_CHARS}" }
                }
                textarea {
                    id: "note-strategy",
                    rows: "4",
                    value: "{draft_strategy}",
                    oninput: move |event| draft_strategy.set(event.value()),
                }
                if build_over || strategy_over {
                    p { class: "notes-error", role: "alert",
                        span { "data-i18n": "notes.tooLong", {tr("notes.tooLong")} }
                    }
                }
                // A rejected write leaves the stored text beside the error,
                // so the draft can be corrected against what actually stands.
                if error_text.is_some() && has_note {
                    if let Some(build) = &stored_note.build {
                        div { class: "notes-field",
                            strong { span { "data-i18n": "notes.build", {tr("notes.build")} } }
                            div { class: "notes-text", style: "white-space: pre-wrap; overflow-wrap: anywhere;", "{build}" }
                        }
                    }
                    if let Some(strategy) = &stored_note.strategy {
                        div { class: "notes-field",
                            strong { span { "data-i18n": "notes.strategy", {tr("notes.strategy")} } }
                            div { class: "notes-text", style: "white-space: pre-wrap; overflow-wrap: anywhere;", "{strategy}" }
                        }
                    }
                }
                if let Some(hint) = &error_text {
                    p { class: "notes-error", role: "alert", "{hint}" }
                }
                div { class: "btn-row",
                    button {
                        id: "note-save",
                        disabled: build_over || strategy_over || !owner_matches,
                        onclick: move |_| {
                            if *draft_owner.read() != champion_id {
                                return;
                            }
                            on_apply.call(NotesEdit::General {
                                champion_id,
                                build: blank_to_none(&draft_build.read()),
                                strategy: blank_to_none(&draft_strategy.read()),
                            });
                        },
                        span { "data-i18n": "notes.save", {tr("notes.save")} }
                    }
                    button {
                        id: "note-cancel",
                        onclick: {
                            let build = stored_build.clone();
                            let strategy = stored_strategy.clone();
                            move |_| {
                                // Explicit discard: reset to the stored note
                                // and forget the stashed draft.
                                stash.write().remove(&champion_id);
                                draft_build.set(build.clone());
                                draft_strategy.set(strategy.clone());
                                editing_general.set(false);
                            }
                        },
                        span { "data-i18n": "notes.cancel", {tr("notes.cancel")} }
                    }
                }
            } else if let Some(form) = *matchup_form.read() {
                // -- matchup draft form -------------------------------------
                if form == MatchupForm::New {
                    label { r#for: "note-enemy-select",
                        span { "data-i18n": "notes.enemy", {tr("notes.enemy")} }
                    }
                    select {
                        id: "note-enemy-select",
                        onchange: move |event| {
                            draft_enemy.set(event.value().parse::<ChampionId>().ok());
                        },
                        option { value: "", disabled: true,
                            span { "data-i18n": "notes.pickEnemy", {tr("notes.pickEnemy")} }
                        }
                        for (enemy_id, name) in enemies.iter().filter(|(id, _)| {
                            *id != champion_id && !stored_note.matchups.contains_key(id)
                        }) {
                            option {
                                value: "{enemy_id}",
                                selected: Some(*enemy_id) == *draft_enemy.read(),
                                "{name}"
                            }
                        }
                    }
                } else if let MatchupForm::Edit(enemy_id) = form {
                    p { strong { "{enemy_label(&enemies, enemy_id)}" } }
                }
                label { r#for: "note-matchup-text",
                    span { "data-i18n": "notes.matchup", {tr("notes.matchup")} }
                    " "
                    span { class: "notes-counter", "{matchup_len} / {MAX_FIELD_CHARS}" }
                }
                textarea {
                    id: "note-matchup-text",
                    rows: "4",
                    value: "{draft_matchup}",
                    oninput: move |event| draft_matchup.set(event.value()),
                }
                if matchup_over {
                    p { class: "notes-error", role: "alert",
                        span { "data-i18n": "notes.tooLong", {tr("notes.tooLong")} }
                    }
                }
                // A rejected write leaves the stored matchup beside the
                // error, so the draft can be corrected against it.
                if error_text.is_some() {
                    if let MatchupForm::Edit(enemy_id) = form {
                        if let Some(text) = stored_note.matchups.get(&enemy_id) {
                            div { class: "notes-field notes-matchup",
                                strong { "{enemy_label(&enemies, enemy_id)}" }
                                div { class: "notes-text", style: "white-space: pre-wrap; overflow-wrap: anywhere;", "{text}" }
                            }
                        }
                    }
                }
                if let Some(hint) = &error_text {
                    p { class: "notes-error", role: "alert", "{hint}" }
                }
                div { class: "btn-row",
                    button {
                        id: "note-matchup-save",
                        disabled: matchup_over || draft_enemy.read().is_none() || !owner_matches,
                        onclick: move |_| {
                            if *draft_owner.read() != champion_id {
                                return;
                            }
                            let Some(enemy_id) = *draft_enemy.read() else {
                                return;
                            };
                            on_apply.call(NotesEdit::Matchup {
                                champion_id,
                                enemy_id,
                                text: blank_to_none(&draft_matchup.read()),
                            });
                        },
                        span { "data-i18n": "notes.save", {tr("notes.save")} }
                    }
                    button {
                        id: "note-matchup-cancel",
                        onclick: move |_| {
                            // Explicit discard: forget the stashed draft too.
                            if let Some(form) = *matchup_form.peek() {
                                matchup_stash.write().remove(&matchup_stash_key(
                                    champion_id,
                                    form,
                                    *draft_enemy.peek(),
                                ));
                            }
                            matchup_form.set(None);
                            draft_enemy.set(None);
                            draft_matchup.set(String::new());
                        },
                        span { "data-i18n": "notes.cancel", {tr("notes.cancel")} }
                    }
                }
            } else {
                // -- stored view --------------------------------------------
                if has_note {
                    if let Some(build) = &stored_note.build {
                        div { class: "notes-field",
                            strong { span { "data-i18n": "notes.build", {tr("notes.build")} } }
                            div { class: "notes-text", style: "white-space: pre-wrap; overflow-wrap: anywhere;", "{build}" }
                        }
                    }
                    if let Some(strategy) = &stored_note.strategy {
                        div { class: "notes-field",
                            strong { span { "data-i18n": "notes.strategy", {tr("notes.strategy")} } }
                            div { class: "notes-text", style: "white-space: pre-wrap; overflow-wrap: anywhere;", "{strategy}" }
                        }
                    }
                    for (enemy_id, text) in &stored_note.matchups {
                        div { class: "notes-field notes-matchup",
                            strong { "{enemy_label(&enemies, *enemy_id)}" }
                            div { class: "notes-text", style: "white-space: pre-wrap; overflow-wrap: anywhere;", "{text}" }
                            div { class: "btn-row",
                                button {
                                    onclick: {
                                        let enemy_id = *enemy_id;
                                        let text = text.clone();
                                        move |_| {
                                            if *draft_owner.read() != champion_id {
                                                return;
                                            }
                                            // A stashed draft for this enemy
                                            // stands in for the stored text.
                                            let draft = matchup_stash
                                                .write()
                                                .remove(&(champion_id, Some(enemy_id)));
                                            draft_matchup
                                                .set(draft.map_or_else(|| text.clone(), |d| d.text));
                                            draft_enemy.set(Some(enemy_id));
                                            matchup_form.set(Some(MatchupForm::Edit(enemy_id)));
                                        }
                                    },
                                    span { "data-i18n": "notes.edit", {tr("notes.edit")} }
                                }
                                if *confirm_delete.read() == Some(DeleteTarget::Matchup(*enemy_id)) {
                                    span { "data-i18n": "notes.confirmDelete", {tr("notes.confirmDelete")} }
                                    button {
                                        onclick: {
                                            let enemy_id = *enemy_id;
                                            move |_| {
                                                if *draft_owner.read() == champion_id {
                                                    matchup_stash
                                                        .write()
                                                        .remove(&(champion_id, Some(enemy_id)));
                                                    on_apply.call(NotesEdit::Matchup {
                                                        champion_id,
                                                        enemy_id,
                                                        text: None,
                                                    });
                                                }
                                                confirm_delete.set(None);
                                            }
                                        },
                                        span { "data-i18n": "notes.delete", {tr("notes.delete")} }
                                    }
                                } else {
                                    button {
                                        onclick: {
                                            let enemy_id = *enemy_id;
                                            move |_| confirm_delete.set(Some(DeleteTarget::Matchup(enemy_id)))
                                        },
                                        span { "data-i18n": "notes.delete", {tr("notes.delete")} }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    p { class: "notes-empty",
                        span { "data-i18n": "notes.empty", {tr("notes.empty")} }
                    }
                }
                div { class: "btn-row",
                    if has_note {
                        button {
                            id: "note-edit",
                            onclick: open_general,
                            span { "data-i18n": "notes.edit", {tr("notes.edit")} }
                        }
                    } else {
                        button {
                            id: "note-new",
                            onclick: open_general,
                            span { "data-i18n": "notes.new", {tr("notes.new")} }
                        }
                    }
                    button {
                        id: "note-matchup-new",
                        disabled: stored_note.matchups.len() >= MAX_MATCHUPS_PER_CHAMPION,
                        onclick: move |_| {
                            if *draft_owner.read() != champion_id {
                                return;
                            }
                            // A stashed new-matchup draft (enemy maybe
                            // picked already) stands in for a blank form.
                            let draft = matchup_stash.write().remove(&(champion_id, None));
                            match draft {
                                Some(draft) => {
                                    draft_enemy.set(draft.enemy);
                                    draft_matchup.set(draft.text);
                                }
                                None => {
                                    draft_enemy.set(None);
                                    draft_matchup.set(String::new());
                                }
                            }
                            matchup_form.set(Some(MatchupForm::New));
                        },
                        span { "data-i18n": "notes.addMatchup", {tr("notes.addMatchup")} }
                    }
                    if has_note {
                        if *confirm_delete.read() == Some(DeleteTarget::Champion) {
                            span { "data-i18n": "notes.confirmDelete", {tr("notes.confirmDelete")} }
                            button {
                                id: "note-delete-confirm",
                                onclick: move |_| {
                                    if *draft_owner.read() == champion_id {
                                        stash.write().remove(&champion_id);
                                        on_apply.call(NotesEdit::RemoveChampion { champion_id });
                                    }
                                    confirm_delete.set(None);
                                },
                                span { "data-i18n": "notes.delete", {tr("notes.delete")} }
                            }
                        } else {
                            button {
                                id: "note-delete",
                                onclick: move |_| confirm_delete.set(Some(DeleteTarget::Champion)),
                                span { "data-i18n": "notes.delete", {tr("notes.delete")} }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The localised explanation of a rejected write, by stable error code.
/// Never interpolates note text.
fn error_hint(lang: Lang, error: &NoteError) -> String {
    let key = match error.code() {
        "field_too_long" => "notes.tooLong",
        "too_many_matchups" => "notes.tooManyMatchups",
        "document_too_large" => "notes.tooLarge",
        _ => "notes.saveFailed",
    };
    i18n_ctx::tr(lang, key).into_owned()
}
