//! Tab rail and tab hulls: `nav#tabs-nav` with roving focus and the six
//! `#tab-*` panels, reproducing ui/index.html and the routing decisions
//! of ui/tab-router.js. The decisions (wrapping, Home/End, digit shortcuts)
//! come from companion-core::shell; this module stays the thin renderer. Tab
//! contents are the dedicated tab surfaces, mounted into their panels.

pub(crate) mod postgame;

use dioxus::prelude::*;

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::shell::{roving_next, RovingKey, TabId, MAIN_TABS};

use crate::builds::BuildsTab;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::state::on_rail_click;
use crate::profile::{host_of, ProfilePanel};
use crate::state::AppState;

/// The rail tab entries in DOM order: data-tab, i18n label key, English title.
/// Every entry is `data-mode="both"`, like ui/index.html renders them.
const TAB_META: [(TabId, &str, &str); 6] = [
    (
        TabId::Live,
        "tab.live",
        "View live game data and recommendations",
    ),
    (TabId::Recs, "tab.champs", "Browse all champions"),
    (TabId::Builds, "tab.builds", "View and manage saved builds"),
    (
        TabId::Patch,
        "patch.tab.label",
        "View the latest patch notes",
    ),
    (
        TabId::Profile,
        "tab.profile",
        "View your match history and stats",
    ),
    (
        TabId::Settings,
        "tab.settings",
        "Configure app settings and overlay",
    ),
];

#[component]
pub(crate) fn TabRail() -> Element {
    let state = use_context::<AppState>();
    let active: TabId = *state.active_tab.read();
    let lang = state.lang();

    rsx! {
        nav {
            class: "tabs nav-rail",
            id: "tabs-nav",
            aria_label: "Main navigation",
            // The tablist contains ONLY role="tab" children (axe
            // aria-required-children). Settings is pushed to the end of the
            // rail with margin-top:auto; data-i18n sits on .tab-label so a
            // language change does not overwrite the SVG icons.
            div {
                class: "tabs-inner",
                role: "tablist",
                aria_label: "Main navigation",
                aria_orientation: "vertical",
                onkeydown: move |event| {
                    // The rail is vertical, so Up/Down are the primary keys
                    // and Left/Right the fallback (tab-router.js keydown).
                    let key = match event.key() {
                        dioxus::html::Key::ArrowUp | dioxus::html::Key::ArrowLeft => Some(RovingKey::ArrowUp),
                        dioxus::html::Key::ArrowDown | dioxus::html::Key::ArrowRight => Some(RovingKey::ArrowDown),
                        dioxus::html::Key::Home => Some(RovingKey::Home),
                        dioxus::html::Key::End => Some(RovingKey::End),
                        _ => None,
                    };
                    let Some(key) = key else { return };
                    event.prevent_default();
                    let Some(next) = roving_next(key, active.index(), MAIN_TABS.len()) else { return };
                    let Some(next_tab) = TabId::from_index(next) else { return };
                    state.switch_tab(next_tab);
                    // Roving focus: the switch also moves the DOM focus, like
                    // tabs[nextIndex].focus() in the old handler. The selector
                    // needs the tab NAME — data-tab carries names, not indexes.
                    let name = next_tab.as_str();
                    crate::champs::focus_selector(&format!(".tab[data-tab=\"{name}\"]"));
                },

                for (tab, label_key, title) in TAB_META {
                    TabButton { key: "{tab.as_str()}", tab: tab, label_key: label_key, title: title, active: tab == active, lang: lang }
                }
            }
        }
    }
}

#[component]
fn TabButton(
    tab: TabId,
    label_key: &'static str,
    title: &'static str,
    active: bool,
    lang: Lang,
) -> Element {
    let state = use_context::<AppState>();
    let name = tab.as_str();
    // Roving focus pattern: the active tab owns the 0 tabindex, the rest stay
    // reachable only through the arrow keys (aria practices for tabs).
    let tabindex: i32 = if active { 0 } else { -1 };
    // The profile entry carries the displayed account's name as its tooltip
    // (updateProfileChip in ui/profile-view.js).
    let title = match (tab, state.profile.chip()) {
        (TabId::Profile, Some(chip)) => chip.title,
        _ => title.to_owned(),
    };
    // The patch badge (feature 06): session-only, outside `.tab-label` so
    // the label's data-i18n stays untouched; as button text it is part of
    // the accessible name.
    let show_patch_badge = tab == TabId::Patch && *state.patch_new.read();
    rsx! {
        button {
            class: if active { "tab active" } else { "tab" },
            // The panel's `aria-labelledby` names this id; without it the
            // accessible name of every tabpanel dangles.
            id: "tab-{name}-btn",
            "data-tab": "{name}",
            "data-mode": "both",
            title,
            role: "tab",
            aria_selected: if active { "true" } else { "false" },
            aria_controls: "tab-{name}",
            tabindex,
            onclick: move |_| {
                state.switch_tab(tab);
                // A click on the profile entry while a foreign profile is
                // open returns to the own account; the reload follows from
                // the activation above.
                if tab == TabId::Profile {
                    on_rail_click(&host_of(&state));
                }
            },

            TabIcon { tab: tab }
            span { class: "tab-label", "data-i18n": "{label_key}", {i18n_ctx::tr(lang, label_key).as_ref()} }
            if show_patch_badge {
                span { class: "tab-new-badge", "data-i18n": "patch.badge.new", {i18n_ctx::tr(lang, "patch.badge.new").as_ref()} }
            }
        }
    }
}

/// The shared shell of the rail icons (byte-equal to the inline SVGs of
/// ui/index.html); each tab supplies only its shapes.
#[component]
fn RailSvg(children: Element) -> Element {
    rsx! {
        svg { view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": true, "focusable": "false",
            {children}
        }
    }
}

/// The rail icons, byte-equal to the inline SVGs of ui/index.html.
#[component]
fn TabIcon(tab: TabId) -> Element {
    match tab {
        TabId::Live => rsx! {
            RailSvg {
                path { d: "M3 12h4l2.5-7 4 14L16 12h5" }
            }
        },
        TabId::Recs => rsx! {
            RailSvg {
                rect { x: "3", y: "3", width: "7.5", height: "7.5", rx: "1.6" }
                rect { x: "13.5", y: "3", width: "7.5", height: "7.5", rx: "1.6" }
                rect { x: "3", y: "13.5", width: "7.5", height: "7.5", rx: "1.6" }
                rect { x: "13.5", y: "13.5", width: "7.5", height: "7.5", rx: "1.6" }
            }
        },
        TabId::Builds => rsx! {
            RailSvg {
                path { d: "M12 2.8l8.5 4.8L12 12.4 3.5 7.6 12 2.8z" }
                path { d: "M3.5 12.2 12 17l8.5-4.8" }
                path { d: "M3.5 16.6 12 21.4l8.5-4.8" }
            }
        },
        TabId::Patch => rsx! {
            RailSvg {
                rect { x: "4", y: "3", width: "16", height: "18", rx: "2" }
                path { d: "M8 8h8M8 12h8M8 16h5" }
            }
        },
        TabId::Profile => rsx! {
            ProfileChipAvatar {}
        },
        TabId::Settings => rsx! {
            RailSvg {
                circle { cx: "12", cy: "12", r: "3" }
                path { d: "M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.11a1.7 1.7 0 0 0-1.1-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.11a1.7 1.7 0 0 0 1.56-1.1 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34H9a1.7 1.7 0 0 0 1.03-1.56V3a2 2 0 1 1 4 0v.11a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0 .34 1.87V9a1.7 1.7 0 0 0 1.56 1.03H21a2 2 0 1 1 0 4h-.11a1.7 1.7 0 0 0-1.49 1.03z" }
            }
        },
    }
}

/// The summoner icon of the rail profile entry (`#profile-chip-icon`): the
/// displayed account's profile icon, the generic avatar while none is known.
///
/// `updateProfileChip` builds the source once per call (ui/profile-view.js:
/// 275-288, 308-310): with the patch unknown it waits for the catalog and
/// sets the icon once, and a patch that changes later does not touch it. The
/// version the icon was built with is kept for the icon id it belongs to; a new
/// account or icon id builds again.
#[component]
pub(crate) fn ProfileChipAvatar() -> Element {
    let state = use_context::<AppState>();
    let built = use_hook(|| Rc::new(RefCell::new(None::<(i64, String)>)));
    let icon_id = state.profile.chip().and_then(|chip| chip.icon_id);
    let version = icon_id.and_then(|id| {
        let known = built
            .borrow()
            .as_ref()
            .filter(|(icon, _)| *icon == id)
            .map(|(_, version)| version.clone());
        known.or_else(|| {
            // Only the patch matters for the icon URL: build the lookup from it
            // instead of cloning the catalogs into every rail render. It is the
            // newest patch known (`LolData.version`), which a reload or its
            // failure does not take away.
            let live = state.data.static_data.state.read().latest_patch();
            if let Some(version) = &live {
                *built.borrow_mut() = Some((id, version.clone()));
            }
            live
        })
    });
    // updateProfileChip (ui/main.js) sets no source until the patch is known —
    // not even the CDragon fallback, which needs no patch. The icon id is known
    // earlier than the catalog, and a source offered in that gap is requested
    // and then replaced by Data Dragon's (an aborted request). A failed catalog
    // load leaves the icon empty, as the old `.catch(() => {})` does.
    let (primary, fallback) = match (icon_id, version) {
        (Some(id), Some(version)) => {
            let assets = Assets {
                version: Some(version),
                ..Assets::default()
            };
            (
                assets.profile_icon_url(id),
                assets.profile_icon_fallback_url(id),
            )
        }
        _ => (None, None),
    };
    rsx! {
        span { class: "rail-avatar-wrap", "aria-hidden": true,
            FallbackImg {
                id: Some("profile-chip-icon".to_owned()),
                class: "rail-avatar".to_owned(),
                title: String::new(),
                primary,
                fallback,
            }
            svg { class: "rail-avatar-fallback", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round", "focusable": "false",
                circle { cx: "12", cy: "8", r: "3.5" }
                path { d: "M5 20c1.4-3.4 3.9-5 7-5s5.6 1.6 7 5" }
            }
        }
    }
}

/// The six tab panels in `main#main`, with the classes and ARIA wiring of
/// ui/index.html. `#tab-live` keeps its `dashboard-grid` layout class; every
/// panel holds its tab's surface.
#[component]
pub(crate) fn TabPanels() -> Element {
    let state = use_context::<AppState>();
    let active: TabId = *state.active_tab.read();
    rsx! {
        main { id: "main",
            for tab in MAIN_TABS {
                TabPanel { key: "{tab.as_str()}", tab: tab, active: tab == active }
            }
        }
        postgame::PostgameReview {}
    }
}

#[component]
fn TabPanel(tab: TabId, active: bool) -> Element {
    use_context_provider(|| tab);
    let name = tab.as_str();
    // The old UI hides inactive panels through the CSS .tab-panel rule and
    // marks the active one with the .active class; #tab-live carries the
    // dashboard grid classes for the widget layout.
    let extra = if tab == TabId::Live {
        " dashboard-grid"
    } else {
        ""
    };
    let class = if active {
        format!("tab-panel active{extra}")
    } else {
        format!("tab-panel{extra}")
    };
    rsx! {
        div {
            class: "{class}",
            id: "tab-{name}",
            role: "tabpanel",
            // The rail button carries the `tab-<id>-btn` id this names.
            aria_labelledby: "tab-{name}-btn",
            // Every panel hosts its tab's surface below.
            if tab == TabId::Live {
                crate::live::LiveTab {}
            }
            if tab == TabId::Recs {
                crate::champs::ChampsTab {}
            }
            if tab == TabId::Builds {
                BuildsTab {}
            }
            if tab == TabId::Patch {
                crate::patch::PatchTab {}
            }
            if tab == TabId::Profile {
                ProfilePanel {}
            }
            if tab == TabId::Settings {
                crate::settings::SettingsTab {}
            }
        }
    }
}

/// Document-level digit shortcuts of the rail (the keydown handler on
/// `document` in ui/tab-router.js): digits 1..N switch to the visible tabs
/// from anywhere except form fields, and the chosen tab receives the focus.
/// The listener lives on the document because the keydown target is `<body>`
/// whenever nothing inside the shell tree holds the focus — a component-level
/// handler only sees events bubbling through its own subtree.
#[cfg(target_arch = "wasm32")]
pub(crate) fn install_document_shortcuts(state: AppState) {
    use companion_core::shell::digit_target;
    use wasm_bindgen::{closure::Closure, JsCast};

    let handler =
        Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |event: web_sys::KeyboardEvent| {
            // Keys typed into form fields never route tabs.
            let in_form_field = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
                .is_some_and(|element| {
                    matches!(
                        element.tag_name().to_ascii_uppercase().as_str(),
                        "INPUT" | "TEXTAREA" | "SELECT"
                    )
                });
            if in_form_field {
                return;
            }
            let Ok(digit) = event.key().parse::<usize>() else {
                return;
            };
            let Some(index) = digit_target(digit, MAIN_TABS.len()) else {
                return;
            };
            let Some(tab) = TabId::from_index(index) else {
                return;
            };
            event.prevent_default();
            state.switch_tab(tab);
            // The shortcut also moves the DOM focus, like tabs[idx].focus() in
            // the old handler.
            let name = tab.as_str();
            if let Some(button) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| {
                    document
                        .query_selector(&format!(".tab[data-tab=\"{name}\"]"))
                        .ok()
                        .flatten()
                })
            {
                if let Ok(button) = button.dyn_into::<web_sys::HtmlElement>() {
                    let _ = button.focus();
                }
            }
        });

    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        let _ =
            document.add_event_listener_with_callback("keydown", handler.as_ref().unchecked_ref());
        // The shortcut routing lives for the whole page; dropping the closure
        // would detach the listener on the next shortcut.
        handler.forget();
    }
}
