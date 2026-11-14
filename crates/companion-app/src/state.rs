//! App state of the main window: the PrefStore mirror of the
//! SQLite persistence, the event-driven signals for badges and phase, and the
//! boot/pump wiring over the `Backend` seam. The storage flow mirrors
//! ui/storage.js: `storage_initialize` fills the store, `app-storage-changed`
//! keeps it in sync, local writes go out as `storage_set`/`storage_remove` and
//! roll back on failure.

use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::prefs::{Mutation, PrefStore, RemoteChange, WriteCommand};
use companion_core::shell::{normalize_mode, Mode, TabId};
use companion_ipc::backend::Backend;
use companion_ipc::payloads::{
    AppStorageChangedPayload, GameflowPayload, LivePayload, LocalePayload, StatusPayload,
};
use companion_ipc::{AppEvent, CommandName, EventName};
use dioxus::prelude::*;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::data::{DataLayer, StoreAccess};
use crate::i18n_ctx;

#[cfg(target_arch = "wasm32")]
pub type AppBackend = crate::backend_web::WebMockBackend;
#[cfg(not(target_arch = "wasm32"))]
pub type AppBackend = crate::backend_web::StubBackend;

/// One window identity for the storage mirror: the main window, as storage.js
/// boots with `data-entry="main"` in ui/index.html.
const SOURCE_ID: &str = "main";

/// Everything the shell components read. The struct is the single context; the
/// signals make every reader re-render when its input moves.
#[derive(Clone)]
pub struct AppState {
    backend: Rc<AppBackend>,
    /// The synchronous mirror of the persistence. Boot replaces the empty
    /// store with the `storage_initialize` snapshot.
    prefs: Signal<PrefStore>,
    /// `status { source: "lcu" }` drives the client badge.
    lcu_connected: Signal<bool>,
    /// `live { inGame }` drives the in-game badge.
    in_game: Signal<bool>,
    /// The raw gameflow phase; the topbar derives the second banner line.
    phase: Signal<String>,
    /// The client locale from `locale` events; tab content uses it later.
    pub locale: Signal<String>,
    /// True once the storage snapshot arrived — the boot screen fades out.
    boot_ready: Signal<bool>,
    /// The active rail tab. Session-only, exactly like tab-router.js: a manual
    /// rail click pins the tab, storage keeps only the mode.
    pub active_tab: Signal<TabId>,
    /// Static catalogs and the champion selection; shares the backend.
    pub data: DataLayer,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let backend = Rc::new(AppBackend::new());
        Self {
            data: DataLayer::new(backend.clone()),
            backend,
            prefs: Signal::new(PrefStore::new(SOURCE_ID)),
            lcu_connected: Signal::new(false),
            in_game: Signal::new(false),
            phase: Signal::new(String::new()),
            locale: Signal::new(String::new()),
            boot_ready: Signal::new(false),
            active_tab: Signal::new(TabId::Live),
        }
    }

    /// The UI language: `uiLang_v1` when it holds a known code, English
    /// otherwise — the same default ui/i18n.js uses.
    pub fn lang(&self) -> Lang {
        i18n_ctx::lang_of(&self.prefs.read())
    }

    /// The storage mirror signal; theme and later tabs read it reactively.
    pub fn prefs(&self) -> Signal<PrefStore> {
        self.prefs
    }

    /// The selected mode: `mode_v1` normalized, default rift (tab-router.js).
    pub fn mode(&self) -> Mode {
        normalize_mode(self.prefs.read().get(PrefKeys::MODE_V1))
    }

    /// Whether the LCU client is connected (`badge-lcu`).
    pub fn lcu_connected(&self) -> bool {
        *self.lcu_connected.read()
    }

    /// Whether a live game runs (`badge-live`).
    pub fn in_game(&self) -> bool {
        *self.in_game.read()
    }

    /// The raw gameflow phase (`""` before the first event).
    pub fn phase(&self) -> String {
        self.phase.read().clone()
    }

    /// Whether the storage snapshot arrived (boot screen).
    pub fn boot_ready(&self) -> bool {
        *self.boot_ready.read()
    }

    /// `switchTab`: activates a rail tab for the session. Signals are Copy
    /// handles; the mutation goes through a `mut` copy of the handle.
    pub fn switch_tab(&self, tab: TabId) {
        let mut active_tab = self.active_tab;
        active_tab.set(tab);
    }

    /// `setMode` of tab-router.js: persists `mode_v1` and lets the signal
    /// re-derivation update the selector.
    pub fn set_mode(&self, mode: Mode) {
        self.store_set(PrefKeys::MODE_V1, mode.as_str());
    }

    /// `AppStorage.setItem` for the tab surfaces: the same optimistic write
    /// the mode switch uses.
    pub fn set_pref(&self, key: &str, value: &str) {
        self.store_set(key, value);
    }

    /// `AppStorage.setItem`: optimistic mirror update plus the queued backend
    /// write. The write confirms or rolls back like persist() in ui/storage.js.
    fn store_set(&self, key: &str, value: &str) {
        let mut prefs = self.prefs;
        let Some(mutation) = prefs.write().set_item(key, value) else {
            return;
        };
        self.flush_mutation(mutation);
    }

    /// Runs storage helpers against the mirror and flushes every write they
    /// caused. The data layer's bridges (`data::builds`, `data::champion`)
    /// read and write in one breath and hand their mutations back; the store
    /// guard is dropped before the flush tasks spawn.
    pub fn with_store<R>(&self, apply: impl FnOnce(&mut StoreAccess<'_>) -> R) -> R {
        let mut prefs = self.prefs;
        let (result, mutations) = {
            let mut guard = prefs.write();
            let mut access = StoreAccess::new(&mut guard);
            let result = apply(&mut access);
            (result, access.into_mutations())
        };
        for mutation in mutations {
            self.flush_mutation(mutation);
        }
        result
    }

    fn flush_mutation(&self, mutation: Mutation) {
        let (command, args) = match &mutation.write {
            WriteCommand::Set { key, value } => (
                CommandName::StorageSet,
                json!({ "key": key, "value": value, "sourceId": SOURCE_ID }),
            ),
            WriteCommand::Remove { key } => (
                CommandName::StorageRemove,
                json!({ "key": key, "sourceId": SOURCE_ID }),
            ),
        };
        self.flush_write(command, args, mutation.ticket.clone());
    }

    fn flush_write(
        &self,
        command: CommandName,
        args: Value,
        ticket: companion_core::prefs::WriteTicket,
    ) {
        let mut state = self.clone();
        let backend = self.backend.clone();
        spawn(async move {
            match backend.invoke(command, args).await {
                // `null` is the mock's success shape for storage writes.
                Ok(_) => state.prefs.write().write_succeeded(&ticket),
                Err(error) => {
                    // The visible value rolls back while no newer write for
                    // the key is queued, like the failure path of persist().
                    let _rolled_back = state.prefs.write().write_failed(&ticket);
                    log_error(&format!("storage write {command} failed: {error}"));
                }
            }
        });
    }

    /// One async task, like storage.js boot() plus the listen wiring of
    /// main.js: fill the store from `storage_initialize`, then forward the
    /// event stream into the signals.
    pub async fn boot_and_pump(mut self) {
        // The legacy migration does not apply here: the mock's storage map has
        // no localStorage prehistory, and the backend fields are ignored by
        // the preview mock.
        let args = json!({ "legacyEntries": {}, "legacyReadSucceeded": false });
        match self
            .backend
            .invoke(CommandName::StorageInitialize, args)
            .await
        {
            Ok(snapshot) => {
                let entries: BTreeMap<String, String> =
                    serde_json::from_value(snapshot).unwrap_or_default();
                self.prefs.set(PrefStore::with_snapshot(SOURCE_ID, entries));
            }
            Err(error) => log_error(&format!("storage_initialize failed: {error}")),
        }
        // The start restore of main.js: the last pick comes back before the
        // first render of any tab surface.
        self.data.champion.restore(&self);
        self.boot_ready.set(true);

        let mut events = std::pin::pin!(self.backend.subscribe());
        while let Some(event) = events.next().await {
            self.apply_event(event);
        }
    }

    /// One event on the seam into one signal move. The events the shell does
    /// not consume yet stay untouched — their tab content comes with the
    /// dedicated tab surfaces.
    fn apply_event(&self, event: AppEvent) {
        let payload = event.payload.get();
        // Signals are Copy handles: every mutation goes through a `mut` copy.
        match event.name {
            EventName::Status => {
                if let Ok(payload) = serde_json::from_str::<StatusPayload>(payload) {
                    // Connection and identity are independent: only the LCU
                    // source drives the client badge.
                    if payload.source == "lcu" {
                        let connected = companion_core::shell::badge_is_on(&payload.state);
                        let mut lcu_connected = self.lcu_connected;
                        lcu_connected.set(connected);
                        // Without a client the profile based quick pick tiles
                        // fall back to favorites and the last pick.
                        if !connected {
                            self.data.champs.reset_profile();
                        }
                    }
                }
            }
            EventName::Gameflow => {
                if let Ok(payload) = serde_json::from_str::<GameflowPayload>(payload) {
                    let mut phase = self.phase;
                    phase.set(payload.phase);
                }
            }
            EventName::Live => {
                // The explicit "no game" marker turns the badge off; a full
                // snapshot means a game runs.
                let in_game = matches!(
                    serde_json::from_str::<LivePayload>(payload),
                    Ok(LivePayload::InGame(_))
                );
                let mut in_game_signal = self.in_game;
                in_game_signal.set(in_game);
            }
            EventName::Locale => {
                if let Ok(payload) = serde_json::from_str::<LocalePayload>(payload) {
                    // `LolData.setLocale` stores the raw client locale before
                    // it reloads the catalogs.
                    self.store_set(PrefKeys::LOCALE_V1, &payload.locale);
                    let mut locale = self.locale;
                    locale.set(payload.locale);
                }
            }
            EventName::MayhemTiers => {
                // The command stays authoritative; the event only asks the
                // hub to load again.
                let mut events = self.data.champs.mayhem_events;
                events += 1;
            }
            EventName::AppStorageChanged => {
                if let Ok(payload) = serde_json::from_str::<AppStorageChangedPayload>(payload) {
                    let remote = RemoteChange {
                        key: payload.key,
                        value: payload.value,
                        source_id: payload.source_id,
                    };
                    // An own echo pops the pending write and never moves the
                    // map; a foreign change takes the remote value. Derived
                    // signals (mode, language, theme) re-read the store.
                    let mut prefs = self.prefs;
                    prefs.write().apply_remote_change(&remote);
                }
            }
            _ => {}
        }
    }
}

/// Console error through the document: the web build must surface backend
/// failures the same way the old UI logs them. Never runs in SSR (tasks are
/// not driven there), and the desktop renderer has a document too.
fn log_error(message: &str) {
    #[cfg(any(target_arch = "wasm32", windows))]
    {
        let escaped = message.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(r#"console.error("{escaped}");"#);
        let _ = dioxus::document::eval(&script);
    }
    #[cfg(not(any(target_arch = "wasm32", windows)))]
    {
        let _ = message;
    }
}

/// Console line for failures the old UI only logs (`log(...)` is a
/// `console.log`): a failed list load shows its state card, and an expected
/// outage must not count as a runtime error.
pub(crate) fn log_info(message: &str) {
    #[cfg(any(target_arch = "wasm32", windows))]
    {
        let line = serde_json::to_string(message).expect("a message serializes");
        let _ = dioxus::document::eval(&format!("console.log({line});"));
    }
    #[cfg(not(any(target_arch = "wasm32", windows)))]
    {
        let _ = message;
    }
}
