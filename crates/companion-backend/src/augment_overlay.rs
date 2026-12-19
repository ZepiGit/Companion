//! Augment tiers drawn over the three selection cards (Arena and Mayhem).
//!
//! Blitz reads the cards from the game process (DirectX hook). Companion stays
//! read-only: window capture of the League window (`augment_capture`), local
//! OCR of the name band, exact catalog matching (`augment_vision`), and the tier
//! from the champion tier page or the general mode list. The click-through
//! overlay draws the badges onto the measured card frames.
//!
//! Observation runs only during a live Arena or Mayhem match with augments
//! enabled, and only while the game window is in front. Every observation goes
//! through `SelectionState` (generation, revision, freshness).
use crate::augment_capture::{
    self as capture, Capture, CaptureDevice, GameWindow, Ocr, WinRt, WindowGeometry,
};
use crate::augment_selection::{
    self as selection, ActionKind, Choice, Effect, Evidence, Geometry, Mode, Observation, Rating,
    RatingStatus, Recognition, SelectionState, Session,
};
use crate::augment_vision::{self as vision, CatalogName, Rect};
use crate::host::Handle;
use crate::jungle_tracker::ObserverSlot;
use crate::lock_ext::{LockExt, RwLockExt};
use companion_ipc::EventName;
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EVENT: EventName = EventName::AugmentSelection;
/// 4 Hz keeps the state machine's 1.2 s evidence window safely fresh.
const TICK: Duration = Duration::from_millis(250);
const IDLE: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(1);
const START_BACKOFF: Duration = Duration::from_secs(15);
/// Same limit as MayhemTiers; the capture tick never does network I/O.
const TIER_REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const LCU_VERSION_TIMEOUT: Duration = Duration::from_millis(800);
/// Blitz Legacy hides on the first frame with fewer than three valid slot
/// rectangles (blitz-overlay.dll RVA 0x3A242–0x3A294, blitz_league.dll
/// RVA 0x3AA11–0x3AA2C). A single bad frame therefore costs one tick only.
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
    /// Only a lost card may keep its OCR identity. Otherwise showing the card
    /// again after a single frame costs 250–500 ms of re-OCR.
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
    /// Card names in the client language, for this mode only.
    names: Arc<Vec<CatalogName>>,
    effects: Arc<HashMap<i64, Effect>>,
    catalog_patch: String,
    tiers: Option<Arc<TierIndex>>,
    /// Cancellation stays set even after a quick off/on. The old capture can
    /// never become valid again under the same SessionKey.
    cancelled: Arc<AtomicBool>,
    refresh: Arc<Mutex<TierRefresh>>,
}

#[derive(Default)]
struct TierIndex {
    // An explicitly unrated or duplicate champion ID blocks the general fallback.
    // Only a champion row that is actually missing may use it.
    champion: HashMap<i64, Option<Rating>>,
    general: HashMap<i64, Option<Rating>>,
}

impl TierIndex {
    /// Both scopes at once, a rejected envelope as an empty scope. The refresh
    /// goes through [`update_for_patch`] instead, which tells the two apart.
    #[cfg(test)]
    fn from_envelopes(champion: &Value, general: &Value, champion_id: i64, mode: Mode) -> Self {
        Self {
            champion: Self::scope(champion, "champion", champion_id, mode).unwrap_or_default(),
            general: Self::scope(general, "mode", champion_id, mode).unwrap_or_default(),
        }
    }

    /// The ratings of one envelope, or `None` when it is no accepted source for
    /// this champion, mode and scope.
    fn scope(
        envelope: &Value,
        scope: &str,
        champion_id: i64,
        mode: Mode,
    ) -> Option<HashMap<i64, Option<Rating>>> {
        let mode_name = mode.name();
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
                .is_none_or(|age| !(1..=crate::augment_provider::SOURCE_MAX_AGE).contains(&age))
            || envelope["dataVersion"].as_str().is_none_or(str::is_empty)
        {
            return None;
        }
        let rows = envelope["augments"].as_array()?;
        let mut result = HashMap::new();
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
                    // The numeric source ID is optional and never rebuilt from
                    // the letter. Older normalized data gives null.
                    tier_id: entry["tierId"]
                        .as_u64()
                        .filter(|id| (1..=5).contains(id))
                        .map(|id| id as u8),
                    // Pick rate exists only for the Arena champion population.
                    // Mayhem and mode scope stay without a pick rate.
                    pick_rate: if mode == Mode::Arena && scope == "champion" {
                        entry["pickRate"]
                            .as_f64()
                            .filter(|rate| rate.is_finite() && (0.0..=1.0).contains(rate))
                    } else {
                        None
                    },
                    scale: Some(selection::TIER_SCALE.into()),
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
        Some(result)
    }

    fn rating(&self, id: i64, unix_seconds: u64) -> Option<Rating> {
        let rating = self.champion.get(&id).or_else(|| self.general.get(&id))?;
        Some(Self::at(rating.as_ref()?, unix_seconds))
    }

    fn comparison(&self, id: i64, unix_seconds: u64) -> Option<Rating> {
        let champion = self.champion.get(&id)?.as_ref()?;
        let general = self.general.get(&id)?.as_ref()?;
        if champion.mode != Some(Mode::Mayhem) || general.mode != champion.mode {
            return None;
        }
        Some(Self::at(general, unix_seconds))
    }

    fn at(source: &Rating, unix_seconds: u64) -> Rating {
        let mut rating = source.clone();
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
        rating
    }
}

/// What one tier refresh brought, per scope. A scope whose source gave nothing
/// it could accept this time (a provider error, the full in-flight cap, another
/// patch, a rejected envelope) is `None`: it keeps the ratings it had, which
/// carry their own age and turn stale on their own. Replacing them with nothing
/// would leave every new card unrated until the next refresh a minute later.
#[derive(Default)]
struct TierUpdate {
    champion: Option<HashMap<i64, Option<Rating>>>,
    general: Option<HashMap<i64, Option<Rating>>>,
}

impl TierUpdate {
    fn apply(self, previous: Option<&TierIndex>) -> TierIndex {
        TierIndex {
            champion: self.champion.unwrap_or_else(|| {
                previous
                    .map(|index| index.champion.clone())
                    .unwrap_or_default()
            }),
            general: self.general.unwrap_or_else(|| {
                previous
                    .map(|index| index.general.clone())
                    .unwrap_or_default()
            }),
        }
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
    /// The capture thread exists only while a session is active.
    observer: ObserverSlot,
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
            observer: ObserverSlot::default(),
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
        update: TierUpdate,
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
        current.tiers = Some(Arc::new(update.apply(current.tiers.as_deref())));
        let now = self.now_ms();
        let mut state = self.selection.lock_recover();
        // Rates only with a still-fresh rating ticket. Observation time, card
        // identity, and geometry are never renewed.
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

    pub fn stop(&self) -> Option<Value> {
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

    pub fn snapshot_typed(&self) -> selection::Snapshot {
        let now = self.now_ms();
        self.selection.lock_recover().snapshot(now)
    }

    /// Apply the observation, backfill known tiers, and return a new snapshot.
    fn observe(
        &self,
        master_enabled: bool,
        active: &Active,
        sequence: u64,
        foreground: bool,
        evidence: Evidence,
    ) -> Option<Value> {
        // Short guard shared with start and stop. A late OCR tick must not commit
        // new visible evidence after stop.
        let _starting = self.starting.lock_recover();
        if !master_enabled
            || !self.enabled.load(Ordering::Acquire)
            || active.cancelled.load(Ordering::Acquire)
        {
            return None;
        }
        // OCR may still carry the old tier index in its tick clone. The refresh
        // and this observation share the guard. Rating uses only the index that
        // is now valid for the same active generation.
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
            evidence,
        });
        if !applied {
            return None;
        }
        rate(&mut state, current, now);
        serde_json::to_value(state.snapshot(now)).ok()
    }
}

/// Tier per recognized card, through the verified ticket path of the state machine.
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
    let unix_seconds = crate::recommendations::now_secs();
    for slot in 0..3 {
        let Some(id) = state.recognized_id(slot) else {
            continue;
        };
        let Some(rating) = tiers.rating(id, unix_seconds) else {
            changed |= state.clear_rating(&ticket, slot, now);
            continue;
        };
        changed |= state.apply_rating(&ticket, slot, rating, now);
        if active.mode == Mode::Mayhem {
            changed |=
                state.apply_comparison(&ticket, slot, tiers.comparison(id, unix_seconds), now);
        }
    }
    changed
}

fn augment_mode(game_mode: &str, queue_id: Option<i64>) -> Option<Mode> {
    // The live client can also report Mayhem as ARAM. The session-bound queue
    // must decide before the raw mode, as it does in the selection state.
    if let Some(queue_id) = queue_id {
        return Mode::from_queue(queue_id, game_mode);
    }
    match game_mode {
        "CHERRY" => Some(Mode::Arena),
        "KIWI" => Some(Mode::Mayhem),
        _ => None,
    }
}

/// Live client tick (1 Hz). Starts the session once per match and champion.
pub fn on_live(app: &Handle, game_mode: &str, champion: &str, raw_champion: &str, context: &Value) {
    let overlay = app.backend().augment_overlay;
    let queue_id = context["queueId"].as_i64();
    let map_id = context["mapId"].as_i64();
    let Some(mode) = augment_mode(game_mode, queue_id) else {
        overlay.log_admission(game_mode, queue_id, map_id, "unsupported_mode_or_queue");
        on_game_end(app);
        return;
    };
    if !app.backend().state.overlays_enabled() {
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
        // A running session whose capture thread is gone (failed spawn) gets
        // it back with the next tick; a live thread makes this a no-op.
        wake_observer(app);
        schedule_tier_refresh(app, &active);
        return;
    }
    // Invalidate old cards and tickets right away, before the async restart.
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
    app.runtime().spawn(async move {
        let result = begin(&app, &attempt, mode, &raw).await;
        let overlay = app.backend().augment_overlay;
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

fn publish(app: &Handle, snapshot: Value) {
    let _ = app.backend().events.publish_sync(EVENT, snapshot);
}

fn stop_and_publish(app: &Handle, overlay: &AugmentOverlay) {
    if let Some(snapshot) = overlay.stop() {
        publish(app, snapshot);
    }
}

/// Match over, or no augment mode anymore: close the session and remove the badges.
pub fn on_game_end(app: &Handle) {
    stop_and_publish(app, app.backend().augment_overlay);
}

fn champion(app: &Handle, name: &str, raw: &str) -> Option<(i64, String)> {
    // rawChampionName is "game_character_displayname_<Data Dragon ID>" and does
    // not depend on the language. The display name is only the fallback.
    let internal = raw
        .rsplit('_')
        .next()
        .map(vision::tier_key)
        .unwrap_or_default();
    let wanted = vision::tier_key(name);
    let map = app.backend().champions;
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
    // A queue identifies the mode, not the optional player choice.
    Ok(live.or(observed).map(str::to_string))
}

fn startup_is_current(app: &Handle, attempt: &StartAttempt, lcu: &crate::state::Lcu) -> bool {
    let overlay = app.backend().augment_overlay;
    overlay.start_is_current(
        &overlay.starting.lock_recover(),
        attempt,
        app.backend().state.overlays_enabled(),
    ) && app
        .backend()
        .state
        .current_lcu
        .lock_recover()
        .as_ref()
        .is_some_and(|current| current == lcu)
}

async fn begin(app: &Handle, attempt: &StartAttempt, mode: Mode, raw: &str) -> Result<(), String> {
    let key = &attempt.key;
    let lcu = app
        .backend()
        .state
        .current_lcu
        .lock_recover()
        .clone()
        .ok_or("LCU nicht verbunden")?;
    let flow = crate::lcu_client::lcu_get(&lcu, "/lol-gameflow/v1/session")
        .await
        .ok_or("Gameflow-Sitzung nicht lesbar")?;
    if !startup_is_current(app, attempt, &lcu) {
        return Ok(());
    }
    let queue = &flow["gameData"]["queue"];
    let queue_id = queue["id"].as_i64().unwrap_or(0);
    if Mode::from_queue(queue_id, queue["gameMode"].as_str().unwrap_or("")) != Some(mode) {
        return Err(format!("Queue {queue_id} ist keine bekannte Augment-Queue"));
    }
    let (champion_id, champion_name) =
        champion(app, &key.champion, raw).ok_or("Champion nicht zugeordnet")?;
    let locale = app
        .backend()
        .state
        .runtime
        .lock_recover()
        .locale
        .as_ref()
        .and_then(|payload| payload["locale"].as_str().map(str::to_string));
    let mode_name = mode.name();
    let lcu_version = crate::lcu_client::lcu_get(&lcu, "/lol-patch/v1/game-version");
    let sources = load_sources(app, champion_id, mode_name);
    let (patch, game_patch) =
        startup_patch_cancellable(key.game_patch.as_deref(), lcu_version, sources, || {
            startup_is_current(app, attempt, &lcu)
        })
        .await?;
    if !startup_is_current(app, attempt, &lcu) {
        return Ok(());
    }
    let english = crate::augment_catalog::mode_entries(mode_name, &patch, None)
        .await
        .ok_or("Modus-/Patchkatalog nicht erreichbar")?;
    if !startup_is_current(app, attempt, &lcu) {
        return Ok(());
    }
    let localized =
        crate::augment_catalog::mode_entries(mode_name, &patch, locale.as_deref()).await;
    let catalog_locale =
        crate::augment_catalog::metadata_locale(localized.as_ref().and(locale.as_deref()));
    let localized = localized.unwrap_or_else(|| english.clone());
    if !startup_is_current(app, attempt, &lcu) {
        return Ok(());
    }
    let names = vision::catalog_from_mode_metadata(
        localized.iter().map(|entry| (entry.id, entry.name.clone())),
    );
    let effects = crate::augment_catalog::effects(mode, &localized, &english);

    let overlay = app.backend().augment_overlay;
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
        // Commit and session end share this short lock. Never hold it across an await.
        let starting = overlay.starting.lock_recover();
        if !overlay.start_is_current(&starting, attempt, app.backend().state.overlays_enabled()) {
            return Ok(());
        }
        // The extra version response and catalog work are bound only to the
        // client that is still connected. A reconnect must not carry an old
        // port or token response into the new client.
        if !app
            .backend()
            .state
            .current_lcu
            .lock_recover()
            .as_ref()
            .is_some_and(|current| *current == lcu)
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
                recognition: Some(Recognition {
                    method: "window-capture-ocr",
                    matching: "exact-catalog",
                    catalog_patch: patch.clone(),
                    catalog_locale,
                }),
            })
            .map_err(str::to_string)?;
        *overlay.active.lock_recover() = Some(Active {
            key: key.clone(),
            generation,
            mode,
            champion_id,
            ocr_language: locale.map(|tag| tag.replace('_', "-")),
            names: Arc::new(names),
            effects: Arc::new(effects),
            catalog_patch: patch,
            tiers: None,
            cancelled: Arc::new(AtomicBool::new(false)),
            refresh: Arc::new(Mutex::new(TierRefresh::default())),
        });
        generation
    };
    if let Some(active) = overlay.active() {
        tracing::info!(generation, raw_mode = %active.key.game_mode, queue_id, champion_id,
            patch = %active.catalog_patch, catalog_entries = active.names.len(),
            ocr_language = ?active.ocr_language, "Augment-Sitzung gestartet");
    }
    publish(app, overlay.snapshot());
    // Capture starts with the session, not at boot. The thread ends itself
    // once the session is gone; the next session wakes it again.
    wake_observer(app);

    if let Some(active) = overlay
        .active()
        .filter(|active| active.generation == generation)
    {
        schedule_tier_refresh(app, &active);
    }
    Ok(())
}

/// Whether the capture thread has work: master and opt-in on and a live,
/// not cancelled session.
fn observer_wanted(app: &Handle, overlay: &AugmentOverlay) -> bool {
    overlay
        .active()
        .is_some_and(|active| observation_allowed(app, overlay, &active))
}

fn observation_allowed(app: &Handle, overlay: &AugmentOverlay, active: &Active) -> bool {
    app.backend().state.overlays_enabled()
        && overlay.enabled.load(Ordering::Acquire)
        && !active.cancelled.load(Ordering::Acquire)
}

fn schedule_tier_refresh(app: &Handle, active: &Active) {
    let overlay = app.backend().augment_overlay;
    if !observation_allowed(app, overlay, active)
        || !active.refresh.lock_recover().claim(Instant::now())
    {
        return;
    }
    let app = app.clone();
    let requested = active.clone();
    app.runtime().spawn(async move {
        let update = load_tiers(
            &app,
            requested.champion_id,
            requested.mode,
            &requested.catalog_patch,
            &requested.refresh,
        )
        .await;
        requested.refresh.lock_recover().complete(Instant::now());
        let overlay = app.backend().augment_overlay;
        let snapshot =
            overlay.commit_tiers(&requested, update, app.backend().state.overlays_enabled());
        if let Some(snapshot) = snapshot {
            publish(&app, snapshot);
        }
    });
}

async fn load_sources(app: &Handle, champion_id: i64, mode: &str) -> (Value, Value) {
    let (champion, general) = futures_util::future::join(
        crate::augment_provider::champion_tiers(&app.backend(), champion_id, mode),
        crate::augment_provider::general_tiers(&app.backend(), mode),
    )
    .await;
    (
        champion.unwrap_or(Value::Null),
        general.unwrap_or(Value::Null),
    )
}

#[cfg(test)]
async fn startup_patch(
    live_patch: Option<&str>,
    lcu_version: impl Future<Output = Option<Value>>,
    sources: impl Future<Output = (Value, Value)>,
) -> Result<(String, Option<String>), String> {
    startup_patch_cancellable(live_patch, lcu_version, sources, || true).await
}

async fn startup_patch_cancellable<L, S, C>(
    live_patch: Option<&str>,
    lcu_version: L,
    sources: S,
    current: C,
) -> Result<(String, Option<String>), String>
where
    L: Future<Output = Option<Value>>,
    S: Future<Output = (Value, Value)>,
    C: Fn() -> bool,
{
    // With a known match patch, stats are not a precondition for capture. The
    // future is not polled here at all. Tiers arrive through the existing
    // generation-bound refresh after the session starts.
    if let Some(patch) = live_patch.and_then(selection::patch_series) {
        return Ok((patch.clone(), Some(patch)));
    }
    // The read-only LCU endpoint is checked against the running game and its
    // file version. Without a live field it returns the reported game patch.
    // The fixed timeout bounds an unresponsive client.
    let version = tokio::time::timeout(LCU_VERSION_TIMEOUT, lcu_version)
        .await
        .ok()
        .flatten();
    if !current() {
        return Err("Augment-Start abgebrochen".into());
    }
    if let Some(patch) = version.as_ref().and_then(selection::reported_game_patch) {
        return Ok((patch.clone(), Some(patch)));
    }
    let (champion, general) = sources.await;
    if !current() {
        return Err("Augment-Start abgebrochen".into());
    }
    champion["sourcePatch"]
        .as_str()
        .or_else(|| general["sourcePatch"].as_str())
        .filter(|patch| crate::augment_catalog::valid_patch(patch))
        .map(|patch| (patch.to_owned(), None))
        .ok_or_else(|| "Augment-Patch nicht belegt".into())
}

/// The refresh of both scopes from one pair of provider answers. A failed fetch
/// arrives here as `Null` and, like an envelope for another patch, renews nothing.
fn update_for_patch(
    champion: &Value,
    general: &Value,
    champion_id: i64,
    mode: Mode,
    patch: &str,
) -> TierUpdate {
    let accepted = |envelope: &Value, scope: &str| {
        (envelope["sourcePatch"].as_str() == Some(patch))
            .then(|| TierIndex::scope(envelope, scope, champion_id, mode))
            .flatten()
    };
    TierUpdate {
        champion: accepted(champion, "champion"),
        general: accepted(general, "mode"),
    }
}

async fn load_tiers(
    app: &Handle,
    champion_id: i64,
    mode: Mode,
    patch: &str,
    refresh: &Mutex<TierRefresh>,
) -> TierUpdate {
    let mode_name = mode.name();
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
    update_for_patch(&champion, &general, champion_id, mode, patch)
}

/// Mirrors the frontend "Augments" switch. Nothing is captured without it.
pub fn set_augment_overlay_enabled(app: &Handle, overlay: &AugmentOverlay, enabled: bool) {
    overlay.enabled.store(enabled, Ordering::Release);
    if !enabled {
        stop_and_publish(app, overlay);
    }
}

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
    /// Card area in capture pixels. Only this part is copied.
    roi: Rect,
    /// Client area relative to the capture frame.
    client_offset: (i32, i32),
    language: Option<String>,
    capture: Capture,
    /// Reused per-tick buffers. Capture pixels and the flood-fill mask stay
    /// allocated across ticks instead of being reallocated every 250 ms.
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
        let capture = Capture::start_with(&mut CaptureDevice::default(), window, geometry)
            .map_err(|error| format!("{error}; roi={roi:?}"))?;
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
    /// Name band at the last tick. Stability check before OCR.
    last: Option<Vec<u8>>,
    /// Name band at the last successful OCR read.
    read: Option<Vec<u8>>,
    identity: Option<CatalogName>,
    /// Last exact match. The coarse signature can miss different real card
    /// names, so it must not confirm identities indefinitely.
    last_verified: Option<Instant>,
    /// No-match and OCR errors wait 500 ms. An unchanged band can then be read
    /// exactly again without running OCR on every 4 Hz round.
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
    last_hide: Option<HideReason>,
    /// Consecutive frames without three valid slots. Only the first missed frame
    /// may keep identity and layout (anti-flicker). From the second frame on, the
    /// coarse signature comparison is no longer reliable identity, because real
    /// cards share aliases (for example Infinity Edge 1336 and Ravenous Hydra
    /// 2140) and the last OCR is then too old. Hiding still happens on the first miss.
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

    /// A visible frame with three valid slots ends the miss streak.
    fn note_visible_slots(&mut self) {
        self.consecutive_card_misses = 0;
        self.last_hide = None;
    }

    /// Card bookkeeping deliberately runs before the early return. A later
    /// focus or capture reason must discard leftovers of an earlier card loss,
    /// even when nothing was visible.
    fn begin_hide(&mut self, reason: HideReason) -> bool {
        if !reason.keeps_cards() {
            self.reset_cards();
        } else if self.consecutive_card_misses == 0 {
            self.consecutive_card_misses = 1;
        } else {
            // Second or later frame without cards: the single-frame path ends here.
            // Identity and the stability proof expire, so another card that shows
            // up in the same layout cannot inherit the old rating through the
            // colliding signature. The next visible card needs fresh stable OCR.
            self.reset_cards();
        }
        // Returning from Alt-Tab without cards ends the held offer, even though
        // the overlay is already hidden. Never emit this before the first offer.
        let closed = reason == HideReason::CardsNotVisible
            && self.last_hide.is_some_and(|last| last != reason);
        if !self.visible && !closed {
            return false;
        }
        self.last_hide = Some(reason);
        self.visible = false;
        true
    }

    fn enter_generation<V>(&mut self, generation: u64, vision_slot: &mut Option<V>) {
        if self.generation != generation {
            // Off and on can happen entirely between two worker ticks. Even with the
            // same HWND, an old frame-pool image must not become fresh evidence for
            // the new generation.
            *vision_slot = None;
            *self = Self::new(generation);
        }
    }
}

/// Starts the capture thread for an active session, unless one runs.
fn wake_observer(app: &Handle) {
    let overlay = app.backend().augment_overlay;
    if !overlay.observer.claim() {
        return;
    }
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("augment-overlay".into())
        .spawn(move || observe_loop(worker));
    if let Err(error) = spawned {
        overlay.observer.release();
        tracing::warn!("Augment-Beobachtung nicht gestartet: {error}");
    }
}

fn observe_loop(app: Handle) {
    let overlay = app.backend().augment_overlay;
    let mut slot_guard = overlay.observer.guard();
    capture::per_monitor_dpi_thread();
    let _winrt = match WinRt::init() {
        Ok(guard) => guard,
        Err(error) => {
            // WinRT is unavailable for this process. Do not retry on every live tick.
            slot_guard.disarm();
            tracing::warn!("Augment-Beobachtung ohne WinRT: {error}");
            return;
        }
    };
    let mut vision: Option<Vision> = None;
    let mut tracker = Tracker::default();
    let mut last_error: Option<String> = None;
    loop {
        let started = Instant::now();
        let overlay = app.backend().augment_overlay;
        let active = overlay.active();
        let Some(active) = active.filter(|active| observation_allowed(&app, overlay, active))
        else {
            vision = None;
            if let Some(active) = overlay.active() {
                hide(
                    &app,
                    overlay,
                    &active,
                    &mut tracker,
                    HideReason::ObservationStopped,
                );
            }
            // No session to watch: end the thread (releases WinRT and the
            // capture state) instead of idling. The slot lock orders this
            // check against the wake in `begin`.
            if overlay
                .observer
                .release_unless(|| observer_wanted(&app, overlay))
            {
                slot_guard.disarm();
                return;
            }
            std::thread::sleep(IDLE);
            continue;
        };
        tracker.enter_generation(active.generation, &mut vision);
        match tick(&app, overlay, &active, &mut vision, &mut tracker) {
            Ok(()) => {
                if vision.as_ref().is_some_and(|view| view.received_frame) {
                    last_error = None;
                }
            }
            Err(error) => {
                vision = None;
                if !observation_allowed(&app, overlay, &active) {
                    tracker = Tracker::default();
                    continue;
                }
                hide(
                    &app,
                    overlay,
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
    app: &Handle,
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
        app.backend().state.overlays_enabled(),
        active,
        sequence,
        false,
        evidence,
    ) {
        publish(app, snapshot);
    }
}

/// The scanner returns the three aligned slot rectangles or nothing. Only exactly
/// three form a valid selection image (Blitz 3-slot gate).
fn slots_complete(rects: &[Rect]) -> bool {
    rects.len() == 3
}

fn tick(
    app: &Handle,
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
        // Focus lost: close the capture session and frame pool by dropping the
        // vision state. This frees GPU resources while nothing is measured anyway.
        // The tick below rebuilds on return.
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
    // No new image: buffers stay as they are and nothing is scanned.
    if cancelled() {
        return Err("Beobachtung beendet".into());
    }
    let fresh = view.capture.latest(view.roi, &mut view.pixels)?;
    view.received_frame |= fresh;
    // An ended frame pool can only be empty without a size change. The error
    // uses the same drop and restart path as a capture HRESULT.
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
    // A visible frame with three slots ends any miss streak.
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
        .map(|(slot, (rect, card))| {
            choice(
                slot,
                *rect,
                card,
                view.roi,
                view.client_offset,
                &active.effects,
            )
        })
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
        app.backend().state.overlays_enabled(),
        active,
        sequence,
        true,
        evidence,
    ) {
        if !tracker.visible {
            tracing::info!(generation = active.generation, "Augment-Badges sichtbar");
        }
        tracker.visible = true;
        publish(app, snapshot);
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
        // One comparison against the last tick serves both the stability gate
        // and the reroll reset; a missing signature on either side is never
        // stable, and only a change on both-missing counts as no reroll.
        let last_differs = match (&card.last, &signature) {
            (Some(last), Some(now)) => Some(vision::signature_changed(last, now)),
            _ => None,
        };
        let stable = last_differs == Some(false);
        let rerolled = last_differs.unwrap_or(card.last.is_some() || signature.is_some());
        let validation_due = card
            .last_verified
            .is_some_and(|at| now.saturating_duration_since(at) >= REVALIDATE);
        // On reroll or upgrade, never carry the old rating over to a new card.
        // Match again only after stable, fresh OCR.
        if changed || validation_due {
            card.identity = None;
            card.last_verified = None;
        }
        // Reset the backoff only on a real band change against the last tick.
        // `changed` compares against the last successful OCR and stays true while
        // OCR keeps failing. Resetting it there would cancel the 500 ms backoff on
        // every tick.
        if rerolled {
            card.next_retry = None;
        }
        let needs_read = changed || validation_due || card.identity.is_none();
        if needs_read && stable && card.next_retry.is_none_or(|at| now >= at) {
            let result = read(*rect);
            if cancelled() {
                return Err("Beobachtung beendet".into());
            }
            // OCR can take longer than its backoff. The pause starts with the
            // response. An old batch timestamp would release the next attempt
            // immediately after a timeout.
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

/// Converts a card rectangle from the analysis crop into client pixels.
fn choice(
    slot: usize,
    rect: Rect,
    card: &CardTrack,
    roi: Rect,
    client_offset: (i32, i32),
    effects: &HashMap<i64, Effect>,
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
        // The name band alone shows neither a new offer nor an upgrade or level.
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
        mode_comparison: None,
        effect: card
            .identity
            .as_ref()
            .and_then(|entry| effects.get(&entry.id))
            .cloned(),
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
    use std::time::{SystemTime, UNIX_EPOCH};

    // Verified name-band signatures from the real captures:
    // nativeqa-game-initial / reroll-one / reroll-settled, left card.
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
    async fn stop_during_startup_http_does_not_poll_follow_up_statistics_sources() {
        use std::sync::atomic::AtomicUsize;
        let current = Arc::new(AtomicBool::new(true));
        let source_polls = Arc::new(AtomicUsize::new(0));
        let first_http = {
            let current = current.clone();
            async move {
                current.store(false, Ordering::Release);
                None
            }
        };
        let source = {
            let source_polls = source_polls.clone();
            std::future::poll_fn(move |_| {
                source_polls.fetch_add(1, Ordering::Relaxed);
                std::task::Poll::<(Value, Value)>::Ready((
                    json!({"sourcePatch":"16.20"}),
                    Value::Null,
                ))
            })
        };
        let result =
            startup_patch_cancellable(None, first_http, source, || current.load(Ordering::Acquire))
                .await;
        assert_eq!(result, Err("Augment-Start abgebrochen".into()));
        assert_eq!(source_polls.load(Ordering::Relaxed), 0);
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
        // Without a real live patch, only the explicitly known source remains.
        // No Data Dragon version is used as the game version.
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
        assert_eq!(
            selection::reported_game_patch(&version),
            Some("16.20".into())
        );
        for invalid in [
            Value::Null,
            json!({"version":"16.20"}),
            json!("unknown"),
            json!("16.20.1+other.invalid"),
            json!("16.20.1+branch.bad+extra"),
        ] {
            assert!(selection::reported_game_patch(&invalid).is_none());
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

        // The worker only wakes again after off and on. Window, geometry, and
        // language are identical. Only the generation proves the restart.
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
    fn slots_complete_requires_exactly_three_rects() {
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
    fn returning_without_cards_emits_one_closure_only_after_a_visible_offer() {
        let mut tracker = Tracker::new(1);
        assert!(!tracker.begin_hide(HideReason::GameNotForeground));
        assert!(!tracker.begin_hide(HideReason::CardsNotVisible));
        tracker.visible = true;
        assert!(tracker.begin_hide(HideReason::GameNotForeground));
        assert!(!tracker.begin_hide(HideReason::GameNotForeground));
        assert!(tracker.begin_hide(HideReason::CardsNotVisible));
        assert!(!tracker.begin_hide(HideReason::CardsNotVisible));
        assert!(!tracker.begin_hide(HideReason::GameNotForeground));
        assert!(!tracker.begin_hide(HideReason::CardsNotVisible));
        tracker.visible = true;
        assert!(tracker.begin_hide(HideReason::CaptureUnavailable));
        tracker.enter_generation(2, &mut None::<()>);
        assert!(!tracker.begin_hide(HideReason::CardsNotVisible));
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
        // Real capture signatures: Infinity Edge (1336) and Ravenous Hydra
        // (2140) count as unchanged. Without invalidation after the second card
        // loss, Hydra would inherit the old IE rating.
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

        // Hydra appears at t=1000 in the unchanged layout.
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
        let unverified = choice(0, rect, &tracker.cards[0], rect, (0, 0), &HashMap::new());
        assert_eq!(unverified.identity_confidence, 0.0);
        assert!(unverified.key.is_empty());

        // Only fresh, stable OCR matches the new card.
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

        // One tick later the colliding Hydra signature appears.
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

        // After the visible frame, the next miss is a first miss again.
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
            .commit_tiers(&active, TierUpdate::default(), true)
            .is_none());
        assert!(overlay.selection.lock_recover().snapshot(0).choices[0]
            .rating
            .is_none());
        let before = overlay.selection.lock_recover().snapshot(600);
        assert!(overlay
            .commit_tiers(
                &active,
                update(&[json!({"name":"Goliath","tier":"A"})], &[]),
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
            update(&[json!({"name":"Goliath","tier":"C"})], &[]),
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
                update(&[json!({"name":"Goliath","tier":"S"})], &[]),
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
                update(&[json!({"name":"Goliath","tier":"S"})], &[]),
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
                update(&[json!({"name":"Goliath","tier":"S"})], &[]),
                true
            )
            .is_none());
        assert!(overlay.active().unwrap().tiers.is_none());
        *overlay.active.lock_recover() = Some(old.clone());
        assert!(overlay.stop().is_some());
        assert!(old.cancelled.load(Ordering::Acquire));
        assert!(overlay
            .commit_tiers(&old, TierUpdate::default(), true)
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
        )
    }
    /// A refresh in which both providers answered for the session's patch.
    fn update(champion: &[Value], general: &[Value]) -> TierUpdate {
        update_for_patch(
            &envelope(champion, true),
            &envelope(general, false),
            240,
            Mode::Arena,
            "16.20",
        )
    }

    #[test]
    fn a_failed_tier_refresh_keeps_the_ratings_it_could_not_renew() {
        let (overlay, active) = observed_overlay();
        let label = |id: i64| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            overlay
                .active()
                .unwrap()
                .tiers
                .unwrap()
                .rating(id, now)?
                .label
        };
        overlay.commit_tiers(
            &active,
            update(
                &[json!({"id":41,"tier":"S"})],
                &[json!({"id":52,"tier":"B"})],
            ),
            true,
        );
        // Both providers fail on the hourly refetch (network blip, 5xx, the
        // in-flight cap): their answers arrive as `Null` and renew nothing.
        let failed = update_for_patch(&Value::Null, &Value::Null, 240, Mode::Arena, "16.20");
        assert!(failed.champion.is_none() && failed.general.is_none());
        overlay.commit_tiers(&active, failed, true);
        assert_eq!(label(41).as_deref(), Some("S"));
        assert_eq!(label(52).as_deref(), Some("B"));
        assert_eq!(
            overlay.selection.lock_recover().snapshot(0).choices[0]
                .rating
                .as_ref()
                .and_then(|rating| rating.label.as_deref()),
            Some("S")
        );
        // A refresh that renews only the mode list replaces that scope alone.
        let general = envelope(&[json!({"id":52,"tier":"D"})], false);
        overlay.commit_tiers(
            &active,
            update_for_patch(&Value::Null, &general, 240, Mode::Arena, "16.20"),
            true,
        );
        assert_eq!(label(41).as_deref(), Some("S"));
        assert_eq!(label(52).as_deref(), Some("D"));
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
        let index = TierIndex::from_envelopes(&champion, &general, 222, Mode::Mayhem);
        let comparison = index.comparison(1038, now).unwrap();
        assert_eq!(comparison.label.as_deref(), Some("A"));
        assert_eq!(comparison.scope.as_deref(), Some("mode"));
        assert_eq!(comparison.status, RatingStatus::Available);
        assert_eq!(
            index.comparison(1038, now + 3600).unwrap().status,
            RatingStatus::Stale
        );
        for rows in [
            json!([]),
            json!([{"id":1038,"tier":null}]),
            json!([{"id":1038,"tier":"A"},{"id":1038,"tier":"S"}]),
        ] {
            let mut changed = champion.clone();
            changed["augments"] = rows.clone();
            assert!(
                TierIndex::from_envelopes(&changed, &general, 222, Mode::Mayhem)
                    .comparison(1038, now)
                    .is_none()
            );
            let mut changed = general.clone();
            changed["augments"] = rows;
            assert!(
                TierIndex::from_envelopes(&champion, &changed, 222, Mode::Mayhem)
                    .comparison(1038, now)
                    .is_none()
            );
        }
        let rating = index.rating(1038, now).unwrap();
        assert_eq!(rating.label.as_deref(), Some("S"));
        assert_eq!(rating.scope.as_deref(), Some("champion"));
        assert_eq!(rating.source_population.as_deref(), Some("champion-mode"));
        assert_eq!(rating.tier_id, Some(1));
        assert!(rating.pick_rate.is_none());
        assert_eq!(
            TierIndex::from_envelopes(&Value::Null, &general, 222, Mode::Mayhem)
                .rating(1038, now)
                .unwrap()
                .label
                .as_deref(),
            Some("A")
        );
        let fallback = TierIndex::from_envelopes(&Value::Null, &general, 222, Mode::Mayhem)
            .rating(1038, now)
            .unwrap();
        assert_eq!(fallback.tier_id, Some(2));
        assert!(fallback.pick_rate.is_none());
        let arena =
            crate::augment_provider::normalize_sample(&fixtures["jinxArena"], 222, "arena", now)
                .unwrap();
        let rating = TierIndex::from_envelopes(&arena, &Value::Null, 222, Mode::Arena)
            .rating(1325, now)
            .unwrap();
        assert_eq!(rating.label.as_deref(), Some("A"));
        assert_eq!(rating.tier_id, Some(2));
        assert!(rating.pick_rate.is_none());
        assert_eq!(rating.scope.as_deref(), Some("champion"));
    }

    #[test]
    fn arena_control_fraction_survives_catalog_join_rating_and_snapshot() {
        // Shortened control sample. The catalog is test-local only.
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
        // Same ID filter and name join as the product GET. Neither the stats
        // fields nor the envelope provenance are recalculated.
        rows.retain_mut(|row| {
            let Some(name) = row["id"].as_i64().and_then(|id| names.get(&id)) else {
                return false;
            };
            row["name"] = json!(name);
            true
        });
        assert_eq!(joined, expected);
        let index = TierIndex::from_envelopes(&joined, &Value::Null, 266, Mode::Arena);
        let rating = index.rating(310, now).unwrap();
        assert_eq!(rating.status, RatingStatus::Available);
        assert_eq!(rating.label.as_deref(), Some("S"));
        assert_eq!(rating.tier_id, Some(1));
        // Parsed source value instead of a literal (serde_json without `float_roundtrip`).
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
                recognition: None,
            })
            .unwrap();
        assert!(state.apply(Observation {
            generation,
            sequence: 1,
            now_ms: 0,
            game_foreground: true,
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
                source["mode"] = json!(mode.name());
                source["sourceUrl"] =
                    json!(selection::source_url(mode, champion_scope.then_some(240)));
            }
            let index = TierIndex::from_envelopes(&champion, &general, 240, mode);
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
            let index = TierIndex::from_envelopes(&champion, &general, 266, Mode::Arena);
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
            let index = TierIndex::from_envelopes(&champion, &general, 266, Mode::Arena);
            assert!(index.champion.contains_key(&310));
            assert!(index.rating(310, now).is_none());
        }
        let mut missing_rate = body.clone();
        missing_rate["data"][0]["data"]["augments"]["310"] = json!({"tier":1});
        let champion =
            crate::augment_provider::normalize_sample(&missing_rate, 266, "arena", now).unwrap();
        let index = TierIndex::from_envelopes(&champion, &general, 266, Mode::Arena);
        let rating = index.rating(310, now).unwrap();
        assert_eq!(rating.label.as_deref(), Some("S"));
        assert_eq!(rating.tier_id, Some(1));
        assert!(rating.pick_rate.is_none());
        assert_eq!(rating.scope.as_deref(), Some("champion"));

        let mut missing_id = body.clone();
        missing_id["data"][0]["data"]["augments"] = json!({"311":{"tier":1,"pick_rate":0.4}});
        let champion =
            crate::augment_provider::normalize_sample(&missing_id, 266, "arena", now).unwrap();
        let index = TierIndex::from_envelopes(&champion, &general, 266, Mode::Arena);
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
                source["mode"] = json!(mode.name());
                let index = TierIndex::from_envelopes(&source, &Value::Null, 240, mode);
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
                        recognition: None,
                    })
                    .unwrap();
                state.apply(Observation {
                    generation: active.generation,
                    sequence: 1,
                    now_ms: 0,
                    game_foreground: true,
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
        assert!(index.comparison(41, now).is_none());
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
            .commit_tiers(&active, update(&[], &[json!({"id":41,"tier":"A"})]), true)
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
                update(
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
                TierIndex::from_envelopes(&wrong, &Value::Null, 240, Mode::Arena)
                    .rating(41, 0)
                    .is_none()
            );
            // Rejected, not empty: a refresh keeps the ratings it had.
            assert!(TierIndex::scope(&wrong, "champion", 240, Mode::Arena).is_none());
        }
        assert!(
            update_for_patch(&source, &Value::Null, 240, Mode::Arena, "16.19")
                .champion
                .is_none()
        );
        assert!(
            update_for_patch(&source, &Value::Null, 240, Mode::Arena, "16.20")
                .champion
                .is_some_and(|ratings| ratings.contains_key(&41))
        );
        let mut old = source.clone();
        old["sourceGeneratedAtUnixSeconds"] = json!(100);
        old["retrievedAtUnixSeconds"] = json!(100);
        old["evaluatedAtUnixSeconds"] = json!(100);
        old["ttlSeconds"] = json!(50);
        let index = TierIndex::from_envelopes(&old, &Value::Null, 240, Mode::Arena);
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

    #[tokio::test]
    async fn no_capture_thread_without_a_session_and_none_after_a_failed_start() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let overlay = app.backend().augment_overlay;
        let context = json!({"queueId": 1700, "mapId": 30, "sessionKey": "s1"});
        // Opt-in off: a live tick of an Arena game wakes nothing.
        app.backend().state.set_overlay_control(true);
        on_live(
            &app,
            "CHERRY",
            "Kled",
            "game_character_displayname_Kled",
            &context,
        );
        crate::host::fake::settle().await;
        assert_eq!(overlay.observer.claims(), 0, "opt-in off");
        // Opt-in on, but the session cannot start (no LCU): still no thread.
        overlay.enabled.store(true, Ordering::Release);
        on_live(
            &app,
            "CHERRY",
            "Kled",
            "game_character_displayname_Kled",
            &context,
        );
        crate::host::fake::settle().await;
        assert!(overlay.active().is_none(), "the start failed");
        assert_eq!(overlay.observer.claims(), 0, "a failed start wakes nothing");
        assert!(!overlay.observer.running());
        assert!(!observer_wanted(&app, overlay));
        // Not a augment mode: nothing either.
        on_live(&app, "CLASSIC", "Ahri", "", &json!({"queueId": 420}));
        assert_eq!(overlay.observer.claims(), 0);
    }

    #[tokio::test]
    async fn the_capture_thread_follows_the_session_stops_and_wakes_again() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let overlay = app.backend().augment_overlay;
        app.backend().state.set_overlay_control(true);
        overlay.enabled.store(true, Ordering::Release);
        assert!(
            !observer_wanted(&app, overlay),
            "no session, nothing wanted"
        );
        *overlay.active.lock_recover() = Some(active(TierIndex::default()));
        assert!(observer_wanted(&app, overlay), "positive control");
        wake_observer(&app);
        wake_observer(&app);
        assert_eq!(overlay.observer.claims(), 1, "single flight");
        // Opt-in off (the Augments switch) ends the session and the thread.
        set_augment_overlay_enabled(&app, overlay, false);
        assert!(!observer_wanted(&app, overlay));
        overlay.observer.wait_idle();
        // Quick re-activation: a new session wakes a new thread.
        overlay.enabled.store(true, Ordering::Release);
        *overlay.active.lock_recover() = Some(active(TierIndex::default()));
        wake_observer(&app);
        assert_eq!(overlay.observer.claims(), 2, "woken again");
        // Master off ends it too.
        app.backend().state.set_overlay_control(false);
        assert!(!observer_wanted(&app, overlay));
        overlay.observer.wait_idle();
        overlay.stop();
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
            effects: Arc::new(HashMap::new()),
            catalog_patch: "16.20".into(),
            tiers: Some(Arc::new(tiers)),
            cancelled: Arc::new(AtomicBool::new(false)),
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
                    &HashMap::new(),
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
                recognition: None,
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
