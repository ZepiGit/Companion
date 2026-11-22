//! Which URLs the webview may navigate to.
//!
//! The desktop shell loads its own UI from one origin (`dioxus://`). Anything
//! else — a release page, a link inside a card — must not replace that page.
//! Those open only through the `open_release` command, which is the one place
//! that starts the system browser.

/// The origin the desktop shell serves its own UI from. Dioxus 0.7 loads the
/// custom index and the asset protocol under this scheme.
pub const APP_SCHEME: &str = "dioxus://";

/// `true` only for the shell's own pages. The navigation handler returns this
/// to the webview: `true` navigates, `false` stays on the current page.
pub fn navigation_allowed(url: &str) -> bool {
    url.starts_with(APP_SCHEME)
}
