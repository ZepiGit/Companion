//! Sequence numbers for async chains: only the newest response renders.
//!
//! The JS convention (ui/main.js `recSeq`, `historySeq`, `profileRenderSeq`,
//! and the `_metaDesiredKey` guards of ui/shared.js) is one counter per
//! chain: a load captures `++counter` when it starts and compares it against
//! the counter when its response arrives — a response from an older chain is
//! discarded. Ported as a pure view model so the Dioxus data layer and its
//! tests share one implementation.

/// One counter per async chain. `begin()` issues the number a load carries;
/// `is_current` decides whether its response may still render.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoadSequence {
    latest: u64,
}

impl LoadSequence {
    /// Starts a new chain and invalidates every older one (`++recSeq`).
    pub fn begin(&mut self) -> u64 {
        self.latest += 1;
        self.latest
    }

    /// The number of the newest started chain (`0` before the first
    /// `begin()`): what a task that did not start the chain itself captures
    /// to guard its response.
    pub fn current(&self) -> u64 {
        self.latest
    }

    /// Whether `seq` is the newest started chain. `0` is never current: the
    /// counter issues `1` first, so a response without a captured number can
    /// never slip through.
    pub fn is_current(&self, seq: u64) -> bool {
        self.latest != 0 && seq == self.latest
    }
}
