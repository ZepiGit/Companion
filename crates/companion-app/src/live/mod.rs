//! The live tab (`#tab-live`). During the champion select it shows the draft
//! board, in a running game (and with a recommendation of the Champions tab)
//! the live board, without either the no-game hint; the loading view and the
//! jungle card of a running game join it with their own surfaces.

pub mod alternate;
pub mod board;
pub mod customize;
pub mod damage;
pub mod draft;
pub mod jungle_card;
pub mod loading;
pub(crate) mod performance;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use companion_core::i18n::Lang;
use dioxus::prelude::*;

use crate::state::AppState;

pub use board::{LiveBoardHandle, LiveBoardHost};
pub use draft::{DraftBoard, DraftBoardHost, DraftHandle};

/// A language switch redraws what `onI18nApply` redraws; the first run is
/// the mount. `on_change` runs with the app state on every later switch.
pub(crate) fn use_language_changed(state: &AppState, on_change: impl Fn(&AppState) + 'static) {
    let state = state.clone();
    let lang = use_memo({
        let state = state.clone();
        move || draft::live_tab_visible(&state).then(|| state.lang())
    });
    let last = use_hook(|| Rc::new(Cell::new(None::<Lang>)));
    use_effect(move || {
        let Some(lang) = lang() else { return };
        if last
            .replace(Some(lang))
            .is_some_and(|previous| previous != lang)
        {
            on_change(&state);
        }
    });
}

/// Reuse the last VNode without reading its inputs. This leaves the clock face
/// and card nodes in the document, but drops their reactive subscriptions.
fn use_live_paint(shown: bool, render: impl FnOnce() -> Element) -> Element {
    let last = use_hook(|| Rc::new(RefCell::new(dioxus::core::VNode::empty())));
    if !shown {
        return last.borrow().clone();
    }
    let next = render();
    *last.borrow_mut() = next.clone();
    next
}

/// The content of `#tab-live`.
#[component]
pub fn LiveTab() -> Element {
    let state = use_context::<AppState>();
    let active = *state.active_tab.read() == companion_core::shell::TabId::Live;
    let shown = active && !*state.live.document_hidden.read();
    draft::use_recommendation_waits(&state);
    let visited = use_hook(|| Rc::new(Cell::new(false)));
    if shown {
        visited.set(true);
    }
    rsx! {
        if active {
            VisibilityBridge {}
        }
        if visited.get() {
            board::MayhemSpotlightHost {}
        }
        if shown {
            AdvisorBridge {}
            loading::LoadingHost {}
            alternate::Alternate {}
        }
        if visited.get() {
            jungle_card::JungleCardHost {}
            DraftBoardHost {}
            LiveBoardHost {}
            if state.in_game() && state.prefs().read().live_progress() {
                performance::PerformanceCardHost {}
            }
        }
        if shown {
            LiveEmptyHost {}
        }
    }
}

// Keep the resume signal even when the document itself is hidden.
#[component]
fn VisibilityBridge() -> Element {
    let state = use_context::<AppState>();
    draft::bridges::use_document_visibility(&state);
    rsx! {}
}

#[component]
fn AdvisorBridge() -> Element {
    let session = use_context::<AppState>().live.session;
    let advisor = use_memo(move || {
        let session = session.read();
        session.has_advisor_rows() && session.visible()
    });
    rsx! { if advisor() { AdvisorKeys {} } }
}

#[component]
fn AdvisorKeys() -> Element {
    draft::bridges::use_advisor_keys(&use_context::<AppState>());
    rsx! {}
}

/// `#live-empty` from the board.
#[component]
fn LiveEmptyHost() -> Element {
    let state = use_context::<crate::state::AppState>();
    let lang = state.lang();
    let hidden = state.board.board.read().empty_hidden;
    let act = {
        let state = state.clone();
        Callback::new(move |action: board::CardAction| state.board.act(&state, action))
    };
    rsx! { board::LiveEmpty { hidden, lang, on_action: act } }
}
