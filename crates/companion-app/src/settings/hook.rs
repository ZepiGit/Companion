//! Test hook of the web build: a global `AppStorage` with `getItem`, kept in
//! step with the storage mirror. The Live Suite specs read the old UI's
//! `AppStorage` global to prove what was persisted; the Dioxus build has no
//! such global, so the web build publishes the same read surface. The desktop
//! build has no page scripts reading it and skips the mirror.

#[cfg(target_arch = "wasm32")]
use dioxus::prelude::*;

use crate::state::AppState;

/// Mirrors the store into `window.AppStorage` after every change.
pub fn use_storage_hook(state: &AppState) {
    #[cfg(target_arch = "wasm32")]
    {
        let prefs = state.prefs();
        use_effect(move || {
            let entries: serde_json::Map<String, serde_json::Value> = prefs
                .read()
                .entries()
                .map(|(key, value)| (key.to_owned(), serde_json::Value::String(value.to_owned())))
                .collect();
            let script = format!(
                "window.__companionStore = {}; \
                 window.AppStorage = window.AppStorage || {{ getItem: (key) => \
                 Object.prototype.hasOwnProperty.call(window.__companionStore, key) \
                 ? window.__companionStore[key] : null }};",
                serde_json::Value::Object(entries)
            );
            // Dispatched right away: the specs read the hook as soon as the
            // visible state changed.
            let _ = dioxus::document::eval(&script);
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = state;
    }
}
