//! The app shell: composes titlebar, tab rail, topbar, the five tab hulls and
//! the toast, provides the app state and drives the boot + event pump. The
//! component is renderer-agnostic: the web build mounts it through
//! `dioxus::web` (with the preview mock behind `WebMockBackend`), the Windows
//! exe through `dioxus::desktop`, and the SSR oracle renders it headless.

use dioxus::prelude::*;

#[cfg(target_arch = "wasm32")]
use crate::router::install_document_shortcuts;
use crate::router::{TabPanels, TabRail};
use crate::state::AppState;
use crate::theme;
use crate::titlebar::Titlebar;
use crate::toast::Toast;
use crate::topbar::Topbar;

/// The wrapper chain rules of the Dioxus build. The embedded UI CSS binds
/// heights from `<body>` (`html, body { height: 100% }` plus the flex column)
/// and sizes the shell with `flex: 1 1 auto` — but the shell renders inside
/// the mount root, so the chain must continue through `#dioxus-root` and the
/// shell root, or the rail would only grow with its content, the settings
/// entry would never reach the bottom edge and `#main` would have no bounded
/// scroll area. The rules describe the Dioxus mount, not the old UI's markup,
/// which is why they live here instead of `assets/*.css`. Public so the SSR
/// oracle can pin every declaration of the rule against the rendered output.
pub const WRAPPER_CSS: &str = "#dioxus-root, .companion-root { height: 100%; min-height: 0; display: flex; flex-direction: column; } \
     #pet-root, #pet-settings-card { position: absolute; inset: auto; } \
     #pet-settings-card { pointer-events: none; } \
     #pet-settings-card input, #pet-settings-card button, #pet-settings-card label { pointer-events: auto; }";

/// The stylesheets of the UI, embedded as one `<style>` element in the order
/// the old `ui/index.html` head kept them (tokens, style, themes, variants,
/// settings, profile, terminal, the draft board, then the loading view, jungle
/// tracker and overlay cards sheets) followed by the wrapper chain rules. The
/// files now live in `assets/` beside this crate; the terminal block must stay
/// behind style.css to keep the cascade. Public so the token tests read the
/// shipped list instead of mirroring it.
pub const SHELL_CSS: &str = concat!(
    include_str!("../assets/tokens.css"),
    include_str!("../assets/style.css"),
    include_str!("../assets/themes.css"),
    include_str!("../assets/variants.css"),
    include_str!("../assets/settings.css"),
    include_str!("../assets/profile.css"),
    include_str!("../assets/terminal.css"),
    include_str!("../assets/draft.css"),
    include_str!("../assets/loading-view.css"),
    include_str!("../assets/jungle-tracker.css"),
    include_str!("../assets/overlay-cards.css"),
);

/// The class of the shell root; the Escape bridge of the pro rows leaves the
/// keys typed inside it to the root's own handler.
pub(crate) const SHELL_ROOT_CLASS: &str = "companion-root";

#[component]
pub fn App() -> Element {
    let state = use_hook(AppState::new);
    rsx! { AppWithState { state: SharedState(state) } }
}

/// A prop Dioxus can compare. `AppState` holds queues and handles that are not
/// `PartialEq`. Two wrappers are the same store when they are the same value.
#[derive(Clone)]
pub struct SharedState(pub AppState);

impl PartialEq for SharedState {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0.backend(), &other.0.backend())
    }
}

/// The desktop shell owns the state, so its close hook and this tree share
/// one store. The web build and the SSR oracle use [`App`], which creates it.
#[component]
pub fn AppWithState(state: SharedState) -> Element {
    // SSR shares this component but has no desktop window; wasm keeps its existing URLs.
    #[cfg(windows)]
    if try_consume_context::<dioxus::desktop::DesktopContext>().is_some() {
        dioxus::desktop::use_asset_handler("assets", |request, responder| {
            use dioxus::desktop::wry::http::{header, HeaderValue, Response, StatusCode};

            let (status, mime, bytes) = crate::desktop::embedded_asset(request.uri().path())
                .map_or(
                    (StatusCode::NOT_FOUND, "text/plain", &[] as &'static [u8]),
                    |(mime, bytes)| (StatusCode::OK, mime, bytes),
                );
            let mut response = Response::new(bytes);
            *response.status_mut() = status;
            response
                .headers_mut()
                .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            responder.respond(response);
        });
    }
    let state = state.0;
    use_context_provider(|| state.clone());
    crate::settings::log::provide_diagnostic_log();
    // The draft board writes its `log(...)` lines to the diagnostic log.
    state
        .live
        .set_log(use_context::<crate::settings::log::DiagLog>());
    state
        .board
        .set_log(use_context::<crate::settings::log::DiagLog>());
    crate::onboarding::provide_gate();

    // Boot + event pump: one task, like storage.js boot() plus the listen
    // wiring of main.js. Tasks do not run in SSR, so the oracle renders the
    // boot state.
    use_hook(|| {
        let state = state.clone();
        spawn(async move { state.boot_and_pump().await })
    });

    // Theme switches follow the store: uiAnim_v1 and uiAutoscale_v1 apply on
    // boot and on every storage change.
    theme::use_theme(&state);
    theme::use_html_lang(&state);
    // `body[data-mode]` carries the selected mode for the stylesheet rules
    // (which hosts, rank dropdown and position tabs show).
    theme::use_body_mode(&state);

    // The catalog loader shares demand across the shell and active tab.
    crate::data::static_data::use_catalog_loader(&state);
    // Champs and Builds stay mounted together; the recommendation chain must
    // be installed once, not once per tab surface.
    crate::champs::detail::use_detail(&state);

    // The digit shortcuts listen on the document — the keydown target is
    // <body> whenever nothing inside the shell tree holds the focus, so the
    // rail's own handler never sees those events. use_hook installs the
    // listener exactly once (an effect could re-run and stack listeners); in
    // SSR nothing runs and the call is compiled out on the desktop renderer,
    // which routes its own input layer.
    #[cfg(target_arch = "wasm32")]
    use_hook(|| install_document_shortcuts(state.clone()));

    // Escape closes the open pro row from anywhere, like the document
    // listener of ui/probuilds.js: the root handler below takes the keys typed
    // inside the shell, the bridge the ones that land on <body> while nothing
    // holds the focus. Both run on every renderer.
    let pro_row_open = crate::builds::provide_pro_row_open();
    let pro_rows = [state.data.champs.detail.pro_open, pro_row_open];
    let builds_view = state.data.builds_view;
    let active_tab = state.active_tab;

    // Mount gate of the preview server (vite.next.config.mjs): the injected
    // stylesheet keeps the page's load event open until the mounted app
    // reports readiness, so the Live Suite's bare page.evaluate calls see the
    // rendered shell. Without the gate (desktop, SSR) the link does not exist
    // and the beacon is skipped. The beacon is issued from a timer instead of
    // the eval's synchronous body: a request started inside it gets aborted
    // right away (observed net::ERR_ABORTED), which the suite's runtime
    // failure collector would flag. Tasks do not run in SSR.
    use_effect(|| {
        spawn(async move {
            let _ = dioxus::document::eval(
                r#"(() => {
    const link = document.querySelector("link[data-mount-gate]");
    if (!link) return "no-gate";
    const gate = new URL(link.href).searchParams.get("gate");
    window.setTimeout(() => {
        const beacon = new Image();
        beacon.src = "/dev/mount-ready?gate=" + gate;
        window.__companionMountBeacon = beacon;
    }, 0);
    return "scheduled";
})()"#,
            )
            .await;
        });
    });

    let alert = state.clone();
    // The boot screen fades out once the storage snapshot arrived, like
    // storage.js boot() removes the loader.
    use_effect(move || {
        if !state.boot_ready() {
            return;
        }
        spawn(async move {
            let _ = dioxus::document::eval(
                r#"(() => {
    const loader = document.getElementById("app-loading-screen");
    if (!loader) return;
    // storage.js boot() removes the loader node, and the Live Suite's
    // `toHaveCount(0)` contract pins exactly that. The node is Dioxus-rendered;
    // removing it leaves a detached element behind, which is the documented
    // trade: the boot screen never re-renders (boot_ready is final).
    loader.classList.add("fade-out");
    setTimeout(() => loader.remove(), 600);
})()"#,
            )
            .await;
        });
    });

    rsx! {
        // Shell root: carries data-theme like <html data-theme="terminal"> in
        // ui/index.html. The real <html> attributes are set by the platform
        // entry points (index.html / with_custom_index), because the CSS uses
        // :root selectors.
        div {
            class: SHELL_ROOT_CLASS,
            "data-theme": "terminal",
            onkeydown: move |event| {
                let tab = crate::builds::escape::row_tab(*active_tab.peek(), *builds_view.peek());
                crate::builds::escape::close_open_row_on_escape(pro_rows, &event.key(), tab);
            },

            style { dangerous_inner_html: "{SHELL_CSS}{WRAPPER_CSS}" }

            crate::builds::escape::ProRowEscape { rows: pro_rows }
            Titlebar {}

            // Skip links remain the first keyboard-focusable content.
            a { href: "#main", class: "sr-only skip-link", "Skip to main content" }
            a { href: "#tabs-nav", class: "sr-only skip-link", "Skip to navigation" }

            // The boot screen covers the shell until the storage snapshot is
            // in, exactly like ui/index.html's loading hull.
            LoadingScreen {}

            div { class: "app-shell",
                TabRail {}
                div { class: "app-content",
                    Topbar {}
                    TabPanels {}
                }
            }

            // The augment detail drawer is a sibling of the app shell, like
            // the aside of ui/index.html: it stays above every tab.
            crate::champs::mayhem_hub::DeepDiveDrawer {}

            Toast {}

            if *alert.storage_error.read() {
                div { id: "app-storage-error", role: "alert",
                    "Einstellung konnte nicht gespeichert werden. Bitte versuche es erneut."
                }
            }

            // The customize drawer of the live board, beside the toast like
            // in ui/index.html.
            crate::live::customize::CustomizeDrawer {}

            // The splash lightbox of the collection is modal and covers the
            // window, like the element the old UI appends to <body>.
            crate::profile::lightbox::Lightbox {}

            crate::onboarding::Onboarding {}
            crate::pet::PetHost {}
        }
    }
}

/// The `#app-loading-screen` hull with the startup text; it fades out via the
/// boot effect above.
#[component]
fn LoadingScreen() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    rsx! {
        div { id: "app-loading-screen", class: "app-loading-screen",
            div { class: "loading-content",
                img { class: "loading-logo", src: "assets/brand-mark.svg", alt: "", width: 64, height: 64 }
                div { class: "loading-text", "data-i18n": "loading.startup", {crate::i18n_ctx::tr(lang, "loading.startup").as_ref()} }
            }
        }
    }
}
