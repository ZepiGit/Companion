//! The minimap frame the native renderer receives through
//! `publish_native_overlay_minimap`, and the moments it goes out.
//!
//! The page sends its frame from every render of the marker view
//! (`onFrame`, ui/overlay.js:1128-1139), deduplicated by its JSON. The shell
//! renders at the same points: [`after_event`] runs for every event the pipe
//! loop applies, in event order, and after a tool action that renders; and
//! [`on_frame`] runs the render the page's expiry timer makes when the live
//! or relic evidence runs out without an event (`scheduleEvidenceExpiry`,
//! ui/overlay.js:966-977), at the same moment. The frame itself, the
//! 32-marker cap and the evidence binding are `companion_core`'s; the bridge
//! sets its own TTL and refuses stale evidence on its side.

use std::future::Future;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use companion_core::overlay::minimap_layer::{bridge_payload, MinimapFrame, CALIBRATION_KEY};
use companion_ipc::commands::{CommandName, PublishNativeOverlayMinimapArgs};
use companion_ipc::protocol::session::ClientSession;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use crate::app::{gate_input_for, Shell};
use crate::gate::{Bound, Freshness, Panel, PanelGate};
use crate::minimap;
use crate::store::OverlayState;

/// The `+ 1` of overlay.js:976: the boundary itself is still fresh.
const EXPIRY_MARGIN: Duration = Duration::from_millis(1);

/// A render point of the page: the read of `minimapCalibration_v1` (an
/// unreadable value is removed, as `LolData.readJSON` removes it), the
/// controller's frame (a manual camp that ran out leaves the start order
/// here), the publish and the next expiry render.
pub fn after_event(state: &mut OverlayState, now: Duration, shell: &dyn Shell) {
    if state.minimap_calibrations().corrupt {
        if let Some(mutation) = state.prefs_mut().remove_item(CALIBRATION_KEY) {
            shell.save_pref(mutation);
        }
    }
    let calibrations = state.minimap_calibrations();
    let gates = minimap::gates(state, now);
    let frame = state.minimap_mut().frame(gates.frame, &calibrations);
    offer(state, &frame, shell);
    let expiry = next_expiry(state, now);
    state.set_minimap_expiry(expiry);
}

/// A frame of the window: the expiry render, once it is due. Returns
/// whether it rendered.
pub fn on_frame(state: &mut OverlayState, now: Duration, shell: &dyn Shell) -> bool {
    if !state.minimap_expiry().is_some_and(|at| now >= at) {
        return false;
    }
    after_event(state, now, shell);
    true
}

/// The frame of this moment in the bridge's JSON, or `None` without an
/// evidence binding.
pub fn payload(state: &OverlayState, now: Duration) -> Option<Value> {
    bridge_payload(
        &minimap::peek_frame(state, now),
        state.live().map(|live| live.value.raw.as_ref()),
    )
}

/// `scheduleEvidenceExpiry`: the earlier of the two streams' remaining
/// freshness (both halves, the boundary included), whole milliseconds,
/// plus one; nothing while neither is fresh.
fn next_expiry(state: &OverlayState, now: Duration) -> Option<Duration> {
    let gate = PanelGate::new();
    let rule = Freshness::Both(Bound::Inclusive);
    let live = gate.evidence_left(rule, &gate_input_for(state, Panel::Live, now));
    let relic = gate.evidence_left(rule, &gate_input_for(state, Panel::Relics, now));
    let left = [live, relic].into_iter().flatten().min()?;
    Some(now + Duration::from_millis(left.as_millis() as u64) + EXPIRY_MARGIN)
}

/// The task that carries the frames to the host:
/// `invoke("publish_native_overlay_minimap", { frame })` for every frame the
/// returned sender gets, at once and in that order, like the page's
/// `invoke` without `await` (ui/overlay.js:1138). No reply holds back the
/// next frame: the bridge takes a frame only while its evidence binding is
/// younger than 1200 ms, and a reply may take the full invoke timeout. A
/// refused publish calls `rejected`, whenever its reply comes.
pub fn spawn_sender<S>(
    session: ClientSession<S>,
    rejected: impl Fn() + Send + Sync + 'static,
) -> mpsc::UnboundedSender<Value>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (sender, mut frames) = mpsc::unbounded_channel::<Value>();
    let rejected = Arc::new(rejected);
    tokio::spawn(async move {
        while let Some(frame) = frames.recv().await {
            let args = serde_json::to_value(PublishNativeOverlayMinimapArgs { frame })
                .expect("publish_native_overlay_minimap args serialize");
            let session = session.clone();
            let mut call = Box::pin(async move {
                session
                    .invoke(CommandName::PublishNativeOverlayMinimap.as_str(), args)
                    .await
            });
            // The first poll, here and in the order of the frames, takes the
            // request id and writes the request, or queues for the writer,
            // whose lock hands out in arrival order. Only the wait for the
            // reply moves to a task of its own.
            let first = std::future::poll_fn(|cx| Poll::Ready(call.as_mut().poll(cx))).await;
            match first {
                Poll::Ready(outcome) => {
                    if outcome.is_err() {
                        rejected();
                    }
                }
                Poll::Pending => {
                    let rejected = Arc::clone(&rejected);
                    tokio::spawn(async move {
                        if call.await.is_err() {
                            rejected();
                        }
                    });
                }
            }
        }
    });
    sender
}

fn offer(state: &mut OverlayState, frame: &MinimapFrame, shell: &dyn Shell) {
    let payload = bridge_payload(frame, state.live().map(|live| live.value.raw.as_ref()));
    if let Some(frame) = state.minimap_publisher_mut().offer(payload) {
        shell.publish_minimap(frame);
    }
}
