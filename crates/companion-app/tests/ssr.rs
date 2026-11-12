//! SSR oracle for the Dioxus shell (Ticket 09).
//!
//! The window chrome ids are the contract with the existing UI (ui/index.html):
//! window-chrome.js and the Playwright specs key on them, so the Dioxus shell
//! must render the same ones.

use companion_app::App;
use dioxus::prelude::*;

#[test]
fn ssr_renders_the_window_chrome_ids() {
    // dioxus-ssr 0.7 renders a rebuilt VirtualDom (render_element is the rsx
    // convenience variant); VirtualDom::new + rebuild_in_place mirrors what the
    // renderers do before painting.
    let mut dom = VirtualDom::new(App);
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);

    assert!(
        html.contains(r#"id="window-titlebar""#),
        "missing #window-titlebar in SSR output: {html}"
    );
    assert!(
        html.contains(r#"id="window-close""#),
        "missing #window-close in SSR output: {html}"
    );
}
