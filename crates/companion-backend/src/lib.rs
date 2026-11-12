//! Backend services that do not need Tauri.
//!
//! Ticket 25 starts the crate with the static-data loader (Data Dragon and
//! CommunityDragon) and the image cache. Later tickets move LCU, live client
//! and the trackers here. The crate does no windowing and no game access.

#![forbid(unsafe_code)]

pub mod fetch;
pub mod image_cache;
pub mod static_data;
