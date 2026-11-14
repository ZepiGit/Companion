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
//!   keyed by patch and language: nothing once the champions of this key are in
//!   use (no recheck), nothing while a load of it is on its way, nothing while
//!   this key failed (`_metaFailedUntil`, a minute or the server's wait; the
//!   champions of the manifest's predecessor lock the newest key like a
//!   failure, and meet the request of their language meanwhile); else a load.
//!   The ticks never ask for them.
//!
//! While the manifest is due for a recheck the host is asked whatever is known:
//! it may name a new patch, the way every load runs `loadVersion` first, and a
//! load asked before is not joined.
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

use companion_core::item_status::{
    evidence_complete_of, FailureReport, Installed, ItemAsk, ItemLoads, ItemReport, Manifest,
    ManifestNews,
};
use companion_core::items::ItemDb;
use companion_core::meta_chain::{Applied, MetaChain, MetaKey, MetaResult};
use companion_core::overlay::item_diff::view::AssetVersions;
use companion_core::overlay::next_buy::{item_db_from_replies, CatalogStatus};
use companion_core::overlay::skills::ChampionTable;
use companion_ipc::payloads::catalog::{
    load_args, status_args, ItemDbPayload, ManifestStatus, MetaStatus, StaticLoadFailure,
};
use serde_json::Value;

use crate::writes::WriteHost;

/// How long after a failed or partial load no tick asks again
/// (`LolData.REVALIDATE_BACKOFF_MS`); a server's longer `Retry-After` wins.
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

/// A language as the loads see it: the host's own default is `None`.
type Locale = Option<String>;

fn ms(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// What the champion side knows: `LolData.loadMeta` with the fields it keeps,
/// as `companion_core::meta_chain` keeps them. A table set by hand starts a
/// new chain; the epoch tells the chains apart, so a ticket of an old chain
/// never claims a load of the new one.
#[derive(Default)]
struct MetaLoad {
    epoch: u64,
    chain: MetaChain,
}

impl MetaLoad {
    /// The rule of `LolData.loadMeta` for an event of `locale` at `now`: the
    /// number of the load it starts, `None` when it starts none.
    fn on_event(
        &mut self,
        locale: Option<&str>,
        manifest: &Manifest,
        now: Duration,
    ) -> Option<u64> {
        let now = ms(now);
        let key = MetaKey::new(manifest.version(), locale.unwrap_or_default());
        self.chain.request_due(key, manifest.is_due(now), now).began
    }

    /// A table set by hand: the load running is outdated, and the next
    /// request loads even for the language asked for before.
    fn hand_set(&mut self) {
        *self = Self {
            epoch: self.epoch + 1,
            chain: MetaChain::default(),
        };
    }
}

#[derive(Default)]
struct Inner {
    db: Option<Arc<ItemDb>>,
    /// The champions of the newest `get_static_meta` answer that installed.
    /// It stays when a later load fails, like `LolData.champs`.
    champions: Option<Arc<ChampionTable>>,
    /// The item loads and the status of the table in use.
    items: ItemLoads<Locale>,
    meta: MetaLoad,
    /// What the answers told about the manifest (`LolData.version`).
    manifest: Manifest,
    /// The patches told so far, whatever became of the tables (see "Asset
    /// patches" below).
    patches: AssetVersions,
}

/// The item table the shell paints from. Until the first load finishes the
/// panel has nothing to show, like the JS before `LolData.items`.
#[derive(Clone, Default)]
pub struct ItemCatalog {
    inner: Arc<Mutex<Inner>>,
}

/// One load, handed out by [`ItemCatalog::request`] when the event arrives.
/// It carries the generation of each part it asks for and the order of its
/// calls to the host, so the answers tell the manifest in the order the calls
/// began.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadTicket {
    locale: Locale,
    items: Option<u64>,
    /// The epoch of the champion chain and the number of the load.
    meta: Option<(u64, u64)>,
    item_call: Option<u64>,
    meta_call: Option<u64>,
}

impl LoadTicket {
    /// The locale this load asks the host for.
    pub fn locale(&self) -> Option<&str> {
        self.locale.as_deref()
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
    pub fn install_reported(mut self, db: ItemDb, report: &ItemReport, now: Duration) -> Installed {
        let inner = &mut *self.inner;
        let installed = inner
            .items
            .installed(self.generation, report, &inner.manifest, ms(now));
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

    /// Ends the item side of the load as failed at `now`: no event or tick asks
    /// for the same locale again before the backoff has passed. The tables in
    /// use stay.
    pub fn fail(self, now: Duration) {
        self.fail_reported(&FailureReport::default(), now);
    }

    /// [`fail`](Self::fail) with what the host said about the failure: a
    /// server's longer wait blocks the key for that long.
    pub fn fail_reported(mut self, report: &FailureReport, now: Duration) {
        let inner = &mut *self.inner;
        inner
            .items
            .failed(self.generation, report, &inner.manifest, ms(now));
    }
}

/// The right to end the champion load of one ticket, held like [`Claim`].
pub struct ChampionClaim<'a> {
    inner: MutexGuard<'a, Inner>,
    chain: u64,
}

impl ChampionClaim<'_> {
    /// Ends the champion load with the host's `reply`, which arrived at `now`
    /// and told `news` about the manifest. The rules of `loadMeta` decide
    /// (`companion_core::meta_chain`): a load whose key is no longer the one
    /// asked for last, or whose patch the manifest moved past, ends without
    /// effect and tells no patch; one that counts installs its champions (the
    /// item table in use takes their slugs at once), locks its key after a
    /// failure, or, with the champions of the manifest's predecessor, installs
    /// them on a cold start and fails otherwise. The patch the answer names
    /// counts even when no table comes out of it. `Ok(true)` when the
    /// champions were installed, `Ok(false)` when the load no longer counted,
    /// the error when it failed.
    pub fn finish(
        mut self,
        reply: Result<Value, String>,
        news: Option<&ManifestNews>,
        now: Duration,
    ) -> Result<bool, String> {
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
        let applied = inner.meta.chain.complete_result(
            self.chain,
            result,
            news.and_then(|news| news.version.as_deref()),
            inner.manifest.version(),
            ms(now),
        );
        if !inner.meta.chain.counted(self.chain) {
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
            (_, Ok(_)) => match inner.meta.chain.outcome(self.chain) {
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

    /// What the answer of call `order` told about the manifest at `now`.
    fn hear(&mut self, order: u64, news: &ManifestNews, now: Duration) {
        if self.manifest.hear(order, news, ms(now)) {
            self.items.heard(&self.manifest);
        }
        let latest = AssetVersions {
            version: self.manifest.version().map(str::to_owned),
            ..AssetVersions::default()
        };
        self.note_patches(&latest);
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

    /// Installs a ready table at once and outdates the item load still
    /// running. Its locale is not known, so the next request loads even for
    /// the locale asked for before. The champions and their load are not
    /// touched.
    pub fn set(&self, db: ItemDb) {
        let mut inner = self.lock();
        let version = db.item_version().map(str::to_owned);
        inner.items.set_by_hand(version, evidence_complete_of(&db));
        inner.note_patches(&asset_versions_of(&db));
        inner.db = Some(Arc::new(db));
    }

    /// [`set`](Self::set) for the champion table: it is installed at once
    /// and outdates the champion load still running.
    pub fn set_champions(&self, champions: ChampionTable) {
        let mut inner = self.lock();
        inner.meta.hand_set();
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
    pub fn status(&self) -> CatalogStatus {
        self.lock().items.status()
    }

    /// Registers the event for `locale` at `now`, at the moment it arrives: the
    /// order of the requests is the order of the events, whichever task
    /// fetches first. Each part decides on its own whether the event makes it
    /// load (see the module documentation); a part that loads outdates the
    /// load of its own that was running, however late that answer comes, and a
    /// part that does not leaves the other alone. `None` when neither loads.
    pub fn request(&self, locale: Option<String>, now: Duration) -> Option<LoadTicket> {
        let mut inner = self.lock();
        let inner = &mut *inner;
        let items = match inner
            .items
            .request(locale.clone(), &inner.manifest, ms(now))
        {
            ItemAsk::Begin(generation) => Some(generation),
            ItemAsk::Fresh | ItemAsk::Blocked | ItemAsk::Join(_) => None,
        };
        let meta = inner
            .meta
            .on_event(locale.as_deref(), &inner.manifest, now)
            .map(|chain| (inner.meta.epoch, chain));
        let item_call = items.map(|_| inner.manifest.call());
        let meta_call = meta.map(|_| inner.manifest.call());
        (items.is_some() || meta.is_some()).then_some(LoadTicket {
            locale,
            items,
            meta,
            item_call,
            meta_call,
        })
    }

    /// The tick-driven retry of ui/overlay.js:753-761, for a tick of a game
    /// (the caller checks `inGame`) at time `now`. A ticket for the items when
    /// the table needs evidence (missing, partial, of the manifest's
    /// predecessor, or unable to follow the locale), no item load is running
    /// and its time is up; it asks for the locale last asked for, the host's
    /// own when none was. The champions are no reason to ask, and a champion
    /// load on its way is no reason to wait: the JS has no tick retry for
    /// them. `None` otherwise, so the host is never asked on every tick.
    pub fn retry(&self, now: Duration) -> Option<LoadTicket> {
        let mut inner = self.lock();
        let inner = &mut *inner;
        let generation = inner.items.tick(&inner.manifest, ms(now))?;
        let locale = inner.items.desired().cloned().flatten();
        let item_call = Some(inner.manifest.call());
        Some(LoadTicket {
            locale,
            items: Some(generation),
            meta: None,
            item_call,
            meta_call: None,
        })
    }

    /// The claim to install the item answer of `ticket`'s load, `None` when the
    /// ticket does not ask for the items or a newer request or table has
    /// outdated it.
    pub fn claim(&self, ticket: &LoadTicket) -> Option<Claim<'_>> {
        let generation = ticket.items?;
        let inner = self.lock();
        inner
            .items
            .is_current(generation)
            .then_some(Claim { inner, generation })
    }

    /// The claim to end the champion load of `ticket`, `None` when the ticket
    /// does not ask for the champions or a table set by hand started a new
    /// chain since.
    pub fn claim_champions(&self, ticket: &LoadTicket) -> Option<ChampionClaim<'_>> {
        let (epoch, chain) = ticket.meta?;
        let inner = self.lock();
        (inner.meta.epoch == epoch).then_some(ChampionClaim { inner, chain })
    }

    /// Installs the item answer of `ticket`'s load, which arrived at `now`,
    /// unless it is outdated. Returns whether the table was installed.
    pub fn finish_load(&self, ticket: &LoadTicket, db: ItemDb, now: Duration) -> bool {
        match self.claim(ticket) {
            Some(claim) => claim.install(db, now),
            None => false,
        }
    }

    /// An item load failed at `now`: no event or tick asks for the same locale
    /// again before the backoff has passed, unless a newer request has replaced
    /// the failed one meanwhile.
    pub fn fail_load(&self, ticket: &LoadTicket, now: Duration) {
        if let Some(claim) = self.claim(ticket) {
            claim.fail(now);
        }
    }

    /// What the answer of the call `order` told about the manifest, heard at
    /// `now`, whether or not its load still counts: `loadVersion` sets
    /// `LolData.version` for every load. Only an answer of a call that began
    /// after the one heard last changes what is known.
    pub fn hear(&self, order: u64, news: &ManifestNews, now: Duration) {
        self.lock().hear(order, news, now);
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
        // The newest patch is the manifest's once an answer named it; a table
        // of the predecessor does not move it back.
        if self.manifest.version().is_some() {
            told.version = self.manifest.version().map(str::to_owned);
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
pub fn asset_versions_of_replies(meta: Option<&Value>) -> AssetVersions {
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
pub fn item_db_of_reply(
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

/// What a `get_static_meta` reply says about the manifest, if it says it.
fn manifest_of_meta(meta: &Value) -> Option<ManifestNews> {
    serde_json::from_value::<ManifestStatus>(meta.clone())
        .ok()
        .and_then(|status| status.news())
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
    let (items, meta) = tokio::join!(
        host.invoke("get_item_db", status_args(locale)),
        host.invoke("get_static_meta", status_args(locale))
    );
    let items = items.map_err(|text| StaticLoadFailure::from_error_text(&text).error)?;
    let heard = asset_versions_of_replies(meta.as_ref().ok());
    let (meta, meta_error) = match meta {
        Ok(meta) => (Some(meta), None),
        Err(text) => (None, Some(StaticLoadFailure::from_error_text(&text).error)),
    };
    let (db, _) = item_db_of_reply(items, meta.as_ref())?;
    Ok(Loaded {
        db: db.with_meta_version(heard.meta_version),
        meta_error,
    })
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

    /// Fetches what `ticket` asked for and installs each answer as it arrives,
    /// unless a newer request of its part has come by then: the champion table
    /// does not wait for the items, the skill panel needs it when the item
    /// table is still on its way, failed, or came back empty. A failed or
    /// partial item load, and a table of the manifest's predecessor, is tried
    /// again by an event for the same locale and by a live tick once its time
    /// is up ([`on_live`](Self::on_live)). Failed champions are asked for again
    /// by an event for the same locale once their own backoff has passed
    /// ([`request`](Self::request)). A failure answers with the error text of
    /// the host, without the status it carried.
    pub async fn load(&self, ticket: &LoadTicket) -> Result<Followed, String> {
        let (items, champions) = tokio::join!(self.load_items(ticket), self.load_champions(ticket));
        match (items, champions) {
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
        ticket.items?;
        // Only a cold start may take the predecessor's table.
        let holds = self.catalog.lock().items.has_table();
        let reply = self
            .host
            .invoke("get_item_db", load_args(ticket.locale(), holds))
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
        let news = match &loaded {
            Ok((_, report)) => report.manifest.clone(),
            Err((_, report)) => report.manifest.clone(),
        };
        if let (Some(news), Some(order)) = (news, ticket.item_call) {
            self.catalog.hear(order, &news, now);
        }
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
        ticket.meta?;
        let holds = self.catalog.lock().meta.chain.installed().is_some();
        let reply = self
            .host
            .invoke("get_static_meta", load_args(ticket.locale(), holds))
            .await;
        let now = self.clock.now();
        let news = match &reply {
            Ok(meta) => manifest_of_meta(meta),
            Err(text) => StaticLoadFailure::from_error_text(text).report().manifest,
        };
        if let (Some(news), Some(order)) = (&news, ticket.meta_call) {
            self.catalog.hear(order, news, now);
        }
        let Some(claim) = self.catalog.claim_champions(ticket) else {
            return Some(Ok(false));
        };
        Some(claim.finish(reply, news.as_ref(), now))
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
