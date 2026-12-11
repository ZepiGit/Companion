//! The live tab (`#tab-live`). During the champion select it shows the draft
//! board, in a running game (and with a recommendation of the Champions tab)
//! the live board, without either the no-game hint; the loading view and the
//! jungle card of a running game join it with their own surfaces.

pub mod board;
pub mod customize;
pub mod draft;
pub mod jungle_card;
pub mod loading;

use std::cell::Cell;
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
        move || state.lang()
    });
    let last = use_hook(|| Rc::new(Cell::new(None::<Lang>)));
    use_effect(move || {
        let lang = lang();
        if last
            .replace(Some(lang))
            .is_some_and(|previous| previous != lang)
        {
            on_change(&state);
        }
    });
}

/// The content of `#tab-live`.
#[component]
pub fn LiveTab() -> Element {
    rsx! {
        loading::LoadingHost {}
        jungle_card::JungleCardHost {}
        DraftBoardHost {}
        LiveBoardHost {}
        LiveEmptyHost {}
    }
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
    rsx! {
        board::LiveEmpty { hidden, lang, on_action: act }
    }
}
