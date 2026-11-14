//! The meta load chain of the data layer (`LolData.loadMeta` of ui/shared.js)
//! as a pure state machine: what a request for a key does (met, joined,
//! refused, started), how every load ends for the surface that waits for it,
//! and how long a failure blocks the key it happened for. The caller owns the
//! clock and the I/O.
//!
//! Everything is decided per key, `${version}:${locale}` as in `loadMeta`
//! ([`MetaKey`]), not per load number. The key of the newest request is the
//! desired key; when a load completes, it counts only if its own key is still
//! the desired one (`_metaDesiredKey` guard) and its patch is still the newest
//! one known (`this.version === version`). A load that fails the guards
//! resolves as success without content and leaves no lock; one that passes
//! them delivers its own result, whatever order the loads started in
//! (language A, B and back to A leaves the first A load as good as the last).
//! The failure lock is one slot: the key, error and deadline of the last
//! failure that passed the guards (`_metaFailedKey`, `_metaFailedUntil`); it
//! holds while other keys load, only a failure of another key that passes the
//! guards replaces it and only a success clears it. It lasts the backoff or
//! the server's longer `Retry-After` (ui/shared.js:605, 614).
//!
//! The host resolves the manifest, so the patch of a load is known when its
//! answer arrives: a request is keyed with the patch the caller knows, and the
//! answer corrects the key of its load (and the desired key, when the newest
//! request began or joined that load). While the caller's manifest is due for a
//! recheck the patch may have moved: a request is then neither met by the
//! catalog nor refused by the lock, it goes to the host (`due`). `loadMeta`
//! resolves `loadVersion()` before it builds its key (ui/shared.js:484-486), so
//! such a request does not join a load asked before the manifest was due
//! either: it begins its own, whose answer names the patch. Until that answer
//! the desired key stays the one before (`_metaDesiredKey` is set only after
//! `loadVersion()` resolved, ui/shared.js:484-487): a load asked before keeps
//! the outcome it has in the JS, its success installs and its failure fails
//! the attempt that joined it. Only the language of the newest request counts
//! at once (`requestedLocale()`). Requests made while the manifest is due join
//! each other's load, as they share one `loadVersion()`.
//!
//! A load may answer with the catalog of the manifest's predecessor
//! ([`MetaResult::Fallback`]). On a cold start (no catalog held) that catalog
//! is installed under its own patch and the newest key is locked with the
//! failure of the newest patch (ui/shared.js:500-501, 599-605): inside the lock
//! the catalog of its language meets the request, after it the newest patch is
//! asked again. With a catalog held only the newest patch is tried, so the
//! predecessor's catalog stands for that patch's failure and the catalog held
//! stays.
//!
//! Load numbers only tell the loads apart for the surface that joined one, and
//! keep an older load from replacing content a newer one installed. The
//! catalog a load installed stays the one in use while later loads run or
//! fail, like `LolData.champs`.

use std::collections::BTreeMap;

use crate::champs_model::MetaStart;

/// How long a failed load blocks new requests for its key
/// (`REVALIDATE_BACKOFF_MS`).
pub const FAILURE_LOCK_MS: u64 = 60_000;

/// The key of a request and of a load: the manifest patch and the language
/// (`${version}:${loc}`). The patch is `None` while the caller knows none (an
/// older host that reports no manifest keys by language alone).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MetaKey {
    pub version: Option<String>,
    pub locale: String,
}

impl MetaKey {
    pub fn new(version: Option<&str>, locale: &str) -> Self {
        Self {
            version: version.map(str::to_owned),
            locale: locale.to_owned(),
        }
    }
}

/// A key of a language without a known patch.
impl From<&str> for MetaKey {
    fn from(locale: &str) -> Self {
        Self::new(None, locale)
    }
}

impl From<&MetaKey> for MetaKey {
    fn from(key: &MetaKey) -> Self {
        key.clone()
    }
}

/// What a request for a key gets (the start of `loadMeta`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaAsk {
    /// The catalog of that key is loaded.
    Loaded,
    /// A load for that key runs: the request joins it.
    Join(u64),
    /// That key failed and its lock is on: the request fails at once.
    Refused(String),
    /// Nothing serves the request: it starts a new load.
    Begin,
}

impl MetaAsk {
    /// The meta half of a surface's attempt, when the ask needs no new load.
    pub fn start(&self) -> Option<MetaStart> {
        match self {
            Self::Loaded => Some(MetaStart::Loaded),
            Self::Join(chain) => Some(MetaStart::Chain(*chain)),
            Self::Refused(error) => Some(MetaStart::Failed(error.clone())),
            Self::Begin => None,
        }
    }
}

/// A request as the caller acts on it: the surface's meta half and the number
/// of the load the request began, if any, so the caller starts that load's
/// fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaOpen {
    pub start: MetaStart,
    pub began: Option<u64>,
}

/// What a completed load does to the catalog the caller holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// Its content is the catalog now.
    Install,
    /// The newest load for the desired key failed and no catalog of that key
    /// is held: the caller shows the failure (or keeps a catalog of another
    /// key it holds, marked stale).
    Fail,
    /// Nothing changes: the load was overtaken, or an older load of the same
    /// key, or its failure leaves the held catalog alone.
    Keep,
}

/// How a load ended, as the host answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaResult {
    /// The catalog of the patch the load was asked for.
    Loaded,
    /// The catalog of the manifest's predecessor `version`: the newest patch
    /// failed with `error`, and the server asked to wait `retry_after_ms`.
    Fallback {
        version: String,
        error: String,
        retry_after_ms: Option<u64>,
    },
    /// No catalog.
    Failed {
        error: String,
        retry_after_ms: Option<u64>,
    },
}

impl From<Result<(), String>> for MetaResult {
    fn from(result: Result<(), String>) -> Self {
        match result {
            Ok(()) => Self::Loaded,
            Err(error) => Self::Failed {
                error,
                retry_after_ms: None,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Load {
    key: MetaKey,
    /// Asked while the manifest was due: its answer names the patch anew.
    due: bool,
    /// How the load ended for the surface that joined it; `None` while it runs.
    outcome: Option<Result<(), String>>,
    /// The load passed the guards when it ended.
    counted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Failure {
    key: MetaKey,
    error: String,
    until_ms: u64,
}

/// The state of the meta loads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaChain {
    /// The number of the newest load (`0` before the first one).
    latest: u64,
    /// The key of the newest request whose patch is known (`_metaDesiredKey`):
    /// a request made while the manifest is due sets it only when its load
    /// answers.
    desired: Option<MetaKey>,
    /// The language of the newest request (`requestedLocale()`).
    requested: Option<String>,
    /// The load the newest request began or joined: its answer names the
    /// patch of the desired key.
    desired_load: Option<u64>,
    /// The load a request for the same key joins: the newest one begun, until
    /// it completes (`_metaLoading`).
    running: Option<(MetaKey, u64)>,
    /// The key and load number of the catalog the caller holds; the key names
    /// the patch the catalog is of.
    installed: Option<(MetaKey, u64)>,
    failure: Option<Failure>,
    /// Every load begun, so a late completion finds its key and a surface its
    /// outcome. Loads are rare (a language switch, a retry after the lock),
    /// so nothing is pruned.
    loads: BTreeMap<u64, Load>,
}

impl MetaChain {
    /// A request for `key` at `now_ms` (`loadMeta()`) while the manifest is
    /// not due; see [`request_due`](Self::request_due).
    pub fn request(&mut self, key: impl Into<MetaKey>, now_ms: u64) -> MetaOpen {
        self.request_due(key, false, now_ms)
    }

    /// A request for `key` at `now_ms`: the key becomes the desired one,
    /// whatever the answer is, and a request nothing serves begins a new
    /// load, synchronously, so the caller starts its fetch and the surface is
    /// bound to it. While the caller's manifest is `due`, neither the catalog
    /// nor the lock answers the request, and only a load asked while it was
    /// due is joined. The catalog held stays until a load installs another.
    pub fn request_due(&mut self, key: impl Into<MetaKey>, due: bool, now_ms: u64) -> MetaOpen {
        let key = key.into();
        self.requested = Some(key.locale.clone());
        if !due {
            self.desired = Some(key.clone());
        }
        match self.ask_due(&key, due, now_ms) {
            MetaAsk::Join(chain) => {
                self.desired_load = Some(chain);
                MetaOpen {
                    start: MetaStart::Chain(chain),
                    began: None,
                }
            }
            MetaAsk::Begin => {
                let chain = self.begin(key, due);
                self.desired_load = Some(chain);
                MetaOpen {
                    start: MetaStart::Chain(chain),
                    began: Some(chain),
                }
            }
            ask => {
                self.desired_load = None;
                MetaOpen {
                    start: ask.start().expect("met or refused"),
                    began: None,
                }
            }
        }
    }

    /// What a request for `key` at `now_ms` would get while the manifest is
    /// not due, without changing anything.
    pub fn ask(&self, key: impl Into<MetaKey>, now_ms: u64) -> MetaAsk {
        self.ask_due(key, false, now_ms)
    }

    /// What a request for `key` at `now_ms` would get, without changing
    /// anything. A due manifest leaves only the join of a running load that
    /// was asked while it was due as well.
    pub fn ask_due(&self, key: impl Into<MetaKey>, due: bool, now_ms: u64) -> MetaAsk {
        let key = key.into();
        if !due
            && self
                .installed
                .as_ref()
                .is_some_and(|(held, _)| *held == key)
        {
            return MetaAsk::Loaded;
        }
        if let Some((running, chain)) = &self.running {
            let resolved_alike = !due || self.loads.get(chain).is_some_and(|load| load.due);
            if *running == key && resolved_alike {
                return MetaAsk::Join(*chain);
            }
        }
        match &self.failure {
            Some(failure) if !due && failure.key == key && now_ms < failure.until_ms => {
                // A locked key is met by a catalog of its language of another
                // patch (ui/shared.js:493-495): the one a fallback installed,
                // or the one of the patch before.
                let held = self
                    .installed
                    .as_ref()
                    .is_some_and(|(held, _)| held.locale == key.locale);
                if held {
                    MetaAsk::Loaded
                } else {
                    MetaAsk::Refused(failure.error.clone())
                }
            }
            _ => MetaAsk::Begin,
        }
    }

    /// Whether no load ever began.
    pub fn is_pristine(&self) -> bool {
        self.latest == 0
    }

    /// Whether `key` is the key of the newest request (whose patch is
    /// known).
    pub fn is_desired(&self, key: impl Into<MetaKey>) -> bool {
        self.desired.as_ref() == Some(&key.into())
    }

    /// The key of the newest request.
    pub fn desired(&self) -> Option<&MetaKey> {
        self.desired.as_ref()
    }

    /// The key of the catalog the caller holds: its language and the patch it
    /// is of.
    pub fn installed(&self) -> Option<&MetaKey> {
        self.installed.as_ref().map(|(key, _)| key)
    }

    /// The load `chain` is done with `result` at `now_ms`, from a host that
    /// reports no manifest: only the key guard applies; see
    /// [`complete_heard`](Self::complete_heard).
    pub fn complete(&mut self, chain: u64, result: Result<(), String>, now_ms: u64) -> Applied {
        self.complete_with(chain, result.into(), None, now_ms)
    }

    /// The load `chain` is done with `result` at `now_ms`; its answer named
    /// the patch `heard` (if it did), and `version_now` is the newest patch
    /// known once that answer was heard (`LolData.version`). See
    /// [`complete_result`](Self::complete_result).
    pub fn complete_heard(
        &mut self,
        chain: u64,
        result: Result<(), String>,
        heard: Option<&str>,
        version_now: Option<&str>,
        now_ms: u64,
    ) -> Applied {
        self.complete_with(chain, result.into(), Some((heard, version_now)), now_ms)
    }

    /// The load `chain` is done with `result` at `now_ms`; its answer named
    /// the patch `heard` (if it did), and `version_now` is the newest patch
    /// known once that answer was heard (`LolData.version`). The answer
    /// corrects the key of its load, and the desired key when the newest
    /// request began or joined it; an answer that names no patch (a transport
    /// error) is of the patch the load was asked for, or, asked before any
    /// patch was known, of the one learned meanwhile. The load counts only if
    /// its key is still the desired one, its language the one of the newest
    /// request and its patch the newest known: then its result is what
    /// the surface that joined it gets, a failure starts the lock of its key,
    /// a fallback installs or fails as the module documentation says, and a
    /// success clears the lock. A load that fails the guards resolves as
    /// success without any effect. A number that was never issued, or a load
    /// that completed already, changes nothing.
    pub fn complete_result(
        &mut self,
        chain: u64,
        result: MetaResult,
        heard: Option<&str>,
        version_now: Option<&str>,
        now_ms: u64,
    ) -> Applied {
        self.complete_with(chain, result, Some((heard, version_now)), now_ms)
    }

    /// Whether the load `chain` passed the guards when it completed.
    pub fn counted(&self, chain: u64) -> bool {
        self.loads.get(&chain).is_some_and(|load| load.counted)
    }

    fn complete_with(
        &mut self,
        chain: u64,
        result: MetaResult,
        versions: Option<(Option<&str>, Option<&str>)>,
        now_ms: u64,
    ) -> Applied {
        let Some(load) = self.loads.get_mut(&chain) else {
            return Applied::Keep;
        };
        if load.outcome.is_some() {
            return Applied::Keep;
        }
        if let Some((heard, version_now)) = versions {
            let version = heard
                .or(load.key.version.as_deref())
                .or(version_now)
                .map(str::to_owned);
            load.key.version = version;
        }
        let key = load.key.clone();
        if self.desired_load == Some(chain) {
            // The answer names the patch of the newest request.
            self.desired = Some(key.clone());
        }
        let newest_patch =
            versions.is_none_or(|(_, version_now)| version_now == key.version.as_deref());
        let counts = self.desired.as_ref() == Some(&key)
            && self.requested.as_deref() == Some(key.locale.as_str())
            && newest_patch;
        if self
            .running
            .as_ref()
            .is_some_and(|(_, number)| *number == chain)
        {
            self.running = None;
        }
        // Only a cold start installs the predecessor's catalog.
        let result = match result {
            MetaResult::Fallback {
                error,
                retry_after_ms,
                ..
            } if self.installed.is_some() => MetaResult::Failed {
                error,
                retry_after_ms,
            },
            result => result,
        };
        let outcome = match (&result, counts) {
            (MetaResult::Failed { error, .. }, true) => Err(error.clone()),
            _ => Ok(()),
        };
        let load = self.loads.get_mut(&chain).expect("the load exists");
        load.outcome = Some(outcome);
        load.counted = counts;
        if !counts {
            return Applied::Keep;
        }
        match result {
            MetaResult::Loaded => {
                self.failure = None;
                self.install(key, chain)
            }
            MetaResult::Fallback {
                version,
                error,
                retry_after_ms,
            } => {
                self.failure = Some(Failure {
                    key: key.clone(),
                    error,
                    until_ms: lock_end(now_ms, retry_after_ms),
                });
                let held = MetaKey {
                    version: Some(version),
                    locale: key.locale,
                };
                self.install(held, chain)
            }
            MetaResult::Failed {
                error,
                retry_after_ms,
            } => {
                self.failure = Some(Failure {
                    key: key.clone(),
                    error,
                    until_ms: lock_end(now_ms, retry_after_ms),
                });
                let held = self
                    .installed
                    .as_ref()
                    .is_some_and(|(held, _)| *held == key);
                if chain == self.latest && !held {
                    Applied::Fail
                } else {
                    Applied::Keep
                }
            }
        }
    }

    /// The catalog of `key` from the load `chain` is the one held now, unless
    /// a newer load installed one already.
    fn install(&mut self, key: MetaKey, chain: u64) -> Applied {
        let older = self
            .installed
            .as_ref()
            .is_some_and(|(_, number)| *number > chain);
        if older {
            return Applied::Keep;
        }
        self.installed = Some((key, chain));
        Applied::Install
    }

    /// What the load `chain` did for the surface that joined it: `None` until
    /// the load really completed, whatever other loads did meanwhile.
    pub fn outcome(&self, chain: u64) -> Option<Result<(), String>> {
        self.loads.get(&chain)?.outcome.clone()
    }

    fn begin(&mut self, key: MetaKey, due: bool) -> u64 {
        self.latest += 1;
        self.loads.insert(
            self.latest,
            Load {
                key: key.clone(),
                due,
                outcome: None,
                counted: false,
            },
        );
        self.running = Some((key, self.latest));
        self.latest
    }
}

/// When a failure at `now_ms` stops locking its key: the backoff, or the
/// server's longer wait (`Math.max(Date.now() + REVALIDATE_BACKOFF_MS,
/// error.retryAt)`).
fn lock_end(now_ms: u64, retry_after_ms: Option<u64>) -> u64 {
    now_ms.saturating_add(FAILURE_LOCK_MS.max(retry_after_ms.unwrap_or(0)))
}
