//! The static catalogs: `get_item_db` and `get_static_meta` at boot and on
//! every language switch (`ui/main.js` `listen("locale")` →
//! `LolData.setLocale`). Only the newest load's item response renders, and each
//! chain shows the three states loading, error and ready
//! (`itemStatus`/`metaStatus` of ui/shared.js). The meta chain follows
//! `LolData.loadMeta` (`companion_core::meta_chain`) per language: a request
//! for a language joins its running load, fails at once while the lock after
//! a failure of that language is on, and starts a new load itself otherwise.
//! A language switch and a surface that asks for the names are both such
//! requests.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::assets_url::{parse_item_db, Assets, ItemEntry, StaticMeta};
use companion_core::champs_model::MetaStart;
use companion_core::meta_chain::{Applied, MetaAsk, MetaChain, MetaOpen};
use companion_core::prefs::keys as PrefKeys;
use companion_core::sequence::LoadSequence;
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::state::{AppBackend, AppState};

/// The wall clock in milliseconds, injected wherever a failure lock is set or
/// checked so the tests move time by hand.
pub trait Clock {
    fn now_ms(&self) -> u64;
}

/// The clock of the running app: `Date.now()` in the web build (std's clock
/// does not exist there), the system time on the desktop.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        wall_clock_ms()
    }
}

#[cfg(target_arch = "wasm32")]
fn wall_clock_ms() -> u64 {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = Date, js_name = now)]
        fn date_now() -> f64;
    }
    date_now() as u64
}

#[cfg(not(target_arch = "wasm32"))]
fn wall_clock_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// One chain's state: loading, ready or failed.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum CatalogState<T> {
    #[default]
    Loading,
    Ready(T),
    Error(String),
}

/// The pure load state of both catalog chains — Dioxus-free, so the fake
/// backend of the tests drives it without a runtime.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaticDataState {
    /// The load number of the item chain: only the newest load's response
    /// renders.
    seq: LoadSequence,
    pub items: CatalogState<BTreeMap<i64, ItemEntry>>,
    pub meta: CatalogState<StaticMeta>,
    /// The `get_item_db` response behind `items`, as received. The narrow
    /// `ItemEntry` rows serve the URL builders; tabs that apply the item
    /// rules (availability, shop search, imports) build their table from the
    /// full rows.
    pub item_rows: Option<Value>,
    /// Counts the item loads that completed with a table: the item-load
    /// callback of the old UI (`LolData.load`, `setLocale`) redraws the builds
    /// manager; a meta load does not.
    pub items_loaded: u64,
    /// The meta loads: the request of a language, what each load did, the lock
    /// after a failure.
    chain: MetaChain,
}

/// What a full load of both catalogs began.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    /// The number the item response carries.
    pub items: u64,
    /// The meta half: a load of its own, a load already running for the
    /// language, the catalog already held, or a failure inside its lock.
    pub meta: MetaOpen,
}

/// The state cell the load chain mutates: the signal in production, a
/// `RefCell` in the tests. The borrow lasts only inside `with_state` — never
/// across an await — so overlapping loads cannot clash.
pub trait StateCell {
    fn with_state<R>(&self, apply: impl FnOnce(&mut StaticDataState) -> R) -> R;
}

impl StateCell for Signal<StaticDataState> {
    fn with_state<R>(&self, apply: impl FnOnce(&mut StaticDataState) -> R) -> R {
        // Signals are Copy handles: the write goes through a `mut` copy.
        let mut signal = *self;
        let mut guard = signal.write();
        apply(&mut guard)
    }
}

impl StateCell for RefCell<StaticDataState> {
    fn with_state<R>(&self, apply: impl FnOnce(&mut StaticDataState) -> R) -> R {
        apply(&mut self.borrow_mut())
    }
}

impl StaticDataState {
    /// Starts a full load for `locale` at `now_ms`: the item chain always
    /// begins; the meta half is a request like `loadMeta()` makes (joined,
    /// refused inside the lock after a failure of that language, or a load of
    /// its own). A load of its own discards the held catalog, a refusal shows
    /// its failure.
    pub fn start(&mut self, locale: &str, now_ms: u64) -> Start {
        self.items = CatalogState::Loading;
        let items = self.seq.begin();
        let meta = self.chain.request(locale, now_ms);
        match &meta.start {
            MetaStart::Loaded => {}
            MetaStart::Chain(_) => self.meta = CatalogState::Loading,
            MetaStart::Failed(error) => self.meta = CatalogState::Error(error.clone()),
        }
        Start { items, meta }
    }

    /// Applies a finished item-DB response. `false` = the response lost the
    /// race against a newer load and is discarded.
    pub fn apply_items(
        &mut self,
        seq: u64,
        result: Result<BTreeMap<i64, ItemEntry>, String>,
    ) -> bool {
        if !self.seq.is_current(seq) {
            return false;
        }
        if result.is_ok() {
            self.items_loaded += 1;
        }
        self.items = result.map_or_else(CatalogState::Error, CatalogState::Ready);
        true
    }

    /// Applies a finished meta response at `now_ms`. The completion is told to
    /// the chain whatever happens to the content: a load of another language
    /// than the requested one resolves without effect, a load of the requested
    /// language delivers its own result and moves the lock. `true` when the
    /// catalog state changed: a load of the requested language installs its
    /// content (an older load never replaces a newer one's), and the newest
    /// one that failed shows its failure unless a catalog of that language is
    /// held.
    pub fn apply_meta(
        &mut self,
        chain: u64,
        result: Result<StaticMeta, String>,
        now_ms: u64,
    ) -> bool {
        let outcome = result.as_ref().map(|_| ()).map_err(Clone::clone);
        match (self.chain.complete(chain, outcome, now_ms), result) {
            (Applied::Install, Ok(meta)) => self.meta = CatalogState::Ready(meta),
            (Applied::Fail, Err(error)) => self.meta = CatalogState::Error(error),
            _ => return false,
        }
        true
    }

    /// What a request for the names in `locale` at `now_ms` gets
    /// (`LolData.loadMeta()`), without changing anything. A surface that asks
    /// before the first load started joins that first load.
    pub fn meta_ask(&self, locale: &str, now_ms: u64) -> MetaAsk {
        if self.chain.is_pristine() {
            return MetaAsk::Join(1);
        }
        self.chain.ask(locale, now_ms)
    }

    /// The meta half of a surface that asks for `locale` when the request
    /// changes nothing: the language is the requested one already and a
    /// loaded catalog, a running load or a lock serves it.
    pub fn peek_meta(&self, locale: &str, now_ms: u64) -> Option<MetaStart> {
        if self.chain.is_pristine() {
            return Some(MetaStart::Chain(1));
        }
        if !self.chain.is_desired(locale) {
            return None;
        }
        self.chain.ask(locale, now_ms).start()
    }

    /// The ask of a surface: the request of `locale` at `now_ms`, which makes
    /// it the requested language and begins a load when nothing serves it. The
    /// caller starts the fetch of a load that `began`. The item chain is not
    /// reloaded (the old `loadMeta` fetches the meta alone).
    pub fn open_meta(&mut self, locale: &str, now_ms: u64) -> MetaOpen {
        if self.chain.is_pristine() {
            return MetaOpen {
                start: MetaStart::Chain(1),
                began: None,
            };
        }
        let open = self.chain.request(locale, now_ms);
        if open.began.is_some() {
            self.meta = CatalogState::Loading;
        }
        open
    }

    /// What the meta load `chain` did, for the surface that joined it: its
    /// own result when it completed as the requested language's load, success
    /// when it completed as another language's (the old `loadMeta` of an
    /// overtaken load resolves, after its answers), nothing while it still
    /// runs.
    pub fn meta_outcome(&self, chain: u64) -> Option<Result<(), String>> {
        self.chain.outcome(chain)
    }

    /// The URL-builder state the loaded catalogs derive. `None` fields while
    /// a chain loads or failed — the builders refuse instead of guessing.
    pub fn assets(&self) -> Assets {
        let items = match &self.items {
            CatalogState::Ready(items) => Some(items.clone()),
            _ => None,
        };
        let meta = match &self.meta {
            CatalogState::Ready(meta) => Some(meta.clone()),
            _ => None,
        };
        Assets::from_catalogs(items, meta)
    }
}

/// The effective locale of a load: the client's `locale` event wins, the
/// stored `locale_v1` key next, nothing after that (the backend then applies
/// its own default chain — `ui/shared.js requestedLocale` has no navigator on
/// this side of the webview).
pub fn desired_locale(event: Option<&str>, stored: Option<&str>) -> String {
    fn non_empty(locale: Option<&str>) -> Option<&str> {
        locale.filter(|locale| !locale.is_empty())
    }
    non_empty(event)
        .or_else(|| non_empty(stored))
        .unwrap_or_default()
        .to_owned()
}

/// The command response of one catalog load: the invoke error and the parse
/// error share the chain's error state.
fn parse_item_db_result(
    result: &Result<Value, String>,
) -> Result<BTreeMap<i64, ItemEntry>, String> {
    match result {
        Ok(value) => parse_item_db(value),
        Err(error) => Err(error.clone()),
    }
}

fn parse_static_meta_result(result: Result<Value, String>) -> Result<StaticMeta, String> {
    result.and_then(|value| StaticMeta::from_value(&value))
}

/// One load of both catalogs for `locale`: start, invoke, apply — each item
/// apply only while the sequence stays current (`ui/main.js` `const seq =
/// ++recSeq`), the meta by the key guards of `loadMeta` (`_metaDesiredKey`).
pub async fn reload(
    cell: &impl StateCell,
    backend: &impl Backend,
    clock: &impl Clock,
    locale: &str,
) {
    let now_ms = clock.now_ms();
    let start = cell.with_state(|state| state.start(locale, now_ms));
    let item_db = backend
        .invoke(CommandName::GetItemDb, json!({ "locale": locale }))
        .await;
    let parsed = parse_item_db_result(&item_db);
    cell.with_state(|state| {
        // The rows follow the parsed table: a failed load clears them with
        // it, a stale answer changes neither.
        if state.apply_items(start.items, parsed) {
            state.item_rows = item_db.ok();
        }
    });
    if let Some(chain) = start.meta.began {
        run_meta_chain(cell, backend, clock, locale, chain).await;
    }
}

/// The invoke and the apply of the meta load `seq`, which the state began
/// already ([`StaticDataState::start`], or [`StaticDataState::open_meta`] of a
/// surface). The begin is a step of its own because a surface that asks must
/// see the load as running right away, before the invoke is polled. The
/// completion is told at the time the answer is in, whatever became of the
/// load meanwhile.
pub async fn run_meta_chain(
    cell: &impl StateCell,
    backend: &impl Backend,
    clock: &impl Clock,
    locale: &str,
    seq: u64,
) {
    let meta = backend
        .invoke(CommandName::GetStaticMeta, json!({ "locale": locale }))
        .await;
    let parsed = parse_static_meta_result(meta);
    let now_ms = clock.now_ms();
    cell.with_state(|state| state.apply_meta(seq, parsed, now_ms));
}

/// The Dioxus handle over the pure state: one signal the shell's components
/// read, driven by the reload trigger.
#[derive(Clone)]
pub struct StaticData {
    pub state: Signal<StaticDataState>,
    backend: Rc<AppBackend>,
    /// The locale the running (or last finished) load serves; the trigger
    /// compares against it so repeated effect runs never re-enter the
    /// backend. `None` before the first load: the empty locale (no event, no
    /// stored key) is a valid request the backend answers with its default.
    loading_locale: Signal<Option<String>>,
}

impl StaticData {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            state: Signal::new(StaticDataState::default()),
            backend,
            loading_locale: Signal::new(None),
        }
    }

    /// The reload trigger (boot and every language change): a locale only
    /// ever starts one load.
    pub fn reload_if_new(&self, locale: String) {
        // peek: the trigger runs inside an effect that must not subscribe to
        // the very signal it moves.
        if self.loading_locale.peek().as_deref() == Some(locale.as_str()) {
            return;
        }
        let mut loading_locale = self.loading_locale;
        loading_locale.set(Some(locale.clone()));
        let this = self.clone();
        spawn(async move { this.reload(&locale).await });
    }

    /// A surface asks for the names (`LolData.loadMeta()` at the start of a
    /// load that needs them), in the language of the last load. The load a
    /// surface joins is decided here, now: the running load of that language,
    /// a failure at once inside its lock, or a load begun right away. A
    /// refusal and a join send no request.
    pub fn open_meta(&self) -> MetaStart {
        let now_ms = SystemClock.now_ms();
        let locale = self.loading_locale.peek().clone().unwrap_or_default();
        // peek: the asking surface must not subscribe to the state it asks,
        // and only a request that changes something writes.
        let served = self.state.peek().peek_meta(&locale, now_ms);
        if let Some(start) = served {
            return start;
        }
        let open = self
            .state
            .with_state(|state| state.open_meta(&locale, now_ms));
        if let Some(seq) = open.began {
            let this = self.clone();
            spawn(async move {
                run_meta_chain(
                    &this.state,
                    this.backend.as_ref(),
                    &SystemClock,
                    &locale,
                    seq,
                )
                .await;
                this.publish_loaded_hook(&locale).await;
            });
        }
        open.start
    }

    async fn reload(&self, locale: &str) {
        reload(&self.state, self.backend.as_ref(), &SystemClock, locale).await;
        self.publish_loaded_hook(locale).await;
    }

    /// The web-build test hook the next-suite specs read: the old UI exposes
    /// `LolData` as a window global; the Dioxus build publishes the loaded
    /// item count, the patch, the number of rune trees and the locale of the
    /// finished load instead. A load that is no longer the newest request
    /// publishes nothing, so the hook never pairs an old locale with newer
    /// catalogs. Web build only: the desktop exe has no spec reading it, and
    /// SSR runs no tasks.
    async fn publish_loaded_hook(&self, locale: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            if self.loading_locale.peek().as_deref() != Some(locale) {
                return;
            }
            // The script is built in its own scope so the state guard never
            // lives across the eval's await.
            let script = {
                let state = self.state.read();
                let (CatalogState::Ready(items), CatalogState::Ready(meta)) =
                    (&state.items, &state.meta)
                else {
                    return;
                };
                let hook = json!({
                    "locale": locale,
                    "itemCount": items.len(),
                    "version": meta.version,
                    "patch": companion_core::assets_url::patch_prefix(&meta.version),
                    "runeTreeCount": meta.rune_trees.as_ref().map(Vec::len),
                });
                format!("window.__companionData = {hook};")
            };
            let _ = dioxus::document::eval(&script).await;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = locale;
        }
    }
}

/// Registers the effect that loads the catalogs once the storage snapshot is
/// in and again whenever the effective locale changes. The inputs are read
/// synchronously inside the effect (only synchronous reads subscribe it); the
/// `locale` event and the stored key are both signals, so a language switch
/// re-runs it.
pub fn use_catalog_loader(state: &AppState) {
    let state = state.clone();
    use_effect(move || {
        if !state.boot_ready() {
            return;
        }
        let event_locale = state.locale.read().clone();
        let prefs = state.prefs();
        let locale = {
            let store = prefs.read();
            desired_locale(Some(&event_locale), store.get(PrefKeys::LOCALE_V1))
        };
        state.data.static_data.reload_if_new(locale);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::meta_chain::FAILURE_LOCK_MS;
    use companion_ipc::AppEvent;
    use futures_util::stream::Stream;
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

    /// A clock the test moves by hand.
    #[derive(Default)]
    struct TestClock(Cell<u64>);

    impl Clock for TestClock {
        fn now_ms(&self) -> u64 {
            self.0.get()
        }
    }

    fn clock() -> TestClock {
        TestClock::default()
    }

    /// Answers both commands immediately from prepared results and records
    /// every call with its locale argument.
    struct FakeBackend {
        item_db: Result<Value, String>,
        static_meta: Result<Value, String>,
        calls: std::cell::RefCell<Vec<(String, String)>>,
    }

    impl FakeBackend {
        fn new(item_db: Result<Value, String>, static_meta: Result<Value, String>) -> Self {
            Self {
                item_db,
                static_meta,
                calls: std::cell::RefCell::new(Vec::new()),
            }
        }

        fn locales_of(&self, command: &str) -> Vec<String> {
            self.calls
                .borrow()
                .iter()
                .filter(|(name, _)| name == command)
                .map(|(_, locale)| locale.clone())
                .collect()
        }
    }

    impl Backend for FakeBackend {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            self.calls.borrow_mut().push((
                cmd.as_str().to_owned(),
                args.get("locale")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            ));
            match cmd {
                CommandName::GetItemDb => self.item_db.clone(),
                CommandName::GetStaticMeta => self.static_meta.clone(),
                _ => Err(format!("unexpected command {cmd:?}")),
            }
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    /// Parks exactly one invoke (the first) so a newer load can overtake the
    /// parked one mid-flight — the race the sequence counter decides.
    struct DeferredBackend {
        park_first: Cell<bool>,
        /// The answer per (locale, command): fixed when the invoke starts, so
        /// a parked request still carries the answer of its own locale. An
        /// `Err` answer is a failed request.
        answers: HashMap<(String, &'static str), Result<Value, String>>,
        calls: std::cell::RefCell<Vec<(String, String)>>,
    }

    impl Backend for DeferredBackend {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            let locale = args
                .get("locale")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            self.calls
                .borrow_mut()
                .push((cmd.as_str().to_owned(), locale.clone()));
            let answer = self
                .answers
                .get(&(locale, cmd.as_str()))
                .cloned()
                .expect("a prepared answer");
            if self.park_first.get() {
                self.park_first.set(false);
                park_once().await;
            }
            answer
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    /// One pending poll, then ready — the parked invoke resolves as soon as
    /// the test polls again.
    async fn park_once() {
        let mut first = true;
        std::future::poll_fn::<(), _>(move |_| {
            if first {
                first = false;
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
    }

    /// Drives a future whose awaits all resolve within a few polls — the
    /// fakes never wait for a waker, so no runtime is needed.
    fn wait_immediate<F: Future>(future: F) -> F::Output {
        let mut cx = Context::from_waker(Waker::noop());
        let mut future = std::pin::pin!(future);
        loop {
            if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
                return output;
            }
        }
    }

    fn backend_items() -> Value {
        serde_json::json!({
            "3074": {
                "name": "Ravenous Hydra", "gold": 3300, "image": "3074.png",
                "maps": { "11": true }, "sr": true, "from": [3077], "specialRecipe": 0,
                "final": true, "purchasable": true, "inStore": true,
                "tags": ["Damage"], "consumable": false, "acquisition": "purchase",
                "assetVersion": "16.18.1", "locale": "en_US",
                "provenance": {
                    "schema": "dd-item+cdragon-itemdata-v1", "dataDragon": "16.18.1",
                    "cDragonPatch": "16.18", "plugin": null, "catalog": null,
                    "variantKnown": true, "epicness": null, "requiredLevel": null,
                },
            }
        })
    }

    fn backend_meta() -> Value {
        serde_json::json!({
            "version": "16.18.1",
            "champions": {
                "131": { "slug": "Diana", "name": "Diana", "title": "Scorn of the Moon", "abilities": { "Q": "DianaQ.png" } }
            },
            "runes": { "8112": { "icon": "perk-images/Styles/Domination/Electrocute/Electrocute.png", "name": "Electrocute", "tree": 8100 } },
            "spells": { "14": { "img": "SummonerIgnite.png", "name": "Ignite" } },
        })
    }

    #[test]
    fn load_fills_both_catalogs_from_the_backend() {
        let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "de_DE"));
        let state = state.into_inner();

        let CatalogState::Ready(items) = &state.items else {
            panic!("the item chain is ready: {:?}", state.items);
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[&3074].name, "Ravenous Hydra");
        // The full rows stay available for the tabs that apply item rules.
        assert_eq!(state.item_rows, Some(backend_items()));
        let CatalogState::Ready(meta) = &state.meta else {
            panic!("the meta chain is ready: {:?}", state.meta);
        };
        assert_eq!(meta.version, "16.18.1");
        // Both commands ran with the requested locale.
        assert_eq!(backend.locales_of("get_item_db"), ["de_DE"]);
        assert_eq!(backend.locales_of("get_static_meta"), ["de_DE"]);
        // The URL builders see the loaded catalogs.
        let assets = state.assets();
        assert_eq!(
            assets.champ_icon_url(131).as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Diana.png")
        );
        assert_eq!(
            assets.icon_url(3074).as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3074.png")
        );
    }

    /// What the real backend parser writes for a real runesReforged.json.
    fn backend_meta_with_trees() -> Value {
        serde_json::from_str(include_str!(
            "../../../companion-ipc/tests/fixtures/static_meta_backend.json"
        ))
        .expect("the fixture is JSON")
    }

    #[test]
    fn the_catalog_carries_the_rune_trees_of_the_backend_answer() {
        let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta_with_trees()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        let assets = state.into_inner().assets();
        let trees = assets.rune_trees.expect("the URL-builder state has trees");
        let ids: Vec<Option<i64>> = trees.iter().map(|tree| tree.id.get()).collect();
        assert_eq!(ids, [8100, 8300, 8000, 8400, 8200].map(Some));
        assert_eq!(trees[2].slots().len(), 4);

        // A producer without the key leaves the catalog without trees, so the
        // boards fall back to the chosen runes.
        let backend = FakeBackend::new(Ok(backend_items()), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        assert_eq!(state.into_inner().assets().rune_trees, None);
    }

    #[test]
    fn a_failed_command_shows_the_error_state_independently() {
        let backend = FakeBackend::new(Err("CDN HTTP 404".to_owned()), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        let state = state.into_inner();

        assert_eq!(
            state.items,
            CatalogState::Error("CDN HTTP 404".to_owned()),
            "the item chain carries the invoke error"
        );
        assert!(
            matches!(&state.meta, CatalogState::Ready(meta) if meta.version == "16.18.1"),
            "the meta chain is independent of the item failure"
        );
        assert_eq!(state.item_rows, None, "a failed load keeps no rows");
        // A malformed response is an error state too, not a partial load.
        let backend = FakeBackend::new(Ok(serde_json::json!([])), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        assert!(matches!(&state.borrow().items, CatalogState::Error(_)));
    }

    #[test]
    fn a_newer_load_discards_the_stale_responses() {
        let backend = DeferredBackend {
            park_first: Cell::new(true),
            answers: HashMap::from([
                // The parked de_DE load: both of its responses lose.
                (
                    ("de_DE".to_owned(), "get_item_db"),
                    Ok(serde_json::json!({ "3074": { "name": "DE-Hydra", "gold": 1 } })),
                ),
                (
                    ("de_DE".to_owned(), "get_static_meta"),
                    Ok(
                        serde_json::json!({ "version": "de-patch", "champions": {}, "runes": {}, "spells": {} }),
                    ),
                ),
                // The overtaking en_US load: both of its responses win.
                (
                    ("en_US".to_owned(), "get_item_db"),
                    Ok(serde_json::json!({ "3074": { "name": "EN-Hydra", "gold": 1 } })),
                ),
                (
                    ("en_US".to_owned(), "get_static_meta"),
                    Ok(
                        serde_json::json!({ "version": "en-patch", "champions": {}, "runes": {}, "spells": {} }),
                    ),
                ),
            ]),
            calls: std::cell::RefCell::new(Vec::new()),
        };
        let state = RefCell::new(StaticDataState::default());

        // The de_DE load parks inside its item invoke.
        let moved = clock();
        let mut stale = std::pin::pin!(reload(&state, &backend, &moved, "de_DE"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            stale.as_mut().poll(&mut cx).is_pending(),
            "the first load parks mid-flight"
        );

        // A newer load for another language starts and finishes: the sequence
        // moves on, so the parked responses may no longer render.
        wait_immediate(reload(&state, &backend, &moved, "en_US"));
        wait_immediate(stale);
        let state = state.borrow().clone();

        let CatalogState::Ready(items) = &state.items else {
            panic!("the item chain is ready: {:?}", state.items);
        };
        assert_eq!(items[&3074].name, "EN-Hydra", "the stale de_DE table lost");
        assert_eq!(
            state
                .item_rows
                .as_ref()
                .map(|rows| rows["3074"]["name"].clone()),
            Some(serde_json::json!("EN-Hydra")),
            "the rows belong to the winning table"
        );
        let CatalogState::Ready(meta) = &state.meta else {
            panic!("the meta chain is ready: {:?}", state.meta);
        };
        assert_eq!(meta.version, "en-patch", "the stale de_DE meta lost");
        // Both loads ran both commands; only the newest load applied.
        let recorded = backend.calls.borrow();
        let calls: Vec<(&str, &str)> = recorded
            .iter()
            .map(|(command, locale)| (command.as_str(), locale.as_str()))
            .collect();
        assert_eq!(
            calls,
            [
                ("get_item_db", "de_DE"),
                ("get_item_db", "en_US"),
                ("get_static_meta", "en_US"),
                ("get_static_meta", "de_DE"),
            ]
        );
    }

    #[test]
    fn a_stale_error_never_overwrites_the_newer_catalogs() {
        // The parked de_DE load fails on both commands; the overtaking en_US
        // load succeeds. The late errors must leave the ready state alone.
        let backend = DeferredBackend {
            park_first: Cell::new(true),
            answers: HashMap::from([
                (
                    ("de_DE".to_owned(), "get_item_db"),
                    Err("item timeout".to_owned()),
                ),
                (
                    ("de_DE".to_owned(), "get_static_meta"),
                    Err("meta timeout".to_owned()),
                ),
                (
                    ("en_US".to_owned(), "get_item_db"),
                    Ok(serde_json::json!({ "3074": { "name": "EN-Hydra", "gold": 1 } })),
                ),
                (
                    ("en_US".to_owned(), "get_static_meta"),
                    Ok(
                        serde_json::json!({ "version": "en-patch", "champions": {}, "runes": {}, "spells": {} }),
                    ),
                ),
            ]),
            calls: std::cell::RefCell::new(Vec::new()),
        };
        let state = RefCell::new(StaticDataState::default());

        let moved = clock();
        let mut stale = std::pin::pin!(reload(&state, &backend, &moved, "de_DE"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(stale.as_mut().poll(&mut cx).is_pending());
        wait_immediate(reload(&state, &backend, &moved, "en_US"));
        wait_immediate(stale);

        let state = state.borrow().clone();
        assert!(
            matches!(&state.items, CatalogState::Ready(items) if items[&3074].name == "EN-Hydra"),
            "the stale item error must not replace the newer table: {:?}",
            state.items
        );
        assert!(
            matches!(&state.meta, CatalogState::Ready(meta) if meta.version == "en-patch"),
            "the stale meta error must not replace the newer meta: {:?}",
            state.meta
        );
        // Both stale requests really ran and failed after the newer load.
        let recorded = backend.calls.borrow();
        assert_eq!(
            recorded
                .iter()
                .filter(|(_, locale)| locale == "de_DE")
                .count(),
            2
        );
    }

    /// Starts a full load and returns the number both halves carry.
    fn start_load(state: &mut StaticDataState, locale: &str) -> u64 {
        let start = state.start(locale, 0);
        let chain = start.meta.began.expect("the load began a meta load");
        assert_eq!(start.items, chain, "both chains count the same loads here");
        chain
    }

    #[test]
    fn a_stale_error_leaves_a_still_loading_chain_loading() {
        let mut state = StaticDataState::default();
        let older = start_load(&mut state, "de_DE");
        let newer = start_load(&mut state, "es_ES");
        assert!(!state.apply_items(older, Err("item timeout".to_owned())));
        assert!(!state.apply_meta(older, Err("meta timeout".to_owned()), 0));
        assert_eq!(state.items, CatalogState::Loading);
        assert_eq!(state.meta, CatalogState::Loading);
        // The newest load's own error does land.
        assert!(state.apply_items(newer, Err("item down".to_owned())));
        assert_eq!(state.items, CatalogState::Error("item down".to_owned()));
        assert_eq!(state.meta, CatalogState::Loading);
    }

    #[test]
    fn stale_applies_are_rejected_and_current_ones_accepted() {
        let mut state = StaticDataState::default();
        let first = start_load(&mut state, "de_DE");
        let second = start_load(&mut state, "es_ES");
        assert!(
            !state.apply_items(first, Ok(BTreeMap::new())),
            "a response of the older chain is discarded"
        );
        assert_eq!(state.items, CatalogState::Loading, "nothing applied");
        assert!(
            state.apply_items(second, Ok(BTreeMap::new())),
            "the newest chain applies"
        );
        assert_eq!(state.items, CatalogState::Ready(BTreeMap::new()));
        // A number the counter never issued can never pass.
        assert!(!state.apply_meta(999, Ok(StaticMeta::default()), 0));
    }

    /// Answers the item DB always, the meta from a queue (one answer per
    /// call), and can park the first meta call so a newer load overtakes it.
    struct MetaScript {
        meta_answers: RefCell<std::collections::VecDeque<Result<Value, String>>>,
        park_first_meta: Cell<bool>,
        calls: RefCell<Vec<(String, String)>>,
    }

    impl MetaScript {
        fn new(answers: impl IntoIterator<Item = Result<Value, String>>) -> Self {
            Self {
                meta_answers: RefCell::new(answers.into_iter().collect()),
                park_first_meta: Cell::new(false),
                calls: RefCell::new(Vec::new()),
            }
        }

        fn count(&self, command: &str) -> usize {
            self.calls
                .borrow()
                .iter()
                .filter(|(name, _)| name == command)
                .count()
        }
    }

    impl Backend for MetaScript {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            let locale = args["locale"].as_str().unwrap_or_default().to_owned();
            self.calls
                .borrow_mut()
                .push((cmd.as_str().to_owned(), locale));
            match cmd {
                CommandName::GetItemDb => Ok(backend_items()),
                CommandName::GetStaticMeta => {
                    let answer = self
                        .meta_answers
                        .borrow_mut()
                        .pop_front()
                        .expect("a prepared meta answer");
                    if self.park_first_meta.replace(false) {
                        park_once().await;
                    }
                    answer
                }
                _ => Err(format!("unexpected command {cmd:?}")),
            }
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    fn meta_of(version: &str) -> Value {
        let mut meta = backend_meta();
        meta["version"] = serde_json::json!(version);
        meta
    }

    #[test]
    fn a_failed_meta_stays_failed_inside_the_lock_and_restarts_once_it_is_over() {
        let backend = MetaScript::new([Err("CDN down".to_owned()), Ok(meta_of("16.18.1"))]);
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        clock.0.set(5_000);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        assert_eq!(
            state.borrow().meta,
            CatalogState::Error("CDN down".to_owned())
        );

        // Inside the lock the ask fails at once and starts nothing.
        for now in [5_000, 5_000 + FAILURE_LOCK_MS - 1] {
            let open = state.borrow_mut().open_meta("de_DE", now);
            assert_eq!(
                open.start,
                MetaStart::Failed("CDN down".to_owned()),
                "{now}"
            );
            assert_eq!(open.began, None, "{now}");
            assert_eq!(
                state.borrow().meta,
                CatalogState::Error("CDN down".to_owned()),
                "{now}: the failed state is untouched"
            );
        }
        assert_eq!(backend.count("get_static_meta"), 1, "no request went out");

        // Once the lock is over the ask starts the load itself, before any
        // request is polled, and the surface is bound to it.
        let open = state
            .borrow_mut()
            .open_meta("de_DE", 5_000 + FAILURE_LOCK_MS);
        let seq = open.began.expect("the ask began a new load");
        assert_eq!(open.start, MetaStart::Chain(seq));
        assert_eq!(state.borrow().meta, CatalogState::Loading);
        assert_eq!(
            state.borrow().meta_ask("de_DE", 5_000 + FAILURE_LOCK_MS),
            MetaAsk::Join(seq),
            "the next surface joins that load"
        );

        clock.0.set(5_000 + FAILURE_LOCK_MS + 20);
        wait_immediate(run_meta_chain(&state, &backend, &clock, "de_DE", seq));
        let state = state.into_inner();
        assert!(
            matches!(&state.meta, CatalogState::Ready(meta) if meta.version == "16.18.1"),
            "the restarted load delivers the table's champion names: {:?}",
            state.meta
        );
        assert_eq!(state.meta_outcome(seq), Some(Ok(())));
        assert!(
            matches!(state.items, CatalogState::Ready(_)),
            "the item chain was never restarted"
        );
        assert_eq!(backend.count("get_item_db"), 1);
        assert_eq!(backend.count("get_static_meta"), 2);
        assert!(
            backend
                .calls
                .borrow()
                .iter()
                .all(|(_, locale)| locale == "de_DE"),
            "the restart asks for the locale of the failed load"
        );
    }

    #[test]
    fn the_lock_counts_from_the_moment_the_failure_arrived() {
        let backend = MetaScript::new([Err("CDN down".to_owned())]);
        backend.park_first_meta.set(true);
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        // The invoke is held while the clock runs: the failure arrives at 12_000.
        let seq = start_load(&mut state.borrow_mut(), "de_DE");
        let mut run = std::pin::pin!(run_meta_chain(&state, &backend, &clock, "de_DE", seq));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(run.as_mut().poll(&mut cx).is_pending());
        clock.0.set(12_000);
        wait_immediate(run);
        assert_eq!(
            state
                .borrow()
                .meta_ask("de_DE", 12_000 + FAILURE_LOCK_MS - 1),
            MetaAsk::Refused("CDN down".to_owned())
        );
        assert_eq!(
            state.borrow().meta_ask("de_DE", 12_000 + FAILURE_LOCK_MS),
            MetaAsk::Begin
        );
    }

    #[test]
    fn a_loading_or_ready_meta_is_joined_or_met_never_restarted() {
        let backend = MetaScript::new([Ok(meta_of("16.18.1"))]);
        let state = RefCell::new(StaticDataState::default());
        // Before the first load the first load is joined; nothing starts.
        let open = state.borrow_mut().open_meta("en_US", 0);
        assert_eq!(open.start, MetaStart::Chain(1));
        assert_eq!(open.began, None);
        assert_eq!(backend.count("get_static_meta"), 0);
        // Ready, however long ago: met, nothing restarts.
        wait_immediate(reload(&state, &backend, &clock(), "en_US"));
        let open = state.borrow_mut().open_meta("en_US", 10 * FAILURE_LOCK_MS);
        assert_eq!(open.start, MetaStart::Loaded);
        assert_eq!(open.began, None);
        assert_eq!(backend.count("get_static_meta"), 1);
    }

    #[test]
    fn a_restart_that_a_newer_load_overtakes_cannot_replace_it() {
        for stale_answer in [Ok(meta_of("old-patch")), Err("late failure".to_owned())] {
            // Call order: the failing first load, the parked restart, the newer load.
            let backend = MetaScript::new([
                Err("CDN down".to_owned()),
                stale_answer.clone(),
                Ok(meta_of("new-patch")),
            ]);
            let clock = TestClock::default();
            let state = RefCell::new(StaticDataState::default());
            wait_immediate(reload(&state, &backend, &clock, "de_DE"));

            let seq = state
                .borrow_mut()
                .open_meta("de_DE", FAILURE_LOCK_MS)
                .began
                .expect("the lock is over");
            backend.park_first_meta.set(true);
            let mut restart =
                std::pin::pin!(run_meta_chain(&state, &backend, &clock, "de_DE", seq));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(
                restart.as_mut().poll(&mut cx).is_pending(),
                "the restart parks"
            );
            assert_eq!(state.borrow().meta, CatalogState::Loading);

            // A language switch starts a full reload before the restart answers.
            wait_immediate(reload(&state, &backend, &clock, "en_US"));
            assert_eq!(
                state.borrow().meta_outcome(seq),
                None,
                "the restart has not answered, so it is not done"
            );
            wait_immediate(restart);
            assert!(
                matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.version == "new-patch"),
                "the overtaken restart ({stale_answer:?}) must not replace the newer meta: {:?}",
                state.borrow().meta
            );
            assert_eq!(
                state.borrow().meta_outcome(seq),
                Some(Ok(())),
                "it is done once its answer is in, as success"
            );
        }
    }

    #[test]
    fn an_overtaken_load_is_met_only_when_its_held_answer_arrives() {
        for held in [
            Ok(
                serde_json::json!({ "version": "de-patch", "champions": {}, "runes": {}, "spells": {} }),
            ),
            Err("meta timeout".to_owned()),
        ] {
            let backend = DeferredBackend {
                park_first: Cell::new(true),
                answers: HashMap::from([
                    (
                        ("de_DE".to_owned(), "get_item_db"),
                        Ok(serde_json::json!({ "3074": { "name": "DE-Hydra", "gold": 1 } })),
                    ),
                    (("de_DE".to_owned(), "get_static_meta"), held.clone()),
                    (
                        ("en_US".to_owned(), "get_item_db"),
                        Ok(serde_json::json!({ "3074": { "name": "EN-Hydra", "gold": 1 } })),
                    ),
                    (
                        ("en_US".to_owned(), "get_static_meta"),
                        Ok(
                            serde_json::json!({ "version": "en-patch", "champions": {}, "runes": {}, "spells": {} }),
                        ),
                    ),
                ]),
                calls: std::cell::RefCell::new(Vec::new()),
            };
            let state = RefCell::new(StaticDataState::default());
            let moved = clock();
            let mut stale = std::pin::pin!(reload(&state, &backend, &moved, "de_DE"));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(
                stale.as_mut().poll(&mut cx).is_pending(),
                "the de_DE load is held"
            );

            // The language switch loads and finishes while the old load is held.
            wait_immediate(reload(&state, &backend, &moved, "en_US"));
            assert!(matches!(&state.borrow().meta, CatalogState::Ready(_)));
            assert_eq!(
                state.borrow().meta_outcome(1),
                None,
                "the held load has not completed: a newer one finishing is no completion"
            );

            wait_immediate(stale);
            assert_eq!(
                state.borrow().meta_outcome(1),
                Some(Ok(())),
                "{held:?}: it resolves when its own answer is in"
            );
            assert!(
                matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.version == "en-patch"),
                "the held answer ({held:?}) never replaces the newer meta"
            );
        }
    }

    #[test]
    fn back_to_a_failed_language_inside_its_lock_sends_no_request_while_the_other_one_is_held() {
        // A fails, B is held in its meta request, and the language goes back
        // to A before the minute is over.
        let backend = MetaScript::new([Err("CDN down".to_owned()), Ok(meta_of("b-patch"))]);
        let clock = TestClock::default();
        let state = RefCell::new(StaticDataState::default());
        clock.0.set(1_000);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        backend.park_first_meta.set(true);
        let mut held_b = std::pin::pin!(reload(&state, &backend, &clock, "es_ES"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(held_b.as_mut().poll(&mut cx).is_pending());
        assert_eq!(backend.count("get_static_meta"), 2);

        clock.0.set(1_000 + FAILURE_LOCK_MS - 1);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        assert_eq!(
            backend.count("get_static_meta"),
            2,
            "no third meta request: A is locked"
        );
        assert_eq!(
            state.borrow().meta,
            CatalogState::Error("CDN down".to_owned()),
            "the language shows the failure at once"
        );
        // A surface that asks now is refused too, and B's late answer changes
        // nothing: B is not the requested language any more.
        assert_eq!(
            state.borrow_mut().open_meta("de_DE", clock.0.get()).start,
            MetaStart::Failed("CDN down".to_owned())
        );
        wait_immediate(held_b);
        assert_eq!(
            state.borrow().meta,
            CatalogState::Error("CDN down".to_owned())
        );
        assert_eq!(state.borrow().meta_outcome(2), Some(Ok(())));

        // The lock is over: the same request starts the load itself.
        clock.0.set(1_000 + FAILURE_LOCK_MS);
        let backend = MetaScript::new([Ok(meta_of("a-patch"))]);
        wait_immediate(reload(&state, &backend, &clock, "de_DE"));
        assert!(
            matches!(&state.borrow().meta, CatalogState::Ready(meta) if meta.version == "a-patch")
        );
        assert_eq!(backend.count("get_static_meta"), 1);
    }

    #[test]
    fn the_original_load_of_a_repeated_language_tells_its_own_result_and_the_newest_one_installs() {
        let mut state = StaticDataState::default();
        let first = start_load(&mut state, "de_DE");
        assert_eq!(
            state.open_meta("de_DE", 0).start,
            MetaStart::Chain(first),
            "a surface joins the first load"
        );
        let second = start_load(&mut state, "es_ES");
        let third = start_load(&mut state, "de_DE");
        assert_eq!((first, second, third), (1, 2, 3));

        // The first load fails while the requested language is de_DE again:
        // its surface hears the failure, the catalog state stays with the
        // third load.
        assert!(!state.apply_meta(first, Err("CDN down".to_owned()), 10));
        assert_eq!(state.meta_outcome(first), Some(Err("CDN down".to_owned())));
        assert_eq!(state.meta, CatalogState::Loading);
        // B was overtaken whatever it got.
        assert!(!state.apply_meta(second, Err("b down".to_owned()), 11));
        assert_eq!(state.meta_outcome(second), Some(Ok(())));
        // A request now joins the running third load, the lock notwithstanding.
        assert_eq!(state.meta_ask("de_DE", 12), MetaAsk::Join(third));
        assert!(state.apply_meta(third, Ok(StaticMeta::default()), 13));
        assert!(matches!(state.meta, CatalogState::Ready(_)));
    }

    #[test]
    fn a_surface_asking_for_the_names_starts_on_the_state_of_the_meta_chain() {
        let mut state = StaticDataState::default();
        let now = 1_000;
        assert_eq!(
            state.meta_ask("de_DE", now),
            MetaAsk::Join(1),
            "before the first load the first load is joined"
        );
        assert_eq!(state.peek_meta("de_DE", now), Some(MetaStart::Chain(1)));
        let first = start_load(&mut state, "de_DE");
        assert_eq!(state.meta_ask("de_DE", now), MetaAsk::Join(first));
        state.apply_meta(first, Ok(StaticMeta::default()), now);
        assert_eq!(state.meta_ask("de_DE", now), MetaAsk::Loaded);

        let reload = start_load(&mut state, "es_ES");
        assert_ne!(reload, first);
        assert_eq!(state.meta_ask("es_ES", now), MetaAsk::Join(reload));
        state.apply_meta(reload, Err("CDN down".to_owned()), now);
        assert_eq!(
            state.meta_ask("es_ES", now),
            MetaAsk::Refused("CDN down".to_owned()),
            "a failed language fails the surface while the lock is on"
        );
        assert_eq!(
            state.meta_ask("es_ES", now + FAILURE_LOCK_MS),
            MetaAsk::Begin,
            "and starts over once it is over"
        );
        // Looking is no starting: the state did not move.
        assert_eq!(state.meta, CatalogState::Error("CDN down".to_owned()));
        assert_eq!(
            state.peek_meta("es_ES", now),
            Some(MetaStart::Failed("CDN down".to_owned())),
            "a request that changes nothing needs no write"
        );
        assert_eq!(
            state.peek_meta("es_ES", now + FAILURE_LOCK_MS),
            None,
            "a request that begins a load does"
        );
        assert_eq!(
            state.peek_meta("de_DE", now),
            None,
            "another language than the requested one changes the request"
        );

        let restart = state
            .open_meta("es_ES", now + FAILURE_LOCK_MS)
            .began
            .expect("the ask restarts the chain");
        assert_eq!(
            state.meta_ask("es_ES", now + FAILURE_LOCK_MS),
            MetaAsk::Join(restart),
            "the restart is a chain of its own, joined right away"
        );
    }

    #[test]
    fn a_refusal_still_moves_the_requested_language_so_it_is_not_a_read() {
        let mut state = StaticDataState::default();
        let failed = start_load(&mut state, "de_DE");
        state.apply_meta(failed, Err("CDN down".to_owned()), 10);
        start_load(&mut state, "es_ES");
        // The de_DE request would be refused, yet it makes de_DE the requested
        // language: the held es_ES load is overtaken by it.
        assert_eq!(
            state.meta_ask("de_DE", 11),
            MetaAsk::Refused("CDN down".to_owned())
        );
        assert_eq!(state.peek_meta("de_DE", 11), None);
        assert_eq!(
            state.open_meta("de_DE", 11).start,
            MetaStart::Failed("CDN down".to_owned())
        );
        assert_eq!(
            state.peek_meta("de_DE", 11),
            Some(MetaStart::Failed("CDN down".to_owned())),
            "now it is the requested language and asking changes nothing"
        );
    }

    #[test]
    fn a_meta_chain_tells_its_own_outcome_to_the_surface_that_joined_it() {
        let mut state = StaticDataState::default();
        let first = start_load(&mut state, "de_DE");
        assert_eq!(state.meta_outcome(first), None, "still running");
        state.apply_meta(first, Err("CDN down".to_owned()), 0);
        assert_eq!(state.meta_outcome(first), Some(Err("CDN down".to_owned())));

        // The next load starts and even ends before anybody looked: the
        // failure is still told, the new load has no outcome until it ends.
        let second = start_load(&mut state, "es_ES");
        assert_eq!(state.meta_outcome(first), Some(Err("CDN down".to_owned())));
        assert_eq!(state.meta_outcome(second), None);
        state.apply_meta(second, Ok(StaticMeta::default()), 1);
        assert_eq!(state.meta_outcome(second), Some(Ok(())));
        assert_eq!(state.meta_outcome(first), Some(Err("CDN down".to_owned())));
    }

    #[test]
    fn a_chain_that_a_newer_one_overtook_is_met_only_when_it_really_completes() {
        let mut state = StaticDataState::default();
        let old = start_load(&mut state, "de_DE");
        let new = start_load(&mut state, "es_ES");
        assert_eq!(
            state.meta_outcome(old),
            None,
            "the old load still runs, a newer one starting does not finish it"
        );
        assert_eq!(state.meta_outcome(new), None);
        // Its answer is discarded, its completion is told: the old `loadMeta`
        // resolves, whatever the answer was.
        assert!(!state.apply_meta(old, Err("late failure".to_owned()), 0));
        assert_eq!(state.meta_outcome(old), Some(Ok(())));
        assert_eq!(state.meta, CatalogState::Loading, "the content is dropped");
    }

    #[test]
    fn desired_locale_prefers_the_event_then_the_stored_key() {
        assert_eq!(desired_locale(Some("de_DE"), None), "de_DE");
        assert_eq!(desired_locale(None, Some("de_DE")), "de_DE");
        assert_eq!(desired_locale(Some("de_DE"), Some("en_US")), "de_DE");
        assert_eq!(desired_locale(Some(""), Some("de_DE")), "de_DE");
        assert_eq!(desired_locale(None, None), "");
        assert_eq!(desired_locale(Some(""), Some("")), "");
    }
}
