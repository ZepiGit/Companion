//! Dioxus shell spike (Ticket 09): renders the real Companion window chrome
//! (titlebar with window controls) plus a `<main>` placeholder.
//!
//! The component is renderer-agnostic so it can be server-side rendered in
//! tests, mounted by `dioxus-web` in the web build and by `dioxus-desktop`
//! in the Windows exe. The ids and classes are the contract with the existing
//! UI (ui/index.html): window-chrome.js and the Playwright specs key on them.

use dioxus::prelude::*;

/// The stylesheets of the real UI, embedded into the shell as one `<style>`
/// element. ui/index.html links them as separate files; the spike has no asset
/// pipeline, so they are compiled in via include_str!. ui/ itself stays
/// untouched. Order follows the ticket (tokens, themes, terminal, style); it is
/// cascade-neutral for the terminal theme because every themes/terminal rule
/// outranks the style.css base by specificity.
const SHELL_CSS: &str = concat!(
    include_str!("../../../ui/tokens.css"),
    include_str!("../../../ui/themes.css"),
    include_str!("../../../ui/terminal.css"),
    include_str!("../../../ui/style.css"),
);

#[component]
pub fn App() -> Element {
    rsx! {
        // Shell root: carries data-theme like <html data-theme="terminal"> in
        // ui/index.html. The real <html> attributes are set by the platform
        // entry points (index.html / with_custom_index), because CSS uses
        // :root[data-theme="terminal"] selectors.
        div {
            class: "companion-root",
            "data-theme": "terminal",

            style { dangerous_inner_html: SHELL_CSS }

            div {
                id: "window-titlebar",
                class: "window-titlebar",

                // The brand mark image is omitted on purpose: the spike has no
                // asset pipeline (manganis), and the title text carries the
                // brand. Revisit in the app-shell ticket.
                div {
                    class: "window-titlebar-brand",
                    span { class: "window-titlebar-title", "LOL COMPANION" }
                }

                // Patch pill sits in the titlebar, to the right of the window
                // buttons, hidden until a patch is known — as in ui/index.html.
                span { id: "patch-pill", class: "patch-pill", hidden: true }

                div {
                    class: "window-controls",
                    button {
                        id: "window-minimize",
                        class: "window-control",
                        "type": "button",
                        aria_label: "Minimize",
                        title: "Minimize",
                        svg {
                            view_box: "0 0 12 12",
                            fill: "none",
                            stroke: "currentColor",
                            stroke_width: "1.2",
                            stroke_linecap: "round",
                            "aria-hidden": true,
                            path { d: "M2 6.5h8" }
                        }
                    }
                    button {
                        id: "window-maximize",
                        class: "window-control",
                        "type": "button",
                        aria_label: "Maximize",
                        title: "Maximize",
                        svg {
                            view_box: "0 0 12 12",
                            fill: "none",
                            stroke: "currentColor",
                            stroke_width: "1.2",
                            "aria-hidden": true,
                            rect { x: "2.25", y: "2.25", width: "7.5", height: "7.5", rx: "0.5" }
                        }
                    }
                    button {
                        id: "window-close",
                        class: "window-control window-close",
                        "type": "button",
                        aria_label: "Close",
                        title: "Close",
                        svg {
                            view_box: "0 0 12 12",
                            fill: "none",
                            stroke: "currentColor",
                            stroke_width: "1.2",
                            stroke_linecap: "round",
                            "aria-hidden": true,
                            path { d: "m2.5 2.5 7 7m0-7-7 7" }
                        }
                    }
                }
            }

            main { id: "main", "Companion next" }
        }
    }
}
