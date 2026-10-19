//! Augment-Tiers direkt über den drei Auswahlkarten (Arena und Mayhem).
//!
//! Blitz liest die Karten aus dem Spielprozess (DirectX-Hook). Companion bleibt
//! read-only: Fensteraufnahme des League-Fensters (`augment_capture`), lokale
//! OCR des Namensbands, exakter Katalogabgleich (`augment_vision`), Tier von der
//! Champion-Tierseite bzw. der allgemeinen Modusliste. Das durchklickbare
//! Overlay zeichnet die Badges an die gemessenen Kartenrahmen.
//!
//! Beobachtet wird nur in einer laufenden Arena-/Mayhem-Partie mit
//! eingeschalteten Augments und nur, solange das Spielfenster vorn ist. Jede
//! Beobachtung läuft durch `SelectionState` (Generation, Revision, Frische).
use crate::data_dragon::ChampMap;
use crate::lock_ext::{LockExt, RwLockExt};
use crate::state::AppState;
use lol_companion::augment_capture::{
    self as capture, Capture, GameWindow, Ocr, WinRt, WindowGeometry,
};
use lol_companion::augment_selection::{
    self as selection, ActionKind, Choice, Evidence, Geometry, Mode, Observation, Rating,
    RatingStatus, SelectionState, Session,
};
use lol_companion::augment_vision::{self as vision, CatalogName, Rect};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const EVENT: &str = "augment-selection";
/// 4 Hz hält die 1,2-s-Evidenzfrist der Zustandsmaschine sicher frisch.
const TICK: Duration = Duration::from_millis(250);
const IDLE: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(1);
const START_BACKOFF: Duration = Duration::from_secs(15);
/// Gleiche Begrenzung wie MayhemTiers; der Capture-Tick führt nie Netzwerk aus.
const TIER_REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const LCU_VERSION_TIMEOUT: Duration = Duration::from_millis(800);
/// Blitz Legacy blendet beim ersten Frame mit weniger als drei gültigen
/// Slotrechtecken aus (blitz-overlay.dll RVA 0x3A242–0x3A294, blitz_league.dll
/// RVA 0x3AA11–0x3AA2C). Ein einzelner Fehlframe kostet deshalb nur einen Tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HideReason {
    CardsNotVisible,
    GameNotForeground,
    CaptureUnavailable,
    ObservationStopped,
}

impl HideReason {
    fn label(self) -> &'static str {
        match self {
            Self::CardsNotVisible => "cards_not_visible",
            Self::GameNotForeground => "game_not_foreground",
            Self::CaptureUnavailable => "capture_unavailable",
            Self::ObservationStopped => "observation_stopped",
        }
    }
    /// Nur ein Kartenverlust darf die OCR-Identität behalten: sonst kostet
    /// das Wiederanzeigen nach einem Einzelframe 250–500 ms Neu-OCR.
    fn keeps_cards(self) -> bool {
        matches!(self, Self::CardsNotVisible)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionKey {
    game_mode: String,
    champion: String,
    session_key: String,
    queue_id: Option<i64>,
    game_id: Option<i64>,
    game_patch: Option<String>,
    mode_variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StartAttempt {
    id: u64,
    key: SessionKey,
}

#[derive(Default)]
struct TierRefresh {
    in_flight: bool,
    next: Option<Instant>,
    diagnostics: [Option<SourceDiagnostic>; 2],
}

#[derive(PartialEq, Eq)]
struct SourceDiagnostic {
    patch: Option<String>,
    schema: Option<u64>,
    reason: &'static str,
}

impl TierRefresh {
    fn claim(&mut self, now: Instant) -> bool {
        if self.in_flight || self.next.is_some_and(|next| now < next) {
            return false;
        }
        self.in_flight = true;
        true
    }

    fn complete(&mut self, now: Instant) {
        self.in_flight = false;
        self.next = Some(now + TIER_REFRESH_INTERVAL);
    }
}

#[derive(Clone)]
struct Active {
    key: SessionKey,
    generation: u64,
    mode: Mode,
    champion_id: i64,
    ocr_language: Option<String>,
    /// Kartennamen in Client-Sprache, nur dieser Modus.
    names: Arc<Vec<CatalogName>>,
    catalog_patch: String,
    tiers: Option<Arc<TierIndex>>,
    /// Ein Abbruch bleibt auch nach schnellem Aus/An gesetzt; die alte
    /// Aufnahme kann unter derselben SessionKey nicht wieder gültig werden.
    cancelled: Arc<AtomicBool>,
    tier_supported: bool,
    refresh: Arc<Mutex<TierRefresh>>,
}

#[derive(Default)]
struct TierIndex {
    // Eine explizit unbewertete oder doppelte Champion-ID sperrt den allgemeinen
    // Fallback. Nur eine tatsächlich fehlende Champion-Zeile darf ihn nutzen.
    champion: HashMap<i64, Option<Rating>>,
    general: HashMap<i64, Option<Rating>>,
}

impl TierIndex {
    fn from_envelopes(
        champion: &Value,
        general: &Value,
        champion_id: i64,
        mode: Mode,
        _variant: Option<&str>,
    ) -> Self {
        let index = |envelope: &Value, scope: &str| {
            let mut result = HashMap::new();
            let mode_name = if mode == Mode::Arena {
                "arena"
            } else {
                "mayhem"
            };
            let expected_population = if scope == "champion" {
                "champion-mode"
            } else {
                "mode"
            };
            if envelope["metadataSchema"] != 3
                || envelope["mode"].as_str() != Some(mode_name)
                || envelope["source"].as_str() != Some("blitz.gg")
                || envelope["sourceUrl"].as_str()
                    != Some(
                        selection::source_url(mode, (scope == "champion").then_some(champion_id))
                            .as_str(),
                    )
                || envelope["sourcePopulation"].as_str() != Some(expected_population)
                || envelope.get("sourceVariant") != Some(&Value::Null)
                || envelope.get("modeVariant") != Some(&Value::Null)
                || envelope["applicability"] != "base-only"
                || envelope["scope"]
                    != if scope == "champion" {
                        "champion-base-only"
                    } else {
                        "mode"
                    }
                || envelope["status"] != "available"
                || envelope["scale"] != serde_json::json!(["S", "A", "B", "C", "D"])
                || (scope == "champion" && envelope["championId"].as_i64() != Some(champion_id))
                || (scope == "mode" && !envelope["championId"].is_null())
                || envelope["sourcePatch"]
                    .as_str()
                    .and_then(selection::patch_series)
                    .is_none()
                || envelope["evaluatedAtUnixSeconds"].as_u64().is_none()
                || envelope["retrievedAtUnixSeconds"] != envelope["evaluatedAtUnixSeconds"]
                || !envelope["sourceGeneratedAtUnixSeconds"]
                    .as_u64()
                    .zip(envelope["retrievedAtUnixSeconds"].as_u64())
                    .is_some_and(|(generated, retrieved)| generated <= retrieved)
                || envelope["ttlSeconds"]
                    .as_u64()
                    .is_none_or(|ttl| !(1..=3600).contains(&ttl))
                || envelope["sourceMaxAgeSeconds"]
                    .as_u64()
                    .is_none_or(|age| !(1..=172800).contains(&age))
                || envelope["dataVersion"].as_str().is_none_or(str::is_empty)
            {
                return result;
            }
            let Some(rows) = envelope["augments"].as_array() else {
                return result;
            };
            for entry in rows {
                let Some(id) = entry["id"]
                    .as_i64()
                    .filter(|id| (1..=1_000_000).contains(id))
                else {
                    continue;
                };
                let rating = entry["tier"]
                    .as_str()
                    .filter(|tier| matches!(*tier, "S" | "A" | "B" | "C" | "D"))
                    .map(|tier| Rating {
                        metadata_schema: Some(3),
                        source_population: Some(expected_population.into()),
                        source_generated_at_unix_seconds: envelope["sourceGeneratedAtUnixSeconds"]
                            .as_u64(),
                        retrieved_at_unix_seconds: envelope["retrievedAtUnixSeconds"].as_u64(),
                        source_max_age_seconds: envelope["sourceMaxAgeSeconds"].as_u64(),
                        status: RatingStatus::Available,
                        label: Some(tier.into()),
                        // Numerische Quellen-ID ist optional und wird nie aus
                        // dem Buchstaben rekonstruiert (älteres Normalisat: null).
                        tier_id: entry["tierId"]
                            .as_u64()
                            .filter(|id| (1..=5).contains(id))
                            .map(|id| id as u8),
                        // Pickrate gibt es nur für die Arena-Championpopulation;
                        // Mayhem und Modusscope bleiben ohne PR.
                        pick_rate: if mode == Mode::Arena && scope == "champion" {
                            entry["pickRate"]
                                .as_f64()
                                .filter(|rate| rate.is_finite() && (0.0..=1.0).contains(rate))
                        } else {
                            None
                        },
                        scale: Some("S/A/B/C/D".into()),
                        provider: Some("blitz.gg".into()),
                        champion_id: (scope == "champion").then_some(champion_id),
                        mode: Some(mode),
                        mode_variant: None,
                        source_variant: None,
                        source_patch: envelope["sourcePatch"].as_str().map(str::to_owned),
                        scope: Some(scope.into()),
                        applicability: Some("base-only".into()),
                        region: None,
                        source_url: envelope["sourceUrl"].as_str().map(str::to_owned),
                        data_version: envelope["dataVersion"].as_str().map(str::to_owned),
                        evaluated_at_unix_seconds: envelope["evaluatedAtUnixSeconds"].as_u64(),
                        ttl_seconds: envelope["ttlSeconds"].as_u64(),
                    });
                result
                    .entry(id)
                    .and_modify(|old| *old = None)
                    .or_insert(rating);
            }
            result
        };
        Self {
            champion: index(champion, "champion"),
            general: index(general, "mode"),
        }
    }

    fn rating(&self, id: i64, unix_seconds: u64) -> Option<Rating> {
        let mut rating = self
            .champion
            .get(&id)
            .or_else(|| self.general.get(&id))?
            .clone()?;
        let fresh = rating
            .evaluated_at_unix_seconds
            .and_then(|at| unix_seconds.checked_sub(at))
            .zip(rating.ttl_seconds)
            .is_some_and(|(age, ttl)| age < ttl)
            && rating
                .source_generated_at_unix_seconds
                .and_then(|at| unix_seconds.checked_sub(at))
                .zip(rating.source_max_age_seconds)
                .is_some_and(|(age, max)| age < max);
        if !fresh {
            rating.status = RatingStatus::Stale;
        }
        Some(rating)
    }
}

#[derive(PartialEq, Eq)]
struct AdmissionDiagnostic {
    raw_mode: String,
    queue_id: Option<i64>,
    map_id: Option<i64>,
    reason: &'static str,
}

pub struct AugmentOverlay {
    admission: Mutex<Option<AdmissionDiagnostic>>,
    startup_error: Mutex<Option<String>>,
    epoch: Instant,
    enabled: AtomicBool,
    selection: Mutex<SelectionState>,
    active: Mutex<Option<Active>>,
    starting: Mutex<Option<StartAttempt>>,
    next_attempt: AtomicU64,
    failed: Mutex<Option<(SessionKey, Instant)>>,
}

impl Default for AugmentOverlay {
    fn default() -> Self {
        Self {
            admission: Mutex::new(None),
            startup_error: Mutex::new(None),
            epoch: Instant::now(),
            enabled: AtomicBool::new(false),
            selection: Mutex::new(SelectionState::default()),
            active: Mutex::new(None),
            starting: Mutex::new(None),
            next_attempt: AtomicU64::new(0),
            failed: Mutex::new(None),
        }
    }
}

impl AugmentOverlay {
    fn log_admission(
        &self,
        raw_mode: &str,
        queue_id: Option<i64>,
        map_id: Option<i64>,
        reason: &'static str,
    ) {
        let mut previous = self.admission.lock_recover();
        if previous.as_ref().is_some_and(|previous| {
            previous.raw_mode == raw_mode
                && previous.queue_id == queue_id
                && previous.map_id == map_id
                && previous.reason == reason
        }) {
            return;
        }
        *previous = Some(AdmissionDiagnostic {
            raw_mode: raw_mode.into(),
            queue_id,
            map_id,
            reason,
        });
        drop(previous);
        tracing::info!(
            raw_mode,
            ?queue_id,
            ?map_id,
            reason,
            "Augment-Sitzungsentscheidung"
        );
    }

    fn start_is_current(
        &self,
        starting: &Option<StartAttempt>,
        attempt: &StartAttempt,
        master_enabled: bool,
    ) -> bool {
        starting.as_ref() == Some(attempt) && master_enabled && self.enabled.load(Ordering::Acquire)
    }

    fn commit_tiers(
        &self,
        requested: &Active,
        tiers: TierIndex,
        master_enabled: bool,
    ) -> Option<Value> {
        let _starting = self.starting.lock_recover();
        if !master_enabled
            || !self.enabled.load(Ordering::Acquire)
            || requested.cancelled.load(Ordering::Acquire)
        {
            return None;
        }
        let mut active = self.active.lock_recover();
        let current = active
            .as_mut()
            .filter(|active| active.generation == requested.generation)?;
        current.tiers = Some(Arc::new(tiers));
        let now = self.now_ms();
        let mut state = self.selection.lock_recover();
        // Bewertet nur ein noch frisches Rating-Ticket; Beobachtungszeit,
        // Kartenidentität und Geometrie werden niemals erneuert.
        rate(&mut state, current, now)
            .then(|| serde_json::to_value(state.snapshot(now)).ok())
            .flatten()
    }

    fn start_attempt(&self, key: &SessionKey) -> Option<StartAttempt> {
        let mut starting = self.starting.lock_recover();
        if starting.as_ref().is_some_and(|attempt| attempt.key == *key) {
            return None;
        }
        let attempt = StartAttempt {
            id: self.next_attempt.fetch_add(1, Ordering::AcqRel) + 1,
            key: key.clone(),
        };
        *starting = Some(attempt.clone());
        Some(attempt)
    }

    fn finish_start(&self, attempt: &StartAttempt, failed: bool) -> bool {
        let mut starting = self.starting.lock_recover();
        if starting.as_ref() != Some(attempt) {
            return false;
        }
        *starting = None;
        if failed {
            *self.failed.lock_recover() = Some((attempt.key.clone(), Instant::now()));
        }
        true
    }

    pub(crate) fn stop(&self) -> Option<Value> {
        let mut starting = self.starting.lock_recover();
        *starting = None;
        let active = self.active.lock_recover().take()?;
        active.cancelled.store(true, Ordering::Release);
        tracing::info!(generation = active.generation, mode = ?active.mode, "Augment-Sitzung beendet");
        let now = self.now_ms();
        let mut state = self.selection.lock_recover();
        state.finish_session();
        serde_json::to_value(state.snapshot(now)).ok()
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn active(&self) -> Option<Active> {
        self.active.lock_recover().clone()
    }

    fn snapshot(&self) -> Value {
        serde_json::to_value(self.snapshot_typed()).unwrap_or(Value::Null)
    }

    pub(crate) fn snapshot_typed(&self) -> selection::Snapshot {
        let now = self.now_ms();
        self.selection.lock_recover().snapshot(now)
    }

    /// Beobachtung anwenden, bekannte Tiers nachtragen, neuen Snapshot liefern.
    fn observe(
        &self,
        master_enabled: bool,
        active: &Active,
        sequence: u64,
        foreground: bool,
        evidence: Evidence,
    ) -> Option<Value> {
        // Gemeinsamer kurzer Guard mit Start/Stop; kein verspäteter OCR-Tick
        // darf nach dem Stop eine neue sichtbare Evidenz festschreiben.
        let _starting = self.starting.lock_recover();
        if !master_enabled
            || !self.enabled.load(Ordering::Acquire)
            || active.cancelled.load(Ordering::Acquire)
        {
            return None;
        }
        // OCR kann noch den alten Tierindex im Tick-Klon tragen. Der Refresh
        // und diese Beobachtung teilen den Guard; bewertet wird ausschließlich
        // mit dem inzwischen gültigen Index derselben aktiven Generation.
        let current = self.active.lock_recover();
        let current = current.as_ref().filter(|current| {
            current.generation == active.generation && !current.cancelled.load(Ordering::Acquire)
        })?;
        let now = self.now_ms();
        let mut state = self.selection.lock_recover();
        let applied = state.apply(Observation {
            generation: active.generation,
            sequence,
            now_ms: now,
            game_foreground: foreground,
            game_minimized: false,
            evidence,
        });
        if !applied {
            return None;
        }
        rate(&mut state, current, now);
        serde_json::to_value(state.snapshot(now)).ok()
    }
}

/// Tier je erkannter Karte über den geprüften Ticket-Pfad der Zustandsmaschine.
fn rate(state: &mut SelectionState, active: &Active, now: u64) -> bool {
    let Some(tiers) = active.tiers.as_ref() else {
        return false;
    };
    let Some(ticket) = state.rating_ticket(now) else {
        return false;
    };
    if ticket.champion_id != active.champion_id || ticket.mode != active.mode {
        return false;
    }
    let mut changed = false;
    let unix_seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    for choice in state.snapshot(now).choices {
        let Some(id) = choice.key.parse::<i64>().ok() else {
            continue;
        };
        let Some(rating) = tiers.rating(id, unix_seconds) else {
            if tiers.champion.contains_key(&id) || tiers.general.contains_key(&id) {
                changed |= state.clear_rating(&ticket, choice.slot, now);
            }
            continue;
        };
        changed |= state.apply_rating(&ticket, choice.slot, rating, now);
    }
    changed
}

fn augment_mode(game_mode: &str, queue_id: Option<i64>) -> Option<Mode> {
    // Der Live-Client kann auch bei Mayhem ARAM melden. Die sitzungsgebundene
    // Queue muss vor dem Rohmodus entscheiden, wie beim Auswahlzustand.
    if let Some(queue_id) = queue_id {
        return Mode::from_queue(queue_id, game_mode);
    }
    match game_mode {
        "CHERRY" => Some(Mode::Arena),
        "KIWI" => Some(Mode::Mayhem),
        _ => None,
    }
}

/// Live-Client-Tick (1 Hz): startet die Sitzung einmal pro Partie und Champion.
pub(crate) fn on_live(
    app: &AppHandle,
    game_mode: &str,
    champion: &str,
    raw_champion: &str,
    context: &Value,
) {
    let overlay = app.state::<AugmentOverlay>();
    let queue_id = context["queueId"].as_i64();
    let map_id = context["mapId"].as_i64();
    let Some(mode) = augment_mode(game_mode, queue_id) else {
        overlay.log_admission(game_mode, queue_id, map_id, "unsupported_mode_or_queue");
        on_game_end(app);
        return;
    };
    if !app.state::<AppState>().overlays_enabled() {
        overlay.log_admission(game_mode, queue_id, map_id, "master_off");
        return;
    }
    if !overlay.enabled.load(Ordering::Acquire) {
        overlay.log_admission(game_mode, queue_id, map_id, "opt_in_off");
        return;
    }
    let Some(session_key) = context["sessionKey"].as_str().filter(|key| !key.is_empty()) else {
        overlay.log_admission(game_mode, queue_id, map_id, "session_identity_missing");
        on_game_end(app);
        return;
    };
    overlay.log_admission(game_mode, queue_id, map_id, "admitted");
    let key = SessionKey {
        game_mode: game_mode.into(),
        champion: champion.into(),
        session_key: session_key.into(),
        queue_id,
        game_id: context["gameId"].as_i64().filter(|id| *id > 0),
        game_patch: context["gamePatch"].as_str().map(str::to_owned),
        mode_variant: context["modeVariant"]
            .as_str()
            .filter(|variant| !variant.is_empty())
            .map(str::to_owned),
    };
    if let Some(active) = overlay.active().filter(|active| active.key == key) {
        schedule_tier_refresh(app, &active);
        return;
    }
    // Vor dem asynchronen Neustart alte Karten und Tickets sofort entwerten.
    if overlay.active().is_some() {
        on_game_end(app);
    }
    if overlay
        .failed
        .lock_recover()
        .as_ref()
        .is_some_and(|(failed, at)| *failed == key && at.elapsed() < START_BACKOFF)
    {
        return;
    }
    let Some(attempt) = overlay.start_attempt(&key) else {
        return;
    };
    let app = app.clone();
    let raw = raw_champion.to_string();
    tauri::async_runtime::spawn(async move {
        let result = begin(&app, &attempt, mode, &raw).await;
        let overlay = app.state::<AugmentOverlay>();
        let current = overlay.finish_start(&attempt, result.is_err());
        if current {
            let mut previous = overlay.startup_error.lock_recover();
            match result {
                Err(error) if previous.as_deref() != Some(error.as_str()) => {
                    tracing::warn!(reason = %error, "Augment-Badges nicht gestartet");
                    *previous = Some(error);
                }
                Ok(()) => *previous = None,
                Err(_) => {}
            }
        }
    });
}

/// Partie vorbei oder kein Augment-Modus mehr: Sitzung schließen, Badges weg.
pub(crate) fn on_game_end(app: &AppHandle) {
    let overlay = app.state::<AugmentOverlay>();
    if let Some(snapshot) = overlay.stop() {
        let _ = app.emit(EVENT, snapshot);
    }
}

fn champion(app: &AppHandle, name: &str, raw: &str) -> Option<(i64, String)> {
    // rawChampionName = "game_character_displayname_<Data-Dragon-ID>" und ist
    // sprachunabhängig; der Anzeigename ist nur der Rückweg.
    let internal = raw
        .rsplit('_')
        .next()
        .map(vision::tier_key)
        .unwrap_or_default();
    let wanted = vision::tier_key(name);
    let map = app.state::<ChampMap>();
    let map = map.read_recover();
    map.iter()
        .find(|(_, champ)| !internal.is_empty() && vision::tier_key(&champ.slug) == internal)
        .or_else(|| {
            map.iter().find(|(_, champ)| {
                vision::tier_key(&champ.name) == wanted || vision::tier_key(&champ.slug) == wanted
            })
        })
        .map(|(id, champ)| (*id, champ.name.clone()))
}

fn session_variant(live: Option<&str>, flow: &Value) -> Result<Option<String>, &'static str> {
    let observed = flow["gameData"]["modeVariant"]
        .as_str()
        .filter(|variant| !variant.is_empty());
    if matches!((live, observed), (Some(a), Some(b)) if a != b) {
        return Err("Gameflow-Variante inzwischen gewechselt");
    }
    // Eine Queue identifiziert den Modus, nicht die optionale Spieler-Auswahl.
    Ok(live.or(observed).map(str::to_string))
}

async fn begin(
    app: &AppHandle,
    attempt: &StartAttempt,
    mode: Mode,
    raw: &str,
) -> Result<(), String> {
    let key = &attempt.key;
    let lcu = app
        .state::<AppState>()
        .current_lcu
        .lock_recover()
        .clone()
        .ok_or("LCU nicht verbunden")?;
    let flow = crate::lcu_client::lcu_get(&lcu, "/lol-gameflow/v1/session")
        .await
        .ok_or("Gameflow-Sitzung nicht lesbar")?;
    let queue = &flow["gameData"]["queue"];
    let queue_id = queue["id"].as_i64().unwrap_or(0);
    if Mode::from_queue(queue_id, queue["gameMode"].as_str().unwrap_or("")) != Some(mode) {
        return Err(format!("Queue {queue_id} ist keine bekannte Augment-Queue"));
    }
    let (champion_id, champion_name) =
        champion(app, &key.champion, raw).ok_or("Champion nicht zugeordnet")?;
    let locale = app
        .state::<AppState>()
        .runtime
        .lock_recover()
        .locale
        .as_ref()
        .and_then(|payload| payload["locale"].as_str().map(str::to_string));
    let mode_name = if mode == Mode::Arena {
        "arena"
    } else {
        "mayhem"
    };
    let (patch, game_patch) = startup_patch(
        key.game_patch.as_deref(),
        crate::lcu_client::lcu_get(&lcu, "/lol-patch/v1/game-version"),
        load_sources(app, champion_id, mode_name),
    )
    .await?;
    let english = crate::augment_catalog::mode_entries(mode_name, &patch, None)
        .await
        .ok_or("Modus-/Patchkatalog nicht erreichbar")?;
    let localized = crate::augment_catalog::mode_entries(mode_name, &patch, locale.as_deref())
        .await
        .unwrap_or_else(|| english.clone());
    let names = vision::catalog_from_mode_metadata(
        localized.iter().map(|entry| (entry.id, entry.name.clone())),
    );

    let overlay = app.state::<AugmentOverlay>();
    let game_id = flow["gameData"]["gameId"]
        .as_i64()
        .filter(|id| *id > 0)
        .ok_or("Gameflow ohne gültige Spiel-ID")?;
    if key.queue_id.is_some_and(|queue| queue != queue_id) {
        return Err("Gameflow-Queue inzwischen gewechselt".into());
    }
    if key.game_id.is_some_and(|id| id != game_id) {
        return Err("Gameflow-Spiel inzwischen gewechselt".into());
    }
    let variant = session_variant(key.mode_variant.as_deref(), &flow)?;
    let generation = {
        // Commit und Sitzungsende teilen diese kurze Sperre; niemals über await.
        let starting = overlay.starting.lock_recover();
        if !overlay.start_is_current(
            &starting,
            attempt,
            app.state::<AppState>().overlays_enabled(),
        ) {
            return Ok(());
        }
        // Die zusätzliche Versionsantwort und Katalogarbeit sind nur an den
        // weiterhin verbundenen Client gebunden. Ein Reconnect darf keine
        // alte Port-/Tokenantwort in den neuen Client übernehmen.
        if !app
            .state::<AppState>()
            .current_lcu
            .lock_recover()
            .as_ref()
            .is_some_and(|current| current.port == lcu.port && current.token == lcu.token)
        {
            return Ok(());
        }
        let generation = overlay
            .selection
            .lock_recover()
            .begin_session(Session {
                id: format!("{game_id}:{champion_id}"),
                champion_id,
                champion_name,
                queue_id,
                mode,
                mode_variant: variant.clone(),
                game_patch,
            })
            .map_err(str::to_string)?;
        *overlay.active.lock_recover() = Some(Active {
            key: key.clone(),
            generation,
            mode,
            champion_id,
            ocr_language: locale.map(|tag| tag.replace('_', "-")),
            names: Arc::new(names),
            catalog_patch: patch,
            tiers: None,
            cancelled: Arc::new(AtomicBool::new(false)),
            tier_supported: matches!(
                (mode, queue_id),
                (Mode::Arena, 1700 | 1710 | 1740) | (Mode::Mayhem, 2400 | 3270)
            ),
            refresh: Arc::new(Mutex::new(TierRefresh::default())),
        });
        generation
    };
    if let Some(active) = overlay.active() {
        tracing::info!(generation, raw_mode = %active.key.game_mode, queue_id, champion_id,
            patch = %active.catalog_patch, catalog_entries = active.names.len(),
            ocr_language = ?active.ocr_language, "Augment-Sitzung gestartet");
    }
    let _ = app.emit(EVENT, overlay.snapshot());

    if let Some(active) = overlay
        .active()
        .filter(|active| active.generation == generation)
    {
        schedule_tier_refresh(app, &active);
    }
    Ok(())
}

fn observation_allowed(app: &AppHandle, overlay: &AugmentOverlay, active: &Active) -> bool {
    app.state::<AppState>().overlays_enabled()
        && overlay.enabled.load(Ordering::Acquire)
        && !active.cancelled.load(Ordering::Acquire)
}

fn schedule_tier_refresh(app: &AppHandle, active: &Active) {
    let overlay = app.state::<AugmentOverlay>();
    if !active.tier_supported
        || !observation_allowed(app, &overlay, active)
        || !active.refresh.lock_recover().claim(Instant::now())
    {
        return;
    }
    let app = app.clone();
    let requested = active.clone();
    tauri::async_runtime::spawn(async move {
        let tiers = load_tiers(
            &app,
            requested.champion_id,
            requested.mode,
            &requested.catalog_patch,
            &requested.refresh,
        )
        .await;
        requested.refresh.lock_recover().complete(Instant::now());
        let overlay = app.state::<AugmentOverlay>();
        let snapshot = overlay.commit_tiers(
            &requested,
            tiers,
            app.state::<AppState>().overlays_enabled(),
        );
        if let Some(snapshot) = snapshot {
            let _ = app.emit(EVENT, snapshot);
        }
    });
}

async fn load_sources(app: &AppHandle, champion_id: i64, mode: &str) -> (Value, Value) {
    let (champion, general) = futures_util::future::join(
        crate::augment_provider::champion_tiers(app, champion_id, mode, None),
        crate::augment_provider::general_tiers(app, mode),
    )
    .await;
    (
        champion.unwrap_or(Value::Null),
        general.unwrap_or(Value::Null),
    )
}

async fn startup_patch(
    live_patch: Option<&str>,
    lcu_version: impl std::future::Future<Output = Option<Value>>,
    sources: impl std::future::Future<Output = (Value, Value)>,
) -> Result<(String, Option<String>), String> {
    // Bei bekanntem Spielpatch sind Statistiken keine Startvoraussetzung der
    // Aufnahme. Der Future wird hier nicht einmal gepollt; Tiers kommen über
    // den bestehenden generationsgebundenen Refresh nach dem Sitzungsstart.
    if let Some(patch) = live_patch.and_then(selection::patch_series) {
        return Ok((patch.clone(), Some(patch)));
    }
    // Der read-only LCU-Endpunkt wurde mit dem laufenden Spiel und dessen
    // Dateiversion abgeglichen. Ohne Livefeld liefert er den berichteten
    // Spielpatch; der feste Timeout begrenzt einen nicht antwortenden Client.
    if let Some(patch) = tokio::time::timeout(LCU_VERSION_TIMEOUT, lcu_version)
        .await
        .ok()
        .flatten()
        .as_ref()
        .and_then(reported_game_patch)
    {
        return Ok((patch.clone(), Some(patch)));
    }
    let (champion, general) = sources.await;
    champion["sourcePatch"]
        .as_str()
        .or_else(|| general["sourcePatch"].as_str())
        .filter(|patch| crate::augment_catalog::valid_patch(patch))
        .map(|patch| (patch.to_owned(), None))
        .ok_or_else(|| "Augment-Patch nicht belegt".into())
}

fn reported_game_patch(value: &Value) -> Option<String> {
    let version = value.as_str()?;
    let (version, branch) = version
        .split_once('+')
        .map_or((version, None), |(version, branch)| (version, Some(branch)));
    if branch.is_some_and(|branch| {
        !branch.starts_with("branch.")
            || !branch
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    }) {
        return None;
    }
    selection::patch_series(version)
}

fn index_for_patch(
    champion: &Value,
    general: &Value,
    champion_id: i64,
    mode: Mode,
    patch: &str,
) -> TierIndex {
    let matching = |value: &Value| value["sourcePatch"].as_str() == Some(patch);
    TierIndex::from_envelopes(
        if matching(champion) {
            champion
        } else {
            &Value::Null
        },
        if matching(general) {
            general
        } else {
            &Value::Null
        },
        champion_id,
        mode,
        None,
    )
}

async fn load_tiers(
    app: &AppHandle,
    champion_id: i64,
    mode: Mode,
    patch: &str,
    refresh: &Mutex<TierRefresh>,
) -> TierIndex {
    let mode_name = if mode == Mode::Arena {
        "arena"
    } else {
        "mayhem"
    };
    let (champion, general) = load_sources(app, champion_id, mode_name).await;
    for (slot, (scope, source)) in [("champion", &champion), ("mode", &general)]
        .into_iter()
        .enumerate()
    {
        let source_patch = source["sourcePatch"].as_str();
        let reason = if source.is_null() {
            "source_unavailable"
        } else if source_patch != Some(patch) {
            "patch_mismatch"
        } else {
            "accepted"
        };
        let schema = source["metadataSchema"].as_u64();
        let changed = {
            let mut refresh = refresh.lock_recover();
            let previous = &mut refresh.diagnostics[slot];
            if previous.as_ref().is_some_and(|previous| {
                previous.patch.as_deref() == source_patch
                    && previous.schema == schema
                    && previous.reason == reason
            }) {
                false
            } else {
                *previous = Some(SourceDiagnostic {
                    patch: source_patch.map(str::to_owned),
                    schema,
                    reason,
                });
                true
            }
        };
        if changed {
            tracing::info!(
                mode = mode_name,
                champion_id,
                scope,
                patch,
                ?source_patch,
                ?schema,
                reason,
                "Augment-Quellenbindung"
            );
        }
    }
    index_for_patch(&champion, &general, champion_id, mode, patch)
}

#[tauri::command]
pub fn get_augment_selection_snapshot(overlay: State<'_, AugmentOverlay>) -> Value {
    overlay.snapshot()
}

/// Spiegel des Frontend-Schalters „Augments“; ohne ihn wird nichts aufgenommen.
#[tauri::command]
pub fn set_augment_overlay_enabled(
    app: AppHandle,
    overlay: State<'_, AugmentOverlay>,
    enabled: bool,
) {
    overlay.enabled.store(enabled, Ordering::Release);
    if !enabled {
        if let Some(snapshot) = overlay.stop() {
            let _ = app.emit(EVENT, snapshot);
        }
    }
}

// ─── Beobachtungsthread ──────────────────────────────────────────────────────

struct FrameWatchdog {
    last_frame: Instant,
}

impl FrameWatchdog {
    fn observe(&mut self, fresh: bool, now: Instant) -> Result<bool, String> {
        if fresh {
            self.last_frame = now;
        } else if now.saturating_duration_since(self.last_frame) >= Duration::from_secs(3) {
            return Err("Aufnahme liefert seit drei Sekunden kein frisches Bild".into());
        }
        Ok(fresh)
    }
}

struct Vision {
    frame_watchdog: FrameWatchdog,
    received_frame: bool,
    window: GameWindow,
    geometry: WindowGeometry,
    /// Kartenbereich in Aufnahmepixeln (nur dieser Teil wird kopiert).
    roi: Rect,
    /// Clientbereich relativ zum Aufnahmerahmen.
    client_offset: (i32, i32),
    language: Option<String>,
    capture: Capture,
    /// Wiederverwendete Tick-Puffer (Audit P1-1/P1-2): Capture-Pixel und
    /// Flood-Fill-Maske bleiben über Ticks allokiert statt je 250 ms neu.
    scanner: vision::CardScanner,
    pixels: Vec<u8>,
    ocr: Ocr,
}

impl Vision {
    fn start(
        window: GameWindow,
        geometry: WindowGeometry,
        language: Option<String>,
    ) -> Result<Self, String> {
        let roi = vision::analysis_crop(geometry.frame, geometry.client)
            .ok_or("Clientbereich passt nicht in die Aufnahme")?;
        let capture = Capture::start(window, geometry.frame, true)?;
        let ocr = Ocr::new(language.as_deref())?;
        tracing::info!(
            client_width = geometry.client.width,
            client_height = geometry.client.height,
            roi_x = roi.x,
            roi_y = roi.y,
            roi_width = roi.width,
            roi_height = roi.height,
            "Augment-Aufnahme gestartet"
        );
        Ok(Self {
            frame_watchdog: FrameWatchdog {
                last_frame: Instant::now(),
            },
            received_frame: false,
            window,
            geometry,
            roi,
            client_offset: (
                geometry.client.x - geometry.frame.x,
                geometry.client.y - geometry.frame.y,
            ),
            language,
            capture,
            scanner: vision::CardScanner::new(),
            pixels: Vec::new(),
            ocr,
        })
    }

    fn matches(
        &self,
        window: GameWindow,
        geometry: WindowGeometry,
        language: &Option<String>,
    ) -> bool {
        self.window == window
            && self.geometry.frame == geometry.frame
            && self.geometry.client == geometry.client
            && &self.language == language
    }
}

impl Drop for Vision {
    fn drop(&mut self) {
        tracing::info!("Augment-Aufnahme beendet");
    }
}

#[derive(Default)]
struct CardTrack {
    /// Namensband im letzten Tick — Stabilitätsprüfung vor der OCR.
    last: Option<Vec<u8>>,
    /// Namensband zur letzten gelesenen OCR.
    read: Option<Vec<u8>>,
    identity: Option<CatalogName>,
    /// Letzte exakte Zuordnung. Die grobe Signatur kann verschiedene echte
    /// Kartennamen übersehen und darf Identitäten nicht unbegrenzt bestätigen.
    last_verified: Option<Instant>,
    /// Nulltreffer und OCR-Fehler warten 500 ms; ein unverändertes Band darf
    /// danach wieder exakt gelesen werden, ohne jede 4-Hz-Runde OCR auszulösen.
    next_retry: Option<Instant>,
    diagnostic: Option<String>,
}

#[derive(Default)]
struct Tracker {
    screen_detected: Option<bool>,
    capture_gate: Option<&'static str>,
    generation: u64,
    sequence: u64,
    rects: Vec<Rect>,
    cards: [CardTrack; 3],
    visible: bool,
    /// Aufeinanderfolgende Frames ohne drei gültige Slots. Nur der erste
    /// Fehlframe darf Identität und Layout behalten (Anti-Flicker, T5.2/L-27);
    /// ab dem zweiten ist der grobe Signaturvergleich keine verlässliche
    /// Identität mehr, weil echte Karten Aliase teilen (z. B. Infinity Edge
    /// 1336 und Ravenous Hydra 2140) und die letzte OCR dann zu alt ist.
    /// Ausblenden selbst passiert unverändert schon beim ersten Miss.
    consecutive_card_misses: u32,
}

impl Tracker {
    fn new(generation: u64) -> Self {
        Self {
            generation,
            ..Self::default()
        }
    }

    fn next_sequence(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }

    fn reset_cards(&mut self) {
        self.rects.clear();
        self.consecutive_card_misses = 0;
        for card in &mut self.cards {
            let diagnostic = card.diagnostic.take();
            *card = CardTrack {
                diagnostic,
                ..Default::default()
            };
        }
    }

    /// Ein sichtbarer Frame mit drei gültigen Slots beendet die Miss-Serie.
    fn note_visible_slots(&mut self) {
        self.consecutive_card_misses = 0;
    }

    /// Führt den Ausblendzustand nach und meldet, ob eine sichtbare Platte
    /// tatsächlich ausgeblendet wurde. Die Kartenpflege läuft bewusst VOR dem
    /// Early-Return: ein späterer Fokus-/Capture-Grund muss die Reste eines
    /// vorangegangenen Kartenverlusts verwerfen, auch wenn nichts sichtbar war.
    fn begin_hide(&mut self, reason: HideReason) -> bool {
        if !reason.keeps_cards() {
            self.reset_cards();
        } else if self.consecutive_card_misses == 0 {
            self.consecutive_card_misses = 1;
        } else {
            // Zweiter oder späterer Frame ohne Karten: Der Einzelframe-Pfad
            // endet hier. Identität und Stabilitätsnachweis verfallen, damit
            // eine im selben Layout erscheinende andere Karte nicht über die
            // kollidierende Signatur die alte Bewertung erbt; die nächste
            // sichtbare Karte verlangt frische stabile OCR.
            self.reset_cards();
        }
        if !self.visible {
            return false;
        }
        self.visible = false;
        true
    }

    fn enter_generation<V>(&mut self, generation: u64, vision_slot: &mut Option<V>) {
        if self.generation != generation {
            // Aus/An kann vollständig zwischen zwei Worker-Ticks liegen.
            // Selbst bei gleichem HWND darf kein altes Frame-Pool-Bild zur
            // frischen Evidenz der neuen Generation werden.
            *vision_slot = None;
            *self = Self::new(generation);
        }
    }
}

pub(crate) fn spawn_observer(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("augment-overlay".into())
        .spawn(move || observe_loop(app));
    if let Err(error) = spawned {
        tracing::warn!("Augment-Beobachtung nicht gestartet: {error}");
    }
}

fn observe_loop(app: AppHandle) {
    capture::per_monitor_dpi_thread();
    let _winrt = match WinRt::init() {
        Ok(guard) => guard,
        Err(error) => {
            tracing::warn!("Augment-Beobachtung ohne WinRT: {error}");
            return;
        }
    };
    let mut vision: Option<Vision> = None;
    let mut tracker = Tracker::default();
    let mut last_error: Option<String> = None;
    loop {
        let started = Instant::now();
        let overlay = app.state::<AugmentOverlay>();
        let active = overlay.active();
        let Some(active) = active.filter(|active| observation_allowed(&app, &overlay, active))
        else {
            vision = None;
            if let Some(active) = overlay.active() {
                hide(
                    &app,
                    &overlay,
                    &active,
                    &mut tracker,
                    HideReason::ObservationStopped,
                );
            }
            std::thread::sleep(IDLE);
            continue;
        };
        tracker.enter_generation(active.generation, &mut vision);
        match tick(&app, &overlay, &active, &mut vision, &mut tracker) {
            Ok(()) => {
                if vision.as_ref().is_some_and(|view| view.received_frame) {
                    last_error = None;
                }
            }
            Err(error) => {
                vision = None;
                if !observation_allowed(&app, &overlay, &active) {
                    tracker = Tracker::default();
                    continue;
                }
                hide(
                    &app,
                    &overlay,
                    &active,
                    &mut tracker,
                    HideReason::CaptureUnavailable,
                );
                if last_error.as_deref() != Some(error.as_str()) {
                    tracing::warn!("Augment-Beobachtung: {error}");
                    last_error = Some(error);
                }
                std::thread::sleep(RETRY);
                continue;
            }
        }
        if let Some(rest) = TICK.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

fn hide(
    app: &AppHandle,
    overlay: &AugmentOverlay,
    active: &Active,
    tracker: &mut Tracker,
    reason: HideReason,
) {
    if !tracker.begin_hide(reason) {
        return;
    }
    tracing::info!(
        generation = active.generation,
        reason = reason.label(),
        "Augment-Badges verborgen"
    );
    let sequence = tracker.next_sequence();
    let evidence = Evidence::Obscured {
        reason: reason.label().into(),
    };
    if let Some(snapshot) = overlay.observe(
        app.state::<AppState>().overlays_enabled(),
        active,
        sequence,
        false,
        evidence,
    ) {
        let _ = app.emit(EVENT, snapshot);
    }
}

/// Der Scanner liefert die drei ausgerichteten Slotrahmen oder gar nichts;
/// nur exakt drei sind ein gültiges Auswahlbild (Blitz-≥3-Slot-Gate).
fn slots_complete(rects: &[Rect]) -> bool {
    rects.len() == 3
}

fn tick(
    app: &AppHandle,
    overlay: &AugmentOverlay,
    active: &Active,
    vision_slot: &mut Option<Vision>,
    tracker: &mut Tracker,
) -> Result<(), String> {
    let cancelled = || !observation_allowed(app, overlay, active);
    if cancelled() {
        return Err("Beobachtung beendet".into());
    }
    let window = capture::find_game()?;
    let gate = if capture::is_foreground(window) {
        "foreground"
    } else {
        "not_foreground"
    };
    if tracker.capture_gate != Some(gate) {
        tracing::info!(
            generation = active.generation,
            reason = gate,
            "Augment-Aufnahmeentscheidung"
        );
        tracker.capture_gate = Some(gate);
    }
    if gate == "not_foreground" {
        // Fokusverlust: Capture-Session + Frame-Pool über das Drop von Vision
        // schließen (GPU-Ressourcen freigeben, solange ohnehin nichts
        // gemessen wird); bei Rückkehr baut der Tick unten neu auf.
        *vision_slot = None;
        hide(app, overlay, active, tracker, HideReason::GameNotForeground);
        return Ok(());
    }
    let geometry = capture::geometry(window)?;
    if !vision_slot
        .as_ref()
        .is_some_and(|v| v.matches(window, geometry, &active.ocr_language))
    {
        if vision_slot.is_some() {
            tracing::info!(
                generation = active.generation,
                reason = "window_or_geometry_changed",
                "Augment-Aufnahme wird neu aufgebaut"
            );
        }
        *vision_slot = None;
        if cancelled() {
            return Err("Beobachtung beendet".into());
        }
        *vision_slot = Some(Vision::start(
            window,
            geometry,
            active.ocr_language.clone(),
        )?);
        tracker.reset_cards();
    }
    let Some(view) = vision_slot.as_mut() else {
        return Ok(());
    };
    // Kein neues Bild: Pufferstände bleiben stehen, nichts scannen.
    if cancelled() {
        return Err("Beobachtung beendet".into());
    }
    let fresh = view.capture.latest(view.roi, &mut view.pixels)?;
    view.received_frame |= fresh;
    // Ein beendeter Frame-Pool kann ohne Größenänderung nur noch leer sein.
    // Der Fehler nutzt denselben Drop-/Neustartpfad wie ein Capture-HRESULT.
    if !view.frame_watchdog.observe(fresh, Instant::now())? {
        return Ok(());
    }
    let pixels: &[u8] = &view.pixels;
    let (width, height) = (view.roi.width as usize, view.roi.height as usize);
    let rects = view.scanner.frames(
        pixels,
        width,
        height,
        width * 4,
        geometry.client.height as usize,
    );
    let detected = slots_complete(&rects);
    if tracker.screen_detected != Some(detected) {
        tracing::info!(
            generation = active.generation,
            detected,
            candidates = rects.len(),
            reason = if detected {
                "three_aligned_card_frames"
            } else {
                "card_geometry_not_detected"
            },
            "Augment-Auswahlbild"
        );
        tracker.screen_detected = Some(detected);
    }
    if !detected {
        hide(app, overlay, active, tracker, HideReason::CardsNotVisible);
        return Ok(());
    }
    // Sichtbarer Frame mit drei Slots beendet eine etwaige Miss-Serie.
    tracker.note_visible_slots();
    if !vision::same_layout(&tracker.rects, &rects) {
        tracker.reset_cards();
    }
    read_cards(
        tracker,
        &rects,
        pixels,
        (width, height),
        &Instant::now,
        &cancelled,
        |rect| {
            read_title(
                &view.ocr,
                pixels,
                width,
                height,
                rect,
                &active.names,
                &cancelled,
            )
        },
    )?;
    tracker.rects = rects.clone();
    let choices = rects
        .iter()
        .zip(&tracker.cards)
        .enumerate()
        .map(|(slot, (rect, card))| choice(slot, *rect, card, view.roi, view.client_offset))
        .collect();
    let evidence = Evidence::Visible {
        choices,
        geometry: selection_geometry(geometry),
    };
    let sequence = tracker.next_sequence();
    if cancelled() {
        return Err("Beobachtung beendet".into());
    }
    if let Some(snapshot) = overlay.observe(
        app.state::<AppState>().overlays_enabled(),
        active,
        sequence,
        true,
        evidence,
    ) {
        if !tracker.visible {
            tracing::info!(generation = active.generation, "Augment-Badges sichtbar");
        }
        tracker.visible = true;
        let _ = app.emit(EVENT, snapshot);
    }
    Ok(())
}

fn read_cards(
    tracker: &mut Tracker,
    rects: &[Rect],
    pixels: &[u8],
    size: (usize, usize),
    clock: &impl Fn() -> Instant,
    cancelled: &impl Fn() -> bool,
    mut read: impl FnMut(Rect) -> Result<Option<CatalogName>, String>,
) -> Result<(), String> {
    const REVALIDATE: Duration = Duration::from_secs(1);
    const RETRY_NAME: Duration = Duration::from_millis(500);
    let now = clock();
    let (width, height) = size;
    for (card, rect) in tracker.cards.iter_mut().zip(rects) {
        if cancelled() {
            return Err("Beobachtung beendet".into());
        }
        let signature = vision::title_signature(pixels, width, height, *rect);
        let changed = match (&card.read, &signature) {
            (Some(read), Some(now)) => vision::signature_changed(read, now),
            _ => true,
        };
        let stable = matches!(
            (&card.last, &signature),
            (Some(last), Some(now)) if !vision::signature_changed(last, now)
        );
        let validation_due = card
            .last_verified
            .is_some_and(|at| now.saturating_duration_since(at) >= REVALIDATE);
        // Bei Reroll/Upgrade niemals die alte Bewertung auf eine neue Karte
        // übertragen. Erst nach stabiler frischer OCR erneut zuordnen.
        if changed || validation_due {
            card.identity = None;
            card.last_verified = None;
        }
        // Backoff-Reset nur bei echtem Bandwechsel gegenüber dem letzten
        // Tick: `changed` vergleicht gegen die letzte erfolgreiche OCR und
        // bleibt auch bei dauerhaft fehlschlagender OCR true — ein Reset
        // dort würde das 500-ms-Backoff jeden Tick aufheben (Review Wave 2).
        let rerolled = match (&card.last, &signature) {
            (Some(last), Some(now)) => vision::signature_changed(last, now),
            (None, None) => false,
            _ => true,
        };
        if rerolled {
            card.next_retry = None;
        }
        let needs_read = changed || validation_due || card.identity.is_none();
        if needs_read && stable && card.next_retry.is_none_or(|at| now >= at) {
            let result = read(*rect);
            if cancelled() {
                return Err("Beobachtung beendet".into());
            }
            // Die OCR kann länger als ihr Backoff dauern. Die Pause beginnt
            // erst mit der Antwort; ein alter Batch-Zeitpunkt würde bei einem
            // Timeout unmittelbar den nächsten Versuch wieder freigeben.
            let completed = clock();
            let diagnostic = match &result {
                Ok(Some(_)) => "exact_catalog_match",
                Ok(None) => "ocr_no_unique_catalog_match",
                Err(error) => error.as_str(),
            };
            if card.diagnostic.as_deref() != Some(diagnostic) {
                if result.is_err() {
                    tracing::warn!(
                        reason = diagnostic,
                        "Augment-Namenserkennung fehlgeschlagen"
                    );
                } else {
                    tracing::info!(reason = diagnostic, "Augment-Namenserkennung");
                }
                card.diagnostic = Some(diagnostic.into());
            }
            match result {
                Ok(Some(identity)) => {
                    card.identity = Some(identity);
                    card.read = signature.clone();
                    card.last_verified = Some(now);
                    card.next_retry = None;
                }
                Ok(None) => {
                    card.identity = None;
                    card.read = signature.clone();
                    card.last_verified = None;
                    card.next_retry = Some(completed + RETRY_NAME);
                }
                Err(_) => {
                    card.identity = None;
                    card.last_verified = None;
                    card.next_retry = Some(completed + RETRY_NAME);
                }
            }
        }
        card.last = signature;
    }
    Ok(())
}

fn read_title(
    ocr: &Ocr,
    pixels: &[u8],
    width: usize,
    height: usize,
    card: Rect,
    names: &[CatalogName],
    cancelled: &impl Fn() -> bool,
) -> Result<Option<CatalogName>, String> {
    let title = vision::title_rect(card);
    let scale = vision::title_scale(title);
    let bytes = vision::crop_bgra(pixels, width, height, title, scale)
        .ok_or("Namensband außerhalb des Ausschnitts")?;
    let lines = ocr.lines_cancellable(
        &bytes,
        title.width * scale as u32,
        title.height * scale as u32,
        cancelled,
    )?;
    Ok(vision::match_card(&lines, names).cloned())
}

/// Kartenrechteck vom Analyse-Ausschnitt in Client-Pixel umrechnen.
fn choice(
    slot: usize,
    rect: Rect,
    card: &CardTrack,
    roi: Rect,
    client_offset: (i32, i32),
) -> Choice {
    Choice {
        slot: slot as u8,
        key: card
            .identity
            .as_ref()
            .map(|entry| entry.id.to_string())
            .unwrap_or_default(),
        raw_source_key: None,
        localized_name: card
            .identity
            .as_ref()
            .map(|entry| entry.name.clone())
            .unwrap_or_else(|| "–".into()),
        rarity: None,
        // Das Namensband allein belegt weder Neuangebot noch Upgrade/Level.
        action_kind: ActionKind::Unknown,
        current_level: None,
        offered_level: None,
        card_rect_px: Some(selection::Rect {
            x: rect.x + roi.x - client_offset.0,
            y: rect.y + roi.y - client_offset.1,
            width: rect.width,
            height: rect.height,
        }),
        identity_confidence: if card.identity.is_some() { 1.0 } else { 0.0 },
        rating: None,
    }
}

fn selection_geometry(geometry: WindowGeometry) -> Geometry {
    let client = geometry.client;
    Geometry {
        capture_width_px: client.width,
        capture_height_px: client.height,
        game_client_rect_px: selection::Rect {
            x: client.x,
            y: client.y,
            width: client.width,
            height: client.height,
        },
        coordinate_space: "capture_px".into(),
        scale_milli: geometry.dpi.max(96) * 1000 / 96,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Gesicherte Namensband-Signaturen der echten Build-24-Aufnahmen:
    // nativeqa-game-initial / reroll-one / reroll-settled, linke Karte.
    const INITIAL_TITLE: [u8; 64] = [
        63, 14, 11, 10, 11, 11, 12, 13, 14, 13, 12, 11, 10, 11, 13, 49, 61, 14, 28, 44, 42, 42, 45,
        46, 50, 49, 36, 48, 47, 29, 13, 47, 60, 14, 14, 22, 27, 19, 39, 76, 76, 45, 19, 18, 29, 14,
        13, 46, 59, 14, 11, 10, 11, 11, 12, 13, 14, 13, 12, 11, 11, 11, 13, 46,
    ];
    const REROLL_TITLE: [u8; 64] = [
        67, 14, 11, 10, 11, 11, 12, 13, 14, 13, 12, 11, 10, 11, 13, 48, 66, 32, 55, 53, 43, 46, 53,
        45, 42, 43, 45, 39, 46, 47, 33, 47, 64, 14, 11, 10, 11, 11, 33, 71, 71, 40, 12, 11, 11, 11,
        13, 46, 63, 14, 25, 21, 25, 28, 27, 30, 27, 27, 26, 21, 26, 25, 13, 45,
    ];
    const SETTLED_TITLE: [u8; 64] = [
        63, 14, 11, 10, 11, 11, 12, 13, 14, 13, 12, 11, 10, 11, 14, 73, 61, 28, 39, 39, 39, 34, 50,
        37, 38, 37, 35, 44, 34, 43, 23, 72, 60, 20, 23, 29, 23, 19, 50, 79, 79, 45, 23, 20, 21, 21,
        18, 72, 59, 14, 11, 10, 11, 11, 12, 13, 14, 13, 12, 11, 10, 11, 14, 68,
    ];

    fn card_cache_frame(signature: &[u8; 64]) -> (Vec<u8>, Rect) {
        let rect = Rect {
            x: 0,
            y: 0,
            width: 320,
            height: 200,
        };
        let title = vision::title_rect(rect);
        let mut pixels = vec![0; 320 * 200 * 4];
        for row in 0..4 {
            for column in 0..16 {
                let gray = signature[row * 16 + column];
                let x0 = title.x as usize + column * title.width as usize / 16;
                let x1 = title.x as usize + (column + 1) * title.width as usize / 16;
                let y0 = title.y as usize + row * title.height as usize / 4;
                let y1 = title.y as usize + (row + 1) * title.height as usize / 4;
                for y in y0..y1 {
                    for x in x0..x1 {
                        pixels[(y * 320 + x) * 4..(y * 320 + x) * 4 + 4]
                            .copy_from_slice(&[gray, gray, gray, 255]);
                    }
                }
            }
        }
        assert_eq!(
            vision::title_signature(&pixels, 320, 200, rect).unwrap(),
            signature
        );
        (pixels, rect)
    }

    fn card_cache_name(raw: &str) -> Option<CatalogName> {
        let names = vision::catalog_from_mode_metadata([
            (1336, "Upgrade Infinity Edge".into()),
            (2140, "Upgrade Ravenous Hydra".into()),
        ]);
        vision::match_card(&[raw.into()], &names).cloned()
    }

    #[test]
    fn card_cache_revalidates_a_real_aliased_reroll_after_one_second() {
        assert!(!vision::signature_changed(&INITIAL_TITLE, &REROLL_TITLE));
        assert!(!vision::signature_changed(&INITIAL_TITLE, &SETTLED_TITLE));
        let mut tracker = Tracker::new(1);
        let start = Instant::now();
        let mut reads = 0;
        for (ms, signature, raw, expected, expected_reads) in [
            (0, &INITIAL_TITLE, "Upgrade Infinity Edge", None, 0),
            (250, &INITIAL_TITLE, "Upgrade Infinity Edge", Some(1336), 1),
            (500, &REROLL_TITLE, "Upgrade Ravenous Hydra", Some(1336), 1),
            (750, &REROLL_TITLE, "Upgrade Ravenous Hydra", Some(1336), 1),
            (
                1000,
                &SETTLED_TITLE,
                "Upgrade Ravenous Hydra",
                Some(1336),
                1,
            ),
            (
                1250,
                &SETTLED_TITLE,
                "Upgrade Ravenous Hydra",
                Some(2140),
                2,
            ),
            (
                1500,
                &SETTLED_TITLE,
                "Upgrade Ravenous Hydra",
                Some(2140),
                2,
            ),
        ] {
            let (pixels, rect) = card_cache_frame(signature);
            read_cards(
                &mut tracker,
                &[rect],
                &pixels,
                (320, 200),
                &|| start + Duration::from_millis(ms),
                &|| false,
                |_| {
                    reads += 1;
                    Ok(card_cache_name(raw))
                },
            )
            .unwrap();
            assert_eq!(
                tracker.cards[0].identity.as_ref().map(|entry| entry.id),
                expected,
                "t={ms}"
            );
            assert_eq!(
                reads, expected_reads,
                "stabile Zwischenticks dürfen keine zusätzliche OCR auslösen"
            );
        }
    }

    #[test]
    fn card_cache_retries_a_transient_exact_null_match_without_a_signature_change() {
        let (pixels, rect) = card_cache_frame(&INITIAL_TITLE);
        let mut tracker = Tracker::new(1);
        let start = Instant::now();
        let mut reads = 0;
        for ms in [0, 250, 500, 749, 750, 1000] {
            read_cards(
                &mut tracker,
                &[rect],
                &pixels,
                (320, 200),
                &|| start + Duration::from_millis(ms),
                &|| false,
                |_| {
                    reads += 1;
                    Ok(if reads == 1 {
                        None
                    } else {
                        card_cache_name("Upgrade Infinity Edge")
                    })
                },
            )
            .unwrap();
            if ms < 750 {
                assert!(tracker.cards[0].identity.is_none());
            }
        }
        assert_eq!(reads, 2);
        assert_eq!(tracker.cards[0].identity.as_ref().unwrap().id, 1336);
    }

    #[test]
    fn card_cache_revalidation_error_drops_old_identity_and_preserves_retry_backoff() {
        let (pixels, rect) = card_cache_frame(&INITIAL_TITLE);
        let mut tracker = Tracker::new(1);
        let start = Instant::now();
        let mut reads = 0;
        for ms in [0, 250, 1250, 1500, 1749, 1750] {
            read_cards(
                &mut tracker,
                &[rect],
                &pixels,
                (320, 200),
                &|| start + Duration::from_millis(ms),
                &|| false,
                |_| {
                    reads += 1;
                    if reads == 2 {
                        Err("transient OCR".into())
                    } else {
                        Ok(card_cache_name("Upgrade Infinity Edge"))
                    }
                },
            )
            .unwrap();
            if (1250..1750).contains(&ms) {
                assert!(tracker.cards[0].identity.is_none());
            }
        }
        assert_eq!(reads, 3);
        assert_eq!(tracker.cards[0].identity.as_ref().unwrap().id, 1336);
        assert!(read_cards(
            &mut tracker,
            &[rect],
            &pixels,
            (320, 200),
            &|| start + Duration::from_secs(3),
            &|| true,
            |_| panic!("Opt-out darf keine weitere OCR starten")
        )
        .is_err());
    }

    #[test]
    fn card_cache_retry_waits_five_hundred_ms_after_slow_null_or_error_completion() {
        use std::cell::Cell;
        let (pixels, rect) = card_cache_frame(&INITIAL_TITLE);
        let start = Instant::now();
        for error in [false, true] {
            let mut tracker = Tracker::new(1);
            tracker.cards[0].last = Some(INITIAL_TITLE.to_vec());
            let time = Cell::new(start);
            let mut reads = 0;
            read_cards(
                &mut tracker,
                &[rect],
                &pixels,
                (320, 200),
                &|| time.get(),
                &|| false,
                |_| {
                    reads += 1;
                    time.set(start + Duration::from_millis(750));
                    if error {
                        Err("slow OCR".into())
                    } else {
                        Ok(None)
                    }
                },
            )
            .unwrap();
            assert_eq!(reads, 1);
            assert_eq!(
                tracker.cards[0].next_retry,
                Some(start + Duration::from_millis(1250))
            );
            for ms in [750, 1000, 1249, 1250] {
                time.set(start + Duration::from_millis(ms));
                read_cards(
                    &mut tracker,
                    &[rect],
                    &pixels,
                    (320, 200),
                    &|| time.get(),
                    &|| false,
                    |_| {
                        reads += 1;
                        Ok(card_cache_name("Upgrade Infinity Edge"))
                    },
                )
                .unwrap();
                assert_eq!(
                    reads,
                    if ms < 1250 { 1 } else { 2 },
                    "500-ms-Pause muss auf das Ende der langsamen OCR folgen"
                );
            }
            assert_eq!(tracker.cards[0].identity.as_ref().unwrap().id, 1336);
        }
    }

    #[test]
    fn stalled_capture_requests_restart_even_when_window_geometry_is_unchanged() {
        let start = Instant::now();
        let mut watchdog = FrameWatchdog { last_frame: start };
        assert!(!watchdog
            .observe(false, start + Duration::from_millis(2999))
            .unwrap());
        assert!(watchdog
            .observe(false, start + Duration::from_secs(3))
            .is_err());
        let mut restarted = FrameWatchdog {
            last_frame: start + Duration::from_secs(4),
        };
        assert!(restarted
            .observe(true, start + Duration::from_secs(5))
            .unwrap());
        assert!(!restarted
            .observe(false, start + Duration::from_secs(7))
            .unwrap());
        assert!(restarted
            .observe(false, start + Duration::from_secs(8))
            .is_err());
    }

    #[tokio::test]
    async fn known_game_patch_starts_without_polling_a_blocked_statistics_future() {
        use std::sync::atomic::AtomicUsize;
        let polls = AtomicUsize::new(0);
        let lcu_polls = AtomicUsize::new(0);
        let source = std::future::poll_fn(|_| {
            polls.fetch_add(1, Ordering::Relaxed);
            std::task::Poll::<(Value, Value)>::Pending
        });
        let lcu = std::future::poll_fn(|_| {
            lcu_polls.fetch_add(1, Ordering::Relaxed);
            std::task::Poll::<Option<Value>>::Pending
        });
        let patch = tokio::time::timeout(
            Duration::from_millis(50),
            startup_patch(Some("16.20.713"), lcu, source),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(patch, ("16.20".into(), Some("16.20".into())));
        assert_eq!(polls.load(Ordering::Relaxed), 0);
        assert_eq!(lcu_polls.load(Ordering::Relaxed), 0);
        // Ohne echten Livepatch bleibt nur die ausdrücklich bekannte Quelle;
        // keine Data-Dragon-Version wird als Spielversion eingesetzt.
        assert_eq!(
            startup_patch(None, async { None }, async {
                (json!({"sourcePatch":"16.20"}), Value::Null)
            })
            .await
            .unwrap(),
            ("16.20".into(), None)
        );
        assert!(
            startup_patch(None, async { None }, async { (Value::Null, Value::Null) })
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn verified_lcu_game_version_starts_without_statistics_and_failed_version_falls_back() {
        let version = json!(
            "16.20.8248524+branch.releases-16-20.code.public.content.release.anticheat.vanguard"
        );
        assert_eq!(reported_game_patch(&version), Some("16.20".into()));
        for invalid in [
            Value::Null,
            json!({"version":"16.20"}),
            json!("unknown"),
            json!("16.20.1+other.invalid"),
            json!("16.20.1+branch.bad+extra"),
        ] {
            assert!(reported_game_patch(&invalid).is_none());
        }
        let patch = tokio::time::timeout(
            Duration::from_millis(50),
            startup_patch(None, async { Some(version) }, std::future::pending()),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(patch, ("16.20".into(), Some("16.20".into())));
        let fallback = tokio::time::timeout(
            Duration::from_secs(2),
            startup_patch(None, std::future::pending(), async {
                (Value::Null, json!({"sourcePatch":"16.20"}))
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(fallback, ("16.20".into(), None));
    }

    #[test]
    fn off_on_between_ticks_drops_buffered_capture_before_new_generation() {
        use std::cell::Cell;

        struct BufferedCapture<'a> {
            dropped: &'a Cell<u32>,
        }
        impl Drop for BufferedCapture<'_> {
            fn drop(&mut self) {
                self.dropped.set(self.dropped.get() + 1);
            }
        }

        let dropped = Cell::new(0);
        let mut vision = Some(BufferedCapture { dropped: &dropped });
        let mut tracker = Tracker::new(1);
        tracker.visible = true;
        tracker.sequence = 42;
        tracker.cards[0].read = Some(vec![1, 2, 3]);
        tracker.enter_generation(1, &mut vision);
        assert!(
            vision.is_some(),
            "derselbe aktive Tick darf Capture weiterverwenden"
        );
        assert_eq!(dropped.get(), 0);

        // Der Worker wacht erst nach Aus/An wieder auf; Fenster, Geometrie und
        // Sprache sind identisch. Nur die Generation belegt den Neustart.
        tracker.enter_generation(3, &mut vision);
        assert!(
            vision.is_none(),
            "tick muss Capture neu starten, bevor er ein Bild liest"
        );
        assert_eq!(
            dropped.get(),
            1,
            "alte Session und Frame-Pool werden freigegeben"
        );
        assert_eq!(tracker.generation, 3);
        assert_eq!(tracker.sequence, 0);
        assert!(!tracker.visible);
        assert!(tracker.cards.iter().all(|card| card.read.is_none()));
    }

    #[test]
    fn off_on_same_session_rejects_old_start_commit_cleanup_and_error() {
        let overlay = AugmentOverlay::default();
        overlay.enabled.store(true, Ordering::Release);
        let key = active(TierIndex::default()).key;
        let old = overlay.start_attempt(&key).unwrap();
        assert!(overlay.start_is_current(&overlay.starting.lock_recover(), &old, true));
        assert!(!overlay.start_is_current(&overlay.starting.lock_recover(), &old, false));
        overlay.stop();
        let current = overlay.start_attempt(&key).unwrap();
        assert_ne!(old.id, current.id);
        assert!(!overlay.start_is_current(&overlay.starting.lock_recover(), &old, true));
        assert!(!overlay.finish_start(&old, false));
        assert!(!overlay.finish_start(&old, true));
        assert_eq!(overlay.starting.lock_recover().as_ref(), Some(&current));
        assert!(overlay.failed.lock_recover().is_none());
        assert!(overlay.start_is_current(&overlay.starting.lock_recover(), &current, true));
        assert!(overlay.finish_start(&current, true));
        assert!(overlay.failed.lock_recover().is_some());
    }

    #[test]
    fn tier_refresh_is_single_flight_and_backed_off_after_empty_or_successful_result() {
        let mut scheduler = TierRefresh::default();
        let now = Instant::now();
        assert!(scheduler.claim(now));
        for _ in 0..240 {
            assert!(!scheduler.claim(now));
        }
        scheduler.complete(now);
        assert!(!scheduler.claim(now + Duration::from_secs(59)));
        assert!(scheduler.claim(now + TIER_REFRESH_INTERVAL));
        scheduler.complete(now + TIER_REFRESH_INTERVAL);
        assert!(!scheduler.claim(now + TIER_REFRESH_INTERVAL));
    }

    #[test]
    fn fewer_than_three_card_rects_hide_on_the_first_tick() {
        let rect = |x: i32| Rect {
            x,
            y: 0,
            width: 10,
            height: 10,
        };
        for count in [0usize, 1, 2] {
            let rects: Vec<Rect> = (0..count).map(|i| rect(i as i32 * 20)).collect();
            assert!(
                !slots_complete(&rects),
                "{count} Slots dürfen nicht sichtbar bleiben"
            );
        }
        assert!(slots_complete(&[rect(0), rect(20), rect(40)]));
        assert!(
            !slots_complete(&[rect(0), rect(20), rect(40), rect(60)]),
            "Scannervertrag ist genau drei"
        );
    }

    #[test]
    fn card_loss_keeps_identity_while_other_hides_reset_it() {
        let mut tracker = Tracker::new(1);
        tracker.visible = true;
        tracker.rects = vec![Rect {
            x: 10,
            y: 20,
            width: 300,
            height: 500,
        }];
        tracker.cards[0].identity = card_cache_name("Upgrade Infinity Edge");
        assert!(tracker.cards[0].identity.is_some());
        assert!(
            tracker.begin_hide(HideReason::CardsNotVisible),
            "sichtbare Platte wird ausgeblendet"
        );
        assert!(!tracker.visible);
        assert_eq!(
            tracker.rects.len(),
            1,
            "Layout bleibt für den nächsten Vergleich erhalten"
        );
        assert!(
            tracker.cards[0].identity.is_some(),
            "kein Neu-OCR nach einem Einzelframe"
        );
        assert!(
            !tracker.begin_hide(HideReason::GameNotForeground),
            "war bereits unsichtbar"
        );
        assert!(
            tracker.rects.is_empty() && tracker.cards[0].identity.is_none(),
            "ein späterer Grund verwirft die behaltenen Karten"
        );
    }

    #[test]
    fn only_card_loss_keeps_cards() {
        assert!(HideReason::CardsNotVisible.keeps_cards());
        for reason in [
            HideReason::GameNotForeground,
            HideReason::CaptureUnavailable,
            HideReason::ObservationStopped,
        ] {
            assert!(!reason.keeps_cards());
            assert!(matches!(
                reason.label(),
                "game_not_foreground" | "capture_unavailable" | "observation_stopped"
            ));
        }
    }

    #[test]
    fn a_later_focus_loss_after_a_card_loss_still_resets_the_tracker() {
        let mut tracker = Tracker::new(1);
        tracker.visible = true;
        tracker.rects = vec![Rect {
            x: 10,
            y: 20,
            width: 300,
            height: 500,
        }];
        tracker.cards[1].identity = card_cache_name("Upgrade Ravenous Hydra");
        assert!(tracker.begin_hide(HideReason::CardsNotVisible));
        assert!(!tracker.visible && !tracker.rects.is_empty());
        assert!(
            !tracker.begin_hide(HideReason::CaptureUnavailable),
            "ohne sichtbare Platte kein zweites Emit"
        );
        assert!(
            tracker.rects.is_empty() && tracker.cards[1].identity.is_none(),
            "Capture-Verlust nach Kartenverlust setzt trotzdem vollständig zurück"
        );
    }

    #[test]
    fn two_consecutive_card_losses_drop_the_identity_before_a_colliding_reroll() {
        // Echte Aufnahme-Signaturen: Infinity Edge (1336) und Ravenous Hydra
        // (2140) gelten als unverändert. Ohne Invalidierung nach dem zweiten
        // Kartenverlust würde Hydra die alte IE-Bewertung erben.
        let start = Instant::now();
        let mut tracker = Tracker::new(1);
        tracker.visible = true;
        let mut reads = 0;
        let (pixels, rect) = card_cache_frame(&INITIAL_TITLE);
        for ms in [0, 250] {
            read_cards(
                &mut tracker,
                &[rect],
                &pixels,
                (320, 200),
                &|| start + Duration::from_millis(ms),
                &|| false,
                |_| {
                    reads += 1;
                    Ok(card_cache_name("Upgrade Infinity Edge"))
                },
            )
            .unwrap();
        }
        assert_eq!(reads, 1);
        assert_eq!(tracker.cards[0].identity.as_ref().unwrap().id, 1336);
        tracker.rects = vec![rect];

        assert!(
            tracker.begin_hide(HideReason::CardsNotVisible),
            "erster Miss blendet aus"
        );
        assert!(
            tracker.cards[0].identity.is_some(),
            "ein einzelner Fehlframe bleibt der Anti-Flicker-Pfad"
        );
        assert!(
            !tracker.begin_hide(HideReason::CardsNotVisible),
            "zweiter Miss emittiert nichts Neues"
        );
        assert!(
            tracker.cards[0].identity.is_none() && tracker.rects.is_empty(),
            "zweiter Miss verwirft Identität und Stabilitätsnachweis"
        );

        // Hydra erscheint bei t=1000 im unveränderten Layout.
        let (pixels, rect) = card_cache_frame(&SETTLED_TITLE);
        read_cards(
            &mut tracker,
            &[rect],
            &pixels,
            (320, 200),
            &|| start + Duration::from_millis(1000),
            &|| false,
            |_| {
                reads += 1;
                Ok(card_cache_name("Upgrade Ravenous Hydra"))
            },
        )
        .unwrap();
        assert_eq!(reads, 1, "erster sichtbarer Frame ist nicht stabil");
        assert!(tracker.cards[0].identity.is_none());
        let unverified = choice(0, rect, &tracker.cards[0], rect, (0, 0));
        assert_eq!(unverified.identity_confidence, 0.0);
        assert!(unverified.key.is_empty());

        // Erst frische stabile OCR ordnet die neue Karte zu.
        read_cards(
            &mut tracker,
            &[rect],
            &pixels,
            (320, 200),
            &|| start + Duration::from_millis(1250),
            &|| false,
            |_| {
                reads += 1;
                Ok(card_cache_name("Upgrade Ravenous Hydra"))
            },
        )
        .unwrap();
        assert_eq!(reads, 2);
        assert_eq!(tracker.cards[0].identity.as_ref().unwrap().id, 2140);
    }

    #[test]
    fn one_missing_card_frame_keeps_the_cached_identity() {
        let start = Instant::now();
        let mut tracker = Tracker::new(1);
        tracker.visible = true;
        let mut reads = 0;
        let (pixels, rect) = card_cache_frame(&INITIAL_TITLE);
        for ms in [0, 250] {
            read_cards(
                &mut tracker,
                &[rect],
                &pixels,
                (320, 200),
                &|| start + Duration::from_millis(ms),
                &|| false,
                |_| {
                    reads += 1;
                    Ok(card_cache_name("Upgrade Infinity Edge"))
                },
            )
            .unwrap();
        }
        assert_eq!(reads, 1);
        assert!(tracker.begin_hide(HideReason::CardsNotVisible));

        // Einen Tick später erscheint die (kollidierende) Hydra-Signatur.
        let (pixels, rect) = card_cache_frame(&SETTLED_TITLE);
        read_cards(
            &mut tracker,
            &[rect],
            &pixels,
            (320, 200),
            &|| start + Duration::from_millis(500),
            &|| false,
            |_| {
                reads += 1;
                Ok(card_cache_name("Upgrade Ravenous Hydra"))
            },
        )
        .unwrap();
        assert_eq!(reads, 1, "Einzelframe-Miss löst keine Neu-OCR aus");
        assert_eq!(
            tracker.cards[0].identity.as_ref().unwrap().id,
            1336,
            "die bestehende Einzelframe-Wiederherstellung bleibt erhalten"
        );
    }

    #[test]
    fn card_loss_counter_resets_on_a_visible_three_slot_frame_and_on_reset_cards() {
        let mut tracker = Tracker::new(1);
        tracker.visible = true;
        tracker.cards[0].identity = card_cache_name("Upgrade Infinity Edge");
        assert!(tracker.begin_hide(HideReason::CardsNotVisible));
        assert_eq!(tracker.consecutive_card_misses, 1);
        assert!(tracker.cards[0].identity.is_some());

        tracker.note_visible_slots();
        assert_eq!(tracker.consecutive_card_misses, 0);
        assert!(
            tracker.cards[0].identity.is_some(),
            "sichtbarer Frame behält die Identität"
        );

        // Nach dem sichtbaren Frame ist der nächste Miss wieder ein erster.
        assert!(!tracker.begin_hide(HideReason::CardsNotVisible));
        assert_eq!(tracker.consecutive_card_misses, 1);
        assert!(tracker.cards[0].identity.is_some());

        tracker.reset_cards();
        assert_eq!(tracker.consecutive_card_misses, 0);
    }

    fn observed_overlay() -> (AugmentOverlay, Active) {
        let overlay = AugmentOverlay::default();
        overlay.enabled.store(true, Ordering::Release);
        let mut active = active(TierIndex::default());
        active.tiers = None;
        let mut selection = state(&active);
        selection.apply(Observation {
            generation: active.generation,
            sequence: 1,
            now_ms: 0,
            game_foreground: true,
            game_minimized: false,
            evidence: visible([Some((41, "Goliath")), None, None]),
        });
        *overlay.selection.lock_recover() = selection;
        *overlay.active.lock_recover() = Some(active.clone());
        (overlay, active)
    }

    #[test]
    fn missing_tiers_recover_in_same_generation_without_refreshing_observation() {
        let (overlay, active) = observed_overlay();
        assert!(overlay
            .commit_tiers(&active, TierIndex::default(), true)
            .is_none());
        assert!(overlay.selection.lock_recover().snapshot(0).choices[0]
            .rating
            .is_none());
        let before = overlay.selection.lock_recover().snapshot(600);
        assert!(overlay
            .commit_tiers(
                &active,
                tiers(&[json!({"name":"Goliath","tier":"A"})], &[]),
                true
            )
            .is_some());
        let after = overlay.selection.lock_recover().snapshot(600);
        assert_eq!(after.generation, before.generation);
        assert_eq!(after.observation_sequence, before.observation_sequence);
        assert_eq!(after.freshness_age_ms, before.freshness_age_ms);
        assert_eq!(
            after.choices[0].rating.as_ref().unwrap().label.as_deref(),
            Some("A")
        );
        assert!(overlay
            .selection
            .lock_recover()
            .rating_ticket(1_201)
            .is_none());
    }

    #[test]
    fn in_flight_observation_uses_refreshed_tiers_instead_of_its_old_clone() {
        let (overlay, requested) = observed_overlay();
        overlay.commit_tiers(
            &requested,
            tiers(&[json!({"name":"Goliath","tier":"C"})], &[]),
            true,
        );
        let old_tick = overlay.active().unwrap();
        assert_eq!(
            old_tick
                .tiers
                .as_ref()
                .unwrap()
                .rating(41, 1)
                .unwrap()
                .label
                .as_deref(),
            Some("C")
        );

        assert!(overlay
            .commit_tiers(
                &requested,
                tiers(&[json!({"name":"Goliath","tier":"S"})], &[]),
                true
            )
            .is_some());
        let before = overlay.selection.lock_recover().snapshot(0);
        assert_eq!(
            before.choices[0].rating.as_ref().unwrap().label.as_deref(),
            Some("S")
        );
        let after = overlay
            .observe(
                true,
                &old_tick,
                2,
                true,
                visible([Some((41, "Goliath")), None, None]),
            )
            .unwrap();
        assert!(after["revision"].as_u64().unwrap() > before.revision);
        assert_eq!(after["choices"][0]["rating"]["label"], "S");
    }

    #[test]
    fn in_flight_observation_rejects_missing_or_cancelled_current_active() {
        let (overlay, old_tick) = observed_overlay();
        *overlay.active.lock_recover() = None;
        assert!(overlay
            .observe(
                true,
                &old_tick,
                2,
                true,
                visible([Some((41, "Goliath")), None, None])
            )
            .is_none());
        let mut cancelled = old_tick.clone();
        cancelled.cancelled = Arc::new(AtomicBool::new(true));
        *overlay.active.lock_recover() = Some(cancelled);
        assert!(overlay
            .observe(
                true,
                &old_tick,
                2,
                true,
                visible([Some((41, "Goliath")), None, None])
            )
            .is_none());
        assert_eq!(
            overlay
                .selection
                .lock_recover()
                .snapshot(0)
                .observation_sequence,
            1
        );
    }

    #[test]
    fn tier_recovery_cannot_revive_expired_evidence() {
        let (mut overlay, active) = observed_overlay();
        overlay.epoch = Instant::now() - Duration::from_secs(2);
        let before = overlay.selection.lock_recover().snapshot(2_000);
        assert!(overlay
            .commit_tiers(
                &active,
                tiers(&[json!({"name":"Goliath","tier":"S"})], &[]),
                true
            )
            .is_none());
        let after = overlay.selection.lock_recover().snapshot(2_000);
        assert_eq!(after.revision, before.revision);
        assert_eq!(after.observation_sequence, before.observation_sequence);
        assert_eq!(after.freshness_age_ms, before.freshness_age_ms);
        assert!(after.choices.iter().all(|choice| choice.rating.is_none()));
        assert!(overlay
            .selection
            .lock_recover()
            .rating_ticket(2_000)
            .is_none());
    }

    #[test]
    fn old_generation_or_stopped_refresh_cannot_replace_current_tiers() {
        let (overlay, old) = observed_overlay();
        let mut current = old.clone();
        current.generation += 1;
        *overlay.active.lock_recover() = Some(current);
        assert!(overlay
            .commit_tiers(
                &old,
                tiers(&[json!({"name":"Goliath","tier":"S"})], &[]),
                true
            )
            .is_none());
        assert!(overlay.active().unwrap().tiers.is_none());
        *overlay.active.lock_recover() = Some(old.clone());
        assert!(overlay.stop().is_some());
        assert!(old.cancelled.load(Ordering::Acquire));
        assert!(overlay
            .commit_tiers(&old, TierIndex::default(), true)
            .is_none());
        assert!(overlay.active().is_none());
        assert!(overlay
            .selection
            .lock_recover()
            .snapshot(0)
            .choices
            .is_empty());
    }

    #[test]
    fn off_during_card_ocr_discards_result_and_skips_remaining_cards() {
        use std::cell::Cell;
        let pixels = vec![0; 1536 * 835 * 4];
        let rects: Vec<_> = (0..3)
            .map(|slot| Rect {
                x: 10 + slot * 470,
                y: 20,
                width: 430,
                height: 700,
            })
            .collect();
        let mut tracker = Tracker::new(1);
        for (card, rect) in tracker.cards.iter_mut().zip(&rects) {
            card.last = vision::title_signature(&pixels, 1536, 835, *rect);
            assert!(card.last.is_some());
        }
        let stopped = Cell::new(false);
        let reads = Cell::new(0);
        let result = read_cards(
            &mut tracker,
            &rects,
            &pixels,
            (1536, 835),
            &Instant::now,
            &|| stopped.get(),
            |_| {
                reads.set(reads.get() + 1);
                stopped.set(true);
                Ok(Some(CatalogName {
                    id: 41,
                    key: "goliath".into(),
                    name: "Goliath".into(),
                }))
            },
        );
        assert!(result.is_err());
        assert_eq!(reads.get(), 1);
        assert!(tracker.cards.iter().all(|card| card.identity.is_none()));
        assert!(!tracker.visible);
        assert_eq!(tracker.sequence, 0);
    }

    fn envelope(rows: &[Value], champion: bool) -> Value {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let rows: Vec<_> = rows
            .iter()
            .map(|row| {
                let mut row = row.clone();
                if row["id"].is_null() {
                    row["id"] = json!(match row["name"].as_str().unwrap_or("") {
                        "Goliath" => 41,
                        "Lightning Strikes" => 52,
                        "It's Critical" | "Its Critical" => 48,
                        "No Tier" => 99,
                        "A B" | "AB" => 7,
                        _ => 999,
                    });
                }
                row
            })
            .collect();
        json!({"metadataSchema":3,"mode":"arena","modeVariant":null,"sourceVariant":null,"source":"blitz.gg",
            "sourcePopulation":if champion {"champion-mode"}else{"mode"},"applicability":"base-only",
            "championId":if champion {Some(240)}else{None},"status":"available","scope":if champion {"champion-base-only"}else{"mode"},
            "scale":["S","A","B","C","D"],"sourcePatch":"16.20","dataVersion":"fixture","sourceUrl":selection::source_url(Mode::Arena,champion.then_some(240)),
            "sourceGeneratedAtUnixSeconds":now,"retrievedAtUnixSeconds":now,"evaluatedAtUnixSeconds":now,"sourceMaxAgeSeconds":172800,"ttlSeconds":3600,"augments":rows})
    }
    fn tiers(champion: &[Value], general: &[Value]) -> TierIndex {
        TierIndex::from_envelopes(
            &envelope(champion, true),
            &envelope(general, false),
            240,
            Mode::Arena,
            None,
        )
    }

    #[test]
    fn real_jinx_champion_json_takes_precedence_over_general_for_same_augment_id() {
        let fixtures: Value =
            serde_json::from_str(include_str!("fixtures/blitz-json-regressions.json")).unwrap();
        let now = crate::augment_provider::generated_at(
            fixtures["jinxMayhem"]["meta"]["generated_at"]
                .as_str()
                .unwrap(),
        )
        .unwrap()
            + 1;
        let champion =
            crate::augment_provider::normalize_sample(&fixtures["jinxMayhem"], 222, "mayhem", now)
                .unwrap();
        let general =
            crate::augment_provider::normalize_sample(&fixtures["generalMayhem"], 0, "mayhem", now)
                .unwrap();
        let index = TierIndex::from_envelopes(&champion, &general, 222, Mode::Mayhem, None);
        let rating = index.rating(1038, now).unwrap();
        assert_eq!(rating.label.as_deref(), Some("S"));
        assert_eq!(rating.scope.as_deref(), Some("champion"));
        assert_eq!(rating.source_population.as_deref(), Some("champion-mode"));
        assert_eq!(rating.tier_id, Some(1));
        assert!(rating.pick_rate.is_none());
        assert_eq!(
            TierIndex::from_envelopes(&Value::Null, &general, 222, Mode::Mayhem, None)
                .rating(1038, now)
                .unwrap()
                .label
                .as_deref(),
            Some("A")
        );
        let fallback = TierIndex::from_envelopes(&Value::Null, &general, 222, Mode::Mayhem, None)
            .rating(1038, now)
            .unwrap();
        assert_eq!(fallback.tier_id, Some(2));
        assert!(fallback.pick_rate.is_none());
        let arena =
            crate::augment_provider::normalize_sample(&fixtures["jinxArena"], 222, "arena", now)
                .unwrap();
        let rating = TierIndex::from_envelopes(&arena, &Value::Null, 222, Mode::Arena, None)
            .rating(1325, now)
            .unwrap();
        assert_eq!(rating.label.as_deref(), Some("A"));
        assert_eq!(rating.tier_id, Some(2));
        assert!(rating.pick_rate.is_none());
        assert_eq!(rating.scope.as_deref(), Some("champion"));
    }

    #[test]
    fn arena_control_fraction_survives_catalog_join_rating_and_snapshot() {
        // Gekürzter Kontrollausschnitt aus docs/research/overlays/2026-10-16/
        // spec-augments.md §4.1; der Katalog ist ausschließlich testlokal.
        let fixtures: Value =
            serde_json::from_str(include_str!("fixtures/blitz-json-regressions.json")).unwrap();
        let body = &fixtures["aatroxArenaPickRate"];
        let now =
            crate::augment_provider::generated_at(body["meta"]["generated_at"].as_str().unwrap())
                .unwrap()
                + 1;
        let mut joined =
            crate::augment_provider::normalize_sample(body, 266, "arena", now).unwrap();
        let mut expected = joined.clone();
        expected["augments"][0]["name"] = json!("fixture augment 310");
        let names = HashMap::from([(310_i64, "fixture augment 310")]);
        let rows = joined["augments"].as_array_mut().unwrap();
        rows.push(json!({"id":999999,"tier":"A","tierId":2,"pickRate":0.8}));
        // Dieselben IDfilter-/Nameergänzungsoperationen wie im Produkt-GET;
        // weder Statistikfelder noch Envelope-Provenienz werden neu berechnet.
        rows.retain_mut(|row| {
            let Some(name) = row["id"].as_i64().and_then(|id| names.get(&id)) else {
                return false;
            };
            row["name"] = json!(name);
            true
        });
        assert_eq!(joined, expected);
        let index = TierIndex::from_envelopes(&joined, &Value::Null, 266, Mode::Arena, None);
        let rating = index.rating(310, now).unwrap();
        assert_eq!(rating.status, RatingStatus::Available);
        assert_eq!(rating.label.as_deref(), Some("S"));
        assert_eq!(rating.tier_id, Some(1));
        // Geparster Quellwert statt Literal (serde_json ohne `float_roundtrip`).
        let source_rate = body["data"][0]["data"]["augments"]["310"]["pick_rate"].as_f64();
        assert!(source_rate.is_some());
        assert_eq!(rating.pick_rate, source_rate);

        let mut state = SelectionState::default();
        let generation = state
            .begin_session(Session {
                id: "fixture-arena-266".into(),
                champion_id: 266,
                champion_name: "Aatrox".into(),
                queue_id: 1740,
                mode: Mode::Arena,
                mode_variant: None,
                game_patch: Some("16.20.713".into()),
            })
            .unwrap();
        assert!(state.apply(Observation {
            generation,
            sequence: 1,
            now_ms: 0,
            game_foreground: true,
            game_minimized: false,
            evidence: visible([Some((310, "fixture augment 310")), None, None]),
        }));
        let ticket = state.rating_ticket(1).unwrap();
        assert!(state.apply_rating(&ticket, 0, rating, 1));
        let snapshot = serde_json::to_value(state.snapshot(1)).unwrap();
        assert_eq!(snapshot["schemaVersion"], 1);
        let rating = &snapshot["choices"][0]["rating"];
        assert_eq!(rating["metadataSchema"], 3);
        assert_eq!(rating["label"], "S");
        assert_eq!(rating["tierId"], 1);
        assert_eq!(rating["pickRate"].as_f64(), source_rate);
        assert_eq!(rating["sourcePopulation"], "champion-mode");
        assert_eq!(rating["championId"], 266);
        for field in ["tier_id", "pick_rate", "tier", "tierNumber", "pr"] {
            assert!(rating.get(field).is_none());
        }
    }

    #[test]
    fn normalized_statistics_reject_wrong_types_without_reconstructing_tier_ids() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        for (value, expected) in [
            (None, None),
            (Some(Value::Null), None),
            (Some(json!("1")), None),
            (Some(json!(0)), None),
            (Some(json!(6)), None),
            (Some(json!(1.0)), None),
            (Some(json!(1.5)), None),
            (Some(json!(true)), None),
            (Some(json!({})), None),
            (Some(json!([])), None),
            (Some(json!(1)), Some(1)),
            (Some(json!(2)), Some(2)),
            (Some(json!(3)), Some(3)),
            (Some(json!(4)), Some(4)),
            (Some(json!(5)), Some(5)),
        ] {
            let mut row = json!({"id":41,"tier":"S","pickRate":0.2});
            if let Some(value) = value {
                row["tierId"] = value;
            }
            let rating = tiers(&[row], &[]).rating(41, now).unwrap();
            assert_eq!(rating.label.as_deref(), Some("S"));
            assert_eq!(rating.tier_id, expected);
            assert_eq!(rating.pick_rate, Some(0.2));
        }
        for (value, expected) in [
            (None, None),
            (Some(Value::Null), None),
            (Some(json!("0.0959")), None),
            (Some(json!(true)), None),
            (Some(json!({})), None),
            (Some(json!([])), None),
            (Some(json!(-0.01)), None),
            (Some(json!(1.01)), None),
            (Some(json!(0)), Some(0.0)),
            (Some(json!(1)), Some(1.0)),
            (Some(json!(0.09594457988939763)), Some(0.09594457988939763)),
        ] {
            let mut row = json!({"id":41,"tier":"S","tierId":1});
            if let Some(value) = value {
                row["pickRate"] = value;
            }
            let index = tiers(
                &[row],
                &[json!({"id":41,"tier":"A","tierId":2,"pickRate":0.9})],
            );
            let rating = index.rating(41, now).unwrap();
            assert_eq!(rating.label.as_deref(), Some("S"));
            assert_eq!(rating.tier_id, Some(1));
            assert_eq!(rating.pick_rate, expected);
            assert_eq!(rating.scope.as_deref(), Some("champion"));
            let json = serde_json::to_value(rating).unwrap();
            assert!(json.get("pickRate").is_some());
            assert_eq!(json["pickRate"].as_f64(), expected);
        }
    }

    #[test]
    fn mayhem_and_mode_ratings_ignore_synthetic_normalized_pick_rates() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        for mode in [Mode::Arena, Mode::Mayhem] {
            let mut champion = envelope(
                &[json!({"id":41,"tier":"S","tierId":1,"pickRate":0.4})],
                true,
            );
            let mut general = envelope(
                &[
                    json!({"id":41,"tier":"D","tierId":5,"pickRate":0.9}),
                    json!({"id":52,"tier":"A","tierId":2,"pickRate":0.6}),
                ],
                false,
            );
            for (source, champion_scope) in [(&mut champion, true), (&mut general, false)] {
                source["mode"] = json!(if mode == Mode::Arena {
                    "arena"
                } else {
                    "mayhem"
                });
                source["sourceUrl"] =
                    json!(selection::source_url(mode, champion_scope.then_some(240)));
            }
            let index = TierIndex::from_envelopes(&champion, &general, 240, mode, None);
            let rating = index.rating(41, now).unwrap();
            assert_eq!(rating.label.as_deref(), Some("S"));
            assert_eq!(rating.tier_id, Some(1));
            assert_eq!(rating.pick_rate, (mode == Mode::Arena).then_some(0.4));
            let fallback = index.rating(52, now).unwrap();
            assert_eq!(fallback.label.as_deref(), Some("A"));
            assert_eq!(fallback.tier_id, Some(2));
            assert_eq!(fallback.scope.as_deref(), Some("mode"));
            assert!(fallback.pick_rate.is_none());
            assert!(serde_json::to_value(fallback).unwrap()["pickRate"].is_null());
        }
    }

    #[test]
    fn provider_unknown_and_duplicate_rows_block_fallback_but_missing_ids_do_not() {
        let fixtures: Value =
            serde_json::from_str(include_str!("fixtures/blitz-json-regressions.json")).unwrap();
        let body = &fixtures["aatroxArenaPickRate"];
        let now =
            crate::augment_provider::generated_at(body["meta"]["generated_at"].as_str().unwrap())
                .unwrap()
                + 1;
        let mut general = fixtures["generalMayhem"].clone();
        general["meta"]["query"] = json!("arena_augments");
        general["meta"]["generated_at"] = body["meta"]["generated_at"].clone();
        general["data"][0]["augment_id"] = json!("310");
        general["data"][0]["stats"]["pick_rate"] = json!(0.9);
        let general = crate::augment_provider::normalize_sample(&general, 0, "arena", now).unwrap();
        for value in [
            Value::Null,
            json!(true),
            json!(1),
            json!("S"),
            json!([]),
            json!({"tier":0,"pick_rate":0.4}),
        ] {
            let mut changed = body.clone();
            changed["data"][0]["data"]["augments"]["310"] = value;
            let champion =
                crate::augment_provider::normalize_sample(&changed, 266, "arena", now).unwrap();
            let index = TierIndex::from_envelopes(&champion, &general, 266, Mode::Arena, None);
            assert!(index.champion.contains_key(&310));
            assert!(index.rating(310, now).is_none());
        }
        for labels in [[1, 1, 1], [1, 2, 3]] {
            let mut changed = body.clone();
            changed["data"][0]["data"]["augments"] = json!({
                "310":{"tier":labels[0],"pick_rate":0.1},
                "0310":{"tier":labels[1],"pick_rate":0.4},
                "00310":{"tier":labels[2],"pick_rate":0.9}
            });
            let champion =
                crate::augment_provider::normalize_sample(&changed, 266, "arena", now).unwrap();
            assert_eq!(
                champion["augments"],
                json!([
                    {"id":310,"tier":null,"tierId":null,"pickRate":null}
                ])
            );
            let index = TierIndex::from_envelopes(&champion, &general, 266, Mode::Arena, None);
            assert!(index.champion.contains_key(&310));
            assert!(index.rating(310, now).is_none());
        }
        let mut missing_rate = body.clone();
        missing_rate["data"][0]["data"]["augments"]["310"] = json!({"tier":1});
        let champion =
            crate::augment_provider::normalize_sample(&missing_rate, 266, "arena", now).unwrap();
        let index = TierIndex::from_envelopes(&champion, &general, 266, Mode::Arena, None);
        let rating = index.rating(310, now).unwrap();
        assert_eq!(rating.label.as_deref(), Some("S"));
        assert_eq!(rating.tier_id, Some(1));
        assert!(rating.pick_rate.is_none());
        assert_eq!(rating.scope.as_deref(), Some("champion"));

        let mut missing_id = body.clone();
        missing_id["data"][0]["data"]["augments"] = json!({"311":{"tier":1,"pick_rate":0.4}});
        let champion =
            crate::augment_provider::normalize_sample(&missing_id, 266, "arena", now).unwrap();
        let index = TierIndex::from_envelopes(&champion, &general, 266, Mode::Arena, None);
        assert!(!index.champion.contains_key(&310));
        let rating = index.rating(310, now).unwrap();
        assert_eq!(rating.label.as_deref(), Some("A"));
        assert_eq!(rating.tier_id, Some(2));
        assert!(rating.pick_rate.is_none());
        assert_eq!(rating.scope.as_deref(), Some("mode"));
    }

    #[test]
    fn base_populations_rate_recorded_arena_1740_and_custom_mayhem_3270_without_variant_claims() {
        for (mode, queue, id) in [(Mode::Arena, 1740, 1325), (Mode::Mayhem, 3270, 1038)] {
            for variant in [None, Some("bravery"), Some("kiwi-custom")] {
                let mut source = envelope(&[json!({"id":id,"tier":"S"})], true);
                source["sourceUrl"] = json!(selection::source_url(mode, Some(240)));
                source["mode"] = json!(if mode == Mode::Arena {
                    "arena"
                } else {
                    "mayhem"
                });
                let index = TierIndex::from_envelopes(&source, &Value::Null, 240, mode, variant);
                let mut active = active(index);
                active.mode = mode;
                active.key.queue_id = Some(queue);
                active.key.mode_variant = variant.map(str::to_owned);
                let mut state = SelectionState::default();
                active.generation = state
                    .begin_session(Session {
                        id: "recorded".into(),
                        champion_id: 240,
                        champion_name: "Kled".into(),
                        queue_id: queue,
                        mode,
                        mode_variant: variant.map(str::to_owned),
                        game_patch: Some("16.20.713".into()),
                    })
                    .unwrap();
                state.apply(Observation {
                    generation: active.generation,
                    sequence: 1,
                    now_ms: 0,
                    game_foreground: true,
                    game_minimized: false,
                    evidence: visible([Some((id, "Verified")), None, None]),
                });
                assert!(rate(&mut state, &active, 0));
                let snapshot = state.snapshot(0);
                let rating = snapshot.choices[0].rating.as_ref().unwrap();
                assert_eq!(snapshot.mode_variant.as_deref(), variant);
                assert!(rating.source_variant.is_none());
                assert!(rating.mode_variant.is_none());
                assert_eq!(rating.label.as_deref(), Some("S"));
            }
        }
    }

    #[test]
    fn champion_tier_wins_and_mode_list_only_fills_absent_ids() {
        let index = tiers(
            &[json!({"id":41,"tier":"S"}), json!({"id":52,"tier":null})],
            &[
                json!({"id":41,"tier":"C"}),
                json!({"id":52,"tier":"A"}),
                json!({"id":1325,"tier":"B"}),
            ],
        );
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert_eq!(index.rating(41, now).unwrap().label.as_deref(), Some("S"));
        assert!(index.rating(52, now).is_none());
        let fallback = index.rating(1325, now).unwrap();
        assert_eq!(fallback.label.as_deref(), Some("B"));
        assert_eq!(fallback.scope.as_deref(), Some("mode"));
        assert!(fallback.champion_id.is_none());
    }

    #[test]
    fn duplicate_numeric_identity_is_unrated_without_general_rescue() {
        let index = tiers(
            &[
                json!({"id":41,"tier":"S","tierId":1,"pickRate":0.1}),
                json!({"id":41,"tier":"S","tierId":1,"pickRate":0.1}),
                json!({"id":41,"tier":"A","tierId":2,"pickRate":0.9}),
            ],
            &[json!({"id":41,"tier":"A","tierId":2,"pickRate":0.8})],
        );
        assert!(index.champion.contains_key(&41));
        assert!(index.champion[&41].is_none());
        assert!(index.rating(41, 0).is_none());
    }

    #[test]
    fn explicit_unrated_champion_refresh_removes_a_previous_general_fallback() {
        let (overlay, active) = observed_overlay();
        assert!(overlay
            .commit_tiers(&active, tiers(&[], &[json!({"id":41,"tier":"A"})]), true)
            .is_some());
        assert_eq!(
            overlay.selection.lock_recover().snapshot(0).choices[0]
                .rating
                .as_ref()
                .unwrap()
                .scope
                .as_deref(),
            Some("mode")
        );
        assert!(overlay
            .commit_tiers(
                &active,
                tiers(
                    &[json!({"id":41,"tier":null})],
                    &[json!({"id":41,"tier":"S"})]
                ),
                true
            )
            .is_some());
        assert!(overlay.selection.lock_recover().snapshot(0).choices[0]
            .rating
            .is_none());
    }

    #[test]
    fn wrong_context_legacy_html_and_patch_mismatches_cannot_be_current() {
        let source = envelope(&[json!({"id":41,"tier":"S"})], true);
        for (field, value) in [
            ("metadataSchema", json!(2)),
            ("sourcePopulation", json!("global")),
            ("championId", json!(222)),
            ("mode", json!("mayhem")),
            ("sourceVariant", json!("standard")),
            ("sourcePatch", Value::Null),
        ] {
            let mut wrong = source.clone();
            wrong[field] = value;
            assert!(
                TierIndex::from_envelopes(&wrong, &Value::Null, 240, Mode::Arena, None)
                    .rating(41, 0)
                    .is_none()
            );
        }
        assert!(
            index_for_patch(&source, &Value::Null, 240, Mode::Arena, "16.19")
                .rating(41, 0)
                .is_none()
        );
        let mut old = source.clone();
        old["sourceGeneratedAtUnixSeconds"] = json!(100);
        old["retrievedAtUnixSeconds"] = json!(100);
        old["evaluatedAtUnixSeconds"] = json!(100);
        old["ttlSeconds"] = json!(50);
        let index = TierIndex::from_envelopes(&old, &Value::Null, 240, Mode::Arena, None);
        assert_eq!(index.rating(41, 151).unwrap().status, RatingStatus::Stale);
        assert_eq!(
            index.rating(41, 100 + 172800).unwrap().status,
            RatingStatus::Stale
        );
    }

    #[test]
    fn queue_ids_do_not_manufacture_player_variants() {
        for queue in [1700, 1710, 1740, 2400, 3270] {
            assert_eq!(
                session_variant(None, &json!({"gameData":{"queue":{"id":queue}}})).unwrap(),
                None
            );
        }
        let verified = json!({"gameData":{"queue":{"id":1740},"modeVariant":"standard"}});
        assert_eq!(
            session_variant(None, &verified).unwrap().as_deref(),
            Some("standard")
        );
        assert!(session_variant(Some("bravery"), &verified).is_err());
        assert_eq!(
            session_variant(Some("bravery"), &json!({}))
                .unwrap()
                .as_deref(),
            Some("bravery")
        );
    }

    #[test]
    fn only_recorded_augment_game_modes_start_a_session() {
        assert_eq!(augment_mode("CHERRY", None), Some(Mode::Arena));
        assert_eq!(augment_mode("KIWI", None), Some(Mode::Mayhem));
        assert_eq!(augment_mode("ARAM", None), None);
        assert_eq!(augment_mode("CLASSIC", None), None);
    }

    #[test]
    fn mayhem_queue_admits_aram_live_mode_without_admitting_ordinary_aram() {
        for queue_id in [2400, 3270] {
            assert_eq!(augment_mode("ARAM", Some(queue_id)), Some(Mode::Mayhem));
            assert_eq!(augment_mode("KIWI", Some(queue_id)), Some(Mode::Mayhem));
        }
        for queue_id in [450, 720, 420, 1740, 0, -1, 9999] {
            assert_eq!(augment_mode("ARAM", Some(queue_id)), None);
        }
        for (queue_id, game_mode) in [(2400, "CHERRY"), (1740, "KIWI"), (450, "KIWI")] {
            assert_eq!(augment_mode(game_mode, Some(queue_id)), None);
        }
    }

    fn active(tiers: TierIndex) -> Active {
        Active {
            key: SessionKey {
                game_mode: "CHERRY".into(),
                champion: "Kled".into(),
                session_key: "observed-1".into(),
                queue_id: Some(1700),
                game_id: Some(7992632550),
                game_patch: None,
                mode_variant: Some("standard".into()),
            },
            generation: 1,
            mode: Mode::Arena,
            champion_id: 240,
            ocr_language: None,
            names: Arc::new(vec![]),
            catalog_patch: "16.20".into(),
            tiers: Some(Arc::new(tiers)),
            cancelled: Arc::new(AtomicBool::new(false)),
            tier_supported: true,
            refresh: Arc::new(Mutex::new(TierRefresh::default())),
        }
    }

    fn visible(slots: [Option<(i64, &str)>; 3]) -> Evidence {
        let choices = slots
            .iter()
            .enumerate()
            .map(|(slot, identity)| {
                let track = CardTrack {
                    identity: identity.map(|(id, name)| CatalogName {
                        id,
                        key: name.to_lowercase(),
                        name: name.into(),
                    }),
                    ..CardTrack::default()
                };
                let rect = Rect {
                    x: 100 + slot as i32 * 470,
                    y: 70,
                    width: 430,
                    height: 700,
                };
                choice(
                    slot,
                    rect,
                    &track,
                    Rect {
                        x: 512,
                        y: 172,
                        width: 1536,
                        height: 835,
                    },
                    (0, 0),
                )
            })
            .collect();
        Evidence::Visible {
            choices,
            geometry: selection_geometry(WindowGeometry {
                frame: Rect {
                    x: 0,
                    y: 0,
                    width: 2560,
                    height: 1440,
                },
                client: Rect {
                    x: 0,
                    y: 0,
                    width: 2560,
                    height: 1440,
                },
                dpi: 96,
            }),
        }
    }

    fn state(active: &Active) -> SelectionState {
        let mut state = SelectionState::default();
        state
            .begin_session(Session {
                id: "7992632550:240".into(),
                champion_id: active.champion_id,
                champion_name: "Kled".into(),
                queue_id: active.key.queue_id.unwrap_or(0),
                mode: Mode::Arena,
                mode_variant: active.key.mode_variant.clone(),
                game_patch: None,
            })
            .unwrap();
        state
    }

    #[test]
    fn recognized_cards_get_tiers_and_unknown_cards_stay_unrated() {
        let active = active(tiers(
            &[json!({"name": "Goliath", "tier": "A"})],
            &[json!({"name": "Lightning Strikes", "tier": "C"})],
        ));
        let mut state = state(&active);
        assert!(state.apply(Observation {
            generation: 1,
            sequence: 1,
            now_ms: 10,
            game_foreground: true,
            game_minimized: false,
            evidence: visible([Some((41, "Goliath")), Some((52, "Lightning Strikes")), None]),
        }));
        assert!(rate(&mut state, &active, 10));
        let snapshot = state.snapshot(10);
        let ratings: Vec<_> = snapshot
            .choices
            .iter()
            .map(|c| {
                c.rating
                    .as_ref()
                    .map(|r| (r.label.clone().unwrap(), r.scope.clone().unwrap()))
            })
            .collect();
        assert_eq!(ratings[0], Some(("A".into(), "champion".into())));
        assert_eq!(ratings[1], Some(("C".into(), "mode".into())));
        assert_eq!(ratings[2], None);
        let rect = snapshot.choices[0].card_rect_px.as_ref().unwrap();
        assert_eq!(
            (rect.x, rect.y),
            (612, 242),
            "Ausschnitt-Offset landet in Client-Pixeln"
        );
    }

    #[test]
    fn a_reroll_drops_the_old_tier_until_the_new_card_is_rated() {
        let active = active(tiers(&[json!({"name": "Goliath", "tier": "A"})], &[]));
        let mut state = state(&active);
        let observe = |state: &mut SelectionState, sequence, slot0| {
            state.apply(Observation {
                generation: 1,
                sequence,
                now_ms: sequence * 250,
                game_foreground: true,
                game_minimized: false,
                evidence: visible([slot0, None, None]),
            })
        };
        observe(&mut state, 1, Some((41, "Goliath")));
        rate(&mut state, &active, 250);
        assert!(state.snapshot(250).choices[0].rating.is_some());
        observe(&mut state, 2, Some((52, "Lightning Strikes")));
        rate(&mut state, &active, 500);
        assert!(state.snapshot(500).choices[0].rating.is_none());
    }
}
