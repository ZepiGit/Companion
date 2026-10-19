//! Gemeinsamer Laufzeitzustand der App, gehalten als Tauri-State.
//!
//! Vorher lag dieser Zustand in modulweiten `static`-Variablen verteilt über
//! `game_watcher`, `win_overlay` und `hold_keys`. Das koppelte Module
//! aneinander, die fachlich nichts miteinander zu tun haben, und machte den
//! Zustand in Tests unerreichbar, weil Statics prozessweit geteilt sind.
//!
//! **Lock-Granularität ist Absicht:** jedes Feld trägt sein eigenes Primitiv.
//! Ein einzelner `Mutex<Inner>` um den ganzen Zustand wäre bequemer zu
//! schreiben, würde aber Sperren zusammenlegen, die heute unabhängig sind, und
//! damit eine Deadlock-Fläche schaffen, die es jetzt nicht gibt. Der
//! Bestandscode hält Locks bewusst kurz und nie über ein `await`
//! (siehe `fetch_profile`, `match_history::sync`) — diese Eigenschaft bleibt
//! nur erhalten, wenn die Sperren getrennt bleiben.
//!
//! Zwei Statics bleiben mit Absicht draußen:
//! - `win_overlay::APP_HANDLE` — `win_event_proc` ist der Callback von
//!   `SetWinEventHook` und hat eine feste Signatur ohne user-data-Parameter.
//!   Ein `static` ist der einzige Weg, dort überhaupt an den `AppHandle` (und
//!   damit an diesen State) zu kommen. Win32-Grenze, kein Designfehler.
//! - die drei `CLIENT: OnceLock<reqwest::Client>` in `game_watcher`, `mayhem`
//!   und `recommendations` — Verbindungspool-Singletons, kein
//!   Anwendungszustand; ein Umzug macht sie nur schwerer erreichbar.

use crate::lock_ext::LockExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Ein Snapshot bindet Freigabe und Revision zusammen; Leser können nie den
/// neuen Schalter mit einer alten Revision sehen.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OverlayControl {
    pub enabled: bool,
    pub revision: u64,
}

impl Default for OverlayControl {
    fn default() -> Self {
        Self {
            enabled: true,
            revision: 0,
        }
    }
}

/// LCU-Credentials: Port und Auth-Token aus dem lockfile des League-Clients.
/// Liegt hier statt in `game_watcher`, damit `state` von keinem anderen Modul
/// abhängt — die Abhängigkeitsrichtung bleibt so einheitlich `* -> state`.
#[derive(Clone, Debug)]
pub struct Lcu {
    pub port: u16,
    pub token: String,
}

/// Einmal-Auslöser: `try_emit` liefert genau beim ersten Aufruf seit Erzeugung
/// bzw. `reset()` ein `true`. Trägt den Vollbild-Hinweis, der pro Partie
/// höchstens einmal erscheinen soll.
#[derive(Default)]
pub struct OnceLatch(AtomicBool);

impl OnceLatch {
    /// true beim ersten Aufruf seit Erzeugung/reset(), danach false — bis reset().
    pub fn try_emit(&self) -> bool {
        self.0
            .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    }

    pub fn reset(&self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Zustand der global überwachten Companion-Tasten. `keys` hält (Tastenname,
/// VK-Code), `down` denselben Index-Raum mit dem zuletzt gelesenen Zustand.
#[derive(Default)]
pub struct HoldState {
    pub keys: Vec<(String, u16)>,
    pub down: Vec<bool>,
}

/// Letzter autoritativer Stand der one-shot LCU-Ereignisse. Das Hauptfenster
/// fordert diesen Snapshot an, sobald seine Listener registriert sind. Emitter
/// aktualisieren den Snapshot unter dem Mutex und senden `app.emit` erst nach
/// dem Drop, damit Replay und Live-Ereignisse denselben Lock nicht reentrant halten.
#[derive(Clone, Debug, Default)]
pub struct RuntimeSnapshot {
    pub lcu_status: Option<String>,
    pub gameflow: Option<Value>,
    pub locale: Option<Value>,
    pub summoner: Option<Value>,
    pub champ_select: Option<Value>,
}

/// Autoritativer Stand EINER Ladebildschirm-Sitzung. Alle Emits laufen über
/// den einzigen Commit-Pfad in `loadscreen_manager` (Lock kurz halten, klonen,
/// drop, dann emittieren). Empfänger vergleichen Generation/Revision und
/// ignorieren verspätete Payloads; keine Emission benötigt einen gehaltenen Lock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadingLifecycle {
    #[default]
    Idle,
    Armed,
    AwaitTarget,
    Loading,
    Reconnecting,
    Started,
    Ended,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadingPresentation {
    #[default]
    Hidden,
    Visible,
    LoadingSuppressed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadingReason {
    Disabled,
    LiveOnly,
    AlreadyStarted,
    UnsupportedLayout,
    AwaitTarget,
    NotForeground,
    IdentityPending,
    RosterPending,
    Reconnecting,
    SessionEnded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingStartCause {
    GameStartEvent,
    LateAttachEvent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingEndCause {
    PhaseEnded,
    NewGame,
    UserOptOut,
    ProcessExited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadingRequestTicket {
    pub generation: u64,
    pub connection_revision: u64,
    pub queue_generation: u64,
}

#[derive(Clone, Debug)]
pub struct LoadingDraftIdentity {
    pub queue_generation: u64,
    pub game_id: Option<i64>,
    pub own_puuid: Option<String>,
    pub local_cell_id: Option<i64>,
    pub draft: Value,
    pub gameflow: Option<Value>,
}

#[derive(Clone, Debug, Default)]
pub struct LoadingState {
    pub lifecycle: LoadingLifecycle,
    pub presentation: LoadingPresentation,
    pub reason: Option<LoadingReason>,
    pub queue_generation: u64,
    pub connection_revision: u64,
    pub own_puuid: Option<String>,
    pub roster_puuids: Vec<Option<String>>,
    pub late_attach: bool,
    pub start_cause: Option<LoadingStartCause>,
    pub end_cause: Option<LoadingEndCause>,
    pub target_pid: Option<u32>,
    pub target_hwnd: Option<isize>,
    pub target_foreground: bool,
    pub missing_process_checks: u8,
    pub pulse_epoch: u64,
    /// Sitzungszähler: jede neue Partie/Invalidierung zieht ihn hoch. Ein
    /// asynchrones Ergebnis mit altem Zähler stirbt an diesem Vergleich.
    pub generation: u64,
    /// Monoton INNERHALB der Generation: Aktivierung = 1, jede tatsächliche
    /// Daten-/Diagnoseänderung +1. Ein unveränderter Replay erhöht sie nie.
    pub revision: u64,
    /// Kompatibilität für beide Renderer: wahr genau in AwaitTarget/Loading/
    /// Reconnecting. Sichtbarkeit/Suppression entscheiden niemals die Datenlebensdauer.
    pub active: bool,
    /// LCU-gameId der zugehörigen Partie (0 = unbekannt, Endpunkt antwortete
    /// nicht mit einer Id).
    pub game_id: i64,
    /// Rebindbare Transport-Credentials, keine Partieidentität. Alte Antworten
    /// werden durch connection_revision verworfen, nicht durch neue Partien.
    pub lcu_port: u16,
    pub lcu_token: String,
    /// Bereits gestartete Partie darf nach einem kurzen API-Ausfall nicht neu laden.
    pub started_game_id: i64,
    /// Modus (CLASSIC/ARAM/CHERRY…), wenn aus der Gameflow-Session bekannt.
    pub mode: Option<String>,
    /// mapId, wenn die Gameflow-Session sie liefert.
    pub map_id: Option<i64>,
    /// Vollständiger Spieler-Stand (Roster + bereits angereicherte Stats).
    /// Reihenfolge: Team 1 in LCU-Reihenfolge, dann Team 2.
    pub players: Vec<Value>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueueModeState {
    pub generation: u64,
    /// Rohwert aus der Gameflow-API; kein Modus aus Browse-Einstellungen.
    pub mode: String,
    pub queue_id: Option<i64>,
    pub map_id: Option<i64>,
    pub game_id: Option<i64>,
    pub game_patch: Option<String>,
    /// Nur ein direkt geliefertes Variantenfeld; niemals aus queue_id abgeleitet.
    pub mode_variant: Option<String>,
    /// Tatsächlich zugewiesener eigener Champion, nie Hover/Pick-Intent.
    pub local_champion_id: Option<i64>,
    /// Eigener PUUID-Treffer in einer frischen laufenden Gameflow-Sitzung.
    pub own_roster_proven: bool,
    /// Beobachteter Übergang dieser Draft-Generation in die Partie.
    pub draft_transition: bool,
    /// Gameflow-Phase derselben Queue-Generation (nicht Browse-/UI-Zustand).
    pub phase: String,
}

/// Laufzeitzustand der App. Wird in `main` per `.manage()` registriert und ist
/// überall dort erreichbar, wo ein `AppHandle` oder `State<'_, AppState>`
/// vorliegt.
pub struct AppState {
    /// Einzige Laufzeitquelle des nativen Hauptschalters. Settings ist nur
    /// Persistenz; Einzelmodulschalter bleiben unabhängig erhalten.
    pub overlay_control: Mutex<OverlayControl>,
    /// Aktuelle LCU-Credentials, sobald die Verbindung steht — sonst `None`.
    /// Wird beim Connect gesetzt, beim Disconnect geleert. `None` heißt für
    /// alle Leser: Client nicht verbunden.
    pub current_lcu: Mutex<Option<Lcu>>,

    /// Replaybarer Stand der Runtime-Ereignisse einschließlich des zuletzt an
    /// „lcu" gemeldeten Status (zugleich dessen Dedupe-Quelle).
    pub runtime: Mutex<RuntimeSnapshot>,

    /// Läuft gerade eine Partie (Live-Client-API erreichbar)?
    pub in_game: AtomicBool,

    /// Spielstart-Marker der laufenden Partie — trennt „Ladebildschirm" von
    /// „Spiel läuft", damit die Keep-on-top-Schleife nicht zu früh ausblendet.
    pub game_started: AtomicBool,

    /// Autoritativer Queue-/Partiekontext aus der LCU, niemals Browse-Zustand.
    /// Champ-Select und Live teilen die belegten Felder; `generation` bindet
    /// asynchrone Antworten an genau die Sitzung, die sie angefordert hat.
    pub queue_mode: Mutex<QueueModeState>,
    pub queue_generation: AtomicU64,
    /// Ladebildschirm-Overlay aktiviert. Einzige Laufzeitquelle für diesen
    /// Schalter — `settings::OverlayPos.loadscreen` ist ausschließlich die
    /// Persistenzform und wird beim Start hierher geladen. Vorher standen beide
    /// nebeneinander und wurden in `main.rs` von Hand synchron gehalten: zwei
    /// Wahrheiten für einen Schalter, die auseinanderlaufen konnten.
    pub loadscreen_on: AtomicBool,

    /// Unabhängiger Schalter: Loading-Daten auch ohne natives Overlay erzeugen
    /// (Live-Tab-Ansicht). Persistenzform ist `settings::OverlayPos.loadscreen_live`;
    /// auch hier gilt: EINE Laufzeitquelle, die Datei wird nur beim Start/Ändern
    /// gelesen/geschrieben. Default false.
    pub loadscreen_live: AtomicBool,

    /// Ladebildschirm nur im Live-Tab: unterdrückt das native Overlay-Fenster,
    /// ohne `loadscreen_on` anzufassen (der Schalter bleibt sichtbar gesetzt und
    /// gilt sofort wieder, wenn diese Option ausgeht). Nur zusammen mit
    /// `loadscreen_live` sinnvoll — beim Ausschalten der Live-Ansicht wird auch
    /// dieses Flag gelöscht. Persistenzform: `settings::OverlayPos.loadscreen_live_only`.
    pub loadscreen_live_only: AtomicBool,

    /// Autoritative Loading-Sitzung (Generation/Revision/Spieler/Partie-Identität).
    /// Locks nur kurz zum Klonen/Mutieren — NIE über ein await.
    pub loading: Mutex<LoadingState>,
    /// RAW-Draft bleibt über UI-Clear und LCU-Reconnect derselben Queue erhalten.
    pub loading_draft: Mutex<Option<LoadingDraftIdentity>>,
    /// Nur die erste beobachtete Phase darf Cold-Late-Attach freigeben.
    pub loadscreen_bootstrap_seen: AtomicBool,
    pub loadscreen_late_attach_candidate: AtomicBool,
    /// None bedeutet noch nicht gelesen, nicht nachgewiesen unkalibriert.
    pub loading_calibration_enabled: Mutex<Option<bool>>,
    pub loading_storage_listener_installed: AtomicBool,

    /// Spiegel der letzten Gameflow-Phase ("" = unbekannt). Rein informativ für
    /// den Loadscreen-Watchdog (Phasenwechsel ohne separates Event erkennen).
    pub gameflow_phase: Mutex<String>,

    /// Globale, monoton steigende Sequenz der `champ-select`-Snapshots. Startet
    /// nie neu — auch ein LCU-Reconnect fährt die Sequenz weiter (keine Seq-
    /// Sprünge zurück, Frontend-Guards bleiben korrekt).
    pub champ_select_seq: AtomicU64,

    /// PUUID des eingeloggten Spielers (falls bekannt) — identifiziert den
    /// eigenen Spieler in Rostern (self-Flag) ohne Team-Annahmen.
    pub own_puuid: Mutex<Option<String>>,

    /// Vollbild-Hinweis dieser Partie schon gezeigt? Wird bei `ChampSelect`
    /// zurückgesetzt, damit er für die nächste Partie erneut feuern darf.
    pub fullscreen_hint: OnceLatch,

    /// Entwertet einen noch laufenden Fetch beim Phasen-/Partiewechsel.
    pub loadscreen_generation: AtomicU64,

    /// Overlay-Hold- und Itemziel-Tasten: angemeldete Tasten samt Zustand.
    pub hold: Mutex<HoldState>,

    /// Verschiebe-Modus des Overlays läuft gerade (Frontend hat
    /// `set_overlay_move_mode(true)` geschickt). Nur für die
    /// Foreground-Durchsetzung: während des Verschiebens darf kein
    /// Hintergrund-Übergang das Overlay verstecken oder das Topmost-Band
    /// verlassen — sonst wäre der Modus außerhalb des Spiels unbenutzbar
    /// (Alt-Tab auf ein anderes Fenster mitten im Positionieren würde die
    /// Arbeitsfläche wegnehmen). Kein Persistenzgegenstück: reiner UI-Zustand.
    pub overlay_move_mode: AtomicBool,

    /// Overlay-Preview ist aktiv (Frontend hat `preview_overlay(true)` geschickt,
    /// Overlay-Einstellungen im Hauptfenster). Gleiches Schutzziel wie der
    /// Verschiebe-Modus: das Preview-Fenster darf von der periodischen
    /// Foreground-Durchsetzung nicht weggeräumt werden, solange der Nutzer es
    /// betrachtet. `set_overlay_move_mode` kann darüber liegen — Preview und
    /// Verschieben sind zwei getrennte Frontend-Aktionen auf demselben Fenster.
    pub overlay_preview: AtomicBool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            overlay_control: Mutex::new(OverlayControl::default()),
            current_lcu: Mutex::new(None),
            runtime: Mutex::new(RuntimeSnapshot::default()),
            in_game: AtomicBool::new(false),
            game_started: AtomicBool::new(false),
            queue_mode: Mutex::new(QueueModeState::default()),
            queue_generation: AtomicU64::new(0),
            // true wie der abgelöste Static: der echte Wert kommt beim Start aus
            // settings.json, aber fehlt die Datei, ist der Ladebildschirm an.
            loadscreen_on: AtomicBool::new(true),
            loadscreen_live: AtomicBool::new(false),
            loadscreen_live_only: AtomicBool::new(false),
            loading: Mutex::new(LoadingState::default()),
            loading_draft: Mutex::new(None),
            loadscreen_bootstrap_seen: AtomicBool::new(false),
            loadscreen_late_attach_candidate: AtomicBool::new(false),
            loading_calibration_enabled: Mutex::new(None),
            loading_storage_listener_installed: AtomicBool::new(false),
            gameflow_phase: Mutex::new(String::new()),
            champ_select_seq: AtomicU64::new(0),
            own_puuid: Mutex::new(None),
            fullscreen_hint: OnceLatch::default(),
            loadscreen_generation: AtomicU64::new(0),
            hold: Mutex::new(HoldState::default()),
            overlay_move_mode: AtomicBool::new(false),
            overlay_preview: AtomicBool::new(false),
        }
    }
}

impl AppState {
    pub fn overlay_snapshot(&self) -> OverlayControl {
        *self.overlay_control.lock_recover()
    }

    pub fn overlays_enabled(&self) -> bool {
        self.overlay_snapshot().enabled
    }

    pub fn set_overlay_control(&self, enabled: bool) -> OverlayControl {
        let mut control = self.overlay_control.lock_recover();
        if control.enabled != enabled {
            control.enabled = enabled;
            control.revision += 1;
        }
        if !enabled {
            self.overlay_move_mode.store(false, Ordering::Release);
            self.overlay_preview.store(false, Ordering::Release);
        }
        *control
    }

    pub fn set_overlay_move(&self, enable: bool) -> bool {
        let control = self.overlay_control.lock_recover();
        let enabled = enable && control.enabled;
        self.overlay_move_mode.store(enabled, Ordering::Release);
        enabled
    }

    pub fn set_overlay_preview(&self, show: bool) -> bool {
        let control = self.overlay_control.lock_recover();
        let shown = show && control.enabled;
        self.overlay_preview.store(shown, Ordering::Release);
        shown
    }

    /// Erst im ausgeführten UI-Auftrag lesen: ein wartender Show-/Foreground-
    /// Auftrag darf einen inzwischen abgeschalteten Master nicht überholen.
    pub fn overlay_visible(&self, foreground: bool) -> bool {
        self.overlays_enabled()
            && (self.overlay_move_mode.load(Ordering::Acquire)
                || self.overlay_preview.load(Ordering::Acquire)
                || (self.in_game.load(Ordering::Acquire) && foreground))
    }

    pub fn overlay_interactive(&self) -> bool {
        self.overlays_enabled() && self.overlay_move_mode.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_off_invalidates_queued_show_move_and_preview_without_changing_modules() {
        let state = AppState::default();
        state.in_game.store(true, Ordering::Release);
        assert!(state.set_overlay_move(true));
        assert!(state.set_overlay_preview(true));
        assert!(state.overlay_visible(true));
        assert_eq!(
            state.set_overlay_control(false),
            OverlayControl {
                enabled: false,
                revision: 1
            }
        );
        assert!(!state.overlay_visible(true));
        assert!(!state.overlay_interactive());
        assert!(!state.set_overlay_move(true));
        assert!(!state.set_overlay_preview(true));
        assert!(state.loadscreen_on.load(Ordering::Acquire));
        assert_eq!(state.set_overlay_control(false).revision, 1);
        assert_eq!(state.set_overlay_control(true).revision, 2);
        assert!(!state.overlay_interactive());
        assert!(!state.overlay_visible(false));
        assert!(state.overlay_visible(true));
    }

    #[test]
    fn once_latch_fires_once_until_reset() {
        let latch = OnceLatch::default();
        assert!(latch.try_emit(), "erster Aufruf feuert");
        assert!(!latch.try_emit(), "zweiter nicht");
        latch.reset();
        assert!(latch.try_emit(), "nach reset wieder");
    }
}
