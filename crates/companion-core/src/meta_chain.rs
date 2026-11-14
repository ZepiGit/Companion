//! The meta load chain of the data layer (`LolData.loadMeta` of ui/shared.js)
//! as a pure state machine: what a request for a language does (met, joined,
//! refused, started), how every load ends for the surface that waits for it,
//! and how long a failure blocks the language it happened for. The caller owns
//! the clock and the I/O.
//!
//! Everything is decided per language key, as in `loadMeta`, not per load
//! number. The key of the newest request is the desired key; when a load
//! completes, it counts only if its own key is still the desired one
//! (`_metaDesiredKey` guard). A load that fails the guard resolves as success
//! without content and leaves no lock; one that passes it delivers its own
//! result, whatever order the loads started in (language A, B and back to A
//! leaves the first A load as good as the last). The failure lock is one
//! slot: the key, error and deadline of the last failure that passed the
//! guard (`_metaFailedKey`, `_metaFailedUntil`); it holds while other
//! languages load, only a failure of another language that passes the guard
//! replaces it and only a success clears it.
//!
//! Load numbers only tell the loads apart for the surface that joined one, and
//! keep an older load from replacing content a newer one installed.

use std::collections::BTreeMap;

use crate::champs_model::MetaStart;

/// How long a failed load blocks new requests for its key
/// (`REVALIDATE_BACKOFF_MS`).
pub const FAILURE_LOCK_MS: u64 = 60_000;

/// What a request for a language gets (the start of `loadMeta`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaAsk {
    /// The catalog of that language is loaded.
    Loaded,
    /// A load for that language runs: the request joins it.
    Join(u64),
    /// That language failed and its lock is on: the request fails at once.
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
    /// The newest load for the desired language failed and no catalog of that
    /// language is held: the caller shows the failure.
    Fail,
    /// Nothing changes: the load was overtaken, or an older load of the same
    /// language, or its failure leaves the held catalog alone.
    Keep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Load {
    key: String,
    /// How the load ended for the surface that joined it; `None` while it runs.
    outcome: Option<Result<(), String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Failure {
    key: String,
    error: String,
    until_ms: u64,
}

/// The state of the meta loads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaChain {
    /// The number of the newest load (`0` before the first one).
    latest: u64,
    /// The key of the newest request (`_metaDesiredKey`).
    desired: Option<String>,
    /// The load a request for the same key joins: the newest one begun, until
    /// it completes (`_metaLoading`).
    running: Option<(String, u64)>,
    /// The key and load number of the catalog the caller holds.
    installed: Option<(String, u64)>,
    failure: Option<Failure>,
    /// Every load begun, so a late completion finds its key and a surface its
    /// outcome. Loads are rare (a language switch, a retry after the lock),
    /// so nothing is pruned.
    loads: BTreeMap<u64, Load>,
}

impl MetaChain {
    /// A request for `key` at `now_ms` (`loadMeta()`): the key becomes the
    /// desired one, whatever the answer is, and a request nothing serves
    /// begins a new load, synchronously, so the caller starts its fetch and
    /// the surface is bound to it. A new load discards the held catalog (the
    /// caller drops it with the start).
    pub fn request(&mut self, key: &str, now_ms: u64) -> MetaOpen {
        self.desired = Some(key.to_owned());
        match self.ask(key, now_ms).start() {
            Some(start) => MetaOpen { start, began: None },
            None => {
                let chain = self.begin(key);
                MetaOpen {
                    start: MetaStart::Chain(chain),
                    began: Some(chain),
                }
            }
        }
    }

    /// What a request for `key` at `now_ms` would get, without changing
    /// anything.
    pub fn ask(&self, key: &str, now_ms: u64) -> MetaAsk {
        if self.installed.as_ref().is_some_and(|(held, _)| held == key) {
            return MetaAsk::Loaded;
        }
        if let Some((running, chain)) = &self.running {
            if running == key {
                return MetaAsk::Join(*chain);
            }
        }
        match &self.failure {
            Some(failure) if failure.key == key && now_ms < failure.until_ms => {
                MetaAsk::Refused(failure.error.clone())
            }
            _ => MetaAsk::Begin,
        }
    }

    /// Whether no load ever began.
    pub fn is_pristine(&self) -> bool {
        self.latest == 0
    }

    /// Whether `key` is the key of the newest request.
    pub fn is_desired(&self, key: &str) -> bool {
        self.desired.as_deref() == Some(key)
    }

    /// The load `chain` is done with `result` at `now_ms`. The load counts
    /// only if its key is still the desired one: then its result is what the
    /// surface that joined it gets, a failure starts the lock of its key and a
    /// success clears the lock. A load whose key is no longer the desired one
    /// resolves as success without any effect. A number that was never issued,
    /// or a load that completed already, changes nothing.
    pub fn complete(&mut self, chain: u64, result: Result<(), String>, now_ms: u64) -> Applied {
        let Some(load) = self.loads.get_mut(&chain) else {
            return Applied::Keep;
        };
        if load.outcome.is_some() {
            return Applied::Keep;
        }
        let key = load.key.clone();
        let counts = self.desired.as_deref() == Some(key.as_str());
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

    fn begin(&mut self, key: &str) -> u64 {
        self.latest += 1;
        self.loads.insert(
            self.latest,
            Load {
                key: key.to_owned(),
                outcome: None,
            },
        );
        self.running = Some((key.to_owned(), self.latest));
        self.installed = None;
        self.latest
    }
}
