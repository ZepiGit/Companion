//! Augment contracts, parsers, and image analysis for the diagnostic examples.
//! The modules live in `companion-backend`; these re-exports keep the paths the
//! examples use. `augment_capture` is the only module that captures windows
//! (read-only).
#[cfg(windows)]
pub use companion_backend::augment_capture;
pub use companion_backend::{
    augment_selection, augment_tiers, augment_vision, jungle_capture, jungle_estimator, jungle_map,
    jungle_objectives, jungle_vision, relic_vision,
};
