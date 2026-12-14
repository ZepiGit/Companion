//! Pure logic and view models for the companion, ported from `ui/*.js`.
//!
//! Goldens: `tests/golden/` holds the behaviour recorded from the old JS
//! (the recorder is gone with the JS; the files are frozen); the integration
//! tests pin the Rust ports to those files. This crate does no I/O, owns no
//! clock and no network.

#![forbid(unsafe_code)]

pub mod assets_url;
pub mod build;
pub mod builds_model;
pub mod catalog_loads;
pub mod champs_model;
pub mod context;
pub mod draft;
pub mod draft_board;
pub mod format;
pub mod i18n;
pub mod item_status;
pub mod items;
pub(crate) mod js_value;
pub use js_value::{js_round, truthy};
pub mod layout;
pub mod live_board;
pub mod meta_chain;
pub mod minimap;
pub mod notes;
pub mod overlay;
pub mod overlay_cards;
pub mod overlay_control;
pub mod patch;
pub mod patch_impact;
pub mod pet;
pub mod prefs;
pub mod profile;
pub mod profile_collection;
pub mod profile_history;
pub mod profile_overview;
pub mod profile_pool;
pub mod rec_model;
pub mod relative_time;
pub mod rune_trees;
pub mod scoreboard;
pub mod sequence;
pub mod settings_model;
pub mod shell;
pub mod trends;
