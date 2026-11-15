//! The snapshot answers of the consumers that hydrate, delivered in the order
//! of the events.
//!
//! The page subscribes and then asks the host for the snapshot it holds: the
//! tracker (`get_jungle_tracker_snapshot`, ui/jungle-tracker.js:491-501), the
//! augment selection (`get_augment_selection_snapshot`, ui/overlay.js:901-904)
//! and the heal relics (`get_relic_timers_snapshot`, ui/overlay.js:1032-1046,
//! asked again whenever `relicTracker_v1` changes). The host replays none of
//! these streams, so without the call a consumer that starts after the last
//! publication shows nothing until the next one.
//!
//! The transport wakes the waiter of a response and queues an event on two
//! different paths, so an answer can be ready while an event the host sent
//! before it still waits in the stream. The page applies that event first
//! (ui/jungle-tracker.js:431-460); the answer therefore does not touch the
//! store from its own task, it goes to the event loop, which applies what is
//! queued before it commits the answer.

use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use companion_core::overlay::jungler_page::HydrationId;
use companion_ipc::commands::{
    CommandName, GetAugmentSelectionSnapshotArgs, GetJungleTrackerSnapshotArgs,
    GetRelicTimersSnapshotArgs,
};
use companion_ipc::events::AppEvent;
use companion_ipc::protocol::session::{ClientSession, EventStream};
use futures_core::Stream;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedSender;

/// The host's answer to one snapshot request; an error text is a failed call.
pub type Answer = (HydrationId, Result<Value, String>);

/// Whether the event stream is still open after an answer was settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    Open,
    /// The stream ended or failed while the queued events were applied; the
    /// loop ends as it does when it sees that itself.
    Ended,
}

/// `invoke("get_jungle_tracker_snapshot")` of ui/jungle-tracker.js:991. The
/// event loop never waits for the call; its answer is handed to `answers`.
pub fn fetch_snapshot<S>(
    session: ClientSession<S>,
    runtime: &Handle,
    id: HydrationId,
    answers: UnboundedSender<Answer>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    runtime.spawn(async move {
        let args = serde_json::to_value(GetJungleTrackerSnapshotArgs {})
            .expect("get_jungle_tracker_snapshot args serialize");
        let answer = session
            .invoke(CommandName::GetJungleTrackerSnapshot.as_str(), args)
            .await
            .map_err(|error| error.to_string());
        // The loop is gone when the session ended; nobody wants the answer.
        let _ = answers.send((id, answer));
    });
}

/// Applies every event that is already queued, then commits the answer.
///
/// The reader task queues an event before it decodes the next line, so an
/// answer that has reached the loop is behind every event the host sent before
/// it, and those are in the stream by now: only what is ready is taken, the
/// loop does not wait for more. The revision guard of the tracker then sees
/// the answer after the events, exactly as the page does.
pub fn settle(
    events: &mut EventStream,
    answer: Answer,
    apply: impl FnMut(AppEvent),
    commit: impl FnOnce(HydrationId, Result<Value, String>),
) -> Settled {
    let settled = drain(events, apply);
    commit(answer.0, answer.1);
    settled
}

/// The snapshot a consumer other than the tracker asks the host for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snapshot {
    /// `get_relic_timers_snapshot`, numbered: only the answer of the newest
    /// call counts (`relicHydration` of ui/overlay.js:1033).
    Relics(u64),
    /// `get_augment_selection_snapshot`, sent at this moment of the page
    /// clock: the time the call took is the snapshot's transport age
    /// (ui/augment-selection.js:273-274).
    Augments(Duration),
}

impl Snapshot {
    pub fn command(self) -> CommandName {
        match self {
            Self::Relics(_) => CommandName::GetRelicTimersSnapshot,
            Self::Augments(_) => CommandName::GetAugmentSelectionSnapshot,
        }
    }

    fn args(self) -> Value {
        match self {
            Self::Relics(_) => serde_json::to_value(GetRelicTimersSnapshotArgs {}),
            Self::Augments(_) => serde_json::to_value(GetAugmentSelectionSnapshotArgs {}),
        }
        .expect("snapshot args serialize")
    }
}

/// The host's answer to a [`Snapshot`] request; an error text is a failed call.
pub type Hydrated = (Snapshot, Result<Value, String>);

/// The page's `invoke` of the snapshot `request` asks for. The event loop never
/// waits for the call; its answer is handed to `answers`.
pub fn fetch<S>(
    session: ClientSession<S>,
    runtime: &Handle,
    request: Snapshot,
    answers: UnboundedSender<Hydrated>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    runtime.spawn(async move {
        let answer = session
            .invoke(request.command().as_str(), request.args())
            .await
            .map_err(|error| error.to_string());
        // The loop is gone when the session ended; nobody wants the answer.
        let _ = answers.send((request, answer));
    });
}

/// [`settle`] for the answer of a [`Snapshot`] request: the queued events
/// first, then the answer.
pub fn settle_hydrated(
    events: &mut EventStream,
    answer: Hydrated,
    apply: impl FnMut(AppEvent),
    commit: impl FnOnce(Snapshot, Result<Value, String>),
) -> Settled {
    let settled = drain(events, apply);
    commit(answer.0, answer.1);
    settled
}

/// Applies every event that is ready in the stream, without waiting.
fn drain(events: &mut EventStream, mut apply: impl FnMut(AppEvent)) -> Settled {
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        match Pin::new(&mut *events).poll_next(&mut cx) {
            Poll::Ready(Some(Ok(queued))) => apply(queued),
            Poll::Ready(_) => break Settled::Ended,
            Poll::Pending => break Settled::Open,
        }
    }
}
