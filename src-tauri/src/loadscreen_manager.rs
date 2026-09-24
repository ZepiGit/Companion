use crate::lcu_client::lcu_get;
use crate::local_http::{local_client, url_encode};
use crate::lock_ext::LockExt;
use crate::profile_parser::parse_match_history;
use crate::state::{AppState, Lcu, LoadingState};
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub(crate) fn enabled(state: &AppState) -> bool {
    state.loadscreen_on.load(Ordering::Relaxed) || state.loadscreen_live.load(Ordering::Relaxed)
}

fn payload(loading: &LoadingState) -> Value {
    json!({"active": loading.active, "generation": loading.generation,
        "revision": loading.revision, "mode": loading.mode, "mapId": loading.map_id,
        "players": if loading.active { loading.players.as_slice() } else { &[] }})
}

// Jede Mutation hat eine Revision. Emits erfolgen ohne Locks; Empfänger lehnen
// verspätet eintreffende Revisionen ab. Native Sichtbarkeit liest den Zustand
// erst auf dem UI-Thread, nie aus einer veralteten asynchronen Antwort.
fn commit(app: &AppHandle, generation: u64, update: impl FnOnce(&mut LoadingState)) -> bool {
    let state = app.state::<AppState>();
    let value = {
        let mut loading = state.loading.lock_recover();
        if !loading.active || loading.generation != generation {
            return false;
        }
        update(&mut loading);
        loading.revision += 1;
        payload(&loading)
    };
    let _ = app.emit("loading-screen", value);
    sync_window(app);
    true
}

pub(crate) fn replay_loading_screen(app: &AppHandle) {
    let value = payload(&app.state::<AppState>().loading.lock_recover());
    let _ = app.emit("loading-screen", value);
}

pub(crate) fn finish_loading(app: &AppHandle) {
    finish_matching(app, None);
}

fn finish_matching(app: &AppHandle, expected: Option<u64>) {
    let state = app.state::<AppState>();
    let value = {
        let mut loading = state.loading.lock_recover();
        if !loading.active || expected.is_some_and(|generation| loading.generation != generation) {
            return;
        }
        loading.active = false;
        loading.revision += 1;
        loading.players.clear();
        payload(&loading)
    };
    let _ = app.emit("loading-screen", value);
    sync_window(app);
}

fn finish_generation(app: &AppHandle, generation: u64) {
    finish_matching(app, Some(generation));
}

pub(crate) fn mark_game_started(app: &AppHandle) {
    mark_started_matching(app, None);
}

fn mark_started_matching(app: &AppHandle, expected: Option<u64>) {
    let state = app.state::<AppState>();
    let value = {
        let mut loading = state.loading.lock_recover();
        if expected.is_some_and(|generation| !loading.active || loading.generation != generation) {
            return;
        }
        state.game_started.store(true, Ordering::Release);
        if loading.game_id != 0 {
            loading.started_game_id = loading.game_id;
        }
        if !loading.active {
            return;
        }
        loading.active = false;
        loading.revision += 1;
        loading.players.clear();
        payload(&loading)
    };
    let _ = app.emit("loading-screen", value);
    sync_window(app);
}

pub(crate) async fn live_game_started() -> bool {
    let response = local_client()
        .get("https://127.0.0.1:2999/liveclientdata/gamestats")
        .timeout(Duration::from_millis(600))
        .send()
        .await;
    let Ok(response) = response else {
        return false;
    };
    if !response.status().is_success() {
        return false;
    }
    response
        .json::<Value>()
        .await
        .ok()
        .and_then(|v| v["gameTime"].as_f64())
        .is_some_and(|time| time.is_finite() && time > 0.0)
}

pub(crate) fn sync_window(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = handle.state::<AppState>();
        let active = state.loading.lock_recover().active;
        let visible = active
            && state.loadscreen_on.load(Ordering::Relaxed)
            && !(state.loadscreen_live.load(Ordering::Acquire)
                && state.loadscreen_live_only.load(Ordering::Acquire))
            && !state.game_started.load(Ordering::Acquire)
            && crate::win_overlay::league_game_is_foreground();
        if visible {
            let _ = show_loadscreen(&handle);
        } else {
            hide_loadscreen(&handle);
        }
        // Direkt nach der Fensteränderung: `tao` hat den Ex-Style gerade
        // komplett neu geschrieben und dabei WS_EX_TOOLWINDOW verworfen — ohne
        // dieses Nachziehen stünde der Ladebildschirm im Alt-Tab-Switcher.
        crate::win_overlay::reassert_hardening(&handle);
    });
}

/// Transparente, nicht aktivierende Fläche auf dem tatsächlichen Spielbereich.
/// Kein Monitor-Fallback bei minimiertem/fehlendem Spielfenster: falsche
/// Positionierung darf nie den Desktop mit fremden Spielerwerten überdecken.
pub fn show_loadscreen(app: &AppHandle) -> Result<(), String> {
    let bounds =
        crate::win_overlay::league_game_client_bounds().ok_or("Kein sichtbarer Spielbereich")?;
    let w = app
        .get_webview_window("loadscreen")
        .ok_or("Loadscreen-Fenster fehlt")?;
    let width = (bounds.right - bounds.left) as u32;
    let height = (bounds.bottom - bounds.top) as u32;
    let position_changed = w
        .outer_position()
        .map(|p| p.x != bounds.left || p.y != bounds.top)
        .unwrap_or(true);
    let size_changed = w
        .inner_size()
        .map(|s| s.width != width || s.height != height)
        .unwrap_or(true);
    if !position_changed && !size_changed && w.is_visible().unwrap_or(false) {
        // No-op: tao schreibt die Ex-Styles bei ungeänderten Attributen nicht
        // neu — die Alt-Tab-Härtung bleibt intakt und der 200-ms-Supervisor
        // kostet im Ruhelande keine Fenster-Mutationen mehr.
        return Ok(());
    }
    if position_changed {
        let _ = w.set_position(tauri::PhysicalPosition::new(bounds.left, bounds.top));
    }
    if size_changed {
        let _ = w.set_size(tauri::PhysicalSize::new(width, height));
    }
    let _ = w.set_ignore_cursor_events(true);
    if !w.is_visible().unwrap_or(false) {
        w.show().map_err(|e| e.to_string())?;
    }
    let _ = w.set_always_on_top(true);
    Ok(())
}

/// Spielstart, Abbruch und Opt-out wirken sofort — keine Mindestanzeigedauer.
pub fn hide_loadscreen(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("loadscreen") {
        // Bereits unsichtbar: kein erneutes hide() — das wäre ein weiterer
        // nutzloser Window-Aufruf im 200-ms-Takt.
        if w.is_visible().unwrap_or(true) {
            let _ = w.hide();
        }
    }
}

pub(crate) fn start_loading(app: &AppHandle, lcu: &Lcu) {
    let state = app.state::<AppState>();
    if !enabled(&state) {
        finish_loading(app);
        return;
    }
    let generation = {
        let mut loading = state.loading.lock_recover();
        if loading.active {
            if loading.lcu_port == lcu.port && loading.lcu_token == lcu.token {
                drop(loading);
                sync_window(app);
                return;
            }
            // Session gehört zu anderem LCU (Token-/Port-Wechsel mitten in
            // GameStart): alte Generation terminal setzen, damit der hängende
            // alte Task an `current()` stirbt, und mit neuer Verbindung neu
            // starten. started_game_id überlebt (finish_matching räumt sie
            // nicht weg) — ein Retry derselben Partie bleibt erschöpft.
            let old_generation = loading.generation;
            drop(loading);
            finish_generation(app, old_generation);
            loading = state.loading.lock_recover();
        }
        let generation = state.loadscreen_generation.fetch_add(1, Ordering::AcqRel) + 1;
        let started_game_id = loading.started_game_id;
        *loading = LoadingState {
            active: true,
            generation,
            started_game_id,
            lcu_port: lcu.port,
            lcu_token: lcu.token.clone(),
            ..Default::default()
        };
        generation
    };
    let app = app.clone();
    let lcu = lcu.clone();
    tauri::async_runtime::spawn(async move {
        run_loading(&app, &lcu, generation).await;
    });
}

fn current(app: &AppHandle, generation: u64) -> bool {
    let state = app.state::<AppState>();
    let loading = state.loading.lock_recover();
    loading.active && loading.generation == generation && enabled(&state)
}

async fn run_loading(app: &AppHandle, lcu: &Lcu, generation: u64) {
    let queue_generation = app
        .state::<AppState>()
        .queue_generation
        .load(Ordering::SeqCst);
    let mut missing_session = 0u8;
    let session = loop {
        if !current(app, generation) {
            return;
        }
        if let Some(session) = lcu_get(lcu, "/lol-gameflow/v1/session").await {
            if !matches!(
                session["phase"].as_str(),
                None | Some("GameStart" | "InProgress")
            ) {
                finish_generation(app, generation);
                return;
            }
            break session;
        }
        if crate::win_overlay::league_game_client_bounds().is_none() {
            missing_session = missing_session.saturating_add(1);
            if missing_session >= 5 {
                finish_generation(app, generation);
                return;
            }
        } else {
            missing_session = 0;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    if !current(app, generation) {
        return;
    }
    let game = &session["gameData"];
    let game_id = game["gameId"]
        .as_i64()
        .or_else(|| game["game"]["gameId"].as_i64())
        .unwrap_or(0);
    let state = app.state::<AppState>();
    // Dieselbe ohnehin geladene Antwort vor dem Live-Frühabbruch verwerten;
    // dafür gibt es keinen weiteren HTTP-Request und keinen zweiten Detektor.
    crate::lcu_client::observe_gameflow_session(&state, queue_generation, &session);
    let previous_started = {
        let mut loading = state.loading.lock_recover();
        if !loading.active || loading.generation != generation {
            return;
        }
        loading.game_id = game_id;
        if game_id != 0 && loading.started_game_id != 0 && loading.started_game_id != game_id {
            state.game_started.store(false, Ordering::Release);
        }
        loading.started_game_id
    };
    if game_id != 0 && game_id == previous_started {
        finish_generation(app, generation);
        return;
    }
    // Nur eine von der früheren Start-ID verschiedene Partie widerlegt den
    // klebrigen Startmarker. Ohne ID darf ein Port-Ausfall keinen Neustart erfinden.
    if state.game_started.load(Ordering::Acquire) || live_game_started().await {
        mark_started_matching(app, Some(generation));
        return;
    }
    if !current(app, generation) {
        return;
    }
    let own = lcu_get(lcu, "/lol-summoner/v1/current-summoner").await;
    if !current(app, generation) {
        return;
    }
    let own_puuid = own.as_ref().and_then(|p| p["puuid"].as_str()).unwrap_or("");
    let mut requests = Vec::new();
    let mut players = Vec::new();
    for (team, key) in [(1, "teamOne"), (2, "teamTwo")] {
        for (slot, p) in game[key].as_array().into_iter().flatten().enumerate() {
            let puuid = p["puuid"].as_str().unwrap_or("");
            let bot = p["botDifficulty"]
                .as_str()
                .is_some_and(|d| !d.is_empty() && d != "NONE");
            let mut row = json!({"team":team,"slot":slot,"self":!own_puuid.is_empty() && puuid == own_puuid,
                "championId":p["championId"],"name":p["summonerName"].as_str().filter(|n| !n.is_empty()).or_else(||p["gameName"].as_str()).unwrap_or(""),"bot":bot});
            if let Some(role) = p["selectedPosition"]
                .as_str()
                .filter(|r| !r.is_empty() && *r != "NONE")
                .or_else(|| p["assignedPosition"].as_str().filter(|r| !r.is_empty()))
            {
                row["mainRole"] = json!(role);
            }
            requests.push((players.len(), p.clone()));
            players.push(row);
        }
    }
    if players.is_empty() {
        finish_generation(app, generation);
        return;
    }
    if !commit(app, generation, |loading| {
        loading.game_id = game_id;
        loading.mode = game["queue"]["gameMode"].as_str().map(str::to_string);
        loading.map_id = game["mapId"]
            .as_i64()
            .or_else(|| game["queue"]["mapId"].as_i64());
        loading.players = players;
    }) {
        return;
    }
    let enrich = async {
        let jobs = stream::iter(
            requests
                .into_iter()
                .map(|(index, p)| async move { (index, player_stats(lcu, &p).await) }),
        )
        .buffer_unordered(4);
        futures_util::pin_mut!(jobs);
        while let Some((index, stats)) = jobs.next().await {
            if !commit(app, generation, |loading| {
                if let Some(row) = loading
                    .players
                    .get_mut(index)
                    .and_then(Value::as_object_mut)
                {
                    row.extend(stats);
                }
            }) {
                break;
            }
        }
    };
    let supervise = supervise(app, lcu, generation);
    futures_util::pin_mut!(enrich, supervise);
    match futures_util::future::select(enrich, supervise).await {
        futures_util::future::Either::Left(((), watchdog)) => watchdog.await,
        futures_util::future::Either::Right(((), _)) => {}
    }
}

async fn supervise(app: &AppHandle, lcu: &Lcu, generation: u64) {
    let mut tick = 0u32;
    let mut missing = 0u8;
    loop {
        if !current(app, generation) {
            return;
        }
        if app.state::<AppState>().game_started.load(Ordering::Acquire) || live_game_started().await
        {
            if !current(app, generation) {
                return;
            }
            mark_started_matching(app, Some(generation));
            finish_generation(app, generation);
            return;
        }
        if !current(app, generation) {
            return;
        }
        sync_window(app);
        if tick.is_multiple_of(5) {
            let phase = lcu_get(lcu, "/lol-gameflow/v1/gameflow-phase").await;
            if !current(app, generation) {
                return;
            }
            match phase.as_ref().and_then(Value::as_str) {
                Some("GameStart" | "InProgress") => missing = 0,
                Some(_) => {
                    finish_generation(app, generation);
                    return;
                }
                None if crate::win_overlay::league_game_client_bounds().is_none() => {
                    missing = missing.saturating_add(1);
                    if missing >= 3 {
                        finish_generation(app, generation);
                        return;
                    }
                }
                None => missing = 0,
            }
        }
        tick = tick.wrapping_add(1);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn player_stats(lcu: &Lcu, p: &Value) -> serde_json::Map<String, Value> {
    let mut entry = serde_json::Map::new();
    let puuid = p["puuid"].as_str().unwrap_or("");
    if puuid.is_empty()
        || p["botDifficulty"]
            .as_str()
            .is_some_and(|d| !d.is_empty() && d != "NONE")
    {
        return entry;
    }
    let id = url_encode(puuid);
    let champion = p["championId"].as_i64().unwrap_or(0);
    let summoner = p["summonerId"].as_i64().unwrap_or(0);
    if let Some(s) = lcu_get(lcu, &format!("/lol-summoner/v2/summoners/puuid/{id}")).await {
        if let Some(name) = s["gameName"].as_str().filter(|n| !n.is_empty()) {
            let tag = s["tagLine"].as_str().unwrap_or("");
            entry.insert(
                "name".into(),
                json!(if tag.is_empty() {
                    name.to_string()
                } else {
                    format!("{name}#{tag}")
                }),
            );
        }
    }
    if let Some(r) = lcu_get(lcu, &format!("/lol-ranked/v1/ranked-stats/{id}")).await {
        let q = &r["queueMap"]["RANKED_SOLO_5x5"];
        for (dst, src) in [
            ("tier", "tier"),
            ("division", "division"),
            ("lp", "leaguePoints"),
            ("wins", "wins"),
            ("losses", "losses"),
        ] {
            if let Some(value) = q.get(src).filter(|v| !v.is_null()) {
                entry.insert(dst.into(), value.clone());
            }
        }
    }
    let mastery = match lcu_get(
        lcu,
        &format!("/lol-champion-mastery/v1/{summoner}/champion-mastery"),
    )
    .await
    {
        Some(v) if v.is_array() => Some(v),
        _ => {
            lcu_get(
                lcu,
                &format!("/lol-collections/v1/inventories/{summoner}/champion-mastery"),
            )
            .await
        }
    };
    if let Some(m) = mastery.as_ref().and_then(Value::as_array).and_then(|rows| {
        rows.iter()
            .find(|m| m["championId"].as_i64() == Some(champion))
    }) {
        for (dst, src) in [
            ("masteryPoints", "championPoints"),
            ("masteryLevel", "championLevel"),
        ] {
            if let Some(value) = m.get(src) {
                entry.insert(dst.into(), value.clone());
            }
        }
    }
    if let Some(history) = lcu_get(
        lcu,
        &format!("/lol-match-history/v1/products/lol/{id}/matches?begIndex=0&endIndex=19"),
    )
    .await
    {
        if let Some(stats) = parse_match_history(&history, puuid, champion).as_object() {
            entry.extend(stats.clone());
        }
        let mut games: Vec<&Value> = history["games"]["games"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        games.sort_by_key(|g| std::cmp::Reverse(g["gameCreation"].as_i64().unwrap_or(0)));
        let results: Vec<Value> = games
            .into_iter()
            .filter_map(|game| {
                let participant_id = game["participantIdentities"]
                    .as_array()?
                    .iter()
                    .find(|i| i["player"]["puuid"].as_str() == Some(puuid))?["participantId"]
                    .as_i64()?;
                let me = game["participants"]
                    .as_array()?
                    .iter()
                    .find(|p| p["participantId"].as_i64() == Some(participant_id))?;
                Some(json!({"win":me["stats"]["win"].as_bool()?,"championId":me["championId"]}))
            })
            .take(10)
            .collect();
        if !results.is_empty() {
            entry.insert("recentResults".into(), json!(results));
        }
    }
    entry
}
