//! Augment-Verträge, Parser und Bildanalyse; ohne Spielzugriff separat testbar.
//! `augment_capture` ist die einzige Stelle mit Fensteraufnahme (read-only).
#[cfg(windows)]
pub mod augment_capture;
pub mod augment_selection;
pub mod augment_tiers;
pub mod augment_vision;
pub mod jungle_capture;
pub mod jungle_estimator;
pub mod jungle_map;
pub mod jungle_objectives;
pub mod jungle_route;
pub mod jungle_vision;
pub mod relic_vision;
