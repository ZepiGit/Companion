//! Backend services that do not need Tauri.
//!
//! Ticket 25 started the crate with the static-data loader (Data Dragon and
//! CommunityDragon) and the image cache. Ticket 40 moved the state, settings,
//! storage and lock helpers here; later tickets move LCU, live client and the
//! trackers. The crate does no windowing and no game access.

#![forbid(unsafe_code)]

pub mod backend;
pub mod events;
pub mod fetch;
pub mod image_cache;
pub mod lock_ext;
pub mod paths;
pub mod settings;
pub mod state;
pub mod static_data;
pub mod storage;
