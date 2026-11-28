//! SSR oracle for the Dioxus shell.
//!
//! The ids are the contract with the existing UI (ui/index.html): window-chrome.js,
//! tab-router.js, main.js and the Playwright specs key on them, so the Dioxus
//! shell must render the same ones server-side too — a renamed id breaks the
//! mock bootstrap, the specs and the tests here at once.

use companion_app::{App, StateCard};
use dioxus::prelude::*;

/// Renders the app (or a bare component) the way the renderers mount it: a
/// rebuilt VirtualDom passed to dioxus-ssr.
fn render<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let mut dom = VirtualDom::new_with_props(move |_| component(), ());
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[test]
fn ssr_renders_the_window_chrome_ids() {
    let html = render(|| rsx! { App {} });

    assert!(
        html.contains(r#"id="window-titlebar""#),
        "missing #window-titlebar in SSR output: {html}"
    );
    assert!(
        html.contains(r#"id="window-minimize""#),
        "missing #window-minimize in SSR output"
    );
    assert!(
        html.contains(r#"id="window-maximize""#),
        "missing #window-maximize in SSR output"
    );
    assert!(
        html.contains(r#"id="window-close""#),
        "missing #window-close in SSR output"
    );
    // The patch pill sits in the titlebar until a patch is known (main.js
    // refreshPatchPill fills it from the loaded meta).
    assert!(
        html.contains(r#"id="patch-pill""#),
        "missing #patch-pill in SSR output"
    );
}

#[test]
fn ssr_renders_the_shell_hulls() {
    let html = render(|| rsx! { App {} });

    // Boot screen and skip links, as in ui/index.html.
    assert!(
        html.contains(r#"id="app-loading-screen""#),
        "missing #app-loading-screen in SSR output: {html}"
    );
    assert!(
        html.contains("skip-link"),
        "missing skip links in SSR output"
    );
    // Tab rail: role=tablist with exactly the five rail tabs, each controlling
    // its panel.
    assert!(
        html.contains(r#"id="tabs-nav""#),
        "missing #tabs-nav in SSR output"
    );
    assert!(
        html.contains(r#"role="tablist""#),
        "missing the tablist role"
    );
    for tab in ["live", "recs", "builds", "profile", "settings"] {
        assert!(
            html.contains(&format!(r#"data-tab="{tab}""#)),
            "missing the {tab} tab button in SSR output"
        );
        assert!(
            html.contains(&format!(r#"aria-controls="tab-{tab}""#)),
            "missing aria-controls of the {tab} tab in SSR output"
        );
    }
    // Five tab panels with the old UI's ids, live active (tab-router.js boot).
    assert!(html.contains(r#"id="main""#), "missing #main in SSR output");
    for (tab, active) in [
        ("live", true),
        ("recs", false),
        ("builds", false),
        ("profile", false),
        ("settings", false),
    ] {
        let panel = format!(r#"id="tab-{tab}""#);
        assert!(html.contains(&panel), "missing {panel} in SSR output");
        assert!(
            html.contains(r#"role="tabpanel""#),
            "missing the tabpanel role"
        );
        let marker = if active {
            "tab-panel active"
        } else {
            "tab-panel\""
        };
        assert!(
            html.contains(&format!(r#"class="{marker}"#)),
            "tab panel {tab} misses its active class: {html}"
        );
    }
    // The toast hull outside the app shell (ui/index.html:835).
    assert!(
        html.contains(r#"id="dashboard-toast""#),
        "missing #dashboard-toast in SSR output"
    );
    // The pet hull: the sprite layer, the two targets and the notice line the
    // page machine fills (`#pet-notice`, ui/pet.js:980).
    for id in [
        "pet-root",
        "pet-layer",
        "pet-sprite",
        "pet-grass",
        "pet-touch",
        "pet-notice",
    ] {
        assert!(
            html.contains(&format!(r#"id="{id}""#)),
            "missing #{id} in SSR output"
        );
    }
}

#[test]
fn ssr_renders_the_topbar_ids() {
    let html = render(|| rsx! { App {} });

    for id in [
        "champ",
        "champ-vs",
        "banner-matchup",
        "phase",
        "mode-control",
        "mode-alt-toggle",
        "mode-alt-options",
        "customize-btn",
        "badge-lcu",
        "badge-live",
        "update-badge",
        "overlay-hint-badge",
    ] {
        assert!(
            html.contains(&format!(r#"id="{id}""#)),
            "missing #{id} in SSR output: {html}"
        );
    }
    // The banner shows no pick before any event, and — with no whitelisted
    // phase — the map label of the selected mode (main.js
    // applyBannerSecondLine; the "unknown preview scenarios" spec pins it).
    assert!(
        html.contains("No pick"),
        "missing the no-pick banner in SSR output"
    );
    assert!(
        // The apostrophe arrives HTML-escaped out of dioxus-ssr.
        html.contains("Summoner&#39;s Rift") || html.contains("Summoner's Rift"),
        "missing the rift map label in the phase line: {html}"
    );
    // The four mode buttons of mode-control, per syncModeButtons.
    for mode in ["rift", "aram", "mayhem", "arena"] {
        assert!(
            html.contains(&format!(r#"data-mode="{mode}""#)),
            "missing the {mode} mode button in SSR output"
        );
    }
    // Badges start off; the update and fullscreen notices start hidden.
    assert!(
        html.contains(r#"class="badge off""#),
        "the connection badges must start off: {html}"
    );
    assert!(
        html.contains(r#"class="badge update" hidden=true"#),
        "update/overlay-hint badges must start hidden: {html}"
    );
}

#[test]
fn ssr_binds_the_wrapper_height_chain() {
    // The embedded UI CSS binds heights from <body>; the shell renders inside
    // the mount root, so its wrapper rules continue the chain and keep the
    // rail full height, the settings entry at the bottom edge and #main the
    // only scroll container. The oracle binds to the exact declarations — a
    // selector-only or empty rule block would render but do nothing.
    const WRAPPER_CSS: &str = companion_app::app::WRAPPER_CSS;
    for wrapper in ["#dioxus-root", ".companion-root"] {
        assert!(
            WRAPPER_CSS.contains(wrapper),
            "the wrapper rule misses the `{wrapper}` wrapper: {WRAPPER_CSS}"
        );
    }
    for declaration in [
        "height: 100%",
        "min-height: 0",
        "display: flex",
        "flex-direction: column",
    ] {
        assert!(
            WRAPPER_CSS.contains(declaration),
            "the wrapper rule misses the `{declaration}` declaration: {WRAPPER_CSS}"
        );
    }
    let html = render(|| rsx! { App {} });
    assert!(
        html.contains(WRAPPER_CSS),
        "the wrapper rule must reach the SSR output verbatim: {html}"
    );
}

#[test]
fn ssr_renders_the_state_card() {
    // dom.js stateCard: kind sets the modifier class and the ARIA role, the
    // texts carry data-i18n so a language switch updates them.
    let html = render(|| {
        rsx! {
            StateCard {
                kind: "error".to_owned(),
                title_key: "state.error".to_owned(),
                body_key: Some("state.errorBody".to_owned()),
                lang: companion_core::i18n::Lang::En,
            }
        }
    });
    assert!(
        html.contains(r#"class="state-card state-card--error""#),
        "missing the state-card class in SSR output: {html}"
    );
    assert!(
        html.contains(r#"role="alert""#),
        "an error state card must have role=alert: {html}"
    );
    assert!(
        html.contains(r#"data-i18n="state.error""#),
        "missing the data-i18n label in SSR output: {html}"
    );
    assert!(
        html.contains(r#"data-i18n="state.errorBody""#),
        "missing the data-i18n body in SSR output: {html}"
    );

    let status = render(|| {
        rsx! {
            StateCard {
                kind: "loading".to_owned(),
                title_key: "state.loading".to_owned(),
                lang: companion_core::i18n::Lang::En,
            }
        }
    });
    assert!(
        status.contains(r#"role="status""#),
        "a non-error state card must have role=status: {status}"
    );
    assert!(
        !status.contains("state-card-body"),
        "a state card without a body must not render the body element: {status}"
    );
}

/// feature-regressions.test.mjs "Custom Titlebar ist das erste Body-Element und
/// besitzt alle Tauri-Aktionen": the titlebar is the first element of the
/// shell, ahead of the skip links and the tab hulls; it carries the drag
/// region; and the three controls register their own clicks on top of the
/// drag region's mousedown, so minimize, maximize and close stay wired.
#[test]
fn the_titlebar_is_the_first_shell_element_and_owns_every_window_control() {
    use companion_app::titlebar::Titlebar;
    use companion_app::AppState;
    use dioxus::dioxus_core::Mutation;

    let html = render(|| rsx! { App {} });
    let after_style = html
        .find("</style>")
        .map(|end| &html[end + "</style>".len()..])
        .expect("the shell carries its stylesheet");
    assert!(
        after_style
            .trim_start()
            .starts_with(r#"<div id="window-titlebar""#),
        "the titlebar is the first element of the shell: {}",
        &after_style[..80.min(after_style.len())]
    );
    let titlebar = html
        .find(r#"id="window-titlebar""#)
        .expect("the titlebar renders");
    for hull in [
        r#"class="sr-only skip-link""#,
        r#"id="app-loading-screen""#,
        r#"id="tabs-nav""#,
    ] {
        assert!(
            titlebar < html.find(hull).expect("the hull renders"),
            "the titlebar comes ahead of {hull}"
        );
    }

    let bar = &html[titlebar..];
    assert!(
        bar.contains(r#"data-tauri-drag-region"#),
        "the titlebar starts the native window drag"
    );
    assert_eq!(
        bar.matches(r#"class="window-control""#).count(),
        2,
        "minimize and maximize share the control class"
    );
    assert!(
        bar.contains(r#"class="window-control window-close""#),
        "the close button carries its own class"
    );
    for (id, key) in [
        ("window-minimize", "window.minimize"),
        ("window-maximize", "window.maximize"),
        ("window-close", "window.close"),
    ] {
        assert!(
            bar.contains(&format!(r#"id="{id}""#)),
            "the {id} control renders"
        );
        assert!(
            bar.contains(&format!(r#"data-i18n-aria="{key}""#)),
            "the {id} control carries its accessible name key"
        );
    }

    // The wiring: each control registers a click, and the drag region plus
    // each control's own mousedown guard register four mousedown listeners.
    let mut dom = VirtualDom::new_with_props(
        |_| {
            let state = use_hook(AppState::new);
            use_context_provider(|| state);
            rsx! { Titlebar {} }
        },
        (),
    );
    let names: Vec<String> = dom
        .rebuild_to_vec()
        .edits
        .into_iter()
        .filter_map(|edit| match edit {
            Mutation::NewEventListener { name, .. } => Some(name),
            _ => None,
        })
        .collect();
    assert_eq!(
        names
            .iter()
            .filter(|name| name.as_str() == "click")
            .count(),
        3,
        "every window control has its click: {names:?}"
    );
    assert_eq!(
        names
            .iter()
            .filter(|name| name.as_str() == "mousedown")
            .count(),
        4,
        "the drag region and each control's own mousedown guard: {names:?}"
    );
}
