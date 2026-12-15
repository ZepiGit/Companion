//! The meta load chain of the data layer (`LolData.loadMeta` of ui/shared.js)
//! as a pure state machine: what a request for a key does (met, joined,
//! refused, started), how every load ends for the surface that waits for it,
//! and how long a failure blocks the key it happened for. The caller owns the
//! clock and the I/O.
//!
//! `loadMeta` reads the requested language, awaits `loadVersion()`, and only
//! then builds its key `${version}:${locale}` ([`MetaKey`]), sets it as the
//! desired key (`_metaDesiredKey`) and decides (ui/shared.js:482-496). The
//! caller runs the same two steps: a request whose manifest is known is
//! decided at once ([`MetaChain::request`]); one that waits for the manifest
//! call is an attempt ([`MetaChain::start_attempt`]) that takes the requested
//! language at once and is decided when the manifest answered
//! ([`MetaChain::resolve_attempt`]), in the order the attempts started.
//!
//! Everything is decided per key, not per load number. When a load completes
//! it counts only if its key is still the desired one, its language the
//! requested one and its patch the newest known (`this.version === version`,
//! ui/shared.js:587, 608, 614). A load that fails the guards resolves as
//! success without content and leaves no lock; one that passes them delivers
//! its own result, whatever order the loads started in (language A, B and back
//! to A leaves the first A load as good as the last). The failure lock is one
//! slot: the key, error and deadline of the last failure that passed the
//! guards (`_metaFailedKey`, `_metaFailedUntil`); it holds while other keys
//! load, only a failure of another key that passes the guards replaces it and
//! only a success clears it. It lasts the backoff or the server's longer
//! `Retry-After` (ui/shared.js:605, 614).
//!
//! A load may answer with the catalog of the manifest's predecessor
//! ([`MetaResult::Fallback`]). A load begun without a catalog held may take it
//! (`previous = !this.metaVersion && ...` when the task starts,
//! ui/shared.js:500-501): the catalog is installed under its own patch and the
//! newest key is locked with the failure of the newest patch (ui/shared.js:
//! 599-605); inside the lock the catalog of its language meets the request,
//! after it the newest patch is asked again. A load begun with a catalog held
//! tries only the newest patch, so a predecessor's catalog stands for that
//! patch's failure.
//!
//! Numbers tell the loads and the waiting attempts apart for the surface that
//! joined one, and keep an older load from replacing content a newer one
//! installed. An attempt that begins a load keeps its number for it. The
//! catalog a load installed stays the one in use while later loads run or
//! fail, like `LolData.champs`.

use std::collections::BTreeMap;

use crate::champs_model::MetaStart;
use crate::item_status::failed_until_ms;

/// How long a failed load blocks new requests for its key
/// (`REVALIDATE_BACKOFF_MS`).
pub const FAILURE_LOCK_MS: u64 = crate::item_status::REVALIDATE_BACKOFF_MS;

/// The key of a request and of a load: the manifest patch and the language
/// (`${version}:${loc}`). The patch is `None` while no manifest is known.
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
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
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

// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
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
    /// Begun without a catalog held: it may take the predecessor.
    cold: bool,
    /// The predecessor a cold load may take, fixed when it began.
    fallback: Option<String>,
    /// How the load ended for the surface that joined it; `None` while it runs.
    outcome: Option<Result<(), String>>,
    /// The load passed the guards when it ended.
    counted: bool,
}

/// A request that waits for the manifest, or what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Attempt {
    Waiting { locale: String },
    Joined(u64),
    Done(Result<(), String>),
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
    /// The number handed out last, to a load or an attempt.
    numbers: u64,
    /// The number of the newest load (`0` before the first one).
    latest: u64,
    /// The language of the newest request (`requestedLocale()`).
    requested: Option<String>,
    /// The key of the newest decided request (`_metaDesiredKey`).
    desired: Option<MetaKey>,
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
    /// The attempts that waited for the manifest and did not begin a load.
    /// The surface that asked holds the number and reads the outcome whenever
    /// it looks again, so they are kept like the loads; one arises only for a
    /// request made while a manifest call is on its way. A request refused at
    /// once is not among them (see [`Self::refuse_request`]).
    attempts: BTreeMap<u64, Attempt>,
    /// The predecessor the manifest known now names, for the loads that
    /// begin from now on.
    predecessor: Option<String>,
}

impl MetaChain {
    /// A request for `key` at `now_ms` with the manifest known (`loadMeta()`
    /// after `loadVersion()` resolved at once): its language is the requested
    /// one, the key becomes the desired one, whatever the answer is, and a
    /// request nothing serves begins a new load, synchronously, so the caller
    /// starts its fetch and the surface is bound to it. The catalog held stays
    /// until a load installs another.
    pub fn request(&mut self, key: impl Into<MetaKey>, now_ms: u64) -> MetaOpen {
        let key = key.into();
        self.requested = Some(key.locale.clone());
        self.decide(key, None, now_ms)
    }

    /// A `loadMeta()` for `locale` that waits for the manifest call: its
    /// language is the requested one at once, the request waits under the
    /// returned number, which the surface binds to (`MetaStart::Chain`).
    pub fn start_attempt(&mut self, locale: &str) -> u64 {
        self.requested = Some(locale.to_owned());
        self.numbers += 1;
        self.attempts.insert(
            self.numbers,
            Attempt::Waiting {
                locale: locale.to_owned(),
            },
        );
        self.numbers
    }

    /// The manifest named `version` for the waiting `attempt` at `now_ms`
    /// (the rest of `loadMeta`): unless another language was asked for
    /// meanwhile (then the attempt resolves without effect), its key becomes
    /// the desired one and it is met, joined, refused or begins a load, which
    /// keeps the attempt's number. The number of that load, if any.
    pub fn resolve_attempt(
        &mut self,
        attempt: u64,
        version: Option<&str>,
        now_ms: u64,
    ) -> Option<u64> {
        let Some(Attempt::Waiting { locale }) = self.attempts.get(&attempt).cloned() else {
            return None;
        };
        if self.requested.as_deref() != Some(locale.as_str()) {
            self.attempts.insert(attempt, Attempt::Done(Ok(())));
            return None;
        }
        let open = self.decide(MetaKey::new(version, &locale), Some(attempt), now_ms);
        let state = match open.start {
            MetaStart::Loaded => Attempt::Done(Ok(())),
            MetaStart::Failed(error) => Attempt::Done(Err(error)),
            MetaStart::Chain(chain) if open.began == Some(chain) => {
                self.attempts.remove(&attempt);
                return Some(chain);
            }
            MetaStart::Chain(chain) => Attempt::Joined(chain),
        };
        self.attempts.insert(attempt, state);
        None
    }

    /// A `loadMeta()` for `locale` that `loadVersion()` rejects at once with
    /// `error` (no manifest known and the last call failed, `_versionError`):
    /// its language is the requested one. The caller hands the error straight
    /// to the surface, so no number is handed out and nothing is kept, however
    /// long the manifest stays down. The one exception is the first request of
    /// the chain: surfaces that asked before any request bind to the number
    /// the first one takes (see [`Self::is_pristine`]), so it takes that
    /// number and settles it with the error.
    pub fn refuse_request(&mut self, locale: &str, error: String) {
        if self.is_pristine() {
            let attempt = self.start_attempt(locale);
            self.fail_attempt(attempt, error);
        } else {
            self.requested = Some(locale.to_owned());
        }
    }

    /// `loadVersion()` threw for the waiting `attempt`: `loadMeta` rejects
    /// with that error and changes nothing else.
    pub fn fail_attempt(&mut self, attempt: u64, error: String) {
        if let Some(state @ Attempt::Waiting { .. }) = self.attempts.get_mut(&attempt) {
            *state = Attempt::Done(Err(error));
        }
    }

    /// What a request for `key` at `now_ms` would get, without changing
    /// anything.
    pub fn ask(&self, key: impl Into<MetaKey>, now_ms: u64) -> MetaAsk {
        let key = key.into();
        if self
            .installed
            .as_ref()
            .is_some_and(|(held, _)| *held == key)
        {
            return MetaAsk::Loaded;
        }
        if let Some((running, chain)) = &self.running {
            if *running == key {
                return MetaAsk::Join(*chain);
            }
        }
        match &self.failure {
            Some(failure) if failure.key == key && now_ms < failure.until_ms => {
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

    /// Whether no load and no attempt ever began.
    pub fn is_pristine(&self) -> bool {
        self.numbers == 0
    }

    /// Whether `key` is the key of the newest decided request.
    pub fn is_desired(&self, key: impl Into<MetaKey>) -> bool {
        self.desired.as_ref() == Some(&key.into())
    }

    /// The key of the catalog the caller holds: its language and the patch it
    /// is of.
    #[cfg(any(test, feature = "test-support"))]
    pub fn installed(&self) -> Option<&MetaKey> {
        self.installed.as_ref().map(|(key, _)| key)
    }

    /// The predecessor the manifest names now (`LolData.versions` as a cold
    /// load reads it when it begins); the caller tells it whenever the
    /// manifest it knows changes.
    pub fn set_predecessor(&mut self, previous: Option<&str>) {
        self.predecessor = previous.map(str::to_owned);
    }

    /// The patch the cold load `chain` falls back to, fixed when it began;
    /// `None` for a warm load or when the manifest named no predecessor.
    pub fn fallback_of(&self, chain: u64) -> Option<&str> {
        self.loads.get(&chain)?.fallback.as_deref()
    }

    /// The patch the load `chain` asks for and whether it may take the
    /// manifest's predecessor (`allowFallback`), while it is known.
    pub fn load_of(&self, chain: u64) -> Option<(Option<&str>, bool)> {
        self.loads
            .get(&chain)
            .map(|load| (load.key.version.as_deref(), load.cold))
    }

    /// The load `chain` is done with `result` at `now_ms`, without the
    /// version guard (the load's own patch counts as the newest); see
    /// [`complete_result`](Self::complete_result).
    #[cfg(any(test, feature = "test-support"))]
    pub fn complete(&mut self, chain: u64, result: Result<(), String>, now_ms: u64) -> Applied {
        let version = self
            .loads
            .get(&chain)
            .and_then(|load| load.key.version.clone());
        self.complete_with(chain, result.into(), version.as_deref(), now_ms)
    }

    /// The load `chain` is done with `result` at `now_ms`, `version_now`
    /// being the newest patch known (`LolData.version`). The load counts only
    /// if its key is still the desired one, its language the one of the
    /// newest request and its patch the newest known: then its result is what
    /// the surface that joined it gets, a failure starts the lock of its key,
    /// a fallback installs or fails as the module documentation says, and a
    /// success clears the lock. A load that fails the guards resolves as
    /// success without any effect. A number that was never issued, or a load
    /// that completed already, changes nothing.
    pub fn complete_result(
        &mut self,
        chain: u64,
        result: MetaResult,
        version_now: Option<&str>,
        now_ms: u64,
    ) -> Applied {
        self.complete_with(chain, result, version_now, now_ms)
    }

    /// Release a reserved load without treating loss of demand as a network error.
    pub fn cancel_unstarted(&mut self, chain: u64) {
        if self
            .running
            .as_ref()
            .is_some_and(|(_, number)| *number == chain)
        {
            self.running = None;
        }
        if let Some(load) = self.loads.get_mut(&chain) {
            load.outcome.get_or_insert(Ok(()));
        } else if let Some(state @ Attempt::Waiting { .. }) = self.attempts.get_mut(&chain) {
            *state = Attempt::Done(Ok(()));
        }
    }

    /// Whether the load `chain` passed the guards when it completed.
    pub fn counted(&self, chain: u64) -> bool {
        self.loads.get(&chain).is_some_and(|load| load.counted)
    }

    /// What the load or attempt `chain` did for the surface that joined it:
    /// `None` until it really completed, whatever other loads did meanwhile.
    pub fn outcome(&self, chain: u64) -> Option<Result<(), String>> {
        if let Some(load) = self.loads.get(&chain) {
            return load.outcome.clone();
        }
        match self.attempts.get(&chain)? {
            Attempt::Waiting { .. } => None,
            Attempt::Joined(load) => self.outcome(*load),
            Attempt::Done(result) => Some(result.clone()),
        }
    }

    /// The decision of a request for `key` once its patch is known: the key
    /// is the desired one, and a new load takes `number` (the attempt's) or
    /// a fresh number.
    fn decide(&mut self, key: MetaKey, number: Option<u64>, now_ms: u64) -> MetaOpen {
        self.desired = Some(key.clone());
        let ask = self.ask(&key, now_ms);
        if ask == MetaAsk::Begin {
            let chain = number.unwrap_or_else(|| {
                self.numbers += 1;
                self.numbers
            });
            self.begin(key, chain);
            return MetaOpen {
                start: MetaStart::Chain(chain),
                began: Some(chain),
            };
        }
        // Only `Begin` starts a load (handled above); the terminal asks
        // carry their start.
        MetaOpen {
            start: ask.start().expect("a terminal ask"),
            began: None,
        }
    }

    fn complete_with(
        &mut self,
        chain: u64,
        result: MetaResult,
        version_now: Option<&str>,
        now_ms: u64,
    ) -> Applied {
        let Some(load) = self.loads.get(&chain) else {
            return Applied::Keep;
        };
        if load.outcome.is_some() {
            return Applied::Keep;
        }
        let key = load.key.clone();
        let cold = load.cold;
        let newest_patch = version_now == key.version.as_deref();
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
        // Only a load begun cold takes the predecessor's catalog.
        let result = match result {
            MetaResult::Fallback {
                error,
                retry_after_ms,
                ..
            } if !cold => MetaResult::Failed {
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
                self.failure = Some(failure(&key, error, retry_after_ms, now_ms));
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
                self.failure = Some(failure(&key, error, retry_after_ms, now_ms));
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

    fn begin(&mut self, key: MetaKey, chain: u64) {
        self.latest = chain;
        let cold = self.installed.is_none();
        let fallback = self
            .predecessor
            .clone()
            .filter(|previous| cold && Some(previous.as_str()) != key.version.as_deref());
        self.loads.insert(
            chain,
            Load {
                key: key.clone(),
                cold,
                fallback,
                outcome: None,
                counted: false,
            },
        );
        self.running = Some((key, chain));
    }
}

/// The lock a failure at `now_ms` puts on its key: it ends after the
/// backoff, or the server's longer wait (`Math.max(Date.now() +
/// REVALIDATE_BACKOFF_MS, error.retryAt)`).
fn failure(key: &MetaKey, error: String, retry_after_ms: Option<u64>, now_ms: u64) -> Failure {
    Failure {
        key: key.clone(),
        error,
        until_ms: failed_until_ms(now_ms, retry_after_ms),
    }
}
