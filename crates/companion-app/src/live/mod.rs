//! The live tab (`#tab-live`). During the champion select it shows the draft
//! board; the live board, the loading view and the jungle card of a running
//! game join it with their own surfaces.

pub mod draft;

use dioxus::prelude::*;

pub use draft::{DraftBoard, DraftBoardHost, DraftHandle};

/// The content of `#tab-live`.
#[component]
pub fn LiveTab() -> Element {
    rsx! {
        DraftBoardHost {}
    }
}
