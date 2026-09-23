use crate::data_dragon::ChampMap;

use crate::local_http::local_client;
use crate::lock_ext::{LockExt, RwLockExt};
use crate::state::{AppState, Lcu};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::game_watcher::{emit_status, lcu_auth, lcu_idle_backoff, spawn_history_sync};

use futures_util::{SinkExt, StreamExt};
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

fn emit_runtime_event(app: &AppHandle, event: &str, payload: Value) {
    let state = app.state::<AppState>();
    {
        let mut runtime = state.runtime.lock_recover();
        match event {
            "gameflow" => runtime.gameflow = Some(payload.clone()),
            "locale" => runtime.locale = Some(payload.clone()),
            "summoner" => runtime.summoner = Some(payload.clone()),
            "champ-select" => runtime.champ_select = Some(payload.clone()),
            _ => {}
        }
    }
    let _ = app.emit(event, payload);
}

fn begin_queue_session(state: &AppState) -> u64 {
    let generation = state.queue_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let mut queue = state.queue_mode.lock_recover();
    queue.generation = generation;
    queue.mode.clear();
    generation
}

fn invalidate_queue_session(state: &AppState) {
    let _ = begin_queue_session(state);
}

fn update_queue_mode(state: &AppState, generation: u64, mode: &str) -> bool {
    if state.queue_generation.load(Ordering::SeqCst) != generation {
        return false;
    }
    let mut queue = state.queue_mode.lock_recover();
    if queue.generation != generation {
        return false;
    }
    queue.mode = mode.to_string();
    true
}

fn current_select_mode(state: &AppState, aram: bool) -> String {
    if aram {
        return "ARAM".into();
    }
    if state.queue_mode.lock_recover().mode == "CHERRY" {
        "ARENA".into()
    } else {
        String::new()
    }
}

pub(crate) async fn lcu_lifecycle(app: AppHandle, champs: ChampMap) {
    let state = app.state::<AppState>();
    let mut idle_streak: u32 = 0;
    loop {
        let candidates = find_lockfiles();
        if candidates.is_empty() {
            emit_status(&app, "lcu", "client_offline");
            tokio::time::sleep(lcu_idle_backoff(idle_streak)).await;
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

            // Snapshot-Daten vor dem Disconnect-Status leeren; dadurch kann ein
            // spaetes frontend_ready keine alte Sitzung wiederherstellen.
            {
                let mut runtime = state.runtime.lock_recover();
                runtime.gameflow = None;
                runtime.summoner = None;
                runtime.champ_select = None;
            }
            invalidate_queue_session(&state);
            *state.current_lcu.lock_recover() = None;
            clear_champ_select(&app);
            // Der Spielprozess kann während eines LCU-Reconnects weiterladen.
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
            // Kandidat war beim REST-Probe erreichbar, scheiterte aber vor dem
            // WebSocket-Connect. Ohne Pause mit dem naechsten Lockfile fortfahren.
        }

        if had_live_connection {
            idle_streak = 0;
            tokio::time::sleep(Duration::from_secs(3)).await;
        } else {
            emit_status(&app, "lcu", "client_offline");
            tokio::time::sleep(lcu_idle_backoff(idle_streak)).await;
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

pub(crate) async fn run_lcu(app: &AppHandle, lcu: &Lcu, champs: &ChampMap) -> anyhow::Result<()> {
    let state = app.state::<AppState>();
    let auth = lcu_auth(lcu);
    let http = local_client();

    // Aktuelle Phase initial per REST (WS liefert nur Änderungen)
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
    let reconnecting_to_draft =
        phase == "ChampSelect" && state.gameflow_phase.lock_recover().as_str() == "ChampSelect";
    emit_runtime_event(app, "gameflow", json!({ "phase": phase }));
    handle_phase(app, lcu, phase.as_str().unwrap_or(""));
    if reconnecting_to_draft {
        // Disconnect verwirft den Queue-Modus, aber nicht die Phase. Deshalb
        // greift der normale Phasenwechsel hier nicht; vor dem Draft-Replay
        // die neue Verbindung abfragen, statt Arena dauerhaft als SR zu zeigen.
        let generation = state.queue_generation.load(Ordering::SeqCst);
        fetch_queue_mode(app.clone(), lcu.clone(), generation).await;
    }

    // Spielsprache (z. B. en_GB, de_DE) — Frontend lädt damit die passende
    // lokalisierte Item-Datenbank. Read-only, Vanguard-safe.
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
                emit_runtime_event(app, "locale", json!({ "locale": loc }));
            }
        }
    }

    // WebSocket mit Basic-Auth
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
    // Creds für Ad-hoc-Abfragen (get_profile) bereitlegen und die Identität des
    // eingeloggten Spielers sofort ans Frontend melden (auch bei Reconnect).
    *state.current_lcu.lock_recover() = Some(lcu.clone());
    tauri::async_runtime::spawn(emit_summoner(app.clone(), lcu.clone()));

    // WAMP-artiges Protokoll: Opcode 5 = SUBSCRIBE
    ws.send(Message::Text(
        r#"[5, "OnJsonApiEvent_lol-gameflow_v1_gameflow-phase"]"#.into(),
    ))
    .await?;
    ws.send(Message::Text(
        r#"[5, "OnJsonApiEvent_lol-champ-select_v1_session"]"#.into(),
    ))
    .await?;

    // Champ-Select feuert bei jedem Timer-Tick — nur echte Änderungen melden
    let mut select_state = ChampSelectState::default();
    // Reconnect im laufenden Draft: WS liefert keine bereits vorhandenen Picks.
    let in_draft = state.gameflow_phase.lock_recover().as_str() == "ChampSelect";
    if in_draft {
        if let Some(session) = lcu_get(lcu, "/lol-champ-select/v1/session").await {
            let initial = json!([8,"OnJsonApiEvent_lol-champ-select_v1_session",{"data":session,"eventType":"Update"}]);
            handle_lcu_event(app, lcu, &initial.to_string(), &mut select_state, champs);
        }
    }

    while let Some(msg) = ws.next().await {
        match msg? {
            // LCU schickt direkt nach Subscribe eine leere Nachricht — ignorieren
            Message::Text(txt) if !txt.is_empty() => {
                handle_lcu_event(app, lcu, &txt, &mut select_state, champs)
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    Ok(())
}

fn spawn_augment_picks(app: &AppHandle, lcu: &Lcu) {
    let app = app.clone();
    let lcu = lcu.clone();
    tauri::async_runtime::spawn(async move {
        for path in [
            "/lol-end-of-game/v1/eog-stats-block",
            "/lol-end-of-game/v1/gameclient-eog-stats-block",
        ] {
            let Some(body) = lcu_get(&lcu, path).await else {
                continue;
            };
            let Some(picks) = crate::augment_picks::picks_from_eog(&body) else {
                continue;
            };
            let value = crate::augment_picks::with_catalog_names(picks.to_json()).await;
            let _ = app.emit("augment-picks", value);
            return;
        }
    });
}

pub(crate) fn handle_phase(app: &AppHandle, lcu: &Lcu, phase: &str) {
    let state = app.state::<AppState>();
    let previous = std::mem::replace(&mut *state.gameflow_phase.lock_recover(), phase.to_string());
    if phase != "ChampSelect" && previous == "ChampSelect" {
        clear_champ_select(app);
    }
    match phase {
        "ChampSelect" => {
            if previous != "ChampSelect" {
                crate::loadscreen_manager::finish_loading(app);
                state.game_started.store(false, Ordering::Release);
                let generation = begin_queue_session(&state);
                crate::win_overlay::reset_fullscreen_hint(app);
                tauri::async_runtime::spawn(fetch_queue_mode(app.clone(), lcu.clone(), generation));
            }
        }
        "GameStart" | "InProgress" => crate::loadscreen_manager::start_loading(app, lcu),
        _ => {
            invalidate_queue_session(&state);
            crate::loadscreen_manager::finish_loading(app);
            // Die Live-API kennt angebotene Augments nicht. Gewählte IDs stehen
            // nur kurz nach Spielende in einem der beiden EOG-Blöcke; später
            // ist der Endpunkt leer. Deshalb sofort beim Verlassen der Partie.
            if matches!(previous.as_str(), "InProgress" | "GameStart" | "Reconnect")
                && !matches!(phase, "InProgress" | "GameStart" | "Reconnect")
            {
                spawn_augment_picks(app, lcu);
            }
            if phase == "EndOfGame" && previous != phase {
                spawn_history_sync(app);
            }
        }
    }
}

fn clear_champ_select(app: &AppHandle) {
    let state = app.state::<AppState>();
    let seq = state.champ_select_seq.fetch_add(1, Ordering::AcqRel) + 1;
    emit_runtime_event(
        app,
        "champ-select",
        json!({"active":false,"seq":seq,"championId":0,
        "allies":[],"enemies":[],"enemyPositions":[],"myTeam":[],"theirTeam":[],"actions":[]}),
    );
}

/// Vollständiger beobachtbarer Draft-Snapshot. Keine abgeleiteten Gegner-Hovers
/// und keine Namen als Champion-ID-Ersatz; unaufgedeckte Slots bleiben leer.
fn draft_snapshot(
    data: &Value,
    champs: &std::collections::HashMap<i64, crate::data_dragon::ChampInfo>,
    mode: &str,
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
                    "assignedPosition",
                    "selectedPosition",
                    "rerollRemaining",
                ] {
                    if let Some(v) = p.get(key) {
                        out.insert(key.into(), v.clone());
                    }
                }
                // Mitspieler-Identitäten nur weitergeben, wenn die LCU sie tatsächlich offenlegt.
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
    let positions:Vec<Value>=parse_enemy_positions(data).into_iter().map(|p|json!({"championId":p.champion_id,"name":name(p.champion_id),"position":p.position})).collect();
    json!({"active":true,"championId":champion,"name":name(champion),
        "position":me.and_then(|p|p["assignedPosition"].as_str()).unwrap_or(""),"mode":mode,
        "allies":allies,"enemies":enemies,"enemyPositions":positions,"myTeamCell":cell,
        "myTeam":my_team,"theirTeam":their_team,"actions":actions,"bans":data["bans"],
        "timer":data["timer"],"benchEnabled":data["benchEnabled"],"benchChampions":data["benchChampions"]})
}

/// Timeränderungen sind billige Snapshots; die UI entkoppelt Netzwerk-Abfragen
/// über eigene Input-Signaturen. So friert die Pick-Uhr nicht bei 22 Sekunden ein.
pub(crate) fn handle_lcu_event(
    app: &AppHandle,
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
            emit_runtime_event(app, "gameflow", json!({"phase":phase}));
            handle_phase(app, lcu, phase);
        }
        "OnJsonApiEvent_lol-champ-select_v1_session" => {
            let data = &payload["data"];
            if payload["eventType"] == "Delete" || !data.is_object() {
                clear_champ_select(app);
                *state = ChampSelectState::default();
                return;
            }
            let mode = current_select_mode(&app.state::<AppState>(), data["benchEnabled"] == true);
            let mut snapshot = {
                let map = champs.read_recover();
                draft_snapshot(data, &map, &mode)
            };
            if snapshot == state.snapshot {
                return;
            }
            state.champ = snapshot["championId"].as_i64().unwrap_or(0);
            state.mode = mode;
            state.snapshot = snapshot.clone();
            snapshot["seq"] = json!(
                app.state::<AppState>()
                    .champ_select_seq
                    .fetch_add(1, Ordering::AcqRel)
                    + 1
            );
            emit_runtime_event(app, "champ-select", snapshot);
        }
        _ => {}
    }
}

/// Riot-ID + Level + Icon des eingeloggten Spielers ans Frontend melden, sobald
/// die LCU-Verbindung steht (und bei jedem Reconnect). Best-effort: schlägt der
/// Call fehl, wird nichts gemeldet — der Verbindungszustand trägt das
/// "status"-Event. Quelle: /lol-summoner/v1/current-summoner.
pub(crate) async fn emit_summoner(app: AppHandle, lcu: Lcu) {
    let Some(s) = lcu_get(&lcu, "/lol-summoner/v1/current-summoner").await else {
        return;
    };
    // gameName ist auf neueren Clients getrennt vom Tag; ist es leer, fällt der
    // (kombinierte) displayName als Anzeigename ein.
    *app.state::<AppState>().own_puuid.lock_recover() = s["puuid"]
        .as_str()
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    let name = s["gameName"]
        .as_str()
        .filter(|x| !x.is_empty())
        .or_else(|| s["displayName"].as_str())
        .unwrap_or("");
    emit_runtime_event(
        &app,
        "summoner",
        json!({
            "puuid": s["puuid"].as_str().unwrap_or(""),
            "gameName": name,
            "tagLine": s["tagLine"].as_str().unwrap_or(""),
            "level": s["summonerLevel"].as_i64().unwrap_or(0),
            "profileIconId": s["profileIconId"].as_i64().unwrap_or(0),
        }),
    );

    // Account bekannt ⇒ lokale Historie nachziehen. Beim ersten Start füllt das
    // die DB (bis zu 200 Partien), danach trägt es nur die Spiele nach, die
    // seit dem letzten Lauf dazugekommen sind — inklusive derer, die außerhalb
    // dieser App gespielt wurden. Best-effort, im Hintergrund: ein Fehlschlag
    // bleibt folgenlos, die Profilansicht zeigt dann die Live-Liste der LCU.
    let storage = app.state::<crate::storage::Storage>();
    let app_state = app.state::<AppState>();
    let payload = match crate::match_history::sync(&storage, &app_state).await {
        Ok(value) => value,
        Err(error) => json!({ "error": error }),
    };
    let _ = app.emit("match-history", payload);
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

/// Ladebildschirm-Overlay je nach Gameflow-Phase anzeigen/verstecken.
/// GameStart = Loading läuft; sobald die Live-API antwortet (Spiel gerendert)
/// blendet der Live-Poll aus. Alle anderen Phasen räumen auf.
/// gameMode der aktuellen Lobby aus der Gameflow-Session lesen (für die
/// Arena-Erkennung im Champ Select). Best-effort: schlägt der Call fehl,
/// bleibt der zuletzt bekannte Wert stehen.
pub(crate) async fn fetch_queue_mode(app: AppHandle, lcu: Lcu, generation: u64) {
    let state = app.state::<AppState>();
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
            if let Some(m) = v["gameData"]["queue"]["gameMode"].as_str() {
                if update_queue_mode(&state, generation, m) {
                    let mode = if m == "CHERRY" { "ARENA" } else { "" };
                    let changed = {
                        let mut runtime = state.runtime.lock_recover();
                        runtime.champ_select.as_mut().and_then(|payload| {
                            if payload["active"] != false
                                && payload["mode"].as_str() != Some("ARAM")
                                && payload["mode"].as_str() != Some(mode)
                            {
                                payload["mode"] = json!(mode);
                                payload["seq"] = json!(
                                    state.champ_select_seq.fetch_add(1, Ordering::AcqRel) + 1
                                );
                                Some(payload.clone())
                            } else {
                                None
                            }
                        })
                    };
                    if let Some(payload) = changed {
                        let _ = app.emit("champ-select", payload);
                    }
                }
            }
        }
    }
}

/// Kandidaten-Pfade: Laufwerk × bekanntes Installationsverzeichnis, plus ein
/// optionaler RIOT_LOL_DIR-Override für untypische Installationen.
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
    #[allow(dead_code)] // Discovery-Metadatum, wie `pid` (für spätere Diagnose nutzbar)
    path: PathBuf,
    lcu: Lcu,
    #[allow(dead_code)]
    pid: u32,
}

/// Lockfile-Format: `LeagueClient:PID:Port:Passwort:Protokoll`
fn parse_lockfile(path: &PathBuf) -> Option<LcuCandidate> {
    let content = std::fs::read_to_string(path).ok()?;
    let parts: Vec<&str> = content.trim().split(':').collect();
    let pid = parts.get(1)?.parse::<u32>().ok()?;
    let port = parts.get(2)?.parse::<u16>().ok()?;
    let token = parts.get(3)?.to_string();
    let protocol = *parts.get(4)?;
    if pid == 0 || port == 0 || token.is_empty() || protocol != "https" {
        return None;
    }
    Some(LcuCandidate {
        path: path.clone(),
        lcu: Lcu { port, token },
        pid,
    })
}

fn find_lockfiles() -> Vec<LcuCandidate> {
    lockfile_candidates()
        .into_iter()
        .filter(|path| path.is_file())
        .filter_map(|path| parse_lockfile(&path))
        .collect()
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct EnemyPos {
    pub(crate) champion_id: i64,
    pub(crate) position: String,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct ChampSelectState {
    pub(crate) champ: i64,
    pub(crate) mode: String,
    snapshot: Value,
}

/// Liest die Gegner-Picks samt zugewiesener Lane aus einer Champ-Select-Session.
/// Ausgelagert, damit die Zuordnung ohne laufenden LCU testbar ist.
///
/// Noch nicht gelockte Slots (`championId == 0`) fallen raus. Fehlt
/// `assignedPosition` (ARAM, Arena, Blind Pick, Custom), bleibt die Position
/// leer — der Pick wird trotzdem geführt, weil er für die Matchup-Anzeige zählt.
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

/// Unterverzeichnisse, in denen League typischerweise installiert ist.
/// Werden gegen alle gängigen Laufwerksbuchstaben kombiniert, statt nur
/// C:/D: hart zu kodieren (alter Bug: Installation auf z. B. E:/G: → nie
/// gefunden). Registry-/Prozess-basierte Erkennung wäre noch robuster und
/// ist als Folgeschritt vorgemerkt.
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
    fn draft_snapshot_keeps_hover_swaps_spells_and_empty_slots() {
        let champs = std::collections::HashMap::new();
        let mut data = json!({"localPlayerCellId":0,
            "myTeam":[{"cellId":0,"championId":0,"championPickIntent":103,"spell1Id":4,"assignedPosition":"middle"}],
            "theirTeam":[{"cellId":5,"championId":0,"assignedPosition":"top"}],
            "actions":[[{"type":"pick","actorCellId":0,"championId":103,"completed":false}]],
            "timer":{"phase":"PLANNING","adjustedTimeLeftInPhase":22000}});
        let hovering = draft_snapshot(&data, &champs, "");
        assert_eq!(hovering["championId"], 103);
        assert_eq!(hovering["theirTeam"][0]["championId"], 0);
        assert_eq!(hovering["enemies"], json!([]));
        data["myTeam"][0]["championId"] = json!(222);
        data["myTeam"][0]["spell1Id"] = json!(7);
        data["actions"][0][0]["completed"] = json!(true);
        let locked = draft_snapshot(&data, &champs, "");
        assert_eq!(locked["championId"], 222);
        assert_eq!(locked["myTeam"][0]["spell1Id"], 7);
        assert_eq!(locked["actions"][0]["completed"], true);
        data["myTeam"][0]["championId"] = json!(0);
        data["myTeam"][0]["championPickIntent"] = json!(0);
        let empty = draft_snapshot(&data, &champs, "");
        assert_eq!(empty["championId"], 0);
        assert_eq!(empty["active"], true);
        assert_eq!(empty["allies"], json!([]));
    }

    #[test]
    fn champion_event_before_mode_fetch_becomes_a_dedup_change() {
        let state = AppState::default();
        let generation = begin_queue_session(&state);
        let before = ChampSelectState {
            champ: 103,
            mode: current_select_mode(&state, false),
            ..Default::default()
        };
        assert!(update_queue_mode(&state, generation, "CHERRY"));
        let after = ChampSelectState {
            champ: 103,
            mode: current_select_mode(&state, false),
            ..Default::default()
        };
        assert_ne!(before, after);
        assert_eq!(after.mode, "ARENA");
    }

    #[test]
    fn mode_fetch_before_champion_event_is_visible_immediately() {
        let state = AppState::default();
        let generation = begin_queue_session(&state);
        assert!(update_queue_mode(&state, generation, "CHERRY"));
        assert_eq!(current_select_mode(&state, false), "ARENA");
        assert_eq!(current_select_mode(&state, true), "ARAM");
    }

    #[test]
    fn late_arena_response_cannot_contaminate_next_session() {
        let state = AppState::default();
        let arena_generation = begin_queue_session(&state);
        assert!(update_queue_mode(&state, arena_generation, "CHERRY"));
        assert_eq!(current_select_mode(&state, false), "ARENA");

        let classic_generation = begin_queue_session(&state);
        assert_ne!(arena_generation, classic_generation);
        assert!(!update_queue_mode(&state, arena_generation, "CHERRY"));
        assert_eq!(current_select_mode(&state, false), "");
        assert!(update_queue_mode(&state, classic_generation, "CLASSIC"));
        assert_eq!(current_select_mode(&state, false), "");
    }

    #[tokio::test]
    async fn stale_first_candidate_does_not_block_live_second_candidate() {
        let candidates = vec![
            LcuCandidate {
                path: PathBuf::from("stale-lockfile"),
                lcu: Lcu {
                    port: 1,
                    token: "stale".into(),
                },
                pid: 1,
            },
            LcuCandidate {
                path: PathBuf::from("live-lockfile"),
                lcu: Lcu {
                    port: 2,
                    token: "live".into(),
                },
                pid: 2,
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
                // Slot ohne assignedPosition (ARAM/Blind): Pick zaehlt, Lane leer.
                EnemyPos {
                    champion_id: 86,
                    position: String::new()
                },
            ]
        );
    }

    #[test]
    fn enemy_positions_are_empty_without_their_team() {
        assert_eq!(parse_enemy_positions(&json!({})), Vec::<EnemyPos>::new());
    }
}
