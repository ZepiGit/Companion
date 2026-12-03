//! Client and server sessions of the overlay protocol over any byte
//! transport. Both sides open with `Hello` and refuse a foreign protocol
//! version with `Bye` and an error. The client matches responses to requests
//! by id and exposes the host's events as a stream; the server runs a command
//! handler and an event source. Everything here is transport-agnostic — the
//! named pipe that connects the two processes arrives with ticket 23.

use crate::commands::CommandName;
use crate::events::AppEvent;
use crate::protocol::codec::{decode, encode, CodecError, MAX_LINE_BYTES};
use crate::protocol::message::{Message, Role, WindowRect, WindowTarget, PROTOCOL};
use futures_core::Stream;
use serde_json::value::RawValue;
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::{mpsc, oneshot, watch, Mutex as AsyncMutex};

/// How long a request write may take, and how long an invoke waits for its
/// matching `Response` unless its command waits for the host
/// (`reply_budget`).
pub const INVOKE_TIMEOUT: Duration = Duration::from_secs(5);

/// How long [`ClientSession::invoke`] waits for the answer to `cmd`; `None`
/// waits as long as the session lives. That is the budget of the commands
/// whose host handler runs on bounds of its own that outlast
/// [`INVOKE_TIMEOUT`], where giving up first only turns an answer the host
/// still delivers into a failure:
///
/// - The storage writes. SQLite alone may wait 5 s for its lock. A write
///   given up on is rolled back by the caller while the host still commits
///   it, and the host's echo of that write carries the caller's own source
///   id, so it is ignored: the caller would keep showing the old value while
///   the database holds the new one.
/// - The commands that fetch from the network. An image or a catalog
///   document takes up to three attempts of 10 s with `Retry-After` waits of
///   up to 10 s between them (`companion-backend/src/fetch.rs`), a catalog
///   chains several documents, and the jungle route waits up to 12 s for its
///   one request behind the one in flight. A cold or throttled CDN answers
///   long after the default budget, and an icon given up on stays a text
///   fallback although the host has cached it by then.
///
/// No such call waits forever: the server answers every request, a handler
/// that panics included (`dispatch`), and a dead session wakes every waiter.
fn reply_budget(cmd: &str) -> Option<Duration> {
    match cmd.parse::<CommandName>() {
        Ok(
            CommandName::StorageSet
            | CommandName::StorageRemove
            | CommandName::GetImage
            | CommandName::GetItemDb
            | CommandName::GetStaticMeta
            | CommandName::GetDataDragonVersion
            | CommandName::GetJungleRoute,
        ) => None,
        _ => Some(INVOKE_TIMEOUT),
    }
}

/// How many events may sit unread before the reader stops draining the
/// transport and lets its backpressure do the throttling.
const EVENT_BUFFER: usize = 64;

/// How many finished handler tasks may queue their responses. Handlers are
/// short-lived, so a small bound keeps memory flat without blocking spawns.
const RESPONSE_BUFFER: usize = 16;

/// How many bytes the reader pulls from the transport per step.
const READ_CHUNK: usize = 8 * 1024;

/// Responses the client still waits for, keyed by request id.
type PendingMap = HashMap<u64, oneshot::Sender<Result<Value, SessionError>>>;

/// Requests whose response goes into the event stream instead of a waiter.
type OrderedSet = std::collections::HashSet<u64>;

/// What the reader queues for the event stream: an event, or the response to
/// a request sent with [`ClientSession::send_ordered`], each in the order
/// the host sent it.
#[derive(Debug)]
pub enum Queued {
    Event(AppEvent),
    Response {
        id: u64,
        outcome: Result<Value, SessionError>,
    },
}

/// Why a session ended or a call on it failed. Deliberately no `PartialEq`:
/// the transport variant carries a real `std::io::Error`, which cannot be
/// compared; callers match on the variants instead.
#[derive(Clone, Debug)]
pub enum SessionError {
    /// The peer answered `Hello` with a different protocol version; we sent
    /// `Bye` and ended the session.
    Version { ours: u32, theirs: u32 },
    /// The peer closed the stream before completing the handshake.
    ClosedDuringHandshake,
    /// A received line violated the codec contract (too long, not JSON).
    Codec(CodecError),
    /// The transport itself failed.
    Io(Arc<std::io::Error>),
    /// The peer ended the session (`Bye` or stream end) while we waited.
    Closed,
    /// No matching `Response` arrived within [`INVOKE_TIMEOUT`].
    Timeout,
    /// The peer sent a message that has no meaning for our role.
    Unexpected(String),
    /// The server-side handler rejected the command with this error string.
    Command(String),
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Version { ours, theirs } => {
                write!(f, "protocol version mismatch: ours {ours}, theirs {theirs}")
            }
            Self::ClosedDuringHandshake => write!(f, "peer closed the stream during the handshake"),
            Self::Codec(error) => write!(f, "{error}"),
            Self::Io(error) => write!(f, "transport failed: {error}"),
            Self::Closed => write!(f, "the peer ended the session"),
            Self::Timeout => {
                write!(f, "no response within {} ms", INVOKE_TIMEOUT.as_millis())
            }
            Self::Unexpected(received) => write!(f, "unexpected message: {received}"),
            Self::Command(message) => write!(f, "command failed: {message}"),
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Codec(error) => Some(error),
            Self::Io(error) => Some(error.as_ref()),
            _ => None,
        }
    }
}

/// One `Window` message decoded into plain fields, the shape
/// [`ClientSession::windows`] yields. The host sends a window's full state
/// (position, visibility, interactivity), so every message is a snapshot, not
/// a delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowMessage {
    pub target: WindowTarget,
    pub visible: bool,
    pub rect: WindowRect,
    pub interactive: bool,
}

/// The overlay-process side of a session. Cheap to clone; `invoke` and
/// `events` share one background reader through the `Arc`.
pub struct ClientSession<S> {
    shared: Arc<ClientShared<S>>,
}

struct ClientShared<S> {
    writer: AsyncMutex<WriteHalf<S>>,
    pending: Arc<Mutex<PendingMap>>,
    next_id: AtomicU64,
    closed_tx: watch::Sender<Option<SessionError>>,
    closed_rx: watch::Receiver<Option<SessionError>>,
    ordered: Arc<Mutex<OrderedSet>>,
    /// Tells the reader an ordered id has reached its response deadline.
    /// The reader, not this sender, owns the event queue, so a dropped
    /// stream still ends when the reader ends.
    deadlines: mpsc::UnboundedSender<u64>,
    events: Mutex<Option<mpsc::Receiver<Queued>>>,
    windows: Mutex<Option<mpsc::Receiver<WindowMessage>>>,
    /// Dropped with the last `ClientSession`. The reader selects on it so the
    /// connection ends when nobody owns it any more: otherwise the reader's
    /// read half keeps the pipe open forever and the host's serve loop waits
    /// for bytes nobody will send.
    _owner: oneshot::Sender<()>,
}

impl<S> Clone for ClientSession<S> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<S> std::fmt::Debug for ClientSession<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientSession").finish_non_exhaustive()
    }
}

impl<S> ClientSession<S>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    /// Performs the `Hello` handshake as the overlay process and starts the
    /// background reader that demultiplexes responses and events. Fails with
    /// [`SessionError::Version`] when the host speaks another protocol
    /// version; the `Bye` has been sent by then.
    pub async fn new(stream: S) -> Result<Self, SessionError> {
        let mut stream = stream;
        let leftover = handshake(&mut stream, Role::Overlay).await?;
        let (reader, writer) = tokio::io::split(stream);
        let (event_tx, event_rx) = mpsc::channel(EVENT_BUFFER);
        let (window_tx, window_rx) = mpsc::channel(EVENT_BUFFER);
        let (closed_tx, closed_rx) = watch::channel::<Option<SessionError>>(None);
        let pending: Arc<Mutex<PendingMap>> = Arc::new(Mutex::new(HashMap::new()));
        let ordered: Arc<Mutex<OrderedSet>> = Arc::default();
        let (deadlines, deadline_rx) = mpsc::unbounded_channel();
        let (owner, owner_gone) = oneshot::channel::<()>();
        tokio::spawn(reader_task(
            reader,
            leftover,
            Arc::clone(&pending),
            Arc::clone(&ordered),
            closed_tx.clone(),
            ReaderOut {
                event_tx,
                window_tx,
                deadlines: deadline_rx,
                owner_gone,
                // Cloned here, not subscribed inside the task: an end that
                // comes before the task first runs must still wake it.
                closed: closed_rx.clone(),
            },
        ));
        Ok(Self {
            shared: Arc::new(ClientShared {
                writer: AsyncMutex::new(writer),
                pending,
                next_id: AtomicU64::new(1),
                closed_tx,
                closed_rx,
                ordered,
                deadlines,
                events: Mutex::new(Some(event_rx)),
                windows: Mutex::new(Some(window_rx)),
                _owner: owner,
            }),
        })
    }

    /// Runs one command on the host and resolves to its JSON result, or to
    /// the error the host's handler reported ([`SessionError::Command`]).
    /// The write gives up after [`INVOKE_TIMEOUT`] and ends the session; the
    /// wait for the answer gives up after the command's reply budget
    /// (`reply_budget`: [`INVOKE_TIMEOUT`], or as long as the session lives
    /// for a command the host bounds itself) and leaves the session up. A
    /// dead session reports why instead of waiting.
    ///
    /// A call without a deadline must not be awaited by the task that drains
    /// the event stream: the reader stops reading once that queue is full,
    /// and the answer would wait behind events nobody takes.
    pub async fn invoke(&self, cmd: impl Into<String>, args: Value) -> Result<Value, SessionError> {
        // Fast path: the session is already dead; report why.
        if let Some(error) = self.shared.closed_rx.borrow().clone() {
            return Err(error);
        }
        let cmd = cmd.into();
        let budget = reply_budget(&cmd);
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, sender);
        // The reader may have died between the two checks; re-check with the
        // entry registered so a dead session never waits for a response.
        if let Some(error) = self.shared.closed_rx.borrow().clone() {
            self.shared
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&id);
            return Err(error);
        }

        self.write_request(id, cmd, args).await?;
        let answered = match budget {
            Some(budget) => match tokio::time::timeout(budget, receiver).await {
                Ok(answered) => answered,
                Err(_) => {
                    // A late answer finds no waiter and is dropped; the
                    // session itself stays up.
                    self.shared
                        .pending
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .remove(&id);
                    return Err(SessionError::Timeout);
                }
            },
            None => receiver.await,
        };
        match answered {
            Ok(outcome) => outcome,
            // The sender is gone: the session ended; report why.
            Err(_) => Err(self
                .shared
                .closed_rx
                .borrow()
                .clone()
                .unwrap_or(SessionError::Closed)),
        }
    }

    /// Writes request `id`. A write that does not drain within
    /// [`INVOKE_TIMEOUT`] means the peer has stopped reading, and a write
    /// that failed or was cut off may have left half a line on the wire:
    /// either way nothing sent after it could be framed, so the whole session
    /// ends with the reason (see [`finish`]) and the reason is returned.
    async fn write_request(&self, id: u64, cmd: String, args: Value) -> Result<(), SessionError> {
        let args = RawValue::from_string(args.to_string()).expect("a Value is always valid JSON");
        let request = encode(&Message::Request { id, cmd, args });
        let write = async {
            self.shared
                .writer
                .lock()
                .await
                .write_all(request.as_bytes())
                .await
        };
        let failure = match tokio::time::timeout(INVOKE_TIMEOUT, write).await {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(error)) => SessionError::Io(Arc::new(error)),
            Err(_) => SessionError::Timeout,
        };
        finish(
            &self.shared.pending,
            &self.shared.closed_tx,
            Some(failure.clone()),
        );
        Err(failure)
    }

    /// Reserves the id of a request whose response the event stream yields
    /// at the place the host sent it ([`EventStream::next_ordered`]), between
    /// the events before and after it. Synchronous, so a caller can note what
    /// the id stands for before the request can be answered; the request
    /// itself goes out with [`send_ordered`](Self::send_ordered).
    pub fn reserve_ordered(&self) -> u64 {
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        self.shared
            .ordered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id);
        id
    }

    /// Sends the request reserved as `id`. Its response arrives in the event
    /// stream, in order. The reader decides between that response and
    /// [`SessionError::Timeout`]: both branches remove `id` under the same
    /// lock, so the id has exactly one outcome. Under backpressure a buffered
    /// answer can still win, because the reader cannot see when it arrived
    /// while the event queue is full. A request that cannot be written leaves
    /// the framing broken, so the session ends with the reason, and the stream
    /// ends with it.
    pub async fn send_ordered(&self, id: u64, cmd: impl Into<String>, args: Value) {
        if self.shared.closed_rx.borrow().is_some() {
            return;
        }
        // A failed write has already ended the session, and the stream
        // reports why; there is no deadline left to arm.
        if self.write_request(id, cmd.into(), args).await.is_err() {
            return;
        }
        // Anchor after the write succeeds, so a slow write cannot spend the
        // response budget. The absolute instant is captured here, not inside
        // the spawned task, so the timer cannot start late relative to this
        // return. The task holds only the unbounded deadline sender, never
        // the event sender, so it cannot keep the stream open.
        let deadlines = self.shared.deadlines.clone();
        let deadline = tokio::time::Instant::now() + INVOKE_TIMEOUT;
        tokio::spawn(async move {
            tokio::time::sleep_until(deadline).await;
            // The reader decides the winner. Sending the id only asks; a
            // response that already claimed it is left alone.
            let _ = deadlines.send(id);
        });
    }

    /// Takes the event stream. A session yields it exactly once; later calls
    /// return `None`.
    pub fn events(&self) -> Option<EventStream> {
        let receiver = self
            .shared
            .events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        Some(EventStream {
            receiver,
            closed: self.shared.closed_rx.clone(),
            terminal_reported: false,
            responses: std::collections::VecDeque::new(),
        })
    }

    /// Takes the window stream: every `Window` message the host mirrors, in
    /// order. A session yields it exactly once; later calls return `None`.
    ///
    /// Like the event stream, the window stream has exactly one consumer —
    /// the reader ends the session when nobody takes it and a message
    /// arrives, exactly like an event nobody takes.
    pub fn windows(&self) -> Option<WindowStream> {
        let receiver = self
            .shared
            .windows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        Some(WindowStream {
            receiver,
            closed: self.shared.closed_rx.clone(),
            terminal_reported: false,
        })
    }
}

/// The reader's outbound ends: the event and window streams, the
/// ordered-response deadlines, and the signals that the session's last handle
/// is gone or that another handle ended the session. Grouped so the task
/// stays within Clippy's argument limit without changing which ends move into
/// the task.
struct ReaderOut {
    event_tx: mpsc::Sender<Queued>,
    window_tx: mpsc::Sender<WindowMessage>,
    deadlines: mpsc::UnboundedReceiver<u64>,
    owner_gone: oneshot::Receiver<()>,
    closed: watch::Receiver<Option<SessionError>>,
}

/// Reads lines until the transport ends, demultiplexing responses into the
/// pending map and events into the stream. Ends the session when the peer
/// says `Bye`, when a line violates the codec, or when nobody listens
/// anymore; every waiter learns the reason. Ends as well when a request write
/// ended the session, so nothing keeps arriving on a session that refuses
/// every request.
async fn reader_task<S>(
    mut reader: ReadHalf<S>,
    mut buffer: LineBuffer,
    pending: Arc<Mutex<PendingMap>>,
    ordered: Arc<Mutex<OrderedSet>>,
    closed_tx: watch::Sender<Option<SessionError>>,
    ReaderOut {
        event_tx,
        window_tx,
        mut deadlines,
        mut owner_gone,
        mut closed,
    }: ReaderOut,
) where
    S: AsyncRead + Unpin,
{
    // A dropped sender makes `recv` ready with `None` forever. Disable the
    // arm then, so a closed deadline channel cannot spin the select.
    // `next_line` is cancellation-safe: a cancelled read keeps partial bytes
    // in `buffer`. Fair select, not `biased`: a duplex that stays readable
    // would otherwise starve the timeout arm.
    let mut deadlines_open = true;
    loop {
        let line = tokio::select! {
            line = next_line(&mut reader, &mut buffer) => line,
            _ = closed.changed() => {
                // A request write failed or timed out and ended the session
                // (`ClientSession::write_request`); half a line of it may sit
                // on the wire, so the host would wait for its newline forever.
                // Ending the reader ends both streams with that reason: their
                // consumer sees the end instead of a session that keeps
                // delivering events but refuses every command, and the
                // overlay process that stops on it closes the pipe, which
                // ends the host's serve loop and lets it start a fresh child.
                return;
            }
            _ = &mut owner_gone => {
                // The last session handle is gone, so nobody can read an
                // event or answer a request. Ending here drops the read half
                // and with it the connection: the host's serve loop then sees
                // its end instead of waiting for bytes nobody will send.
                finish(&pending, &closed_tx, None);
                return;
            }
            id = deadlines.recv(), if deadlines_open => {
                let Some(id) = id else {
                    deadlines_open = false;
                    continue;
                };
                // A response already removed the id, so it wins even if this
                // arm runs first. A closed event queue is the same end as a
                // dropped event: nobody is listening.
                if expire_ordered(&ordered, &event_tx, id).await.is_err() {
                    finish(&pending, &closed_tx, None);
                    return;
                }
                continue;
            }
        };
        let line = match line {
            Ok(Some(line)) => line,
            Ok(None) => {
                finish(&pending, &closed_tx, None);
                return;
            }
            Err(error) => {
                finish(&pending, &closed_tx, Some(error));
                return;
            }
        };
        let text = match line_text(&line) {
            Ok(text) => text,
            Err(error) => {
                finish(&pending, &closed_tx, Some(error));
                return;
            }
        };
        match decode(text) {
            Ok(Message::Response { id, ok, err }) => {
                let outcome = match err {
                    Some(message) => Err(SessionError::Command(message)),
                    None => Ok(ok.unwrap_or_default()),
                };
                let in_order = ordered
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&id);
                if in_order {
                    // The answer takes its place between the events.
                    if event_tx
                        .send(Queued::Response { id, outcome })
                        .await
                        .is_err()
                    {
                        finish(&pending, &closed_tx, None);
                        return;
                    }
                } else if let Some(sender) = pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&id)
                {
                    let _ = sender.send(outcome);
                }
                // A response with no waiter is a late answer after a timeout.
            }
            Ok(Message::Event { name, payload }) => {
                if event_tx
                    .send(Queued::Event(AppEvent { name, payload }))
                    .await
                    .is_err()
                {
                    // The consumer dropped its stream; nobody is listening.
                    finish(&pending, &closed_tx, None);
                    return;
                }
            }
            Ok(Message::Window {
                target,
                visible,
                rect,
                interactive,
            }) => {
                let message = WindowMessage {
                    target,
                    visible,
                    rect,
                    interactive,
                };
                if window_tx.send(message).await.is_err() {
                    // Same rule as a dropped event stream: nobody consumes
                    // windows anymore, so the session has nobody to serve.
                    finish(&pending, &closed_tx, None);
                    return;
                }
            }
            Ok(Message::Bye { .. }) => {
                finish(&pending, &closed_tx, None);
                return;
            }
            Ok(other) => {
                finish(
                    &pending,
                    &closed_tx,
                    Some(SessionError::Unexpected(format!(
                        "the client session received {other:?}"
                    ))),
                );
                return;
            }
            Err(error) => {
                finish(&pending, &closed_tx, Some(SessionError::Codec(error)));
                return;
            }
        }
    }
}

/// Claims an ordered id whose response deadline fired. Only the winner of
/// the remove publishes the timeout, so a response that already took the id
/// is left alone and a late answer stays ignored. A dropped event stream
/// ends the session the same way a dropped event does; the connection itself
/// is not closed just because one call expired.
async fn expire_ordered(
    ordered: &Mutex<OrderedSet>,
    event_tx: &mpsc::Sender<Queued>,
    id: u64,
) -> Result<(), ()> {
    let won = ordered
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&id);
    if !won {
        return Ok(());
    }
    event_tx
        .send(Queued::Response {
            id,
            outcome: Err(SessionError::Timeout),
        })
        .await
        .map_err(|_| ())
}

/// Marks the session dead and wakes every waiter with the reason. `None`
/// means a clean end: the peer said `Bye` or the stream ran out. The reader
/// and the request writers can both end a session, so the first reason
/// stands; a later one is only a consequence of the end.
fn finish(
    pending: &Mutex<PendingMap>,
    closed_tx: &watch::Sender<Option<SessionError>>,
    error: Option<SessionError>,
) {
    let error = error.unwrap_or(SessionError::Closed);
    closed_tx.send_if_modified(|closed| {
        if closed.is_some() {
            return false;
        }
        *closed = Some(error.clone());
        true
    });
    let reason = closed_tx.borrow().clone().unwrap_or(error);
    for (_, sender) in pending
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .drain()
    {
        let _ = sender.send(Err(reason.clone()));
    }
}

/// The event half of a client session: every `Event` the host sends, in
/// order. If the session dies with a codec or transport error, the stream
/// yields that error once before ending; a clean end (`Bye`, EOF) just ends.
///
/// The responses to requests sent with [`ClientSession::send_ordered`]
/// travel in the same queue: [`next_ordered`](Self::next_ordered) yields them
/// between the events in the order the host sent both. Consumed as a plain
/// `Stream`, the stream yields events only and keeps such responses for a
/// later `next_ordered`.
pub struct EventStream {
    receiver: mpsc::Receiver<Queued>,
    closed: watch::Receiver<Option<SessionError>>,
    terminal_reported: bool,
    /// Ordered responses passed over by `poll_next`, oldest first.
    responses: std::collections::VecDeque<(u64, Result<Value, SessionError>)>,
}

/// One item of [`EventStream::next_ordered`].
#[derive(Debug)]
pub enum Ordered {
    Event(AppEvent),
    /// The response to a request sent with
    /// [`ClientSession::send_ordered`]; a failed command is an `Err`.
    Response {
        id: u64,
        outcome: Result<Value, SessionError>,
    },
}

impl EventStream {
    /// An event stream over an existing channel. The overlay backend uses this
    /// when `events()` was already taken: a second subscriber gets a receiver
    /// whose sender is already dropped, so the stream ends at once instead of
    /// the session panicking.
    pub fn from_receiver(receiver: mpsc::Receiver<Queued>) -> Self {
        let (_tx, closed) = watch::channel(None);
        Self {
            receiver,
            closed,
            terminal_reported: false,
            responses: std::collections::VecDeque::new(),
        }
    }

    /// Awaits the next event or ordered response, in the order the host sent
    /// them. The end of the session reads as in [`next`](Self::next).
    pub async fn next_ordered(&mut self) -> Option<Result<Ordered, SessionError>> {
        std::future::poll_fn(|cx| self.poll_ordered(cx)).await
    }

    /// Polls for the next event or ordered response. The end of the session
    /// reads as with `next`: its error once, then the end.
    pub fn poll_ordered(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Ordered, SessionError>>> {
        if let Some((id, outcome)) = self.responses.pop_front() {
            return Poll::Ready(Some(Ok(Ordered::Response { id, outcome })));
        }
        match self.receiver.poll_recv(cx) {
            Poll::Ready(Some(Queued::Event(event))) => Poll::Ready(Some(Ok(Ordered::Event(event)))),
            Poll::Ready(Some(Queued::Response { id, outcome })) => {
                Poll::Ready(Some(Ok(Ordered::Response { id, outcome })))
            }
            Poll::Ready(None) => self.terminal(),
            Poll::Pending => Poll::Pending,
        }
    }

    /// The end of the stream: the session's error once, then the end.
    fn terminal<T>(&mut self) -> Poll<Option<Result<T, SessionError>>> {
        if self.terminal_reported {
            return Poll::Ready(None);
        }
        self.terminal_reported = true;
        match self.closed.borrow().clone() {
            Some(error) if !matches!(error, SessionError::Closed) => Poll::Ready(Some(Err(error))),
            _ => Poll::Ready(None),
        }
    }

    /// Awaits the next event. The crate ships futures-core, the trait only,
    /// so this inherent method saves consumers from adding a stream-util
    /// crate just for a `next`.
    pub async fn next(&mut self) -> Option<Result<AppEvent, SessionError>> {
        std::future::poll_fn(|cx| Pin::new(&mut *self).poll_next(cx)).await
    }
}

impl Stream for EventStream {
    type Item = Result<AppEvent, SessionError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        loop {
            match this.receiver.poll_recv(cx) {
                Poll::Ready(Some(Queued::Event(event))) => return Poll::Ready(Some(Ok(event))),
                Poll::Ready(Some(Queued::Response { id, outcome })) => {
                    this.responses.push_back((id, outcome));
                }
                Poll::Ready(None) => return this.terminal(),
                Poll::Pending => return Poll::Pending,
            }
        }
    }
}

/// The window half of a client session: every `Window` message the host
/// mirrors, in order, with the same error shape as [`EventStream`].
pub struct WindowStream {
    receiver: mpsc::Receiver<WindowMessage>,
    closed: watch::Receiver<Option<SessionError>>,
    terminal_reported: bool,
}

impl WindowStream {
    /// A window stream over an existing channel, for callers that need a
    /// stream whose source is already gone; it ends at once.
    pub fn from_receiver(receiver: mpsc::Receiver<WindowMessage>) -> Self {
        let (_tx, closed) = watch::channel(None);
        Self {
            receiver,
            closed,
            terminal_reported: false,
        }
    }

    /// Awaits the next window message, mirroring [`EventStream::next`].
    pub async fn next(&mut self) -> Option<Result<WindowMessage, SessionError>> {
        std::future::poll_fn(|cx| Pin::new(&mut *self).poll_next(cx)).await
    }
}

impl Stream for WindowStream {
    type Item = Result<WindowMessage, SessionError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        match this.receiver.poll_recv(cx) {
            Poll::Ready(Some(message)) => Poll::Ready(Some(Ok(message))),
            Poll::Ready(None) => {
                if this.terminal_reported {
                    return Poll::Ready(None);
                }
                this.terminal_reported = true;
                match this.closed.borrow().clone() {
                    Some(error) if !matches!(error, SessionError::Closed) => {
                        Poll::Ready(Some(Err(error)))
                    }
                    _ => Poll::Ready(None),
                }
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

/// The host-process side of a session.
pub struct ServerSession<S> {
    stream: S,
    buffer: LineBuffer,
}

impl<S> std::fmt::Debug for ServerSession<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerSession").finish_non_exhaustive()
    }
}

impl<S> ServerSession<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    /// Performs the `Hello` handshake as the host process. Fails with
    /// [`SessionError::Version`] when the overlay speaks another protocol
    /// version; the `Bye` has been sent by then.
    pub async fn new(stream: S) -> Result<Self, SessionError> {
        let mut stream = stream;
        let buffer = handshake(&mut stream, Role::Host).await?;
        Ok(Self { stream, buffer })
    }

    /// Like [`serve`](Self::serve), and additionally forwards every item of
    /// `windows` onto the pipe as the `Window` message it already is. The
    /// overlay process places and shows its windows from these messages;
    /// folding them into the event stream would make the child see a
    /// `move-mode` event whose payload is a whole window command, which it
    /// drops the session for.
    pub async fn serve_with_windows<H, Fut, E, W>(
        self,
        handler: H,
        events: E,
        windows: W,
    ) -> Result<(), SessionError>
    where
        H: Fn(String, Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value, String>> + Send + 'static,
        E: Stream<Item = AppEvent> + Unpin,
        W: Stream<Item = Message> + Unpin,
    {
        self.serve_inner(handler, events, Some(windows)).await
    }

    /// Serves until the session ends: requests go to `handler` (run
    /// concurrently, answered by id as they finish), the items of `events`
    /// are forwarded as `Event` messages. Returns `Ok` on a clean end — the
    /// peer said `Bye` or the stream ran out — and `Err` on a codec or
    /// transport death.
    pub async fn serve<H, Fut, E>(self, handler: H, events: E) -> Result<(), SessionError>
    where
        H: Fn(String, Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value, String>> + Send + 'static,
        E: Stream<Item = AppEvent> + Unpin,
    {
        self.serve_inner(handler, events, None::<EmptyStream>).await
    }

    async fn serve_inner<H, Fut, E, W>(
        self,
        handler: H,
        events: E,
        windows: Option<W>,
    ) -> Result<(), SessionError>
    where
        H: Fn(String, Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value, String>> + Send + 'static,
        E: Stream<Item = AppEvent> + Unpin,
        W: Stream<Item = Message> + Unpin,
    {
        let handler = Arc::new(handler);
        let mut events = events;
        let mut windows = windows;
        let (mut reader, mut writer) = tokio::io::split(self.stream);
        let mut buffer = self.buffer;
        let (response_tx, mut response_rx) = mpsc::channel::<Message>(RESPONSE_BUFFER);
        // A `None` from the event source only ends the event supply, not the
        // session; without the flag select! would spin on the empty stream.
        let mut events_open = true;
        loop {
            tokio::select! {
                line = next_line(&mut reader, &mut buffer) => match line? {
                    Some(line) => {
                        let text = line_text(&line)?;
                        match decode(text) {
                            Ok(Message::Request { id, cmd, args }) => {
                                dispatch(id, cmd, args, &handler, &response_tx).await;
                            }
                            // The overlay process said goodbye; a clean end.
                            Ok(Message::Bye { .. }) => return Ok(()),
                            Ok(other) => {
                                return Err(SessionError::Unexpected(format!(
                                    "the server session received {other:?}"
                                )));
                            }
                            Err(error) => return Err(SessionError::Codec(error)),
                        }
                    }
                    None => return Ok(()),
                },
                response = response_rx.recv() => {
                    // serve holds the only sender, so the channel never closes.
                    let response = response.expect("response channel stays open");
                    write_message(&mut writer, &response).await?;
                }
                event = next_event(&mut events), if events_open => match event {
                    Some(app_event) => {
                        let message = Message::Event {
                            name: app_event.name,
                            payload: app_event.payload,
                        };
                        write_message(&mut writer, &message).await?;
                    }
                    None => events_open = false,
                },
                window = next_window(windows.as_mut()), if windows.is_some() => match window {
                    Some(message) => write_message(&mut writer, &message).await?,
                    None => {
                        // The mirror source ran dry. Dropping it keeps the
                        // select from spinning on an empty stream.
                        windows = None;
                    }
                },
            }
        }
    }
}

/// Hands one request to its own task so a slow handler cannot stall the
/// event pump or a later request; the answer reaches the client through the
/// response channel, in whatever order the handlers finish.
async fn dispatch<H, Fut>(
    id: u64,
    cmd: String,
    args: Box<RawValue>,
    handler: &Arc<H>,
    response_tx: &mpsc::Sender<Message>,
) where
    H: Fn(String, Value) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<Value, String>> + Send + 'static,
{
    // RawValue text is always valid JSON, so this cannot fail in practice;
    // if it ever did, the request gets an error answer instead of a panic.
    let args = match serde_json::from_str::<Value>(args.get()) {
        Ok(args) => args,
        Err(error) => {
            let reply = Message::Response {
                id,
                ok: None,
                err: Some(format!("invalid arguments: {error}")),
            };
            let _ = response_tx.send(reply).await;
            return;
        }
    };
    let task_handler = Arc::clone(handler);
    let task_tx = response_tx.clone();
    tokio::spawn(async move {
        // The handler runs as a task of its own so that one that panics
        // still gets its request an answer: the client waits for some
        // commands as long as the session lives (`reply_budget`), and a
        // request nobody answers would hold its caller until the session
        // ends.
        let outcome = match tokio::spawn(async move { task_handler(cmd, args).await }).await {
            Ok(outcome) => outcome,
            Err(error) => Err(format!("the command handler did not finish: {error}")),
        };
        let (ok, err) = match outcome {
            Ok(value) => (Some(value), None),
            Err(message) => (None, Some(message)),
        };
        let reply = Message::Response { id, ok, err };
        // If the session ended meanwhile, nobody wants the answer anymore.
        let _ = task_tx.send(reply).await;
    });
}

/// A stream that ends immediately. `serve` passes it when nobody mirrors
/// windows, so the window branch of the select never fires.
struct EmptyStream;

impl Stream for EmptyStream {
    type Item = Message;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(None)
    }
}

/// Awaits the next window message. `None` once the source ran dry.
fn next_window<W>(windows: Option<&mut W>) -> NextWindow<'_, W>
where
    W: Stream<Item = Message> + Unpin,
{
    NextWindow(windows)
}

struct NextWindow<'a, W>(Option<&'a mut W>);

impl<W> Future for NextWindow<'_, W>
where
    W: Stream<Item = Message> + Unpin,
{
    type Output = Option<Message>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.get_mut().0.as_mut() {
            Some(windows) => Pin::new(&mut **windows).poll_next(cx),
            None => Poll::Pending,
        }
    }
}

/// Awaits the event source's next item — `futures_util` is not a dependency,
/// so the `Stream::poll_next` adapter stands in for `StreamExt::next`.
fn next_event<E>(events: &mut E) -> NextEvent<'_, E>
where
    E: Stream<Item = AppEvent> + Unpin,
{
    NextEvent(events)
}

struct NextEvent<'a, E>(&'a mut E);

impl<E> Future for NextEvent<'_, E>
where
    E: Stream<Item = AppEvent> + Unpin,
{
    type Output = Option<AppEvent>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut *self.get_mut().0).poll_next(cx)
    }
}

async fn write_message<S>(writer: &mut WriteHalf<S>, message: &Message) -> Result<(), SessionError>
where
    S: AsyncWrite + Unpin,
{
    writer
        .write_all(encode(message).as_bytes())
        .await
        .map_err(|error| SessionError::Io(Arc::new(error)))
}

/// Sends this side's `Hello` and waits for the peer's. Returns the bytes
/// that arrived pipelined behind the peer's `Hello` so the session reader
/// can pick them up. A foreign protocol version gets a `Bye` and yields
/// [`SessionError::Version`].
async fn handshake<S>(stream: &mut S, role: Role) -> Result<LineBuffer, SessionError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let hello = Message::Hello {
        protocol: PROTOCOL,
        role,
        pid: std::process::id(),
        hwnds: Vec::new(),
    };
    stream
        .write_all(encode(&hello).as_bytes())
        .await
        .map_err(|error| SessionError::Io(Arc::new(error)))?;
    let mut buffer = LineBuffer::default();
    let Some(line) = next_line(stream, &mut buffer).await? else {
        return Err(SessionError::ClosedDuringHandshake);
    };
    let text = line_text(&line)?;
    match decode(text) {
        Ok(Message::Hello { protocol, .. }) if protocol == PROTOCOL => Ok(buffer),
        Ok(Message::Hello { protocol, .. }) => {
            // Best effort: the peer may already be gone; the error is the
            // result that matters.
            let bye = encode(&Message::Bye {
                reason: format!(
                    "protocol version {protocol} unsupported, this side speaks {PROTOCOL}"
                ),
            });
            let _ = stream.write_all(bye.as_bytes()).await;
            Err(SessionError::Version {
                ours: PROTOCOL,
                theirs: protocol,
            })
        }
        Ok(other) => Err(SessionError::Unexpected(format!(
            "the handshake expects hello, got {other:?}"
        ))),
        Err(error) => Err(SessionError::Codec(error)),
    }
}

/// The bytes read from the transport that no line has taken yet, and how far
/// they have been searched for the framing newline. Remembering the searched
/// part keeps a long line linear: each read searches only the bytes it added,
/// where searching from the start again would cost a 4 MiB line about a
/// billion comparisons on the reader, with every other message waiting behind
/// it.
#[derive(Default)]
struct LineBuffer {
    bytes: Vec<u8>,
    /// `bytes[..searched]` holds no newline.
    searched: usize,
}

impl LineBuffer {
    /// The next complete line without its newline, if the buffer holds one.
    fn take_line(&mut self) -> Option<Vec<u8>> {
        let Some(offset) = self.bytes[self.searched..]
            .iter()
            .position(|&byte| byte == b'\n')
        else {
            self.searched = self.bytes.len();
            return None;
        };
        let end = self.searched + offset;
        let mut line: Vec<u8> = self.bytes.drain(..=end).collect();
        line.pop(); // drop the framing newline
                    // What followed the newline starts the next line, unsearched.
        self.searched = 0;
        Some(line)
    }
}

/// Reads the next newline-terminated line from the transport. Cancellation
/// safe by construction: partial bytes stay in `buffer`, so a cancelled call
/// resumes where it stopped. `Ok(None)` is a clean end of stream. The reader
/// caps its buffer at [`MAX_LINE_BYTES`] — a longer line never reaches the
/// codec and ends with [`CodecError::TooLong`] instead of growing unbounded.
async fn next_line<R>(
    reader: &mut R,
    buffer: &mut LineBuffer,
) -> Result<Option<Vec<u8>>, SessionError>
where
    R: AsyncRead + Unpin,
{
    loop {
        if let Some(line) = buffer.take_line() {
            return Ok(Some(line));
        }
        if buffer.bytes.len() > MAX_LINE_BYTES {
            return Err(SessionError::Codec(CodecError::TooLong));
        }
        let mut chunk = [0u8; READ_CHUNK];
        let read = reader
            .read(&mut chunk)
            .await
            .map_err(|error| SessionError::Io(Arc::new(error)))?;
        if read == 0 {
            if buffer.bytes.is_empty() {
                return Ok(None);
            }
            return Err(SessionError::Unexpected(
                "the stream ended in the middle of a line".to_owned(),
            ));
        }
        buffer.bytes.extend_from_slice(&chunk[..read]);
    }
}

/// A line must be UTF-8 before the codec can look at it.
fn line_text(line: &[u8]) -> Result<&str, SessionError> {
    std::str::from_utf8(line)
        .map_err(|_| SessionError::Codec(CodecError::Json("line is not valid utf-8".to_owned())))
}
