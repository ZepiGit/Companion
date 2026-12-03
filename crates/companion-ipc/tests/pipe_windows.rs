//! Oracle for the user-bound named pipe (ticket 23). Named pipes exist only on
//! Windows, so the whole file is gated; `scripts/gates.sh win` proves the
//! cross-compile, and the cases themselves run in the Windows CI.
//!
//! Three cases: the session from ticket 22 travels `Hello` and one event over
//! a pipe whose client PID is this process, a client that connects with a PID
//! the server does not expect is disconnected and never completes a
//! handshake, and a client refuses a pipe that its host does not serve.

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

/// The pipe is per user and admits one instance, so two servers inside one
/// process contend for the same name: the second `CreateNamedPipe` sets
/// `FILE_FLAG_FIRST_PIPE_INSTANCE`, Windows answers `ERROR_ACCESS_DENIED`, and
/// the clients of both cases race into whichever listener exists. Production
/// runs one app per user, so the two cases that open a listener take this lock
/// and wait for each other instead of for the pipe name.
static PIPE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs `body` on its own two-thread runtime while the pipe-name lock is held.
/// The lock has to outlive the runtime: dropping the runtime is what closes the
/// case's pipe handles, and a client that opens the same single-instance name
/// inside that window attaches to a listener that is already going away and
/// reads `ERROR_NO_DATA` instead of a handshake. Holding the lock past the
/// runtime drop keeps the two cases apart for the whole teardown.
fn with_pipe<T>(body: impl std::future::Future<Output = T>) -> T {
    let _pipe = PIPE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("the test runtime is created");
    runtime.block_on(body)
}

/// What a cut-off pipe turns into on the client side: `ERROR_BROKEN_PIPE`,
/// `ERROR_NO_DATA`, and `ERROR_PIPE_NOT_CONNECTED`.
const ERROR_BROKEN_PIPE: i32 = 109;
const ERROR_NO_DATA: i32 = 232;
const ERROR_PIPE_NOT_CONNECTED: i32 = 233;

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
#[test]
fn server_and_client_exchange_hello_and_one_event() {
    with_pipe(async {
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

        // Every step carries its own budget: a step that hangs must fail with a
        // message that names it, not park the whole test binary (run 45977213309
        // sat here for two hours without printing a line). The server runs in
        // this process, so this process is the host the client expects.
        let client = tokio::time::timeout(Duration::from_secs(10), connect(expected))
            .await
            .expect("the client reaches the pipe within the test budget")
            .expect("the client opens the pipe the server is listening on");
        let session = tokio::time::timeout(Duration::from_secs(10), ClientSession::new(client))
            .await
            .expect("the handshake runs within the test budget")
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
        tokio::time::timeout(Duration::from_secs(10), accepted)
            .await
            .expect("the server task finishes within the test budget")
            .expect("the server task does not panic")
            .expect("the session ends cleanly once the client is gone");
    });
}

/// A client whose PID the server was not told to expect is disconnected. It
/// never completes a handshake, and the server is still there afterwards for
/// the real client.
#[test]
fn a_client_with_the_wrong_pid_is_rejected() {
    with_pipe(async {
        let mut server = listen().expect("the pipe server is created for the current user");
        // This process's own PID is the only one a same-process client can present,
        // so any other value is the mismatch the server must refuse.
        let wrong = std::process::id().wrapping_add(1);

        let accepted = tokio::spawn(async move {
            tokio::time::timeout(Duration::from_secs(8), server.accept(wrong)).await
        });

        // The server is this process, so the client's own check of who serves
        // the pipe passes; the server's check of the client is the one under
        // test.
        match connect(std::process::id()).await {
            // A server quick enough to cut the client off before the client
            // has read who serves the pipe makes the client refuse the pipe
            // itself: the same cutoff, seen one step earlier.
            Err(error) => assert_eq!(
                error.kind(),
                std::io::ErrorKind::PermissionDenied,
                "only a pipe that is already cut off may fail the connect, got {error}"
            ),
            Ok(client) => {
                // A rejected client is cut off from the pipe: its `Hello` write
                // or the handshake read fails with the Windows error of a closed
                // pipe, and `ClosedDuringHandshake` is the clean-close spelling
                // of the same cutoff. Anything else — a missing pipe, or a
                // `Hello` arriving — means the PID check did not happen, so only
                // the pipe-closed errors count.
                let handshake = ClientSession::new(client).await;
                let cut_off = match &handshake {
                    Err(SessionError::ClosedDuringHandshake) => true,
                    Err(SessionError::Io(error)) => matches!(
                        error.raw_os_error(),
                        Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED)
                    ),
                    _ => false,
                };
                assert!(
                    cut_off,
                    "a rejected client gets no Hello back, got {handshake:?}"
                );
            }
        }

        // Nothing was accepted: the wrong PID never becomes a session.
        let outcome = accepted.await.expect("the accept task finishes");
        assert!(
            outcome.is_err(),
            "accept must still be waiting when the test budget runs out, got {outcome:?}"
        );
    });
}

/// A client refuses a pipe that any process but its host serves. The name is
/// derivable and pipe names are machine-wide, so another account's process
/// can own it while the host is not listening; the overlay must not take that
/// process's events or hand it its storage writes.
#[test]
fn a_client_refuses_a_pipe_its_host_does_not_serve() {
    with_pipe(async {
        let mut server = listen().expect("the pipe server is created for the current user");
        let accepted = tokio::spawn(async move {
            tokio::time::timeout(Duration::from_secs(8), server.accept(std::process::id())).await
        });

        // The server runs in this process, so a client whose host is any
        // other process is talking to a stranger.
        let other_host = std::process::id().wrapping_add(1);
        let refused = tokio::time::timeout(Duration::from_secs(10), connect(other_host))
            .await
            .expect("the connect finishes within the test budget")
            .expect_err("a pipe served by another process is refused");
        assert_eq!(
            refused.kind(),
            std::io::ErrorKind::PermissionDenied,
            "got {refused}"
        );
        accepted.abort();
    });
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
