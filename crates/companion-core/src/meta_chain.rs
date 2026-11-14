//! The meta load chain of the data layer (`LolData.loadMeta` of ui/shared.js)
//! as a pure state machine: which load is the newest, what a surface that asks
//! for the names gets, when an overtaken load counts as done and how long a
//! failure blocks the next attempt. The caller owns the clock and the I/O.
//!
//! A load is numbered when it starts. Only the newest load may install its
//! content; a load that a newer one overtook still runs on and resolves, as
//! success and without content, when its own answers are in
//! (`Promise.allSettled`, then the overtaken guard of `loadMeta`).

use std::collections::BTreeMap;

use crate::champs_model::MetaStart;

/// How long a failed load blocks new attempts (`REVALIDATE_BACKOFF_MS`).
pub const FAILURE_LOCK_MS: u64 = 60_000;

/// What the newest load stands in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Phase {
    /// No load started yet.
    #[default]
    Idle,
    Running,
    Loaded,
    /// Failed; attempts are refused while `now < until_ms`.
    Failed {
        error: String,
        until_ms: u64,
    },
}

/// What a surface that asks for the names gets (the start of `loadMeta`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaAsk {
    /// The catalog is loaded.
    Loaded,
    /// A load runs: the surface joins it.
    Join(u64),
    /// The newest load failed and the lock is on: the ask fails at once.
    Refused(String),
    /// The lock is over: the ask starts a new load.
    Restart,
}

impl MetaAsk {
    /// The meta half of the surface's attempt, when the ask needs no new load.
    pub fn start(&self) -> Option<MetaStart> {
        match self {
            Self::Loaded => Some(MetaStart::Loaded),
            Self::Join(chain) => Some(MetaStart::Chain(*chain)),
            Self::Refused(error) => Some(MetaStart::Failed(error.clone())),
            Self::Restart => None,
        }
    }
}

/// The ask as the caller acts on it: the surface's meta half and the number of
/// the load the ask began, if any, so the caller starts that load's request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaOpen {
    pub start: MetaStart,
    pub began: Option<u64>,
}

/// The state of the meta loads: the numbers issued, what the newest load stands
/// in and how every completed load ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaChain {
    /// The number of the newest load (`0` before the first one).
    latest: u64,
    phase: Phase,
    /// How every completed load ended for the surface that joined it. Loads are
    /// rare (a language switch, a retry after the lock), so nothing is pruned.
    outcomes: BTreeMap<u64, Result<(), String>>,
}

impl MetaChain {
    /// Starts a load (boot, a language switch, a restart after the lock) and
    /// returns its number. The newest load alone counts from now on, and a
    /// lock of the load before it is gone.
    pub fn begin(&mut self) -> u64 {
        self.phase = Phase::Running;
        self.latest += 1;
        self.latest
    }

    /// Whether `chain` is the newest load started. `0` is never current.
    pub fn is_current(&self, chain: u64) -> bool {
        self.latest != 0 && chain == self.latest
    }

    /// The load `chain` is done with `result` at `now_ms`. `true` when it is
    /// the newest load and its content may be installed; a failure of the
    /// newest load starts the lock. An overtaken load is recorded as success
    /// whatever it got, and its content is dropped (`false`). A number that was
    /// never issued, or a load that completed already, changes nothing.
    pub fn complete(&mut self, chain: u64, result: Result<(), String>, now_ms: u64) -> bool {
        if !self.issued(chain) || self.outcomes.contains_key(&chain) {
            return false;
        }
        if !self.is_current(chain) {
            self.outcomes.insert(chain, Ok(()));
            return false;
        }
        self.phase = match &result {
            Ok(()) => Phase::Loaded,
            Err(error) => Phase::Failed {
                error: error.clone(),
                until_ms: now_ms.saturating_add(FAILURE_LOCK_MS),
            },
        };
        self.outcomes.insert(chain, result);
        true
    }

    /// What the load `chain` did for the surface that joined it: `None` until
    /// the load really completed, whatever the newer loads did meanwhile.
    pub fn outcome(&self, chain: u64) -> Option<Result<(), String>> {
        self.outcomes.get(&chain).cloned()
    }

    /// What an ask at `now_ms` gets, without starting anything.
    pub fn ask(&self, now_ms: u64) -> MetaAsk {
        match &self.phase {
            Phase::Loaded => MetaAsk::Loaded,
            // Before the first load the surface joins the first load.
            Phase::Idle => MetaAsk::Join(self.latest.max(1)),
            Phase::Running => MetaAsk::Join(self.latest),
            Phase::Failed { error, until_ms } if now_ms < *until_ms => {
                MetaAsk::Refused(error.clone())
            }
            Phase::Failed { .. } => MetaAsk::Restart,
        }
    }

    /// The ask of a surface: a new load begins synchronously when the lock is
    /// over, and the surface binds to it.
    pub fn open(&mut self, now_ms: u64) -> MetaOpen {
        match self.ask(now_ms).start() {
            Some(start) => MetaOpen { start, began: None },
            None => {
                let chain = self.begin();
                MetaOpen {
                    start: MetaStart::Chain(chain),
                    began: Some(chain),
                }
            }
        }
    }

    fn issued(&self, chain: u64) -> bool {
        (1..=self.latest).contains(&chain)
    }
}
