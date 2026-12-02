//! The window titlebar: the brand mark, the patch pill and the
//! window controls, byte-equal to ui/index.html's `#window-titlebar`. The
//! buttons are wired on Windows through `desktop::chrome`; the web build and
//! the SSR oracle have no window, so the handlers are no-ops there.

use dioxus::prelude::*;

fn on_window_control(id: &str, tray_on: bool) {
    // The web build and the SSR oracle have no window. The desktop exe does.
    // `tray_on` is the live `minimizeTray_v1` from this render, not a value
    // captured when the handler was first built.
    #[cfg(windows)]
    crate::desktop::chrome::on_control(id, tray_on);
    #[cfg(not(windows))]
    let _ = (id, tray_on);
}

fn on_titlebar_drag() {
    // data-tauri-drag-region is a Tauri attribute. Dioxus does not read it,
    // so the desktop shell starts the native drag itself. The buttons keep
    // their own clicks.
    #[cfg(windows)]
    dioxus::desktop::window().drag();
}

#[component]
pub fn Titlebar() -> Element {
    let state = use_context::<crate::state::AppState>();
    let tray_on = state
        .prefs()
        .read()
        .get(companion_core::prefs::keys::MINIMIZE_TRAY_V1)
        == Some("1");
    // The labels are rendered, not applied by a script: the old `applyI18n`
    // pass that evaluated the `data-i18n-*` markers died with the JS UI, so
    // the literals here were the only thing a screen reader ever got.
    let lang = state.lang();
    let minimize = crate::i18n_ctx::tr(lang, "window.minimize").to_string();
    let maximize = crate::i18n_ctx::tr(lang, "window.maximize").to_string();
    let close = crate::i18n_ctx::tr(lang, "window.close").to_string();
    rsx! {
        div {
            id: "window-titlebar",
            class: "window-titlebar",
            "data-tauri-drag-region": true,
            onmousedown: move |_| on_titlebar_drag(),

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
                    aria_label: "{minimize}",
                    onmousedown: |event| event.stop_propagation(),
                    onclick: move |_| on_window_control("window-minimize", tray_on),
                    title: "{minimize}",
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
                    aria_label: "{maximize}",
                    onmousedown: |event| event.stop_propagation(),
                    onclick: move |_| on_window_control("window-maximize", tray_on),
                    title: "{maximize}",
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
                    aria_label: "{close}",
                    onmousedown: |event| event.stop_propagation(),
                    onclick: move |_| on_window_control("window-close", tray_on),
                    title: "{close}",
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
