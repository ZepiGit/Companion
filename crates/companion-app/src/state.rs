//! App state of the main window: the PrefStore mirror of the
//! SQLite persistence, the event-driven signals for badges and phase, and the
//! boot/pump wiring over the `Backend` seam. The storage flow mirrors
//! ui/storage.js: `storage_initialize` fills the store, `app-storage-changed`
//! keeps it in sync, local writes go out as `storage_set`/`storage_remove` and
//! roll back on failure.

use std::collections::BTreeMap;
use std::future::Future;
use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::prefs::{Mutation, PrefStore, RemoteChange, WriteCommand};
use companion_core::shell::{normalize_mode, Mode, TabId};
use companion_ipc::backend::Backend;
use companion_ipc::commands::{
    StorageExpected, StorageInitializeArgs, StorageRemoveArgs, StorageSetArgs,
};
use companion_ipc::payloads::{
    AppStorageChangedPayload, GameflowPayload, LivePayload, LocalePayload, StatusPayload,
    SummonerPayload,
};
use companion_ipc::ChampSelectSnapshot;
use companion_ipc::{AppEvent, CommandName, EventName, STORAGE_CONFLICT_PREFIX};
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::data::{DataLayer, StoreAccess};
use crate::profile::ProfileHandle;
use crate::settings::overlay::runtime::OverlayHandle;
use crate::write_queue::{SendWrite, SettleWrite, SpawnTask, WriteQueue};

#[cfg(target_arch = "wasm32")]
pub type AppBackend = crate::backend_web::WebMockBackend;
#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
pub type AppBackend = crate::backend_web::StubBackend;
#[cfg(windows)]
pub type AppBackend = crate::desktop::backend::DesktopBackend;

/// One window identity for the storage mirror: the main window, as storage.js
/// boots with `data-entry="main"` in ui/index.html.
const SOURCE_ID: &str = "main";

/// The durability the store can back, as `ui/storage.js` decides it for the
/// page: the boot's `storage_initialize` speaks first (`Initialised`,
/// `Failed`), and the first write the queue rolls back downgrades the store to
/// `MemoryOnly` — the value lives in the page mirror for the session only.
/// A later successful write does not restore the claim.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StorageVerdict {
    Initialised,
    Failed,
    MemoryOnly,
}

impl StorageVerdict {
    /// The word the pet machine's degraded probe reads
    /// (`pet.rs` pushes it into `window.__companionPetStorage`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Initialised => "ready",
            Self::Failed | Self::MemoryOnly => "memory",
        }
    }
}

/// The entries of a `storage_initialize` snapshot. A snapshot that is not a
/// string map is an error, never an empty store: boot and reload must agree
/// on it, or the boot would claim durability for a store it never loaded.
fn snapshot_entries(snapshot: Value) -> Result<BTreeMap<String, String>, String> {
    serde_json::from_value(snapshot).map_err(|error| error.to_string())
}

/// Everything the shell components read. The struct is the single context; the
/// signals make every reader re-render when its input moves.
#[derive(Clone)]
pub struct AppState {
    backend: Rc<AppBackend>,
    /// The one FIFO every storage write of every tab goes through.
    writes: WriteQueue,
    /// The synchronous mirror of the persistence. Boot replaces the empty
    /// store with the `storage_initialize` snapshot.
    prefs: Signal<PrefStore>,
    /// `status { source: "lcu" }` drives the client badge.
    lcu_connected: Signal<bool>,
    /// `live { inGame }` drives the in-game badge.
    in_game: Signal<bool>,
    /// The carried item ids of the latest in-game snapshot (`live.items`).
    /// Like `ownedIds` of ui/main.js it only moves with an in-game snapshot,
    /// so the last inventory stays after the game.
    owned_items: Signal<Vec<i64>>,
    /// The client locale from `locale` events; tab content uses it later.
    pub locale: Signal<String>,
    /// How many `locale` events arrived: each one runs `LolData.setLocale`,
    /// the same language again included.
    pub locale_events: Signal<u64>,
    /// `#app-storage-error`. Stays set for the session once a write failed.
    pub storage_error: Signal<bool>,
    /// The durability the store can back (`StorageVerdict`): boot decides
    /// between `Initialised` and `Failed`, the first rolled-back write
    /// downgrades to `MemoryOnly`. The pet machine reads it.
    pub storage_verdict: Signal<StorageVerdict>,
    /// `#update-badge`. `None` until `check_update` reports a newer release.
    pub update: Signal<Option<Value>>,
    /// True once the storage snapshot arrived — the boot screen fades out.
    boot_ready: Signal<bool>,
    /// The active rail tab. Session-only, exactly like tab-router.js: a manual
    /// rail click pins the tab, storage keeps only the mode.
    pub active_tab: Signal<TabId>,
    /// The patch tab's "new" badge for this start only (feature 06): set
    /// when the start manifest names a family newer than `patchSeen_v1`,
    /// cleared by the first visit to the patch tab. Never persisted.
    pub patch_new: Signal<bool>,
    /// Whether the patch tab was visited this session; a patch detected
    /// afterwards is still persisted at once but no longer badged.
    pub(crate) patch_visited: Signal<bool>,
    /// Whether the one start evaluation already ran (first fresh manifest
    /// answer of the session).
    pub(crate) patch_start_checked: Signal<bool>,
    /// Static catalogs and the champion selection; shares the backend.
    pub data: DataLayer,
    /// The profile tab: its state, activation counter and backend handle.
    pub(crate) profile: ProfileHandle,
    /// The overlay cards of the settings tab: the model every overlay event
    /// and switch feeds, and the facts the cards read.
    pub overlay: OverlayHandle,
    /// The champion select of the live tab and the running match.
    pub live: crate::live::DraftHandle,
    /// The live board of the live tab and its customize mode.
    pub board: crate::live::LiveBoardHandle,
    /// The loading list of the live tab. Older revisions never replace it.
    pub loading: Signal<crate::live::loading::LoadingGate>,
    /// The latest `jungle-tracker` snapshot the live card reads.
    pub jungle: Signal<Option<serde_json::Value>>,
    /// The dashboard toast every surface shares.
    pub toast: Signal<companion_core::live_board::Toast>,
    /// A pet milestone preview the settings card asked for, waiting for the
    /// pet host's walk tick: the request lives in Rust until a standing tick
    /// plays it (or a prohibited context discards it), so a click during a
    /// walk is not lost. Session-only, like the page's own preview asks the
    /// machine script makes — those cross to the walk tick on the page
    /// channel and are stashed here by the host, never the other way round.
    pub pet_preview: Signal<Option<crate::pet::PreviewRequest>>,
}

impl AppState {
    pub fn new() -> Self {
        let backend = Rc::new(AppBackend::new());
        let send: SendWrite = {
            let backend = backend.clone();
            Rc::new(move |command, args| {
                let backend = backend.clone();
                Box::pin(async move { backend.invoke(command, args).await })
            })
        };
        // On the root scope, not on the component that raised the write: a
        // handler of a row that the same update removes would otherwise
        // cancel the task that carries its own write.
        let spawn: SpawnTask = Rc::new(|task| {
            spawn_forever(task);
        });
        Self::with_hooks(backend, send, spawn)
    }

    /// The state over an explicit write path: the host call a storage write
    /// makes and the executor the write queue drains on.
    fn with_hooks(backend: Rc<AppBackend>, send: SendWrite, spawn: SpawnTask) -> Self {
        let prefs = Signal::new(PrefStore::new(SOURCE_ID));
        let overlay = OverlayHandle::new();
        let storage_error = Signal::new(false);
        // The boot speaks before the first write: `Initialised` until then is
        // the healthy claim, and a failed boot or write corrects it below.
        let storage_verdict = Signal::new(StorageVerdict::Initialised);
        let settle: SettleWrite = {
            let overlay = overlay.clone();
            // A conflict loser re-adopts its key from a fresh snapshot, which
            // needs the backend and the spawn executor inside the sync settle.
            let conflict_backend = backend.clone();
            let conflict_spawn = spawn.clone();
            let conflict_overlay = overlay.clone();
            Rc::new(move |ticket, command, outcome| {
                match outcome {
                    // `null` is the mock's success shape for storage writes.
                    // A confirmed write only retires its ticket: the value was
                    // visible since it was issued, so no reader wakes.
                    Ok(_) => change_store(prefs, |store| store.write_succeeded(ticket), |_| false),
                    Err(error) if error == format!("{STORAGE_CONFLICT_PREFIX}{}", ticket.key()) => {
                        // Another writer won the guarded write: roll this
                        // ticket back WITHOUT recording a failure (no storage
                        // alert, no MemoryOnly), then adopt the winning value
                        // for this key from a fresh snapshot — a foreign echo
                        // that arrived while the write was pending was
                        // dropped, so the rollback value alone would be stale.
                        let rolled_back = change_store(
                            prefs,
                            |store| store.write_conflict(ticket),
                            Option::is_some,
                        );
                        if let Some(change) = rolled_back {
                            overlay.storage_changed(&change.key, &prefs.peek());
                        }
                        let key = ticket.key().to_owned();
                        let conflict_backend = conflict_backend.clone();
                        let conflict_overlay = conflict_overlay.clone();
                        conflict_spawn(Box::pin(async move {
                            let snapshot = conflict_backend
                                .invoke(
                                    CommandName::StorageInitialize,
                                    serde_json::to_value(StorageInitializeArgs::default())
                                        .expect("storage args serialize"),
                                )
                                .await
                                .and_then(snapshot_entries);
                            match snapshot {
                                Ok(entries) => {
                                    let remote = RemoteChange {
                                        key: key.clone(),
                                        value: entries.get(&key).cloned(),
                                        source_id: "backend".to_owned(),
                                    };
                                    let adopted = change_store(
                                        prefs,
                                        |store| store.apply_remote_change(&remote),
                                        Option::is_some,
                                    );
                                    if let Some(change) = adopted {
                                        conflict_overlay
                                            .storage_changed(&change.key, &prefs.peek());
                                    }
                                }
                                Err(error) => log_error(&format!(
                                    "storage conflict re-import for {key} failed: {error}"
                                )),
                            }
                        }));
                    }
                    Err(error) => {
                        // The visible value rolls back while no newer write for
                        // the key is queued, like the failure path of persist().
                        // The failure stays recorded and the chain goes on.
                        let rolled_back = change_store(
                            prefs,
                            |store| store.write_failed(ticket),
                            Option::is_some,
                        );
                        log_error(&format!("storage write {command} failed: {error}"));
                        // Signals are Copy handles: a mutable copy of the
                        // handle writes through to the shared cell.
                        let mut storage_error = storage_error;
                        storage_error.set(true);
                        let mut storage_verdict = storage_verdict;
                        storage_verdict.set(StorageVerdict::MemoryOnly);
                        // The cards hear about the rollback and the failure like
                        // the page's `change` and `persistence-error` events.
                        if let Some(change) = rolled_back {
                            overlay.storage_changed(&change.key, &prefs.peek());
                        }
                        overlay.persistence_error(ticket.key());
                    }
                }
            })
        };
        Self {
            data: DataLayer::new(backend.clone()),
            profile: ProfileHandle::new(backend.clone()),
            live: crate::live::DraftHandle::new(backend.clone()),
            board: crate::live::LiveBoardHandle::new(backend.clone()),
            loading: Signal::new(crate::live::loading::LoadingGate::default()),
            jungle: Signal::new(None),
            toast: Signal::new(companion_core::live_board::Toast {
                hidden: true,
                ..companion_core::live_board::Toast::default()
            }),
            overlay,
            backend,
            writes: WriteQueue::new(send, settle, spawn),
            prefs,
            lcu_connected: Signal::new(false),
            in_game: Signal::new(false),
            owned_items: Signal::new(Vec::new()),
            locale: Signal::new(String::new()),
            locale_events: Signal::new(0),
            storage_error,
            storage_verdict,
            update: Signal::new(None),
            boot_ready: Signal::new(false),
            active_tab: Signal::new(TabId::Live),
            patch_new: Signal::new(false),
            patch_visited: Signal::new(false),
            patch_start_checked: Signal::new(false),
            pet_preview: Signal::new(None),
        }
    }

    /// The UI language: `uiLang_v1` when it holds a known code, English
    /// otherwise — the same default ui/i18n.js uses.
    pub fn lang(&self) -> Lang {
        companion_core::i18n::ui_lang(&self.prefs.read())
    }

    /// The UI language without subscribing the caller (event handlers,
    /// tasks and chains that run outside a render).
    pub fn lang_peek(&self) -> Lang {
        companion_core::i18n::ui_lang(&self.prefs.peek())
    }

    /// Whether a live game runs, without following it.
    pub fn in_game_peek(&self) -> bool {
        *self.in_game.peek()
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

    /// The backend seam, for the tabs that run commands of their own (the
    /// settings tab's game-config and backup actions).
    pub fn backend(&self) -> Rc<AppBackend> {
        self.backend.clone()
    }

    /// The backend seam by reference, for the chains that borrow it across an
    /// await.
    pub fn backend_ref(&self) -> &AppBackend {
        &self.backend
    }

    /// `AppStorage.flush()`: waits until every write issued so far was
    /// answered, then fails if any write since the last flush failed. The
    /// failure is the store's record of failed writes, so a write of another
    /// surface that failed meanwhile makes this flush fail too, as in
    /// ui/storage.js.
    pub async fn flush(&self) -> Result<(), String> {
        if self.flush_errors().await.is_empty() {
            Ok(())
        } else {
            Err(companion_core::prefs::WRITE_FAILURE_MESSAGE.to_owned())
        }
    }

    /// The same flush with the keys the store rolled back. A surface that
    /// wrote one key needs the list: a failure of another surface's key must
    /// not revoke its own write, and a rollback of its own key must.
    async fn flush_errors(&self) -> Vec<String> {
        self.writes.settled().await;
        // The failure record is no value a reader shows.
        change_store(self.prefs, PrefStore::take_write_errors, |_| false)
    }

    /// The issue position the next storage write will get. A surface takes it
    /// right before its own write and hands it to [`Self::flush_errors_since`],
    /// so the answer names only the writes it issued.
    pub(crate) fn write_seq(&self) -> u64 {
        self.writes.issued()
    }

    /// The flush of one writer: waits until the writes issued so far were
    /// answered, then reports the keys of those from `seq` on that rolled
    /// back. `seq` is the [`Self::write_seq`] read before the writer's own
    /// write, so a failure of a surface that wrote earlier stays with that
    /// surface instead of turning this writer's kept write into a rollback.
    pub(crate) async fn flush_errors_since(&self, seq: u64) -> Vec<String> {
        self.writes.settled().await;
        self.writes.take_failures_since(seq)
    }

    /// The conflict sibling of [`Self::flush_errors_since`]: waits until
    /// the writes issued so far were answered, then reports the keys of
    /// those from `seq` on that another writer won. A conflicted write is
    /// no failure (no storage warning, no MemoryOnly verdict); the writer
    /// maps it to its own notice and keeps its draft, then saves again
    /// onto the winner its settlement already adopted.
    pub(crate) async fn flush_conflicts_since(&self, seq: u64) -> Vec<String> {
        self.writes.settled().await;
        self.writes.take_conflicts_since(seq)
    }

    /// The item ids of the latest in-game snapshot (`ownedIds`).
    pub fn owned_items(&self) -> Vec<i64> {
        self.owned_items.read().clone()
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
        // The first visit to the patch tab consumes the session badge; the
        // persisted waterline already moved at detection time.
        if tab == TabId::Patch {
            let mut patch_new = self.patch_new;
            patch_new.set(false);
            let mut patch_visited = self.patch_visited;
            patch_visited.set(true);
        }
        // The live board catches up on the live tab and leaves the edit mode
        // on every other one.
        self.board.tab_switched(self, tab);
        // The profile tab reloads the own profile on every switch to it
        // (switchTab in tab-router.js); the panel acts on the counter.
        if tab == TabId::Profile {
            self.profile.note_activation();
        }
        // The live tab skipped its clock ticks while it was inactive, and the
        // next interval tick can be up to a second away: the draft timer
        // catches up now (`draftTimerTick()` in switchTab). A hidden document
        // still keeps it still.
        if tab == TabId::Live {
            self.live.tick(self);
        }
    }

    /// `setMode` of tab-router.js: persists `mode_v1` and lets the signal
    /// re-derivation update the selector.
    pub fn set_mode(&self, mode: Mode) {
        self.store_set(PrefKeys::MODE_V1, mode.as_str());
    }

    /// `AppStorage.setItem`: optimistic mirror update plus the queued backend
    /// write. The write confirms or rolls back like persist() in ui/storage.js.
    pub fn store_set(&self, key: &str, value: &str) {
        // Writing the value already shown is no write and wakes nobody.
        let Some(mutation) = change_store(
            self.prefs,
            |store| store.set_item(key, value),
            Option::is_some,
        ) else {
            return;
        };
        self.enqueue_mutation(mutation);
    }

    /// `AppStorage.setItem` with the compare-and-swap guard: `expected` is
    /// the stored value the writer read when it decided on this write
    /// (`None` expects no entry yet). The write queues with
    /// `StorageExpected { value: expected }`, so a foreign commit between
    /// the decision and the backend write wins instead of being silently
    /// overwritten; the settlement then rolls this ticket back without a
    /// storage warning and the writer reads the conflict from
    /// [`Self::flush_conflicts_since`]. Legacy writers keep omitting the
    /// field through [`Self::store_set`].
    pub fn store_set_expected(&self, key: &str, value: &str, expected: Option<String>) {
        // Writing the value already shown is no write and wakes nobody.
        let Some(mutation) = change_store(
            self.prefs,
            |store| store.set_item(key, value),
            Option::is_some,
        ) else {
            return;
        };
        self.enqueue_mutation_expected(mutation, Some(expected));
    }

    /// Runs storage helpers against the mirror and flushes every write they
    /// caused. The data layer's bridges (`data::builds`, `data::champion`)
    /// read and write in one breath and hand their mutations back; the store
    /// guard is dropped before the flush tasks spawn. A pass that only read
    /// wakes no reader of the store.
    pub fn with_store<R>(&self, apply: impl FnOnce(&mut StoreAccess<'_>) -> R) -> R {
        let (result, mutations) = change_store(
            self.prefs,
            |store| {
                let mut access = StoreAccess::new(store);
                let result = apply(&mut access);
                (result, access.into_mutations())
            },
            |(_, mutations)| !mutations.is_empty(),
        );
        for mutation in mutations {
            self.enqueue_mutation(mutation);
        }
        result
    }

    /// The storage writes of a surface that changed the store itself, in
    /// order, through the write queue.
    pub fn apply_mutations(&self, mutations: Vec<Mutation>) {
        for mutation in mutations {
            self.enqueue_mutation(mutation);
        }
    }

    /// Tells the overlay cards about one visible store change of `key`.
    fn notify_overlay_storage_changed(&self, key: &str) {
        self.overlay.storage_changed(key, &self.prefs.peek());
    }

    fn enqueue_mutation(&self, mutation: Mutation) {
        self.enqueue_mutation_expected(mutation, None);
    }

    fn enqueue_mutation_expected(&self, mutation: Mutation, expected: Option<Option<String>>) {
        // The page's `change` event: the overlay cards hear about the visible
        // change right away, before the write leaves.
        self.notify_overlay_storage_changed(&mutation.change.key);
        let (command, args) = match &mutation.write {
            WriteCommand::Set { key, value } => (
                CommandName::StorageSet,
                serde_json::to_value(StorageSetArgs {
                    key: key.clone(),
                    value: value.clone(),
                    source_id: SOURCE_ID.to_owned(),
                    // `None` (the legacy writers) leaves the field absent on
                    // the wire like their old writes; `Some(expected)` is
                    // the compare-and-swap guard of `store_set_expected`.
                    expected: expected.map(|value| StorageExpected { value }),
                })
                .expect("storage args serialize"),
            ),
            WriteCommand::Remove { key } => (
                CommandName::StorageRemove,
                serde_json::to_value(StorageRemoveArgs {
                    key: key.clone(),
                    source_id: SOURCE_ID.to_owned(),
                })
                .expect("storage args serialize"),
            ),
        };
        self.writes.push(command, args, mutation.ticket);
    }

    /// The `storage_initialize` snapshot value. The legacy migration does
    /// not apply here: the mock's storage map has no localStorage
    /// prehistory, and the backend fields are ignored by the preview mock.
    async fn storage_snapshot(&self) -> Result<Value, String> {
        self.backend
            .invoke(
                CommandName::StorageInitialize,
                serde_json::to_value(StorageInitializeArgs::default())
                    .expect("storage args serialize"),
            )
            .await
    }

    /// One async task, like storage.js boot() plus the listen wiring of
    /// main.js: fill the store from `storage_initialize`, then forward the
    /// event stream into the signals.
    pub async fn boot_and_pump(mut self) {
        match self.storage_snapshot().await.and_then(snapshot_entries) {
            Ok(entries) => {
                self.prefs.set(PrefStore::with_snapshot(SOURCE_ID, entries));
                self.storage_verdict.set(StorageVerdict::Initialised);
            }
            Err(error) => {
                // Nothing was loaded, so the store cannot claim durability.
                self.storage_verdict.set(StorageVerdict::Failed);
                log_error(&format!("storage_initialize failed: {error}"))
            }
        }
        // The start restore of main.js: the last pick comes back before the
        // first render of any tab surface.
        self.data.champion.restore(&self);
        // The banner as the first translation pass draws it (`onI18nApply`).
        self.live.refresh_banner_matchup(&self);
        self.live.refresh_banner(&self);
        // The live board over the stored layout (`setupDashboard`).
        self.board.setup(&self);
        self.boot_ready.set(true);
        let mut this = self.clone();
        spawn(async move {
            if let Ok(value) = this
                .backend
                .invoke(CommandName::CheckUpdate, json!({}))
                .await
            {
                if value.get("latest").and_then(Value::as_str).is_some() {
                    this.update.set(Some(value));
                }
            }
        });
        // The patch start check (feature 06): one non-blocking task over
        // the first fresh manifest answer of this start. It never delays
        // the boot or the event pump.
        let this = self.clone();
        spawn(async move {
            this.evaluate_patch_start().await;
        });

        let mut events = std::pin::pin!(self.backend.subscribe());
        // `LoadingView.init` asks for the cached snapshot only after the
        // `loading-screen` listener is registered. That name is the ninth
        // `listen` the web subscribe awaits. Asking earlier drops the one
        // replay. The pump keeps running while the replay is in flight.
        let backend = self.backend.clone();
        spawn(async move {
            backend.replay_after_loading_listener().await;
        });
        while let Some(event) = events.next().await {
            self.apply_event(event);
        }
    }

    /// Takes the stored settings over again after they changed under the
    /// mirror without a change event per key: a settings import writes SQLite
    /// in one transaction and announces no row. Without this, every later
    /// read-modify-write (a build edit, the favorites) would save the values
    /// of before the import over the imported ones. The snapshot reaches the
    /// mirror like foreign `app-storage-changed` events
    /// ([`crate::data::adopt_snapshot`]), and the overlay cards hear about
    /// every key that moved.
    pub(crate) async fn reload_storage(&self) {
        let snapshot = self.storage_snapshot().await.and_then(snapshot_entries);
        let snapshot = match snapshot {
            Ok(snapshot) => snapshot,
            Err(error) => {
                log_error(&format!("storage_initialize failed: {error}"));
                return;
            }
        };
        let changes = change_store(
            self.prefs,
            |store| crate::data::adopt_snapshot(store, &snapshot),
            |changes| !changes.is_empty(),
        );
        for change in changes {
            self.notify_overlay_storage_changed(&change.key);
        }
    }

    /// The one patch start evaluation of this session (feature 06): asks
    /// the manifest once and compares its first fresh, non-stale answer
    /// with `patchSeen_v1`. A newer family persists immediately and sets
    /// the session badge (unless the patch tab was already visited); no
    /// stored value initialises silently. A failed waterline write is
    /// logged but the badge still shows for this start.
    async fn evaluate_patch_start(&self) {
        let backend = self.backend.clone();
        self.evaluate_patch_start_with(async move {
            backend
                .invoke(CommandName::GetDataDragonVersion, json!({}))
                .await
        })
        .await;
    }

    /// The manifest version of one start answer, but only as fresh
    /// evidence: `manifestStale` must be present and explicitly `false`.
    /// An absent or `null` flag says nothing about freshness and never
    /// counts (the catalog readers keep their tolerant fallback; the
    /// badge is stricter than the catalogs).
    fn patch_start_version(answer: Result<Value, String>) -> Option<String> {
        let value = answer.ok()?;
        let status: companion_ipc::payloads::catalog::ManifestStatus =
            serde_json::from_value(value).ok()?;
        if status.manifest_stale != companion_ipc::payloads::Field::Value(false) {
            return None;
        }
        status.manifest_version.value().cloned()
    }

    /// [`Self::evaluate_patch_start`] over an injected manifest answer,
    /// so the two-start behaviour runs against a fake backend in tests.
    async fn evaluate_patch_start_with(&self, fetch: impl Future<Output = Result<Value, String>>) {
        if *self.patch_start_checked.peek() {
            return;
        }
        let mut checked = self.patch_start_checked;
        checked.set(true);
        let answer = fetch.await;
        let Some(version) = Self::patch_start_version(answer) else {
            return;
        };
        let stored = self
            .prefs
            .peek()
            .get(PrefKeys::PATCH_SEEN_V1)
            .map(str::to_owned);
        let evaluation = companion_core::patch::evaluate_start(stored.as_deref(), &version, false);
        let Some(family) = evaluation.family else {
            return;
        };
        use companion_core::patch::StartDecision;
        match evaluation.decision {
            StartDecision::Initialise => {
                let seq = self.write_seq();
                self.store_set(PrefKeys::PATCH_SEEN_V1, &family.as_str());
                let _ = self.flush_errors_since(seq).await;
            }
            StartDecision::NewPatch => {
                if !*self.patch_visited.peek() {
                    let mut patch_new = self.patch_new;
                    patch_new.set(true);
                }
                let seq = self.write_seq();
                self.store_set(PrefKeys::PATCH_SEEN_V1, &family.as_str());
                let failed = self.flush_errors_since(seq).await;
                if failed.iter().any(|key| key == PrefKeys::PATCH_SEEN_V1) {
                    log_error(&format!(
                        "persisting patchSeen_v1={} failed; the badge stays for this start",
                        family.as_str()
                    ));
                }
            }
            StartDecision::Unchanged | StartDecision::Regressed | StartDecision::Unknown => {}
        }
    }

    /// One event on the seam into one signal move. The events the shell does
    /// not consume yet stay untouched — their tab content comes with the
    /// dedicated tab surfaces.
    pub(crate) fn apply_event(&self, event: AppEvent) {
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
                        // Connection and identity are independent: the local
                        // profiles survive the logout, the pending requests do not.
                        if !connected {
                            self.data.champs.reset_profile();
                            crate::profile::handle_disconnect(self);
                        }
                    }
                }
            }
            EventName::Gameflow => {
                if let Ok(payload) = serde_json::from_str::<GameflowPayload>(payload) {
                    self.live.gameflow(self, &payload.phase);
                }
            }
            EventName::ChampSelect => {
                // The typed snapshot is the contract of the seam; a shape it
                // does not allow is dropped like an unparsable event.
                match serde_json::from_str::<ChampSelectSnapshot>(payload)
                    .map_err(|error| error.to_string())
                    .and_then(|snapshot| {
                        serde_json::to_value(snapshot).map_err(|error| error.to_string())
                    }) {
                    Ok(snapshot) => self.live.champ_select(self, &snapshot),
                    Err(error) => log_info(&format!("champ-select: {error}")),
                }
            }
            EventName::Live => {
                // The explicit "no game" marker turns the badge off; a full
                // snapshot means a game runs.
                let parsed = serde_json::from_str::<LivePayload>(payload);
                let in_game = matches!(parsed, Ok(LivePayload::InGame(_)));
                if let Ok(LivePayload::InGame(snapshot)) = parsed {
                    let mut owned_items = self.owned_items;
                    // Equal inventories do not wake the readers on every tick.
                    if *owned_items.peek() != snapshot.items {
                        owned_items.set(snapshot.items);
                    }
                }
                let mut in_game_signal = self.in_game;
                let was_in_game = *in_game_signal.peek();
                if was_in_game != in_game {
                    in_game_signal.set(in_game);
                }
                // The whole listener: the live board and the running match
                // (`updateMatchContext`), before the overlay facts read it.
                // One `Value` parse serves both; text that does not parse
                // reaches the overlay facts as `null`.
                let value = serde_json::from_str::<Value>(payload);
                if let Ok(value) = &value {
                    self.board.live(self, value);
                }
                let value = value.unwrap_or(Value::Null);
                crate::settings::overlay::events::live(self, &value, was_in_game, in_game);
            }
            EventName::Summoner => {
                if let Ok(payload) = serde_json::from_str::<SummonerPayload>(payload) {
                    crate::profile::handle_summoner(self, &payload);
                }
            }
            EventName::MatchHistory => crate::profile::history::handle_match_history(self),
            EventName::AugmentSelection => {
                if let Ok(value) = serde_json::from_str::<Value>(payload) {
                    self.board.selection(self, &value, 0.0);
                }
            }
            EventName::AugmentPicks => self.board.picks(self, payload),
            EventName::LoadingScreen => {
                if let Ok(payload) =
                    serde_json::from_str::<companion_ipc::LoadingScreenSnapshot>(payload)
                {
                    let mut loading = self.loading;
                    loading.write().receive(&payload);
                }
            }
            EventName::Locale => {
                // The game's language draws the matchup labels anew.
                self.board.locale_changed();
                if let Ok(payload) = serde_json::from_str::<LocalePayload>(payload) {
                    // `LolData.setLocale` stores the raw client locale before
                    // it reloads the catalogs.
                    self.store_set(PrefKeys::LOCALE_V1, &payload.locale);
                    let mut locale = self.locale;
                    locale.set(payload.locale);
                    let mut events = self.locale_events;
                    events += 1;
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
                    // signals (mode, language, theme) re-read the store, and
                    // only for a value that moved: an echo of every own
                    // write would otherwise wake them all a second time.
                    let change = change_store(
                        self.prefs,
                        |store| store.apply_remote_change(&remote),
                        Option::is_some,
                    );
                    if let Some(change) = change {
                        self.notify_overlay_storage_changed(&change.key);
                    }
                }
            }
            // The overlay events (master switch, move mode, tracker and relic
            // snapshots, the fullscreen hint) belong to the overlay cards.
            other => crate::settings::overlay::events::apply(self, other, payload),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Changes the storage mirror and wakes its readers only when `moved` says a
/// visible value changed. Every reader follows the whole store: the language,
/// the mode, the tabs and the theme, body-mode and `<html lang>` effects that
/// each run a document eval again. A retired ticket, an own echo, a set to the
/// value already shown or a drained failure list is bookkeeping no reader can
/// see, so it must not repaint them.
pub(crate) fn change_store<R>(
    prefs: Signal<PrefStore>,
    change: impl FnOnce(&mut PrefStore) -> R,
    moved: impl FnOnce(&R) -> bool,
) -> R {
    // `write_silent` is the one guard that mutates without telling the
    // readers; `peek` cannot write, and a second signal would split the store.
    // The notifying write follows only a visible change, once the silent
    // guard is gone.
    #[allow(deprecated)]
    let result = change(&mut prefs.write_silent());
    if moved(&result) {
        let mut prefs = prefs;
        let _ = prefs.write();
    }
    result
}

/// Console error through the document: the web build must surface backend
/// failures the same way the old UI logs them. Never runs in SSR (tasks are
/// not driven there), and the desktop renderer has a document too.
fn log_error(message: &str) {
    console_line("error", message);
}

/// Console line for failures the old UI only logs (`log(...)` is a
/// `console.log`): a failed list load shows its state card, and an expected
/// outage must not count as a runtime error.
pub(crate) fn log_info(message: &str) {
    console_line("log", message);
}

/// `console.<method>(message)` through the document. Without a Dioxus runtime
/// (unit tests drive the fetch futures by hand) there is no document to write
/// to, and `document::eval` would panic, so the line is dropped. On the
/// desktop the release build has no devtools, so the line also goes to the
/// log files (`tracing`, set up by the desktop host); the console line stays
/// for the native smoke run, which collects console errors.
fn console_line(method: &str, message: &str) {
    #[cfg(windows)]
    {
        if method == "error" {
            tracing::error!("{message}");
        } else {
            tracing::info!("{message}");
        }
    }
    #[cfg(any(target_arch = "wasm32", windows))]
    {
        if dioxus::core::Runtime::try_current().is_none() {
            return;
        }
        // JSON quoting, not a hand-rolled `\\`/`"` pass: a newline (a serde
        // error with a position) used to turn the eval into a SyntaxError and
        // the line vanished.
        let line = serde_json::to_string(message).expect("a message serializes");
        let _ = dioxus::document::eval(&format!("console.{method}({line});"));
    }
    #[cfg(not(any(target_arch = "wasm32", windows)))]
    {
        let _ = (method, message);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll, Waker};

    use super::*;
    use crate::builds::in_runtime;
    use crate::write_queue::LocalBoxFuture;
    use serde_json::value::RawValue;

    /// The recorded in-game snapshot with the carried items [6653, 3020, 3089].
    fn in_game_snapshot() -> Value {
        let scenario: Vec<(String, Value)> = serde_json::from_str(include_str!(
            "../../companion-core/tests/fixtures/scenarios/ingame-full-build.json"
        ))
        .expect("the scenario parses");
        scenario
            .into_iter()
            .find(|(name, payload)| name == "live" && payload["inGame"] == json!(true))
            .map(|(_, payload)| payload)
            .expect("the scenario has an in-game snapshot")
    }

    fn live(payload: &Value) -> AppEvent {
        event(EventName::Live, payload)
    }

    /// One storage invoke the fake host received; the test answers it by hand.
    struct Call {
        command: CommandName,
        key: String,
        value: Option<String>,
        /// The `expected` field as sent: `None` when absent (legacy
        /// writers), `Some(null)`-valued object when guarded.
        expected: Option<Value>,
        answer: RefCell<Option<Result<Value, String>>>,
    }

    /// The test twin of the host seam: it records every invoke and holds its
    /// answer back until the test releases it, so delayed and reordered
    /// answers are expressible without a runtime.
    #[derive(Default)]
    struct FakeHost {
        calls: RefCell<Vec<Rc<Call>>>,
        tasks: RefCell<Vec<LocalBoxFuture<()>>>,
    }

    struct Answer(Rc<Call>);

    impl Future for Answer {
        type Output = Result<Value, String>;

        fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
            match self.0.answer.borrow_mut().take() {
                Some(answer) => Poll::Ready(answer),
                None => Poll::Pending,
            }
        }
    }

    impl FakeHost {
        fn state(self: &Rc<Self>) -> AppState {
            let host = self.clone();
            let send: SendWrite = Rc::new(move |command, args| {
                let call = Rc::new(Call {
                    command,
                    key: args["key"].as_str().expect("a storage key").to_owned(),
                    value: args["value"].as_str().map(str::to_owned),
                    expected: args.get("expected").cloned(),
                    answer: RefCell::new(None),
                });
                host.calls.borrow_mut().push(call.clone());
                Box::pin(Answer(call))
            });
            let host = self.clone();
            let spawn: SpawnTask = Rc::new(move |task| host.tasks.borrow_mut().push(task));
            AppState::with_hooks(Rc::new(AppBackend::new()), send, spawn)
        }

        /// Polls the spawned tasks until a full pass moves none of them.
        fn settle(&self) {
            let mut cx = Context::from_waker(Waker::noop());
            loop {
                let mut tasks = std::mem::take(&mut *self.tasks.borrow_mut());
                let before = tasks.len();
                tasks.retain_mut(|task| task.as_mut().poll(&mut cx).is_pending());
                let finished = before - tasks.len();
                // Tasks spawned while polling queue up behind the survivors.
                let mut spawned = std::mem::take(&mut *self.tasks.borrow_mut());
                let started = spawned.len();
                tasks.append(&mut spawned);
                *self.tasks.borrow_mut() = tasks;
                if finished == 0 && started == 0 {
                    break;
                }
            }
        }

        /// One poll pass over the spawned tasks: newly spawned tasks wait
        /// unpolled, so a test can inspect the settlement before the
        /// conflict re-import it spawned runs.
        fn poll_once(&self) {
            let mut cx = Context::from_waker(Waker::noop());
            let mut tasks = std::mem::take(&mut *self.tasks.borrow_mut());
            tasks.retain_mut(|task| task.as_mut().poll(&mut cx).is_pending());
            let mut spawned = std::mem::take(&mut *self.tasks.borrow_mut());
            tasks.append(&mut spawned);
            *self.tasks.borrow_mut() = tasks;
        }

        /// The keys of the invokes seen so far, in arrival order.
        fn sent(&self) -> Vec<String> {
            self.calls
                .borrow()
                .iter()
                .map(|call| call.key.clone())
                .collect()
        }

        fn answer(&self, index: usize, answer: Result<Value, String>) {
            let call = self.calls.borrow()[index].clone();
            *call.answer.borrow_mut() = Some(answer);
            self.settle();
        }
    }

    /// Seeds the mirror the way the boot snapshot does: a stored
    /// waterline the start evaluation then compares against.
    fn seed_patch_seen(state: &AppState, value: &str) {
        let mut prefs = state.prefs();
        let _ = prefs.write().set_item(PrefKeys::PATCH_SEEN_V1, value);
    }

    fn fresh_manifest_answer() -> Result<Value, String> {
        Ok(json!({ "manifestVersion": "16.18.1", "manifestStale": false }))
    }

    /// Runs one start evaluation over a fake manifest answer, answering
    /// every storage write the evaluation issues with `write_answer`
    /// (in issue order, like the real host would).
    fn drive_patch_start(
        state: &AppState,
        host: &FakeHost,
        answer: Result<Value, String>,
        write_answer: Result<Value, String>,
    ) {
        let mut next = host.calls.borrow().len();
        let mut fut = Box::pin(state.evaluate_patch_start_with(async move { answer }));
        let mut cx = Context::from_waker(Waker::noop());
        for _ in 0..100 {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(()) => return,
                Poll::Pending => {
                    host.settle();
                    if next < host.calls.borrow().len() {
                        host.answer(next, write_answer.clone());
                        next += 1;
                    }
                }
            }
        }
        panic!("the patch start evaluation did not finish");
    }

    #[test]
    fn a_missing_manifest_stale_is_no_fresh_evidence() {
        // Explicit `manifestStale: false` is the only fresh answer; absent,
        // `null`, `true` and a failed call never badge and never write.
        for answer in [
            Ok(json!({ "manifestVersion": "16.18.1" })),
            Ok(json!({ "manifestVersion": "16.18.1", "manifestStale": null })),
            Ok(json!({ "manifestVersion": "16.18.1", "manifestStale": true })),
            Ok(json!({ "manifestStale": false })),
            Err("offline".to_owned()),
        ] {
            assert_eq!(AppState::patch_start_version(answer), None);
        }
        assert_eq!(
            AppState::patch_start_version(fresh_manifest_answer()),
            Some("16.18.1".to_owned())
        );
        // And the evaluation itself stays silent on an absent flag.
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            seed_patch_seen(&state, "16.17");
            drive_patch_start(
                &state,
                &host,
                Ok(json!({ "manifestVersion": "16.18.1" })),
                Ok(Value::Null),
            );
            assert!(!*state.patch_new.peek());
            assert!(host.calls.borrow().is_empty(), "nothing was persisted");
        });
    }

    #[test]
    fn two_real_starts_badge_once_and_persist_the_waterline() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());

            // First start: stored waterline one family behind the fake
            // manifest. Nothing is seeded with the expected outcome —
            // the write below must come out of the evaluation itself.
            let first = host.state();
            seed_patch_seen(&first, "16.17");
            drive_patch_start(&first, &host, fresh_manifest_answer(), Ok(Value::Null));
            assert!(*first.patch_new.peek(), "the first start badges");
            let persisted = host.calls.borrow()[0]
                .value
                .clone()
                .expect("the evaluation persisted the new family");
            assert_eq!(persisted, "16.18");
            assert_eq!(
                first.prefs().peek().get(PrefKeys::PATCH_SEEN_V1),
                Some("16.18")
            );

            // Second start over the persisted value (the boot snapshot of
            // the next launch): same family, no badge, no further write.
            let second = host.state();
            seed_patch_seen(&second, &persisted);
            let calls_before = host.calls.borrow().len();
            drive_patch_start(&second, &host, fresh_manifest_answer(), Ok(Value::Null));
            assert!(!*second.patch_new.peek(), "the second start stays silent");
            assert_eq!(
                host.calls.borrow().len(),
                calls_before,
                "an unchanged family writes nothing"
            );
        });
    }

    #[test]
    fn an_early_patch_visit_persists_without_the_badge() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            seed_patch_seen(&state, "16.17");
            // The visit lands before the start evaluation runs.
            state.switch_tab(TabId::Patch);
            drive_patch_start(&state, &host, fresh_manifest_answer(), Ok(Value::Null));
            assert!(!*state.patch_new.peek());
            assert_eq!(
                state.prefs().peek().get(PrefKeys::PATCH_SEEN_V1),
                Some("16.18"),
                "the waterline still moved"
            );
        });
    }

    #[test]
    fn a_failed_waterline_write_keeps_the_badge_and_rolls_back() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            seed_patch_seen(&state, "16.17");
            drive_patch_start(
                &state,
                &host,
                fresh_manifest_answer(),
                Err("disk full".to_owned()),
            );
            assert!(*state.patch_new.peek(), "the badge stays for this start");
            assert_eq!(
                state.prefs().peek().get(PrefKeys::PATCH_SEEN_V1),
                Some("16.17"),
                "the failed write rolled the mirror back"
            );
        });
    }

    #[test]
    fn writes_leave_one_at_a_time_in_issue_order_whatever_the_answer_order() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            state.store_set(PrefKeys::UI_LANG_V1, "de");
            state.store_set(PrefKeys::MODE_V1, "aram");
            state.store_set(PrefKeys::LIVE_LAYOUT_V1, "[]");
            host.settle();
            assert_eq!(
                host.sent(),
                [PrefKeys::UI_LANG_V1],
                "the second write waits for the answer to the first"
            );

            host.answer(0, Ok(Value::Null));
            assert_eq!(host.sent(), [PrefKeys::UI_LANG_V1, PrefKeys::MODE_V1]);
            host.answer(1, Ok(Value::Null));
            assert_eq!(
                host.sent(),
                [
                    PrefKeys::UI_LANG_V1,
                    PrefKeys::MODE_V1,
                    PrefKeys::LIVE_LAYOUT_V1
                ]
            );
            host.answer(2, Ok(Value::Null));
            assert!(host
                .calls
                .borrow()
                .iter()
                .all(|call| { call.command == CommandName::StorageSet && call.value.is_some() }));
        });
    }

    #[test]
    fn a_newer_snapshot_never_overtakes_an_older_one() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            // Two full snapshots of one key in quick succession: the older
            // one must never be the last the host sees.
            state.store_set(PrefKeys::BUILDS_V2, r#"{"v":1}"#);
            state.store_set(PrefKeys::BUILDS_V2, r#"{"v":2}"#);
            host.settle();
            assert_eq!(host.calls.borrow().len(), 1, "only the older leaves first");

            host.answer(0, Ok(Value::Null));
            let values: Vec<_> = host
                .calls
                .borrow()
                .iter()
                .map(|call| call.value.clone())
                .collect();
            assert_eq!(
                values,
                [Some(r#"{"v":1}"#.to_owned()), Some(r#"{"v":2}"#.to_owned())]
            );
            host.answer(1, Ok(Value::Null));
            assert_eq!(
                state.prefs().peek().get(PrefKeys::BUILDS_V2),
                Some(r#"{"v":2}"#)
            );
        });
    }

    #[test]
    fn the_writes_of_different_surfaces_share_one_chain() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            // The shell and the storage bridges of two tabs each issue their
            // writes the way their surfaces do.
            state.set_mode(Mode::Aram);
            state.with_store(|store| {
                store.write_json(PrefKeys::BUILDS_V2, &json!({ "perChamp": {} }));
                store.set_item(PrefKeys::TARGET_MODE_V1, "manual");
            });
            state.with_store(|store| store.remove_item(PrefKeys::MODE_V1));
            host.settle();
            assert_eq!(host.sent(), [PrefKeys::MODE_V1]);

            for index in 0..4 {
                host.answer(index, Ok(Value::Null));
            }
            assert_eq!(
                host.sent(),
                [
                    PrefKeys::MODE_V1,
                    PrefKeys::BUILDS_V2,
                    PrefKeys::TARGET_MODE_V1,
                    PrefKeys::MODE_V1
                ]
            );
            assert_eq!(
                host.calls.borrow()[3].command,
                CommandName::StorageRemove,
                "the removal keeps its place behind the three sets"
            );
        });
    }

    #[test]
    fn a_failed_write_rolls_back_and_the_chain_goes_on() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            state.store_set(PrefKeys::UI_LANG_V1, "de");
            state.store_set(PrefKeys::MODE_V1, "aram");
            state.store_set(PrefKeys::LIVE_LAYOUT_V1, "[]");
            host.settle();

            host.answer(0, Ok(Value::Null));
            host.answer(1, Err("disk full".to_owned()));
            assert_eq!(
                state.prefs().peek().get(PrefKeys::MODE_V1),
                None,
                "the failed write rolls the visible value back"
            );
            assert_eq!(
                host.sent().last().map(String::as_str),
                Some(PrefKeys::LIVE_LAYOUT_V1),
                "the failure does not stall the chain"
            );
            host.answer(2, Ok(Value::Null));
            assert_eq!(state.prefs().peek().get(PrefKeys::UI_LANG_V1), Some("de"));
            assert_eq!(
                state.prefs().peek().get(PrefKeys::LIVE_LAYOUT_V1),
                Some("[]")
            );
            let mut prefs = state.prefs();
            assert_eq!(prefs.write().take_write_errors(), [PrefKeys::MODE_V1]);
        });
    }

    #[test]
    fn a_write_after_an_idle_chain_starts_it_again() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            state.store_set(PrefKeys::UI_LANG_V1, "de");
            host.settle();
            host.answer(0, Ok(Value::Null));
            state.store_set(PrefKeys::UI_LANG_V1, "en");
            host.settle();
            assert_eq!(host.sent().len(), 2);
            host.answer(1, Ok(Value::Null));
            // Both tickets are confirmed: a foreign change now reaches the map.
            let remote = RemoteChange {
                key: PrefKeys::UI_LANG_V1.to_owned(),
                value: Some("ko".to_owned()),
                source_id: "backend".to_owned(),
            };
            let mut prefs = state.prefs();
            assert!(prefs.write().apply_remote_change(&remote).is_some());
        });
    }

    #[test]
    fn the_carried_items_follow_the_in_game_snapshots() {
        in_runtime(|| {
            let state = AppState::new();
            assert!(state.owned_items().is_empty());

            let mut snapshot = in_game_snapshot();
            state.apply_event(live(&snapshot));
            assert_eq!(state.owned_items(), [6653, 3020, 3089]);
            assert!(state.in_game());

            snapshot["items"] = json!([3074]);
            state.apply_event(live(&snapshot));
            assert_eq!(state.owned_items(), [3074]);
        });
    }

    /// An event with a JSON payload.
    fn event(name: EventName, payload: &Value) -> AppEvent {
        AppEvent {
            name,
            payload: RawValue::from_string(payload.to_string()).expect("valid JSON"),
        }
    }

    #[test]
    fn flush_waits_for_the_writes_issued_before_it_and_reports_their_failures_once() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            state.store_set(PrefKeys::UI_LANG_V1, "de");
            state.store_set(PrefKeys::MODE_V1, "aram");
            host.settle();
            let mut flush: Pin<Box<dyn Future<Output = Result<(), String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush().await }
            });
            let mut cx = Context::from_waker(Waker::noop());
            assert!(
                flush.as_mut().poll(&mut cx).is_pending(),
                "two writes are on their way"
            );
            host.answer(0, Ok(Value::Null));
            assert!(
                flush.as_mut().poll(&mut cx).is_pending(),
                "the second one is still open"
            );
            host.answer(1, Err("disk full".to_owned()));
            assert_eq!(
                flush.as_mut().poll(&mut cx),
                Poll::Ready(Err(companion_core::prefs::WRITE_FAILURE_MESSAGE.to_owned()))
            );
            // The failures were handed over: the next flush starts clean.
            let mut again: Pin<Box<dyn Future<Output = Result<(), String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush().await }
            });
            assert_eq!(again.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
        });
    }

    /// Two flushers, one failed key: the pet's rollback reaches the pet and not
    /// the surface that started its flush later. The global
    /// `take_write_errors` handed the one failure to whichever flush ran first,
    /// so a pet that got an empty answer counted a meal of a refused write.
    #[test]
    fn a_flush_reports_only_the_writes_its_own_caller_issued() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            // The pet takes its position right before its own write.
            let pet = state.write_seq();
            state.store_set(PrefKeys::PET_BOND_V1, "{\"mealsAccepted\":1}");
            host.settle();
            // The other surface starts after the pet's write is queued.
            let other = state.write_seq();
            state.store_set(PrefKeys::MODE_V1, "aram");
            host.settle();
            host.answer(0, Err("refused".to_owned()));
            host.answer(1, Ok(Value::Null));

            let mut cx = Context::from_waker(Waker::noop());
            let mut later: Pin<Box<dyn Future<Output = Vec<String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush_errors_since(other).await }
            });
            assert_eq!(
                later.as_mut().poll(&mut cx),
                Poll::Ready(Vec::new()),
                "a failure of a write issued earlier is not this caller's"
            );
            let mut mine: Pin<Box<dyn Future<Output = Vec<String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush_errors_since(pet).await }
            });
            assert_eq!(
                mine.as_mut().poll(&mut cx),
                Poll::Ready(vec![PrefKeys::PET_BOND_V1.to_owned()]),
                "the pet hears about its own rollback"
            );
            // Both reports were handed over: nothing is left to report twice.
            let mut again: Pin<Box<dyn Future<Output = Vec<String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush_errors_since(pet).await }
            });
            assert_eq!(again.as_mut().poll(&mut cx), Poll::Ready(Vec::new()));
        });
    }

    /// Both directions of the guarded profile write at the app level: the
    /// fake host plays the backend's compare-and-swap — it accepts when
    /// the stored value still matches the carried expectation (the app
    /// wins, a later guarded overlay drop would lose) and answers the
    /// exact conflict text when a foreign commit landed first (the app
    /// loses: rollback without a failure, reported as a conflict).
    #[test]
    fn a_guarded_write_carries_its_expectation_and_wins_when_it_still_matches() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            let key = companion_core::overlay::profiles::PROFILES_KEY;
            state.store_set(key, "old");
            host.settle();
            host.answer(0, Ok(Value::Null));

            let seq = state.write_seq();
            state.store_set_expected(key, "mine", Some("old".to_owned()));
            host.settle();
            assert_eq!(
                host.calls.borrow()[1].expected,
                Some(json!({ "value": "old" })),
                "the guarded write carries the decision-time value"
            );
            host.answer(1, Ok(Value::Null));
            host.settle();
            assert_eq!(state.prefs().peek().get(key), Some("mine"));

            let mut cx = Context::from_waker(Waker::noop());
            let mut conflicts: Pin<Box<dyn Future<Output = Vec<String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush_conflicts_since(seq).await }
            });
            assert_eq!(conflicts.as_mut().poll(&mut cx), Poll::Ready(Vec::new()));
            let mut failures: Pin<Box<dyn Future<Output = Vec<String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush_errors_since(seq).await }
            });
            assert_eq!(failures.as_mut().poll(&mut cx), Poll::Ready(Vec::new()));

            // A legacy write still carries no guard at all.
            state.store_set(key, "legacy");
            host.settle();
            assert_eq!(host.calls.borrow()[2].expected, None);
            host.answer(2, Ok(Value::Null));

            // Expecting absence guards with a null value, not with no field.
            state.store_set_expected("fresh-key", "v", None);
            host.settle();
            assert_eq!(
                host.calls.borrow()[3].expected,
                Some(json!({ "value": null }))
            );
            host.answer(3, Ok(Value::Null));
        });
    }

    #[test]
    fn a_guarded_write_loses_without_a_failure_when_foreign_committed_first() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            let key = companion_core::overlay::profiles::PROFILES_KEY;
            state.store_set(key, "old");
            host.settle();
            host.answer(0, Ok(Value::Null));

            // The decision read "old"; another writer committed meanwhile,
            // so the backend answers the conflict for this key.
            let seq = state.write_seq();
            state.store_set_expected(key, "mine", Some("old".to_owned()));
            host.settle();
            host.answer(1, Err(format!("{STORAGE_CONFLICT_PREFIX}{key}")));
            // One pass settles the write and queues the winner re-import;
            // the re-import itself stays unpolled here.
            host.poll_once();

            // The visible value rolled back to what stood before the write…
            assert_eq!(state.prefs().peek().get(key), Some("old"));
            // …without a storage warning or the MemoryOnly downgrade…
            assert!(!*state.storage_error.peek());
            assert_eq!(*state.storage_verdict.peek(), StorageVerdict::Initialised);

            let mut cx = Context::from_waker(Waker::noop());
            let mut conflicts: Pin<Box<dyn Future<Output = Vec<String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush_conflicts_since(seq).await }
            });
            assert_eq!(
                conflicts.as_mut().poll(&mut cx),
                Poll::Ready(vec![key.to_owned()]),
                "the losing writer is told about its conflict"
            );
            let mut failures: Pin<Box<dyn Future<Output = Vec<String>>>> = Box::pin({
                let state = state.clone();
                async move { state.flush_errors_since(seq).await }
            });
            assert_eq!(
                failures.as_mut().poll(&mut cx),
                Poll::Ready(Vec::new()),
                "a conflict is no failure"
            );
        });
    }

    #[test]
    fn the_overlay_events_reach_the_overlay_model_in_the_order_they_arrive() {
        in_runtime(|| {
            let state = AppState::new();
            state.apply_event(event(
                EventName::OverlayControl,
                &json!({ "enabled": false, "revision": 4 }),
            ));
            // An older snapshot arriving later never rolls the state back.
            state.apply_event(event(
                EventName::OverlayControl,
                &json!({ "enabled": true, "revision": 3 }),
            ));
            let control = state.overlay.peek(|model| model.control.control.get());
            assert_eq!(
                control.map(|snapshot| (snapshot.enabled, snapshot.revision)),
                Some((false, 4))
            );

            state.apply_event(event(
                EventName::OverlayHint,
                &json!({ "kind": "exclusive_fullscreen" }),
            ));
            assert!(state.overlay.facts_peek().fullscreen_hint);
            // A new game ends the hint of the last match.
            state.apply_event(live(&in_game_snapshot()));
            assert!(!state.overlay.facts_peek().fullscreen_hint);
            assert!(state.overlay.facts_peek().live.is_some());
        });
    }

    /// The in-game snapshot with a minimap layout the calibration can use, on
    /// the game `game_id`.
    fn calibratable(game_id: u64) -> Value {
        let mut snapshot = in_game_snapshot();
        snapshot["mapId"] = json!(11);
        snapshot["mapTerrain"] = json!("summoners_rift");
        snapshot["gameId"] = json!(game_id);
        snapshot["hud"] = json!({
            "gameClientRectPx": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
            "flipMinimap": false, "minimapScaleMilli": 1000, "globalScaleMilli": 1000,
        });
        snapshot
    }

    /// The state with the cards bound, the master on, a tracked game on the
    /// game 7 and a detected calibration proposal for it.
    fn state_with_a_proposal() -> AppState {
        use crate::settings::overlay::runtime::with_ctx;
        let state = AppState::new();
        state.apply_event(event(
            EventName::OverlayControl,
            &json!({ "enabled": true, "revision": 1 }),
        ));
        state.overlay.modify(|model| model.control.bind());
        state.apply_event(event(
            EventName::JungleTracker,
            &json!({
                "schemaVersion": 1, "revision": 1, "sessionKey": "sess", "gameTime": 120,
                "status": "tracking", "reason": null,
                "config": { "enabled": true, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
                "observedAtUnixMs": crate::profile::now_ms(), "geometry": null, "jungler": null,
                "probability": null, "sighting": null,
            }),
        ));
        state.apply_event(live(&calibratable(7)));
        let layout = state
            .overlay
            .facts_peek()
            .live
            .and_then(|live| live.layout_key)
            .expect("the snapshot has a layout");
        let context = with_ctx(&state, |model, _, ctx| model.begin_detect(ctx)).expect("a context");
        with_ctx(&state, |model, _, ctx| {
            model.finish_detect(
                ctx,
                &context,
                Ok(&json!({
                    "layoutKey": layout,
                    "rect": { "x": 10, "y": 20, "width": 200, "height": 210 },
                    "confidence": 0.9,
                })),
            );
        });
        assert!(
            state
                .overlay
                .peek(|model| model.settings.proposal().is_some()),
            "the detection produced a proposal"
        );
        state
    }

    fn proposal_stands(state: &AppState) -> bool {
        state
            .overlay
            .peek(|model| model.settings.proposal().is_some())
    }

    #[test]
    fn a_live_context_that_changed_expires_the_proposal_for_good_even_while_nothing_renders() {
        in_runtime(|| {
            // Nothing here renders the settings: only the events run.
            let state = state_with_a_proposal();
            state.apply_event(live(&calibratable(7)));
            assert!(proposal_stands(&state), "the same context keeps it");
            // A -> unavailable -> A: the proposal is gone and stays gone.
            state.apply_event(live(&json!({ "inGame": false })));
            assert!(!proposal_stands(&state), "no live context");
            state.apply_event(live(&calibratable(7)));
            assert!(
                !proposal_stands(&state),
                "the old context coming back revives nothing"
            );

            // A -> B: another game expires it.
            let state = state_with_a_proposal();
            state.apply_event(live(&calibratable(8)));
            assert!(!proposal_stands(&state), "another game");
        });
    }

    #[test]
    fn the_master_switching_off_expires_the_proposal_through_the_event() {
        in_runtime(|| {
            let state = state_with_a_proposal();
            state.apply_event(event(
                EventName::OverlayControl,
                &json!({ "enabled": false, "revision": 2 }),
            ));
            assert!(
                !proposal_stands(&state),
                "the calibration cannot be opened any more"
            );
            state.apply_event(event(
                EventName::OverlayControl,
                &json!({ "enabled": true, "revision": 3 }),
            ));
            assert!(
                !proposal_stands(&state),
                "and the master coming back revives nothing"
            );
        });
    }

    #[test]
    fn a_live_snapshot_gives_the_preview_its_gold_context_and_champion() {
        in_runtime(|| {
            let state = AppState::new();
            let mut snapshot = in_game_snapshot();
            snapshot["gold"] = json!(1234.5);
            snapshot["champion"] = json!("Ahri");
            snapshot["championId"] = json!(103);
            state.apply_event(live(&snapshot));
            let facts = state.overlay.facts_peek();
            assert_eq!(facts.gold, 1234.5);
            assert_eq!(facts.live_champion.as_deref(), Some("Ahri"));
            let context = facts.match_context.expect("a match context");
            assert_eq!(context.champion_id, Some(103));
            assert_eq!(context.mode, companion_core::items::ItemMode::Rift);

            // The game ends: the match is gone, the last gold stays.
            state.apply_event(live(&json!({ "inGame": false })));
            let facts = state.overlay.facts_peek();
            assert_eq!(facts.gold, 1234.5);
            assert!(facts.live_champion.is_none() && facts.match_context.is_none());
        });
    }

    #[test]
    fn a_storage_change_of_a_card_switch_reaches_its_card_whoever_wrote_it() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            let ctx = companion_core::overlay_cards::model::ViewCtx {
                lang: Lang::En,
                now_ms: 0.0,
                in_game: false,
                fullscreen_hint: false,
                live: None,
                speech: true,
                config_status: "",
            };
            let prefs = state.prefs();
            state
                .overlay
                .modify(|model| model.bind(&prefs.peek(), &ctx));
            let items = || {
                state.overlay.peek(|model| {
                    model
                        .card_view(companion_core::overlay_cards::model::ITEMS)
                        .checked
                })
            };
            assert!(items(), "on by default");
            // An own write moves the card through the page's change event.
            state.store_set(PrefKeys::ITEM_PROGRESS_V1, "0");
            assert!(!items());
            host.settle();
            host.answer(0, Ok(Value::Null));
            // A foreign change arrives as an event.
            state.apply_event(event(
                EventName::AppStorageChanged,
                &json!({ "key": PrefKeys::ITEM_PROGRESS_V1, "value": "1", "sourceId": "overlay" }),
            ));
            assert!(items(), "a confirmed foreign value shows");
        });
    }

    #[test]
    fn the_last_inventory_stays_after_the_game_like_the_old_page() {
        in_runtime(|| {
            let state = AppState::new();
            state.apply_event(live(&in_game_snapshot()));
            state.apply_event(live(&json!({ "inGame": false })));
            assert!(!state.in_game(), "the badge goes off");
            assert_eq!(
                state.owned_items(),
                [6653, 3020, 3089],
                "ownedIds only moves with an in-game snapshot"
            );
        });
    }

    #[test]
    fn a_failed_write_shows_the_storage_alert_until_a_later_write_succeeds() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            assert!(!*state.storage_error.peek());
            state.store_set(PrefKeys::ITEM_PROGRESS_V1, "0");
            host.settle();
            host.answer(0, Err("disk full".to_owned()));
            assert!(
                *state.storage_error.peek(),
                "a failed write shows the alert"
            );
            state.store_set(PrefKeys::ITEM_PROGRESS_V1, "1");
            host.settle();
            host.answer(1, Ok(Value::Null));
            assert!(
                *state.storage_error.peek(),
                "a later success does not clear the alert"
            );
        });
    }

    #[test]
    fn the_first_failed_write_downgrades_the_store_to_memory() {
        in_runtime(|| {
            let host = Rc::new(FakeHost::default());
            let state = host.state();
            assert_eq!(
                *state.storage_verdict.peek(),
                StorageVerdict::Initialised,
                "the healthy claim stands until the boot or a write says otherwise"
            );
            state.store_set(PrefKeys::ITEM_PROGRESS_V1, "0");
            host.settle();
            host.answer(0, Err("disk full".to_owned()));
            assert_eq!(
                *state.storage_verdict.peek(),
                StorageVerdict::MemoryOnly,
                "a rolled-back write means the value lives in the mirror only"
            );
            // A later success does not restore the claim: the app cannot prove
            // that everything it missed meanwhile was written back.
            state.store_set(PrefKeys::ITEM_PROGRESS_V1, "1");
            host.settle();
            host.answer(1, Ok(Value::Null));
            assert_eq!(*state.storage_verdict.peek(), StorageVerdict::MemoryOnly);
        });
    }

    /// The verdict label is the word the pet machine's degraded probe reads
    /// (`window.__companionPetStorage`): only an initialised store claims
    /// durability.
    #[test]
    fn a_snapshot_that_is_no_string_map_is_an_error_not_an_empty_store() {
        assert!(snapshot_entries(json!({ "uiLang_v1": "de" })).is_ok());
        assert!(snapshot_entries(json!(42)).is_err());
        assert!(snapshot_entries(json!({ "uiLang_v1": 1 })).is_err());
        assert!(snapshot_entries(Value::Null).is_err());
    }

    #[test]
    fn the_verdict_label_claims_ready_only_for_an_initialised_store() {
        assert_eq!(StorageVerdict::Initialised.label(), "ready");
        assert_eq!(StorageVerdict::Failed.label(), "memory");
        assert_eq!(StorageVerdict::MemoryOnly.label(), "memory");
    }

    /// The stub backend fails every invoke, so the boot walks the failure
    /// path: the store stays empty and usable, the verdict says memory, and
    /// the app runs on — the degraded storage the old page kept working with
    /// (`ui/storage.js` init rejects).
    #[test]
    fn a_failed_boot_keeps_the_store_empty_usable_and_honest() {
        in_runtime(|| {
            let state = AppState::new();
            let mut boot = Box::pin(state.clone().boot_and_pump());
            let mut cx = Context::from_waker(Waker::noop());
            while matches!(boot.as_mut().poll(&mut cx), Poll::Pending) {}
            assert_eq!(
                *state.storage_verdict.peek(),
                StorageVerdict::Failed,
                "nothing was loaded, so the store cannot claim durability"
            );
            assert_eq!(state.storage_verdict.peek().label(), "memory");
            assert!(
                state.prefs().peek().entries().next().is_none(),
                "the failed boot leaves the store empty instead of selling defaults"
            );
            assert!(
                *state.boot_ready.peek(),
                "the app runs on past the failed boot"
            );
        });
    }

    #[test]
    fn the_fullscreen_hint_shows_the_badge_and_modal() {
        in_runtime(|| {
            let state = AppState::new();
            assert!(!state.overlay.facts_peek().fullscreen_hint);
            state.apply_event(event(
                EventName::OverlayHint,
                &json!({ "kind": "exclusive_fullscreen" }),
            ));
            assert!(state.overlay.facts_peek().fullscreen_hint);
        });
    }

    /// How often `step` rendered the reader.
    fn wakes(dom: &mut VirtualDom, renders: &std::cell::Cell<u32>, step: impl FnOnce()) -> u32 {
        let before = renders.get();
        dom.in_runtime(step);
        dom.render_immediate_to_vec();
        renders.get() - before
    }

    /// A reader of the whole store, the way the topbar, the pet host and the
    /// theme, body-mode and `<html lang>` effects read it: only a value that
    /// moved may wake it. A confirmed write, its own echo, a set to the value
    /// already shown, a read-only pass, a drained failure list and a board
    /// call without a mutation move nothing a reader can see.
    #[test]
    fn only_a_visible_change_wakes_the_readers_of_the_store() {
        let host = Rc::new(FakeHost::default());
        let renders = Rc::new(std::cell::Cell::new(0u32));
        let held: Rc<RefCell<Option<AppState>>> = Rc::default();
        let mut dom = VirtualDom::new_with_props(
            {
                let (host, renders, held) = (host.clone(), renders.clone(), held.clone());
                move |_| {
                    let state = use_hook(|| host.state());
                    held.replace(Some(state.clone()));
                    let _mode = state.mode();
                    renders.set(renders.get() + 1);
                    rsx! {}
                }
            },
            (),
        );
        dom.rebuild_in_place();
        let state = held.borrow().clone().expect("the reader mounted");

        let set_mode = || state.store_set(PrefKeys::MODE_V1, "aram");
        assert_eq!(wakes(&mut dom, &renders, set_mode), 1, "a new value");
        let confirm = || {
            host.settle();
            host.answer(0, Ok(Value::Null));
        };
        assert_eq!(wakes(&mut dom, &renders, confirm), 0, "the confirmation");
        let echo = || {
            state.apply_event(event(
                EventName::AppStorageChanged,
                &json!({ "key": PrefKeys::MODE_V1, "value": "aram", "sourceId": SOURCE_ID }),
            ));
        };
        assert_eq!(wakes(&mut dom, &renders, echo), 0, "the own echo");
        assert_eq!(wakes(&mut dom, &renders, set_mode), 0, "the same value");
        assert_eq!(host.sent().len(), 1, "the same value is no write either");
        let read_only = || {
            let shown =
                state.with_store(|store| store.get_item(PrefKeys::MODE_V1).map(str::to_owned));
            assert_eq!(shown.as_deref(), Some("aram"));
        };
        assert_eq!(wakes(&mut dom, &renders, read_only), 0, "a read-only pass");
        let drain = || {
            let mut flush = Box::pin(state.flush_errors());
            let mut cx = Context::from_waker(Waker::noop());
            assert_eq!(flush.as_mut().poll(&mut cx), Poll::Ready(Vec::new()));
        };
        assert_eq!(
            wakes(&mut dom, &renders, drain),
            0,
            "a drained failure list"
        );
        let board = || state.board.champion_tiers_failed(&state, 0);
        assert_eq!(
            wakes(&mut dom, &renders, board),
            0,
            "a board call without a mutation"
        );

        // A foreign value and a rollback move what the readers show.
        let foreign = || {
            state.apply_event(event(
                EventName::AppStorageChanged,
                &json!({ "key": PrefKeys::MODE_V1, "value": "arena", "sourceId": "overlay" }),
            ));
        };
        assert_eq!(wakes(&mut dom, &renders, foreign), 1, "a foreign value");
        assert_eq!(dom.in_runtime(|| state.mode()), Mode::Arena);
        assert_eq!(wakes(&mut dom, &renders, || state.set_mode(Mode::Rift)), 1);
        let refuse = || {
            host.settle();
            host.answer(1, Err("disk full".to_owned()));
        };
        assert_eq!(wakes(&mut dom, &renders, refuse), 1, "a rollback");
        assert_eq!(dom.in_runtime(|| state.mode()), Mode::Arena);
    }
}
