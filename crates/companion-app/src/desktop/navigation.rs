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

/// The first segments the shell serves itself: the empty one (`dioxus://`),
/// `index.html` (Dioxus's own base URI, `protocol.rs` `BASE_URI`) and
/// `assets`, the prefix every asset in the app's markup uses
/// (`src: "assets/brand-mark.svg"`). Any other first segment names a host the
/// shell does not serve, so it stays refused.
const SHELL_HOSTS: [&str; 3] = ["", "index.html", "assets"];

/// `true` only for the shell's own origin and pages. The navigation handler
/// returns this to the webview: `true` navigates, `false` stays on the
/// current page.
///
/// The authority is checked, not just the scheme: `dioxus://evil.example/x`
/// has the shell's scheme but a host the shell does not serve.
///
/// Dioxus 0.7.10 opens `http:`, `https:` and `mailto:` in the system browser
/// before it asks this handler (`dioxus-desktop-0.7.10/src/webview.rs`). That
/// path is the documented deviation. The repository link does not use it: it
/// goes through `open_release`.
pub fn navigation_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(APP_ORIGIN) else {
        return false;
    };
    // A second `scheme://` inside the rest is not a page of this app.
    if rest.contains("://") {
        return false;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    SHELL_HOSTS.contains(&host)
}
