//! The tracker's snapshot answer against the events of the same session. The
//! answer travels in the event queue at the place the host sent it, so the
//! store meets the events before it first and the events behind it after it,
//! as the page does: the host publishes revision R and answers the tracker's
//! request with R (or the other way round), all in one write.

mod common;
mod jungler_replay;
#[path = "common/wire_host.rs"]
mod wire_host;

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use companion_core::overlay::jungler_page::HydrationId;
use companion_ipc::events::EventName;
use companion_ipc::protocol::session::{ClientSession, EventStream};
use companion_overlay::app::{commit_call, receive_event};
use companion_overlay::hydration::{send, Call, OpenCalls};
use companion_overlay::store::OverlayState;
use jungler_replay::{case, Run};
use serde_json::{json, Value};
use tokio::io::DuplexStream;
use wire_host::{host, play_queue, Met, Reply};

const FRAME_OLD_ON_ARRIVAL: &str = "a-hydrated-frame-older-than-its-lifetime-is-not-a-new-frame";

/// The case's tracking snapshot with a frame observed ten seconds ago: older
/// than a frame lives, so only the receipt of its arrival shows its layer.
fn old_frame(run: &Run, revision: u64) -> Value {
    let mut payload = case(FRAME_OLD_ON_ARRIVAL).ops[0]["payload"].clone();
    let observed = run.clock.wall() - 10_000.0;
    payload["revision"] = json!(revision);
    payload["observedAtUnixMs"] = json!(observed);
    payload["probability"]["timestamp"] = json!(observed / 1000.0);
    payload
}

/// A host on the wire that answers the tracker's request with `reply`.
async fn tracker_host(reply: Reply) -> ClientSession<DuplexStream> {
    host(HashMap::from([("get_jungle_tracker_snapshot", reply)]))
        .await
        .0
}

/// Sends the tracker's call and plays the queue the way the pipe loop does.
async fn hydrated(
    run: &mut Run,
    client: &ClientSession<DuplexStream>,
    id: HydrationId,
) -> (Met, EventStream) {
    let mut events = client.events().expect("the event stream");
    let open = OpenCalls::default();
    send(
        client,
        &tokio::runtime::Handle::current(),
        &open,
        Call::Jungler(id),
    );
    let state = RefCell::new(std::mem::replace(&mut run.state, OverlayState::new()));
    let met = play_queue(
        &mut events,
        &open,
        |applied| receive_event(&mut state.borrow_mut(), &applied, None, &run.host),
        |call, answer| commit_call(&mut state.borrow_mut(), call, answer, &run.host),
    )
    .await;
    run.state = state.into_inner();
    (met, events)
}

fn layer_shows(run: &Run) -> bool {
    run.state.jungler().layer().is_some()
}

#[tokio::test]
async fn an_event_queued_before_the_answer_gives_the_frame_its_receipt() {
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let frame = old_frame(&run, 1);
    // Revision 1 as an event, then the same revision as the answer.
    let client =
        tracker_host(Reply::ok(frame.clone()).after(EventName::JungleTracker, frame)).await;
    let (met, _events) = hydrated(&mut run, &client, id).await;

    assert_eq!(met, ["event", "answer"]);
    assert!(
        layer_shows(&run),
        "the event brought a frame that lives from its arrival; the answer is a repeat"
    );
    assert_eq!(run.host.count(), 1, "no second request");
}

#[tokio::test]
async fn an_answer_before_the_event_of_its_revision_keeps_the_frame_without_its_receipt() {
    // The other order: the answer of revision 1 comes first and is taken as a
    // snapshot, whose old frame gets no receipt; the event of the same
    // revision behind it is a repeat and gives none either.
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let frame = old_frame(&run, 1);
    let client = tracker_host(Reply::ok(frame.clone()).then(EventName::JungleTracker, frame)).await;
    let (met, _events) = hydrated(&mut run, &client, id).await;

    assert_eq!(met, ["answer", "event"]);
    assert!(
        !layer_shows(&run),
        "the answer was first; its frame is of the past"
    );
    let held = run.state.jungle_tracker().expect("the event was received");
    assert_eq!(held.value.raw["revision"], 1);
}

#[tokio::test]
async fn an_answer_alone_gives_an_old_frame_no_receipt() {
    // The control of the first test: without the event, the same snapshot is
    // a frame of the past and the layer stays away.
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let frame = old_frame(&run, 1);
    let client = tracker_host(Reply::ok(frame)).await;
    let (met, _events) = hydrated(&mut run, &client, id).await;

    assert_eq!(met, ["answer"]);
    assert!(!layer_shows(&run));
}

#[tokio::test]
async fn every_event_queued_before_the_answer_is_applied_in_order() {
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let (first, second) = (old_frame(&run, 1), old_frame(&run, 2));
    let client = tracker_host(
        Reply::ok(second.clone())
            .after(EventName::JungleTracker, first)
            .after(EventName::JungleTracker, second),
    )
    .await;
    let (met, _events) = hydrated(&mut run, &client, id).await;

    assert_eq!(met, ["event", "event", "answer"]);
    assert!(layer_shows(&run), "revision 2 arrived as an event");
    let revision = run.state.jungle_tracker().expect("an event was applied");
    assert_eq!(revision.value.raw["revision"], 2, "in the order they came");
}

#[tokio::test]
async fn a_failed_answer_still_follows_the_queued_events() {
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let frame = old_frame(&run, 1);
    let client =
        tracker_host(Reply::failed("offline").after(EventName::JungleTracker, frame)).await;
    let (met, _events) = hydrated(&mut run, &client, id).await;

    assert_eq!(met, ["event", "answer"]);
    assert!(
        layer_shows(&run),
        "the event stands although the call failed"
    );
}

#[tokio::test]
async fn a_session_that_ended_after_the_answer_ends_the_queue_with_the_events_applied() {
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let frame = old_frame(&run, 1);
    let client = tracker_host(
        Reply::ok(frame.clone())
            .after(EventName::JungleTracker, frame)
            .and_hang_up(),
    )
    .await;
    let (met, mut events) = hydrated(&mut run, &client, id).await;

    assert_eq!(met, ["event", "answer"]);
    assert!(
        layer_shows(&run),
        "the event before the hang-up was applied"
    );
    let rest = tokio::time::timeout(Duration::from_secs(5), events.next_ordered())
        .await
        .expect("the end arrives");
    assert!(
        !matches!(rest, Some(Ok(_))),
        "the queue ends behind the answer"
    );
}
