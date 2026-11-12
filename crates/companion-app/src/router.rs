//! Tab rail and tab hulls (Ticket 46): `nav#tabs-nav` with roving focus and
//! the five empty `#tab-*` panels, reproducing ui/index.html and the routing
//! decisions of ui/tab-router.js. The decisions (wrapping, Home/End) come from
//! companion-core::shell; this module stays the thin renderer. Tab contents
//! follow in tickets 48–61.

use dioxus::prelude::*;

use companion_core::i18n::Lang;
use companion_core::shell::{roving_next, RovingKey, TabId, MAIN_TABS};

use crate::i18n_ctx;
use crate::state::AppState;

/// The rail tab entries in DOM order: data-tab, i18n label key, English title.
/// Every entry is `data-mode="both"`, like ui/index.html renders them.
const TAB_META: [(TabId, &str, &str); 5] = [
    (
        TabId::Live,
        "tab.live",
        "View live game data and recommendations",
    ),
    (TabId::Recs, "tab.champs", "Browse all champions"),
    (TabId::Builds, "tab.builds", "View and manage saved builds"),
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
pub fn TabRail() -> Element {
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
                    // tabs[nextIndex].focus() in the old handler.
                    spawn(async move {
                        let _ = dioxus::document::eval(&format!(
                            "document.querySelector('.tab[data-tab=\"{next}\"]')?.focus();"
                        ))
                        .await;
                    });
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
    rsx! {
        button {
            class: if active { "tab active" } else { "tab" },
            "data-tab": "{name}",
            "data-mode": "both",
            title,
            role: "tab",
            aria_selected: if active { "true" } else { "false" },
            aria_controls: "tab-{name}",
            tabindex,
            onclick: move |_| state.switch_tab(tab),

            TabIcon { tab: tab }
            span { class: "tab-label", "data-i18n": "{label_key}", {i18n_ctx::tr(lang, label_key).as_ref()} }
        }
    }
}

/// The rail icons, byte-equal to the inline SVGs of ui/index.html.
#[component]
fn TabIcon(tab: TabId) -> Element {
    match tab {
        TabId::Live => rsx! {
            svg { view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": true, "focusable": "false",
                path { d: "M3 12h4l2.5-7 4 14L16 12h5" }
            }
        },
        TabId::Recs => rsx! {
            svg { view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": true, "focusable": "false",
                rect { x: "3", y: "3", width: "7.5", height: "7.5", rx: "1.6" }
                rect { x: "13.5", y: "3", width: "7.5", height: "7.5", rx: "1.6" }
                rect { x: "3", y: "13.5", width: "7.5", height: "7.5", rx: "1.6" }
                rect { x: "13.5", y: "13.5", width: "7.5", height: "7.5", rx: "1.6" }
            }
        },
        TabId::Builds => rsx! {
            svg { view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": true, "focusable": "false",
                path { d: "M12 2.8l8.5 4.8L12 12.4 3.5 7.6 12 2.8z" }
                path { d: "M3.5 12.2 12 17l8.5-4.8" }
                path { d: "M3.5 16.6 12 21.4l8.5-4.8" }
            }
        },
        TabId::Profile => rsx! {
            span { class: "rail-avatar-wrap", "aria-hidden": true,
                img { id: "profile-chip-icon", class: "rail-avatar", alt: "", hidden: true }
                svg { class: "rail-avatar-fallback", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round", "focusable": "false",
                    circle { cx: "12", cy: "8", r: "3.5" }
                    path { d: "M5 20c1.4-3.4 3.9-5 7-5s5.6 1.6 7 5" }
                }
            }
        },
        TabId::Settings => rsx! {
            svg { view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": true, "focusable": "false",
                circle { cx: "12", cy: "12", r: "3" }
                path { d: "M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.11a1.7 1.7 0 0 0-1.1-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.11a1.7 1.7 0 0 0 1.56-1.1 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34H9a1.7 1.7 0 0 0 1.03-1.56V3a2 2 0 1 1 4 0v.11a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0 .34 1.87V9a1.7 1.7 0 0 0 1.56 1.03H21a2 2 0 1 1 0 4h-.11a1.7 1.7 0 0 0-1.49 1.03z" }
            }
        },
    }
}

/// The five empty tab hulls in `main#main`, with the classes and ARIA wiring
/// of ui/index.html. `#tab-live` keeps its `dashboard-grid` layout class — the
/// widget grid lands there in a later ticket.
#[component]
pub fn TabPanels() -> Element {
    let state = use_context::<AppState>();
    let active: TabId = *state.active_tab.read();
    rsx! {
        main { id: "main",
            for tab in MAIN_TABS {
                TabPanel { key: "{tab.as_str()}", tab: tab, active: tab == active }
            }
        }
    }
}

#[component]
fn TabPanel(tab: TabId, active: bool) -> Element {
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
            // The old markup labels the panels through `tab-<id>-btn`, which
            // does not exist as an element id there either — reproduced
            // byte-equal, since the specs key on the current attributes.
            aria_labelledby: "tab-{name}-btn",
        }
    }
}
