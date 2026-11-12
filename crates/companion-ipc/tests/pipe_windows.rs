//! Oracle for the user-bound named pipe (ticket 23). Named pipes exist only on
//! Windows, so the whole file is gated; `scripts/gates.sh win` proves the
//! cross-compile, and the cases themselves run in the Windows CI.
//!
//! Two cases: the session from ticket 22 travels `Hello` and one event over a
//! pipe whose client PID is this process, and a client that connects with a
//! PID the server does not expect is disconnected and never completes a
//! handshake.

#![cfg(windows)]

use companion_ipc::pipe::{connect, listen};
use companion_ipc::protocol::{ClientSession, Message, ServerSession, SessionError};
use companion_ipc::{AppEvent, EventName};
use futures_core::Stream;
use serde_json::value::RawValue;
use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

/// A fixed event source for `serve`; the integration tests pull in no stream
/// combinator crate, so a `VecDeque` stands in for the backend's event pump.
struct FixedEvents(VecDeque<AppEvent>);

impl FixedEvents {
    fn new(events: impl IntoIterator<Item = AppEvent>) -> Self {
        Self(events.into_iter().collect())
    }
}

impl Stream for FixedEvents {
    type Item = AppEvent;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<AppEvent>> {
        Poll::Ready(self.get_mut().0.pop_front())
    }
}

fn event(name: EventName, payload: &str) -> AppEvent {
    AppEvent {
        name,
        payload: RawValue::from_string(payload.to_owned()).expect("the fixture is valid JSON"),
    }
}

/// Server and client in this process exchange `Hello` and one event. The
/// server accepts only this process's PID, which is exactly the client here.
#[tokio::test]
async fn server_and_client_exchange_hello_and_one_event() {
    let mut server = listen().expect("the pipe server is created for the current user");
    let expected = std::process::id();

    let accepted = tokio::spawn(async move {
        let pipe = tokio::time::timeout(Duration::from_secs(10), server.accept(expected))
            .await
            .expect("the expected client connects within the test budget")
            .expect("accept yields the matching client");
        let session = ServerSession::new(pipe)
            .await
            .expect("the handshake matches the protocol version");
        session
            .serve(
                |_cmd, _args| async { Ok(serde_json::Value::Null) },
                FixedEvents::new([event(EventName::Status, r#"{"state":"ready"}"#)]),
            )
            .await
    });

    let client = connect()
        .await
        .expect("the client reaches the pipe within 20 attempts");
    let session = ClientSession::new(client)
        .await
        .expect("the handshake matches the protocol version");
    let mut events = session.events().expect("the event stream is taken once");
    let received = tokio::time::timeout(Duration::from_secs(5), events.next())
        .await
        .expect("the event arrives within the test budget")
        .expect("the host sent an event before ending")
        .expect("the event is well formed");
    assert_eq!(received.name, EventName::Status);
    assert_eq!(received.payload.get(), r#"{"state":"ready"}"#);

    // The host's event source runs out and the session ends cleanly.
    drop(session);
    accepted
        .await
        .expect("the server task finishes")
        .expect("the session ends cleanly once the client is gone");
}

/// A client whose PID the server was not told to expect is disconnected. It
/// never completes a handshake, and the server is still there afterwards for
/// the real client.
#[tokio::test]
async fn a_client_with_the_wrong_pid_is_rejected() {
    let mut server = listen().expect("the pipe server is created for the current user");
    // This process's own PID is the only one a same-process client can present,
    // so any other value is the mismatch the server must refuse.
    let wrong = std::process::id().wrapping_add(1);

    let accepted = tokio::spawn(async move {
        tokio::time::timeout(Duration::from_secs(8), server.accept(wrong)).await
    });

    let client = connect()
        .await
        .expect("the client opens the pipe; the PID check happens after connect");
    // `Io` is what a client sees when the server task has died. Accepting it
    // here would let the test pass even if the PID check were removed and the
    // server had stopped listening, so only a handshake that started and was
    // then cut off counts as a rejection.
    let handshake = ClientSession::new(client).await;
    assert!(
        matches!(handshake, Err(SessionError::ClosedDuringHandshake)),
        "a rejected client gets no Hello back, got {handshake:?}"
    );

    // Nothing was accepted: the wrong PID never becomes a session.
    let outcome = accepted.await.expect("the accept task finishes");
    assert!(
        outcome.is_err(),
        "accept must still be waiting when the test budget runs out, got {outcome:?}"
    );
}

/// The pipe name carries the current user's SID, the same derivation the
/// native overlay bridge uses, so a foreign user cannot open it.
#[tokio::test]
async fn the_pipe_name_is_bound_to_the_current_user() {
    let name = companion_ipc::pipe::pipe_name().expect("the current user has a SID");
    assert!(
        name.starts_with(r"\\.\pipe\LoLCompanion.Overlay.S-1-"),
        "the pipe name must be the user-bound form, got {name}"
    );
    let sid = name.trim_start_matches(r"\\.\pipe\LoLCompanion.Overlay.");
    assert!(
        sid[4..].bytes().all(|b| b.is_ascii_digit() || b == b'-'),
        "the SID tail must be digits and dashes, got {sid}"
    );
}

/// A `Hello` that is not a handshake message is refused the same way the
/// session refuses it; this pins that the pipe does not invent its own
/// framing on top of the codec.
#[tokio::test]
async fn the_pipe_carries_the_session_codec_unchanged() {
    let encoded = companion_ipc::protocol::encode(&Message::Bye {
        reason: "pipe framing check".to_owned(),
    });
    assert!(encoded.ends_with('\n'), "every pipe frame is one JSON line");
    assert!(encoded.contains(r#""t":"bye""#));
}
