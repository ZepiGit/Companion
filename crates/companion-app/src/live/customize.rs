//! The customize drawer (`#customize-drawer` of ui/index.html) and the
//! customize button of the topbar: the edit mode of the live board, the
//! hidden widgets with their "Add", the close button. The drawer's entries
//! are built anew whenever the old page rebuilt them (`applyLayoutOrder`);
//! their labels keep the language of that moment, the buttons follow the
//! language like their `data-i18n`.

use companion_core::i18n::Lang;
use companion_core::live_board::Dashboard;
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::live::board::{CardAction, LiveBoardHandle};
use crate::remount::Remount;
use crate::state::AppState;

/// The drawer of the shell, from the board.
#[component]
pub fn CustomizeDrawer() -> Element {
    let state = use_context::<AppState>();
    let open = use_memo(move || {
        super::draft::live_tab_visible(&state) && state.board.board.read().dashboard.drawer_open
    });
    rsx! { if open() { OpenDrawer {} } }
}

#[component]
fn OpenDrawer() -> Element {
    let state = use_context::<AppState>();
    super::board::bridges::use_customize_bridge(&state);
    use_drop({
        let state = state.clone();
        move || {
            if state.board.board.peek().dashboard.dragging.is_some() {
                state.board.drag_end(&state);
            }
        }
    });
    let lang = state.lang();
    let dashboard = state.board.board.read().dashboard.clone();
    let close = {
        let state = state.clone();
        Callback::new(move |_: ()| state.board.close_drawer(&state))
    };
    let act = LiveBoardHandle::act_callback(state.clone());
    let progress = state.prefs().read().live_progress();
    let toggle = Callback::new(move |enabled: bool| {
        state.store_set(
            companion_core::prefs::keys::LIVE_PROGRESS_V1,
            if enabled { "1" } else { "0" },
        );
    });
    rsx! {
        DrawerView { dashboard, lang, on_close: close, on_action: act, progress, on_progress: toggle }
    }
}

/// `#customize-drawer` as the dashboard says.
#[component]
pub fn DrawerView(
    dashboard: Dashboard,
    lang: Lang,
    on_close: Callback<()>,
    on_action: EventHandler<CardAction>,
    #[props(default)] progress: bool,
    on_progress: Option<Callback<bool>>,
) -> Element {
    let close_label = i18n_ctx::tr(lang, "customize.closeDrawer").into_owned();
    rsx! {
        div {
            id: "customize-drawer",
            class: if dashboard.drawer_open { "customize-drawer open" } else { "customize-drawer" },
            role: "dialog",
            "aria-modal": "true",
            "aria-labelledby": "drawer-title",
            hidden: !dashboard.drawer_open,
            div { class: "drawer-header",
                h3 { id: "drawer-title", "data-i18n": "customize.drawerTitle", {i18n_ctx::tr(lang, "customize.drawerTitle").as_ref()} }
                button {
                    id: "close-drawer-btn",
                    class: "mini danger",
                    "data-i18n": "common.close",
                    "data-i18n-aria": "customize.closeDrawer",
                    "aria-label": "{close_label}",
                    onclick: move |_| on_close.call(()),
                    {i18n_ctx::tr(lang, "common.close").as_ref()}
                }
            }
            p { class: "settings-hint", "data-i18n": "customize.drawerHint", {i18n_ctx::tr(lang, "customize.drawerHint").as_ref()} }
            if let Some(toggle) = on_progress {
                label { class: "customize-progress switch-row",
                    input {
                        id: "customize-progress-toggle", r#type: "checkbox", role: "switch",
                        checked: progress,
                        aria_label: i18n_ctx::tr(
                            lang,
                            if progress { "customize.progress.on" } else { "customize.progress.off" },
                        ).as_ref(),
                        onchange: move |event| toggle.call(event.checked()),
                    }
                    span { {i18n_ctx::tr(lang, "customize.progress").as_ref()} }
                }
            }
            div { id: "drawer-widgets", class: "drawer-widgets", role: "list", "aria-label": "Hidden dashboard widgets",
                Remount { epoch: dashboard.drawer_epoch,
                    for widget in dashboard.widgets.clone() {
                        div { class: "drawer-widget", "data-id": "{widget.id}",
                            "{widget.label}"
                            button {
                                class: "mini",
                                "data-i18n": "customize.addWidget",
                                onclick: {
                                    let id = widget.id.clone();
                                    move |_| on_action.call(CardAction::Restore(id.clone()))
                                },
                                {i18n_ctx::tr(lang, "customize.addWidget").as_ref()}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `#customize-btn`: its label and `aria-pressed` as the last sync of the
/// edit mode left them; hidden outside the live tab.
#[component]
pub fn CustomizeButton(
    key_name: &'static str,
    pressed: bool,
    hidden: bool,
    lang: Lang,
    on_click: Callback<()>,
) -> Element {
    rsx! {
        button {
            id: "customize-btn",
            class: "mini",
            "data-mode": "both",
            "data-i18n": key_name,
            title: "Customize dashboard layout - drag widgets to reorder, hide unwanted sections",
            aria_label: "Customize dashboard layout",
            aria_pressed: if pressed { "true" } else { "false" },
            hidden,
            onclick: move |_| on_click.call(()),
            {i18n_ctx::tr(lang, key_name).as_ref()}
        }
    }
}
