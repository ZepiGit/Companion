//! Polls the global key state for the overlay hold and the optional companion
//! item-target hotkeys. The game owns keyboard focus, not the WebViews, so this
//! reads the global key state read-only (GetAsyncKeyState) and reports only
//! edges (down/up) for each monitored key to the frontend.
//!
//! Safety rule, same stance as win_overlay.rs: input-state query only.
//! GetAsyncKeyState reads the global keyboard state. This module installs no
//! keyboard hook (SetWindowsHookEx), injects no input, and never touches the
//! League process (no OpenProcess, no process memory reads). Streaming and
//! overlay tools make the same call to display pressed keys. Read-only,
//! Vanguard-safe.

use crate::host::Handle;
use crate::lock_ext::LockExt;
use crate::state::AppState;
use companion_ipc::EventName;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Poll interval while a match runs with keys monitored. Fast enough that
/// holding a key feels smooth.
const POLL_FAST_MS: u64 = 30;

/// Maps a supported key name to its Windows virtual-key code. Pure, so it can be
/// tested without Win32. Unknown names return None and the caller ignores them.
/// The frontend contract is defined here: Tab, Shift, Ctrl, Alt, Space,
/// CapsLock, single letters A–Z (0x41..), and function keys F1–F12 (VK_F1 0x70..).
pub(crate) fn key_name_to_vk(name: &str) -> Option<u16> {
    match name {
        "Tab" => return Some(0x09),      // VK_TAB
        "Shift" => return Some(0x10),    // VK_SHIFT
        "Ctrl" => return Some(0x11),     // VK_CONTROL
        "Alt" => return Some(0x12),      // VK_MENU
        "Space" => return Some(0x20),    // VK_SPACE
        "CapsLock" => return Some(0x14), // VK_CAPITAL
        _ => {}
    }
    // Single letters A–Z: the VK code is the uppercase ASCII value (0x41..0x5A).
    // Case-insensitive, so the UI does not have to send uppercase.
    if name.len() == 1 {
        let b = name.as_bytes()[0];
        if b.is_ascii_alphabetic() {
            return Some(b.to_ascii_uppercase() as u16);
        }
    }
    // Function keys F1–F12 map to VK_F1 (0x70) through VK_F12 (0x7B). F0 and F13
    // and up fall through to None. A bare "F" is the letter and is handled above.
    if let Some(rest) = name.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u16>() {
            if (1..=12).contains(&n) {
                return Some(0x70 + (n - 1));
            }
        }
    }
    None
}

// All supported virtual keys fit in bits 0..=123 (F12).
pub(crate) fn mask(name: &str) -> u128 {
    key_name_to_vk(name).map_or(0, |vk| 1u128 << vk)
}

/// Derives edge events from the previous (`prev`) and current (`now`) pressed
/// state of each key. `names`, `prev` and `now` are index-aligned. An edge is
/// emitted only when a key's state changes. Returns `(name, down)` pairs in key
/// order. Missing indices count as not pressed, so a length mismatch after a
/// reconfiguration does not panic.
fn key_edges(names: &[String], prev: &[bool], now: &[bool]) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let p = prev.get(i).copied().unwrap_or(false);
        let n = now.get(i).copied().unwrap_or(false);
        if p != n {
            out.push((name.clone(), n));
        }
    }
    out
}

/// Whether the key with virtual-key code `vk` is down right now. GetAsyncKeyState
/// reports that in the high bit (0x8000). This is a plain input-state read: no
/// hook, no injection.
fn key_is_down(vk: u16) -> bool {
    // SAFETY: takes a key code by value and no pointers; it only reads the
    // global key state.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// Command that replaces the monitored keys. Unknown names are dropped and
/// duplicate virtual keys are merged. The list serves both the overlay hold and
/// the companion item-target hotkeys. An empty list stops polling. Reconfiguring
/// resets the previous state to all keys up, so a key that is already held
/// produces a clean down edge.
pub(crate) fn set_monitored_keys(app: &Handle, keys: Vec<String>) {
    let state = app.backend().state;
    let mut mapped: Vec<(String, u16)> = Vec::new();
    for name in keys {
        if let Some(vk) = key_name_to_vk(&name) {
            if !mapped.iter().any(|(_, v)| *v == vk) {
                mapped.push((name, vk));
            }
        }
    }
    let released = {
        let mut h = state.hold.lock_recover();
        let released = h
            .keys
            .iter()
            .zip(&h.down)
            .filter(|(_, down)| **down)
            .map(|((name, _), _)| (name.clone(), false))
            .collect();
        h.down = vec![false; mapped.len()];
        h.keys = mapped;
        released
    };
    emit(app, released);
    state.keys_changed.notify_one();
}

/// The pressed state of every monitored key for one pass. Outside a match no
/// key is read at all: every key counts as up. A key still held when the game
/// ended so gets its release edge once, and the next match starts from all
/// keys up, so a key already held then produces a clean down edge.
fn sample_keys(active: u128, keys: &[(String, u16)], is_down: impl Fn(u16) -> bool) -> Vec<bool> {
    keys.iter()
        .map(|(_, vk)| active & (1u128 << vk) != 0 && is_down(*vk))
        .collect()
}

/// One poll pass: read every monitored key (only while a match runs), derive
/// edges against the previous state, and store the new state. The lock is
/// held only for this pass. GetAsyncKeyState is cheap.
fn poll_once(state: &AppState, active: u128) -> Vec<(String, bool)> {
    let mut h = state.hold.lock_recover();
    if h.keys.is_empty() {
        return Vec::new();
    }
    let now = sample_keys(active, &h.keys, key_is_down);
    // Unchanged state is the common case at a 30 ms tick. Return before copying
    // any names.
    if h.down == now {
        return Vec::new();
    }
    let names: Vec<String> = h.keys.iter().map(|(n, _)| n.clone()).collect();
    let edges = key_edges(&names, &h.down, &now);
    h.down = now;
    edges
}

fn emit(app: &Handle, edges: Vec<(String, bool)>) {
    for (key, down) in edges {
        crate::scoreboard_probe::on_key(app, &key, down);
        let _ = app.backend().events.publish_sync(
            EventName::GlobalKey,
            serde_json::json!({ "key": key, "down": down }),
        );
    }
}

fn sampling(app: &Handle) -> u128 {
    let backend = app.backend();
    if !crate::game_watcher::in_game(backend.state)
        || !backend.native_windows.overlay.state().visible
    {
        return 0;
    }
    let game = *backend.native_windows.live.borrow();
    let Some(game) = game else {
        return 0;
    };
    let mask = app.game_demand(game).key_mask;
    backend
        .state
        .hold
        .lock_recover()
        .keys
        .iter()
        .fold(0, |active, (_, vk)| active | (mask & (1u128 << vk)))
}

/// Only a connected renderer consumes key edges. Without a visible game
/// or bindings, wait for a change instead of arming a timer.
pub async fn monitor(app: &Handle) {
    use futures_util::future::select;
    let backend = app.backend();
    let state = backend.state;
    let mut window = backend.native_windows.overlay.subscribe();
    let mut game = backend.native_windows.live.subscribe();
    struct Reset<'a>(&'a Handle);
    impl Drop for Reset<'_> {
        fn drop(&mut self) {
            emit(self.0, poll_once(self.0.backend().state, 0));
        }
    }
    let _reset = Reset(app);
    loop {
        let mut control = std::pin::pin!(state.overlay_changed.notified());
        control.as_mut().enable();
        let mut prefs = std::pin::pin!(backend.storage.overlay_prefs.changed.notified());
        prefs.as_mut().enable();
        let changed = std::pin::pin!(async {
            let keys = std::pin::pin!(state.keys_changed.notified());
            let visible = std::pin::pin!(window.changed());
            let session = std::pin::pin!(game.changed());
            let _ = select(
                select(keys, session),
                select(prefs, select(control, visible)),
            )
            .await;
        });
        let active = sampling(app);
        emit(app, poll_once(state, active));
        if active != 0 {
            let tick = std::pin::pin!(tokio::time::sleep(Duration::from_millis(POLL_FAST_MS)));
            let _ = select(changed, tick).await;
        } else {
            changed.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_name_maps_named_keys() {
        assert_eq!(key_name_to_vk("Tab"), Some(0x09));
        assert_eq!(key_name_to_vk("Shift"), Some(0x10));
        assert_eq!(key_name_to_vk("Ctrl"), Some(0x11));
        assert_eq!(key_name_to_vk("Alt"), Some(0x12));
        assert_eq!(key_name_to_vk("Space"), Some(0x20));
        assert_eq!(key_name_to_vk("CapsLock"), Some(0x14));
    }

    #[test]
    fn key_name_maps_letters_case_insensitive() {
        assert_eq!(key_name_to_vk("A"), Some(0x41));
        assert_eq!(key_name_to_vk("Z"), Some(0x5A));
        // Lowercase maps to the same uppercase VK.
        assert_eq!(key_name_to_vk("a"), Some(0x41));
        assert_eq!(key_name_to_vk("z"), Some(0x5A));
    }

    #[test]
    fn key_name_maps_function_keys() {
        assert_eq!(key_name_to_vk("F1"), Some(0x70));
        assert_eq!(key_name_to_vk("F12"), Some(0x7B));
        // A bare "F" is the letter F, not a function key.
        assert_eq!(key_name_to_vk("F"), Some(0x46));
    }

    #[test]
    fn key_name_rejects_unknown() {
        assert_eq!(key_name_to_vk(""), None);
        assert_eq!(key_name_to_vk("F0"), None);
        assert_eq!(key_name_to_vk("F13"), None);
        assert_eq!(key_name_to_vk("Tabx"), None);
        assert_eq!(key_name_to_vk("AB"), None);
        assert_eq!(key_name_to_vk("1"), None);
        assert_eq!(key_name_to_vk("Enter"), None);
    }

    #[test]
    fn key_edges_only_on_transitions() {
        let names = vec!["Tab".to_string(), "Shift".to_string()];
        assert!(key_edges(&names, &[false, false], &[false, false]).is_empty());
        assert!(key_edges(&names, &[true, true], &[true, true]).is_empty());
    }

    #[test]
    fn key_edges_reports_down_and_up() {
        let names = vec!["Tab".to_string(), "Shift".to_string()];
        assert_eq!(
            key_edges(&names, &[false, false], &[true, false]),
            vec![("Tab".to_string(), true)]
        );
        assert_eq!(
            key_edges(&names, &[true, false], &[false, false]),
            vec![("Tab".to_string(), false)]
        );
        // Both keys change in the same pass, so both edges are reported.
        assert_eq!(
            key_edges(&names, &[false, false], &[true, true]),
            vec![("Tab".to_string(), true), ("Shift".to_string(), true)]
        );
    }

    #[test]
    fn key_edges_tolerates_length_mismatch() {
        // After a reconfiguration, prev can be shorter than names or now. Missing
        // indices count as not pressed, so now=true yields a clean down edge.
        let names = vec!["Tab".to_string()];
        assert_eq!(
            key_edges(&names, &[], &[true]),
            vec![("Tab".to_string(), true)]
        );
    }

    #[test]
    fn keys_are_read_only_in_game() {
        let keys = vec![("Tab".to_string(), 0x09), ("A".to_string(), 0x41)];
        assert_eq!(
            sample_keys(u128::MAX, &keys, |vk| vk == 0x09),
            vec![true, false]
        );
        assert_eq!(
            sample_keys(mask("A"), &keys, |vk| {
                assert_eq!(vk, 0x41);
                true
            }),
            vec![false, true]
        );
        // Outside a match the key state is not read, and every key counts as up.
        let out = sample_keys(0, &keys, |_| panic!("no key read outside a match"));
        assert_eq!(out, vec![false, false]);
    }

    #[test]
    fn leaving_the_game_releases_a_held_key_once() {
        let names = vec!["Tab".to_string()];
        let keys = vec![("Tab".to_string(), 0x09)];
        let held = sample_keys(u128::MAX, &keys, |_| true);
        let after = sample_keys(0, &keys, |_| true);
        assert_eq!(
            key_edges(&names, &held, &after),
            vec![("Tab".to_string(), false)]
        );
        assert!(key_edges(&names, &after, &sample_keys(0, &keys, |_| true)).is_empty());
    }

    #[tokio::test]
    async fn sampling_requires_visible_game_master_and_keys() {
        use crate::overlay_windows::OverlayWindows;
        let (app, _) = crate::host::fake::handle(Default::default());
        let state = app.backend().state;
        let overlay = &app.backend().native_windows.overlay;
        set_monitored_keys(&app, vec!["Tab".into()]);
        app.backend().storage.initialize_in_memory().unwrap();
        app.backend().native_windows.activate_with(None, None);
        app.backend()
            .native_windows
            .live
            .send_replace(Some(crate::overlay_demand::Game {
                mode: "RIFT",
                role: None,
                map: Some(11),
                timed: true,
                observed_map: true,
                classic_rift: true,
                manual_camps: true,
                smite: false,
            }));
        overlay.show();
        assert_eq!(sampling(&app), 0);
        state
            .in_game
            .store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(sampling(&app), mask("Tab"));
        overlay.hide();
        assert_eq!(sampling(&app), 0);
        overlay.show();
        state.set_overlay_control(false);
        assert_eq!(sampling(&app), 0);
        state.set_overlay_control(true);
        assert_eq!(sampling(&app), mask("Tab"));
        let mut events = app.backend().events.subscribe_lossless();
        state.hold.lock_recover().down[0] = true;
        set_monitored_keys(&app, vec![]);
        assert_eq!(sampling(&app), 0);
        let event = events.try_recv().unwrap();
        assert_eq!(event.name, EventName::GlobalKey);
        let payload: serde_json::Value = serde_json::from_str(event.payload.get()).unwrap();
        assert_eq!(payload, serde_json::json!({"key":"Tab","down":false}));
    }
}
