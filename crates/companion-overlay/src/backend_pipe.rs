//! `PipeBackend`: the overlay process side of the `Backend` seam.
//!
//! It speaks the protocol through a [`ClientSession`] over the user-bound named
//! pipe (ticket 23). On start it asks the host for the three things the shell
//! cannot reconstruct from the event stream alone: the storage snapshot, the
//! master-switch snapshot, and a replay of the runtime events.

use std::future::Future;

use companion_ipc::backend::Backend;
use companion_ipc::commands::{
    CommandName, GetOverlayControlArgs, ReplayRuntimeSnapshotArgs, StorageInitializeArgs,
};
use companion_ipc::events::AppEvent;
use companion_ipc::protocol::session::{ClientSession, EventStream, SessionError, WindowStream};
use futures_core::Stream;
use serde_json::{Map, Value};

use crate::store::OverlayState;
use tokio::io::{AsyncRead, AsyncWrite};

/// Commands the shell runs once, before it paints anything.
pub const STARTUP_COMMANDS: [CommandName; 3] = [
    CommandName::StorageInitialize,
    CommandName::GetOverlayControl,
    CommandName::ReplayRuntimeSnapshot,
];

/// The overlay-process backend. Generic over the transport so tests can drive
/// it on a duplex pipe; the binary passes the named-pipe client.
pub struct PipeBackend<S> {
    session: ClientSession<S>,
}

impl<S> PipeBackend<S>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    /// Wraps a session that has already completed its handshake.
    pub fn new(session: ClientSession<S>) -> Self {
        Self { session }
    }

    /// Completes the handshake over an already-open byte transport. The startup
    /// commands are [`startup_snapshots`](Self::startup_snapshots): they need the store,
    /// and running them twice would ask the host for the same snapshot twice.
    /// The named-pipe connect itself stays in the binary. It is Windows-only,
    /// and this function has to be testable on Linux.
    pub async fn connect(stream: S) -> Result<Self, SessionError> {
        Ok(Self::new(ClientSession::new(stream).await?))
    }

    /// The two snapshots the shell cannot reconstruct from the event stream.
    /// The replay's events arrive on the event stream, not here.
    pub async fn startup_snapshots(&self) -> Result<StartupSnapshots, SessionError> {
        let storage = self
            .session
            .invoke(
                CommandName::StorageInitialize.as_str(),
                serde_json::to_value(StorageInitializeArgs::default()).expect("args serialize"),
            )
            .await?;
        let control = self
            .session
            .invoke(
                CommandName::GetOverlayControl.as_str(),
                serde_json::to_value(GetOverlayControlArgs {}).expect("args serialize"),
            )
            .await?;
        self.session
            .invoke(
                CommandName::ReplayRuntimeSnapshot.as_str(),
                serde_json::to_value(ReplayRuntimeSnapshotArgs {}).expect("args serialize"),
            )
            .await?;
        Ok(StartupSnapshots { storage, control })
    }

    /// Like [`startup_snapshots`](Self::startup_snapshots), and writes both
    /// replies into `state`.
    pub async fn startup_into(&self, state: &mut OverlayState) -> Result<(), SessionError> {
        let snapshots = self.startup_snapshots().await?;
        snapshots.apply(state);
        Ok(())
    }

    /// `storage_initialize`, `get_overlay_control`, `replay_runtime_snapshot`,
    /// in that order, discarding the replies. The shell uses
    /// [`startup_snapshots`](Self::startup_snapshots) instead, because it needs
    /// them.
    pub async fn startup(&self) -> Result<(), SessionError> {
        self.startup_snapshots().await.map(|_| ())
    }

    pub fn session(&self) -> &ClientSession<S> {
        &self.session
    }

    /// The host's mirrored `Window` messages, taken exactly once. The shell
    /// applies them to its windows (ticket 27); `None` when the stream was
    /// already taken — a second subscriber sees nothing rather than ending
    /// the session.
    pub fn windows(&self) -> Option<WindowStream> {
        self.session.windows()
    }
}

impl<S> Backend for PipeBackend<S>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    fn invoke(&self, cmd: CommandName, args: Value) -> impl Future<Output = Result<Value, String>> {
        let session = self.session.clone();
        async move {
            session
                .invoke(cmd.as_str(), args)
                .await
                .map_err(|error| error.to_string())
        }
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        EventAdapter {
            inner: self.session.events().unwrap_or_else(closed_stream),
        }
    }
}

/// `EventStream` yields `Result`; the `Backend` seam yields the events
/// themselves. A terminal error ends the stream, which is what a dropped pipe
/// looks like to the shell.
struct EventAdapter {
    inner: EventStream,
}

impl Stream for EventAdapter {
    type Item = AppEvent;

    fn poll_next(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<AppEvent>> {
        let inner = std::pin::Pin::new(&mut self.get_mut().inner);
        match inner.poll_next(cx) {
            std::task::Poll::Ready(Some(Ok(event))) => std::task::Poll::Ready(Some(event)),
            std::task::Poll::Ready(Some(Err(_))) | std::task::Poll::Ready(None) => {
                std::task::Poll::Ready(None)
            }
            std::task::Poll::Pending => std::task::Poll::Pending,
        }
    }
}

/// What the host answered to the two startup commands.
pub struct StartupSnapshots {
    storage: Value,
    control: Value,
}

impl StartupSnapshots {
    /// Writes both replies into the store. The revision rule still drops a
    /// control snapshot that is older than an event already applied.
    pub fn apply(&self, state: &mut OverlayState) {
        if let Some(entries) = storage_entries(&self.storage) {
            state.apply_storage_snapshot(entries);
        }
        state.apply_control_snapshot(&self.control);
    }
}

/// The storage snapshot is a string map. The host may wrap it in `entries`.
fn storage_entries(value: &Value) -> Option<Vec<(String, String)>> {
    let object = value
        .get("entries")
        .and_then(Value::as_object)
        .or_else(|| value.as_object())?;
    Some(string_map(object))
}

fn string_map(object: &Map<String, Value>) -> Vec<(String, String)> {
    object
        .iter()
        .filter_map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_owned())))
        .collect()
}

/// A stream that ends immediately. `events()` returns `None` once the stream
/// has been taken; a second subscriber sees no events rather than panicking.
fn closed_stream() -> EventStream {
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    drop(sender);
    EventStream::from_receiver(receiver)
}
