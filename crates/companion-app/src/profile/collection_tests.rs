//! The load chains of the collection sub-tab against a scripted backend: the
//! phases of the page after every step of a recorded session, the calls it
//! makes, and what becomes of an answer that is overtaken, that arrives for a
//! page that left, or for a ward card that is gone. The sessions are the page
//! cases of the running JS (`tools/oracle/cases/profile_collection.mjs`), read
//! from its golden file; the rest is the behavior the identities add on top
//! (a stale answer is dropped, `Ok` and `Err` alike).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use companion_core::assets_url::{Assets, ChampionAsset};
use companion_core::profile_collection::{Category, Grouping};
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use futures_util::stream::Stream;
use serde_json::{json, Value};

use super::collection_state::{
    run_fetch, run_ward, Answer, CollectionState, Fetch, FetchKey, Finished, Phase, WardImages,
};
use super::state::ProfileHost;
use super::test_support::FakeHost;

const GOLDEN: &str = include_str!("../../../companion-core/tests/golden/profile_collection.json");
const DATA_URI: &str = "data:image/png;base64,iVBORw0KGgo=";

/// The recorded cases, parsed once.
fn golden_cases() -> &'static [Value] {
    static CASES: std::sync::OnceLock<Vec<Value>> = std::sync::OnceLock::new();
    CASES.get_or_init(|| {
        let file: Value = serde_json::from_str(GOLDEN).expect("the golden file parses");
        file["cases"].as_array().expect("cases").clone()
    })
}

/// The preview fixture the page cases run over.
fn preview_fixture() -> Value {
    golden_cases()
        .iter()
        .find(|case| case["id"] == "fixture-collection")
        .expect("the fixture")["result"]
        .clone()
}

/// A backend whose answers can be held back until the test releases them: a
/// held answer is how a case lets a newer request overtake an older one.
#[derive(Default)]
struct HoldBackend {
    calls: RefCell<Vec<(String, Value)>>,
    /// What each command answers (a missing entry is an error).
    answers: RefCell<std::collections::HashMap<&'static str, Result<Value, String>>>,
    holding: RefCell<HashSet<&'static str>>,
    released: Cell<u64>,
}

impl HoldBackend {
    fn answer(&self, command: &'static str, answer: Result<Value, String>) {
        self.answers.borrow_mut().insert(command, answer);
    }

    fn hold(&self, command: &'static str) {
        self.holding.borrow_mut().insert(command);
    }

    /// Answers every held request and stops holding.
    fn release(&self) {
        self.holding.borrow_mut().clear();
        self.released.set(self.released.get() + 1);
    }

    fn calls_of(&self, command: &str) -> Vec<Value> {
        self.calls
            .borrow()
            .iter()
            .filter(|(name, _)| name == command)
            .map(|(_, args)| args.clone())
            .collect()
    }
}

impl Backend for HoldBackend {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        let name = cmd.as_str();
        self.calls
            .borrow_mut()
            .push((name.to_owned(), args.clone()));
        let held = self.holding.borrow().contains(name);
        if held {
            let since = self.released.get();
            std::future::poll_fn(move |_| {
                if self.released.get() > since {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
        }
        let answer = self.answers.borrow().get(name).cloned();
        match (name, answer) {
            ("get_collection", Some(Ok(value))) => {
                // The catalog request answers with the catalog the case names.
                Ok(match args.get("catalog") {
                    Some(Value::Bool(true)) => self
                        .answers
                        .borrow()
                        .get("get_collection#catalog")
                        .cloned()
                        .unwrap_or(Ok(value))
                        .unwrap_or(Value::Null),
                    _ => value,
                })
            }
            (_, Some(answer)) => answer,
            (_, None) => Err(format!("no scripted answer for {name}")),
        }
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        futures_util::stream::empty()
    }
}

/// The chains the page started, polled by hand.
#[derive(Default)]
struct Chains {
    tasks: RefCell<Vec<Pin<Box<dyn Future<Output = ()>>>>>,
}

impl Chains {
    fn spawn(&self, chain: impl Future<Output = ()> + 'static) {
        self.tasks.borrow_mut().push(Box::pin(chain));
        self.poll();
    }

    /// Polls every chain until none makes progress.
    fn poll(&self) {
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            let mut tasks = std::mem::take(&mut *self.tasks.borrow_mut());
            let before = tasks.len();
            tasks.retain_mut(|task| task.as_mut().poll(&mut cx).is_pending());
            let finished = before - tasks.len();
            // New chains may have been spawned while polling.
            let mut added = std::mem::take(&mut *self.tasks.borrow_mut());
            tasks.append(&mut added);
            *self.tasks.borrow_mut() = tasks;
            if finished == 0 {
                break;
            }
        }
    }
}

/// A page session: the host, the backend and the chains over them.
struct Session {
    host: Rc<FakeHost>,
    backend: Rc<HoldBackend>,
    chains: Rc<Chains>,
}

impl Session {
    fn new() -> Self {
        Self {
            host: Rc::new(FakeHost::new()),
            backend: Rc::new(HoldBackend::default()),
            chains: Rc::new(Chains::default()),
        }
    }

    fn assets(&self) -> Rc<Assets> {
        self.host.live_assets()
    }

    /// The sub-tab opens: a new page and, when the cache cannot answer, its
    /// request.
    fn open(&self, puuid: Option<&str>) -> u64 {
        let assets = self.assets();
        let (page, fetch) = self
            .host
            .with_collection(|state| state.begin_page(puuid, assets));
        if let Some(fetch) = fetch {
            self.run(page, fetch);
        }
        page
    }

    fn run(&self, page: u64, fetch: Fetch) {
        let (host, backend) = (self.host.clone(), self.backend.clone());
        self.chains.spawn(async move {
            run_fetch(&*host, &*backend, page, fetch).await;
        });
    }

    fn leave(&self, page: u64) {
        self.host.with_collection(|state| state.end_page(page));
    }

    fn toggle_show_all(&self, page: u64) {
        let assets = self.assets();
        let fetch = self
            .host
            .with_collection(|state| state.toggle_show_all(page, assets));
        if let Some(fetch) = fetch {
            self.run(page, fetch);
        }
    }

    /// `"loading"`, `"unavailable"`, `"empty"`, `"ready"` or `"gone"`.
    fn phase(&self) -> &'static str {
        self.host.with_collection(|state| match state.page() {
            None => "gone",
            Some(page) => match page.phase {
                Phase::Loading => "loading",
                Phase::Unavailable => "unavailable",
                Phase::Empty => "empty",
                Phase::Ready(_) => "ready",
            },
        })
    }
}

/// The phase a recorded step shows.
fn recorded_phase(step: &Value) -> &'static str {
    if step.is_null() {
        return "gone";
    }
    if !step["rail"]["sum"].as_array().expect("sum").is_empty() {
        return "ready";
    }
    match step["content"]["cards"][0]["body"].as_str() {
        Some("profile.collection.loading") => "loading",
        Some("profile.collection.unavailable") => "unavailable",
        Some("profile.collection.empty") => "empty",
        other => panic!("an unknown card body {other:?}"),
    }
}

/// Replays one recorded page session over the chains and compares the phase
/// after every step and the `get_collection` calls with what the running JS
/// did.
fn replay(case: &Value) {
    let id = case["id"].as_str().expect("an id");
    let spec = &case["args"][1];
    let session = Session::new();
    let owned = match spec.get("owned") {
        None => Ok(preview_fixture()),
        Some(Value::Object(object)) if object.contains_key("reject") => {
            Err(object["reject"].as_str().expect("a reason").to_owned())
        }
        Some(value) => Ok(value.clone()),
    };
    // The answer to the catalog request: the preview fixture unless the case
    // names one.
    let catalog = match spec.get("catalog") {
        None => Ok(preview_fixture()),
        Some(Value::Object(object)) if object.contains_key("reject") => {
            Err(object["reject"].as_str().expect("a reason").to_owned())
        }
        Some(value) => Ok(value.clone()),
    };
    session.backend.answer("get_collection", owned);
    session.backend.answer("get_collection#catalog", catalog);
    for command in spec["hold"].as_array().into_iter().flatten() {
        if command == "get_collection" {
            session.backend.hold("get_collection");
        }
    }

    let puuid = spec["puuid"].as_str().map(str::to_owned);
    let mut page = session.open(puuid.as_deref());
    session.chains.poll();
    let steps = case["result"]["steps"].as_array().expect("steps");
    assert_eq!(
        session.phase(),
        recorded_phase(&steps[0]),
        "{id}: the page after it opened"
    );
    for (index, action) in spec["actions"].as_array().into_iter().flatten().enumerate() {
        match action["op"].as_str().expect("an op") {
            "leave" => session.leave(page),
            "reopen" => page = session.open(action["puuid"].as_str()),
            "release" => session.backend.release(),
            "click" if action["sel"] == ".col-switch" => session.toggle_show_all(page),
            _ => {}
        }
        session.chains.poll();
        assert_eq!(
            session.phase(),
            recorded_phase(&steps[index + 1]),
            "{id}: the page after {action}"
        );
    }
    let recorded_calls: Vec<Value> = case["result"]["calls"]
        .as_array()
        .expect("calls")
        .iter()
        .filter(|call| call["command"] == "get_collection")
        .map(|call| call["args"].clone())
        .collect();
    assert_eq!(
        session.backend.calls_of("get_collection"),
        recorded_calls,
        "{id}: the requests the page made"
    );
}

#[test]
fn the_phases_and_requests_of_every_recorded_session_match_the_running_js() {
    let mut checked = 0;
    for case in golden_cases() {
        if case["args"][0] != "page" {
            continue;
        }
        replay(case);
        checked += 1;
    }
    assert!(
        checked >= 85,
        "the golden file records the sessions: {checked}"
    );
}

fn ahri_page() -> Value {
    json!({ "skins": [{ "skinId": 103014, "championId": 103, "num": 14, "name": "Star Guardian Ahri", "rarity": "epic" }] })
}

#[test]
fn an_older_answer_never_replaces_a_newer_one_ok_or_err() {
    // Two requests of one key; the newer answers first, the older one late.
    for (older, label) in [
        (Ok(json!({ "icons": [1, 2, 3] })), "a late Ok"),
        (Err("late failure".to_owned()), "a late Err"),
    ] {
        let mut state = CollectionState::default();
        let assets = Rc::new(Assets::default());
        let (first, a) = state.begin_page(None, assets.clone());
        let a = a.expect("a request");
        state.end_page(first);
        let (second, b) = state.begin_page(None, assets.clone());
        let b = b.expect("a request");
        assert_eq!(
            state.finish(second, &b, Ok(ahri_page()), assets.clone()),
            Finished::Delivered
        );
        assert_eq!(
            state.finish(first, &a, older, assets.clone()),
            Finished::Stale,
            "{label}"
        );
        assert!(
            matches!(state.page().map(|page| &page.phase), Some(Phase::Ready(data)) if data.owned_skins().len() == 1),
            "{label}: the page keeps the newer data"
        );
        assert!(
            matches!(state.cached(&FetchKey::new(None, false)), Some(Answer::Data(data)) if data.owned_skins().len() == 1),
            "{label}: and so does the cache"
        );
    }
}

#[test]
fn a_late_success_never_replaces_a_newer_failure() {
    let mut state = CollectionState::default();
    let assets = Rc::new(Assets::default());
    let (first, a) = state.begin_page(None, assets.clone());
    let a = a.expect("a request");
    state.end_page(first);
    let (second, b) = state.begin_page(None, assets.clone());
    let b = b.expect("a request");
    state.finish(second, &b, Err("down".to_owned()), assets.clone());
    assert_eq!(
        state.finish(first, &a, Ok(ahri_page()), assets),
        Finished::Stale
    );
    assert_eq!(
        state.page().map(|page| page.phase.clone()),
        Some(Phase::Unavailable)
    );
    assert!(matches!(
        state.cached(&FetchKey::new(None, false)),
        Some(Answer::Failed(_))
    ));
}

#[test]
fn an_answer_for_a_page_that_left_is_cached_and_shown_to_nobody() {
    let mut state = CollectionState::default();
    let assets = Rc::new(Assets::default());
    let (page, fetch) = state.begin_page(Some("abc"), assets.clone());
    let fetch = fetch.expect("a request");
    state.end_page(page);
    assert_eq!(
        state.finish(page, &fetch, Ok(ahri_page()), assets.clone()),
        Finished::Cached
    );
    assert!(state.page().is_none());
    // The next opening finds the answer without asking.
    let (_, again) = state.begin_page(Some("abc"), assets);
    assert!(again.is_none(), "the session cache answers");
    assert!(matches!(
        state.page().map(|page| &page.phase),
        Some(Phase::Ready(_))
    ));
}

#[test]
fn an_answer_for_a_replaced_page_reaches_the_new_one_only_through_its_own_request() {
    let mut state = CollectionState::default();
    let assets = Rc::new(Assets::default());
    let (first, a) = state.begin_page(Some("one"), assets.clone());
    let a = a.expect("a request");
    // Another account opens while the first answer is on its way.
    let (second, b) = state.begin_page(Some("two"), assets.clone());
    let b = b.expect("a request");
    assert_eq!(
        state.finish(first, &a, Ok(ahri_page()), assets.clone()),
        Finished::Cached,
        "the page of the first account is gone"
    );
    assert!(
        matches!(state.page().map(|page| &page.phase), Some(Phase::Loading)),
        "the second page still waits for its own answer"
    );
    assert_eq!(
        state.finish(second, &b, Ok(json!({ "icons": [7] })), assets),
        Finished::Delivered
    );
}

#[test]
fn the_answer_is_not_an_object_or_an_empty_one_is_the_empty_state() {
    for (answer, label) in [
        (Ok(Value::Null), "null"),
        (Ok(json!("text")), "a string"),
        (Ok(json!([])), "an array"),
        (Ok(json!({})), "an empty object"),
    ] {
        let mut state = CollectionState::default();
        let assets = Rc::new(Assets::default());
        let (page, fetch) = state.begin_page(None, assets.clone());
        state.finish(page, &fetch.expect("a request"), answer, assets);
        assert_eq!(
            state.page().map(|page| page.phase.clone()),
            Some(Phase::Empty),
            "{label}"
        );
    }
}

#[test]
fn the_catalog_is_fetched_once_per_session_and_served_from_the_cache_afterwards() {
    let session = Session::new();
    session.backend.answer("get_collection", Ok(ahri_page()));
    session.backend.answer(
        "get_collection#catalog",
        Ok(json!({ "catalog": [{ "skinId": 103014, "championId": 103, "num": 14 }, { "skinId": 103015, "championId": 103, "num": 15 }] })),
    );
    let page = session.open(None);
    session.backend.hold("get_collection");
    session.toggle_show_all(page);
    assert!(
        session
            .host
            .with_collection(|state| state.page().map(|p| p.view.catalog_loading))
            .expect("a page"),
        "the request is on its way"
    );
    session.backend.release();
    session.chains.poll();
    let rows = session
        .host
        .with_collection(|state| state.page().and_then(|p| p.catalog.clone()))
        .expect("the catalog arrived");
    assert_eq!(rows.len(), 2);
    // A second page asks for the owned items only; the catalog comes from the cache.
    session.leave(page);
    let again = session.open(None);
    session.toggle_show_all(again);
    session.chains.poll();
    assert_eq!(
        session.backend.calls_of("get_collection"),
        [
            json!({"puuid": null, "catalog": null}),
            json!({"puuid": null, "catalog": true}),
        ],
        "the catalog request is made once"
    );
    assert!(session
        .host
        .with_collection(|state| state.page().and_then(|p| p.catalog.clone()))
        .is_some());
}

#[test]
fn a_catalog_that_fails_is_an_empty_list_and_the_toggle_does_not_ask_again() {
    let session = Session::new();
    session.backend.answer("get_collection", Ok(ahri_page()));
    session
        .backend
        .answer("get_collection#catalog", Err("cdragon down".to_owned()));
    let page = session.open(None);
    session.toggle_show_all(page);
    session.chains.poll();
    let rows = session
        .host
        .with_collection(|state| state.page().and_then(|p| p.catalog.clone()))
        .expect("an answer, even a failed one");
    assert!(rows.is_empty());
    session.toggle_show_all(page);
    session.toggle_show_all(page);
    assert_eq!(
        session.backend.calls_of("get_collection").len(),
        2,
        "the failed catalog is not asked for again on this page"
    );
}

#[test]
fn a_late_catalog_answer_reaches_only_the_page_that_asked() {
    let session = Session::new();
    session.backend.answer("get_collection", Ok(ahri_page()));
    session.backend.answer(
        "get_collection#catalog",
        Ok(json!({ "catalog": [{ "skinId": 1001, "championId": 1, "num": 1 }] })),
    );
    let first = session.open(None);
    session.chains.poll();
    session.backend.hold("get_collection");
    session.toggle_show_all(first);
    session.chains.poll();
    session.leave(first);
    let second = session.open(None);
    session.chains.poll();
    assert_eq!(
        session.phase(),
        "ready",
        "the owned items come from the cache"
    );
    session.backend.release();
    session.chains.poll();
    let catalog = session
        .host
        .with_collection(|state| state.page().and_then(|p| p.catalog.clone()));
    assert!(
        catalog.is_none(),
        "page {second} never asked for the catalog; the answer of page {first} is not its own"
    );
    assert!(
        session
            .host
            .with_collection(|state| state.cached(&FetchKey::new(None, true)).is_some()),
        "but the session keeps it for the next page that asks"
    );
}

#[test]
fn the_controls_of_a_page_that_left_change_nothing() {
    let mut state = CollectionState::default();
    let assets = Rc::new(Assets::default());
    let (old, _) = state.begin_page(None, assets.clone());
    state.end_page(old);
    let (current, _) = state.begin_page(None, assets.clone());
    state.set_category(old, Category::Icons, assets.clone());
    state.set_query(old, "x".to_owned(), assets.clone());
    state.reset_search(old, assets.clone());
    let page = state.page().expect("the current page");
    assert_eq!(page.id, current);
    assert_eq!(page.view.category, Category::Skins);
    assert_eq!(page.view.query, "");
    assert_eq!(page.search_epoch, 0);
}

#[test]
fn every_render_takes_the_catalog_of_that_moment_and_nothing_else_does() {
    let mut state = CollectionState::default();
    let before = Rc::new(Assets::default());
    let (page, fetch) = state.begin_page(None, before.clone());
    let fetch = fetch.expect("a request");
    assert!(Rc::ptr_eq(&state.page().expect("a page").assets, &before));
    // The data arrives: that is a render.
    let with_champs = Rc::new(Assets {
        champs: Some(
            [(
                103,
                ChampionAsset {
                    slug: "Ahri".to_owned(),
                    name: "Ahri".to_owned(),
                    title: String::new(),
                    abilities: Default::default(),
                },
            )]
            .into_iter()
            .collect(),
        ),
        ..Assets::default()
    });
    state.finish(page, &fetch, Ok(ahri_page()), with_champs.clone());
    let open = state.page().expect("a page");
    assert!(Rc::ptr_eq(&open.assets, &with_champs));
    let builds = open.build;
    // A control that does not change the page is no render.
    let later = Rc::new(Assets::default());
    state.set_category(page, Category::Skins, later.clone());
    assert_eq!(state.page().expect("a page").build, builds);
    assert!(Rc::ptr_eq(
        &state.page().expect("a page").assets,
        &with_champs
    ));
    // One that does is.
    state.set_category(page, Category::Icons, later.clone());
    let open = state.page().expect("a page");
    assert_eq!(open.build, builds + 1);
    assert!(Rc::ptr_eq(&open.assets, &later));
}

#[test]
fn the_reset_of_the_empty_state_builds_the_search_input_anew() {
    let mut state = CollectionState::default();
    let assets = Rc::new(Assets::default());
    let (page, _) = state.begin_page(None, assets.clone());
    state.set_query(page, "zzz".to_owned(), assets.clone());
    state.pick_champion(page, Some(103), assets.clone());
    state.reset_search(page, assets);
    let open = state.page().expect("a page");
    assert_eq!(open.view.query, "");
    assert_eq!(
        open.view.champ,
        companion_core::profile_collection::ChampFilter::All
    );
    assert_eq!(open.search_epoch, 1, "a new epoch remounts the input");
}

// The ward emblems.

#[test]
fn an_emblem_answer_for_a_card_that_is_gone_is_dropped_ok_and_err() {
    let mut wards = WardImages::default();
    let card = wards.begin();
    wards.end(card);
    assert!(!wards.finish(card, Ok(json!(DATA_URI))), "a late Ok");
    assert_eq!(wards.image(card), None);
    let other = wards.begin();
    wards.end(other);
    assert!(!wards.finish(other, Err("late".to_owned())), "a late Err");
    assert_eq!(wards.image(other), None);
}

#[test]
fn each_card_asks_for_itself_and_an_answer_never_lands_on_another_card() {
    let mut wards = WardImages::default();
    let old = wards.begin();
    // The page rebuilt: the old card is gone, a new one asks.
    wards.end(old);
    let new = wards.begin();
    assert_ne!(old, new);
    assert!(!wards.finish(old, Ok(json!("data:image/png;base64,OLD"))));
    assert_eq!(
        wards.image(new),
        None,
        "the old answer is not the new card's"
    );
    assert!(wards.finish(new, Ok(json!(DATA_URI))));
    assert_eq!(wards.image(new), Some(DATA_URI));
    wards.end(new);
    assert_eq!(wards.image(new), None, "the image goes with its card");
}

#[test]
fn only_a_data_uri_is_an_emblem() {
    for (answer, label) in [
        (Ok(json!("https://example.com/x.png")), "a URL"),
        (Ok(Value::Null), "null"),
        (Ok(json!(7)), "a number"),
        (
            Ok(json!("data:text/html;base64,PHNjcmlwdD4=")),
            "a data URI that is no image",
        ),
        (Err("nope".to_owned()), "an error"),
    ] {
        let mut wards = WardImages::default();
        let card = wards.begin();
        assert!(!wards.finish(card, answer), "{label}");
        assert_eq!(wards.image(card), None, "{label}");
    }
}

#[test]
fn the_ward_chain_asks_for_the_cdn_path_of_the_ward_and_delivers_to_its_card() {
    let session = Session::new();
    session
        .backend
        .answer("get_collection_asset", Ok(json!(DATA_URI)));
    let card = session.host.with_wards(|wards| wards.begin());
    let (host, backend) = (session.host.clone(), session.backend.clone());
    session.chains.spawn(async move {
        run_ward(&*host, &*backend, card, 20).await;
    });
    assert_eq!(
        session.backend.calls_of("get_collection_asset"),
        [json!({"url": "https://cdn.communitydragon.org/latest/ward/20"})]
    );
    assert_eq!(
        session
            .host
            .with_wards(|wards| wards.image(card).map(str::to_owned)),
        Some(DATA_URI.to_owned())
    );
}

#[test]
fn a_ward_answer_that_arrives_after_its_card_left_is_dropped() {
    for answer in [Ok(json!(DATA_URI)), Err("late".to_owned())] {
        let session = Session::new();
        session.backend.answer("get_collection_asset", answer);
        session.backend.hold("get_collection_asset");
        let card = session.host.with_wards(|wards| wards.begin());
        let (host, backend) = (session.host.clone(), session.backend.clone());
        session.chains.spawn(async move {
            run_ward(&*host, &*backend, card, 20).await;
        });
        session.host.with_wards(|wards| wards.end(card));
        session.backend.release();
        session.chains.poll();
        assert_eq!(
            session
                .host
                .with_wards(|wards| wards.image(card).map(str::to_owned)),
            None
        );
    }
}

// The two subtrees of the page that build image sources: the content (cards
// and groups) and the champion picker of the rail.

fn catalog_of(slug: &str) -> Rc<Assets> {
    Rc::new(Assets {
        champs: Some(
            [(
                103,
                ChampionAsset {
                    slug: slug.to_owned(),
                    name: slug.to_owned(),
                    title: String::new(),
                    abilities: Default::default(),
                },
            )]
            .into_iter()
            .collect(),
        ),
        ..Assets::default()
    })
}

/// An open page over the Ahri skin with a catalog that is still empty, as
/// when the metadata has not arrived yet.
fn early_page() -> (CollectionState, u64, Rc<Assets>) {
    let mut state = CollectionState::default();
    let early = Rc::new(Assets::default());
    let (page, fetch) = state.begin_page(None, early.clone());
    state.finish(
        page,
        &fetch.expect("a request"),
        Ok(ahri_page()),
        early.clone(),
    );
    (state, page, early)
}

#[test]
fn the_catalog_toggle_and_its_answer_refresh_the_content_and_not_the_champion_picker() {
    // `toggleShowAll` and its answer call `renderContent()` alone; the picker
    // is `renderChampGrid()`, its own boundary.
    let (mut state, page, early) = early_page();
    let late = catalog_of("Ahri");
    let fetch = state
        .toggle_show_all(page, late.clone())
        .expect("the first switch asks for the catalog");
    let open = state.page().expect("a page");
    assert!(
        Rc::ptr_eq(&open.assets, &late),
        "the content takes the catalog of the switch"
    );
    assert!(
        Rc::ptr_eq(&open.picker_assets, &early),
        "the picker keeps its sources"
    );
    let (content_build, picker_build) = (open.build, open.picker_build);
    // The answer arrives with a still newer catalog.
    let newest = catalog_of("AhriNewest");
    state.finish(page, &fetch, Ok(json!({ "catalog": [] })), newest.clone());
    let open = state.page().expect("a page");
    assert!(
        Rc::ptr_eq(&open.assets, &newest),
        "the response refreshes the content"
    );
    assert!(
        Rc::ptr_eq(&open.picker_assets, &early),
        "and still not the picker"
    );
    assert!(open.build > content_build, "the content was built anew");
    assert_eq!(open.picker_build, picker_build, "the picker was not");
    // Switching it off again rebuilds the content only, too.
    let off = catalog_of("AhriOff");
    state.toggle_show_all(page, off.clone());
    let open = state.page().expect("a page");
    assert!(Rc::ptr_eq(&open.assets, &off));
    assert!(Rc::ptr_eq(&open.picker_assets, &early));
}

#[test]
fn a_full_render_refreshes_both_subtrees_and_so_do_the_search_and_the_champion_pick() {
    // `render()` (category, grouping, reset) calls `renderChampGrid()` and
    // `renderContent()`, and so do the search and a click on a chip.
    for (label, change) in [
        ("category", 0),
        ("grouping", 1),
        ("search", 2),
        ("pick", 3),
        ("reset", 4),
    ] {
        let (mut state, page, early) = early_page();
        let late = catalog_of("Ahri");
        match change {
            0 => state.set_category(page, Category::Icons, late.clone()),
            1 => state.set_grouping(page, Grouping::Rarity, late.clone()),
            2 => state.set_query(page, "a".to_owned(), late.clone()),
            3 => state.pick_champion(page, Some(103), late.clone()),
            _ => state.reset_search(page, late.clone()),
        }
        let open = state.page().expect("a page");
        assert!(Rc::ptr_eq(&open.assets, &late), "{label}: the content");
        assert!(
            Rc::ptr_eq(&open.picker_assets, &late),
            "{label}: the picker"
        );
        assert!(!Rc::ptr_eq(&open.picker_assets, &early), "{label}");
    }
}

#[test]
fn a_catalog_that_is_already_cached_arrives_as_a_content_refresh_only() {
    let (mut state, page, early) = early_page();
    let first = catalog_of("One");
    let fetch = state
        .toggle_show_all(page, first.clone())
        .expect("a request");
    state.finish(page, &fetch, Ok(json!({ "catalog": [] })), first);
    state.toggle_show_all(page, early.clone());
    let later = catalog_of("Two");
    assert!(
        state.toggle_show_all(page, later.clone()).is_none(),
        "the session has it"
    );
    let open = state.page().expect("a page");
    assert!(Rc::ptr_eq(&open.assets, &later));
    assert!(Rc::ptr_eq(&open.picker_assets, &early));
}

fn summoner(puuid: &str) -> companion_ipc::SummonerPayload {
    companion_ipc::SummonerPayload {
        puuid: puuid.to_owned(),
        game_name: "Zeptarus".to_owned(),
        tag_line: "EUW".to_owned(),
        level: 215,
        profile_icon_id: 0,
    }
}

/// The client was closed when the collection opened: the backend answers
/// `{}`, the empty state. Within that session the cache serves it again, but
/// once the client connected (it reports its account) the next opening asks
/// the client instead of showing the closed client's answer until a restart.
#[test]
fn the_answer_of_a_closed_client_is_asked_again_once_the_client_connected() {
    let session = Session::new();
    session.backend.answer("get_collection", Ok(json!({})));
    let page = session.open(Some("own-puuid"));
    assert_eq!(session.phase(), "empty");
    session.leave(page);
    let again = session.open(Some("own-puuid"));
    assert_eq!(session.phase(), "empty", "the session cache answers");
    session.leave(again);
    assert_eq!(session.backend.calls_of("get_collection").len(), 1);

    session.backend.answer("get_collection", Ok(ahri_page()));
    super::state::on_summoner(&*session.host, &summoner("own-puuid"));
    session.open(Some("own-puuid"));
    assert_eq!(session.phase(), "ready", "the connected client answers");
    assert_eq!(session.backend.calls_of("get_collection").len(), 2);
}

/// A request on its way while the client connects still answers the page
/// that asked, but the next opening asks the connected client again.
#[test]
fn an_answer_asked_before_the_client_connected_reaches_its_page_but_not_the_cache() {
    let mut state = CollectionState::default();
    let assets = Rc::new(Assets::default());
    let (page, fetch) = state.begin_page(Some("abc"), assets.clone());
    let fetch = fetch.expect("a request");
    state.client_connected();
    assert_eq!(
        state.finish(page, &fetch, Ok(json!({})), assets.clone()),
        Finished::Delivered
    );
    assert_eq!(
        state.page().map(|page| page.phase.clone()),
        Some(Phase::Empty)
    );
    assert!(state.cached(&FetchKey::new(Some("abc"), false)).is_none());
    state.end_page(page);
    let (_, again) = state.begin_page(Some("abc"), assets);
    assert!(again.is_some(), "the next opening asks again");
}
