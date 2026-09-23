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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const EVENT: &str = "augment-selection";
/// 4 Hz hält die 1,2-s-Evidenzfrist der Zustandsmaschine sicher frisch.
const TICK: Duration = Duration::from_millis(250);
const IDLE: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(1);
const START_BACKOFF: Duration = Duration::from_secs(15);
/// Ein einzelner Fehlframe (Hover, Glanzeffekt) blendet nichts aus.
const MISSES_BEFORE_HIDE: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionKey {
    game_mode: String,
    champion: String,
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
    /// Englische Namen je ID — Schlüssel der Tierlisten.
    english: Arc<HashMap<i64, String>>,
    tiers: Option<Arc<TierIndex>>,
}

#[derive(Default)]
struct TierIndex {
    champion: HashMap<String, String>,
    general: HashMap<String, String>,
}

impl TierIndex {
    fn from_lists(champion: &[Value], general: &[Value]) -> Self {
        let index = |list: &[Value]| {
            list.iter()
                .filter_map(|entry| {
                    let name = entry["name"].as_str()?;
                    let tier = entry["tier"].as_str().filter(|tier| !tier.is_empty())?;
                    Some((vision::tier_key(name), tier.to_string()))
                })
                .collect()
        };
        Self {
            champion: index(champion),
            general: index(general),
        }
    }

    /// Champion-Tier zuerst. Die allgemeine Modusliste gilt nur, wenn die
    /// Champion-Seite das Augment nicht führt; das Overlay zeigt den Unterschied.
    fn rating(&self, english_name: &str) -> Option<(&str, &'static str)> {
        let key = vision::tier_key(english_name);
        self.champion
            .get(&key)
            .map(|tier| (tier.as_str(), "champion"))
            .or_else(|| {
                self.general
                    .get(&key)
                    .map(|tier| (tier.as_str(), "base-only"))
            })
    }
}

pub struct AugmentOverlay {
    epoch: Instant,
    enabled: AtomicBool,
    selection: Mutex<SelectionState>,
    active: Mutex<Option<Active>>,
    starting: Mutex<Option<SessionKey>>,
    failed: Mutex<Option<(SessionKey, Instant)>>,
}

impl Default for AugmentOverlay {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            enabled: AtomicBool::new(false),
            selection: Mutex::new(SelectionState::default()),
            active: Mutex::new(None),
            starting: Mutex::new(None),
            failed: Mutex::new(None),
        }
    }
}

impl AugmentOverlay {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn active(&self) -> Option<Active> {
        self.active.lock_recover().clone()
    }

    fn snapshot(&self) -> Value {
        let now = self.now_ms();
        serde_json::to_value(self.selection.lock_recover().snapshot(now)).unwrap_or(Value::Null)
    }

    /// Beobachtung anwenden, bekannte Tiers nachtragen, neuen Snapshot liefern.
    fn observe(
        &self,
        active: &Active,
        sequence: u64,
        foreground: bool,
        evidence: Evidence,
    ) -> Option<Value> {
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
        rate(&mut state, active, now);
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
    let mut changed = false;
    for choice in state.snapshot(now).choices {
        if choice.rating.is_some() {
            continue;
        }
        let Some(name) = choice
            .key
            .parse::<i64>()
            .ok()
            .and_then(|id| active.english.get(&id))
        else {
            continue;
        };
        let Some((tier, scope)) = tiers.rating(name) else {
            continue;
        };
        let rating = Rating {
            status: RatingStatus::Available,
            label: Some(tier.to_string()),
            scale: Some("S-D".into()),
            provider: Some("blitz.gg".into()),
            champion_id: Some(active.champion_id),
            mode: Some(active.mode),
            source_patch: None,
            scope: Some(scope.into()),
        };
        changed |= state.apply_rating(&ticket, choice.slot, rating, now);
    }
    changed
}

fn augment_mode(game_mode: &str) -> Option<Mode> {
    match game_mode {
        "CHERRY" => Some(Mode::Arena),
        "KIWI" => Some(Mode::Mayhem),
        _ => None,
    }
}

/// Live-Client-Tick (1 Hz): startet die Sitzung einmal pro Partie und Champion.
pub(crate) fn on_live(app: &AppHandle, game_mode: &str, champion: &str, raw_champion: &str) {
    let overlay = app.state::<AugmentOverlay>();
    let Some(mode) = augment_mode(game_mode) else {
        if overlay.active.lock_recover().is_some() {
            on_game_end(app);
        }
        return;
    };
    if !overlay.enabled.load(Ordering::Relaxed) {
        return;
    }
    let key = SessionKey {
        game_mode: game_mode.into(),
        champion: champion.into(),
    };
    if overlay
        .active
        .lock_recover()
        .as_ref()
        .is_some_and(|active| active.key == key)
    {
        return;
    }
    if overlay
        .failed
        .lock_recover()
        .as_ref()
        .is_some_and(|(failed, at)| *failed == key && at.elapsed() < START_BACKOFF)
    {
        return;
    }
    {
        let mut starting = overlay.starting.lock_recover();
        if starting.as_ref() == Some(&key) {
            return;
        }
        *starting = Some(key.clone());
    }
    let app = app.clone();
    let raw = raw_champion.to_string();
    tauri::async_runtime::spawn(async move {
        let result = begin(&app, &key, mode, &raw).await;
        let overlay = app.state::<AugmentOverlay>();
        {
            let mut starting = overlay.starting.lock_recover();
            if starting.as_ref() == Some(&key) {
                *starting = None;
            }
        }
        if let Err(error) = result {
            *overlay.failed.lock_recover() = Some((key, Instant::now()));
            tracing::warn!("Augment-Badges nicht gestartet: {error}");
        }
    });
}

/// Partie vorbei oder kein Augment-Modus mehr: Sitzung schließen, Badges weg.
pub(crate) fn on_game_end(app: &AppHandle) {
    let overlay = app.state::<AugmentOverlay>();
    *overlay.starting.lock_recover() = None;
    if overlay.active.lock_recover().take().is_none() {
        return;
    }
    let snapshot = {
        let now = overlay.now_ms();
        let mut state = overlay.selection.lock_recover();
        state.finish_session();
        serde_json::to_value(state.snapshot(now)).ok()
    };
    if let Some(snapshot) = snapshot {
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

async fn begin(app: &AppHandle, key: &SessionKey, mode: Mode, raw: &str) -> Result<(), String> {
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
    let localized = crate::augment_catalog::entries(locale.as_deref())
        .await
        .ok_or("Augment-Katalog nicht erreichbar")?;
    let english = crate::augment_catalog::entries(None)
        .await
        .ok_or("Englischer Augment-Katalog nicht erreichbar")?;
    let arena = mode == Mode::Arena;
    let names = vision::catalog_for_mode(
        localized.iter().map(|entry| (entry.id, entry.name.clone())),
        arena,
    );
    let english: HashMap<i64, String> = english
        .iter()
        .filter(|entry| vision::augment_in_mode(entry.id, arena))
        .map(|entry| (entry.id, entry.name.clone()))
        .collect();

    let overlay = app.state::<AugmentOverlay>();
    // Partie inzwischen vorbei oder Champion gewechselt: nichts festschreiben.
    if overlay.starting.lock_recover().as_ref() != Some(key) {
        return Ok(());
    }
    let game_id = flow["gameData"]["gameId"].as_i64().unwrap_or(0);
    let generation = overlay
        .selection
        .lock_recover()
        .begin_session(Session {
            id: format!("{game_id}:{champion_id}"),
            champion_id,
            champion_name,
            queue_id,
            mode,
            mode_variant: "standard".into(),
            game_patch: None,
        })
        .map_err(str::to_string)?;
    *overlay.active.lock_recover() = Some(Active {
        key: key.clone(),
        generation,
        mode,
        champion_id,
        ocr_language: locale.map(|tag| tag.replace('_', "-")),
        names: Arc::new(names),
        english: Arc::new(english),
        tiers: None,
    });
    let _ = app.emit(EVENT, overlay.snapshot());

    let tiers = load_tiers(app, champion_id, mode).await;
    let current = {
        let mut active = overlay.active.lock_recover();
        let Some(current) = active.as_mut().filter(|a| a.generation == generation) else {
            return Ok(());
        };
        current.tiers = Some(Arc::new(tiers));
        current.clone()
    };
    let snapshot = {
        let now = overlay.now_ms();
        let mut state = overlay.selection.lock_recover();
        rate(&mut state, &current, now)
            .then(|| serde_json::to_value(state.snapshot(now)).ok())
            .flatten()
    };
    if let Some(snapshot) = snapshot {
        let _ = app.emit(EVENT, snapshot);
    }
    Ok(())
}

async fn load_tiers(app: &AppHandle, champion_id: i64, mode: Mode) -> TierIndex {
    let (page, pool) = match mode {
        Mode::Arena => ("arena", "arena"),
        Mode::Mayhem => ("mayhem", "aram"),
    };
    let champion = crate::augment_provider::champion_tiers(app, champion_id, page, None)
        .await
        .ok()
        .and_then(|envelope| envelope["augments"].as_array().cloned())
        .unwrap_or_default();
    let general = app.state::<crate::mayhem::MayhemTiers>().pool(pool).await;
    TierIndex::from_lists(&champion, &general)
}

#[tauri::command]
pub fn get_augment_selection_snapshot(overlay: State<'_, AugmentOverlay>) -> Value {
    overlay.snapshot()
}

/// Spiegel des Frontend-Schalters „Augments“; ohne ihn wird nichts aufgenommen.
#[tauri::command]
pub fn set_augment_overlay_enabled(overlay: State<'_, AugmentOverlay>, enabled: bool) {
    overlay.enabled.store(enabled, Ordering::Relaxed);
}

// ─── Beobachtungsthread ──────────────────────────────────────────────────────

struct Vision {
    window: GameWindow,
    geometry: WindowGeometry,
    /// Kartenbereich in Aufnahmepixeln (nur dieser Teil wird kopiert).
    roi: Rect,
    /// Clientbereich relativ zum Aufnahmerahmen.
    client_offset: (i32, i32),
    language: Option<String>,
    capture: Capture,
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
        Ok(Self {
            window,
            geometry,
            roi,
            client_offset: (
                geometry.client.x - geometry.frame.x,
                geometry.client.y - geometry.frame.y,
            ),
            language,
            capture,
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

#[derive(Default)]
struct CardTrack {
    /// Namensband im letzten Tick — Stabilitätsprüfung vor der OCR.
    last: Option<Vec<u8>>,
    /// Namensband zur letzten gelesenen OCR.
    read: Option<Vec<u8>>,
    identity: Option<CatalogName>,
}

#[derive(Default)]
struct Tracker {
    generation: u64,
    sequence: u64,
    rects: Vec<Rect>,
    cards: [CardTrack; 3],
    misses: u32,
    visible: bool,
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
        self.cards = Default::default();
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
        let Some(active) = active.filter(|_| overlay.enabled.load(Ordering::Relaxed)) else {
            vision = None;
            if let Some(active) = overlay.active() {
                hide(&app, &overlay, &active, &mut tracker, "observation_stopped");
            }
            std::thread::sleep(IDLE);
            continue;
        };
        if tracker.generation != active.generation {
            tracker = Tracker::new(active.generation);
        }
        match tick(&app, &overlay, &active, &mut vision, &mut tracker) {
            Ok(()) => last_error = None,
            Err(error) => {
                vision = None;
                hide(&app, &overlay, &active, &mut tracker, "capture_unavailable");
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
    reason: &str,
) {
    if !tracker.visible {
        return;
    }
    tracker.visible = false;
    tracker.reset_cards();
    let sequence = tracker.next_sequence();
    let evidence = Evidence::Unknown {
        reason: reason.into(),
    };
    if let Some(snapshot) = overlay.observe(active, sequence, false, evidence) {
        let _ = app.emit(EVENT, snapshot);
    }
}

fn tick(
    app: &AppHandle,
    overlay: &AugmentOverlay,
    active: &Active,
    vision_slot: &mut Option<Vision>,
    tracker: &mut Tracker,
) -> Result<(), String> {
    let window = capture::find_game()?;
    if !capture::is_foreground(window) {
        hide(app, overlay, active, tracker, "game_not_foreground");
        return Ok(());
    }
    let geometry = capture::geometry(window)?;
    if !vision_slot
        .as_ref()
        .is_some_and(|v| v.matches(window, geometry, &active.ocr_language))
    {
        *vision_slot = None;
        *vision_slot = Some(Vision::start(
            window,
            geometry,
            active.ocr_language.clone(),
        )?);
        tracker.reset_cards();
    }
    let Some(view) = vision_slot.as_ref() else {
        return Ok(());
    };
    let Some(pixels) = view.capture.latest(view.roi)? else {
        return Ok(());
    };
    let (width, height) = (view.roi.width as usize, view.roi.height as usize);
    let rects = vision::card_frames(
        &pixels,
        width,
        height,
        width * 4,
        geometry.client.height as usize,
    );
    if rects.len() != 3 {
        tracker.misses += 1;
        if tracker.misses >= MISSES_BEFORE_HIDE {
            hide(app, overlay, active, tracker, "cards_not_visible");
        }
        return Ok(());
    }
    tracker.misses = 0;
    if !vision::same_layout(&tracker.rects, &rects) {
        tracker.reset_cards();
    }
    for (card, rect) in tracker.cards.iter_mut().zip(&rects) {
        let signature = vision::title_signature(&pixels, width, height, *rect);
        let changed = match (&card.read, &signature) {
            (Some(read), Some(now)) => vision::signature_changed(read, now),
            _ => true,
        };
        let stable = matches!(
            (&card.last, &signature),
            (Some(last), Some(now)) if !vision::signature_changed(last, now)
        );
        // Erst lesen, wenn sich das Band beruhigt hat (Reroll-/Hover-Animation);
        // bis dahin bleibt die letzte Identität stehen. Ein OCR-Fehler wird im
        // nächsten Tick erneut versucht.
        if changed && stable {
            if let Ok(identity) =
                read_title(&view.ocr, &pixels, width, height, *rect, &active.names)
            {
                card.identity = identity;
                card.read = signature.clone();
            }
        }
        card.last = signature;
    }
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
    if let Some(snapshot) = overlay.observe(active, sequence, true, evidence) {
        tracker.visible = true;
        let _ = app.emit(EVENT, snapshot);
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
) -> Result<Option<CatalogName>, String> {
    let title = vision::title_rect(card);
    let scale = vision::title_scale(title);
    let bytes = vision::crop_bgra(pixels, width, height, title, scale)
        .ok_or("Namensband außerhalb des Ausschnitts")?;
    let lines = ocr.lines(
        &bytes,
        title.width * scale as u32,
        title.height * scale as u32,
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
        action_kind: ActionKind::New,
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

    #[test]
    fn champion_tier_wins_and_general_list_only_fills_gaps() {
        let index = TierIndex::from_lists(
            &[
                json!({"name": "It's Critical", "tier": "S"}),
                json!({"name": "No Tier"}),
            ],
            &[
                json!({"name": "Its Critical", "tier": "C"}),
                json!({"name": "Goliath", "tier": "B"}),
            ],
        );
        assert_eq!(index.rating("It's Critical"), Some(("S", "champion")));
        assert_eq!(index.rating("Goliath"), Some(("B", "base-only")));
        assert_eq!(index.rating("No Tier"), None);
        assert_eq!(index.rating("Unknown"), None);
    }

    #[test]
    fn only_recorded_augment_game_modes_start_a_session() {
        assert_eq!(augment_mode("CHERRY"), Some(Mode::Arena));
        assert_eq!(augment_mode("KIWI"), Some(Mode::Mayhem));
        assert_eq!(augment_mode("ARAM"), None);
        assert_eq!(augment_mode("CLASSIC"), None);
    }

    fn active(tiers: TierIndex) -> Active {
        Active {
            key: SessionKey {
                game_mode: "CHERRY".into(),
                champion: "Kled".into(),
            },
            generation: 1,
            mode: Mode::Arena,
            champion_id: 240,
            ocr_language: None,
            names: Arc::new(vec![]),
            english: Arc::new(HashMap::from([
                (41, "Goliath".to_string()),
                (52, "Lightning Strikes".to_string()),
            ])),
            tiers: Some(Arc::new(tiers)),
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
                queue_id: 1740,
                mode: Mode::Arena,
                mode_variant: "standard".into(),
                game_patch: None,
            })
            .unwrap();
        state
    }

    #[test]
    fn recognized_cards_get_tiers_and_unknown_cards_stay_unrated() {
        let active = active(TierIndex::from_lists(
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
        assert_eq!(ratings[1], Some(("C".into(), "base-only".into())));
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
        let active = active(TierIndex::from_lists(
            &[json!({"name": "Goliath", "tier": "A"})],
            &[],
        ));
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
