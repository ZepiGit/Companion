//! The window titlebar: the brand mark, the patch pill and the
//! window controls, byte-equal to ui/index.html's `#window-titlebar`. The
//! buttons stay inert here: the web build has no window to control and the
//! desktop wiring (dioxus-desktop window API) follows with the desktop shell.

use dioxus::prelude::*;

fn on_window_control(id: &str) {
    // The web build and the SSR oracle have no window. The desktop exe does.
    #[cfg(windows)]
    crate::desktop::chrome::on_control(id);
    #[cfg(not(windows))]
    let _ = id;
}

#[component]
pub fn Titlebar() -> Element {
    rsx! {
        div {
            id: "window-titlebar",
            class: "window-titlebar",
            "data-tauri-drag-region": true,

            div {
                class: "window-titlebar-brand",
                "data-tauri-drag-region": true,
                img {
                    class: "window-titlebar-mark",
                    src: "assets/brand-mark.svg",
                    alt: "",
                    "data-tauri-drag-region": true,
                    "aria-hidden": true,
                    width: 14,
                    height: 14,
                }
                span {
                    class: "window-titlebar-title",
                    "data-tauri-drag-region": true,
                    "LOL COMPANION"
                }
            }

            // The patch pill sits in the titlebar, to the right of the window
            // buttons; the top bar belongs to the context. main.js
            // refreshPatchPill fills it from the loaded meta — the shell has
            // no meta yet, so it stays hidden.
            span { id: "patch-pill", class: "patch-pill", hidden: true }

            div {
                class: "window-controls",
                button {
                    id: "window-minimize",
                    class: "window-control",
                    "type": "button",
                    aria_label: "Minimize",
                    onclick: |_| on_window_control("window-minimize"),
                    title: "Minimize",
                    "data-i18n-aria": "window.minimize",
                    "data-i18n-title": "window.minimize",
                    svg {
                        view_box: "0 0 12 12",
                        fill: "none",
                        stroke: "currentColor",
                        stroke_width: "1.2",
                        stroke_linecap: "round",
                        "aria-hidden": true,
                        "focusable": "false",
                        path { d: "M2 6.5h8" }
                    }
                }
                button {
                    id: "window-maximize",
                    class: "window-control",
                    "type": "button",
                    aria_label: "Maximize",
                    onclick: |_| on_window_control("window-maximize"),
                    title: "Maximize",
                    "data-i18n-aria": "window.maximize",
                    "data-i18n-title": "window.maximize",
                    svg {
                        view_box: "0 0 12 12",
                        fill: "none",
                        stroke: "currentColor",
                        stroke_width: "1.2",
                        "aria-hidden": true,
                        "focusable": "false",
                        rect { x: "2.25", y: "2.25", width: "7.5", height: "7.5", rx: "0.5" }
                    }
                }
                button {
                    id: "window-close",
                    class: "window-control window-close",
                    "type": "button",
                    aria_label: "Close",
                    onclick: |_| on_window_control("window-close"),
                    title: "Close",
                    "data-i18n-aria": "window.close",
                    "data-i18n-title": "window.close",
                    svg {
                        view_box: "0 0 12 12",
                        fill: "none",
                        stroke: "currentColor",
                        stroke_width: "1.2",
                        stroke_linecap: "round",
                        "aria-hidden": true,
                        "focusable": "false",
                        path { d: "m2.5 2.5 7 7m0-7-7 7" }
                    }
                }
            }
        }
    }
}
