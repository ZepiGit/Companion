//! Augment contracts, parsers, and image analysis. Kept apart so they can be tested without game access.
//! `augment_capture` is the only module that captures windows (read-only).
#[cfg(windows)]
pub mod augment_capture;
pub mod augment_selection;
#[path = "shims/augment_tiers.rs"]
pub mod augment_tiers;
#[path = "shims/augment_vision.rs"]
pub mod augment_vision;
pub mod jungle_capture;
pub mod jungle_estimator;
pub mod jungle_map;
pub mod jungle_objectives;
pub mod jungle_vision;
pub mod relic_vision;
