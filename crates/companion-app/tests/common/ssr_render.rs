//! Rendering a component the way the renderers mount it: a rebuilt
//! `VirtualDom` passed to dioxus-ssr. Each SSR oracle test is its own crate
//! and includes this file as a module, like `dom_lines`.

#![allow(dead_code)]

use dioxus::prelude::*;

/// Renders the app (or a bare component) the way the renderers mount it: a
/// rebuilt `VirtualDom` passed to dioxus-ssr.
pub fn render<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let mut dom = VirtualDom::new_with_props(move |_| component(), ());
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// [`render`] with the embedded UI stylesheet cut out: its selectors name
/// the same classes and ids the assertions look for, so they would match
/// text that is no markup.
pub fn render_without_style<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let html = render(component);
    match (html.find("<style"), html.find("</style>")) {
        (Some(start), Some(end)) if start < end => {
            format!("{}{}", &html[..start], &html[end + "</style>".len()..])
        }
        _ => html,
    }
}
