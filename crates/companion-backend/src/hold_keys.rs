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
/// Idle poll interval, used when no match runs or no key is monitored. Kept
/// slow so the loop does not load the CPU.
const POLL_IDLE_MS: u64 = 250;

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

/// Returns the poll interval in ms. Fast only while a match runs and at least
/// one key is monitored.
fn poll_interval_ms(in_game: bool, has_keys: bool) -> u64 {
    if in_game && has_keys {
        POLL_FAST_MS
    } else {
        POLL_IDLE_MS
    }
}

/// Whether the key with virtual-key code `vk` is down right now. GetAsyncKeyState
/// reports that in the high bit (0x8000). This is a plain input-state read: no
/// hook, no injection.
fn key_is_down(vk: u16) -> bool {
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// Command that replaces the monitored keys. Unknown names are dropped and
/// duplicate virtual keys are merged. The list serves both the overlay hold and
/// the companion item-target hotkeys. An empty list stops polling. Reconfiguring
/// resets the previous state to all keys up, so a key that is already held
/// produces a clean down edge.
pub(crate) fn set_monitored_keys(state: &AppState, keys: Vec<String>) {
    let mut mapped: Vec<(String, u16)> = Vec::new();
    for name in keys {
        if let Some(vk) = key_name_to_vk(&name) {
            if !mapped.iter().any(|(_, v)| *v == vk) {
                mapped.push((name, vk));
            }
        }
    }
    let mut h = state.hold.lock_recover();
    h.down = vec![false; mapped.len()];
    h.keys = mapped;
}

fn has_keys(state: &AppState) -> bool {
    !state.hold.lock_recover().keys.is_empty()
}

/// The pressed state of every monitored key for one pass. Outside a match no
/// key is read at all: every key counts as up. A key still held when the game
/// ended so gets its release edge once, and the next match starts from all
/// keys up, so a key already held then produces a clean down edge.
fn sample_keys(in_game: bool, keys: &[(String, u16)], is_down: impl Fn(u16) -> bool) -> Vec<bool> {
    if in_game {
        keys.iter().map(|(_, vk)| is_down(*vk)).collect()
    } else {
        vec![false; keys.len()]
    }
}

/// One poll pass: read every monitored key (only while a match runs), derive
/// edges against the previous state, and store the new state. The lock is
/// held only for this pass. GetAsyncKeyState is cheap.
fn poll_once(state: &AppState, in_game: bool) -> Vec<(String, bool)> {
    let mut h = state.hold.lock_recover();
    if h.keys.is_empty() {
        return Vec::new();
    }
    let now = sample_keys(in_game, &h.keys, key_is_down);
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

/// Starts the poll loop once at app start, on its own OS thread so the 30 ms
/// sleeps do not block the async runtime. Emits `global-key` with
/// `{ "key": <name>, "down": <bool> }` to all windows, on edges only. The thread
/// runs for the life of the process, but reads the keys only while a match
/// runs (the live poll's `in_game`); outside one it only sleeps.
pub(crate) fn spawn_poll(app: Handle) {
    std::thread::spawn(move || loop {
        // Fetch the state on every pass. The Handle lives for the whole
        // process, but the state handle is not held across the sleep, so no
        // lock is held either.
        let state = app.backend().state;
        let in_game = crate::game_watcher::in_game(state);
        for (key, down) in poll_once(state, in_game) {
            crate::scoreboard_probe::on_key(&app, &key, down);
            let _ = app.backend().events.publish_sync(
                EventName::GlobalKey,
                serde_json::json!({ "key": key, "down": down }),
            );
        }
        let ms = poll_interval_ms(in_game, has_keys(state));
        std::thread::sleep(Duration::from_millis(ms));
    });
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
        assert_eq!(sample_keys(true, &keys, |vk| vk == 0x09), vec![true, false]);
        // Outside a match the key state is not read, and every key counts as up.
        let out = sample_keys(false, &keys, |_| panic!("no key read outside a match"));
        assert_eq!(out, vec![false, false]);
    }

    #[test]
    fn leaving_the_game_releases_a_held_key_once() {
        let names = vec!["Tab".to_string()];
        let keys = vec![("Tab".to_string(), 0x09)];
        let held = sample_keys(true, &keys, |_| true);
        let after = sample_keys(false, &keys, |_| true);
        assert_eq!(
            key_edges(&names, &held, &after),
            vec![("Tab".to_string(), false)]
        );
        assert!(key_edges(&names, &after, &sample_keys(false, &keys, |_| true)).is_empty());
    }

    #[test]
    fn poll_interval_fast_only_in_game_with_keys() {
        assert_eq!(poll_interval_ms(true, true), POLL_FAST_MS);
        assert_eq!(poll_interval_ms(true, false), POLL_IDLE_MS);
        assert_eq!(poll_interval_ms(false, true), POLL_IDLE_MS);
        assert_eq!(poll_interval_ms(false, false), POLL_IDLE_MS);
    }
}
