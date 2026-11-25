//! Test hook of the web build: a global `AppStorage` with `getItem` and
//! `setItem`, kept in step with the storage mirror. The Live Suite specs read
//! and write the old UI's `AppStorage` global (`pet-bond.spec.js` injects
//! `petBond_v1` into the `pet.js` response before the script runs). The
//! desktop build has no page scripts reading it and skips the mirror.
//!
//! `setItem` writes the mirror at once. The queued `storage_set` follows
//! through `window.__companionWrite`, which the shell installs once. A spec
//! that replaces `AppStorage` before the first mirror still keeps its own
//! object: the assignment only fills a missing global.

#[cfg(target_arch = "wasm32")]
use dioxus::prelude::*;

use crate::state::AppState;

/// Mirrors the store into `window.AppStorage` after every change, and keeps
/// one receiver for `setItem` for the life of the page.
pub fn use_storage_hook(state: &AppState) {
    #[cfg(target_arch = "wasm32")]
    {
        let prefs = state.prefs();
        let writer = state.clone();
        use_hook(move || {
            spawn(async move {
                // Stays open: pet.js and the specs call setItem after boot.
                let mut eval = dioxus::document::eval(
                    r#"window.__companionWriteInstalled = true;
                       window.__companionWrite = (key, value) => dioxus.send({ key, value });"#,
                );
                while let Ok(value) = eval.recv::<serde_json::Value>().await {
                    let Some(key) = value.get("key").and_then(|item| item.as_str()) else {
                        continue;
                    };
                    let Some(stored) = value.get("value").and_then(|item| item.as_str()) else {
                        continue;
                    };
                    writer.store_set(key, stored);
                }
            });
        });
        use_effect(move || {
            let entries: serde_json::Map<String, serde_json::Value> = prefs
                .read()
                .entries()
                .map(|(key, value)| (key.to_owned(), serde_json::Value::String(value.to_owned())))
                .collect();
            let script = format!(
                r#"window.__companionStore = {entries};
                   window.AppStorage = window.AppStorage || {{
                     getItem: (key) => Object.prototype.hasOwnProperty.call(window.__companionStore, key)
                       ? window.__companionStore[key] : null,
                     setItem: (key, value) => {{
                       window.__companionStore[key] = String(value);
                       window.__companionWrite?.(key, String(value));
                     }},
                     flush: () => window.__companionFlush ? window.__companionFlush() : Promise.resolve()
                   }};"#,
                entries = serde_json::Value::Object(entries)
            );
            // Dispatched right away: the specs read the hook as soon as the
            // visible state changed. A spec that installed its own AppStorage
            // first keeps it (`||`).
            let _ = dioxus::document::eval(&script);
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = state;
    }
}
