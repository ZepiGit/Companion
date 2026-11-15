//! The item table the next-buy panel prices with, the champion table the
//! skill panel resolves its champion in, and how both follow the client
//! language.
//!
//! The host answers `get_item_db` and `get_static_meta` after the shell is up,
//! so the tables arrive late and have to be replaced when the client reports a
//! new `locale` (ui/overlay.js:74-75 reloads through `LolData.setLocale`).
//!
//! The two parts are two state machines that never look at each other, like
//! `LolData.load` and `LolData.loadMeta`, which `setLocale` starts one after the
//! other (ui/shared.js:253-256). Each keeps the language it was asked for, the
//! load on its way, the failure that blocks it for a while and its own
//! generation. A `locale` event asks both, and each decides by its own rule:
//!
//! - items (`load`, ui/shared.js:336-350): nothing while the table of this
//!   language is checked fresh (`_itemNextCheck`: six hours after a complete
//!   table, a minute after any other), nothing while this language failed
//!   (`_itemFailedUntil`, a minute), nothing while a load of it is on its way;
//!   else a load. The live ticks ask for the items alone
//!   (ui/overlay.js:753-761), once the table needs evidence and the time after
//!   the last failure or load is over.
//! - champions (`loadMeta`, ui/shared.js:488-496): nothing once the champions of
//!   this language are in use (no recheck), nothing while a load of it is on its
//!   way, nothing while this language failed (`_metaFailedUntil`, a minute);
//!   else a load. The ticks never ask for them.
//!
//! An event for another language than the one a part is loading drops that
//! load, whether or not it starts a new one (the answer is checked against the
//! language asked for last, `_itemDesiredKey` and `_metaDesiredKey`). Two loads
//! of one part can overlap, and the slower one may be the older one: every load
//! takes a generation number when the event that asks for it arrives, and
//! installs its answer only while it is still the newest of its part. A load of
//! one part never outdates a load of the other.
//!
//! Each answer is installed the moment it arrives, the champion table when
//! `get_static_meta` answered, whether or not the items did, and the item table
//! when `get_item_db` did. The items bound to a champion read their slugs from
//! the champion table in use, as `LolData` reads `this.champs` when it checks
//! one: whichever answer comes second, the table next buy reads ends up with
//! them.
//!
//! The patches the panels name their images after are kept apart from the
//! tables (see "Asset patches" below): the item load tells the patches of its
//! table when it installs, the champion load the champion snapshot's when its
//! answer arrives, each only while its own generation still holds.
//!
//! The generations, the languages, the failures and the tables sit behind one
//! lock. A check on one of them and the change that depends on it happen in
//! one critical section, so no request or hand-set table can slip between an
//! old answer passing the check and being installed.
//!
//! The table in use stays installed until a new one loads; a complete one ends
//! the tick retries.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::{champion_icon_url, AssetVersions};
use companion_core::overlay::jungler_page::IconLookup;
use companion_core::overlay::next_buy::{item_db_from_replies, CatalogStatus};
use companion_core::overlay::skills::ChampionTable;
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

/// A language as the loads see it: the host's own default is `None`.
type Locale = Option<String>;

/// Whether `slot` holds `locale`: the outer `None` is a slot nobody filled.
fn holds(slot: &Option<Locale>, locale: Option<&str>) -> bool {
    slot.as_ref().is_some_and(|held| held.as_deref() == locale)
}

/// A failed fetch of one language and how long it blocks that language
/// (`_itemFailedKey` with `_itemFailedUntil`, `_metaFailedKey` with
/// `_metaFailedUntil`).
struct Failure {
    locale: Locale,
    until: Duration,
}

impl Failure {
    fn blocks(&self, locale: Option<&str>, now: Duration) -> bool {
        self.locale.as_deref() == locale && now < self.until
    }
}

/// What the item side knows: `LolData.load` and the fields it keeps.
#[derive(Default)]
struct ItemLoad {
    /// Counts the item loads that started and the item tables set by hand; a
    /// load is current while its ticket carries the latest value.
    generation: u64,
    /// The language the newest event or tick asked for (`locale_v1`): the
    /// outer `None` before the first. A tick retries this one.
    desired: Option<Locale>,
    /// The language of the load on its way, if one is.
    running: Option<Locale>,
    /// The language of the table in use (`localeFile`); `None` for a table of
    /// unknown language, which no event takes for fresh.
    loaded: Option<Locale>,
    /// No event or tick takes the table in use for stale before this time
    /// (`_itemNextCheck`): the load time plus what its status allows.
    next_check: Duration,
    failed: Option<Failure>,
    /// The table in use could not follow the last request
    /// (`itemStatus.state === "stale"`).
    stale: bool,
}

impl ItemLoad {
    /// The rule of `LolData.load` for an event of `locale` at `now`: the
    /// generation of the load it starts, `None` when it starts none.
    fn on_event(&mut self, locale: Option<&str>, now: Duration) -> Option<u64> {
        self.desired = Some(locale.map(str::to_owned));
        if self.running.is_some() && !holds(&self.running, locale) {
            self.outdate();
        }
        if holds(&self.loaded, locale) && now < self.next_check {
            // The table of this language is served as it is (shared.js:339-343).
            self.stale = false;
            return None;
        }
        if self
            .failed
            .as_ref()
            .is_some_and(|failed| failed.blocks(locale, now))
        {
            return None;
        }
        if self.running.is_some() {
            return None;
        }
        Some(self.begin(locale))
    }

    /// The tick rule of ui/overlay.js:753-761: a load is due when the table
    /// needs evidence, none is on its way, and both the time of the last load
    /// (ignored for a stale table) and the failure of the language asked for
    /// are over.
    fn tick_due(&self, status: CatalogStatus, now: Duration) -> bool {
        if self.running.is_some() || !status.needs_evidence() {
            return false;
        }
        let check = if status == CatalogStatus::Stale {
            Duration::ZERO
        } else {
            self.next_check
        };
        let failed_until = self
            .failed
            .as_ref()
            .filter(|failed| holds(&self.desired, failed.locale.as_deref()))
            .map_or(Duration::ZERO, |failed| failed.until);
        now >= check.max(failed_until)
    }

    fn begin(&mut self, locale: Option<&str>) -> u64 {
        self.generation += 1;
        self.desired = Some(locale.map(str::to_owned));
        self.running = Some(locale.map(str::to_owned));
        self.generation
    }

    /// The load on its way is no longer wanted: its answer installs nothing.
    fn outdate(&mut self) {
        self.generation += 1;
        self.running = None;
    }

    fn installed(&mut self, locale: Locale, next_check: Duration) {
        self.running = None;
        self.loaded = Some(locale);
        self.next_check = next_check;
        self.failed = None;
        self.stale = false;
    }

    fn failed(&mut self, locale: Locale, now: Duration) {
        self.running = None;
        self.stale = true;
        self.failed = Some(Failure {
            locale,
            until: now + REVALIDATE_BACKOFF,
        });
    }

    /// What a table set by hand does to the bookkeeping: the load running is
    /// outdated, and the next request loads even for the language asked for
    /// before. No load time is known either: a partial table is asked for by
    /// the first tick.
    fn hand_set(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }
}

/// What the champion side knows: `LolData.loadMeta` and the fields it keeps.
#[derive(Default)]
struct MetaLoad {
    generation: u64,
    running: Option<Locale>,
    /// The language of the champions in use; `None` for champions of unknown
    /// language, which no event takes for fresh.
    loaded: Option<Locale>,
    failed: Option<Failure>,
}

impl MetaLoad {
    /// The rule of `LolData.loadMeta` for an event of `locale` at `now`: the
    /// generation of the load it starts, `None` when it starts none.
    fn on_event(&mut self, locale: Option<&str>, now: Duration) -> Option<u64> {
        if self.running.is_some() && !holds(&self.running, locale) {
            self.generation += 1;
            self.running = None;
        }
        if holds(&self.loaded, locale) || self.running.is_some() {
            return None;
        }
        if self
            .failed
            .as_ref()
            .is_some_and(|failed| failed.blocks(locale, now))
        {
            return None;
        }
        self.generation += 1;
        self.running = Some(locale.map(str::to_owned));
        Some(self.generation)
    }

    fn installed(&mut self, locale: Locale) {
        self.running = None;
        self.loaded = Some(locale);
        self.failed = None;
    }

    fn failed(&mut self, locale: Locale, now: Duration) {
        self.running = None;
        self.failed = Some(Failure {
            locale,
            until: now + REVALIDATE_BACKOFF,
        });
    }

    /// As [`ItemLoad::hand_set`], for the champions.
    fn hand_set(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }
}

struct Inner {
    db: Option<Arc<ItemDb>>,
    /// The champions of the newest `get_static_meta` answer that installed.
    /// It stays when a later load fails, like `LolData.champs`.
    champions: Option<Arc<ChampionTable>>,
    /// What the evidence of the installed table says about it; meaningless
    /// without a table.
    table_status: CatalogStatus,
    items: ItemLoad,
    meta: MetaLoad,
    /// The patches told so far, whatever became of the tables (see "Asset
    /// patches" below).
    patches: AssetVersions,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            db: None,
            champions: None,
            table_status: CatalogStatus::Unavailable,
            items: ItemLoad::default(),
            meta: MetaLoad::default(),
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
/// It carries the generation of each part it asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadTicket {
    locale: Locale,
    items: Option<u64>,
    meta: Option<u64>,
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
    locale: Locale,
}

impl Claim<'_> {
    /// Installs the table, loaded at `now`, and ends the item side of the
    /// load. A complete table ends the retries; a partial one is asked for
    /// again once its time is up. A load that may install has not failed. The
    /// table takes the slugs of the champions in use, when there are any, and
    /// tells the catalog the patches it names.
    pub fn install(mut self, db: ItemDb, now: Duration) {
        let status = CatalogStatus::of_table(&db);
        self.inner.note_patches(&asset_versions_of(&db));
        let db = match &self.inner.champions {
            Some(champions) => db.with_champion_slugs(champions.slugs().clone()),
            None => db,
        };
        self.inner.db = Some(Arc::new(db));
        self.inner.table_status = status;
        let locale = std::mem::take(&mut self.locale);
        self.inner
            .items
            .installed(locale, now + status.recheck_after());
    }

    /// Ends the item side of the load as failed at `now`: no event or tick asks
    /// for the same locale again before the backoff has passed. The tables in
    /// use stay.
    pub fn fail(mut self, now: Duration) {
        let locale = std::mem::take(&mut self.locale);
        self.inner.items.failed(locale, now);
    }
}

/// The right to install the champion answer of one load, held like [`Claim`].
pub struct ChampionClaim<'a> {
    inner: MutexGuard<'a, Inner>,
    locale: Locale,
}

impl ChampionClaim<'_> {
    /// Tells the catalog the patches the answer of this load named. Only the
    /// load that still holds the claim can tell them, so a replaced load tells
    /// nothing; and the answer may name a patch though it holds no usable
    /// champion table, so this is separate from [`install`](Self::install).
    pub fn note_asset_versions(&mut self, told: &AssetVersions) {
        self.inner.note_patches(told);
    }

    /// Installs the champion table and ends the meta side of the load. The
    /// item table in use takes its slugs at once.
    pub fn install(mut self, champions: ChampionTable) {
        let locale = std::mem::take(&mut self.locale);
        self.inner.meta.installed(locale);
        self.inner.adopt_champions(champions);
    }

    /// Ends the meta side of the load as failed at `now`: no event asks for the
    /// same locale again before the backoff is over, and no tick does. The
    /// champions in use stay.
    pub fn fail(mut self, now: Duration) {
        let locale = std::mem::take(&mut self.locale);
        self.inner.meta.failed(locale, now);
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

    /// `LolData.itemStatus.state`: no table is `Unavailable`, a table that
    /// could not follow the newest request is `Stale`, else what its evidence
    /// says.
    fn status(&self) -> CatalogStatus {
        match (&self.db, self.items.stale) {
            (None, _) => CatalogStatus::Unavailable,
            (Some(_), true) => CatalogStatus::Stale,
            (Some(_), false) => self.table_status,
        }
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
        inner.items.hand_set();
        inner.table_status = CatalogStatus::of_table(&db);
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
        self.lock().status()
    }

    /// Registers the event for `locale` at `now`, at the moment it arrives: the
    /// order of the requests is the order of the events, whichever task
    /// fetches first. Each part decides on its own whether the event makes it
    /// load (see the module documentation); a part that loads outdates the
    /// load of its own that was running, however late that answer comes, and a
    /// part that does not leaves the other alone. `None` when neither loads.
    pub fn request(&self, locale: Option<String>, now: Duration) -> Option<LoadTicket> {
        let mut inner = self.lock();
        let items = inner.items.on_event(locale.as_deref(), now);
        let meta = inner.meta.on_event(locale.as_deref(), now);
        (items.is_some() || meta.is_some()).then_some(LoadTicket {
            locale,
            items,
            meta,
        })
    }

    /// The tick-driven retry of ui/overlay.js:753-761, for a tick of a game
    /// (the caller checks `inGame`) at time `now`. A ticket for the items when
    /// the table needs evidence (missing, partial, or unable to follow the
    /// locale), no item load is running and the time after the last failure or
    /// load is over; it asks for the locale last asked for, the host's own when
    /// none was. The champions are no reason to ask, and a champion load on its
    /// way is no reason to wait: the JS has no tick retry for them. `None`
    /// otherwise, so the host is never asked on every tick.
    pub fn retry(&self, now: Duration) -> Option<LoadTicket> {
        let mut inner = self.lock();
        let status = inner.status();
        if !inner.items.tick_due(status, now) {
            return None;
        }
        let locale = inner.items.desired.clone().flatten();
        let generation = inner.items.begin(locale.as_deref());
        Some(LoadTicket {
            locale,
            items: Some(generation),
            meta: None,
        })
    }

    /// The claim to install the item answer of `ticket`'s load, `None` when the
    /// ticket does not ask for the items or a newer request or table has
    /// outdated it.
    pub fn claim(&self, ticket: &LoadTicket) -> Option<Claim<'_>> {
        let generation = ticket.items?;
        let inner = self.lock();
        (inner.items.generation == generation).then(|| Claim {
            inner,
            locale: ticket.locale.clone(),
        })
    }

    /// [`claim`](Self::claim) for the champion answer of `ticket`'s load.
    pub fn claim_champions(&self, ticket: &LoadTicket) -> Option<ChampionClaim<'_>> {
        let generation = ticket.meta?;
        let inner = self.lock();
        (inner.meta.generation == generation).then(|| ChampionClaim {
            inner,
            locale: ticket.locale.clone(),
        })
    }

    /// Installs the item answer of `ticket`'s load, which arrived at `now`,
    /// unless it is outdated. Returns whether the table was installed.
    pub fn finish_load(&self, ticket: &LoadTicket, db: ItemDb, now: Duration) -> bool {
        match self.claim(ticket) {
            Some(claim) => {
                claim.install(db, now);
                true
            }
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
}

// Asset patches. The panels name their images after a patch, and a patch is
// known before, and without, the table (shared.js:224-226 sets
// `LolData.version` ahead of every load). The catalog therefore keeps the
// patches in a state of their own, never taken away by a failed or replaced
// load. Each part tells its own, when its load still holds the claim: an
// installed item table the patches it names, the champion answer the
// champion snapshot's, whether or not it holds a table and whether or not the
// items have arrived or failed. A replaced load tells nothing.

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

/// The patches a reply names, before any table is built: only the champion
/// snapshot's, which `get_static_meta` carries as `version`. The item reply
/// carries no patch of its own (the table takes the one its items name, see
/// [`item_db_from_replies`]).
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
    let (items, meta) = tokio::join!(
        host.invoke("get_item_db", host_args(locale)),
        host.invoke("get_static_meta", host_args(locale))
    );
    let items = items?;
    let heard = asset_versions_of_replies(meta.as_ref().ok());
    let (meta, meta_error) = match meta {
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

fn host_args(locale: Option<&str>) -> Value {
    match locale {
        Some(locale) => json!({ "locale": locale }),
        None => json!({}),
    }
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
    /// table is still on its way, failed, or came back empty. A failed item
    /// load is tried again by an event for the same locale and by a live tick
    /// once the backoff has passed ([`on_live`](Self::on_live)); so is a
    /// partial table, a minute after it loaded. Failed champions are asked for
    /// again by an event for the same locale once their own backoff has passed
    /// ([`request`](Self::request)).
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
        let reply = self
            .host
            .invoke("get_item_db", host_args(ticket.locale()))
            .await;
        let now = self.clock.now();
        // The slugs come from the champions in use when the table installs.
        let items = reply.and_then(|items| {
            item_db_from_replies(&items, None)
                .ok_or_else(|| "get_item_db answered no item table".to_owned())
        });
        let Some(claim) = self.catalog.claim(ticket) else {
            return Some(items.map(|_| false));
        };
        Some(match items {
            Ok(db) => {
                claim.install(db, now);
                Ok(true)
            }
            Err(error) => {
                claim.fail(now);
                Err(error)
            }
        })
    }

    /// The champion side of a load: `None` when the ticket does not ask for
    /// it, else whether the table installed, or why `get_static_meta` failed.
    async fn load_champions(&self, ticket: &LoadTicket) -> Option<Result<bool, String>> {
        ticket.meta?;
        let reply = self
            .host
            .invoke("get_static_meta", host_args(ticket.locale()))
            .await;
        let now = self.clock.now();
        // The patch is the answer's, so it counts even when no table comes out
        // of it, and whichever of the two loads finishes first.
        let heard = asset_versions_of_replies(reply.as_ref().ok());
        let champions = reply.and_then(|meta| {
            ChampionTable::from_meta(&meta)
                .ok_or_else(|| "get_static_meta answered no champion table".to_owned())
        });
        let Some(mut claim) = self.catalog.claim_champions(ticket) else {
            return Some(Ok(false));
        };
        claim.note_asset_versions(&heard);
        Some(match champions {
            Ok(champions) => {
                claim.install(champions);
                Ok(true)
            }
            Err(error) => {
                claim.fail(now);
                Err(error)
            }
        })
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
