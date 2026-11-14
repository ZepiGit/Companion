//! The item table the next-buy panel prices with, and how it follows the
//! client language.
//!
//! The host answers `get_item_db` and `get_static_meta` after the shell is up,
//! so the table arrives late and has to be replaced when the client reports a
//! new `locale` (ui/overlay.js:74-75 reloads through `LolData.setLocale`). Two
//! loads can overlap, and the slower one may be the older one: every load
//! takes a generation number when the event that asks for it arrives, and
//! installs its answer only while it is still the newest.
//!
//! The generation, the locale last asked for and the table sit behind one
//! lock. A check on one of them and the change that depends on it happen in
//! one critical section, so no request or hand-set table can slip between an
//! old answer passing the check and being installed.
//!
//! The live ticks ask again like ui/overlay.js:753-761 when the table is not
//! good enough: a tick in a game with no table, a table that could not follow
//! the locale, or a partial table (the optional evidence was missing when it
//! loaded) asks once the time after the failure or the load has passed. The
//! table in use stays installed until a new one loads; a complete one ends the
//! retries.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::AssetVersions;
use companion_core::overlay::next_buy::{item_db_from_replies, CatalogStatus};
use serde_json::{json, Value};

use crate::writes::WriteHost;

/// How long after a failed or partial load no tick asks again
/// (`LolData.REVALIDATE_BACKOFF_MS`). `_itemFailedUntil` there is the failure
/// time plus this, or the host's own retry hint when that is later; the host
/// answers with an error text only, so the plain backoff applies.
pub use companion_core::overlay::next_buy::REVALIDATE_BACKOFF;

/// The clock the backoff reads. The shell uses the wall clock; a test moves
/// its own.
pub trait Clock: Send + Sync {
    /// Time since an arbitrary fixed origin that never goes backwards.
    fn now(&self) -> Duration;
}

/// `Date.now()`: the time since the Unix epoch.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
    }
}

struct Inner {
    /// Counts the requests and hand-set tables; a load is current while its
    /// ticket carries the latest value.
    generation: u64,
    /// The locale the latest request asked for: the outer `None` before the
    /// first request, the inner `None` for the host's own default. A failure
    /// keeps it, so a retry asks for the same locale.
    requested: Option<Option<String>>,
    db: Option<Arc<ItemDb>>,
    /// What the evidence of the installed table says about it; meaningless
    /// without a table.
    table_status: CatalogStatus,
    /// The newest request has not answered yet.
    loading: bool,
    /// The newest request failed; the table, if there is one, is from before.
    failed: bool,
    /// No tick retries before this time: the last failure plus the backoff,
    /// or the last load plus the time its status allows
    /// (`_itemFailedUntil` and `_itemNextCheck` of the JS; a failure after a
    /// load replaces the load's time, as the JS ignores `_itemNextCheck` for
    /// a stale table).
    not_before: Duration,
    /// The patches told so far, whatever became of the table (see
    /// "Asset patches" below).
    patches: AssetVersions,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            generation: 0,
            requested: None,
            db: None,
            table_status: CatalogStatus::Unavailable,
            loading: false,
            failed: false,
            not_before: Duration::ZERO,
            patches: AssetVersions::default(),
        }
    }
}

/// The item table the shell paints from. Until the first load finishes the
/// panel has nothing to show, like the JS before `LolData.items`.
#[derive(Clone, Default)]
pub struct ItemCatalog {
    inner: Arc<Mutex<Inner>>,
}

/// One load, handed out by [`ItemCatalog::request`] when the event arrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadTicket {
    generation: u64,
    locale: Option<String>,
}

impl LoadTicket {
    /// The locale this load asks the host for.
    pub fn locale(&self) -> Option<&str> {
        self.locale.as_deref()
    }
}

/// The right to install the answer of one load. While it lives, no other
/// request, table or answer can change the catalog: it is the lock, held from
/// the generation check to the install. Dropping it installs nothing.
pub struct Claim<'a> {
    inner: MutexGuard<'a, Inner>,
}

impl Claim<'_> {
    /// Installs the table, loaded at `now`, and ends the load. A complete
    /// table ends the retries; a partial one is asked for again once its
    /// time is up. A load that may install has not failed: its request
    /// cleared the failure.
    pub fn install(mut self, db: ItemDb, now: Duration) {
        let status = CatalogStatus::of_table(&db);
        self.inner.note_patches(&asset_versions_of(&db));
        self.inner.db = Some(Arc::new(db));
        self.inner.table_status = status;
        self.inner.loading = false;
        self.inner.not_before = now + status.recheck_after();
    }
}

impl Inner {
    /// A new load for `locale`: the newest request from now on, running, with
    /// no failure on record.
    fn begin(&mut self, locale: Option<String>) -> LoadTicket {
        self.requested = Some(locale.clone());
        self.generation += 1;
        self.loading = true;
        self.failed = false;
        self.not_before = Duration::ZERO;
        LoadTicket {
            generation: self.generation,
            locale,
        }
    }

    /// `LolData.itemStatus.state`: no table is `Unavailable`, a table that
    /// could not follow the newest request is `Stale`, else what its evidence
    /// says.
    fn status(&self) -> CatalogStatus {
        match (&self.db, self.failed) {
            (None, _) => CatalogStatus::Unavailable,
            (Some(_), true) => CatalogStatus::Stale,
            (Some(_), false) => self.table_status,
        }
    }
}

impl ItemCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Installs a ready table at once and outdates every load still running.
    /// Its locale is not known, so the next request loads even for the locale
    /// asked for before. No load time is known either: a partial table is
    /// asked for by the first tick.
    pub fn set(&self, db: ItemDb) {
        let mut inner = self.lock();
        inner.generation += 1;
        inner.requested = None;
        inner.loading = false;
        inner.failed = false;
        inner.not_before = Duration::ZERO;
        inner.table_status = CatalogStatus::of_table(&db);
        inner.note_patches(&asset_versions_of(&db));
        inner.db = Some(Arc::new(db));
    }

    pub fn get(&self) -> Option<Arc<ItemDb>> {
        self.lock().db.clone()
    }

    /// The status of the table in use, as `LolData.itemStatus.state` has it.
    pub fn status(&self) -> CatalogStatus {
        self.lock().status()
    }

    /// Registers a load for `locale`, at the moment the event arrives: the
    /// order of the requests is the order of the events, whichever task
    /// fetches first. Whatever loads were requested before are outdated and
    /// their answers dropped, however late they come. `None` when the latest
    /// request already asked for this locale and did not fail.
    pub fn request(&self, locale: Option<String>) -> Option<LoadTicket> {
        let mut inner = self.lock();
        if inner.requested.as_ref() == Some(&locale) && !inner.failed {
            return None;
        }
        Some(inner.begin(locale))
    }

    /// The tick-driven retry of ui/overlay.js:753-761, for a tick of a game
    /// (the caller checks `inGame`) at time `now`. A ticket when the table
    /// needs evidence (missing, partial, or unable to follow the locale), no
    /// load is running and the time after the last failure or load is over;
    /// it asks for the locale last asked for, the host's own when none was.
    /// `None` otherwise, so the host is never asked on every tick.
    pub fn retry(&self, now: Duration) -> Option<LoadTicket> {
        let mut inner = self.lock();
        if inner.loading || !inner.status().needs_evidence() || now < inner.not_before {
            return None;
        }
        let locale = inner.requested.clone().flatten();
        Some(inner.begin(locale))
    }

    /// The claim to install the answer of `ticket`'s load, `None` once a newer
    /// request or table has outdated it.
    pub fn claim(&self, ticket: &LoadTicket) -> Option<Claim<'_>> {
        let inner = self.lock();
        (inner.generation == ticket.generation).then_some(Claim { inner })
    }

    /// Installs the answer of `ticket`'s load, which arrived at `now`, unless
    /// it is outdated. Returns whether the table was installed.
    pub fn finish_load(&self, ticket: &LoadTicket, db: ItemDb, now: Duration) -> bool {
        match self.claim(ticket) {
            Some(claim) => {
                claim.install(db, now);
                true
            }
            None => false,
        }
    }

    /// A load failed at `now`: the next event for the same locale asks again,
    /// a tick may retry once the backoff has passed, unless a newer request
    /// has replaced the failed one meanwhile. `heard` is what the failed load
    /// did bring (see [`asset_versions_of_replies`]); it is kept with the
    /// failure, and dropped with a load that was replaced.
    pub fn fail_load(&self, ticket: &LoadTicket, now: Duration, heard: &AssetVersions) {
        let mut inner = self.lock();
        if inner.generation == ticket.generation {
            inner.loading = false;
            inner.failed = true;
            inner.not_before = now + REVALIDATE_BACKOFF;
            inner.note_patches(heard);
        }
    }
}

// Asset patches. The panels name their images after a patch, and a patch is
// known before, and without, the table (shared.js:224-226 sets
// `LolData.version` ahead of every load). The catalog therefore keeps the
// patches in a state of their own: told by an installed table and by the
// replies of a failed load, never taken away by a failed or replaced one.

/// Takes `told` into `known`: a patch that is named replaces the old one, one
/// that is absent or empty leaves it.
fn merged_patches(known: &AssetVersions, told: &AssetVersions) -> AssetVersions {
    let pick = |told: &Option<String>, known: &Option<String>| {
        told.clone()
            .filter(|patch| !patch.is_empty())
            .or_else(|| known.clone())
    };
    AssetVersions {
        item_version: pick(&told.item_version, &known.item_version),
        version: pick(&told.version, &known.version),
        meta_version: pick(&told.meta_version, &known.meta_version),
    }
}

impl Inner {
    fn note_patches(&mut self, told: &AssetVersions) {
        self.patches = merged_patches(&self.patches, told);
    }
}

impl ItemCatalog {
    /// The patches known so far, with or without a table
    /// (`LolData.version`, `.itemVersion`, `.metaVersion`).
    pub fn asset_versions(&self) -> AssetVersions {
        self.lock().patches.clone()
    }

    /// Tells the catalog a patch it has not learned from a load. A named patch
    /// replaces the known one, an absent or empty one leaves it.
    pub fn note_asset_versions(&self, told: AssetVersions) {
        self.lock().note_patches(&told);
    }
}

/// The patches a table names: the two it was built with and the champion
/// snapshot's.
pub fn asset_versions_of(db: &ItemDb) -> AssetVersions {
    let patch = |version: Option<&str>| version.map(str::to_owned);
    AssetVersions {
        item_version: patch(db.item_version()),
        version: patch(db.version()),
        meta_version: patch(db.meta_version()),
    }
}

/// The patches the replies of one load name, before any table is built: only
/// the champion snapshot's, which `get_static_meta` carries as `version`. The
/// item reply carries no patch of its own (the table takes the one its items
/// name, see [`item_db_from_replies`]).
pub fn asset_versions_of_replies(meta: Option<&Value>) -> AssetVersions {
    AssetVersions {
        meta_version: meta
            .and_then(|meta| meta["version"].as_str())
            .map(str::to_owned),
        ..AssetVersions::default()
    }
}

/// What a finished load brought: the table, and why the champion table is
/// missing when it is. Items bound to a champion are never legal without it,
/// the rest of the table works.
pub struct Loaded {
    pub db: ItemDb,
    pub meta_error: Option<String>,
}

/// Asks the host for the item table and the champion slugs of `locale` (the
/// host reads its stored locale when none is given). The host call is the
/// shell's generic command seam, which is why a `WriteHost` is enough.
pub async fn load_item_db(host: &dyn WriteHost, locale: Option<&str>) -> Result<Loaded, String> {
    fetch_replies(host, locale).await.into_loaded()
}

/// What the host answered to the two commands of a load, before a table is
/// built from them. The meta reply outlives a failed item reply: its patch is
/// worth keeping.
struct Replies {
    items: Result<Value, String>,
    meta: Result<Value, String>,
}

async fn fetch_replies(host: &dyn WriteHost, locale: Option<&str>) -> Replies {
    let args = || match locale {
        Some(locale) => json!({ "locale": locale }),
        None => json!({}),
    };
    let (items, meta) = tokio::join!(
        host.invoke("get_item_db", args()),
        host.invoke("get_static_meta", args())
    );
    Replies { items, meta }
}

impl Replies {
    /// The patches the meta reply names, whether or not the items arrived.
    fn heard(&self) -> AssetVersions {
        asset_versions_of_replies(self.meta.as_ref().ok())
    }

    fn into_loaded(self) -> Result<Loaded, String> {
        let heard = self.heard();
        let items = self.items?;
        let (meta, meta_error) = match self.meta {
            Ok(meta) => (Some(meta), None),
            Err(error) => (None, Some(error)),
        };
        let db = item_db_from_replies(&items, meta.as_ref())
            .ok_or_else(|| "get_item_db answered no item table".to_owned())?;
        Ok(Loaded {
            db: db.with_meta_version(heard.meta_version),
            meta_error,
        })
    }
}

/// What [`CatalogSync::follow`] did with a locale.
#[derive(Debug, PartialEq, Eq)]
pub enum Followed {
    /// The latest request already asked for this locale.
    Unchanged,
    /// The table of this locale is installed.
    Installed { meta_error: Option<String> },
    /// A newer request came meanwhile; this answer was dropped.
    Outdated,
}

/// Keeps the catalog on the language the client reports.
#[derive(Clone)]
pub struct CatalogSync {
    catalog: ItemCatalog,
    host: Arc<dyn WriteHost>,
    clock: Arc<dyn Clock>,
}

impl CatalogSync {
    pub fn new(catalog: ItemCatalog, host: Arc<dyn WriteHost>) -> Self {
        Self::with_clock(catalog, host, Arc::new(SystemClock))
    }

    /// [`new`](Self::new) with the clock the retry backoff reads.
    pub fn with_clock(
        catalog: ItemCatalog,
        host: Arc<dyn WriteHost>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            catalog,
            host,
            clock,
        }
    }

    /// A `live` tick (ui/overlay.js:753-761): the ticket of a new load when
    /// the tick is of a game, the table is missing, stale or partial and the
    /// time after the last failure or load is over. Call it where the event is
    /// received, like [`request`](Self::request), and hand the ticket to the
    /// task that fetches.
    pub fn on_live(&self, in_game: bool) -> Option<LoadTicket> {
        if !in_game {
            return None;
        }
        self.catalog.retry(self.clock.now())
    }

    /// Registers the load for `locale` and returns its ticket, `None` for a
    /// locale equal to the latest request. Call it where the event is received
    /// and hand the ticket to the task that fetches: the order of events, not
    /// of task starts, decides which answer stays.
    pub fn request(&self, locale: Option<String>) -> Option<LoadTicket> {
        self.catalog.request(locale)
    }

    /// Fetches the table `ticket` asked for and installs it if no newer
    /// request has come by the time the answer arrives. A failed load is tried
    /// again by the next event for the same locale, and by a live tick once the
    /// backoff has passed ([`on_live`](Self::on_live)); so is a partial table,
    /// a minute after it loaded.
    pub async fn load(&self, ticket: &LoadTicket) -> Result<Followed, String> {
        let replies = fetch_replies(&*self.host, ticket.locale()).await;
        let heard = replies.heard();
        match replies.into_loaded() {
            Ok(Loaded { db, meta_error }) => {
                Ok(if self.catalog.finish_load(ticket, db, self.clock.now()) {
                    Followed::Installed { meta_error }
                } else {
                    Followed::Outdated
                })
            }
            Err(error) => {
                self.catalog.fail_load(ticket, self.clock.now(), &heard);
                Err(error)
            }
        }
    }

    /// [`request`](Self::request) and [`load`](Self::load) in one call, for a
    /// caller that has no event order to keep.
    pub async fn follow(&self, locale: Option<String>) -> Result<Followed, String> {
        match self.request(locale) {
            Some(ticket) => self.load(&ticket).await,
            None => Ok(Followed::Unchanged),
        }
    }

    pub fn catalog(&self) -> &ItemCatalog {
        &self.catalog
    }
}
