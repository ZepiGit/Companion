//! A narrow, outbound-only snapshot channel to our own DX11 renderer. It has no
//! attach or injection command and adds no game or memory access.
//!
//! Only an opted-in, visible timer or augment consumer needs a pipe.
//! No frame clock runs until a reader connects.
use crate::augment_selection::Snapshot;
use crate::host::Handle;
use crate::lock_ext::LockExt;
use crate::state::{AppState, OverlayControl};
use companion_ipc::pipe::{client_pid, create_with_user_acl, current_user_sid};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

const MAX_FRAME_BYTES: usize = 65536;
const TICK: Duration = Duration::from_millis(250);
const WRITE_TIMEOUT: Duration = Duration::from_millis(750);
/// How long one live observation may carry minimap markers. The value is wire
/// contract, not tuning: the native renderer takes only frames with exactly this
/// `ttlMs` and expires them on its own clock, and the overlay process expires the
/// same observation after the same time. The live poll starts a request every
/// second counted from the previous start, so the next observation is recorded
/// before this one runs out unless a reply takes 200 ms longer than the one before.
const EVIDENCE_TTL_MS: u64 = 1200;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvidenceBinding {
    game_id: i64,
    session_key: String,
    observed_at_unix_ms: u64,
    game_client_rect_px: BoundRect,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct BoundRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}
impl BoundRect {
    fn valid(&self) -> bool {
        (1..=16384).contains(&self.width)
            && (1..=16384).contains(&self.height)
            && i64::from(self.x) + i64::from(self.width) <= i64::from(i32::MAX)
            && i64::from(self.y) + i64::from(self.height) <= i64::from(i32::MAX)
    }
    fn contains(&self, x: f64, y: f64) -> bool {
        x.is_finite()
            && y.is_finite()
            && x >= f64::from(self.x)
            && y >= f64::from(self.y)
            && x < f64::from(self.x) + f64::from(self.width)
            && y < f64::from(self.y) + f64::from(self.height)
    }
}
impl EvidenceBinding {
    fn fresh(&self, now: u64) -> bool {
        self.game_id > 0
            && !self.session_key.is_empty()
            && self.session_key.len() <= 128
            && !self.session_key.chars().any(char::is_control)
            && self.game_client_rect_px.valid()
            && now
                .checked_sub(self.observed_at_unix_ms)
                .is_some_and(|age| age < EVIDENCE_TTL_MS)
    }
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum MarkerSource {
    Manual,
    Live,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum MarkerKind {
    Jungle,
    Heal,
    Dragon,
    Baron,
    Inhibitor,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Marker {
    x_px: f64,
    y_px: f64,
    text: String,
    remaining_seconds: u32,
    source: MarkerSource,
    kind: MarkerKind,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MinimapFrame {
    evidence_binding: EvidenceBinding,
    #[serde(skip_deserializing)]
    ttl_ms: u64,
    markers: Vec<Marker>,
}
impl MinimapFrame {
    fn valid(&self, evidence: &EvidenceBinding, now: u64) -> bool {
        self.ttl_ms == EVIDENCE_TTL_MS
            && &self.evidence_binding == evidence
            && evidence.fresh(now)
            && self.markers.len() <= 32
            && self.markers.iter().all(|m| {
                evidence.game_client_rect_px.contains(m.x_px, m.y_px)
                    && !m.text.is_empty()
                    && m.text.chars().count() <= 16
                    && !m.text.chars().any(char::is_control)
                    && m.remaining_seconds <= 86400
            })
    }
}
#[derive(Default)]
struct MinimapState {
    evidence: Option<(OverlayControl, EvidenceBinding)>,
    frame: Option<MinimapFrame>,
}
pub struct NativeOverlayBridge {
    epoch: String,
    connected: AtomicBool,
    minimap: Mutex<MinimapState>,
}
impl Default for NativeOverlayBridge {
    fn default() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.as_nanos());
        Self {
            connected: AtomicBool::new(false),
            epoch: format!("{}-{nanos}", std::process::id()),
            minimap: Mutex::new(MinimapState::default()),
        }
    }
}
impl NativeOverlayBridge {
    fn disconnect(&self) {
        self.connected.store(false, Ordering::Release);
        self.invalidate();
    }
    pub fn invalidate(&self) {
        *self.minimap.lock_recover() = MinimapState::default();
    }
    fn record(&self, control: OverlayControl, binding: Option<EvidenceBinding>, now: u64) -> bool {
        let mut data = self.minimap.lock_recover();
        let Some(binding) = binding.filter(|b| control.enabled && b.fresh(now)) else {
            *data = MinimapState::default();
            return false;
        };
        if data.evidence.as_ref() != Some(&(control, binding.clone())) {
            data.frame = None;
        }
        data.evidence = Some((control, binding));
        true
    }

    fn record_current(
        &self,
        state: &AppState,
        requested: OverlayControl,
        binding: Option<EvidenceBinding>,
        now: u64,
    ) -> bool {
        let control = state.overlay_control.lock_recover();
        if *control == requested {
            self.record(*control, binding, now)
        } else {
            false
        }
    }
    fn publish(
        &self,
        control: OverlayControl,
        frame: MinimapFrame,
        now: u64,
    ) -> Result<(), &'static str> {
        let mut data = self.minimap.lock_recover();
        let Some((recorded_control, evidence)) = data.evidence.as_ref() else {
            return Err("evidence_missing");
        };
        if !control.enabled || *recorded_control != control || !frame.valid(evidence, now) {
            return Err("evidence_obsolete");
        }
        data.frame = Some(frame);
        Ok(())
    }
    fn frame(
        &self,
        control: OverlayControl,
        active_rect: Option<&BoundRect>,
        now: u64,
    ) -> Option<MinimapFrame> {
        let mut data = self.minimap.lock_recover();
        let valid = data.evidence.as_ref().is_some_and(|(recorded, evidence)| {
            control.enabled
                && *recorded == control
                && active_rect == Some(&evidence.game_client_rect_px)
                && evidence.fresh(now)
        });
        if !valid {
            *data = MinimapState::default();
            return None;
        }
        data.frame.clone()
    }
}
fn game_client_matches(client: Option<u32>, game: Option<u32>) -> bool {
    client
        .filter(|pid| *pid > 0)
        .is_some_and(|pid| game == Some(pid))
}
fn active_rect(app: &Handle, state: &AppState) -> Option<BoundRect> {
    if !state.in_game.load(Ordering::Acquire) || !app.league_game_is_foreground() {
        return None;
    }
    let bounds = app.league_game_client_bounds()?;
    Some(BoundRect {
        x: bounds.left,
        y: bounds.top,
        width: (i64::from(bounds.right) - i64::from(bounds.left))
            .try_into()
            .ok()?,
        height: (i64::from(bounds.bottom) - i64::from(bounds.top))
            .try_into()
            .ok()?,
    })
}
/// Uses exactly the values from the existing `live` event. It never substitutes
/// a match.
pub(crate) fn record_live(
    app: &Handle,
    requested_control: OverlayControl,
    context: &serde_json::Value,
    observed: Option<u64>,
    hud: Option<&serde_json::Value>,
) -> Option<EvidenceBinding> {
    if !app
        .backend()
        .native_overlay
        .connected
        .load(Ordering::Acquire)
    {
        return None;
    }
    let binding = (|| {
        Some(EvidenceBinding {
            game_id: context["gameId"].as_i64()?,
            session_key: context["sessionKey"].as_str()?.into(),
            observed_at_unix_ms: observed?,
            game_client_rect_px: serde_json::from_value(hud?.get("gameClientRectPx")?.clone())
                .ok()?,
        })
    })();
    let state = app.backend().state;
    let accepted = app.backend().native_overlay.record_current(
        state,
        requested_control,
        binding.clone(),
        unix_ms(),
    );
    if accepted {
        binding
    } else {
        None
    }
}
pub fn publish_native_overlay_minimap(
    app: &Handle,
    bridge: &NativeOverlayBridge,
    mut frame: MinimapFrame,
) -> Result<(), String> {
    let state = app.backend().state;
    let rect = active_rect(app, state);
    let control = state.overlay_control.lock_recover();
    let _ = bridge.frame(*control, rect.as_ref(), unix_ms());
    frame.ttl_ms = EVIDENCE_TTL_MS;
    bridge
        .publish(*control, frame, unix_ms())
        .map_err(|_| "Timer gehören nicht mehr zur aktuellen Live-Beobachtung.".into())
}
fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_millis().min(u128::from(u64::MAX)) as u64)
}
/// Outbound only, one instance, remote clients refused; the user-bound ACL
/// comes from `companion_ipc::pipe`, which the overlay pipe shares.
fn create_server(name: &str, sid: &str) -> io::Result<NamedPipeServer> {
    let mut options = ServerOptions::new();
    options
        .access_inbound(false)
        .access_outbound(true)
        .reject_remote_clients(true)
        .first_pipe_instance(true)
        .max_instances(1)
        .out_buffer_size(MAX_FRAME_BYTES as u32);
    create_with_user_acl(&options, name, sid)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireSnapshot<'a> {
    protocol: u8,
    #[serde(rename = "type")]
    kind: &'static str,
    backend_epoch: &'a str,
    sequence: u64,
    sent_at_unix_ms: u64,
    overlay_control: OverlayControl,
    augment_selection: &'a Snapshot,
    minimap_frame: Option<MinimapFrame>,
}
struct FrameBuffer(Vec<u8>);
impl Write for FrameBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len().saturating_add(bytes.len()) > MAX_FRAME_BYTES {
            return Err(io::Error::other("frame_limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn snapshot_frame(
    epoch: &str,
    sequence: u64,
    sent: u64,
    control: OverlayControl,
    selection: &Snapshot,
    minimap: Option<MinimapFrame>,
) -> Result<Vec<u8>, &'static str> {
    let mut buffer = FrameBuffer(Vec::with_capacity(8192));
    serde_json::to_writer(
        &mut buffer,
        &WireSnapshot {
            protocol: 1,
            kind: "snapshot",
            backend_epoch: epoch,
            sequence,
            sent_at_unix_ms: sent,
            overlay_control: control,
            augment_selection: selection,
            minimap_frame: minimap,
        },
    )
    .map_err(|_| "snapshot_too_large")?;
    buffer.write_all(b"\n").map_err(|_| "snapshot_too_large")?;
    Ok(buffer.0)
}
async fn write_frame(
    writer: &mut (impl AsyncWrite + Unpin),
    bytes: &[u8],
    timeout: Duration,
) -> io::Result<()> {
    tokio::time::timeout(timeout, writer.write_all(bytes))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "write_timeout"))?
}
fn coherent_snapshot(
    state: &AppState,
    read: impl FnOnce() -> Snapshot,
) -> (OverlayControl, Snapshot) {
    let control = state.overlay_control.lock_recover();
    (*control, read())
}

fn idle_selection() -> Snapshot {
    crate::augment_selection::SelectionState::default().snapshot(0)
}

fn selection_for_peer(
    peer: Option<u32>,
    mut game_pid: impl FnMut() -> Option<u32>,
    read: impl FnOnce() -> Snapshot,
) -> (bool, Snapshot) {
    if !game_client_matches(peer, game_pid()) {
        return (false, idle_selection());
    }
    let selection = read();
    if !game_client_matches(peer, game_pid()) {
        return (false, idle_selection());
    }
    (true, selection)
}
fn wanted(app: &Handle) -> bool {
    let windows = app.backend().native_windows;
    let game = *windows.live.borrow();
    windows.overlay.state().visible && game.is_some_and(|game| app.game_demand(game).bridge)
}

pub fn start(app: Handle) {
    app.runtime().spawn(async move {
        let bridge = app.backend().native_overlay;
        let sid = match current_user_sid() {
            Ok(sid) => sid,
            Err(_) => return,
        };
        let name = format!(r"\\.\pipe\LoLCompanion.NativeOverlay.{sid}");
        let mut sequence = 0;
        loop {
            app.wait_demand_change(false, || wanted(&app)).await;
            let stopped = std::pin::pin!(app.wait_demand_change(true, || wanted(&app)));
            let serve = std::pin::pin!(serve(&app, &name, &sid, &mut sequence));
            // Cancel pending connections, retries and writes with the session.
            // Only a server failure ends the service.
            match futures_util::future::select(stopped, serve).await {
                futures_util::future::Either::Left(_) => bridge.disconnect(),
                futures_util::future::Either::Right(_) => {
                    bridge.disconnect();
                    return;
                }
            }
        }
    });
}

async fn serve(app: &Handle, name: &str, sid: &str, sequence: &mut u64) {
    let mut pipe = match create_server(name, sid) {
        Ok(pipe) => pipe,
        Err(_) => return,
    };
    loop {
        if pipe.connect().await.is_err() {
            let _ = pipe.disconnect();
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }
        let peer = client_pid(&pipe);
        let bridge = app.backend().native_overlay;
        bridge.connected.store(
            game_client_matches(peer, app.league_game_pid()),
            Ordering::Release,
        );
        let mut interval = tokio::time::interval(TICK);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let mut peer_matched = false;
            let (control, mut selection) = coherent_snapshot(app.backend().state, || {
                let (matched, selection) = selection_for_peer(
                    peer,
                    || app.league_game_pid(),
                    || app.backend().augment_overlay.snapshot_typed(),
                );
                peer_matched = matched;
                selection
            });
            let state = app.backend().state;
            let rect = active_rect(app, state);
            let minimap = {
                let current = state.overlay_control.lock_recover();
                if *current != control {
                    continue;
                }
                if peer_matched && game_client_matches(peer, app.league_game_pid()) {
                    bridge.frame(control, rect.as_ref(), unix_ms())
                } else {
                    selection = idle_selection();
                    None
                }
            };
            *sequence = sequence.saturating_add(1);
            let bytes = match snapshot_frame(
                &bridge.epoch,
                *sequence,
                unix_ms(),
                control,
                &selection,
                minimap,
            ) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            };
            if write_frame(&mut pipe, &bytes, WRITE_TIMEOUT).await.is_err() {
                break;
            }
        }
        bridge.disconnect();
        let _ = pipe.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::augment_selection::SelectionState;
    use companion_ipc::pipe::security_sddl;
    use serde_json::json;
    fn sample(now: u64) -> (EvidenceBinding, MinimapFrame) {
        let binding = EvidenceBinding {
            game_id: 42,
            session_key: "live:2".into(),
            observed_at_unix_ms: now,
            game_client_rect_px: BoundRect {
                x: -1920,
                y: 0,
                width: 1920,
                height: 1080,
            },
        };
        let frame = MinimapFrame {
            evidence_binding: binding.clone(),
            ttl_ms: EVIDENCE_TTL_MS,
            markers: vec![Marker {
                x_px: -100.0,
                y_px: 900.0,
                text: "1:23".into(),
                remaining_seconds: 83,
                source: MarkerSource::Manual,
                kind: MarkerKind::Jungle,
            }],
        };
        (binding, frame)
    }
    #[tokio::test]
    async fn bridge_needs_a_visible_consumer_and_a_reader_to_bind_frames() {
        use crate::overlay_windows::OverlayWindows;
        let (app, _) = crate::host::fake::handle(Default::default());
        let b = app.backend();
        b.storage.initialize_in_memory().unwrap();
        b.native_windows.activate_with(None, None);
        b.native_windows
            .live
            .send_replace(Some(crate::overlay_demand::Game {
                mode: "RIFT",
                role: None,
                map: Some(11),
                smite: false,
                timed: true,
                observed_map: true,
                classic_rift: true,
                manual_camps: true,
            }));
        assert!(!wanted(&app));
        b.native_windows.overlay.show();
        assert!(wanted(&app));
        let context = json!({"gameId":42,"sessionKey":"live:2"});
        let hud = json!({"gameClientRectPx":{"x":0,"y":0,"width":1920,"height":1080}});
        let bind = || {
            record_live(
                &app,
                b.state.overlay_snapshot(),
                &context,
                Some(unix_ms()),
                Some(&hud),
            )
        };
        assert!(bind().is_none());
        b.native_overlay.connected.store(true, Ordering::Release);
        assert!(bind().is_some());
        b.native_overlay.disconnect();
        assert!(bind().is_none());
        b.storage
            .set_owned(b.events, companion_core::prefs::keys::TIMERS_V1, "0")
            .unwrap();
        assert!(!wanted(&app));
    }

    #[test]
    fn typed_original_snapshot_preserves_ages_and_off_control() {
        let snapshot = SelectionState::default().snapshot(500);
        let bytes = snapshot_frame(
            "TEST-epoch",
            4,
            1000,
            OverlayControl {
                enabled: false,
                revision: 2,
            },
            &snapshot,
            None,
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            value["augmentSelection"],
            serde_json::to_value(snapshot).unwrap()
        );
        assert_eq!(value["backendEpoch"], "TEST-epoch");
        assert_eq!(value["sequence"], 4);
        assert_eq!(
            value["overlayControl"],
            json!({"enabled":false,"revision":2})
        );
        assert_eq!(bytes.iter().filter(|b| **b == b'\n').count(), 1);
        assert!(value["minimapFrame"].is_null());
    }
    #[test]
    fn frame_cap_counts_utf8_and_final_lf() {
        let mut snapshot = SelectionState::default().snapshot(0);
        snapshot.champion_name = Some("ü".repeat(MAX_FRAME_BYTES));
        assert_eq!(
            snapshot_frame("TEST", 1, 0, OverlayControl::default(), &snapshot, None),
            Err("snapshot_too_large")
        );
    }
    #[test]
    fn minimap_cannot_extend_evidence_or_survive_off_on() {
        let bridge = NativeOverlayBridge::default();
        let control = OverlayControl::default();
        let (binding, frame) = sample(1000);
        let rect = binding.game_client_rect_px.clone();
        bridge.record(control, Some(binding), 1000);
        bridge.publish(control, frame.clone(), 1100).unwrap();
        assert!(bridge.frame(control, Some(&rect), 2199).is_some());
        assert!(bridge.publish(control, frame.clone(), 2200).is_err());
        assert!(bridge.frame(control, Some(&rect), 2200).is_none());
        let (binding, _) = sample(1000);
        bridge.record(control, Some(binding), 1000);
        bridge.invalidate();
        assert!(bridge
            .publish(
                OverlayControl {
                    enabled: true,
                    revision: 2
                },
                frame,
                1100
            )
            .is_err());
    }
    #[test]
    fn late_binding_and_invalid_markers_cannot_replace_current_frame() {
        let bridge = NativeOverlayBridge::default();
        let control = OverlayControl::default();
        let (binding, frame) = sample(1100);
        let rect = binding.game_client_rect_px.clone();
        bridge.record(control, Some(binding), 1100);
        bridge.publish(control, frame.clone(), 1150).unwrap();
        let (_, old) = sample(1000);
        assert!(bridge.publish(control, old, 1150).is_err());
        let mut invalid = frame.clone();
        invalid.markers[0].x_px = 0.0;
        assert!(bridge.publish(control, invalid, 1150).is_err());
        let mut invalid = frame;
        invalid.markers = vec![invalid.markers[0].clone(); 33];
        assert!(bridge.publish(control, invalid, 1150).is_err());
        assert_eq!(
            bridge
                .frame(control, Some(&rect), 1150)
                .unwrap()
                .evidence_binding
                .observed_at_unix_ms,
            1100
        );
        assert!(bridge.frame(control, None, 1150).is_none());
    }
    #[test]
    fn marker_boundary_rejects_extra_fields_enum_and_future_observations() {
        let (binding, _) = sample(1000);
        assert!(!binding.fresh(999));
        assert!(serde_json::from_value::<MinimapFrame>(
            json!({"evidenceBinding":binding,"markers":[],"html":"forbidden"})
        )
        .is_err());
        assert!(serde_json::from_value::<Marker>(json!({"xPx":1,"yPx":1,"text":"1:23","remainingSeconds":83,"source":"network","kind":"jungle"})).is_err());
    }
    #[test]
    fn dacl_and_epoch_are_narrow_and_versioned() {
        assert_eq!(
            security_sddl("S-1-5-21-1").unwrap(),
            "D:P(A;;GRGW;;;S-1-5-21-1)"
        );
        assert!(security_sddl("S-1-5);(A;;GA;;;WD)").is_err());
        let bridge = NativeOverlayBridge::default();
        assert_ne!(bridge.epoch, NativeOverlayBridge::default().epoch);
    }

    #[test]
    fn game_client_match_requires_known_equal_nonzero_pids() {
        for (client, game) in [
            (None, None),
            (None, Some(42)),
            (Some(42), None),
            (Some(42), Some(43)),
            (Some(0), Some(0)),
        ] {
            assert!(!game_client_matches(client, game));
        }
        assert!(game_client_matches(Some(42), Some(42)));
    }

    #[test]
    fn unmatched_peers_get_only_idle_without_reading_live_choices() {
        for (peer, game) in [
            (None, None),
            (Some(42), None),
            (None, Some(42)),
            (Some(42), Some(43)),
        ] {
            let (matched, selection) = selection_for_peer(
                peer,
                || game,
                || panic!("unmatched peer must not read live choices"),
            );
            assert!(!matched);
            assert_eq!(selection.phase, crate::augment_selection::Phase::Idle);
            assert!(selection.choices.is_empty() && selection.match_session_id.is_none());
        }
    }

    #[test]
    fn peer_delivery_preserves_original_snapshot_only_while_window_pid_matches() {
        use std::cell::Cell;
        let mut original = SelectionState::default().snapshot(0);
        original.champion_name = Some("TEST original".into());
        let (matched, unchanged) = selection_for_peer(Some(42), || Some(42), || original.clone());
        assert!(matched);
        assert_eq!(unchanged, original);
        let pid = Cell::new(42);
        let (matched, idle) = selection_for_peer(
            Some(42),
            || Some(pid.get()),
            || {
                pid.set(43);
                original
            },
        );
        assert!(!matched);
        assert!(idle.champion_name.is_none() && idle.choices.is_empty());
    }
    #[test]
    fn pair_is_read_under_control_guard() {
        let state = AppState::default();
        let (control, _) = coherent_snapshot(&state, || {
            assert!(state.overlay_control.try_lock().is_err());
            SelectionState::default().snapshot(0)
        });
        assert_eq!(control, OverlayControl::default());
    }

    #[test]
    fn live_request_from_before_off_on_cannot_restore_or_erase_new_evidence() {
        let bridge = NativeOverlayBridge::default();
        let state = AppState::default();
        let old_control = state.overlay_snapshot();
        let (old_binding, old_frame) = sample(1000);
        bridge.record_current(&state, old_control, Some(old_binding.clone()), 1000);
        bridge.invalidate();
        state.set_overlay_control(false);
        let current = state.set_overlay_control(true);
        bridge.record_current(&state, old_control, Some(old_binding.clone()), 1100);
        assert!(bridge.publish(current, old_frame, 1100).is_err());
        let (binding, frame) = sample(1100);
        let rect = binding.game_client_rect_px.clone();
        bridge.record_current(&state, current, Some(binding), 1100);
        bridge.publish(current, frame, 1150).unwrap();
        bridge.record_current(&state, old_control, Some(old_binding), 1150);
        assert_eq!(
            bridge
                .frame(current, Some(&rect), 1150)
                .unwrap()
                .evidence_binding
                .observed_at_unix_ms,
            1100
        );
    }
    #[tokio::test]
    async fn stalled_and_disconnected_readers_are_bounded() {
        let (mut write, read) = tokio::io::duplex(8);
        assert_eq!(
            write_frame(&mut write, &[0; 32], Duration::from_millis(30))
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        drop(read);
        assert!(
            write_frame(&mut write, b"next\n", Duration::from_millis(30))
                .await
                .is_err()
        );
    }
    #[tokio::test]
    async fn own_pipe_is_exclusive_outbound_and_reconnects() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        use tokio::net::windows::named_pipe::ClientOptions;
        let sid = current_user_sid().unwrap();
        let name = format!(
            r"\\.\pipe\LoLCompanion.NativeOverlay.Test.{}.{}",
            std::process::id(),
            unix_ms()
        );
        let mut server = create_server(&name, &sid).unwrap();
        assert!(create_server(&name, &sid).is_err());
        assert_eq!(
            ClientOptions::new().open(&name).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        for sequence in [1, 2] {
            let (connected, client) = tokio::time::timeout(Duration::from_secs(2), async {
                tokio::join!(server.connect(), async {
                    tokio::task::yield_now().await;
                    ClientOptions::new().write(false).open(&name)
                })
            })
            .await
            .unwrap();
            connected.unwrap();
            assert_eq!(client_pid(&server), Some(std::process::id()));
            let mut reader = BufReader::new(client.unwrap());
            let snapshot = SelectionState::default().snapshot(0);
            let bytes = snapshot_frame(
                "TEST",
                sequence,
                unix_ms(),
                OverlayControl::default(),
                &snapshot,
                None,
            )
            .unwrap();
            let mut line = String::new();
            let (sent, read) = tokio::join!(
                write_frame(&mut server, &bytes, Duration::from_millis(500)),
                reader.read_line(&mut line)
            );
            sent.unwrap();
            read.unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&line).unwrap()["sequence"],
                sequence
            );
            drop(reader);
            server.disconnect().unwrap();
        }
    }
}
