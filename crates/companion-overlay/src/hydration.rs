//! The tracker's snapshot answer, delivered in the order of the events.
//!
//! The transport wakes the waiter of a response and queues an event on two
//! different paths, so an answer can be ready while an event the host sent
//! before it still waits in the stream. The page applies that event first
//! (ui/jungle-tracker.js:431-460); the answer therefore does not touch the
//! store from its own task, it goes to the event loop, which applies what is
//! queued before it commits the answer.

use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use companion_core::overlay::jungler_page::HydrationId;
use companion_ipc::commands::{CommandName, GetJungleTrackerSnapshotArgs};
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
    mut apply: impl FnMut(AppEvent),
    commit: impl FnOnce(HydrationId, Result<Value, String>),
) -> Settled {
    let mut cx = Context::from_waker(Waker::noop());
    let settled = loop {
        match Pin::new(&mut *events).poll_next(&mut cx) {
            Poll::Ready(Some(Ok(queued))) => apply(queued),
            Poll::Ready(_) => break Settled::Ended,
            Poll::Pending => break Settled::Open,
        }
    };
    commit(answer.0, answer.1);
    settled
}
