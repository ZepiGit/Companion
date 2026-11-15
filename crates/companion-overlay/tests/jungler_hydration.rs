//! The tracker's snapshot answer against the events of the same session. The
//! transport wakes the waiter of a response and queues an event on two paths
//! it does not order, so a test that delays the consumption of the events
//! (the way a busy loop does) is the only way to meet the sequence: the host
//! publishes revision R, then answers the tracker's request with R.

mod jungler_replay;

use std::cell::RefCell;
use std::time::Duration;

use companion_core::overlay::jungler_page::HydrationId;
use companion_ipc::events::EventName;
use companion_ipc::protocol::codec::encode;
use companion_ipc::protocol::message::{Message, PROTOCOL};
use companion_ipc::protocol::session::{ClientSession, EventStream};
use companion_overlay::app::receive_event;
use companion_overlay::hydration::{fetch_snapshot, settle, Answer, Settled};
use companion_overlay::store::OverlayState;
use jungler_replay::{case, Run};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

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

/// A host on the wire that answers the first request it reads with `answer`,
/// after the `JungleTracker` events in `published`. Everything leaves in one
/// write, so the order on the wire is the order of the arguments. The host
/// then hangs up if `hang_up` says so and keeps the session open otherwise.
async fn host_on_the_wire(
    published: Vec<Value>,
    answer: Result<Value, String>,
    hang_up: bool,
) -> ClientSession<DuplexStream> {
    let (client_io, peer_io) = tokio::io::duplex(1 << 20);
    let (peer_read, mut peer_write) = tokio::io::split(peer_io);
    let mut lines = BufReader::new(peer_read).lines();
    let client = tokio::spawn(ClientSession::new(client_io));
    let hello = lines.next_line().await.expect("io").expect("client hello");
    assert!(hello.contains("\"t\":\"hello\""), "{hello}");
    peer_write
        .write_all(
            format!(
                "{{\"t\":\"hello\",\"protocol\":{PROTOCOL},\"role\":\"host\",\"pid\":1,\"hwnds\":[]}}\n"
            )
            .as_bytes(),
        )
        .await
        .expect("io");
    let client = client.await.expect("joins").expect("client handshake");
    tokio::spawn(async move {
        let line = lines.next_line().await.expect("io").expect("a request");
        let request: Value = serde_json::from_str(&line).expect("JSON");
        assert_eq!(request["cmd"], "get_jungle_tracker_snapshot");
        let mut out = String::new();
        for payload in published {
            out.push_str(&encode(&Message::Event {
                name: EventName::JungleTracker,
                payload: serde_json::value::to_raw_value(&payload).expect("raw"),
            }));
        }
        let (ok, err) = match answer {
            Ok(value) => (Some(value), None),
            Err(message) => (None, Some(message)),
        };
        out.push_str(&encode(&Message::Response {
            id: request["id"].as_u64().expect("id"),
            ok,
            err,
        }));
        peer_write.write_all(out.as_bytes()).await.expect("io");
        if !hang_up {
            // The session stays open until the test is over.
            std::future::pending::<()>().await;
        }
    });
    client
}

/// The answer to a request, once the transport has delivered it. Every event
/// the host sent before it has been read from the wire by then, and none has
/// been consumed: the test applies them only when it settles the answer.
async fn answered(
    client: &ClientSession<DuplexStream>,
    id: HydrationId,
) -> (EventStream, Answer, UnboundedReceiver<Answer>) {
    let events = client.events().expect("the event stream");
    let (tx, mut rx) = unbounded_channel();
    fetch_snapshot(client.clone(), &tokio::runtime::Handle::current(), id, tx);
    let answer = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("the answer arrives")
        .expect("the channel is open");
    (events, answer, rx)
}

/// Settles `answer` against the run's store the way the pipe loop does.
fn settled(run: &mut Run, events: &mut EventStream, answer: Answer) -> Settled {
    let state = RefCell::new(std::mem::replace(&mut run.state, OverlayState::new()));
    let outcome = settle(
        events,
        answer,
        |applied| receive_event(&mut state.borrow_mut(), &applied, None, &run.host),
        |id, answer| state.borrow_mut().commit_jungler_snapshot(id, answer),
    );
    run.state = state.into_inner();
    outcome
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
    let client = host_on_the_wire(vec![frame.clone()], Ok(frame), false).await;
    let (mut events, answer, _answers) = answered(&client, id).await;

    assert_eq!(settled(&mut run, &mut events, answer), Settled::Open);

    assert!(
        layer_shows(&run),
        "the event brought a frame that lives from its arrival; the answer is a repeat"
    );
    assert_eq!(run.host.count(), 1, "no second request");
    // The event was applied once, when the answer was settled.
    assert!(
        tokio::time::timeout(Duration::from_millis(50), events.next())
            .await
            .is_err(),
        "nothing is left in the stream"
    );
}

#[tokio::test]
async fn an_answer_alone_gives_an_old_frame_no_receipt() {
    // The control of the test above: without the event, the same snapshot is
    // a frame of the past and the layer stays away.
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let frame = old_frame(&run, 1);
    let client = host_on_the_wire(vec![], Ok(frame), false).await;
    let (mut events, answer, _answers) = answered(&client, id).await;

    settled(&mut run, &mut events, answer);

    assert!(!layer_shows(&run));
}

#[tokio::test]
async fn every_event_queued_before_the_answer_is_applied_in_order() {
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let (first, second) = (old_frame(&run, 1), old_frame(&run, 2));
    let client = host_on_the_wire(vec![first, second.clone()], Ok(second), false).await;
    let (mut events, answer, _answers) = answered(&client, id).await;

    assert_eq!(settled(&mut run, &mut events, answer), Settled::Open);

    assert!(layer_shows(&run), "revision 2 arrived as an event");
    let revision = run.state.jungle_tracker().expect("an event was applied");
    assert_eq!(revision.value.raw["revision"], 2, "in the order they came");
}

#[tokio::test]
async fn a_failed_answer_still_follows_the_queued_events() {
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let frame = old_frame(&run, 1);
    let client = host_on_the_wire(vec![frame], Err("offline".to_owned()), false).await;
    let (mut events, answer, _answers) = answered(&client, id).await;

    settled(&mut run, &mut events, answer);

    assert!(
        layer_shows(&run),
        "the event stands although the call failed"
    );
}

#[tokio::test]
async fn a_session_that_ended_after_the_answer_ends_the_loop_with_the_events_applied() {
    let mut run = Run::new(&case(FRAME_OLD_ON_ARRIVAL).setup);
    let id = run.host.request(0);
    let frame = old_frame(&run, 1);
    let client = host_on_the_wire(vec![frame.clone()], Ok(frame), true).await;
    let (mut events, answer, _answers) = answered(&client, id).await;
    // The host hung up behind its answer; wait until the session knows.
    while client.invoke("ping", json!({})).await.is_ok() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(20)).await;

    assert_eq!(settled(&mut run, &mut events, answer), Settled::Ended);

    assert!(
        layer_shows(&run),
        "the event before the hang-up was applied"
    );
}
