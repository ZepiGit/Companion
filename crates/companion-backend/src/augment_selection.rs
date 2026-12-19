//! Pure selection state. Only the session adapter may start a new generation;
//! image and provider responses must never change the match themselves.
use serde::Serialize;

pub(crate) const EVIDENCE_TTL_MS: u64 = 1_200;
/// Slash form of the provider scale, as ratings carry it on the wire.
pub(crate) const TIER_SCALE: &str = "S/A/B/C/D";

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Mayhem,
    Arena,
}

/// The one queue table for the augment modes. A game mode string alone never
/// proves the mode: the paired queue must belong to it.
fn queue_matches(mode: Mode, queue_id: i64) -> bool {
    match mode {
        Mode::Mayhem => matches!(queue_id, 2400 | 3270),
        Mode::Arena => matches!(queue_id, 1700 | 1710 | 1740),
    }
}

impl Mode {
    pub fn from_queue(queue: i64, game_mode: &str) -> Option<Self> {
        match game_mode {
            "KIWI" | "ARAM" if queue_matches(Self::Mayhem, queue) => Some(Self::Mayhem),
            // This queue is Arena, which has no optional player variant.
            "CHERRY" if queue_matches(Self::Arena, queue) => Some(Self::Arena),
            _ => None,
        }
    }

    /// Provider slug for this mode ("arena" / "mayhem").
    pub fn name(self) -> &'static str {
        match self {
            Mode::Arena => "arena",
            Mode::Mayhem => "mayhem",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    PendingVisible,
    PendingHidden,
    Resolved,
    Unknown,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DialogVisibility {
    Visible,
    Hidden,
    Unknown,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    New,
    Upgrade,
    Replace,
    Unknown,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub champion_id: i64,
    pub champion_name: String,
    pub queue_id: i64,
    pub mode: Mode,
    pub mode_variant: Option<String>,
    pub game_patch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recognition: Option<Recognition>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Recognition {
    pub method: &'static str,
    pub matching: &'static str,
    pub catalog_patch: String,
    pub catalog_locale: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub text: String,
    pub stats: Vec<String>,
    pub ability_refs: Vec<String>,
    pub danger: Vec<String>,
}

pub use crate::augment_vision::Rect;

#[derive(Clone, Debug, Serialize, PartialEq)]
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_comparison: Option<Rating>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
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
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RatingStatus {
    Available,
    Stale,
}
// `Eq` is left out on purpose: `pick_rate` is an f64 fraction.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    pub metadata_schema: Option<u16>,
    pub source_population: Option<String>,
    pub source_generated_at_unix_seconds: Option<u64>,
    pub retrieved_at_unix_seconds: Option<u64>,
    pub source_max_age_seconds: Option<u64>,
    pub status: RatingStatus,
    pub label: Option<String>,
    /// Blitz tier ID 1..=5 from the same source row. Never rebuilt from the label.
    /// Serialized as `tierId`, with `null` when missing.
    pub tier_id: Option<u8>,
    /// Provider share 0..=1, unchanged (no percent conversion). Set only for
    /// the Arena champion population, otherwise `null`.
    pub pick_rate: Option<f64>,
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

/// The Live Client reports a full version, the stats source a patch. Compare
/// only major.minor; no season or year conversion.
pub fn patch_series(patch: &str) -> Option<String> {
    let mut parts = patch.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    if [major, minor].iter().any(|part| {
        part.is_empty() || part.len() > 3 || !part.bytes().all(|byte| byte.is_ascii_digit())
    }) || parts.any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    Some(format!("{major}.{minor}"))
}

/// The patch series of the LCU `game-version` answer. Lives here, outside the
/// Windows-only overlay module, because the platform-neutral scoreboard probe
/// reads the same endpoint.
pub(crate) fn reported_game_patch(value: &serde_json::Value) -> Option<String> {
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
    patch_series(version)
}

pub fn source_url(mode: Mode, champion_id: Option<i64>) -> String {
    let model = if mode == Mode::Arena {
        "arena"
    } else {
        "aram_mayhem"
    };
    let base = format!("https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/{model}");
    match champion_id {
        Some(id) => format!("{base}_champion?champion_id={id}"),
        None => format!("{base}_augments"),
    }
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    pub capture_width_px: u32,
    pub capture_height_px: u32,
    pub game_client_rect_px: Rect,
    /// Map rectangles are relative to this capture space only.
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recognition: Option<Recognition>,
}

#[derive(Clone, Debug)]
pub enum Evidence {
    Visible {
        choices: Vec<Choice>,
        geometry: Geometry,
    },
    /// This needs fresh confirmation of the same open offer and unchanged
    /// options, not only an image of the collapse button.
    Hidden {
        offer_id: String,
        unchanged_options: bool,
    },
    /// Obscured cards or Alt-Tab are not a chosen option. The last choice is
    /// kept, but without a visible or fresh card claim.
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
            reason: None,
        }
    }
}
impl SelectionState {
    pub fn begin_session(&mut self, session: Session) -> Result<u64, &'static str> {
        if session.id.is_empty()
            || session.champion_id <= 0
            || !queue_matches(session.mode, session.queue_id)
        {
            return Err("Invalid session");
        }
        if self.session.as_ref() == Some(&session) {
            return Ok(self.generation);
        }
        self.invalidate(Phase::Idle, None);
        self.session = Some(session);
        self.advance_generation();
        Ok(self.generation)
    }
    pub fn finish_session(&mut self) {
        self.invalidate(Phase::Idle, None);
        self.session = None;
        self.advance_generation();
    }
    fn advance_generation(&mut self) {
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
    fn watchdog(&mut self, now: u64) -> bool {
        // A late return to the game can close an offer long after the last visible frame.
        if self.open()
            && !self.fresh(now)
            && !matches!(
                self.reason.as_deref(),
                Some("evidence_expired" | "cards_not_visible")
            )
        {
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
                let same_choice = self
                    .choices
                    .iter()
                    .zip(&choices)
                    .any(|(old, new)| old.same_identity(new));
                // A cards-not-visible hide closes one round without proving a
                // pick. If all three cards are new when the dialog returns,
                // this is the next round; a one- or two-slot change remains a
                // reroll of the held offer.
                let new_offer = self.offer_id.is_none()
                    || (self.phase == Phase::PendingHidden
                        && self.reason.as_deref() == Some("cards_not_visible")
                        && !same_choice);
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
                // Ratings only arrive through a verified provider ticket path.
                for c in &mut choices {
                    let recognized = !c.key.is_empty() && c.identity_confidence >= 0.99;
                    if !recognized {
                        c.effect = None;
                    }
                    let previous = self
                        .choices
                        .get_mut(c.slot as usize)
                        .filter(|old| !new_offer && recognized && old.same_identity(c));
                    (c.rating, c.mode_comparison) = previous.map_or((None, None), |old| {
                        (old.rating.take(), old.mode_comparison.take())
                    });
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
            // No source reports a minimized game; the overlay gates on the
            // field, so it stays on the wire as a constant.
            game_minimized: false,
            geometry: self.geometry.clone(),
            choices: self.choices.clone(),
            uncertainty_reason: self.reason.clone(),
            recognition: self.session.as_ref().and_then(|s| s.recognition.clone()),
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
    #[cfg(windows)]
    pub(crate) fn recognized_id(&self, slot: u8) -> Option<i64> {
        let choice = self.choices.get(slot as usize)?;
        choice.key.parse().ok()
    }

    fn validate_rating(
        &mut self,
        ticket: &RatingTicket,
        slot: u8,
        rating: &mut Rating,
        now: u64,
    ) -> bool {
        let population = rating.source_population.as_deref();
        let base_population = rating.metadata_schema == Some(3)
            && rating.provider.as_deref() == Some("blitz.gg")
            && matches!(
                (population, rating.scope.as_deref()),
                (Some("champion-mode"), Some("champion")) | (Some("mode"), Some("mode"))
            )
            && rating.mode_variant.is_none()
            && rating.source_variant.is_none()
            && rating.applicability.as_deref() == Some("base-only")
            && rating.scale.as_deref() == Some(TIER_SCALE)
            && rating
                .data_version
                .as_deref()
                .is_some_and(|version| !version.is_empty())
            && rating.source_url.as_deref()
                == Some(source_url(ticket.mode, rating.champion_id).as_str())
            && rating
                .source_patch
                .as_deref()
                .and_then(patch_series)
                .is_some()
            && rating.retrieved_at_unix_seconds == rating.evaluated_at_unix_seconds
            && rating
                .source_generated_at_unix_seconds
                .zip(rating.retrieved_at_unix_seconds)
                .is_some_and(|(generated, retrieved)| generated <= retrieved)
            && rating
                .source_max_age_seconds
                .is_some_and(|age| (1..=crate::augment_provider::SOURCE_MAX_AGE).contains(&age))
            && rating
                .ttl_seconds
                .is_some_and(|ttl| (1..=3600).contains(&ttl))
            && queue_matches(ticket.mode, ticket.queue_id);
        let context_allowed =
            if population.is_some() || rating.provider.as_deref() == Some("blitz.gg") {
                base_population
            } else {
                rating.mode_variant == ticket.mode_variant
                    && rating.source_variant == ticket.mode_variant
                    && (ticket.mode_variant.is_some()
                        || (matches!(
                            (ticket.mode, ticket.queue_id),
                            (Mode::Arena, 1700 | 1710) | (Mode::Mayhem, 2400)
                        ) && rating.scope.as_deref() == Some("mode")
                            && rating.source_variant.is_none()))
            };
        if self.rating_ticket(now).as_ref() != Some(ticket)
            || (rating.scope.as_deref() == Some("champion")
                && rating.champion_id != Some(ticket.champion_id))
            || (rating.scope.as_deref() == Some("mode") && rating.champion_id.is_some())
            || !context_allowed
            || rating.mode != Some(ticket.mode)
            || (rating.source_patch.is_some()
                && ticket.game_patch.is_some()
                && rating.source_patch.as_deref().and_then(patch_series)
                    != ticket.game_patch.as_deref().and_then(patch_series))
        {
            return false;
        }
        // Optional stat fields are normalized, never a reason to reject an
        // otherwise valid tier. NaN and Infinity must not stay in state, or
        // `NaN != NaN` would count as a change on every refresh.
        rating.tier_id = rating.tier_id.filter(|id| (1..=5).contains(id));
        rating.pick_rate = rating.pick_rate.filter(|rate| {
            rating.mode == Some(Mode::Arena)
                && rating.scope.as_deref() == Some("champion")
                && rating.source_population.as_deref() == Some("champion-mode")
                && rating.provider.as_deref() == Some("blitz.gg")
                && rate.is_finite()
                && (0.0..=1.0).contains(rate)
        });
        if base_population && rating.status == RatingStatus::Available {
            let unix = crate::recommendations::now_secs();
            let fresh = rating
                .retrieved_at_unix_seconds
                .and_then(|at| unix.checked_sub(at))
                .zip(rating.ttl_seconds)
                .is_some_and(|(age, ttl)| age < ttl)
                && rating
                    .source_generated_at_unix_seconds
                    .and_then(|at| unix.checked_sub(at))
                    .zip(rating.source_max_age_seconds)
                    .is_some_and(|(age, max)| age < max);
            if !fresh {
                rating.status = RatingStatus::Stale;
            }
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
        true
    }

    pub fn apply_rating(
        &mut self,
        ticket: &RatingTicket,
        slot: u8,
        mut rating: Rating,
        now: u64,
    ) -> bool {
        if !self.validate_rating(ticket, slot, &mut rating, now) {
            return false;
        }
        let choice = &mut self.choices[slot as usize];
        if choice.rating.as_ref() == Some(&rating) {
            return false;
        }
        if rating.scope.as_deref() != Some("champion") {
            choice.mode_comparison = None;
        }
        choice.rating = Some(rating);
        self.rating_revision += 1;
        self.revision += 1;
        true
    }

    pub fn apply_comparison(
        &mut self,
        ticket: &RatingTicket,
        slot: u8,
        mut comparison: Option<Rating>,
        now: u64,
    ) -> bool {
        if ticket.mode != Mode::Mayhem {
            return false;
        }
        if let Some(rating) = &mut comparison {
            if rating.scope.as_deref() != Some("mode")
                || rating.source_population.as_deref() != Some("mode")
                || !self.validate_rating(ticket, slot, rating, now)
            {
                return false;
            }
            let Some(primary) = &self.choices[slot as usize].rating else {
                return false;
            };
            if primary.scope.as_deref() != Some("champion")
                || primary.source_population.as_deref() != Some("champion-mode")
                || primary.source_patch.as_deref().and_then(patch_series)
                    != rating.source_patch.as_deref().and_then(patch_series)
            {
                return false;
            }
        } else if self.rating_ticket(now).as_ref() != Some(ticket) {
            return false;
        }
        let Some(choice) = self.choices.get_mut(slot as usize) else {
            return false;
        };
        if choice.mode_comparison == comparison {
            return false;
        }
        choice.mode_comparison = comparison;
        self.rating_revision += 1;
        self.revision += 1;
        true
    }

    /// A new explicitly unrated source row also invalidates an earlier general
    /// fallback. The same ticket guard protects rerolls.
    pub fn clear_rating(&mut self, ticket: &RatingTicket, slot: u8, now: u64) -> bool {
        if self.rating_ticket(now).as_ref() != Some(ticket) {
            return false;
        }
        let Some(choice) = self.choices.get_mut(slot as usize) else {
            return false;
        };
        if choice.rating.is_none() && choice.mode_comparison.is_none() {
            return false;
        }
        choice.rating = None;
        choice.mode_comparison = None;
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
            recognition: None,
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
                mode_comparison: None,
                effect: None,
            })
            .collect()
    }
    fn visible(generation: u64, seq: u64, now: u64) -> Observation {
        Observation {
            generation,
            sequence: seq,
            now_ms: now,
            game_foreground: true,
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
            metadata_schema: None,
            source_population: None,
            source_generated_at_unix_seconds: None,
            retrieved_at_unix_seconds: None,
            source_max_age_seconds: None,
            status: RatingStatus::Available,
            label: Some("S".into()),
            tier_id: None,
            pick_rate: None,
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
    fn blitz_rate(mode: Mode, champion: bool) -> Rating {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let champion_id = champion.then_some(84);
        Rating {
            metadata_schema: Some(3),
            source_population: Some(if champion { "champion-mode" } else { "mode" }.into()),
            source_generated_at_unix_seconds: Some(now),
            retrieved_at_unix_seconds: Some(now),
            source_max_age_seconds: Some(172800),
            tier_id: Some(1),
            pick_rate: Some(0.09594457988939763),
            provider: Some("blitz.gg".into()),
            champion_id,
            mode: Some(mode),
            scope: Some(if champion { "champion" } else { "mode" }.into()),
            mode_variant: None,
            source_variant: None,
            source_url: Some(source_url(mode, champion_id)),
            evaluated_at_unix_seconds: Some(now),
            ..rate()
        }
    }
    fn hidden(s: &SelectionState, seq: u64, now: u64) -> Observation {
        Observation {
            generation: s.generation,
            sequence: seq,
            now_ms: now,
            game_foreground: false,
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
    fn comparison_cannot_escape_its_ticket_or_renew_observation() {
        let mut s = state();
        assert!(s.apply(visible(1, 1, 0)));
        let ticket = s.rating_ticket(0).unwrap();
        let champion = blitz_rate(Mode::Mayhem, true);
        let mut general = blitz_rate(Mode::Mayhem, false);
        general.label = Some("A".into());
        general.tier_id = Some(2);
        assert!(!s.apply_comparison(&ticket, 0, Some(general.clone()), 1));
        assert!(s.apply_rating(&ticket, 0, champion.clone(), 1));
        assert!(!s.apply_comparison(&ticket, 0, Some(champion), 2));
        let mut foreign = general.clone();
        foreign.source_patch = Some("16.19".into());
        assert!(!s.apply_comparison(&ticket, 0, Some(foreign), 2));
        let before = s.snapshot(2);
        assert!(s.apply_comparison(&ticket, 0, Some(general.clone()), 500));
        assert!(!s.apply_comparison(&ticket, 0, Some(general.clone()), 501));
        let after = s.snapshot(501);
        assert_eq!(after.freshness_age_ms, Some(501));
        assert_eq!(after.observation_sequence, before.observation_sequence);
        assert_eq!(after.rating_revision, before.rating_revision + 1);
        let wire = serde_json::to_value(after).unwrap();
        assert_eq!(wire["choices"][0]["modeComparison"]["label"], "A");
        assert!(wire["choices"][0]["modeComparison"]["pickRate"].is_null());
        assert!(s.apply(visible(1, 2, 600)));
        assert!(s.choices[0].mode_comparison.is_some());
        assert!(s.apply_comparison(&ticket, 0, None, 601));
        assert!(s.choices[0].rating.is_some());
        assert!(s.apply_comparison(&ticket, 0, Some(general.clone()), 602));
        assert!(s.clear_rating(&ticket, 0, 603));
        assert!(s.choices[0].mode_comparison.is_none());
        assert!(s.apply_rating(&ticket, 0, blitz_rate(Mode::Mayhem, true), 604));
        assert!(s.apply_comparison(&ticket, 0, Some(general.clone()), 605));
        let mut reroll = visible(1, 3, 700);
        if let Evidence::Visible { choices, .. } = &mut reroll.evidence {
            choices[0].key = "new".into();
        }
        assert!(s.apply(reroll));
        assert!(s.choices[0].mode_comparison.is_none());
        assert!(!s.apply_comparison(&ticket, 0, Some(general), 701));
    }

    #[test]
    fn late_card_loss_survives_the_watchdog_without_reviving_the_ticket() {
        let mut s = state();
        assert!(s.apply(visible(1, 1, 0)));
        for (sequence, now_ms, reason) in [
            (2, 200, "game_not_foreground"),
            (3, 5_000, "cards_not_visible"),
        ] {
            assert!(s.apply(Observation {
                generation: 1,
                sequence,
                now_ms,
                game_foreground: false,
                evidence: Evidence::Obscured {
                    reason: reason.into()
                },
            }));
        }
        let snapshot = s.snapshot(5_001);
        assert_eq!(
            snapshot.uncertainty_reason.as_deref(),
            Some("cards_not_visible")
        );
        assert_eq!(snapshot.freshness_age_ms, Some(5_001));
        assert!(snapshot.geometry.is_none());
        assert!(s.rating_ticket(5_001).is_none());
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
    fn hidden_then_three_new_cards_starts_a_new_offer() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let first = s.offer_id.clone();
        s.apply(Observation {
            generation: 1,
            sequence: 2,
            now_ms: 100,
            game_foreground: false,
            evidence: Evidence::Obscured {
                reason: "cards_not_visible".into(),
            },
        });
        let mut next = visible(1, 3, 101);
        if let Evidence::Visible { choices, .. } = &mut next.evidence {
            for (slot, choice) in choices.iter_mut().enumerate() {
                choice.key = format!("new{slot}");
            }
        }
        assert!(s.apply(next));
        assert_ne!(s.offer_id, first);
        assert_eq!(s.offer_revision, 2);
        assert!(s.choices.iter().all(|choice| choice.rating.is_none()));
    }

    #[test]
    fn hidden_then_partial_change_stays_same_offer_as_reroll() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let first = s.offer_id.clone();
        s.apply(Observation {
            generation: 1,
            sequence: 2,
            now_ms: 100,
            game_foreground: false,
            evidence: Evidence::Obscured {
                reason: "cards_not_visible".into(),
            },
        });
        let mut next = visible(1, 3, 101);
        if let Evidence::Visible { choices, .. } = &mut next.evidence {
            choices[0].key = "rerolled".into();
        }
        assert!(s.apply(next));
        assert_eq!(s.offer_id, first);
        assert_eq!(s.offer_revision, 2);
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
    fn invalid_card_geometry_without_offer_closes() {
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
    fn statistics_changes_advance_rating_revision_without_refreshing_observation() {
        let mut s = SelectionState::default();
        let generation = s.begin_session(session(Mode::Arena)).unwrap();
        assert!(s.apply(visible(generation, 1, 0)));
        let ticket = s.rating_ticket(0).unwrap();
        let mut rating = blitz_rate(Mode::Arena, true);
        assert!(s.apply_rating(&ticket, 0, rating.clone(), 100));
        let initial = s.snapshot(100);
        let initial_json = serde_json::to_value(&initial).unwrap();
        assert_eq!(initial_json["choices"][0]["rating"]["tierId"], 1);
        assert_eq!(
            initial_json["choices"][0]["rating"]["pickRate"].as_f64(),
            Some(0.09594457988939763)
        );
        assert!(!s.apply_rating(&ticket, 0, rating.clone(), 101));
        assert_eq!(s.snapshot(101).revision, initial.revision);

        rating.pick_rate = Some(0.2);
        assert!(s.apply_rating(&ticket, 0, rating.clone(), 1100));
        let changed = s.snapshot(1100);
        assert_eq!(changed.rating_revision, initial.rating_revision + 1);
        assert_eq!(changed.revision, initial.revision + 1);
        assert_eq!(changed.offer_id, initial.offer_id);
        assert_eq!(changed.offer_revision, initial.offer_revision);
        assert_eq!(changed.observation_sequence, initial.observation_sequence);
        assert_eq!(changed.freshness_age_ms, Some(1100));
        assert_eq!(changed.visibility_age_ms, Some(1100));
        assert_eq!(changed.identity_age_ms, Some(1100));
        assert_eq!(changed.geometry, initial.geometry);
        assert!(!s.apply_rating(&ticket, 0, rating.clone(), 1101));

        rating.tier_id = Some(2);
        assert!(s.apply_rating(&ticket, 0, rating.clone(), 1102));
        let changed_id = s.snapshot(1102);
        assert_eq!(changed_id.rating_revision, changed.rating_revision + 1);
        assert_eq!(changed_id.revision, changed.revision + 1);
        assert!(!s.apply_rating(&ticket, 0, rating.clone(), 1103));
        assert_eq!(s.snapshot(1103).revision, changed_id.revision);
        assert!(s.watchdog(EVIDENCE_TTL_MS));
        assert_eq!(s.snapshot(EVIDENCE_TTL_MS).phase, Phase::PendingHidden);
        assert!(s.snapshot(EVIDENCE_TTL_MS).geometry.is_none());
        rating.pick_rate = Some(0.3);
        assert!(!s.apply_rating(&ticket, 0, rating, EVIDENCE_TTL_MS + 1));
        assert_eq!(s.choices[0].rating.as_ref().unwrap().pick_rate, Some(0.2));
    }

    #[test]
    fn invalid_statistics_are_normalized_before_commit_and_noop_comparison() {
        for (pick_rate, expected) in [
            (None, None),
            (Some(f64::NAN), None),
            (Some(f64::INFINITY), None),
            (Some(f64::NEG_INFINITY), None),
            (Some(-0.01), None),
            (Some(1.01), None),
            (Some(0.0), Some(0.0)),
            (Some(1.0), Some(1.0)),
        ] {
            let mut s = SelectionState::default();
            let generation = s.begin_session(session(Mode::Arena)).unwrap();
            assert!(s.apply(visible(generation, 1, 0)));
            let ticket = s.rating_ticket(0).unwrap();
            let mut rating = blitz_rate(Mode::Arena, true);
            rating.pick_rate = pick_rate;
            rating.tier_id = Some(0);
            assert!(s.apply_rating(&ticket, 0, rating.clone(), 1));
            let committed = s.choices[0].rating.as_ref().unwrap();
            assert_eq!(committed.status, RatingStatus::Available);
            assert_eq!(committed.label.as_deref(), Some("S"));
            assert_eq!(committed.tier_id, None);
            assert_eq!(committed.pick_rate, expected);
            let revision = s.rating_revision;
            assert!(!s.apply_rating(&ticket, 0, rating.clone(), 2));
            rating.tier_id = Some(6);
            assert!(!s.apply_rating(&ticket, 0, rating.clone(), 3));
            rating.tier_id = Some(u8::MAX);
            assert!(!s.apply_rating(&ticket, 0, rating, 4));
            assert_eq!(s.rating_revision, revision);
            let json = serde_json::to_value(s.snapshot(4)).unwrap();
            let committed = &json["choices"][0]["rating"];
            assert_eq!(committed["tierId"], serde_json::Value::Null);
            assert!(committed.get("pickRate").is_some());
            assert_eq!(committed["pickRate"].as_f64(), expected);
        }
    }

    #[test]
    fn nonfinite_refresh_clears_previous_pick_rate_once_without_retaining_nan() {
        let mut s = SelectionState::default();
        let generation = s.begin_session(session(Mode::Arena)).unwrap();
        assert!(s.apply(visible(generation, 1, 0)));
        let ticket = s.rating_ticket(0).unwrap();
        let mut rating = blitz_rate(Mode::Arena, true);
        assert!(s.apply_rating(&ticket, 0, rating.clone(), 1));
        let revision = s.rating_revision;
        rating.pick_rate = Some(f64::NAN);
        assert!(s.apply_rating(&ticket, 0, rating.clone(), 2));
        assert_eq!(s.rating_revision, revision + 1);
        assert!(s.choices[0].rating.as_ref().unwrap().pick_rate.is_none());
        assert!(!s.apply_rating(&ticket, 0, rating.clone(), 3));
        rating.pick_rate = Some(f64::INFINITY);
        assert!(!s.apply_rating(&ticket, 0, rating.clone(), 4));
        rating.pick_rate = Some(f64::NEG_INFINITY);
        assert!(!s.apply_rating(&ticket, 0, rating, 5));
        assert_eq!(s.rating_revision, revision + 1);
        let json = serde_json::to_value(s.snapshot(5)).unwrap();
        assert_eq!(
            json["choices"][0]["rating"]["pickRate"],
            serde_json::Value::Null
        );
        assert_eq!(json["choices"][0]["rating"]["tierId"], 1);
    }

    #[test]
    fn valid_state_tier_ids_remain_optional_independent_source_values() {
        let mut s = SelectionState::default();
        let generation = s.begin_session(session(Mode::Arena)).unwrap();
        assert!(s.apply(visible(generation, 1, 0)));
        let ticket = s.rating_ticket(0).unwrap();
        let mut rating = blitz_rate(Mode::Arena, true);
        for tier_id in [Some(1), Some(2), Some(3), Some(4), Some(5), None] {
            rating.tier_id = tier_id;
            assert!(s.apply_rating(&ticket, 0, rating.clone(), 1));
            let committed = s.choices[0].rating.as_ref().unwrap();
            assert_eq!(committed.tier_id, tier_id);
            assert_eq!(committed.label.as_deref(), Some("S"));
            assert_eq!(committed.pick_rate, Some(0.09594457988939763));
            assert!(!s.apply_rating(&ticket, 0, rating.clone(), 2));
            let json = serde_json::to_value(s.snapshot(2)).unwrap();
            let committed = &json["choices"][0]["rating"];
            assert!(committed.get("tierId").is_some());
            assert_eq!(committed["tierId"].as_u64(), tier_id.map(u64::from));
        }
    }

    #[test]
    fn state_pick_rate_requires_arena_champion_population_and_blitz_provider() {
        for mode in [Mode::Arena, Mode::Mayhem] {
            for champion in [false, true] {
                let mut s = SelectionState::default();
                let generation = s.begin_session(session(mode)).unwrap();
                assert!(s.apply(visible(generation, 1, 0)));
                let ticket = s.rating_ticket(0).unwrap();
                let rating = blitz_rate(mode, champion);
                let expected = (mode == Mode::Arena && champion).then_some(0.09594457988939763);
                assert!(s.apply_rating(&ticket, 0, rating.clone(), 1));
                let committed = s.choices[0].rating.as_ref().unwrap();
                assert_eq!(committed.label.as_deref(), Some("S"));
                assert_eq!(committed.tier_id, Some(1));
                assert_eq!(committed.pick_rate, expected);
                assert!(!s.apply_rating(&ticket, 0, rating, 2));
                let json = serde_json::to_value(s.snapshot(2)).unwrap();
                let committed = &json["choices"][0]["rating"];
                assert!(committed.get("pickRate").is_some());
                assert_eq!(committed["pickRate"].as_f64(), expected);
            }
        }
        let mut s = SelectionState::default();
        let generation = s.begin_session(session(Mode::Arena)).unwrap();
        assert!(s.apply(visible(generation, 1, 0)));
        let ticket = s.rating_ticket(0).unwrap();
        for field in ["population", "provider"] {
            let mut rating = blitz_rate(Mode::Arena, true);
            if field == "population" {
                rating.source_population = None;
            } else {
                rating.provider = Some("test-only".into());
            }
            assert!(!s.apply_rating(&ticket, 0, rating, 1));
            assert!(s.choices[0].rating.is_none());
        }
        // A test-local or older Arena rating stays valid but is not upgraded to
        // a filled Blitz champion pick rate.
        let mut s = SelectionState::default();
        let generation = s.begin_session(session(Mode::Arena)).unwrap();
        assert!(s.apply(visible(generation, 1, 0)));
        let ticket = s.rating_ticket(0).unwrap();
        let rating = Rating {
            mode: Some(Mode::Arena),
            tier_id: Some(3),
            pick_rate: Some(0.4),
            ..rate()
        };
        assert!(s.apply_rating(&ticket, 0, rating, 1));
        let committed = s.choices[0].rating.as_ref().unwrap();
        assert_eq!(committed.tier_id, Some(3));
        assert!(committed.pick_rate.is_none());
    }

    #[test]
    fn statistics_updates_stay_bound_to_offer_revision_and_session_generation() {
        let mut s = SelectionState::default();
        let generation = s.begin_session(session(Mode::Arena)).unwrap();
        assert!(s.apply(visible(generation, 1, 0)));
        let old = s.rating_ticket(0).unwrap();
        let mut rating = blitz_rate(Mode::Arena, true);
        assert!(s.apply_rating(&old, 0, rating.clone(), 1));
        let mut rerolled = visible(generation, 2, 10);
        if let Evidence::Visible { choices, .. } = &mut rerolled.evidence {
            choices[0].key = "rerolled".into();
        }
        assert!(s.apply(rerolled));
        rating.pick_rate = Some(0.3);
        rating.tier_id = Some(2);
        assert!(!s.apply_rating(&old, 0, rating.clone(), 11));
        assert!(s.choices[0].rating.is_none());
        let current = s.rating_ticket(11).unwrap();
        assert!(s.apply_rating(&current, 0, rating.clone(), 12));
        let mut resolved = visible(generation, 3, 20);
        resolved.evidence = Evidence::Resolved {
            reason: "confirmed_pick".into(),
        };
        assert!(s.apply(resolved));
        assert!(s.apply(visible(generation, 4, 21)));
        assert!(!s.apply_rating(&current, 0, rating.clone(), 22));
        let next_offer = s.rating_ticket(22).unwrap();
        assert_ne!(next_offer.offer_id, current.offer_id);
        assert!(s.apply_rating(&next_offer, 0, rating.clone(), 23));
        let mut next_session = session(Mode::Arena);
        next_session.id = "next".into();
        let next_generation = s.begin_session(next_session).unwrap();
        assert!(s.apply(visible(next_generation, 1, 30)));
        assert!(!s.apply_rating(&next_offer, 0, rating, 31));
        assert!(s.choices[0].rating.is_none());
    }

    #[test]
    fn json_contract_is_camel_case() {
        let mut s = state();
        s.apply(visible(1, 1, 0));
        let v = serde_json::to_value(s.snapshot(0)).unwrap();
        assert_eq!(v["choices"][0]["actionKind"], "new");
        assert_eq!(v["schemaVersion"], 1);
        assert_eq!(v["gameMinimized"], false);
        assert!(v.get("schema_version").is_none());
    }
}
