//! Desktop shell of the Windows exe (ticket 62).
//!
//! The pieces that decide anything — which URL the webview may open, where
//! the WebView2 profile and the persisted data live, whether a second start
//! is a new process, what closing the window does, which registry value the
//! autostart switch writes — are plain functions. The window, the tray and
//! the process live in the sibling modules and only call them.

mod autostart;
mod navigation;
mod overlay_life;
mod paths;
mod single_instance;
mod window;

pub use autostart::{
    boot_writes_registry, change_for, registry_value, stored_after_click, AutostartChange,
    RUN_KEY_NAME,
};
pub use navigation::{navigation_allowed, APP_ORIGIN, APP_SCHEME};
pub use overlay_life::{page_exits_on_host_eof, quit_ends_child, watch_child, ChildWatch};
pub use paths::{cache_dir, data_root, webview_data_dir};
pub use single_instance::{
    is_show_request, retry_show, second_start, InstanceRole, SHOW_ATTEMPTS, SHOW_MESSAGE,
};
pub use window::{close_action, restore_steps, CloseAction, ShowStep, MINIMIZE_TRAY_ON};

#[cfg(windows)]
pub mod backend;
#[cfg(windows)]
pub mod chrome;
#[cfg(windows)]
pub mod host;
#[cfg(windows)]
mod smoke;
mod tray;

#[cfg(windows)]
pub use smoke::smoke_exit_after;
pub use tray::{tray_action, TrayAction, MENU_QUIT, MENU_SHOW};
