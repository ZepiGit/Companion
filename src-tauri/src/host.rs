//! The Tauri side of the seam `companion-backend` defines in `host`.
//!
//! The watcher modules there know nothing of Tauri; everything they need from
//! the shell (windows, Win32 probes, the trackers and overlays that have not
//! moved yet) is answered here by delegating to the existing shell functions.
//! No decision lives in this file.

use companion_backend::backend::Backend;
use companion_backend::host::{
    Handle, Host, LoadingTarget, LoadingTargetProbe, LoadscreenWindow, RectPx, RelicReset,
};
use companion_backend::state::OverlayControl;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Listener, Manager};

use crate::relic_tracker::RelicTracker;

/// Builds the backend handle once, after the managed states exist, and manages
/// it so the shims can hand it to the moved modules.
pub(crate) fn install(app: &AppHandle) {
    let host = TauriHost {
        app: app.clone(),
        loadscreen: TauriLoadscreen { app: app.clone() },
    };
    app.manage(Handle::new(
        host,
        tauri::async_runtime::handle().inner().clone(),
    ));
}

/// The managed handle, for shell code that calls into the moved modules.
pub(crate) fn handle(app: &AppHandle) -> Handle {
    app.state::<Handle>().inner().clone()
}

struct TauriHost {
    app: AppHandle,
    loadscreen: TauriLoadscreen,
}

/// The `loadscreen` webview window and the Win32 probe next to it.
struct TauriLoadscreen {
    app: AppHandle,
}

impl TauriLoadscreen {
    fn window(&self) -> Option<tauri::WebviewWindow> {
        self.app.get_webview_window("loadscreen")
    }
}

fn to_rect(rect: crate::win_overlay::RectPx) -> RectPx {
    RectPx {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn to_target(target: crate::win_overlay::LoadingTarget) -> LoadingTarget {
    LoadingTarget {
        hwnd: target.hwnd,
        pid: target.pid,
    }
}

fn from_target(target: LoadingTarget) -> crate::win_overlay::LoadingTarget {
    crate::win_overlay::LoadingTarget {
        hwnd: target.hwnd,
        pid: target.pid,
    }
}

impl LoadscreenWindow for TauriLoadscreen {
    fn probe_loading_target(&self, previous: Option<LoadingTarget>) -> LoadingTargetProbe {
        match crate::win_overlay::probe_loading_target(previous.map(from_target)) {
            crate::win_overlay::LoadingTargetProbe::Present {
                target,
                bounds,
                foreground,
            } => LoadingTargetProbe::Present {
                target: to_target(target),
                bounds: bounds.map(to_rect),
                foreground,
            },
            crate::win_overlay::LoadingTargetProbe::Absent => LoadingTargetProbe::Absent,
            crate::win_overlay::LoadingTargetProbe::Unknown => LoadingTargetProbe::Unknown,
        }
    }

    fn exists(&self) -> bool {
        self.window().is_some()
    }

    fn outer_position(&self) -> Option<(i32, i32)> {
        let position = self.window()?.outer_position().ok()?;
        Some((position.x, position.y))
    }

    fn inner_size(&self) -> Option<(u32, u32)> {
        let size = self.window()?.inner_size().ok()?;
        Some((size.width, size.height))
    }

    fn is_visible(&self) -> Option<bool> {
        self.window()?.is_visible().ok()
    }

    fn set_position(&self, x: i32, y: i32) {
        if let Some(window) = self.window() {
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        }
    }

    fn set_size(&self, width: u32, height: u32) {
        if let Some(window) = self.window() {
            let _ = window.set_size(tauri::PhysicalSize::new(width, height));
        }
    }

    fn set_ignore_cursor_events(&self, ignore: bool) {
        if let Some(window) = self.window() {
            let _ = window.set_ignore_cursor_events(ignore);
        }
    }

    fn show(&self) -> Result<(), String> {
        match self.window() {
            Some(window) => window.show().map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }

    fn hide(&self) {
        if let Some(window) = self.window() {
            let _ = window.hide();
        }
    }

    fn reassert_topmost(&self) {
        crate::win_overlay::reassert_loading_topmost(&self.app);
    }

    fn reassert_hardening(&self) {
        crate::win_overlay::reassert_hardening(&self.app);
    }
}

impl Host for TauriHost {
    fn backend(&self) -> Backend<'_> {
        crate::commands::backend(&self.app)
    }

    fn loadscreen_window(&self) -> &dyn LoadscreenWindow {
        &self.loadscreen
    }

    fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String> {
        self.app
            .run_on_main_thread(job)
            .map_err(|error| error.to_string())
    }

    fn on_app_storage_changed_boxed(&self, handler: Box<dyn Fn(&str) + Send + Sync>) {
        self.app
            .listen("app-storage-changed", move |event| handler(event.payload()));
    }

    fn reset_fullscreen_hint(&self) {
        crate::win_overlay::reset_fullscreen_hint(&self.app);
    }

    fn show_overlay(&self) {
        crate::overlay_window::show_overlay(&self.app);
    }

    fn hide_overlay(&self) {
        crate::overlay_window::hide_overlay(&self.app);
    }

    fn assert_overlay_on_top(&self) {
        crate::overlay_window::assert_overlay_on_top(&self.app);
    }

    fn league_game_is_foreground(&self) -> bool {
        crate::win_overlay::league_game_is_foreground()
    }

    fn reassert_and_check(&self) -> bool {
        crate::win_overlay::reassert_and_check(&self.app)
    }

    /// Read-only HUD metadata and the real client geometry. The existing parser caches
    /// game.cfg for five seconds. A missing value stays null on purpose.
    fn minimap_hud(&self) -> Option<Value> {
        let bounds = crate::win_overlay::league_game_client_bounds()?;
        let path = crate::game_config::find_lol_config_path().ok()?;
        let config = crate::game_config::parse_game_config(&path).ok()?;
        Some(json!({
            "gameClientRectPx":{"x":bounds.left,"y":bounds.top,
                "width":bounds.right-bounds.left,"height":bounds.bottom-bounds.top},
            "gameForeground":crate::win_overlay::league_game_is_foreground(),
            "flipMinimap":config.flip_minimap,"minimapScaleMilli":config.minimap_scale_milli,
            "globalScaleMilli":config.global_scale_milli
        }))
    }

    fn jungle_poll_ticket(&self) -> u64 {
        crate::jungle_tracker::poll_ticket(&self.app)
    }

    fn jungle_on_game_end(&self) {
        crate::jungle_tracker::on_game_end(&self.app);
    }

    fn jungle_on_live(&self, raw: &Arc<Value>, context: &Value) {
        crate::jungle_tracker::on_live(&self.app, raw, context);
    }

    fn relic_generation(&self) -> u64 {
        crate::relic_tracker::generation(&self.app.state::<RelicTracker>())
    }

    fn reset_relic_tracker(&self, reset: RelicReset) {
        crate::reset_relic_tracker(&self.app, reset);
    }

    fn observe_relics(&self, raw: &Arc<Value>, context: &Value, ticket: u64) {
        observe_relics(&self.app, raw, context, ticket);
    }

    fn native_overlay_invalidate(&self) {
        self.app
            .state::<crate::native_overlay_bridge::NativeOverlayBridge>()
            .invalidate();
    }

    fn native_overlay_record_live(
        &self,
        requested_control: OverlayControl,
        context: &Value,
        observed: Option<u64>,
        hud: Option<&Value>,
    ) -> Option<Value> {
        crate::native_overlay_bridge::record_live(
            &self.app,
            requested_control,
            context,
            observed,
            hud,
        )
        .and_then(|binding| serde_json::to_value(binding).ok())
    }

    fn augment_overlay_on_live(
        &self,
        game_mode: &str,
        champion: &str,
        raw_champion: &str,
        context: &Value,
    ) {
        crate::augment_overlay::on_live(&self.app, game_mode, champion, raw_champion, context);
    }

    fn augment_overlay_on_game_end(&self) {
        crate::augment_overlay::on_game_end(&self.app);
    }
}

/// The worker starts only when relic_tracker has accepted this reply as a binding (master,
/// raw Map12 = mapId, ARAM or KIWI, queue, terrain, session, positive clock, geometry).
/// There is no second, different gate here.
fn relic_worker_bound(
    snapshot: &crate::relic_tracker::RelicTimersSnapshot,
    context: &Value,
) -> bool {
    snapshot.session_key.as_deref().is_some_and(|session| {
        !session.trim().is_empty() && context["sessionKey"].as_str() == Some(session)
    })
}

fn observe_relics(app: &AppHandle, raw: &Arc<Value>, context: &Value, ticket: u64) {
    if let Some(snapshot) = crate::relic_tracker::on_live(app, raw, context, ticket) {
        crate::publish_relic_snapshot(app, &snapshot);
    }
    let tracker = app.state::<RelicTracker>();
    if app
        .state::<companion_backend::state::AppState>()
        .overlay_snapshot()
        .enabled
        && relic_worker_bound(&crate::relic_tracker::get_snapshot(&tracker), context)
    {
        // relic_tracker owns the singleton guard and the repeated context and resource checks.
        crate::relic_tracker::spawn_observer(app.clone(), crate::publish_relic_snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w2_relic_worker_requires_tracker_binding_of_this_session() {
        let mut snapshot = crate::relic_tracker::RelicTimersSnapshot::default();
        let context = json!({"sessionKey":"live:3"});
        assert!(!relic_worker_bound(&snapshot, &context));
        snapshot.session_key = Some("live:2".into());
        assert!(!relic_worker_bound(&snapshot, &context));
        snapshot.session_key = Some("live:3".into());
        assert!(relic_worker_bound(&snapshot, &context));
        assert!(!relic_worker_bound(&snapshot, &json!({"sessionKey":null})));
        snapshot.session_key = Some(" ".into());
        assert!(!relic_worker_bound(&snapshot, &json!({"sessionKey":" "})));
    }
}
