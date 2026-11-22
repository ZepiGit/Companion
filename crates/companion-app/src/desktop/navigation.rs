//! Which URLs the webview may navigate to.
//!
//! The desktop shell loads its own UI from one origin (`dioxus://`). Anything
//! else — a release page, a link inside a card — must not replace that page.
//! Those open only through the `open_release` command, which is the one place
//! that starts the system browser.

/// The origin the desktop shell serves its own UI from. Dioxus 0.7 loads the
/// custom index and the asset protocol under this scheme.
pub const APP_SCHEME: &str = "dioxus://";

/// The one origin the webview may navigate to. Dioxus also serves
/// `http://dioxus.` and `https://dioxus.`; those are not this app's pages.
pub const APP_ORIGIN: &str = "dioxus://";

/// `true` only for the shell's own origin. The navigation handler returns this
/// to the webview: `true` navigates, `false` stays on the current page.
///
/// Dioxus 0.7.10 opens `http:`, `https:` and `mailto:` in the system browser
/// before it asks this handler (`dioxus-desktop-0.7.10/src/webview.rs`). That
/// path is the documented deviation. The repository link does not use it: it
/// goes through `open_release`.
pub fn navigation_allowed(url: &str) -> bool {
    let rest = url.strip_prefix(APP_ORIGIN);
    match rest {
        Some(rest) => !rest.contains("://"),
        None => false,
    }
}
