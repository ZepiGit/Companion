//! The chains behind the overlay switches against a scripted backend. The
//! backend answers at once or holds an answer until the test settles it, so a
//! reply can arrive after a newer one: `Ok` and `Err` alike must then leave
//! the state alone. The golden replays (`controls/*`, `loadscreen/*` of
//! companion-core's `overlay_cards.json`) run through the real chains and
//! compare the commands and the observed state with the running JS.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use companion_app::settings::overlay::runtime::{self, OverlayHandle, OverlayHost};
use companion_core::i18n::{t, Lang};
use companion_core::overlay_cards::control::ActionKind;
use companion_core::overlay_cards::hold::Direction;
use companion_core::overlay_cards::model::{ARAM_HEAL, AUGMENTS, ITEMS, JUNGLER, LOADSCREEN};
use companion_core::prefs::PrefStore;
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use dioxus::prelude::*;
use futures_util::stream::Stream;
use serde_json::{json, Value};

// ---- the scripted world ----------------------------------------------------------------------

type Reply = Result<Value, String>;

/// One command's answer: given at once, or held until the test settles it.
enum Answer {
    Now(Reply),
    Hold,
}

/// A held answer: the future polls it until the test fills it in.
type Slot = Rc<RefCell<Option<Reply>>>;

#[derive(Default)]
struct Script {
    calls: RefCell<Vec<(String, Value)>>,
    answers: RefCell<HashMap<String, VecDeque<Answer>>>,
    held: RefCell<HashMap<String, VecDeque<Slot>>>,
}

struct Wait(Slot);

impl Future for Wait {
    type Output = Reply;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Reply> {
        match self.0.borrow_mut().take() {
            Some(reply) => Poll::Ready(reply),
            None => Poll::Pending,
        }
    }
}

impl Script {
    fn answer(&self, command: &str, answers: impl IntoIterator<Item = Answer>) {
        self.answers
            .borrow_mut()
            .entry(command.to_owned())
            .or_default()
            .extend(answers);
    }

    fn names(&self) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    }

    fn calls_of(&self, command: &str) -> Vec<Value> {
        self.calls
            .borrow()
            .iter()
            .filter(|(name, _)| name == command)
            .map(|(_, args)| args.clone())
            .collect()
    }

    /// Fills in the oldest held answer of `command`.
    fn settle(&self, command: &str, reply: Reply) {
        let slot = self
            .held
            .borrow_mut()
            .get_mut(command)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| panic!("no held answer for {command}"));
        *slot.borrow_mut() = Some(reply);
    }
}

impl Backend for Script {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Reply {
        let name = cmd.as_str().to_owned();
        self.calls.borrow_mut().push((name.clone(), args));
        let next = self
            .answers
            .borrow_mut()
            .get_mut(&name)
            .and_then(VecDeque::pop_front);
        match next {
            Some(Answer::Now(reply)) => reply,
            Some(Answer::Hold) => {
                let slot: Slot = Rc::default();
                self.held
                    .borrow_mut()
                    .entry(name)
                    .or_default()
                    .push_back(slot.clone());
                Wait(slot).await
            }
            None => Ok(Value::Null),
        }
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        futures_util::stream::empty()
    }
}

/// The storage flush the chains await: it answers at once unless the test
/// holds it.
#[derive(Default)]
struct FlushScript {
    results: RefCell<VecDeque<Option<Result<(), String>>>>,
    held: RefCell<VecDeque<Slot2>>,
}

type Slot2 = Rc<RefCell<Option<Result<(), String>>>>;

struct WaitFlush(Slot2);

impl Future for WaitFlush {
    type Output = Result<(), String>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.0.borrow_mut().take() {
            Some(result) => Poll::Ready(result),
            None => Poll::Pending,
        }
    }
}

struct FakeHost {
    overlay: OverlayHandle,
    store: RefCell<PrefStore>,
    backend: Script,
    flush: FlushScript,
    lang: Cell<Lang>,
    in_game: Cell<bool>,
    now: Cell<f64>,
    sleeps: RefCell<Vec<u64>>,
    logs: RefCell<Vec<String>>,
    checked: RefCell<Vec<(String, bool)>>,
    writes: RefCell<Vec<(String, Option<String>)>>,
}

impl FakeHost {
    fn new(entries: &[(&str, &str)]) -> Self {
        let mut all: Vec<(String, String)> = vec![("uiLang_v1".to_owned(), "en".to_owned())];
        all.extend(
            entries
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned())),
        );
        Self {
            overlay: OverlayHandle::new(),
            store: RefCell::new(PrefStore::with_snapshot("main", all)),
            backend: Script::default(),
            flush: FlushScript::default(),
            lang: Cell::new(Lang::En),
            in_game: Cell::new(false),
            now: Cell::new(1_700_000_000_000.0),
            sleeps: RefCell::default(),
            logs: RefCell::default(),
            checked: RefCell::default(),
            writes: RefCell::default(),
        }
    }

    fn stored(&self, key: &str) -> Option<String> {
        self.store.borrow().get(key).map(str::to_owned)
    }

    /// The write the page's flush would reject: the next flush fails and the
    /// store rolls the value back like a failed storage write.
    fn flush_fails_once(&self) {
        self.flush
            .results
            .borrow_mut()
            .push_back(Some(Err("disk full".to_owned())));
    }

    fn hold_flush(&self) -> Slot2 {
        let slot: Slot2 = Rc::default();
        self.flush.held.borrow_mut().push_back(slot.clone());
        self.flush.results.borrow_mut().push_back(None);
        slot
    }
}

impl OverlayHost for FakeHost {
    type Backend = Script;

    fn backend(&self) -> &Script {
        &self.backend
    }

    fn overlay(&self) -> &OverlayHandle {
        &self.overlay
    }

    fn with_store<R>(&self, read: impl FnOnce(&PrefStore) -> R) -> R {
        read(&self.store.borrow())
    }

    fn store_set(&self, key: &str, value: &str) {
        let changed = self.store.borrow_mut().set_item(key, value).is_some();
        self.writes
            .borrow_mut()
            .push((key.to_owned(), Some(value.to_owned())));
        if changed {
            self.overlay.storage_changed(key, &self.store.borrow());
        }
    }

    fn store_remove(&self, key: &str) {
        self.store.borrow_mut().remove_item(key);
        self.writes.borrow_mut().push((key.to_owned(), None));
        self.overlay.storage_changed(key, &self.store.borrow());
    }

    async fn flush(&self) -> Result<(), String> {
        let next = self.flush.results.borrow_mut().pop_front();
        match next {
            None => Ok(()),
            Some(Some(Ok(()))) => Ok(()),
            Some(Some(Err(error))) => {
                // A failed write rolls its visible value back.
                Err(error)
            }
            Some(None) => {
                let slot = self
                    .flush
                    .held
                    .borrow_mut()
                    .pop_front()
                    .expect("a held flush");
                WaitFlush(slot).await
            }
        }
    }

    fn now_ms(&self) -> f64 {
        self.now.get()
    }

    fn lang(&self) -> Lang {
        self.lang.get()
    }

    fn in_game(&self) -> bool {
        self.in_game.get()
    }

    async fn sleep(&self, ms: u64) {
        self.sleeps.borrow_mut().push(ms);
    }

    fn log(&self, line: &str) {
        self.logs.borrow_mut().push(line.to_owned());
    }

    fn sync_checked(&self, id: &str, checked: bool) {
        self.checked.borrow_mut().push((id.to_owned(), checked));
    }
}

/// Runs the tasks until a full pass moves none of them.
struct Tasks(Vec<Pin<Box<dyn Future<Output = ()>>>>);

impl Tasks {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn spawn(&mut self, task: impl Future<Output = ()> + 'static) {
        self.0.push(Box::pin(task));
        self.run();
    }

    fn run(&mut self) {
        let mut cx = Context::from_waker(Waker::noop());
        for _ in 0..32 {
            self.0
                .retain_mut(|task| task.as_mut().poll(&mut cx).is_pending());
        }
    }
}

/// Signals need a runtime; a rebuilt virtual DOM provides one. Dioxus
/// swallows a panic inside a component, so the outcome is carried out and
/// re-raised here.
fn in_runtime(check: impl Fn() + Clone + 'static) {
    type Outcome = std::thread::Result<()>;
    let outcome: Rc<RefCell<Option<Outcome>>> = Rc::new(RefCell::new(None));
    let slot = outcome.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            *slot.borrow_mut() = Some(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                &check,
            )));
            rsx! {}
        },
        (),
    );
    dom.rebuild_in_place();
    let outcome = outcome.borrow_mut().take();
    match outcome {
        Some(Ok(())) => {}
        Some(Err(panic)) => std::panic::resume_unwind(panic),
        None => panic!("the check never ran"),
    }
}

/// A host with the cards bound, the master on and every owner answered.
fn bound_host(entries: &[(&str, &str)]) -> Rc<FakeHost> {
    let host = Rc::new(FakeHost::new(entries));
    host.overlay.modify(|model| {
        model
            .control
            .control
            .accept(&json!({ "enabled": true, "revision": 0 }));
    });
    runtime::bind(&*host);
    host
}

fn default_jungle() -> Value {
    json!({
        "schemaVersion": 1, "revision": 0, "sessionKey": null, "gameTime": null, "status": "disabled",
        "reason": null,
        "config": { "enabled": false, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
        "observedAtUnixMs": 0, "geometry": null, "jungler": null, "probability": null, "sighting": null,
    })
}

fn relic(status: &str, revision: i64) -> Value {
    let relics: Vec<Value> = (1..=4)
        .map(|i| json!({ "id": format!("heal:{i}"), "state": "unknown", "pickupGameTime": null, "nextSpawnGameTime": null, "assumption": null }))
        .collect();
    json!({
        "schemaVersion": 1, "revision": revision, "sessionKey": null, "status": status, "reason": null,
        "observedAtUnixMs": null, "relics": relics,
    })
}

fn view_of(host: &FakeHost, index: usize) -> companion_core::overlay_cards::card::CardView {
    host.overlay.peek(|model| model.card_view(index))
}

fn status_of(host: &FakeHost, index: usize) -> String {
    let view = view_of(host, index);
    companion_core::overlay_cards::card::status_text(&view, host.lang.get())
}

// ---- golden replays --------------------------------------------------------------------------------

fn golden_cases(prefix: &str) -> Vec<Value> {
    let text = include_str!("../../companion-core/tests/golden/overlay_cards.json");
    let file: Value = serde_json::from_str(text).expect("the golden parses");
    file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .filter(|case| case["id"].as_str().is_some_and(|id| id.starts_with(prefix)))
        .cloned()
        .collect()
}

fn lang_of(code: &str) -> Lang {
    Lang::from_code(code).expect("a language")
}

#[test]
fn the_master_and_action_chains_reproduce_the_js_golden() {
    in_runtime(|| {
        let cases = golden_cases("controls/");
        assert!(cases.len() >= 20);
        for case in cases {
            let spec = &case.pointer("/args/1").expect("a spec").clone();
            let host = Rc::new(FakeHost::new(&[]));
            host.lang
                .set(lang_of(spec["lang"].as_str().unwrap_or("en")));
            host.backend
                .answer("set_overlay_control", (0..8).map(|_| Answer::Hold));
            host.backend
                .answer("set_overlay_move_mode", (0..8).map(|_| Answer::Hold));
            host.backend
                .answer("preview_overlay", (0..8).map(|_| Answer::Hold));
            match spec.get("control") {
                Some(Value::Null) => {}
                Some(snapshot) => {
                    host.overlay.modify(|model| {
                        model
                            .control
                            .control
                            .accept(&json!({ "enabled": true, "revision": 0 }));
                        model.control.control.accept(snapshot);
                    });
                }
                None => {
                    host.overlay.modify(|model| {
                        model
                            .control
                            .control
                            .accept(&json!({ "enabled": true, "revision": 0 }));
                    });
                }
            }
            runtime::bind(&*host);
            let mut tasks = Tasks::new();
            let observe = |host: &FakeHost| {
                let view = host
                    .overlay
                    .peek(|model| model.control.view(host.in_game.get()));
                let calls: Vec<String> = host
                    .backend
                    .names()
                    .into_iter()
                    .filter(|name| {
                        [
                            "set_overlay_control",
                            "preview_overlay",
                            "set_overlay_move_mode",
                        ]
                        .contains(&name.as_str())
                    })
                    .collect();
                json!({
                    "toggle": {
                        "checked": view.toggle_checked, "disabled": view.toggle_disabled,
                        "busy": if view.toggle_busy { json!("true") } else { Value::Null },
                        "title": null, "titleKey": null,
                    },
                    "statusKey": view.status_key, "statusText": t(view.status_key, host.lang.get()),
                    "statusError": view.status_error.unwrap_or(false).to_string(),
                    "preview": { "disabled": view.preview_disabled, "key": view.preview_key },
                    "move": { "disabled": view.move_disabled, "key": view.move_key },
                    "minimap": view.minimap_disabled, "relicOpen": view.relic_open_disabled,
                    "calls": calls,
                })
            };
            let mut views = vec![observe(&host)];
            let mut last_action: Option<&str> = None;
            for op in spec["ops"].as_array().expect("ops") {
                let kind_of = |name: &str| {
                    if name == "preview" {
                        ActionKind::Preview
                    } else {
                        ActionKind::Move
                    }
                };
                match op["op"].as_str().expect("an op") {
                    "control" => {
                        host.overlay.modify(|model| {
                            model.control.accept(&op["payload"]);
                        });
                    }
                    "master" => {
                        let host = host.clone();
                        let desired = op["checked"].as_bool().expect("a state");
                        tasks.spawn(async move { runtime::change_master(&*host, desired).await });
                    }
                    "settle-master" => {
                        let reply = match op["error"].as_str() {
                            Some(error) => Err(error.to_owned()),
                            None => Ok(op["value"].clone()),
                        };
                        // Only a started save has an answer to settle.
                        if host
                            .backend
                            .held
                            .borrow()
                            .get("set_overlay_control")
                            .is_some_and(|slots| !slots.is_empty())
                        {
                            host.backend.settle("set_overlay_control", reply);
                        }
                        tasks.run();
                    }
                    "action" | "preview" | "move" | "minimap" => {
                        let kind = kind_of(if op["op"] == "action" {
                            op["kind"].as_str().unwrap_or("move")
                        } else {
                            op["op"].as_str().unwrap_or("move")
                        });
                        let before = host.backend.names().len();
                        let host2 = host.clone();
                        tasks.spawn(async move { runtime::change_action(&*host2, kind).await });
                        if host.backend.names().len() > before {
                            last_action = Some(kind.command());
                        }
                    }
                    "relic-open" => {
                        let before = host.backend.names().len();
                        let host2 = host.clone();
                        tasks.spawn(async move { runtime::open_calibration(&*host2).await });
                        if host.backend.names().len() > before {
                            last_action = Some("set_overlay_move_mode");
                        }
                    }
                    "settle-action" => {
                        let reply = match op["error"].as_str() {
                            Some(error) => Err(error.to_owned()),
                            None => Ok(Value::Null),
                        };
                        if let Some(command) = last_action.take() {
                            host.backend.settle(command, reply);
                        }
                        tasks.run();
                    }
                    "move-mode" => host
                        .overlay
                        .modify(|model| model.control.move_mode(&op["payload"])),
                    "game" => {
                        host.in_game.set(op["value"].as_bool().unwrap_or(false));
                        views.push(views.last().cloned().expect("a first view"));
                        continue;
                    }
                    "lang" => host
                        .lang
                        .set(lang_of(op["lang"].as_str().expect("a language"))),
                    _ => {}
                }
                views.push(observe(&host));
            }
            let expected = case["result"].as_array().expect("steps");
            assert_eq!(views.len(), expected.len(), "{}", case["id"]);
            for (step, (got, want)) in views.iter().zip(expected).enumerate() {
                assert_eq!(got, want, "{}: step {step}", case["id"]);
            }
        }
    });
}

#[test]
fn the_loading_screen_chains_reproduce_the_js_golden() {
    in_runtime(|| {
        let cases = golden_cases("loadscreen/");
        assert!(cases.len() >= 15);
        for case in cases {
            let spec = case.pointer("/args/1").expect("a spec").clone();
            let host = Rc::new(FakeHost::new(&[]));
            host.lang
                .set(lang_of(spec["lang"].as_str().unwrap_or("en")));
            let answer = |value: &Value| match value.get("error").and_then(Value::as_str) {
                Some(error) => Answer::Now(Err(error.to_owned())),
                None => Answer::Now(Ok(value.clone())),
            };
            host.backend.answer(
                "get_overlay_control",
                [Answer::Now(Ok(json!({ "enabled": true, "revision": 0 })))],
            );
            host.backend.answer(
                "get_relic_timers_snapshot",
                [Answer::Now(Ok(relic("off", 0)))],
            );
            host.backend.answer(
                "get_jungle_tracker_snapshot",
                [Answer::Now(Ok(default_jungle()))],
            );
            host.backend
                .answer("get_loadscreen_enabled", [answer(&spec["enabled"])]);
            if spec["live"].is_object() {
                host.backend.answer(
                    "get_loadscreen_live_enabled",
                    [Answer::Now(Err(spec["live"]["error"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned()))],
                );
            } else {
                host.backend.answer(
                    "get_loadscreen_live_enabled",
                    [Answer::Now(Ok(spec["live"][0].clone()))],
                );
            }
            host.backend.answer(
                "get_loadscreen_live_only_enabled",
                [Answer::Now(Ok(spec["live"][1].clone()))],
            );
            for command in [
                "set_loadscreen_enabled",
                "set_loadscreen_live_enabled",
                "set_loadscreen_live_only_enabled",
            ] {
                host.backend.answer(command, (0..8).map(|_| Answer::Hold));
            }
            host.overlay.modify(|model| {
                model
                    .control
                    .control
                    .accept(&json!({ "enabled": true, "revision": 0 }));
            });
            let mut tasks = Tasks::new();
            runtime::bind(&*host);
            {
                let host = host.clone();
                tasks.spawn(async move { runtime::hydrate(&*host).await });
            }
            let observe = |host: &FakeHost| {
                let (card, live) = host
                    .overlay
                    .peek(|model| (model.card_view(LOADSCREEN), model.loadscreen.live_view()));
                let lang = host.lang.get();
                let switch = |checked: bool, disabled: bool, titled: bool| {
                    json!({
                        "checked": checked, "disabled": disabled,
                        "busy": if live.busy { json!("true") } else { Value::Null },
                        "title": if titled { json!(t("settings.overlay.cards.failed", lang)) } else { Value::Null },
                        "titleKey": if titled { json!("settings.overlay.cards.failed") } else { Value::Null },
                    })
                };
                let calls: Vec<String> = host
                    .backend
                    .calls
                    .borrow()
                    .iter()
                    .filter(|(name, _)| name.contains("loadscreen"))
                    .map(|(name, args)| match args.get("enable") {
                        Some(enable) => format!("{name}:{enable}"),
                        None => name.clone(),
                    })
                    .collect();
                json!({
                    "state": card.state, "error": card.error.to_string(), "rootBusy": null,
                    "toggle": {
                        "checked": card.checked, "disabled": card.disabled,
                        "busy": if card.busy { json!("true") } else { Value::Null },
                        "title": if card.failed_title { json!(t("settings.overlay.cards.failed", lang)) } else { Value::Null },
                        "titleKey": if card.failed_title { json!("settings.overlay.cards.failed") } else { Value::Null },
                    },
                    "status": companion_core::overlay_cards::card::status_text(&card, lang),
                    "live": switch(live.live_checked, live.live_disabled, live.live_title),
                    "only": switch(live.only_checked, live.only_disabled, live.only_title),
                    "calls": calls,
                })
            };
            let mut views = vec![observe(&host)];
            let mut live_command: Option<&str> = None;
            for op in spec["ops"].as_array().expect("ops") {
                match op["op"].as_str().expect("an op") {
                    "change-ls" => {
                        let host = host.clone();
                        let desired = op["checked"].as_bool().expect("a state");
                        tasks.spawn(async move {
                            runtime::change_card(&*host, LOADSCREEN, desired).await
                        });
                    }
                    "settle-ls" => {
                        let reply = match op["error"].as_str() {
                            Some(error) => Err(error.to_owned()),
                            None => Ok(Value::Null),
                        };
                        if host
                            .backend
                            .held
                            .borrow()
                            .get("set_loadscreen_enabled")
                            .is_some_and(|slots| !slots.is_empty())
                        {
                            host.backend.settle("set_loadscreen_enabled", reply);
                        }
                        tasks.run();
                    }
                    "change-live" => {
                        let parent = op["which"] == "live";
                        let desired = op["checked"].as_bool().expect("a state");
                        let before = host.backend.names().len();
                        let host2 = host.clone();
                        tasks.spawn(async move {
                            runtime::change_live_switch(&*host2, parent, desired).await
                        });
                        if host.backend.names().len() > before {
                            live_command = Some(if parent {
                                "set_loadscreen_live_enabled"
                            } else {
                                "set_loadscreen_live_only_enabled"
                            });
                        }
                    }
                    "settle-live" => {
                        let reply = match op["error"].as_str() {
                            Some(error) => Err(error.to_owned()),
                            None => Ok(Value::Null),
                        };
                        if let Some(command) = live_command.take() {
                            host.backend.settle(command, reply);
                        }
                        tasks.run();
                    }
                    "lang" => host
                        .lang
                        .set(lang_of(op["lang"].as_str().expect("a language"))),
                    _ => {}
                }
                views.push(observe(&host));
                // The live tab hears the last confirmed live-page state.
                let step = views.len() - 1;
                let events = case["result"][step]["events"].as_array().expect("events");
                assert_eq!(
                    host.overlay.live_page_peek(),
                    events.last().and_then(Value::as_bool),
                    "{}: step {step}: the live page switch",
                    case["id"]
                );
            }
            let expected = case["result"].as_array().expect("steps");
            assert_eq!(views.len(), expected.len(), "{}", case["id"]);
            for (step, (got, want)) in views.iter().zip(expected).enumerate() {
                let mut want = want.clone();
                want.as_object_mut().expect("an object").remove("events");
                assert_eq!(got, &want, "{}: step {step}", case["id"]);
            }
        }
    });
}

// ---- the reply rules, Ok and Err alike ------------------------------------------------------------

#[test]
fn a_master_reply_that_a_newer_event_overtook_changes_nothing_whether_it_succeeds_or_fails() {
    in_runtime(|| {
        for outcome in [
            Ok(json!({ "enabled": true, "revision": 2 })),
            Err("late failure".to_owned()),
        ] {
            let host = bound_host(&[]);
            host.backend.answer("set_overlay_control", [Answer::Hold]);
            let mut tasks = Tasks::new();
            let started = host.clone();
            tasks.spawn(async move { runtime::change_master(&*started, false).await });
            assert_eq!(
                host.backend.calls_of("set_overlay_control"),
                [json!({ "enabled": false })]
            );
            host.overlay.modify(|model| {
                model
                    .control
                    .accept(&json!({ "enabled": false, "revision": 5 }));
            });
            host.backend.settle("set_overlay_control", outcome);
            tasks.run();
            host.overlay.peek(|model| {
                let state = model.control.control.get().expect("a state");
                assert_eq!(
                    (state.enabled, state.revision),
                    (false, 5),
                    "the newer event stays"
                );
                assert_eq!(
                    model.control.control.get_error(),
                    None,
                    "a late failure is not shown"
                );
            });
            assert!(host.logs.borrow().len() <= 1);
        }
    });
}

#[test]
fn the_master_switch_shows_the_confirmed_state_while_it_saves_and_after_a_refusal() {
    in_runtime(|| {
        let host = bound_host(&[]);
        host.backend.answer("set_overlay_control", [Answer::Hold]);
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::change_master(&*started, false).await });
        // While it saves the box stays on the confirmed state.
        assert_eq!(
            host.checked.borrow().last(),
            Some(&("overlay-master-toggle".to_owned(), true))
        );
        host.backend
            .settle("set_overlay_control", Err("disk full".to_owned()));
        tasks.run();
        assert_eq!(
            host.checked.borrow().last(),
            Some(&("overlay-master-toggle".to_owned(), true))
        );
        assert!(host
            .logs
            .borrow()
            .iter()
            .any(|line| line.contains("disk full")));
        let view = host.overlay.peek(|model| model.control.view(false));
        assert_eq!(view.status_key, "settings.overlay.failed");
    });
}

#[test]
fn a_storage_switch_confirms_after_the_flush_and_never_before() {
    in_runtime(|| {
        let host = bound_host(&[]);
        let flush = host.hold_flush();
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::change_card(&*started, ITEMS, false).await });
        assert_eq!(
            host.stored("itemProgress_v1").as_deref(),
            Some("0"),
            "the value is written at once"
        );
        let view = view_of(&host, ITEMS);
        assert!(
            view.busy && view.checked && view.disabled,
            "the card still shows the confirmed state: {view:?}"
        );
        assert_eq!(status_of(&host, ITEMS), "Saving… — Enabled");
        // A second change while it saves is ignored.
        let again = host.clone();
        tasks.spawn(async move { runtime::change_card(&*again, ITEMS, true).await });
        assert_eq!(host.writes.borrow().len(), 1);
        *flush.borrow_mut() = Some(Ok(()));
        tasks.run();
        let view = view_of(&host, ITEMS);
        assert!(!view.busy && !view.checked && !view.error);
        assert_eq!(status_of(&host, ITEMS), "Disabled");
    });
}

#[test]
fn a_storage_switch_whose_flush_fails_stays_confirmed_and_shows_the_failure() {
    in_runtime(|| {
        let host = bound_host(&[]);
        let flush = host.hold_flush();
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::change_card(&*started, ITEMS, false).await });
        // The store rolls the visible value back before the flush reports.
        host.store.borrow_mut().set_item("itemProgress_v1", "1");
        host.overlay
            .storage_changed("itemProgress_v1", &host.store.borrow());
        *flush.borrow_mut() = Some(Err("disk full".to_owned()));
        tasks.run();
        let view = view_of(&host, ITEMS);
        assert!(view.checked && view.error && !view.busy, "{view:?}");
        assert_eq!(
            status_of(&host, ITEMS),
            "Enabled — Could not save this setting."
        );
        assert!(host
            .logs
            .borrow()
            .iter()
            .any(|line| line.contains("disk full")));
    });
}

#[test]
fn the_augment_switch_hands_over_after_the_flush_and_takes_a_refusal_back() {
    in_runtime(|| {
        for superseded in [false, true] {
            let host = bound_host(&[]);
            host.backend
                .answer("set_augment_overlay_enabled", [Answer::Hold]);
            let mut tasks = Tasks::new();
            let started = host.clone();
            tasks.spawn(async move { runtime::change_card(&*started, AUGMENTS, true).await });
            assert_eq!(host.stored("mayhemTier_v1").as_deref(), Some("1"));
            assert_eq!(
                host.backend.calls_of("set_augment_overlay_enabled"),
                [json!({ "enabled": true })]
            );
            if superseded {
                // Another window confirms the key while the backend thinks.
                host.store.borrow_mut().set_item("mayhemTier_v1", "1");
                host.overlay
                    .storage_changed("mayhemTier_v1", &host.store.borrow());
            }
            host.backend.settle(
                "set_augment_overlay_enabled",
                Err("capture denied".to_owned()),
            );
            tasks.run();
            let view = view_of(&host, AUGMENTS);
            assert!(view.error, "the refusal shows");
            if superseded {
                assert_eq!(
                    host.stored("mayhemTier_v1").as_deref(),
                    Some("1"),
                    "a foreign confirmation is not rolled back"
                );
            } else {
                assert_eq!(
                    host.stored("mayhemTier_v1").as_deref(),
                    Some("0"),
                    "the stored value is taken back"
                );
            }
        }
    });
}

#[test]
fn an_augment_click_waits_for_the_startup_hand_over_and_its_failure_cannot_mark_the_newer_write() {
    in_runtime(|| {
        for startup in [Err("capture denied".to_owned()), Ok(Value::Null)] {
            let host = bound_host(&[]);
            host.backend.answer(
                "set_augment_overlay_enabled",
                [Answer::Hold, Answer::Now(Ok(Value::Null))],
            );
            let mut tasks = Tasks::new();
            let sync = host.clone();
            tasks.spawn(async move { runtime::sync_augments(&*sync).await });
            let click = host.clone();
            tasks.spawn(async move { runtime::change_card(&*click, AUGMENTS, true).await });
            // The click did not write and did not call before the hand-over ended.
            assert_eq!(host.stored("mayhemTier_v1"), None);
            assert_eq!(
                host.backend.calls_of("set_augment_overlay_enabled"),
                [json!({ "enabled": false })]
            );
            host.backend.settle("set_augment_overlay_enabled", startup);
            tasks.run();
            assert_eq!(host.stored("mayhemTier_v1").as_deref(), Some("1"));
            assert_eq!(
                host.backend.calls_of("set_augment_overlay_enabled"),
                [json!({ "enabled": false }), json!({ "enabled": true })]
            );
            let view = view_of(&host, AUGMENTS);
            assert!(view.checked, "the confirmed write shows");
            assert!(
                !view.error,
                "the older failure does not mark the newer write"
            );
        }
    });
}

#[test]
fn the_heal_relic_switch_takes_the_snapshot_the_backend_answers_with() {
    in_runtime(|| {
        let host = bound_host(&[]);
        host.overlay.modify(|model| {
            model.relic.accept(&relic("off", 0));
            model.confirmed_update(ARAM_HEAL, &PrefStore::new("main"));
        });
        host.backend.answer(
            "set_relic_tracker_enabled",
            [
                Answer::Now(Ok(relic("waiting", 1))),
                Answer::Now(Ok(json!({ "revision": 2 }))),
                Answer::Now(Err("disk full".to_owned())),
            ],
        );
        let mut tasks = Tasks::new();
        for expected in [Some(true), Some(true), Some(true)] {
            let started = host.clone();
            tasks.spawn(async move { runtime::change_card(&*started, ARAM_HEAL, true).await });
            let view = view_of(&host, ARAM_HEAL);
            if expected == Some(true)
                && host.backend.calls_of("set_relic_tracker_enabled").len() == 1
            {
                assert!(view.checked && !view.error, "a valid reply confirms");
            }
        }
        assert_eq!(host.backend.calls_of("set_relic_tracker_enabled").len(), 3);
        // The last two replies were an invalid snapshot and a refusal: the card
        // keeps the state it confirmed and shows the failure.
        let view = view_of(&host, ARAM_HEAL);
        assert!(view.error);
        assert!(host
            .logs
            .borrow()
            .iter()
            .any(|line| line.contains("Invalid relic tracker snapshot")));
    });
}

// ---- the details --------------------------------------------------------------------------------------

#[test]
fn an_opacity_write_that_fails_marks_the_global_line_and_a_good_one_clears_it() {
    in_runtime(|| {
        let host = bound_host(&[]);
        let mut tasks = Tasks::new();
        host.flush_fails_once();
        let started = host.clone();
        tasks.spawn(async move { runtime::change_opacity(&*started, "75").await });
        assert_eq!(host.stored("overlayOpacity_v1").as_deref(), Some("75"));
        let view = host.overlay.peek(|model| model.control.view(false));
        assert_eq!(view.status_key, "settings.overlay.cards.failed");
        let started = host.clone();
        tasks.spawn(async move { runtime::change_opacity(&*started, "80").await });
        let view = host.overlay.peek(|model| model.control.view(false));
        assert_eq!(view.status_key, "settings.overlay.enabled");
    });
}

#[test]
fn a_hold_row_change_writes_the_document_and_a_failed_flush_marks_its_card() {
    in_runtime(|| {
        let host = bound_host(&[(
            "overlayHold_v1",
            r#"{"skills":{"mode":"always","key":"X"}}"#,
        )]);
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::change_hold(&*started, 0, "panel", "hold", "C").await });
        assert_eq!(
            host.stored("overlayHold_v1").as_deref(),
            Some(r#"{"skills":{"mode":"always","key":"X"},"panel":{"mode":"hold","key":"C"}}"#),
            "the other rows are kept"
        );
        assert!(!view_of(&host, 0).error);
        host.flush_fails_once();
        let started = host.clone();
        tasks
            .spawn(async move { runtime::change_hold(&*started, 0, "panel", "always", "C").await });
        assert!(
            view_of(&host, 0).error,
            "the card the row sits in shows the failure"
        );
        assert_eq!(
            status_of(&host, 0),
            "Enabled — Could not save this setting."
        );
    });
}

#[test]
fn a_corrupt_hold_document_is_removed_and_a_primitive_one_takes_no_row() {
    in_runtime(|| {
        let host = bound_host(&[("overlayHold_v1", "{nope")]);
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move {
            runtime::change_hold(&*started, 2, "itemdiff", "always", "Tab").await
        });
        assert_eq!(
            host.writes.borrow()[0],
            ("overlayHold_v1".to_owned(), None),
            "the corrupt value goes first"
        );
        assert_eq!(
            host.stored("overlayHold_v1").as_deref(),
            Some(r#"{"itemdiff":{"mode":"always","key":"Tab"}}"#)
        );

        let host = bound_host(&[("overlayHold_v1", "5")]);
        let started = host.clone();
        tasks.spawn(async move {
            runtime::change_hold(&*started, 2, "itemdiff", "always", "Tab").await
        });
        assert!(
            host.writes.borrow().is_empty(),
            "the old handler throws before it writes"
        );
        assert_eq!(host.stored("overlayHold_v1").as_deref(), Some("5"));
    });
}

#[test]
fn a_hotkey_change_writes_the_pair_and_says_whether_it_cleared_the_other_one() {
    in_runtime(|| {
        let host = bound_host(&[]);
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move {
            runtime::change_hotkey(&*started, "X", "", Direction::Previous).await
        });
        assert_eq!(
            host.stored("buildHotkeys_v1").as_deref(),
            Some(r#"{"previous":"X","next":""}"#)
        );
        assert_eq!(
            host.overlay.peek(|model| model.hotkey_status),
            Some("settings.hotkeys.saved")
        );
        let started = host.clone();
        tasks.spawn(
            async move { runtime::change_hotkey(&*started, "X", "X", Direction::Next).await },
        );
        assert_eq!(
            host.stored("buildHotkeys_v1").as_deref(),
            Some(r#"{"previous":"","next":"X"}"#)
        );
        assert_eq!(
            host.overlay.peek(|model| model.hotkey_status),
            Some("settings.hotkeys.conflict")
        );
        host.flush_fails_once();
        let started = host.clone();
        tasks.spawn(async move {
            runtime::change_hotkey(&*started, "F5", "", Direction::Previous).await
        });
        assert_eq!(
            host.overlay.peek(|model| model.hotkey_status),
            Some("settings.overlay.cards.failed")
        );
    });
}

#[test]
fn the_polled_keys_go_out_when_they_change_and_come_again_after_a_failure() {
    in_runtime(|| {
        let host = bound_host(&[]);
        host.backend.answer(
            "set_monitored_keys",
            [Answer::Now(Err("no hold poller".to_owned()))],
        );
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::push_polled_keys(&*started).await });
        assert_eq!(
            host.backend.calls_of("set_monitored_keys"),
            [json!({ "keys": ["Tab"] })]
        );
        assert_eq!(
            host.overlay.peek(|model| model.hotkey_status),
            Some("settings.overlay.cards.failed")
        );
        assert!(
            host.logs.borrow()[0].ends_with("no hold poller"),
            "{:?}",
            host.logs.borrow()
        );
        // The failure forgot the list: the same keys go out once more.
        let started = host.clone();
        tasks.spawn(async move { runtime::push_polled_keys(&*started).await });
        assert_eq!(host.backend.calls_of("set_monitored_keys").len(), 2);
        // Delivered, they stay home until something changes.
        let started = host.clone();
        tasks.spawn(async move { runtime::push_polled_keys(&*started).await });
        assert_eq!(host.backend.calls_of("set_monitored_keys").len(), 2);
        host.store
            .borrow_mut()
            .set_item("overlayHold_v1", r#"{"panel":{"mode":"hold","key":"C"}}"#);
        let started = host.clone();
        tasks.spawn(async move { runtime::push_polled_keys(&*started).await });
        assert_eq!(
            host.backend.calls_of("set_monitored_keys")[2],
            json!({ "keys": ["C", "Tab"] })
        );
    });
}

#[test]
fn the_native_switch_writes_its_key_one_save_at_a_time() {
    in_runtime(|| {
        let host = bound_host(&[]);
        let flush = host.hold_flush();
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::change_native(&*started, true).await });
        assert_eq!(host.stored("overlayRenderer_v1").as_deref(), Some("native"));
        assert_eq!(
            host.overlay.peek(|model| model.native.status_key()),
            Some("settings.overlay.cards.busy")
        );
        let again = host.clone();
        tasks.spawn(async move { runtime::change_native(&*again, false).await });
        assert_eq!(
            host.stored("overlayRenderer_v1").as_deref(),
            Some("native"),
            "a second change waits"
        );
        *flush.borrow_mut() = Some(Ok(()));
        tasks.run();
        assert_eq!(
            host.overlay.peek(|model| model.native.status_key()),
            Some("settings.overlay.nativeSaved")
        );
        host.flush_fails_once();
        let started = host.clone();
        tasks.spawn(async move { runtime::change_native(&*started, false).await });
        assert_eq!(
            host.overlay.peek(|model| model.native.status_key()),
            Some("settings.overlay.cards.failed")
        );
    });
}

// ---- the jungle tracker -------------------------------------------------------------------------------

#[test]
fn a_tracker_save_shows_the_pending_config_and_a_late_failure_after_a_newer_save_is_dropped() {
    in_runtime(|| {
        let host = bound_host(&[]);
        host.overlay
            .modify(|model| model.jungle.hydrate(Ok(&default_jungle()), 0.0));
        host.backend
            .answer("set_jungle_tracker_config", [Answer::Hold, Answer::Hold]);
        let mut tasks = Tasks::new();
        let first = host.clone();
        tasks.spawn(
            async move { runtime::change_jungle(&*first, json!({ "enabled": true })).await },
        );
        let second = host.clone();
        tasks.spawn(async move {
            runtime::change_jungle(&*second, json!({ "heatmapEnabled": false })).await
        });
        assert_eq!(
            host.backend.calls_of("set_jungle_tracker_config")[1],
            json!({ "config": { "enabled": true, "heatmapEnabled": false, "calloutsEnabled": true, "lostAfterSeconds": 15 } }),
            "a patch stacks on the config being saved, and the timeout is a whole number"
        );
        let view = host.overlay.peek(|model| model.card_view(JUNGLER));
        assert!(view.busy, "the card shows the save");
        // The older save fails late, after the newer one was sent.
        host.backend
            .settle("set_jungle_tracker_config", Err("stale failure".to_owned()));
        tasks.run();
        host.overlay
            .peek(|model| assert_eq!(model.jungle.config_error(), None));
        let mut reply = default_jungle();
        reply["revision"] = json!(2);
        reply["config"]["enabled"] = json!(true);
        reply["config"]["heatmapEnabled"] = json!(false);
        host.backend.settle("set_jungle_tracker_config", Ok(reply));
        tasks.run();
        host.overlay.peek(|model| {
            assert!(!model.jungle.is_pending());
            assert_eq!(model.jungle.enabled(), Some(true));
        });
        // The switches are put to what the controller confirmed.
        let boxes: Vec<(String, bool)> = host
            .checked
            .borrow()
            .iter()
            .rev()
            .take(3)
            .cloned()
            .collect();
        assert!(
            boxes.contains(&("jungle-enabled".to_owned(), true))
                && boxes.contains(&("jungle-heatmap".to_owned(), false))
        );
    });
}

#[test]
fn a_tracker_patch_the_controller_refuses_sends_nothing() {
    in_runtime(|| {
        let host = bound_host(&[]);
        host.overlay
            .modify(|model| model.jungle.hydrate(Ok(&default_jungle()), 0.0));
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move {
            runtime::change_jungle(&*started, json!({ "lostAfterSeconds": 5 })).await
        });
        assert!(host
            .backend
            .calls_of("set_jungle_tracker_config")
            .is_empty());
        // Before any state is known nothing can be saved either.
        let host = bound_host(&[]);
        let started = host.clone();
        tasks.spawn(
            async move { runtime::change_jungle(&*started, json!({ "enabled": true })).await },
        );
        assert!(host
            .backend
            .calls_of("set_jungle_tracker_config")
            .is_empty());
    });
}

#[test]
fn the_tracker_snapshot_is_asked_for_again_every_five_seconds_until_it_arrives() {
    in_runtime(|| {
        let host = bound_host(&[]);
        host.backend.answer(
            "get_jungle_tracker_snapshot",
            [
                Answer::Now(Err("not ready".to_owned())),
                Answer::Now(Err("not ready".to_owned())),
                Answer::Now(Ok(default_jungle())),
            ],
        );
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::hydrate(&*started).await });
        assert_eq!(
            host.backend.calls_of("get_jungle_tracker_snapshot").len(),
            3
        );
        assert_eq!(*host.sleeps.borrow(), [5000, 5000]);
        host.overlay.peek(|model| {
            assert!(model.jungle.get().is_some());
            assert_eq!(model.jungle.error(), None);
        });
    });
}

/// The tracking state a calibration needs: a live game with a known layout.
fn tracking_game(host: &FakeHost) {
    use companion_core::overlay_cards::jungle::{ClientRect, LiveContext};
    let mut snapshot = default_jungle();
    snapshot["revision"] = json!(1);
    snapshot["status"] = json!("tracking");
    snapshot["sessionKey"] = json!("sess");
    snapshot["gameTime"] = json!(120);
    snapshot["observedAtUnixMs"] = json!(host.now.get());
    snapshot["config"]["enabled"] = json!(true);
    host.overlay.modify(|model| {
        model.jungle.accept(&snapshot, host.now.get());
    });
    host.in_game.set(true);
    host.overlay.set_facts(|facts| {
        facts.live = Some(LiveContext {
            layout_key: Some("1920x1080".to_owned()),
            client_rect: ClientRect::new(0.0, 0.0, 1920.0, 1080.0),
            live_session_key: json!("ls"),
            game_id: json!(7),
        });
    });
}

#[test]
fn a_calibration_is_proposed_read_only_and_written_only_when_the_user_confirms() {
    in_runtime(|| {
        let host = bound_host(&[(
            "minimapCalibration_v1",
            r#"{"other":{"rect":{"x":1,"y":2,"width":100,"height":100},"anchors":{}}}"#,
        )]);
        tracking_game(&host);
        host.backend
            .answer("detect_jungle_tracker_calibration", [Answer::Hold]);
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::detect_calibration(&*started).await });
        assert_eq!(
            host.backend
                .calls_of("detect_jungle_tracker_calibration")
                .len(),
            1
        );
        host.backend.settle(
            "detect_jungle_tracker_calibration",
            Ok(json!({ "layoutKey": "1920x1080", "rect": { "x": 10, "y": 20, "width": 200, "height": 210 }, "confidence": 0.91 })),
        );
        tasks.run();
        let before = host.stored("minimapCalibration_v1");
        assert!(host.writes.borrow().is_empty(), "a proposal writes nothing");
        let proposal = host
            .overlay
            .peek(|model| model.settings.proposal().cloned());
        assert!(proposal.is_some());

        // A failing flush keeps the proposal and tells the user.
        host.flush_fails_once();
        let confirm = host.clone();
        tasks.spawn(async move { runtime::confirm_calibration(&*confirm).await });
        assert!(
            host.overlay
                .peek(|model| model.settings.proposal().is_some()),
            "the proposal stays after a failed save"
        );
        // The store rolled the value back.
        host.store.borrow_mut().remove_item("minimapCalibration_v1");
        host.store
            .borrow_mut()
            .set_item("minimapCalibration_v1", before.as_deref().unwrap_or("{}"));
        let confirm = host.clone();
        tasks.spawn(async move { runtime::confirm_calibration(&*confirm).await });
        let stored: Value =
            serde_json::from_str(&host.stored("minimapCalibration_v1").expect("a value"))
                .expect("json");
        assert_eq!(
            stored["1920x1080"]["rect"],
            json!({ "x": 10, "y": 20, "width": 200, "height": 210 })
        );
        assert!(stored.get("other").is_some(), "other layouts stay");
        assert!(
            host.overlay
                .peek(|model| model.settings.proposal().is_none()),
            "a confirmed proposal is used up"
        );
    });
}

#[test]
fn a_detection_that_the_game_outlived_is_dropped() {
    in_runtime(|| {
        let host = bound_host(&[]);
        tracking_game(&host);
        host.backend
            .answer("detect_jungle_tracker_calibration", [Answer::Hold]);
        let mut tasks = Tasks::new();
        let started = host.clone();
        tasks.spawn(async move { runtime::detect_calibration(&*started).await });
        // The game id changes while the detection runs.
        host.overlay.set_facts(|facts| {
            if let Some(live) = facts.live.as_mut() {
                live.game_id = json!(8);
            }
        });
        host.backend.settle(
            "detect_jungle_tracker_calibration",
            Ok(json!({ "layoutKey": "1920x1080", "rect": { "x": 10, "y": 20, "width": 200, "height": 210 }, "confidence": 0.9 })),
        );
        tasks.run();
        assert!(host
            .overlay
            .peek(|model| model.settings.proposal().is_none()));
    });
}
