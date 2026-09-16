//! Globale Tastenstatusabfrage für Overlay-Hold und optionale Companion-
//! Itemziel-Hotkeys. Das Spiel besitzt den Fokus, nicht die WebViews; deshalb
//! fragen wir den globalen Tastenzustand read-only ab (GetAsyncKeyState) und
//! melden ausschließlich FLANKEN (down/up) je überwachter Taste ans Frontend.
//!
//! Sicherheits-Leitplanke (identisch zur Haltung in win_overlay.rs): nur
//! Eingabestatus-ABFRAGE. GetAsyncKeyState liest den globalen Tastaturzustand —
//! KEIN Tastatur-Hook (SetWindowsHookEx), KEINE Injection (SendInput/
//! keybd_event), KEIN Kontakt zum LoL-Prozess (kein OpenProcess/ReadProcess-
//! Memory). Exakt das, was Streaming-/Overlay-Tools zum Anzeigen gedrückter
//! Tasten ebenfalls tun. Read-only, Vanguard-safe.

use crate::lock_ext::LockExt;
use crate::state::AppState;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Poll-Intervall bei laufender Partie mit aktiven Tasten (schnell genug, dass
/// sich das Halten flüssig anfühlt).
const POLL_FAST_MS: u64 = 30;
/// Poll-Intervall im Leerlauf (kein Spiel oder keine Taste überwacht) — bewusst
/// träge, damit die Schleife die CPU nicht belastet, wenn ohnehin nichts passiert.
const POLL_IDLE_MS: u64 = 250;

// ─── Reine, testbare Logik (kein Win32-Aufruf) ──────────────────────────────

/// Einen unterstützten Tastennamen auf seinen Windows-Virtual-Key-Code abbilden.
/// Rein und testbar. Unbekannte Namen ⇒ None (der Aufrufer ignoriert sie). Der
/// Vertrag mit dem Frontend liegt hier: Tab/Shift/Ctrl/Alt/Space/CapsLock,
/// Einzelbuchstaben A–Z (0x41..) und Funktionstasten F1–F12 (VK_F1 0x70 ..).
pub fn key_name_to_vk(name: &str) -> Option<u16> {
    match name {
        "Tab" => return Some(0x09),      // VK_TAB
        "Shift" => return Some(0x10),    // VK_SHIFT
        "Ctrl" => return Some(0x11),     // VK_CONTROL
        "Alt" => return Some(0x12),      // VK_MENU
        "Space" => return Some(0x20),    // VK_SPACE
        "CapsLock" => return Some(0x14), // VK_CAPITAL
        _ => {}
    }
    // Einzelbuchstabe A–Z: der VK-Code ist der ASCII-Großbuchstabe (0x41..0x5A).
    // Klein-/Großschreibung tolerant, damit die UI nicht zwingend "A" senden muss.
    if name.len() == 1 {
        let b = name.as_bytes()[0];
        if b.is_ascii_alphabetic() {
            return Some(b.to_ascii_uppercase() as u16);
        }
    }
    // Funktionstasten F1–F12 → VK_F1 (0x70) .. VK_F12 (0x7B). "F" allein bzw.
    // F0/F13+ fallen durch (None). "F" als Einzelbuchstabe fängt schon oben.
    if let Some(rest) = name.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u16>() {
            if (1..=12).contains(&n) {
                return Some(0x70 + (n - 1));
            }
        }
    }
    None
}

/// Aus vorherigem (`prev`) und aktuellem (`now`) Gedrückt-Zustand je Taste die
/// Flanken-Events ableiten. `names`, `prev` und `now` sind namensparallel (gleiche
/// Reihenfolge, gleiche Länge wie die konfigurierte Tastenliste). Ein Event
/// entsteht NUR, wenn sich der Zustand einer Taste ändert — Rückgabe (name, down)
/// je Flanke, in Tastenreihenfolge. Rein und testbar (kein Win32-Read). Fehlende
/// Indizes gelten als „nicht gedrückt" (defensive Längentoleranz).
pub fn key_edges(names: &[String], prev: &[bool], now: &[bool]) -> Vec<(String, bool)> {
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

/// Poll-Intervall (ms): schnell (~30 ms) NUR, solange eine Partie läuft UND
/// mindestens eine Taste überwacht wird; sonst billiges Idle (~250 ms). Rein
/// und testbar.
pub fn poll_interval_ms(in_game: bool, has_keys: bool) -> u64 {
    if in_game && has_keys {
        POLL_FAST_MS
    } else {
        POLL_IDLE_MS
    }
}

// ─── Win32-Anbindung + Zustand (Eingabestatus-Read, kein Prozesskontakt) ─────

/// Überwachte Tasten (Name + VK) samt zuletzt gesehenem Gedrückt-Zustand
/// (`down`, namensparallel zu `keys`). Leere `keys` ⇒ Polling ausgesetzt. Vom
/// Command geschrieben, von der Poll-Schleife gelesen/aktualisiert.
/// Ist die Taste mit VK-Code `vk` gerade gedrückt? GetAsyncKeyState liefert im
/// höchstwertigen Bit (0x8000) den aktuellen Gedrückt-Zustand. Reiner
/// Eingabestatus-Read — kein Hook, keine Injection.
fn key_is_down(vk: u16) -> bool {
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// Tauri-Command: die überwachten Tasten (setzen/ersetzen). Distinkte Namen aus
/// der UI; unbekannte werden verworfen, Duplikate (gleicher VK) zusammengefasst.
/// Die Liste versorgt sowohl Overlay-Hold als auch Companion-Itemziel-Hotkeys.
/// Leerer Vektor ⇒ Polling stoppt. Beim Rekonfigurieren wird der Vorzustand auf
/// „alle losgelassen" zurückgesetzt (Baseline = alle Tasten up) — hält die
/// nächste Taste bereits gedrückt, feuert dadurch sauber eine frische down-Flanke.
#[tauri::command]
pub fn set_monitored_keys(state: State<'_, AppState>, keys: Vec<String>) {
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

/// Ist gerade mindestens eine Taste konfiguriert (Polling „aktiv")?
fn has_keys(state: &AppState) -> bool {
    !state.hold.lock_recover().keys.is_empty()
}

/// Einen Poll-Durchlauf machen: aktuellen Zustand aller überwachten Tasten lesen,
/// gegen den Vorzustand die Flanken bilden, Vorzustand fortschreiben. Der Lock
/// wird nur kurz (kein await) gehalten; GetAsyncKeyState ist ein billiger
/// Statusabruf.
fn poll_once(state: &AppState) -> Vec<(String, bool)> {
    let mut h = state.hold.lock_recover();
    if h.keys.is_empty() {
        return Vec::new();
    }
    let now: Vec<bool> = h.keys.iter().map(|(_, vk)| key_is_down(*vk)).collect();
    // Unveränderter Zustand (der Normalfall bei 30 ms Takt): keine Flanken,
    // also auch keine Namenskopien.
    if h.down == now {
        return Vec::new();
    }
    let names: Vec<String> = h.keys.iter().map(|(n, _)| n.clone()).collect();
    let edges = key_edges(&names, &h.down, &now);
    h.down = now;
    edges
}

/// Poll-Schleife EINMAL beim App-Start starten (eigener OS-Thread, damit die
/// 30-ms-Sleeps die Tauri-Async-Runtime nicht belasten). Emittiert das Event
/// `global-key` mit `{ "key": <name>, "down": <bool> }` an alle Fenster, nur bei
/// Flanken. Läuft die gesamte Prozesslaufzeit; Windows räumt den Thread beim
/// Prozessende ab.
pub fn spawn_poll(app: AppHandle) {
    std::thread::spawn(move || loop {
        // State je Durchlauf frisch greifen: der AppHandle ist über die
        // Prozesslaufzeit gültig, das State-Handle wird nicht über den Sleep
        // gehalten (und damit auch kein Lock).
        let state = app.state::<AppState>();
        for (key, down) in poll_once(&state) {
            let _ = app.emit(
                "global-key",
                serde_json::json!({ "key": key, "down": down }),
            );
        }
        let ms = poll_interval_ms(crate::game_watcher::in_game(&state), has_keys(&state));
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
        // Klein geschrieben ⇒ derselbe VK (Großbuchstabe).
        assert_eq!(key_name_to_vk("a"), Some(0x41));
        assert_eq!(key_name_to_vk("z"), Some(0x5A));
    }

    #[test]
    fn key_name_maps_function_keys() {
        assert_eq!(key_name_to_vk("F1"), Some(0x70));
        assert_eq!(key_name_to_vk("F12"), Some(0x7B));
        // "F" allein ist der Buchstabe F, keine Funktionstaste.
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
        // Keine Änderung → keine Events.
        assert!(key_edges(&names, &[false, false], &[false, false]).is_empty());
        assert!(key_edges(&names, &[true, true], &[true, true]).is_empty());
    }

    #[test]
    fn key_edges_reports_down_and_up() {
        let names = vec!["Tab".to_string(), "Shift".to_string()];
        // Tab geht runter, Shift bleibt oben.
        assert_eq!(
            key_edges(&names, &[false, false], &[true, false]),
            vec![("Tab".to_string(), true)]
        );
        // Tab geht wieder hoch.
        assert_eq!(
            key_edges(&names, &[true, false], &[false, false]),
            vec![("Tab".to_string(), false)]
        );
        // Beide wechseln gleichzeitig (Tab down, Shift down) — beide Flanken.
        assert_eq!(
            key_edges(&names, &[false, false], &[true, true]),
            vec![("Tab".to_string(), true), ("Shift".to_string(), true)]
        );
    }

    #[test]
    fn key_edges_tolerates_length_mismatch() {
        // Nach einer Rekonfiguration kann prev kürzer sein als names/now; fehlende
        // Indizes zählen als „nicht gedrückt", ergeben also bei now=true eine
        // saubere down-Flanke statt eines Panics.
        let names = vec!["Tab".to_string()];
        assert_eq!(
            key_edges(&names, &[], &[true]),
            vec![("Tab".to_string(), true)]
        );
    }

    #[test]
    fn poll_interval_fast_only_in_game_with_keys() {
        assert_eq!(poll_interval_ms(true, true), POLL_FAST_MS);
        assert_eq!(poll_interval_ms(true, false), POLL_IDLE_MS);
        assert_eq!(poll_interval_ms(false, true), POLL_IDLE_MS);
        assert_eq!(poll_interval_ms(false, false), POLL_IDLE_MS);
    }
}
