//! The host knows which windows are wanted before a pipe or HWND exists.
//! Focus loss pauses rendering but does not end a game session.
use crate::host::Handle;
use crate::lock_ext::LockExt;
use crate::storage::Storage;
use companion_core::overlay::profiles::{
    OverlayProfiles, ProfileTarget, PROFILES_KEY, VISUAL_MODULES,
};
use companion_core::overlay_cards::{hold::build_hotkeys, registry::read_switch};
use companion_core::prefs::keys;
use futures_util::future::select;
use rusqlite::OptionalExtension;
use serde_json::Value;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use tokio::sync::Notify;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Game {
    pub mode: &'static str,
    pub role: Option<&'static str>,
    pub map: Option<i64>,
    pub timed: bool,
    pub smite: bool,
    pub observed_map: bool,
    pub classic_rift: bool,
    pub manual_camps: bool,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Demand {
    pub renderer: bool,
    pub hud: bool,
    pub tracker_hud: bool,
    pub events: bool,
    pub item_diff: bool,
    pub bridge: bool,
    #[cfg(windows)]
    pub key_mask: u128,
}

#[derive(Default)]
pub(crate) struct Preferences {
    cached: Mutex<Option<(Game, Demand)>>,
    pub(crate) changed: Notify,
}

impl Preferences {
    pub fn changed(&self, key: &str) {
        if matches!(
            key,
            PROFILES_KEY | keys::BUILD_HOTKEYS_V1 | keys::OVERLAY_HOLD_V1
        ) || VISUAL_MODULES.iter().any(|module| module.global_key == key)
        {
            self.invalidate();
        }
    }

    pub fn invalidate(&self) {
        *self.cached.lock_recover() = None;
        self.changed.notify_waiters();
    }
}

impl Game {
    fn resolve(self, storage: &Storage) -> Result<Demand, String> {
        if let Some((game, demand)) = *storage.overlay_prefs.cached.lock_recover() {
            if game == self {
                return Ok(demand);
            }
        }
        // Match commit-time invalidation: SQLite before the short cache lock.
        storage.with_connection(|db| {
            let mut query = db
                .prepare_cached("SELECT value FROM app_state WHERE key = ?1")
                .map_err(|e| e.to_string())?;
            let mut get = |key: &str| -> Result<Option<String>, String> {
                query
                    .query_row([key], |row| row.get(0))
                    .optional()
                    .map_err(|e| e.to_string())
            };
            let profiles =
                OverlayProfiles::parse_stored(get(PROFILES_KEY)?.as_deref()).unwrap_or_default();
            let target = if profiles.automatic {
                ProfileTarget::for_context(self.mode, self.role).unwrap_or(ProfileTarget::Default)
            } else {
                ProfileTarget::Default
            };
            let layout = profiles.effective_for_target(target);
            let (prev, next) = build_hotkeys(get(keys::BUILD_HOTKEYS_V1)?.as_deref());
            let mut demand = Demand {
                renderer: !prev.is_empty() || !next.is_empty(),
                ..Default::default()
            };
            #[cfg(windows)]
            let holds = {
                demand.key_mask = crate::hold_keys::mask(&prev) | crate::hold_keys::mask(&next);
                companion_core::overlay_cards::hold::HoldDoc::read(
                    get(keys::OVERLAY_HOLD_V1)?.as_deref(),
                )
                .0
            };
            for module in VISUAL_MODULES {
                let eligible = match module.id {
                    "wards" => self.mode == "RIFT",
                    "jungler" => self.classic_rift,
                    "jungle-route" => self.map == Some(11) && self.smite,
                    "aram-heal" => self.observed_map && self.map == Some(12),
                    "augments" => matches!(self.mode, "ARENA" | "MAYHEM"),
                    "inhibitors" => self.observed_map,
                    "timers" => self.timed || self.manual_camps,
                    "itemdiff" => self.timed,
                    _ => true,
                };
                if !eligible {
                    continue;
                }
                let raw = get(module.global_key)?;
                let on = match module.default_on {
                    Some(default) => read_switch(raw.as_deref(), default),
                    None => raw
                        .as_deref()
                        .and_then(|v| serde_json::from_str::<Value>(v).ok())
                        .is_some_and(|cfg| cfg["enabled"] == true),
                };
                if !on {
                    continue;
                }
                // A profile mask does not revoke consent for trackers used by Live.
                demand.tracker_hud |= module.backend_owned;
                demand.hud |= module.backend_owned;
                if layout.is_hidden(module.id) {
                    continue;
                }
                demand.renderer = true;
                #[cfg(windows)]
                if let Some(row) = companion_core::overlay_cards::registry::HOLD_ROWS
                    .iter()
                    .find(|row| row.card == module.id)
                {
                    let config = holds.config(row.panel);
                    if config.mode == "hold" {
                        demand.key_mask |= crate::hold_keys::mask(&config.key);
                    }
                }
                demand.bridge |= matches!(module.id, "timers" | "augments");
                demand.item_diff |= module.id == "itemdiff";
                demand.events |= self.timed && matches!(module.id, "timers" | "inhibitors");
                demand.hud |= matches!(
                    module.id,
                    "itemdiff" | "timers" | "inhibitors" | "jungle-route"
                ) || (module.id == "augments" && self.mode == "MAYHEM");
            }
            *storage.overlay_prefs.cached.lock_recover() = Some((self, demand));
            Ok(demand)
        })
    }
}

impl Handle {
    pub(crate) fn game_demand(&self, game: Game) -> Demand {
        let backend = self.backend();
        if !backend.state.overlays_enabled() {
            return Demand::default();
        }
        let mut demand = game.resolve(backend.storage).unwrap_or_default();
        if !backend.native_windows.is_active() {
            // COMPANION_OVERLAY=off keeps the Live tab and its trackers available.
            demand.renderer = false;
            #[cfg(windows)]
            {
                demand.key_mask = 0;
            }
            demand.events = false;
            demand.bridge = false;
            demand.item_diff = false;
            demand.hud = demand.tracker_hud;
        }
        demand
    }

    fn wants_renderer(&self, running: bool) -> bool {
        let backend = self.backend();
        let windows = backend.native_windows;
        let state = backend.state;
        if !state.overlays_enabled() {
            return false;
        }
        if windows.loadscreen.state().visible
            || (running
                && state.loadscreen_on.load(Ordering::Acquire)
                && !state.loadscreen_live_only.load(Ordering::Acquire)
                && state.loading.lock_recover().active)
        {
            return true;
        }
        let visible = windows.overlay.state().visible;
        if visible && (state.overlay_interactive() || state.overlay_preview.load(Ordering::Acquire))
        {
            return true;
        }
        let game = *windows.live.borrow();
        (running || visible) && game.is_some_and(|game| self.game_demand(game).renderer)
    }

    /// Window requests can precede the child handshake. Wait for them without
    /// a timer or a subscription to the event stream.
    pub async fn wait_renderer_change(&self, running: bool) {
        self.wait_demand_change(running, || self.wants_renderer(running))
            .await;
    }

    pub(crate) async fn wait_demand_change(&self, running: bool, wanted: impl Fn() -> bool) {
        let backend = self.backend();
        let windows = backend.native_windows;
        let mut overlay = windows.overlay.subscribe();
        let mut loading = windows.loadscreen.subscribe();
        let mut game = windows.live.subscribe();
        loop {
            let mut prefs = std::pin::pin!(backend.storage.overlay_prefs.changed.notified());
            let mut flags = std::pin::pin!(backend.state.overlay_changed.notified());
            let mut session = std::pin::pin!(backend.state.loading_changed.notified());
            session.as_mut().enable();
            prefs.as_mut().enable();
            flags.as_mut().enable();
            if wanted() != running {
                return;
            }
            let a = std::pin::pin!(overlay.changed());
            let b = std::pin::pin!(loading.changed());
            let c = std::pin::pin!(game.changed());
            let _ = select(
                select(a, b),
                select(c, select(prefs, select(flags, session))),
            )
            .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_windows::OverlayWindows;
    use futures_util::FutureExt;

    const RIFT: Game = Game {
        mode: "RIFT",
        role: Some("MID"),
        map: Some(11),
        timed: true,
        smite: false,
        observed_map: true,
        classic_rift: true,
        manual_camps: true,
    };

    #[tokio::test]
    async fn only_visible_consumers_start_and_last_disable_stops_the_renderer() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let b = app.backend();
        b.storage.initialize_in_memory().unwrap();
        let windows = b.native_windows;
        assert_eq!(app.game_demand(RIFT), Demand::default());
        windows.activate_with(None, None);
        let set = |key: &str, value: &str| b.storage.set_owned(b.events, key, value).unwrap();
        let mut start = std::pin::pin!(app.wait_renderer_change(false));
        assert!(start.as_mut().now_or_never().is_none());
        windows.live.send_replace(Some(RIFT));
        assert!(start.as_mut().now_or_never().is_none());
        windows.overlay.show();
        assert!(start.now_or_never().is_some());
        let mut stop = std::pin::pin!(app.wait_renderer_change(true));
        windows.overlay.hide();
        assert!(stop.as_mut().now_or_never().is_none());
        windows.overlay.show();
        for module in VISUAL_MODULES {
            set(module.global_key, "0");
        }
        assert!(stop.now_or_never().is_some());
        assert_eq!(app.game_demand(RIFT), Demand::default());
        set(keys::INHIBITORS_V1, "1");
        assert!(app.game_demand(RIFT).events);
        assert_eq!(
            app.game_demand(Game {
                observed_map: false,
                ..RIFT
            }),
            Demand::default()
        );
        set(keys::INHIBITORS_V1, "0");
        set(keys::JUNGLE_ROUTE_V1, "1");
        assert!(!app.wants_renderer(false));
        assert!(
            app.game_demand(Game {
                smite: true,
                ..RIFT
            })
            .renderer
        );
        set(keys::MAYHEM_TIER_V1, "1");
        assert!(!app.wants_renderer(false));
        let arena = app.game_demand(Game {
            mode: "ARENA",
            map: Some(30),
            ..RIFT
        });
        assert!(arena.renderer && !arena.hud);
        let mayhem = Game {
            mode: "MAYHEM",
            map: Some(12),
            classic_rift: false,
            manual_camps: false,
            ..RIFT
        };
        let badges = app.game_demand(mayhem);
        assert!(badges.renderer && badges.hud && !badges.tracker_hud);
        set(
            PROFILES_KEY,
            r#"{"version":1,"automatic":true,"byContext":{"MAYHEM":{"hidden":["augments"]}}}"#,
        );
        assert_eq!(app.game_demand(mayhem), Demand::default());
        set(keys::TIMERS_V1, "1");
        assert!(app.game_demand(RIFT).events);
        set(
            PROFILES_KEY,
            r#"{"version":1,"automatic":true,"byContext":{"RIFT:MID":{"hidden":["timers"]}}}"#,
        );
        assert_eq!(app.game_demand(RIFT), Demand::default());
        assert!(
            app.game_demand(Game {
                role: Some("TOP"),
                ..RIFT
            })
            .events
        );
        set(keys::BUILD_HOTKEYS_V1, r#"{"next":"H"}"#);
        assert!(app.wants_renderer(false));
        b.state.set_overlay_control(false);
        assert!(!app.wants_renderer(true));
        assert_eq!(app.game_demand(RIFT), Demand::default());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_hidden_or_ineligible_module_cannot_keep_a_private_hold_key_alive() {
        use crate::hold_keys::mask;
        let (app, _) = crate::host::fake::handle(Default::default());
        let b = app.backend();
        b.storage.initialize_in_memory().unwrap();
        b.native_windows.activate_with(None, None);
        let set = |k: &str, v: &str| b.storage.set_owned(b.events, k, v).unwrap();
        set(
            keys::OVERLAY_HOLD_V1,
            r#"{"wards":{"mode":"hold","key":"V"}}"#,
        );
        assert_eq!(app.game_demand(RIFT).key_mask & mask("V"), 0);
        set(keys::WARDS_V1, "1");
        assert_ne!(app.game_demand(RIFT).key_mask & mask("V"), 0);
        assert_eq!(
            app.game_demand(Game {
                mode: "ARAM",
                ..RIFT
            })
            .key_mask
                & mask("V"),
            0
        );
        set(
            PROFILES_KEY,
            r#"{"version":1,"automatic":true,"byContext":{"RIFT:MID":{"hidden":["wards"]}}}"#,
        );
        assert_eq!(app.game_demand(RIFT).key_mask & mask("V"), 0);
        set(keys::BUILD_HOTKEYS_V1, r#"{"next":"V"}"#);
        assert_ne!(app.game_demand(RIFT).key_mask & mask("V"), 0);
    }

    #[tokio::test]
    async fn loading_preview_and_move_do_not_require_a_live_game() {
        let (app, _) = crate::host::fake::handle(Default::default());
        let b = app.backend();
        let windows = b.native_windows;
        windows.loadscreen.show();
        assert!(app.wants_renderer(false));
        b.state.loading.lock_recover().active = true;
        windows.loadscreen.hide();
        let mut stop = std::pin::pin!(app.wait_renderer_change(true));
        assert!(stop.as_mut().now_or_never().is_none());
        assert!(!app.wants_renderer(false));
        b.state.loading.lock_recover().active = false;
        b.state.loading_changed.notify_waiters();
        assert!(stop.now_or_never().is_some());
        windows.overlay.show();
        assert!(!app.wants_renderer(false));
        b.state.set_overlay_preview(true);
        assert!(app.wants_renderer(false));
        b.state.set_overlay_preview(false);
        assert!(!app.wants_renderer(true));
        b.state.set_overlay_move(true);
        assert!(app.wants_renderer(false));
        b.state.set_overlay_control(false);
        assert!(!app.wants_renderer(true));
    }
}
