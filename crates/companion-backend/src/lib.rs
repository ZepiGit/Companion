//! Backend services that do not need Tauri.
//!
//! Ticket 25 started the crate with the static-data loader (Data Dragon and
//! CommunityDragon) and the image cache. Ticket 40 moved the state, settings,
//! storage and lock helpers here; later tickets move LCU, live client and the
//! trackers. The crate does no windowing and no game access.

#![forbid(unsafe_code)]

/// Filter directive for this crate's diagnostics. `tracing` targets default to
/// the module path, so everything that moved here logs under
/// `companion_backend::…`; a shell filter that only names its own crate would
/// silently drop those lines. Info is the level the same code had as part of
/// the shell.
pub const LOG_DIRECTIVE: &str = "companion_backend=info";

pub mod augment_catalog;
pub mod augment_picks;
pub mod augment_provider;
pub mod augment_tiers;
pub mod augment_vision;
pub mod backend;
pub mod data_dragon;
pub mod draft_intel;
pub mod events;
pub mod fetch;
pub mod game_context;
pub mod game_watcher;
pub mod host;
pub mod image_cache;
pub mod jungle_route;
pub mod lcu_client;
pub mod live_client;
pub mod loadscreen_manager;
pub mod local_http;
pub mod lock_ext;
pub mod lolalytics_direct;
pub mod match_history;
pub mod mayhem;
pub mod mobalytics_direct;
pub mod paths;
pub mod pick_advisor;
pub mod profile_parser;
pub mod recommendations;
pub mod riot_api;
pub mod season_archive;
pub mod settings;
pub mod state;
pub mod static_data;
pub mod storage;
pub mod url;
