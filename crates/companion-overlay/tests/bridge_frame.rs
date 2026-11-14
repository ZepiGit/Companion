//! The minimap frame `publish_native_overlay_minimap` carries, against the
//! frames the real overlay page published in the oracle
//! (`tests/golden/overlay_minimap.json`): the same frames, in the same order,
//! with the same evidence binding, markers, texts and desktop positions,
//! sent only when they change and sent again after a refused publish.

mod minimap_replay;

use std::sync::Arc;

use companion_core::overlay::minimap_layer::{
    bridge_payload, BridgePublisher, Marker, MinimapFrame, MARKER_CAP,
};
use companion_ipc::events::EventName;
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
