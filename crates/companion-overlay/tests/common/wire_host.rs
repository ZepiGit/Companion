//! A host on the wire for the start of the overlay process: it answers each
//! request it reads from a script, after the events the script puts before
//! that answer, all in one write, so the order on the wire is the order of
//! the script. It records the commands in the order they arrive.

// Every test file that includes this module uses a part of it.
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use companion_ipc::events::{AppEvent, EventName};
use companion_ipc::protocol::codec::encode;
use companion_ipc::protocol::message::{Message, Role, PROTOCOL};
use companion_ipc::protocol::session::{ClientSession, EventStream, Ordered};
use companion_overlay::hydration::{Call, OpenCalls};
use serde_json::Value;
use tokio::io::{
    AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf,
};

/// What the host does when a command arrives: the events it publishes first,
/// then its answer.
#[derive(Clone, Debug)]
pub struct Reply {
    before: Vec<(EventName, Value)>,
    answer: Result<Value, String>,
    /// Events published right behind the answer, in the same write.
    behind: Vec<(EventName, Value)>,
    /// The host hangs up after this write.
    hang_up: bool,
}

impl Reply {
    pub fn ok(answer: Value) -> Self {
        Self {
            before: Vec::new(),
            answer: Ok(answer),
            behind: Vec::new(),
            hang_up: false,
        }
    }

    pub fn failed(message: &str) -> Self {
        Self {
            before: Vec::new(),
            answer: Err(message.to_owned()),
            behind: Vec::new(),
            hang_up: false,
        }
    }

    /// The same reply, after `event` was published.
    pub fn after(mut self, name: EventName, payload: Value) -> Self {
        self.before.push((name, payload));
        self
    }

    /// The same reply, and the host hangs up behind it.
    pub fn and_hang_up(mut self) -> Self {
        self.hang_up = true;
        self
    }

    /// The same reply, with `event` published right behind it.
    pub fn then(mut self, name: EventName, payload: Value) -> Self {
        self.behind.push((name, payload));
        self
    }
}

/// The commands the host received, in order.
pub type Received = Arc<Mutex<Vec<String>>>;

/// What the pipe loop met, in order: `"event"` or `"answer"`.
pub type Met = Vec<&'static str>;

/// Plays the event queue the way the pipe loop does: events through `event`,
/// the answers of the open calls through `answer`, one after the other in the
/// order the host sent them, until every open call is answered and nothing
/// else arrives for 100 ms.
pub async fn play_queue(
    events: &mut EventStream,
    open: &OpenCalls,
    mut event: impl FnMut(AppEvent),
    mut answer: impl FnMut(Call, Result<Value, String>),
) -> Met {
    let mut met = Met::new();
    loop {
        let wait = if open.is_empty() {
            std::time::Duration::from_millis(100)
        } else {
            std::time::Duration::from_secs(5)
        };
        match tokio::time::timeout(wait, events.next_ordered()).await {
            Ok(Some(Ok(Ordered::Event(item)))) => {
                met.push("event");
                event(item);
            }
            Ok(Some(Ok(Ordered::Response { id, outcome }))) => {
                if let Some((call, outcome)) = open.answered(id, outcome) {
                    met.push("answer");
                    answer(call, outcome);
                }
            }
            Ok(_) => break,
            Err(_) if open.is_empty() => break,
            Err(_) => panic!("an open call was never answered"),
        }
    }
    met
}

/// The lines the raw host reads from the client.
pub type PeerLines = Lines<BufReader<ReadHalf<DuplexStream>>>;

/// A client session with a raw host on the other end that has answered the
/// handshake and does nothing else: the lines it reads and the half it
/// writes with are the caller's.
pub async fn handshake() -> (
    ClientSession<DuplexStream>,
    PeerLines,
    WriteHalf<DuplexStream>,
) {
    let (client_io, peer_io) = tokio::io::duplex(1 << 20);
    let (peer_read, mut peer_write) = tokio::io::split(peer_io);
    let mut lines = BufReader::new(peer_read).lines();
    let client = tokio::spawn(ClientSession::new(client_io));
    let hello = lines.next_line().await.expect("io").expect("client hello");
    assert!(hello.contains("\"t\":\"hello\""), "{hello}");
    peer_write
        .write_all(
            encode(&Message::Hello {
                protocol: PROTOCOL,
                role: Role::Host,
                pid: 1,
                hwnds: Vec::new(),
            })
            .as_bytes(),
        )
        .await
        .expect("io");
    let client = client.await.expect("joins").expect("client handshake");
    (client, lines, peer_write)
}

/// The requests the host received, in order: each command with its
/// arguments as they came over the wire.
pub type Requests = Arc<Mutex<Vec<(String, Value)>>>;

/// Opens a session with a host that answers by `script` (a command without an
/// entry gets `null`), and the log of the commands it read.
pub async fn host(script: HashMap<&'static str, Reply>) -> (ClientSession<DuplexStream>, Received) {
    let (client, received, _requests) = host_with_requests(script).await;
    (client, received)
}

/// [`host`], with the log of the requests and their arguments as well.
pub async fn host_with_requests(
    script: HashMap<&'static str, Reply>,
) -> (ClientSession<DuplexStream>, Received, Requests) {
    let (client, mut lines, mut peer_write) = handshake().await;
    let received: Received = Arc::default();
    let log = Arc::clone(&received);
    let requests: Requests = Arc::default();
    let request_log = Arc::clone(&requests);
    tokio::spawn(async move {
        while let Ok(Some(line)) = lines.next_line().await {
            let request: Value = serde_json::from_str(&line).expect("JSON");
            let Some(id) = request["id"].as_u64() else {
                continue;
            };
            let command = request["cmd"].as_str().unwrap_or_default().to_owned();
            log.lock().expect("log").push(command.clone());
            request_log
                .lock()
                .expect("requests")
                .push((command.clone(), request["args"].clone()));
            let reply = script
                .get(command.as_str())
                .cloned()
                .unwrap_or_else(|| Reply::ok(Value::Null));
            let mut out = String::new();
            for (name, payload) in reply.before {
                out.push_str(&encode(&Message::Event {
                    name,
                    payload: serde_json::value::to_raw_value(&payload).expect("raw"),
                }));
            }
            let (ok, err) = match reply.answer {
                Ok(value) => (Some(value), None),
                Err(message) => (None, Some(message)),
            };
            out.push_str(&encode(&Message::Response { id, ok, err }));
            for (name, payload) in reply.behind {
                out.push_str(&encode(&Message::Event {
                    name,
                    payload: serde_json::value::to_raw_value(&payload).expect("raw"),
                }));
            }
            if peer_write.write_all(out.as_bytes()).await.is_err() || reply.hang_up {
                break;
            }
        }
    });
    (client, received, requests)
}
