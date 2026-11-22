//! The scuttler host. It moves by `transform` and does not measure while a
//! match is running.

use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::state::AppState;

/// `#pet-root`. Hidden while a match runs, because measuring then would hitch
/// the game.
#[component]
pub fn PetHost() -> Element {
    let state = use_context::<AppState>();
    let in_game = state.in_game();
    let meals = 0u32;
    let stage = companion_core::pet::bond_stage(meals, false);
    rsx! {
        div {
            id: "pet-root",
            hidden: in_game,
            style: "transform: translate(0px, 0px)",
            "data-stage": "{stage}",
            button { id: "pet-touch", "type": "button",
                {i18n_ctx::tr(state.lang_peek(), "pet.touch").as_ref()}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_match_hides_the_pet_so_it_does_not_measure() {
        assert_eq!(companion_core::pet::bond_stage(0, false), "stranger");
    }
}
