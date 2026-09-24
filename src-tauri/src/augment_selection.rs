//! Reiner Auswahlzustand. Nur der Sitzungs-Adapter darf eine neue Generation
//! beginnen; Bild- und Providerantworten dürfen niemals selbst die Partie wechseln.
use serde::{Deserialize, Serialize};

pub const EVIDENCE_TTL_MS: u64 = 1_200;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Mayhem,
    Arena,
}

impl Mode {
    pub fn from_queue(queue: i64, game_mode: &str) -> Option<Self> {
        match (queue, game_mode) {
            (2400 | 3270, "KIWI" | "ARAM") => Some(Self::Mayhem),
            // Die Queue belegt Arena, aber keine optionale Spieler-Variante.
            (1700 | 1710 | 1740, "CHERRY") => Some(Self::Arena),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    PendingVisible,
    PendingHidden,
    Resolved,
    Unknown,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DialogVisibility {
    Visible,
    Hidden,
    Unknown,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    New,
    Upgrade,
    Replace,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub champion_id: i64,
    pub champion_name: String,
    pub queue_id: i64,
    pub mode: Mode,
    pub mode_variant: Option<String>,
    pub game_patch: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}
impl Rect {
    fn inside(&self, width: u32, height: u32) -> bool {
        self.x >= 0
            && self.y >= 0
            && self.width > 0
            && self.height > 0
            && i64::from(self.x) + i64::from(self.width) <= i64::from(width)
            && i64::from(self.y) + i64::from(self.height) <= i64::from(height)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub slot: u8,
    pub key: String,
    pub raw_source_key: Option<String>,
    pub localized_name: String,
    pub rarity: Option<String>,
    pub action_kind: ActionKind,
    pub current_level: Option<u8>,
    pub offered_level: Option<u8>,
    pub card_rect_px: Option<Rect>,
    pub identity_confidence: f32,
    pub rating: Option<Rating>,
}
impl Choice {
    fn same_identity(&self, other: &Self) -> bool {
        self.slot == other.slot
            && self.key == other.key
            && self.raw_source_key == other.raw_source_key
            && self.rarity == other.rarity
            && self.action_kind == other.action_kind
            && self.current_level == other.current_level
            && self.offered_level == other.offered_level
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RatingStatus {
    Loading,
    Available,
    Unavailable,
    Stale,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    pub status: RatingStatus,
    pub label: Option<String>,
    pub scale: Option<String>,
    pub provider: Option<String>,
    pub champion_id: Option<i64>,
    pub mode: Option<Mode>,
    pub source_patch: Option<String>,
    pub scope: Option<String>,
    pub applicability: Option<String>,
    pub mode_variant: Option<String>,
    pub source_variant: Option<String>,
    pub region: Option<String>,
    pub source_url: Option<String>,
    pub data_version: Option<String>,
    pub evaluated_at_unix_seconds: Option<u64>,
    pub ttl_seconds: Option<u64>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    pub capture_width_px: u32,
    pub capture_height_px: u32,
    pub game_client_rect_px: Rect,
    /// Kartenrechtecke beziehen sich ausschließlich auf diesen Capture-Raum.
    pub coordinate_space: String,
    pub scale_milli: u32,
}
impl Geometry {
    fn valid(&self) -> bool {
        (1..=16384).contains(&self.capture_width_px)
            && (1..=16384).contains(&self.capture_height_px)
            && self.game_client_rect_px.width > 0
            && self.game_client_rect_px.height > 0
            && self.coordinate_space == "capture_px"
            && (250..=8000).contains(&self.scale_milli)
    }
}
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema_version: u16,
    pub generation: u64,
    pub revision: u64,
    pub match_session_id: Option<String>,
    pub offer_id: Option<String>,
    pub offer_revision: u64,
    pub rating_revision: u64,
    pub mode: Option<Mode>,
    pub queue_id: Option<i64>,
    pub mode_variant: Option<String>,
    pub champion_id: Option<i64>,
    pub champion_name: Option<String>,
    pub game_patch: Option<String>,
    pub phase: Phase,
    pub dialog_visibility: DialogVisibility,
    pub observation_sequence: u64,
    pub freshness_age_ms: Option<u64>,
    pub visibility_age_ms: Option<u64>,
    pub identity_age_ms: Option<u64>,
    pub evidence_ttl_ms: u64,
    pub game_foreground: bool,
    pub game_minimized: bool,
    pub geometry: Option<Geometry>,
    pub choices: Vec<Choice>,
    pub uncertainty_reason: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Evidence {
    Visible {
        choices: Vec<Choice>,
        geometry: Geometry,
    },
    /// Dies verlangt frische Bestätigung derselben offenen Gelegenheit UND
    /// unveränderter Optionen, nicht nur ein Bild des Einklappbuttons.
    Hidden {
        offer_id: String,
        unchanged_options: bool,
    },
    /// Verdeckte Karten/Alt-Tab sind keine gewählte Option. Die letzte
    /// Auswahl bleibt erhalten, aber ohne sichtbare/frische Kartenbehauptung.
    Obscured {
        reason: String,
    },
    Resolved {
        reason: String,
    },
    Unknown {
        reason: String,
    },
}
#[derive(Clone, Debug)]
pub struct Observation {
    pub generation: u64,
    pub sequence: u64,
    pub now_ms: u64,
    pub game_foreground: bool,
    pub game_minimized: bool,
    pub evidence: Evidence,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RatingTicket {
    pub generation: u64,
    pub session_id: String,
    pub champion_id: i64,
    pub mode: Mode,
    pub queue_id: i64,
    pub game_patch: Option<String>,
    pub mode_variant: Option<String>,
    pub offer_id: String,
    pub offer_revision: u64,
}

pub struct SelectionState {
    session: Option<Session>,
    phase: Phase,
    generation: u64,
    revision: u64,
    offer_counter: u64,
    offer_id: Option<String>,
    offer_revision: u64,
    rating_revision: u64,
    choices: Vec<Choice>,
    geometry: Option<Geometry>,
    sequence: u64,
    last_observation_ms: Option<u64>,
    open_ms: Option<u64>,
    visible_ms: Option<u64>,
    identity_ms: Option<u64>,
    foreground: bool,
    minimized: bool,
    reason: Option<String>,
}
impl Default for SelectionState {
    fn default() -> Self {
        Self {
            session: None,
            phase: Phase::Idle,
            generation: 0,
            revision: 0,
            offer_counter: 0,
            offer_id: None,
            offer_revision: 0,
            rating_revision: 0,
            choices: vec![],
            geometry: None,
            sequence: 0,
            last_observation_ms: None,
            open_ms: None,
            visible_ms: None,
            identity_ms: None,
            foreground: false,
            minimized: false,
            reason: None,
        }
    }
}
impl SelectionState {
    pub fn begin_session(&mut self, session: Session) -> Result<u64, &'static str> {
        let valid_mode = match session.mode {
            Mode::Mayhem => matches!(session.queue_id, 2400 | 3270),
            Mode::Arena => matches!(session.queue_id, 1700 | 1710 | 1740),
        };
        if session.id.is_empty() || session.champion_id <= 0 || !valid_mode {
            return Err("Invalid session");
        }
        if self.session.as_ref() == Some(&session) {
            return Ok(self.generation);
        }
        self.invalidate(Phase::Idle, None);
        self.session = Some(session);
        self.generation += 1;
        self.sequence = 0;
        self.last_observation_ms = None;
        Ok(self.generation)
    }
    pub fn finish_session(&mut self) {
        self.invalidate(Phase::Idle, None);
        self.session = None;
        self.generation += 1;
        self.sequence = 0;
        self.last_observation_ms = None;
    }
    fn open(&self) -> bool {
        matches!(self.phase, Phase::PendingVisible | Phase::PendingHidden)
    }
    fn fresh(&self, now: u64) -> bool {
        self.open_ms
            .is_some_and(|at| now.checked_sub(at).is_some_and(|age| age < EVIDENCE_TTL_MS))
    }
    fn invalidate(&mut self, phase: Phase, reason: Option<String>) {
        self.phase = phase;
        self.reason = reason;
        self.offer_id = None;
        self.choices.clear();
        self.geometry = None;
        self.open_ms = None;
        self.visible_ms = None;
        self.identity_ms = None;
        self.foreground = false;
        self.minimized = false;
        self.revision += 1;
    }
    fn obscure(&mut self, reason: String) {
        if self.offer_id.is_none() {
            self.invalidate(Phase::Unknown, Some(reason));
            return;
        }
        self.phase = Phase::PendingHidden;
        self.reason = Some(reason);
        self.geometry = None;
        self.foreground = false;
        for choice in &mut self.choices {
            choice.card_rect_px = None;
        }
        self.revision += 1;
    }
    pub fn watchdog(&mut self, now: u64) -> bool {
        if self.open() && !self.fresh(now) && self.reason.as_deref() != Some("evidence_expired") {
            self.obscure("evidence_expired".into());
            true
        } else {
            false
        }
    }
    pub fn apply(&mut self, observation: Observation) -> bool {
        if self.session.is_none()
            || observation.generation != self.generation
            || observation.sequence <= self.sequence
            || self
                .last_observation_ms
                .is_some_and(|at| observation.now_ms < at)
        {
            return false;
        }
        self.watchdog(observation.now_ms);
        self.sequence = observation.sequence;
        self.last_observation_ms = Some(observation.now_ms);
        match observation.evidence {
            Evidence::Visible {
                mut choices,
                geometry,
            } => {
                let valid = geometry.valid()
                    && choices.len() == 3
                    && choices.iter().enumerate().all(|(i, c)| {
                        c.slot == i as u8
                            && !c.localized_name.is_empty()
                            && c.identity_confidence.is_finite()
                            && (0.0..=1.0).contains(&c.identity_confidence)
                            && c.card_rect_px.as_ref().is_some_and(|r| {
                                r.inside(geometry.capture_width_px, geometry.capture_height_px)
                            })
                    })
                    && choices.windows(2).all(|pair| {
                        let a = pair[0].card_rect_px.as_ref().expect("validated");
                        let b = pair[1].card_rect_px.as_ref().expect("validated");
                        i64::from(a.x) + i64::from(a.width) <= i64::from(b.x)
                    });
                if !valid {
                    self.invalidate(Phase::Unknown, Some("invalid_cards_or_geometry".into()));
                    return true;
                }
                let new_offer = self.offer_id.is_none();
                let changed = new_offer
                    || self
                        .choices
                        .iter()
                        .zip(&choices)
                        .any(|(a, b)| !a.same_identity(b));
                if new_offer {
                    self.offer_counter += 1;
                    self.offer_id = Some(format!("{}:{}", self.generation, self.offer_counter));
                }
                // Bewertungen kommen nur über einen geprüften Provider-Ticket-Pfad.
                for c in &mut choices {
                    c.rating = if !new_offer && !c.key.is_empty() && c.identity_confidence >= 0.99 {
                        self.choices
                            .get(c.slot as usize)
                            .filter(|old| old.same_identity(c))
                            .and_then(|old| old.rating.clone())
                    } else {
                        None
                    };
                }
                if changed {
                    self.offer_revision += 1;
                    self.rating_revision += 1;
                }
                self.choices = choices;
                self.geometry = Some(geometry);
                self.phase = Phase::PendingVisible;
                self.open_ms = Some(observation.now_ms);
                self.visible_ms = Some(observation.now_ms);
                self.identity_ms = Some(observation.now_ms);
            }
            Evidence::Hidden {
                offer_id,
                unchanged_options,
            } => {
                if !self.open()
                    || !unchanged_options
                    || self.offer_id.as_deref() != Some(offer_id.as_str())
                {
                    self.invalidate(Phase::Unknown, Some("hidden_offer_unconfirmed".into()));
                    return true;
                }
                self.phase = Phase::PendingHidden;
                self.geometry = None;
                for c in &mut self.choices {
                    c.card_rect_px = None;
                }
                self.open_ms = Some(observation.now_ms);
            }
            Evidence::Obscured { reason } => {
                self.obscure(reason);
                return true;
            }
            Evidence::Resolved { reason } => {
                self.invalidate(Phase::Resolved, Some(reason));
                return true;
            }
            Evidence::Unknown { reason } => {
                self.invalidate(Phase::Unknown, Some(reason));
                return true;
            }
        }
        self.foreground = observation.game_foreground;
        self.minimized = observation.game_minimized;
        self.reason = None;
        self.revision += 1;
        true
    }
    pub fn snapshot(&mut self, now: u64) -> Snapshot {
        self.watchdog(now);
        let age = |at: Option<u64>| at.and_then(|at| now.checked_sub(at));
        Snapshot {
            schema_version: 1,
            generation: self.generation,
            revision: self.revision,
            match_session_id: self.session.as_ref().map(|s| s.id.clone()),
            offer_id: self.offer_id.clone(),
            offer_revision: self.offer_revision,
            rating_revision: self.rating_revision,
            mode: self.session.as_ref().map(|s| s.mode),
            queue_id: self.session.as_ref().map(|s| s.queue_id),
            mode_variant: self.session.as_ref().and_then(|s| s.mode_variant.clone()),
            champion_id: self.session.as_ref().map(|s| s.champion_id),
            champion_name: self.session.as_ref().map(|s| s.champion_name.clone()),
            game_patch: self.session.as_ref().and_then(|s| s.game_patch.clone()),
            phase: self.phase,
            dialog_visibility: match self.phase {
                Phase::PendingVisible => DialogVisibility::Visible,
                Phase::PendingHidden if self.reason.is_none() => DialogVisibility::Hidden,
                Phase::PendingHidden => DialogVisibility::Unknown,
                _ => DialogVisibility::Unknown,
            },
            observation_sequence: self.sequence,
            freshness_age_ms: age(self.open_ms),
            visibility_age_ms: age(self.visible_ms),
            identity_age_ms: age(self.identity_ms),
            evidence_ttl_ms: EVIDENCE_TTL_MS,
            game_foreground: self.foreground,
            game_minimized: self.minimized,
            geometry: self.geometry.clone(),
            choices: self.choices.clone(),
            uncertainty_reason: self.reason.clone(),
        }
    }
    pub fn rating_ticket(&mut self, now: u64) -> Option<RatingTicket> {
        self.watchdog(now);
        if !self.open() || !self.fresh(now) {
            return None;
        }
        let session = self.session.as_ref()?;
        Some(RatingTicket {
            generation: self.generation,
            session_id: session.id.clone(),
            champion_id: session.champion_id,
            mode: session.mode,
            queue_id: session.queue_id,
            game_patch: session.game_patch.clone(),
            mode_variant: session.mode_variant.clone(),
            offer_id: self.offer_id.clone()?,
            offer_revision: self.offer_revision,
        })
    }
    pub fn apply_rating(
        &mut self,
        ticket: &RatingTicket,
        slot: u8,
        mut rating: Rating,
        now: u64,
    ) -> bool {
        if self.rating_ticket(now).as_ref() != Some(ticket)
            || (rating.scope.as_deref() == Some("champion")
                && rating.champion_id != Some(ticket.champion_id))
            || (rating.scope.as_deref() == Some("mode") && rating.champion_id.is_some())
            || rating.mode_variant != ticket.mode_variant
            || rating.source_variant != ticket.mode_variant
            || (ticket.mode_variant.is_none()
                && !(matches!(
                    (ticket.mode, ticket.queue_id),
                    (Mode::Arena, 1700 | 1710) | (Mode::Mayhem, 2400)
                ) && rating.scope.as_deref() == Some("mode")
                    && rating.source_variant.is_none()))
            || rating.mode != Some(ticket.mode)
            || (rating.source_patch.is_some()
                && ticket.game_patch.is_some()
                && rating.source_patch != ticket.game_patch)
        {
            return false;
        }
        if rating.status == RatingStatus::Available
            && (rating.label.as_deref().is_none_or(str::is_empty)
                || rating.scale.as_deref().is_none_or(str::is_empty)
                || rating.provider.as_deref().is_none_or(str::is_empty)
                || !matches!(rating.label.as_deref(), Some("S" | "A" | "B" | "C" | "D"))
                || !matches!(rating.scope.as_deref(), Some("champion" | "mode")))
        {
            return false;
        }
        if rating.status == RatingStatus::Available
            && self
                .choices
                .iter()
                .filter_map(|c| c.rating.as_ref())
                .any(|r| {
                    r.status == RatingStatus::Available
                        && (r.provider != rating.provider || r.scale != rating.scale)
                })
        {
            return false;
        }
        let Some(choice) = self.choices.get_mut(slot as usize) else {
            return false;
        };
        if choice.key.is_empty() || choice.identity_confidence < 0.99 {
            return false;
        }
        if matches!(
            choice.action_kind,
            ActionKind::Upgrade | ActionKind::Replace | ActionKind::Unknown
        ) {
            rating.applicability = Some("base-only".into());
        }
        if choice.rating.as_ref() == Some(&rating) {
            return false;
        }
        choice.rating = Some(rating);
        self.rating_revision += 1;
        self.revision += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn session(mode: Mode) -> Session {
        Session {
            id: "match".into(),
            champion_id: 84,
            champion_name: "Akali".into(),
            queue_id: if mode == Mode::Mayhem { 3270 } else { 1700 },
            mode,
            mode_variant: Some("standard".into()),
            game_patch: Some("16.18".into()),
        }
    }
    fn state() -> SelectionState {
        let mut s = SelectionState::default();
        s.begin_session(session(Mode::Mayhem)).unwrap();
        s
    }
    fn cards() -> Vec<Choice> {
        (0..3)
            .map(|slot| Choice {
                slot,
                key: format!("id{slot}"),
                raw_source_key: None,
                localized_name: format!("Card {slot}"),
                rarity: Some("gold".into()),
                action_kind: ActionKind::New,
                current_level: None,
                offered_level: None,
                card_rect_px: Some(Rect {
                    x: 100 + slot as i32 * 300,
                    y: 100,
                    width: 200,
                    height: 400,
                }),
                identity_confidence: 1.0,
                rating: None,
            })
            .collect()
    }
    fn visible(generation: u64, seq: u64, now: u64) -> Observation {
        Observation {
            generation,
            sequence: seq,
            now_ms: now,
            game_foreground: true,
            game_minimized: false,
            evidence: Evidence::Visible {
                choices: cards(),
                geometry: Geometry {
                    capture_width_px: 1920,
                    capture_height_px: 1080,
                    game_client_rect_px: Rect {
                        x: -1920,
                        y: 0,
                        width: 1920,
                        height: 1080,
                    },
                    coordinate_space: "capture_px".into(),
                    scale_milli: 1500,
                },
            },
        }
    }
    fn rate() -> Rating {
        Rating {
            status: RatingStatus::Available,
            label: Some("S".into()),
            scale: Some("S/A/B/C/D".into()),
            provider: Some("test-only".into()),
            champion_id: Some(84),
            mode: Some(Mode::Mayhem),
            source_patch: Some("16.18".into()),
            scope: Some("champion".into()),
            applicability: Some("base-only".into()),
            mode_variant: Some("standard".into()),
            source_variant: Some("standard".into()),
            region: None,
            source_url: None,
            data_version: Some("test".into()),
            evaluated_at_unix_seconds: Some(1000),
            ttl_seconds: Some(3600),
        }
    }
    fn hidden(s: &SelectionState, seq: u64, now: u64) -> Observation {
        Observation {
            generation: s.generation,
            sequence: seq,
            now_ms: now,
            game_foreground: false,
            game_minimized: false,
            evidence: Evidence::Hidden {
                offer_id: s.offer_id.clone().unwrap(),
                unchanged_options: true,
            },
        }
    }
    #[test]
    fn unknown_variant_keeps_observed_choices_but_requires_source_and_queue_proof() {
        let mut session = session(Mode::Arena);
        session.queue_id = 1740;
        session.mode_variant = None;
        let mut state = SelectionState::default();
        let generation = state.begin_session(session).unwrap();
        state.apply(visible(generation, 1, 0));
        let snapshot = state.snapshot(1);
        assert_eq!(snapshot.phase, Phase::PendingVisible);
        assert_eq!(
            snapshot
                .choices
                .iter()
                .map(|choice| choice.key.as_str())
                .collect::<Vec<_>>(),
            vec!["id0", "id1", "id2"]
        );
        assert!(snapshot.mode_variant.is_none());
        assert!(serde_json::to_value(snapshot).unwrap()["modeVariant"].is_null());
        assert!(
            state.rating_ticket(1).is_some(),
            "the offer remains rateable only if source and documented queue prove its population"
        );
    }

    #[test]
    fn occlusion_and_expiry_keep_offer_but_never_visible_geometry() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let id = s.offer_id.clone();
        let mut observation = visible(1, 2, 100);
        observation.evidence = Evidence::Obscured {
            reason: "game_not_foreground".into(),
        };
        s.apply(observation);
        let hidden = s.snapshot(5000);
        assert_eq!(hidden.phase, Phase::PendingHidden);
        assert_eq!(hidden.dialog_visibility, DialogVisibility::Unknown);
        assert_eq!(hidden.offer_id, id);
        assert_eq!(hidden.choices[0].key, "id0");
        assert!(hidden.geometry.is_none());
        assert!(hidden
            .choices
            .iter()
            .all(|choice| choice.card_rect_px.is_none()));
        assert!(s.rating_ticket(5000).is_none());
        s.apply(visible(1, 3, 6000));
        assert_eq!(s.snapshot(6000).offer_id, id);
        assert_eq!(s.snapshot(6000).phase, Phase::PendingVisible);
    }
    #[test]
    fn replacement_level_change_invalidates_rating_without_erasing_scope() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let old = s.rating_ticket(0).unwrap();
        assert!(s.apply_rating(&old, 0, rate(), 1));
        let mut next = visible(1, 2, 20);
        if let Evidence::Visible { choices, .. } = &mut next.evidence {
            choices[0].action_kind = ActionKind::Replace;
            choices[0].offered_level = Some(3);
        }
        s.apply(next);
        assert!(s.choices[0].rating.is_none());
        assert!(!s.apply_rating(&old, 0, rate(), 21));
        let new = s.rating_ticket(21).unwrap();
        assert!(s.apply_rating(&new, 0, rate(), 22));
        let rating = s.choices[0].rating.as_ref().unwrap();
        assert_eq!(rating.scope.as_deref(), Some("champion"));
        assert_eq!(rating.applicability.as_deref(), Some("base-only"));
    }
    #[test]
    fn mode_rating_has_no_invented_champion_and_wrong_variant_is_rejected() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let ticket = s.rating_ticket(0).unwrap();
        let general = Rating {
            scope: Some("mode".into()),
            champion_id: None,
            ..rate()
        };
        assert!(s.apply_rating(&ticket, 0, general.clone(), 1));
        assert!(!s.apply_rating(
            &ticket,
            1,
            Rating {
                mode_variant: Some("bravery".into()),
                ..general.clone()
            },
            2
        ));
        assert!(!s.apply_rating(
            &ticket,
            1,
            Rating {
                champion_id: Some(84),
                ..general
            },
            2
        ));
    }
    #[test]
    fn correct_modes_only() {
        assert_eq!(Mode::from_queue(3270, "KIWI"), Some(Mode::Mayhem));
        assert_eq!(Mode::from_queue(2400, "KIWI"), Some(Mode::Mayhem));
        assert_eq!(Mode::from_queue(2400, "ARAM"), Some(Mode::Mayhem));
        assert_eq!(Mode::from_queue(3270, "ARAM"), Some(Mode::Mayhem));
        assert_eq!(Mode::from_queue(1710, "CHERRY"), Some(Mode::Arena));
        assert_eq!(Mode::from_queue(1740, "CHERRY"), Some(Mode::Arena));
        assert!(Mode::from_queue(1740, "KIWI").is_none());
        assert!(Mode::from_queue(2400, "CHERRY").is_none());
        for q in [450, 420, 1090, 9999] {
            assert!(Mode::from_queue(q, "ARAM").is_none());
        }
    }
    #[test]
    fn explicit_session_required() {
        let mut s = SelectionState::default();
        assert!(!s.apply(visible(0, 1, 0)));
    }
    #[test]
    fn twenty_toggles_keep_offer_and_fresh_rects() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let id = s.offer_id.clone();
        for i in 1..=20 {
            s.apply(hidden(&s, 2 * i, i * 40));
            assert_eq!(s.snapshot(i * 40).choices.len(), 3);
            assert!(s.geometry.is_none());
            s.apply(visible(1, 2 * i + 1, i * 40 + 1));
            assert_eq!(s.offer_id, id);
            assert!(s.geometry.is_some());
        }
    }
    #[test]
    fn identical_frames_can_refresh_for_minutes() {
        let mut s = state();
        for i in 0..300 {
            s.apply(visible(1, i + 1, i * 500));
        }
        assert_eq!(s.snapshot(149_501).phase, Phase::PendingVisible);
        assert_eq!(s.offer_counter, 1);
    }
    #[test]
    fn each_reroll_slot_invalidates_old_ticket() {
        for slot in 0..3 {
            let mut s = state();
            s.apply(visible(1, 1, 0));
            let t = s.rating_ticket(0).unwrap();
            s.apply_rating(&t, slot, rate(), 1);
            let id = s.offer_id.clone();
            let mut o = visible(1, 2, 10);
            if let Evidence::Visible { choices, .. } = &mut o.evidence {
                choices[slot as usize].key = "rerolled".into();
            }
            s.apply(o);
            assert_eq!(s.offer_id, id);
            assert_eq!(s.offer_revision, 2);
            assert!(s.choices[slot as usize].rating.is_none());
            assert!(!s.apply_rating(&t, slot, rate(), 11));
        }
    }
    #[test]
    fn repeated_trio_after_pick_is_new_offer() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let first = s.offer_id.clone();
        let mut o = visible(1, 2, 1);
        o.evidence = Evidence::Resolved {
            reason: "confirmed_pick".into(),
        };
        s.apply(o);
        s.apply(visible(1, 3, 2));
        assert_ne!(s.offer_id, first);
    }
    #[test]
    fn old_session_cannot_mutate_new_generation() {
        let mut s = state();
        s.apply(visible(1, 9, 10));
        let t = s.rating_ticket(10).unwrap();
        let mut new = session(Mode::Arena);
        new.id = "next".into();
        s.begin_session(new).unwrap();
        assert!(!s.apply(visible(1, 999, 11)));
        assert!(s.apply(visible(2, 1, 12)));
        assert!(!s.apply_rating(&t, 0, rate(), 12));
    }
    #[test]
    fn watchdog_does_not_advance_source_sequence_or_renew_evidence() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        assert!(s.watchdog(EVIDENCE_TTL_MS));
        assert!(!s.watchdog(2500));
        assert_eq!(s.sequence, 1);
        assert!(s.apply(visible(1, 2, 2600)));
    }
    #[test]
    fn hidden_without_offer_and_invalid_geometry_close() {
        let mut s = state();
        let mut o = visible(1, 1, 0);
        if let Evidence::Visible { choices, .. } = &mut o.evidence {
            choices[0].card_rect_px = None;
        }
        s.apply(o);
        assert_eq!(s.phase, Phase::Unknown);
        assert!(s.choices.is_empty());
    }
    #[test]
    fn unknown_disappearance_never_becomes_pick_or_hidden() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let mut o = visible(1, 2, 1);
        o.evidence = Evidence::Unknown {
            reason: "occluded".into(),
        };
        s.apply(o);
        assert_eq!(s.phase, Phase::Unknown);
        assert!(s.rating_ticket(2).is_none());
    }
    #[test]
    fn ratings_do_not_refresh_open_evidence() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let t = s.rating_ticket(0).unwrap();
        s.apply_rating(&t, 0, rate(), 1100);
        assert_eq!(s.snapshot(1201).phase, Phase::PendingHidden);
        assert!(!s.apply_rating(&t, 0, rate(), 1202));
    }
    #[test]
    fn upgrade_is_base_only_and_not_limited_to_four_picks() {
        let mut s = state();
        for i in 0..8 {
            let mut o = visible(1, i * 2 + 1, i * 10);
            if let Evidence::Visible { choices, .. } = &mut o.evidence {
                choices[0].action_kind = ActionKind::Upgrade;
                choices[0].current_level = Some(1);
                choices[0].offered_level = Some(2);
            }
            assert!(s.apply(o));
            let t = s.rating_ticket(i * 10).unwrap();
            s.apply_rating(&t, 0, rate(), i * 10);
            assert_eq!(
                s.choices[0]
                    .rating
                    .as_ref()
                    .unwrap()
                    .applicability
                    .as_deref(),
                Some("base-only")
            );
            let mut o = visible(1, i * 2 + 2, i * 10 + 1);
            o.evidence = Evidence::Resolved {
                reason: "upgrade".into(),
            };
            s.apply(o);
        }
    }
    #[test]
    fn foreign_patch_mode_champion_scale_rejected() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let t = s.rating_ticket(0).unwrap();
        for bad in [
            Rating {
                champion_id: Some(222),
                ..rate()
            },
            Rating {
                mode: Some(Mode::Arena),
                ..rate()
            },
            Rating {
                source_patch: Some("16.17".into()),
                ..rate()
            },
        ] {
            assert!(!s.apply_rating(&t, 0, bad, 1));
        }
        assert!(s.apply_rating(&t, 0, rate(), 1));
        assert!(!s.apply_rating(
            &t,
            1,
            Rating {
                provider: Some("other".into()),
                ..rate()
            },
            2
        ));
    }
    #[test]
    fn old_sequence_clock_regression_and_finish_are_safe() {
        let mut s = state();
        s.apply(visible(1, 3, 10));
        assert!(!s.apply(visible(1, 2, 20)));
        assert!(!s.apply(visible(1, 4, 9)));
        s.finish_session();
        assert!(!s.apply(visible(1, 5, 100)));
        assert_eq!(s.snapshot(100).phase, Phase::Idle);
    }
    #[test]
    fn json_contract_is_camel_case() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let v = serde_json::to_value(s.snapshot(0)).unwrap();
        assert_eq!(v["choices"][0]["actionKind"], "new");
        assert_eq!(v["schemaVersion"], 1);
        assert!(v.get("schema_version").is_none());
    }
}
