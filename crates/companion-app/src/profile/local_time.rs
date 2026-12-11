//! The user's calendar at the platform boundary. The old UI reads
//! `new Date().getFullYear()`, which is the local zone's year; the model
//! (`companion_core::profile_overview::clock`) takes the offset as a number.
//! Both shells run inside a web view (the browser, WebView2), whose `Date`
//! carries the system's zone and its daylight-saving rules, so the offset is
//! read from the document instead of a time-zone crate or a second source of
//! truth in the shell. Until the document has answered there is no local year,
//! and nothing that depends on it is drawn.

use companion_core::profile_overview::clock::local_year_of_ms;
use dioxus::prelude::*;
use serde_json::Value;

use crate::profile::now_ms;

/// The year a host pins instead of asking the document: the headless tests
/// provide it so their stripe does not depend on the day they run.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinnedYear(pub i32);

/// The instant a host pins instead of reading the clock (headless tests).
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinnedClock(pub i64);

/// The zone offset the document reported, shared by everything below the
/// profile panel; `None` until the answer is in.
#[derive(Clone, Copy, PartialEq)]
pub struct LocalZone(pub Signal<Option<i32>>);

/// The zone's offset east of UTC in minutes, as the document reports it.
/// `None` for anything that is not a number: the caller then falls back to
/// UTC rather than guess.
pub fn offset_from_answer(answer: &Value) -> Option<i32> {
    let minutes = answer.as_f64().filter(|minutes| minutes.is_finite())?;
    // Historic zones carry seconds; a minute is the resolution the year needs.
    (minutes.abs() <= 24.0 * 60.0).then(|| minutes.round() as i32)
}

/// `-new Date().getTimezoneOffset()`: the offset *now*, daylight saving
/// included.
async fn read_offset_minutes() -> Option<i32> {
    let answer = dioxus::document::eval("return -new Date().getTimezoneOffset();")
        .await
        .ok()?;
    offset_from_answer(&answer)
}

/// Asks the document for the zone once and shares the answer with everything
/// below the caller. The profile panel does it when the app starts, long
/// before a profile arrives, so a hero that is drawn already knows its year;
/// a document that cannot answer settles on UTC for good instead of a guess
/// that could flip later.
pub fn provide_local_zone() {
    let mut offset = use_signal(|| None::<i32>);
    use_context_provider(|| LocalZone(offset));
    use_hook(move || {
        spawn(async move {
            offset.set(Some(read_offset_minutes().await.unwrap_or(0)));
        })
    });
}

/// The calendar year of the user's clock, `new Date().getFullYear()`. `None`
/// until the zone is known: a year computed from UTC in the meantime would
/// draw rows that disappear again around New Year.
pub fn use_local_year() -> Option<i32> {
    // Every context is asked on every render: they are hooks, and their order
    // must not depend on which of them a host provides. The pinned year and
    // clock exist only for the headless tests, which provide them where a
    // production host never does.
    #[cfg(test)]
    if let Some(PinnedYear(year)) = try_use_context::<PinnedYear>() {
        return Some(year);
    }
    let zone = try_use_context::<LocalZone>();
    #[cfg(test)]
    let pinned_clock = try_use_context::<PinnedClock>();
    let LocalZone(zone) = zone?;
    let offset = (*zone.read())?;
    #[cfg(test)]
    let now = pinned_clock.map_or_else(now_ms, |PinnedClock(ms)| ms);
    #[cfg(not(test))]
    let now = now_ms();
    Some(local_year_of_ms(now, offset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom_tests::Page;
    use serde_json::json;

    #[component]
    fn Year() -> Element {
        let year = use_local_year();
        rsx! { "year:{year:?}" }
    }

    #[test]
    fn the_year_is_unknown_until_the_document_has_answered() {
        // 2026-01-01 00:30 UTC. This document has no renderer, so its answer
        // is an error and the zone settles on UTC.
        let mut page = Page::new(|| {
            provide_local_zone();
            use_context_provider(|| PinnedClock(1_767_227_400_000));
            rsx! { Year {} }
        });
        assert_eq!(page.html(), "year:None", "no UTC year in the meantime");
        page.settle();
        assert_eq!(page.html(), "year:Some(2026)");
    }

    #[test]
    fn the_document_answer_is_a_whole_number_of_minutes() {
        assert_eq!(offset_from_answer(&json!(780)), Some(780));
        assert_eq!(offset_from_answer(&json!(-480)), Some(-480));
        assert_eq!(offset_from_answer(&json!(0)), Some(0));
        assert_eq!(offset_from_answer(&json!(330.0)), Some(330));
        assert_eq!(
            offset_from_answer(&json!(-3.5)),
            Some(-4),
            "seconds round to the nearest minute"
        );
    }

    #[test]
    fn an_answer_that_is_no_offset_falls_back_to_utc() {
        for answer in [
            json!(null),
            json!("120"),
            json!(true),
            json!([60]),
            json!(2000),
        ] {
            assert_eq!(offset_from_answer(&answer), None, "{answer}");
        }
    }
}
