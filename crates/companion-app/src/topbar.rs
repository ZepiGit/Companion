//! The topbar: `header.app-topbar` of ui/index.html — champion
//! banner, mode selector and badges. The banner line and the badge states are
//! derived from the app state (gameflow phase, mode, status and live events);
//! the sync logic of ui/tab-router.js (syncModeButtons) and main.js
//! (listen("status"), listen("live")) lives in the state and core modules.

use dioxus::prelude::*;

use companion_core::i18n::Lang;
use companion_core::shell::{banner_line, BannerLine, Mode, TabId};

use crate::i18n_ctx;
use crate::state::AppState;

#[component]
pub fn Topbar() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let mode = state.mode();
    let active_tab_signal = state.active_tab;
    let active_tab: TabId = *active_tab_signal.read();
    let banner = banner_line(&state.phase(), mode);
    // The click handlers need their own copies of the Copy signal handles.
    let set_mode_state = state.clone();

    rsx! {
        header { class: "app-topbar",
            // Champion banner: portrait, name and matchup, filled by champ
            // select and live events in later surfaces; the shell renders the
            // hull with the no-pick default.
            div { class: "topbar-champ",
                img { id: "banner-icon", class: "banner-icon", hidden: true, alt: "" }
                div { class: "banner-info",
                    span { class: "banner-title-row",
                        strong { id: "champ", "{banner_champion_text(&state, lang)}" }
                        span { id: "champ-vs", class: "champ-vs", hidden: true }
                        span { class: "topbar-matchup", id: "banner-matchup", hidden: true }
                    }
                    span { id: "phase", class: "banner-sub", {banner_text(banner, lang).as_ref()} }
                }
            }

            // Mode selector: the parent group picks ARAM and shows its three
            // sub-modes; data-mode is deliberately not used on the toggle.
            nav {
                class: "mode-control topbar-modes",
                id: "mode-control",
                aria_label: "Game mode",
                "data-i18n-aria": "mode.label",

                ModeButton { mode: Mode::Rift, label_key: "mode.riftShort", lang: lang }
                button {
                    class: if mode_is_alt(mode) { "mode-btn mode-alt-toggle active" } else { "mode-btn mode-alt-toggle" },
                    "type": "button",
                    id: "mode-alt-toggle",
                    aria_controls: "mode-alt-options",
                    aria_expanded: if mode_is_alt(mode) { "true" } else { "false" },
                    aria_pressed: if mode_is_alt(mode) { "true" } else { "false" },
                    "data-i18n": "mode.alt",
                    onclick: move |_| {
                        // The "ARAM & Arena" parent group selects ARAM, its
                        // default (tab-router.js).
                        set_mode_state.set_mode(Mode::Aram);
                    },
                    {i18n_ctx::tr(lang, "mode.alt").as_ref()}
                }
                div {
                    class: "mode-alt-options",
                    id: "mode-alt-options",
                    role: "group",
                    "data-i18n-aria": "mode.alt",
                    // The alt-mode group is visible only when the current mode
                    // is an alt mode; rift hides it.
                    hidden: !mode_is_alt(mode),
                    ModeButton { mode: Mode::Aram, label_key: "mode.aram", lang: lang }
                    ModeButton { mode: Mode::Mayhem, label_key: "mode.mayhem", lang: lang }
                    ModeButton { mode: Mode::Arena, label_key: "mode.arena", lang: lang }
                }
            }

            div { class: "badges",
                // Customize belongs to the live tab's edit mode and hides on
                // every other tab (switchTab in tab-router.js).
                button {
                    id: "customize-btn",
                    class: "mini",
                    "data-mode": "both",
                    "data-i18n": "customize.button",
                    title: "Customize dashboard layout - drag widgets to reorder, hide unwanted sections",
                    aria_label: "Customize dashboard layout",
                    aria_pressed: "false",
                    hidden: active_tab != TabId::Live,
                    {i18n_ctx::tr(lang, "customize.button").as_ref()}
                }
                span {
                    id: "badge-lcu",
                    class: if state.lcu_connected() { "badge on" } else { "badge off" },
                    "data-i18n": "badge.client",
                    {i18n_ctx::tr(lang, "badge.client").as_ref()}
                }
                span {
                    id: "badge-live",
                    class: if state.in_game() { "badge on" } else { "badge off" },
                    "data-i18n": "badge.ingame",
                    {i18n_ctx::tr(lang, "badge.ingame").as_ref()}
                }
                // Update notice: only visible when check_update reports a
                // newer release (the update check follows with the app surface).
                button { id: "update-badge", class: "badge update", hidden: true }
                // Fullscreen notice: only visible when the backend detects
                // real exclusive fullscreen (the hint source follows later).
                button { id: "overlay-hint-badge", class: "badge update", hidden: true }
            }
        }
    }
}

/// One `mode-btn` of the selector; the active and pressed states follow
/// syncModeButtons in tab-router.js.
#[component]
fn ModeButton(mode: Mode, label_key: &'static str, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let current = state.mode();
    rsx! {
        button {
            class: if current == mode { "mode-btn active" } else { "mode-btn" },
            "type": "button",
            "data-mode": "{mode.as_str()}",
            aria_pressed: if current == mode { "true" } else { "false" },
            "data-i18n": "{label_key}",
            onclick: move |_| state.set_mode(mode),
            {i18n_ctx::tr(lang, label_key).as_ref()}
        }
    }
}

/// `resolveBannerChampion()?.name || I18N.t("banner.noPick")`: the champ
/// select pick, the last selection, the stored last pick or the champion of
/// the profile's most recent match. The live game's champion arrives with the
/// live tab.
fn banner_champion_text(state: &AppState, lang: Lang) -> String {
    use companion_core::shell::{banner_champion, banner_text, BannerSources};
    let selection = &state.data.champion;
    let match_context = *selection.match_context.read();
    let draft_name = selection.draft_name.read().clone();
    let banner = selection.banner.read().clone();
    let last = {
        let prefs = state.prefs();
        let prefs = prefs.read();
        crate::data::champion::last_champ(&mut crate::data::Peek(&prefs))
    };
    let recent = state
        .profile
        .state
        .read()
        .displayed
        .as_ref()
        .and_then(|shown| {
            shown
                .data
                .matches
                .as_ref()?
                .first()?
                .get("championId")?
                .as_i64()
        });
    let sources = BannerSources {
        live: None,
        match_context,
        draft_name: draft_name.as_deref(),
        banner: banner.as_ref().map(|pick| (pick.id, pick.name.as_str())),
        last: last.as_ref().map(|pick| (pick.id, pick.name.as_str())),
        recent,
    };
    let assets = state.data.static_data.state.read().assets();
    let resolved = banner_champion(&sources, |id| {
        assets
            .champs
            .as_ref()?
            .get(&id)
            .map(|champ| champ.name.clone())
    });
    banner_text(resolved.as_ref(), lang)
}

fn mode_is_alt(mode: Mode) -> bool {
    matches!(mode, Mode::Aram | Mode::Mayhem | Mode::Arena)
}

/// The second banner line: whitelisted phases render localized, everything
/// else shows the map label of the selected mode.
fn banner_text(line: BannerLine, lang: Lang) -> std::borrow::Cow<'static, str> {
    match line {
        BannerLine::Phase(key) => i18n_ctx::tr(lang, key),
        BannerLine::ModeMap(label) => std::borrow::Cow::Borrowed(label),
    }
}
