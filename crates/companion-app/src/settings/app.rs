//! The App section (`#subtab-app`): region, language, the desktop-shell
//! switches, the game config, the settings backup, About, the diagnostic log
//! and the layout reset. Every card is a `section.card` the search can hide;
//! `card_texts` lists what each one says for that search.

use std::rc::Rc;

use dioxus::prelude::*;

use companion_core::champs_model::rec_region;
use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::settings_model::{
    about_build_label, BusyGate, ConfigStatus, LANGUAGES, REGIONS,
};
use companion_ipc::backend::Backend;

use super::backup::{self, BackupCard};
use super::game_config::{run_action, ConfigAction, ConfigSurface};
use super::log::DiagLog;
use super::{
    browser_alert, browser_confirm, hidden_at, join_card_text, text, Card, CardCtx,
    SettingsSignals, AUTOSTART_AVAILABLE,
};
use crate::state::AppState;

/// The busy gate of the game-config flow, shared by the buttons of the App
/// card and the proxies of the fullscreen card: whichever starts first holds
/// the others.
#[derive(Clone)]
pub(crate) struct ConfigGate(pub Rc<BusyGate>);

/// The shared gate: the one the settings tab provides, or the component's
/// own where none is provided (a card rendered on its own).
pub(crate) fn use_config_gate() -> Rc<BusyGate> {
    let provided = try_use_context::<ConfigGate>();
    let own = use_hook(|| ConfigGate(Rc::new(BusyGate::default())));
    provided.unwrap_or(own).0
}

/// Starts one game-config action from the click of its button. Every write
/// to `game.cfg` begins here, from a click.
pub(crate) fn start_config_action(
    state: AppState,
    signals: SettingsSignals,
    gate: Rc<BusyGate>,
    action: ConfigAction,
) {
    dioxus::core::spawn_forever(async move {
        let surface = DomSurface {
            state: state.clone(),
            status: signals.config_status,
            busy: signals.config_busy,
        };
        let backend = state.backend();
        run_action(&*backend, &surface, &gate, action).await;
    });
}

/// The version of this build; the old UI showed a fixed text.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The CI build number, when the build set one.
const BUILD_NUMBER: Option<&str> = option_env!("LOLCOMPANION_BUILD_NUMBER");

/// The anchor's `href`, byte for byte the markup of `ui/index.html:803` that
/// `tests/settings_ssr.rs` pins. The repository was renamed after that link
/// was written, and GitHub redirects the old name to the new one.
const REPOSITORY_URL: &str = "https://github.com/ZepiGit/LoLCompanion";

/// What the click opens. `open_release` only accepts URLs of the canonical
/// repository (`crates/companion-backend/src/updates.rs` `valid_release_url`,
/// which needs the trailing slash), and GitHub redirects the anchor's old
/// name, so both land on the same repository.
pub const CANONICAL_REPOSITORY_URL: &str = "https://github.com/ZepiGit/Companion/";

/// The searchable text of each card of this section, in DOM order.
pub fn card_texts(ctx: &CardCtx) -> Vec<String> {
    let t = |key| text(ctx.lang, key);
    let regions: Vec<&str> = REGIONS.iter().map(|(_, label)| *label).collect();
    let languages: Vec<&str> = LANGUAGES.iter().map(|(_, label)| *label).collect();
    let about_build = about_build_label(BUILD_NUMBER).map(|label| format!("· {label}"));
    let version = format!("v{VERSION}");
    let web_hint = if AUTOSTART_AVAILABLE {
        String::new()
    } else {
        t("settings.autoStart.webHint").into_owned()
    };

    vec![
        join_card_text(
            &[
                &[
                    t("settings.region").as_ref(),
                    t("settings.regionHint").as_ref(),
                ][..],
                &regions,
            ]
            .concat(),
        ),
        join_card_text(&[&[t("settings.language").as_ref()][..], &languages].concat()),
        join_card_text(&[
            &t("settings.startup.title"),
            &t("settings.startup.hint"),
            &t("settings.autoStart"),
            &web_hint,
            &t("settings.minimizeTray"),
        ]),
        join_card_text(&[
            &t("settings.gameConfig"),
            &t("settings.gameConfigHint"),
            &t("settings.overlay.checkConfig"),
            &t("settings.overlay.applyBorderless"),
            &t("settings.overlay.restoreConfig"),
            &ctx.config_status,
        ]),
        backup::card_text(ctx),
        join_card_text(&[
            &t("settings.about.title"),
            "LoL Companion",
            &version,
            about_build.as_deref().unwrap_or(""),
            "GitHub Repository",
        ]),
        join_card_text(&[&t("settings.log"), &t("state.diagnostics"), &ctx.log]),
        join_card_text(&[
            &t("settings.resetLayout"),
            &t("settings.resetLayout"),
            &ctx.layout_reset_notice,
        ]),
    ]
}

#[component]
pub fn AppPanel(hidden: Vec<bool>) -> Element {
    rsx! {
        RegionCard { hidden: hidden_at(&hidden, 0) }
        LanguageCard { hidden: hidden_at(&hidden, 1) }
        StartupCard { hidden: hidden_at(&hidden, 2), autostart_available: AUTOSTART_AVAILABLE }
        GameConfigCard { hidden: hidden_at(&hidden, 3) }
        BackupCard { hidden: hidden_at(&hidden, 4) }
        AboutCard { hidden: hidden_at(&hidden, 5), version: VERSION.to_owned(), build_number: BUILD_NUMBER.map(str::to_owned) }
        LogCard { hidden: hidden_at(&hidden, 6) }
        ResetLayoutCard { hidden: hidden_at(&hidden, 7) }
    }
}

#[component]
fn RegionCard(hidden: bool) -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let current = {
        let prefs = state.prefs();
        let store = prefs.read();
        rec_region(store.get(PrefKeys::REC_REGION_V1))
    };
    rsx! {
        Card { hidden,
            h2 { "data-i18n": "settings.region", {text(lang, "settings.region").as_ref()} }
            p { class: "settings-hint", "data-i18n": "settings.regionHint", {text(lang, "settings.regionHint").as_ref()} }
            select {
                id: "rec-region",
                class: "lang-select settings-control-block",
                onchange: move |event| {
                    // The region handler hands the region to the trends view
                    // and reloads the champion page.
                    state.data.champs.choose_region(&state, &event.value());
                },
                for (value, label) in REGIONS {
                    option { value, selected: value == current, "{label}" }
                }
            }
        }
    }
}

#[component]
fn LanguageCard(hidden: bool) -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    rsx! {
        Card { hidden,
            h2 { "data-i18n": "settings.language", {text(lang, "settings.language").as_ref()} }
            select {
                id: "ui-lang",
                class: "lang-select settings-control-block",
                onchange: move |event| state.store_set(PrefKeys::UI_LANG_V1, &event.value()),
                for (code, label) in LANGUAGES {
                    option { value: code, selected: Lang::from_code(code) == Some(lang), "{label}" }
                }
            }
        }
    }
}

/// What the switch stores after the click. Windows asks the registry and
/// keeps the previous value when that write fails. The web build has no
/// registry, so the click is the stored value.
fn kept_autostart(previous: Option<&str>, enabled: bool) -> &'static str {
    #[cfg(windows)]
    {
        let stored = crate::desktop::host::apply_autostart(enabled).is_ok();
        crate::desktop::stored_after_click(previous, stored, enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = previous;
        if enabled {
            "1"
        } else {
            "0"
        }
    }
}

/// The two desktop-shell switches: minimize to the tray and start with
/// Windows. Both are stored (`minimizeTray_v1`, `autoStart_v1`, default off);
/// the desktop shell reads them. The start switch is disabled where there is
/// no desktop to register with.
#[component]
pub fn StartupCard(hidden: bool, autostart_available: bool) -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let (tray_on, auto_on) = {
        let prefs = state.prefs();
        let store = prefs.read();
        (
            store.get_bool(PrefKeys::MINIMIZE_TRAY_V1).unwrap_or(false),
            store.get_bool(PrefKeys::AUTO_START_V1).unwrap_or(false),
        )
    };
    let tray_state = state.clone();
    rsx! {
        Card { hidden,
            h2 { "data-i18n": "settings.startup.title", {text(lang, "settings.startup.title").as_ref()} }
            p { class: "settings-hint", "data-i18n": "settings.startup.hint", {text(lang, "settings.startup.hint").as_ref()} }
            label { class: "switch-row settings-control-block",
                input {
                    r#type: "checkbox",
                    id: "auto-start",
                    role: "switch",
                    checked: auto_on,
                    disabled: !autostart_available,
                    onchange: move |event| {
                        let enabled = event.checked();
                        let previous = state
                            .prefs()
                            .read()
                            .get(PrefKeys::AUTO_START_V1)
                            .map(str::to_owned);
                        // The registry write is the click, not a later boot.
                        // A failed write must not leave the switch looking saved.
                        let value = kept_autostart(previous.as_deref(), enabled);
                        state.store_set(PrefKeys::AUTO_START_V1, value);
                    },
                }
                span { "data-i18n": "settings.autoStart", {text(lang, "settings.autoStart").as_ref()} }
            }
            if !autostart_available {
                p { class: "settings-hint", "data-i18n": "settings.autoStart.webHint", {text(lang, "settings.autoStart.webHint").as_ref()} }
            }
            label { class: "switch-row",
                input {
                    r#type: "checkbox",
                    id: "minimize-tray",
                    role: "switch",
                    checked: tray_on,
                    onchange: move |event| {
                        tray_state.store_set(PrefKeys::MINIMIZE_TRAY_V1, if event.checked() { "1" } else { "0" });
                    },
                }
                span { "data-i18n": "settings.minimizeTray", {text(lang, "settings.minimizeTray").as_ref()} }
            }
        }
    }
}

/// The page around the game-config flow: the status line and the busy flag
/// live in the settings signals, the dialogs are the page's own.
struct DomSurface {
    state: AppState,
    status: Signal<ConfigStatus>,
    busy: Signal<bool>,
}

impl ConfigSurface for DomSurface {
    fn lang(&self) -> Lang {
        self.state.lang()
    }

    fn show(&self, status: &ConfigStatus, busy: bool) {
        let mut slot = self.status;
        slot.set(status.clone());
        let mut flag = self.busy;
        flag.set(busy);
    }

    async fn confirm(&self, message: &str) -> bool {
        browser_confirm(message).await
    }

    async fn alert(&self, message: &str) {
        browser_alert(message).await;
    }
}

#[component]
fn GameConfigCard(hidden: bool) -> Element {
    let state = use_context::<AppState>();
    let signals = use_context::<SettingsSignals>();
    let gate = use_config_gate();
    let lang = state.lang();
    let busy = *signals.config_busy.read();
    let status = signals.config_status.read().clone();
    let color = status.color();

    // Every write to game.cfg starts here, from the click of its own button.
    let start = move |action: ConfigAction| {
        start_config_action(state.clone(), signals, gate.clone(), action);
    };
    let check = start.clone();
    let apply = start.clone();
    let restore = start;
    let aria_busy = busy.then_some("true");

    rsx! {
        Card { hidden,
            h2 { "data-i18n": "settings.gameConfig", {text(lang, "settings.gameConfig").as_ref()} }
            p { class: "settings-hint", "data-i18n": "settings.gameConfigHint", {text(lang, "settings.gameConfigHint").as_ref()} }
            div { class: "settings-actions settings-control-block",
                button {
                    r#type: "button",
                    id: "check-game-config",
                    class: "btn secondary",
                    "data-i18n": "settings.overlay.checkConfig",
                    disabled: busy,
                    aria_busy,
                    onclick: move |_| check(ConfigAction::Check),
                    {text(lang, "settings.overlay.checkConfig").as_ref()}
                }
                button {
                    r#type: "button",
                    id: "apply-borderless",
                    class: "btn primary",
                    "data-i18n": "settings.overlay.applyBorderless",
                    disabled: busy,
                    aria_busy,
                    onclick: move |_| apply(ConfigAction::Apply),
                    {text(lang, "settings.overlay.applyBorderless").as_ref()}
                }
                button {
                    r#type: "button",
                    id: "restore-config",
                    class: "btn secondary",
                    "data-i18n": "settings.overlay.restoreConfig",
                    disabled: busy,
                    aria_busy,
                    onclick: move |_| restore(ConfigAction::Restore),
                    {text(lang, "settings.overlay.restoreConfig").as_ref()}
                }
                span {
                    id: "config-status",
                    class: "status-text",
                    role: "status",
                    aria_live: "polite",
                    aria_busy,
                    style: if color.is_empty() { None } else { Some(format!("color: {color}")) },
                    {status.render(lang)}
                }
            }
        }
    }
}

/// About: the version of this build and, when CI set one, its build number.
#[component]
pub fn AboutCard(hidden: bool, version: String, build_number: Option<String>) -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let build_label = about_build_label(build_number.as_deref());
    rsx! {
        Card { hidden,
            h2 { "data-i18n": "settings.about.title", {text(lang, "settings.about.title").as_ref()} }
            p { class: "settings-description settings-control-block",
                strong { "LoL Companion" }
                " v"
                span { id: "about-version", "{version}" }
                if let Some(label) = build_label {
                    span { id: "about-build", " · {label}" }
                }
                br {}
                // The href is the markup of `ui/index.html:803`. The click
                // goes through `open_release` with the canonical repository:
                // Dioxus would open the old name itself, and `open_release`
                // is the shell's one browser path.
                a {
                    id: "about-repository",
                    href: REPOSITORY_URL,
                    target: "_blank",
                    rel: "noreferrer",
                    onclick: move |event| {
                        event.prevent_default();
                        let opener = state.clone();
                        dioxus::core::spawn_forever(async move {
                            let _ = opener.backend().invoke(
                                companion_ipc::CommandName::OpenRelease,
                                serde_json::json!({ "url": CANONICAL_REPOSITORY_URL }),
                            ).await;
                        });
                    },
                    "GitHub Repository"
                }
            }
        }
    }
}

#[component]
fn LogCard(hidden: bool) -> Element {
    let state = use_context::<AppState>();
    let log = use_context::<DiagLog>();
    let lang = state.lang();
    rsx! {
        Card { hidden,
            h2 { "data-i18n": "settings.log", {text(lang, "settings.log").as_ref()} }
            details { id: "app-log-details", class: "data-provenance",
                summary { "data-i18n": "state.diagnostics", {text(lang, "state.diagnostics").as_ref()} }
                pre { id: "log", {log.text()} }
            }
        }
    }
}

/// Reset layout: drops the saved dashboard order and the hidden widgets; the
/// live tab falls back to its default layout.
#[component]
fn ResetLayoutCard(hidden: bool) -> Element {
    let state = use_context::<AppState>();
    let signals = use_context::<SettingsSignals>();
    let lang = state.lang();
    let notice = if *signals.layout_reset_done.read() {
        text(lang, "customize.resetToast").into_owned()
    } else {
        String::new()
    };
    rsx! {
        Card { hidden,
            h2 { "data-i18n": "settings.resetLayout", {text(lang, "settings.resetLayout").as_ref()} }
            button {
                class: "mini settings-control-block",
                id: "layout-reset",
                "data-i18n": "settings.resetLayout",
                onclick: move |_| {
                    // `resetLayout()`: the live board drops the saved order
                    // and the hidden widgets, shows the default layout and
                    // offers the undo.
                    state.board.reset_layout(&state);
                    let mut done = signals.layout_reset_done;
                    done.set(true);
                },
                {text(lang, "settings.resetLayout").as_ref()}
            }
            span { id: "layout-reset-status", class: "status-text", role: "status", aria_live: "polite", {notice} }
        }
    }
}
