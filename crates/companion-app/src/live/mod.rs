//! The live tab (`#tab-live`). During the champion select it shows the draft
//! board, in a running game (and with a recommendation of the Champions tab)
//! the live board, without either the no-game hint; the loading view and the
//! jungle card of a running game join it with their own surfaces.

pub mod augments;
pub mod board;
pub mod customize;
pub mod draft;
pub mod jungle_card;
pub mod loading;

use dioxus::prelude::*;

pub use board::{LiveBoardHandle, LiveBoardHost};
pub use draft::{DraftBoard, DraftBoardHost, DraftHandle};

/// The content of `#tab-live`.
#[component]
pub fn LiveTab() -> Element {
    rsx! {
        loading::LoadingHost {}
        jungle_card::JungleCardHost {}
        augments::AugmentHost {}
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
