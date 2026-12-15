//! Scoreboard placement is learned on distinct key presses; only matching
//! detections are persisted. The held key, never capture, controls visibility.
use crate::{host::Handle, lock_ext::LockExt};
use companion_core::scoreboard::{RectPx, ScoreboardGeometry};
use companion_ipc::EventName;
use serde::Serialize;
use std::time::{Duration, Instant};

const CACHE_KEY: &str = "scoreboardGeometry_v1";
/// Same bound as the augment startup patch read: an unresponsive client must
/// not stall the fallback for long.
const LCU_PATCH_TIMEOUT: Duration = Duration::from_millis(800);
/// A failed or empty patch answer is retried no sooner than this later, so a
/// missing patch does not turn every live poll into an LCU request.
const PATCH_FALLBACK_RETRY: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct ProbeState {
    session: Option<String>,
    cache_key: Option<String>,
    patch: Option<String>,
    /// Patch reported by the LCU, used only while the live patch yields no
    /// cache key. Cleared together with the session, like every other field
    /// that a fresh `ProbeState` replaces.
    fallback_patch: Option<String>,
    patch_request_in_flight: bool,
    patch_last_attempt: Option<Instant>,
    scale: Option<u64>,
    geometry: Option<ScoreboardGeometry>,
    confirmed: bool,
    client: RectPx,
    key: String,
    enabled: bool,
    key_down: bool,
    busy: bool,
    failure_logged: bool,
    /// One slot per blocked reason, so a held or repeatedly pressed key
    /// reports each reason once per session instead of on every edge.
    blocked_logged: [bool; 3],
    generation: u64,
}

/// Outcome of a probe-key press. `Ignore` is everything that must stay
/// silent: key release, a held key, another key (filtered before `press`),
/// no game running, the panel disabled by the user, already confirmed, or
/// busy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    Start,
    Blocked(BlockedReason),
    Ignore,
}

/// Why a press cannot start a capture although the panel is enabled, not yet
/// confirmed and not busy. Each variant is logged at most once per session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockedReason {
    /// Which part of the cache key is missing; a part is `true` when missing.
    NoCacheKey {
        patch: bool,
        scale: bool,
        client: bool,
    },
    NoSession,
    OverlaysDisabled,
}

impl BlockedReason {
    fn slot(self) -> usize {
        match self {
            BlockedReason::NoCacheKey { .. } => 0,
            BlockedReason::NoSession => 1,
            BlockedReason::OverlaysDisabled => 2,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Payload<'a> {
    #[serde(flatten)]
    geometry: Option<&'a ScoreboardGeometry>,
    game_client_rect_px: RectPx,
    global_scale_milli: Option<u64>,
    cache_key: Option<&'a str>,
}

/// The `major.minor` series of a patch string, or `None` when it carries no
/// numeric major and minor. Anything past the minor is build detail.
fn normalized_patch(patch: &str) -> Option<String> {
    let mut parts = patch.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    Some(format!("{major}.{minor}"))
}

/// The live patch wins whenever it yields a series; the LCU fallback is used
/// only when the live patch is missing or has no `major.minor` series. Never
/// guess a patch from another source.
fn effective_patch(live: Option<&str>, fallback: Option<&str>) -> Option<String> {
    live.and_then(normalized_patch)
        .or_else(|| fallback.and_then(normalized_patch))
}

fn cache_key(client: RectPx, scale: u64, patch: &str) -> Option<String> {
    Some(format!(
        "{}x{}@{}@{}",
        client.width,
        client.height,
        scale,
        normalized_patch(patch)?
    ))
}

fn geometry_key(
    client: RectPx,
    scale: u64,
    live_patch: Option<&str>,
    fallback_patch: Option<&str>,
) -> Option<String> {
    let patch = effective_patch(live_patch, fallback_patch)?;
    cache_key(client, scale, &patch)
}

fn agrees(a: &ScoreboardGeometry, b: &ScoreboardGeometry) -> bool {
    let rect = |a: RectPx, b: RectPx| {
        a.x.abs_diff(b.x) <= 2
            && a.y.abs_diff(b.y) <= 2
            && a.width.abs_diff(b.width) <= 2
            && a.height.abs_diff(b.height) <= 2
    };
    a.client_width == b.client_width
        && a.client_height == b.client_height
        && rect(a.panel, b.panel)
        && a.header_separator_y.abs_diff(b.header_separator_y) <= 2
        && a.seam_x.abs_diff(b.seam_x) <= 2
        && a.rows
            .iter()
            .zip(&b.rows)
            .all(|(a, b)| a.y.abs_diff(b.y) <= 2 && a.height.abs_diff(b.height) <= 2)
}

impl ProbeState {
    /// Gate for one probe-key edge. The edge semantics are unchanged: the raw
    /// key state is recorded on every call, so a held key and a release never
    /// start a capture. No game running stays silent (the key poller also
    /// sees presses on the desktop); the remaining blocked reasons are
    /// checked outermost-first (session, master switch, cache key) so each
    /// reason stays reachable in the state where it is the actual cause
    /// instead of being masked by a downstream one.
    fn press(&mut self, down: bool, in_game: bool, overlays_enabled: bool) -> Gate {
        let was_down = std::mem::replace(&mut self.key_down, down);
        if !down || was_down || !self.enabled || self.confirmed || self.busy {
            return Gate::Ignore;
        }
        if !in_game {
            return Gate::Ignore;
        }
        if self.session.is_none() {
            return Gate::Blocked(BlockedReason::NoSession);
        }
        if !overlays_enabled {
            return Gate::Blocked(BlockedReason::OverlaysDisabled);
        }
        if self.cache_key.is_none() {
            return Gate::Blocked(BlockedReason::NoCacheKey {
                patch: effective_patch(self.patch.as_deref(), self.fallback_patch.as_deref())
                    .is_none(),
                scale: self.scale.is_none(),
                client: self.client.width == 0 || self.client.height == 0,
            });
        }
        Gate::Start
    }

    /// Claims the one log line for a blocked reason in this session. Returns
    /// `false` when the reason was already reported, so repeated presses stay
    /// silent.
    fn take_blocked_log(&mut self, reason: BlockedReason) -> bool {
        let slot = &mut self.blocked_logged[reason.slot()];
        let already = *slot;
        *slot = true;
        !already
    }

    /// Replaces the state for a new session (or none, at game end), keeping
    /// the generation monotonic so in-flight captures from before drop out.
    fn restart(&mut self, session: Option<String>) {
        let generation = self.generation.wrapping_add(1);
        *self = ProbeState {
            session,
            generation,
            ..ProbeState::default()
        };
    }

    /// Clears every "already logged" memory. Called wherever the capture
    /// failure flag resets today (new geometry key), so a later press in the
    /// new context can be reported again; a new session resets both by
    /// replacing the whole state.
    fn reset_failure_logs(&mut self) {
        self.failure_logged = false;
        self.blocked_logged = [false; 3];
    }

    /// Claims the single in-flight fallback request and returns the session
    /// it belongs to. No claim while a request runs, while an effective patch
    /// already exists, or within the retry interval after the last attempt.
    fn claim_patch_fallback(&mut self, now: Instant) -> Option<String> {
        if self.patch_request_in_flight {
            return None;
        }
        if effective_patch(self.patch.as_deref(), self.fallback_patch.as_deref()).is_some() {
            return None;
        }
        if let Some(attempted_at) = self.patch_last_attempt {
            if now.saturating_duration_since(attempted_at) < PATCH_FALLBACK_RETRY {
                return None;
            }
        }
        let session = self.session.clone()?;
        self.patch_request_in_flight = true;
        self.patch_last_attempt = Some(now);
        Some(session)
    }

    /// Applies a fallback answer only to the session that asked for it. A
    /// result for a superseded session is dropped without touching the
    /// current state, whose in-flight flag may belong to a newer request.
    /// Returns `true` when a usable patch was stored.
    fn apply_fallback_result(&mut self, session: &str, patch: Option<String>) -> bool {
        if self.session.as_deref() != Some(session) {
            return false;
        }
        self.patch_request_in_flight = false;
        match patch.as_deref().and_then(normalized_patch) {
            Some(patch) => {
                self.fallback_patch = Some(patch);
                true
            }
            None => false,
        }
    }

    fn learn(&mut self, geometry: ScoreboardGeometry) -> bool {
        self.confirmed = self
            .geometry
            .as_ref()
            .is_some_and(|previous| agrees(previous, &geometry));
        self.geometry = Some(geometry);
        self.confirmed
    }
}

fn parse_geometry_map(
    text: &str,
) -> Option<std::collections::BTreeMap<String, ScoreboardGeometry>> {
    serde_json::from_str(text).ok()
}

fn stored(app: &Handle, key: &str) -> Result<Option<String>, String> {
    app.backend().storage.raw_app_value(key)
}

pub(crate) fn on_game_end(app: &Handle) {
    {
        let mut state = app.backend().state.scoreboard.lock_recover();
        if state.session.is_none() && state.geometry.is_none() {
            return;
        }
        state.restart(None);
    }
    publish(app);
}

/// The host reports `itemDiffEnabled: false` while no consumer of the learned
/// placement exists (the item-difference panel is off or masked for this
/// profile and mode). An absent field keeps the unconditional behavior.
fn consumer_off(context: &serde_json::Value) -> bool {
    context["itemDiffEnabled"].as_bool() == Some(false)
}

/// Live updates reuse the HUD metadata already read for this poll.
pub(crate) fn on_live(app: &Handle, context: &serde_json::Value) {
    if consumer_off(context) {
        // No consumer: drop the learned placement once (the cleared state is
        // published like a game end) and then do no storage read, patch
        // request or publish per poll. The next poll with a consumer starts a
        // fresh session from the stored cache.
        on_game_end(app);
        return;
    }
    let session = context["sessionKey"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("generation:{}", context["contextGeneration"]));
    let changed = {
        let mut state = app.backend().state.scoreboard.lock_recover();
        let changed = state.session.as_ref() != Some(&session);
        if changed {
            state.restart(Some(session));
        }
        state.patch = context["gamePatch"].as_str().map(str::to_owned);
        changed
    };
    if changed {
        refresh_preferences(app);
    }
    if refresh_geometry(app, &context["hud"]) || changed {
        publish(app);
    }
    maybe_request_patch_fallback(app);
}

/// Asks the LCU for the game patch when the live context brought none that
/// yields a cache key. Runs on the runtime instead of blocking this poll,
/// at most one request at a time and only while a session and an LCU
/// connection exist. The session captured at claim time drops a late answer
/// that arrives for a superseded session.
fn maybe_request_patch_fallback(app: &Handle) {
    let session = {
        let mut state = app.backend().state.scoreboard.lock_recover();
        // Without HUD metadata no cache key can form even with a patch, so
        // nothing consumes the answer: no request until the host supplies it.
        if state.scale.is_none() || state.client.width == 0 || state.client.height == 0 {
            return;
        }
        state.claim_patch_fallback(Instant::now())
    };
    let Some(session) = session else {
        return;
    };
    let lcu = app.backend().state.current_lcu.lock_recover().clone();
    let Some(lcu) = lcu else {
        // No client to ask yet: release the claim without starting the retry
        // interval, so the next live poll can ask as soon as one connects.
        let mut state = app.backend().state.scoreboard.lock_recover();
        if state.session.as_deref() == Some(session.as_str()) {
            state.patch_request_in_flight = false;
            state.patch_last_attempt = None;
        }
        return;
    };
    let worker = app.clone();
    app.runtime().spawn(async move {
        // The read-only endpoint and the fixed timeout mirror the augment
        // startup patch read; an unresponsive client ends in `None` here
        // instead of blocking the live poll.
        let patch = tokio::time::timeout(
            LCU_PATCH_TIMEOUT,
            crate::lcu_client::lcu_get(&lcu, "/lol-patch/v1/game-version"),
        )
        .await
        .ok()
        .flatten()
        .as_ref()
        .and_then(crate::augment_selection::reported_game_patch);
        let applied = {
            let mut state = worker.backend().state.scoreboard.lock_recover();
            state.apply_fallback_result(&session, patch)
        };
        if applied {
            // Refresh and publish exactly like a changed live context: the
            // next geometry lookup then sees the completed cache key.
            refresh_geometry(
                &worker,
                &worker.minimap_hud().unwrap_or(serde_json::Value::Null),
            );
            publish(&worker);
        }
    });
}

fn refresh_preferences(app: &Handle) {
    let hold = stored(app, companion_core::prefs::keys::OVERLAY_HOLD_V1)
        .ok()
        .flatten();
    let hold = companion_core::overlay_cards::hold::HoldDoc::read(hold.as_deref())
        .0
        .config("itemdiff");
    // The overlay's canonical default-on switch is enabled unless the stored
    // value is "0"; the probe must read it the same way, or "false" would
    // disable geometry learning for a panel the overlay shows as enabled.
    let enabled = companion_core::overlay_cards::registry::read_switch(
        stored(app, companion_core::prefs::keys::ITEMDIFF_V1)
            .ok()
            .flatten()
            .as_deref(),
        true,
    );
    let mut state = app.backend().state.scoreboard.lock_recover();
    state.key = hold.key;
    state.enabled = enabled;
}

fn refresh_geometry(app: &Handle, hud: &serde_json::Value) -> bool {
    let scale = hud["globalScaleMilli"].as_u64();
    let client = serde_json::from_value::<RectPx>(hud["gameClientRectPx"].clone()).ok();
    let mut state = app.backend().state.scoreboard.lock_recover();
    let key = client.zip(scale).and_then(|(client, scale)| {
        geometry_key(
            client,
            scale,
            state.patch.as_deref(),
            state.fallback_patch.as_deref(),
        )
    });
    // A missing client rect reads as the default rect the state stores below,
    // so repeated HUD-less polls (loading/idle) report no change instead of
    // churn: the cleared state is reached once, through the key transition.
    let changed = state.cache_key != key
        || state.scale != scale
        || client.unwrap_or_default() != state.client;
    if state.cache_key != key || state.scale != scale {
        state.generation = state.generation.wrapping_add(1);
        state.geometry = key
            .as_ref()
            .and_then(|key| {
                stored(app, CACHE_KEY)
                    .ok()
                    .flatten()
                    .and_then(|text| parse_geometry_map(&text))
                    .and_then(|mut entries| entries.remove(key))
            })
            .filter(|g| {
                client.is_some_and(|client| {
                    (g.client_width, g.client_height) == (client.width, client.height)
                })
            });
        state.confirmed = state.geometry.is_some();
        state.cache_key = key;
        state.busy = false;
        state.reset_failure_logs();
    }
    state.client = client.unwrap_or_default();
    state.scale = scale;
    changed
}

fn publish(app: &Handle) {
    let (geometry, client, scale, key) = {
        let state = app.backend().state.scoreboard.lock_recover();
        (
            state.geometry.clone(),
            state.client,
            state.scale,
            state.cache_key.clone(),
        )
    };
    let _ = app.backend().events.publish_sync(
        EventName::ScoreboardGeometry,
        Payload {
            geometry: geometry.as_ref(),
            game_client_rect_px: client,
            global_scale_milli: scale,
            cache_key: key.as_deref(),
        },
    );
}

pub(crate) fn replay(app: &Handle) {
    let in_session = app
        .backend()
        .state
        .scoreboard
        .lock_recover()
        .session
        .is_some();
    // Outside a game there is no placement to hand over; the game end already
    // published the cleared state, so a replay must not add an empty event.
    if !in_session {
        return;
    }
    refresh_geometry(app, &app.minimap_hud().unwrap_or(serde_json::Value::Null));
    publish(app);
}

#[cfg(windows)]
pub(crate) fn on_key(app: &Handle, key: &str, down: bool) {
    if app
        .backend()
        .state
        .scoreboard
        .lock_recover()
        .session
        .is_none()
    {
        return;
    }
    refresh_preferences(app);
    // `(generation, log_line)`: a start carries its generation, a blocked
    // press that still owes its one log line carries the finished line, and
    // `(None, None)` is a blocked press that stays silent. The line is built
    // under the lock but emitted after it is dropped.
    let (generation, log_line) = {
        let mut state = app.backend().state.scoreboard.lock_recover();
        if crate::hold_keys::key_name_to_vk(&state.key) != crate::hold_keys::key_name_to_vk(key) {
            return;
        }
        let in_game = crate::game_watcher::in_game(app.backend().state);
        let overlays_enabled = app.backend().state.overlays_enabled();
        match state.press(down, in_game, overlays_enabled) {
            Gate::Ignore => return,
            Gate::Start => {
                state.busy = true;
                (Some(state.generation), None)
            }
            Gate::Blocked(reason) => {
                let line = state.take_blocked_log(reason).then(|| {
                    let (grund, fehlt) = match reason {
                        BlockedReason::NoCacheKey {
                            patch,
                            scale,
                            client,
                        } => {
                            let mut missing = Vec::new();
                            if patch {
                                missing.push("Patch");
                            }
                            if scale {
                                missing.push("HUD-Skalierung");
                            }
                            if client {
                                missing.push("Client-Rechteck");
                            }
                            ("kein-cache-key", format!(" fehlt={}", missing.join(",")))
                        }
                        BlockedReason::NoSession => ("keine-sitzung", String::new()),
                        BlockedReason::OverlaysDisabled => ("overlays-deaktiviert", String::new()),
                    };
                    let patch =
                        effective_patch(state.patch.as_deref(), state.fallback_patch.as_deref())
                            .or_else(|| state.patch.clone())
                            .or_else(|| state.fallback_patch.clone())
                            .unwrap_or_else(|| "-".to_string());
                    let scale = state
                        .scale
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "-".to_string());
                    let session = state.session.clone().unwrap_or_else(|| "-".to_string());
                    format!(
                        "Scoreboard-Erkennung übersprungen grund={grund}{fehlt} \
                         patch={patch} massstab={scale} \
                         client={}x{} sitzung={session}",
                        state.client.width, state.client.height
                    )
                });
                (None, line)
            }
        }
    };
    let Some(generation) = generation else {
        if let Some(line) = log_line {
            tracing::warn!("{line}");
        }
        return;
    };
    let worker = app.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("scoreboard-probe".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            finish(&worker, generation, capture(&worker, generation));
        })
    {
        finish(app, generation, Err(error.to_string()));
    }
}

#[cfg(windows)]
fn capture(app: &Handle, generation: u64) -> Result<ScoreboardGeometry, String> {
    use crate::augment_capture::{self, Capture, CaptureDevice, WinRt};
    use crate::augment_vision::Rect;
    let _winrt = WinRt::init()?;
    augment_capture::per_monitor_dpi_thread();
    let (window, geometry) = augment_capture::locate()?;
    let config_path = crate::game_config::cached_lol_config_path().map_err(|e| e.to_string())?;
    let scale = crate::game_config::parse_game_config(&config_path)
        .map_err(|e| e.to_string())?
        .global_scale_milli
        .ok_or("GlobalScale fehlt")?;
    let valid = || {
        let state = app.backend().state.scoreboard.lock_recover();
        let held = app.backend().state.hold.lock_recover();
        state.generation == generation
            && state.scale == Some(u64::from(scale))
            && state.enabled
            && app.backend().state.overlays_enabled()
            && crate::game_watcher::in_game(app.backend().state)
            && held.keys.iter().zip(&held.down).any(|((_, vk), down)| {
                Some(*vk) == crate::hold_keys::key_name_to_vk(&state.key) && *down
            })
            && geometry.client.width == state.client.width
            && geometry.client.height == state.client.height
    };
    if !valid() {
        return Err("Taste, Sitzung oder Geometrie geändert".into());
    }
    let mut capture = Capture::start_with(&mut CaptureDevice::default(), window, geometry)?;
    let region = Rect {
        x: geometry.client.x - geometry.frame.x,
        y: geometry.client.y - geometry.frame.y,
        width: geometry.client.width,
        height: geometry.client.height,
    };
    let mut pixels = Vec::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    loop {
        if !valid() {
            return Err("Taste, Sitzung oder Geometrie geändert".into());
        }
        if capture.latest(region, &mut pixels)? {
            break;
        }
        if std::time::Instant::now() >= deadline {
            return Err("kein frischer Frame".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    companion_core::scoreboard::detect(
        &pixels,
        region.width,
        region.height,
        region.width as usize * 4,
    )
    .ok_or_else(|| "keine konsistenten Scoreboard-Rahmen".into())
}

#[cfg(windows)]
fn finish(app: &Handle, generation: u64, result: Result<ScoreboardGeometry, String>) {
    let (confirmed_entry, should_publish) = {
        let mut state = app.backend().state.scoreboard.lock_recover();
        if state.generation != generation {
            return;
        }
        state.busy = false;
        match result {
            Ok(geometry) => {
                let confirmed = state.learn(geometry);
                (
                    if confirmed {
                        state.cache_key.clone().zip(state.geometry.clone())
                    } else {
                        None
                    },
                    true,
                )
            }
            Err(error) => {
                if !state.failure_logged {
                    tracing::warn!("Scoreboard-Erkennung fehlgeschlagen grund={error}");
                    state.failure_logged = true;
                }
                (None, false)
            }
        }
    };
    if should_publish {
        if let Some((key, geometry)) = confirmed_entry {
            match merge_geometry(stored(app, CACHE_KEY), &key, &geometry) {
                Ok((text, replaced_unreadable)) => {
                    if replaced_unreadable {
                        tracing::warn!(
                            "Scoreboard-Geometrie ersetzt schluessel={key} \
                             grund=gespeicherter-text-nicht-lesbar"
                        );
                    }
                    match app
                        .backend()
                        .storage
                        .set_owned(app.backend().events, CACHE_KEY, &text)
                    {
                        Ok(()) => {
                            tracing::info!("Scoreboard-Geometrie gespeichert schluessel={key}")
                        }
                        Err(error) => {
                            tracing::warn!("Scoreboard-Geometrie nicht gespeichert grund={error}")
                        }
                    }
                }
                Err(error) => {
                    // The unread map must not be overwritten with only the new
                    // entry: that would delete every other stored placement.
                    // The confirmed geometry stays in memory and is published
                    // below, so the panel still works for this session.
                    tracing::warn!(
                        "Scoreboard-Geometrie nicht gespeichert schluessel={key} grund={error}"
                    );
                }
            }
        }
        publish(app);
    }
}

/// Merges one confirmed geometry into the stored placements. A storage read
/// error is returned as-is so the caller writes nothing; a missing row starts
/// an empty map; stored text that does not parse is unreadable here and for
/// `refresh_geometry`, so it is replaced by the single new entry and reported
/// through the second return value.
fn merge_geometry(
    stored_result: Result<Option<String>, String>,
    key: &str,
    geometry: &ScoreboardGeometry,
) -> Result<(String, bool), String> {
    let mut replaced_unreadable = false;
    let mut entries = match stored_result? {
        None => std::collections::BTreeMap::new(),
        Some(text) => match parse_geometry_map(&text) {
            Some(entries) => entries,
            None => {
                replaced_unreadable = true;
                std::collections::BTreeMap::new()
            }
        },
    };
    entries.insert(key.to_owned(), geometry.clone());
    let text = serde_json::to_string(&entries).map_err(|error| error.to_string())?;
    Ok((text, replaced_unreadable))
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::scoreboard::RowBand;

    fn board() -> ScoreboardGeometry {
        ScoreboardGeometry {
            client_width: 2560,
            client_height: 1440,
            panel: RectPx {
                x: 508,
                y: 316,
                width: 1540,
                height: 614,
            },
            header_separator_y: 406,
            seam_x: 1278,
            rows: std::array::from_fn(|i| RowBand {
                y: 413 + i as i32 * 101,
                height: 101,
            }),
        }
    }

    #[test]
    fn scoreboard_cache_is_bound_to_size_scale_and_major_minor_patch() {
        let client = RectPx {
            width: 2560,
            height: 1440,
            ..Default::default()
        };
        assert_eq!(
            cache_key(client, 550, "15.24.123.456"),
            Some("2560x1440@550@15.24".into())
        );
        assert_ne!(
            cache_key(client, 550, "15.24"),
            cache_key(client, 550, "16.1")
        );
        assert_ne!(
            cache_key(client, 550, "15.24"),
            cache_key(client, 600, "15.24")
        );
        assert_ne!(
            cache_key(client, 550, "15.24"),
            cache_key(
                RectPx {
                    width: 1920,
                    ..client
                },
                550,
                "15.24"
            )
        );
        assert_eq!(cache_key(client, 550, "15"), None);
        assert_eq!(cache_key(client, 550, "unknown"), None);
    }

    #[test]
    fn scoreboard_persistence_requires_matching_detections_and_restarts_on_disagreement() {
        let mut state = ProbeState::default();
        let first = board();
        assert!(!state.learn(first.clone()));
        assert_eq!(state.geometry, Some(first.clone()));
        let mut shifted = first.clone();
        shifted.panel.x += 3;
        assert!(!state.learn(shifted.clone()));
        assert_eq!(state.geometry, Some(shifted.clone()));
        shifted.panel.x += 2;
        assert!(state.learn(shifted));
        let mut changed_row = first;
        changed_row.rows[4].y += 3;
        assert!(!state.learn(changed_row));
    }

    #[test]
    fn scoreboard_confirmation_cannot_reuse_a_held_key_or_busy_press() {
        let mut state = ProbeState {
            enabled: true,
            cache_key: Some("2560x1440@550@15.24".into()),
            session: Some("game".into()),
            ..Default::default()
        };
        assert_eq!(state.press(true, true, true), Gate::Start);
        assert!(!state.learn(board()));
        assert_eq!(state.press(true, true, true), Gate::Ignore);
        assert_eq!(state.press(false, true, true), Gate::Ignore);
        state.busy = true;
        assert_eq!(state.press(true, true, true), Gate::Ignore);
        state.busy = false;
        assert_eq!(state.press(true, true, true), Gate::Ignore);
        assert_eq!(state.press(false, true, true), Gate::Ignore);
        assert_eq!(state.press(true, true, true), Gate::Start);
        assert!(state.learn(board()));
        assert_eq!(state.press(false, true, true), Gate::Ignore);
        assert_eq!(state.press(true, true, true), Gate::Ignore);
    }

    #[tokio::test]
    async fn repeated_game_ends_publish_only_one_cleared_geometry() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let seen = crate::host::fake::wire_shell(&app);
        {
            let mut state = app.backend().state.scoreboard.lock_recover();
            state.session = Some("fixture-game".into());
            state.geometry = Some(board());
        }
        for _ in 0..3 {
            on_game_end(&app);
        }
        crate::host::fake::settle().await;
        let published: Vec<serde_json::Value> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|delivery| delivery.name == EventName::ScoreboardGeometry)
            .map(|delivery| serde_json::from_str(&delivery.payload).unwrap())
            .collect();
        assert_eq!(published.len(), 1, "one clear per game end");
        assert!(published[0].get("clientWidth").is_none());
        assert!(published[0]["cacheKey"].is_null());
        assert_eq!(app.backend().state.scoreboard.lock_recover().generation, 1);
    }

    #[tokio::test]
    async fn a_missing_hud_resets_once_and_then_stays_quiet() {
        // Loading/idle polls carry no gameClientRectPx for a whole session.
        // The first such poll clears the learned geometry and bumps the
        // generation once; every following poll must change nothing, or
        // on_live republishes a cleared payload per poll.
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        {
            let mut state = app.backend().state.scoreboard.lock_recover();
            state.session = Some("fixture-game".into());
            state.cache_key = Some("2560x1440@550@15.24".into());
            state.geometry = Some(board());
        }
        let hud = serde_json::json!({});
        assert!(refresh_geometry(&app, &hud), "the transition clears once");
        {
            let state = app.backend().state.scoreboard.lock_recover();
            assert_eq!(state.generation, 1);
            assert!(state.geometry.is_none());
        }
        assert!(
            !refresh_geometry(&app, &hud),
            "a repeated missing-HUD poll changes nothing"
        );
        assert_eq!(
            app.backend().state.scoreboard.lock_recover().generation,
            1,
            "no generation churn while the HUD stays missing"
        );
    }

    #[test]
    fn scoreboard_unknown_payload_explicitly_clears_previous_geometry() {
        let payload = serde_json::to_value(Payload {
            geometry: None,
            game_client_rect_px: RectPx::default(),
            global_scale_milli: None,
            cache_key: None,
        })
        .expect("payload");
        assert!(payload.get("clientWidth").is_none());
        assert!(payload["globalScaleMilli"].is_null());
        assert!(payload["cacheKey"].is_null());
    }

    fn live_context(extra: serde_json::Value) -> serde_json::Value {
        let mut context = serde_json::json!({
            "sessionKey": "game-1", "gamePatch": "15.24.1",
            "hud": {"gameClientRectPx": {"x":0,"y":0,"width":2560,"height":1440},
                    "globalScaleMilli": 550}
        });
        if let (Some(target), Some(extra)) = (context.as_object_mut(), extra.as_object()) {
            target.extend(extra.clone());
        }
        context
    }

    fn scoreboard_events(seen: &crate::host::fake::Deliveries) -> Vec<serde_json::Value> {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|delivery| delivery.name == EventName::ScoreboardGeometry)
            .map(|delivery| serde_json::from_str(&delivery.payload).unwrap())
            .collect()
    }

    #[tokio::test]
    async fn a_missing_consumer_stops_the_probe_once_and_a_returning_one_restarts_it() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        app.backend().storage.initialize_in_memory().unwrap();
        let seen = crate::host::fake::wire_shell(&app);
        // Positive control: without the field the session starts and publishes.
        on_live(&app, &live_context(serde_json::json!({})));
        crate::host::fake::settle().await;
        assert_eq!(
            app.backend()
                .state
                .scoreboard
                .lock_recover()
                .session
                .as_deref(),
            Some("game-1")
        );
        let started = scoreboard_events(&seen).len();
        assert!(started >= 1, "the running consumer gets its placement");
        // The consumer goes away: one cleared event, then silence.
        let off = live_context(serde_json::json!({"itemDiffEnabled": false}));
        for _ in 0..3 {
            on_live(&app, &off);
        }
        crate::host::fake::settle().await;
        let events = scoreboard_events(&seen);
        assert_eq!(events.len(), started + 1, "one clear, no per-poll publish");
        assert!(events.last().unwrap()["cacheKey"].is_null());
        {
            let state = app.backend().state.scoreboard.lock_recover();
            assert!(state.session.is_none() && state.geometry.is_none());
            assert!(!state.patch_request_in_flight);
        }
        // Quick reactivation: the next poll with a consumer starts again.
        on_live(
            &app,
            &live_context(serde_json::json!({"itemDiffEnabled": true})),
        );
        crate::host::fake::settle().await;
        assert_eq!(
            app.backend()
                .state
                .scoreboard
                .lock_recover()
                .session
                .as_deref(),
            Some("game-1")
        );
        assert!(scoreboard_events(&seen).len() > started + 1);
    }

    #[tokio::test]
    async fn the_patch_fallback_asks_the_client_only_when_a_key_could_form() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        *app.backend().state.current_lcu.lock_recover() = Some(crate::state::Lcu {
            port: 1,
            token: "synthetic".into(),
        });
        {
            let mut state = app.backend().state.scoreboard.lock_recover();
            state.session = Some("game-1".into());
        }
        // No HUD scale or client rectangle: a patch would not complete a key.
        maybe_request_patch_fallback(&app);
        assert!(
            !app.backend()
                .state
                .scoreboard
                .lock_recover()
                .patch_request_in_flight
        );
        // Positive control: with the HUD data the request is claimed.
        {
            let mut state = app.backend().state.scoreboard.lock_recover();
            state.scale = Some(550);
            state.client = RectPx {
                width: 2560,
                height: 1440,
                ..Default::default()
            };
        }
        maybe_request_patch_fallback(&app);
        assert!(
            app.backend()
                .state
                .scoreboard
                .lock_recover()
                .patch_request_in_flight
        );
    }

    fn ready_probe() -> ProbeState {
        ProbeState {
            enabled: true,
            cache_key: Some("2560x1440@550@15.24".into()),
            session: Some("game".into()),
            patch: Some("15.24.1".into()),
            scale: Some(550),
            client: RectPx {
                width: 2560,
                height: 1440,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn gate_blocks_each_missing_precondition_with_its_reason() {
        let mut state = ready_probe();
        state.session = None;
        assert_eq!(
            state.press(true, true, true),
            Gate::Blocked(BlockedReason::NoSession)
        );

        let mut state = ready_probe();
        assert_eq!(
            state.press(true, true, false),
            Gate::Blocked(BlockedReason::OverlaysDisabled)
        );

        let mut state = ready_probe();
        state.cache_key = None;
        state.patch = None;
        assert_eq!(
            state.press(true, true, true),
            Gate::Blocked(BlockedReason::NoCacheKey {
                patch: true,
                scale: false,
                client: false
            })
        );

        let mut state = ready_probe();
        state.cache_key = None;
        state.scale = None;
        assert_eq!(
            state.press(true, true, true),
            Gate::Blocked(BlockedReason::NoCacheKey {
                patch: false,
                scale: true,
                client: false
            })
        );

        let mut state = ready_probe();
        state.cache_key = None;
        state.client = RectPx::default();
        assert_eq!(
            state.press(true, true, true),
            Gate::Blocked(BlockedReason::NoCacheKey {
                patch: false,
                scale: false,
                client: true
            })
        );

        let mut state = ready_probe();
        state.cache_key = None;
        state.patch = None;
        state.scale = None;
        state.client = RectPx::default();
        assert_eq!(
            state.press(true, true, true),
            Gate::Blocked(BlockedReason::NoCacheKey {
                patch: true,
                scale: true,
                client: true
            })
        );
    }

    #[test]
    fn gate_counts_invalid_live_patch_as_missing_but_accepts_the_fallback() {
        let mut state = ready_probe();
        state.cache_key = None;
        state.patch = Some("unknown".into());
        assert_eq!(
            state.press(true, true, true),
            Gate::Blocked(BlockedReason::NoCacheKey {
                patch: true,
                scale: false,
                client: false
            })
        );

        let mut state = ready_probe();
        state.cache_key = None;
        state.patch = Some("15".into());
        state.fallback_patch = Some("16.1.0".into());
        state.scale = None;
        assert_eq!(
            state.press(true, true, true),
            Gate::Blocked(BlockedReason::NoCacheKey {
                patch: false,
                scale: true,
                client: false
            })
        );
    }

    #[test]
    fn gate_ignores_presses_that_must_stay_silent() {
        let mut state = ready_probe();
        assert_eq!(state.press(false, true, true), Gate::Ignore);
        assert_eq!(state.press(true, true, true), Gate::Start);
        assert_eq!(state.press(true, true, true), Gate::Ignore);

        let mut state = ready_probe();
        state.enabled = false;
        state.cache_key = None;
        assert_eq!(state.press(true, false, false), Gate::Ignore);

        let mut state = ready_probe();
        state.confirmed = true;
        state.cache_key = None;
        assert_eq!(state.press(true, false, false), Gate::Ignore);

        let mut state = ready_probe();
        state.busy = true;
        state.cache_key = None;
        assert_eq!(state.press(true, false, false), Gate::Ignore);

        // A fresh key-down outside a game (on the desktop) is ignored and
        // claims no blocked-reason log line.
        let mut state = ready_probe();
        assert_eq!(state.press(true, false, true), Gate::Ignore);
        assert_eq!(state.blocked_logged, [false; 3]);
    }

    #[test]
    fn blocked_reason_is_reported_once_per_session_until_the_logs_reset() {
        let mut state = ready_probe();
        state.cache_key = None;
        state.patch = None;
        let reason = BlockedReason::NoCacheKey {
            patch: true,
            scale: false,
            client: false,
        };
        assert_eq!(state.press(true, true, true), Gate::Blocked(reason));
        assert!(state.take_blocked_log(reason));
        assert!(!state.take_blocked_log(reason));
        assert!(state.take_blocked_log(BlockedReason::NoSession));

        state.failure_logged = true;
        state.reset_failure_logs();
        assert!(!state.failure_logged);
        assert!(state.take_blocked_log(reason));
        assert!(state.take_blocked_log(BlockedReason::NoSession));
    }

    #[test]
    fn live_patch_wins_over_the_fallback_for_the_geometry_key() {
        let client = RectPx {
            width: 2560,
            height: 1440,
            ..Default::default()
        };
        assert_eq!(
            geometry_key(client, 550, Some("15.24.123"), Some("16.1.0")),
            Some("2560x1440@550@15.24".into())
        );
    }

    #[test]
    fn fallback_patch_is_used_when_the_live_patch_is_missing_or_not_major_minor() {
        let client = RectPx {
            width: 2560,
            height: 1440,
            ..Default::default()
        };
        assert_eq!(
            geometry_key(client, 550, None, Some("16.1.0")),
            Some("2560x1440@550@16.1".into())
        );
        assert_eq!(
            geometry_key(client, 550, Some("unknown"), Some("16.1")),
            Some("2560x1440@550@16.1".into())
        );
        assert_eq!(
            geometry_key(client, 550, Some("15"), Some("16.1.9")),
            Some("2560x1440@550@16.1".into())
        );
    }

    #[test]
    fn no_geometry_key_without_a_patch_with_major_and_minor() {
        let client = RectPx {
            width: 2560,
            height: 1440,
            ..Default::default()
        };
        assert_eq!(geometry_key(client, 550, None, None), None);
        assert_eq!(geometry_key(client, 550, Some("15"), None), None);
        assert_eq!(
            geometry_key(client, 550, Some("unknown"), Some("also-bad")),
            None
        );
    }

    #[test]
    fn patch_fallback_claim_is_single_flight_and_cools_down_for_thirty_seconds() {
        let mut state = ProbeState {
            session: Some("game".into()),
            ..Default::default()
        };
        let now = Instant::now();
        assert_eq!(state.claim_patch_fallback(now), Some("game".into()));
        assert!(state.patch_request_in_flight);
        assert_eq!(state.claim_patch_fallback(now), None);

        assert!(!state.apply_fallback_result("game", None));
        assert!(!state.patch_request_in_flight);
        assert_eq!(
            state.claim_patch_fallback(now + Duration::from_secs(29)),
            None
        );
        assert_eq!(
            state.claim_patch_fallback(now + Duration::from_secs(30)),
            Some("game".into())
        );
    }

    #[test]
    fn patch_fallback_is_not_claimed_when_a_patch_already_yields_a_key() {
        let now = Instant::now();
        let mut state = ProbeState {
            session: Some("game".into()),
            patch: Some("15.24.1".into()),
            ..Default::default()
        };
        assert_eq!(state.claim_patch_fallback(now), None);

        let mut state = ProbeState {
            session: Some("game".into()),
            patch: Some("unknown".into()),
            fallback_patch: Some("16.1".into()),
            ..Default::default()
        };
        assert_eq!(state.claim_patch_fallback(now), None);
    }

    #[test]
    fn stale_patch_fallback_result_is_dropped_without_touching_the_current_session() {
        let mut state = ProbeState {
            session: Some("new-game".into()),
            patch_request_in_flight: true,
            ..Default::default()
        };
        assert!(!state.apply_fallback_result("old-game", Some("15.24".into())));
        assert_eq!(state.fallback_patch, None);
        assert!(state.patch_request_in_flight);
    }

    #[test]
    fn patch_fallback_result_applies_to_the_matching_session() {
        let mut state = ProbeState {
            session: Some("game".into()),
            patch_request_in_flight: true,
            ..Default::default()
        };
        assert!(state.apply_fallback_result("game", Some("15.24.713".into())));
        assert_eq!(state.fallback_patch, Some("15.24".into()));
        assert!(!state.patch_request_in_flight);
    }

    fn stored_text(entries: &[(&str, ScoreboardGeometry)]) -> String {
        let map: std::collections::BTreeMap<String, ScoreboardGeometry> = entries
            .iter()
            .map(|(key, geometry)| ((*key).to_string(), geometry.clone()))
            .collect();
        serde_json::to_string(&map).expect("stored fixture")
    }

    fn merged_entries(text: &str) -> std::collections::BTreeMap<String, ScoreboardGeometry> {
        serde_json::from_str(text).expect("merged text parses")
    }

    #[test]
    fn merge_geometry_starts_from_an_empty_map_without_a_stored_row() {
        let (text, replaced) =
            merge_geometry(Ok(None), "2560x1440@550@15.24", &board()).expect("merged");
        assert!(!replaced);
        let entries = merged_entries(&text);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries.get("2560x1440@550@15.24"), Some(&board()));
    }

    #[test]
    fn merge_geometry_keeps_existing_other_entries() {
        let mut other = board();
        other.panel.x += 40;
        let stored = stored_text(&[("1920x1080@550@15.24", other.clone())]);
        let (text, replaced) =
            merge_geometry(Ok(Some(stored)), "2560x1440@550@15.24", &board()).expect("merged");
        assert!(!replaced);
        let entries = merged_entries(&text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries.get("1920x1080@550@15.24"), Some(&other));
        assert_eq!(entries.get("2560x1440@550@15.24"), Some(&board()));
    }

    #[test]
    fn merge_geometry_fails_on_a_storage_read_error() {
        assert_eq!(
            merge_geometry(Err("db down".into()), "2560x1440@550@15.24", &board()),
            Err("db down".to_string())
        );
    }

    #[tokio::test]
    async fn itemdiff_false_enables_the_probe_like_the_overlay_switch() {
        // The canonical default-on switch reads enabled unless the stored
        // value is "0"; the probe must agree, so "false" does not disable
        // geometry learning for a panel the overlay shows as enabled.
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        app.backend().storage.initialize_in_memory().unwrap();
        for (value, expected) in [("false", true), ("0", false), ("1", true)] {
            app.backend()
                .storage
                .with_connection(|connection| {
                    connection
                        .execute(
                            "INSERT INTO app_state (key, value) VALUES (?1, ?2)
                             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                            [companion_core::prefs::keys::ITEMDIFF_V1, value],
                        )
                        .map_err(|error| error.to_string())?;
                    Ok(())
                })
                .unwrap();
            refresh_preferences(&app);
            assert_eq!(
                app.backend().state.scoreboard.lock_recover().enabled,
                expected,
                "itemdiff_v1={value:?}"
            );
        }
    }

    #[test]
    fn merge_geometry_replaces_unreadable_stored_text_with_only_the_new_entry() {
        let (text, replaced) =
            merge_geometry(Ok(Some("not json".into())), "2560x1440@550@15.24", &board())
                .expect("merged");
        assert!(replaced);
        let entries = merged_entries(&text);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries.get("2560x1440@550@15.24"), Some(&board()));
    }
}
