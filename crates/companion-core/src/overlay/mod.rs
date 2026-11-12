//! Overlay view models, ported from `ui/*.js`.
//!
//! Pure functions only: no I/O, no clock, no network. Time and randomness come
//! in as arguments. This module owns the models for tickets 16 and 17; ticket
//! 16 fills `item_diff`, `wards`, `inhibitors`, `relics` and `timers`, ticket
//! 17 fills the four modules declared below. Painting stays in the egui
//! process (tickets 30–37).

pub mod augments;
pub mod jungle_route;
pub mod jungler;
pub mod panels;
