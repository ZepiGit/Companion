//! The static catalogs: `get_item_db` and `get_static_meta` at boot and on
//! every `locale` event (`ui/main.js` `listen("locale")` →
//! `LolData.setLocale`), both asked with `withStatus` so the answers say what
//! `LolData` knows next to the catalogs (`companion_ipc::payloads::catalog`).
//!
//! Every load runs two steps, as `load` and `loadMeta` do: the manifest
//! (`get_data_dragon_version`, `await this.loadVersion()`), one call shared by
//! every request that waits for it, then the catalog of the patch the key
//! names (`version`, `allowFallback` only for a load begun without a catalog
//! in use). `companion_core::catalog_loads` keeps the order: the requests that
//! waited are decided in the order they started once the manifest answered.
//!
//! Each half follows its JS rule. The items follow `LolData.load`
//! (`companion_core::item_status`): a fresh table of the language and patch
//! answers the request, a failure blocks its key for a minute (or the
//! server's wait), a table of the manifest's predecessor is `stale` and blocked
//! like a failure, a load of the key on its way is joined, else a new load
//! starts. The meta follows `LolData.loadMeta` (`companion_core::meta_chain`),
//! keyed by the manifest patch and the language: a request joins the running
//! load of its key, is met by the catalog of its key, fails at once while the
//! lock after a failure of that key is on, and starts a new load otherwise. A
//! language switch and a surface that asks for the names are both such
//! requests. The manifest is the patch the app keys its requests with, and the
//! newest patch for the URL builders and the rail icon.
//!
//! A catalog stays in use until a load installs another one, like
//! `LolData.items` and `LolData.champs`: a running or failed load never takes
//! the names or the items away. `Loading` and `Error` are what a chain shows
//! before it ever held a catalog. Only a cold start takes the catalog of the
//! manifest's predecessor (ui/shared.js:354-355, 500-501); with a catalog in
//! use such an answer is a failure of the newest patch. A new item table keeps
//! the rows of the old one it lacks, with the patch they came from
//! (ui/shared.js:373-375).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use companion_core::assets_url::{parse_item_db, Assets, ItemEntry, StaticMeta};
use companion_core::builds_model::item_db_from_catalog_at;
use companion_core::catalog_loads::{CatalogLoads, ItemStep, ManifestFailure, MetaStep};
use companion_core::champs_model::MetaStart;
use companion_core::item_status::{
    evidence_complete_of_rows, merge_item_rows, CatalogStatus, FailureReport, Installed, ItemAsk,
    ItemReport, ManifestNews,
};
use companion_core::items::ItemDb;
use companion_core::meta_chain::{Applied, MetaAsk, MetaKey, MetaOpen, MetaResult};
use companion_core::prefs::keys as PrefKeys;
use companion_ipc::backend::Backend;
use companion_ipc::payloads::catalog::{
    load_args, manifest_answer_of, ItemDbPayload, MetaStatus, StaticLoadFailure,
};
use companion_ipc::CommandName;
use dioxus::core::{current_scope_id, ReactiveContext};
use dioxus::prelude::*;
use serde_json::Value;

pub use crate::champs::StateCell;
use crate::state::{AppBackend, AppState};

/// The wall clock in milliseconds, injected wherever a failure lock is set or
/// checked so the tests move time by hand.
pub trait Clock {
    fn now_ms(&self) -> u64;
}

/// The clock of the running app: `Date.now()` in the web build (std's clock
/// does not exist there), the system time on the desktop.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        crate::builds::wall_clock_ms()
    }
}

/// One chain's catalog: loading or failed before it ever held one, ready
/// with the catalog in use from the first install on.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum CatalogState<T> {
    #[default]
    Loading,
    Ready(T),
    Error(String),
}

/// A `get_item_db` answer as the item half applies it.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemReply {
    /// The narrow rows the URL builders read.
    pub table: BTreeMap<i64, ItemEntry>,
    /// The full rows, for the tabs that apply the item rules.
    pub rows: Value,
    pub report: ItemReport,
}

/// A `get_static_meta` answer as the meta half applies it: the catalog or
/// the failure, and how the load ended.
#[derive(Debug, Clone, PartialEq)]
pub struct MetaReply {
    pub result: Result<StaticMeta, LoadError>,
    pub status: MetaStatus,
}

/// A failed load as a half applies it: the error text of before and what the
/// host said about the manifest and the wait.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadError {
    pub error: String,
    pub report: FailureReport,
}

impl LoadError {
    /// An error that says nothing more than its text.
    pub fn plain(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            report: FailureReport::default(),
        }
    }
}

/// The pure load state of both catalog chains — Dioxus-free, so the fake
/// backend of the tests drives it without a runtime.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaticDataState {
    /// The manifest step and both halves (`LolData.version`, `load`,
    /// `loadMeta`): the status of the item table in use, its next check, the
    /// blocks and locks after failures, the loads on their way.
    loads: CatalogLoads<String>,
    pub items: CatalogState<BTreeMap<i64, ItemEntry>>,
    pub meta: CatalogState<StaticMeta>,
    /// The `get_item_db` response behind `items`, as received. The narrow
    /// `ItemEntry` rows serve the URL builders; tabs that apply the item
    /// rules (availability, shop search, imports) build their table from the
    /// full rows.
    pub item_rows: Option<Value>,
    /// Counts the item loads that completed with a table: the item-load
    /// callback of the old UI (`LolData.load`, `setLocale`) redraws the builds
    /// manager; a meta load does not.
    pub items_loaded: u64,
}

/// What a full load of both catalogs got (`setLocale`).
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub items: ItemStep,
    pub meta: MetaStep,
}

impl StaticDataState {
    /// The state of a window whose manifest named `version` at `now_ms`
    /// (previews and tests that start past the manifest step).
    #[cfg(test)]
    pub fn knowing_manifest(version: &str, now_ms: u64) -> Self {
        let mut state = Self::default();
        state.manifest_told(
            ManifestNews {
                version: Some(version.to_owned()),
                stale: false,
                recheck_after_ms: Some(companion_core::item_status::VERSION_TTL_MS),
                previous: None,
            },
            now_ms,
        );
        state
    }

    /// The manifest told `news` at `now_ms` without a request that waits for
    /// it: the call on its way, or a call of its own, is answered with it.
    pub fn manifest_told(&mut self, news: ManifestNews, now_ms: u64) {
        let call = match self.loads.manifest_call() {
            Some(call) => call,
            None => self.loads.call_manifest(),
        };
        self.loads.manifest_answered(call, Ok(news), now_ms);
    }

    /// `LolData.setLocale` for `locale` at `now_ms`: the item half asks like
    /// `load()`, the meta half like `loadMeta()`, both after the manifest
    /// step. Nothing held is dropped; a half that never held a catalog shows
    /// its load or its failure.
    pub fn start(&mut self, locale: &str, now_ms: u64) -> Start {
        let items = self.ask_items(locale, now_ms);
        let meta = self.ask_meta(locale, now_ms);
        Start { items, meta }
    }

    /// `LolData.load()` for `locale` at `now_ms`: decided at once, failed, or
    /// waiting for the manifest call.
    pub fn ask_items(&mut self, locale: &str, now_ms: u64) -> ItemStep {
        let step = self.loads.ask_items(locale.to_owned(), now_ms);
        self.show_items(&step);
        step
    }

    /// `loadMeta()` for `locale` at `now_ms`: decided at once, or waiting for
    /// the manifest call under an attempt the surface binds to.
    pub fn ask_meta(&mut self, locale: &str, now_ms: u64) -> MetaStep {
        let step = self.loads.ask_meta(locale, now_ms);
        self.show_meta(&step.start());
        step
    }

    /// `LolData.load()` for `locale` at `now_ms` with the manifest known: the
    /// generation of the item load it begins, if any.
    #[cfg(test)]
    pub fn request_items(&mut self, locale: &str, now_ms: u64) -> Option<u64> {
        match self.ask_items(locale, now_ms) {
            ItemStep::Ready(ItemAsk::Begin(generation)) => Some(generation),
            _ => None,
        }
    }

    /// The manifest call `call` answered at `now_ms`: what it told is known,
    /// and the requests that waited are decided (`take_items`, `take_meta`).
    pub fn manifest_answered(
        &mut self,
        call: u64,
        answer: Result<ManifestNews, ManifestFailure>,
        now_ms: u64,
    ) {
        self.loads.manifest_answered(call, answer, now_ms);
    }

    /// The manifest call on its way, which a waiting request waits for.
    pub fn manifest_call(&self) -> Option<u64> {
        self.loads.manifest_call()
    }

    /// What became of the item request that waited under `number`.
    pub fn take_items(&mut self, number: u64) -> Option<ItemStep> {
        let step = self.loads.take_items(number)?;
        self.show_items(&step);
        Some(step)
    }

    /// The load the meta attempt that waited began, if any; the surface
    /// bound to the attempt reads its outcome.
    pub fn take_meta(&mut self, attempt: u64) -> Option<Option<u64>> {
        let began = self.loads.take_meta(attempt)?;
        let start = match (began, self.loads.meta().outcome(attempt)) {
            (Some(load), _) => MetaStart::Chain(load),
            (None, Some(Ok(()))) => MetaStart::Loaded,
            (None, Some(Err(error))) => MetaStart::Failed(error),
            (None, None) => MetaStart::Chain(attempt),
        };
        self.show_meta(&start);
        Some(began)
    }

    /// The patch the item load `generation` asks for and whether it may take
    /// the predecessor, while it is on its way.
    pub fn item_load(&self, generation: u64) -> Option<(Option<String>, bool)> {
        self.loads
            .items()
            .load_of(generation)
            .map(|(version, cold)| (version.map(str::to_owned), cold))
    }

    /// The predecessor the cold item load `generation` takes, fixed when it
    /// began.
    pub fn item_fallback(&self, generation: u64) -> Option<String> {
        self.loads
            .items()
            .fallback_of(generation)
            .map(str::to_owned)
    }

    /// The same for the meta load `chain`.
    pub fn meta_fallback(&self, chain: u64) -> Option<String> {
        self.loads.meta().fallback_of(chain).map(str::to_owned)
    }

    /// The patch the meta load `chain` asks for and whether it may take the
    /// predecessor, while it is on its way.
    pub fn meta_load(&self, chain: u64) -> Option<(Option<String>, bool)> {
        self.loads
            .meta()
            .load_of(chain)
            .map(|(version, cold)| (version.map(str::to_owned), cold))
    }

    /// A chain that never held a catalog shows the load it waits for, or the
    /// failure that refused it.
    fn show_meta(&mut self, start: &MetaStart) {
        if !matches!(self.meta, CatalogState::Ready(_)) {
            match start {
                MetaStart::Loaded => {}
                MetaStart::Chain(_) => self.meta = CatalogState::Loading,
                MetaStart::Failed(error) => self.meta = CatalogState::Error(error.clone()),
            }
        }
    }

    fn show_items(&mut self, step: &ItemStep) {
        if matches!(self.items, CatalogState::Ready(_)) {
            return;
        }
        match step {
            ItemStep::Ready(ItemAsk::Begin(_)) | ItemStep::Waiting { .. } => {
                self.items = CatalogState::Loading;
            }
            ItemStep::Failed(error) => self.items = CatalogState::Error(error.clone()),
            ItemStep::Ready(_) => {}
        }
    }

    /// Applies the answer of the item load `generation`, which arrived at
    /// `now_ms`: the table installs while the load's key is the one asked for
    /// last, its language the requested one and its patch the newest known,
    /// and a failure turns a table in use `stale` without taking it away.
    /// `false` when nothing changed: the answer lost the race against a newer
    /// request (a late `Ok` and a late `Err` alike).
    pub fn apply_items(
        &mut self,
        generation: u64,
        result: Result<ItemReply, LoadError>,
        now_ms: u64,
    ) -> bool {
        let manifest = self.loads.manifest().clone();
        match result {
            Ok(reply) => {
                let held_version = self.loads.items().table_version().map(str::to_owned);
                match self
                    .loads
                    .items_mut()
                    .installed(generation, &reply.report, &manifest, now_ms)
                {
                    Installed::Overtaken => return false,
                    // The status turned `stale`; the table in use stays.
                    Installed::Refused => return true,
                    Installed::Table => {}
                }
                let mut table = reply.table;
                if let CatalogState::Ready(held) = &self.items {
                    for (id, entry) in held {
                        if table.contains_key(id) {
                            continue;
                        }
                        let mut entry = entry.clone();
                        if entry.asset_version.as_deref().is_none_or(str::is_empty) {
                            entry.asset_version = held_version.clone();
                        }
                        table.insert(*id, entry);
                    }
                }
                self.item_rows = Some(merge_item_rows(
                    self.item_rows.as_ref(),
                    held_version.as_deref(),
                    &reply.rows,
                ));
                self.items = CatalogState::Ready(table);
                self.items_loaded += 1;
                true
            }
            Err(error) => {
                if !self
                    .loads
                    .items_mut()
                    .failed(generation, &error.report, &manifest, now_ms)
                {
                    return false;
                }
                if !matches!(self.items, CatalogState::Ready(_)) {
                    self.items = CatalogState::Error(error.error);
                }
                true
            }
        }
    }

    /// Applies the answer of the meta load `chain`, which arrived at
    /// `now_ms`, with a plain result. Test comfort only: the product path
    /// is [`Self::apply_meta_answer`].
    #[cfg(any(test, feature = "test-support"))]
    pub fn apply_meta(
        &mut self,
        chain: u64,
        result: Result<StaticMeta, String>,
        now_ms: u64,
    ) -> bool {
        let reply = MetaReply {
            result: result.map_err(LoadError::plain),
            status: MetaStatus::default(),
        };
        self.apply_meta_answer(chain, reply, now_ms)
    }

    /// Applies the answer of the meta load `chain` at `now_ms`. The
    /// completion is told to the chain whatever happens to the content: a
    /// load whose key is no longer the requested one, or whose patch the
    /// manifest moved past, resolves without effect; one of the requested key
    /// delivers its own result and moves the lock. A catalog of the
    /// manifest's predecessor is installed under its own patch by a load
    /// begun cold and locks the newest key for the backoff or the server's
    /// longer wait (ui/shared.js:488-495, 599-605); from a load begun with a
    /// catalog held it is a failure of the newest patch. `true` when the
    /// catalog state changed: a load of the requested key installs its
    /// content (an older load never replaces a newer one's), and the newest
    /// one that failed shows its failure unless a catalog is held.
    pub fn apply_meta_answer(&mut self, chain: u64, reply: MetaReply, now_ms: u64) -> bool {
        let MetaReply { result, status, .. } = reply;
        let ended = match &result {
            Ok(_) => status.result(),
            Err(error) => MetaResult::Failed {
                error: error.error.clone(),
                retry_after_ms: error.report.retry_after_ms,
            },
        };
        let version_now = self.loads.manifest().version().map(str::to_owned);
        let applied =
            self.loads
                .meta_mut()
                .complete_result(chain, ended, version_now.as_deref(), now_ms);
        match (applied, result) {
            (Applied::Install, Ok(meta)) => self.meta = CatalogState::Ready(meta),
            (Applied::Fail, Err(error)) if !matches!(self.meta, CatalogState::Ready(_)) => {
                self.meta = CatalogState::Error(error.error)
            }
            _ => return false,
        }
        true
    }

    /// The key a request for `locale` is made with: the patch known now.
    fn key_of(&self, locale: &str) -> MetaKey {
        MetaKey::new(self.loads.manifest().version(), locale)
    }

    /// What a request for the names in `locale` at `now_ms` gets
    /// (`LolData.loadMeta()`) with the manifest known, without changing
    /// anything. A surface that asks before the first load started joins
    /// that first load.
    pub fn meta_ask(&self, locale: &str, now_ms: u64) -> MetaAsk {
        if self.loads.meta().is_pristine() {
            return MetaAsk::Join(1);
        }
        self.loads.meta().ask(self.key_of(locale), now_ms)
    }

    /// The meta half of a surface that asks for `locale` when the request
    /// changes nothing: the manifest is known, the key is the requested one
    /// already and a loaded catalog, a running load or a lock serves it.
    pub fn peek_meta(&self, locale: &str, now_ms: u64) -> Option<MetaStart> {
        if self.loads.meta().is_pristine() {
            return Some(MetaStart::Chain(1));
        }
        if self.loads.manifest().needs_check(now_ms) || self.loads.manifest_pending() {
            return None;
        }
        if !self.loads.meta().is_desired(self.key_of(locale)) {
            return None;
        }
        self.meta_ask(locale, now_ms).start()
    }

    /// The ask of a surface: the request of `locale` at `now_ms`, which makes
    /// its key the requested one and begins a load when nothing serves it.
    /// The caller starts the fetch of a load that began, at once or after the
    /// manifest. The item chain is not reloaded (the old `loadMeta` fetches
    /// the meta alone).
    pub fn open_meta(&mut self, locale: &str, now_ms: u64) -> MetaStep {
        if self.loads.meta().is_pristine() {
            return MetaStep::Ready(MetaOpen {
                start: MetaStart::Chain(1),
                began: None,
            });
        }
        self.ask_meta(locale, now_ms)
    }

    /// What the meta load or attempt `chain` did, for the surface that joined
    /// it: its own result when it completed as the requested key's load,
    /// success when it completed as another key's (the old `loadMeta` of an
    /// overtaken load resolves, after its answers), nothing while it still
    /// runs.
    pub fn meta_outcome(&self, chain: u64) -> Option<Result<(), String>> {
        self.loads.meta().outcome(chain)
    }

    /// `LolData.itemStatus.state` of the item table in use.
    pub fn item_status(&self) -> CatalogStatus {
        self.loads.items().status()
    }

    /// The patch of the item table in use (`LolData.itemVersion`), as its
    /// load reported it.
    pub fn item_version(&self) -> Option<&str> {
        self.loads.items().table_version()
    }

    /// The newest patch known (`LolData.version`): the manifest's, else, from
    /// a host that names none, the patch of the meta in use.
    pub fn latest_patch(&self) -> Option<String> {
        self.newest_patch().map(str::to_owned)
    }

    fn newest_patch(&self) -> Option<&str> {
        self.loads.manifest().version().or(match &self.meta {
            CatalogState::Ready(meta) => Some(meta.version.as_str()),
            _ => None,
        })
    }

    /// The URL-builder state the catalogs in use derive: the newest patch
    /// (`LolData.version`), the item table's own patch (`itemVersion`) and
    /// the meta's (`metaVersion`). `None` fields while a chain never held a
    /// catalog — the builders refuse instead of guessing.
    pub fn assets(&self) -> Assets {
        let items = match &self.items {
            CatalogState::Ready(items) => Some(items.clone()),
            _ => None,
        };
        let meta = match &self.meta {
            CatalogState::Ready(meta) => Some(meta.clone()),
            _ => None,
        };
        let mut assets = Assets::from_catalogs(items, meta);
        assets.version = self.latest_patch();
        assets.item_version = self.item_version().map(str::to_owned);
        assets
    }

    /// Whether [`Self::assets`] would build exactly `assets` from this state,
    /// decided without copying a catalog: a write that left the catalogs as
    /// they were (a load begun, the manifest step, a request joined) keeps the
    /// copy the surfaces share.
    pub fn matches_assets(&self, assets: &Assets) -> bool {
        let items = match &self.items {
            CatalogState::Ready(items) => Some(items),
            _ => None,
        };
        let meta_matches = match &self.meta {
            CatalogState::Ready(meta) => {
                assets.meta_version.as_deref() == Some(meta.version.as_str())
                    && assets.champs.as_ref() == Some(&meta.champions)
                    && assets.runes.as_ref() == Some(&meta.runes)
                    && assets.spells.as_ref() == Some(&meta.spells)
                    && assets.rune_trees == meta.rune_trees
            }
            _ => {
                assets.meta_version.is_none()
                    && assets.champs.is_none()
                    && assets.runes.is_none()
                    && assets.spells.is_none()
                    && assets.rune_trees.is_none()
            }
        };
        assets.version.as_deref() == self.newest_patch()
            && assets.item_version.as_deref() == self.item_version()
            && meta_matches
            && assets.items.as_ref() == items
    }

    /// The item table with the shop rules (`LolData.items`) once both
    /// catalogs are in: the full rows with the champion slugs, the newest
    /// patch (`LolData.version`, the manifest's, which the meta of a
    /// predecessor patch does not name) and the patch of the table in use
    /// (`LolData.itemVersion`), so a historic row the newest table lacks is
    /// never sold.
    pub fn item_db(&self) -> Option<ItemDb> {
        let CatalogState::Ready(meta) = &self.meta else {
            return None;
        };
        let slugs = meta
            .champions
            .iter()
            .map(|(id, champ)| (*id, champ.slug.clone()))
            .collect();
        let latest = self.newest_patch().unwrap_or(meta.version.as_str());
        item_db_from_catalog_at(self.item_rows.as_ref()?, latest, self.item_version(), slugs).ok()
    }
}

/// The effective locale of a load: the client's `locale` event wins, the
/// stored `locale_v1` key next, nothing after that (the backend then applies
/// its own default chain — `ui/shared.js requestedLocale` has no navigator on
/// this side of the webview).
pub(crate) fn desired_locale(event: Option<&str>, stored: Option<&str>) -> String {
    fn non_empty(locale: Option<&str>) -> Option<&str> {
        locale.filter(|locale| !locale.is_empty())
    }
    non_empty(event)
        .or_else(|| non_empty(stored))
        .unwrap_or_default()
        .to_owned()
}

/// The [`LoadError`] of a failed load's error text, as the host reported it.
fn failure_of(text: String) -> LoadError {
    let failure = StaticLoadFailure::from_error_text(&text);
    LoadError {
        report: failure.report(),
        error: failure.error,
    }
}

/// The item half of a `get_item_db` answer in either shape (the envelope of
/// `withStatus`, or the bare table of an older host or the preview mock).
pub fn item_reply_of(result: Result<Value, String>) -> Result<ItemReply, LoadError> {
    match result {
        Ok(reply) => {
            let payload = ItemDbPayload::from_reply(reply).map_err(LoadError::plain)?;
            let table = parse_item_db(&payload.items).map_err(LoadError::plain)?;
            let report = payload.report(|| evidence_complete_of_rows(&payload.items));
            Ok(ItemReply {
                table,
                rows: payload.items,
                report,
            })
        }
        Err(text) => Err(failure_of(text)),
    }
}

/// The meta half of a `get_static_meta` answer: the catalog or the failure,
/// and how the load ended.
pub fn meta_reply_of(result: Result<Value, String>) -> MetaReply {
    match result {
        Ok(value) => {
            let status = MetaStatus::of_reply(&value);
            MetaReply {
                result: StaticMeta::from_value(&value).map_err(LoadError::plain),
                status,
            }
        }
        Err(text) => MetaReply {
            result: Err(failure_of(text)),
            status: MetaStatus::default(),
        },
    }
}

/// The answer of an item load with `table`, from a host that names no
/// manifest. Test scaffolding shared by the catalog and draft chain tests.
#[cfg(test)]
pub(crate) fn reply_of(table: BTreeMap<i64, ItemEntry>) -> ItemReply {
    ItemReply {
        table,
        rows: serde_json::json!({}),
        report: ItemReport {
            version: None,
            manifest: None,
            evidence_complete: true,
            retry_after_ms: None,
            evidence_recheck_after_ms: None,
        },
    }
}

/// The futures that wait for something on its way, by its number: the
/// surfaces that joined an item load (`_itemLoads.get(key)`) wait for that
/// load's end, the requests that wait for the manifest for the end of its
/// call (`_versionLoading`). The end of another one lets them wait on. An end
/// is kept, like a settled promise: a wait for a number that ended already
/// is over at once, so a surface whose join was decided before the load
/// ended but that resumes only after it still goes on.
#[derive(Default)]
pub struct Waiters {
    slots: RefCell<Vec<(u64, Rc<RefCell<WaitSlot>>)>>,
    ended: RefCell<std::collections::BTreeSet<u64>>,
}

#[derive(Default)]
struct WaitSlot {
    done: bool,
    waker: Option<std::task::Waker>,
}

impl Waiters {
    /// Resolves when `number` ended, at once when it ended already. The
    /// check and the registration happen in this call, before any await.
    pub fn wait(&self, number: u64) -> impl std::future::Future<Output = ()> {
        let slot = Rc::new(RefCell::new(WaitSlot {
            done: self.ended.borrow().contains(&number),
            waker: None,
        }));
        if !slot.borrow().done {
            self.slots.borrow_mut().push((number, Rc::clone(&slot)));
        }
        std::future::poll_fn(move |cx| {
            let mut slot = slot.borrow_mut();
            if slot.done {
                std::task::Poll::Ready(())
            } else {
                slot.waker = Some(cx.waker().clone());
                std::task::Poll::Pending
            }
        })
    }

    /// `number` ended: every future waiting for it goes on, and every later
    /// wait for it is over at once.
    pub fn release(&self, number: u64) {
        self.ended.borrow_mut().insert(number);
        self.wake(number);
    }

    /// Lets every future waiting for `number` now go on, without keeping
    /// the end: for a signal that fires again ([`META_SETTLED`]).
    pub fn pulse(&self, number: u64) {
        self.wake(number);
    }

    fn wake(&self, number: u64) {
        let slots = {
            let mut all = self.slots.borrow_mut();
            let (ended, waiting) = std::mem::take(&mut *all)
                .into_iter()
                .partition::<Vec<_>, _>(|(joined, _)| *joined == number);
            *all = waiting;
            ended
        };
        for (_, slot) in slots {
            let mut slot = slot.borrow_mut();
            slot.done = true;
            if let Some(waker) = slot.waker.take() {
                waker.wake();
            }
        }
    }
}

/// The waiters of one window: of the item loads, of the manifest call and of
/// the meta outcomes (pulsed under [`META_SETTLED`] whenever a meta load
/// ends or a waiting attempt is decided; the waiter checks the outcome and
/// registers in the same step, so no pulse is missed).
#[derive(Default)]
pub struct Gates {
    pub items: Waiters,
    pub manifest: Waiters,
    pub meta: Waiters,
}

/// The number the meta waiters wait under: any meta outcome may have
/// changed.
pub(crate) const META_SETTLED: u64 = 0;

/// The manifest step of a request that waits for it: the request that makes
/// the call `call` asks the host (`get_data_dragon_version`) and decides
/// every waiting request, one that waits for another's call waits for its
/// end.
pub(crate) async fn manifest_step(
    cell: &impl StateCell<StaticDataState>,
    backend: &impl Backend,
    clock: &impl Clock,
    gates: &Gates,
    call: Option<u64>,
) {
    match call {
        Some(call) => {
            let answer = backend
                .invoke(CommandName::GetDataDragonVersion, serde_json::json!({}))
                .await;
            let now_ms = clock.now_ms();
            cell.with_state(|state| {
                state.manifest_answered(call, manifest_answer_of(answer), now_ms)
            });
            gates.manifest.release(call);
        }
        None => {
            if let Some(call) = cell.with_state(|state| state.manifest_call()) {
                gates.manifest.wait(call).await;
            }
        }
    }
}

/// An item request decided, after the manifest step when it waited.
async fn decided_items(
    cell: &impl StateCell<StaticDataState>,
    backend: &impl Backend,
    clock: &impl Clock,
    gates: &Gates,
    step: ItemStep,
) -> ItemStep {
    let ItemStep::Waiting { number, call } = step else {
        return step;
    };
    manifest_step(cell, backend, clock, gates, call).await;
    cell.with_state(|state| state.take_items(number))
        .unwrap_or(ItemStep::Ready(ItemAsk::Overtaken))
}

/// The load a meta request began, after the manifest step when it waited.
async fn decided_meta(
    cell: &impl StateCell<StaticDataState>,
    backend: &impl Backend,
    clock: &impl Clock,
    gates: &Gates,
    step: MetaStep,
) -> Option<u64> {
    match step {
        MetaStep::Ready(open) => open.began,
        MetaStep::Waiting { attempt, call } => {
            manifest_step(cell, backend, clock, gates, call).await;
            cell.with_state(|state| state.take_meta(attempt)).flatten()
        }
    }
}

/// `LolData.setLocale` for `locale`: start, the manifest step, invoke, apply
/// — the item answer by the key guards of `load`, the meta by those of
/// `loadMeta` (`_metaDesiredKey`, `this.version`). The two halves run side by
/// side, as `setLocale` awaits neither (ui/shared.js:253-256).
#[cfg(test)]
pub async fn reload(
    cell: &impl StateCell<StaticDataState>,
    backend: &impl Backend,
    clock: &impl Clock,
    locale: &str,
) {
    reload_with(cell, backend, clock, locale, &Gates::default()).await;
}

/// `reload` over the waiters of the window.
pub(crate) async fn reload_with(
    cell: &impl StateCell<StaticDataState>,
    backend: &impl Backend,
    clock: &impl Clock,
    locale: &str,
    gates: &Gates,
) {
    let now_ms = clock.now_ms();
    let start = cell.with_state(|state| state.start(locale, now_ms));
    let items = async {
        let items = decided_items(cell, backend, clock, gates, start.items).await;
        if let ItemStep::Ready(ItemAsk::Begin(generation)) = items {
            run_item_load(cell, backend, clock, locale, generation).await;
            gates.items.release(generation);
        }
    };
    let meta = async {
        let began = decided_meta(cell, backend, clock, gates, start.meta).await;
        gates.meta.pulse(META_SETTLED);
        if let Some(chain) = began {
            run_meta_chain(cell, backend, clock, locale, chain).await;
            gates.meta.pulse(META_SETTLED);
        }
    };
    futures_util::join!(items, meta);
}

/// `await LolData.load()` of a surface before it shows its results
/// (ui/main.js:1469, 2357), in `locale` at `clock`'s now: after the manifest
/// step, a fresh table or the block of a failure serves it at once, the load
/// of its key on its way is awaited, and otherwise the table is loaded again
/// (a partial table after a minute, a table of the manifest's predecessor
/// after its block, a complete one after six hours or a new patch), without
/// any `locale` event. `true` when this call ran a load.
pub(crate) async fn load_items_for(
    cell: &impl StateCell<StaticDataState>,
    backend: &impl Backend,
    clock: &impl Clock,
    locale: &str,
    gates: &Gates,
) -> bool {
    let now_ms = clock.now_ms();
    let step = cell.with_state(|state| state.ask_items(locale, now_ms));
    match decided_items(cell, backend, clock, gates, step).await {
        ItemStep::Ready(ItemAsk::Begin(generation)) => {
            run_item_load(cell, backend, clock, locale, generation).await;
            gates.items.release(generation);
            true
        }
        ItemStep::Ready(ItemAsk::Join(generation)) => {
            gates.items.wait(generation).await;
            false
        }
        _ => false,
    }
}

/// The invoke and the apply of the item load `generation`, which the state
/// began already: the patch its key names, `allowFallback` only for a load
/// begun without a table in use.
pub(crate) async fn run_item_load(
    cell: &impl StateCell<StaticDataState>,
    backend: &impl Backend,
    clock: &impl Clock,
    locale: &str,
    generation: u64,
) {
    let ((version, cold), fallback) = cell.with_state(|state| {
        (
            state.item_load(generation).unwrap_or((None, false)),
            state.item_fallback(generation),
        )
    });
    let reply = backend
        .invoke(
            CommandName::GetItemDb,
            load_args(Some(locale), version.as_deref(), cold, fallback.as_deref()),
        )
        .await;
    let reply = item_reply_of(reply);
    let now_ms = clock.now_ms();
    cell.with_state(|state| state.apply_items(generation, reply, now_ms));
}

/// The invoke and the apply of the meta load `seq`, which the state began
/// already ([`StaticDataState::start`], or [`StaticDataState::open_meta`] of a
/// surface). The begin is a step of its own because a surface that asks must
/// see the load as running right away, before the invoke is polled. The
/// completion is told at the time the answer is in, whatever became of the
/// load meanwhile.
pub(crate) async fn run_meta_chain(
    cell: &impl StateCell<StaticDataState>,
    backend: &impl Backend,
    clock: &impl Clock,
    locale: &str,
    seq: u64,
) {
    let ((version, cold), fallback) = cell.with_state(|state| {
        (
            state.meta_load(seq).unwrap_or((None, false)),
            state.meta_fallback(seq),
        )
    });
    let meta = backend
        .invoke(
            CommandName::GetStaticMeta,
            load_args(Some(locale), version.as_deref(), cold, fallback.as_deref()),
        )
        .await;
    let reply = meta_reply_of(meta);
    let now_ms = clock.now_ms();
    cell.with_state(|state| state.apply_meta_answer(seq, reply, now_ms));
}

/// The Dioxus handle over the pure state: one signal the shell's components
/// read, driven by the reload trigger.
#[derive(Clone)]
pub struct StaticData {
    pub state: Signal<StaticDataState>,
    backend: Rc<AppBackend>,
    /// The locale of the last `setLocale` (or of the boot load); a surface
    /// asks the meta in it. `None` before the first load: the empty locale
    /// (no event, no stored key) is a valid request the backend answers with
    /// its default.
    loading_locale: Signal<Option<String>>,
    /// The `locale` event the last `setLocale` ran for, with its locale: the
    /// trigger runs once per event, and effect re-runs for the same event
    /// never re-enter the backend.
    handled: Signal<Option<(u64, String)>>,
    /// The surfaces awaiting an item load or the manifest call.
    gates: Rc<Gates>,
    /// The catalogs in use as every surface shares them ([`Self::assets`],
    /// [`Self::item_db`]).
    shared: Rc<SharedCatalogs>,
}

/// The catalogs in use, each behind one `Rc`: a mount, a render or a step of
/// a chain takes a clone of the shared table instead of copying every catalog
/// or building the item rules from the raw rows again. Every write of the
/// state raises `stale` (the watch below is subscribed to the state signal,
/// whoever writes it); the next read compares the state with what is held and
/// builds anew only what the write changed. A write that left the catalogs as
/// they were — a request joined, the manifest step, a load begun — keeps the
/// `Rc`s, so a completed load builds each table once.
struct SharedCatalogs {
    stale: Arc<AtomicBool>,
    held: RefCell<HeldCatalogs>,
}

#[derive(Default)]
struct HeldCatalogs {
    assets: Rc<Assets>,
    /// The item table, built on its first read after a change: `None` until
    /// then, `Some(None)` while the catalogs cannot build one.
    item_db: Option<Option<Rc<ItemDb>>>,
    /// The completed item loads and whether rows were there at the last
    /// check. The rows behind the item table change only with a completed
    /// load, or together with the narrow table the assets comparison sees.
    rows: (u64, bool),
    /// [`StaticData::page_assets`] while the page names another item version
    /// than `assets` carries; dropped together with `assets`.
    page_assets: Option<Rc<Assets>>,
}

impl SharedCatalogs {
    /// Starts watching `state`: every write of it marks what is held stale.
    fn watching(state: Signal<StaticDataState>) -> Self {
        let stale = Arc::new(AtomicBool::new(true));
        let raise = {
            let stale = stale.clone();
            move || stale.store(true, Ordering::Relaxed)
        };
        // The context lives as long as the scope that builds the app state; it
        // stays subscribed because nothing ever resets it.
        let watch = ReactiveContext::new_with_callback(
            raise,
            current_scope_id(),
            std::panic::Location::caller(),
        );
        watch.subscribe(state.subscribers());
        Self {
            stale,
            held: RefCell::default(),
        }
    }
}

impl StaticData {
    /// The window's item/manifest waiters. A test that parks a catalog load
    /// holds the same `Gates` `load_items` awaits, then releases the generation
    /// itself. Production never reads this.
    #[cfg(test)]
    pub fn gates(&self) -> Rc<Gates> {
        Rc::clone(&self.gates)
    }
}

impl StaticData {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        let state = Signal::new(StaticDataState::default());
        Self {
            shared: Rc::new(SharedCatalogs::watching(state)),
            state,
            backend,
            loading_locale: Signal::new(None),
            handled: Signal::new(None),
            gates: Rc::new(Gates::default()),
        }
    }

    /// The URL builders over the catalogs in use ([`StaticDataState::assets`]),
    /// shared: the same `Rc` until a write changes the catalogs. Reading does
    /// not subscribe the caller; a render or a memo that follows the catalogs
    /// takes [`Self::read_assets`].
    pub fn assets(&self) -> Rc<Assets> {
        self.refresh_shared();
        Rc::clone(&self.shared.held.borrow().assets)
    }

    /// [`Self::assets`] with the item version the pages name
    /// ([`crate::champs::detail::asset_version`]): the shared `Rc` itself
    /// when the versions agree, else one copy carrying the page's version.
    /// The versions differ while no item table is in (before the first item
    /// load, after a failed one); the copy is then built once and kept until
    /// the catalogs change, not made again on every live tick.
    pub fn page_assets(&self) -> Rc<Assets> {
        self.refresh_shared();
        let version = crate::champs::detail::asset_version_of(&self.state.peek());
        let mut held = self.shared.held.borrow_mut();
        if held.assets.item_version == version {
            return Rc::clone(&held.assets);
        }
        if let Some(page) = held
            .page_assets
            .as_ref()
            .filter(|page| page.item_version == version)
        {
            return Rc::clone(page);
        }
        let mut page = (*held.assets).clone();
        page.item_version = version;
        let page = Rc::new(page);
        held.page_assets = Some(Rc::clone(&page));
        page
    }

    /// [`Self::assets`] for a render, a memo or an effect that follows the
    /// catalogs: it is subscribed to the state, so it runs again after every
    /// write, and gets the same `Rc` back until the catalogs changed.
    pub fn read_assets(&self) -> Rc<Assets> {
        drop(self.state.read());
        self.assets()
    }

    /// The item table with the shop rules over the catalogs in use
    /// ([`StaticDataState::item_db`]), shared like [`Self::assets`] and built
    /// on its first read after a change. `None` until both catalogs are in.
    pub fn item_db(&self) -> Option<Rc<ItemDb>> {
        self.refresh_shared();
        let mut held = self.shared.held.borrow_mut();
        held.item_db
            .get_or_insert_with(|| self.state.peek().item_db().map(Rc::new))
            .clone()
    }

    /// [`Self::item_db`] for a render, a memo or an effect that follows the
    /// catalogs (see [`Self::read_assets`]).
    pub fn read_item_db(&self) -> Option<Rc<ItemDb>> {
        drop(self.state.read());
        self.item_db()
    }

    /// Brings the shared catalogs up to the state once a write marked them
    /// stale: the assets are built anew only when they differ from the held
    /// ones, the item table is dropped (and built on its next read) when the
    /// catalogs or the rows behind it moved.
    fn refresh_shared(&self) {
        if !self.shared.stale.swap(false, Ordering::Relaxed) {
            return;
        }
        let state = self.state.peek();
        let mut held = self.shared.held.borrow_mut();
        let rows = (state.items_loaded, state.item_rows.is_some());
        if !state.matches_assets(&held.assets) {
            held.assets = Rc::new(state.assets());
            held.item_db = None;
            held.page_assets = None;
        } else if held.rows != rows {
            held.item_db = None;
        }
        held.rows = rows;
    }

    /// The reload trigger: the boot load (event `0`) and every `locale`
    /// event run `setLocale` once, a fresh table and a loaded catalog
    /// answering a repeated language without a request.
    pub fn on_locale(&self, event: u64, locale: String) {
        // peek: the trigger runs inside an effect that must not subscribe to
        // the very signals it moves.
        if self.handled.peek().as_ref() == Some(&(event, locale.clone())) {
            return;
        }
        let mut handled = self.handled;
        handled.set(Some((event, locale.clone())));
        let mut loading_locale = self.loading_locale;
        loading_locale.set(Some(locale.clone()));
        let this = self.clone();
        spawn(async move { this.reload(&locale).await });
    }

    /// `await LolData.load()` of a surface, in the language of the last
    /// load ([`load_items_for`]): it resolves once the table in use is the
    /// one to show, after a load of its own or the one on its way.
    pub async fn load_items(&self) {
        let locale = self.loading_locale.peek().clone().unwrap_or_default();
        let loaded = load_items_for(
            &self.state,
            self.backend.as_ref(),
            &SystemClock,
            &locale,
            &self.gates,
        )
        .await;
        if loaded {
            self.publish_loaded_hook(&locale).await;
        }
    }

    /// A surface asks for the names (`LolData.loadMeta()` at the start of a
    /// load that needs them), in the language of the last load. The load a
    /// surface joins is decided here, now, when the manifest is known: the
    /// running load of that key, a failure at once inside its lock, or a load
    /// begun right away; else the surface binds to an attempt that is decided
    /// once the manifest answered. A refusal and a join send no request.
    pub fn open_meta(&self) -> MetaStart {
        let now_ms = SystemClock.now_ms();
        let locale = self.loading_locale.peek().clone().unwrap_or_default();
        // peek: the asking surface must not subscribe to the state it asks,
        // and only a request that changes something writes.
        let served = self.state.peek().peek_meta(&locale, now_ms);
        if let Some(start) = served {
            return start;
        }
        let step = self
            .state
            .with_state(|state| state.open_meta(&locale, now_ms));
        let start = step.start();
        let immediate = match &step {
            MetaStep::Ready(open) => open.began.is_none(),
            MetaStep::Waiting { .. } => false,
        };
        if !immediate {
            let this = self.clone();
            dioxus::core::spawn_forever(async move {
                let backend = this.backend.as_ref();
                let began =
                    decided_meta(&this.state, backend, &SystemClock, &this.gates, step).await;
                this.gates.meta.pulse(META_SETTLED);
                if let Some(seq) = began {
                    run_meta_chain(&this.state, backend, &SystemClock, &locale, seq).await;
                    this.gates.meta.pulse(META_SETTLED);
                }
                this.publish_loaded_hook(&locale).await;
            });
        }
        start
    }

    /// `await LolData.loadMeta()` of a surface (ui/main.js:5389): the meta
    /// request of [`open_meta`](Self::open_meta), awaited until its load or
    /// attempt has an outcome; a catalog in use while another load runs does
    /// not answer for it.
    pub async fn load_meta(&self) -> Result<(), String> {
        match self.open_meta() {
            MetaStart::Loaded => Ok(()),
            MetaStart::Failed(error) => Err(error),
            MetaStart::Chain(chain) => loop {
                if let Some(outcome) = self.state.peek().meta_outcome(chain) {
                    return outcome;
                }
                self.gates.meta.wait(META_SETTLED).await;
            },
        }
    }

    /// [`reload_with`] over the waiters of the window: the surfaces awaiting
    /// the item load or the manifest go on as soon as it ended.
    async fn reload(&self, locale: &str) {
        reload_with(
            &self.state,
            self.backend.as_ref(),
            &SystemClock,
            locale,
            &self.gates,
        )
        .await;
        self.publish_loaded_hook(locale).await;
    }

    /// The web-build test hook the next-suite specs read: the old UI exposes
    /// `LolData` as a window global; the Dioxus build publishes the loaded
    /// item count, the patches, the item status, the number of rune trees
    /// and the locale of the finished load instead. A load that is no longer
    /// the newest request publishes nothing, so the hook never pairs an old
    /// locale with newer catalogs. Web build only: the desktop exe has no
    /// spec reading it, and SSR runs no tasks.
    async fn publish_loaded_hook(&self, locale: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            if self.loading_locale.peek().as_deref() != Some(locale) {
                return;
            }
            // The script is built in its own scope so the state guard never
            // lives across the eval's await.
            let script = {
                let state = self.state.read();
                let (CatalogState::Ready(items), CatalogState::Ready(meta)) =
                    (&state.items, &state.meta)
                else {
                    return;
                };
                let hook = serde_json::json!({
                    "locale": locale,
                    "itemCount": items.len(),
                    "version": meta.version,
                    "patch": companion_core::assets_url::patch_prefix(&meta.version),
                    "latestVersion": state.latest_patch(),
                    "itemStatus": state.item_status().as_str(),
                    "runeTreeCount": meta.rune_trees.as_ref().map(Vec::len),
                });
                format!("window.__companionData = {hook};")
            };
            let _ = dioxus::document::eval(&script).await;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = locale;
        }
    }
}

fn catalog_needed(state: &AppState) -> bool {
    use companion_core::shell::TabId;
    if state.data.champs.trends.needs_names() {
        return true;
    }
    let tab = *state.active_tab.read();
    match tab {
        TabId::Recs | TabId::Builds | TabId::Patch => return true,
        TabId::Settings => {
            if crate::settings::saved_subtab(&state.prefs().read())
                == companion_core::settings_model::SettingsSubtab::Overlay
            {
                return true;
            }
        }
        TabId::Profile if state.profile.state.read().displayed.is_some() => return true,
        TabId::Live if state.in_game() || state.loading.read().snapshot().is_some() => return true,
        _ => {}
    }
    let session = state.live.session.read();
    session.banner_icon().is_some()
        || (tab == TabId::Live && session.phase() == "ChampSelect")
        || (state
            .profile
            .chip()
            .is_some_and(|chip| chip.icon_id.is_some())
            && state.data.static_data.state.read().newest_patch().is_none())
}

/// The first visible consumer takes the latest locale, including events that
/// arrived while no surface needed a catalog.
pub fn use_catalog_loader(state: &AppState) {
    let state = state.clone();
    use_effect(move || {
        if !state.boot_ready() || !catalog_needed(&state) {
            return;
        }
        let event = *state.locale_events.read();
        let event_locale = state.locale.read().clone();
        let prefs = state.prefs();
        let locale = {
            let store = prefs.read();
            desired_locale(Some(&event_locale), store.get(PrefKeys::LOCALE_V1))
        };
        state.data.static_data.on_locale(event, locale);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builds::in_runtime;
    use crate::dom_tests::wait_immediate;
    use companion_core::meta_chain::FAILURE_LOCK_MS;
    use companion_ipc::AppEvent;
    use futures_util::stream::Stream;
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

    #[test]
    fn idle_live_needs_no_catalog_until_a_consumer_appears() {
        use companion_core::shell::TabId;
        in_runtime(|| {
            let mut state = AppState::new();
            assert!(!catalog_needed(&state));
            state.active_tab.set(TabId::Recs);
            assert!(catalog_needed(&state));
            state.active_tab.set(TabId::Live);
            assert!(!catalog_needed(&state));
            state
                .data
                .champs
                .trends
                .hash_changed("#/champions/266/trends/adc".into());
            assert!(catalog_needed(&state));
            state.data.champs.trends.hash_changed("#/profile".into());
            assert!(!catalog_needed(&state));
        });
    }

    /// A clock the test moves by hand.
    #[derive(Default)]
    struct TestClock(Cell<u64>);

    impl Clock for TestClock {
        fn now_ms(&self) -> u64 {
            self.0.get()
        }
    }

    fn clock() -> TestClock {
        TestClock::default()
    }

    /// The manifest answer of a host whose newest patch is `version`, checked
    /// again in six hours.
    fn manifest_of(version: &str) -> Result<Value, String> {
        Ok(serde_json::json!({
            "manifestVersion": version, "manifestStale": false, "manifestRecheckAfterMs": 21_600_000,
        }))
    }

    /// Answers the catalog commands immediately from prepared results (the
    /// manifest names 16.18.1) and records every call with its locale
    /// argument.
    struct FakeBackend {
        item_db: Result<Value, String>,
        static_meta: Result<Value, String>,
        calls: std::cell::RefCell<Vec<(String, String)>>,
    }

    impl FakeBackend {
        fn new(item_db: Result<Value, String>, static_meta: Result<Value, String>) -> Self {
            Self {
                item_db,
                static_meta,
                calls: std::cell::RefCell::new(Vec::new()),
            }
        }

        fn locales_of(&self, command: &str) -> Vec<String> {
            self.calls
                .borrow()
                .iter()
                .filter(|(name, _)| name == command)
                .map(|(_, locale)| locale.clone())
                .collect()
        }
    }

    impl Backend for FakeBackend {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            self.calls.borrow_mut().push((
                cmd.as_str().to_owned(),
                args.get("locale")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            ));
            match cmd {
                CommandName::GetDataDragonVersion => manifest_of("16.18.1"),
                CommandName::GetItemDb => self.item_db.clone(),
                CommandName::GetStaticMeta => self.static_meta.clone(),
                _ => Err(format!("unexpected command {cmd:?}")),
            }
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    /// Parks exactly one invoke (the first) so a newer load can overtake the
    /// parked one mid-flight — the race the sequence counter decides.
    struct DeferredBackend {
        park_first: Cell<bool>,
        /// The answer per (locale, command): fixed when the invoke starts, so
        /// a parked request still carries the answer of its own locale. An
        /// `Err` answer is a failed request.
        answers: HashMap<(String, &'static str), Result<Value, String>>,
        calls: std::cell::RefCell<Vec<(String, String)>>,
    }

    impl Backend for DeferredBackend {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            let locale = args
                .get("locale")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if cmd == CommandName::GetDataDragonVersion {
                return manifest_of("16.18.1");
            }
            self.calls
                .borrow_mut()
                .push((cmd.as_str().to_owned(), locale.clone()));
            let answer = self
                .answers
                .get(&(locale, cmd.as_str()))
                .cloned()
                .expect("a prepared answer");
            if self.park_first.get() {
                self.park_first.set(false);
                park_once().await;
            }
            answer
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    /// Parks the first `get_static_meta` once, after its answer is fixed, and
    /// answers everything else at once.
    struct ParkedMetaBackend {
        inner: DeferredBackend,
        parked: Cell<bool>,
    }

    impl Backend for ParkedMetaBackend {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            let answer = self.inner.invoke(cmd, args).await;
            if cmd == CommandName::GetStaticMeta && !self.parked.replace(true) {
                park_once().await;
            }
            answer
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    /// One pending poll, then ready — the parked invoke resolves as soon as
    /// the test polls again.
    async fn park_once() {
        let mut first = true;
        std::future::poll_fn::<(), _>(move |_| {
            if first {
                first = false;
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
    }

    fn backend_items() -> Value {
        serde_json::json!({
            "3074": {
                "name": "Ravenous Hydra", "gold": 3300, "image": "3074.png",
                "maps": { "11": true }, "sr": true, "from": [3077], "specialRecipe": 0,
                "final": true, "purchasable": true, "inStore": true,
                "tags": ["Damage"], "consumable": false, "acquisition": "purchase",
                "assetVersion": "16.18.1", "locale": "en_US",
                "provenance": {
                    "schema": "dd-item+cdragon-itemdata-v1", "dataDragon": "16.18.1",
                    "cDragonPatch": "16.18", "plugin": null, "catalog": null,
                    "variantKnown": true, "epicness": null, "requiredLevel": null,
                },
            }
        })
    }

    fn backend_meta() -> Value {
        serde_json::json!({
            "version": "16.18.1",
            "champions": {
                "131": { "slug": "Diana", "name": "Diana", "title": "Scorn of the Moon", "abilities": { "Q": "DianaQ.png" } }
            },
            "runes": { "8112": { "icon": "perk-images/Styles/Domination/Electrocute/Electrocute.png", "name": "Electrocute", "tree": 8100 } },
            "spells": { "14": { "img": "SummonerIgnite.png", "name": "Ignite" } },
        })
    }

    /// Every surface shares one catalog and one item table per load: a write
    /// that leaves the catalogs as they were keeps both `Rc`s, any writer's
    /// change of them (a test writing a field included) builds them anew.
    #[test]
    fn the_surfaces_share_one_catalog_until_a_write_changes_it() {
        in_runtime(|| {
            let data = StaticData::new(Rc::new(AppBackend::new()));
            let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta()));
            wait_immediate(reload(&data.state, &backend, &clock(), "en_US"));
            let assets = data.assets();
            let db = data.item_db().expect("both catalogs are in");
            assert_eq!(*assets, data.state.peek().assets());
            assert!(data.state.peek().matches_assets(&assets));

            let mut cell = data.state;
            let unchanged = cell.peek().clone();
            cell.set(unchanged);
            assert!(Rc::ptr_eq(&assets, &data.assets()), "nothing moved");
            let same_db = data.item_db().expect("the table");
            assert!(Rc::ptr_eq(&db, &same_db), "no rebuild of the rules");

            let CatalogState::Ready(mut meta) = cell.peek().meta.clone() else {
                panic!("a meta");
            };
            meta.champions
                .get_mut(&131)
                .expect("Diana")
                .name
                .push_str(" (de)");
            cell.write().meta = CatalogState::Ready(meta);
            let renamed = data.assets();
            assert!(!Rc::ptr_eq(&assets, &renamed), "a new catalog");
            assert_eq!(*renamed, cell.peek().assets());
            assert!(!Rc::ptr_eq(&db, &data.item_db().expect("the table")));
        });
    }

    /// With the meta in and the item load failed, the page names the newest
    /// patch while the shared catalogs carry no item version: the copy the
    /// live board and the draft read is built once and shared until the
    /// catalogs change, not copied on every read.
    #[test]
    fn the_page_assets_are_shared_while_the_item_table_is_missing() {
        in_runtime(|| {
            let data = StaticData::new(Rc::new(AppBackend::new()));
            let backend = FakeBackend::new(Err("CDN HTTP 404".to_owned()), Ok(backend_meta()));
            wait_immediate(reload(&data.state, &backend, &clock(), "en_US"));
            let version = crate::champs::detail::asset_version_of(&data.state.peek());
            assert!(version.is_some(), "the meta names a patch");
            assert_ne!(data.assets().item_version, version, "the versions differ");

            let page = data.page_assets();
            assert_eq!(page.item_version, version);
            let mut expected = (*data.assets()).clone();
            expected.item_version = version.clone();
            assert_eq!(*page, expected, "only the item version differs");
            assert!(Rc::ptr_eq(&page, &data.page_assets()), "built once");

            let CatalogState::Ready(mut meta) = data.state.peek().meta.clone() else {
                panic!("a meta");
            };
            meta.champions
                .get_mut(&131)
                .expect("Diana")
                .name
                .push_str(" (de)");
            let mut cell = data.state;
            cell.write().meta = CatalogState::Ready(meta);
            let renamed = data.page_assets();
            assert!(!Rc::ptr_eq(&page, &renamed), "built anew with the catalogs");
            assert_eq!(
                renamed.champs.as_ref().expect("champions")[&131].name,
                "Diana (de)"
            );
        });
    }

    /// Without a version difference the page reads the shared catalogs as
    /// they are.
    #[test]
    fn the_page_assets_are_the_shared_ones_when_the_versions_agree() {
        in_runtime(|| {
            let data = StaticData::new(Rc::new(AppBackend::new()));
            let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta()));
            wait_immediate(reload(&data.state, &backend, &clock(), "en_US"));
            assert!(Rc::ptr_eq(&data.assets(), &data.page_assets()));
        });
    }

    #[test]
    fn load_fills_both_catalogs_from_the_backend() {
        let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "de_DE"));
        let state = state.into_inner();

        let CatalogState::Ready(items) = &state.items else {
            panic!("the item chain is ready: {:?}", state.items);
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[&3074].name, "Ravenous Hydra");
        // The full rows stay available for the tabs that apply item rules.
        assert_eq!(state.item_rows, Some(backend_items()));
        let CatalogState::Ready(meta) = &state.meta else {
            panic!("the meta chain is ready: {:?}", state.meta);
        };
        assert_eq!(meta.version, "16.18.1");
        // Both commands ran with the requested locale.
        assert_eq!(backend.locales_of("get_item_db"), ["de_DE"]);
        assert_eq!(backend.locales_of("get_static_meta"), ["de_DE"]);
        // The URL builders see the loaded catalogs.
        let assets = state.assets();
        assert_eq!(
            assets.champ_icon_url(131).as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Diana.png")
        );
        assert_eq!(
            assets.icon_url(3074).as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3074.png")
        );
    }

    /// What the real backend parser writes for a real runesReforged.json.
    fn backend_meta_with_trees() -> Value {
        serde_json::from_str(include_str!(
            "../../../companion-ipc/tests/fixtures/static_meta_backend.json"
        ))
        .expect("the fixture is JSON")
    }

    #[test]
    fn the_catalog_carries_the_rune_trees_of_the_backend_answer() {
        let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta_with_trees()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        let assets = state.into_inner().assets();
        let trees = assets.rune_trees.expect("the URL-builder state has trees");
        let ids: Vec<Option<i64>> = trees.iter().map(|tree| tree.id.get()).collect();
        assert_eq!(ids, [8100, 8300, 8000, 8400, 8200].map(Some));
        assert_eq!(trees[2].slots().len(), 4);

        // A producer without the key leaves the catalog without trees, so the
        // boards fall back to the chosen runes.
        let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        assert_eq!(state.into_inner().assets().rune_trees, None);
    }

    /// Answers the manifest and the meta at once and never the item table.
    struct HeldItemsBackend;

    impl Backend for HeldItemsBackend {
        async fn invoke(&self, cmd: CommandName, _args: Value) -> Result<Value, String> {
            match cmd {
                CommandName::GetDataDragonVersion => manifest_of("16.18.1"),
                CommandName::GetItemDb => std::future::pending().await,
                CommandName::GetStaticMeta => Ok(backend_meta()),
                _ => Err(format!("unexpected command {cmd:?}")),
            }
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    #[test]
    fn set_locale_runs_both_halves_side_by_side() {
        // `setLocale` starts `load()` and `loadMeta()` without awaiting one
        // for the other (ui/shared.js:253-256): a held item table does not
        // hold the champion catalog back.
        let state = RefCell::new(StaticDataState::default());
        let clock = clock();
        let mut load = std::pin::pin!(reload(&state, &HeldItemsBackend, &clock, "en_US"));
        let mut cx = Context::from_waker(Waker::noop());
        for _ in 0..4 {
            assert!(
                load.as_mut().poll(&mut cx).is_pending(),
                "the items never answer"
            );
        }
        let state = state.borrow();
        assert_eq!(state.items, CatalogState::Loading);
        assert!(
            matches!(&state.meta, CatalogState::Ready(meta) if meta.version == "16.18.1"),
            "the meta installed while the items are on their way: {:?}",
            state.meta
        );
    }

    #[test]
    fn a_failed_command_shows_the_error_state_independently() {
        let backend = FakeBackend::new(Err("CDN HTTP 404".to_owned()), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        let state = state.into_inner();

        assert_eq!(
            state.items,
            CatalogState::Error("CDN HTTP 404".to_owned()),
            "the item chain carries the invoke error"
        );
        assert!(
            matches!(&state.meta, CatalogState::Ready(meta) if meta.version == "16.18.1"),
            "the meta chain is independent of the item failure"
        );
        assert_eq!(state.item_rows, None, "a failed load keeps no rows");
        // A malformed response is an error state too, not a partial load.
        let backend = FakeBackend::new(Ok(serde_json::json!([])), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        assert!(matches!(&state.borrow().items, CatalogState::Error(_)));
    }

    #[test]
    fn a_newer_load_discards_the_stale_responses() {
        let backend = DeferredBackend {
            park_first: Cell::new(true),
            answers: HashMap::from([
                // The parked de_DE load: both of its responses lose.
                (
                    ("de_DE".to_owned(), "get_item_db"),
                    Ok(serde_json::json!({ "3074": { "name": "DE-Hydra", "gold": 1 } })),
                ),
                (
                    ("de_DE".to_owned(), "get_static_meta"),
                    Ok(
                        serde_json::json!({ "version": "de-patch", "champions": {}, "runes": {}, "spells": {} }),
                    ),
                ),
                // The overtaking en_US load: both of its responses win.
                (
                    ("en_US".to_owned(), "get_item_db"),
                    Ok(serde_json::json!({ "3074": { "name": "EN-Hydra", "gold": 1 } })),
                ),
                (
                    ("en_US".to_owned(), "get_static_meta"),
                    Ok(
                        serde_json::json!({ "version": "en-patch", "champions": {}, "runes": {}, "spells": {} }),
                    ),
                ),
            ]),
            calls: std::cell::RefCell::new(Vec::new()),
        };
        let state = RefCell::new(StaticDataState::default());

        // The de_DE load parks inside its item invoke.
        let moved = clock();
        let mut stale = std::pin::pin!(reload(&state, &backend, &moved, "de_DE"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            stale.as_mut().poll(&mut cx).is_pending(),
            "the first load parks mid-flight"
        );

        // A newer load for another language starts and finishes: the sequence
        // moves on, so the parked responses may no longer render.
        wait_immediate(reload(&state, &backend, &moved, "en_US"));
        wait_immediate(stale);
        let state = state.borrow().clone();

        let CatalogState::Ready(items) = &state.items else {
            panic!("the item chain is ready: {:?}", state.items);
        };
        assert_eq!(items[&3074].name, "EN-Hydra", "the stale de_DE table lost");
        assert_eq!(
            state
                .item_rows
                .as_ref()
                .map(|rows| rows["3074"]["name"].clone()),
            Some(serde_json::json!("EN-Hydra")),
            "the rows belong to the winning table"
        );
        let CatalogState::Ready(meta) = &state.meta else {
            panic!("the meta chain is ready: {:?}", state.meta);
        };
        assert_eq!(meta.version, "en-patch", "the stale de_DE meta lost");
        // Both loads ran both commands, each its two halves side by side;
        // only the newest load's item table applied.
        let recorded = backend.calls.borrow();
        let calls: Vec<(&str, &str)> = recorded
            .iter()
            .map(|(command, locale)| (command.as_str(), locale.as_str()))
            .collect();
        assert_eq!(
            calls,
            [
                ("get_item_db", "de_DE"),
                ("get_static_meta", "de_DE"),
                ("get_item_db", "en_US"),
                ("get_static_meta", "en_US"),
            ]
        );
    }

    #[test]
    fn a_stale_error_never_overwrites_the_newer_catalogs() {
        // The parked de_DE load fails on both commands; the overtaking en_US
        // load succeeds. The late errors must leave the ready state alone.
        let backend = DeferredBackend {
            park_first: Cell::new(true),
            answers: HashMap::from([
                (
                    ("de_DE".to_owned(), "get_item_db"),
                    Err("item timeout".to_owned()),
                ),
                (
                    ("de_DE".to_owned(), "get_static_meta"),
                    Err("meta timeout".to_owned()),
                ),
                (
                    ("en_US".to_owned(), "get_item_db"),
                    Ok(serde_json::json!({ "3074": { "name": "EN-Hydra", "gold": 1 } })),
                ),
                (
                    ("en_US".to_owned(), "get_static_meta"),
                    Ok(
                        serde_json::json!({ "version": "en-patch", "champions": {}, "runes": {}, "spells": {} }),
                    ),
                ),
            ]),
            calls: std::cell::RefCell::new(Vec::new()),
        };
        let state = RefCell::new(StaticDataState::default());

        let moved = clock();
        let mut stale = std::pin::pin!(reload(&state, &backend, &moved, "de_DE"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(stale.as_mut().poll(&mut cx).is_pending());
        wait_immediate(reload(&state, &backend, &moved, "en_US"));
        wait_immediate(stale);

        let state = state.borrow().clone();
        assert!(
            matches!(&state.items, CatalogState::Ready(items) if items[&3074].name == "EN-Hydra"),
            "the stale item error must not replace the newer table: {:?}",
            state.items
        );
        assert!(
            matches!(&state.meta, CatalogState::Ready(meta) if meta.version == "en-patch"),
            "the stale meta error must not replace the newer meta: {:?}",
            state.meta
        );
        // Both stale requests really ran and failed after the newer load.
        let recorded = backend.calls.borrow();
        assert_eq!(
            recorded
                .iter()
                .filter(|(_, locale)| locale == "de_DE")
                .count(),
            2
        );
    }

    /// Starts a full load and returns the number of its meta load.
    fn start_load(state: &mut StaticDataState, locale: &str) -> u64 {
        state
            .start(locale, 0)
            .meta
            .began()
            .expect("the load began a meta load")
    }

    /// Starts a full load and returns the generation of its item load and the
    /// number of its meta load.
    fn start_both(state: &mut StaticDataState, locale: &str) -> (u64, u64) {
        let start = state.start(locale, 0);
        let ItemStep::Ready(ItemAsk::Begin(items)) = start.items else {
            panic!("the load began an item load: {:?}", start.items);
        };
        let chain = start.meta.began().expect("the load began a meta load");
        (items, chain)
    }

    /// A window whose manifest named 16.18.1.
    fn known() -> StaticDataState {
        StaticDataState::knowing_manifest("16.18.1", 0)
    }

    /// Applies a meta answer with `result` and no status.
    fn apply_meta_result(
        state: &mut StaticDataState,
        chain: u64,
        result: Result<StaticMeta, LoadError>,
        now: u64,
    ) -> bool {
        let reply = MetaReply {
            result,
            status: MetaStatus::default(),
        };
        state.apply_meta_answer(chain, reply, now)
    }

    #[test]
    fn a_stale_error_leaves_a_still_loading_chain_loading() {
        let mut state = known();
        let (older_items, older) = start_both(&mut state, "de_DE");
        let (newer_items, _) = start_both(&mut state, "es_ES");
        assert!(!state.apply_items(older_items, Err(LoadError::plain("item timeout")), 0));
        assert!(!state.apply_meta(older, Err("meta timeout".to_owned()), 0));
        assert_eq!(state.items, CatalogState::Loading);
        assert_eq!(state.meta, CatalogState::Loading);
        // The newest load's own error does land.
        assert!(state.apply_items(newer_items, Err(LoadError::plain("item down")), 0));
        assert_eq!(state.items, CatalogState::Error("item down".to_owned()));
        assert_eq!(state.meta, CatalogState::Loading);
    }

    #[test]
    fn stale_applies_are_rejected_and_current_ones_accepted() {
        let mut state = known();
        let (first, _) = start_both(&mut state, "de_DE");
        let (second, _) = start_both(&mut state, "es_ES");
        assert!(
            !state.apply_items(first, Ok(reply_of(BTreeMap::new())), 0),
            "a response of the older chain is discarded"
        );
        assert_eq!(state.items, CatalogState::Loading, "nothing applied");
        assert!(
            state.apply_items(second, Ok(reply_of(BTreeMap::new())), 0),
            "the newest chain applies"
        );
        assert_eq!(state.items, CatalogState::Ready(BTreeMap::new()));
        // A number the counter never issued can never pass.
        assert!(!state.apply_meta(999, Ok(StaticMeta::default()), 0));
        assert!(!state.apply_items(999, Ok(reply_of(BTreeMap::new())), 0));
    }

    /// Answers the item DB always, the meta from a queue (one answer per
    /// call), and can park the first meta call so a newer load overtakes it.
    struct MetaScript {
        meta_answers: RefCell<std::collections::VecDeque<Result<Value, String>>>,
        park_first_meta: Cell<bool>,
        calls: RefCell<Vec<(String, String)>>,
    }

    impl MetaScript {
        fn new(answers: impl IntoIterator<Item = Result<Value, String>>) -> Self {
            Self {
                meta_answers: RefCell::new(answers.into_iter().collect()),
                park_first_meta: Cell::new(false),
                calls: RefCell::new(Vec::new()),
            }
        }

        fn count(&self, command: &str) -> usize {
            self.calls
                .borrow()
                .iter()
                .filter(|(name, _)| name == command)
                .count()
        }
    }

    impl Backend for MetaScript {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            if cmd == CommandName::GetDataDragonVersion {
                return manifest_of("16.18.1");
            }
            let locale = args["locale"].as_str().unwrap_or_default().to_owned();
            self.calls
                .borrow_mut()
                .push((cmd.as_str().to_owned(), locale));
            match cmd {
                CommandName::GetItemDb => Ok(backend_items()),
                CommandName::GetStaticMeta => {
                    let answer = self
                        .meta_answers
                        .borrow_mut()
                        .pop_front()
                        .expect("a prepared meta answer");
                    if self.park_first_meta.replace(false) {
                        park_once().await;
                    }
                    answer
                }
                _ => Err(format!("unexpected command {cmd:?}")),
            }
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    fn meta_of(version: &str) -> Value {
        let mut meta = backend_meta();
        meta["version"] = serde_json::json!(version);
        meta
    }

    #[test]
    fn a_failed_meta_stays_failed_inside_the_lock_and_restarts_once_it_is_over() {
        let backend = MetaScript::new([Err("CDN down".to_owned()), Ok(meta_of("16.18.1"))]);
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        clock.0.set(5_000);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        assert_eq!(
            state.borrow().meta,
            CatalogState::Error("CDN down".to_owned())
        );

        // Inside the lock the ask fails at once and starts nothing.
        for now in [5_000, 5_000 + FAILURE_LOCK_MS - 1] {
            let open = state.borrow_mut().open_meta("de_DE", now);
            assert_eq!(
                open.start(),
                MetaStart::Failed("CDN down".to_owned()),
                "{now}"
            );
            assert_eq!(open.began(), None, "{now}");
            assert_eq!(
                state.borrow().meta,
                CatalogState::Error("CDN down".to_owned()),
                "{now}: the failed state is untouched"
            );
        }
        assert_eq!(backend.count("get_static_meta"), 1, "no request went out");

        // Once the lock is over the ask starts the load itself, before any
        // request is polled, and the surface is bound to it.
        let open = state
            .borrow_mut()
            .open_meta("de_DE", 5_000 + FAILURE_LOCK_MS);
        let seq = open.began().expect("the ask began a new load");
        assert_eq!(open.start(), MetaStart::Chain(seq));
        assert_eq!(state.borrow().meta, CatalogState::Loading);
        assert_eq!(
            state.borrow().meta_ask("de_DE", 5_000 + FAILURE_LOCK_MS),
            MetaAsk::Join(seq),
            "the next surface joins that load"
        );

        clock.0.set(5_000 + FAILURE_LOCK_MS + 20);
        wait_immediate(run_meta_chain(&state, &backend, &clock, "de_DE", seq));
        let state = state.into_inner();
        assert!(
            matches!(&state.meta, CatalogState::Ready(meta) if meta.version == "16.18.1"),
            "the restarted load delivers the table's champion names: {:?}",
            state.meta
        );
        assert_eq!(state.meta_outcome(seq), Some(Ok(())));
        assert!(
            matches!(state.items, CatalogState::Ready(_)),
            "the item chain was never restarted"
        );
        assert_eq!(backend.count("get_item_db"), 1);
        assert_eq!(backend.count("get_static_meta"), 2);
        assert!(
            backend
                .calls
                .borrow()
                .iter()
                .all(|(_, locale)| locale == "de_DE"),
            "the restart asks for the locale of the failed load"
        );
    }

    #[test]
    fn the_lock_counts_from_the_moment_the_failure_arrived() {
        let backend = MetaScript::new([Err("CDN down".to_owned())]);
        backend.park_first_meta.set(true);
        let clock = TestClock::default();
        let state = RefCell::new(known());
        // The invoke is held while the clock runs: the failure arrives at 12_000.
        let seq = start_load(&mut state.borrow_mut(), "de_DE");
        let mut run = std::pin::pin!(run_meta_chain(&state, &backend, &clock, "de_DE", seq));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(run.as_mut().poll(&mut cx).is_pending());
        clock.0.set(12_000);
        wait_immediate(run);
        assert_eq!(
            state
                .borrow()
                .meta_ask("de_DE", 12_000 + FAILURE_LOCK_MS - 1),
            MetaAsk::Refused("CDN down".to_owned())
        );
        assert_eq!(
            state.borrow().meta_ask("de_DE", 12_000 + FAILURE_LOCK_MS),
            MetaAsk::Begin
        );
    }

    #[test]
    fn a_loading_or_ready_meta_is_joined_or_met_never_restarted() {
        let backend = MetaScript::new([Ok(meta_of("16.18.1"))]);
        let state = RefCell::new(StaticDataState::default());
        // Before the first load the first load is joined; nothing starts.
        let open = state.borrow_mut().open_meta("en_US", 0);
        assert_eq!(open.start(), MetaStart::Chain(1));
        assert_eq!(open.began(), None);
        assert_eq!(backend.count("get_static_meta"), 0);
        // Ready, however long ago: met, nothing restarts.
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        let open = state.borrow_mut().open_meta("en_US", 10 * FAILURE_LOCK_MS);
        assert_eq!(open.start(), MetaStart::Loaded);
        assert_eq!(open.began(), None);
        assert_eq!(backend.count("get_static_meta"), 1);
    }

    #[test]
    fn a_restart_that_a_newer_load_overtakes_cannot_replace_it() {
        for stale_answer in [Ok(meta_of("old-patch")), Err("late failure".to_owned())] {
            // Call order: the failing first load, the parked restart, the newer load.
            let backend = MetaScript::new([
                Err("CDN down".to_owned()),
                stale_answer.clone(),
                Ok(meta_of("new-patch")),
            ]);
            let clock = TestClock::default();
            let state = RefCell::new(StaticDataState::default());
            wait_immediate(reload(&state, &backend, &clock, "de_DE"));

            let seq = state
                .borrow_mut()
                .open_meta("de_DE", FAILURE_LOCK_MS)
                .began()
                .expect("the lock is over");
            backend.park_first_meta.set(true);
            let mut restart =
                std::pin::pin!(run_meta_chain(&state, &backend, &clock, "de_DE", seq));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(
                restart.as_mut().poll(&mut cx).is_pending(),
                "the restart parks"
            );
            assert_eq!(state.borrow().meta, CatalogState::Loading);

            // A language switch starts a full reload before the restart answers.
            wait_immediate(reload(&state, &backend, &clock, "en_US"));
            assert_eq!(
                state.borrow().meta_outcome(seq),
                None,
                "the restart has not answered, so it is not done"
            );
            wait_immediate(restart);
            assert!(
                matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.version == "new-patch"),
                "the overtaken restart ({stale_answer:?}) must not replace the newer meta: {:?}",
                state.borrow().meta
            );
            assert_eq!(
                state.borrow().meta_outcome(seq),
                Some(Ok(())),
                "it is done once its answer is in, as success"
            );
        }
    }

    #[test]
    fn an_overtaken_load_is_met_only_when_its_held_answer_arrives() {
        for held in [
            Ok(
                serde_json::json!({ "version": "de-patch", "champions": {}, "runes": {}, "spells": {} }),
            ),
            Err("meta timeout".to_owned()),
        ] {
            let inner = DeferredBackend {
                park_first: Cell::new(false),
                answers: HashMap::from([
                    (
                        ("de_DE".to_owned(), "get_item_db"),
                        Ok(serde_json::json!({ "3074": { "name": "DE-Hydra", "gold": 1 } })),
                    ),
                    (("de_DE".to_owned(), "get_static_meta"), held.clone()),
                    (
                        ("en_US".to_owned(), "get_item_db"),
                        Ok(serde_json::json!({ "3074": { "name": "EN-Hydra", "gold": 1 } })),
                    ),
                    (
                        ("en_US".to_owned(), "get_static_meta"),
                        Ok(
                            serde_json::json!({ "version": "en-patch", "champions": {}, "runes": {}, "spells": {} }),
                        ),
                    ),
                ]),
                calls: std::cell::RefCell::new(Vec::new()),
            };
            let backend = ParkedMetaBackend {
                inner,
                parked: Cell::new(false),
            };
            let state = RefCell::new(StaticDataState::default());
            let moved = clock();
            let mut stale = std::pin::pin!(reload(&state, &backend, &moved, "de_DE"));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(
                stale.as_mut().poll(&mut cx).is_pending(),
                "the de_DE meta load is held"
            );

            // The language switch loads and finishes while the old load is held.
            wait_immediate(reload(&state, &backend, &moved, "en_US"));
            assert!(matches!(&state.borrow().meta, CatalogState::Ready(_)));
            assert_eq!(
                state.borrow().meta_outcome(1),
                None,
                "the held load has not completed: a newer one finishing is no completion"
            );

            wait_immediate(stale);
            assert_eq!(
                state.borrow().meta_outcome(1),
                Some(Ok(())),
                "{held:?}: it resolves when its own answer is in"
            );
            assert!(
                matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.version == "en-patch"),
                "the held answer ({held:?}) never replaces the newer meta"
            );
        }
    }

    #[test]
    fn back_to_a_failed_language_inside_its_lock_sends_no_request_while_the_other_one_is_held() {
        // A fails, B is held in its meta request, and the language goes back
        // to A before the minute is over.
        let backend = MetaScript::new([Err("CDN down".to_owned()), Ok(meta_of("b-patch"))]);
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        clock.0.set(1_000);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        backend.park_first_meta.set(true);
        let mut held_b = std::pin::pin!(reload(&state, &backend, &clock, "es_ES"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(held_b.as_mut().poll(&mut cx).is_pending());
        assert_eq!(backend.count("get_static_meta"), 2);

        clock.0.set(1_000 + FAILURE_LOCK_MS - 1);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        assert_eq!(
            backend.count("get_static_meta"),
            2,
            "no third meta request: A is locked"
        );
        assert_eq!(
            state.borrow().meta,
            CatalogState::Error("CDN down".to_owned()),
            "the language shows the failure at once"
        );
        // A surface that asks now is refused too, and B's late answer changes
        // nothing: B is not the requested language any more.
        assert_eq!(
            state.borrow_mut().open_meta("de_DE", clock.0.get()).start(),
            MetaStart::Failed("CDN down".to_owned())
        );
        wait_immediate(held_b);
        assert_eq!(
            state.borrow().meta,
            CatalogState::Error("CDN down".to_owned())
        );
        assert_eq!(state.borrow().meta_outcome(2), Some(Ok(())));

        // The lock is over: the same request starts the load itself.
        clock.0.set(1_000 + FAILURE_LOCK_MS);
        let backend = MetaScript::new([Ok(meta_of("a-patch"))]);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        assert!(
            matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.version == "a-patch")
        );
        assert_eq!(backend.count("get_static_meta"), 1);
    }

    #[test]
    fn the_original_load_of_a_repeated_language_tells_its_own_result_and_the_newest_one_installs() {
        let mut state = known();
        let first = start_load(&mut state, "de_DE");
        assert_eq!(
            state.open_meta("de_DE", 0).start(),
            MetaStart::Chain(first),
            "a surface joins the first load"
        );
        let second = start_load(&mut state, "es_ES");
        let third = start_load(&mut state, "de_DE");
        assert_eq!((first, second, third), (1, 2, 3));

        // The first load fails while the requested language is de_DE again:
        // its surface hears the failure, the catalog state stays with the
        // third load.
        assert!(!state.apply_meta(first, Err("CDN down".to_owned()), 10));
        assert_eq!(state.meta_outcome(first), Some(Err("CDN down".to_owned())));
        assert_eq!(state.meta, CatalogState::Loading);
        // B was overtaken whatever it got.
        assert!(!state.apply_meta(second, Err("b down".to_owned()), 11));
        assert_eq!(state.meta_outcome(second), Some(Ok(())));
        // A request now joins the running third load, the lock notwithstanding.
        assert_eq!(state.meta_ask("de_DE", 12), MetaAsk::Join(third));
        assert!(state.apply_meta(third, Ok(StaticMeta::default()), 13));
        assert!(matches!(state.meta, CatalogState::Ready(_)));
    }

    #[test]
    fn a_surface_asking_for_the_names_starts_on_the_state_of_the_meta_chain() {
        let mut state = known();
        let now = 1_000;
        assert_eq!(
            state.meta_ask("de_DE", now),
            MetaAsk::Join(1),
            "before the first load the first load is joined"
        );
        assert_eq!(state.peek_meta("de_DE", now), Some(MetaStart::Chain(1)));
        let first = start_load(&mut state, "de_DE");
        assert_eq!(state.meta_ask("de_DE", now), MetaAsk::Join(first));
        state.apply_meta(first, Ok(StaticMeta::default()), now);
        assert_eq!(state.meta_ask("de_DE", now), MetaAsk::Loaded);

        let reload = start_load(&mut state, "es_ES");
        assert_ne!(reload, first);
        assert_eq!(state.meta_ask("es_ES", now), MetaAsk::Join(reload));
        state.apply_meta(reload, Err("CDN down".to_owned()), now);
        assert_eq!(
            state.meta_ask("es_ES", now),
            MetaAsk::Refused("CDN down".to_owned()),
            "a failed language fails the surface while the lock is on"
        );
        assert_eq!(
            state.meta_ask("es_ES", now + FAILURE_LOCK_MS),
            MetaAsk::Begin,
            "and starts over once it is over"
        );
        // Looking is no starting: the state did not move, and the catalog of
        // the first language is still the one in use.
        assert_eq!(state.meta, CatalogState::Ready(StaticMeta::default()));
        assert_eq!(
            state.peek_meta("es_ES", now),
            Some(MetaStart::Failed("CDN down".to_owned())),
            "a request that changes nothing needs no write"
        );
        assert_eq!(
            state.peek_meta("es_ES", now + FAILURE_LOCK_MS),
            None,
            "a request that begins a load does"
        );
        assert_eq!(
            state.peek_meta("de_DE", now),
            None,
            "another language than the requested one changes the request"
        );

        let restart = state
            .open_meta("es_ES", now + FAILURE_LOCK_MS)
            .began()
            .expect("the ask restarts the chain");
        assert_eq!(
            state.meta_ask("es_ES", now + FAILURE_LOCK_MS),
            MetaAsk::Join(restart),
            "the restart is a chain of its own, joined right away"
        );
    }

    #[test]
    fn a_refusal_still_moves_the_requested_language_so_it_is_not_a_read() {
        let mut state = known();
        let failed = start_load(&mut state, "de_DE");
        state.apply_meta(failed, Err("CDN down".to_owned()), 10);
        start_load(&mut state, "es_ES");
        // The de_DE request would be refused, yet it makes de_DE the requested
        // language: the held es_ES load is overtaken by it.
        assert_eq!(
            state.meta_ask("de_DE", 11),
            MetaAsk::Refused("CDN down".to_owned())
        );
        assert_eq!(state.peek_meta("de_DE", 11), None);
        assert_eq!(
            state.open_meta("de_DE", 11).start(),
            MetaStart::Failed("CDN down".to_owned())
        );
        assert_eq!(
            state.peek_meta("de_DE", 11),
            Some(MetaStart::Failed("CDN down".to_owned())),
            "now it is the requested language and asking changes nothing"
        );
    }

    #[test]
    fn a_meta_chain_tells_its_own_outcome_to_the_surface_that_joined_it() {
        let mut state = known();
        let first = start_load(&mut state, "de_DE");
        assert_eq!(state.meta_outcome(first), None, "still running");
        state.apply_meta(first, Err("CDN down".to_owned()), 0);
        assert_eq!(state.meta_outcome(first), Some(Err("CDN down".to_owned())));

        // The next load starts and even ends before anybody looked: the
        // failure is still told, the new load has no outcome until it ends.
        let second = start_load(&mut state, "es_ES");
        assert_eq!(state.meta_outcome(first), Some(Err("CDN down".to_owned())));
        assert_eq!(state.meta_outcome(second), None);
        state.apply_meta(second, Ok(StaticMeta::default()), 1);
        assert_eq!(state.meta_outcome(second), Some(Ok(())));
        assert_eq!(state.meta_outcome(first), Some(Err("CDN down".to_owned())));
    }

    #[test]
    fn a_chain_that_a_newer_one_overtook_is_met_only_when_it_really_completes() {
        let mut state = known();
        let old = start_load(&mut state, "de_DE");
        let new = start_load(&mut state, "es_ES");
        assert_eq!(
            state.meta_outcome(old),
            None,
            "the old load still runs, a newer one starting does not finish it"
        );
        assert_eq!(state.meta_outcome(new), None);
        // Its answer is discarded, its completion is told: the old `loadMeta`
        // resolves, whatever the answer was.
        assert!(!state.apply_meta(old, Err("late failure".to_owned()), 0));
        assert_eq!(state.meta_outcome(old), Some(Ok(())));
        assert_eq!(state.meta, CatalogState::Loading, "the content is dropped");
    }

    /// Answers each command from its own queue (one answer per call) and
    /// records the arguments.
    struct QueueBackend {
        items: RefCell<std::collections::VecDeque<Result<Value, String>>>,
        metas: RefCell<std::collections::VecDeque<Result<Value, String>>>,
        /// The manifest the host names: the first answer's, else 16.18.1.
        manifest: RefCell<Result<Value, String>>,
        calls: RefCell<Vec<(String, Value)>>,
    }

    impl QueueBackend {
        fn new(
            items: impl IntoIterator<Item = Result<Value, String>>,
            metas: impl IntoIterator<Item = Result<Value, String>>,
        ) -> Self {
            let items: std::collections::VecDeque<_> = items.into_iter().collect();
            let metas: std::collections::VecDeque<_> = metas.into_iter().collect();
            let named = items
                .iter()
                .chain(metas.iter())
                .find_map(|answer| match answer {
                    Ok(value) => value["manifestVersion"].as_str().map(str::to_owned),
                    Err(text) => serde_json::from_str::<Value>(text)
                        .ok()
                        .and_then(|value| value["manifestVersion"].as_str().map(str::to_owned)),
                })
                .unwrap_or_else(|| OLD.to_owned());
            Self {
                items: RefCell::new(items),
                metas: RefCell::new(metas),
                manifest: RefCell::new(manifest_of(&named)),
                calls: RefCell::new(Vec::new()),
            }
        }

        fn count(&self, command: &str) -> usize {
            self.calls
                .borrow()
                .iter()
                .filter(|(name, _)| name == command)
                .count()
        }
    }

    impl Backend for QueueBackend {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            self.calls
                .borrow_mut()
                .push((cmd.as_str().to_owned(), args));
            let queue = match cmd {
                CommandName::GetDataDragonVersion => return self.manifest.borrow().clone(),
                CommandName::GetItemDb => &self.items,
                CommandName::GetStaticMeta => &self.metas,
                _ => return Err(format!("unexpected command {cmd:?}")),
            };
            queue
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| Err(format!("no answer left for {cmd:?}")))
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    const NEW: &str = "16.19.1";
    const OLD: &str = "16.18.1";

    /// The `get_item_db` envelope of a host asked `withStatus`: the rows of
    /// `backend_items` of patch `version`, named `name`.
    fn item_envelope(version: &str, manifest: &str, name: &str) -> Value {
        let mut items = backend_items();
        items["3074"]["assetVersion"] = serde_json::json!(version);
        items["3074"]["name"] = serde_json::json!(name);
        serde_json::json!({
            "items": items, "version": version, "manifestVersion": manifest,
            "manifestStale": false, "manifestRecheckAfterMs": 21_600_000,
            "evidenceComplete": true,
        })
    }

    /// The `get_static_meta` answer of a host asked `withStatus`.
    fn meta_envelope(version: &str, manifest: &str) -> Value {
        let mut meta = backend_meta();
        meta["version"] = serde_json::json!(version);
        meta["manifestVersion"] = serde_json::json!(manifest);
        meta["manifestStale"] = serde_json::json!(false);
        meta["manifestRecheckAfterMs"] = serde_json::json!(21_600_000);
        meta
    }

    fn failure_text(manifest: Option<&str>) -> String {
        serde_json::json!({
            "error": "CDN HTTP 503", "manifestVersion": manifest,
            "manifestStale": false, "manifestRecheckAfterMs": 21_600_000,
        })
        .to_string()
    }

    #[test]
    fn both_commands_are_asked_for_their_load_status() {
        let backend = QueueBackend::new(
            [Ok(item_envelope(NEW, NEW, "Hydra"))],
            [Ok(meta_envelope(NEW, NEW))],
        );
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "de_DE"));
        // The manifest step first (`await this.loadVersion()`), once for both
        // halves, then each catalog of the patch it named.
        let calls = backend.calls.borrow();
        assert_eq!(
            calls[0],
            ("get_data_dragon_version".to_owned(), serde_json::json!({}))
        );
        for (_, args) in &calls[1..] {
            assert_eq!(
                args,
                &serde_json::json!({ "locale": "de_DE", "withStatus": true, "version": NEW })
            );
        }
        assert_eq!(calls.len(), 3);
    }

    #[test]
    fn a_table_of_the_previous_patch_is_stale_and_recovers_without_a_restart() {
        // ui/shared.js:378-382: a fallback is `stale` and blocks its key for the
        // backoff; the next `load()` after it installs the newest patch.
        let backend = QueueBackend::new(
            [
                Ok(item_envelope(OLD, NEW, "Hydra (16.18)")),
                Ok(item_envelope(NEW, NEW, "Hydra")),
            ],
            [Ok(meta_envelope(NEW, NEW))],
        );
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        assert_eq!(state.borrow().item_status(), CatalogStatus::Stale);
        let assets = state.borrow().assets();
        assert_eq!(assets.version.as_deref(), Some(NEW), "LolData.version");
        assert_eq!(
            assets.item_version.as_deref(),
            Some(OLD),
            "LolData.itemVersion"
        );
        assert_eq!(
            assets.item_icon_url(3074).as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3074.png")
        );

        // Inside the block the load asks nobody; after it, the newest serves.
        clock.0.set(59_999);
        assert_eq!(
            state.borrow_mut().request_items("en_US", clock.now_ms()),
            None
        );
        clock.0.set(60_000);
        let generation = state
            .borrow_mut()
            .request_items("en_US", clock.now_ms())
            .expect("the block is over");
        wait_immediate(run_item_load(&state, &backend, &clock, "en_US", generation));
        let state = state.into_inner();
        assert_eq!(state.item_status(), CatalogStatus::Ready);
        assert!(
            matches!(&state.items, CatalogState::Ready(items) if items[&3074].name == "Hydra"),
            "{:?}",
            state.items
        );
        assert_eq!(state.assets().item_version.as_deref(), Some(NEW));
        assert_eq!(backend.count("get_item_db"), 2);
        assert_eq!(backend.count("get_static_meta"), 1);
    }

    #[test]
    fn a_partial_table_is_loaded_again_by_a_load_after_a_minute_and_not_before() {
        let mut partial = item_envelope(OLD, OLD, "Hydra");
        partial["evidenceComplete"] = serde_json::json!(false);
        let backend = QueueBackend::new(
            [Ok(partial), Ok(item_envelope(OLD, OLD, "Hydra"))],
            [Ok(meta_envelope(OLD, OLD))],
        );
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        assert_eq!(state.borrow().item_status(), CatalogStatus::Partial);
        // The same language again inside the minute: both catalogs are fresh.
        clock.0.set(59_999);
        let again = state.borrow_mut().start("en_US", clock.now_ms());
        assert_eq!(
            again.items,
            ItemStep::Ready(ItemAsk::Fresh),
            "the partial table is fresh for a minute"
        );
        assert_eq!(again.meta.start(), MetaStart::Loaded);
        assert_eq!(again.meta.began(), None);
        clock.0.set(60_000);
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        assert_eq!(state.borrow().item_status(), CatalogStatus::Ready);
        assert_eq!(backend.count("get_item_db"), 2);
        assert_eq!(backend.count("get_static_meta"), 1, "the meta was met");
    }

    #[test]
    fn a_failed_item_load_still_tells_the_newest_patch_for_the_icons() {
        // ui/shared.js:222-226: `LolData.version` is set before the table is
        // asked for, so `itemIconUrl` names the patch without any table.
        let backend = QueueBackend::new(
            [Err(failure_text(Some(NEW)))],
            [Err("CDN HTTP 503".to_owned())],
        );
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        let state = state.into_inner();
        assert_eq!(state.items, CatalogState::Error("CDN HTTP 503".to_owned()));
        assert_eq!(state.item_status(), CatalogStatus::Unavailable);
        assert_eq!(state.latest_patch().as_deref(), Some(NEW));
        assert_eq!(
            state.assets().item_icon_url(3074).as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.19.1/img/item/3074.png")
        );
    }

    #[test]
    fn a_plain_meta_failure_at_boot_counts_once_the_items_named_the_patch() {
        // The item answer names the manifest patch while the first meta load
        // runs; the meta load then fails with a text that names none (a
        // transport error). The failure is that load's: the catalog shows it,
        // and its language and patch are locked.
        let backend = QueueBackend::new(
            [Ok(item_envelope(OLD, OLD, "Hydra"))],
            [Err("pipe closed".to_owned())],
        );
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        let state = state.into_inner();
        assert_eq!(state.meta, CatalogState::Error("pipe closed".to_owned()));
        assert_eq!(state.meta_outcome(1), Some(Err("pipe closed".to_owned())));
        assert_eq!(
            state.meta_ask("en_US", 1),
            MetaAsk::Refused("pipe closed".to_owned())
        );
    }

    #[test]
    fn the_meta_chain_keys_by_patch_and_language() {
        // The counterexample of the review: A on V1 with a surface joined, B
        // after the manifest moved, back to A, whose V2 load succeeds; then the
        // old A/V1 load fails. `loadMeta` resolves the old attempt
        // (`this.version === version`), the catalog stays the V2 one.
        let mut state = known();
        let boot = start_load(&mut state, "en_US");
        let news_v1 = ManifestNews {
            version: Some(OLD.to_owned()),
            stale: false,
            recheck_after_ms: Some(21_600_000),
            previous: None,
        };
        let news_v2 = ManifestNews {
            version: Some(NEW.to_owned()),
            ..news_v1.clone()
        };
        let meta = |version: &str| StaticMeta {
            version: version.to_owned(),
            ..StaticMeta::default()
        };
        let _ = news_v1;
        assert!(apply_meta_result(&mut state, boot, Ok(meta(OLD)), 0));
        let first_a = start_load(&mut state, "de_DE");
        assert_eq!(
            state.open_meta("de_DE", 1).start(),
            MetaStart::Chain(first_a)
        );
        // The manifest named V2 meanwhile.
        state.manifest_told(news_v2, 1);
        start_load(&mut state, "es_ES");
        let second_a = start_load(&mut state, "de_DE");
        assert!(apply_meta_result(&mut state, second_a, Ok(meta(NEW)), 2));
        assert_eq!(state.latest_patch().as_deref(), Some(NEW));
        assert!(!apply_meta_result(
            &mut state,
            first_a,
            Err(LoadError::plain("CDN down")),
            3
        ));
        assert_eq!(
            state.meta_outcome(first_a),
            Some(Ok(())),
            "the old patch's load resolves the surface that joined it"
        );
        assert!(matches!(&state.meta, CatalogState::Ready(meta) if meta.version == NEW));
        assert_eq!(
            state.meta_ask("de_DE", 4),
            MetaAsk::Loaded,
            "and leaves no lock"
        );
    }

    #[test]
    fn a_failed_reload_keeps_the_old_catalogs_visible() {
        // `LolData` keeps `items` and `champs` until a new catalog is installed
        // (ui/shared.js:374-392, 480-500, 590-625): neither the running reload
        // of another language nor its failure takes them away.
        let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        let before = state.borrow().assets();
        assert!(before.champ_icon_url(131).is_some());

        // The switch to German starts: nothing is taken away meanwhile.
        let start = state.borrow_mut().start("de_DE", 10);
        let chain = start.meta.began().expect("a meta load of its own");
        assert!(
            matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.champions[&131].name == "Diana"),
            "the names stay while the reload runs: {:?}",
            state.borrow().meta
        );
        assert!(
            matches!(&state.borrow().items, CatalogState::Ready(items) if items[&3074].name == "Ravenous Hydra"),
            "the table stays while the reload runs: {:?}",
            state.borrow().items
        );

        // Both commands fail: the old catalogs are still what the app shows.
        state
            .borrow_mut()
            .apply_meta(chain, Err("CDN down".to_owned()), 20);
        let failing = FakeBackend::new(Err("CDN down".to_owned()), Err("CDN down".to_owned()));
        wait_immediate(reload(&state, &failing, &clock(), "de_DE"));
        let after = state.borrow();
        assert!(
            matches!(&after.meta, CatalogState::Ready(meta) if meta.version == "16.18.1"),
            "a failed meta reload keeps the old names: {:?}",
            after.meta
        );
        assert!(
            matches!(&after.items, CatalogState::Ready(items) if items[&3074].name == "Ravenous Hydra"),
            "a failed item reload keeps the old table: {:?}",
            after.items
        );
        assert_eq!(after.item_rows, Some(backend_items()));
        assert_eq!(
            after.assets().champ_icon_url(131),
            before.champ_icon_url(131)
        );
        assert_eq!(after.assets().icon_url(3074), before.icon_url(3074));
    }

    fn news(version: &str, recheck_after_ms: u64) -> ManifestNews {
        ManifestNews {
            version: Some(version.to_owned()),
            stale: false,
            recheck_after_ms: Some(recheck_after_ms),
            previous: None,
        }
    }

    fn named_meta(version: &str, name: &str) -> StaticMeta {
        let mut meta = StaticMeta::from_value(&backend_meta()).expect("the meta parses");
        meta.version = version.to_owned();
        if let Some(diana) = meta.champions.get_mut(&131) {
            diana.name = name.to_owned();
        }
        meta
    }

    fn champion_name(state: &StaticDataState) -> Option<String> {
        match &state.meta {
            CatalogState::Ready(meta) => Some(meta.champions.get(&131)?.name.clone()),
            _ => None,
        }
    }

    #[test]
    fn a_request_after_the_manifest_window_loads_the_new_patch_instead_of_joining_the_old_load() {
        // `loadMeta` awaits `loadVersion()` before it builds the key
        // (ui/shared.js:484-487, 492): once the manifest window is over, a
        // request for the language whose old-patch load still runs waits for
        // the manifest call. An old answer before that call answered keeps its
        // own outcome (a success installs, a failure fails the attempt that
        // joined it); one after it counts no more. The new load is begun warm
        // when the old one installed meanwhile (`!this.metaVersion` after the
        // await), so it asks without the predecessor.
        for (old_result, before_release) in [
            (Ok(named_meta(OLD, "Diana (16.18)")), true),
            (Err(LoadError::plain("CDN down")), true),
            (Ok(named_meta(OLD, "Diana (16.18)")), false),
            (Err(LoadError::plain("CDN down")), false),
        ] {
            let mut state = StaticDataState::default();
            state.manifest_told(news(OLD, 1_000), 0);
            let boot = start_load(&mut state, "en_US");
            assert!(apply_meta_result(
                &mut state,
                boot,
                Ok(named_meta(OLD, "Diana")),
                0
            ));
            let old = state
                .start("de_DE", 10)
                .meta
                .began()
                .expect("the switch loads German");

            let MetaStep::Waiting {
                attempt,
                call: Some(call),
            } = state.open_meta("de_DE", 2_000)
            else {
                panic!("after the window the manifest is asked, the old load not joined");
            };
            let MetaStep::Waiting {
                attempt: second,
                call: None,
            } = state.open_meta("de_DE", 2_001)
            else {
                panic!("a second request waits for the same manifest call");
            };

            let failed = old_result.is_err();
            let answer_old = |state: &mut StaticDataState| {
                apply_meta_result(state, old, old_result.clone(), 2_100)
            };
            let installed = if before_release {
                answer_old(&mut state)
            } else {
                false
            };
            state.manifest_answered(call, Ok(news(NEW, 21_600_000)), 2_150);
            let new = state
                .take_meta(attempt)
                .flatten()
                .expect("the request loads the new patch");
            assert_eq!(
                new, attempt,
                "the load keeps the number the surface bound to"
            );
            assert_eq!(state.take_meta(second), Some(None), "the second joins it");
            if before_release {
                if failed {
                    assert!(!installed, "the names in use stay");
                    assert_eq!(state.meta_outcome(old), Some(Err("CDN down".to_owned())));
                    assert_eq!(champion_name(&state).as_deref(), Some("Diana"));
                } else {
                    assert!(installed);
                    assert_eq!(state.meta_outcome(old), Some(Ok(())));
                    assert_eq!(champion_name(&state).as_deref(), Some("Diana (16.18)"));
                }
            } else {
                assert!(
                    !answer_old(&mut state),
                    "after the manifest it counts no more"
                );
                assert_eq!(state.meta_outcome(old), Some(Ok(())));
                assert_eq!(champion_name(&state).as_deref(), Some("Diana"));
            }
            assert_eq!(
                state.meta_load(new),
                Some((Some(NEW.to_owned()), false)),
                "a catalog is held: no predecessor"
            );
            assert!(apply_meta_result(
                &mut state,
                new,
                Ok(named_meta(NEW, "Diana (16.19)")),
                2_200
            ));
            assert_eq!(champion_name(&state).as_deref(), Some("Diana (16.19)"));
            assert_eq!(state.meta_outcome(second), Some(Ok(())));
            assert_eq!(state.meta_ask("de_DE", 2_300), MetaAsk::Loaded);
        }
    }

    /// The `get_static_meta` answer of a host that fell back to `version`
    /// because the manifest's `manifest` failed.
    fn meta_fallback(version: &str, manifest: &str, retry_after_ms: Option<u64>) -> Value {
        let mut meta = meta_envelope(version, manifest);
        meta["fallbackError"] = serde_json::json!("championFull: CDN HTTP 503");
        if let Some(wait) = retry_after_ms {
            meta["retryAfterMs"] = serde_json::json!(wait);
        }
        meta
    }

    #[test]
    fn a_fallback_meta_catalog_is_asked_again_after_its_lock_and_the_newest_patch_installs() {
        // ui/shared.js:488-495, 599-605: the predecessor's catalog is
        // `metaVersion`, the newest key is locked for the backoff, a request
        // inside the lock is met by the catalog of its language, and the
        // first one after it asks the host for the newest patch.
        let backend = QueueBackend::new(
            [Ok(item_envelope(NEW, NEW, "Hydra"))],
            [
                Ok(meta_fallback(OLD, NEW, None)),
                Ok(meta_envelope(NEW, NEW)),
            ],
        );
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        assert!(
            matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.version == OLD),
            "{:?}",
            state.borrow().meta
        );
        assert_eq!(state.borrow().meta_outcome(1), Some(Ok(())));

        clock.0.set(59_999);
        let inside = state.borrow_mut().open_meta("en_US", clock.now_ms());
        assert_eq!(inside.start(), MetaStart::Loaded);
        assert_eq!(inside.began(), None, "the lock asks nobody");

        clock.0.set(60_000);
        let after = state.borrow_mut().open_meta("en_US", clock.now_ms());
        let seq = after
            .began()
            .expect("after the lock the newest patch is asked");
        wait_immediate(run_meta_chain(&state, &backend, &clock, "en_US", seq));
        assert!(
            matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.version == NEW),
            "{:?}",
            state.borrow().meta
        );
        assert_eq!(backend.count("get_static_meta"), 2);
    }

    #[test]
    fn a_fallback_meta_catalog_waits_for_a_later_retry_after() {
        // `_metaFailedUntil = Math.max(now + REVALIDATE_BACKOFF_MS,
        // currentError.retryAt)` (ui/shared.js:605).
        let backend = QueueBackend::new(
            [Ok(item_envelope(NEW, NEW, "Hydra"))],
            [
                Ok(meta_fallback(OLD, NEW, Some(300_000))),
                Ok(meta_envelope(NEW, NEW)),
            ],
        );
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        for now in [60_000, 299_999] {
            let open = state.borrow_mut().open_meta("en_US", now);
            assert_eq!(open.began(), None, "the server's wait holds at {now}");
        }
        let open = state.borrow_mut().open_meta("en_US", 300_000);
        assert!(open.began().is_some(), "the wait is over");
    }

    /// The `get_item_db` envelope of a host that fell back to `version`.
    fn item_fallback(version: &str, manifest: &str, name: &str) -> Value {
        let mut envelope = item_envelope(version, manifest, name);
        envelope["fallbackError"] = serde_json::json!("item.json: CDN HTTP 404");
        envelope
    }

    #[test]
    fn a_language_switch_whose_newest_patch_fails_keeps_both_catalogs_of_the_newest_patch() {
        // Only a cold start tries the manifest's predecessor (`!this.itemVersion`,
        // `!this.metaVersion`, ui/shared.js:354-355, 500-501): a later load whose
        // newest patch fails keeps the catalogs in use and locks the newest key,
        // even when the host served the predecessor's catalog.
        let backend = QueueBackend::new(
            [
                Ok(item_envelope(NEW, NEW, "Hydra")),
                Ok(item_fallback(OLD, NEW, "Hydra (de 16.18)")),
                Ok(item_envelope(NEW, NEW, "Hydra (de)")),
            ],
            [
                Ok(meta_envelope(NEW, NEW)),
                Ok(meta_fallback(OLD, NEW, None)),
                Ok(meta_envelope(NEW, NEW)),
            ],
        );
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        clock.0.set(10);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        {
            let state = state.borrow();
            assert!(
                matches!(&state.items, CatalogState::Ready(items) if items[&3074].name == "Hydra"),
                "the table of the newest patch stays: {:?}",
                state.items
            );
            assert_eq!(state.item_status(), CatalogStatus::Stale);
            assert_eq!(state.assets().item_version.as_deref(), Some(NEW));
            assert!(
                matches!(&state.meta, CatalogState::Ready(meta) if meta.version == NEW),
                "the names of the newest patch stay: {:?}",
                state.meta
            );
            assert_eq!(
                state.meta_ask("de_DE", 20),
                MetaAsk::Refused("championFull: CDN HTTP 503".to_owned()),
                "the newest key of the new language is locked"
            );
        }
        assert_eq!(state.borrow_mut().request_items("de_DE", 59_999), None);

        clock.0.set(60_010);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        let state = state.borrow();
        assert!(
            matches!(&state.items, CatalogState::Ready(items) if items[&3074].name == "Hydra (de)"),
            "{:?}",
            state.items
        );
        assert_eq!(state.item_status(), CatalogStatus::Ready);
        assert_eq!(backend.count("get_item_db"), 3);
        assert_eq!(backend.count("get_static_meta"), 3);
    }

    #[test]
    fn a_new_patch_keeps_the_rows_it_removed_with_their_own_patch() {
        // `this.items = { ...(this.items || {}), ...next.items }`
        // (ui/shared.js:373-375): a historic id stays readable with the patch
        // it came from.
        let mut newest = item_envelope(NEW, NEW, "Hydra");
        let mut rows = serde_json::Map::new();
        let mut shoes = backend_items()["3074"].clone();
        shoes["name"] = serde_json::json!("Sorcerer's Shoes");
        shoes["assetVersion"] = serde_json::json!(NEW);
        rows.insert("3020".to_owned(), shoes);
        newest["items"] = Value::Object(rows);
        let backend = QueueBackend::new(
            [Ok(item_envelope(OLD, OLD, "Ravenous Hydra")), Ok(newest)],
            [Ok(meta_envelope(OLD, OLD))],
        );
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        clock.0.set(21_600_000);
        *backend.manifest.borrow_mut() = manifest_of(NEW);
        assert!(
            wait_immediate(load_items_for(
                &state,
                &backend,
                &clock,
                "en_US",
                &Gates::default()
            )),
            "the manifest window is over: the manifest names the new patch"
        );
        let state = state.borrow();
        let CatalogState::Ready(items) = &state.items else {
            panic!("a table: {:?}", state.items);
        };
        assert_eq!(items[&3020].asset_version.as_deref(), Some(NEW));
        assert_eq!(
            items.get(&3074).map(|row| row.name.as_str()),
            Some("Ravenous Hydra"),
            "the removed id stays readable"
        );
        assert_eq!(items[&3074].asset_version.as_deref(), Some(OLD));
        let rows = state.item_rows.as_ref().expect("rows");
        assert_eq!(rows["3074"]["assetVersion"], OLD);
        assert_eq!(rows["3020"]["assetVersion"], NEW);
        assert_eq!(
            state.assets().item_icon_url(3074).as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3074.png"),
            "its icon keeps its own patch"
        );
        assert_eq!(state.assets().item_version.as_deref(), Some(NEW));
        // The rules of the table never sell the historic row
        // (ui/shared.js:700-701), and only the current rows are found by name.
        let db = state.item_db().expect("the tab's table");
        let rift = companion_core::items::ItemContext::from_json(
            &serde_json::json!({ "mode": "RIFT", "mapId": 11 }),
        );
        let shop = companion_core::items::Purpose::Shop;
        assert_eq!(
            db.availability(3074, &rift, shop).reason,
            companion_core::items::Reason::AssetVersionMismatch
        );
        assert_eq!(
            db.availability(3020, &rift, shop).reason,
            companion_core::items::Reason::DirectPurchase
        );
        assert!(db.name_index().values().flatten().all(|id| *id != 3074));
    }

    #[test]
    fn a_surface_load_reloads_a_partial_table_after_a_minute_without_a_locale_event() {
        // `await LolData.load()` of a recommendation surface (ui/main.js:1469,
        // 2357): inside the minute the partial table serves, after it the
        // table is asked for again; the names are not.
        let mut partial = item_envelope(OLD, OLD, "Hydra");
        partial["evidenceComplete"] = serde_json::json!(false);
        let backend = QueueBackend::new(
            [Ok(partial), Ok(item_envelope(OLD, OLD, "Hydra"))],
            [Ok(meta_envelope(OLD, OLD))],
        );
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        let waiters = Gates::default();
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        assert_eq!(state.borrow().item_status(), CatalogStatus::Partial);

        clock.0.set(59_999);
        assert!(!wait_immediate(load_items_for(
            &state, &backend, &clock, "en_US", &waiters
        )));
        assert_eq!(backend.count("get_item_db"), 1, "fresh inside the minute");
        clock.0.set(60_000);
        assert!(wait_immediate(load_items_for(
            &state, &backend, &clock, "en_US", &waiters
        )));
        assert_eq!(state.borrow().item_status(), CatalogStatus::Ready);
        assert_eq!(backend.count("get_item_db"), 2);
        assert_eq!(backend.count("get_static_meta"), 1);
    }

    #[test]
    fn a_surface_that_asks_while_the_item_load_runs_waits_for_its_end() {
        let backend = QueueBackend::new([Ok(item_envelope(OLD, OLD, "Hydra"))], []);
        let clock = TestClock::default();
        let state = RefCell::new(known());
        let waiters = Gates::default();
        let generation = state
            .borrow_mut()
            .request_items("en_US", 0)
            .expect("a load on its way");
        let mut waiting =
            std::pin::pin!(load_items_for(&state, &backend, &clock, "en_US", &waiters));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(waiting.as_mut().poll(&mut cx).is_pending());
        assert_eq!(backend.count("get_item_db"), 0, "joining asks nobody");
        wait_immediate(run_item_load(&state, &backend, &clock, "en_US", generation));
        waiters.items.release(generation);
        assert_eq!(waiting.as_mut().poll(&mut cx), Poll::Ready(false));
        assert!(matches!(&state.borrow().items, CatalogState::Ready(_)));
    }

    /// [`QueueBackend`] whose first manifest answer is parked for one poll,
    /// and whose item answer is parked until [`HeldBackend::release`].
    struct HeldBackend {
        inner: QueueBackend,
        manifest_parked: Cell<bool>,
        /// The item answer stays pending until this is set.
        hold_items: Rc<Cell<bool>>,
    }

    impl HeldBackend {
        fn new(items: impl IntoIterator<Item = Result<Value, String>>) -> Self {
            Self {
                inner: QueueBackend::new(items, []),
                manifest_parked: Cell::new(false),
                hold_items: Rc::new(Cell::new(true)),
            }
        }

        fn release(&self) {
            self.hold_items.set(false);
        }
    }

    impl Backend for HeldBackend {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            let answer = self.inner.invoke(cmd, args).await;
            if cmd == CommandName::GetDataDragonVersion && !self.manifest_parked.replace(true) {
                park_once().await;
            }
            if cmd == CommandName::GetItemDb {
                let hold = Rc::clone(&self.hold_items);
                std::future::poll_fn(move |_| {
                    if hold.get() {
                        Poll::Pending
                    } else {
                        Poll::Ready(())
                    }
                })
                .await;
            }
            answer
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    #[test]
    fn a_surface_that_joined_a_load_that_ended_before_it_resumed_goes_on() {
        // `_itemLoads.get(key)` hands out the task promise, and awaiting a
        // settled promise resolves (ui/shared.js:348-386). The join is decided
        // when the manifest answers; the load then ends before the joining
        // continuation is polled again, so `gates.items.wait(G)` runs only
        // after `release(G)`. A waiter that remembers nothing of a generation
        // that already ended stays pending forever.
        let backend = HeldBackend::new([Ok(item_envelope(OLD, OLD, "Hydra"))]);
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        let gates = Gates::default();
        let mut first = std::pin::pin!(load_items_for(&state, &backend, &clock, "en_US", &gates));
        let mut joiner = std::pin::pin!(load_items_for(&state, &backend, &clock, "en_US", &gates));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            first.as_mut().poll(&mut cx).is_pending(),
            "the manifest call is parked"
        );
        assert!(
            joiner.as_mut().poll(&mut cx).is_pending(),
            "the joiner waits for it"
        );
        // The first surface resumes through the manifest answer. Both
        // requests are decided (Begin, Join) and the item fetch is held, so
        // the joiner has registered for the manifest but not yet for G.
        assert!(
            first.as_mut().poll(&mut cx).is_pending(),
            "the item fetch is held"
        );
        assert_eq!(backend.inner.count("get_item_db"), 1);
        // G completes. The joiner is not polled, so it has not called
        // `wait(G)` yet.
        backend.release();
        assert_eq!(first.as_mut().poll(&mut cx), Poll::Ready(true));
        // Only now does the joiner resume, after the end of its load.
        let mut resumed = Poll::Pending;
        for _ in 0..4 {
            resumed = joiner.as_mut().poll(&mut cx);
            if resumed.is_ready() {
                break;
            }
        }
        assert_eq!(resumed, Poll::Ready(false), "the joiner goes on");
        assert_eq!(backend.inner.count("get_item_db"), 1, "no second load");
    }

    #[test]
    fn a_surface_waits_for_the_load_it_joined_not_for_an_older_one() {
        // The `await` of `LolData.load()` is the task of the key it joined
        // (`_itemLoads.get(key)`, ui/shared.js:349-367): an older load of
        // another language that ends first lets nobody go.
        let backend = QueueBackend::new(
            [
                Ok(item_envelope(OLD, OLD, "Hydra")),
                Ok(item_envelope(OLD, OLD, "Hydra (de)")),
            ],
            [],
        );
        let clock = TestClock::default();
        let state = RefCell::new(known());
        let waiters = Gates::default();
        let first = state
            .borrow_mut()
            .request_items("en_US", 0)
            .expect("the English load");
        let second = state
            .borrow_mut()
            .request_items("de_DE", 1)
            .expect("the German load overtakes it");
        let mut waiting =
            std::pin::pin!(load_items_for(&state, &backend, &clock, "de_DE", &waiters));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(waiting.as_mut().poll(&mut cx).is_pending());
        wait_immediate(run_item_load(&state, &backend, &clock, "en_US", first));
        waiters.items.release(first);
        assert!(
            waiting.as_mut().poll(&mut cx).is_pending(),
            "the end of the older load is not the end of the joined one"
        );
        wait_immediate(run_item_load(&state, &backend, &clock, "de_DE", second));
        waiters.items.release(second);
        assert_eq!(waiting.as_mut().poll(&mut cx), Poll::Ready(false));
        assert!(
            matches!(&state.borrow().items, CatalogState::Ready(items) if items[&3074].name == "Hydra (de)")
        );
    }

    #[test]
    fn an_item_request_after_the_meta_named_the_new_patch_loads_that_patch() {
        // ui/shared.js:335-350: the request is keyed after `loadVersion()`;
        // once the manifest call of the meta named V2, the V1 load still on
        // its way is not joined.
        let mut state = StaticDataState::default();
        state.manifest_told(news(OLD, 60_001), 0);
        let (items, meta) = start_both(&mut state, "en_US");
        let mut partial = item_envelope(OLD, OLD, "Hydra");
        partial["evidenceComplete"] = serde_json::json!(false);
        assert!(state.apply_items(items, item_reply_of(Ok(partial)), 0));
        assert!(apply_meta_result(
            &mut state,
            meta,
            Ok(named_meta(OLD, "Diana")),
            0
        ));
        let old = state
            .request_items("en_US", 60_000)
            .expect("the partial table is asked again");
        let MetaStep::Waiting {
            attempt,
            call: Some(call),
        } = state.open_meta("de_DE", 60_001)
        else {
            panic!("the German meta asks the manifest");
        };
        state.manifest_answered(call, Ok(news(NEW, 21_600_000)), 60_002);
        let german = state
            .take_meta(attempt)
            .flatten()
            .expect("a German meta load");
        assert!(apply_meta_result(
            &mut state,
            german,
            Ok(named_meta(NEW, "Diana (de)")),
            60_002
        ));
        let new = state
            .request_items("en_US", 60_003)
            .expect("the request after V2 was named loads V2");
        assert_ne!(new, old);
        assert!(!state.apply_items(
            old,
            item_reply_of(Ok(item_envelope(OLD, OLD, "Hydra (16.18)"))),
            60_004
        ));
        assert!(state.apply_items(
            new,
            item_reply_of(Ok(item_envelope(NEW, NEW, "Hydra (16.19)"))),
            60_005
        ));
        assert_eq!(state.item_version(), Some(NEW));
    }

    #[test]
    fn a_warm_load_asks_the_host_not_to_fall_back() {
        // Only a cold start may take the predecessor (`!this.itemVersion`,
        // `!this.metaVersion`, ui/shared.js:354-355, 500-501): with both
        // catalogs in use the next language is asked with `allowFallback:
        // false`, so the newest patch's failure is the answer at once.
        let backend = QueueBackend::new(
            [
                Ok(item_envelope(NEW, NEW, "Hydra")),
                Err(failure_text(Some(NEW))),
            ],
            [Ok(meta_envelope(NEW, NEW)), Err(failure_text(Some(NEW)))],
        );
        // The manifest names the predecessor a cold load may take; the cold
        // loads name it to the host, the warm ones do not.
        *backend.manifest.borrow_mut() = Ok(serde_json::json!({
            "manifestVersion": NEW, "manifestStale": false,
            "manifestRecheckAfterMs": 21_600_000, "manifestPrevious": OLD,
        }));
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock, "en_US"));
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        let calls = backend.calls.borrow();
        let args: Vec<&Value> = calls
            .iter()
            .filter(|(name, _)| name != "get_data_dragon_version")
            .map(|(_, args)| args)
            .collect();
        assert_eq!(
            args,
            [
                &serde_json::json!({ "locale": "en_US", "withStatus": true, "version": NEW, "fallbackVersion": OLD }),
                &serde_json::json!({ "locale": "en_US", "withStatus": true, "version": NEW, "fallbackVersion": OLD }),
                &serde_json::json!({ "locale": "de_DE", "withStatus": true, "allowFallback": false, "version": NEW }),
                &serde_json::json!({ "locale": "de_DE", "withStatus": true, "allowFallback": false, "version": NEW }),
            ]
        );
        assert!(
            matches!(&state.borrow().items, CatalogState::Ready(items) if items[&3074].name == "Hydra")
        );
    }

    #[test]
    fn desired_locale_prefers_the_event_then_the_stored_key() {
        assert_eq!(desired_locale(Some("de_DE"), None), "de_DE");
        assert_eq!(desired_locale(None, Some("de_DE")), "de_DE");
        assert_eq!(desired_locale(Some("de_DE"), Some("en_US")), "de_DE");
        assert_eq!(desired_locale(Some(""), Some("de_DE")), "de_DE");
        assert_eq!(desired_locale(None, None), "");
        assert_eq!(desired_locale(Some(""), Some("")), "");
    }
}
