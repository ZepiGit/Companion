//! The static catalogs: `get_item_db` and `get_static_meta` at boot and on
//! every language switch (`ui/main.js` `listen("locale")` →
//! `LolData.setLocale`). Both chains share one sequence counter — only the
//! newest load's responses render — and each chain shows the three states
//! loading, error and ready (`itemStatus`/`metaStatus` of ui/shared.js).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::assets_url::{parse_item_db, Assets, ItemEntry, StaticMeta};
use companion_core::prefs::keys as PrefKeys;
use companion_core::sequence::LoadSequence;
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::state::{AppBackend, AppState};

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
    seq: LoadSequence,
    pub items: CatalogState<BTreeMap<i64, ItemEntry>>,
    pub meta: CatalogState<StaticMeta>,
    /// The `get_item_db` response behind `items`, as received. The narrow
    /// `ItemEntry` rows serve the URL builders; tabs that apply the item
    /// rules (availability, shop search, imports) build their table from the
    /// full rows.
    pub item_rows: Option<Value>,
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
    /// Starts both chains: bumps the sequence and flips both states to
    /// Loading. The returned number is what the in-flight responses carry.
    pub fn start(&mut self) -> u64 {
        self.items = CatalogState::Loading;
        self.meta = CatalogState::Loading;
        self.seq.begin()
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
        self.items = result.map_or_else(CatalogState::Error, CatalogState::Ready);
        true
    }

    /// Applies a finished meta response, same contract as [`Self::apply_items`].
    pub fn apply_meta(&mut self, seq: u64, result: Result<StaticMeta, String>) -> bool {
        if !self.seq.is_current(seq) {
            return false;
        }
        self.meta = result.map_or_else(CatalogState::Error, CatalogState::Ready);
        true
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

/// One load of both catalogs for `locale`: start, invoke, apply — each apply
/// only while the sequence stays current (`ui/main.js` `const seq = ++recSeq`
/// and the `_metaDesiredKey` guards of ui/shared.js).
pub async fn reload(cell: &impl StateCell, backend: &impl Backend, locale: &str) {
    let seq = cell.with_state(StaticDataState::start);
    let args = json!({ "locale": locale });
    let item_db = backend.invoke(CommandName::GetItemDb, args.clone()).await;
    let parsed = parse_item_db_result(&item_db);
    cell.with_state(|state| {
        // The rows follow the parsed table: a failed load clears them with
        // it, a stale answer changes neither.
        if state.apply_items(seq, parsed) {
            state.item_rows = item_db.ok();
        }
    });
    let meta = backend.invoke(CommandName::GetStaticMeta, args).await;
    let parsed = parse_static_meta_result(meta);
    cell.with_state(|state| state.apply_meta(seq, parsed));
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

    async fn reload(&self, locale: &str) {
        reload(&self.state, self.backend.as_ref(), locale).await;
        self.publish_loaded_hook(locale).await;
    }

    /// The web-build test hook the next-suite specs read: the old UI exposes
    /// `LolData` as a window global; the Dioxus build publishes the loaded
    /// item count, the patch and the locale of the finished load instead. A
    /// load that is no longer the newest request publishes nothing, so the
    /// hook never pairs an old locale with newer catalogs. Web build only: the
    /// desktop exe has no spec reading it, and SSR runs no tasks.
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
    use companion_ipc::AppEvent;
    use futures_util::stream::Stream;
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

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
        wait_immediate(reload(&state, &backend, "de_DE"));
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

    #[test]
    fn a_failed_command_shows_the_error_state_independently() {
        let backend = FakeBackend::new(Err("CDN HTTP 404".to_owned()), Ok(backend_meta()));
        let state = RefCell::new(StaticDataState::default());
        wait_immediate(reload(&state, &backend, "en_US"));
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
        wait_immediate(reload(&state, &backend, "en_US"));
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
        let mut stale = std::pin::pin!(reload(&state, &backend, "de_DE"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            stale.as_mut().poll(&mut cx).is_pending(),
            "the first load parks mid-flight"
        );

        // A newer load for another language starts and finishes: the sequence
        // moves on, so the parked responses may no longer render.
        wait_immediate(reload(&state, &backend, "en_US"));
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

        let mut stale = std::pin::pin!(reload(&state, &backend, "de_DE"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(stale.as_mut().poll(&mut cx).is_pending());
        wait_immediate(reload(&state, &backend, "en_US"));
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

    #[test]
    fn a_stale_error_leaves_a_still_loading_chain_loading() {
        let mut state = StaticDataState::default();
        let older = state.start();
        let newer = state.start();
        assert!(!state.apply_items(older, Err("item timeout".to_owned())));
        assert!(!state.apply_meta(older, Err("meta timeout".to_owned())));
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
        let first = state.start();
        let second = state.start();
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
        assert!(!state.apply_meta(999, Ok(StaticMeta::default())));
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
