//! Pure, opt-in live match progress tracking.
//!
//! This module deliberately stores derived facts, not live payloads. Invalid or
//! incomplete observations are ignored rather than converted to zeroes.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::context::canonical_role;
use crate::items::{ItemContext, ItemDb, ItemMode};
use crate::overlay::item_diff;
use crate::patch_impact::family_of_game_version;
use crate::profile_history::data::{HistoryRow, Timeline};

use super::build_window::{
    self, BuildWindow, Candidate, ItemEvent, WindowKey, WindowRequest, WindowStatus,
};

const SKILL_CAPS: [(char, i64); 4] = [('Q', 5), ('W', 5), ('E', 5), ('R', 3)];

/// The target already resolved by the normal next-buy path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetFact {
    id: i64,
    net_cost: f64,
    full: bool,
}

impl TargetFact {
    pub fn new(db: &ItemDb, rules: &ItemContext, id: i64, net_cost: f64) -> Self {
        Self {
            id,
            net_cost,
            full: build_window::is_completed(db, rules, id),
        }
    }
}

/// Inputs shared with the existing build and item legality paths.
#[derive(Debug)]
pub struct ProgressInputs<'a> {
    pub db: &'a ItemDb,
    pub rules: &'a ItemContext,
    pub target: Option<TargetFact>,
    pub skill_order: Option<&'a [char]>,
}

/// A strictly accepted live observation. This is intentionally private in
/// spirit, but public so the app/tests can diagnose a rejected tick.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressTick {
    pub game_time: f64,
    pub session_key: String,
    pub context_generation: u64,
    pub game_id: Option<i64>,
    pub queue_id: Option<i64>,
    /// The reported game build (`16.24.735.1234` or `16.24.1`).
    pub game_patch: Option<String>,
    /// Wall-clock time of the observation in ms, when the backend sent it.
    pub observed_at_ms: Option<f64>,
    pub champion_id: i64,
    pub mode: ItemMode,
    pub mode_name: String,
    pub mode_variant: Option<String>,
    pub team: String,
    pub own_role: Option<String>,
    pub own_level: i64,
    pub own_gold: Option<f64>,
    pub own_items: Option<Value>,
    pub own_kda: Option<[i64; 3]>,
    pub abilities: Option<[i64; 5]>,
    pub own_ward_score: Option<f64>,
    pub opponent_champion: Option<String>,
    pub opponent_level: Option<i64>,
    pub opponent_items: Option<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpikeStatus {
    /// Gold still needed for the target; 0 means affordable, not reached.
    Missing(f64),
    /// Ownership of the target was observed, at this game time when known.
    Reached {
        time_sec: Option<f64>,
    },
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkillVerdict {
    Open { next: char },
    Matches,
    Deviates,
    Unknown,
}

/// The current kills, deaths and assists of the latest accepted tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kda {
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WardProgress {
    pub score: Option<f64>,
}

/// Data for one compact line in the performance card.
#[derive(Clone, Debug, PartialEq)]
pub enum ProgressLine {
    Level {
        delta: i64,
    },
    ItemValue {
        delta: f64,
        opponent: String,
    },
    Spike(SpikeStatus),
    Skill(SkillVerdict),
    Kda(Kda),
    Wards(WardProgress),
    /// The expected build window from the player's own earlier games.
    BuildWindow(WindowLine),
}

/// One build-window line: the window and where the game stands against it.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowLine {
    pub window: BuildWindow,
    pub status: WindowStatus,
}

/// Language-neutral view data; the app owns rendering and translation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressView {
    pub observed_since_sec: f64,
    pub own_gold: Option<f64>,
    pub lines: Vec<ProgressLine>,
}

/// The small post-game copy of the live summary. It contains no payload.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressSummary {
    pub game_id: i64,
    pub champion_id: i64,
    pub level_delta: Option<i64>,
    pub item_value_delta: Option<f64>,
    pub opponent_champion: Option<String>,
    pub spike: Option<SpikeStatus>,
    pub observed_at_sec: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Identity {
    session_key: String,
    generation: u64,
    game_id: Option<i64>,
    champion_id: i64,
    team: String,
    mode: ItemMode,
    variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Current {
    tick: ProgressTick,
    value_delta: Option<f64>,
    level_delta: Option<i64>,
    spike: Option<SpikeStatus>,
    skill: Option<SkillVerdict>,
    /// The window of the completed item the player is working towards.
    pending_window: Option<BuildWindow>,
    /// The last observed acquisition with its window and interval.
    observed_window: Option<(BuildWindow, f64, f64)>,
}

/// The earlier-games evidence of one confirmed context. Answers carry the
/// ticket of their request; any other ticket is a stale answer.
#[derive(Clone, Debug, PartialEq)]
struct WindowSource {
    ticket: u64,
    key: WindowKey,
    candidates: Option<Vec<Candidate>>,
    /// Own purchases and sales per answered game; one entry per game id.
    games: std::collections::BTreeMap<i64, Vec<ItemEvent>>,
}

/// The completed-item target while it is not owned yet.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tracked {
    item_id: i64,
    ordinal: usize,
    /// The last game time at which the item was observed as not owned.
    missing_at: f64,
}

/// An observed acquisition: owned at `to`, not owned at `from`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Acquired {
    item_id: i64,
    ordinal: usize,
    from: f64,
    to: f64,
}

/// Opt-in state. The default has no history and produces no requests/views.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressState {
    enabled: bool,
    account: Option<String>,
    identity: Option<Identity>,
    current: Option<Current>,
    /// Game time of the first accepted tick of this match.
    first_seen: Option<f64>,
    target_id: Option<i64>,
    target_owned: bool,
    target_seen_at: Option<f64>,
    ended: bool,
    revision: u64,
    last_inputs: Option<InputKey>,
    window: Option<WindowSource>,
    /// Monotonic across matches, so no answer can ever match a later request.
    window_tickets: u64,
    tracked: Option<Tracked>,
    acquired: Option<Acquired>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct InputKey {
    target_id: Option<i64>,
    target_full: bool,
    order: Vec<char>,
    rules: ItemContext,
}

impl ProgressState {
    /// Constructs an enabled tracker. `Default` remains disabled for opt-in
    /// semantics and avoids all state/history work until the user enables it.
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        if !enabled {
            self.clear();
        }
    }

    fn clear(&mut self) {
        self.identity = None;
        self.current = None;
        self.first_seen = None;
        self.target_id = None;
        self.target_owned = false;
        self.target_seen_at = None;
        self.ended = false;
        self.last_inputs = None;
        self.window = None;
        self.tracked = None;
        self.acquired = None;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Observe one strict, in-game tick. Returns true iff the derived view
    /// changed, including a pure opponent/inventory/KDA change.
    pub fn observe(&mut self, live: &Value, inputs: &ProgressInputs<'_>) -> bool {
        if !self.enabled {
            return false;
        }
        let Some(tick) = ProgressTick::read(live) else {
            return false;
        };
        let identity = Identity {
            session_key: tick.session_key.clone(),
            generation: tick.context_generation,
            game_id: tick.game_id,
            champion_id: tick.champion_id,
            team: tick.team.clone(),
            mode: tick.mode,
            variant: tick.mode_variant.clone(),
        };
        let new_game = self.identity.as_ref().is_some_and(|old| {
            if old.session_key == identity.session_key && old.generation == identity.generation {
                old.game_id
                    .zip(identity.game_id)
                    .is_some_and(|(a, b)| a != b)
                    || (old.champion_id != identity.champion_id)
                    || old.team != identity.team
                    || old.mode != identity.mode
                    || old.variant != identity.variant
            } else if old.champion_id != identity.champion_id
                || old.team != identity.team
                || old.mode != identity.mode
            {
                true
            } else {
                let same_game = old
                    .game_id
                    .zip(identity.game_id)
                    .is_some_and(|(a, b)| a == b);
                !same_game
                    || self
                        .current
                        .as_ref()
                        .is_some_and(|c| tick.game_time < c.tick.game_time)
            }
        });
        // The Live Client may still answer after the end phase. A known game
        // id stays authoritative even if a late tick has a different session.
        if self.ended
            && self.identity.as_ref().is_some_and(|old| {
                !new_game || old.game_id.is_some() && old.game_id == identity.game_id
            })
        {
            return false;
        }
        if new_game {
            self.reset_match(identity);
        } else if let Some(old) = self.identity.as_mut() {
            if old.game_id.is_none() {
                old.game_id = identity.game_id;
            }
            if old.session_key != identity.session_key || old.generation != identity.generation {
                old.session_key = identity.session_key.clone();
                old.generation = identity.generation;
            }
        } else {
            self.reset_match(identity);
        }
        let changed = self.update_tick(tick, inputs);
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    fn reset_match(&mut self, identity: Identity) {
        self.identity = Some(identity);
        self.current = None;
        self.first_seen = None;
        self.target_id = None;
        self.target_owned = false;
        self.target_seen_at = None;
        self.ended = false;
        self.window = None;
        self.tracked = None;
        self.acquired = None;
    }

    fn update_tick(&mut self, tick: ProgressTick, inputs: &ProgressInputs<'_>) -> bool {
        if self.first_seen.is_none() {
            self.first_seen = Some(tick.game_time);
        }
        let input_key = InputKey {
            target_id: inputs.target.map(|t| t.id),
            target_full: inputs.target.is_some_and(|t| t.full),
            order: inputs.skill_order.unwrap_or_default().to_vec(),
            rules: inputs.rules.clone(),
        };
        let input_changed = self.last_inputs.as_ref() != Some(&input_key);
        if input_changed {
            self.last_inputs = Some(input_key);
        }
        let old_target = self.target_id;
        let target = inputs
            .target
            .filter(|t| t.full && t.net_cost.is_finite() && t.net_cost >= 0.0);
        if target.map(|t| t.id) != self.target_id {
            self.target_id = target.map(|t| t.id);
            self.target_owned = false;
            self.target_seen_at = None;
        }
        if let Some(target) = target {
            self.target_owned = owns_item(tick.own_items.as_ref(), target.id);
            if self.target_owned && self.target_seen_at.is_none() {
                self.target_seen_at = Some(tick.game_time);
            }
        }
        let value_delta = opponent_value(&tick, inputs.db);
        let level_delta = tick
            .opponent_level
            .filter(|n| *n >= 1)
            .and_then(|n| (tick.own_level >= 1).then_some(tick.own_level - n));
        let valid_gold = tick.own_gold;
        let missing_gold = target.and_then(|t| Some((t.net_cost - valid_gold?).max(0.0)));
        let spike = target.map(|_| {
            if self.target_owned {
                SpikeStatus::Reached {
                    time_sec: self.target_seen_at,
                }
            } else if let Some(missing) = missing_gold {
                SpikeStatus::Missing(missing)
            } else {
                SpikeStatus::Unknown
            }
        });
        let skill = skill_status(&tick, inputs.skill_order);
        // Invalidate before deriving the new tick: even a failed replacement
        // request must never leave the old role's or patch's window visible.
        if inputs.rules.mode_variant.is_some()
            || self.current.as_ref().is_some_and(|previous| {
                let old = &previous.tick;
                old.queue_id != tick.queue_id
                    || old.own_role != tick.own_role
                    || old.mode_variant != tick.mode_variant
                    || old.game_patch.as_deref().and_then(family_of_game_version)
                        != tick.game_patch.as_deref().and_then(family_of_game_version)
                    || old.game_time > tick.game_time
            })
        {
            self.window = None;
            self.tracked = None;
            self.acquired = None;
        }
        let (pending_window, observed_window) = if tick.mode == ItemMode::Rift {
            self.track_acquisition(&tick, target, inputs);
            self.windows(inputs)
        } else {
            (None, None)
        };
        let current = Current {
            tick,
            value_delta,
            level_delta,
            spike,
            skill,
            pending_window,
            observed_window,
        };
        let changed = input_changed
            || self.current.as_ref() != Some(&current)
            || old_target != self.target_id;
        self.current = Some(current);
        changed
    }

    /// Follows the completed-item target across ticks. A target counts as
    /// acquired only when the same tracked item turns up in the inventory;
    /// a skip or plan change replaces the tracking without any success.
    fn track_acquisition(
        &mut self,
        tick: &ProgressTick,
        target: Option<TargetFact>,
        inputs: &ProgressInputs<'_>,
    ) {
        let Some(items) = tick.own_items.as_ref() else {
            return;
        };
        if self
            .acquired
            .is_some_and(|a| !owns_item(Some(items), a.item_id))
        {
            self.acquired = None;
        }
        if let Some(tracked) = self
            .tracked
            .take()
            .filter(|t| owns_item(Some(items), t.item_id))
        {
            self.acquired = Some(Acquired {
                item_id: tracked.item_id,
                ordinal: tracked.ordinal,
                from: tracked.missing_at,
                to: tick.game_time,
            });
        }
        let open = target.filter(|t| !owns_item(Some(items), t.id));
        let Some(target) = open else {
            return;
        };
        // The target is not owned, so the completed count excludes it.
        // `completed_count` saturates at `usize::MAX` for absurd stack counts;
        // the next ordinal of such an inventory is unknown, not 0.
        let Some(ordinal) = build_window::completed_count(Some(items), inputs.db, inputs.rules)
            .and_then(|owned| owned.checked_add(1))
        else {
            return;
        };
        self.tracked = Some(Tracked {
            item_id: target.id,
            ordinal,
            missing_at: tick.game_time,
        });
    }

    fn windows(
        &self,
        inputs: &ProgressInputs<'_>,
    ) -> (Option<BuildWindow>, Option<(BuildWindow, f64, f64)>) {
        let Some(source) = self.window.as_ref() else {
            return (None, None);
        };
        if source.games.len() < build_window::MIN_GAMES
            || inputs.db.rules_patch().and_then(family_of_game_version) != Some(source.key.patch)
            || inputs.rules.mode_variant.is_some()
        {
            return (None, None);
        }
        let of = |item_id, ordinal| {
            build_window::window(
                source.games.values().map(Vec::as_slice),
                inputs.db,
                inputs.rules,
                ordinal,
                item_id,
            )
        };
        let pending = self.tracked.and_then(|t| of(t.item_id, t.ordinal));
        let observed = self
            .acquired
            .and_then(|a| of(a.item_id, a.ordinal).map(|w| (w, a.from, a.to)));
        (pending, observed)
    }

    /// The history read for the current confirmed context, once per context.
    /// `None` while the card is off, outside the Rift, without a bound
    /// account or before champion, queue, role and patch are all known. An
    /// explicit mode variant blocks it: the stored history carries no
    /// variant, so no earlier game can prove it.
    pub fn window_request(&mut self) -> Option<WindowRequest> {
        if !self.enabled || self.ended {
            return None;
        }
        if self.window.is_some() || self.last_inputs.as_ref()?.rules.mode_variant.is_some() {
            return None;
        }
        let tick = &self.current.as_ref()?.tick;
        let key = tick.window_key(self.account.as_deref()?)?;
        let started_at_ms = tick.observed_at_ms? - tick.game_time * 1000.0;
        let game_id = self.identity.as_ref()?.game_id;
        self.window_tickets = self.window_tickets.wrapping_add(1);
        self.window = Some(WindowSource {
            ticket: self.window_tickets,
            key: key.clone(),
            candidates: None,
            games: Default::default(),
        });
        Some(WindowRequest {
            ticket: self.window_tickets,
            key,
            game_id,
            started_at_ms,
        })
    }

    /// Whether answers of this ticket still belong to the running context.
    pub fn window_current(&self, ticket: u64) -> bool {
        self.enabled && !self.ended && self.window.as_ref().is_some_and(|w| w.ticket == ticket)
    }

    /// The history answer of a request: the timelines to ask for. A stale
    /// ticket or a second answer yields none.
    pub fn window_history(
        &mut self,
        request: &WindowRequest,
        rows: &[HistoryRow],
    ) -> Vec<Candidate> {
        if !self.window_current(request.ticket) {
            return Vec::new();
        }
        let Some(source) = self
            .window
            .as_mut()
            .filter(|w| w.key == request.key && w.candidates.is_none())
        else {
            return Vec::new();
        };
        let picked = build_window::candidates(rows, request);
        source.candidates = Some(picked.clone());
        picked
    }

    /// One timeline answer. Returns true when it added evidence; the caller
    /// then re-derives the view. Stale, foreign or repeated answers are
    /// dropped.
    pub fn window_timeline(&mut self, ticket: u64, game_id: i64, timeline: &Timeline) -> bool {
        if !self.window_current(ticket) {
            return false;
        }
        let Some(source) = self.window.as_mut() else {
            return false;
        };
        // The preview mock tags its answer; a tag of another game is no answer.
        if timeline.game_id.get().is_some_and(|tag| tag != game_id) {
            return false;
        }
        let Some(candidate) = source
            .candidates
            .as_ref()
            .and_then(|all| all.iter().find(|c| c.game_id == game_id))
            .copied()
        else {
            return false;
        };
        if source.games.contains_key(&game_id) {
            return false;
        }
        source.games.insert(
            game_id,
            build_window::item_events(timeline, candidate.participant_id),
        );
        true
    }

    /// Recompute all derived values without fabricating a new live tick.
    pub fn rederive(&mut self, inputs: &ProgressInputs<'_>) -> bool {
        if !self.enabled || self.ended {
            return false;
        }
        let Some(current) = &self.current else {
            return false;
        };
        let changed = self.update_tick(current.tick.clone(), inputs);
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// End the live phase but retain the last derived facts for post-game copy.
    pub fn end(&mut self) {
        self.ended = true;
        // Only the observed progress is retained for post-game copy.
        self.window = None;
        self.tracked = None;
        self.acquired = None;
        if let Some(current) = &mut self.current {
            current.pending_window = None;
            current.observed_window = None;
        }
    }

    /// Binds the tracker to the account. A changed non-empty account is a hard
    /// boundary; an empty account only pauses external history requests.
    pub fn bind_account(&mut self, puuid: &str) -> bool {
        let puuid = puuid.trim();
        if puuid.is_empty() {
            return false;
        }
        if self.account.as_deref() == Some(puuid) {
            return false;
        }
        if self.account.is_some() {
            self.clear();
        }
        self.account = Some(puuid.to_owned());
        true
    }

    pub fn view(&self) -> Option<ProgressView> {
        if !self.enabled || self.ended {
            return None;
        }
        let current = self.current.as_ref()?;
        let since = self.first_seen.unwrap_or(current.tick.game_time);
        // The K/D/A line is the current total of this tick, not a change
        // between samples: plan 5 asks for the current stand.
        let kda = current.tick.own_kda.map(|[kills, deaths, assists]| Kda {
            kills,
            deaths,
            assists,
        });
        let mut lines = Vec::new();
        if let Some(delta) = current.level_delta {
            lines.push(ProgressLine::Level { delta });
        }
        if let (Some(delta), Some(name)) =
            (current.value_delta, current.tick.opponent_champion.clone())
        {
            lines.push(ProgressLine::ItemValue {
                delta,
                opponent: name,
            });
        }
        if current.tick.mode == ItemMode::Rift {
            // The spike line carries the missing gold; it is not repeated.
            // Build-window and ward facts describe Rift-specific comparisons;
            // alternate modes must not inherit those concepts from a stale board.
            if let Some(spike) = current.spike {
                lines.push(ProgressLine::Spike(spike));
            }
            lines.push(ProgressLine::Wards(WardProgress {
                score: current.tick.own_ward_score,
            }));
            // On the acquisition tick the verdict wins over an already
            // advanced plan. Afterwards a proven next window takes its place.
            if let Some((window, from_sec, to_sec)) =
                current.observed_window.as_ref().filter(|(_, _, to)| {
                    *to == current.tick.game_time || current.pending_window.is_none()
                })
            {
                let (window, from_sec, to_sec) = (window.clone(), *from_sec, *to_sec);
                let verdict = build_window::classify(&window, from_sec, to_sec);
                lines.push(ProgressLine::BuildWindow(WindowLine {
                    window,
                    status: WindowStatus::Observed {
                        from_sec,
                        to_sec,
                        verdict,
                    },
                }));
            } else if let Some(window) = current.pending_window.clone() {
                lines.push(ProgressLine::BuildWindow(WindowLine {
                    window,
                    status: WindowStatus::Pending {
                        now_sec: current.tick.game_time,
                    },
                }));
            }
        }
        if let Some(skill) = current.skill {
            lines.push(ProgressLine::Skill(skill));
        }
        if let Some(kda) = kda {
            lines.push(ProgressLine::Kda(kda));
        }
        Some(ProgressView {
            observed_since_sec: since,
            own_gold: current.tick.own_gold,
            lines,
        })
    }

    pub fn summary(&self, game_id: i64, champion_id: i64) -> Option<ProgressSummary> {
        let identity = self.identity.as_ref()?;
        (identity.game_id == Some(game_id) && identity.champion_id == champion_id)
            .then(|| self.current_summary())?
    }

    pub fn current_summary(&self) -> Option<ProgressSummary> {
        let identity = self.identity.as_ref()?;
        let game_id = identity.game_id?;
        let current = self.current.as_ref()?;
        let champion_id = identity.champion_id;
        Some(ProgressSummary {
            game_id,
            champion_id,
            level_delta: current.level_delta,
            item_value_delta: current.value_delta,
            opponent_champion: current.tick.opponent_champion.clone(),
            spike: current.spike,
            observed_at_sec: current.tick.game_time,
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

impl ProgressTick {
    fn window_key(&self, account: &str) -> Option<WindowKey> {
        if self.mode != ItemMode::Rift
            || self.mode_variant.is_some()
            || crate::context::mode(self.queue_id, &self.mode_name) != "RIFT"
        {
            return None;
        }
        Some(WindowKey {
            account: account.to_owned(),
            champion_id: self.champion_id,
            queue_id: self.queue_id?,
            role: self.own_role.as_deref().and_then(canonical_role)?,
            patch: family_of_game_version(self.game_patch.as_deref()?)?,
        })
    }

    /// Strictly validates the live wire. Numeric fallback fields are not
    /// evidence for performance; the explicit validity block is required.
    pub fn read(live: &Value) -> Option<Self> {
        if live["inGame"] != Value::Bool(true) {
            return None;
        }
        let game_time = live["gameTime"]
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)?;
        let session_key = live["sessionKey"]
            .as_str()
            .filter(|s| !s.is_empty())?
            .to_owned();
        let generation = live["contextGeneration"].as_u64()?;
        let mode_name = live["mode"].as_str()?.to_owned();
        let mode = ItemMode::known(&mode_name)?;
        let team = live["team"]
            .as_str()
            .filter(|s| matches!(*s, "ORDER" | "CHAOS"))?
            .to_owned();
        let champion_id = live["championId"].as_i64().filter(|n| *n > 0)?;
        let players = live["players"].as_array()?;
        let mut keys = BTreeSet::new();
        let mut me = None;
        for player in players {
            let key = player["key"].as_str().filter(|s| !s.is_empty())?;
            if !keys.insert(key) {
                return None;
            }
            if !matches!(player["team"].as_str(), Some("ORDER" | "CHAOS")) {
                return None;
            }
            if player["isMe"] == Value::Bool(true) {
                if me.is_some() {
                    return None;
                }
                me = Some(player);
            }
        }
        let me = me?;
        let own_level = me["level"].as_i64().filter(|n| *n >= 0)?;
        let own_role = me["position"]
            .as_str()
            .and_then(canonical_role)
            .map(str::to_owned)
            .or_else(|| {
                live["role"]
                    .as_str()
                    .and_then(canonical_role)
                    .map(str::to_owned)
            });
        let validity = &live["validity"];
        let own_gold = (validity["gold"] == Value::Bool(true))
            .then(|| live["gold"].as_f64())
            .flatten()
            .filter(|n| n.is_finite() && *n >= 0.0);
        let own_kda = (validity["scores"] == Value::Bool(true))
            .then(|| {
                Some([
                    me["kills"].as_i64().filter(|n| *n >= 0)?,
                    me["deaths"].as_i64().filter(|n| *n >= 0)?,
                    me["assists"].as_i64().filter(|n| *n >= 0)?,
                ])
            })
            .flatten();
        let own_ward_score = me["wardScore"]
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0);
        let abilities = (validity["abilities"] == Value::Bool(true))
            .then(|| {
                Some([
                    live["abilities"]["Q"].as_i64().filter(|n| *n >= 0)?,
                    live["abilities"]["W"].as_i64().filter(|n| *n >= 0)?,
                    live["abilities"]["E"].as_i64().filter(|n| *n >= 0)?,
                    live["abilities"]["R"].as_i64().filter(|n| *n >= 0)?,
                    live["abilities"]["level"].as_i64().filter(|n| *n >= 1)?,
                ])
            })
            .flatten();
        let own_items = me.get("items").cloned().filter(|v| v.is_array());
        let opponent = find_opponent(players, &team, own_role.as_deref());
        Some(Self {
            game_time,
            session_key,
            context_generation: generation,
            game_id: live["gameId"].as_i64().filter(|n| *n > 0),
            queue_id: live["queueId"].as_i64().filter(|n| *n > 0),
            game_patch: live["gamePatch"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            observed_at_ms: live["observedAtUnixMs"]
                .as_f64()
                .filter(|n| n.is_finite() && *n > 0.0),
            champion_id,
            mode,
            mode_name,
            mode_variant: live["modeVariant"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            team,
            own_role,
            own_level,
            own_gold,
            own_items,
            own_kda,
            abilities,
            own_ward_score,
            opponent_champion: opponent.and_then(|p| {
                p["champion"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            }),
            opponent_level: opponent.and_then(|p| p["level"].as_i64().filter(|n| *n >= 1)),
            opponent_items: opponent
                .and_then(|p| p.get("items").cloned())
                .filter(|v| v.is_array()),
        })
    }
}

fn find_opponent<'a>(players: &'a [Value], team: &str, role: Option<&str>) -> Option<&'a Value> {
    if team != "ORDER" && team != "CHAOS" {
        return None;
    }
    let other = if team == "ORDER" { "CHAOS" } else { "ORDER" };
    let candidates: Vec<&Value> = players
        .iter()
        .filter(|p| {
            p["team"].as_str() == Some(other)
                && role.is_some_and(|r| p["position"].as_str().and_then(canonical_role) == Some(r))
        })
        .collect();
    (candidates.len() == 1).then(|| candidates[0])
}

fn opponent_value(tick: &ProgressTick, db: &ItemDb) -> Option<f64> {
    let own = item_diff::inventory_value(tick.own_items.as_ref()?, db)?;
    let other = item_diff::inventory_value(tick.opponent_items.as_ref()?, db)?;
    Some(own - other)
}

fn owns_item(items: Option<&Value>, id: i64) -> bool {
    items.and_then(Value::as_array).is_some_and(|rows| {
        rows.iter()
            .any(|row| row["id"].as_i64() == Some(id) && row["count"].as_i64().unwrap_or(1) > 0)
    })
}

fn skill_status(tick: &ProgressTick, order: Option<&[char]>) -> Option<SkillVerdict> {
    let [q, w, e, r, level] = tick.abilities?;
    let order = order?;
    let ranks = [q, w, e, r];
    if !(1..=18).contains(&level)
        || ranks
            .iter()
            .zip(SKILL_CAPS)
            .any(|(&rank, (_, cap))| rank > cap)
    {
        return None;
    }
    let Some(prefix) = order.get(..level as usize) else {
        return Some(SkillVerdict::Unknown);
    };
    let spent: i64 = ranks.iter().sum();
    if spent < level {
        let next = crate::overlay::skills::next_saved_point(order, ranks.map(|rank| rank as u8));
        return Some(next.map_or(SkillVerdict::Unknown, |next| SkillVerdict::Open { next }));
    }
    if spent > level {
        return Some(SkillVerdict::Unknown);
    }
    let mut expected = [0; 4];
    for key in prefix {
        let Some(index) = SKILL_CAPS.iter().position(|(skill, _)| skill == key) else {
            return Some(SkillVerdict::Unknown);
        };
        expected[index] += 1;
    }
    Some(if ranks == expected {
        SkillVerdict::Matches
    } else {
        SkillVerdict::Deviates
    })
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn strict_tick_rejects_missing_validity_and_duplicate_keys() {
        let player =
            serde_json::json!({"key":"me","team":"ORDER","isMe":true,"level":1,"items":[]});
        let mut live = serde_json::json!({"inGame":true,"gameTime":1.0,"sessionKey":"s","contextGeneration":1,"mode":"RIFT","team":"ORDER","championId":1,"players":[player]});
        assert_eq!(ProgressTick::read(&live).unwrap().own_gold, None);
        live["players"] = serde_json::json!([{"key":"me","team":"ORDER","isMe":true},{"key":"me","team":"CHAOS","isMe":false}]);
        assert!(ProgressTick::read(&live).is_none());
    }
}
