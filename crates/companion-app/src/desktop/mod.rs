//! Desktop shell of the Windows exe (ticket 62).
//!
//! The pieces that decide anything — which URL the webview may open, where
//! the WebView2 profile and the persisted data live, whether a second start
//! is a new process, what closing the window does, which registry value the
//! autostart switch writes — are plain functions. The window, the tray and
//! the process live in the sibling modules and only call them.

mod autostart;
mod embedded_assets;
mod navigation;
mod overlay_child;
mod paths;
mod single_instance;
mod window;

pub use autostart::{registry_value, stored_after_click, AutostartChange, RUN_KEY_NAME};
pub use embedded_assets::{embedded_asset, EMBEDDED_ASSETS};
pub use navigation::{navigation_allowed, APP_ORIGIN};
pub use overlay_child::{overlay_process_wanted, respawn_pause};
pub use paths::{cache_dir, data_root, webview_data_dir};
pub use single_instance::{
    is_show_request, pipe_missing_or_busy, retry_show, second_start, win32_error_code,
    win32_io_error, InstanceRole, SHOW_ATTEMPTS, SHOW_MESSAGE,
};
pub use window::{
    boot_failure_text, close_action, quit_steps, restore_steps, CloseAction, QuitStep, ShowStep,
    MINIMIZE_TRAY_ON,
};

#[cfg(windows)]
pub mod backend;
#[cfg(windows)]
pub mod chrome;
#[cfg(windows)]
pub mod host;
pub mod index;
#[cfg(windows)]
mod smoke;
mod tray;

#[cfg(windows)]
pub use smoke::smoke_exit_after;
pub use tray::{tray_action, TrayAction, MENU_QUIT, MENU_SHOW};
