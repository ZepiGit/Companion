//! Deterministic enemy-jungler probability estimator on the 61-node Rift graph.
//!
//! A reconstruction of Scoutr's `coach_core.jungler_estimate` derived from its
//! bytecode. The parity is with the static source; the original executable was
//! never run. Parameters, graph order
//! and arithmetic order are intentional. In particular, transition uses
//! `moving * (w / total)`. Movement uses monotonic time. Sightings use Unix time
//! only for deduplication and heading. Death, respawn and inferred base trips
//! preserve `unseen_s`.

use crate::jungle_map::{
    graph, nearest_index, Side, BARON_PIT, DRAGON_PIT, LOCATIONS, LOCATION_COUNT,
};
use crate::jungle_objectives::{ObjectiveFacts, STATUS_ALIVE};
use serde::Serialize;
use std::sync::LazyLock;

const STEP_INTERVAL_S: f64 = 0.5;
const BROADCAST_INTERVAL_S: f64 = 1.0;
const MAX_STEP_DT_S: f64 = 2.0;
const LEAVE_CAP: f64 = 0.5;
const REACH_SLACK_S: f64 = 2.0;
const COLLAPSE_ALPHA_MIN: f64 = 0.4;
const COLLAPSE_ALPHA_MAX: f64 = 0.95;
const COLLAPSE_SIGMA_FRAC: f64 = 0.06;
const TRAIL_WINDOW_S: f64 = 2.0;
const MIN_HEADING_FRAC: f64 = 0.04;
const HEADING_LEAD_S: f64 = 1.5;
const HEADING_LOBE_WEIGHT: f64 = 0.8;
const PRIOR_MIX_PER_S: f64 = 0.01;
const MOTIVE_BASE: f64 = 1.0;
const HIS_CAMP_WEIGHTS: [f64; 3] = [2.2, 1.5, 1.1];
const OUR_CAMP_WEIGHTS: [f64; 3] = [1.5, 1.3, 1.05];
const OUR_BASE_WEIGHT: f64 = 0.15;
const HIS_BASE_WEIGHT: f64 = 0.5;
const OBJECTIVE_ALIVE_WEIGHT: f64 = 2.0;
const OBJECTIVE_WINDOW_WEIGHT: f64 = 1.4;
const OBJECTIVE_WINDOW_S: f64 = 45.0;
const GRUBS_ALIVE_WEIGHT: f64 = 2.4;
const SCUTTLE_WEIGHT: f64 = 1.8;
const SCUTTLE_START_S: f64 = 195.0;
const SCUTTLE_END_S: f64 = 840.0;
const PHASE_MID_S: f64 = 840.0;
const PHASE_LATE_S: f64 = 1500.0;
const STAT_TRUST_MIN_GAME_TIME_S: f64 = 100.0;
const CS_BURST_WINDOW_S: f64 = 6.0;
const CS_BURST_MIN: i64 = 1;
// max(camp_cs_values) is 5 (raptors), so max(6, max_camp + 1) = 6.
const LANE_WAVE_MIN_DELTA: i64 = 6;
const LANE_WAVE_MIN_SPAN_S: f64 = 4.0;
const CS_CAMP_WEIGHT: f64 = 2.5;
const CS_LANE_WEIGHT: f64 = 2.0;
const ITEM_GOLD_MIN_DELTA: i64 = 100;
const BASE_TRIP_MIX: f64 = 0.85;
const RECALL_MIX_AFTER_S: f64 = 12.0;
const RECALL_MIX_PER_S: f64 = 0.02;
const RECALL_SCALES: [f64; 3] = [0.8, 1.0, 1.2];
const RECALL_MIX_CAP: f64 = 0.2;
const CELL_FLOOR: f64 = 0.02;
const RENDER_FLOOR_GAME_TIME_S: f64 = 75.0;
// The source declares suppress_sighted_s = 2.5, but the kernel never reads it.

type Mass = [f64; LOCATION_COUNT];
type Reachable = Option<[bool; LOCATION_COUNT]>;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct ObjectiveFact {
    pub status: Option<String>,
    pub respawn_in: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct JunglerFacts {
    pub enemy_side: String,
    pub is_dead: bool,
    pub respawn_timer: f64,
    pub cs: Option<i64>,
    pub level: Option<i64>,
    pub item_gold: Option<i64>,
    pub item_count: Option<i64>,
    pub tracked: bool,
    pub dragon: ObjectiveFact,
    pub baron: ObjectiveFact,
    pub herald: ObjectiveFact,
    pub grubs: ObjectiveFact,
}

/// The objective facts a caller derived (`jungle_objectives::derive`) fill
/// the objective fields; everything else keeps its default for the caller
/// to name explicitly.
impl From<ObjectiveFacts> for JunglerFacts {
    fn from(objectives: ObjectiveFacts) -> Self {
        Self {
            dragon: objectives.dragon,
            baron: objectives.baron,
            herald: objectives.herald,
            grubs: objectives.grubs,
            ..Default::default()
        }
    }
}

/// One detection. Position is a fraction of the analyzed crop. The vision
/// detector's output type: one struct, so no field copy between detector
/// and estimator.
#[derive(Clone, Debug, PartialEq)]
pub struct Sighting {
    pub champion: String,
    pub x: f64,
    pub y: f64,
    /// Combined image similarity (0.7 TM + 0.3 histogram). Not a probability.
    pub confidence: f64,
    pub timestamp: f64,
}

pub(crate) struct Input<'a> {
    pub now: f64,
    pub timestamp: f64,
    pub game_time: Option<f64>,
    pub game_epoch: u64,
    pub champion: Option<&'a str>,
    pub facts: &'a JunglerFacts,
    pub sighting: Option<Sighting>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HeatCell {
    pub x: f64,
    pub y: f64,
    pub p: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProbabilityFrame {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub champion: String,
    pub cells: Vec<HeatCell>,
    pub unseen_s: f64,
    pub spread: f64,
    pub is_dead: bool,
    pub respawn_in_s: Option<f64>,
    pub game_time: Option<f64>,
    pub timestamp: f64,
}

#[derive(Clone, Copy, Debug)]
struct PendingSighting {
    x: f64,
    y: f64,
    confidence: f64,
    timestamp: f64,
}

/// State for a single match. Vectors keep their allocation across resets. Evidence
/// is kept only within its two- and six-second source windows. The posterior,
/// kernels, transition scratch and reachability use fixed-size arrays. There is no RNG.
pub(crate) struct Estimator {
    p: Mass,
    epoch: Option<u64>,
    champion: Option<String>,
    game_time: Option<f64>,
    our_side: Side,
    seeded: bool,
    was_dead: bool,
    emitted: bool,
    last_step: f64,
    last_broadcast: Option<f64>,
    last_now: f64,
    last_timestamp: f64,
    anchor: Option<(usize, f64)>,
    unseen_s: f64,
    trail: Vec<(f64, f64, f64)>,
    pending: Option<PendingSighting>,
    last_trail: Option<f64>,
    last_applied: Option<f64>,
    ever_sighted: bool,
    stats_trusted: bool,
    cs_base: Option<i64>,
    item_gold_base: Option<i64>,
    item_count_base: Option<i64>,
    cs_events: Vec<(f64, i64)>,
}

impl Estimator {
    pub fn new(now: f64) -> Self {
        Self {
            p: [0.0; LOCATION_COUNT],
            epoch: None,
            champion: None,
            game_time: None,
            our_side: Side::Blue,
            seeded: false,
            was_dead: false,
            emitted: false,
            last_step: now,
            last_broadcast: None,
            last_now: now,
            last_timestamp: 0.0,
            anchor: None,
            unseen_s: 0.0,
            trail: Vec::with_capacity(64),
            pending: None,
            last_trail: None,
            last_applied: None,
            ever_sighted: false,
            stats_trusted: false,
            cs_base: None,
            item_gold_base: None,
            item_count_base: None,
            cs_events: Vec::with_capacity(16),
        }
    }

    fn reset(&mut self, now: f64) {
        self.p.fill(0.0);
        self.seeded = false;
        self.was_dead = false;
        self.emitted = false;
        self.last_step = now;
        self.last_broadcast = None;
        self.anchor = None;
        self.unseen_s = 0.0;
        self.clear_evidence();
        self.last_trail = None;
        self.last_applied = None;
        self.ever_sighted = false;
        self.reset_stats();
    }

    fn clear_evidence(&mut self) {
        self.trail.clear();
        self.pending = None;
    }

    fn reset_stats(&mut self) {
        self.stats_trusted = false;
        self.cs_base = None;
        self.item_gold_base = None;
        self.item_count_base = None;
        self.cs_events.clear();
    }

    /// Clears the state once and keeps the latest champion, game and wall-clock
    /// context. The next update re-seeds, even when the game epoch is unchanged.
    pub fn clear(&mut self) -> Option<ProbabilityFrame> {
        let emitted = self.emitted;
        self.reset(self.last_now);
        if !emitted {
            return None;
        }
        Some(self.frame(Vec::new(), 0.0, false, None, self.last_timestamp))
    }

    #[cfg(test)]
    fn posterior(&self) -> &Mass {
        &self.p
    }

    pub fn update(&mut self, input: Input<'_>) -> Option<ProbabilityFrame> {
        let Input {
            now,
            timestamp,
            game_time,
            game_epoch,
            champion,
            facts,
            sighting,
        } = input;
        // A deliberate deviation from the original. A non-finite game time counts as
        // unknown, and unusable sightings are dropped. Otherwise NaN would poison the
        // posterior for good. Finite inputs stay bit-identical to Scoutr.
        let game_time = game_time.filter(|time| time.is_finite());
        let sighting = sighting.filter(|s| {
            s.timestamp.is_finite()
                && s.confidence.is_finite()
                && (0.0..=1.0).contains(&s.x)
                && (0.0..=1.0).contains(&s.y)
        });
        self.last_now = now;
        self.last_timestamp = timestamp;
        if self.epoch != Some(game_epoch) {
            self.epoch = Some(game_epoch);
            self.reset(now);
        }
        self.game_time = game_time;
        if let Some(champion) = champion {
            if self.champion.as_deref() != Some(champion) {
                self.champion = Some(champion.to_owned());
            }
        }
        self.our_side = enemy_side(facts).opposite();
        let sensor = champion.is_some() && facts.tracked;
        if facts.is_dead {
            self.enter_dead(now);
            return self.due(now, timestamp, facts, true);
        }
        if self.was_dead {
            self.was_dead = false;
            self.seed_fountain(facts, now);
        }
        if !self.seeded {
            if game_time.is_none_or(|time| time <= RENDER_FLOOR_GAME_TIME_S) {
                self.seed_fountain(facts, now);
            } else {
                self.seed_prior(facts, game_time, now);
            }
        }
        if sensor {
            self.record(sighting, champion);
        }
        let dt = now - self.last_step;
        if dt >= STEP_INTERVAL_S {
            self.last_step = now;
            self.step(dt.min(MAX_STEP_DT_S), now, game_time, facts, sensor);
        }
        self.due(now, timestamp, facts, !sensor)
    }

    fn step(&mut self, dt: f64, now: f64, gt: Option<f64>, facts: &JunglerFacts, sensor: bool) {
        let motive = self.motive(facts, gt);
        self.p = transition(&self.p, dt, &motive);
        self.gate(now, facts);
        // The gate may release the anchor, so this mask must be computed after gating.
        let reach = self.reachable(now, facts);
        let pending = if sensor { self.pending } else { None };
        if let Some(pending) = pending {
            self.collapse(pending, now);
            self.pending = None;
            self.last_applied = Some(pending.timestamp);
            self.unseen_s = 0.0;
            self.ever_sighted = true;
        } else {
            if !sensor {
                self.pending = None;
            }
            self.unseen_s += dt;
            if sensor {
                self.emission(dt, &motive, reach.as_ref());
            }
        }
        self.stat(facts, gt, now, reach.as_ref(), pending.is_some());
        self.recall(dt, gt, facts);
        self.finalize(&motive);
    }

    fn gate(&mut self, now: f64, facts: &JunglerFacts) {
        let Some((a, at)) = self.anchor else {
            return;
        };
        let budget = self.budget(now, at);
        let g = graph();
        if g.row_max[a] <= budget {
            self.anchor = None;
            return;
        }
        let exception = self.fountain_exception(facts);
        let mut changed = false;
        for (j, p) in self.p.iter_mut().enumerate() {
            if g.travel_times[a][j] > budget && Some(j) != exception && *p != 0.0 {
                *p = 0.0;
                changed = true;
            }
        }
        if changed {
            renorm(&mut self.p);
        }
    }

    fn reachable(&self, now: f64, facts: &JunglerFacts) -> Reachable {
        let (a, at) = self.anchor?;
        let budget = self.budget(now, at);
        let mut mask = graph().travel_times[a].map(|time| time <= budget);
        if let Some(i) = self.fountain_exception(facts) {
            mask[i] = true;
        }
        Some(mask)
    }

    fn budget(&self, now: f64, at: f64) -> f64 {
        (now - at) + REACH_SLACK_S
    }

    fn fountain_exception(&self, facts: &JunglerFacts) -> Option<usize> {
        (self.unseen_s > RECALL_MIX_AFTER_S).then(|| fountain(facts))
    }

    fn collapse(&mut self, pending: PendingSighting, now: f64) {
        let kernel = self.kernel(pending);
        let floor = crate::jungle_vision::MIN_CLASSIFICATION_CONFIDENCE;
        let alpha =
            ((pending.confidence - floor) / floor).clamp(COLLAPSE_ALPHA_MIN, COLLAPSE_ALPHA_MAX);
        let prior = normalized(self.p);
        for ((p, prior), kernel) in self.p.iter_mut().zip(prior).zip(kernel) {
            *p = (1.0 - alpha) * prior + alpha * kernel;
        }
        self.anchor = Some((nearest_index(pending.x, pending.y), now));
    }

    fn kernel(&self, pending: PendingSighting) -> Mass {
        let two_sigma_sq = 2.0 * COLLAPSE_SIGMA_FRAC * COLLAPSE_SIGMA_FRAC;
        let lead = self.heading(pending);
        let mut kernel = [0.0; LOCATION_COUNT];
        for (i, location) in LOCATIONS.iter().enumerate() {
            let dx = location.x - pending.x;
            let dy = location.y - pending.y;
            let mut value = (-(dx * dx + dy * dy) / two_sigma_sq).exp();
            if let Some((x, y)) = lead {
                let dx = location.x - x;
                let dy = location.y - y;
                let lobe = HEADING_LOBE_WEIGHT * (-(dx * dx + dy * dy) / two_sigma_sq).exp();
                if lobe > value {
                    value = lobe;
                }
            }
            kernel[i] = value;
        }
        let total = sum(&kernel);
        if total <= 0.0 {
            kernel.fill(0.0);
            kernel[nearest_index(pending.x, pending.y)] = 1.0;
        } else {
            renorm(&mut kernel);
        }
        kernel
    }

    fn heading(&self, pending: PendingSighting) -> Option<(f64, f64)> {
        if self.trail.len() < 3 {
            return None;
        }
        let first = self.trail.first()?;
        let last = self.trail.last()?;
        if (last.1 - first.1).hypot(last.2 - first.2) < MIN_HEADING_FRAC {
            return None;
        }
        let n = self.trail.len() as f64;
        let mt = self.trail.iter().fold(0.0, |s, t| s + t.0) / n;
        let mx = self.trail.iter().fold(0.0, |s, t| s + t.1) / n;
        let my = self.trail.iter().fold(0.0, |s, t| s + t.2) / n;
        let vt = self.trail.iter().fold(0.0, |s, t| s + (t.0 - mt).powi(2));
        if vt <= 0.0 {
            return None;
        }
        let vx = self
            .trail
            .iter()
            .fold(0.0, |s, t| s + (t.0 - mt) * (t.1 - mx))
            / vt;
        let vy = self
            .trail
            .iter()
            .fold(0.0, |s, t| s + (t.0 - mt) * (t.2 - my))
            / vt;
        Some((
            pending.x + vx * HEADING_LEAD_S,
            pending.y + vy * HEADING_LEAD_S,
        ))
    }

    fn emission(&mut self, dt: f64, motive: &Mass, reach: Option<&[bool; LOCATION_COUNT]>) {
        let survival = &SURVIVALS[self.our_side.index()];
        for (p, survival) in self.p.iter_mut().zip(survival) {
            if *p > 0.0 {
                *p *= survival.powf(dt);
            }
        }
        renorm(&mut self.p);
        let eps = (PRIOR_MIX_PER_S * dt).clamp(0.0, 1.0);
        if eps <= 0.0 {
            return;
        }
        let mut prior = *motive;
        if let Some(reach) = reach {
            for (p, allowed) in prior.iter_mut().zip(reach) {
                if !allowed {
                    *p = 0.0;
                }
            }
        }
        let prior = normalized(prior);
        for (p, prior) in self.p.iter_mut().zip(prior) {
            *p = (1.0 - eps) * *p + eps * prior;
        }
    }

    fn stat(
        &mut self,
        facts: &JunglerFacts,
        gt: Option<f64>,
        now: f64,
        reach: Option<&[bool; LOCATION_COUNT]>,
        seen: bool,
    ) {
        let placeholder = facts.level == Some(1)
            && facts.cs == Some(0)
            && gt.is_some_and(|time| time > STAT_TRUST_MIN_GAME_TIME_S);
        if !self.ever_sighted || placeholder {
            self.reset_stats();
            return;
        }
        if !self.stats_trusted {
            self.stats_trusted = true;
            self.cs_base = facts.cs;
            self.item_gold_base = facts.item_gold;
            self.item_count_base = facts.item_count;
            return;
        }
        if let Some(cs) = facts.cs {
            if let Some(base) = self.cs_base {
                // Python integers do not overflow. Saturate here instead of panicking.
                let delta = cs.saturating_sub(base);
                self.cs_base = Some(cs);
                if delta > 0 && !seen {
                    self.cs_evidence(delta, now, reach);
                }
            } else {
                self.cs_base = Some(cs);
            }
        }
        let mut trip = false;
        if let Some(gold) = facts.item_gold {
            if let Some(base) = self.item_gold_base {
                if gold.saturating_sub(base) >= ITEM_GOLD_MIN_DELTA {
                    trip = true;
                }
            }
            self.item_gold_base = Some(gold);
        }
        if let Some(count) = facts.item_count {
            if self.item_count_base.is_some_and(|base| count > base) {
                trip = true;
            }
            self.item_count_base = Some(count);
        }
        if trip && !seen {
            self.base_trip(facts, now);
        }
    }

    fn cs_evidence(&mut self, delta: i64, now: f64, reach: Option<&[bool; LOCATION_COUNT]>) {
        self.cs_events.push((now, delta));
        let cut = now - CS_BURST_WINDOW_S;
        self.cs_events.retain(|event| event.0 >= cut);
        let gain = self
            .cs_events
            .iter()
            .fold(0i64, |sum, event| sum.saturating_add(event.1));
        let span = self.cs_events.last().map_or(0.0, |event| event.0)
            - self.cs_events.first().map_or(0.0, |event| event.0);
        let lanes = &graph().lane_indices;
        if gain >= LANE_WAVE_MIN_DELTA
            && span >= LANE_WAVE_MIN_SPAN_S
            && lanes.iter().any(|&i| allowed(reach, i))
        {
            self.boost(lanes, CS_LANE_WEIGHT, reach);
            self.cs_events.clear();
            return;
        }
        let camps = &graph().camp_indices;
        if gain >= CS_BURST_MIN && camps.iter().any(|&i| allowed(reach, i)) {
            self.boost(camps, CS_CAMP_WEIGHT, reach);
        }
    }

    fn boost(&mut self, indices: &[usize], weight: f64, reach: Option<&[bool; LOCATION_COUNT]>) {
        for &i in indices {
            if allowed(reach, i) {
                self.p[i] *= weight;
            }
        }
        // Left unnormalized. Item and recall mixing run before finalization.
    }

    fn base_trip(&mut self, facts: &JunglerFacts, now: f64) {
        self.mix_to_fountain(facts, BASE_TRIP_MIX);
        self.anchor = Some((fountain(facts), now));
    }

    fn mix_to_fountain(&mut self, facts: &JunglerFacts, mix: f64) {
        let i = fountain(facts);
        for p in &mut self.p {
            *p *= 1.0 - mix;
        }
        self.p[i] += mix;
    }

    fn recall(&mut self, dt: f64, gt: Option<f64>, facts: &JunglerFacts) {
        if self.unseen_s <= RECALL_MIX_AFTER_S || self.base_mass(facts) >= RECALL_MIX_CAP {
            return;
        }
        let mix = (RECALL_MIX_PER_S * dt * RECALL_SCALES[phase(gt)]).clamp(0.0, 1.0);
        if mix <= 0.0 {
            return;
        }
        self.mix_to_fountain(facts, mix);
    }

    fn base_mass(&self, facts: &JunglerFacts) -> f64 {
        graph().base_indices[enemy_side(facts).index()]
            .iter()
            .fold(0.0, |s, &i| s + self.p[i])
    }

    fn finalize(&mut self, motive: &Mass) {
        let mut total = 0.0;
        for &value in &self.p {
            if !value.is_finite() || value < 0.0 {
                total = 0.0;
                break;
            }
            total += value;
        }
        if total <= 0.0 {
            self.p = normalized(*motive);
            self.anchor = None;
            return;
        }
        renorm(&mut self.p);
    }

    fn record(&mut self, sighting: Option<Sighting>, champion: Option<&str>) {
        let Some(sighting) = sighting else {
            return;
        };
        if Some(sighting.champion.as_str()) != champion {
            return;
        }
        if self.last_trail.is_some_and(|ts| sighting.timestamp <= ts)
            || self.last_applied.is_some_and(|ts| sighting.timestamp <= ts)
        {
            return;
        }
        self.last_trail = Some(sighting.timestamp);
        self.trail
            .push((sighting.timestamp, sighting.x, sighting.y));
        let cut = sighting.timestamp - TRAIL_WINDOW_S;
        self.trail.retain(|point| point.0 >= cut);
        self.pending = Some(PendingSighting {
            x: sighting.x,
            y: sighting.y,
            confidence: sighting.confidence,
            timestamp: sighting.timestamp,
        });
    }

    fn motive(&self, facts: &JunglerFacts, gt: Option<f64>) -> Mass {
        let enemy = enemy_side(facts);
        let phase = phase(gt);
        let scuttle = scuttle_weight(gt);
        let mut weights = [MOTIVE_BASE; LOCATION_COUNT];
        for (i, node) in graph().nodes.iter().enumerate() {
            if node.is_base {
                weights[i] = if node.side == Some(enemy) {
                    HIS_BASE_WEIGHT
                } else {
                    OUR_BASE_WEIGHT
                };
            } else if node.is_camp {
                weights[i] = if node.side == Some(enemy) {
                    HIS_CAMP_WEIGHTS[phase]
                } else {
                    OUR_CAMP_WEIGHTS[phase]
                };
            } else if node.is_scuttle {
                weights[i] = scuttle;
            }
        }
        for (index, fact, grubs) in [
            (DRAGON_PIT, &facts.dragon, false),
            (BARON_PIT, &facts.baron, false),
            (BARON_PIT, &facts.herald, false),
            (BARON_PIT, &facts.grubs, true),
        ] {
            let multiplier = objective_multiplier(fact, grubs);
            if multiplier > 1.0 {
                weights[index] = weights[index].max(MOTIVE_BASE * multiplier);
            }
        }
        weights
    }

    fn seed_fountain(&mut self, facts: &JunglerFacts, now: f64) {
        let i = fountain(facts);
        self.p.fill(0.0);
        self.p[i] = 1.0;
        self.anchor = Some((i, now));
        self.seeded = true;
        self.last_step = now;
        self.clear_evidence();
    }

    fn seed_prior(&mut self, facts: &JunglerFacts, gt: Option<f64>, now: f64) {
        self.p = normalized(self.motive(facts, gt));
        self.anchor = None;
        self.seeded = true;
        self.last_step = now;
        self.clear_evidence();
    }

    fn enter_dead(&mut self, now: f64) {
        self.p.fill(0.0);
        self.was_dead = true;
        self.seeded = true;
        self.anchor = None;
        self.clear_evidence();
        self.last_step = now;
    }

    fn due(
        &mut self,
        now: f64,
        ts: f64,
        facts: &JunglerFacts,
        empty: bool,
    ) -> Option<ProbabilityFrame> {
        if self
            .last_broadcast
            .is_some_and(|last| now - last < BROADCAST_INTERVAL_S)
        {
            return None;
        }
        self.last_broadcast = Some(now);
        self.emitted = true;
        Some(self.frame(
            if empty { Vec::new() } else { self.cells() },
            if empty { 0.0 } else { self.spread() },
            facts.is_dead,
            if facts.is_dead {
                Some(facts.respawn_timer)
            } else {
                None
            },
            ts,
        ))
    }

    fn frame(
        &self,
        cells: Vec<HeatCell>,
        spread: f64,
        is_dead: bool,
        respawn_in_s: Option<f64>,
        timestamp: f64,
    ) -> ProbabilityFrame {
        ProbabilityFrame {
            kind: "jungler_probability",
            champion: self.champion.clone().unwrap_or_default(),
            cells,
            unseen_s: self.unseen_s,
            spread,
            is_dead,
            respawn_in_s,
            game_time: self.game_time,
            timestamp,
        }
    }

    fn cells(&self) -> Vec<HeatCell> {
        let mut display = self.p;
        let g = graph();
        for side in [Side::Blue, Side::Red] {
            let ids = &g.base_indices[side.index()];
            let peak = ids.iter().fold(0.0_f64, |peak, &i| peak.max(display[i]));
            for &i in ids {
                display[i] = 0.0;
            }
            // The display uses the MAX of the base probabilities, not their sum. The posterior is unchanged.
            display[g.fountain[side.index()]] = peak;
        }
        let mut cells = Vec::with_capacity(LOCATION_COUNT);
        for (i, &p) in display.iter().enumerate() {
            if p >= CELL_FLOOR {
                cells.push(HeatCell {
                    x: LOCATIONS[i].x,
                    y: LOCATIONS[i].y,
                    p,
                });
            }
        }
        cells.sort_unstable_by(|a, b| {
            b.p.total_cmp(&a.p)
                .then_with(|| a.x.total_cmp(&b.x))
                .then_with(|| a.y.total_cmp(&b.y))
        });
        cells
    }

    fn spread(&self) -> f64 {
        let total = sum(&self.p);
        if total <= 0.0 {
            return 0.0;
        }
        let cx = self
            .p
            .iter()
            .zip(&LOCATIONS)
            .fold(0.0, |s, (p, loc)| s + p * loc.x)
            / total;
        let cy = self
            .p
            .iter()
            .zip(&LOCATIONS)
            .fold(0.0, |s, (p, loc)| s + p * loc.y)
            / total;
        let mut variance = 0.0;
        for (&p, loc) in self.p.iter().zip(&LOCATIONS) {
            if p <= 0.0 {
                continue;
            }
            let dx = loc.x - cx;
            let dy = loc.y - cy;
            variance += p * (dx * dx + dy * dy);
        }
        (variance / total).max(0.0).sqrt()
    }
}

fn transition(p: &Mass, dt: f64, motive: &Mass) -> Mass {
    let g = graph();
    let mut out = [0.0; LOCATION_COUNT];
    let mut weights = [0.0; LOCATION_COUNT];
    for (i, &pi) in p.iter().enumerate() {
        if pi <= 0.0 {
            continue;
        }
        let neighbors = &g.neighbors[i];
        if neighbors.is_empty() {
            out[i] += pi;
            continue;
        }
        let leave = LEAVE_CAP.min(dt / g.min_edge_travel_s[i]);
        out[i] += pi * (1.0 - leave);
        let mut total = 0.0;
        for (k, &(j, time)) in neighbors.iter().enumerate() {
            weights[k] = motive[j] / time;
            total += weights[k];
        }
        if total <= 0.0 {
            out[i] += pi * leave;
            continue;
        }
        let moving = pi * leave;
        for (k, &(j, _)) in neighbors.iter().enumerate() {
            out[j] += moving * (weights[k] / total);
        }
    }
    out
}

static SURVIVALS: LazyLock<[Mass; 2]> = LazyLock::new(|| {
    let mut result = [[0.0; LOCATION_COUNT]; 2];
    for our in [Side::Blue, Side::Red] {
        for (i, node) in graph().nodes.iter().enumerate() {
            result[our.index()][i] = if node.is_base {
                if node.side == Some(our) {
                    0.8
                } else {
                    0.995
                }
            } else if node.is_river {
                0.95
            } else if let Some(side) = node.jungle_side {
                if side == our {
                    0.975
                } else {
                    0.99
                }
            } else if node.is_turret && node.side == Some(our) {
                0.9
            } else {
                0.85
            };
        }
    }
    result
});

fn enemy_side(facts: &JunglerFacts) -> Side {
    Side::parse(&facts.enemy_side).unwrap_or(Side::Blue)
}
fn fountain(facts: &JunglerFacts) -> usize {
    graph().fountain[enemy_side(facts).index()]
}
fn phase(gt: Option<f64>) -> usize {
    match gt {
        None => 0,
        Some(t) if t < PHASE_MID_S => 0,
        Some(t) if t < PHASE_LATE_S => 1,
        Some(_) => 2,
    }
}
fn scuttle_weight(gt: Option<f64>) -> f64 {
    let Some(gt) = gt else {
        return MOTIVE_BASE;
    };
    if gt < SCUTTLE_START_S {
        return MOTIVE_BASE;
    }
    let decay = (1.0 - (gt - SCUTTLE_START_S) / (SCUTTLE_END_S - SCUTTLE_START_S)).clamp(0.0, 1.0);
    MOTIVE_BASE + (SCUTTLE_WEIGHT - MOTIVE_BASE) * decay
}
fn objective_multiplier(fact: &ObjectiveFact, grubs: bool) -> f64 {
    if fact.status.as_deref() == Some(STATUS_ALIVE) {
        return if grubs {
            GRUBS_ALIVE_WEIGHT
        } else {
            OBJECTIVE_ALIVE_WEIGHT
        };
    }
    if fact
        .respawn_in
        .is_some_and(|r| (0.0..=OBJECTIVE_WINDOW_S).contains(&r))
    {
        OBJECTIVE_WINDOW_WEIGHT
    } else {
        1.0
    }
}
fn allowed(reach: Option<&[bool; LOCATION_COUNT]>, i: usize) -> bool {
    reach.is_none_or(|mask| mask[i])
}
fn sum(values: &Mass) -> f64 {
    values.iter().fold(0.0, |s, v| s + v)
}
fn normalized(mut values: Mass) -> Mass {
    let total = sum(&values);
    if total <= 0.0 {
        return [1.0 / LOCATION_COUNT as f64; LOCATION_COUNT];
    }
    for value in &mut values {
        *value /= total;
    }
    values
}
fn renorm(values: &mut Mass) {
    let total = sum(values);
    if total <= 0.0 {
        return;
    }
    for value in values {
        *value /= total;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jungle_map::{BLUE_NEXUS, RED_NEXUS};

    fn facts() -> JunglerFacts {
        JunglerFacts {
            enemy_side: "CHAOS".into(),
            tracked: true,
            cs: Some(20),
            level: Some(4),
            item_gold: Some(500),
            item_count: Some(1),
            ..JunglerFacts::default()
        }
    }

    fn update(
        estimator: &mut Estimator,
        now: f64,
        gt: f64,
        facts: &JunglerFacts,
        sighting: Option<Sighting>,
    ) -> Option<ProbabilityFrame> {
        estimator.update(Input {
            now,
            timestamp: 1_760_000_000.0 + now,
            game_time: Some(gt),
            game_epoch: 1,
            champion: Some("Graves"),
            facts,
            sighting,
        })
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn heading_collapse_matches_reconstructed_trace_and_rejects_duplicate_capture() {
        // Selected posterior values from parity trace s04. This is not target execution.
        let facts = JunglerFacts {
            cs: Some(0),
            level: Some(1),
            ..facts()
        };
        let mut estimator = Estimator::new(0.0);
        for tick in 0..=14 {
            let now = tick as f64 * 0.5;
            let sighting = if (10..=14).contains(&tick) {
                let offset = (tick.min(13) - 10) as f64;
                Some(Sighting {
                    champion: "Graves".into(),
                    x: 0.48 + offset * 0.02,
                    y: 0.30 + offset * 0.02,
                    confidence: 0.8,
                    timestamp: 1_760_000_000.0 + now.min(6.5),
                })
            } else {
                None
            };
            let _ = update(&mut estimator, now, 90.0 + now, &facts, sighting);
            if tick == 12 {
                close(estimator.p[10], 0.27496842206508976);
                close(estimator.p[34], 0.17764065380183108);
                close(estimator.p[42], 0.16405133179026932);
            }
        }
        assert_eq!(estimator.anchor, Some((10, 6.5)));
        assert_eq!(estimator.last_applied, Some(1_760_000_006.5));
        close(estimator.unseen_s, 0.5);
        close(estimator.p[10], 1.0);
        close(sum(&estimator.p), 1.0);
    }

    #[test]
    fn death_respawn_and_epoch_have_distinct_unseen_lifecycles() {
        let mut facts = facts();
        let mut estimator = Estimator::new(0.0);
        let _ = update(&mut estimator, 0.0, 300.0, &facts, None);
        let _ = update(&mut estimator, 0.5, 300.5, &facts, None);
        facts.is_dead = true;
        facts.respawn_timer = 12.5;
        let dead = update(&mut estimator, 1.0, 301.0, &facts, None).unwrap();
        assert!(dead.is_dead);
        assert!(dead.cells.is_empty());
        assert_eq!(dead.respawn_in_s, Some(12.5));
        close(dead.unseen_s, 0.5);
        assert_eq!(estimator.p, [0.0; LOCATION_COUNT]);
        facts.is_dead = false;
        let respawn = update(&mut estimator, 2.0, 302.0, &facts, None).unwrap();
        close(respawn.unseen_s, 0.5);
        close(estimator.p[RED_NEXUS], 1.0);
        assert_eq!(estimator.anchor, Some((RED_NEXUS, 2.0)));
        let _ = estimator.update(Input {
            now: 3.0,
            timestamp: 123.0,
            game_time: Some(0.0),
            game_epoch: 2,
            champion: None,
            facts: &facts,
            sighting: None,
        });
        close(estimator.unseen_s, 0.0);
        assert!(!estimator.ever_sighted);
        assert_eq!(estimator.champion.as_deref(), Some("Graves"));
    }

    #[test]
    fn clear_is_once_only_and_next_update_reseeds_same_epoch() {
        let facts = facts();
        let mut estimator = Estimator::new(0.0);
        assert!(estimator.clear().is_none());
        let _ = update(&mut estimator, 0.0, 0.0, &facts, None);
        let _ = update(&mut estimator, 2.0, 2.0, &facts, None);
        let cleared = estimator.clear().unwrap();
        assert!(cleared.cells.is_empty());
        close(cleared.unseen_s, 0.0);
        close(cleared.timestamp, 1_760_000_002.0);
        assert_eq!(cleared.game_time, Some(2.0));
        assert!(estimator.clear().is_none());
        let seeded = update(&mut estimator, 2.25, 2.25, &facts, None).unwrap();
        assert_eq!(
            seeded.cells,
            vec![HeatCell {
                x: 0.895,
                y: 0.136,
                p: 1.0
            }]
        );
        close(estimator.p[RED_NEXUS], 1.0);
    }

    #[test]
    fn untracked_advances_without_emission_but_emits_empty_frame() {
        let facts = JunglerFacts {
            tracked: false,
            ..facts()
        };
        let mut estimator = Estimator::new(0.0);
        let initial = update(&mut estimator, 0.0, 900.0, &facts, None).unwrap();
        assert!(initial.cells.is_empty());
        let prior = estimator.p;
        let mut expected = transition(&prior, 1.0, &estimator.motive(&facts, Some(900.0)));
        renorm(&mut expected);
        let next = update(&mut estimator, 1.0, 900.0, &facts, None).unwrap();
        assert!(next.cells.is_empty());
        close(next.spread, 0.0);
        close(next.unseen_s, 1.0);
        for (&actual, expected) in estimator.posterior().iter().zip(expected) {
            close(actual, expected);
        }
    }

    #[test]
    fn gate_releases_anchor_before_building_emission_reach_mask() {
        let facts = facts();
        let mut estimator = Estimator::new(0.0);
        estimator.p[RED_NEXUS] = 1.0;
        estimator.anchor = Some((RED_NEXUS, 0.0));
        let now = graph().row_max[RED_NEXUS];
        estimator.gate(now, &facts);
        assert_eq!(estimator.anchor, None);
        assert_eq!(estimator.reachable(now, &facts), None);
        estimator.anchor = Some((DRAGON_PIT, now));
        estimator.unseen_s = 12.0;
        assert!(!estimator.reachable(now, &facts).unwrap()[RED_NEXUS]);
        estimator.unseen_s = 12.5;
        assert!(estimator.reachable(now, &facts).unwrap()[RED_NEXUS]);
    }

    #[test]
    fn cs_boost_precedes_item_base_mix_without_intermediate_normalization() {
        let mut facts = facts();
        let mut estimator = Estimator::new(0.0);
        estimator.p[4] = 0.5;
        estimator.p[57] = 0.5;
        estimator.ever_sighted = true;
        estimator.stats_trusted = true;
        estimator.cs_base = Some(20);
        estimator.item_gold_base = Some(500);
        estimator.item_count_base = Some(1);
        estimator.unseen_s = 5.0;
        facts.cs = Some(21);
        facts.item_gold = Some(600);
        estimator.stat(&facts, Some(300.0), 1.0, None, false);
        estimator.finalize(&[1.0; LOCATION_COUNT]);
        let total = 1.25 * 0.15 + 0.5 * 0.15 + 0.85;
        close(estimator.p[4], 1.25 * 0.15 / total);
        close(estimator.p[57], 0.5 * 0.15 / total);
        close(estimator.p[RED_NEXUS], 0.85 / total);
        assert_eq!(estimator.anchor, Some((RED_NEXUS, 1.0)));
        close(estimator.unseen_s, 5.0);
    }

    #[test]
    fn lane_wave_requires_span_and_reachable_lanes_and_consumes_burst() {
        let mut estimator = Estimator::new(0.0);
        estimator.p[4] = 0.5;
        estimator.p[57] = 0.5;
        let mut reach = [false; LOCATION_COUNT];
        reach[4] = true;
        estimator.cs_evidence(1, 0.0, Some(&reach));
        close(estimator.p[4], 1.25);
        reach[57] = true;
        estimator.cs_evidence(5, 4.0, Some(&reach));
        close(estimator.p[4], 1.25);
        close(estimator.p[57], 1.0);
        assert!(estimator.cs_events.is_empty());
        estimator.cs_evidence(1, 5.0, Some(&reach));
        close(estimator.p[4], 3.125);
        close(estimator.p[57], 1.0);
    }

    #[test]
    fn non_finite_inputs_never_poison_the_posterior() {
        let facts = facts();
        let mut estimator = Estimator::new(0.0);
        update(&mut estimator, 0.0, f64::NAN, &facts, None);
        let bad = Sighting {
            champion: "Graves".into(),
            x: f64::INFINITY,
            y: 0.5,
            confidence: 0.9,
            timestamp: 1_760_000_001.0,
        };
        update(&mut estimator, 1.0, 300.0, &facts, Some(bad));
        assert!(!estimator.ever_sighted, "unusable sighting is not evidence");
        assert!(estimator.p.iter().all(|p| p.is_finite()));
        close(sum(&estimator.p), 1.0);
    }

    #[test]
    fn extreme_cs_jumps_saturate_instead_of_overflowing() {
        let mut estimator = Estimator::new(0.0);
        let mut facts = facts();
        estimator.p[4] = 1.0;
        estimator.ever_sighted = true;
        estimator.stats_trusted = true;
        estimator.cs_base = Some(0);
        for (cs, now) in [(i64::MAX, 1.0), (0, 2.0), (1, 3.0)] {
            facts.cs = Some(cs);
            estimator.stat(&facts, Some(300.0 + now), now, None, false);
        }
        assert_eq!(estimator.cs_base, Some(1));
        assert!(estimator.p.iter().all(|p| p.is_finite()));
    }

    #[test]
    fn placeholder_stats_and_sighted_item_changes_cannot_infer_recall() {
        let mut estimator = Estimator::new(0.0);
        let mut facts = facts();
        estimator.p[4] = 1.0;
        estimator.ever_sighted = true;
        estimator.stat(&facts, Some(300.0), 0.0, None, true);
        facts.item_gold = Some(1000);
        facts.cs = Some(24);
        estimator.stat(&facts, Some(300.5), 0.5, None, true);
        close(estimator.p[4], 1.0);
        close(estimator.p[RED_NEXUS], 0.0);
        assert_eq!(estimator.cs_base, Some(24));
        facts.cs = Some(0);
        facts.level = Some(1);
        estimator.stat(&facts, Some(301.0), 1.0, None, false);
        assert!(!estimator.stats_trusted);
        assert_eq!(estimator.item_gold_base, None);
        assert_eq!(estimator.cs_base, None);
    }

    #[test]
    fn rendered_base_is_peak_not_sum_and_spread_uses_full_posterior() {
        let mut estimator = Estimator::new(0.0);
        estimator.p[50] = 0.2;
        estimator.p[BLUE_NEXUS] = 0.3;
        estimator.p[RED_NEXUS] = 0.5;
        let cells = estimator.cells();
        assert_eq!(
            cells,
            vec![
                HeatCell {
                    x: 0.895,
                    y: 0.136,
                    p: 0.5
                },
                HeatCell {
                    x: 0.132,
                    y: 0.865,
                    p: 0.3
                }
            ]
        );
        close(sum(&estimator.p), 1.0);
        let cx: f64 = 0.2 * 0.103 + 0.3 * 0.132 + 0.5 * 0.895;
        let cy: f64 = 0.2 * 0.749 + 0.3 * 0.865 + 0.5 * 0.136;
        let expected = [
            (0.2, 0.103, 0.749),
            (0.3, 0.132, 0.865),
            (0.5, 0.895, 0.136),
        ]
        .iter()
        .fold(0.0_f64, |sum, &(p, x, y)| {
            sum + p * ((x - cx).powi(2) + (y - cy).powi(2))
        });
        close(estimator.spread(), expected.sqrt());
    }
}
