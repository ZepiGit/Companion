//! The page behind the chains: the app state's storage mirror and write
//! queue, its backend, the clock, the diagnostic log and the DOM.

use companion_core::i18n::Lang;
use companion_core::prefs::PrefStore;
use dioxus::prelude::*;

use crate::settings::log::DiagLog;
use crate::state::{AppBackend, AppState};
use crate::write_queue::WriteError;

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

    async fn write_result(&self, key: &str, value: &str) -> Result<(), String> {
        self.state
            .store_set_tracked(key, value)
            .await
            .map_err(|error| match error {
                WriteError::Conflict => "the setting changed elsewhere".to_owned(),
                WriteError::RefreshFailed => "the setting could not be refreshed".to_owned(),
                WriteError::Failed => companion_core::prefs::WRITE_FAILURE_MESSAGE.to_owned(),
            })
    }

    fn store_remove(&self, key: &str) {
        self.state.with_store(|store| store.remove_item(key));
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

    fn overlay_visible(&self) -> bool {
        *self.state.active_tab.peek() == companion_core::shell::TabId::Settings
            && crate::settings::saved_subtab(&self.state.prefs().peek())
                == crate::settings::SettingsSubtab::Overlay
    }

    async fn sleep(&self, ms: u64) {
        crate::image::sleep_ms(ms).await;
    }

    fn log(&self, line: &str) {
        self.log.push(line);
    }

    fn sync_checked(&self, id: &str, checked: bool) {
        crate::settings::set_checked(id, checked);
    }
}
