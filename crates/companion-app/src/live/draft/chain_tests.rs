//! The glue between the session and the backend: every answer goes back with
//! the request that asked (its chain counter and its scout row), so an answer
//! of a replaced request — success or failure — leaves the board alone, and an
//! answer whose shape the contract does not allow fails like a failed command.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use crate::data::static_data::{Clock, StateCell, SystemClock};
use companion_core::assets_url::ItemEntry;

use companion_core::draft_board::view::{AdvisorView, ScoutRowView};
use companion_core::draft_board::Request;
use companion_core::i18n::Lang;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::{fetch, DraftHandle, ItemWait};
use crate::builds::in_runtime;
use crate::champs::test_support::Scripted;
use crate::dom_tests::wait_immediate as wait;
use crate::state::AppState;

fn jinx(allies: Value) -> Value {
    json!({
        "seq": null, "active": true, "championId": 222, "name": "Jinx", "mode": "RIFT",
        "gameMode": "CLASSIC", "queueId": 420, "mapId": 11, "role": "ADC", "position": "ADC",
        "enemies": [{ "championId": 51, "name": "Caitlyn" }],
        "enemyPositions": [{ "championId": 51, "name": "Caitlyn", "position": "ADC" }],
        "allies": allies,
    })
}

fn issued(draft: &DraftHandle) -> Vec<Request> {
    draft.issued.borrow().clone()
}

/// The phase timer's clock face of the board.
fn timer_clock(state: &AppState) -> String {
    state
        .live
        .session
        .peek()
        .view(Lang::En)
        .timer
        .expect("the timer shows")
        .clock
}

/// One poll of the parked item future. `None` while `load_items` is still
/// waiting on the catalog gate the test holds.
fn poll_item_once(future: &mut ItemWait) -> Option<()> {
    let mut cx = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(()) => Some(()),
        Poll::Pending => None,
    }
}

/// A fresh table the live recommendation can paint from, once the gate the
/// test holds is released.
fn ready_boots() -> crate::data::static_data::ItemReply {
    let boots = ItemEntry {
        name: "Boots".to_owned(),
        gold: 300,
        image: None,
        maps: BTreeMap::new(),
        sr: false,
        from: vec![],
        tags: vec![],
        asset_version: None,
    };
    let mut reply = crate::data::static_data::reply_of(BTreeMap::from([(1001, boots)]));
    reply.rows = json!({ "1001": { "name": "Boots", "gold": 300 } });
    reply
}

/// The item load `complete_joined_meta`'s `start("")` already began, left
/// unreleased. `load_items` joins that generation and stays pending until the
/// test calls `release`. A second begin would be the load `load_items` runs
/// itself, which the stub answers at once.
fn held_item_generation(state: &AppState) -> u64 {
    use crate::data::static_data::StateCell;
    state.data.static_data.state.with_state(|catalog| {
        (1..=4)
            .find(|generation| catalog.item_load(*generation).is_some())
            .expect("complete_joined_meta left an item load in flight")
    })
}

fn answer_recommendation(draft: &DraftHandle, state: &AppState) -> u64 {
    let rec_request = issued(draft)
        .into_iter()
        .find(|request| matches!(request, Request::Recommendations { seq, .. } if *seq > 0))
        .expect("the recommendation is asked");
    let Request::Recommendations { seq, .. } = &rec_request else {
        unreachable!();
    };
    let seq = *seq;
    draft.answer(
        state,
        &rec_request,
        Ok(json!({
            "championId": 222, "position": "ADC", "status": "ok",
            "skills": { "priority": ["Q"], "order": ["Q"] },
        })),
    );
    seq
}

fn scout(state: &AppState) -> Vec<ScoutRowView> {
    state
        .live
        .session
        .peek()
        .view(Lang::En)
        .scout
        .expect("the scout shows")
}

const THRESH: &str = r#"{"ranked":{"solo":{"tier":"GOLD","division":"II","wins":66,"losses":54}},"mastery":[{"championId":412,"level":7}]}"#;

#[test]
fn a_scout_answer_reaches_the_row_of_the_lobby_that_asked_and_only_that() {
    in_runtime(|| {
        let state = AppState::new();
        let draft = state.live.clone();
        draft.gameflow(&state, "ChampSelect");
        draft.champ_select(
            &state,
            &jinx(json!([
                { "championId": 412, "name": "Thresh", "puuid": "p-thresh" },
                { "championId": 40, "name": "Janna", "puuid": "p-janna" },
            ])),
        );
        let first: Vec<Request> = issued(&draft)
            .into_iter()
            .filter(|request| matches!(request, Request::Profile { .. }))
            .collect();
        assert_eq!(first.len(), 2, "one request per teammate");
        // The second row answers first: the answer lands on its own row.
        draft.answer(&state, &first[1], Ok(serde_json::from_str(THRESH).unwrap()));
        let rows = scout(&state);
        assert_eq!(rows[0].stat, "loading…");
        assert_eq!(rows[1].stat, "GOLD II · 55.0%");

        // A new lobby: the late answers of the old one, success or failure,
        // change nothing.
        draft.champ_select(
            &state,
            &jinx(json!([{ "championId": 86, "name": "Garen", "puuid": "p-garen" }])),
        );
        draft.answer(&state, &first[0], Ok(serde_json::from_str(THRESH).unwrap()));
        draft.answer(&state, &first[0], Err("late".to_owned()));
        let rows = scout(&state);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].name, "Garen",
            "no catalog: the name of the snapshot"
        );
        assert_eq!(rows[0].stat, "loading…");
        assert!(rows[0].muted);
    });
}

#[test]
fn a_late_intel_of_the_previous_pick_is_dropped_whether_it_succeeds_or_fails() {
    in_runtime(|| {
        let state = AppState::new();
        let draft = state.live.clone();
        draft.gameflow(&state, "ChampSelect");
        draft.champ_select(&state, &jinx(json!([])));
        let mut akali = jinx(json!([]));
        akali["championId"] = json!(84);
        akali["name"] = json!("Akali");
        draft.champ_select(&state, &akali);
        let intel: Vec<Request> = issued(&draft)
            .into_iter()
            .filter(|request| matches!(request, Request::DraftIntel { .. }))
            .collect();
        assert_eq!(intel.len(), 2);
        let answer = json!({
            "heuristic": true,
            "ally": { "engage": 1, "known": 1, "unknown": 0 },
            "enemy": { "engage": 1, "known": 1, "unknown": 0 },
            "matchups": [], "warnings": ["comp.noAp"],
        });
        draft.answer(&state, &intel[0], Ok(answer.clone()));
        assert!(
            state.live.session.peek().view(Lang::En).comp.is_none(),
            "the old pick's analysis"
        );
        draft.answer(&state, &intel[0], Err("late".to_owned()));
        draft.answer(&state, &intel[1], Ok(answer));
        let comp = state
            .live
            .session
            .peek()
            .view(Lang::En)
            .comp
            .expect("the current analysis");
        assert_eq!(comp.warnings.len(), 1);
        // The failure of the current request clears it, one of an old one not.
        draft.answer(&state, &intel[0], Err("late".to_owned()));
        assert!(state.live.session.peek().view(Lang::En).comp.is_some());
        draft.answer(&state, &intel[1], Err("down".to_owned()));
        assert!(state.live.session.peek().view(Lang::En).comp.is_none());
    });
}

#[test]
fn a_late_suggestion_after_the_pick_is_dropped_and_a_click_selects_the_champion() {
    in_runtime(|| {
        let state = AppState::new();
        let draft = state.live.clone();
        draft.gameflow(&state, "ChampSelect");
        let mut prepick = jinx(json!([]));
        prepick["championId"] = json!(0);
        prepick["name"] = Value::Null;
        draft.champ_select(&state, &prepick);
        let ask = issued(&draft)
            .into_iter()
            .find(|request| matches!(request, Request::PickSuggestions { .. }))
            .expect("the advisor asks");
        let suggestions = json!({ "suggestions": [{ "championId": 103, "name": "Ahri", "score": 0.6, "ownGames": 1, "heuristic": "FAVORED" }] });
        // Answered while still open: the row shows, a click picks Ahri.
        draft.answer(&state, &ask, Ok(suggestions.clone()));
        assert!(matches!(
            state.live.session.peek().view(Lang::En).advisor,
            Some(AdvisorView::Rows(_))
        ));
        draft.pick_suggestion(&state, 0);
        assert_eq!(
            state
                .data
                .champion
                .current
                .peek()
                .as_ref()
                .map(|pick| pick.id),
            Some(103)
        );
        assert_eq!(*state.active_tab.peek(), companion_core::shell::TabId::Recs);
        assert_eq!(
            state
                .prefs()
                .peek()
                .get(companion_core::prefs::keys::CURRENT_CHAMP),
            None,
            "a running champ select keeps `currentChamp` (activeMatchContext)"
        );

        // The own pick hides the advisor; the late answers of the old request
        // stay out, success or failure.
        draft.champ_select(&state, &jinx(json!([])));
        draft.answer(&state, &ask, Ok(suggestions));
        draft.answer(&state, &ask, Err("late".to_owned()));
        assert!(state.live.session.peek().view(Lang::En).advisor.is_none());
    });
}

#[test]
fn the_first_asset_version_reaches_the_shared_match_and_the_chain_runs_on() {
    use crate::data::static_data::CatalogState;
    use companion_core::assets_url::StaticMeta;
    in_runtime(|| {
        let state = AppState::new();
        let draft = state.live.clone();
        let shared = |state: &AppState| {
            state
                .overlay
                .facts_peek()
                .match_context
                .clone()
                .expect("the match is shared")
        };
        let waiting = |draft: &DraftHandle| -> Vec<u64> {
            draft
                .waits
                .peek()
                .meta
                .iter()
                .map(|(seq, _)| *seq)
                .collect()
        };
        // The catalogs still load: the match has no version yet.
        draft.gameflow(&state, "ChampSelect");
        draft.champ_select(&state, &jinx(json!([])));
        assert_eq!(shared(&state).champion_id, Some(222));
        assert_eq!(shared(&state).asset_version, None);
        assert_eq!(waiting(&draft), [1], "the chain waits for the meta");
        let asked = issued(&draft).len();

        // The meta arrives; the next snapshot of the same match carries it.
        let mut catalogs = state.data.static_data.state;
        let mut loaded = catalogs.peek().clone();
        loaded.meta = CatalogState::Ready(StaticMeta {
            version: "16.18.1".to_owned(),
            champions: Default::default(),
            runes: Default::default(),
            spells: Default::default(),
            rune_trees: None,
        });
        catalogs.set(loaded);
        draft.champ_select(&state, &jinx(json!([])));
        assert_eq!(
            shared(&state).asset_version.as_deref(),
            Some("16.18.1"),
            "the shared match has the version"
        );
        assert_eq!(shared(&state).champion_id, Some(222));
        // The chain did not start over: still the first wait, nothing asked.
        assert_eq!(waiting(&draft), [1]);
        assert_eq!(issued(&draft).len(), asked);
        assert_eq!(
            draft
                .session
                .peek()
                .context()
                .and_then(|context| context.asset_version.clone()),
            None,
            "the identity stays unversioned"
        );
    });
}

#[test]
fn the_commands_carry_the_session_arguments_and_their_answers_are_checked() {
    let backend = Scripted::new(false, |cmd, _args| match cmd {
        CommandName::GetPickSuggestions => {
            Ok(json!({ "suggestions": [{ "championId": 103, "score": "0.6" }] }))
        }
        CommandName::GetDraftIntel => Ok(
            json!({ "heuristic": true, "ally": null, "enemy": { "known": 1 }, "matchups": [], "warnings": [] }),
        ),
        CommandName::GetProfileFor => Ok(Value::Null),
        _ => Err("no".to_owned()),
    });
    let suggestions = Request::PickSuggestions {
        seq: 1,
        args: json!({ "enemyIds": [157], "position": "MID", "tier": "emerald", "region": "GLOBAL" }),
    };
    // A score the contract types as a number fails the typed check.
    assert!(wait(fetch(&backend, &suggestions)).is_err());
    let intel = Request::DraftIntel {
        seq: 1,
        champion: json!(103),
        position: "MID".to_owned(),
        args: json!({ "myChampionId": 103, "allyIds": [], "enemyIds": [157] }),
    };
    // A null team survives the check as null.
    assert_eq!(
        wait(fetch(&backend, &intel)).expect("the intel passes"),
        json!({ "heuristic": true, "ally": null, "enemy": { "known": 1 }, "matchups": [], "warnings": [] })
    );
    let profile = Request::Profile {
        seq: 1,
        row: 0,
        args: json!({ "puuid": "p" }),
    };
    assert_eq!(
        wait(fetch(&backend, &profile)),
        Ok(Value::Null),
        "null is no data, not an error"
    );
    assert_eq!(
        *backend.calls.borrow(),
        [
            (
                "get_pick_suggestions".to_owned(),
                json!({ "enemyIds": [157], "position": "MID", "tier": "emerald", "region": "GLOBAL" })
            ),
            (
                "get_draft_intel".to_owned(),
                json!({ "myChampionId": 103, "allyIds": [], "enemyIds": [157] })
            ),
            ("get_profile_for".to_owned(), json!({ "puuid": "p" })),
        ]
    );
}

#[test]
fn a_hidden_draft_issues_only_the_latest_scout_and_meta_chain_on_resume() {
    in_runtime(|| {
        let state = AppState::new();
        let draft = &state.live;
        draft.gameflow(&state, "ChampSelect");
        draft.set_document_hidden(&state, true);
        for (champion, puuid) in [(86, "old"), (412, "current")] {
            draft.champ_select(
                &state,
                &jinx(json!([{ "championId": champion, "puuid": puuid }])),
            );
        }
        assert!(issued(draft).is_empty());
        assert!(draft.waits.peek().meta.is_empty());
        draft.set_document_hidden(&state, false);
        draft.tick(&state);
        let profiles: Vec<_> = issued(draft)
            .into_iter()
            .filter_map(|request| match request {
                Request::Profile { args, .. } => Some(args),
                _ => None,
            })
            .collect();
        assert_eq!(profiles, [json!({"puuid": "current"})]);
        assert_eq!(draft.waits.peek().meta.len(), 1);
    });
}

#[test]
fn hidden_live_serves_only_an_enabled_skill_panel_and_pauses_mid_chain() {
    use companion_core::overlay::profiles::PROFILES_KEY;
    use companion_core::prefs::keys::{SKILLS_V1, SKILL_ORDER_V1};
    in_runtime(|| {
        let state = AppState::new();
        let draft = &state.live;
        let master = |enabled, revision| {
            state.overlay.modify(|model| {
                assert!(model
                    .control
                    .accept(&json!({"enabled":enabled,"revision":revision})));
            });
        };
        draft.set_document_hidden(&state, true);
        master(false, 1);
        let mut live = jinx(json!([]));
        live["inGame"] = json!(true);
        live["champion"] = json!("Jinx");
        live["abilities"] = json!({"Q":1});
        live["team"] = json!("ORDER");
        live["players"] = json!([
            {"champion":"Caitlyn", "team":"CHAOS", "position":"ADC"},
            {"champion":"Lulu", "team":"CHAOS", "position":"SUPPORT"}
        ]);
        state.board.live(&state, &live);
        assert!(draft.waits.peek().meta.is_empty());
        state.with_store(|store| store.set_item(SKILLS_V1, "0"));
        master(true, 2);
        draft.tick(&state);
        assert!(draft.waits.peek().meta.is_empty());
        state.with_store(|store| {
            store.remove_item(SKILLS_V1);
            store.set_item(
                PROFILES_KEY,
                r#"{"version":1,"automatic":true,"byContext":{"RIFT":{"hidden":["skills"]}}}"#,
            );
        });
        draft.tick(&state);
        assert!(draft.waits.peek().meta.is_empty());
        assert!(issued(draft).is_empty());
        state.with_store(|store| store.remove_item(PROFILES_KEY));
        draft.tick(&state);
        complete_joined_meta(&state);
        draft.check_waits(&state);
        let generation = held_item_generation(&state);
        master(false, 3);
        answer_recommendation(draft, &state);
        assert!(draft.take_item_wait().is_none());
        master(true, 4);
        draft.tick(&state);
        let mut wait = draft
            .take_item_wait()
            .expect("only the skill panel needs the order");
        assert!(poll_item_once(&mut wait).is_none());
        state.data.static_data.state.with_state(|catalog| {
            catalog.apply_items(generation, Ok(ready_boots()), SystemClock.now_ms());
        });
        state.data.static_data.gates().items.release(generation);
        assert!(poll_item_once(&mut wait).is_some());
        let orders: Value = state.prefs().peek().get_json(SKILL_ORDER_V1).unwrap();
        assert_eq!(orders["222"]["order"][0], "Q");
        assert!(matches!(
            issued(draft).as_slice(),
            [Request::Recommendations { .. }]
        ));
        draft.set_document_hidden(&state, false);
        draft.catalog_changed(&state);
        let requests = issued(draft);
        let [Request::Recommendations { .. }, syn @ Request::Synergies { .. }] =
            requests.as_slice()
        else {
            panic!("expected one live chain, got {requests:?}");
        };
        let opponents = || {
            draft
                .session
                .peek()
                .banner()
                .matchup
                .as_ref()
                .expect("bot duo")
                .opponents
                .clone()
        };
        assert!(opponents().iter().all(|chip| chip.wr.is_none()));
        draft.answer(
            &state,
            syn,
            Ok(json!({
                "position": "ADC",
                "counters": [{"championId": 51, "winRate": 0.468}],
                "matchups": [{"championId": 117, "winRate": 0.503}]
            })),
        );
        let chips = opponents();
        assert_eq!(chips[0].name, "Caitlyn");
        let rate = chips[0]
            .wr
            .as_ref()
            .expect("live counter without a Champs visit");
        assert_eq!(rate.text, "46.8%");
        assert_eq!(rate.class, "mu-wr bad");
        assert_eq!(chips[1].name, "Lulu");
        assert!(chips[1].wr.is_none(), "only counters get a badge");
        state.board.live(&state, &live);
        assert_eq!(opponents(), chips, "the next live tick keeps the badge");

        draft.set_document_hidden(&state, true);
        master(false, 5);
        live["sessionKey"] = json!("next-match");
        state.board.live(&state, &live);
        assert_eq!(
            issued(draft),
            requests,
            "no hidden request for the next match"
        );
        assert!(
            opponents().iter().all(|chip| chip.wr.is_none()),
            "no stale rates"
        );
    });
}

#[test]
fn an_ended_draft_never_sends_its_deferred_advisor_request() {
    in_runtime(|| {
        let state = AppState::new();
        let draft = &state.live;
        draft.gameflow(&state, "ChampSelect");
        state.switch_tab(companion_core::shell::TabId::Profile);
        let mut prepick = jinx(json!([]));
        prepick["championId"] = json!(0);
        prepick["name"] = Value::Null;
        draft.champ_select(&state, &prepick);
        assert!(issued(draft).is_empty());
        draft.gameflow(&state, "Lobby");
        state.switch_tab(companion_core::shell::TabId::Live);
        assert!(issued(draft).is_empty());
    });
}

#[test]
fn a_hidden_document_stops_the_clock_and_showing_it_catches_up_at_once() {
    in_runtime(|| {
        let state = AppState::new();
        let draft = state.live.clone();
        draft.now_override.set(Some(0.0));
        draft.gameflow(&state, "ChampSelect");
        draft.champ_select(
            &state,
            &json!({
                "seq": 1, "active": true, "championId": 0, "myTeam": [], "theirTeam": [],
                "timer": { "phase": "BAN_PICK", "isFinished": false, "adjustedTimeLeftInPhase": 22000 },
            }),
        );
        assert_eq!(timer_clock(&state), "22");
        // Hidden: the seconds pass, the clock stands.
        draft.set_document_hidden(&state, true);
        draft.now_override.set(Some(5000.0));
        draft.tick(&state);
        assert_eq!(timer_clock(&state), "22");
        // Visible again with the live tab active: it catches up at once.
        draft.set_document_hidden(&state, false);
        assert_eq!(timer_clock(&state), "17");
        // On another tab, showing the document catches nothing up.
        state.switch_tab(companion_core::shell::TabId::Profile);
        draft.set_document_hidden(&state, true);
        draft.now_override.set(Some(9000.0));
        draft.set_document_hidden(&state, false);
        assert_eq!(timer_clock(&state), "17");
        draft.tick(&state);
        assert_eq!(timer_clock(&state), "17", "the tab is not the live tab");
        // Back on the live tab, it catches up at once, before the next tick.
        state.switch_tab(companion_core::shell::TabId::Live);
        assert_eq!(timer_clock(&state), "13");
    });
}

#[test]
fn switching_to_the_live_tab_catches_the_clock_up_unless_the_document_is_hidden() {
    use companion_core::shell::TabId;
    in_runtime(|| {
        let state = AppState::new();
        let draft = state.live.clone();
        draft.now_override.set(Some(0.0));
        draft.gameflow(&state, "ChampSelect");
        draft.champ_select(
            &state,
            &json!({
                "seq": 1, "active": true, "championId": 0, "myTeam": [], "theirTeam": [],
                "timer": { "phase": "BAN_PICK", "isFinished": false, "adjustedTimeLeftInPhase": 30000 },
            }),
        );
        assert_eq!(timer_clock(&state), "30");
        state.switch_tab(TabId::Profile);
        draft.now_override.set(Some(4000.0));
        draft.tick(&state);
        assert_eq!(timer_clock(&state), "30", "an inactive tab does not tick");
        state.switch_tab(TabId::Live);
        assert_eq!(timer_clock(&state), "26", "the switch itself ticks");
        // A switch to the live tab while the document is hidden stays still.
        state.switch_tab(TabId::Profile);
        draft.set_document_hidden(&state, true);
        draft.now_override.set(Some(9000.0));
        state.switch_tab(TabId::Live);
        assert_eq!(
            timer_clock(&state),
            "26",
            "the hidden document keeps the clock"
        );
        draft.set_document_hidden(&state, false);
        assert_eq!(timer_clock(&state), "21");
        // A switch to another tab does not tick.
        draft.now_override.set(Some(12000.0));
        state.switch_tab(TabId::Recs);
        assert_eq!(timer_clock(&state), "21");
    });
}

/// A catalog answer whose champion 222 is Jinx, so the live recommendation
/// can resolve the slug after the meta chain settles.
fn jinx_meta() -> Value {
    json!({
        "version": "16.18.1",
        "champions": {
            "222": { "slug": "jinx", "name": "Jinx" },
            "51": { "slug": "caitlyn", "name": "Caitlyn" },
            "117": { "slug": "lulu", "name": "Lulu" }
        },
        "runes": {},
        "spells": {},
    })
}

/// The meta load `champ_select` joined (the number in `waits.meta`) completes
/// as a successful catalog, the way a `get_static_meta` answer does.
fn complete_joined_meta(state: &AppState) {
    use crate::data::static_data::{meta_reply_of, StateCell};
    let chain = state
        .live
        .waits
        .peek()
        .meta
        .first()
        .expect("champ select joined a meta load")
        .1;
    state.data.static_data.state.with_state(|catalog| {
        // A pristine catalog joins chain 1 before any load exists. The
        // manifest has to be known first, or `start` only waits for it.
        let items = catalog.items.clone();
        *catalog = crate::data::static_data::StaticDataState::knowing_manifest("16.18.1", 0);
        catalog.items = items;
        catalog.start("", 0);
        catalog.apply_meta_answer(chain, meta_reply_of(Ok(jinx_meta())), 0);
    });
    assert_eq!(
        state.data.static_data.state.peek().meta_outcome(chain),
        Some(Ok(())),
        "the joined meta chain settled"
    );
}

/// A champ select whose recommendation parked its item wait on the held
/// catalog generation, with nothing queued yet.
fn live_rec_parked() -> (
    AppState,
    DraftHandle,
    u64,
    u64,
    Rc<crate::data::static_data::Gates>,
    ItemWait,
) {
    let state = AppState::new();
    let draft = state.live.clone();
    draft.gameflow(&state, "ChampSelect");
    draft.champ_select(&state, &jinx(json!([])));
    complete_joined_meta(&state);
    draft.check_waits(&state);
    // `complete_joined_meta` replaces the catalog and `start("")` begins
    // the item load. `load_items` joins that generation.
    let generation = held_item_generation(&state);
    let gates = state.data.static_data.gates();
    let seq = answer_recommendation(&draft, &state);
    let mut item_wait = draft
        .take_item_wait()
        .expect("the recommendation parked the item wait");
    assert!(
        poll_item_once(&mut item_wait).is_none(),
        "the joined item load is still held"
    );
    assert!(
        draft.waits.peek().items.is_empty(),
        "nothing is queued while load_items is still waiting"
    );
    (state, draft, seq, generation, gates, item_wait)
}

/// `await LolData.load()` of the live recommendation (ui/main.js:1469): the
/// item table is asked before the recommendation is kept, and a chain that
/// was replaced meanwhile never joins the wait.
#[test]
fn the_live_recommendation_waits_for_the_item_table_and_a_replaced_chain_never_joins() {
    in_runtime(|| {
        let (state, draft, seq, generation, gates, mut item_wait) = live_rec_parked();
        assert_eq!(
            state.board.board.peek().panel_calls,
            0,
            "nothing is painted before the table"
        );
        assert!(draft.session.peek().live_recommendation().is_none());
        // A newer champ select replaces the chain while the first poll hangs.
        let mut akali = jinx(json!([]));
        akali["championId"] = json!(84);
        akali["name"] = json!("Akali");
        draft.champ_select(&state, &akali);
        state.data.static_data.state.with_state(|catalog| {
            catalog.apply_items(generation, Ok(ready_boots()), SystemClock.now_ms());
        });
        gates.items.release(generation);
        assert!(
            poll_item_once(&mut item_wait).is_some(),
            "releasing the generation lets the parked wait finish"
        );
        assert!(
            draft
                .waits
                .peek()
                .items
                .iter()
                .all(|(waiting, _, _)| *waiting != seq),
            "the replaced chain never joins the wait"
        );
        assert!(draft.session.peek().live_recommendation().is_none());
    });
}

/// The same chain, once `load_items` returned and the table is ready, paints.
#[test]
fn the_live_recommendation_paints_once_the_item_table_is_ready() {
    in_runtime(|| {
        let (state, draft, _seq, generation, gates, mut item_wait) = live_rec_parked();
        state.data.static_data.state.with_state(|catalog| {
            catalog.apply_items(generation, Ok(ready_boots()), SystemClock.now_ms());
        });
        gates.items.release(generation);
        assert!(
            poll_item_once(&mut item_wait).is_some(),
            "releasing the generation lets the parked wait finish"
        );
        assert!(
            draft.session.peek().live_recommendation().is_some(),
            "a ready table paints the current chain"
        );
        assert!(state.board.board.peek().panel_calls > 0);
    });
}
