//! The item table the next-buy panel prices with, the champion table the
//! skill panel resolves its champion in, and how both follow the client
//! language.
//!
//! The host answers `get_item_db` and `get_static_meta` after the shell is up,
//! so the tables arrive late and have to be replaced when the client reports a
//! new `locale` (ui/overlay.js:74-75 reloads through `LolData.setLocale`). Both
//! are asked with `withStatus`, so the answers tell what `LolData` knows next
//! to the tables: the patch that loaded, the newest patch of the manifest, a
//! failed manifest recheck, the evidence, and, for a failed load, the manifest
//! and the server's wait (`companion_ipc::payloads::catalog`). An older host
//! answers without it, and the evidence of the table alone decides.
//!
//! The two parts are two state machines that never look at each other, like
//! `LolData.load` and `LolData.loadMeta`, which `setLocale` starts one after the
//! other (ui/shared.js:253-256). A `locale` event asks both, and each decides by
//! its own rule:
//!
//! - items (`load`, ui/shared.js:336-350, `companion_core::item_status`):
//!   nothing while the table of this language and patch is checked fresh
//!   (`_itemNextCheck`: six hours after a complete table, a minute after any
//!   other), nothing while this key failed (`_itemFailedUntil`, a minute or the
//!   server's wait; a table of the manifest's predecessor counts as such a
//!   failure), nothing while a load of it is on its way; else a load. The live
//!   ticks ask for the items alone (ui/overlay.js:753-761) once the table needs
//!   evidence (`partial`, `stale`, `unavailable`) and its time is up.
//! - champions (`loadMeta`, ui/shared.js:482-496, `companion_core::meta_chain`),
//!   also retried on live ticks while missing, after the chain's failure lock;
//!   keyed by patch and language: nothing once the champions of this key are in
//!   use (no recheck), nothing while a load of it is on its way, nothing while
//!   this key failed (`_metaFailedUntil`, a minute or the server's wait; the
//!   champions of the manifest's predecessor lock the newest key like a
//!   failure, and meet the request of their language meanwhile); else a load.
//!   The ticks never ask for them.
//!
//! Every load asks the manifest first, as `load` and `loadMeta` await
//! `loadVersion()`: while the manifest is known the event is decided at once,
//! else the ticket waits for the manifest call (`get_data_dragon_version`),
//! one call for every request that waits, and the requests are decided in the
//! order of their events once it answered (`companion_core::catalog_loads`).
//! The catalog calls then name the patch the key holds (`version`), and
//! `allowFallback` only for a load begun without a table in use.
//!
//! An event for another language than the one a part is loading drops that
//! load, whether or not it starts a new one (the answer is checked against the
//! key asked for last, `_itemDesiredKey` and `_metaDesiredKey`). Two loads of
//! one part can overlap, and the slower one may be the older one: an item load
//! takes a generation number when the event that asks for it arrives, and
//! installs its answer only while it is still the newest; a champion load
//! counts while its key is the one asked for last and its patch the newest
//! known. A load of one part never outdates a load of the other.
//!
//! Only a cold start takes the manifest's predecessor (ui/shared.js:354-355,
//! 500-501): with a table in use, an answer of the predecessor is a failure of
//! the newest patch and the table in use stays. A new item table keeps the rows
//! of the old one it lacks, with their own patch, which the rules of the new
//! table never sell (ui/shared.js:373-375, 700-701).
//!
//! Each answer is installed the moment it arrives, the champion table when
//! `get_static_meta` answered, whether or not the items did, and the item table
//! when `get_item_db` did. The items bound to a champion read their slugs from
//! the champion table in use, as `LolData` reads `this.champs` when it checks
//! one: whichever answer comes second, the table next buy reads ends up with
//! them.
//!
//! The patches the panels name their images after are kept apart from the
//! tables (see "Asset patches" below): the newest patch is what any answer
//! told about the manifest, the item load tells the patch of its table when it
//! installs, the champion load the champion snapshot's when its answer
//! arrives, each only while its own generation still holds.
//!
//! The generations, the languages, the failures and the tables sit behind one
//! lock. A check on one of them and the change that depends on it happen in
//! one critical section, so no request or hand-set table can slip between an
//! old answer passing the check and being installed.
//!
//! The table in use stays installed until a new one loads; a complete table of
//! the newest patch ends the tick retries.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use companion_core::catalog_loads::{CatalogLoads, ItemStep, MetaStep};
use companion_core::item_status::{
    evidence_complete_of, FailureReport, Installed, ItemAsk, ItemReport, ManifestNews,
};
use companion_core::items::ItemDb;
use companion_core::meta_chain::{Applied, MetaChain, MetaResult};
use companion_core::overlay::item_diff::view::{champion_icon_url, AssetVersions};
use companion_core::overlay::jungler_page::IconLookup;
use companion_core::overlay::next_buy::item_db_from_replies;
#[cfg(any(test, feature = "test-support"))]
use companion_core::overlay::next_buy::CatalogStatus;
use companion_core::overlay::skills::ChampionTable;
use companion_ipc::payloads::catalog::{
    load_args, manifest_answer_of, ItemDbPayload, MetaStatus, StaticLoadFailure,
};
use companion_ipc::CommandName;
use serde_json::Value;

use crate::writes::WriteHost;

/// How long after a failed or partial load no tick asks again
/// (`LolData.REVALIDATE_BACKOFF_MS`); a server's longer `Retry-After` wins.
pub use companion_core::overlay::next_buy::REVALIDATE_BACKOFF;

/// The clock the backoff reads. The shell uses [`SystemClock`]; a test moves
/// its own.
pub trait Clock: Send + Sync {
    /// Time since an arbitrary fixed origin that never goes backwards.
    fn now(&self) -> Duration;
}

/// The monotonic time since the first read in the process. The JS read
/// `Date.now()`, but every deadline here is relative (a backoff, a
/// `Retry-After`, the six-hour recheck), so a wall-clock step must not move
/// them.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed()
    }
}

/// A language as the loads see it: the host's own default is `None`.
type Locale = Option<String>;

fn ms(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

#[derive(Default)]
struct Inner {
    db: Option<Arc<ItemDb>>,
    /// The champions of the newest `get_static_meta` answer that installed.
    /// It stays when a later load fails, like `LolData.champs`.
    champions: Option<Arc<ChampionTable>>,
    /// The manifest step and both halves (`LolData.version`, `load`,
    /// `loadMeta`).
    loads: CatalogLoads<Locale>,
    /// Counts the champion chains: a table set by hand starts a new one, so a
    /// ticket of an old chain never claims a load of the new one.
    epoch: u64,
    /// The patches told so far, whatever became of the tables (see "Asset
    /// patches" below).
    patches: AssetVersions,
    /// The order of the newest manifest call a task has made: the tickets
    /// that wait for one call share it, and the first of their tasks to run
    /// makes it, whichever event came first.
    manifest_made: u64,
    // Unmanaged callers (replays) request both halves directly.
    consumers: Option<(bool, bool)>,
}

/// The item table the shell paints from. Until the first load finishes the
/// panel has nothing to show, like the JS before `LolData.items`.
#[derive(Clone)]
pub struct ItemCatalog {
    inner: Arc<Mutex<Inner>>,
    /// The order of the newest manifest call that answered, for the tickets
    /// that wait for it.
    answered: Arc<tokio::sync::watch::Sender<u64>>,
}

impl Default for ItemCatalog {
    fn default() -> Self {
        Self {
            inner: Arc::default(),
            answered: Arc::new(tokio::sync::watch::channel(0).0),
        }
    }
}

/// One half of a ticket: a load begun, or a request that waits for the
/// manifest. The item half counts generations; the champion half counts in
/// the chain of its epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Load(u64),
    Waiting(u64),
}

/// One load, handed out by [`ItemCatalog::request`] when the event arrives.
/// It carries what each part asks for, and the manifest call it waits for, so
/// the requests are decided in the order of the events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadTicket {
    locale: Locale,
    items: Option<Part>,
    /// The epoch of the champion chain and the champion part.
    meta: Option<(u64, Part)>,
    /// The order of the manifest call its waiting parts are decided by.
    manifest: Option<u64>,
}

impl LoadTicket {
    /// The locale this load asks the host for.
    pub fn locale(&self) -> Option<&str> {
        self.locale.as_deref()
    }

    /// Whether the ticket waits for the manifest before its parts are
    /// decided.
    #[cfg(any(test, feature = "test-support"))]
    pub fn waits_for_the_manifest(&self) -> bool {
        self.manifest.is_some()
    }
}

/// The right to install the item answer of one load. While it lives, no other
/// request, table or answer can change the catalog: it is the lock, held from
/// the generation check to the install. Dropping it installs nothing.
pub struct Claim<'a> {
    inner: MutexGuard<'a, Inner>,
    generation: u64,
}

impl Claim<'_> {
    /// Installs the table, loaded at `now`, of a host that says nothing about
    /// the load: its own evidence decides whether it is complete.
    #[cfg(any(test, feature = "test-support"))]
    pub fn install(self, db: ItemDb, now: Duration) -> bool {
        let report = ItemReport {
            version: None,
            manifest: None,
            evidence_complete: evidence_complete_of(&db),
            retry_after_ms: None,
            evidence_recheck_after_ms: None,
        };
        self.install_reported(db, &report, now).is_table()
    }

    /// Installs the table with what the host said about the load and ends the
    /// item side of the load (ui/shared.js:372-382): a complete table of the
    /// newest patch ends the retries, a partial one or one of the manifest's
    /// predecessor is asked for again once its time is up (the end of the
    /// evidence check, when the host names it). The table keeps the rows of
    /// the table in use it lacks, takes the slugs of the champions in use,
    /// when there are any, and tells the catalog the patches it names.
    /// [`Installed::Overtaken`] when the manifest moved past the patch the
    /// load asked for meanwhile, [`Installed::Refused`] for a table of the
    /// predecessor while a table is in use: then nothing is installed.
    pub(crate) fn install_reported(
        mut self,
        db: ItemDb,
        report: &ItemReport,
        now: Duration,
    ) -> Installed {
        let inner = &mut *self.inner;
        let manifest = inner.loads.manifest().clone();
        let installed =
            inner
                .loads
                .items_mut()
                .installed(self.generation, report, &manifest, ms(now));
        if !installed.is_table() {
            return installed;
        }
        inner.note_patches(&asset_versions_of(&db));
        let db = match &inner.db {
            Some(held) => db.merged_over(held),
            None => db,
        };
        let db = match &inner.champions {
            Some(champions) => db.with_champion_slugs(champions.slugs().clone()),
            None => db,
        };
        inner.db = Some(Arc::new(db));
        installed
    }

    /// Ends the item side of the load as failed at `now`, with what the host
    /// said about the failure: a server's longer wait blocks the key for
    /// that long. No event or tick asks for the same locale again before
    /// the backoff has passed. The tables in use stay.
    pub(crate) fn fail_reported(mut self, report: &FailureReport, now: Duration) {
        let inner = &mut *self.inner;
        let manifest = inner.loads.manifest().clone();
        inner
            .loads
            .items_mut()
            .failed(self.generation, report, &manifest, ms(now));
    }
}

/// The right to end the champion load of one ticket, held like [`Claim`].
pub struct ChampionClaim<'a> {
    inner: MutexGuard<'a, Inner>,
    chain: u64,
}

impl ChampionClaim<'_> {
    /// Ends the champion load with the host's `reply`, which arrived at `now`.
    /// The rules of `loadMeta` decide
    /// (`companion_core::meta_chain`): a load whose key is no longer the one
    /// asked for last, or whose patch the manifest moved past, ends without
    /// effect and tells no patch; one that counts installs its champions (the
    /// item table in use takes their slugs at once), locks its key after a
    /// failure, or, with the champions of the manifest's predecessor, installs
    /// them on a cold start and fails otherwise. The patch the answer names
    /// counts even when no table comes out of it. `Ok(true)` when the
    /// champions were installed, `Ok(false)` when the load no longer counted,
    /// the error when it failed.
    pub fn finish(mut self, reply: Result<Value, String>, now: Duration) -> Result<bool, String> {
        let heard = asset_versions_of_replies(reply.as_ref().ok());
        let status = reply.as_ref().map(MetaStatus::of_reply).unwrap_or_default();
        let (champions, retry_after_ms) = match reply {
            Ok(meta) => (
                ChampionTable::from_meta(&meta)
                    .ok_or_else(|| "get_static_meta answered no champion table".to_owned()),
                None,
            ),
            Err(text) => {
                let failure = StaticLoadFailure::from_error_text(&text);
                (Err(failure.error), failure.retry_after_ms.copied())
            }
        };
        let result = match &champions {
            Ok(_) => status.result(),
            Err(error) => MetaResult::Failed {
                error: error.clone(),
                retry_after_ms,
            },
        };
        let inner = &mut *self.inner;
        let version_now = inner.loads.manifest().version().map(str::to_owned);
        let applied = inner.loads.meta_mut().complete_result(
            self.chain,
            result,
            version_now.as_deref(),
            ms(now),
        );
        if !inner.loads.meta().counted(self.chain) {
            return Ok(false);
        }
        match (applied, champions) {
            (Applied::Install, Ok(champions)) => {
                inner.note_patches(&heard);
                inner.adopt_champions(champions);
                Ok(true)
            }
            (_, Err(error)) => {
                inner.note_patches(&heard);
                Err(error)
            }
            (_, Ok(_)) => match inner.loads.meta().outcome(self.chain) {
                // The predecessor's champions while champions are in use.
                Some(Err(error)) => Err(error),
                _ => Ok(false),
            },
        }
    }
}

impl Inner {
    /// The champions in use from now on; the item table in use reads its
    /// slugs from them (`LolData` reads `this.champs` when it checks an
    /// item), so it is replaced by itself with the new ones.
    fn adopt_champions(&mut self, champions: ChampionTable) {
        if let Some(db) = self.db.take() {
            let db = Arc::unwrap_or_clone(db).with_champion_slugs(champions.slugs().clone());
            self.db = Some(Arc::new(db));
        }
        self.champions = Some(Arc::new(champions));
    }

    /// The manifest call `call` answered at `now`: what it told is known,
    /// the newest patch names the images, and the requests that waited are
    /// decided.
    fn manifest_answered(
        &mut self,
        call: u64,
        answer: Result<ManifestNews, companion_core::catalog_loads::ManifestFailure>,
        now: Duration,
    ) {
        self.loads.manifest_answered(call, answer, ms(now));
        let latest = AssetVersions {
            version: self.loads.manifest().version().map(str::to_owned),
            ..AssetVersions::default()
        };
        self.note_patches(&latest);
    }

    /// The parts of a ticket for the steps the two halves got.
    fn ticket_of(
        &mut self,
        locale: Locale,
        items: Option<ItemStep>,
        meta: Option<MetaStep>,
    ) -> Option<LoadTicket> {
        let mut call = None;
        let mut waits = false;
        let items = match items {
            Some(ItemStep::Ready(ItemAsk::Begin(generation))) => Some(Part::Load(generation)),
            Some(ItemStep::Waiting { number, call: own }) => {
                call = call.or(own);
                waits = true;
                Some(Part::Waiting(number))
            }
            _ => None,
        };
        let meta = match meta {
            Some(MetaStep::Ready(open)) => open.began.map(Part::Load),
            Some(MetaStep::Waiting { attempt, call: own }) => {
                call = call.or(own);
                waits = true;
                Some(Part::Waiting(attempt))
            }
            None => None,
        }
        .map(|part| (self.epoch, part));
        let manifest = match (call, waits) {
            (Some(call), _) => Some(call),
            (None, true) => self.loads.manifest_call(),
            (None, false) => None,
        };
        (items.is_some() || meta.is_some()).then_some(LoadTicket {
            locale,
            items,
            meta,
            manifest,
        })
    }
}

impl ItemCatalog {
    /// `LolData.champIconUrl` over this catalogue, as it is whenever it is
    /// asked: the enemy jungler's card asks when the page builds it.
    pub fn champion_icon_lookup(&self) -> IconLookup {
        let catalog = self.clone();
        IconLookup::new(move |champion_id| {
            champion_icon_url(
                champion_id,
                catalog.champions().as_deref(),
                &catalog.asset_versions(),
            )
        })
    }

    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Installs a ready table at once and outdates the item load still
    /// running. Its locale is not known, so the next request loads even for
    /// the locale asked for before. The champions and their load are not
    /// touched.
    pub fn set(&self, db: ItemDb) {
        let mut inner = self.lock();
        let version = db.item_version().map(str::to_owned);
        inner
            .loads
            .items_mut()
            .set_by_hand(version, evidence_complete_of(&db));
        inner.note_patches(&asset_versions_of(&db));
        inner.db = Some(Arc::new(db));
    }

    /// [`set`](Self::set) for the champion table: it is installed at once
    /// and outdates the champion load still running.
    pub fn set_champions(&self, champions: ChampionTable) {
        let mut inner = self.lock();
        inner.epoch += 1;
        *inner.loads.meta_mut() = MetaChain::default();
        inner.adopt_champions(champions);
    }

    pub fn get(&self) -> Option<Arc<ItemDb>> {
        self.lock().db.clone()
    }

    /// The champion table the skill panel resolves its champion in; there
    /// from the first `get_static_meta` answer on, with or without items.
    pub fn champions(&self) -> Option<Arc<ChampionTable>> {
        self.lock().champions.clone()
    }

    /// The status of the table in use, as `LolData.itemStatus.state` has it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn status(&self) -> CatalogStatus {
        self.lock().loads.items().status()
    }

    /// Registers the event for `locale` at `now`, at the moment it arrives: the
    /// order of the requests is the order of the events, whichever task
    /// fetches first. Each part decides on its own whether the event makes it
    /// load (see the module documentation), after the manifest step; a part
    /// that waits for the manifest is decided when the ticket's load runs it.
    /// `None` when neither part loads or waits.
    pub fn request(&self, locale: Option<String>, now: Duration) -> Option<LoadTicket> {
        self.request_for(locale, now, true, true)
    }

    fn request_for(
        &self,
        locale: Locale,
        now: Duration,
        items: bool,
        champions: bool,
    ) -> Option<LoadTicket> {
        let mut inner = self.lock();
        let items = items.then(|| inner.loads.ask_items(locale.clone(), ms(now)));
        let meta = champions.then(|| {
            inner
                .loads
                .ask_meta(locale.as_deref().unwrap_or_default(), ms(now))
        });
        inner.ticket_of(locale, items, meta)
    }

    /// The tick-driven retry of ui/overlay.js:753-761, for a tick of a game
    /// (the caller checks `inGame`) at time `now`. A ticket for the items when
    /// the table needs evidence (missing, partial, of the manifest's
    /// predecessor, or unable to follow the locale), no item load is running
    /// and its time is up; it asks for the locale last asked for, the host's
    /// own when none was. Missing champions retry independently after their
    /// failure lock (60 seconds or the server's longer wait), without waiting
    /// for the items or starting a second champion load for the same key.
    pub fn retry(&self, now: Duration) -> Option<LoadTicket> {
        self.retry_for(now, true, true, None)
    }

    fn retry_for(
        &self,
        now: Duration,
        items: bool,
        champions: bool,
        requested: Option<&str>,
    ) -> Option<LoadTicket> {
        let mut inner = self.lock();
        let items = if items {
            inner.loads.tick(ms(now))
        } else {
            None
        };
        let locale = requested
            .map(str::to_owned)
            .or_else(|| inner.loads.items().requested().cloned().flatten());
        let key = companion_core::meta_chain::MetaKey::new(
            inner.loads.manifest().version(),
            locale.as_deref().unwrap_or_default(),
        );
        // Reuse the meta chain's failure deadline and single-flight admission.
        let meta = (champions
            && inner.champions.is_none()
            && !inner.loads.manifest_pending()
            && matches!(
                inner.loads.meta().ask(&key, ms(now)),
                companion_core::meta_chain::MetaAsk::Begin
            ))
        .then(|| {
            inner
                .loads
                .ask_meta(locale.as_deref().unwrap_or_default(), ms(now))
        });
        inner.ticket_of(locale, items, meta)
    }

    /// The claim to install the item answer of `ticket`'s load, `None` when the
    /// ticket does not ask for the items, still waits for the manifest, or a
    /// newer request or table has outdated it.
    pub fn claim(&self, ticket: &LoadTicket) -> Option<Claim<'_>> {
        let Some(Part::Load(generation)) = ticket.items else {
            return None;
        };
        let inner = self.lock();
        inner
            .loads
            .items()
            .is_current(generation)
            .then_some(Claim { inner, generation })
    }

    /// The claim to end the champion load of `ticket`, `None` when the ticket
    /// does not ask for the champions, still waits for the manifest, or a
    /// table set by hand started a new chain since.
    pub fn claim_champions(&self, ticket: &LoadTicket) -> Option<ChampionClaim<'_>> {
        let (epoch, Part::Load(chain)) = ticket.meta? else {
            return None;
        };
        let inner = self.lock();
        (inner.epoch == epoch).then_some(ChampionClaim { inner, chain })
    }

    /// Installs the item answer of `ticket`'s load, which arrived at `now`,
    /// unless it is outdated. Returns whether the table was installed.
    #[cfg(any(test, feature = "test-support"))]
    pub fn finish_load(&self, ticket: &LoadTicket, db: ItemDb, now: Duration) -> bool {
        match self.claim(ticket) {
            Some(claim) => claim.install(db, now),
            None => false,
        }
    }

    /// The manifest named `news` at `now` without a ticket that waits for it
    /// (the shell's own knowledge, tests): the call on its way, or a call of
    /// its own, is answered with it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn manifest_told(&self, news: ManifestNews, now: Duration) {
        let mut inner = self.lock();
        let call = match inner.loads.manifest_call() {
            Some(call) => call,
            None => inner.loads.call_manifest(),
        };
        inner.manifest_answered(call, Ok(news), now);
        drop(inner);
        self.answered.send_replace(call);
    }

    /// Whether the task of a ticket that waits for manifest call `call` makes
    /// it: the first task to ask does, the others wait for its answer. JS
    /// shares the promise (`_versionLoading`); here the first task to run
    /// holds it, so no task waits for one that has not started.
    fn makes_manifest_call(&self, call: u64) -> bool {
        let mut inner = self.lock();
        if *self.answered.borrow() >= call || inner.manifest_made >= call {
            return false;
        }
        inner.manifest_made = call;
        if inner.consumers == Some((false, false)) {
            inner.loads.cancel_pending_manifest(call);
            self.answered.send_replace(call);
            return false;
        }
        true
    }

    /// The manifest call `call` answered with `answer` at `now`.
    fn manifest_call_answered(&self, call: u64, answer: Result<Value, String>, now: Duration) {
        self.lock()
            .manifest_answered(call, manifest_answer_of(answer), now);
        self.answered.send_replace(call);
    }

    /// The manifest step of `ticket` once its call has answered: its waiting
    /// parts are decided. The ticket of what was decided, the error of a
    /// failed manifest the item part got, and whether a part that waited
    /// was overtaken meanwhile.
    async fn decide(&self, ticket: &LoadTicket) -> (LoadTicket, Option<String>, bool) {
        if let Some(call) = ticket.manifest {
            let mut answered = self.answered.subscribe();
            let _ = answered.wait_for(|done| *done >= call).await;
        }
        let mut inner = self.lock();
        let mut failure = None;
        let mut overtaken = false;
        let mut items = match ticket.items {
            Some(Part::Waiting(number)) => match inner.loads.take_items(number) {
                Some(ItemStep::Ready(ItemAsk::Begin(generation))) => Some(Part::Load(generation)),
                Some(ItemStep::Failed(error)) => {
                    failure = Some(error);
                    None
                }
                Some(ItemStep::Ready(ItemAsk::Overtaken)) => {
                    overtaken = true;
                    None
                }
                _ => None,
            },
            part => part,
        };
        let mut meta = match ticket.meta {
            Some((epoch, Part::Waiting(attempt))) => {
                let chain = inner.loads.take_meta(attempt).flatten();
                // `if (loc !== this.requestedLocale()) return;`
                if chain.is_none()
                    && (inner.consumers == Some((false, false))
                        || inner.loads.items().requested() != Some(&ticket.locale))
                {
                    overtaken = true;
                }
                chain.map(|chain| (epoch, Part::Load(chain)))
            }
            part => part,
        };
        if let Some((want_items, want_meta)) = inner.consumers {
            if !want_items {
                if let Some(Part::Load(generation)) = items.take() {
                    inner.loads.items_mut().cancel_unstarted(generation);
                    overtaken = true;
                }
            }
            if !want_meta {
                if let Some((epoch, Part::Load(chain))) = meta.take() {
                    if inner.epoch == epoch {
                        inner.loads.meta_mut().cancel_unstarted(chain);
                    }
                    overtaken = true;
                }
            }
        }
        (
            LoadTicket {
                locale: ticket.locale.clone(),
                items,
                meta,
                manifest: None,
            },
            failure,
            overtaken,
        )
    }

    /// The arguments of a load: its patch, whether it may take the
    /// predecessor, and the predecessor its manifest named.
    fn load_args_of(
        locale: Option<&str>,
        load: Option<(Option<&str>, bool)>,
        fallback: Option<&str>,
    ) -> Value {
        let (version, cold) = load.unwrap_or((None, false));
        load_args(locale, version, cold, fallback)
    }

    /// The arguments of the item load `generation`.
    fn item_load_args(&self, locale: Option<&str>, generation: u64) -> Value {
        let inner = self.lock();
        let items = inner.loads.items();
        Self::load_args_of(
            locale,
            items.load_of(generation),
            items.fallback_of(generation),
        )
    }

    /// The same for the champion load `chain`.
    fn meta_load_args(&self, locale: Option<&str>, chain: u64) -> Value {
        let inner = self.lock();
        let meta = inner.loads.meta();
        Self::load_args_of(locale, meta.load_of(chain), meta.fallback_of(chain))
    }
}

// Asset patches. The panels name their images after a patch, and a patch is
// known before, and without, the table (shared.js:224-226 sets
// `LolData.version` ahead of every load). The catalog therefore keeps the
// patches in a state of their own, never taken away by a failed or replaced
// load. The newest patch is what the answers told about the manifest, item
// and champion answers alike, failed ones included; each part tells its own
// patch when its load still holds the claim: an installed item table the
// patches it names, the champion answer the champion snapshot's, whether or
// not it holds a table and whether or not the items have arrived or failed. A
// replaced load tells no patch of its own.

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
        let mut told = told.clone();
        // The newest patch is the manifest's once it is known; a table of the
        // predecessor does not move it back.
        if let Some(version) = self.loads.manifest().version() {
            told.version = Some(version.to_owned());
        }
        self.patches = merged_patches(&self.patches, &told);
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
    #[cfg(any(test, feature = "test-support"))]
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

/// The patches a reply names, before any table is built: only the champion
/// snapshot's, which `get_static_meta` carries as `version`. The newest patch
/// comes from the manifest the answers name, not from here: the snapshot may
/// be the predecessor's.
pub(crate) fn asset_versions_of_replies(meta: Option<&Value>) -> AssetVersions {
    AssetVersions {
        meta_version: meta
            .and_then(|meta| meta["version"].as_str())
            .map(str::to_owned),
        ..AssetVersions::default()
    }
}

/// The table of a `get_item_db` reply in either shape, with what the reply
/// says about the load; `meta` is the `get_static_meta` reply whose champions
/// the table checks its champion-bound items against, if there is one. The
/// table names the manifest's patch as the latest and its own as installed,
/// when the reply says them; a bare table takes the patch most of its items
/// name for both (see [`item_db_from_replies`]).
pub(crate) fn item_db_of_reply(
    reply: Value,
    meta: Option<&Value>,
) -> Result<(ItemDb, ItemReport), String> {
    let payload = ItemDbPayload::from_reply(reply)?;
    let db = item_db_from_replies(&payload.items, meta)
        .ok_or_else(|| "get_item_db answered no item table".to_owned())?;
    let report = payload.report(|| evidence_complete_of(&db));
    let latest = report
        .manifest
        .as_ref()
        .and_then(|news| news.version.clone())
        .or_else(|| db.version().map(str::to_owned));
    let installed = report
        .version
        .clone()
        .or_else(|| db.item_version().map(str::to_owned));
    Ok((db.with_versions(latest, installed), report))
}

/// What [`CatalogSync::follow`] did with a locale.
#[derive(Debug, PartialEq, Eq)]
pub enum Followed {
    /// Neither part had a reason to load for this locale.
    Unchanged,
    /// What the load asked for is installed: the table of this locale, its
    /// champions, or whichever of the two the event found due. `meta_error` is
    /// why the champions are not, when they were asked for and
    /// `get_static_meta` failed.
    Installed { meta_error: Option<String> },
    /// A newer request came meanwhile; this answer was dropped.
    Outdated,
}

// `chain` is the meta chain number, not a failure count; the retry fires on the
// first in-game tick or locale event after `retry_after_s`, hence "after". The
// error is host text and may hold spaces or newlines, so it is JSON-quoted to
// keep the record on one line, like `renderer_fallback_record` in cli.rs.
fn champion_failure_record(chain: u64, retry_after_ms: Option<u64>, error: &str) -> String {
    let retry_after_s = companion_core::meta_chain::FAILURE_LOCK_MS
        .max(retry_after_ms.unwrap_or(0))
        .div_ceil(1000);
    format!(
        "overlay: champion-table load failed chain={chain} retry_after_s={retry_after_s} error={}",
        Value::String(error.to_owned())
    )
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    #[test]
    fn no_catalog_ticket_without_a_consumer_and_independent_tables_on_activation() {
        for (items, champions) in [(false, false), (true, false), (false, true), (true, true)] {
            let catalog = ItemCatalog::new();
            let ticket = catalog.request_for(None, Duration::ZERO, items, champions);
            assert_eq!(ticket.is_some(), items || champions);
            if let Some(ticket) = ticket {
                assert_eq!(ticket.items.is_some(), items);
                assert_eq!(ticket.meta.is_some(), champions);
            }
            assert!(catalog
                .retry_for(Duration::from_secs(90), false, false, None)
                .is_none());
        }
    }

    #[tokio::test]
    async fn leaving_during_manifest_starts_no_table_calls_and_allows_immediate_resume() {
        struct Host;
        impl WriteHost for Host {
            fn invoke(
                &self,
                command: &'static str,
                _: Value,
            ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send>>
            {
                panic!("unexpected request after hide: {command}")
            }
        }
        let sync = CatalogSync::new(ItemCatalog::new(), Arc::new(Host));
        let queued = sync.for_consumers(None, true, true, true).unwrap();
        assert!(sync.for_consumers(None, false, false, true).is_none());
        assert_eq!(sync.load(&queued).await.unwrap(), Followed::Outdated);
        let ticket = sync.for_consumers(None, true, true, true).unwrap();
        assert!(ticket.waits_for_the_manifest());
        assert!(sync.catalog.makes_manifest_call(ticket.manifest.unwrap()));
        assert!(sync.for_consumers(None, false, false, true).is_none());
        sync.catalog.manifest_call_answered(ticket.manifest.unwrap(), Ok(serde_json::json!({"manifestVersion":"16.18.1","manifestStale":false,"manifestRecheckAfterMs":21600000})), Duration::ZERO);
        assert_eq!(sync.load(&ticket).await.unwrap(), Followed::Outdated);
        let resumed = sync.for_consumers(None, true, true, true).unwrap();
        assert!(matches!(resumed.items, Some(Part::Load(_))));
        assert!(matches!(resumed.meta, Some((_, Part::Load(_)))));
    }

    #[test]
    fn champion_failure_records_chain_bounded_retry_delay_and_quoted_error() {
        assert_eq!(
            champion_failure_record(3, None, "offline"),
            "overlay: champion-table load failed chain=3 retry_after_s=60 error=\"offline\""
        );
        assert_eq!(
            champion_failure_record(4, Some(120_001), "host busy\nretry"),
            "overlay: champion-table load failed chain=4 retry_after_s=121 error=\"host busy\\nretry\""
        );
    }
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
    /// the tick is of a game, the table needs evidence and its time is up.
    /// Call it where the event is received, like [`request`](Self::request),
    /// and hand the ticket to the task that fetches.
    pub fn on_live(&self, in_game: bool) -> Option<LoadTicket> {
        if !in_game {
            return None;
        }
        self.catalog.retry(self.clock.now())
    }

    /// Registers the event for `locale` and returns the ticket of what it makes
    /// load, `None` when neither part has a reason to. The two parts decide on
    /// their own (see the module documentation): the ticket may ask for both,
    /// for the items alone or for the champions alone. Call it where the event
    /// is received and hand the ticket to the task that fetches: the order of
    /// events, not of task starts, decides which answer stays.
    pub fn request(&self, locale: Option<String>) -> Option<LoadTicket> {
        self.catalog.request(locale, self.clock.now())
    }

    #[cfg(any(windows, test))]
    pub(crate) fn for_consumers(
        &self,
        locale: Option<&str>,
        items: bool,
        champions: bool,
        changed: bool,
    ) -> Option<LoadTicket> {
        if changed {
            self.catalog.lock().consumers = Some((items, champions));
            if !items && !champions {
                return None;
            }
            self.catalog.request_for(
                locale.map(str::to_owned),
                self.clock.now(),
                items,
                champions,
            )
        } else {
            self.catalog
                .retry_for(self.clock.now(), items, champions, locale)
        }
    }

    /// Fetches what `ticket` asked for and installs each answer as it arrives,
    /// unless a newer request of its part has come by then: the manifest step
    /// first when the ticket waits for it, then the champion table does not
    /// wait for the items, the skill panel needs it when the item table is
    /// still on its way, failed, or came back empty. A failed or partial item
    /// load, and a table of the manifest's predecessor, is tried again by an
    /// event for the same locale and by a live tick once its time is up
    /// ([`on_live`](Self::on_live)). Missing champions are also asked for again
    /// by live ticks or a locale event once their own backoff has passed
    /// ([`request`](Self::request)). A failure answers with the error text of
    /// the host, without the status it carried.
    pub async fn load(&self, ticket: &LoadTicket) -> Result<Followed, String> {
        let waited = ticket.manifest.is_some();
        if let Some(call) = ticket.manifest {
            if self.catalog.makes_manifest_call(call) {
                let answer = self
                    .host
                    .invoke(
                        CommandName::GetDataDragonVersion.as_str(),
                        serde_json::json!({}),
                    )
                    .await;
                self.catalog
                    .manifest_call_answered(call, answer, self.clock.now());
            }
        }
        let (ticket, failure, overtaken) = self.catalog.decide(ticket).await;
        let (items, champions) =
            tokio::join!(self.load_items(&ticket), self.load_champions(&ticket));
        let items = items.or_else(|| failure.map(Err));
        match (items, champions) {
            (None, None) if overtaken => Ok(Followed::Outdated),
            // Once the manifest was known, neither part had a reason to load.
            (None, None) if waited => Ok(Followed::Unchanged),
            (Some(Err(error)), _) => Err(error),
            (Some(Ok(false)), _) | (_, Some(Ok(false))) => Ok(Followed::Outdated),
            (_, champions) => Ok(Followed::Installed {
                meta_error: champions.and_then(Result::err),
            }),
        }
    }

    /// The item side of a load: `None` when the ticket does not ask for it,
    /// else whether the table installed, or why it failed.
    async fn load_items(&self, ticket: &LoadTicket) -> Option<Result<bool, String>> {
        let Some(Part::Load(generation)) = ticket.items else {
            return None;
        };
        let args = self.catalog.item_load_args(ticket.locale(), generation);
        let reply = self
            .host
            .invoke(CommandName::GetItemDb.as_str(), args)
            .await;
        let now = self.clock.now();
        let fallback_error = reply
            .as_ref()
            .ok()
            .and_then(|reply| reply.get("fallbackError"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        // The slugs come from the champions in use when the table installs.
        let loaded = match reply {
            Ok(reply) => {
                item_db_of_reply(reply, None).map_err(|error| (error, FailureReport::default()))
            }
            Err(text) => {
                let failure = StaticLoadFailure::from_error_text(&text);
                let report = failure.report();
                Err((failure.error, report))
            }
        };
        let Some(claim) = self.catalog.claim(ticket) else {
            return Some(loaded.map(|_| false).map_err(|(error, _)| error));
        };
        Some(match loaded {
            Ok((db, report)) => match claim.install_reported(db, &report, now) {
                Installed::Table => Ok(true),
                Installed::Overtaken => Ok(false),
                Installed::Refused => Err(fallback_error.unwrap_or_default()),
            },
            Err((error, report)) => {
                claim.fail_reported(&report, now);
                Err(error)
            }
        })
    }

    /// The champion side of a load: `None` when the ticket does not ask for
    /// it, else whether the table installed, or why `get_static_meta` failed.
    async fn load_champions(&self, ticket: &LoadTicket) -> Option<Result<bool, String>> {
        let Some((_, Part::Load(chain))) = ticket.meta else {
            return None;
        };
        let args = self.catalog.meta_load_args(ticket.locale(), chain);
        let reply = self
            .host
            .invoke(CommandName::GetStaticMeta.as_str(), args)
            .await;
        let retry_after_ms = reply.as_ref().err().and_then(|error| {
            StaticLoadFailure::from_error_text(error)
                .retry_after_ms
                .copied()
        });
        let now = self.clock.now();
        let Some(claim) = self.catalog.claim_champions(ticket) else {
            return Some(Ok(false));
        };
        let result = claim.finish(reply, now);
        if let Err(error) = &result {
            eprintln!("{}", champion_failure_record(chain, retry_after_ms, error));
        }
        Some(result)
    }

    /// [`request`](Self::request) and [`load`](Self::load) in one call, for a
    /// caller that has no event order to keep.
    #[cfg(any(test, feature = "test-support"))]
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
