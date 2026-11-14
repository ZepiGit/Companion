//! The item half of `LolData` (`load`, `loadVersion` in ui/shared.js:216-396)
//! and the live-tick retry of the overlay (ui/overlay.js:753-761) as pure
//! rules: what a request for a language does (the table is fresh, the
//! language is blocked after a failure, a load runs already, or a new load
//! starts), which status the table in use has (`itemStatus.state`), when it is
//! checked again (`_itemNextCheck`), how long a failure blocks its key
//! (`_itemFailedKey`, `_itemFailedUntil`), and when a tick asks the host again.
//!
//! The host resolves the manifest, so the patch of a load is known when its
//! reply arrives, not when it starts as in `loadVersion`. What the replies tell
//! about the manifest is kept in [`Manifest`]: the patch of the newest call
//! that answered, whether its recheck failed, and when the host checks it
//! again. While that time is due, no request is answered from what is known
//! (fresh table, failure lock): the host may name a new patch, and only a load
//! asks it, the way every `load` runs `loadVersion` first.
//!
//! The caller owns the clock (milliseconds), the host and the table; a host
//! that reports nothing about the manifest (an older one) leaves the keys
//! without a patch, and the evidence of the table alone decides its status.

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

/// What one reply of the host said about the manifest its call used (what
/// `loadVersion` resolved for that call).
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
}

/// `LolData.version`, `versionStatus` and `_versionNextCheck` as the replies
/// told them. Every call to the host takes an order number when it starts;
/// only the reply of a call that started after the one heard last changes
/// what is known, so a slow old reply never names an older patch over a newer
/// one (the host's manifest only moves forward between the calls).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    version: Option<String>,
    stale: bool,
    /// `None` until a reply names a recheck time: then nothing is ever due
    /// (an older host that reports no manifest).
    recheck_at_ms: Option<u64>,
    heard_from: u64,
    calls: u64,
}

impl Manifest {
    /// The newest patch known (`LolData.version`).
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// Whether the last recheck failed (`versionStatus.state === "stale"`).
    pub fn is_stale(&self) -> bool {
        self.stale
    }

    /// When the host checks the manifest again, if a reply said so.
    pub fn recheck_at_ms(&self) -> Option<u64> {
        self.recheck_at_ms
    }

    /// Whether a call made at `now_ms` makes the host check the manifest
    /// again (`Date.now() >= _versionNextCheck`): the patch may move with it,
    /// so nothing known may answer such a request in place of the host.
    pub fn is_due(&self, now_ms: u64) -> bool {
        self.recheck_at_ms.is_some_and(|at| now_ms >= at)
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

/// What a request for a language does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemAsk {
    /// The table of that language is fresh (ui/shared.js:339-343).
    Fresh,
    /// That language failed and its block is on (ui/shared.js:344-347).
    Blocked,
    /// The load with this generation, of that language and patch, runs
    /// (`_itemLoads`): the request joins it.
    Join(u64),
    /// A new load starts, with this generation.
    Begin(u64),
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
    version: Option<String>,
    locale: L,
    until_ms: u64,
}

/// The load on its way and its key (`version + ":" + locale`): its language,
/// the patch known when it was asked, and whether the manifest was due then,
/// so its reply resolves the patch anew and the patch it was asked with is a
/// guess.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Running<L> {
    locale: L,
    version: Option<String>,
    due: bool,
}

/// What an item reply did to the table in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// Its table is the one in use now.
    Table,
    /// A table of the manifest's predecessor while a table is in use: only a
    /// cold start falls back (`!this.itemVersion`, ui/shared.js:354-355), so
    /// it counts as a failure of the newest patch, the table in use stays and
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

/// The item loads of one window: the table in use, its status and times, the
/// language asked for last and the load on its way. `L` is the caller's
/// language value (the host's own default included). Every load takes a
/// generation when it starts and counts only while it is the newest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemLoads<L> {
    generation: u64,
    desired: Option<L>,
    running: Option<Running<L>>,
    table: Option<Table<L>>,
    status: CatalogStatus,
    next_check_ms: u64,
    failed: Option<Failed<L>>,
}

impl<L> Default for ItemLoads<L> {
    fn default() -> Self {
        Self {
            generation: 0,
            desired: None,
            running: None,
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

    /// Whether a table is in use (`LolData.itemVersion` is set).
    pub fn has_table(&self) -> bool {
        self.table.is_some()
    }

    /// The patch of the table in use, as its load reported it.
    pub fn table_version(&self) -> Option<&str> {
        self.table.as_ref()?.version.as_deref()
    }

    /// The language of the table in use (`localeFile`).
    pub fn table_locale(&self) -> Option<&L> {
        self.table.as_ref()?.locale.as_ref()
    }

    /// The language asked for last.
    pub fn desired(&self) -> Option<&L> {
        self.desired.as_ref()
    }

    /// Whether a load is on its way.
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Whether `generation` is the newest load and still on its way.
    pub fn is_current(&self, generation: u64) -> bool {
        self.running.is_some() && generation == self.generation
    }

    /// `LolData.load()` for `locale` at `now_ms` (ui/shared.js:336-350): the
    /// language becomes the one asked for, a load of another language on its
    /// way no longer counts, and the request is answered by a fresh table of
    /// that language, by the block after its failure, by the load of it on its
    /// way, or by a new load. While the manifest is due the host is asked
    /// whatever is known: it may name a new patch, the way `load` resolves
    /// `loadVersion()` before it builds its key (ui/shared.js:333-336). A
    /// running load is joined only under the key the request is made with
    /// (`_itemLoads.get(version + ":" + locale)`): the same language and
    /// patch, and, while the manifest is due, only a load asked while it was
    /// due as well; any other running load is overtaken by a new one, so a
    /// request after another answer named a new patch loads that patch.
    pub fn request(&mut self, locale: L, manifest: &Manifest, now_ms: u64) -> ItemAsk {
        self.desired = Some(locale.clone());
        let due = manifest.is_due(now_ms);
        if self.running.as_ref().is_some_and(|running| {
            running.locale != locale
                || running.version.as_deref() != manifest.version()
                || (due && !running.due)
        }) {
            self.outdate();
        }
        let known = !due;
        if known && now_ms < self.next_check_ms {
            if let Some(table) = self.table.as_ref().filter(|table| {
                table.locale.as_ref() == Some(&locale)
                    && table.version.as_deref() == manifest.version()
            }) {
                self.status = if manifest.is_stale() {
                    CatalogStatus::Stale
                } else if table.evidence_complete {
                    CatalogStatus::Ready
                } else {
                    CatalogStatus::Partial
                };
                return ItemAsk::Fresh;
            }
        }
        if known && self.blocks(&locale, manifest, now_ms) {
            return ItemAsk::Blocked;
        }
        if self.running.is_some() {
            return ItemAsk::Join(self.generation);
        }
        let version = manifest.version().map(str::to_owned);
        ItemAsk::Begin(self.begin(locale, version, due))
    }

    /// The live tick of ui/overlay.js:753-761 at `now_ms`: when the table
    /// needs evidence, no load is on its way and the time is up (the
    /// manifest's recheck while its patch is unknown or stale, the next check
    /// of a table that is not stale, the block of the language asked for
    /// last), the tick runs `LolData.load()` for that language. The generation
    /// of the load it starts, if any.
    pub fn tick(&mut self, manifest: &Manifest, now_ms: u64) -> Option<u64>
    where
        L: Default,
    {
        if self.running.is_some() || now_ms < self.tick_due_ms(manifest)? {
            return None;
        }
        let locale = self.desired.clone().unwrap_or_default();
        match self.request(locale, manifest, now_ms) {
            ItemAsk::Begin(generation) => Some(generation),
            _ => None,
        }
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
            manifest.recheck_at_ms().unwrap_or(0)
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
                failed.version.as_deref() == manifest.version()
                    && self.desired.as_ref() == Some(&failed.locale)
            })
            .map_or(0, |failed| failed.until_ms);
        Some(manifest_due.max(next_check).max(failed))
    }

    /// The load `generation` answered with a table at `now_ms` with `report`
    /// (ui/shared.js:372-382), `manifest` being what is known once its reply
    /// was heard. [`Installed::Overtaken`] when the load no longer counts: a
    /// newer one started, or the manifest moved past the patch it asked for
    /// (`version === this.version` guard); then nothing changes but that it
    /// is no longer on its way. A table of the manifest's predecessor installs
    /// only on a cold start; with a table in use it is
    /// [`Installed::Refused`], a failure of the newest patch.
    pub fn installed(
        &mut self,
        generation: u64,
        report: &ItemReport,
        manifest: &Manifest,
        now_ms: u64,
    ) -> Installed {
        let Some(locale) = self.finish(generation, report.manifest.as_ref(), manifest) else {
            return Installed::Overtaken;
        };
        let fallback = report.is_fallback();
        let newest = || {
            report
                .manifest
                .as_ref()
                .and_then(|news| news.version.clone())
        };
        if fallback && self.table.is_some() {
            // The catch of a warm load (ui/shared.js:388-394).
            self.failed = Some(Failed {
                version: newest(),
                locale,
                until_ms: failed_until_ms(now_ms, report.retry_after_ms),
            });
            self.status = CatalogStatus::Stale;
            return Installed::Refused;
        }
        let stale = fallback || report.manifest.as_ref().is_some_and(|news| news.stale);
        self.status = if stale {
            CatalogStatus::Stale
        } else if report.evidence_complete {
            CatalogStatus::Ready
        } else {
            CatalogStatus::Partial
        };
        self.next_check_ms = evidence_next_check_ms(
            report.evidence_complete,
            report.evidence_recheck_after_ms,
            now_ms,
        );
        self.failed = fallback.then(|| Failed {
            version: newest(),
            locale: locale.clone(),
            until_ms: failed_until_ms(now_ms, report.retry_after_ms),
        });
        self.table = Some(Table {
            version: report.version.clone(),
            locale: Some(locale),
            evidence_complete: report.evidence_complete,
        });
        Installed::Table
    }

    /// The load `generation` failed at `now_ms` (ui/shared.js:388-394): its
    /// key is blocked for the backoff (or the server's longer wait), the table
    /// in use stays and turns `Stale`, or the catalog is `Unavailable`
    /// without one. `false` when the load no longer counts.
    pub fn failed(
        &mut self,
        generation: u64,
        report: &FailureReport,
        manifest: &Manifest,
        now_ms: u64,
    ) -> bool {
        let Some(locale) = self.finish(generation, report.manifest.as_ref(), manifest) else {
            return false;
        };
        self.failed = Some(Failed {
            // `_itemFailedKey = this.version + ":" + locale`.
            version: manifest.version().map(str::to_owned),
            locale,
            until_ms: failed_until_ms(now_ms, report.retry_after_ms),
        });
        self.status = if self.table.is_some() {
            CatalogStatus::Stale
        } else {
            CatalogStatus::Unavailable
        };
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

    /// A table set by hand (tests and previews): the load on its way is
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
            status: if evidence_complete {
                CatalogStatus::Ready
            } else {
                CatalogStatus::Partial
            },
            ..Self::default()
        };
    }

    fn blocks(&self, locale: &L, manifest: &Manifest, now_ms: u64) -> bool {
        self.failed.as_ref().is_some_and(|failed| {
            failed.locale == *locale
                && failed.version.as_deref() == manifest.version()
                && now_ms < failed.until_ms
        })
    }

    fn begin(&mut self, locale: L, version: Option<String>, due: bool) -> u64 {
        self.generation += 1;
        self.running = Some(Running {
            locale,
            version,
            due,
        });
        self.generation
    }

    /// The load on its way is no longer wanted: its answer installs nothing.
    fn outdate(&mut self) {
        self.generation += 1;
        self.running = None;
    }

    /// Ends the load `generation` and hands back its language when it still
    /// counts: it is the newest, and the patch its reply names is the newest
    /// known.
    fn finish(
        &mut self,
        generation: u64,
        news: Option<&ManifestNews>,
        manifest: &Manifest,
    ) -> Option<L> {
        if !self.is_current(generation) {
            return None;
        }
        let locale = self.running.take()?.locale;
        let overtaken = news.is_some_and(|news| news.version.as_deref() != manifest.version());
        (!overtaken).then_some(locale)
    }
}
