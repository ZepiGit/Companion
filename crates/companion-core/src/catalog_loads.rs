//! The two steps of every load of `LolData` (ui/shared.js): `load()` and
//! `loadMeta()` first `await this.loadVersion()`, the one manifest call they
//! share (`_versionLoading`, the window `_versionNextCheck`), and only then
//! build their key, check what is known and start their catalog fetch.
//!
//! [`CatalogLoads`] keeps both halves ([`ItemLoads`], [`MetaChain`]) and the
//! manifest ([`Manifest`]) of one window and runs the steps in that order. A
//! request whose manifest is known is decided at once. Otherwise it waits for
//! the manifest call: the first such request makes the call
//! (`get_data_dragon_version`), every later one waits for the same call, and
//! when it answered all of them are decided in the order they started, as the
//! `await`s resume. Each request takes its requested language at once
//! (`requestedLocale()`), so a load that ends while another language waits for
//! the manifest no longer counts. A load decides when it starts whether it may
//! take the manifest's predecessor (`!this.itemVersion`, `!this.metaVersion`),
//! after the manifest step; the caller sends that as `allowFallback` with the
//! patch the key names (`version`).
//!
//! A failed manifest call with a manifest known serves that one, stale
//! (`loadVersion` returns `this.version`); without one, the requests that
//! waited fail: the item half blocks its key and turns unavailable, the meta
//! half rejects without a lock, and until the window opens again every
//! request fails at once (`_versionError`).

use std::collections::BTreeMap;

use crate::champs_model::MetaStart;
use crate::item_status::{ItemAsk, ItemLoads, Manifest, ManifestNews};
use crate::meta_chain::{MetaChain, MetaKey, MetaOpen};

/// A failed manifest call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestFailure {
    /// The error text.
    pub error: String,
    /// The server's `Retry-After`, in ms after the answer.
    pub retry_after_ms: Option<u64>,
    /// When the host checks the manifest again, in ms after the answer.
    pub recheck_after_ms: Option<u64>,
}

/// What an item request got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemStep {
    /// The request was decided ([`ItemAsk`]).
    Ready(ItemAsk),
    /// No manifest: `loadVersion()` threw with this error.
    Failed(String),
    /// The request waits for the manifest call under `number`; `call` is the
    /// order of the call the caller makes now, `None` when another request
    /// makes it.
    Waiting { number: u64, call: Option<u64> },
}

/// What a meta request got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetaStep {
    /// The request was decided: the surface's meta half and the load it
    /// began, if any.
    Ready(MetaOpen),
    /// The request waits for the manifest call as `attempt`, which the
    /// surface binds to (`MetaStart::Chain(attempt)`); `call` as in
    /// [`ItemStep::Waiting`].
    Waiting { attempt: u64, call: Option<u64> },
}

impl MetaStep {
    /// The meta half of the surface that asked.
    pub fn start(&self) -> MetaStart {
        match self {
            Self::Ready(open) => open.start.clone(),
            Self::Waiting { attempt, .. } => MetaStart::Chain(*attempt),
        }
    }

    /// The load the request began at once, if any.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn began(&self) -> Option<u64> {
        match self {
            Self::Ready(open) => open.began,
            Self::Waiting { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Waiting<L> {
    Items { number: u64, locale: L },
    Meta { attempt: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ManifestStep {
    Known,
    Call(u64),
    Wait,
    Failed(String, Option<u64>),
}

impl ManifestStep {
    /// The order of the manifest call this step starts, if any.
    fn call_order(&self) -> Option<u64> {
        match self {
            Self::Call(order) => Some(*order),
            _ => None,
        }
    }
}

/// Both catalog halves of one window and their shared manifest step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogLoads<L> {
    manifest: Manifest,
    items: ItemLoads<L>,
    meta: MetaChain,
    /// The order of the manifest call on its way (`_versionLoading`).
    manifest_call: Option<u64>,
    /// The error of the last manifest call while none is known
    /// (`_versionError`) and the server's wait.
    manifest_error: Option<(String, Option<u64>)>,
    /// The requests waiting for the manifest call, in the order they started.
    waiting: Vec<Waiting<L>>,
    item_numbers: u64,
    /// What became of the item requests that waited.
    item_answers: BTreeMap<u64, ItemStep>,
    /// The load each meta attempt that waited began, if any.
    meta_answers: BTreeMap<u64, Option<u64>>,
}

impl<L> Default for CatalogLoads<L> {
    fn default() -> Self {
        Self {
            manifest: Manifest::default(),
            items: ItemLoads::default(),
            meta: MetaChain::default(),
            manifest_call: None,
            manifest_error: None,
            waiting: Vec::new(),
            item_numbers: 0,
            item_answers: BTreeMap::new(),
            meta_answers: BTreeMap::new(),
        }
    }
}

impl<L: Clone + PartialEq> CatalogLoads<L> {
    /// What the manifest calls told (`LolData.version`, `versionStatus`,
    /// `_versionNextCheck`).
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn items(&self) -> &ItemLoads<L> {
        &self.items
    }

    pub fn items_mut(&mut self) -> &mut ItemLoads<L> {
        &mut self.items
    }

    pub fn meta(&self) -> &MetaChain {
        &self.meta
    }

    pub fn meta_mut(&mut self) -> &mut MetaChain {
        &mut self.meta
    }

    /// Whether a manifest call is on its way.
    pub fn manifest_pending(&self) -> bool {
        self.manifest_call.is_some()
    }

    /// The order of the manifest call on its way, which a waiting request
    /// waits for.
    pub fn manifest_call(&self) -> Option<u64> {
        self.manifest_call
    }

    /// `LolData.load()` for `locale` at `now_ms`.
    pub fn ask_items(&mut self, locale: L, now_ms: u64) -> ItemStep {
        self.items.note_requested(locale.clone());
        match self.manifest_step(now_ms) {
            ManifestStep::Known => {
                ItemStep::Ready(self.items.resolve(locale, &self.manifest, now_ms))
            }
            ManifestStep::Failed(error, retry_after_ms) => {
                self.items
                    .manifest_failed(locale, retry_after_ms, &self.manifest, now_ms);
                ItemStep::Failed(error)
            }
            step => {
                self.item_numbers += 1;
                let number = self.item_numbers;
                self.waiting.push(Waiting::Items { number, locale });
                ItemStep::Waiting {
                    number,
                    call: step.call_order(),
                }
            }
        }
    }

    /// `LolData.loadMeta()` for `locale` at `now_ms`.
    pub fn ask_meta(&mut self, locale: &str, now_ms: u64) -> MetaStep {
        match self.manifest_step(now_ms) {
            ManifestStep::Known => {
                let key = MetaKey::new(self.manifest.version(), locale);
                self.meta.set_predecessor(self.manifest.previous());
                MetaStep::Ready(self.meta.request(key, now_ms))
            }
            ManifestStep::Failed(error, _) => {
                self.meta.refuse_request(locale, error.clone());
                MetaStep::Ready(MetaOpen {
                    start: MetaStart::Failed(error),
                    began: None,
                })
            }
            step => {
                let attempt = self.meta.start_attempt(locale);
                self.waiting.push(Waiting::Meta { attempt });
                MetaStep::Waiting {
                    attempt,
                    call: step.call_order(),
                }
            }
        }
    }

    /// The live tick of ui/overlay.js:753-761 at `now_ms`: when it is due,
    /// `LolData.load()` for the requested language. An item request that
    /// waits for the manifest is a load on its way, like one that fetches.
    pub fn tick(&mut self, now_ms: u64) -> Option<ItemStep>
    where
        L: Default,
    {
        let waiting = self
            .waiting
            .iter()
            .any(|request| matches!(request, Waiting::Items { .. }));
        if waiting || !self.items.tick_due(&self.manifest, now_ms) {
            return None;
        }
        let locale = self.items.requested().cloned().unwrap_or_default();
        Some(self.ask_items(locale, now_ms))
    }

    /// The manifest call `order` answered at `now_ms`: what it told is known
    /// from now on, and every request that waited is decided, in the order
    /// they started (see the module documentation).
    pub fn manifest_answered(
        &mut self,
        order: u64,
        answer: Result<ManifestNews, ManifestFailure>,
        now_ms: u64,
    ) {
        if self.manifest_call == Some(order) {
            self.manifest_call = None;
        }
        let heard = match answer {
            Ok(news) => {
                self.manifest_error = None;
                self.manifest.hear(order, &news, now_ms)
            }
            Err(failure) => {
                let known = self.manifest.version().map(str::to_owned);
                if known.is_none() {
                    self.manifest_error = Some((failure.error, failure.retry_after_ms));
                }
                let news = ManifestNews {
                    stale: known.is_some(),
                    version: known,
                    recheck_after_ms: failure.recheck_after_ms,
                    previous: self.manifest.previous().map(str::to_owned),
                };
                self.manifest.hear(order, &news, now_ms)
            }
        };
        if heard {
            self.items.heard(&self.manifest);
        }
        self.meta.set_predecessor(self.manifest.previous());
        let failed = self.manifest_failure();
        for request in std::mem::take(&mut self.waiting) {
            match request {
                Waiting::Items { number, locale } => {
                    let answer = match &failed {
                        Some((error, retry)) => {
                            self.items
                                .manifest_failed(locale, *retry, &self.manifest, now_ms);
                            ItemStep::Failed(error.clone())
                        }
                        None => ItemStep::Ready(self.items.resolve(locale, &self.manifest, now_ms)),
                    };
                    self.item_answers.insert(number, answer);
                }
                Waiting::Meta { attempt } => {
                    let began = match &failed {
                        Some((error, _)) => {
                            self.meta.fail_attempt(attempt, error.clone());
                            None
                        }
                        None => self
                            .meta
                            .resolve_attempt(attempt, self.manifest.version(), now_ms),
                    };
                    self.meta_answers.insert(attempt, began);
                }
            }
        }
    }

    /// Drop an undispatched call when its entire window loses demand. A new
    /// request must start immediately, without a synthetic network backoff.
    pub fn cancel_pending_manifest(&mut self, order: u64) {
        if self.manifest_call != Some(order) {
            return;
        }
        self.manifest_call = None;
        for waiter in self.waiting.drain(..) {
            match waiter {
                Waiting::Items { number, .. } => {
                    self.item_answers
                        .insert(number, ItemStep::Ready(ItemAsk::Overtaken));
                }
                Waiting::Meta { attempt } => {
                    self.meta.cancel_unstarted(attempt);
                    self.meta_answers.insert(attempt, None);
                }
            }
        }
    }

    /// A manifest call starts without a request waiting for it (a caller
    /// that tells the manifest by itself): its order.
    pub fn call_manifest(&mut self) -> u64 {
        let order = self.manifest.call();
        self.manifest_call = Some(order);
        order
    }

    /// What became of the item request that waited under `number`, once.
    pub fn take_items(&mut self, number: u64) -> Option<ItemStep> {
        self.item_answers.remove(&number)
    }

    /// The load the meta attempt that waited began, once: `Some(None)` when
    /// it began none.
    pub fn take_meta(&mut self, attempt: u64) -> Option<Option<u64>> {
        self.meta_answers.remove(&attempt)
    }

    /// The failure the waiting and new requests get: a manifest call that
    /// failed while none is known, with the server's retry wait.
    fn manifest_failure(&self) -> Option<(String, Option<u64>)> {
        match (&self.manifest.version(), &self.manifest_error) {
            (None, Some((error, retry))) => Some((error.clone(), *retry)),
            _ => None,
        }
    }

    fn manifest_step(&mut self, now_ms: u64) -> ManifestStep {
        if self.manifest_call.is_some() {
            return ManifestStep::Wait;
        }
        if self.manifest.needs_check(now_ms) {
            let order = self.manifest.call();
            self.manifest_call = Some(order);
            return ManifestStep::Call(order);
        }
        match self.manifest_failure() {
            Some((error, retry)) => ManifestStep::Failed(error, retry),
            None => ManifestStep::Known,
        }
    }
}
