//! The game-config click flow of the settings tab against the recorded
//! behaviour of ui/main.js (`companion-core/tests/golden/settings.json`, the
//! `gameConfig` cases of tools/oracle/cases/settings.mjs). The backend, the
//! dialogs and the status line are fakes; the flow under test is the real
//! `run_action`: which commands run in which order, when the user is asked,
//! what the status line and the follow-up dialog say, and how the shared busy
//! state serializes a burst of clicks.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use companion_app::settings::game_config::{run_action, ConfigAction, ConfigSurface};
use companion_core::i18n::Lang;
use companion_core::settings_model::{BusyGate, ConfigStatus};
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use serde_json::{json, Value};

#[derive(Default)]
struct Recorder {
    calls: Vec<String>,
    confirms: Vec<String>,
    alerts: Vec<String>,
    last: ConfigStatus,
    busy: bool,
    at_first_call: Option<Value>,
    lang: Option<Lang>,
}

impl Recorder {
    fn text(&self) -> String {
        self.last.render(self.lang.unwrap_or(Lang::En))
    }
}

type Shared = Rc<RefCell<Recorder>>;

/// Pending once, ready on the next poll: the command settles after the click
/// burst of the test has run, like a real round trip.
struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            return Poll::Ready(());
        }
        self.0 = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

struct FakeBackend {
    rec: Shared,
    answers: Value,
}

impl Backend for FakeBackend {
    async fn invoke(&self, cmd: CommandName, _args: Value) -> Result<Value, String> {
        {
            let mut rec = self.rec.borrow_mut();
            rec.calls.push(cmd.as_str().to_owned());
            if rec.at_first_call.is_none() {
                let busy = rec.busy;
                let snapshot = json!({
                    "status": rec.text(),
                    "disabled": [busy, busy, busy],
                    "buttonAria": [busy, busy, busy],
                    "statusAria": busy,
                });
                rec.at_first_call = Some(snapshot);
            }
        }
        YieldOnce(false).await;
        match self.answers.get(cmd.as_str()) {
            Some(answer) if answer.get("reject").is_some() => Err(answer["reject"]
                .as_str()
                .expect("rejections are strings")
                .to_owned()),
            Some(answer) => Ok(answer.get("value").cloned().unwrap_or(Value::Null)),
            None => Ok(Value::Null),
        }
    }

    fn subscribe(&self) -> impl futures_util::Stream<Item = AppEvent> {
        futures_util::stream::empty()
    }
}

struct FakeSurface {
    rec: Shared,
    lang: Cell<Lang>,
    confirm: bool,
}

impl ConfigSurface for FakeSurface {
    fn lang(&self) -> Lang {
        self.lang.get()
    }

    fn show(&self, status: &ConfigStatus, busy: bool) {
        let mut rec = self.rec.borrow_mut();
        rec.last = status.clone();
        rec.busy = busy;
        rec.lang = Some(self.lang.get());
    }

    async fn confirm(&self, message: &str) -> bool {
        self.rec.borrow_mut().confirms.push(message.to_owned());
        self.confirm
    }

    async fn alert(&self, message: &str) {
        self.rec.borrow_mut().alerts.push(message.to_owned());
    }
}

fn action_of(name: &str) -> ConfigAction {
    match name {
        "check" => ConfigAction::Check,
        "apply" => ConfigAction::Apply,
        "restore" => ConfigAction::Restore,
        other => panic!("unknown click target {other}"),
    }
}

fn lang_of(code: &str) -> Lang {
    Lang::from_code(code).expect("a known language")
}

/// One click in flight; `None` once it finished.
type Click<'a> = Option<Pin<Box<dyn Future<Output = ()> + 'a>>>;

/// Fires every click before any command settles (each future runs up to its
/// first await, in click order), then drives them all to completion.
fn replay(spec: &Value) -> (Recorder, Vec<(Lang, String, usize)>) {
    let rec: Shared = Rc::default();
    let backend = FakeBackend {
        rec: rec.clone(),
        answers: spec["answers"].clone(),
    };
    let surface = FakeSurface {
        rec: rec.clone(),
        lang: Cell::new(lang_of(spec["lang"].as_str().expect("case language"))),
        confirm: spec["confirm"].as_bool().unwrap_or(true),
    };
    rec.borrow_mut().lang = Some(surface.lang.get());
    let gate = BusyGate::default();

    let clicks = spec["clicks"].as_array().expect("clicks");
    let mut pending: Vec<Click<'_>> = clicks
        .iter()
        .map(|name| {
            Some(Box::pin(run_action(
                &backend,
                &surface,
                &gate,
                action_of(name.as_str().expect("click name")),
            )) as Pin<Box<dyn Future<Output = ()>>>)
        })
        .collect();
    let mut cx = Context::from_waker(Waker::noop());
    // A future that finished is dropped at once: polling it again would panic.
    let mut poll_all = |pending: &mut Vec<Click<'_>>| {
        for slot in pending.iter_mut() {
            if let Some(future) = slot {
                if future.as_mut().poll(&mut cx).is_ready() {
                    *slot = None;
                }
            }
        }
    };
    poll_all(&mut pending);
    for _ in 0..50 {
        if pending.iter().all(Option::is_none) {
            break;
        }
        poll_all(&mut pending);
    }
    assert!(pending.iter().all(Option::is_none), "every click settles");

    let mut relang = Vec::new();
    for code in spec["relang"].as_array().into_iter().flatten() {
        surface.lang.set(lang_of(code.as_str().expect("language")));
        let rec = rec.borrow();
        relang.push((
            surface.lang.get(),
            rec.last.render(surface.lang.get()),
            rec.calls.len(),
        ));
    }
    let recorded = std::mem::take(&mut *rec.borrow_mut());
    (recorded, relang)
}

#[test]
fn the_click_flow_reproduces_the_main_js_golden() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../companion-core/tests/golden/settings.json"
    ))
    .expect("golden file exists (node tools/oracle/run.mjs)");
    let golden: Value = serde_json::from_str(&text).expect("golden parses");
    let mut replayed = 0;
    for case in golden["cases"].as_array().expect("cases") {
        let id = case["id"].as_str().expect("case id");
        let spec = &case["args"][0];
        if spec["op"] != "gameConfig" {
            continue;
        }
        let want = &case["result"];
        let (got, relang) = replay(spec);

        assert_eq!(json!(got.calls), want["calls"], "{id}: commands in order");
        assert_eq!(
            json!(got.confirms),
            want["confirms"],
            "{id}: confirm traffic"
        );
        assert_eq!(json!(got.alerts), want["alerts"], "{id}: dialogs");
        assert_eq!(json!(got.text()), want["status"], "{id}: status text");
        assert_eq!(
            json!(got.last.color()),
            want["color"],
            "{id}: status colour"
        );
        assert_eq!(
            got.at_first_call.clone().unwrap_or(Value::Null),
            want["busy"],
            "{id}: state while the first command runs"
        );
        let busy = got.busy;
        assert_eq!(
            json!({
                "disabled": [busy, busy, busy],
                "buttonAria": [busy, busy, busy],
                "statusAria": busy,
            }),
            json!({
                "disabled": want["after"]["disabled"],
                "buttonAria": want["after"]["buttonAria"],
                "statusAria": want["after"]["statusAria"],
            }),
            "{id}: the three buttons are released"
        );
        let want_relang: Vec<(String, String, u64)> = want["relang"]
            .as_array()
            .expect("relang list")
            .iter()
            .map(|entry| {
                (
                    entry["lang"].as_str().expect("lang").to_owned(),
                    entry["status"].as_str().expect("status").to_owned(),
                    entry["calls"].as_u64().expect("calls"),
                )
            })
            .collect();
        let got_relang: Vec<(String, String, u64)> = relang
            .iter()
            .map(|(lang, status, calls)| {
                let code = ["en", "de", "fr", "ko", "es"]
                    .into_iter()
                    .find(|code| Lang::from_code(code) == Some(*lang))
                    .expect("code of the language");
                (code.to_owned(), status.clone(), *calls as u64)
            })
            .collect();
        assert_eq!(
            got_relang, want_relang,
            "{id}: a language switch re-translates the status without a command"
        );
        replayed += 1;
    }
    assert!(
        replayed >= 30,
        "the golden file must carry the game-config cases, replayed {replayed}"
    );
}

#[test]
fn restore_asks_before_it_takes_the_gate_and_cancel_sends_nothing() {
    let (got, _) = replay(&json!({
        "lang": "en", "clicks": ["restore"], "confirm": false, "answers": {},
    }));
    assert_eq!(got.confirms.len(), 1);
    assert!(got.calls.is_empty(), "a cancelled restore sends no command");
    assert!(got.alerts.is_empty());
    assert!(!got.busy);
}

#[test]
fn a_write_never_starts_without_its_click() {
    // Nothing runs on construction or on a language refresh: with no click
    // the fakes see no traffic at all.
    let (got, relang) = replay(&json!({
        "lang": "de", "clicks": [], "answers": {}, "relang": ["en"],
    }));
    assert!(got.calls.is_empty() && got.confirms.is_empty() && got.alerts.is_empty());
    assert_eq!(relang[0].1, "");
}
