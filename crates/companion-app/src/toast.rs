//! The dashboard toast: `#dashboard-toast` of ui/index.html sits outside the
//! app shell and announces transient messages via role=status
//! (`showDashboardToast`). One slot for every surface: a new message replaces
//! the old one and its five-second timer, and the live board's layout
//! changes carry an "Undo" button.

use companion_core::i18n::Lang;
use companion_core::live_board::Toast as ToastModel;
use dioxus::core::spawn_forever;
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::remount::Remount;
use crate::state::AppState;

/// How long a toast stays.
const TOAST_MS: u64 = 5000;

/// The toast of the shell, from the app state.
#[component]
pub(crate) fn Toast() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let toast = state.toast.read().clone();
    let undo = {
        let state = state.clone();
        Callback::new(move |_: ()| {
            let mut toast = state.toast;
            toast.write().hidden = true;
            state.board.undo(&state);
        })
    };
    rsx! {
        ToastView { toast, lang, on_undo: undo }
    }
}

/// `#dashboard-toast` as a toast model says: the message and, for a layout
/// change, the undo button. Every toast builds its content anew.
#[component]
pub fn ToastView(toast: ToastModel, lang: Lang, on_undo: Callback<()>) -> Element {
    rsx! {
        div { id: "dashboard-toast", class: "dashboard-toast", role: "status", "aria-live": "polite", hidden: toast.hidden,
            if let Some(key) = toast.key {
                Remount { epoch: toast.generation,
                    span { class: "dashboard-toast-msg", "data-i18n": key, {i18n_ctx::tr(lang, key).as_ref()} }
                    if toast.undo {
                        button {
                            class: "mini",
                            "data-i18n": "ui.undo",
                            onclick: move |_| on_undo.call(()),
                            {i18n_ctx::tr(lang, "ui.undo").as_ref()}
                        }
                    }
                }
            }
        }
    }
}

/// `showDashboardToast(key, withUndo)`: the message shows for five seconds.
/// `on_expired` runs when this toast's own timer ran out.
pub(crate) fn show(
    state: &AppState,
    key: &'static str,
    undo: bool,
    on_expired: Option<Box<dyn FnOnce()>>,
) {
    let mut toast = state.toast;
    let generation = {
        let mut model = toast.write();
        model.key = Some(key);
        model.undo = undo;
        model.hidden = false;
        model.generation += 1;
        model.generation
    };
    spawn_forever(async move {
        crate::image::sleep_ms(TOAST_MS).await;
        if toast.peek().generation == generation {
            toast.write().hidden = true;
            if let Some(expired) = on_expired {
                expired();
            }
        }
    });
}
