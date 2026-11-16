//! The snapshot calls of the consumers that hydrate, answered in the order of
//! the events.
//!
//! The page subscribes and then asks the host for the snapshot it holds: the
//! tracker (`get_jungle_tracker_snapshot`, ui/jungle-tracker.js:491-501), the
//! augment selection (`get_augment_selection_snapshot`, ui/overlay.js:901-904)
//! and the heal relics (`get_relic_timers_snapshot`, ui/overlay.js:1032-1046,
//! asked again whenever `relicTracker_v1` changes). The host replays none of
//! these streams, so without the call a consumer that starts after the last
//! publication shows nothing until the next one.
//!
//! The page meets the answer exactly between the events the host sent before
//! and after it (ui/jungle-tracker.js:431-460, ui/augment-selection.js:270-274),
//! and both acceptance rules depend on that order: the first of two equal
//! revisions wins. So the calls go out as ordered requests of the session
//! ([`ClientSession::send_ordered`]): their responses travel in the event
//! queue at the place the reader met them, and the event loop applies events
//! and answers one after the other from that one queue. Nothing else can
//! reorder them, neither the task that sent the call nor the loop's other
//! branches.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use companion_core::overlay::jungler_page::HydrationId;
use companion_ipc::commands::{
    CommandName, GetAugmentSelectionSnapshotArgs, GetJungleTrackerSnapshotArgs,
    GetRelicTimersSnapshotArgs,
};
use companion_ipc::protocol::session::{ClientSession, SessionError};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Handle;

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

/// One snapshot call of a consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// `get_jungle_tracker_snapshot` of the tracker's `connect` or retry.
    Jungler(HydrationId),
    Snapshot(Snapshot),
}

impl Call {
    pub fn command(self) -> CommandName {
        match self {
            Self::Jungler(_) => CommandName::GetJungleTrackerSnapshot,
            Self::Snapshot(Snapshot::Relics(_)) => CommandName::GetRelicTimersSnapshot,
            Self::Snapshot(Snapshot::Augments(_)) => CommandName::GetAugmentSelectionSnapshot,
        }
    }

    fn args(self) -> Value {
        match self {
            Self::Jungler(_) => serde_json::to_value(GetJungleTrackerSnapshotArgs {}),
            Self::Snapshot(Snapshot::Relics(_)) => {
                serde_json::to_value(GetRelicTimersSnapshotArgs {})
            }
            Self::Snapshot(Snapshot::Augments(_)) => {
                serde_json::to_value(GetAugmentSelectionSnapshotArgs {})
            }
        }
        .expect("snapshot args serialize")
    }
}

/// The calls that went out and wait for their answer in the event queue, by
/// request id. Shared between the shell that sends them and the loop that
/// meets their answers.
#[derive(Clone, Debug, Default)]
pub struct OpenCalls(Arc<Mutex<HashMap<u64, Call>>>);

impl OpenCalls {
    /// The call `id` stood for, with its answer as the store takes it (an
    /// error text for a failed call); `None` for a response that is not one
    /// of these calls.
    pub fn answered(
        &self,
        id: u64,
        outcome: Result<Value, SessionError>,
    ) -> Option<(Call, Result<Value, String>)> {
        let call = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id)?;
        Some((call, outcome.map_err(|error| error.to_string())))
    }

    /// How many calls wait for their answer.
    pub fn len(&self) -> usize {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The page's `invoke` of `call`. The id is reserved and noted before the
/// request is written, so its answer can never meet the loop unannounced;
/// the write itself runs on its own task, and the loop never waits for it.
pub fn send<S>(session: &ClientSession<S>, runtime: &Handle, open: &OpenCalls, call: Call)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let id = session.reserve_ordered();
    open.0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(id, call);
    let session = session.clone();
    runtime.spawn(async move {
        session
            .send_ordered(id, call.command().as_str(), call.args())
            .await;
    });
}
