//! The item half of `LolData` (`load`, `loadVersion` in ui/shared.js:216-396)
//! and the live-tick retry of the overlay (ui/overlay.js:753-761) as pure
//! rules: what a request for a language does (the table is fresh, the
//! language is blocked after a failure, a load runs already, or a new load
//! starts), which status the table in use has (`itemStatus.state`), when it is
//! checked again (`_itemNextCheck`), how long a failure blocks its key
//! (`_itemFailedKey`, `_itemFailedUntil`), and when a tick asks the host again.
//!
//! Every `load` runs `loadVersion()` first; the caller does the same with the
//! host's manifest call (`get_data_dragon_version`) and keeps what it said in
//! [`Manifest`]: the patch, whether its recheck failed, and when the host
//! checks it again. [`ItemLoads`] then takes the request with the manifest
//! known (`companion_core::catalog_loads` runs both steps in order).
//!
//! The caller owns the clock (milliseconds), the host and the table.

use crate::items::ItemDb;

/// `LolData.REVALIDATE_BACKOFF_MS`: how long a failure or an incomplete table
/// waits before it is asked for again.
pub const REVALIDATE_BACKOFF_MS: u64 = 60_000;

/// `LolData.VERSION_TTL_MS`: how long a complete table stands.
pub const VERSION_TTL_MS: u64 = 6 * 60 * 60 * 1000;

/// `LolData.itemStatus.state` (ui/shared.js:340, 379, 392), with `available`
/// named `Ready`. A loaded table is `Ready` or `Partial`; `Stale` is a table
/// that is not the newest patch's or could not follow a later request,
/// `Unavailable` is no table at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogStatus {
    Ready,
    Partial,
    Stale,
    Unavailable,
}

impl CatalogStatus {
    /// The status a table gets from its own evidence, for a host that reports
    /// none (ui/shared.js:379): `Ready` when both optional parts were there,
    /// else `Partial`. The JS reads that off the evidence it fetched
    /// (`plugin.length > 0` and a catalog row of type `ItemData`); a bare
    /// `get_item_db` reply carries only the table, so the evidence is read off
    /// what `normalizeItemData` leaves in it: the plugin url on the items the
    /// plugin knows (`provenance.plugin`) and the catalog url on the items the
    /// catalog verifies (`provenance.catalog`).
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn of_table(db: &ItemDb) -> Self {
        if evidence_complete_of(db) {
            Self::Ready
        } else {
            Self::Partial
        }
    }

    /// `needsEvidence` of the live tick (ui/overlay.js:753): every status but
    /// `Ready` asks for the table again.
    pub fn needs_evidence(self) -> bool {
        self != Self::Ready
    }

    /// The JS name of the status (`itemStatus.state`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "available",
            Self::Partial => "partial",
            Self::Stale => "stale",
            Self::Unavailable => "unavailable",
        }
    }
}

/// The status of a table in use: `Stale` when it is not the newest patch's
/// (or the manifest recheck failed), else `Ready` for complete evidence and
/// `Partial` without it.
fn status_of(stale: bool, evidence_complete: bool) -> CatalogStatus {
    if stale {
        CatalogStatus::Stale
    } else if evidence_complete {
        CatalogStatus::Ready
    } else {
        CatalogStatus::Partial
    }
}

/// Whether the table carries both parts of the optional evidence on at least
/// one item each (see [`CatalogStatus::of_table`]).
pub fn evidence_complete_of(db: &ItemDb) -> bool {
    let provenance = || db.items().values().map(|item| &item.provenance);
    provenance().any(|provenance| provenance.plugin.is_some())
        && provenance().any(|provenance| provenance.catalog.is_some())
}

/// [`evidence_complete_of`] for the rows of a `get_item_db` table as JSON,
/// without building the table.
pub fn evidence_complete_of_rows(items: &serde_json::Value) -> bool {
    let rows = || items.as_object().into_iter().flat_map(|rows| rows.values());
    let names = |part: &str| {
        rows().any(|row| {
            row.get("provenance")
                .and_then(|provenance| provenance.get(part))
                .is_some_and(|value| !value.is_null())
        })
    };
    names("plugin") && names("catalog")
}

/// How long after a load at `now_ms` the table is checked again
/// (`_itemNextCheck`, ui/shared.js:380): the long wait for complete evidence,
/// the backoff otherwise.
pub fn next_check_ms(evidence_complete: bool, now_ms: u64) -> u64 {
    now_ms.saturating_add(if evidence_complete {
        VERSION_TTL_MS
    } else {
        REVALIDATE_BACKOFF_MS
    })
}

/// When the table of a load at `now_ms` is checked again: when the check of
/// its evidence ends (`evidence.revalidateAt`, ui/shared.js:277-278, 380), as
/// the host reports it in ms after the reply, else as [`next_check_ms`]
/// reckons it from the load. The check of a patch is shared by every
/// language, so a load of another language inside its window keeps its end.
pub fn evidence_next_check_ms(
    evidence_complete: bool,
    evidence_recheck_after_ms: Option<u64>,
    now_ms: u64,
) -> u64 {
    match evidence_recheck_after_ms {
        Some(after) => now_ms.saturating_add(after),
        None => next_check_ms(evidence_complete, now_ms),
    }
}

/// The item rows after a load (`this.items = { ...(this.items || {}),
/// ...next.items }`, ui/shared.js:373-375): every row of `next`, and every
/// row of `held` whose id `next` lacks, so a historic id (an old match, an
/// import) stays readable. A kept row names the patch it came from: its own
/// `assetVersion`, or `held_version` when it carries none (the narrow rows of
/// an older host). The rules of the table read the patch of every row against
/// the table's own (ui/shared.js:700-701), so no kept row is sold.
pub fn merge_item_rows(
    held: Option<&serde_json::Value>,
    held_version: Option<&str>,
    next: &serde_json::Value,
) -> serde_json::Value {
    let (Some(held), Some(next_rows)) = (held.and_then(|held| held.as_object()), next.as_object())
    else {
        return next.clone();
    };
    let mut merged = next_rows.clone();
    for (id, row) in held {
        if merged.contains_key(id) {
            continue;
        }
        let mut row = row.clone();
        if let (Some(fields), Some(version)) = (row.as_object_mut(), held_version) {
            let named = fields
                .get("assetVersion")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|patch| !patch.is_empty());
            if !named {
                fields.insert("assetVersion".to_owned(), version.into());
            }
        }
        merged.insert(id.clone(), row);
    }
    serde_json::Value::Object(merged)
}

/// Until when a failure at `now_ms` blocks its key (ui/shared.js:382, 391):
/// the backoff, or the server's `Retry-After` when that is later.
pub fn failed_until_ms(now_ms: u64, retry_after_ms: Option<u64>) -> u64 {
    now_ms.saturating_add(REVALIDATE_BACKOFF_MS.max(retry_after_ms.unwrap_or(0)))
}

/// What the host said about the manifest (what one `loadVersion` resolved).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestNews {
    /// The newest patch of the manifest; `None` when the manifest failed and
    /// no list was known.
    pub version: Option<String>,
    /// The recheck failed and the last known list served
    /// (`versionStatus.state === "stale"`).
    pub stale: bool,
    /// How long after the reply the host checks the manifest again
    /// (`_versionNextCheck`); `None` when the host does not say, and then no
    /// request ever waits for it.
    pub recheck_after_ms: Option<u64>,
    /// The patch a cold load falls back to: the first other patch of the
    /// list (`this.versions?.find(candidate => candidate !== version)`,
    /// ui/shared.js:355, 501); `None` when the list names none or the host
    /// does not say.
    pub previous: Option<String>,
}

/// `LolData.version`, `versionStatus` and `_versionNextCheck` as the
/// manifest calls told them. Every call takes an order number when it starts;
/// only the answer of a call that started after the one heard last changes
/// what is known, so a slow old answer never names an older patch over a
/// newer one (the host's manifest only moves forward between the calls).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    version: Option<String>,
    previous: Option<String>,
    stale: bool,
    /// `None` until an answer names a recheck time.
    recheck_at_ms: Option<u64>,
    heard_from: u64,
    calls: u64,
}

impl Manifest {
    /// The newest patch known (`LolData.version`).
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The predecessor the list of the newest patch names (`LolData.versions`
    /// read by a cold load).
    pub fn previous(&self) -> Option<&str> {
        self.previous.as_deref()
    }

    /// Whether the last recheck failed (`versionStatus.state === "stale"`).
    pub fn is_stale(&self) -> bool {
        self.stale
    }

    /// Whether a call made at `now_ms` makes the host check the manifest
    /// again (`Date.now() >= _versionNextCheck`): the patch may move with it,
    /// so nothing known may answer such a request in place of the host.
    fn is_due(&self, now_ms: u64) -> bool {
        self.recheck_at_ms.is_some_and(|at| now_ms >= at)
    }

    /// Whether a load must ask the manifest at `now_ms` before it builds its
    /// key: nothing was heard yet, or the window is over
    /// (`Date.now() >= _versionNextCheck`).
    pub fn needs_check(&self, now_ms: u64) -> bool {
        self.heard_from == 0 || self.is_due(now_ms)
    }

    /// A new call to the host starts: its order number.
    pub fn call(&mut self) -> u64 {
        self.calls += 1;
        self.calls
    }

    /// The reply of call `order`, which arrived at `now_ms`, said `news`.
    /// `true` when that changed what is known.
    pub fn hear(&mut self, order: u64, news: &ManifestNews, now_ms: u64) -> bool {
        if order < self.heard_from {
            return false;
        }
        self.calls = self.calls.max(order);
        let before = self.clone();
        self.heard_from = order;
        self.version = news.version.clone();
        self.previous = news.previous.clone();
        self.stale = news.stale;
        self.recheck_at_ms = news
            .recheck_after_ms
            .map(|after| now_ms.saturating_add(after));
        before.version != self.version || before.stale != self.stale
    }
}

/// What the host said about one finished item load next to the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemReport {
    /// The patch the table is of (`itemVersion`); `None` from a host that
    /// does not say.
    pub version: Option<String>,
    /// The manifest the load asked; `None` from a host that does not say:
    /// then no fallback is known and the evidence alone decides.
    pub manifest: Option<ManifestNews>,
    /// Both parts of the optional evidence were usable (`evidence.complete`).
    pub evidence_complete: bool,
    /// The `Retry-After` of the newest patch's failure when the table is its
    /// predecessor's.
    pub retry_after_ms: Option<u64>,
    /// When the check of the table's evidence ends, in ms after the reply
    /// (`evidence.revalidateAt`); `None` from a host that does not say.
    pub evidence_recheck_after_ms: Option<u64>,
}

impl ItemReport {
    /// A table of the manifest's predecessor (`loadedVersion !== version`).
    pub fn is_fallback(&self) -> bool {
        self.manifest
            .as_ref()
            .is_some_and(|manifest| manifest.version != self.version)
    }
}

/// What the host said about a load that served nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FailureReport {
    /// The manifest the load asked; `None` from a host that does not say.
    pub manifest: Option<ManifestNews>,
    /// The server's `Retry-After`, if the failure carried one.
    pub retry_after_ms: Option<u64>,
}

/// What a request for a language does once the manifest is known (the part
/// of `load` after `await this.loadVersion()`, ui/shared.js:336-350).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemAsk {
    /// The table of that language and patch is fresh (ui/shared.js:339-343).
    Fresh,
    /// That key failed and its block is on (ui/shared.js:344-347).
    Blocked,
    /// The load with this generation, of that language and patch, runs
    /// (`_itemLoads.get(key)`): the request joins it.
    Join(u64),
    /// A new load starts, with this generation.
    Begin(u64),
    /// Another language was asked for while the manifest was asked
    /// (`if (locale !== this.requestedLocale()) return;`): nothing happens.
    Overtaken,
}

/// The key of a load (`version + ":" + locale`): the patch the manifest
/// named when the load was asked, and the language.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key<L> {
    version: Option<String>,
    locale: L,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Table<L> {
    /// The patch the table is of, as its load reported it.
    version: Option<String>,
    /// `None` for a table set by hand: no request takes it for fresh.
    locale: Option<L>,
    evidence_complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Failed<L> {
    key: Key<L>,
    until_ms: u64,
}

/// A load on its way (an entry of `_itemLoads`): its generation, its key, and
/// whether it may take the manifest's predecessor (`!this.itemVersion` when
/// the task started, ui/shared.js:354-355).
#[derive(Clone, Debug, PartialEq, Eq)]
struct InFlight<L> {
    generation: u64,
    key: Key<L>,
    cold: bool,
    /// The predecessor a cold load may take, as the manifest named it when
    /// the load began.
    fallback: Option<String>,
}

/// What an item reply did to the table in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// Its table is the one in use now.
    Table,
    /// A table of the manifest's predecessor from a load that was not allowed
    /// to fall back (an older host that ignores `allowFallback`): only a cold
    /// start falls back (`!this.itemVersion`, ui/shared.js:354-355), so it
    /// counts as a failure of the newest patch, the table in use stays and
    /// turns `Stale`, and the newest key is blocked.
    Refused,
    /// The load no longer counts; nothing changed.
    Overtaken,
}

impl Installed {
    /// Whether the caller installs the reply's table.
    pub fn is_table(self) -> bool {
        self == Self::Table
    }
}

/// The item loads of one window, after `LolData.load`: the table in use, its
/// status and times, the language asked for last (`requestedLocale()`), the
/// key asked for last (`_itemDesiredKey`), the block after a failure and the
/// loads on their way by key (`_itemLoads`). `L` is the caller's language
/// value (the host's own default included). Every load takes a generation
/// when it starts; it counts when it ends while its key is the one asked for
/// last, its language the requested one and its patch the newest known
/// (ui/shared.js:371), whichever loads started since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemLoads<L> {
    generation: u64,
    requested: Option<L>,
    desired: Option<Key<L>>,
    in_flight: Vec<InFlight<L>>,
    table: Option<Table<L>>,
    status: CatalogStatus,
    next_check_ms: u64,
    failed: Option<Failed<L>>,
}

impl<L> Default for ItemLoads<L> {
    fn default() -> Self {
        Self {
            generation: 0,
            requested: None,
            desired: None,
            in_flight: Vec::new(),
            table: None,
            status: CatalogStatus::Unavailable,
            next_check_ms: 0,
            failed: None,
        }
    }
}

impl<L: Clone + PartialEq> ItemLoads<L> {
    /// `LolData.itemStatus.state` of the table in use.
    pub fn status(&self) -> CatalogStatus {
        if self.table.is_some() {
            self.status
        } else {
            CatalogStatus::Unavailable
        }
    }

    /// The patch of the table in use, as its load reported it.
    pub fn table_version(&self) -> Option<&str> {
        self.table.as_ref()?.version.as_deref()
    }

    /// The language of the table in use (`localeFile`).
    pub fn table_locale(&self) -> Option<&L> {
        self.table.as_ref()?.locale.as_ref()
    }

    /// The language asked for last (`requestedLocale()`).
    pub fn requested(&self) -> Option<&L> {
        self.requested.as_ref()
    }

    /// How many loads are on their way (`_itemLoads.size`).
    pub fn loads_in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// Whether a load is on its way.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_running(&self) -> bool {
        !self.in_flight.is_empty()
    }

    /// Whether the load `generation` is still on its way.
    pub fn is_current(&self, generation: u64) -> bool {
        self.in_flight
            .iter()
            .any(|load| load.generation == generation)
    }

    /// The patch the load `generation` asks for and whether it may take the
    /// manifest's predecessor, while it is on its way.
    pub fn load_of(&self, generation: u64) -> Option<(Option<&str>, bool)> {
        self.in_flight
            .iter()
            .find(|load| load.generation == generation)
            .map(|load| (load.key.version.as_deref(), load.cold))
    }

    /// The patch the cold load `generation` falls back to, fixed when it
    /// began (`candidates = previous ? [version, previous] : [version]`,
    /// ui/shared.js:355-356); `None` for a warm load or when the manifest
    /// named no predecessor.
    pub fn fallback_of(&self, generation: u64) -> Option<&str> {
        self.in_flight
            .iter()
            .find(|load| load.generation == generation)?
            .fallback
            .as_deref()
    }

    /// A `load()` for `locale` starts (`const locale =
    /// this.requestedLocale()`): it is the language asked for now, before the
    /// manifest is asked.
    pub fn note_requested(&mut self, locale: L) {
        self.requested = Some(locale);
    }

    /// `LolData.load()` for `locale` at `now_ms` with the manifest known:
    /// [`note_requested`](Self::note_requested), then
    /// [`resolve`](Self::resolve).
    pub fn request(&mut self, locale: L, manifest: &Manifest, now_ms: u64) -> ItemAsk {
        self.note_requested(locale.clone());
        self.resolve(locale, manifest, now_ms)
    }

    /// The part of `load()` for `locale` after `loadVersion()` named
    /// `manifest` (ui/shared.js:336-350): a request whose language is no
    /// longer the requested one does nothing; else its key is the one asked
    /// for, and it is answered by a fresh table of that key, by the block
    /// after its failure, by the load of that key on its way, or by a new load
    /// of it, which may take the predecessor only without a table in use.
    pub fn resolve(&mut self, locale: L, manifest: &Manifest, now_ms: u64) -> ItemAsk {
        if self.requested.as_ref() != Some(&locale) {
            return ItemAsk::Overtaken;
        }
        let key = Key {
            version: manifest.version().map(str::to_owned),
            locale,
        };
        self.desired = Some(key.clone());
        if now_ms < self.next_check_ms {
            if let Some(table) = self.table.as_ref().filter(|table| {
                table.locale.as_ref() == Some(&key.locale) && table.version == key.version
            }) {
                self.status = status_of(manifest.is_stale(), table.evidence_complete);
                return ItemAsk::Fresh;
            }
        }
        if self
            .failed
            .as_ref()
            .is_some_and(|failed| failed.key == key && now_ms < failed.until_ms)
        {
            return ItemAsk::Blocked;
        }
        if let Some(load) = self.in_flight.iter().find(|load| load.key == key) {
            return ItemAsk::Join(load.generation);
        }
        self.generation += 1;
        let cold = self.table.is_none();
        let fallback = manifest
            .previous()
            .filter(|previous| cold && Some(*previous) != key.version.as_deref())
            .map(str::to_owned);
        self.in_flight.push(InFlight {
            generation: self.generation,
            key,
            cold,
            fallback,
        });
        ItemAsk::Begin(self.generation)
    }

    /// `loadVersion()` threw for the `load()` of `locale` at `now_ms`: no
    /// manifest is known (ui/shared.js:388-394). Unless another language was
    /// asked for meanwhile, the key of the patch known (none) is blocked for
    /// the backoff or the server's longer wait, and the table in use turns
    /// `Stale`, or the catalog is `Unavailable`. `false` when nothing changed.
    pub fn manifest_failed(
        &mut self,
        locale: L,
        retry_after_ms: Option<u64>,
        manifest: &Manifest,
        now_ms: u64,
    ) -> bool {
        if self.requested.as_ref() != Some(&locale) {
            return false;
        }
        self.block(locale, retry_after_ms, manifest, now_ms);
        true
    }

    /// Whether the live tick of ui/overlay.js:753-761 asks at `now_ms`: the
    /// table needs evidence, no load is on its way and the time is up (the
    /// manifest's recheck while its patch is unknown or stale, the next check
    /// of a table that is not stale, the block of the language asked for
    /// last). The tick then runs `LolData.load()` for the requested language.
    pub fn tick_due(&self, manifest: &Manifest, now_ms: u64) -> bool {
        self.in_flight.is_empty() && self.tick_due_ms(manifest).is_some_and(|due| now_ms >= due)
    }

    /// When a live tick asks again (`Math.max(nextAttempt, ...)` of
    /// ui/overlay.js:754-759 without its once-a-minute throttle); `None` while
    /// the table needs no evidence.
    pub fn tick_due_ms(&self, manifest: &Manifest) -> Option<u64> {
        let status = self.status();
        if !status.needs_evidence() {
            return None;
        }
        let manifest_due = if manifest.version().is_none() || manifest.is_stale() {
            manifest.recheck_at_ms.unwrap_or(0)
        } else {
            0
        };
        let next_check = if status == CatalogStatus::Stale {
            0
        } else {
            self.next_check_ms
        };
        let failed = self
            .failed
            .as_ref()
            .filter(|failed| {
                failed.key.version.as_deref() == manifest.version()
                    && self.requested.as_ref() == Some(&failed.key.locale)
            })
            .map_or(0, |failed| failed.until_ms);
        Some(manifest_due.max(next_check).max(failed))
    }

    /// The load `generation` answered with a table at `now_ms` with `report`
    /// (ui/shared.js:371-382), `manifest` being what is known now. It counts
    /// while its key is the one asked for last, its language the requested
    /// one and its patch the newest known; else [`Installed::Overtaken`], and
    /// nothing changes but that it is no longer on its way. A table of another
    /// patch than its key's is the predecessor's: `stale`, its key blocked;
    /// from a load that was not allowed to fall back it is
    /// [`Installed::Refused`], a failure of the newest patch.
    pub fn installed(
        &mut self,
        generation: u64,
        report: &ItemReport,
        manifest: &Manifest,
        now_ms: u64,
    ) -> Installed {
        let Some(load) = self.finish(generation) else {
            return Installed::Overtaken;
        };
        let counts = self.desired.as_ref() == Some(&load.key)
            && self.requested.as_ref() == Some(&load.key.locale)
            && load.key.version.as_deref() == manifest.version();
        if !counts {
            return Installed::Overtaken;
        }
        let fallback = match (&load.key.version, &report.version) {
            (Some(asked), Some(loaded)) => asked != loaded,
            _ => report.is_fallback(),
        };
        if fallback && !load.cold {
            // The catch of a warm load (ui/shared.js:388-394).
            self.failed = Some(Failed {
                key: load.key,
                until_ms: failed_until_ms(now_ms, report.retry_after_ms),
            });
            self.status = CatalogStatus::Stale;
            return Installed::Refused;
        }
        self.status = status_of(fallback || manifest.is_stale(), report.evidence_complete);
        self.next_check_ms = evidence_next_check_ms(
            report.evidence_complete,
            report.evidence_recheck_after_ms,
            now_ms,
        );
        self.failed = fallback.then(|| Failed {
            key: load.key.clone(),
            until_ms: failed_until_ms(now_ms, report.retry_after_ms),
        });
        self.table = Some(Table {
            version: report.version.clone().or(load.key.version),
            locale: Some(load.key.locale),
            evidence_complete: report.evidence_complete,
        });
        Installed::Table
    }

    /// The load `generation` failed at `now_ms` (the catch of ui/shared.js:
    /// 387-394): unless another language was asked for meanwhile, or the
    /// manifest moved past its patch, the key of the newest patch is blocked
    /// for the backoff (or the server's longer wait), and the table in use
    /// stays and turns `Stale`, or the catalog is `Unavailable` without one.
    /// `false` when the load no longer counts.
    pub fn failed(
        &mut self,
        generation: u64,
        report: &FailureReport,
        manifest: &Manifest,
        now_ms: u64,
    ) -> bool {
        let Some(load) = self.finish(generation) else {
            return false;
        };
        let counts = self.requested.as_ref() == Some(&load.key.locale)
            && (load.key.version.is_none() || load.key.version.as_deref() == manifest.version());
        if !counts {
            return false;
        }
        self.block(load.key.locale, report.retry_after_ms, manifest, now_ms);
        true
    }

    /// What a change of the known manifest does to the table in use
    /// (ui/shared.js:231, 239): a table of another patch than the newest, or
    /// any table while the manifest recheck failed, is `Stale` until its next
    /// load.
    pub fn heard(&mut self, manifest: &Manifest) {
        let Some(table) = &self.table else {
            return;
        };
        let other_patch = manifest.version().is_some()
            && table.version.is_some()
            && table.version.as_deref() != manifest.version();
        if manifest.is_stale() || other_patch {
            self.status = CatalogStatus::Stale;
        }
    }

    /// A table set by hand (tests and previews): the loads on their way are
    /// outdated, the next request loads even for the language asked for
    /// before, and no load time is known, so a partial table is asked for by
    /// the first tick.
    pub fn set_by_hand(&mut self, version: Option<String>, evidence_complete: bool) {
        *self = Self {
            generation: self.generation + 1,
            table: Some(Table {
                version,
                locale: None,
                evidence_complete,
            }),
            status: status_of(false, evidence_complete),
            ..Self::default()
        };
    }

    /// `_itemFailedKey = this.version + ":" + locale` with its end.
    fn block(&mut self, locale: L, retry_after_ms: Option<u64>, manifest: &Manifest, now_ms: u64) {
        self.failed = Some(Failed {
            key: Key {
                version: manifest.version().map(str::to_owned),
                locale,
            },
            until_ms: failed_until_ms(now_ms, retry_after_ms),
        });
        self.status = if self.table.is_some() {
            CatalogStatus::Stale
        } else {
            CatalogStatus::Unavailable
        };
    }

    /// A request withdrawn before dispatch has no failure backoff.
    pub fn cancel_unstarted(&mut self, generation: u64) {
        self.finish(generation);
    }

    /// Ends the load `generation` (`_itemLoads.delete(key)`) and hands it
    /// back, `None` when it is not on its way.
    fn finish(&mut self, generation: u64) -> Option<InFlight<L>> {
        let index = self
            .in_flight
            .iter()
            .position(|load| load.generation == generation)?;
        Some(self.in_flight.remove(index))
    }
}
