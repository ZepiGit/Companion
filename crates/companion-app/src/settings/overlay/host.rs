//! The page behind the chains: the app state's storage mirror and write
//! queue, its backend, the clock, the diagnostic log and the DOM.

use companion_core::i18n::Lang;
use companion_core::prefs::PrefStore;
use dioxus::prelude::*;

use crate::settings::log::DiagLog;
use crate::state::{AppBackend, AppState};

use super::runtime::{OverlayHandle, OverlayHost};

/// The overlay cards' host in the running app.
#[derive(Clone)]
pub struct AppHost {
    state: AppState,
    log: DiagLog,
}

impl AppHost {
    pub fn new(state: AppState, log: DiagLog) -> Self {
        Self { state, log }
    }
}

impl OverlayHost for AppHost {
    type Backend = AppBackend;

    fn backend(&self) -> &AppBackend {
        self.state.backend_ref()
    }

    fn overlay(&self) -> &OverlayHandle {
        &self.state.overlay
    }

    fn with_store<R>(&self, read: impl FnOnce(&PrefStore) -> R) -> R {
        let prefs = self.state.prefs();
        let store = prefs.peek();
        read(&store)
    }

    fn store_set(&self, key: &str, value: &str) {
        self.state.store_set(key, value);
    }

    fn store_remove(&self, key: &str) {
        self.state.with_store(|store| store.remove_item(key));
    }

    async fn flush(&self) -> Result<(), String> {
        self.state.flush().await
    }

    fn now_ms(&self) -> f64 {
        crate::profile::now_ms() as f64
    }

    fn lang(&self) -> Lang {
        self.state.lang_peek()
    }

    fn in_game(&self) -> bool {
        self.state.in_game_peek()
    }

    async fn sleep(&self, ms: u64) {
        let script =
            format!("await new Promise((resolve) => setTimeout(resolve, {ms})); return null;");
        let _ = dioxus::document::eval(&script).await;
    }

    fn log(&self, line: &str) {
        self.log.push(line);
    }

    fn sync_checked(&self, id: &str, checked: bool) {
        crate::settings::set_checked(id, checked);
    }
}
