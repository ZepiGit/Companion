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
//! guards replaces it and only a success clears it.
//!
//! The host resolves the manifest, so the patch of a load is known when its
//! answer arrives: a request is keyed with the patch the caller knows, and the
//! answer corrects the key of its load (and the desired key, when the newest
//! request began or joined that load). While the caller's manifest is due for a
//! recheck the patch may have moved: a request is then neither met by the
//! catalog nor refused by the lock, it goes to the host (`due`).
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct Load {
    key: MetaKey,
    /// How the load ended for the surface that joined it; `None` while it runs.
    outcome: Option<Result<(), String>>,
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
    /// The key of the newest request (`_metaDesiredKey`).
    desired: Option<MetaKey>,
    /// The load the newest request began or joined: its answer names the
    /// patch of the desired key.
    desired_load: Option<u64>,
    /// The load a request for the same key joins: the newest one begun, until
    /// it completes (`_metaLoading`).
    running: Option<(MetaKey, u64)>,
    /// The key and load number of the catalog the caller holds.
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
    /// nor the lock answers the request. The catalog held stays until a load
    /// installs another.
    pub fn request_due(&mut self, key: impl Into<MetaKey>, due: bool, now_ms: u64) -> MetaOpen {
        let key = key.into();
        self.desired = Some(key.clone());
        match self.ask_due(&key, due, now_ms) {
            MetaAsk::Join(chain) => {
                self.desired_load = Some(chain);
                MetaOpen {
                    start: MetaStart::Chain(chain),
                    began: None,
                }
            }
            MetaAsk::Begin => {
                let chain = self.begin(key);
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
    /// anything. A due manifest leaves only the join of a running load.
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
            if *running == key {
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

    /// Whether `key` is the key of the newest request.
    pub fn is_desired(&self, key: impl Into<MetaKey>) -> bool {
        self.desired.as_ref() == Some(&key.into())
    }

    /// The key of the newest request.
    pub fn desired(&self) -> Option<&MetaKey> {
        self.desired.as_ref()
    }

    /// The key of the catalog the caller holds.
    pub fn installed(&self) -> Option<&MetaKey> {
        self.installed.as_ref().map(|(key, _)| key)
    }

    /// The load `chain` is done with `result` at `now_ms`, from a host that
    /// reports no manifest: only the key guard applies; see
    /// [`complete_heard`](Self::complete_heard).
    pub fn complete(&mut self, chain: u64, result: Result<(), String>, now_ms: u64) -> Applied {
        self.complete_with(chain, result, None, now_ms)
    }

    /// The load `chain` is done with `result` at `now_ms`; its answer named
    /// the patch `heard` (if it did), and `version_now` is the newest patch
    /// known once that answer was heard (`LolData.version`). The answer
    /// corrects the key of its load, and the desired key when the newest
    /// request began or joined it; an answer that names no patch (a transport
    /// error) is of the patch the load was asked for, or, asked before any
    /// patch was known, of the one learned meanwhile. The load counts only if its key is still
    /// the desired one and its patch the newest known: then its result is
    /// what the surface that joined it gets, a failure starts the lock of its
    /// key and a success clears the lock. A load that fails the guards
    /// resolves as success without any effect. A number that was never
    /// issued, or a load that completed already, changes nothing.
    pub fn complete_heard(
        &mut self,
        chain: u64,
        result: Result<(), String>,
        heard: Option<&str>,
        version_now: Option<&str>,
        now_ms: u64,
    ) -> Applied {
        self.complete_with(chain, result, Some((heard, version_now)), now_ms)
    }

    fn complete_with(
        &mut self,
        chain: u64,
        result: Result<(), String>,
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
            if let Some(desired) = self.desired.as_mut() {
                desired.version = key.version.clone();
            }
        }
        let newest_patch =
            versions.is_none_or(|(_, version_now)| version_now == key.version.as_deref());
        let counts = self.desired.as_ref() == Some(&key) && newest_patch;
        let load = self.loads.get_mut(&chain).expect("the load exists");
        load.outcome = Some(if counts { result.clone() } else { Ok(()) });
        if self
            .running
            .as_ref()
            .is_some_and(|(_, number)| *number == chain)
        {
            self.running = None;
        }
        if !counts {
            return Applied::Keep;
        }
        match result {
            Ok(()) => {
                self.failure = None;
                // An older load never replaces what a newer one installed.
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
            Err(error) => {
                self.failure = Some(Failure {
                    key: key.clone(),
                    error,
                    until_ms: now_ms.saturating_add(FAILURE_LOCK_MS),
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

    /// What the load `chain` did for the surface that joined it: `None` until
    /// the load really completed, whatever other loads did meanwhile.
    pub fn outcome(&self, chain: u64) -> Option<Result<(), String>> {
        self.loads.get(&chain)?.outcome.clone()
    }

    fn begin(&mut self, key: MetaKey) -> u64 {
        self.latest += 1;
        self.loads.insert(
            self.latest,
            Load {
                key: key.clone(),
                outcome: None,
            },
        );
        self.running = Some((key, self.latest));
        self.latest
    }
}
