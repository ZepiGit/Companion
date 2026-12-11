//! Backend services for the in-process backend and its hosts: the
//! static-data loader (Data Dragon and CommunityDragon), the image cache,
//! state, settings and
//! storage, the LCU and live client with the game watcher, the trackers with
//! their vision and capture modules, `game.cfg`, the hold-key poller, the
//! update check, the native overlay bridge and the overlay window logic.
//! Windows-only modules sit behind `cfg(windows)`; they are the only ones that
//! make Win32 calls, so `unsafe` is forbidden on every other target.

#![cfg_attr(not(windows), forbid(unsafe_code))]

/// Filter directive for this crate's diagnostics. `tracing` targets default to
/// the module path, so everything that moved here logs under
/// `companion_backend::…`; a shell filter that only names its own crate would
/// silently drop those lines. Info is the level the same code had as part of
/// the shell; `game_config` stays at warn as it was (`lol_companion::game_config`),
/// because the cached `game.cfg` read logs at info on every live tick.
pub const LOG_DIRECTIVE: &str = "companion_backend=info,companion_backend::game_config=warn";

#[cfg(windows)]
pub mod augment_capture;
pub mod augment_catalog;
#[cfg(windows)]
pub mod augment_overlay;
pub mod augment_picks;
pub mod augment_provider;
pub mod augment_selection;
pub mod augment_tiers;
pub mod augment_vision;
pub mod backend;
pub mod command_args;
pub mod data_dragon;
pub mod draft_intel;
pub mod events;
pub mod fetch;
pub mod game_config;
pub mod game_context;
pub mod game_watcher;
#[cfg(windows)]
pub mod hold_keys;
pub mod host;
// Factory for the external HTTP clients; local_http stays separate.
mod http;
pub mod image_cache;
pub mod inproc;
pub mod jungle_capture;
pub mod jungle_estimator;
pub mod jungle_map;
pub mod jungle_objectives;
pub mod jungle_route;
// The capture observer is Windows-only; elsewhere its helpers and imports are
// unused and its fallback sits after the tests, and the module stays compiled
// for its tests.
#[cfg_attr(
    not(windows),
    allow(dead_code, unused_imports, clippy::items_after_test_module)
)]
pub mod jungle_tracker;
pub mod jungle_vision;
pub mod lcu_client;
pub mod live_client;
pub mod loadscreen_manager;
pub mod local_http;
pub mod lock_ext;
pub mod lolalytics_direct;
pub mod match_history;
pub mod mayhem;
pub mod mobalytics_direct;
#[cfg(windows)]
pub mod native_overlay_bridge;
pub mod overlay_window;
pub mod overlay_windows;
pub mod paths;
pub mod pick_advisor;
pub mod profile_parser;
pub mod recommendations;
// Same as `jungle_tracker`: the observer that uses the helpers is Windows-only.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod relic_tracker;
pub mod relic_vision;
pub mod riot_api;
pub mod scoreboard_probe;
pub mod season_archive;
pub mod settings;
pub mod shell_commands;
pub mod startup;
pub mod state;
pub mod static_data;
pub mod storage;
pub mod updates;
pub mod url;

pub use inproc::InProcBackend;
