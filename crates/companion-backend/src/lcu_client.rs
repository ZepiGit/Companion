use crate::data_dragon::ChampMap;

use crate::host::Handle;
use crate::local_http::local_client;
use crate::lock_ext::{LockExt, RwLockExt};
use crate::state::{AppState, Lcu, QueueModeState};
use companion_ipc::EventName;
use serde_json::{json, Value};

use crate::game_watcher::{
    emit_status, lcu_auth, lcu_idle_backoff, spawn_history_sync, sync_history, SyncTrigger,
};

use futures_util::{SinkExt, StreamExt};
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

fn emit_runtime_event(app: &Handle, event: EventName, mut payload: Value) {
    let state = app.backend().state;
    if event == EventName::ChampSelect {
        {
            let queue = state.queue_mode.lock_recover();
            let mut runtime = state.runtime.lock_recover();
            if payload["active"] == true {
                if payload["contextGeneration"].as_u64() != Some(queue.generation) {
                    return;
                }
                // The fetch can finish between draft parsing and commit.
                apply_draft_context(&mut payload, &queue);
            }
            payload["seq"] = json!(state.champ_select_seq.fetch_add(1, Ordering::AcqRel) + 1);
            runtime.champ_select = Some(payload.clone());
        }
        let _ = app.backend().events.publish_sync(event, payload);
        return;
    }
    {
        let mut runtime = state.runtime.lock_recover();
        match event {
            EventName::Gameflow => runtime.gameflow = Some(payload.clone()),
            EventName::Locale => runtime.locale = Some(payload.clone()),
            EventName::Summoner => runtime.summoner = Some(payload.clone()),
            _ => {}
        }
    }
    let _ = app.backend().events.publish_sync(event, payload);
}

fn begin_queue_session(state: &AppState) -> u64 {
    let mut queue = state.queue_mode.lock_recover();
    let generation = state.queue_generation.fetch_add(1, Ordering::SeqCst) + 1;
    state.loading_changed.notify_waiters();
    *queue = QueueModeState {
        generation,
        ..Default::default()
    };
    generation
}

fn invalidate_queue_session(state: &AppState) {
    let _ = begin_queue_session(state);
}

#[cfg(test)]
fn queue_context(session: &Value, generation: u64) -> QueueModeState {
    queue_context_for_owner(session, generation, None)
}

fn queue_context_for_owner(
    session: &Value,
    generation: u64,
    own_puuid: Option<&str>,
) -> QueueModeState {
    let game = &session["gameData"];
    let queue = &game["queue"];
    let raw_mode = queue["gameMode"]
        .as_str()
        .filter(|mode| !mode.is_empty())
        .or_else(|| game["gameMode"].as_str())
        .unwrap_or("");
    let queue_id = queue["id"].as_i64().or_else(|| game["queueId"].as_i64());
    let own = own_puuid.filter(|id| !id.is_empty());
    let mut matches = ["teamOne", "teamTwo"]
        .into_iter()
        .flat_map(|team| game[team].as_array().into_iter().flatten())
        .filter(|player| own.is_some() && player["puuid"].as_str() == own);
    let local_champion_id = matches
        .next()
        .and_then(|player| player["championId"].as_i64())
        .filter(|id| *id > 0)
        .filter(|_| matches.next().is_none());
    let running = matches!(
        session["phase"].as_str(),
        Some("GameStart" | "InProgress" | "Reconnect")
    );
    QueueModeState {
        generation,
        mode: raw_mode.to_string(),
        queue_id,
        map_id: game["mapId"]
            .as_i64()
            .or_else(|| queue["mapId"].as_i64())
            .filter(|id| *id > 0),
        game_id: game["gameId"]
            .as_i64()
            .or_else(|| game["game"]["gameId"].as_i64())
            .filter(|id| *id > 0),
        game_patch: game["gameVersion"]
            .as_str()
            .or_else(|| game["gamePatch"].as_str())
            .filter(|patch| !patch.is_empty())
            .map(str::to_string),
        mode_variant: game["modeVariant"]
            .as_str()
            .filter(|variant| !variant.is_empty())
            .map(str::to_string),
        local_champion_id,
        own_roster_proven: running && local_champion_id.is_some(),
        ..Default::default()
    }
}

fn update_queue_mode(state: &AppState, mut context: QueueModeState) -> bool {
    let mut queue = state.queue_mode.lock_recover();
    if state.queue_generation.load(Ordering::SeqCst) != context.generation
        || queue.generation != context.generation
        || matches!((queue.game_id, context.game_id), (Some(old), Some(new)) if old != new)
    {
        return false;
    }
    // A late metadata response must not erase draft or phase evidence seen in the
    // meantime. An own roster match is stronger than a pick.
    context.phase = queue.phase.clone();
    context.draft_transition = queue.draft_transition;
    context.game_id = context.game_id.or(queue.game_id);
    context.queue_id = context.queue_id.or(queue.queue_id);
    context.map_id = context.map_id.or(queue.map_id);
    if context.mode.is_empty() {
        context.mode.clone_from(&queue.mode);
    }
    if context.game_patch.is_none() {
        context.game_patch.clone_from(&queue.game_patch);
    }
    if context.mode_variant.is_none() {
        context.mode_variant.clone_from(&queue.mode_variant);
    }
    if context.local_champion_id.is_none()
        || (queue.own_roster_proven && !context.own_roster_proven)
    {
        context.local_champion_id = queue.local_champion_id;
        context.own_roster_proven = queue.own_roster_proven;
    }
    *queue = context;
    true
}

/// Only consumes a gameflow response that was requested anyway.
/// The loading screen and the queue fetch share the same generation commit.
pub(crate) fn observe_gameflow_session(
    state: &AppState,
    generation: u64,
    session: &Value,
) -> Option<QueueModeState> {
    let own = state.own_puuid.lock_recover().clone();
    let own = own.or_else(|| {
        let loading = state.loading.lock_recover();
        (loading.queue_generation == generation)
            .then(|| loading.own_puuid.clone())
            .flatten()
    });
    let own = own.or_else(|| {
        let cache = state.loading_draft.lock_recover();
        cache
            .as_ref()
            .filter(|draft| draft.queue_generation == generation)
            .and_then(|draft| draft.own_puuid.clone())
    });
    let context = queue_context_for_owner(session, generation, own.as_deref());
    if !update_queue_mode(state, context) {
        return None;
    }
    let queue = state.queue_mode.lock_recover().clone();
    if queue.generation != generation {
        return None;
    }
    {
        let mut cached = state.loading_draft.lock_recover();
        if cached.is_none()
            && queue.phase == "ChampSelect"
            && (session["gameData"]["teamOne"].is_array()
                || session["gameData"]["teamTwo"].is_array())
        {
            *cached = Some(crate::state::LoadingDraftIdentity {
                queue_generation: generation,
                game_id: queue.game_id,
                own_puuid: own.clone(),
                local_cell_id: None,
                draft: Value::Null,
                gameflow: Some(session.clone()),
            });
        }
        if let Some(draft) = cached.as_mut().filter(|draft| {
            draft.queue_generation == generation
                && !matches!((draft.game_id, queue.game_id), (Some(a), Some(b)) if a != b)
        }) {
            draft.game_id = queue.game_id.or(draft.game_id);
            if own.is_some() {
                draft.own_puuid = own;
            }
            if session["gameData"]["teamOne"].is_array()
                || session["gameData"]["teamTwo"].is_array()
            {
                draft.gameflow = Some(session.clone());
            }
        }
    }
    Some(queue)
}

pub(crate) fn replace_loading_gameflow(
    state: &AppState,
    expected_generation: u64,
    session: &Value,
) -> bool {
    if state.queue_generation.load(Ordering::SeqCst) != expected_generation {
        return false;
    }
    let own = state.own_puuid.lock_recover().clone();
    let mut queue = state.queue_mode.lock_recover();
    if queue.generation != expected_generation {
        return false;
    }
    let generation = state.queue_generation.fetch_add(1, Ordering::SeqCst) + 1;
    state.loading_changed.notify_waiters();
    *queue = queue_context_for_owner(session, generation, own.as_deref());
    queue.phase = session["phase"].as_str().unwrap_or("").to_string();
    true
}

fn observe_queue_phase(state: &AppState, phase: &str) {
    let mut queue = state.queue_mode.lock_recover();
    if queue.phase == "ChampSelect" && matches!(phase, "GameStart" | "InProgress" | "Reconnect") {
        queue.draft_transition = true;
    }
    queue.phase = phase.to_string();
}

fn observe_draft_champion(state: &AppState, data: &Value) {
    let cell = data["localPlayerCellId"].as_i64();
    let champion = cell
        .and_then(|cell| {
            data["myTeam"]
                .as_array()?
                .iter()
                .find(|player| player["cellId"].as_i64() == Some(cell))
        })
        .and_then(|player| player["championId"].as_i64())
        .filter(|id| *id > 0);
    let mut queue = state.queue_mode.lock_recover();
    if queue.phase == "ChampSelect" {
        queue.local_champion_id = champion;
        queue.own_roster_proven = false;
    }
}

fn current_select_mode(queue: &QueueModeState) -> &'static str {
    crate::game_context::mode_with_map(queue.queue_id, &queue.mode, queue.map_id)
}

fn apply_draft_context(payload: &mut Value, queue: &QueueModeState) -> bool {
    let mode = current_select_mode(queue);
    let role = if mode == "RIFT" {
        crate::game_context::role(payload["rawPosition"].as_str().unwrap_or(""))
    } else {
        None
    };
    let mut changed = false;
    for (key, value) in [
        ("mode", json!(mode)),
        ("gameMode", json!(queue.mode)),
        ("queueId", json!(queue.queue_id)),
        ("mapId", json!(queue.map_id)),
        ("gameId", json!(queue.game_id)),
        ("gamePatch", json!(queue.game_patch)),
        ("modeVariant", json!(queue.mode_variant)),
        ("contextGeneration", json!(queue.generation)),
        ("role", json!(role)),
        ("position", json!(role)),
    ] {
        if payload.get(key) != Some(&value) {
            payload[key] = value;
            changed = true;
        }
    }
    for team in ["myTeam", "theirTeam", "enemyPositions"] {
        for player in payload[team].as_array_mut().into_iter().flatten() {
            for (field, raw_field) in if team == "enemyPositions" {
                &[("position", "rawPosition")][..]
            } else {
                &[
                    ("assignedPosition", "rawAssignedPosition"),
                    ("selectedPosition", "rawSelectedPosition"),
                ][..]
            } {
                let role = if mode == "RIFT" {
                    crate::game_context::role(player[*raw_field].as_str().unwrap_or(""))
                } else {
                    None
                };
                let value = json!(role);
                if player.get(*field) != Some(&value) {
                    player[*field] = value;
                    changed = true;
                }
            }
        }
    }
    changed
}

fn refresh_draft_context(state: &AppState, queue: &QueueModeState) -> Option<Value> {
    let mut runtime = state.runtime.lock_recover();
    let payload = runtime.champ_select.as_mut()?;
    if state.queue_generation.load(Ordering::SeqCst) != queue.generation
        || payload["contextGeneration"].as_u64() != Some(queue.generation)
        || payload["active"] != true
        || !apply_draft_context(payload, queue)
    {
        return None;
    }
    payload["seq"] = json!(state.champ_select_seq.fetch_add(1, Ordering::AcqRel) + 1);
    Some(payload.clone())
}

pub(crate) async fn lcu_lifecycle(app: Handle, champs: ChampMap) {
    let state = app.backend().state;
    let mut idle_streak: u32 = 0;
    loop {
        // Wakes the live poller, which has no timer of its own while idle: a game
        // that runs without a client is found by this loop.
        let game_running = app.league_game_pid().is_some();
        if game_running {
            state.live_changed.notify_one();
        }
        // The probes stat up to 37 paths and read each hit; a mapped network
        // drive or a slow RIOT_LOL_DIR can hold that for seconds, so it runs
        // on the blocking pool and this worker stays free for the other tasks.
        // A panic in the probe counts as "no client found" for this pass.
        let candidates = tokio::task::spawn_blocking(find_lockfiles)
            .await
            .unwrap_or_default();
        if candidates.is_empty() {
            emit_status(&app, "lcu", "client_offline");
            let delay = lcu_idle_backoff(idle_streak);
            tokio::time::sleep(if game_running {
                delay.min(Duration::from_secs(5))
            } else {
                delay
            })
            .await;
            idle_streak = idle_streak.saturating_add(1);
            continue;
        }

        let mut had_live_connection = false;
        let mut candidate_offset = 0usize;
        while candidate_offset < candidates.len() {
            let Some(relative_index) =
                responsive_candidate_index(&candidates[candidate_offset..], |lcu| async move {
                    probe_lcu(&lcu).await
                })
                .await
            else {
                break;
            };
            let candidate_index = candidate_offset + relative_index;
            candidate_offset = candidate_index + 1;
            let candidate = &candidates[candidate_index];
            emit_status(&app, "lcu", "connecting");
            let result = run_lcu(&app, &candidate.lcu, &champs).await;
            let was_connected = state.current_lcu.lock_recover().is_some();

            // Clear snapshot data before the disconnect status, so a late
            // frontend_ready cannot restore an old session.
            {
                let mut runtime = state.runtime.lock_recover();
                runtime.gameflow = None;
                runtime.summoner = None;
                runtime.champ_select = None;
            }
            // The runtime UI is cleared. The occupied match and queue survive transport
            // drops, for Loading and LiveSession::bind_lcu.
            *state.current_lcu.lock_recover() = None;
            *state.own_puuid.lock_recover() = None;
            state.live_changed.notify_one();
            crate::data_dragon::refresh(&app);
            clear_champ_select(&app);
            // The game process can keep loading during an LCU reconnect.
            crate::loadscreen_manager::sync_window(&app);

            if was_connected {
                had_live_connection = true;
                let reason = result
                    .err()
                    .map(|error| error.to_string())
                    .unwrap_or_else(|| "websocket closed".into());
                emit_status(&app, "lcu", &format!("disconnected: {reason}"));
                break;
            }
            // The candidate answered the REST probe but failed before the WebSocket
            // connect. Without a pause, continue with the next lockfile.
        }

        if had_live_connection {
            idle_streak = 0;
            tokio::time::sleep(Duration::from_secs(3)).await;
        } else {
            emit_status(&app, "lcu", "client_offline");
            let delay = lcu_idle_backoff(idle_streak);
            tokio::time::sleep(if game_running {
                delay.min(Duration::from_secs(5))
            } else {
                delay
            })
            .await;
            idle_streak = idle_streak.saturating_add(1);
        }
    }
}

async fn probe_lcu(lcu: &Lcu) -> bool {
    local_client()
        .get(format!(
            "https://127.0.0.1:{}/riotclient/region-locale",
            lcu.port
        ))
        .header(
            "Authorization",
            format!("Basic {}", crate::game_watcher::lcu_auth(lcu)),
        )
        .send()
        .await
        .is_ok_and(|response| response.status().is_success())
}

async fn responsive_candidate_index<F, Fut>(
    candidates: &[LcuCandidate],
    mut probe: F,
) -> Option<usize>
where
    F: FnMut(Lcu) -> Fut,
    Fut: Future<Output = bool>,
{
    for (index, candidate) in candidates.iter().enumerate() {
        if probe(candidate.lcu.clone()).await {
            return Some(index);
        }
    }
    None
}

async fn run_lcu(app: &Handle, lcu: &Lcu, champs: &ChampMap) -> anyhow::Result<()> {
    let state = app.backend().state;
    let auth = lcu_auth(lcu);
    let http = local_client();

    // Read the current phase once over REST (WS only delivers changes)
    let phase: Value = http
        .get(format!(
            "https://127.0.0.1:{}/lol-gameflow/v1/gameflow-phase",
            lcu.port
        ))
        .header("Authorization", format!("Basic {auth}"))
        .send()
        .await?
        .json()
        .await?;
    emit_runtime_event(app, EventName::Gameflow, json!({ "phase": phase }));
    // A session this phase opens is not fetched here: no transport is current
    // before the handshake, so its reply would be dropped. The context of every
    // occupied phase is fetched once this connection is current, below.
    let _ = handle_phase(app, lcu, phase.as_str().unwrap_or(""));

    // Game language (for example en_GB, de_DE). The frontend uses it to load
    // the matching localized item database. Read-only, Vanguard-safe.
    if let Ok(resp) = http
        .get(format!(
            "https://127.0.0.1:{}/riotclient/region-locale",
            lcu.port
        ))
        .header("Authorization", format!("Basic {auth}"))
        .send()
        .await
    {
        if let Ok(v) = resp.json::<Value>().await {
            if let Some(loc) = v["locale"].as_str() {
                emit_runtime_event(app, EventName::Locale, json!({ "locale": loc }));
            }
        }
    }

    // WebSocket with Basic auth
    let mut req = format!("wss://127.0.0.1:{}", lcu.port).into_client_request()?;
    req.headers_mut()
        .insert("Authorization", format!("Basic {auth}").parse()?);
    let tls = native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .build()?;
    let (mut ws, _) = tokio::time::timeout(
        Duration::from_secs(8),
        tokio_tungstenite::connect_async_tls_with_config(
            req,
            None,
            false,
            Some(tokio_tungstenite::Connector::NativeTls(tls)),
        ),
    )
    .await
    .map_err(|_| anyhow::anyhow!("LCU-WebSocket-Handshake: Timeout nach 8s"))??;
    emit_status(app, "lcu", "connected");
    // Keep the credentials for ad-hoc queries (get_profile). Report the logged-in
    // player's identity to the frontend right away, including on reconnect.
    *state.current_lcu.lock_recover() = Some(lcu.clone());
    state.live_changed.notify_one();
    crate::data_dragon::refresh(app);
    app.runtime().spawn(emit_summoner(app.clone(), lcu.clone()));
    // From here on a queue reply of this transport commits.
    if matches!(
        phase.as_str(),
        Some("GameStart" | "InProgress" | "Reconnect")
    ) {
        let generation = state.queue_generation.load(Ordering::SeqCst);
        app.runtime()
            .spawn(fetch_queue_mode(app.clone(), lcu.clone(), generation));
    }

    // WAMP-style protocol: opcode 5 = SUBSCRIBE
    ws.send(Message::Text(
        r#"[5, "OnJsonApiEvent_lol-gameflow_v1_gameflow-phase"]"#.into(),
    ))
    .await?;
    ws.send(Message::Text(
        r#"[5, "OnJsonApiEvent_lol-champ-select_v1_session"]"#.into(),
    ))
    .await?;

    // Champ select fires on every timer tick. Report only real changes.
    let mut select_state = ChampSelectState::default();
    // Reconnect during a live draft: WS does not deliver picks that already exist.
    let in_draft = state.gameflow_phase.lock_recover().as_str() == "ChampSelect";
    if in_draft {
        // The queue context first, so the replayed draft carries its mode. Nothing
        // else asks for it during the draft: a draft open before this connection
        // has none yet, and one whose first request failed would stay without a
        // mode, queue and map until it ends.
        let generation = state.queue_generation.load(Ordering::SeqCst);
        fetch_queue_mode(app.clone(), lcu.clone(), generation).await;
        if let Some(session) = lcu_get(lcu, "/lol-champ-select/v1/session").await {
            let initial = json!([8,"OnJsonApiEvent_lol-champ-select_v1_session",{"data":session,"eventType":"Update"}]);
            handle_lcu_event(app, lcu, &initial.to_string(), &mut select_state, champs).await;
        }
    }

    while let Some(msg) = ws.next().await {
        match msg? {
            // The LCU sends an empty message right after subscribe. Ignore it.
            Message::Text(txt) if !txt.is_empty() => {
                handle_lcu_event(app, lcu, &txt, &mut select_state, champs).await
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    Ok(())
}

/// Whether the end of a match asks for the chosen augments: only when the match
/// is left (running phase to a non-running one) and its mode is Mayhem or Arena,
/// the two modes whose end-of-game blocks carry augment picks. Every other mode
/// makes no request at all.
fn augment_picks_wanted(previous: &str, phase: &str, queue: &QueueModeState) -> bool {
    let running = |p: &str| matches!(p, "InProgress" | "GameStart" | "Reconnect");
    running(previous) && !running(phase) && matches!(current_select_mode(queue), "MAYHEM" | "ARENA")
}

/// Applies a gameflow phase. Returns the generation of the queue session a new
/// draft opened. Fetching its context is the caller's job, because only the
/// caller knows whether `lcu` is the current transport yet: `fetch_queue_mode`
/// drops the reply of any other.
fn handle_phase(app: &Handle, lcu: &Lcu, phase: &str) -> Option<u64> {
    let state = app.backend().state;
    let previous = std::mem::replace(&mut *state.gameflow_phase.lock_recover(), phase.to_string());
    if previous != phase {
        // The live poller sleeps until a phase can matter; it decides itself.
        state.live_changed.notify_one();
        crate::data_dragon::refresh(app);
    }
    if phase != "ChampSelect" && previous == "ChampSelect" {
        clear_champ_select(app);
    }
    match phase {
        "ChampSelect" => {
            if previous != "ChampSelect" {
                state.game_started.store(false, Ordering::Release);
                let generation = begin_queue_session(state);
                observe_queue_phase(state, "ChampSelect");
                crate::loadscreen_manager::observe_loading_phase(app, lcu, phase);
                app.reset_fullscreen_hint();
                return Some(generation);
            }
            observe_queue_phase(state, phase);
        }
        "GameStart" | "InProgress" | "Reconnect" => {
            observe_queue_phase(state, phase);
            crate::loadscreen_manager::observe_loading_phase(app, lcu, phase);
        }
        _ => {
            // Unknown or briefly empty phases do not prove that loading has ended.
            crate::loadscreen_manager::observe_loading_phase(app, lcu, phase);
            // Read the mode before the session invalidation below clears it.
            let (wants_augment_picks, game_id) = {
                let queue = state.queue_mode.lock_recover();
                (
                    augment_picks_wanted(&previous, phase, &queue),
                    queue.game_id,
                )
            };
            let loading_bound = {
                let loading = state.loading.lock_recover();
                loading.active || loading.lifecycle == crate::state::LoadingLifecycle::Started
            };
            if matches!(phase, "PreEndOfGame" | "EndOfGame" | "TerminatedInError")
                || (!loading_bound
                    && !matches!(previous.as_str(), "GameStart" | "InProgress" | "Reconnect"))
            {
                invalidate_queue_session(state);
            }
            // The live API does not know the offered augments. Chosen IDs appear in
            // one of the two EOG blocks only shortly after the match ends, and the
            // endpoint is empty later. Read it as soon as the match is left.
            if wants_augment_picks {
                app.spawn_augment_picks(lcu.clone(), game_id);
            }
            if phase == "EndOfGame" && previous != phase {
                spawn_history_sync(app);
            }
        }
    }
    None
}

fn clear_champ_select(app: &Handle) {
    let state = app.backend().state;
    emit_runtime_event(
        app,
        EventName::ChampSelect,
        json!({"active":false,"championId":0,
        "contextGeneration":state.queue_generation.load(Ordering::SeqCst),
        "mode":"UNKNOWN","gameMode":null,"queueId":null,"mapId":null,"gameId":null,"gamePatch":null,"modeVariant":null,
        "role":null,"position":null,
        "allies":[],"enemies":[],"enemyPositions":[],"myTeam":[],"theirTeam":[],"actions":[]}),
    );
}

/// Full observable draft snapshot. No derived enemy hovers and no names in place
/// of champion IDs. Unrevealed slots stay empty.
#[cfg(test)]
fn draft_snapshot(
    data: &Value,
    champs: &std::collections::HashMap<i64, crate::data_dragon::ChampInfo>,
    queue: &QueueModeState,
) -> Value {
    draft_snapshot_with_pickable(data, champs, queue, None)
}

fn draft_snapshot_with_pickable(
    data: &Value,
    champs: &std::collections::HashMap<i64, crate::data_dragon::ChampInfo>,
    queue: &QueueModeState,
    pickable: Option<&Value>,
) -> Value {
    let cell = data["localPlayerCellId"].as_i64().unwrap_or(-1);
    let actions: Vec<Value> = data["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|a| a.as_array().into_iter().flatten())
        .map(|a| {
            let mut out = serde_json::Map::new();
            for key in [
                "type",
                "actorCellId",
                "championId",
                "completed",
                "isInProgress",
                "id",
            ] {
                if let Some(v) = a.get(key) {
                    out.insert(key.into(), v.clone());
                }
            }
            Value::Object(out)
        })
        .collect();
    let team = |key: &str| -> Vec<Value> {
        data[key]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(slot, p)| {
                let mut out = serde_json::Map::new();
                for key in [
                    "cellId",
                    "championId",
                    "championPickIntent",
                    "championIdHovered",
                    "spell1Id",
                    "spell2Id",
                    "rerollRemaining",
                ] {
                    if let Some(v) = p.get(key) {
                        out.insert(key.into(), v.clone());
                    }
                }
                out.insert("rawAssignedPosition".into(), p["assignedPosition"].clone());
                out.insert("rawSelectedPosition".into(), p["selectedPosition"].clone());
                // Pass teammate identities on only when the LCU actually discloses them.
                if key == "myTeam" {
                    if let Some(id) = p["puuid"].as_str().filter(|id| !id.is_empty()) {
                        out.insert("puuid".into(), json!(id));
                    }
                    if let Some(name) = p["gameName"].as_str().filter(|name| !name.is_empty()) {
                        out.insert("gameName".into(), json!(name));
                    }
                }
                out.insert("slot".into(), json!(slot));
                out.insert("isLocal".into(), json!(p["cellId"].as_i64() == Some(cell)));
                Value::Object(out)
            })
            .collect()
    };
    let my_team = team("myTeam");
    let their_team = team("theirTeam");
    let me = my_team.iter().find(|p| p["isLocal"] == true);
    let picked = |p: &Value| {
        p["championId"]
            .as_i64()
            .filter(|id| *id > 0)
            .or_else(|| p["championPickIntent"].as_i64().filter(|id| *id > 0))
            .unwrap_or(0)
    };
    let champion = me.map(picked).unwrap_or(0);
    let name = |id: i64| {
        champs
            .get(&id)
            .map(|c| json!(c.name))
            .unwrap_or(Value::Null)
    };
    let allies: Vec<Value> = my_team
        .iter()
        .filter(|p| picked(p) > 0)
        .map(|p| json!({"championId":picked(p),"name":name(picked(p)),"puuid":p["puuid"]}))
        .collect();
    let enemies: Vec<Value> = their_team
        .iter()
        .filter(|p| picked(p) > 0)
        .map(|p| json!({"championId":picked(p),"name":name(picked(p))}))
        .collect();
    let positions:Vec<Value>=parse_enemy_positions(data).into_iter().map(|p|json!({"championId":p.champion_id,"name":name(p.champion_id),"rawPosition":p.position})).collect();
    let mut snapshot = json!({"active":true,"championId":champion,"name":name(champion),
        "rawPosition":me.and_then(|p|p["rawAssignedPosition"].as_str()),
        "allies":allies,"enemies":enemies,"enemyPositions":positions,"myTeamCell":cell,
        "myTeam":my_team,"theirTeam":their_team,"actions":actions,"bans":data["bans"],
        "timer":data["timer"],"benchEnabled":data["benchEnabled"],"benchChampions":data["benchChampions"],
        "pickableChampionIds":pickable.cloned().unwrap_or_else(|| data["pickableChampionIds"].clone())});
    apply_draft_context(&mut snapshot, queue);
    snapshot
}

/// Timer changes are cheap snapshots. The UI decouples network queries through
/// its own input signatures, so the pick clock does not freeze at 22 seconds.
async fn handle_lcu_event(
    app: &Handle,
    lcu: &Lcu,
    raw: &str,
    state: &mut ChampSelectState,
    champs: &ChampMap,
) {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return;
    };
    let Some(arr) = v.as_array() else {
        return;
    };
    let (Some(event), Some(payload)) = (arr.get(1).and_then(Value::as_str), arr.get(2)) else {
        return;
    };
    match event {
        "OnJsonApiEvent_lol-gameflow_v1_gameflow-phase" => {
            let phase = payload["data"].as_str().unwrap_or("");
            if phase == "ChampSelect" {
                *state = ChampSelectState::default();
            }
            emit_runtime_event(app, EventName::Gameflow, json!({"phase":phase}));
            // Events arrive over the current transport, so the reply commits.
            if let Some(generation) = handle_phase(app, lcu, phase) {
                app.runtime()
                    .spawn(fetch_queue_mode(app.clone(), lcu.clone(), generation));
            }
        }
        "OnJsonApiEvent_lol-champ-select_v1_session" => {
            let data = &payload["data"];
            if payload["eventType"] == "Delete" || !data.is_object() {
                clear_champ_select(app);
                *state = ChampSelectState::default();
                return;
            }
            let app_state = app.backend().state;
            if app_state.gameflow_phase.lock_recover().as_str() != "ChampSelect" {
                return;
            }
            crate::loadscreen_manager::arm_loading_draft(app, data);
            observe_draft_champion(app_state, data);
            let initial_queue = app_state.queue_mode.lock_recover().clone();
            let generation = initial_queue.generation;
            if data["pickableChampionIds"].is_array() {
                state.pickable_champion_ids = Some(data["pickableChampionIds"].clone());
            }
            if crate::game_context::mode_with_map(
                initial_queue.queue_id,
                &initial_queue.mode,
                initial_queue.map_id,
            ) == "ARENA"
                && !data["pickableChampionIds"].is_array()
                && state.claim_pickable_attempt(Instant::now())
            {
                state.pickable_champion_ids =
                    lcu_get(lcu, "/lol-champ-select/v1/pickable-champion-ids").await;
            }
            let transport_current = app_state
                .current_lcu
                .lock_recover()
                .as_ref()
                .is_some_and(|current| current == lcu);
            if !transport_current
                || app_state.gameflow_phase.lock_recover().as_str() != "ChampSelect"
                || app_state.queue_generation.load(Ordering::SeqCst) != generation
            {
                return;
            }
            let queue = app_state.queue_mode.lock_recover().clone();
            if queue.generation != generation {
                return;
            }
            let snapshot = {
                let map = champs.read_recover();
                draft_snapshot_with_pickable(
                    data,
                    &map,
                    &queue,
                    state.pickable_champion_ids.as_ref(),
                )
            };
            if snapshot == state.snapshot {
                return;
            }
            state.snapshot = snapshot.clone();
            emit_runtime_event(app, EventName::ChampSelect, snapshot);
        }
        _ => {}
    }
}

/// Reports the logged-in player's Riot ID, level, and icon to the frontend once
/// the LCU connection is up, and on every reconnect. Best effort: if the call
/// fails, nothing is reported and the "status" event carries the connection
/// state. Source: /lol-summoner/v1/current-summoner.
async fn emit_summoner(app: Handle, lcu: Lcu) {
    let Some(s) = lcu_get(&lcu, "/lol-summoner/v1/current-summoner").await else {
        return;
    };
    // Generation guard: the HTTP call can overlap a connection change. A response
    // from a connection that has since been replaced (different port or token)
    // must not overwrite the identity of the current login.
    {
        let state = app.backend().state;
        let guard = state.current_lcu.lock_recover();
        let still_current = matches!(&*guard, Some(current) if *current == lcu);
        if !still_current {
            return; // old connection: do not overwrite identity or puuid
        }
    }
    // Newer clients keep gameName separate from the tag. If it is empty, the
    // combined displayName is used as the display name.
    *app.backend().state.own_puuid.lock_recover() = s["puuid"]
        .as_str()
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    let own = app.backend().state.own_puuid.lock_recover().clone();
    if let Some(own) = own {
        let state = app.backend().state;
        let generation = state.queue_generation.load(Ordering::SeqCst);
        let mut cache = state.loading_draft.lock_recover();
        if let Some(draft) = cache
            .as_mut()
            .filter(|draft| draft.queue_generation == generation)
        {
            draft.own_puuid = Some(own);
        }
    }
    let name = s["gameName"]
        .as_str()
        .filter(|x| !x.is_empty())
        .or_else(|| s["displayName"].as_str())
        .unwrap_or("");
    emit_runtime_event(
        &app,
        EventName::Summoner,
        json!({
            "puuid": s["puuid"].as_str().unwrap_or(""),
            "gameName": name,
            "tagLine": s["tagLine"].as_str().unwrap_or(""),
            "level": s["summonerLevel"].as_i64().unwrap_or(0),
            "profileIconId": s["profileIconId"].as_i64().unwrap_or(0),
        }),
    );

    // Account known: pull the local history. The first start fills the DB (up
    // to 200 matches). Later runs only add matches played since the last run,
    // including those played outside this app. Best effort, in the background.
    // A failure has no effect; the profile view then shows the live LCU list.
    // The gate skips a sync that already runs and a reconnect of the same client
    // right after a successful one.
    let Some(result) = sync_history(&app, SyncTrigger::Connect).await else {
        return;
    };
    let payload = result.unwrap_or_else(|error| json!({ "error": error }));
    let _ = app
        .backend()
        .events
        .publish_sync(EventName::MatchHistory, payload);
}

pub(crate) async fn lcu_get(lcu: &Lcu, path: &str) -> Option<Value> {
    local_client()
        .get(format!("https://127.0.0.1:{}{}", lcu.port, path))
        .header("Authorization", format!("Basic {}", lcu_auth(lcu)))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Value>()
        .await
        .ok()
}

/// Result of a match detail fetch for backfill cooling (match_history). Only
/// `Permanent` may set the 24 h block.
pub(crate) enum DetailFetch {
    Available(Value),
    /// The endpoint answered and does not know the match (404). Permanent,
    /// because old LCU details never come back.
    Permanent,
    /// Transport, server, or JSON error, or the client is not connected. Says
    /// nothing about the match itself; the next sync retries.
    Transient,
}

/// Classifies an HTTP status for `lcu_detail_fetch`. Only 404 is a provably
/// permanent failure. 429, 5xx, and anything below the HTTP layer can change
/// with the connection. Pure function, so the 404 special case is testable.
fn detail_status_is_permanent(status: u16) -> bool {
    status == 404
}

pub(crate) async fn lcu_detail_fetch(lcu: &Lcu, path: &str) -> DetailFetch {
    let response = local_client()
        .get(format!("https://127.0.0.1:{}{}", lcu.port, path))
        .header("Authorization", format!("Basic {}", lcu_auth(lcu)))
        .send()
        .await;
    let Ok(response) = response else {
        return DetailFetch::Transient;
    };
    if !response.status().is_success() {
        return if detail_status_is_permanent(response.status().as_u16()) {
            DetailFetch::Permanent
        } else {
            DetailFetch::Transient
        };
    }
    match response.json::<Value>().await {
        Ok(json) => DetailFetch::Available(json),
        Err(_) => DetailFetch::Transient,
    }
}

/// The existing gameflow query returns the full occupied session context. A
/// late response also corrects the replay snapshot, but never a newer
/// generation. Missing fields stay unknown.
async fn fetch_queue_mode(app: Handle, lcu: Lcu, generation: u64) {
    let loading_ticket = crate::loadscreen_manager::request_ticket(&app);
    let state = app.backend().state;
    let auth = lcu_auth(&lcu);
    let Ok(resp) = local_client()
        .get(format!(
            "https://127.0.0.1:{}/lol-gameflow/v1/session",
            lcu.port
        ))
        .header("Authorization", format!("Basic {auth}"))
        .send()
        .await
    else {
        return;
    };
    if let Ok(resp) = resp.error_for_status() {
        if let Ok(v) = resp.json::<Value>().await {
            let transport_current = state
                .current_lcu
                .lock_recover()
                .as_ref()
                .is_some_and(|current| *current == lcu);
            if !transport_current {
                return;
            }
            if crate::loadscreen_manager::request_is_current(&app, loading_ticket)
                && !crate::loadscreen_manager::observe_loading_session(
                    &app,
                    &lcu,
                    loading_ticket,
                    &v,
                )
            {
                return;
            }
            if let Some(context) = observe_gameflow_session(state, generation, &v) {
                if let Some(payload) = refresh_draft_context(state, &context) {
                    let _ = app
                        .backend()
                        .events
                        .publish_sync(EventName::ChampSelect, payload);
                }
            }
        }
    }
}

/// Candidate paths: drive × known install directory, plus an optional
/// RIOT_LOL_DIR override for unusual installations.
pub(crate) fn lockfile_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(dir) = std::env::var("RIOT_LOL_DIR") {
        out.push(PathBuf::from(dir).join("lockfile"));
    }
    for &drive in LOCKFILE_DRIVES {
        for sub in LOCKFILE_SUBDIRS {
            out.push(PathBuf::from(format!(r"{drive}:\{sub}\lockfile")));
        }
    }
    out
}

#[derive(Clone, Debug)]
struct LcuCandidate {
    lcu: Lcu,
}

/// Upper bound on a lockfile read. A real lockfile is under 100 bytes; the
/// cap keeps a large file at a candidate path from being read whole before
/// it is rejected.
const MAX_LOCKFILE_BYTES: u64 = 4 * 1024;

/// Lockfile format: `LeagueClient:PID:Port:Password:Protocol`
fn parse_lockfile(path: &PathBuf) -> Option<LcuCandidate> {
    use std::io::Read;
    let mut content = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_LOCKFILE_BYTES + 1)
        .read_to_string(&mut content)
        .ok()?;
    if content.len() as u64 > MAX_LOCKFILE_BYTES {
        return None;
    }
    let parts: Vec<&str> = content.trim().split(':').collect();
    let pid = parts.get(1)?.parse::<u32>().ok()?;
    let port = parts.get(2)?.parse::<u16>().ok()?;
    let token = parts.get(3)?.to_string();
    let protocol = *parts.get(4)?;
    if pid == 0 || port == 0 || token.is_empty() || protocol != "https" {
        return None;
    }
    Some(LcuCandidate {
        lcu: Lcu { port, token },
    })
}

/// Blocking: stats and reads files. Async callers run it on the blocking pool.
fn find_lockfiles() -> Vec<LcuCandidate> {
    lockfile_candidates()
        .into_iter()
        .filter(|path| path.is_file())
        .filter_map(|path| parse_lockfile(&path))
        .collect()
}

#[derive(Debug, Default, PartialEq)]
struct EnemyPos {
    champion_id: i64,
    position: String,
}

#[derive(Debug, Default, PartialEq)]
struct ChampSelectState {
    snapshot: Value,
    pickable_champion_ids: Option<Value>,
    pickable_attempts: u8,
    last_pickable_attempt: Option<Instant>,
}

/// One failed LCU read must not empty the Arena pick pool for the whole champ
/// select. Session events arrive on every timer tick, so the retries are
/// spaced in time: the bound covers about `PICKABLE_ATTEMPTS` x
/// `PICKABLE_RETRY_INTERVAL` and then stops polling a failing endpoint.
const PICKABLE_ATTEMPTS: u8 = 10;
const PICKABLE_RETRY_INTERVAL: Duration = Duration::from_secs(2);

impl ChampSelectState {
    /// Claims one of the bounded pick-pool reads while none has succeeded, at
    /// most one per `PICKABLE_RETRY_INTERVAL`.
    fn claim_pickable_attempt(&mut self, now: Instant) -> bool {
        if self.pickable_champion_ids.is_some() || self.pickable_attempts >= PICKABLE_ATTEMPTS {
            return false;
        }
        if self
            .last_pickable_attempt
            .is_some_and(|last| now.saturating_duration_since(last) < PICKABLE_RETRY_INTERVAL)
        {
            return false;
        }
        self.last_pickable_attempt = Some(now);
        self.pickable_attempts += 1;
        true
    }
}

/// Reads the opposing picks and their assigned lanes from a champ select session.
/// Kept separate so the mapping can be tested without a running LCU.
///
/// Slots not locked yet (`championId == 0`) are dropped. When
/// `assignedPosition` is missing (ARAM, Arena, Blind Pick, Custom), the position
/// stays empty. The pick is still kept, because it counts for the matchup display.
fn parse_enemy_positions(data: &Value) -> Vec<EnemyPos> {
    data["theirTeam"]
        .as_array()
        .map(|team| {
            team.iter()
                .filter_map(|p| {
                    let champion_id = p["championId"].as_i64()?;
                    if champion_id == 0 {
                        return None;
                    }
                    Some(EnemyPos {
                        champion_id,
                        position: p["assignedPosition"]
                            .as_str()
                            .unwrap_or_default()
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
const LOCKFILE_DRIVES: &[char] = &['C', 'D', 'E', 'F', 'G', 'H'];

/// Subdirectories where League is usually installed. They are combined with
/// every common drive letter instead of hardcoding C: and D:. Registry or
/// process-based detection would be more reliable.
const LOCKFILE_SUBDIRS: &[&str] = &[
    r"Riot Games\League of Legends",
    r"Program Files\Riot Games\League of Legends",
    r"Program Files (x86)\Riot Games\League of Legends",
    r"Games\Riot Games\League of Legends",
    r"Games\League of Legends",
    r"Riot Games\Game\League of Legends",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_cooling_only_for_confirmed_permanent() {
        // 404: the endpoint knows the match, so the permanent 24 h cooling may apply.
        assert!(detail_status_is_permanent(404));
        // Anything else can change with the connection: transport, auth (token
        // change), rate limit, service outage. No cooling.
        for status in [400, 401, 403, 405, 429, 500, 502, 503] {
            assert!(
                !detail_status_is_permanent(status),
                "{status} ist transient"
            );
        }
    }

    #[test]
    fn queue_context_uses_game_data_mode_and_queue_id_when_queue_fields_are_missing() {
        let session = json!({"phase":"ChampSelect","gameData":{
            "gameMode":"CHERRY","queueId":1700,"mapId":30,
            "queue":{},"teamOne":[],"teamTwo":[]
        }});
        let context = queue_context(&session, 4);
        assert_eq!(context.mode, "CHERRY");
        assert_eq!(context.queue_id, Some(1700));
        assert_eq!(context.map_id, Some(30));
    }

    #[test]
    fn draft_snapshot_uses_fetched_arena_pickable_ids_without_exposing_other_lcu_data() {
        let champs = std::collections::HashMap::new();
        let queue = QueueModeState {
            mode: "CHERRY".into(),
            queue_id: Some(1700),
            map_id: Some(30),
            ..Default::default()
        };
        let snapshot = draft_snapshot_with_pickable(
            &json!({"localPlayerCellId":0,"myTeam":[],"theirTeam":[],"benchChampions":[]}),
            &champs,
            &queue,
            Some(&json!([40, 41])),
        );
        assert_eq!(snapshot["mode"], "ARENA");
        assert_eq!(snapshot["pickableChampionIds"], json!([40, 41]));
        assert!(snapshot.get("puuid").is_none());
    }

    #[test]
    fn a_failed_pick_pool_read_is_retried_a_bounded_number_of_times() {
        let start = Instant::now();
        let tick = |n: u32| start + PICKABLE_RETRY_INTERVAL * n;
        let mut state = ChampSelectState::default();
        // Every read fails: the endpoint is asked again at its own pace, but
        // not forever.
        let claimed = (0..PICKABLE_ATTEMPTS as u32 + 5)
            .filter(|n| state.claim_pickable_attempt(tick(*n)))
            .count();
        assert_eq!(claimed, usize::from(PICKABLE_ATTEMPTS));

        let mut state = ChampSelectState::default();
        assert!(state.claim_pickable_attempt(tick(0)));
        assert!(
            state.claim_pickable_attempt(tick(1)),
            "the first failure retries"
        );
        state.pickable_champion_ids = Some(json!([40, 41]));
        assert!(
            !state.claim_pickable_attempt(tick(2)),
            "a loaded pool is kept"
        );
    }

    /// A burst of session events within one interval spends one read, not
    /// the whole budget.
    #[test]
    fn pick_pool_retries_are_spaced_in_time() {
        let start = Instant::now();
        let mut state = ChampSelectState::default();
        assert!(state.claim_pickable_attempt(start));
        for millis in [0, 100, 500, 1_500] {
            assert!(
                !state.claim_pickable_attempt(start + Duration::from_millis(millis)),
                "{millis} ms"
            );
        }
        assert!(state.claim_pickable_attempt(start + PICKABLE_RETRY_INTERVAL));
        assert_eq!(state.pickable_attempts, 2);
    }

    #[test]
    fn draft_snapshot_keeps_hover_swaps_spells_and_empty_slots() {
        let champs = std::collections::HashMap::new();
        let mut data = json!({"localPlayerCellId":0,
            "myTeam":[{"cellId":0,"championId":0,"championPickIntent":103,"spell1Id":4,"assignedPosition":"middle"}],
            "theirTeam":[{"cellId":5,"championId":0,"assignedPosition":"top"}],
            "actions":[[{"type":"pick","actorCellId":0,"championId":103,"completed":false}]],
            "timer":{"phase":"PLANNING","adjustedTimeLeftInPhase":22000}});
        let hovering = draft_snapshot(&data, &champs, &QueueModeState::default());
        assert_eq!(hovering["championId"], 103);
        assert_eq!(hovering["theirTeam"][0]["championId"], 0);
        assert_eq!(hovering["enemies"], json!([]));
        data["myTeam"][0]["championId"] = json!(222);
        data["myTeam"][0]["spell1Id"] = json!(7);
        data["actions"][0][0]["completed"] = json!(true);
        let locked = draft_snapshot(&data, &champs, &QueueModeState::default());
        assert_eq!(locked["championId"], 222);
        assert_eq!(locked["myTeam"][0]["spell1Id"], 7);
        assert_eq!(locked["actions"][0]["completed"], true);
        data["myTeam"][0]["championId"] = json!(0);
        data["myTeam"][0]["championPickIntent"] = json!(0);
        let empty = draft_snapshot(&data, &champs, &QueueModeState::default());
        assert_eq!(empty["championId"], 0);
        assert_eq!(empty["active"], true);
        assert_eq!(empty["allies"], json!([]));
    }

    #[test]
    fn own_roster_identity_requires_unique_puuid_and_running_source_phase() {
        let mut source = json!({"phase":"InProgress","gameData":{"gameId":99,"mapId":12,
            "queue":{"id":3270,"gameMode":"KIWI"},
            "teamOne":[{"puuid":"own-fixture","championId":131},{"puuid":"other-fixture","championId":222}]}});
        let verified = queue_context_for_owner(&source, 7, Some("own-fixture"));
        assert_eq!(verified.local_champion_id, Some(131));
        assert!(verified.own_roster_proven);
        assert!(verified.mode_variant.is_none());
        assert!(!queue_context_for_owner(&source, 7, None).own_roster_proven);
        source["gameData"]["teamTwo"] = json!([{"puuid":"own-fixture","championId":222}]);
        assert!(queue_context_for_owner(&source, 7, Some("own-fixture"))
            .local_champion_id
            .is_none());
        source["gameData"]["teamTwo"] = json!([]);
        source["phase"] = json!("ChampSelect");
        assert!(!queue_context_for_owner(&source, 7, Some("own-fixture")).own_roster_proven);
    }

    #[test]
    fn loadscreen_gameflow_cache_preserves_raw_draft_identity() {
        let state = AppState::default();
        let generation = begin_queue_session(&state);
        observe_queue_phase(&state, "ChampSelect");
        *state.loading_draft.lock_recover() = Some(crate::state::LoadingDraftIdentity {
            queue_generation: generation,
            game_id: None,
            own_puuid: Some("own".into()),
            local_cell_id: Some(1),
            draft: json!({"myTeam":[{"cellId":1,"puuid":"own","championId":103}]}),
            gameflow: None,
        });
        let source = json!({"phase":"ChampSelect","gameData":{"gameId":99,"teamOne":[{"puuid":"own","championId":103}],"teamTwo":[]}});
        observe_gameflow_session(&state, generation, &source).unwrap();
        observe_queue_phase(&state, "GameStart");
        let cached = state.loading_draft.lock_recover().clone().unwrap();
        assert_eq!(cached.game_id, Some(99));
        assert_eq!(cached.own_puuid.as_deref(), Some("own"));
        assert_eq!(cached.draft["myTeam"][0]["championId"], 103);
        assert!(cached.gameflow.is_some());
    }

    #[test]
    fn loadscreen_confirmed_new_game_replaces_queue_once() {
        let state = AppState::default();
        let generation = begin_queue_session(&state);
        observe_queue_phase(&state, "GameStart");
        let first = json!({"phase":"GameStart","gameData":{"gameId":99,"mapId":11,"queue":{"id":420,"gameMode":"CLASSIC"}}});
        observe_gameflow_session(&state, generation, &first).unwrap();
        let next = json!({"phase":"InProgress","gameData":{"gameId":100,"mapId":11,"queue":{"id":420,"gameMode":"CLASSIC"}}});
        assert!(replace_loading_gameflow(&state, generation, &next));
        let queue = state.queue_mode.lock_recover().clone();
        assert_eq!(queue.game_id, Some(100));
        assert_eq!(queue.phase, "InProgress");
        assert_eq!(queue.generation, generation + 1);
        assert!(!replace_loading_gameflow(&state, generation, &first));
    }

    #[test]
    fn queue_reply_keeps_witnessed_final_pick_and_phase_without_loadscreen() {
        let state = AppState::default();
        state.loadscreen_on.store(false, Ordering::Release);
        state.loadscreen_live.store(false, Ordering::Release);
        let generation = begin_queue_session(&state);
        observe_queue_phase(&state, "ChampSelect");
        let mut draft = json!({"localPlayerCellId":2,"myTeam":[{"cellId":2,"championId":0,"championPickIntent":131}]});
        observe_draft_champion(&state, &draft);
        assert!(state.queue_mode.lock_recover().local_champion_id.is_none());
        draft["myTeam"][0]["championId"] = json!(131);
        observe_draft_champion(&state, &draft);
        observe_queue_phase(&state, "GameStart");
        let source = json!({"phase":"ChampSelect","gameData":{"gameId":99,"mapId":12,"queue":{"id":3270,"gameMode":"KIWI"}}});
        let committed = observe_gameflow_session(&state, generation, &source).unwrap();
        assert_eq!(committed.local_champion_id, Some(131));
        assert!(committed.draft_transition);
        assert_eq!(committed.phase, "GameStart");
        assert_eq!(committed.game_id, Some(99));
        invalidate_queue_session(&state);
        assert!(observe_gameflow_session(&state, generation, &source).is_none());
        assert!(state.queue_mode.lock_recover().local_champion_id.is_none());
        assert!(!state.queue_mode.lock_recover().draft_transition);
    }

    #[test]
    fn late_partial_queue_response_cannot_erase_verified_own_roster() {
        let state = AppState::default();
        let generation = begin_queue_session(&state);
        observe_queue_phase(&state, "InProgress");
        *state.own_puuid.lock_recover() = Some("own-fixture".into());
        let source = json!({"phase":"InProgress","gameData":{"gameId":99,"mapId":12,
            "queue":{"id":2400,"gameMode":"KIWI"},"teamOne":[{"puuid":"own-fixture","championId":131}]}});
        observe_gameflow_session(&state, generation, &source).unwrap();
        let committed =
            observe_gameflow_session(&state, generation, &json!({"phase":"ChampSelect"})).unwrap();
        assert!(committed.own_roster_proven);
        assert_eq!(committed.local_champion_id, Some(131));
        assert_eq!(committed.game_id, Some(99));
        assert_eq!(committed.queue_id, Some(2400));
        assert_eq!(committed.phase, "InProgress");
    }

    fn draft_with_lane(queue: &QueueModeState) -> Value {
        draft_snapshot(
            &json!({"localPlayerCellId":0,"benchEnabled":true,
            "myTeam":[{"cellId":0,"championId":103,"assignedPosition":"middle"}],
            "theirTeam":[{"cellId":1,"championId":222,"assignedPosition":"bottom"}]}),
            &std::collections::HashMap::new(),
            queue,
        )
    }

    #[test]
    fn late_context_updates_live_and_replay_including_rift_role() {
        let state = AppState::default();
        let generation = begin_queue_session(&state);
        let initial = draft_with_lane(&state.queue_mode.lock_recover());
        assert_eq!(initial["mode"], "UNKNOWN");
        assert!(initial["role"].is_null());
        state.runtime.lock_recover().champ_select = Some(initial);
        let context = queue_context(
            &json!({"gameData":{"gameId":123,"mapId":11,
            "gameVersion":"16.18.1","queue":{"id":420,"gameMode":"CLASSIC"}}}),
            generation,
        );
        assert!(update_queue_mode(&state, context.clone()));
        let emitted = refresh_draft_context(&state, &context).unwrap();
        assert_eq!(emitted["mode"], "RIFT");
        assert_eq!(emitted["role"], "MID");
        assert_eq!(emitted["theirTeam"][0]["assignedPosition"], "ADC");
        assert_eq!(emitted["queueId"], 420);
        assert_eq!(emitted["gameId"], 123);
        assert_eq!(emitted["mapId"], 11);
        assert_eq!(emitted["gamePatch"], "16.18.1");
        assert_eq!(state.runtime.lock_recover().champ_select, Some(emitted));
        assert!(refresh_draft_context(&state, &context).is_none());
    }

    #[test]
    fn authoritative_queue_overrides_bench_and_gates_every_role() {
        for (id, raw, expected) in [
            (420, "CLASSIC", "RIFT"),
            (450, "ARAM", "ARAM"),
            (2400, "KIWI", "MAYHEM"),
            (3270, "ARAM", "MAYHEM"),
            (1700, "CHERRY", "ARENA"),
            (1710, "CHERRY", "ARENA"),
            (1740, "CHERRY", "ARENA"),
            (99999, "CLASSIC", "UNKNOWN"),
            (0, "CLASSIC", "UNKNOWN"),
            (-1, "KIWI", "UNKNOWN"),
        ] {
            let queue = QueueModeState {
                queue_id: Some(id),
                mode: raw.into(),
                ..Default::default()
            };
            let snapshot = draft_with_lane(&queue);
            assert_eq!(snapshot["mode"], expected);
            if expected == "RIFT" {
                assert_eq!(snapshot["position"], "MID");
                assert_eq!(snapshot["enemyPositions"][0]["position"], "ADC");
            } else {
                assert!(snapshot["role"].is_null());
                assert!(snapshot["position"].is_null());
                assert!(snapshot["myTeam"][0]["assignedPosition"].is_null());
                assert!(snapshot["enemyPositions"][0]["position"].is_null());
            }
        }
    }

    #[test]
    fn late_reply_and_old_draft_cannot_cross_reset_or_game_identity() {
        let state = AppState::default();
        let generation = begin_queue_session(&state);
        let old = queue_context(
            &json!({"gameData":{"gameId":11,"mapId":30,
            "gameVersion":"16.17.1","queue":{"id":1740,"gameMode":"CHERRY"}}}),
            generation,
        );
        assert!(update_queue_mode(&state, old.clone()));
        state.runtime.lock_recover().champ_select = Some(draft_with_lane(&old));
        let different_game = QueueModeState {
            game_id: Some(12),
            ..old.clone()
        };
        assert!(!update_queue_mode(&state, different_game));
        invalidate_queue_session(&state);
        assert!(!update_queue_mode(&state, old.clone()));
        assert!(refresh_draft_context(&state, &old).is_none());
        let reset = state.queue_mode.lock_recover().clone();
        assert_eq!(
            reset,
            QueueModeState {
                generation: generation + 1,
                ..Default::default()
            }
        );
        assert!(refresh_draft_context(&state, &reset).is_none());
        assert_eq!(draft_with_lane(&reset)["mode"], "UNKNOWN");
        assert!(draft_with_lane(&reset)["queueId"].is_null());
    }

    #[test]
    fn ended_draft_is_not_revived_by_late_reply() {
        let state = AppState::default();
        let generation = begin_queue_session(&state);
        state.runtime.lock_recover().champ_select =
            Some(json!({"active":false,"contextGeneration":generation}));
        let queue = QueueModeState {
            generation,
            queue_id: Some(1740),
            mode: "CHERRY".into(),
            ..Default::default()
        };
        assert!(update_queue_mode(&state, queue.clone()));
        assert!(refresh_draft_context(&state, &queue).is_none());
        assert_eq!(
            state.runtime.lock_recover().champ_select.as_ref().unwrap()["active"],
            false
        );
    }

    #[test]
    fn parse_lockfile_accepts_only_complete_https_lockfiles() {
        let dir = tempfile::tempdir().unwrap();
        let parse = |content: &str| {
            let path = dir.path().join("lockfile");
            std::fs::write(&path, content).unwrap();
            parse_lockfile(&path).map(|c| (c.lcu.port, c.lcu.token))
        };
        assert_eq!(
            parse("LeagueClient:1234:50000:secret:https"),
            Some((50000, "secret".to_string()))
        );
        assert_eq!(parse("LeagueClient:0:50000:secret:https"), None);
        assert_eq!(parse("LeagueClient:1234:0:secret:https"), None);
        assert_eq!(parse("LeagueClient:1234:50000::https"), None);
        assert_eq!(parse("LeagueClient:1234:50000:secret:http"), None);
        assert_eq!(parse("LeagueClient:x:50000:secret:https"), None);
        // An oversized file is rejected without being read whole, even when
        // its first line would parse.
        let padded = format!(
            "LeagueClient:1234:50000:secret:https{}",
            " ".repeat(MAX_LOCKFILE_BYTES as usize)
        );
        assert_eq!(parse(&padded), None);
    }

    #[tokio::test]
    async fn stale_first_candidate_does_not_block_live_second_candidate() {
        let candidates = vec![
            LcuCandidate {
                lcu: Lcu {
                    port: 1,
                    token: "stale".into(),
                },
            },
            LcuCandidate {
                lcu: Lcu {
                    port: 2,
                    token: "live".into(),
                },
            },
        ];

        let index =
            responsive_candidate_index(&candidates, |lcu| async move { lcu.port == 2 }).await;
        assert_eq!(index, Some(1));
    }

    #[test]
    fn enemy_positions_keep_locked_picks_with_their_assigned_lane() {
        let session = json!({
            "theirTeam": [
                { "championId": 51, "assignedPosition": "bottom" },
                { "championId": 117, "assignedPosition": "utility" },
                { "championId": 0, "assignedPosition": "top" },
                { "championId": 86 }
            ]
        });

        assert_eq!(
            parse_enemy_positions(&session),
            vec![
                EnemyPos {
                    champion_id: 51,
                    position: "bottom".into()
                },
                EnemyPos {
                    champion_id: 117,
                    position: "utility".into()
                },
                // Slot without assignedPosition (ARAM/Blind): the pick counts,
                // the lane stays empty.
                EnemyPos {
                    champion_id: 86,
                    position: String::new()
                },
            ]
        );
    }

    fn queue(mode: &str, queue_id: Option<i64>) -> QueueModeState {
        QueueModeState {
            mode: mode.into(),
            queue_id,
            ..Default::default()
        }
    }

    /// The post-game augment request exists only for Mayhem and Arena matches
    /// that were just left.
    #[test]
    fn augment_picks_are_requested_only_after_a_mayhem_or_arena_match() {
        let mayhem = queue("KIWI", Some(2400));
        let arena = queue("CHERRY", Some(1700));
        for previous in ["GameStart", "InProgress", "Reconnect"] {
            for phase in ["WaitingForStats", "PreEndOfGame", "EndOfGame", "Lobby"] {
                assert!(
                    augment_picks_wanted(previous, phase, &mayhem),
                    "{previous}>{phase}"
                );
                assert!(
                    augment_picks_wanted(previous, phase, &arena),
                    "{previous}>{phase}"
                );
            }
        }
        // Disabled controls: other modes, an unknown mode and a still running match.
        for other in [
            queue("CLASSIC", Some(420)),
            queue("ARAM", Some(450)),
            queue("PRACTICETOOL", None),
            QueueModeState::default(),
        ] {
            assert!(!augment_picks_wanted("InProgress", "EndOfGame", &other));
        }
        assert!(!augment_picks_wanted("InProgress", "Reconnect", &mayhem));
        assert!(!augment_picks_wanted("EndOfGame", "Lobby", &mayhem));
        assert!(!augment_picks_wanted("ChampSelect", "Lobby", &mayhem));
    }

    #[test]
    fn enemy_positions_are_empty_without_their_team() {
        assert_eq!(parse_enemy_positions(&json!({})), Vec::<EnemyPos>::new());
    }

    /// What the relic reset in the shell compares: the terminal phase of the
    /// event against the phase the runtime holds when the listener runs.
    fn terminal_matches_runtime(delivery: &crate::host::fake::Delivery) -> bool {
        let payload: Value = serde_json::from_str(&delivery.payload).unwrap();
        let phase = payload["phase"].as_str();
        matches!(
            phase,
            Some("PreEndOfGame" | "EndOfGame" | "TerminatedInError")
        ) && delivery.runtime_phase.as_deref() == phase
    }

    /// The listener must see a terminal gameflow event while the runtime still
    /// holds that phase. If the event is delivered later, the next phase has
    /// already replaced it and the relic session is never closed.
    #[tokio::test]
    async fn a_terminal_gameflow_is_seen_with_the_runtime_phase_it_was_published_under() {
        let (app, _log) = crate::host::fake::handle(Default::default());
        let seen = crate::host::fake::wire_shell(&app);
        emit_runtime_event(&app, EventName::Gameflow, json!({ "phase": "EndOfGame" }));
        emit_runtime_event(
            &app,
            EventName::Gameflow,
            json!({ "phase": "WaitingForStats" }),
        );
        crate::host::fake::settle().await;

        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(
            terminal_matches_runtime(&seen[0]),
            "the terminal event saw {:?}",
            seen[0].runtime_phase
        );
        assert_eq!(seen[1].runtime_phase.as_deref(), Some("WaitingForStats"));
    }

    /// Same, when the connection drops right after the terminal event:
    /// `lcu_lifecycle` clears the runtime gameflow as soon as `run_lcu` returns.
    #[tokio::test]
    async fn a_terminal_gameflow_is_seen_before_a_disconnect_clears_the_runtime() {
        let (app, _log) = crate::host::fake::handle(Default::default());
        let seen = crate::host::fake::wire_shell(&app);
        emit_runtime_event(&app, EventName::Gameflow, json!({ "phase": "EndOfGame" }));
        app.backend().state.runtime.lock_recover().gameflow = None;
        crate::host::fake::settle().await;

        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(
            terminal_matches_runtime(&seen[0]),
            "the terminal event saw {:?}",
            seen[0].runtime_phase
        );
    }

    /// A burst far beyond the channel capacity reaches the shell complete and in
    /// order: the runtime path has no lossy channel in front of it.
    #[tokio::test]
    async fn a_burst_of_runtime_events_reaches_the_shell_without_loss() {
        let (app, _log) = crate::host::fake::handle(Default::default());
        let seen = crate::host::fake::wire_shell(&app);
        let burst = 1000;
        for n in 0..burst {
            emit_runtime_event(&app, EventName::Locale, json!({ "locale": n }));
        }
        crate::host::fake::settle().await;

        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), burst);
        for (n, delivery) in seen.iter().enumerate() {
            assert_eq!(delivery.payload, format!(r#"{{"locale":{n}}}"#));
        }
    }
}
