//! The summoner search of the profile tab: the bar with its input, the note
//! line and the recently seen accounts (`renderProfileSearchRow`,
//! ui/profile-view.js:1456-1503, :1608-1642). The chain itself —
//! `search_summoner`, then the foreign profile — is `state::submit_search`;
//! this component turns its outcome into the inline note.

use companion_core::i18n::Lang;
use companion_core::profile_overview::js_trim;
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::profile::accounts::RecentAccounts;
use crate::profile::spawn_search;
use crate::profile::state::SearchOutcome;
use crate::state::AppState;
use crate::state_card::StateCard;

/// The inline note below the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Note {
    Hidden,
    Loading,
    NotFound,
    /// The raw backend text of a failed request.
    Failed(String),
}

/// The raw backend error stays available, but not as the main message, which
/// may mix languages: a closed disclosure with the exact original text.
#[component]
pub(crate) fn ProviderDiagnostic(error: String, lang: Lang) -> Element {
    rsx! {
        details { class: "data-provenance",
            summary { {i18n_ctx::tr(lang, "state.diagnostics").as_ref()} }
            pre { class: "provider-diagnostic", "{error}" }
        }
    }
}

/// The content of the note line: loading, a miss, or the failed request as a
/// state card with the raw backend text in a closed disclosure.
#[component]
pub(crate) fn SearchNote(note: Note, lang: Lang) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    match note {
        Note::Hidden => rsx! {},
        Note::Loading => rsx! { {t("profile.search.loading")} },
        Note::NotFound => rsx! { {t("profile.search.notFound")} },
        Note::Failed(error) => rsx! {
            StateCard { kind: "error".to_owned(), title_key: "profile.search.notAvailable".to_owned(), lang }
            ProviderDiagnostic { error, lang }
        },
    }
}

/// Puts the cursor into the search input.
const FOCUS_INPUT_SCRIPT: &str = "document.querySelector('.profile-search-input')?.focus();";

/// `#profile-search-row`. Hidden while `open` is false; Escape asks the
/// parent to close it (the parent returns the focus to the name line).
#[component]
pub(crate) fn SearchRow(open: bool, lang: Lang, on_escape: Option<EventHandler<()>>) -> Element {
    let state = use_context::<AppState>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let mut query = use_signal(String::new);
    let mut note = use_signal(|| Note::Hidden);

    // Opening the bar puts the cursor into the input.
    use_effect(use_reactive!(|open| {
        if open {
            spawn(async move {
                let _ = dioxus::document::eval(FOCUS_INPUT_SCRIPT).await;
            });
        }
    }));

    let submit = {
        let state = state.clone();
        move || {
            let text = query.peek().clone();
            if state.profile.state.peek().search_busy {
                return;
            }
            if js_trim(&text).is_empty() {
                spawn(async move {
                    let _ = dioxus::document::eval(
                        "document.querySelector('.profile-search-input')?.focus();",
                    )
                    .await;
                });
                return;
            }
            note.set(Note::Loading);
            spawn_search(&state, text, move |outcome| {
                // The row may be gone by now (an opened profile replaces it).
                let Ok(mut note) = note.try_write() else {
                    return;
                };
                match outcome {
                    SearchOutcome::NotFound => *note = Note::NotFound,
                    SearchOutcome::Failed(error) => *note = Note::Failed(error),
                    // An opened profile replaces the body; a superseded or
                    // ignored search leaves the note as it is.
                    SearchOutcome::Opened
                    | SearchOutcome::Superseded
                    | SearchOutcome::Ignored
                    | SearchOutcome::EmptyQuery => {}
                }
            });
        }
    };
    let mut submit_click = submit.clone();
    let mut submit_key = submit;

    rsx! {
        div { id: "profile-search-row", class: "profile-search", hidden: !open,
            div { class: "profile-search-bar",
                input {
                    class: "profile-search-input",
                    "type": "text",
                    placeholder: t("profile.search.placeholder"),
                    aria_label: t("profile.search.placeholder"),
                    autocomplete: "off",
                    spellcheck: false,
                    value: "{query}",
                    oninput: move |event| query.set(event.value()),
                    onkeydown: move |event| {
                        if event.is_auto_repeating() {
                            return;
                        }
                        match event.key() {
                            dioxus::html::Key::Escape => {
                                // Close only the search bar, without passing Escape on to
                                // parent handlers; the profile tab stays visible.
                                event.stop_propagation();
                                if let Some(on_escape) = on_escape {
                                    on_escape.call(());
                                }
                            }
                            dioxus::html::Key::Enter => {
                                event.prevent_default();
                                submit_key();
                            }
                            _ => {}
                        }
                    },
                }
                button {
                    class: "profile-search-go",
                    "type": "button",
                    onclick: move |_| submit_click(),
                    {t("profile.search.go")}
                }
            }
            div {
                class: "profile-search-note",
                role: "status",
                aria_live: "polite",
                hidden: *note.read() == Note::Hidden,
                SearchNote { note: note.read().clone(), lang }
            }
            RecentAccounts { lang }
        }
    }
}
