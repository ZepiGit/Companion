//! Oracle for the overlay protocol: the seven session cases, driven over
//! `tokio::io::duplex`, plus the exact wire form of every message.
//! The wire spellings (`{"t":"hello",…}`) are part of the contract; the golden
//! strings below pin them byte for byte.

// Only `FixedEvents` of the shared module is used by these session cases.
#[allow(dead_code)]
mod common;

use common::FixedEvents;
use companion_ipc::protocol::{
    decode, encode, ClientSession, CodecError, Message, Role, ServerSession, SessionError,
    WindowRect, WindowTarget, INVOKE_TIMEOUT, MAX_LINE_BYTES, PROTOCOL,
};
use companion_ipc::{AppEvent, EventName};
use futures_core::Stream;
use serde_json::value::RawValue;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

/// Raw JSON text for the payload/args fields that travel untouched.
fn raw(text: &str) -> Box<RawValue> {
    RawValue::from_string(text.to_owned()).expect("the test helper only feeds valid JSON")
}

async fn write_line<W: tokio::io::AsyncWrite + Unpin>(stream: &mut W, line: &str) {
    stream
        .write_all(line.as_bytes())
        .await
        .expect("the manual peer can write");
}

/// Reads one newline-terminated line the way the manual peer sees it, the
/// framing newline included.
async fn read_line<R: tokio::io::AsyncRead + Unpin>(stream: &mut R) -> Option<String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 512];
    loop {
        if let Some(end) = buffer.iter().position(|&byte| byte == b'\n') {
            let line: Vec<u8> = buffer.drain(..=end).collect();
            return Some(String::from_utf8(line).expect("the peer sends utf-8"));
        }
        let read = stream
            .read(&mut chunk)
            .await
            .expect("the manual peer can read");
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
}

/// Case 1: both sides open with `Hello` in the pinned byte form, and every
/// message encodes/decodes exactly as the contract spells it.
#[tokio::test]
async fn hello_is_exchanged_in_the_pinned_wire_form() {
    // Client side: the overlay process says hello first.
    let (client_io, mut peer_io) = tokio::io::duplex(64 * 1024);
    let client = tokio::spawn(async move {
        ClientSession::new(client_io)
            .await
            .expect("the client handshake succeeds")
    });
    let expected_hello = format!(
        "{{\"t\":\"hello\",\"protocol\":{PROTOCOL},\"role\":\"overlay\",\"pid\":{},\"hwnds\":[]}}\n",
        std::process::id()
    );
    assert_eq!(
        read_line(&mut peer_io).await.as_deref(),
        Some(expected_hello.as_str()),
        "the client opens with its own hello line"
    );
    write_line(
        &mut peer_io,
        &format!(
            "{{\"t\":\"hello\",\"protocol\":{PROTOCOL},\"role\":\"host\",\"pid\":4242,\"hwnds\":[11,22]}}\n"
        ),
    )
    .await;
    drop(client.await.expect("the client task joins"));

    // Server side: the host announces itself the same way, with the host role.
    let (mut peer_io, server_io) = tokio::io::duplex(64 * 1024);
    let server = tokio::spawn(async move {
        ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds")
    });
    let expected_hello = format!(
        "{{\"t\":\"hello\",\"protocol\":{PROTOCOL},\"role\":\"host\",\"pid\":{},\"hwnds\":[]}}\n",
        std::process::id()
    );
    assert_eq!(
        read_line(&mut peer_io).await.as_deref(),
        Some(expected_hello.as_str()),
        "the server opens with its own hello line"
    );
    write_line(
        &mut peer_io,
        &format!(
            "{{\"t\":\"hello\",\"protocol\":{PROTOCOL},\"role\":\"overlay\",\"pid\":7,\"hwnds\":[]}}\n"
        ),
    )
    .await;
    drop(server.await.expect("the server task joins"));

    // The remaining messages, pinned byte for byte.
    let request = Message::Request {
        id: 3,
        cmd: "get_overlay_control".to_owned(),
        args: raw("{}"),
    };
    assert_eq!(
        encode(&request),
        "{\"t\":\"request\",\"id\":3,\"cmd\":\"get_overlay_control\",\"args\":{}}\n"
    );
    let response = Message::Response {
        id: 3,
        ok: Some(json!({ "enabled": true, "revision": 0 })),
        err: None,
    };
    assert_eq!(
        encode(&response),
        "{\"t\":\"response\",\"id\":3,\"ok\":{\"enabled\":true,\"revision\":0},\"err\":null}\n"
    );
    let event = Message::Event {
        name: EventName::RelicTimers,
        payload: raw("[1,2]"),
    };
    assert_eq!(
        encode(&event),
        "{\"t\":\"event\",\"name\":\"relic-timers\",\"payload\":[1,2]}\n"
    );
    let window = Message::Window {
        target: WindowTarget::Loadscreen,
        visible: true,
        rect: WindowRect {
            x: -8,
            y: 0,
            width: 1920,
            height: 1080,
        },
        interactive: false,
    };
    assert_eq!(
        encode(&window),
        "{\"t\":\"window\",\"target\":\"loadscreen\",\"visible\":true,\"rect\":{\"x\":-8,\"y\":0,\
         \"width\":1920,\"height\":1080},\"interactive\":false}\n"
    );
    let bye = Message::Bye {
        reason: "protocol version 9 unsupported".to_owned(),
    };
    assert_eq!(
        encode(&bye),
        "{\"t\":\"bye\",\"reason\":\"protocol version 9 unsupported\"}\n"
    );

    // Decoding round-trips the same shapes and keeps raw JSON untouched —
    // the payload still carries the sender's exact spacing.
    let decoded = decode("{\"t\":\"event\",\"name\":\"relic-timers\",\"payload\":[1, 2]}")
        .expect("an event line decodes");
    match decoded {
        Message::Event { name, payload } => {
            assert_eq!(name, EventName::RelicTimers);
            assert_eq!(payload.get(), "[1, 2]", "the payload stays byte-identical");
        }
        other => panic!("expected an event, got {other:?}"),
    }
    let decoded = decode(
        "{\"t\":\"request\",\"id\":9,\"cmd\":\"storage_set\",\"args\":{\"key\":\"timers_v1\",\"value\":\"1\",\"sourceId\":\"overlay\"}}",
    )
    .expect("a request line decodes");
    match decoded {
        Message::Request { id, cmd, args } => {
            assert_eq!(id, 9);
            assert_eq!(cmd, "storage_set");
            assert_eq!(
                args.get(),
                "{\"key\":\"timers_v1\",\"value\":\"1\",\"sourceId\":\"overlay\"}"
            );
        }
        other => panic!("expected a request, got {other:?}"),
    }
}

/// Case 2: a peer that answers `Hello` with a foreign protocol version gets
/// `Bye` and the session ends with `Version` — on both sides.
#[tokio::test]
async fn a_foreign_protocol_version_ends_with_bye() {
    // Client side: the host speaks protocol 2.
    let (client_io, mut peer_io) = tokio::io::duplex(64 * 1024);
    let client = tokio::spawn(async move { ClientSession::new(client_io).await });
    let _ = read_line(&mut peer_io).await;
    write_line(
        &mut peer_io,
        "{\"t\":\"hello\",\"protocol\":2,\"role\":\"host\",\"pid\":1,\"hwnds\":[]}\n",
    )
    .await;
    let error = client
        .await
        .expect("the client task joins")
        .expect_err("a foreign version must fail the handshake");
    // Patterns, not equality: SessionError carries a real io::Error and so
    // cannot implement PartialEq. The golden hello lines pin PROTOCOL = 1.
    assert!(
        matches!(error, SessionError::Version { ours: 1, theirs: 2 }),
        "expected Version {{ ours: 1, theirs: 2 }}, got {error:?}"
    );
    let bye = read_line(&mut peer_io)
        .await
        .expect("the client says bye before giving up");
    match decode(&bye) {
        Ok(Message::Bye { reason }) => {
            assert!(reason.contains('2'), "bye names the version: {reason}")
        }
        other => panic!("expected a bye, got {other:?}"),
    }

    // Server side: the overlay child speaks protocol 0.
    let (mut peer_io, server_io) = tokio::io::duplex(64 * 1024);
    let server = tokio::spawn(async move { ServerSession::new(server_io).await });
    let _ = read_line(&mut peer_io).await;
    write_line(
        &mut peer_io,
        "{\"t\":\"hello\",\"protocol\":0,\"role\":\"overlay\",\"pid\":1,\"hwnds\":[]}\n",
    )
    .await;
    let error = server
        .await
        .expect("the server task joins")
        .expect_err("a foreign version must fail the handshake");
    assert!(
        matches!(error, SessionError::Version { ours: 1, theirs: 0 }),
        "expected Version {{ ours: 1, theirs: 0 }}, got {error:?}"
    );
    let bye = read_line(&mut peer_io)
        .await
        .expect("the server says bye before giving up");
    assert!(
        matches!(decode(&bye), Ok(Message::Bye { .. })),
        "the server ends the handshake with bye"
    );
}

/// A window command the host mirrors must arrive at the client as a `Window`
/// message. Wrapping it in an event would end the session: the client treats
/// anything but `Event`, `Response` and `Bye` as unexpected. The line is read
/// off the wire to pin the exact byte form; the client-side handling has its
/// own test below (`the_client_yields_windows_and_stays_alive`).
#[tokio::test]
async fn mirrored_windows_arrive_as_window_messages() {
    let (mut client_io, server_io) = tokio::io::duplex(64 * 1024);
    let windows = FixedWindows::new([Message::Window {
        target: WindowTarget::Overlay,
        visible: true,
        rect: WindowRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        interactive: false,
    }]);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve_with_windows(
                |_cmd: String, _args: Value| async { Ok::<_, String>(Value::Null) },
                FixedEvents::new([]),
                windows,
            )
            .await
    });
    // Read the raw line off the wire instead of through the client, so the
    // byte form is pinned even if the client-side stream shape changes.
    // The handshake is completed by hand (same byte form as case 1).
    client_io
        .write_all(
            encode(&Message::Hello {
                protocol: PROTOCOL,
                role: Role::Overlay,
                pid: std::process::id(),
                hwnds: Vec::new(),
            })
            .as_bytes(),
        )
        .await
        .expect("the handshake write succeeds");
    let mut buffer = Vec::new();
    let hello = read_line_from(&mut client_io, &mut buffer).await;
    assert!(
        matches!(decode(&hello), Ok(Message::Hello { .. })),
        "the first line is the server's Hello, got {hello}"
    );
    let mirrored = read_line_from(&mut client_io, &mut buffer).await;
    match decode(&mirrored) {
        Ok(Message::Window {
            target, visible, ..
        }) => {
            assert_eq!(target, WindowTarget::Overlay);
            assert!(visible);
        }
        other => panic!("the mirror must arrive as a Window message, got {other:?}"),
    }
}

/// A real `ClientSession` must survive a `Window` message. The
/// client routes the mirror into its window stream, and the session keeps
/// carrying events and answering requests afterwards.
#[tokio::test]
async fn the_client_yields_windows_and_stays_alive() {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let rect = WindowRect {
        x: -192,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let windows = FixedWindows::new([Message::Window {
        target: WindowTarget::Overlay,
        visible: true,
        rect,
        interactive: false,
    }]);
    let events = FixedEvents::new([AppEvent {
        name: EventName::GlobalKey,
        payload: raw(r#"{"key":"Tab","down":true}"#),
    }]);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve_with_windows(
                |_cmd: String, _args: Value| async { Ok::<_, String>(json!({})) },
                events,
                windows,
            )
            .await
    });
    let session = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");

    let mut windows = session
        .windows()
        .expect("the window stream is taken exactly once");
    let window = windows
        .next()
        .await
        .expect("the window message arrives")
        .expect("the window message decodes");
    assert_eq!(window.target, WindowTarget::Overlay);
    assert_eq!(window.rect, rect);
    assert!(window.visible);
    assert!(!window.interactive);

    // The session is alive after the Window message: events still flow and
    // requests are still answered. This is what used to break — the reader
    // ended the session on the first `Window` message.
    let mut events = session
        .events()
        .expect("the event stream is taken exactly once");
    let event = events
        .next()
        .await
        .expect("events still flow after a window message")
        .expect("the event decodes");
    assert_eq!(event.name, EventName::GlobalKey);
    let answer = session
        .invoke("get_overlay_control", json!({}))
        .await
        .expect("an invoke still works after a window message");
    assert_eq!(answer, json!({}));
}

async fn read_line_from<S>(stream: &mut S, buffer: &mut Vec<u8>) -> String
where
    S: AsyncReadExt + Unpin,
{
    loop {
        if let Some(position) = buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = buffer.drain(..=position).collect();
            return String::from_utf8(line).expect("the session writes UTF-8");
        }
        let mut chunk = [0_u8; 1024];
        let read = stream
            .read(&mut chunk)
            .await
            .expect("the duplex stays open");
        assert!(read > 0, "the server closed before sending the window");
        buffer.extend_from_slice(&chunk[..read]);
    }
}

struct FixedWindows(VecDeque<Message>);

impl FixedWindows {
    fn new(messages: impl IntoIterator<Item = Message>) -> Self {
        Self(messages.into_iter().collect())
    }
}

impl Stream for FixedWindows {
    type Item = Message;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Message>> {
        Poll::Ready(self.get_mut().0.pop_front())
    }
}

/// The wiring of the overlay host's `serve_session`: window changes flow
/// through a channel as the third parameter of `serve_with_windows` — as the
/// `Window` message they already are, never as a wrapped event — while the
/// tapped backend events stay the second stream.
/// Regression: the host used to pack the mirror into a `move-mode` event,
/// which the client routed as a plain event and dropped the session on.
#[tokio::test]
async fn the_host_mirror_channel_reaches_the_client_window_stream() {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let (mirror_tx, mirror_rx) = mpsc::channel::<Message>(8);
    let rect = WindowRect {
        x: -192,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let tapped = FixedEvents::new([AppEvent {
        name: EventName::GlobalKey,
        payload: raw(r#"{"key":"Tab","down":true}"#),
    }]);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve_with_windows(
                |_cmd: String, _args: Value| async { Ok::<_, String>(json!({})) },
                tapped,
                MirrorChannel { inner: mirror_rx },
            )
            .await
    });
    let session = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");

    // The window change goes out over a real channel.
    mirror_tx
        .send(Message::Window {
            target: WindowTarget::Overlay,
            visible: true,
            rect,
            interactive: false,
        })
        .await
        .expect("the mirror channel accepts the anchor change");

    let mut windows = session
        .windows()
        .expect("the window stream is taken exactly once");
    let window = windows
        .next()
        .await
        .expect("the mirrored window arrives")
        .expect("the mirrored window decodes");
    assert_eq!(window.target, WindowTarget::Overlay);
    assert_eq!(window.rect, rect);

    // The client took the message as a window, not as a `move-mode` event:
    // the session is alive, events still flow and invokes still work.
    let mut events = session
        .events()
        .expect("the event stream is taken exactly once");
    let event = events
        .next()
        .await
        .expect("events still flow after the mirror")
        .expect("the event decodes");
    assert_eq!(event.name, EventName::GlobalKey);
    let answer = session
        .invoke("get_overlay_control", json!({}))
        .await
        .expect("an invoke still works after the mirror");
    assert_eq!(answer, json!({}));
}

/// A two-line wrapper: tokio's `Receiver` is only a `Stream` behind the
/// `stream` feature, which neither this crate nor the product ships.
struct MirrorChannel {
    inner: mpsc::Receiver<Message>,
}

impl Stream for MirrorChannel {
    type Item = Message;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Message>> {
        self.get_mut().inner.poll_recv(cx)
    }
}

/// Case 3: events the server pumps into its source arrive on the client's
/// event stream with name and payload untouched, and the session keeps
/// serving requests after the source ran dry.
#[tokio::test]
async fn server_events_reach_the_client_stream() {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let events = FixedEvents::new([
        AppEvent {
            name: EventName::RelicTimers,
            payload: raw("{\"timers\":[]}"),
        },
        AppEvent {
            name: EventName::GlobalKey,
            payload: raw("{\"key\":\"F8\",\"down\":true}"),
        },
    ]);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve(
                |_cmd: String, _args: Value| async {
                    Ok::<_, String>(json!({ "enabled": true, "revision": 1 }))
                },
                events,
            )
            .await
    });
    let client = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");

    let mut events = client.events().expect("the event stream is still untaken");
    let first = events
        .next()
        .await
        .expect("the first event arrives")
        .expect("the first event is not an error");
    assert_eq!(first.name, EventName::RelicTimers);
    assert_eq!(first.payload.get(), "{\"timers\":[]}");
    let second = events
        .next()
        .await
        .expect("the second event arrives")
        .expect("the second event is not an error");
    assert_eq!(second.name, EventName::GlobalKey);
    assert_eq!(second.payload.get(), "{\"key\":\"F8\",\"down\":true}");

    // The source has ended by now, but the session itself still works.
    let value = client
        .invoke("get_overlay_control", json!({}))
        .await
        .expect("requests keep working after the event source ended");
    assert_eq!(value, json!({ "enabled": true, "revision": 1 }));
}

/// Case 4: two requests in flight, answered in the opposite order — the
/// client matches `Response` to `Request` by id, not by arrival order. The
/// peer holds both requests, so the reorder is the test's doing, not the
/// scheduler's.
#[tokio::test]
async fn responses_are_matched_by_id_even_when_reordered() {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let (_peer, mut seen, write) = peer_holding_ordered_requests(server_io);
    let client = std::sync::Arc::new(
        ClientSession::new(client_io)
            .await
            .expect("the client handshake succeeds"),
    );
    let invoke = |cmd: &'static str| {
        let client = std::sync::Arc::clone(&client);
        tokio::spawn(async move { client.invoke(cmd, json!({})).await })
    };
    // The peer reads one request at a time, so the second leaves only once
    // the first has arrived.
    let slow = invoke("get_jungle_route");
    let (slow_id, slow_cmd) = seen.recv().await.expect("the peer sees the first request");
    assert_eq!(slow_cmd, "get_jungle_route");
    let fast = invoke("get_relic_timers_snapshot");
    let (fast_id, fast_cmd) = seen.recv().await.expect("the peer sees the second request");
    assert_eq!(fast_cmd, "get_relic_timers_snapshot");
    assert_ne!(slow_id, fast_id);

    // The request written last is answered first.
    write
        .send(ordered_response(fast_id, json!({ "which": "fast" })))
        .expect("the peer lives");
    let value = tokio::time::timeout(Duration::from_secs(5), fast)
        .await
        .expect("the answered request completes")
        .expect("the invoke task does not panic")
        .expect("the invoke succeeds");
    assert_eq!(
        value,
        json!({ "which": "fast" }),
        "the answer reaches its own waiter"
    );
    assert!(
        !slow.is_finished(),
        "the request written first is still unanswered"
    );

    write
        .send(ordered_response(slow_id, json!({ "which": "slow" })))
        .expect("the peer lives");
    let value = tokio::time::timeout(Duration::from_secs(5), slow)
        .await
        .expect("the answered request completes")
        .expect("the invoke task does not panic")
        .expect("the invoke succeeds");
    assert_eq!(
        value,
        json!({ "which": "slow" }),
        "the answer reaches its own waiter"
    );
}

/// Case 5: an invoke whose response never comes gives up after the 5 s
/// timeout instead of waiting forever. The clock is paused, so the test does
/// not spend the five seconds it measures.
#[tokio::test(start_paused = true)]
async fn invoke_gives_up_after_five_seconds() {
    assert_eq!(INVOKE_TIMEOUT, Duration::from_secs(5));
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve(
                |cmd: String, _args: Value| async move {
                    if cmd == "never" {
                        // A handler that hangs: the client must not wait forever.
                        std::future::pending::<Result<Value, String>>().await
                    } else {
                        Ok(json!({}))
                    }
                },
                FixedEvents(VecDeque::new()),
            )
            .await
    });
    let client = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");

    let started = tokio::time::Instant::now();
    let error = client
        .invoke("never", json!({}))
        .await
        .expect_err("the invoke times out");
    assert!(matches!(error, SessionError::Timeout), "got {error:?}");
    assert!(
        started.elapsed() >= INVOKE_TIMEOUT,
        "the wait covered the whole timeout"
    );
}

/// Case 6: lines beyond `MAX_LINE_BYTES` are rejected — inclusive limit at
/// the codec level, and a session ends with `TooLong` when a peer sends one.
#[tokio::test]
async fn lines_beyond_four_mib_are_rejected() {
    // Codec level: exactly 4 MiB still decode, one byte more do not.
    let prefix = "{\"t\":\"event\",\"name\":\"status\",\"payload\":\"";
    let suffix = "\"}";
    let padding = MAX_LINE_BYTES - prefix.len() - suffix.len();
    let at_limit = format!("{prefix}{}{suffix}", "x".repeat(padding));
    assert_eq!(at_limit.len(), MAX_LINE_BYTES);
    assert!(
        matches!(decode(&at_limit), Ok(Message::Event { .. })),
        "a line of exactly MAX_LINE_BYTES decodes"
    );
    let one_over = format!("{at_limit}x");
    assert_eq!(one_over.len(), MAX_LINE_BYTES + 1);
    assert!(
        matches!(decode(&one_over), Err(CodecError::TooLong)),
        "a longer line reports TooLong"
    );
    // The framing newline is no part of the limit: a line `encode` wrote for
    // a message of exactly 4 MiB decodes, and one byte more still does not.
    assert!(
        matches!(decode(&format!("{at_limit}\n")), Ok(Message::Event { .. })),
        "a line of exactly MAX_LINE_BYTES decodes with its newline"
    );
    assert!(
        matches!(decode(&format!("{one_over}\n")), Err(CodecError::TooLong)),
        "a longer line reports TooLong with its newline too"
    );
    // Only the one framing newline is free: a second one is a byte of the line.
    assert!(
        matches!(decode(&format!("{at_limit}\n\n")), Err(CodecError::TooLong)),
        "a second newline counts toward the limit"
    );

    // Session level: the peer sends a 4 MiB + 1 line and the client session
    // ends with the codec error instead of buffering forever.
    let (client_io, mut peer_io) = tokio::io::duplex(6 * 1024 * 1024);
    let client = tokio::spawn(async move { ClientSession::new(client_io).await });
    let _ = read_line(&mut peer_io).await;
    // A valid handshake first, so the oversized line reaches the reader.
    write_line(
        &mut peer_io,
        "{\"t\":\"hello\",\"protocol\":1,\"role\":\"host\",\"pid\":1,\"hwnds\":[]}\n",
    )
    .await;
    write_line(
        &mut peer_io,
        &format!("{}\n", "a".repeat(MAX_LINE_BYTES + 1)),
    )
    .await;
    let client = client
        .await
        .expect("the client task joins")
        .expect("the handshake itself succeeded");
    let mut events = client.events().expect("the event stream is still untaken");
    let error = events
        .next()
        .await
        .expect("the terminal error is yielded")
        .expect_err("the oversized line kills the session");
    assert!(
        matches!(error, SessionError::Codec(CodecError::TooLong)),
        "got {error:?}"
    );
    assert!(
        events.next().await.is_none(),
        "the stream ends after the terminal error"
    );
    // A later invoke reports the same death instead of hanging.
    let error = client
        .invoke("get_overlay_control", json!({}))
        .await
        .expect_err("the session is dead");
    assert!(
        matches!(error, SessionError::Codec(CodecError::TooLong)),
        "got {error:?}"
    );
}

/// Case 7: a line that is not JSON ends the session with an error — no panic,
/// and both the event stream and later invokes report it.
#[tokio::test]
async fn broken_json_ends_the_session_with_an_error_not_a_panic() {
    let (client_io, mut peer_io) = tokio::io::duplex(64 * 1024);
    let client = tokio::spawn(async move { ClientSession::new(client_io).await });
    let _ = read_line(&mut peer_io).await;
    // A valid handshake first, so the broken line reaches the reader.
    write_line(
        &mut peer_io,
        "{\"t\":\"hello\",\"protocol\":1,\"role\":\"host\",\"pid\":1,\"hwnds\":[]}\n",
    )
    .await;
    write_line(&mut peer_io, "{\"t\":\"event\",\"name\":\"status\",oops}\n").await;
    let client = client
        .await
        .expect("the client task joins")
        .expect("the handshake itself succeeded");
    let mut events = client.events().expect("the event stream is still untaken");
    let error = events
        .next()
        .await
        .expect("the terminal error is yielded")
        .expect_err("broken JSON kills the session");
    assert!(
        matches!(error, SessionError::Codec(CodecError::Json(_))),
        "expected a codec error, got {error:?}"
    );
    assert!(
        events.next().await.is_none(),
        "the stream ends after the terminal error"
    );
    let error = client
        .invoke("get_overlay_control", json!({}))
        .await
        .expect_err("the session is dead");
    assert!(
        matches!(error, SessionError::Codec(CodecError::Json(_))),
        "later invokes report the same error, got {error:?}"
    );
}

/// A peer that answers the client's handshake, then answers the first
/// request it reads with an event, the response and another event, all in one
/// write: the order on the wire is event, response, event.
fn peer_answering_between_two_events(
    server_io: tokio::io::DuplexStream,
) -> tokio::task::JoinHandle<tokio::io::DuplexStream> {
    tokio::spawn(async move {
        let mut server_io = server_io;
        let hello = read_line(&mut server_io).await.expect("client hello");
        assert!(hello.contains(r#""t":"hello""#), "{hello}");
        write_line(&mut server_io, &host_hello()).await;
        let request = read_line(&mut server_io).await.expect("a request");
        let request: Value = serde_json::from_str(&request).expect("JSON");
        let id = request["id"].as_u64().expect("an id");
        let response = encode(&Message::Response {
            id,
            ok: Some(json!({ "answer": id })),
            err: None,
        });
        write_line(
            &mut server_io,
            &format!("{}{response}{}", key_event(true), key_event(false)),
        )
        .await;
        server_io
    })
}

fn key_down(event: &AppEvent) -> bool {
    serde_json::from_str::<Value>(event.payload.get()).expect("JSON")["down"]
        .as_bool()
        .expect("down")
}

/// An ordered request's response takes its place between the events: the
/// event stream yields event, response, event, as the host sent them.
#[tokio::test]
async fn an_ordered_response_arrives_between_the_events_it_was_sent_between() {
    use companion_ipc::protocol::Ordered;
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let peer = peer_answering_between_two_events(server_io);
    let session = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");
    let mut events = session.events().expect("the event stream");
    let id = session.reserve_ordered();
    session
        .send_ordered(id, "get_augment_selection_snapshot", json!({}))
        .await;

    let mut met = Vec::new();
    for _ in 0..3 {
        match events
            .next_ordered()
            .await
            .expect("an item")
            .expect("no error")
        {
            Ordered::Event(event) => met.push(format!("event down={}", key_down(&event))),
            Ordered::Response {
                id: answered,
                outcome,
            } => {
                assert_eq!(answered, id);
                assert_eq!(outcome.expect("an answer"), json!({ "answer": id }));
                met.push("response".to_owned());
            }
        }
    }
    assert_eq!(met, ["event down=true", "response", "event down=false"]);
    drop(peer);
}

/// Read as a plain event stream, the events still come in order and the
/// ordered response waits for `next_ordered` instead of getting lost.
#[tokio::test]
async fn a_plain_reader_keeps_an_ordered_response_for_later() {
    use companion_ipc::protocol::Ordered;
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let peer = peer_answering_between_two_events(server_io);
    let session = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");
    let mut events = session.events().expect("the event stream");
    let id = session.reserve_ordered();
    session
        .send_ordered(id, "get_relic_timers_snapshot", json!({}))
        .await;

    let first = events.next().await.expect("an event").expect("no error");
    let second = events.next().await.expect("an event").expect("no error");
    assert!(key_down(&first) && !key_down(&second));
    match events
        .next_ordered()
        .await
        .expect("an item")
        .expect("no error")
    {
        Ordered::Response { id: answered, .. } => assert_eq!(answered, id),
        Ordered::Event(_) => panic!("the response was kept, not an event"),
    }
    drop(peer);
}

/// A plain `invoke` keeps its waiter: its response never enters the stream.
#[tokio::test]
async fn a_plain_invoke_is_answered_to_its_waiter_not_into_the_stream() {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let peer = peer_answering_between_two_events(server_io);
    let session = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");
    let mut events = session.events().expect("the event stream");
    let answer = session
        .invoke("get_overlay_control", json!({}))
        .await
        .expect("the invoke is answered");
    assert_eq!(answer["answer"], json!(1));
    for down in [true, false] {
        let event = events.next().await.expect("an event").expect("no error");
        assert_eq!(key_down(&event), down);
    }
    let nothing = tokio::time::timeout(Duration::from_millis(100), events.next_ordered()).await;
    assert!(nothing.is_err(), "no response in the stream");
    drop(peer);
}

/// Answers the handshake, then holds the duplex open. Each request the client
/// writes is announced; the test decides when, and whether, to answer it.
fn peer_holding_ordered_requests(
    server_io: tokio::io::DuplexStream,
) -> (
    tokio::task::JoinHandle<()>,
    mpsc::UnboundedReceiver<(u64, String)>,
    mpsc::UnboundedSender<String>,
) {
    let (seen_tx, seen_rx) = mpsc::unbounded_channel();
    let (write_tx, mut write_rx) = mpsc::unbounded_channel::<String>();
    let peer = tokio::spawn(async move {
        let mut server_io = server_io;
        let hello = read_line(&mut server_io).await.expect("client hello");
        assert!(hello.contains(r#""t":"hello""#), "{hello}");
        write_line(&mut server_io, &host_hello()).await;
        loop {
            tokio::select! {
                request = read_line(&mut server_io) => {
                    let Some(request) = request else { return };
                    let parsed: Value = serde_json::from_str(&request).expect("JSON");
                    if parsed["t"] == "request" {
                        let id = parsed["id"].as_u64().expect("an id");
                        let cmd = parsed["cmd"].as_str().expect("a command").to_owned();
                        let _ = seen_tx.send((id, cmd));
                    }
                }
                line = write_rx.recv() => {
                    let Some(line) = line else { return };
                    write_line(&mut server_io, &line).await;
                }
            }
        }
    });
    (peer, seen_rx, write_tx)
}

fn ordered_response(id: u64, ok: Value) -> String {
    encode(&Message::Response {
        id,
        ok: Some(ok),
        err: None,
    })
}

fn key_event(down: bool) -> String {
    encode(&Message::Event {
        name: EventName::GlobalKey,
        payload: raw(&format!(r#"{{"key":"Tab","down":{down}}}"#)),
    })
}

/// An ordered request the host never answers expires while the connection
/// stays open. The id leaves the registration, a late response is ignored,
/// and the next ordered request is answered. Events sent around the late
/// response stay in the order the host wrote them.
#[tokio::test(start_paused = true)]
async fn an_unanswered_ordered_request_expires_and_a_late_response_is_ignored() {
    use companion_ipc::protocol::Ordered;
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let (peer, mut seen, write) = peer_holding_ordered_requests(server_io);
    let session = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");
    let mut events = session.events().expect("the event stream");

    let expired = session.reserve_ordered();
    let waiting = session.send_ordered(expired, "get_jungle_tracker_snapshot", json!({}));
    tokio::pin!(waiting);
    tokio::time::timeout(Duration::from_millis(50), &mut waiting)
        .await
        .expect("the write itself finishes");
    let (seen_id, seen_cmd) = seen.recv().await.expect("the peer saw the request");
    assert_eq!(
        (seen_id, seen_cmd.as_str()),
        (expired, "get_jungle_tracker_snapshot")
    );

    assert!(
        tokio::time::timeout(
            INVOKE_TIMEOUT - Duration::from_millis(100),
            events.next_ordered()
        )
        .await
        .is_err(),
        "the deadline has not passed"
    );
    tokio::time::advance(Duration::from_millis(200)).await;
    let item = tokio::time::timeout(Duration::from_secs(1), events.next_ordered())
        .await
        .expect("the deadline frees the call")
        .expect("the stream is still open")
        .expect("a timeout is a response, not a dead session");
    match item {
        Ordered::Response { id, outcome } => {
            assert_eq!(id, expired);
            assert!(
                matches!(outcome, Err(SessionError::Timeout)),
                "got {outcome:?}"
            );
        }
        Ordered::Event(_) => panic!("an event cannot stand in for the deadline"),
    }
    let still_open = tokio::time::timeout(Duration::from_millis(20), events.next_ordered()).await;
    assert!(
        still_open.is_err(),
        "a response deadline does not close the session, got {still_open:?}"
    );
    tokio::time::advance(Duration::from_millis(20)).await;

    write
        .send(format!(
            "{}{}{}",
            key_event(true),
            ordered_response(expired, json!({ "late": true })),
            key_event(false),
        ))
        .expect("the peer still accepts writes");
    let mut around_the_late_answer = Vec::new();
    for _ in 0..2 {
        match events
            .next_ordered()
            .await
            .expect("the stream stays open")
            .expect("no session error")
        {
            Ordered::Event(event) => {
                around_the_late_answer.push(format!("event down={}", key_down(&event)))
            }
            Ordered::Response { id, .. } => {
                panic!("the late response for {id} was still registered")
            }
        }
    }
    assert_eq!(
        around_the_late_answer,
        ["event down=true", "event down=false"]
    );

    let next = session.reserve_ordered();
    assert_ne!(
        next, expired,
        "the expired id is not reused while it could still arrive"
    );
    let again = session.send_ordered(next, "get_jungle_tracker_snapshot", json!({}));
    tokio::pin!(again);
    tokio::time::timeout(Duration::from_millis(50), &mut again)
        .await
        .expect("the follow-up write finishes");
    tokio::time::advance(Duration::from_millis(50)).await;
    let (again_id, _) = seen.recv().await.expect("the peer saw the follow-up");
    assert_eq!(again_id, next);
    write
        .send(ordered_response(next, json!({ "fresh": true })))
        .expect("the peer answers the follow-up");
    match events
        .next_ordered()
        .await
        .expect("the follow-up arrives")
        .expect("no session error")
    {
        Ordered::Response { id, outcome } => {
            assert_eq!(id, next);
            assert_eq!(outcome.expect("an answer"), json!({ "fresh": true }));
        }
        Ordered::Event(_) => panic!("the follow-up response was dropped"),
    }
    drop(write);
    drop(peer);
}

/// The host's `Hello`, as a peer that stands in for it writes it.
fn host_hello() -> String {
    encode(&Message::Hello {
        protocol: PROTOCOL,
        role: Role::Host,
        pid: 1,
        hwnds: Vec::new(),
    })
}

/// A request the host does not take within the write budget may leave half a
/// line on the wire, so the whole session ends: both streams report why and
/// end, instead of delivering events for a session that refuses every
/// command, and later calls fail at once with the same reason.
#[tokio::test(start_paused = true)]
async fn a_request_write_that_cannot_drain_ends_the_whole_session() {
    // The pipe holds less than the request, and the peer reads nothing after
    // the handshake.
    let (client_io, mut peer_io) = tokio::io::duplex(1024);
    let client = tokio::spawn(async move { ClientSession::new(client_io).await });
    let _ = read_line(&mut peer_io).await;
    write_line(&mut peer_io, &host_hello()).await;
    let client = client
        .await
        .expect("the client task joins")
        .expect("the handshake succeeds");
    let mut events = client.events().expect("the event stream");
    let mut windows = client.windows().expect("the window stream");
    write_line(&mut peer_io, &key_event(true)).await;
    let before = events.next().await.expect("an event").expect("no error");
    assert!(key_down(&before), "events flow before the stall");

    let error = client
        .invoke("storage_set", json!({ "value": "x".repeat(16 * 1024) }))
        .await
        .expect_err("the request cannot drain");
    assert!(matches!(error, SessionError::Timeout), "got {error:?}");

    let ended = tokio::time::timeout(Duration::from_secs(1), events.next())
        .await
        .expect("the event stream ends instead of waiting for more");
    assert!(
        matches!(ended, Some(Err(SessionError::Timeout))),
        "the stream reports why the session ended, got {ended:?}"
    );
    assert!(events.next().await.is_none(), "and then ends");
    let ended = tokio::time::timeout(Duration::from_secs(1), windows.next())
        .await
        .expect("the window stream ends with it");
    assert!(
        matches!(ended, Some(Err(SessionError::Timeout))),
        "got {ended:?}"
    );
    let later = client
        .invoke("get_overlay_control", json!({}))
        .await
        .expect_err("the session is over");
    assert!(matches!(later, SessionError::Timeout), "got {later:?}");
    drop(peer_io);
}

/// The storage writes and the commands that fetch from the network wait for
/// the host's answer past the default budget, because the host bounds them
/// itself: a write given up on is rolled back while the host still commits
/// it, and an icon given up on stays a text fallback while the host caches
/// it. Every other command keeps the default budget.
#[tokio::test(start_paused = true)]
async fn host_bounded_commands_wait_for_the_answer_past_the_default_budget() {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve(
                |cmd: String, _args: Value| async move {
                    // As slow as a locked database or a throttled CDN can be.
                    tokio::time::sleep(INVOKE_TIMEOUT * 12).await;
                    Ok(json!({ "answered": cmd }))
                },
                FixedEvents(VecDeque::new()),
            )
            .await
    });
    let client = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");

    for cmd in [
        "storage_set",
        "storage_remove",
        "get_image",
        "get_item_db",
        "get_static_meta",
        "get_data_dragon_version",
        "get_jungle_route",
    ] {
        let answer = client
            .invoke(cmd, json!({}))
            .await
            .unwrap_or_else(|error| panic!("{cmd} gave up on the host: {error:?}"));
        assert_eq!(answer, json!({ "answered": cmd }));
    }
    let error = client
        .invoke("get_overlay_control", json!({}))
        .await
        .expect_err("a command the host answers at once keeps the default budget");
    assert!(matches!(error, SessionError::Timeout), "got {error:?}");
}

/// A handler that panics still answers its request, so a call that waits for
/// the host without a deadline is not left open, and the session goes on.
#[tokio::test(start_paused = true)]
async fn a_handler_that_panics_still_answers_its_request() {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve(
                |cmd: String, _args: Value| async move {
                    if cmd == "storage_set" {
                        // `resume_unwind` skips the panic hook, which keeps
                        // the test output clean.
                        std::panic::resume_unwind(Box::new("the storage handler broke"));
                    }
                    Ok::<Value, String>(json!({ "answered": cmd }))
                },
                FixedEvents(VecDeque::new()),
            )
            .await
    });
    let client = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");

    let answered =
        tokio::time::timeout(INVOKE_TIMEOUT * 12, client.invoke("storage_set", json!({})))
            .await
            .expect("the request is answered instead of left open");
    assert!(
        matches!(&answered, Err(SessionError::Command(message)) if message.contains("the storage handler broke")),
        "got {answered:?}"
    );
    let next = client
        .invoke("get_overlay_control", json!({}))
        .await
        .expect("the session is still up");
    assert_eq!(next, json!({ "answered": "get_overlay_control" }));
}

/// A reply longer than the client's line limit would end the whole session
/// at the client's reader; the server answers that one request with an error
/// instead, and the session carries on.
#[tokio::test]
async fn a_reply_beyond_the_line_limit_fails_only_its_own_request() {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve(
                |cmd: String, _args: Value| async move {
                    if cmd == "get_image" {
                        Ok::<Value, String>(Value::String("A".repeat(MAX_LINE_BYTES)))
                    } else {
                        Ok(json!({ "answered": cmd }))
                    }
                },
                FixedEvents(VecDeque::new()),
            )
            .await
    });
    let client = ClientSession::new(client_io)
        .await
        .expect("the client handshake succeeds");

    let oversized = tokio::time::timeout(
        Duration::from_secs(30),
        client.invoke("get_image", json!({})),
    )
    .await
    .expect("the oversized request is answered");
    assert!(
        matches!(&oversized, Err(SessionError::Command(message)) if message.contains("exceeds")),
        "got {oversized:?}"
    );
    let next = client
        .invoke("get_overlay_control", json!({}))
        .await
        .expect("the session is still up");
    assert_eq!(next, json!({ "answered": "get_overlay_control" }));
}

/// A transport that hands the reader at most `piece` bytes per read, so a
/// line arrives in many reads however the peer wrote it.
struct Trickle<S> {
    inner: S,
    piece: usize,
}

impl<S: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Trickle<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        let mut piece = vec![0_u8; this.piece.min(buf.remaining())];
        let mut piece_buf = tokio::io::ReadBuf::new(&mut piece);
        let polled = Pin::new(&mut this.inner).poll_read(cx, &mut piece_buf);
        if let Poll::Ready(Ok(())) = polled {
            buf.put_slice(piece_buf.filled());
        }
        polled
    }
}

impl<S: tokio::io::AsyncWrite + Unpin> tokio::io::AsyncWrite for Trickle<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.get_mut().inner).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

/// A long line that arrives a few bytes per read decodes whole, and the line
/// the same reads carry behind it follows intact: the reader searches each
/// byte once and keeps what came after a newline for the next line, from the
/// handshake on.
#[tokio::test]
async fn a_line_read_a_few_bytes_at_a_time_arrives_whole_and_in_order() {
    let (client_io, mut peer_io) = tokio::io::duplex(64 * 1024);
    let client = tokio::spawn(async move {
        ClientSession::new(Trickle {
            inner: client_io,
            piece: 7,
        })
        .await
    });
    let _ = read_line(&mut peer_io).await;
    let long = "x".repeat(96 * 1024);
    let long_event = encode(&Message::Event {
        name: EventName::Status,
        payload: raw(&format!("\"{long}\"")),
    });
    // One write: the handshake, the long line and a short one share reads.
    write_line(
        &mut peer_io,
        &format!("{}{long_event}{}", host_hello(), key_event(true)),
    )
    .await;
    let client = client
        .await
        .expect("the client task joins")
        .expect("the handshake succeeds");
    let mut events = client.events().expect("the event stream");

    let first = events.next().await.expect("an event").expect("no error");
    assert_eq!(first.name, EventName::Status);
    assert_eq!(first.payload.get(), format!("\"{long}\""));
    let second = events.next().await.expect("an event").expect("no error");
    assert!(key_down(&second), "the line behind it is intact");
    drop(peer_io);
}

/// `decode` reads a line the same whether it opens with its tag, as `encode`
/// writes it, or spells the same message another way, and it refuses a
/// repeated or unknown tag in both forms.
#[test]
fn decode_reads_a_message_the_same_whatever_its_spelling() {
    let spellings = [
        "{\"t\":\"response\",\"id\":7,\"ok\":{\"a\":[1,2]},\"err\":null}",
        "{\"ok\":{\"a\":[1,2]},\"err\":null,\"id\":7,\"t\":\"response\"}",
        " { \"t\" : \"response\", \"id\": 7, \"ok\": {\"a\": [1, 2]}, \"err\": null }",
        "{\"t\":\"respons\\u0065\",\"id\":7,\"ok\":{\"a\":[1,2]},\"err\":null}",
    ];
    for line in spellings {
        match decode(line) {
            Ok(Message::Response { id, ok, err }) => {
                assert_eq!(
                    (id, ok, err),
                    (7, Some(json!({ "a": [1, 2] })), None),
                    "{line}"
                );
            }
            other => panic!("{line} must decode as the response, got {other:?}"),
        }
    }
    let refused = [
        "{\"t\":\"event\",\"name\":\"status\",\"payload\":1,\"t\":\"bye\"}",
        "{\"name\":\"status\",\"t\":\"event\",\"payload\":1,\"t\":\"event\"}",
        "{\"t\":\"shout\",\"id\":1}",
        "{\"id\":1,\"t\":\"shout\"}",
    ];
    for line in refused {
        assert!(
            matches!(decode(line), Err(CodecError::Json(_))),
            "{line} must be refused"
        );
    }
}

/// `args` that are well-formed JSON but do not parse as a `Value` (a number
/// out of range) take the host's "invalid arguments" path. Those answers used
/// to be sent from the serve loop itself into the bounded response queue that
/// only the same loop drains, so a burst of them could fill the queue and
/// stall the session for good. Every one of a long pipelined burst must be
/// answered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_burst_of_unparsable_args_is_answered_without_stalling_the_session() {
    const REQUESTS: u64 = 2000;
    assert!(
        serde_json::from_str::<Value>("1e999").is_err(),
        "the test relies on 1e999 failing the Value parse"
    );
    let (mut client_io, server_io) = tokio::io::duplex(4 * 1024 * 1024);
    tokio::spawn(async move {
        let session = ServerSession::new(server_io)
            .await
            .expect("the server handshake succeeds");
        session
            .serve(
                |_cmd: String, _args: Value| async { Ok::<_, String>(Value::Null) },
                FixedEvents::new([]),
            )
            .await
    });
    let mut burst = encode(&Message::Hello {
        protocol: PROTOCOL,
        role: Role::Overlay,
        pid: std::process::id(),
        hwnds: Vec::new(),
    });
    for id in 1..=REQUESTS {
        burst.push_str(&format!(
            "{{\"t\":\"request\",\"id\":{id},\"cmd\":\"echo\",\"args\":1e999}}\n"
        ));
    }
    // One write, read back only afterwards: the server sees the whole burst
    // pipelined and has to answer it on its own.
    client_io
        .write_all(burst.as_bytes())
        .await
        .expect("the burst fits the duplex buffer");
    let mut buffer = Vec::new();
    let answered = tokio::time::timeout(Duration::from_secs(20), async {
        let hello = read_line_from(&mut client_io, &mut buffer).await;
        assert!(
            matches!(decode(&hello), Ok(Message::Hello { .. })),
            "the first line is the server's Hello, got {hello}"
        );
        let mut ids = Vec::new();
        while (ids.len() as u64) < REQUESTS {
            let line = read_line_from(&mut client_io, &mut buffer).await;
            match decode(&line) {
                Ok(Message::Response {
                    id, ok: None, err, ..
                }) => {
                    let err = err.expect("an invalid request gets an error answer");
                    assert!(err.starts_with("invalid arguments"), "got {err}");
                    ids.push(id);
                }
                other => panic!("expected an error response, got {other:?}"),
            }
        }
        ids
    })
    .await
    .expect("every request is answered; the serve loop must not stall");
    let mut ids = answered;
    ids.sort_unstable();
    assert_eq!(ids, (1..=REQUESTS).collect::<Vec<_>>());
}
