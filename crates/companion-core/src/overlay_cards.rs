//! The overlay cards of the settings page, ported from ui/overlay-cards.js:
//! the card registry, the previews and the state machines behind the master
//! switch, the card switches, the hold rows, the hotkeys, the loading-screen
//! card, the heal-relic card and the jungle tracker settings.
//!
//! Everything is pure: decisions go in as values, the intents to write
//! storage or call a command come back as values. The golden oracle
//! (`tools/oracle/cases/overlay_cards.mjs`) records the behaviour of the
//! running script and the tests in `tests/overlay_cards.rs` replay it.

pub mod card;
pub mod control;
pub mod hold;
pub mod illustration;
pub mod jungle;
pub mod loadscreen;
pub mod model;
pub mod native;
pub mod preflight;
pub mod preview;
pub mod registry;
pub mod relic;

/// Whether a stored JSON text does not parse. The page removes such a value
/// on the first read (`LolData.readJSON`) and carries on with the default.
pub fn is_corrupt_json(stored: Option<&str>) -> bool {
    stored.is_some_and(|text| serde_json::from_str::<serde_json::Value>(text).is_err())
}
