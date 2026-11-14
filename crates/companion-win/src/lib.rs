//! The Win32 layer of the overlay windows: the foreground hook, the topmost and
//! Alt-Tab hardening of our own windows, the fullscreen hint and the read-only
//! probes of the League game window. Window calls go through
//! [`OverlayWindows`], which the caller passes in through its `Handle`: the
//! shell's own window while the webview renderer paints, the overlay process's
//! window once it does.
//!
//! Windows only; the crate is empty on every other target.

#[cfg(windows)]
pub use companion_backend::overlay_windows::OverlayWindows;

#[cfg(windows)]
pub mod win_overlay;
