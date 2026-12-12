//! The glue between the trends page and the backend: the arguments the
//! command carries, the typed check of the answer, and the rule that an answer
//! belongs to the load that asked — an older load's answer, success or
//! failure, changes nothing.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::task::{Context, Waker};

use companion_core::trends::page::{Content, Diagnostic, Env, Request, Settled, TrendsPage};
use companion_core::trends::{TrendsChamp, TrendsNext};
use serde_json::{json, Value};

use super::{fetch_trends, run_fetch};
use crate::champs::test_support::Scripted;
use crate::champs::StateCell;
use crate::dom_tests::wait_immediate as wait;

fn champs() -> BTreeMap<i64, TrendsChamp> {
    BTreeMap::from([
        (
            103,
            TrendsChamp {
                name: "Ahri".to_owned(),
                slug: "ahri".to_owned(),
            },
        ),
        (
            266,
            TrendsChamp {
                name: "Aatrox".to_owned(),
                slug: "aatrox".to_owned(),
            },
        ),
    ])
}

fn env(champs: &BTreeMap<i64, TrendsChamp>) -> Env<'_> {
    Env {
        champs,
        input: "",
        lane: "AUTO",
        stored_tier: None,
        stored_region: None,
        hash: "",
    }
}

fn series(base: f64) -> Value {
    json!([{ "version": "16.14", "rate": base - 0.2, "rank": 12 }, { "version": "16.15", "rate": base, "rank": 10 }])
}

fn answer(champion: i64, position: &str) -> Value {
    json!({
        "status": "available", "mode": "RIFT", "position": position, "championId": champion,
        "patch": "16.15", "population": 44,
        "metrics": { "winRate": series(52.0), "pickRate": series(7.0), "banRate": series(2.0) },
        "gameLength": [],
    })
}

/// Opens the page for `champion` in `region` and returns the load it asks for.
fn opened(page: &RefCell<TrendsPage>, champion: i64, region: &str) -> Request {
    let champs = champs();
    let next = TrendsNext {
        champion_id: Some(champion as f64),
        position: Some("ADC".to_owned()),
        tier: Some("emerald".to_owned()),
        region: Some(region.to_owned()),
        ..TrendsNext::default()
    };
    page.with_state(|page| {
        page.set_context(&next, &env(&champs));
        page.open(&env(&champs), false)
            .fetch
            .expect("a ranked lane asks for its series")
    })
}

fn icon(id: i64) -> String {
    format!("icon-{id}.png")
}

#[test]
fn the_command_carries_the_wire_arguments() {
    let page = RefCell::new(TrendsPage::new());
    let request = opened(&page, 266, "EUW");
    let backend = Scripted::new(false, |_, _| Ok(answer(266, "ADC")));
    let settled = wait(run_fetch(&page, &backend, request, icon));
    assert_eq!(settled, Settled::Rendered);
    let calls = backend.calls.borrow();
    assert_eq!(calls[0].0, "fetch_champion_trends");
    assert_eq!(
        calls[0].1,
        json!({ "championId": 266, "slug": "aatrox", "position": "ADC", "tier": "emerald", "region": "EUW" })
    );
    assert!(matches!(page.borrow().content, Content::Data(_)));
}

#[test]
fn a_late_answer_of_an_older_load_is_dropped_ok_and_err() {
    for late in [Ok(answer(266, "ADC")), Err("provider down".to_owned())] {
        let page = RefCell::new(TrendsPage::new());
        let old = opened(&page, 266, "EUW");
        let late_answer = late.clone();
        let backend = Scripted::new(true, move |_, _| late_answer.clone());
        let mut cx = Context::from_waker(Waker::noop());
        let mut parked = Box::pin(run_fetch(&page, &backend, old, icon));
        assert!(
            parked.as_mut().poll(&mut cx).is_pending(),
            "the first answer is held"
        );
        // The region changes before the old answer arrives: a new load.
        let newer = opened(&page, 266, "KR");
        assert_ne!(newer.seq, 0);
        let shown_before = page.borrow().content.clone();
        assert_eq!(wait(parked), Settled::Dropped, "{late:?}");
        assert_eq!(
            page.borrow().content,
            shown_before,
            "the old {late:?} changes nothing"
        );
        assert!(
            matches!(&page.borrow().content, Content::Message(message) if message.key == "trends.loading"),
            "the new load keeps waiting"
        );
    }
}

#[test]
fn a_late_answer_after_a_champion_change_is_dropped_ok_and_err() {
    for late in [Ok(answer(266, "ADC")), Err("provider down".to_owned())] {
        let page = RefCell::new(TrendsPage::new());
        let old = opened(&page, 266, "GLOBAL");
        opened(&page, 103, "GLOBAL");
        let backend = Scripted::new(false, move |_, _| late.clone());
        assert_eq!(
            wait(run_fetch(&page, &backend, old, icon)),
            Settled::Dropped
        );
        assert!(
            matches!(&page.borrow().content, Content::Message(message) if message.key == "trends.loading")
        );
    }
}

#[test]
fn an_answer_after_the_panel_closed_is_dropped() {
    let page = RefCell::new(TrendsPage::new());
    let request = opened(&page, 266, "GLOBAL");
    page.with_state(|page| page.show_build("#/champions"));
    let backend = Scripted::new(false, |_, _| Ok(answer(266, "ADC")));
    assert_eq!(
        wait(run_fetch(&page, &backend, request, icon)),
        Settled::Dropped
    );
}

#[test]
fn the_answer_of_the_newest_load_renders() {
    let page = RefCell::new(TrendsPage::new());
    opened(&page, 266, "EUW");
    let newest = opened(&page, 266, "KR");
    let backend = Scripted::new(false, |_, _| Ok(answer(266, "ADC")));
    assert_eq!(
        wait(run_fetch(&page, &backend, newest, icon)),
        Settled::Rendered
    );
    assert!(matches!(page.borrow().content, Content::Data(_)));
}

#[test]
fn an_answer_of_the_wrong_shape_fails_the_load_with_its_text() {
    let page = RefCell::new(TrendsPage::new());
    let request = opened(&page, 266, "GLOBAL");
    let backend = Scripted::new(false, |_, _| Ok(json!({ "metrics": "nope" })));
    assert!(wait(fetch_trends(&backend, json!({}))).is_err());
    assert_eq!(
        wait(run_fetch(&page, &backend, request, icon)),
        Settled::Rendered
    );
    let content = page.borrow().content.clone();
    match content {
        Content::Message(message) => {
            assert_eq!(message.key, "trends.failed");
            assert!(message.retry);
            assert!(
                matches!(&message.diagnostic, Some(Diagnostic::Raw(text)) if text.contains("nope"))
            );
        }
        other => panic!("the failure shows: {other:?}"),
    }
}

#[test]
fn a_failed_command_shows_what_it_said() {
    let page = RefCell::new(TrendsPage::new());
    let request = opened(&page, 266, "GLOBAL");
    let backend = Scripted::new(false, |_, _| Err("OP.GG Trends: 503".to_owned()));
    assert_eq!(
        wait(run_fetch(&page, &backend, request, icon)),
        Settled::Rendered
    );
    assert!(matches!(
        &page.borrow().content,
        Content::Message(message) if message.diagnostic == Some(Diagnostic::Raw("OP.GG Trends: 503".to_owned()))
    ));
}
