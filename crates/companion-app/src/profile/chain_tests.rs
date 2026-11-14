//! The load chains of the profile tab against a scripted backend: the answers
//! of `get_profile` & co. arrive in the order the script holds them, a parked
//! answer resolves only when the test polls again — so a test can let a newer
//! chain overtake an older one and check that the old answer, `Ok` or `Err`,
//! never renders.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::Future;
use std::task::{Context, Poll, Waker};

use companion_core::prefs::PrefStore;
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName, SummonerPayload};
use futures_util::stream::Stream;
use serde_json::{json, Value};

use super::state::{
    go_back_to_own, load_details, load_own, on_lcu_disconnected, on_rail_click, on_summoner,
    open_foreign, submit_search, Aggregates, Body, ProfileHost, ProfileState, ProfileView,
    SearchOutcome, Shown,
};
use crate::data::StoreAccess;

const NOW: i64 = 1_750_050_000_000;

/// One scripted answer; a parked one stays pending for exactly one poll.
enum Answer {
    Now(Result<Value, String>),
    Parked(Result<Value, String>),
}

/// Answers every command from its own queue and records the calls.
#[derive(Default)]
struct Script {
    answers: RefCell<HashMap<&'static str, VecDeque<Answer>>>,
    calls: RefCell<Vec<(String, Value)>>,
}

impl Script {
    fn answer(self, command: &'static str, answers: Vec<Answer>) -> Self {
        self.answers.borrow_mut().insert(command, answers.into());
        self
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
fn wait_immediate<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

struct FakeHost {
    state: RefCell<ProfileState>,
    prefs: RefCell<PrefStore>,
    details: RefCell<Vec<Shown>>,
    tab_shown: Cell<u32>,
}

impl FakeHost {
    fn new() -> Self {
        Self::with_storage(&[])
    }

    fn with_storage(entries: &[(&str, String)]) -> Self {
        let snapshot: BTreeMap<String, String> = entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect();
        Self {
            state: RefCell::new(ProfileState::default()),
            prefs: RefCell::new(PrefStore::with_snapshot("main", snapshot)),
            details: RefCell::new(Vec::new()),
            tab_shown: Cell::new(0),
        }
    }

    fn stored(&self, key: &str) -> Option<String> {
        self.prefs.borrow().get(key).map(str::to_owned)
    }

    fn started(&self) -> Vec<Shown> {
        self.details.borrow().clone()
    }
}

impl ProfileHost for FakeHost {
    fn with_state<R>(&self, apply: impl FnOnce(&mut ProfileState) -> R) -> R {
        apply(&mut self.state.borrow_mut())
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

fn ok(value: Value) -> Answer {
    Answer::Now(Ok(value))
}

fn err(message: &str) -> Answer {
    Answer::Now(Err(message.to_owned()))
}

// Preview-shaped payloads the scripted backend answers with.

fn own_profile() -> Value {
    json!({
        "puuid": "own-puuid", "gameName": "Zeptarus", "tagLine": "EUW", "level": 215, "profileIconId": 4568,
        "ranked": {
            "solo": { "tier": "PLATINUM", "division": "IV", "lp": 73, "wins": 254, "losses": 252 },
            "flex": { "tier": "EMERALD", "division": "IV", "lp": 0, "wins": 64, "losses": 68 },
        },
        "matches": [
            { "gameId": 1, "championId": 222, "queueId": 420, "gameMode": "CLASSIC", "win": true, "kills": 8, "deaths": 3, "assists": 7 },
            { "gameId": 2, "championId": 15, "queueId": 440, "gameMode": "CLASSIC", "win": false, "kills": 2, "deaths": 4, "assists": 5 },
        ],
    })
}

fn foreign_profile(puuid: &str, name: &str) -> Value {
    json!({
        "puuid": puuid, "gameName": name, "tagLine": "EUW", "level": 156, "profileIconId": 29,
        "ranked": { "solo": { "tier": "DIAMOND", "division": "IV", "lp": 25, "wins": 142, "losses": 128 } },
        "mastery": [{ "championId": 222, "level": 7, "points": 250_000 }],
        "matches": [{ "gameId": 11, "championId": 222, "queueId": 420, "win": true }],
    })
}

fn season_rows() -> Value {
    json!([
        { "queue": "solo", "season": "2026", "tier": "PLATINUM", "division": "IV", "current": true },
        { "queue": "solo", "season": "2025", "tier": "GOLD", "division": "I", "current": false },
    ])
}

fn stats() -> Value {
    json!({
        "championPerformance": [],
        "recentlyPlayedWith": [{ "name": "Nebula", "tagLine": "EUW", "profileIconId": 29, "puuid": "preview-nebula", "games": 8, "wins": 6 }],
        "teammateWindow": { "limit": 100, "games": 8 },
        "queueRecords": [],
        "recentByQueue": {},
    })
}

fn snapshot_of(profile: &Value, cached_at: i64) -> String {
    let mut snapshot = profile.clone();
    snapshot["cachedAt"] = json!(cached_at);
    snapshot.to_string()
}

/// The storage of a user whose own account and snapshot are saved.
fn saved_own_account() -> Vec<(&'static str, String)> {
    vec![
        (
            "profile_own_account_v1",
            json!({ "puuid": "own-puuid", "gameName": "Zeptarus", "tagLine": "EUW" }).to_string(),
        ),
        (
            "profile_cache_v1_own-puuid",
            snapshot_of(&own_profile(), 1_750_000_000_000),
        ),
    ]
}

fn displayed_puuid(host: &FakeHost) -> Option<String> {
    host.state
        .borrow()
        .displayed
        .as_ref()
        .and_then(|shown| shown.data.puuid.clone())
}

#[test]
fn loading_the_own_profile_renders_it_and_keeps_a_snapshot() {
    let host = FakeHost::new();
    let backend = Script::default().answer("get_profile", vec![ok(own_profile())]);

    wait_immediate(load_own(&host, &backend));

    let state = host.state.borrow();
    assert_eq!(state.body, Body::Profile);
    assert_eq!(state.view, ProfileView::Own);
    let shown = state.displayed.as_ref().expect("the profile is displayed");
    assert!(!shown.foreign && !shown.cached, "a live own profile");
    assert_eq!(shown.data.game_name.as_deref(), Some("Zeptarus"));
    assert_eq!(
        state.own_data.as_ref().and_then(|d| d.puuid.as_deref()),
        Some("own-puuid")
    );
    assert_eq!(
        state
            .chip
            .as_ref()
            .map(|chip| (chip.icon_id, chip.title.as_str())),
        Some((Some(4568), "Zeptarus #EUW")),
        "the rail avatar follows the displayed account"
    );
    drop(state);

    // Storage keys and shapes stay byte-equal to the old UI.
    assert_eq!(
        host.stored("profile_own_account_v1").as_deref(),
        Some(
            r#"{"puuid":"own-puuid","gameName":"Zeptarus","tagLine":"EUW","profileIconId":4568,"level":215}"#
        )
    );
    let snapshot: Value =
        serde_json::from_str(&host.stored("profile_cache_v1_own-puuid").expect("snapshot"))
            .unwrap();
    assert_eq!(snapshot["cachedAt"], json!(NOW));
    assert_eq!(snapshot["puuid"], "own-puuid");
    let recents: Value =
        serde_json::from_str(&host.stored("profile_recent_accounts_v1").expect("recents")).unwrap();
    assert_eq!(recents[0]["puuid"], "own-puuid");
    assert_eq!(recents[0]["cachedAt"], json!(NOW));

    // One render, one detail chain for it.
    let started = host.started();
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].puuid.as_deref(), Some("own-puuid"));
    assert!(!started[0].foreign);
    assert_eq!(backend.calls_of("get_profile"), [json!({})]);
}

#[test]
fn a_null_answer_means_the_client_is_disconnected() {
    // DECISIONS D-27: `null` is "client disconnected", not an error. Without
    // any saved account the tab shows the welcome card.
    let host = FakeHost::new();
    let backend = Script::default().answer("get_profile", vec![ok(Value::Null)]);

    wait_immediate(load_own(&host, &backend));

    let state = host.state.borrow();
    assert_eq!(
        state.body,
        Body::Welcome,
        "no client and no snapshot: the welcome card"
    );
    assert_eq!(state.view, ProfileView::None);
    assert!(
        state.displayed.is_none(),
        "the welcome card shows no profile"
    );
    drop(state);
    assert!(
        host.started().is_empty(),
        "nothing rendered, nothing to load"
    );
}

#[test]
fn a_null_answer_restores_the_saved_own_profile_offline() {
    let host = FakeHost::with_storage(&saved_own_account());
    let backend = Script::default().answer("get_profile", vec![ok(Value::Null)]);

    wait_immediate(load_own(&host, &backend));

    let state = host.state.borrow();
    assert_eq!(state.body, Body::Profile);
    assert_eq!(state.view, ProfileView::Own);
    let shown = state.displayed.as_ref().expect("the snapshot is displayed");
    assert!(
        shown.cached && !shown.foreign,
        "the offline copy is marked as such"
    );
    assert_eq!(shown.data.cached_at, Some(1_750_000_000_000));
}

#[test]
fn a_failed_load_falls_back_to_the_snapshot_then_the_welcome_card() {
    let host = FakeHost::with_storage(&saved_own_account());
    let backend = Script::default().answer("get_profile", vec![err("LCU down")]);
    wait_immediate(load_own(&host, &backend));
    assert!(host
        .state
        .borrow()
        .displayed
        .as_ref()
        .is_some_and(|d| d.cached));

    let host = FakeHost::new();
    let backend = Script::default().answer("get_profile", vec![err("LCU down")]);
    wait_immediate(load_own(&host, &backend));
    assert_eq!(host.state.borrow().body, Body::Welcome);

    // A payload the typed form cannot read is a failed load, not a crash.
    let host = FakeHost::new();
    let backend = Script::default().answer("get_profile", vec![ok(json!("garbage"))]);
    wait_immediate(load_own(&host, &backend));
    assert_eq!(host.state.borrow().body, Body::Welcome);
}

#[test]
fn the_snapshot_shows_first_and_the_live_answer_replaces_it() {
    let host = FakeHost::with_storage(&saved_own_account());
    let mut changed = own_profile();
    changed["level"] = json!(216);
    let backend = Script::default().answer("get_profile", vec![Answer::Parked(Ok(changed))]);

    let mut load = std::pin::pin!(load_own(&host, &backend));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(
        load.as_mut().poll(&mut cx).is_pending(),
        "the live answer is outstanding"
    );
    {
        let state = host.state.borrow();
        let shown = state
            .displayed
            .as_ref()
            .expect("the snapshot shows at once");
        assert!(shown.cached);
        assert_eq!(shown.data.level, Some(215));
    }
    wait_immediate(load);

    let state = host.state.borrow();
    let shown = state.displayed.as_ref().unwrap();
    assert!(!shown.cached, "the live answer replaced the copy");
    assert_eq!(shown.data.level, Some(216));
    drop(state);
    let started = host.started();
    assert_eq!(started.len(), 2, "each render starts its own detail chain");
    assert!(started[0].cached && !started[1].cached);
    assert_ne!(started[0].render_seq, started[1].render_seq);
}

#[test]
fn a_superseded_answer_never_renders() {
    for older_fails in [false, true] {
        let host = FakeHost::new();
        let older = if older_fails {
            Answer::Parked(Err("late failure".to_owned()))
        } else {
            let mut stale = own_profile();
            stale["gameName"] = json!("Stale");
            Answer::Parked(Ok(stale))
        };
        let backend = Script::default().answer("get_profile", vec![older, ok(own_profile())]);

        let mut first = std::pin::pin!(load_own(&host, &backend));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(first.as_mut().poll(&mut cx).is_pending());
        wait_immediate(load_own(&host, &backend));
        wait_immediate(first);

        let state = host.state.borrow();
        assert_eq!(state.body, Body::Profile, "older_fails={older_fails}");
        assert_eq!(
            state
                .displayed
                .as_ref()
                .and_then(|d| d.data.game_name.as_deref()),
            Some("Zeptarus"),
            "the late answer of the older load must not render (older_fails={older_fails})"
        );
        drop(state);
        assert_eq!(
            host.started().len(),
            1,
            "only the newest load started details"
        );
    }
}

fn shown_of(host: &FakeHost) -> Shown {
    host.started()
        .last()
        .cloned()
        .expect("a render started its details")
}

#[test]
fn season_ranks_replace_the_snapshot_only_with_real_rows() {
    let host = FakeHost::new();
    let backend = Script::default()
        .answer("get_profile", vec![ok(own_profile())])
        .answer("get_season_ranks", vec![ok(season_rows())])
        .answer("get_profile_stats", vec![ok(stats())])
        .answer("get_rank_history", vec![ok(json!([])), ok(json!([]))]);
    wait_immediate(load_own(&host, &backend));
    wait_immediate(load_details(&host, &backend, shown_of(&host)));

    let state = host.state.borrow();
    let data = &state.displayed.as_ref().unwrap().data;
    assert_eq!(
        data.season_ranks.as_ref().map(Vec::len),
        Some(2),
        "the answer's rows are kept on the displayed profile"
    );
    drop(state);
    assert_eq!(
        backend.calls_of("get_season_ranks"),
        [json!({ "puuid": "own-puuid" })]
    );
    let snapshot: Value =
        serde_json::from_str(&host.stored("profile_cache_v1_own-puuid").unwrap()).unwrap();
    assert_eq!(
        snapshot["seasonRanks"].as_array().map(Vec::len),
        Some(2),
        "a live render re-caches with the rows"
    );

    // An empty answer, rows without a season and a failure all keep what is shown.
    for answer in [
        ok(json!([])),
        ok(json!([{ "queue": "solo", "tier": "GOLD" }])),
        err("op.gg down"),
    ] {
        let host = FakeHost::new();
        let backend = Script::default()
            .answer("get_profile", vec![ok(own_profile())])
            .answer("get_season_ranks", vec![answer])
            .answer("get_profile_stats", vec![ok(stats())])
            .answer("get_rank_history", vec![ok(json!([])), ok(json!([]))]);
        wait_immediate(load_own(&host, &backend));
        wait_immediate(load_details(&host, &backend, shown_of(&host)));
        assert_eq!(
            host.state
                .borrow()
                .displayed
                .as_ref()
                .unwrap()
                .data
                .season_ranks,
            None
        );
    }
}

#[test]
fn a_cached_render_does_not_rewrite_its_snapshot() {
    let host = FakeHost::with_storage(&saved_own_account());
    let backend = Script::default()
        .answer("get_profile", vec![ok(Value::Null)])
        .answer("get_season_ranks", vec![ok(season_rows())])
        .answer("get_profile_stats", vec![ok(stats())])
        .answer("get_rank_history", vec![ok(json!([])), ok(json!([]))]);
    wait_immediate(load_own(&host, &backend));
    let before = host.stored("profile_cache_v1_own-puuid");
    wait_immediate(load_details(&host, &backend, shown_of(&host)));

    assert_eq!(
        host.stored("profile_cache_v1_own-puuid"),
        before,
        "a snapshot's own timestamp describes the cache, so it is not renewed"
    );
    assert_eq!(
        host.state
            .borrow()
            .displayed
            .as_ref()
            .unwrap()
            .data
            .season_ranks
            .as_ref()
            .map(Vec::len),
        Some(2),
        "the rows still show"
    );
}

#[test]
fn the_aggregates_of_the_own_profile_seed_the_rank_history() {
    let host = FakeHost::new();
    let solo = json!([{ "tier": "PLATINUM", "division": "IV", "lp": 42, "capturedAt": 1000 }]);
    let backend = Script::default()
        .answer("get_profile", vec![ok(own_profile())])
        .answer("get_season_ranks", vec![ok(json!([]))])
        .answer("get_profile_stats", vec![ok(stats())])
        .answer("get_rank_history", vec![ok(solo), ok(json!([]))]);
    wait_immediate(load_own(&host, &backend));
    assert_eq!(host.state.borrow().aggregates, Aggregates::Loading);
    wait_immediate(load_details(&host, &backend, shown_of(&host)));

    assert_eq!(
        backend.calls_of("get_profile_stats"),
        [json!({ "puuid": "own-puuid", "limit": 100 })]
    );
    let history_calls = backend.calls_of("get_rank_history");
    assert_eq!(history_calls.len(), 2);
    assert!(history_calls.contains(&json!({ "puuid": "own-puuid", "queue": "solo", "limit": 200 })));
    assert!(history_calls.contains(&json!({ "puuid": "own-puuid", "queue": "flex", "limit": 200 })));

    let state = host.state.borrow();
    let Aggregates::Loaded { stats, history } = &state.aggregates else {
        panic!("the aggregates loaded: {:?}", state.aggregates);
    };
    assert_eq!(
        stats.as_ref().map(|s| s.recently_played_with.len()),
        Some(1)
    );
    assert_eq!(
        history.solo.len(),
        2,
        "the stored snapshot plus the current rank"
    );
    assert_eq!(
        history.solo[1].lp,
        Some(73.0),
        "the current LP is merged, never estimated"
    );
    assert_eq!(
        history.flex.len(),
        1,
        "an empty flex series still shows the current rank"
    );
    assert_eq!(history.flex[0].tier, "EMERALD");
}

#[test]
fn a_failed_aggregate_load_keeps_the_profile_usable() {
    let host = FakeHost::new();
    let backend = Script::default()
        .answer("get_profile", vec![ok(own_profile())])
        .answer("get_season_ranks", vec![ok(json!([]))])
        .answer("get_profile_stats", vec![err("noch nie synchronisiert")])
        .answer("get_rank_history", vec![ok(json!([])), ok(json!([]))]);
    wait_immediate(load_own(&host, &backend));
    wait_immediate(load_details(&host, &backend, shown_of(&host)));

    let state = host.state.borrow();
    let Aggregates::Loaded { stats, history } = &state.aggregates else {
        panic!(
            "a failure still ends the loading state: {:?}",
            state.aggregates
        );
    };
    assert!(stats.is_none(), "the sidebar shows its empty state");
    assert_eq!(
        history.solo.len(),
        1,
        "the history is seeded from the current rank"
    );
}

#[test]
fn stale_details_never_apply() {
    let host = FakeHost::new();
    let backend = Script::default()
        .answer("get_profile", vec![ok(own_profile()), ok(own_profile())])
        .answer(
            "get_season_ranks",
            vec![Answer::Parked(Ok(season_rows())), ok(json!([]))],
        )
        .answer(
            "get_profile_stats",
            vec![
                Answer::Parked(Ok(stats())),
                ok(json!({ "recentlyPlayedWith": [] })),
            ],
        )
        .answer(
            "get_rank_history",
            vec![ok(json!([])), ok(json!([])), ok(json!([])), ok(json!([]))],
        );
    wait_immediate(load_own(&host, &backend));
    let first = shown_of(&host);
    let mut details = std::pin::pin!(load_details(&host, &backend, first));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(
        details.as_mut().poll(&mut cx).is_pending(),
        "the first details are outstanding"
    );

    // The tab renders again (a newer render): the parked answers are stale.
    wait_immediate(load_own(&host, &backend));
    wait_immediate(details);

    let state = host.state.borrow();
    assert_eq!(
        state.displayed.as_ref().unwrap().data.season_ranks,
        None,
        "the stale rows lost"
    );
    assert_eq!(
        state.aggregates,
        Aggregates::Loading,
        "the stale aggregates lost"
    );
}

#[test]
fn a_foreign_profile_loads_no_aggregates() {
    let host = FakeHost::new();
    let backend = Script::default()
        .answer(
            "get_profile_for",
            vec![ok(foreign_profile("nebula", "Nebula"))],
        )
        .answer("get_season_ranks", vec![ok(json!([]))]);
    wait_immediate(open_foreign(&host, &backend, "nebula"));
    wait_immediate(load_details(&host, &backend, shown_of(&host)));

    assert_eq!(
        backend.calls_of("get_season_ranks"),
        [json!({ "puuid": "nebula" })]
    );
    assert!(
        backend.calls_of("get_profile_stats").is_empty(),
        "the local history only holds the own matches"
    );
    assert!(backend.calls_of("get_rank_history").is_empty());
}

#[test]
fn opening_a_foreign_profile_switches_the_tab_and_keeps_a_snapshot() {
    let host = FakeHost::new();
    let backend = Script::default().answer(
        "get_profile_for",
        vec![ok(foreign_profile("nebula", "Nebula"))],
    );
    wait_immediate(open_foreign(&host, &backend, " nebula "));

    let state = host.state.borrow();
    assert_eq!(state.view, ProfileView::Foreign);
    assert!(state
        .displayed
        .as_ref()
        .is_some_and(|d| d.foreign && !d.cached));
    drop(state);
    assert_eq!(host.tab_shown.get(), 1, "the profile tab opens");
    assert_eq!(
        backend.calls_of("get_profile_for"),
        [json!({ "puuid": "nebula" })],
        "the id is trimmed"
    );
    assert!(host.stored("profile_cache_v1_nebula").is_some());

    // An invalid id does nothing at all.
    let before = backend.calls.borrow().len();
    wait_immediate(open_foreign(&host, &backend, "   "));
    assert_eq!(backend.calls.borrow().len(), before);
}

#[test]
fn an_unavailable_foreign_profile_falls_back_to_its_snapshot_or_a_note() {
    let nebula = foreign_profile("nebula", "Nebula");
    for answer in [ok(Value::Null), err("LCU down")] {
        let host = FakeHost::with_storage(&[("profile_cache_v1_nebula", snapshot_of(&nebula, 5))]);
        let backend = Script::default().answer("get_profile_for", vec![answer]);
        wait_immediate(open_foreign(&host, &backend, "nebula"));
        let state = host.state.borrow();
        assert!(state
            .displayed
            .as_ref()
            .is_some_and(|d| d.foreign && d.cached));
        assert_eq!(state.body, Body::Profile);
    }
    for answer in [ok(Value::Null), err("LCU down")] {
        let host = FakeHost::new();
        let backend = Script::default().answer("get_profile_for", vec![answer]);
        wait_immediate(open_foreign(&host, &backend, "nebula"));
        assert_eq!(
            host.state.borrow().body,
            Body::Note("profile.search.notAvailable")
        );
    }
}

#[test]
fn a_superseded_foreign_answer_never_renders() {
    for stale_fails in [false, true] {
        let host = FakeHost::new();
        let first = if stale_fails {
            Answer::Parked(Err("late".to_owned()))
        } else {
            Answer::Parked(Ok(foreign_profile("nebula", "Nebula")))
        };
        let backend = Script::default().answer(
            "get_profile_for",
            vec![first, ok(foreign_profile("mewtwo", "MewTwo"))],
        );
        let mut older = std::pin::pin!(open_foreign(&host, &backend, "nebula"));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(older.as_mut().poll(&mut cx).is_pending());
        wait_immediate(open_foreign(&host, &backend, "mewtwo"));
        wait_immediate(older);
        assert_eq!(
            displayed_puuid(&host).as_deref(),
            Some("mewtwo"),
            "stale_fails={stale_fails}"
        );
        assert_eq!(host.state.borrow().body, Body::Profile);
    }
}

#[test]
fn the_back_row_returns_to_the_own_profile_without_refetching() {
    let host = FakeHost::new();
    let backend = Script::default()
        .answer("get_profile", vec![ok(own_profile())])
        .answer(
            "get_profile_for",
            vec![ok(foreign_profile("nebula", "Nebula"))],
        );
    wait_immediate(load_own(&host, &backend));
    wait_immediate(open_foreign(&host, &backend, "nebula"));
    assert_eq!(host.state.borrow().view, ProfileView::Foreign);

    go_back_to_own(&host);
    let state = host.state.borrow();
    assert_eq!(state.view, ProfileView::Own);
    assert_eq!(displayed_puuid(&host).as_deref(), Some("own-puuid"));
    assert!(state
        .displayed
        .as_ref()
        .is_some_and(|d| !d.foreign && !d.cached));
    drop(state);
    assert_eq!(backend.calls_of("get_profile").len(), 1, "no second fetch");
}

#[test]
fn the_back_row_keeps_an_offline_snapshot_marked_as_one() {
    let host = FakeHost::with_storage(&saved_own_account());
    let backend = Script::default()
        .answer("get_profile", vec![ok(Value::Null)])
        .answer("get_profile_for", vec![ok(Value::Null)]);
    wait_immediate(load_own(&host, &backend));
    assert!(
        host.state.borrow().own_data.is_some(),
        "the saved own profile is restored"
    );
    // The saved foreign snapshot opens, then the back row returns.
    host.prefs.borrow_mut().set_item(
        "profile_cache_v1_nebula",
        &snapshot_of(&foreign_profile("nebula", "Nebula"), 5),
    );
    wait_immediate(open_foreign(&host, &backend, "nebula"));
    go_back_to_own(&host);
    let state = host.state.borrow();
    assert!(
        state
            .displayed
            .as_ref()
            .is_some_and(|d| d.cached && !d.foreign),
        "the own copy is still an offline snapshot after the back row"
    );
}

#[test]
fn the_search_needs_a_query_and_ignores_a_second_submit() {
    let host = FakeHost::new();
    let backend = Script::default();
    assert_eq!(
        wait_immediate(submit_search(&host, &backend, "   ")),
        SearchOutcome::EmptyQuery
    );
    assert!(backend.calls.borrow().is_empty());

    host.state.borrow_mut().search_busy = true;
    assert_eq!(
        wait_immediate(submit_search(&host, &backend, "Name#EUW")),
        SearchOutcome::Ignored
    );
    assert!(
        backend.calls.borrow().is_empty(),
        "a running search blocks a second one"
    );
}

#[test]
fn a_search_miss_or_failure_stays_an_inline_note() {
    for answer in [ok(Value::Null), ok(json!({ "gameName": "NoId" }))] {
        let host = FakeHost::new();
        let backend = Script::default().answer("search_summoner", vec![answer]);
        assert_eq!(
            wait_immediate(submit_search(&host, &backend, "Name#EUW")),
            SearchOutcome::NotFound
        );
        assert!(
            !host.state.borrow().search_busy,
            "the busy flag is released"
        );
        assert_eq!(
            backend.calls_of("search_summoner"),
            [json!({ "query": "Name#EUW" })]
        );
    }
    let host = FakeHost::new();
    let backend = Script::default().answer(
        "search_summoner",
        vec![err("LCU nicht verbunden\nRiot-Status: 503")],
    );
    assert_eq!(
        wait_immediate(submit_search(&host, &backend, "Name#EUW")),
        SearchOutcome::Failed("LCU nicht verbunden\nRiot-Status: 503".to_owned()),
        "the raw backend text is kept for the diagnostic disclosure"
    );
    assert!(!host.state.borrow().search_busy);
}

#[test]
fn a_search_hit_opens_the_foreign_profile() {
    let host = FakeHost::new();
    let backend = Script::default()
        .answer(
            "search_summoner",
            vec![ok(json!({ "puuid": "nebula", "gameName": "Nebula" }))],
        )
        .answer(
            "get_profile_for",
            vec![ok(foreign_profile("nebula", "Nebula"))],
        );
    assert_eq!(
        wait_immediate(submit_search(&host, &backend, "Nebula#EUW")),
        SearchOutcome::Opened
    );
    assert_eq!(displayed_puuid(&host).as_deref(), Some("nebula"));
    assert!(!host.state.borrow().search_busy);
}

#[test]
fn a_search_answer_after_a_reload_is_dropped() {
    let host = FakeHost::new();
    let backend = Script::default()
        .answer(
            "search_summoner",
            vec![Answer::Parked(Ok(json!({ "puuid": "nebula" })))],
        )
        .answer(
            "get_profile_for",
            vec![ok(foreign_profile("nebula", "Nebula"))],
        );
    let mut search = std::pin::pin!(submit_search(&host, &backend, "Nebula#EUW"));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(search.as_mut().poll(&mut cx).is_pending());
    // The tab reloads meanwhile (a new session).
    host.state.borrow_mut().session.begin();
    assert_eq!(wait_immediate(search), SearchOutcome::Superseded);
    assert!(
        host.state.borrow().displayed.is_none(),
        "the late hit renders nothing"
    );
    assert!(backend.calls_of("get_profile_for").is_empty());
}

fn summoner(puuid: &str, name: &str) -> SummonerPayload {
    SummonerPayload {
        puuid: puuid.to_owned(),
        game_name: name.to_owned(),
        tag_line: "EUW".to_owned(),
        level: 215,
        profile_icon_id: 4568,
    }
}

#[test]
fn a_summoner_event_remembers_the_account_and_asks_for_a_reload_on_a_switch() {
    let host = FakeHost::new();
    let backend = Script::default().answer("get_profile", vec![ok(own_profile())]);
    wait_immediate(load_own(&host, &backend));

    // The same account again: remembered, no reload.
    assert!(!on_summoner(&host, &summoner("own-puuid", "Zeptarus")));
    assert!(host
        .stored("profile_own_account_v1")
        .unwrap()
        .contains("own-puuid"));

    // Another account on the own view: the own data is dropped and a reload runs.
    let session = host.state.borrow().session;
    assert!(on_summoner(&host, &summoner("other-puuid", "Other")));
    let state = host.state.borrow();
    assert!(state.own_data.is_none());
    assert!(
        !state.session.is_current(session.current()),
        "the switch invalidates in-flight work"
    );
    assert_eq!(
        state.summoner.as_ref().and_then(|s| s.puuid.as_deref()),
        Some("other-puuid")
    );
    drop(state);
    let recents: Value =
        serde_json::from_str(&host.stored("profile_recent_accounts_v1").unwrap()).unwrap();
    assert_eq!(
        recents[0]["puuid"], "other-puuid",
        "the account shows in the recents list at once"
    );

    // An event without a valid puuid changes nothing.
    assert!(!on_summoner(&host, &summoner("   ", "Nobody")));
}

#[test]
fn a_summoner_event_leaves_a_foreign_profile_and_its_avatar_alone() {
    let host = FakeHost::new();
    let backend = Script::default().answer(
        "get_profile_for",
        vec![ok(foreign_profile("nebula", "Nebula"))],
    );
    wait_immediate(open_foreign(&host, &backend, "nebula"));
    assert!(!on_summoner(&host, &summoner("own-puuid", "Zeptarus")));
    let state = host.state.borrow();
    assert_eq!(state.view, ProfileView::Foreign);
    assert_eq!(
        state.chip.as_ref().map(|chip| chip.title.as_str()),
        Some("Nebula #EUW"),
        "a later own-account tick must not overwrite the foreign avatar"
    );
}

#[test]
fn a_disconnect_keeps_the_displayed_foreign_profile_and_restores_the_own_one() {
    let host = FakeHost::new();
    let backend = Script::default().answer(
        "get_profile_for",
        vec![ok(foreign_profile("nebula", "Nebula"))],
    );
    wait_immediate(open_foreign(&host, &backend, "nebula"));
    on_lcu_disconnected(&host);
    {
        let state = host.state.borrow();
        assert_eq!(state.view, ProfileView::Foreign);
        assert!(
            state
                .displayed
                .as_ref()
                .is_some_and(|d| d.foreign && d.cached),
            "shown as the offline copy"
        );
    }

    let host = FakeHost::with_storage(&saved_own_account());
    on_lcu_disconnected(&host);
    {
        let state = host.state.borrow();
        assert_eq!(state.view, ProfileView::Own);
        assert!(state
            .displayed
            .as_ref()
            .is_some_and(|d| d.cached && !d.foreign));
    }

    let host = FakeHost::new();
    on_lcu_disconnected(&host);
    assert_eq!(host.state.borrow().body, Body::Welcome);
}

#[test]
fn a_rail_click_on_a_foreign_profile_returns_to_the_own_account() {
    let host = FakeHost::new();
    let backend = Script::default()
        .answer("get_profile", vec![ok(own_profile())])
        .answer(
            "get_profile_for",
            vec![ok(foreign_profile("nebula", "Nebula"))],
        );
    wait_immediate(load_own(&host, &backend));
    wait_immediate(open_foreign(&host, &backend, "nebula"));

    on_rail_click(&host);
    let state = host.state.borrow();
    assert_eq!(
        state.view,
        ProfileView::None,
        "the tab reload follows from the activation"
    );
    assert_eq!(
        state.chip.as_ref().map(|chip| chip.title.as_str()),
        Some("Zeptarus #EUW"),
        "the avatar is the own account again"
    );
}
