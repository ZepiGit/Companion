//! Scoreboard placement is learned on distinct key presses; only matching
//! detections are persisted. The held key, never capture, controls visibility.
use crate::{host::Handle, lock_ext::LockExt};
use companion_core::scoreboard::{RectPx, ScoreboardGeometry};
use companion_ipc::EventName;
use rusqlite::OptionalExtension;
use serde::Serialize;

const CACHE_KEY: &str = "scoreboardGeometry_v1";

#[derive(Default)]
pub struct ProbeState {
    session: Option<String>,
    cache_key: Option<String>,
    patch: Option<String>,
    scale: Option<u64>,
    geometry: Option<ScoreboardGeometry>,
    confirmed: bool,
    client: RectPx,
    pub(crate) key: String,
    enabled: bool,
    key_down: bool,
    busy: bool,
    failure_logged: bool,
    generation: u64,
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

fn cache_key(client: RectPx, scale: u64, patch: &str) -> Option<String> {
    let mut parts = patch.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    Some(format!(
        "{}x{}@{}@{}.{}",
        client.width, client.height, scale, major, minor
    ))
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
    fn press(&mut self, down: bool) -> bool {
        let was_down = std::mem::replace(&mut self.key_down, down);
        down && !was_down
            && self.enabled
            && !self.confirmed
            && !self.busy
            && self.cache_key.is_some()
            && self.session.is_some()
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

fn stored(app: &Handle, key: &str) -> Result<Option<String>, String> {
    app.backend().storage.with_connection(|db| {
        db.query_row("SELECT value FROM app_state WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|error| error.to_string())
    })
}

pub fn on_game_end(app: &Handle) {
    {
        let mut state = app.backend().state.scoreboard.lock_recover();
        if state.session.is_none() && state.geometry.is_none() {
            return;
        }
        let generation = state.generation.wrapping_add(1);
        *state = ProbeState {
            generation,
            ..ProbeState::default()
        };
    }
    publish(app);
}

/// Live updates reuse the HUD metadata already read for this poll.
pub fn on_live(app: &Handle, context: &serde_json::Value) {
    let session = context["sessionKey"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("generation:{}", context["contextGeneration"]));
    let changed = {
        let mut state = app.backend().state.scoreboard.lock_recover();
        let changed = state.session.as_ref() != Some(&session);
        if changed {
            let generation = state.generation.wrapping_add(1);
            *state = ProbeState {
                session: Some(session),
                generation,
                ..ProbeState::default()
            };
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
}

fn refresh_preferences(app: &Handle) {
    let hold = stored(app, "overlayHold_v1").ok().flatten();
    let hold = companion_core::overlay_cards::hold::HoldDoc::read(hold.as_deref())
        .0
        .config("itemdiff");
    let enabled = stored(app, "itemdiff_v1")
        .ok()
        .flatten()
        .is_none_or(|value| value != "0" && value != "false");
    let mut state = app.backend().state.scoreboard.lock_recover();
    state.key = hold.key;
    state.enabled = enabled;
}

fn refresh_geometry(app: &Handle, hud: &serde_json::Value) -> bool {
    let scale = hud["globalScaleMilli"].as_u64();
    let client = serde_json::from_value::<RectPx>(hud["gameClientRectPx"].clone()).ok();
    let mut state = app.backend().state.scoreboard.lock_recover();
    let key = client
        .zip(scale)
        .zip(state.patch.as_deref())
        .and_then(|((client, scale), patch)| cache_key(client, scale, patch));
    let changed = state.cache_key != key || state.scale != scale || client != Some(state.client);
    if state.cache_key != key || state.scale != scale || client.is_none() {
        state.generation = state.generation.wrapping_add(1);
        state.geometry = key
            .as_ref()
            .and_then(|key| {
                stored(app, CACHE_KEY)
                    .ok()
                    .flatten()
                    .and_then(|text| {
                        serde_json::from_str::<
                                std::collections::BTreeMap<String, ScoreboardGeometry>,
                            >(&text)
                            .ok()
                    })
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
        state.failure_logged = false;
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

pub fn replay(app: &Handle) {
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
pub fn on_key(app: &Handle, key: &str, down: bool) {
    refresh_preferences(app);
    let generation = {
        let mut state = app.backend().state.scoreboard.lock_recover();
        if crate::hold_keys::key_name_to_vk(&state.key) != crate::hold_keys::key_name_to_vk(key) {
            return;
        }
        if !state.press(down)
            || !crate::game_watcher::in_game(app.backend().state)
            || !app.backend().state.overlays_enabled()
        {
            return;
        }
        state.busy = true;
        state.generation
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
    let window = augment_capture::find_game()?;
    let geometry = augment_capture::geometry(window)?;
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
    let mut capture = Capture::start_with(&mut CaptureDevice::default(), window, geometry, true)?;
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
    let learned = {
        let mut state = app.backend().state.scoreboard.lock_recover();
        if state.generation != generation {
            return;
        }
        state.busy = false;
        match result {
            Ok(geometry) => {
                let confirmed = state.learn(geometry);
                Some(if confirmed {
                    state.cache_key.clone().zip(state.geometry.clone())
                } else {
                    None
                })
            }
            Err(error) => {
                if !state.failure_logged {
                    tracing::warn!("Scoreboard-Erkennung fehlgeschlagen grund={error}");
                    state.failure_logged = true;
                }
                None
            }
        }
    };
    if let Some(confirmed) = learned {
        if let Some((key, geometry)) = confirmed {
            let mut entries = stored(app, CACHE_KEY)
                .ok()
                .flatten()
                .and_then(|text| {
                    serde_json::from_str::<std::collections::BTreeMap<String, ScoreboardGeometry>>(
                        &text,
                    )
                    .ok()
                })
                .unwrap_or_default();
            entries.insert(key, geometry);
            let result = serde_json::to_string(&entries)
                .map_err(|e| e.to_string())
                .and_then(|text| {
                    app.backend()
                        .storage
                        .set_owned(app.backend().events, CACHE_KEY, &text)
                });
            if let Err(error) = result {
                tracing::warn!("Scoreboard-Geometrie nicht gespeichert grund={error}");
            }
        }
        publish(app);
    }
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
        assert!(state.press(true));
        assert!(!state.learn(board()));
        assert!(!state.press(true));
        assert!(!state.press(false));
        state.busy = true;
        assert!(!state.press(true));
        state.busy = false;
        assert!(!state.press(true));
        assert!(!state.press(false));
        assert!(state.press(true));
        assert!(state.learn(board()));
        assert!(!state.press(false));
        assert!(!state.press(true));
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
}
