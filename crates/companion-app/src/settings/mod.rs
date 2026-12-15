//! The settings tab: the search bar, the sub-tab bar and the three section
//! panels of `#tab-settings` in ui/index.html: Overlay, Appearance and App.
//! Decisions (the sub-tab to show, the card filter, the status texts) come
//! from `companion_core::settings_model`; the components render them and run
//! the commands.

pub mod app;
pub mod appearance;
pub mod backup;
pub mod game_config;
pub(crate) mod hook;
pub mod log;
pub mod overlay;
pub mod search;

use std::borrow::Cow;

use dioxus::prelude::*;

use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::profile_overview::js_trim;
use companion_core::sequence::LoadSequence;
use companion_core::settings_model::{
    extra_text, filter_cards, resolve_saved_subtab, search_status_text, subtab_key_target,
    BackupStatus, ConfigStatus, SettingsSubtab,
};

use crate::i18n_ctx;
use crate::state::AppState;

use self::search::SearchBar;

/// The sub-tab keys of earlier versions, read once to migrate a saved choice.
const LEGACY_SUBTAB_V2: &str = "settingsSubtab_v2";
const LEGACY_SUBTAB_V1: &str = "settingsSubtab_v1";

pub(crate) fn saved_subtab(store: &companion_core::prefs::PrefStore) -> SettingsSubtab {
    resolve_saved_subtab(
        store.get(PrefKeys::SETTINGS_SUBTAB_V3),
        store.get(LEGACY_SUBTAB_V2),
        store.get(LEGACY_SUBTAB_V1),
    )
}

/// A settings text: the supplemental table first (the desktop switches have
/// no dictionary key), then the shared dictionary.
pub fn text(lang: Lang, key: &'static str) -> Cow<'static, str> {
    extra_text(key, lang).unwrap_or_else(|| i18n_ctx::tr(lang, key))
}

/// The transient state of the settings surface that its cards and the search
/// read together: the query, the game-config status and busy flag, the backup
/// status and the layout-reset notice. One context, provided by [`SettingsTab`].
#[derive(Clone, Copy)]
pub struct SettingsSignals {
    pub query: Signal<String>,
    pub config_status: Signal<ConfigStatus>,
    pub config_busy: Signal<bool>,
    pub backup_status: Signal<Option<BackupStatus>>,
    /// The counter of the backup card: export and import share the status
    /// line, so only the newest of them writes it.
    pub backup_seq: Signal<LoadSequence>,
    pub layout_reset_done: Signal<bool>,
}

impl SettingsSignals {
    /// Fresh signals; the tab provides them as its context.
    pub fn new() -> Self {
        Self {
            query: Signal::new(String::new()),
            config_status: Signal::new(ConfigStatus::default()),
            config_busy: Signal::new(false),
            backup_status: Signal::new(None),
            backup_seq: Signal::new(LoadSequence::default()),
            layout_reset_done: Signal::new(false),
        }
    }
}

impl Default for SettingsSignals {
    fn default() -> Self {
        Self::new()
    }
}

/// What the cards of the two built sections say right now, for the search:
/// the language plus the dynamic texts (statuses, log) that are part of a
/// card's text content.
pub struct CardCtx {
    pub lang: Lang,
    pub config_status: String,
    pub backup_status: String,
    pub layout_reset_notice: String,
    pub log: String,
}

impl CardCtx {
    /// A context without any status or log line, the state after boot.
    /// Test scaffolding: production builds its context from the signals.
    #[cfg(any(test, feature = "test-support"))]
    pub fn quiet(lang: Lang) -> Self {
        Self {
            lang,
            config_status: String::new(),
            backup_status: String::new(),
            layout_reset_notice: String::new(),
            log: String::new(),
        }
    }
}

/// Whether the start-with-Windows switch can act in this build: the web build
/// has no desktop to register with.
pub(crate) const AUTOSTART_AVAILABLE: bool = cfg!(not(target_arch = "wasm32"));

/// The searchable text of one card: its pieces in DOM order, joined by single
/// spaces (the markup between them is whitespace in the old UI).
pub(crate) fn join_card_text(pieces: &[&str]) -> String {
    pieces
        .iter()
        .filter(|piece| !piece.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The JS string literal of `value`, quoted for interpolation into a script
/// the settings surfaces evaluate.
pub(crate) fn js_string_literal(value: &str) -> String {
    serde_json::to_string(value).expect("a string serializes")
}

/// `confirm()` of the page; a failed bridge counts as "no".
pub(crate) async fn browser_confirm(message: &str) -> bool {
    let script = format!("return window.confirm({});", js_string_literal(message));
    matches!(
        dioxus::document::eval(&script).await,
        Ok(serde_json::Value::Bool(true))
    )
}

/// `alert()` of the page.
pub(crate) async fn browser_alert(message: &str) {
    let script = format!("window.alert({}); return null;", js_string_literal(message));
    let _ = dioxus::document::eval(&script).await;
}

/// Moves the DOM focus to an element id, like the `.focus()` calls of the old
/// handlers.
pub(crate) fn focus_element(id: &str) {
    let script = format!(
        "document.getElementById({})?.focus();",
        js_string_literal(id)
    );
    let _ = dioxus::document::eval(&script);
}

/// Puts the DOM state of a checkbox to `checked` right away. The cards decide
/// what a switch shows; the click has already toggled the box.
pub(crate) fn set_checked(id: &str, checked: bool) {
    let script = format!(
        "const box = document.getElementById({}); if (box) box.checked = {checked};",
        js_string_literal(id)
    );
    let _ = dioxus::document::eval(&script);
}

/// A `section.card` that the search can hide: the old UI sets `hidden` and
/// `data-search-hidden` on the cards a query rules out.
#[component]
pub(crate) fn Card(hidden: bool, children: Element) -> Element {
    rsx! {
        section {
            class: "card",
            hidden,
            "data-search-hidden": if hidden { Some("1") } else { None },
            {children}
        }
    }
}

/// The `hidden` flag of card `index` in a filter result; a card the result
/// does not list stays visible.
pub(crate) fn hidden_at(flags: &[bool], index: usize) -> bool {
    flags.get(index).copied().unwrap_or(false)
}

#[component]
pub fn SettingsTab() -> Element {
    let state = use_context::<AppState>();
    let signals = use_context_provider(SettingsSignals::new);
    use_context_provider(|| {
        app::ConfigGate(std::rc::Rc::new(
            companion_core::settings_model::BusyGate::default(),
        ))
    });
    let log = use_context::<log::DiagLog>();
    let lang = state.lang();
    let prefs = state.prefs();

    let active = saved_subtab(&prefs.read());

    // The saved choice (and the migration of an older one) is written once
    // the snapshot is in, like selectSubtab does on start. Only the boot flag
    // is a dependency: the store is peeked, since writing it inside an effect
    // that subscribes to it would loop.
    use_effect({
        let state = state.clone();
        move || {
            if !state.boot_ready() {
                return;
            }
            let prefs = state.prefs();
            let (resolved, stored) = {
                let store = prefs.peek();
                (
                    saved_subtab(&store),
                    store.get(PrefKeys::SETTINGS_SUBTAB_V3).map(str::to_owned),
                )
            };
            if stored.as_deref() != Some(resolved.as_str()) {
                state.store_set(PrefKeys::SETTINGS_SUBTAB_V3, resolved.as_str());
            }
        }
    });

    #[cfg(target_arch = "wasm32")]
    hook::use_storage_hook(&state);

    let visible = crate::data::tab_visible(&state);
    let query = signals.query.read().clone();
    // An empty query hides no card and reads no card text: the texts, and the
    // subscriptions their build takes (overlay facts, log, status lines),
    // are taken only while a search runs.
    let texts = if !visible || js_trim(&query).is_empty() {
        Vec::new()
    } else {
        let ctx = CardCtx {
            lang,
            config_status: signals.config_status.read().render(lang),
            backup_status: signals
                .backup_status
                .read()
                .as_ref()
                .map(|status| status.text.clone())
                .unwrap_or_default(),
            layout_reset_notice: if *signals.layout_reset_done.read() {
                text(lang, "customize.resetToast").into_owned()
            } else {
                String::new()
            },
            log: log.text(),
        };
        match active {
            SettingsSubtab::Overlay => overlay::card_texts(&state, &ctx.config_status),
            SettingsSubtab::Appear => appearance::card_texts(&ctx),
            SettingsSubtab::App => app::card_texts(&ctx),
        }
    };
    let outcome = filter_cards(&query, &texts);
    let status_text = search_status_text(outcome.status, lang);
    let flags_for = |tab: SettingsSubtab| {
        if tab == active {
            outcome.hidden.clone()
        } else {
            Vec::new()
        }
    };

    rsx! {
        SearchBar {
            lang,
            query: query.clone(),
            show_clear: outcome.show_clear,
            status_text,
            on_input: move |value: String| {
                let mut query = signals.query;
                query.set(value);
            },
            on_clear: move |_| {
                let mut query = signals.query;
                query.set(String::new());
                focus_element("settings-search");
            },
        }
        nav {
            class: "subtab-nav",
            id: "settings-subtabs",
            role: "tablist",
            aria_label: text(lang, "settings.subtab.ariaLabel").into_owned(),
            "data-i18n-aria": "settings.subtab.ariaLabel",
            for tab in SettingsSubtab::ALL {
                SubtabButton { key: "{tab.as_str()}", tab, active: tab == active, lang }
            }
        }
        SubtabPanel { tab: SettingsSubtab::Overlay, active: active == SettingsSubtab::Overlay,
            overlay::OverlayPanel { hidden: flags_for(SettingsSubtab::Overlay) }
        }
        SubtabPanel { tab: SettingsSubtab::Appear, active: active == SettingsSubtab::Appear,
            if visible && active == SettingsSubtab::Appear { appearance::AppearancePanel { hidden: flags_for(SettingsSubtab::Appear) } }
        }
        SubtabPanel { tab: SettingsSubtab::App, active: active == SettingsSubtab::App,
            if visible && active == SettingsSubtab::App { app::AppPanel { hidden: flags_for(SettingsSubtab::App) } }
        }
    }
}

/// One `button.subtab` with the roving tabindex: only the active tab is in
/// the tab order; Left/Right/Home/End move the selection and the focus.
#[component]
fn SubtabButton(tab: SettingsSubtab, active: bool, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let name = tab.as_str();
    let tabindex: i32 = if active { 0 } else { -1 };
    rsx! {
        button {
            class: if active { "subtab active" } else { "subtab" },
            role: "tab",
            id: "subtab-btn-{name}",
            "data-subtab": "{name}",
            aria_selected: if active { "true" } else { "false" },
            aria_controls: "subtab-{name}",
            tabindex,
            "data-i18n": "{tab.i18n_key()}",
            onclick: {
                let state = state.clone();
                move |_| state.store_set(PrefKeys::SETTINGS_SUBTAB_V3, name)
            },
            onkeydown: move |event| {
                let key = match event.key() {
                    dioxus::html::Key::ArrowLeft => "ArrowLeft",
                    dioxus::html::Key::ArrowRight => "ArrowRight",
                    dioxus::html::Key::Home => "Home",
                    dioxus::html::Key::End => "End",
                    _ => return,
                };
                let Some(target) = subtab_key_target(key, Some(tab), event.is_auto_repeating())
                else {
                    return;
                };
                event.prevent_default();
                state.store_set(PrefKeys::SETTINGS_SUBTAB_V3, target.as_str());
                focus_element(&format!("subtab-btn-{}", target.as_str()));
            },
            {text(lang, tab.i18n_key()).as_ref()}
        }
    }
}

/// One `div.subtab-panel`: the inactive panels stay out of the a11y tree
/// through `hidden`.
#[component]
fn SubtabPanel(tab: SettingsSubtab, active: bool, children: Element) -> Element {
    let name = tab.as_str();
    rsx! {
        div {
            class: if active { "subtab-panel active" } else { "subtab-panel" },
            id: "subtab-{name}",
            role: "tabpanel",
            aria_labelledby: "subtab-btn-{name}",
            hidden: !active,
            {children}
        }
    }
}
