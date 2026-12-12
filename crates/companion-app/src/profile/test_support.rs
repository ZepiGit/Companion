//! The scripted backend and the fake host the load chains of the profile tab
//! are tested against: the answers of `get_profile` & co. arrive in the order
//! the script holds them, a parked answer resolves only when the test polls
//! again — so a test can let a newer chain overtake an older one and check
//! that the old answer, `Ok` or `Err`, never renders.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::Future;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use companion_core::assets_url::{Assets, ChampionAsset};
use companion_core::prefs::PrefStore;
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use dioxus::prelude::*;
use futures_util::stream::Stream;
use serde_json::Value;

use super::collection_state::{CollectionState, WardImages};
use super::history::state::HistoryState;
use super::state::{ProfileHost, ProfileState, Shown};
use crate::data::StoreAccess;

pub(super) const NOW: i64 = 1_750_050_000_000;

/// The one Ahri skin both the collection and the lifecycle tests load.
pub(super) fn ahri_page() -> Value {
    serde_json::json!({ "skins": [
        { "skinId": 103014, "championId": 103, "num": 14, "name": "Star Guardian Ahri", "rarity": "epic" }
    ] })
}

/// The recorded answers of the running JS for the match history.
const HISTORY_GOLDEN: &str =
    include_str!("../../../companion-core/tests/golden/profile_history.json");

/// The match-history golden file, parsed once per test binary.
pub(super) fn history_golden() -> &'static Value {
    static FILE: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
        serde_json::from_str(HISTORY_GOLDEN).expect("the golden file parses")
    });
    &FILE
}

/// The recorded case `id` of the match-history golden file.
pub(super) fn history_golden_case(id: &str) -> &'static Value {
    history_golden()["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("the golden file records `{id}`"))
}

/// One scripted answer; a parked one stays pending for exactly one poll.
pub(super) enum Answer {
    Now(Result<Value, String>),
    Parked(Result<Value, String>),
}

/// Answers every command from its own queue and records the calls.
#[derive(Default)]
pub(super) struct Script {
    answers: RefCell<HashMap<&'static str, VecDeque<Answer>>>,
    pub(super) calls: RefCell<Vec<(String, Value)>>,
}

impl Script {
    pub(super) fn answer(self, command: &'static str, answers: Vec<Answer>) -> Self {
        self.answers.borrow_mut().insert(command, answers.into());
        self
    }

    pub(super) fn calls_of(&self, command: &str) -> Vec<Value> {
        self.calls
            .borrow()
            .iter()
            .filter(|(name, _)| name == command)
            .map(|(_, args)| args.clone())
            .collect()
    }
}

impl Backend for Script {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        self.calls
            .borrow_mut()
            .push((cmd.as_str().to_owned(), args));
        let next = self
            .answers
            .borrow_mut()
            .get_mut(cmd.as_str())
            .and_then(VecDeque::pop_front);
        match next {
            Some(Answer::Now(result)) => result,
            Some(Answer::Parked(result)) => {
                park_once().await;
                result
            }
            None => Err(format!("no scripted answer for {}", cmd.as_str())),
        }
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        futures_util::stream::empty()
    }
}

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

/// Drives a future whose awaits all resolve within a few polls.
pub(super) fn wait_immediate<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

pub(super) struct FakeHost {
    pub(super) state: RefCell<ProfileState>,
    pub(super) history: RefCell<HistoryState>,
    pub(super) collection: RefCell<CollectionState>,
    pub(super) wards: RefCell<WardImages>,
    /// The catalog the next render builds its image sources from.
    pub(super) assets: RefCell<Rc<Assets>>,
    pub(super) prefs: RefCell<PrefStore>,
    pub(super) details: RefCell<Vec<Shown>>,
    pub(super) tab_shown: Cell<u32>,
}

impl FakeHost {
    pub(super) fn new() -> Self {
        Self::with_storage(&[])
    }

    pub(super) fn with_storage(entries: &[(&str, String)]) -> Self {
        let snapshot: BTreeMap<String, String> = entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect();
        Self {
            state: RefCell::new(ProfileState::default()),
            history: RefCell::new(HistoryState::default()),
            collection: RefCell::new(CollectionState::default()),
            wards: RefCell::new(WardImages::default()),
            assets: RefCell::new(Rc::new(Assets::default())),
            prefs: RefCell::new(PrefStore::with_snapshot("main", snapshot)),
            details: RefCell::new(Vec::new()),
            tab_shown: Cell::new(0),
        }
    }

    pub(super) fn stored(&self, key: &str) -> Option<String> {
        self.prefs.borrow().get(key).map(str::to_owned)
    }

    pub(super) fn started(&self) -> Vec<Shown> {
        self.details.borrow().clone()
    }
}

impl ProfileHost for FakeHost {
    fn with_state<R>(&self, apply: impl FnOnce(&mut ProfileState) -> R) -> R {
        apply(&mut self.state.borrow_mut())
    }

    fn with_history<R>(&self, apply: impl FnOnce(&mut HistoryState) -> R) -> R {
        apply(&mut self.history.borrow_mut())
    }

    fn with_collection<R>(&self, apply: impl FnOnce(&mut CollectionState) -> R) -> R {
        apply(&mut self.collection.borrow_mut())
    }

    fn with_wards<R>(&self, apply: impl FnOnce(&mut WardImages) -> R) -> R {
        apply(&mut self.wards.borrow_mut())
    }

    fn live_assets(&self) -> Rc<Assets> {
        self.assets.borrow().clone()
    }

    fn with_store<R>(&self, apply: impl FnOnce(&mut StoreAccess<'_>) -> R) -> R {
        let mut prefs = self.prefs.borrow_mut();
        let mut access = StoreAccess::new(&mut prefs);
        apply(&mut access)
    }

    fn now_ms(&self) -> i64 {
        NOW
    }

    fn start_details(&self, shown: Shown) {
        self.details.borrow_mut().push(shown);
    }

    fn show_profile_tab(&self) {
        self.tab_shown.set(self.tab_shown.get() + 1);
    }
}

pub(super) fn ok(value: Value) -> Answer {
    Answer::Now(Ok(value))
}

pub(super) fn err(message: &str) -> Answer {
    Answer::Now(Err(message.to_owned()))
}

/// 2026-01-01 00:30 UTC: still 31 December 2025 in Los Angeles.
pub(super) const NEW_YEAR_UTC_MS: i64 = 1_767_227_400_000;

/// A champion asset whose slug is also its name, as the profile fixtures
/// that only need an icon source build it.
pub(super) fn champion(slug: &str) -> ChampionAsset {
    ChampionAsset {
        slug: slug.to_owned(),
        name: slug.to_owned(),
        title: String::new(),
        abilities: BTreeMap::new(),
    }
}

/// Renders a component to its SSR HTML in a fresh virtual DOM.
pub(super) fn render<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let mut dom = VirtualDom::new_with_props(move |_| component(), ());
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// How often `needle` occurs in the rendered page.
pub(super) fn count(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

/// Where `needle` sits in the rendered page; a page without it fails here,
/// at the line that asked, instead of at the comparison that follows.
pub(super) fn position(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is rendered: {html}"))
}

/// The start tag that carries `needle`.
pub(super) fn element_of<'a>(html: &'a str, needle: &str) -> &'a str {
    let at = position(html, needle);
    let start = html[..at].rfind('<').unwrap_or(0);
    let end = html[at..].find('>').map_or(html.len(), |end| at + end + 1);
    &html[start..end]
}
