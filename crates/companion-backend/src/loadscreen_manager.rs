//! A loading generation lives independently of profile replies and window
//! visibility. Only bound RAW live events decide that a match has started. An LCU
//! end phase, a full opt-out and a confirmed window absence are separate end
//! reasons. There is no minimum or maximum duration, and no positive game clock
//! stands in as proof.
//!
//! Demand lifecycle. Everything that costs a request, a timer or a window call
//! belongs to one worker (`run_loading`) and lives exactly as long as its
//! generation:
//! - The worker owns the only settings subscription: a lossless receiver of the
//!   event bus, taken when the worker is created and dropped when it ends. No
//!   callback outlives a generation.
//! - The worker asks the LCU only for what a consumer shows. The identity (Riot
//!   ID, summoner id) and the mastery are always wanted; the ranked lookup
//!   follows `lsField_rank`; the match history follows `lsField_champwr`,
//!   `lsField_form` and `lsField_kda`. A switch that turns on again asks for the
//!   missing part only.
//! - Every wait (`pause`, `while_current`, `wait_for_pulse`) also listens to
//!   `AppState::loading_changed`, which `emit_and_sync` and `sync_window` signal
//!   at each invalidation, so an ended generation, a rebind or an opt-out stops
//!   sleeping timers, requests in flight and the topmost pulses at once instead
//!   of at their next tick.
//! - Without an active generation `sync_window` only hides the window: no target
//!   probe, no presentation decision.

use crate::events::DeliveredEvent;
use crate::host::{Handle, LoadingTarget, LoadingTargetProbe, RectPx};
use crate::lcu_client::lcu_get;
use crate::lock_ext::LockExt;
use crate::profile_parser::{own_participant, parse_match_history};
use crate::state::{
    AppState, Lcu, LoadingDraftIdentity, LoadingEndCause, LoadingLifecycle, LoadingPresentation,
    LoadingReason, LoadingRequestTicket, LoadingStartCause, LoadingState,
};
use crate::url::url_encode;
use companion_core::overlay::loadscreen::Calibration;
use companion_core::prefs::keys;
use companion_ipc::{AppStorageChangedPayload, EventName};
use futures_util::future::{select, Either};
use futures_util::{stream, StreamExt};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::atomic::Ordering;
use std::time::Duration;

// Absolute timestamps, not the cumulative 150 + 400 ms of the external sources
// (OP.GG 3.1.4 main.js:54575-54601; Blitz liveClient.js:168-176, Spec spec-loadscreen.md).
const LOADSCREEN_TOPMOST_PULSE_MS: [u64; 2] = [150, 400];
const PLAYER_JOB_LIMIT: usize = 4;
/// Pause between two roster, identity and stats passes while something is pending.
const ROSTER_POLL: Duration = Duration::from_millis(500);
/// Period of the supervisor (window sync, and every fifth tick the target probe).
const SUPERVISOR_TICK: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadingPhase {
    Prepare,
    Running,
    Reconnect,
    End,
    Other,
}

fn loading_phase(phase: &str) -> LoadingPhase {
    match phase {
        "ChampSelect" => LoadingPhase::Prepare,
        "GameStart" | "InProgress" => LoadingPhase::Running,
        "Reconnect" => LoadingPhase::Reconnect,
        "PreEndOfGame" | "EndOfGame" | "TerminatedInError" => LoadingPhase::End,
        _ => LoadingPhase::Other,
    }
}

pub(crate) fn enabled(state: &AppState) -> bool {
    (state.overlays_enabled() && state.loadscreen_on.load(Ordering::Relaxed))
        || state.loadscreen_live.load(Ordering::Relaxed)
}

fn payload(loading: &LoadingState) -> Value {
    json!({"active":loading.active,"generation":loading.generation,"revision":loading.revision,
        "lifecycle":loading.lifecycle,"presentation":loading.presentation,"reason":loading.reason,
        "mode":loading.mode,"mapId":loading.map_id,
        "players":if loading.active { loading.players.as_slice() } else { &[] }})
}

fn ticket(loading: &LoadingState) -> LoadingRequestTicket {
    LoadingRequestTicket {
        generation: loading.generation,
        connection_revision: loading.connection_revision,
        queue_generation: loading.queue_generation,
    }
}

fn matches_ticket(loading: &LoadingState, expected: LoadingRequestTicket) -> bool {
    ticket(loading) == expected
}

pub(crate) fn request_ticket(app: &Handle) -> LoadingRequestTicket {
    ticket(&app.backend().state.loading.lock_recover())
}

pub(crate) fn request_is_current(app: &Handle, expected: LoadingRequestTicket) -> bool {
    let state = app.backend().state;
    state.queue_generation.load(Ordering::SeqCst) == expected.queue_generation
        && matches_ticket(&state.loading.lock_recover(), expected)
}

fn emit_and_sync(app: &Handle, value: Value) {
    let _ = app
        .backend()
        .events
        .publish_sync(EventName::LoadingScreen, value);
    // Every committed change is a possible invalidation. The waits compare their
    // ticket, so an unrelated commit does not shorten them.
    app.backend().state.loading_changed.notify_waiters();
    sync_window(app);
}

/// Whether `expected` still names the live, active request context.
fn ticket_is_live(app: &Handle, expected: LoadingRequestTicket) -> bool {
    let state = app.backend().state;
    if state.queue_generation.load(Ordering::SeqCst) != expected.queue_generation {
        return false;
    }
    let loading = state.loading.lock_recover();
    loading.active && matches_ticket(&loading, expected)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slept {
    /// The deadline passed and the wait is still wanted.
    Elapsed,
    /// The wait stopped being wanted before its deadline.
    Cancelled,
    /// The caller has new work before the deadline.
    Early,
}

/// Sleeps until `deadline` or until `check` says otherwise. `check` runs on every
/// `loading_changed` signal and once more when the deadline passes: `None` ends
/// the wait as cancelled, `Some(true)` wakes the caller early, `Some(false)`
/// keeps sleeping. The signal is armed before each check, so an invalidation
/// between check and wait is never lost.
async fn sleep_until_changed(
    state: &AppState,
    deadline: tokio::time::Instant,
    check: impl Fn(&AppState) -> Option<bool>,
) -> Slept {
    loop {
        let changed = state.loading_changed.notified();
        futures_util::pin_mut!(changed);
        changed.as_mut().enable();
        match check(state) {
            None => return Slept::Cancelled,
            Some(true) => return Slept::Early,
            Some(false) => {}
        }
        let sleep = tokio::time::sleep_until(deadline);
        futures_util::pin_mut!(sleep);
        if let Either::Left(_) = select(sleep, changed).await {
            return match check(state) {
                None => Slept::Cancelled,
                Some(true) => Slept::Early,
                Some(false) => Slept::Elapsed,
            };
        }
    }
}

/// Sleeps up to `period` for a worker loop. Returns `false` as soon as the
/// generation is no longer current. With `expected` it returns `true` early when
/// the request ticket changed (a rebind), so the loop asks again with the new
/// credentials.
async fn pause(
    app: &Handle,
    generation: u64,
    expected: Option<LoadingRequestTicket>,
    period: Duration,
) -> bool {
    let state = app.backend().state;
    let slept = sleep_until_changed(state, tokio::time::Instant::now() + period, |state| {
        let loading = state.loading.lock_recover();
        let queue_generation = state.queue_generation.load(Ordering::SeqCst);
        if !loading_is_current(&loading, generation, queue_generation) {
            return None;
        }
        Some(expected.is_some_and(|expected| ticket(&loading) != expected))
    })
    .await;
    slept != Slept::Cancelled
}

/// Drives `request` unless its ticket stops being live first. `None` means the
/// request was abandoned, so a rebind or an ended generation does not wait for
/// a reply from a connection nobody reads any more.
async fn while_current<T>(
    app: &Handle,
    expected: LoadingRequestTicket,
    request: impl Future<Output = T>,
) -> Option<T> {
    let state = app.backend().state;
    futures_util::pin_mut!(request);
    loop {
        let changed = state.loading_changed.notified();
        futures_util::pin_mut!(changed);
        changed.as_mut().enable();
        if !ticket_is_live(app, expected) {
            return None;
        }
        if let Either::Left((reply, _)) = select(request.as_mut(), changed).await {
            return Some(reply);
        }
    }
}

fn commit(
    app: &Handle,
    expected: LoadingRequestTicket,
    update: impl FnOnce(&mut LoadingState) -> bool,
) {
    let state = app.backend().state;
    if state.queue_generation.load(Ordering::SeqCst) != expected.queue_generation {
        return;
    }
    let value = {
        let mut loading = state.loading.lock_recover();
        if !loading.active
            || !matches_ticket(&loading, expected)
            || state.queue_generation.load(Ordering::SeqCst) != expected.queue_generation
        {
            return;
        }
        if !update(&mut loading) {
            return;
        }
        loading.revision += 1;
        payload(&loading)
    };
    emit_and_sync(app, value);
}

pub(crate) fn replay_loading_screen(app: &Handle) {
    let value = payload(&app.backend().state.loading.lock_recover());
    let _ = app
        .backend()
        .events
        .publish_sync(EventName::LoadingScreen, value);
}

fn terminal(loading: &mut LoadingState, cause: LoadingEndCause) -> bool {
    if !loading.active {
        return false;
    }
    loading.lifecycle = LoadingLifecycle::Ended;
    loading.active = false;
    loading.presentation = LoadingPresentation::Hidden;
    loading.reason = Some(if cause == LoadingEndCause::UserOptOut {
        LoadingReason::Disabled
    } else {
        LoadingReason::SessionEnded
    });
    loading.end_cause = Some(cause);
    loading.players.clear();
    loading.roster_puuids.clear();
    loading.pulse_epoch += 1;
    loading.revision += 1;
    true
}

fn finish_matching(app: &Handle, expected: Option<LoadingRequestTicket>, cause: LoadingEndCause) {
    let state = app.backend().state;
    let value = {
        let mut loading = state.loading.lock_recover();
        if expected.is_some_and(|t| {
            !matches_ticket(&loading, t)
                || state.queue_generation.load(Ordering::SeqCst) != t.queue_generation
        }) || !terminal(&mut loading, cause)
        {
            return;
        }
        payload(&loading)
    };
    emit_and_sync(app, value);
}

// The existing settings caller is unchanged. Master off with live on is not an opt-out.
pub(crate) fn finish_loading(app: &Handle) {
    if !enabled(app.backend().state) {
        finish_matching(app, None, LoadingEndCause::UserOptOut);
    }
}

pub(crate) struct LoadingStartEvidence<'a> {
    pub ticket: LoadingRequestTicket,
    pub bound_game_id: Option<i64>,
    pub events: &'a [Value],
}

fn loading_start_decision(
    loading: &LoadingState,
    evidence: &LoadingStartEvidence<'_>,
) -> Option<LoadingStartCause> {
    let bound_opt_out = loading.lifecycle == LoadingLifecycle::Ended
        && loading.end_cause == Some(LoadingEndCause::UserOptOut);
    let bound_inactive = loading.lifecycle == LoadingLifecycle::Armed && loading.game_id > 0;
    if (!loading.active && !bound_opt_out && !bound_inactive)
        || !matches_ticket(loading, evidence.ticket)
    {
        return None;
    }
    let id = evidence.bound_game_id.filter(|id| *id > 0)?;
    if loading.game_id > 0 && loading.game_id != id {
        return None;
    }
    if evidence.events.iter().any(|event| {
        event["EventName"].as_str() == Some("GameStart")
            && event["EventTime"]
                .as_f64()
                .is_some_and(|time| time.is_finite() && time >= 0.0)
    }) {
        return Some(LoadingStartCause::GameStartEvent);
    }
    if loading.late_attach
        && evidence.events.iter().any(|event| {
            event["EventName"]
                .as_str()
                .is_some_and(|name| !name.trim().is_empty())
                && event["EventTime"]
                    .as_f64()
                    .is_some_and(|time| time.is_finite() && time > 0.0)
        })
    {
        return Some(LoadingStartCause::LateAttachEvent);
    }
    None
}

fn apply_loading_start(loading: &mut LoadingState, evidence: &LoadingStartEvidence<'_>) -> bool {
    let Some(_cause) = loading_start_decision(loading, evidence) else {
        return false;
    };
    loading.game_id = evidence.bound_game_id.unwrap_or(loading.game_id);
    loading.started_game_id = loading.game_id;
    loading.lifecycle = LoadingLifecycle::Started;
    loading.active = false;
    loading.presentation = LoadingPresentation::Hidden;
    loading.reason = Some(LoadingReason::AlreadyStarted);
    loading.players.clear();
    loading.roster_puuids.clear();
    loading.pulse_epoch += 1;
    loading.revision += 1;
    true
}

pub(crate) fn observe_loading_start(app: &Handle, evidence: LoadingStartEvidence<'_>) -> bool {
    let state = app.backend().state;
    if state.queue_generation.load(Ordering::SeqCst) != evidence.ticket.queue_generation {
        return false;
    }
    let value = {
        let mut loading = state.loading.lock_recover();
        if state.queue_generation.load(Ordering::SeqCst) != evidence.ticket.queue_generation
            || !apply_loading_start(&mut loading, &evidence)
        {
            return false;
        }
        // Mirrors only this successfully bound event decision.
        state.game_started.store(true, Ordering::Release);
        payload(&loading)
    };
    emit_and_sync(app, value);
    true
}

fn draft_own_puuid(draft: &Value, cell: Option<i64>) -> Option<String> {
    let cell = cell?;
    draft["myTeam"]
        .as_array()?
        .iter()
        .find(|p| p["cellId"].as_i64() == Some(cell))?["puuid"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

pub(crate) fn arm_loading_draft(app: &Handle, draft: &Value) {
    let state = app.backend().state;
    let generation = state.queue_generation.load(Ordering::SeqCst);
    if loading_phase(&state.gameflow_phase.lock_recover()) != LoadingPhase::Prepare {
        return;
    }
    let queue = state.queue_mode.lock_recover().clone();
    let own = state
        .own_puuid
        .lock_recover()
        .clone()
        .or_else(|| draft_own_puuid(draft, draft["localPlayerCellId"].as_i64()));
    let still_preparing =
        loading_phase(&state.gameflow_phase.lock_recover()) == LoadingPhase::Prepare;
    if !still_preparing {
        return;
    }
    let mut cache = state.loading_draft.lock_recover();
    if state.queue_generation.load(Ordering::SeqCst) != generation || queue.generation != generation
    {
        return;
    }
    let gameflow = cache
        .as_ref()
        .filter(|c| c.queue_generation == generation)
        .and_then(|c| c.gameflow.clone());
    *cache = Some(LoadingDraftIdentity {
        queue_generation: generation,
        game_id: queue.game_id,
        own_puuid: own,
        local_cell_id: draft["localPlayerCellId"].as_i64(),
        draft: draft.clone(),
        gameflow,
    });
}

pub(crate) fn observe_loading_phase(app: &Handle, lcu: &Lcu, phase: &str) {
    let state = app.backend().state;
    let first = !state.loadscreen_bootstrap_seen.swap(true, Ordering::AcqRel);
    if first {
        state.loadscreen_late_attach_candidate.store(
            matches!(phase, "InProgress" | "Reconnect"),
            Ordering::Release,
        );
    }
    match loading_phase(phase) {
        LoadingPhase::Prepare => {
            state
                .loadscreen_late_attach_candidate
                .store(false, Ordering::Release);
            let queue_generation = state.queue_generation.load(Ordering::SeqCst);
            let (previous_queue, lifecycle) = {
                let loading = state.loading.lock_recover();
                (loading.queue_generation, loading.lifecycle)
            };
            if previous_queue != queue_generation || lifecycle == LoadingLifecycle::Idle {
                finish_matching(app, None, LoadingEndCause::NewGame);
                let generation = state.loadscreen_generation.fetch_add(1, Ordering::AcqRel) + 1;
                *state.loading.lock_recover() = LoadingState {
                    generation,
                    queue_generation,
                    lifecycle: LoadingLifecycle::Armed,
                    started_game_id: 0,
                    ..Default::default()
                };
                {
                    let mut cache = state.loading_draft.lock_recover();
                    if cache
                        .as_ref()
                        .is_some_and(|draft| draft.queue_generation != queue_generation)
                    {
                        *cache = None;
                    }
                }
                state.game_started.store(false, Ordering::Release);
            }
        }
        LoadingPhase::Running => start_loading(app, lcu),
        LoadingPhase::Reconnect => {
            start_loading(app, lcu);
            let expected = request_ticket(app);
            commit(app, expected, |loading| {
                apply_phase(loading, LoadingPhase::Reconnect)
            });
        }
        LoadingPhase::End => finish_matching(app, None, LoadingEndCause::PhaseEnded),
        LoadingPhase::Other => {}
    }
}

fn rebind_loading(loading: &mut LoadingState, lcu: &Lcu) -> bool {
    if !loading.active || (loading.lcu_port == lcu.port && loading.lcu_token == lcu.token) {
        return false;
    }
    loading.lcu_port = lcu.port;
    loading.lcu_token.clone_from(&lcu.token);
    loading.connection_revision += 1;
    loading.lifecycle = LoadingLifecycle::Reconnecting;
    loading.revision += 1;
    true
}

fn apply_phase(loading: &mut LoadingState, phase: LoadingPhase) -> bool {
    if !loading.active {
        return false;
    }
    let next = match phase {
        LoadingPhase::Running => {
            if loading.target_hwnd.is_some() {
                LoadingLifecycle::Loading
            } else {
                LoadingLifecycle::AwaitTarget
            }
        }
        LoadingPhase::Reconnect => LoadingLifecycle::Reconnecting,
        _ => return false,
    };
    let changed = loading.lifecycle != next;
    loading.lifecycle = next;
    changed
}

fn activate(
    loading: &mut LoadingState,
    generation: u64,
    queue_generation: u64,
    lcu: &Lcu,
    late_attach: bool,
    game_id: i64,
) {
    let started_game_id = loading.started_game_id;
    *loading = LoadingState {
        generation,
        queue_generation,
        connection_revision: 1,
        revision: 1,
        lifecycle: LoadingLifecycle::AwaitTarget,
        active: true,
        reason: Some(LoadingReason::AwaitTarget),
        lcu_port: lcu.port,
        lcu_token: lcu.token.clone(),
        game_id,
        started_game_id,
        late_attach,
        ..Default::default()
    };
}

pub(crate) fn start_loading(app: &Handle, lcu: &Lcu) {
    let state = app.backend().state;
    let data_enabled = enabled(state);
    let queue = state.queue_mode.lock_recover().clone();
    let queue_generation = state.queue_generation.load(Ordering::SeqCst);
    let known_id = (queue.generation == queue_generation)
        .then_some(queue.game_id)
        .flatten()
        .unwrap_or(0);
    if !data_enabled {
        finish_loading(app);
        {
            let mut loading = state.loading.lock_recover();
            if matches!(
                loading.lifecycle,
                LoadingLifecycle::Started | LoadingLifecycle::Ended
            ) {
                if loading.lcu_port != lcu.port || loading.lcu_token != lcu.token {
                    loading.lcu_port = lcu.port;
                    loading.lcu_token.clone_from(&lcu.token);
                    loading.connection_revision += 1;
                }
                return;
            }
            let changed = loading.queue_generation != queue_generation
                || (known_id > 0 && loading.game_id != known_id)
                || loading.lcu_port != lcu.port
                || loading.lcu_token != lcu.token
                || loading.lifecycle != LoadingLifecycle::Armed;
            if !changed {
                return;
            }
            if loading.generation == 0 || loading.queue_generation != queue_generation {
                loading.generation = state.loadscreen_generation.fetch_add(1, Ordering::AcqRel) + 1;
                loading.game_id = 0;
                loading.revision = 0;
            }
            loading.queue_generation = queue_generation;
            if known_id > 0 {
                loading.game_id = known_id;
            }
            loading.lcu_port = lcu.port;
            loading.lcu_token.clone_from(&lcu.token);
            loading.connection_revision = loading.connection_revision.saturating_add(1).max(1);
            loading.lifecycle = LoadingLifecycle::Armed;
            loading.active = false;
            loading.reason = Some(LoadingReason::Disabled);
            loading.presentation = LoadingPresentation::Hidden;
            if loading.revision == 0 {
                loading.late_attach = state
                    .loadscreen_late_attach_candidate
                    .load(Ordering::Acquire);
            }
            loading.revision += 1;
        }
        return;
    }
    let mut old_terminal = None;
    let (generation, start_worker, value) = {
        let mut loading = state.loading.lock_recover();
        if known_id > 0 && loading.game_id > 0 && known_id != loading.game_id && loading.active {
            terminal(&mut loading, LoadingEndCause::NewGame);
            old_terminal = Some(payload(&loading));
        }
        if loading.queue_generation == queue_generation
            && ((loading.lifecycle == LoadingLifecycle::Started
                && (known_id == 0 || known_id == loading.started_game_id))
                || (loading.lifecycle == LoadingLifecycle::Ended
                    && loading.end_cause != Some(LoadingEndCause::UserOptOut)
                    && (known_id == 0 || known_id == loading.game_id)))
        {
            // The transport revision also applies to the match that is already bound
            // to a terminal, without reactivating it or spawning a worker.
            if loading.lcu_port != lcu.port || loading.lcu_token != lcu.token {
                loading.lcu_port = lcu.port;
                loading.lcu_token.clone_from(&lcu.token);
                loading.connection_revision += 1;
            }
            return;
        }
        if loading.active && loading.queue_generation == queue_generation {
            if loading.lcu_port == lcu.port && loading.lcu_token == lcu.token {
                return;
            }
            rebind_loading(&mut loading, lcu);
            (loading.generation, false, payload(&loading))
        } else {
            let generation = state.loadscreen_generation.fetch_add(1, Ordering::AcqRel) + 1;
            activate(
                &mut loading,
                generation,
                queue_generation,
                lcu,
                state
                    .loadscreen_late_attach_candidate
                    .load(Ordering::Acquire),
                known_id,
            );
            if known_id > 0 && loading.started_game_id == known_id {
                loading.active = false;
                loading.lifecycle = LoadingLifecycle::Started;
                loading.presentation = LoadingPresentation::Hidden;
                loading.reason = Some(LoadingReason::AlreadyStarted);
            }
            if known_id > 0 && loading.started_game_id != known_id {
                state.game_started.store(false, Ordering::Release);
            }
            (generation, loading.active, payload(&loading))
        }
    };
    if let Some(value) = old_terminal {
        let _ = app
            .backend()
            .events
            .publish_sync(EventName::LoadingScreen, value);
    }
    // No network, database or profile reply is ahead of this first envelope and UI command.
    emit_and_sync(app, value);
    if start_worker {
        let handle = app.clone();
        app.runtime().spawn(run_loading(handle, generation));
    }
}

fn loading_is_current(loading: &LoadingState, generation: u64, queue_generation: u64) -> bool {
    loading.active
        && loading.generation == generation
        && loading.queue_generation == queue_generation
}

fn current(app: &Handle, generation: u64) -> bool {
    let state = app.backend().state;
    let loading = state.loading.lock_recover();
    loading_is_current(
        &loading,
        generation,
        state.queue_generation.load(Ordering::SeqCst),
    )
}

fn request_context(app: &Handle, generation: u64) -> Option<(Lcu, LoadingRequestTicket)> {
    let state = app.backend().state;
    let loading = state.loading.lock_recover();
    loading_is_current(
        &loading,
        generation,
        state.queue_generation.load(Ordering::SeqCst),
    )
    .then(|| {
        (
            Lcu {
                port: loading.lcu_port,
                token: loading.lcu_token.clone(),
            },
            ticket(&loading),
        )
    })
}

pub(crate) fn observe_loading_session(
    app: &Handle,
    lcu: &Lcu,
    expected: LoadingRequestTicket,
    session: &Value,
) -> bool {
    if !request_is_current(app, expected) {
        return false;
    }
    let phase = loading_phase(session["phase"].as_str().unwrap_or(""));
    if phase == LoadingPhase::End {
        finish_matching(app, Some(expected), LoadingEndCause::PhaseEnded);
        return false;
    }
    if !matches!(phase, LoadingPhase::Running | LoadingPhase::Reconnect) {
        return true;
    }
    let state = app.backend().state;
    let previous = state.loading.lock_recover().game_id;
    if let Some(id) = positive_game_id(session) {
        let mut loading = state.loading.lock_recover();
        if matches_ticket(&loading, expected)
            && loading.lifecycle == LoadingLifecycle::Armed
            && loading.game_id == 0
        {
            loading.game_id = id;
        }
    }
    if positive_game_id(session).is_some_and(|id| previous > 0 && previous != id) {
        finish_matching(app, Some(expected), LoadingEndCause::NewGame);
        if crate::lcu_client::replace_loading_gameflow(state, expected.queue_generation, session) {
            state
                .loadscreen_late_attach_candidate
                .store(false, Ordering::Release);
            start_loading(app, lcu);
        }
        return false;
    }
    true
}

fn positive_game_id(session: &Value) -> Option<i64> {
    session["gameData"]["gameId"]
        .as_i64()
        .or_else(|| session["gameData"]["game"]["gameId"].as_i64())
        .filter(|id| *id > 0)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum LoadingPlayerKey {
    Player(String, i64),
    Bot(i64, i64, i64),
}

fn player_key(row: &Value, puuid: Option<&str>) -> Option<LoadingPlayerKey> {
    let champion = row["championId"].as_i64().filter(|id| *id > 0)?;
    if let Some(id) = puuid.filter(|id| !id.is_empty()) {
        Some(LoadingPlayerKey::Player(id.to_string(), champion))
    } else if row["bot"].as_bool() == Some(true) {
        Some(LoadingPlayerKey::Bot(
            row["team"].as_i64()?,
            row["slot"].as_i64()?,
            champion,
        ))
    } else {
        None
    }
}

fn row_key(loading: &LoadingState, index: usize) -> Option<LoadingPlayerKey> {
    player_key(
        loading.players.get(index)?,
        loading.roster_puuids.get(index)?.as_deref(),
    )
}

// Teams come only from gameflow. Draft order alone does not fix a blue or red side.
// The local cell supplies only the local player's identity.
fn roster_rows(session: &Value, own: Option<&str>) -> (Vec<Value>, Vec<Option<String>>) {
    let capacity = ["teamOne", "teamTwo"]
        .into_iter()
        .filter_map(|team| session["gameData"][team].as_array().map(Vec::len))
        .sum();
    let mut rows = Vec::with_capacity(capacity);
    let mut ids = Vec::with_capacity(capacity);
    for (team, field) in [(1, "teamOne"), (2, "teamTwo")] {
        for (slot, p) in session["gameData"][field]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let id = p["puuid"].as_str().filter(|id| !id.is_empty());
            let champion = p["championId"].as_i64().unwrap_or(0);
            if champion <= 0 {
                continue;
            }
            let bot = p["botDifficulty"]
                .as_str()
                .is_some_and(|v| !v.is_empty() && v != "NONE");
            let mut row = json!({"team":team,"slot":slot,"self":own.is_some() && id == own,
                "championId":champion,"name":p["summonerName"].as_str().filter(|n| !n.is_empty())
                    .or_else(|| p["gameName"].as_str()).unwrap_or(""),"bot":bot});
            if let Some(role) = p["selectedPosition"]
                .as_str()
                .filter(|r| !r.is_empty() && *r != "NONE")
                .or_else(|| p["assignedPosition"].as_str().filter(|r| !r.is_empty()))
            {
                row["mainRole"] = json!(role);
            }
            rows.push(row);
            ids.push(id.map(str::to_string));
        }
    }
    (rows, ids)
}

fn merge_roster(loading: &mut LoadingState, session: &Value, own: Option<String>) -> bool {
    let mut changed = own.is_some() && loading.own_puuid != own;
    if own.is_some() {
        loading.own_puuid = own;
    }
    let (mut rows, mut ids) = roster_rows(session, loading.own_puuid.as_deref());
    if !rows.is_empty() {
        for (index, row) in rows.iter_mut().enumerate() {
            let Some(key) = player_key(row, ids[index].as_deref()) else {
                continue;
            };
            if let Some(previous) =
                (0..loading.players.len()).find(|&i| row_key(loading, i).as_ref() == Some(&key))
            {
                let mut merged = loading.players[previous]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                merged.extend(row.as_object().cloned().unwrap_or_default());
                // An unchanged player keeps the enriched Riot ID. The 500 ms roster
                // refresh must not reset it.
                if let Some(name) = loading.players[previous]
                    .get("name")
                    .filter(|n| n.as_str().is_some_and(|n| !n.is_empty()))
                {
                    merged.insert("name".into(), name.clone());
                }
                *row = Value::Object(merged);
            }
        }
        // Partial replies fill slots. A missing row does not disprove a player who
        // already holds a slot. A filled slot that changes owner replaces the key
        // and stats, rather than reusing the old array index.
        for (index, previous) in loading.players.iter().enumerate() {
            if !rows
                .iter()
                .any(|row| row["team"] == previous["team"] && row["slot"] == previous["slot"])
            {
                let mut previous = previous.clone();
                let id = loading.roster_puuids.get(index).cloned().flatten();
                previous["self"] = json!(loading.own_puuid.is_some() && loading.own_puuid == id);
                rows.push(previous);
                ids.push(id);
            }
        }
        // Append recovery stays in the filled team and slot order. An unchanged
        // partial reply therefore creates no artificial revisions.
        let mut paired: Vec<(Value, Option<String>)> = rows.into_iter().zip(ids).collect();
        paired.sort_by_key(|(row, _)| (row["team"].as_i64(), row["slot"].as_i64()));
        let (rows, ids): (Vec<Value>, Vec<Option<String>>) = paired.into_iter().unzip();
        changed |= loading.players != rows || loading.roster_puuids != ids;
        loading.players = rows;
        loading.roster_puuids = ids;
    } else {
        for (row, id) in loading.players.iter_mut().zip(&loading.roster_puuids) {
            let is_self = loading.own_puuid.is_some() && loading.own_puuid == *id;
            changed |= row["self"].as_bool() != Some(is_self);
            row["self"] = json!(is_self);
        }
    }
    if let Some(mode) = session["gameData"]["queue"]["gameMode"]
        .as_str()
        .filter(|m| !m.is_empty())
    {
        if loading.mode.as_deref() != Some(mode) {
            loading.mode = Some(mode.to_string());
            changed = true;
        }
    }
    let map_id = session["gameData"]["mapId"]
        .as_i64()
        .or_else(|| session["gameData"]["queue"]["mapId"].as_i64())
        .filter(|id| *id > 0)
        .or(loading.map_id);
    changed |= loading.map_id != map_id;
    loading.map_id = map_id;
    changed
}

fn merge_draft_gameflow(draft: &LoadingDraftIdentity) -> Option<Value> {
    let mut session = draft.gameflow.clone()?;
    let raw: Vec<_> = ["myTeam", "theirTeam"]
        .into_iter()
        .flat_map(|team| draft.draft[team].as_array().into_iter().flatten())
        .collect();
    for team in ["teamOne", "teamTwo"] {
        for player in session["gameData"][team]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            let champion = {
                let Some(id) = player["puuid"].as_str().filter(|id| !id.is_empty()) else {
                    continue;
                };
                let mut matches = raw
                    .iter()
                    .filter(|candidate| candidate["puuid"].as_str() == Some(id));
                let Some(pick) = matches.next() else {
                    continue;
                };
                if matches.next().is_some() {
                    continue;
                }
                pick["championId"].as_i64().filter(|id| *id > 0)
            };
            if let Some(champion) = champion {
                player["championId"] = json!(champion);
            }
        }
    }
    Some(session)
}

fn matching_draft(
    cache: Option<LoadingDraftIdentity>,
    expected: LoadingRequestTicket,
    game_id: i64,
) -> Option<LoadingDraftIdentity> {
    cache.filter(|draft| {
        draft.queue_generation == expected.queue_generation
            && !matches!((draft.game_id, game_id), (Some(old), new) if new > 0 && old != new)
    })
}

async fn collect_roster(app: &Handle, generation: u64) {
    let mut seeded_revision = None;
    loop {
        let Some((lcu, expected)) = request_context(app, generation) else {
            return;
        };
        let state = app.backend().state;
        let game_id = state.loading.lock_recover().game_id;
        let draft = matching_draft(
            state.loading_draft.lock_recover().clone(),
            expected,
            game_id,
        );
        let own = state.own_puuid.lock_recover().clone();
        let own = own.or_else(|| {
            draft.as_ref().and_then(|d| {
                d.own_puuid
                    .clone()
                    .or_else(|| draft_own_puuid(&d.draft, d.local_cell_id))
            })
        });
        if seeded_revision != Some(expected.connection_revision) {
            if let Some(cached) = draft.as_ref().and_then(merge_draft_gameflow) {
                commit(app, expected, |loading| {
                    merge_roster(loading, &cached, own.clone())
                });
                seeded_revision = Some(expected.connection_revision);
            } else if own.is_some() {
                commit(app, expected, |loading| {
                    merge_roster(loading, &Value::Null, own.clone())
                });
            }
        }
        if !current(app, generation) {
            return;
        }
        let Some(response) =
            while_current(app, expected, lcu_get(&lcu, "/lol-gameflow/v1/session")).await
        else {
            continue;
        };
        if !request_is_current(app, expected) {
            continue;
        }
        if let Some(session) = response {
            let phase = loading_phase(session["phase"].as_str().unwrap_or(""));
            // A stale REST champ-select reply never overwrites a newer WebSocket state.
            if phase == LoadingPhase::End {
                finish_matching(app, Some(expected), LoadingEndCause::PhaseEnded);
                return;
            }
            let id = positive_game_id(&session);
            if !observe_loading_session(app, &lcu, expected, &session) {
                return;
            }
            if matches!(phase, LoadingPhase::Running | LoadingPhase::Reconnect) {
                commit(app, expected, |loading| {
                    let mut changed = merge_roster(loading, &session, own);
                    if let Some(id) = id {
                        if loading.game_id != id {
                            loading.game_id = id;
                            changed = true;
                        }
                    }
                    if !(phase == LoadingPhase::Running
                        && loading.lifecycle == LoadingLifecycle::Reconnecting
                        && id.is_none())
                    {
                        changed |= apply_phase(loading, phase);
                    }
                    changed
                });
                if request_is_current(app, expected) {
                    crate::lcu_client::observe_gameflow_session(
                        state,
                        expected.queue_generation,
                        &session,
                    );
                }
            }
        } else {
            commit(app, expected, |loading| {
                apply_phase(loading, LoadingPhase::Reconnect)
            });
        }
        if !pause(app, generation, Some(expected), ROSTER_POLL).await {
            return;
        }
    }
}

async fn collect_identity(app: &Handle, generation: u64) {
    loop {
        let Some((lcu, expected)) = request_context(app, generation) else {
            return;
        };
        let own = app.backend().state.own_puuid.lock_recover().clone();
        if own.is_some() {
            commit(app, expected, |loading| {
                merge_roster(loading, &Value::Null, own)
            });
        }
        // A known identity never un-knows within a generation: the worker is done
        // and keeps no timer.
        let known = app
            .backend()
            .state
            .loading
            .lock_recover()
            .own_puuid
            .is_some();
        if known {
            return;
        }
        let Some(own) = while_current(
            app,
            expected,
            lcu_get(&lcu, "/lol-summoner/v1/current-summoner"),
        )
        .await
        else {
            continue;
        };
        if !request_is_current(app, expected) {
            continue;
        }
        if let Some(id) = own
            .as_ref()
            .and_then(|s| s["puuid"].as_str())
            .filter(|id| !id.is_empty())
        {
            commit(app, expected, |loading| {
                merge_roster(loading, &Value::Null, Some(id.to_string()))
            });
            continue;
        }
        if !pause(app, generation, Some(expected), ROSTER_POLL).await {
            return;
        }
    }
}

fn apply_player_patch(
    loading: &mut LoadingState,
    expected: LoadingRequestTicket,
    key: &LoadingPlayerKey,
    patch: Map<String, Value>,
) -> bool {
    if !loading.active || !matches_ticket(loading, expected) {
        return false;
    }
    let Some(index) =
        (0..loading.players.len()).find(|&i| row_key(loading, i).as_ref() == Some(key))
    else {
        return false;
    };
    let Some(row) = loading.players[index].as_object_mut() else {
        return false;
    };
    let mut changed = false;
    for (key, value) in patch {
        if !value.is_null() && value.as_str() != Some("") && row.get(&key) != Some(&value) {
            row.insert(key, value);
            changed = true;
        }
    }
    changed
}

fn player_current(app: &Handle, expected: LoadingRequestTicket, key: &LoadingPlayerKey) -> bool {
    let state = app.backend().state;
    if state.queue_generation.load(Ordering::SeqCst) != expected.queue_generation {
        return false;
    }
    let loading = state.loading.lock_recover();
    loading.active
        && matches_ticket(&loading, expected)
        && (0..loading.players.len()).any(|i| row_key(&loading, i).as_ref() == Some(key))
}

fn commit_player_patch(
    app: &Handle,
    expected: LoadingRequestTicket,
    key: &LoadingPlayerKey,
    patch: Map<String, Value>,
) {
    commit(app, expected, |loading| {
        apply_player_patch(loading, expected, key, patch)
    });
}

async fn player_request(
    app: &Handle,
    lcu: &Lcu,
    expected: LoadingRequestTicket,
    key: &LoadingPlayerKey,
    path: &str,
) -> Option<Value> {
    if !player_current(app, expected, key) {
        return None;
    }
    let reply = while_current(app, expected, lcu_get(lcu, path)).await?;
    if !player_current(app, expected, key) {
        return None;
    }
    reply
}

async fn publish_player_stats(
    app: &Handle,
    lcu: &Lcu,
    expected: LoadingRequestTicket,
    player: &Value,
    key: &LoadingPlayerKey,
    demand: LoadingDemand,
) -> bool {
    let result = stream_player_stats_demand(
        player,
        key,
        demand.requests(),
        |path| async move { player_request(app, lcu, expected, key, &path).await },
        |patch| commit_player_patch(app, expected, key, patch),
        || player_current(app, expected, key),
    )
    .await;
    result.is_some_and(|result| result.identity && (!demand.rank || result.rank))
}

fn profile_field(value: &Value, numeric: bool) -> bool {
    if numeric {
        value.as_i64().is_some_and(|value| value >= 0)
    } else {
        value.as_str().is_some_and(|value| !value.is_empty())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct LoadingDemand {
    rank: bool,
    champwr: bool,
    form: bool,
    kda: bool,
}

impl LoadingDemand {
    fn requests(self) -> StatsNeed {
        StatsNeed {
            rank: self.rank,
            history: self.champwr || self.form || self.kda,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct StatsNeed {
    rank: bool,
    history: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct StatsResult {
    identity: bool,
    rank: bool,
}

#[cfg(test)]
async fn stream_player_stats<F, Fut, P, C>(
    player: &Value,
    key: &LoadingPlayerKey,
    request: F,
    publish: P,
    current: C,
) -> bool
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = Option<Value>>,
    P: FnMut(Map<String, Value>),
    C: Fn() -> bool,
{
    stream_player_stats_demand(
        player,
        key,
        StatsNeed {
            rank: true,
            history: true,
        },
        request,
        publish,
        current,
    )
    .await
    .is_some_and(|result| result.identity && result.rank)
}

async fn stream_player_stats_demand<F, Fut, P, C>(
    player: &Value,
    key: &LoadingPlayerKey,
    need: StatsNeed,
    mut request: F,
    mut publish: P,
    current: C,
) -> Option<StatsResult>
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = Option<Value>>,
    P: FnMut(Map<String, Value>),
    C: Fn() -> bool,
{
    let LoadingPlayerKey::Player(puuid, champion) = key else {
        return Some(StatsResult {
            identity: true,
            rank: true,
        });
    };
    if player["bot"] == true
        || player["botDifficulty"]
            .as_str()
            .is_some_and(|d| !d.is_empty() && d != "NONE")
    {
        return Some(StatsResult {
            identity: true,
            rank: true,
        });
    }
    let id = url_encode(puuid);
    let mut result = StatsResult::default();
    let mut summoner = None;
    if !current() {
        return None;
    }
    if let Some(s) = request(format!("/lol-summoner/v2/summoners/puuid/{id}")).await {
        if !current() {
            return None;
        }
        result.identity = true;
        summoner = s["summonerId"].as_i64().filter(|id| *id > 0);
        if let Some(name) = s["gameName"].as_str().filter(|n| !n.is_empty()) {
            let tag = s["tagLine"].as_str().unwrap_or("");
            let value = if tag.is_empty() {
                name.to_string()
            } else {
                format!("{name}#{tag}")
            };
            publish(Map::from_iter([("name".into(), json!(value))]));
        }
    }
    if !current() {
        return None;
    }
    if need.rank {
        if let Some(r) = request(format!("/lol-ranked/v1/ranked-stats/{id}")).await {
            if !current() {
                return None;
            }
            result.rank = true;
            let q = &r["queueMap"]["RANKED_SOLO_5x5"];
            let patch: Map<String, Value> = [
                ("tier", "tier"),
                ("division", "division"),
                ("lp", "leaguePoints"),
                ("wins", "wins"),
                ("losses", "losses"),
                ("prevTier", "previousSeasonEndTier"),
            ]
            .into_iter()
            .filter_map(|(dst, src)| {
                q.get(src)
                    .filter(|v| {
                        profile_field(v, !matches!(dst, "tier" | "division" | "prevTier"))
                            && (dst != "prevTier"
                                || v.as_str().is_some_and(|s| s != "NONE" && s != "UNRANKED"))
                    })
                    .map(|v| (dst.to_string(), v.clone()))
            })
            .collect();
            if !patch.is_empty() {
                publish(patch);
            }
        }
    }
    if !current() {
        return None;
    }
    // Mastery is independent of the optional rank/history fields.
    if let Some(summoner) = summoner {
        let mastery = request(format!(
            "/lol-champion-mastery/v1/{summoner}/champion-mastery"
        ))
        .await;
        if !current() {
            return None;
        }
        let mastery = if mastery.as_ref().is_some_and(Value::is_array) {
            mastery
        } else {
            request(format!(
                "/lol-collections/v1/inventories/{summoner}/champion-mastery"
            ))
            .await
        };
        if !current() {
            return None;
        }
        if let Some(m) = mastery.as_ref().and_then(Value::as_array).and_then(|rows| {
            rows.iter()
                .find(|m| m["championId"].as_i64() == Some(*champion))
        }) {
            let patch: Map<String, Value> = [
                ("masteryPoints", "championPoints"),
                ("masteryLevel", "championLevel"),
            ]
            .into_iter()
            .filter_map(|(dst, src)| {
                m.get(src)
                    .filter(|v| profile_field(v, true))
                    .map(|v| (dst.to_string(), v.clone()))
            })
            .collect();
            if !patch.is_empty() {
                publish(patch);
            }
        }
    }
    if !current() {
        return None;
    }
    if need.history {
        if let Some(history) = request(format!(
            "/lol-match-history/v1/products/lol/{id}/matches?begIndex=0&endIndex=19"
        ))
        .await
        {
            if !current() {
                return None;
            }
            let mut patch = parse_match_history(&history, puuid, *champion)
                .as_object()
                .cloned()
                .unwrap_or_default();
            let mut games: Vec<&Value> = history["games"]["games"]
                .as_array()
                .into_iter()
                .flatten()
                .collect();
            games.sort_by_key(|g| std::cmp::Reverse(g["gameCreation"].as_i64().unwrap_or(0)));
            let results: Vec<Value> = games
                .into_iter()
                .filter_map(|game| {
                    let (me, _) = own_participant(game, puuid)?;
                    Some(json!({"win":me["stats"]["win"].as_bool()?,"championId":me["championId"]}))
                })
                .take(10)
                .collect();
            if !results.is_empty() {
                patch.insert("recentResults".into(), json!(results));
            }
            if !patch.is_empty() {
                publish(patch);
            }
        }
    }
    Some(result)
}

/// How many roster passes ask the LCU for one player's stats. A pass that failed
/// (a timeout while the client loads the game) is repeated on the next pass; a
/// player the LCU never answers for stops after this many instead of being asked
/// every 500 ms for the whole loading screen.
const PLAYER_STATS_PASSES: u8 = 3;

/// Which roster players still need a stats pass, per LCU connection: a rebind
/// asks everyone again.
#[derive(Default)]
struct PlayerStatsProgress {
    finished: HashSet<(u64, LoadingPlayerKey, StatsNeed)>,
    failed_passes: HashMap<(u64, LoadingPlayerKey, StatsNeed), u8>,
}

impl PlayerStatsProgress {
    fn pending(&self, connection: u64, key: &LoadingPlayerKey, demand: LoadingDemand) -> bool {
        !self
            .finished
            .contains(&(connection, key.clone(), demand.requests()))
    }

    /// A served player is finished; one that was not, after its last pass.
    fn record(
        &mut self,
        connection: u64,
        key: LoadingPlayerKey,
        demand: LoadingDemand,
        served: bool,
    ) {
        let player = (connection, key, demand.requests());
        if !served {
            let failed = self.failed_passes.entry(player.clone()).or_insert(0);
            *failed += 1;
            if *failed < PLAYER_STATS_PASSES {
                return;
            }
        }
        self.failed_passes.remove(&player);
        self.finished.insert(player);
    }
}

async fn run_player_jobs<T, F, Fut, C>(rows: Vec<T>, job: F, mut completed: C)
where
    F: FnMut(T) -> Fut,
    Fut: Future,
    C: FnMut(Fut::Output),
{
    let jobs = stream::iter(rows.into_iter().map(job)).buffer_unordered(PLAYER_JOB_LIMIT);
    futures_util::pin_mut!(jobs);
    while let Some(result) = jobs.next().await {
        completed(result);
    }
}

async fn enrich_roster(
    app: &Handle,
    generation: u64,
    mut demand: tokio::sync::watch::Receiver<LoadingDemand>,
) {
    let mut progress = PlayerStatsProgress::default();
    loop {
        let Some((lcu, expected)) = request_context(app, generation) else {
            return;
        };
        let demand_now = *demand.borrow_and_update();
        let rows = {
            let state = app.backend().state;
            let loading = state.loading.lock_recover();
            loading
                .players
                .iter()
                .enumerate()
                .filter_map(|(index, row)| {
                    let key = row_key(&loading, index)?;
                    progress
                        .pending(expected.connection_revision, &key, demand_now)
                        .then(|| (row.clone(), key))
                })
                .collect::<Vec<_>>()
        };
        let jobs = async {
            run_player_jobs(
                rows,
                |(row, key)| {
                    let lcu = &lcu;
                    async move {
                        let served =
                            publish_player_stats(app, lcu, expected, &row, &key, demand_now).await;
                        (key, served)
                    }
                },
                |(key, served)| {
                    progress.record(expected.connection_revision, key, demand_now, served)
                },
            )
            .await;
            pause(app, generation, Some(expected), ROSTER_POLL).await
        };
        futures_util::pin_mut!(jobs);
        let changed = demand.changed();
        futures_util::pin_mut!(changed);
        match select(changed, jobs).await {
            Either::Left((Err(_), _)) | Either::Right((false, _)) => return,
            _ => {}
        }
    }
}

// An `async fn` would make auto-trait inference cyclic (run_loading →
// observe_loading_session → start_loading → spawn(run_loading)). The explicit Send
// bound allows the match change from the worker.
#[allow(clippy::manual_async_fn)]
fn run_loading(app: Handle, generation: u64) -> impl Future<Output = ()> + Send {
    async move {
        if !current(&app, generation) {
            return;
        }
        let events = app.backend().events.subscribe_lossless();
        let (sender, demand) = tokio::sync::watch::channel(initial_loading_demand(&app));
        initial_calibration(&app);
        let settings = watch_loading_settings(app.clone(), sender, events);
        let work = async {
            futures_util::join!(
                collect_roster(&app, generation),
                collect_identity(&app, generation),
                enrich_roster(&app, generation, demand)
            );
        };
        let supervisor = supervise(&app, generation);
        futures_util::pin_mut!(work, supervisor, settings);
        // Settings, supervisor and data workers share the generation boundary. The
        // first one to stop makes the others observable through loading_changed.
        let _ =
            futures_util::future::select(futures_util::future::select(supervisor, work), settings)
                .await;
        app.backend().state.loading_changed.notify_waiters();
    }
}

/// Counts safe absence probes. Without a remembered target (`bound == false`), a
/// missing window only means "not found yet" (Spec 4.3, AwaitTarget). It is never
/// a process exit.
fn next_missing_process_checks(previous: u8, bound: bool, probe: &LoadingTargetProbe) -> u8 {
    if bound && matches!(probe, LoadingTargetProbe::Absent) {
        previous.saturating_add(1)
    } else {
        0
    }
}

async fn supervise(app: &Handle, generation: u64) {
    let mut tick = 0u32;
    loop {
        if !current(app, generation) {
            return;
        }
        if !enabled(app.backend().state) {
            finish_loading(app);
            return;
        }
        sync_window(app);
        if tick.is_multiple_of(5) {
            let Some((lcu, expected)) = request_context(app, generation) else {
                return;
            };
            let previous = remembered_target(&app.backend().state.loading.lock_recover());
            let probe = app.loadscreen_window().probe_loading_target(previous);
            let ended = {
                let state = app.backend().state;
                let mut loading = state.loading.lock_recover();
                if !matches_ticket(&loading, expected) {
                    false
                } else if remembered_target(&loading) != previous {
                    loading.missing_process_checks = 0;
                    false
                } else {
                    loading.missing_process_checks = next_missing_process_checks(
                        loading.missing_process_checks,
                        previous.is_some(),
                        &probe,
                    );
                    loading.missing_process_checks >= 3
                }
            };
            if ended {
                finish_matching(app, Some(expected), LoadingEndCause::ProcessExited);
                return;
            }
            let Some(phase) = while_current(
                app,
                expected,
                lcu_get(&lcu, "/lol-gameflow/v1/gameflow-phase"),
            )
            .await
            else {
                continue;
            };
            if !request_is_current(app, expected) {
                continue;
            }
            match phase.as_ref().and_then(Value::as_str).map(loading_phase) {
                Some(LoadingPhase::End) => {
                    finish_matching(app, Some(expected), LoadingEndCause::PhaseEnded);
                    return;
                }
                Some(LoadingPhase::Running) => {
                    // A credential rebind is confirmed only by the session reply.
                    commit(app, expected, |loading| {
                        if loading.lifecycle == LoadingLifecycle::Reconnecting {
                            return false;
                        }
                        apply_phase(loading, LoadingPhase::Running)
                    });
                }
                Some(LoadingPhase::Reconnect) | None => {
                    commit(app, expected, |loading| {
                        apply_phase(loading, LoadingPhase::Reconnect)
                    });
                }
                Some(LoadingPhase::Prepare | LoadingPhase::Other) => {}
            }
        }
        tick = tick.wrapping_add(1);
        if !pause(app, generation, None, SUPERVISOR_TICK).await {
            return;
        }
    }
}

fn calibration_value(raw: Option<&str>) -> bool {
    Calibration::from_pref(raw).enabled
}

fn initial_loading_demand(app: &Handle) -> LoadingDemand {
    let enabled = |field| {
        app.backend()
            .storage
            .raw_app_value(&keys::ls_field(field))
            .ok()
            .flatten()
            .as_deref()
            != Some("0")
    };
    LoadingDemand {
        rank: enabled("rank"),
        champwr: enabled("champwr"),
        form: enabled("form"),
        kda: enabled("kda"),
    }
}

fn initial_calibration(app: &Handle) {
    let enabled = app
        .backend()
        .storage
        .raw_app_value(companion_core::prefs::keys::LOADING_CALIBRATION_V1)
        .ok()
        .flatten()
        .is_some_and(|value| calibration_value(Some(&value)));
    *app.backend()
        .state
        .loading_calibration_enabled
        .lock_recover() = Some(enabled);
}

fn apply_loading_setting(demand: &mut LoadingDemand, key: &str, value: Option<&str>) -> bool {
    let enabled = value != Some("0");
    let previous = demand.requests();
    let slot = match key {
        "lsField_rank" => &mut demand.rank,
        "lsField_champwr" => &mut demand.champwr,
        "lsField_form" => &mut demand.form,
        "lsField_kda" => &mut demand.kda,
        _ => return false,
    };
    *slot = enabled;
    demand.requests() != previous
}

async fn watch_loading_settings(
    app: Handle,
    demand: tokio::sync::watch::Sender<LoadingDemand>,
    mut events: tokio::sync::mpsc::UnboundedReceiver<DeliveredEvent>,
) {
    while let Some(event) = events.recv().await {
        if event.name != EventName::AppStorageChanged {
            continue;
        }
        let Ok(change) = serde_json::from_str::<AppStorageChangedPayload>(event.payload.get())
        else {
            continue;
        };
        if change.key == companion_core::prefs::keys::LOADING_CALIBRATION_V1 {
            *app.backend()
                .state
                .loading_calibration_enabled
                .lock_recover() = Some(calibration_value(change.value.as_deref()));
            sync_window(&app);
            continue;
        }
        demand.send_if_modified(|fields| {
            apply_loading_setting(fields, &change.key, change.value.as_deref())
        });
    }
}

fn remembered_target(loading: &LoadingState) -> Option<LoadingTarget> {
    Some(LoadingTarget {
        hwnd: loading.target_hwnd?,
        pid: loading.target_pid?,
    })
}

fn layout_reason(
    loading: &LoadingState,
    bounds: Option<RectPx>,
    calibration: Option<bool>,
) -> Option<LoadingReason> {
    if loading
        .mode
        .as_deref()
        .filter(|m| !m.is_empty())
        .is_some_and(|m| !["CLASSIC", "ARAM", "ARURF", "URF", "ONEFORALL", "JADE"].contains(&m))
    {
        return Some(LoadingReason::UnsupportedLayout);
    }
    if loading.players.len() < 10 {
        return Some(LoadingReason::RosterPending);
    }
    if loading.players.len() != 10 {
        return Some(LoadingReason::UnsupportedLayout);
    }
    let valid = [1, 2].into_iter().all(|team| {
        loading
            .players
            .iter()
            .filter(|p| p["team"].as_i64() == Some(team))
            .count()
            == 5
            && (0..5).all(|slot| {
                loading
                    .players
                    .iter()
                    .filter(|p| {
                        p["team"].as_i64() == Some(team) && p["slot"].as_i64() == Some(slot)
                    })
                    .count()
                    == 1
            })
    });
    if !valid {
        return Some(LoadingReason::UnsupportedLayout);
    }
    let own = loading.players.iter().filter(|p| p["self"] == true).count();
    if own == 0 {
        return Some(LoadingReason::IdentityPending);
    }
    if own != 1 {
        return Some(LoadingReason::UnsupportedLayout);
    }
    if let Some(bounds) = bounds {
        let width = f64::from(bounds.right - bounds.left);
        let height = f64::from(bounds.bottom - bounds.top);
        if (width - height * 16.0 / 9.0).abs() > 2.0 {
            return match calibration {
                Some(false) => Some(LoadingReason::UnsupportedLayout),
                None => Some(LoadingReason::AwaitTarget),
                Some(true) => None,
            };
        }
    }
    if loading.mode.as_deref().is_none_or(str::is_empty) {
        return Some(LoadingReason::RosterPending);
    }
    None
}

fn presentation_decision(
    loading: &LoadingState,
    native: bool,
    live_only: bool,
    probe: &LoadingTargetProbe,
    calibration: Option<bool>,
) -> (LoadingPresentation, Option<LoadingReason>) {
    use LoadingPresentation::{Hidden, LoadingSuppressed, Visible};
    use LoadingReason::*;
    if loading.lifecycle == LoadingLifecycle::Started {
        return (Hidden, Some(AlreadyStarted));
    }
    if loading.lifecycle == LoadingLifecycle::Ended {
        return (
            Hidden,
            Some(if loading.end_cause == Some(LoadingEndCause::UserOptOut) {
                Disabled
            } else {
                SessionEnded
            }),
        );
    }
    if !loading.active {
        return (Hidden, loading.reason);
    }
    if !native {
        return (LoadingSuppressed, Some(Disabled));
    }
    if live_only {
        return (LoadingSuppressed, Some(LiveOnly));
    }
    let bounds = match probe {
        LoadingTargetProbe::Present { bounds, .. } => *bounds,
        _ => None,
    };
    let layout = layout_reason(loading, bounds, calibration);
    if layout == Some(UnsupportedLayout) {
        return (LoadingSuppressed, layout);
    }
    if !matches!(probe, LoadingTargetProbe::Present { .. }) {
        return (Hidden, Some(AwaitTarget));
    }
    if let Some(reason) = layout {
        return (LoadingSuppressed, Some(reason));
    }
    match probe {
        LoadingTargetProbe::Present {
            bounds: Some(_),
            foreground: true,
            ..
        } => (
            Visible,
            (loading.lifecycle == LoadingLifecycle::Reconnecting).then_some(Reconnecting),
        ),
        LoadingTargetProbe::Present { .. } => (LoadingSuppressed, Some(NotForeground)),
        _ => (Hidden, Some(AwaitTarget)),
    }
}

fn apply_presentation(
    loading: &mut LoadingState,
    presentation: LoadingPresentation,
    reason: Option<LoadingReason>,
    lifecycle_changed: bool,
) -> bool {
    let changed =
        lifecycle_changed || loading.presentation != presentation || loading.reason != reason;
    loading.presentation = presentation;
    loading.reason = reason;
    if changed {
        loading.revision += 1;
    }
    changed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PulseToken {
    generation: u64,
    epoch: u64,
    target: LoadingTarget,
}

fn pulse_is_current(loading: &LoadingState, token: PulseToken) -> bool {
    loading.active
        && loading.presentation == LoadingPresentation::Visible
        && loading.generation == token.generation
        && loading.pulse_epoch == token.epoch
        && remembered_target(loading) == Some(token.target)
        && loading.target_foreground
}

fn schedule_pulses(app: &Handle, token: PulseToken) {
    let origin = tokio::time::Instant::now();
    for delay in LOADSCREEN_TOPMOST_PULSE_MS {
        let handle = app.clone();
        app.runtime().spawn(async move {
            if sleep_until_changed(handle.backend().state, origin + Duration::from_millis(delay), |state| pulse_is_current(&state.loading.lock_recover(), token).then_some(false)).await != Slept::Elapsed { return; }
            let app = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                let state = app.backend().state;
                let eligible = state.overlays_enabled() && state.loadscreen_on.load(Ordering::Acquire)
                    && !(state.loadscreen_live.load(Ordering::Acquire) && state.loadscreen_live_only.load(Ordering::Acquire));
                if !eligible || !pulse_is_current(&state.loading.lock_recover(), token) { return; }
                if matches!(app.loadscreen_window().probe_loading_target(Some(token.target)),
                    LoadingTargetProbe::Present { target, bounds: Some(_), foreground: true } if target == token.target) {
                    app.loadscreen_window().reassert_topmost();
                    app.loadscreen_window().reassert_hardening();
                }
            });
        });
    }
}

/// Decides the loading-screen presentation from the current state and applies it
/// to the window. The job runs in the handle's turn: a sync queued meanwhile sees
/// this one's commit, so two syncs that change nothing do not both show the window
/// and schedule pulses, and no later sync hides the window between this one's
/// decision and its show.
pub fn sync_window(app: &Handle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = handle.backend().state;
        let (generation, revision, previous, active) = {
            let loading = state.loading.lock_recover();
            (
                loading.generation,
                loading.revision,
                remembered_target(&loading),
                loading.active,
            )
        };
        if !active {
            hide_loadscreen(&handle);
            return;
        }
        let probe = handle.loadscreen_window().probe_loading_target(previous);
        let calibration = *state.loading_calibration_enabled.lock_recover();
        let native = state.overlays_enabled() && state.loadscreen_on.load(Ordering::Acquire);
        let live_only = state.loadscreen_live.load(Ordering::Acquire) && state.loadscreen_live_only.load(Ordering::Acquire);
        let (value, token, bounds, presentation) = {
            let mut loading = state.loading.lock_recover();
            if loading.generation != generation || loading.revision != revision { return; }
            let (presentation, reason) = presentation_decision(&loading, native, live_only, &probe, calibration);
            let old_target = remembered_target(&loading);
            let (target, bounds, foreground) = match probe {
                LoadingTargetProbe::Present { target, bounds, foreground } => (Some(target), bounds, foreground),
                _ => (old_target, None, false),
            };
            let target_changed = old_target != target;
            if target_changed { loading.missing_process_checks = 0; }
            let trigger = presentation == LoadingPresentation::Visible && (target_changed || !loading.target_foreground
                || loading.presentation != LoadingPresentation::Visible);
            if target_changed || trigger || (loading.presentation == LoadingPresentation::Visible && presentation != LoadingPresentation::Visible)
                || (loading.target_foreground && !foreground) { loading.pulse_epoch += 1; }
            loading.target_hwnd = target.map(|t| t.hwnd);
            loading.target_pid = target.map(|t| t.pid);
            loading.target_foreground = foreground;
            let target_ready = loading.lifecycle == LoadingLifecycle::AwaitTarget && target.is_some();
            if target_ready { loading.lifecycle = LoadingLifecycle::Loading; }
            let changed = apply_presentation(&mut loading, presentation, reason, target_ready);
            let token = target.filter(|_| trigger).map(|target| PulseToken { generation: loading.generation, epoch: loading.pulse_epoch, target });
            (changed.then(|| payload(&loading)), token, bounds, presentation)
        };
        // The presentation commit emits, but deliberately queues no further sync.
        if let Some(value) = value { state.loading_changed.notify_waiters(); let _ = handle.backend().events.publish_sync(EventName::LoadingScreen, value); }
        if presentation == LoadingPresentation::Visible {
            let still_visible = {
                let loading = state.loading.lock_recover();
                loading.active && loading.generation == generation
                    && loading.presentation == LoadingPresentation::Visible
            };
            if !still_visible || !state.overlays_enabled() || !state.loadscreen_on.load(Ordering::Acquire)
                || (state.loadscreen_live.load(Ordering::Acquire) && state.loadscreen_live_only.load(Ordering::Acquire)) {
                hide_loadscreen(&handle); return;
            }
            let target = remembered_target(&state.loading.lock_recover());
            if !matches!(handle.loadscreen_window().probe_loading_target(target),
                LoadingTargetProbe::Present { target: current, bounds: Some(_), foreground: true } if Some(current) == target) {
                hide_loadscreen(&handle);
                return;
            }
            if let Some(bounds) = bounds {
                if let Ok(geometry_changed) = show_at_bounds(&handle, bounds) {
                    let token = if geometry_changed {
                        let mut loading = state.loading.lock_recover();
                        loading.pulse_epoch += 1;
                        remembered_target(&loading).map(|target| PulseToken { generation: loading.generation, epoch: loading.pulse_epoch, target })
                    } else { token };
                    if let Some(token) = token { schedule_pulses(&handle, token); }
                }
            }
        } else { hide_loadscreen(&handle); }
        handle.loadscreen_window().reassert_hardening();
    });
}

fn show_at_bounds(app: &Handle, bounds: RectPx) -> Result<bool, String> {
    let w = app.loadscreen_window();
    if !w.exists() {
        return Err("Loadscreen-Fenster fehlt".into());
    }
    let width = u32::try_from(bounds.right - bounds.left).map_err(|e| e.to_string())?;
    let height = u32::try_from(bounds.bottom - bounds.top).map_err(|e| e.to_string())?;
    if width == 0 || height == 0 {
        return Err("Kein sichtbarer Spielbereich".into());
    }
    let position_changed = w
        .outer_position()
        .map(|(x, y)| x != bounds.left || y != bounds.top)
        .unwrap_or(true);
    let size_changed = w
        .inner_size()
        .map(|(inner_width, inner_height)| inner_width != width || inner_height != height)
        .unwrap_or(true);
    let shown = !w.is_visible().unwrap_or(false);
    if position_changed {
        w.set_position(bounds.left, bounds.top);
    }
    if size_changed {
        w.set_size(width, height);
    }
    if position_changed || size_changed || shown {
        w.set_ignore_cursor_events(true);
    }
    if shown {
        w.show()?;
    }
    // A geometry no-op is never a z-order no-op. There is no false/true toggle.
    w.reassert_topmost();
    w.reassert_hardening();
    Ok(position_changed || size_changed || shown)
}

fn hide_loadscreen(app: &Handle) {
    let w = app.loadscreen_window();
    if w.exists() && w.is_visible().unwrap_or(true) {
        w.hide();
    }
}

#[cfg(test)]
mod master_tests {
    use super::*;

    fn fixture() -> LoadingState {
        let mut loading = LoadingState::default();
        activate(
            &mut loading,
            7,
            3,
            &Lcu {
                port: 1234,
                token: "fixture".into(),
            },
            false,
            99,
        );
        merge_roster(&mut loading, &session_fixture(), Some("own".into()));
        loading
    }

    fn session_fixture() -> Value {
        let team = |own: bool| {
            (0..5)
                .map(|slot| {
                    json!({"championId":100+slot,
            "puuid":if own && slot == 0 { "own".into() } else { format!("{own}-{slot}") }})
                })
                .collect::<Vec<_>>()
        };
        json!({"phase":"GameStart","gameData":{"gameId":99,"mapId":11,"queue":{"gameMode":"CLASSIC"},
            "teamOne":team(true),"teamTwo":team(false)}})
    }

    fn evidence<'a>(loading: &LoadingState, events: &'a [Value]) -> LoadingStartEvidence<'a> {
        LoadingStartEvidence {
            ticket: ticket(loading),
            bound_game_id: Some(99),
            events,
        }
    }

    fn target() -> LoadingTarget {
        LoadingTarget { hwnd: 17, pid: 21 }
    }
    fn visible_probe() -> LoadingTargetProbe {
        LoadingTargetProbe::Present {
            target: target(),
            bounds: Some(RectPx {
                left: 40,
                top: 50,
                right: 1960,
                bottom: 1130,
            }),
            foreground: true,
        }
    }

    #[test]
    fn loadscreen_activation_precedes_requests() {
        use futures_util::FutureExt;
        let mut loading = LoadingState::default();
        activate(
            &mut loading,
            1,
            2,
            &Lcu {
                port: 1,
                token: "synthetic".into(),
            },
            false,
            0,
        );
        let (release, response) = tokio::sync::oneshot::channel::<()>();
        let pending = async {
            let _ = response.await;
        };
        futures_util::pin_mut!(pending);
        assert_eq!(payload(&loading)["revision"], 1);
        assert_eq!(payload(&loading)["active"], true);
        assert_eq!(loading.lifecycle, LoadingLifecycle::AwaitTarget);
        assert!(pending.as_mut().now_or_never().is_none());
        release.send(()).unwrap();
    }

    #[tokio::test]
    async fn loadscreen_player_patches_publish_per_request() {
        use std::sync::{Arc, Mutex};
        let loading = Arc::new(Mutex::new(fixture()));
        let initial = loading.lock_recover().revision;
        let expected = ticket(&loading.lock_recover());
        let key = LoadingPlayerKey::Player("own".into(), 100);
        let (tx, rx) = tokio::sync::oneshot::channel::<Value>();
        let mut history = Some(rx);
        let commits = Arc::new(Mutex::new(Vec::new()));
        let observed = commits.clone();
        let state = loading.clone();
        let player = json!({"summonerId":1});
        let job = stream_player_stats(
            &player,
            &key,
            |path| {
                let history = if path.contains("match-history") {
                    history.take()
                } else {
                    None
                };
                async move {
                    if let Some(history) = history {
                        return history.await.ok();
                    }
                    if path.contains("summoners/puuid") {
                        Some(json!({"gameName":"fixture","summonerId":1}))
                    } else if path.contains("ranked-stats") {
                        Some(json!({"queueMap":{"RANKED_SOLO_5x5":{"tier":"GOLD"}}}))
                    } else {
                        Some(json!([{"championId":100,"championPoints":12}]))
                    }
                }
            },
            |patch| {
                let mut loading = state.lock_recover();
                if apply_player_patch(&mut loading, expected, &key, patch) {
                    loading.revision += 1;
                    observed.lock_recover().push(payload(&loading));
                }
            },
            || true,
        );
        let release_history = async {
            assert_eq!(
                commits.lock_recover().len(),
                3,
                "Name, Rang und Mastery vor hängender History"
            );
            assert_eq!(loading.lock_recover().players[0]["tier"], "GOLD");
            tx.send(json!({"games":{"games":[{"gameCreation":1,"participantIdentities":[{"participantId":1,"player":{"puuid":"own"}}],
                "participants":[{"participantId":1,"championId":100,"stats":{"win":true}}]}]}})).unwrap();
        };
        futures_util::join!(job, release_history);
        let commits = commits.lock_recover();
        assert_eq!(commits.len(), 4);
        for (index, value) in commits.iter().enumerate() {
            assert_eq!(value["revision"], initial + index as u64 + 1);
        }
        assert!(loading.lock_recover().active);
        assert_eq!(PLAYER_JOB_LIMIT, 4);
    }

    #[tokio::test]
    async fn loadscreen_player_request_failure_keeps_other_sources() {
        use std::cell::RefCell;
        let mut loading = fixture();
        let expected = ticket(&loading);
        let key = LoadingPlayerKey::Player("own".into(), 100);
        let seen = RefCell::new(Vec::new());
        let served = stream_player_stats(&json!({}),&key,|path| {
            seen.borrow_mut().push(path.clone());
            std::future::ready(if path.contains("ranked-stats") {
                Some(json!({"queueMap":{"RANKED_SOLO_5x5":{"tier":"GOLD","leaguePoints":"invalid"}}}))
            } else { None })
        },|patch| { if apply_player_patch(&mut loading,expected,&key,patch) { loading.revision+=1; } },||true).await;
        assert!(!served, "a failed identity lookup is worth another pass");
        assert!(loading.active);
        assert_eq!(loading.players[0]["tier"], "GOLD");
        assert!(loading.players[0]["lp"].is_null());
        assert!(seen
            .borrow()
            .iter()
            .any(|path| path.contains("match-history")));
        // Mastery is keyed by the summoner id, which only the failed lookup gives:
        // neither endpoint is asked about summoner 0.
        assert!(!seen
            .borrow()
            .iter()
            .any(|path| path.contains("champion-mastery")));
    }

    #[tokio::test]
    async fn loadscreen_player_patch_carries_the_previous_season_tier() {
        // The wire row carries prevTier and the profile path reads
        // previousSeasonEndTier; the live loadscreen patch must produce it too,
        // and must omit a NONE previous tier like ranked_queue does.
        let key = LoadingPlayerKey::Player("own".into(), 100);
        for (previous, expected) in [("GOLD", Some("GOLD")), ("NONE", None), ("", None)] {
            let mut loading = fixture();
            let expected_ticket = ticket(&loading);
            stream_player_stats(
                &json!({}),
                &key,
                |path| {
                    std::future::ready(if path.contains("ranked-stats") {
                        Some(json!({"queueMap":{"RANKED_SOLO_5x5":{
                            "tier":"GOLD","previousSeasonEndTier":previous
                        }}}))
                    } else {
                        None
                    })
                },
                |patch| {
                    apply_player_patch(&mut loading, expected_ticket, &key, patch);
                },
                || true,
            )
            .await;
            assert_eq!(
                loading.players[0]["prevTier"].as_str(),
                expected,
                "previousSeasonEndTier={previous:?}"
            );
        }
    }

    /// One stats pass against an LCU that fails the paths containing `failing`.
    async fn stats_pass(failing: &[&str]) -> bool {
        let key = LoadingPlayerKey::Player("own".into(), 100);
        stream_player_stats(
            &json!({}),
            &key,
            |path| {
                std::future::ready(if failing.iter().any(|part| path.contains(part)) {
                    None
                } else if path.contains("summoners/puuid") {
                    Some(json!({"gameName":"fixture","summonerId":5}))
                } else if path.contains("ranked-stats") {
                    Some(json!({"queueMap":{}}))
                } else if path.contains("champion-mastery") {
                    Some(json!([]))
                } else {
                    Some(json!({"games":{"games":[]}}))
                })
            },
            |_| {},
            || true,
        )
        .await
    }

    #[tokio::test]
    async fn loadscreen_player_is_served_once_identity_and_rank_answered() {
        assert!(stats_pass(&[]).await);
        assert!(!stats_pass(&["summoners/puuid"]).await);
        assert!(!stats_pass(&["ranked-stats"]).await);
        // Not every player has mastery or a history; that is no reason to ask again.
        assert!(stats_pass(&["champion-mastery", "match-history"]).await);
    }

    /// A pass that failed is repeated on the next roster pass, up to the last
    /// one; a new LCU connection asks again.
    #[test]
    fn loadscreen_player_stats_retry_failed_passes_until_the_last() {
        let key = LoadingPlayerKey::Player("own".into(), 100);
        let demand = LoadingDemand::default();
        let mut progress = PlayerStatsProgress::default();
        for _ in 1..PLAYER_STATS_PASSES {
            progress.record(7, key.clone(), demand, false);
            assert!(
                progress.pending(7, &key, demand),
                "a failed pass is repeated"
            );
        }
        progress.record(7, key.clone(), demand, false);
        assert!(
            !progress.pending(7, &key, demand),
            "the last failed pass gives up"
        );
        assert!(progress.pending(8, &key, demand), "a rebind asks again");
        progress.record(8, key.clone(), demand, true);
        assert!(
            !progress.pending(8, &key, demand),
            "a served player is done"
        );
    }

    #[test]
    fn history_only_wakes_when_its_first_consumer_appears_or_last_one_leaves() {
        let mut fields = LoadingDemand::default();
        assert!(apply_loading_setting(
            &mut fields,
            &keys::ls_field("kda"),
            None
        ));
        assert!(!apply_loading_setting(
            &mut fields,
            &keys::ls_field("form"),
            Some("1")
        ));
        assert!(!apply_loading_setting(
            &mut fields,
            &keys::ls_field("kda"),
            Some("0")
        ));
        assert!(fields.requests().history);
        assert!(apply_loading_setting(
            &mut fields,
            &keys::ls_field("form"),
            Some("0")
        ));
        assert!(!fields.requests().history);
    }

    #[tokio::test]
    async fn disabled_fields_skip_rank_and_history_but_keep_identity_and_mastery() {
        let key = LoadingPlayerKey::Player("own".into(), 100);
        for rank in [false, true] {
            for history in [false, true] {
                let mut paths = Vec::new();
                stream_player_stats_demand(
                    &json!({}),
                    &key,
                    StatsNeed { rank, history },
                    |path| {
                        let identity = path.contains("summoners/puuid");
                        paths.push(path);
                        std::future::ready(Some(if identity {
                            json!({"summonerId":5})
                        } else {
                            json!([])
                        }))
                    },
                    |_| {},
                    || true,
                )
                .await
                .unwrap();
                for (endpoint, expected) in [
                    ("summoners/puuid", true),
                    ("champion-mastery", true),
                    ("ranked-stats", rank),
                    ("match-history", history),
                ] {
                    assert_eq!(
                        paths.iter().filter(|path| path.contains(endpoint)).count(),
                        usize::from(expected),
                        "{endpoint}"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn loadscreen_player_jobs_never_exceed_four() {
        use std::cell::Cell;
        use std::rc::Rc;
        let active = Rc::new(Cell::new(0usize));
        let peak = Rc::new(Cell::new(0usize));
        let mut releases = Vec::new();
        let mut responses = Vec::new();
        for _ in 0..9 {
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            releases.push(tx);
            responses.push(rx);
        }
        let jobs = run_player_jobs(
            responses,
            |response| {
                let active = active.clone();
                let peak = peak.clone();
                async move {
                    active.set(active.get() + 1);
                    peak.set(peak.get().max(active.get()));
                    let _ = response.await;
                    active.set(active.get() - 1);
                }
            },
            |_| {},
        );
        let unblock = async {
            assert_eq!(active.get(), 4);
            for release in releases {
                let _ = release.send(());
            }
        };
        futures_util::join!(jobs, unblock);
        assert_eq!(peak.get(), 4);
        assert_eq!(active.get(), 0);
    }

    #[test]
    fn loadscreen_draft_identity_survives_slow_current_summoner() {
        let loading = fixture();
        let draft = LoadingDraftIdentity {
            queue_generation: 3,
            game_id: Some(99),
            own_puuid: Some("own".into()),
            local_cell_id: Some(0),
            draft: json!({"myTeam":[{"puuid":"own","cellId":0}]}),
            gameflow: Some(session_fixture()),
        };
        let mut cached = matching_draft(Some(draft), ticket(&loading), 99).unwrap();
        cached.draft["myTeam"][0]["championId"] = json!(103);
        let merged = merge_draft_gameflow(&cached).unwrap();
        assert_eq!(merged["gameData"]["teamOne"][0]["championId"], 103);
        let mut recovered = LoadingState {
            generation: 7,
            queue_generation: 3,
            active: true,
            ..Default::default()
        };
        assert!(merge_roster(
            &mut recovered,
            cached.gameflow.as_ref().unwrap(),
            cached.own_puuid
        ));
        assert_eq!(
            recovered
                .players
                .iter()
                .filter(|p| p["self"] == true)
                .count(),
            1
        );
    }

    #[test]
    fn loadscreen_missing_identity_recovers_same_generation() {
        let mut loading = fixture();
        loading.own_puuid = None;
        for p in &mut loading.players {
            p["self"] = json!(false);
        }
        assert!(merge_roster(&mut loading, &Value::Null, Some("own".into())));
        assert_eq!(loading.generation, 7);
        assert_eq!(
            loading.players.iter().filter(|p| p["self"] == true).count(),
            1
        );
    }

    #[test]
    fn loadscreen_old_draft_and_player_key_rejected() {
        let mut loading = fixture();
        let expected = ticket(&loading);
        let patch = Map::from_iter([("tier".into(), json!("GOLD"))]);
        assert!(!apply_player_patch(
            &mut loading,
            expected,
            &LoadingPlayerKey::Player("own".into(), 999),
            patch.clone()
        ));
        let old = LoadingRequestTicket {
            connection_revision: 0,
            ..expected
        };
        assert!(!apply_player_patch(
            &mut loading,
            old,
            &LoadingPlayerKey::Player("own".into(), 100),
            patch
        ));
        let draft = LoadingDraftIdentity {
            queue_generation: 2,
            game_id: Some(99),
            own_puuid: None,
            local_cell_id: None,
            draft: Value::Null,
            gameflow: None,
        };
        assert!(matching_draft(Some(draft.clone()), expected, 99).is_none());
        let wrong_game = LoadingDraftIdentity {
            queue_generation: expected.queue_generation,
            game_id: Some(100),
            ..draft
        };
        assert!(matching_draft(Some(wrong_game), expected, 99).is_none());
    }

    #[test]
    fn loadscreen_roster_refresh_keeps_matching_stats_and_rejects_changed_champion() {
        let mut loading = fixture();
        let expected = ticket(&loading);
        let key = LoadingPlayerKey::Player("own".into(), 100);
        assert!(apply_player_patch(
            &mut loading,
            expected,
            &key,
            Map::from_iter([("tier".into(), json!("GOLD"))])
        ));
        let mut session = session_fixture();
        assert!(!merge_roster(&mut loading, &session, Some("own".into())));
        assert_eq!(loading.players[0]["tier"], "GOLD");
        let mut partial = session.clone();
        partial["gameData"]["teamTwo"] = json!([]);
        assert!(!merge_roster(&mut loading, &partial, Some("own".into())));
        assert_eq!(loading.players.len(), 10);
        session["gameData"]["teamOne"][0]["championId"] = json!(999);
        assert!(merge_roster(&mut loading, &session, Some("own".into())));
        assert!(loading.players[0]["tier"].is_null());
        assert!(!apply_player_patch(
            &mut loading,
            expected,
            &key,
            Map::from_iter([("tier".into(), json!("MASTER"))])
        ));
    }

    #[test]
    fn loadscreen_game_start_event_at_zero_is_terminal() {
        let mut loading = fixture();
        let events = [json!({"EventName":"GameStart","EventTime":0})];
        let evidence = evidence(&loading, &events);
        assert!(apply_loading_start(&mut loading, &evidence));
        let revision = loading.revision;
        assert!(!apply_loading_start(&mut loading, &evidence));
        assert_eq!(loading.revision, revision);
        assert_eq!(loading.lifecycle, LoadingLifecycle::Started);
        assert!(!loading.active);
        assert!(loading.players.is_empty());
    }

    #[test]
    fn loadscreen_late_attach_requires_bound_positive_event() {
        let mut loading = fixture();
        loading.late_attach = true;
        let events = [json!({"EventName":"MinionsSpawning","EventTime":65})];
        assert_eq!(
            loading_start_decision(&loading, &evidence(&loading, &events)),
            Some(LoadingStartCause::LateAttachEvent)
        );
        for id in [None, Some(100)] {
            assert_eq!(
                loading_start_decision(
                    &loading,
                    &LoadingStartEvidence {
                        bound_game_id: id,
                        ..evidence(&loading, &events)
                    }
                ),
                None
            );
        }
        let zero = [json!({"EventName":"Other","EventTime":0})];
        assert_eq!(
            loading_start_decision(&loading, &evidence(&loading, &zero)),
            None
        );
        loading.late_attach = false;
        assert_eq!(
            loading_start_decision(&loading, &evidence(&loading, &events)),
            None
        );
    }

    #[test]
    fn loadscreen_historical_events_are_consumed() {
        let loading = fixture();
        let events = [
            json!({"EventName":"Other","EventTime":20}),
            json!({"EventName":"GameStart","EventTime":0}),
        ];
        assert_eq!(
            loading_start_decision(&loading, &evidence(&loading, &events)),
            Some(LoadingStartCause::GameStartEvent)
        );
        for events in [
            vec![],
            vec![json!({"EventName":"GameStart"})],
            vec![json!({"EventTime":1})],
            vec![json!({"EventName":"GameStart","EventTime":-1})],
            vec![json!({"EventName":"GameStart","EventTime":null})],
            vec![json!({"EventName":"GameStart","EventTime":f64::NAN})],
            vec![json!({"EventName":"GameStart","EventTime":f64::INFINITY})],
            vec![json!({"EventName":"","EventTime":3})],
        ] {
            assert_eq!(
                loading_start_decision(&loading, &evidence(&loading, &events)),
                None
            );
        }
        for stale in [
            LoadingRequestTicket {
                generation: 6,
                ..ticket(&loading)
            },
            LoadingRequestTicket {
                queue_generation: 2,
                ..ticket(&loading)
            },
            LoadingRequestTicket {
                connection_revision: 2,
                ..ticket(&loading)
            },
        ] {
            assert_eq!(
                loading_start_decision(
                    &loading,
                    &LoadingStartEvidence {
                        ticket: stale,
                        ..evidence(&loading, &events)
                    }
                ),
                None
            );
        }
    }

    #[test]
    fn loadscreen_positive_clock_before_game_start_stays_loading() {
        let mut loading = fixture();
        let before = payload(&loading);
        for raw in [
            json!({"gameData":{"gameTime":42},"events":{"Events":[]}}),
            json!({"gameData":{"gameTime":42},"events":{"Events":[{"EventName":"Other","EventTime":42}]}}),
        ] {
            let events = raw["events"]["Events"].as_array().unwrap();
            assert!(!apply_loading_start(
                &mut loading,
                &evidence(&fixture(), events)
            ));
            assert_eq!(payload(&loading), before);
        }
        let events = [json!({"EventName":"GameStart","EventTime":0})];
        let expected = evidence(&loading, &events);
        assert!(apply_loading_start(&mut loading, &expected));
    }

    #[test]
    fn loadscreen_reconnect_preserves_generation() {
        let mut loading = fixture();
        let before = loading.players.clone();
        let old = ticket(&loading);
        assert!(rebind_loading(
            &mut loading,
            &Lcu {
                port: 2222,
                token: "rebound".into()
            }
        ));
        assert_eq!(loading.generation, old.generation);
        assert_eq!(loading.connection_revision, old.connection_revision + 1);
        assert!(!matches_ticket(&loading, old));
        apply_phase(&mut loading, loading_phase("Reconnect"));
        apply_phase(&mut loading, loading_phase("InProgress"));
        assert_eq!(loading.players, before);
        assert_eq!(loading.lifecycle, LoadingLifecycle::AwaitTarget);
        assert!(!loading.late_attach);
    }

    #[test]
    fn loadscreen_disabled_session_still_remembers_bound_start() {
        let mut loading = fixture();
        terminal(&mut loading, LoadingEndCause::UserOptOut);
        let events = [json!({"EventName":"GameStart","EventTime":0})];
        let expected = evidence(&loading, &events);
        assert!(apply_loading_start(&mut loading, &expected));
        assert_eq!(loading.started_game_id, 99);
        assert_eq!(loading.lifecycle, LoadingLifecycle::Started);
        assert!(!loading.active);
    }

    #[test]
    fn loadscreen_reconnect_after_started_remains_terminal() {
        let mut loading = fixture();
        let events = [json!({"EventName":"GameStart","EventTime":0})];
        let expected = evidence(&loading, &events);
        apply_loading_start(&mut loading, &expected);
        let before = payload(&loading);
        assert!(!rebind_loading(
            &mut loading,
            &Lcu {
                port: 2,
                token: "other".into()
            }
        ));
        assert!(!apply_phase(&mut loading, LoadingPhase::Reconnect));
        assert!(!apply_phase(&mut loading, LoadingPhase::Running));
        assert_eq!(payload(&loading), before);
    }

    #[test]
    fn loadscreen_phase_classifier_has_only_explicit_end_evidence() {
        for phase in ["", "Lobby", "None", "Unexpected"] {
            assert_eq!(loading_phase(phase), LoadingPhase::Other);
        }
        for phase in ["PreEndOfGame", "EndOfGame", "TerminatedInError"] {
            assert_eq!(loading_phase(phase), LoadingPhase::End);
        }
        assert_eq!(loading_phase("ChampSelect"), LoadingPhase::Prepare);
        assert_eq!(loading_phase("GameStart"), LoadingPhase::Running);
        assert_eq!(loading_phase("InProgress"), LoadingPhase::Running);
        assert_eq!(loading_phase("Reconnect"), LoadingPhase::Reconnect);
    }

    #[test]
    fn loadscreen_transport_error_is_not_end() {
        let mut loading = fixture();
        let players = loading.players.clone();
        for _ in 0..40 {
            apply_phase(&mut loading, LoadingPhase::Reconnect);
            apply_phase(&mut loading, loading_phase(""));
            loading.missing_process_checks = next_missing_process_checks(
                loading.missing_process_checks,
                true,
                &LoadingTargetProbe::Unknown,
            );
        }
        assert!(loading.active);
        assert_eq!(loading.players, players);
        assert_eq!(loading.generation, 7);
    }

    #[test]
    fn loadscreen_process_exit_needs_three_confirmed_absences() {
        let mut count = 0;
        for _ in 0..20 {
            count = next_missing_process_checks(count, true, &LoadingTargetProbe::Unknown);
        }
        assert_eq!(count, 0, "unsichere Proben zählen nie");
        for _ in 0..20 {
            count = next_missing_process_checks(count, false, &LoadingTargetProbe::Absent);
        }
        assert_eq!(
            count, 0,
            "nie gebundenes Ziel bleibt AwaitTarget, auch bei Absent"
        );
        for expected in 1..=2 {
            count = next_missing_process_checks(count, true, &LoadingTargetProbe::Absent);
            assert_eq!(count, expected);
        }
        assert_eq!(
            next_missing_process_checks(count, true, &LoadingTargetProbe::Unknown),
            0
        );
        assert_eq!(
            next_missing_process_checks(count, true, &visible_probe()),
            0
        );
        let minimized = LoadingTargetProbe::Present {
            target: target(),
            bounds: None,
            foreground: false,
        };
        assert_eq!(next_missing_process_checks(count, true, &minimized), 0);
        count = 0;
        for _ in 0..3 {
            count = next_missing_process_checks(count, true, &LoadingTargetProbe::Absent);
        }
        assert_eq!(count, 3);
    }

    #[test]
    fn loadscreen_alt_tab_preserves_generation_and_roster() {
        let loading = fixture();
        let probe = LoadingTargetProbe::Present {
            target: target(),
            bounds: None,
            foreground: false,
        };
        let decision = presentation_decision(&loading, true, false, &probe, Some(false));
        assert_eq!(
            decision,
            (
                LoadingPresentation::LoadingSuppressed,
                Some(LoadingReason::NotForeground)
            )
        );
        assert!(loading.active);
        assert_eq!(
            presentation_decision(&loading, true, false, &visible_probe(), Some(false)),
            (LoadingPresentation::Visible, None)
        );
        assert_eq!(loading.players.len(), 10);
    }

    #[test]
    fn loadscreen_pulses_are_absolute_and_session_bound() {
        assert_eq!(LOADSCREEN_TOPMOST_PULSE_MS, [150, 400]);
        let mut loading = fixture();
        loading.presentation = LoadingPresentation::Visible;
        loading.target_hwnd = Some(target().hwnd);
        loading.target_pid = Some(target().pid);
        loading.target_foreground = true;
        let token = PulseToken {
            generation: 7,
            epoch: 0,
            target: target(),
        };
        assert!(pulse_is_current(&loading, token));
        loading.revision += 1;
        assert!(pulse_is_current(&loading, token));
        loading.pulse_epoch += 1;
        assert!(!pulse_is_current(&loading, token));
        loading.pulse_epoch = 0;
        loading.target_foreground = false;
        assert!(!pulse_is_current(&loading, token));
        loading.target_foreground = true;
        loading.target_pid = Some(22);
        assert!(!pulse_is_current(&loading, token));
        loading.target_pid = Some(target().pid);
        loading.target_hwnd = Some(18);
        assert!(!pulse_is_current(&loading, token));
        loading.target_hwnd = Some(target().hwnd);
        loading.presentation = LoadingPresentation::LoadingSuppressed;
        assert!(!pulse_is_current(&loading, token));
        loading.presentation = LoadingPresentation::Visible;
        loading.active = false;
        assert!(!pulse_is_current(&loading, token));
    }

    #[test]
    fn loadscreen_snapshot_reason_matrix() {
        let mut loading = fixture();
        let revision = loading.revision;
        assert!(apply_presentation(
            &mut loading,
            LoadingPresentation::Visible,
            None,
            false
        ));
        assert_eq!(loading.revision, revision + 1);
        assert!(!apply_presentation(
            &mut loading,
            LoadingPresentation::Visible,
            None,
            false
        ));
        let replay = payload(&loading);
        assert_eq!(payload(&loading), replay);
        assert_eq!(loading.revision, revision + 1);
        for (native, live_only, reason) in [
            (false, false, LoadingReason::Disabled),
            (true, true, LoadingReason::LiveOnly),
        ] {
            assert_eq!(
                presentation_decision(&loading, native, live_only, &visible_probe(), Some(false)).1,
                Some(reason)
            );
            assert!(loading.active);
        }
        loading.mode = Some("KIWI".into());
        assert_eq!(
            presentation_decision(&loading, true, false, &visible_probe(), Some(false)).1,
            Some(LoadingReason::UnsupportedLayout)
        );
        loading.mode = Some("CLASSIC".into());
        loading.players.clear();
        assert_eq!(
            layout_reason(&loading, None, None),
            Some(LoadingReason::RosterPending)
        );
        loading = fixture();
        let wide = RectPx {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1080,
        };
        assert_ne!(
            layout_reason(&loading, Some(wide), None),
            Some(LoadingReason::UnsupportedLayout)
        );
        terminal(&mut loading, LoadingEndCause::UserOptOut);
        assert_eq!(
            presentation_decision(&loading, true, false, &visible_probe(), Some(false)).1,
            Some(LoadingReason::Disabled)
        );
    }

    #[test]
    fn loadscreen_geometry_is_client_bound() {
        let loading = fixture();
        let probe = LoadingTargetProbe::Present {
            target: target(),
            bounds: None,
            foreground: true,
        };
        assert_ne!(
            presentation_decision(&loading, true, false, &probe, Some(false)).0,
            LoadingPresentation::Visible
        );
        assert_ne!(
            presentation_decision(
                &loading,
                true,
                false,
                &LoadingTargetProbe::Unknown,
                Some(false)
            )
            .0,
            LoadingPresentation::Visible
        );
        assert_eq!(
            presentation_decision(&loading, true, false, &visible_probe(), Some(false)).0,
            LoadingPresentation::Visible
        );
    }

    #[test]
    fn loadscreen_calibration_requires_explicit_boolean() {
        assert!(calibration_value(Some(r#"{"enabled":true}"#)));
        for value in [
            None,
            Some("broken"),
            Some("null"),
            Some(r#"{"enabled":"true"}"#),
            Some(r#"{"enabled":false}"#),
        ] {
            assert!(!calibration_value(value));
        }
    }

    #[test]
    fn loadscreen_snapshot_envelope_is_complete() {
        let mut loading = fixture();
        let value = payload(&loading);
        let keys: HashSet<_> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            HashSet::from([
                "active",
                "generation",
                "revision",
                "lifecycle",
                "presentation",
                "reason",
                "mode",
                "mapId",
                "players"
            ])
        );
        assert_eq!(value["players"].as_array().unwrap().len(), 10);
        terminal(&mut loading, LoadingEndCause::PhaseEnded);
        assert_eq!(payload(&loading)["players"], json!([]));
    }

    #[test]
    fn master_off_preserves_loading_data_for_live_tab_and_individual_opt_ins() {
        let state = AppState::default();
        assert!(enabled(&state));
        state.loadscreen_live.store(true, Ordering::Release);
        state.loading.lock_recover().active = true;
        state.set_overlay_control(false);
        assert!(enabled(&state));
        assert!(state.loading.lock_recover().active);
        assert!(state.loadscreen_on.load(Ordering::Acquire));
        assert!(state.loadscreen_live.load(Ordering::Acquire));
        state.loadscreen_live.store(false, Ordering::Release);
        assert!(!enabled(&state));
        state.set_overlay_control(true);
        assert!(enabled(&state));
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::host::fake::{handle, FakeWindow};

    fn bounds() -> RectPx {
        RectPx {
            left: 10,
            top: 20,
            right: 1930,
            bottom: 1100,
        }
    }

    #[tokio::test]
    async fn a_hidden_window_is_moved_resized_and_shown_in_that_order() {
        let (app, log) = handle(FakeWindow {
            position: Some((0, 0)),
            size: Some((100, 100)),
            visible: Some(false),
            ..Default::default()
        });
        assert_eq!(show_at_bounds(&app, bounds()), Ok(true));
        assert_eq!(
            *log.lock().unwrap(),
            [
                "set_position(10,20)",
                "set_size(1920,1080)",
                "set_ignore_cursor_events(true)",
                "show",
                "reassert_topmost",
                "reassert_hardening",
            ]
        );
    }

    #[tokio::test]
    async fn an_unchanged_window_is_a_geometry_no_op_but_never_a_z_order_no_op() {
        let (app, log) = handle(FakeWindow {
            position: Some((10, 20)),
            size: Some((1920, 1080)),
            visible: Some(true),
            ..Default::default()
        });
        assert_eq!(show_at_bounds(&app, bounds()), Ok(false));
        assert_eq!(
            *log.lock().unwrap(),
            ["reassert_topmost", "reassert_hardening"]
        );
    }

    #[tokio::test]
    async fn unreadable_window_geometry_counts_as_changed() {
        let (app, log) = handle(FakeWindow {
            visible: Some(true),
            ..Default::default()
        });
        assert_eq!(show_at_bounds(&app, bounds()), Ok(true));
        let log = log.lock().unwrap();
        assert!(log.contains(&"set_position(10,20)".to_string()));
        assert!(log.contains(&"set_size(1920,1080)".to_string()));
        assert!(!log.contains(&"show".to_string()));
    }

    #[tokio::test]
    async fn a_missing_window_or_an_empty_game_area_is_an_error_without_window_calls() {
        let (app, log) = handle(FakeWindow {
            missing: true,
            ..Default::default()
        });
        assert_eq!(
            show_at_bounds(&app, bounds()),
            Err("Loadscreen-Fenster fehlt".to_string())
        );
        let (app, empty_log) = handle(FakeWindow::default());
        let empty = RectPx {
            right: 10,
            bottom: 20,
            ..bounds()
        };
        assert_eq!(
            show_at_bounds(&app, empty),
            Err("Kein sichtbarer Spielbereich".to_string())
        );
        let inverted = RectPx {
            right: 0,
            ..bounds()
        };
        assert!(show_at_bounds(&app, inverted).is_err());
        assert!(log.lock().unwrap().is_empty());
        assert!(empty_log.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn hiding_touches_only_a_window_that_is_not_known_to_be_hidden() {
        for (visible, hidden) in [(Some(true), true), (None, true), (Some(false), false)] {
            let (app, log) = handle(FakeWindow {
                visible,
                ..Default::default()
            });
            hide_loadscreen(&app);
            assert_eq!(log.lock().unwrap().contains(&"hide".to_string()), hidden);
        }
        let (app, log) = handle(FakeWindow {
            missing: true,
            ..Default::default()
        });
        hide_loadscreen(&app);
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn no_loading_worker_without_a_consumer_and_opt_out_cancels_pending_work() {
        use futures_util::FutureExt;
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let (app, _) = handle(FakeWindow::default());
                let backend = app.backend();
                let state = backend.state;
                let lcu = Lcu {
                    port: 1,
                    token: "fixture".into(),
                };
                state.loadscreen_on.store(false, Ordering::Release);
                state.loadscreen_live.store(false, Ordering::Release);
                start_loading(&app, &lcu);
                let generation = state.loading.lock_recover().generation;
                assert!(run_loading(app.clone(), generation)
                    .now_or_never()
                    .is_some());
                assert_eq!(backend.events.live_subscriptions(), 0);
                state.loadscreen_on.store(true, Ordering::Release);
                start_loading(&app, &lcu);
                let expected = request_ticket(&app);
                let mut request =
                    std::pin::pin!(while_current(&app, expected, std::future::pending::<()>()));
                assert!(request.as_mut().now_or_never().is_none());
                state.loadscreen_on.store(false, Ordering::Release);
                finish_loading(&app);
                assert_eq!(request.now_or_never(), Some(None));
                assert_eq!(
                    pause(&app, expected.generation, None, ROSTER_POLL).now_or_never(),
                    Some(false)
                );
                tokio::task::yield_now().await;
                assert_eq!(backend.events.live_subscriptions(), 0);
                state.loadscreen_live.store(true, Ordering::Release);
                start_loading(&app, &lcu);
                assert!(state.loading.lock_recover().active);
                assert_ne!(request_ticket(&app).generation, expected.generation);
            });
    }

    #[tokio::test]
    async fn the_loading_screen_replay_goes_out_on_the_event_bus() {
        let (app, _log) = handle(FakeWindow::default());
        let mut events = app.backend().events.subscribe();
        replay_loading_screen(&app);
        let event = events.try_recv().unwrap();
        assert_eq!(event.name, EventName::LoadingScreen);
        let payload: Value = serde_json::from_str(&event.payload.to_string()).unwrap();
        assert_eq!(payload["active"], false);
        assert_eq!(payload["players"], json!([]));
    }
}
