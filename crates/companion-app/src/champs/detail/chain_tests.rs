//! The glue between the page model and the backend: the arguments each
//! command carries, the typed check of the answers, and the rule that an
//! answer belongs to the load that asked — an older load's answer, success or
//! failure, changes nothing.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::task::{Context, Poll, Waker};

use companion_core::i18n::Lang;
use companion_core::rec_model::{browse_context, AfterMeta, AfterRec, BrowseContext, EmptyBox};
use companion_core::shell::Mode;
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use futures_util::stream::Stream;
use serde_json::{json, Value};

use super::{fetch_recommendations, fetch_synergies, run_pro, run_rec, Page};
use crate::champs::StateCell;

type Answer = Box<dyn Fn(CommandName, &Value) -> Result<Value, String>>;

/// Answers from a function of the command and its arguments, records the
/// calls and parks the first call once, so a newer call can overtake it.
struct Scripted {
    park_first: Cell<bool>,
    calls: RefCell<Vec<(String, Value)>>,
    answer: Answer,
}

impl Scripted {
    fn new(
        park_first: bool,
        answer: impl Fn(CommandName, &Value) -> Result<Value, String> + 'static,
    ) -> Self {
        Self {
            park_first: Cell::new(park_first),
            calls: RefCell::new(Vec::new()),
            answer: Box::new(answer),
        }
    }
}

impl Backend for Scripted {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        self.calls
            .borrow_mut()
            .push((cmd.as_str().to_owned(), args.clone()));
        let answer = (self.answer)(cmd, &args);
        if self.park_first.get() {
            self.park_first.set(false);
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
        answer
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        futures_util::stream::empty()
    }
}

fn wait<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

fn context(champion: i64, region: &str) -> BrowseContext {
    browse_context(
        Some(champion),
        Mode::Rift,
        "AUTO",
        region,
        "emerald",
        Some("16.18.1"),
    )
}

fn rec(champion: i64) -> Value {
    json!({
        "championId": champion, "position": "MID", "provider": "Preview",
        "context": { "championId": champion, "queue": "SR" },
        "core": [{ "ids": [3089], "winRate": 0.5 }],
    })
}

fn champ() -> companion_core::assets_url::ChampionAsset {
    serde_json::from_value(json!({ "slug": "Ahri", "name": "Ahri" })).expect("a champion row")
}

/// Starts a load of Ahri and lets its meta half settle: the commands go out.
fn started(
    page: &RefCell<Page>,
    region: &str,
) -> (
    Option<companion_core::rec_model::ProRequest>,
    companion_core::rec_model::RecRequest,
) {
    let now = context(103, region);
    let seq = page.with_state(|page| page.begin(103, now.clone()));
    match page.with_state(|page| page.meta_settled(seq, Ok(()), &now, Some(&champ()), Lang::En)) {
        AfterMeta::Proceed { pro, rec } => (pro, rec),
        other => panic!("the load proceeds: {other:?}"),
    }
}

#[test]
fn the_commands_carry_the_wire_arguments() {
    let page = RefCell::new(Page::default());
    let (pro, rec_request) = started(&page, "EUW");
    assert_eq!(
        pro.expect("Rift asks for pro matches").args,
        json!({ "slug": "Ahri", "championId": 103 })
    );
    assert_eq!(
        rec_request.args,
        json!({ "slug": "Ahri", "championId": 103, "position": "AUTO", "tier": "emerald", "region": "EUW", "modeVariant": null })
    );
    let backend = Scripted::new(false, |_, _| Ok(rec(103)));
    let after = wait(run_rec(
        &page,
        &backend,
        rec_request,
        || context(103, "EUW"),
        || Lang::En,
    ));
    assert_eq!(after, AfterRec::WaitItems);
    assert_eq!(backend.calls.borrow()[0].0, "fetch_recommendations");
}

#[test]
fn a_late_answer_of_an_older_load_is_dropped_ok_and_err() {
    for late in [Ok(rec(103)), Err("provider down".to_owned())] {
        let page = RefCell::new(Page::default());
        let (_, old) = started(&page, "GLOBAL");
        let late_answer = late.clone();
        let backend = Scripted::new(true, move |_, _| late_answer.clone());
        let mut cx = Context::from_waker(Waker::noop());
        let mut parked = Box::pin(run_rec(
            &page,
            &backend,
            old,
            || context(103, "GLOBAL"),
            || Lang::En,
        ));
        assert!(
            parked.as_mut().poll(&mut cx).is_pending(),
            "the first answer is held"
        );
        // A newer load starts before the old answer arrives.
        started(&page, "GLOBAL");
        let shown_before = page.borrow().empty.clone();
        assert_eq!(wait(parked), AfterRec::Stale, "{late:?}");
        assert_eq!(
            page.borrow().empty,
            shown_before,
            "the old {late:?} changes nothing"
        );
    }
}

#[test]
fn a_pro_answer_after_a_region_change_is_dropped_ok_and_err() {
    for late in [
        Ok(json!({ "matches": [{ "name": "Faker" }] })),
        Err("probuildstats: 503".to_owned()),
    ] {
        let page = RefCell::new(Page::default());
        let (pro, _) = started(&page, "GLOBAL");
        let answer = late.clone();
        let backend = Scripted::new(false, move |_, _| answer.clone());
        // The region moved in another window: same load, other context.
        let (shown, _) = wait(run_pro(
            &page,
            &backend,
            pro.expect("a pro request"),
            || context(103, "KR"),
            || 0,
            || Lang::En,
        ));
        assert!(!shown, "{late:?} belongs to the old context");
        assert!(
            matches!(
                page.borrow().pro,
                companion_core::rec_model::ProArea::Card(_)
            ),
            "the loading card stays"
        );
    }
}

#[test]
fn an_answer_of_the_wrong_shape_fails_the_load() {
    let backend = Scripted::new(false, |_, _| Ok(json!({ "core": "nope" })));
    let result = wait(fetch_recommendations(&backend, json!({})));
    assert!(result.is_err(), "the typed check refuses the shape");
    let page = RefCell::new(Page::default());
    let (_, rec_request) = started(&page, "GLOBAL");
    let after = wait(run_rec(
        &page,
        &backend,
        rec_request,
        || context(103, "GLOBAL"),
        || Lang::En,
    ));
    assert_eq!(after, AfterRec::Failed);
    assert!(matches!(page.borrow().empty, EmptyBox::Card { ref card, .. } if card.kind == "error"));
    let synergies = Scripted::new(false, |_, _| {
        Ok(json!({ "favored": [{ "championId": "x" }] }))
    });
    assert!(wait(fetch_synergies(&synergies, json!({}))).is_err());
}
