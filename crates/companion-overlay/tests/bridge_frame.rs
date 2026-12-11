//! The minimap frame `publish_native_overlay_minimap` carries, against the
//! frames the real overlay page published in the oracle
//! (`tests/golden/overlay_minimap.json`): the same frames, in the same order,
//! with the same evidence binding, markers, texts and desktop positions,
//! sent only when they change and sent again after a refused publish. And
//! the sender the overlay process carries them with, over a real session:
//! each frame leaves at once, in order, whatever the host still owes.

mod common;
mod minimap_replay;

use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use companion_core::overlay::minimap_layer::{
    bridge_payload, BridgePublisher, Marker, MinimapFrame, MARKER_CAP,
};
use companion_ipc::events::{AppEvent, EventName};
use companion_ipc::protocol::session::{ClientSession, ServerSession};
use companion_overlay::app::receive_event;
use companion_overlay::bridge_frame;
use minimap_replay::{assert_close, case, event, published_until, replay_all, Recorder, Replay};
use serde_json::{json, Value};

#[test]
fn the_published_frames_reproduce_the_js_golden() {
    let checked = replay_all(|case, index, replay, _snapshot| {
        let expected = published_until(case, index);
        assert_close(
            &Value::Array(replay.published()),
            &Value::Array(expected),
            &format!("{} op {index} published", case.id),
        );
    });
    assert!(checked > 200, "the golden replays {checked} snapshots");
}

#[test]
fn a_frame_without_an_evidence_binding_never_goes_out() {
    let frame = MinimapFrame::default();
    for live in [
        json!({}),
        json!({ "evidenceBinding": null }),
        json!({ "evidenceBinding": false }),
        json!({ "evidenceBinding": "" }),
        json!({ "evidenceBinding": 0 }),
    ] {
        assert_eq!(bridge_payload(&frame, Some(&live)), None, "{live}");
    }
    assert_eq!(bridge_payload(&frame, None), None);
    let bound = json!({ "evidenceBinding": { "gameId": 1 } });
    assert_eq!(
        bridge_payload(&frame, Some(&bound)),
        Some(json!({ "evidenceBinding": { "gameId": 1 }, "markers": [] }))
    );
}

#[test]
fn the_frame_carries_the_six_marker_fields_with_whole_seconds() {
    // The bridge refuses unknown fields and reads `remainingSeconds` as an
    // integer, so "100.0" would cost the whole frame.
    let frame = MinimapFrame {
        markers: vec![Marker {
            id: "baron-pit".into(),
            x_px: 1750.0,
            y_px: 910.5,
            kind: "baron",
            source: "live",
            text: "1:40".into(),
            remaining_seconds: 100.0,
            expires_at_game_time: 1160.0,
        }],
    };
    let payload = bridge_payload(&frame, Some(&json!({ "evidenceBinding": { "gameId": 1 } })))
        .expect("a bound frame");
    assert_eq!(
        payload.to_string(),
        r#"{"evidenceBinding":{"gameId":1},"markers":[{"xPx":1750,"yPx":910.5,"text":"1:40","remainingSeconds":100,"source":"live","kind":"baron"}]}"#
    );
    assert!(
        payload.get("ttlMs").is_none(),
        "the bridge sets its TTL itself"
    );
}

#[test]
fn at_most_thirty_two_markers_reach_the_bridge() {
    assert_eq!(MARKER_CAP, 32, "MinimapFrame::valid refuses more");
}

#[test]
fn an_unchanged_frame_goes_out_once_and_again_after_a_refusal() {
    let mut publisher = BridgePublisher::default();
    let frame = json!({ "evidenceBinding": { "gameId": 1 }, "markers": [] });
    assert_eq!(publisher.offer(Some(frame.clone())), Some(frame.clone()));
    assert_eq!(publisher.offer(Some(frame.clone())), None, "unchanged");
    publisher.rejected();
    assert_eq!(publisher.offer(Some(frame.clone())), Some(frame.clone()));
    assert_eq!(publisher.offer(None), None, "no binding");
    assert_eq!(
        publisher.offer(Some(frame.clone())),
        Some(frame),
        "a frame after a gap goes out again"
    );
}

#[test]
fn the_frame_goes_out_when_the_event_arrives() {
    // overlay.js publishes inside the render of the event, not at the next
    // paint: the pipe loop's own entry publishes before any frame runs.
    let golden = case("markers-map11-calibrated");
    let mut replay = Replay::new(&golden.setup);
    let shell = Arc::new(Recorder::default());
    let mut payload = golden.ops[0]["payload"].clone();
    payload["observedAtUnixMs"] = json!(replay.clock.unix_now());
    receive_event(
        &mut replay.state,
        &event(EventName::Live, payload),
        None,
        &*shell,
    );
    let sent = shell.frames.lock().expect("frames").clone();
    assert_close(
        &Value::Array(sent),
        &golden.snapshots[0]["published"],
        "published at the event",
    );
    // A frame at the same moment sends nothing new: the page renders again
    // only when the evidence runs out.
    let now = replay.now();
    assert!(!bridge_frame::on_frame(&mut replay.state, now, &*shell));
    assert_eq!(shell.frames.lock().expect("frames").len(), 1);
    // 1201 ms later the expiry render sends the empty frame.
    replay.clock.advance(1_200);
    let now = replay.now();
    assert!(!bridge_frame::on_frame(&mut replay.state, now, &*shell));
    replay.clock.advance(1);
    let now = replay.now();
    assert!(bridge_frame::on_frame(&mut replay.state, now, &*shell));
    let sent = shell.frames.lock().expect("frames").clone();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1]["markers"], json!([]), "the evidence ran out");
}

/// The bridge refuses evidence older than this (native_overlay_bridge.rs,
/// `EVIDENCE_TTL_MS`).
const BRIDGE_TTL: Duration = Duration::from_millis(1_200);

/// No events from the host.
struct NoEvents(VecDeque<AppEvent>);

impl futures_core::Stream for NoEvents {
    type Item = AppEvent;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<AppEvent>> {
        Poll::Ready(self.get_mut().0.pop_front())
    }
}

fn frame_with(text: &str) -> Value {
    json!({
        "evidenceBinding": { "gameId": 1, "sessionKey": "s" },
        "markers": [{ "xPx": 1, "yPx": 1, "text": text, "remainingSeconds": 1, "source": "live", "kind": "baron" }],
    })
}

/// A host on the other end of a real session. It records every frame it
/// receives with the moment it arrived, holds the reply to frame "A" until
/// the test releases it and then refuses it, and accepts every other frame
/// at once.
struct SlowHost {
    seen: tokio::sync::mpsc::UnboundedReceiver<(String, Instant)>,
    release: Arc<tokio::sync::Notify>,
    replied: Arc<AtomicBool>,
}

async fn slow_host() -> (SlowHost, ClientSession<tokio::io::DuplexStream>) {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let (seen_tx, seen) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(tokio::sync::Notify::new());
    let replied = Arc::new(AtomicBool::new(false));
    let (host_release, host_replied) = (Arc::clone(&release), Arc::clone(&replied));
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("server handshake");
        session
            .serve(
                move |cmd: String, args: Value| {
                    let seen_tx = seen_tx.clone();
                    let release = Arc::clone(&host_release);
                    let replied = Arc::clone(&host_replied);
                    async move {
                        assert_eq!(cmd, "publish_native_overlay_minimap");
                        let text = args["frame"]["markers"][0]["text"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned();
                        let _ = seen_tx.send((text.clone(), Instant::now()));
                        if text == "A" {
                            release.notified().await;
                            replied.store(true, Ordering::SeqCst);
                            return Err("evidence_obsolete".to_owned());
                        }
                        Ok(Value::Null)
                    }
                },
                NoEvents(VecDeque::new()),
            )
            .await
    });
    let client = ClientSession::new(client_io)
        .await
        .expect("client handshake");
    (
        SlowHost {
            seen,
            release,
            replied,
        },
        client,
    )
}

#[tokio::test]
async fn the_next_frame_goes_out_while_an_earlier_reply_is_still_pending() {
    // overlay.js:1135-1138 invokes every changed frame at once; a reply the
    // host takes its time with must not hold the next frame back until its
    // evidence is stale for the bridge.
    let (mut host, client) = slow_host().await;
    let rejected = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&rejected);
    let sender = bridge_frame::spawn_sender(client, move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });

    sender.send(frame_with("A")).expect("the sender runs");
    let (first, _) = host.seen.recv().await.expect("A reaches the host");
    assert_eq!(first, "A");

    let sent = Instant::now();
    sender.send(frame_with("B")).expect("the sender runs");
    let (second, arrived) = tokio::time::timeout(BRIDGE_TTL, host.seen.recv())
        .await
        .expect("B reaches the host within its TTL although A is unanswered")
        .expect("the host lives");
    assert_eq!(second, "B");
    assert!(
        !host.replied.load(Ordering::SeqCst),
        "B arrived before A was answered"
    );
    assert!(arrived.duration_since(sent) < BRIDGE_TTL);

    // More frames keep their order on the wire.
    for text in ["C", "D", "E"] {
        sender.send(frame_with(text)).expect("the sender runs");
    }
    let mut order = Vec::new();
    for _ in 0..3 {
        order.push(host.seen.recv().await.expect("the host lives").0);
    }
    assert_eq!(order, ["C", "D", "E"]);
    assert_eq!(
        rejected.load(Ordering::SeqCst),
        0,
        "nothing was refused yet"
    );

    // A's late refusal still reaches the bridge memory.
    host.release.notify_one();
    tokio::time::timeout(Duration::from_secs(2), async {
        while rejected.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the refusal of A is reported");
    assert_eq!(rejected.load(Ordering::SeqCst), 1, "only A was refused");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_thread_pool_the_requests_leave_in_the_order_of_the_frames() {
    // A raw host on the wire: it answers the handshake and then reads the
    // request lines as they come, answering none of them.
    use companion_ipc::protocol::message::PROTOCOL;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let (client_io, peer_io) = tokio::io::duplex(1 << 20);
    let (peer_read, mut peer_write) = tokio::io::split(peer_io);
    let mut lines = BufReader::new(peer_read).lines();
    let client = tokio::spawn(ClientSession::new(client_io));
    let hello = lines
        .next_line()
        .await
        .expect("io")
        .expect("the client hello");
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
    let sender = bridge_frame::spawn_sender(client, || {});
    let texts: Vec<String> = (0..50).map(|i| format!("{i}")).collect();
    for text in &texts {
        sender.send(frame_with(text)).expect("the sender runs");
    }
    let mut seen = Vec::new();
    let read = async {
        while seen.len() < texts.len() {
            let line = lines
                .next_line()
                .await
                .expect("io")
                .expect("a request line");
            let request: Value = serde_json::from_str(&line).expect("JSON");
            seen.push(
                request["args"]["frame"]["markers"][0]["text"]
                    .as_str()
                    .expect("a text")
                    .to_owned(),
            );
        }
    };
    tokio::time::timeout(BRIDGE_TTL, read)
        .await
        .expect("every frame is on the wire within the TTL, no reply given");
    assert_eq!(seen, texts);
}
