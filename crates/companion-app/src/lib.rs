//! Dioxus app shell: the Companion main window — titlebar, tab
//! rail, topbar and the six tab hulls — built from renderer-agnostic
//! components. The web build talks to `tools/preview/mock-bootstrap.js` through
//! [`backend_web::WebMockBackend`], so the Live Suite runs against it; the
//! shell's decisions (routing, banner line, autoscale) live as view models in
//! `companion-core::shell` and the storage mirror is `companion_core::prefs`.

pub mod app;
pub mod backend_web;
pub mod builds;
pub mod champs;
pub mod data;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
#[cfg(test)]
mod dom_tests;
pub mod i18n_ctx;
pub mod image;
pub mod live;
pub mod onboarding;
pub mod patch;
pub mod pet;
pub mod profile;
pub mod remount;
pub mod router;
pub mod settings;
pub mod state;
pub(crate) mod state_card;
pub mod theme;
pub mod titlebar;
pub mod toast;
pub mod topbar;
pub(crate) mod write_queue;

pub use app::{App, AppWithState, SharedState};
pub use state::AppState;
// Test scaffolding: the SSR oracle renders cards through the re-export;
// the shipped build reaches the component through the crate module.
#[cfg(any(test, feature = "test-support"))]
pub use state_card::StateCard;
