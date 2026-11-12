//! Draft and matchup helpers from `ui/shared.js` (`deriveBotDuo`,
//! `scopeMatchups`, `matchupWinRates`, `laneOpponents` and the draft-intel
//! block `normalizeDraftIntel` … `gamePrediction`), plus the pure part of
//! `ui/live-matchup.js` in [`live_matchup`]. The golden file
//! `tests/golden/draft.json` pins every function to the running JS.
//!
//! Texts stay i18n keys: the functions return keys (`draft.ward.top.flank`)
//! and never finished sentences; the UI resolves them through `i18n`.
//!
//! The JS reads backend JSON defensively (`Number(x) || 0`, `x?.y`, arrays
//! that are really objects). Loosely typed inputs therefore arrive as
//! `serde_json::Value` and go through the small JS coercion helpers below, so
//! a malformed answer degrades exactly as it did in the browser instead of
//! failing a typed deserialisation. No function invents a value the JS does
//! not compute (DECISIONS D-04).

use crate::context::normalize_role;
use crate::format::js_number_string;
use serde::{Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;

pub mod live_matchup;

// ---- JS coercion helpers ----------------------------------------------------

/// The ECMAScript whitespace set that `Number("  5 ")` trims: `char::is_whitespace`
/// plus U+FEFF, minus U+0085 (which the Rust predicate counts and JS does not).
fn is_js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{FEFF}'
}

/// JS `Number(string)` (StringToNumber): empty is 0, `0x`/`0o`/`0b` literals,
/// `Infinity`, decimal literals, everything else NaN. Rust's own parser also
/// accepts `inf` and `nan`, which JS rejects, so the character set is checked
/// first.
fn string_to_number(text: &str) -> f64 {
    let t = text.trim_matches(is_js_space);
    if t.is_empty() {
        return 0.0;
    }
    for (prefixes, radix) in [(["0x", "0X"], 16u32), (["0o", "0O"], 8), (["0b", "0B"], 2)] {
        for prefix in prefixes {
            if let Some(digits) = t.strip_prefix(prefix) {
                if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                    return f64::NAN;
                }
                return digits.chars().fold(0.0, |acc, c| {
                    acc * f64::from(radix) + f64::from(c.to_digit(radix).unwrap_or(0))
                });
            }
        }
    }
    if t.strip_prefix(['+', '-']).unwrap_or(t) == "Infinity" {
        return if t.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
    {
        return f64::NAN;
    }
    t.parse().unwrap_or(f64::NAN)
}

/// JS `Number(value)` for a JSON value.
fn js_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => string_to_number(s),
        // ToPrimitive on an array is its join, so [] is 0 and [5] is 5.
        Value::Array(_) => string_to_number(&js_string(value)),
        Value::Object(_) => f64::NAN,
    }
}

/// JS truthiness of a JSON value.
fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|v| v != 0.0 && !v.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JS `String(value)` for a JSON value.
fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// `Number(x) || 0`: NaN falls back to 0, anything else (Infinity included) stays.
fn nan_to_zero(n: f64) -> f64 {
    if n.is_nan() {
        0.0
    } else {
        n
    }
}

/// `Number(field) || 0` over an optional JSON field (a missing field is `undefined`).
fn count(field: Option<&Value>) -> f64 {
    field.map_or(0.0, |v| nan_to_zero(js_number(v)))
}

/// `normalizeRole(value)` where the value may be missing or any JSON type:
/// `String(value || "")` first, then the shared alias table.
fn norm_role(value: Option<&Value>) -> String {
    match value {
        Some(v) if js_truthy(v) => normalize_role(&js_string(v)),
        _ => String::new(),
    }
}

/// The sign as 1, -1 or 0 (NaN is 0, like the JS `n > 0 ? 1 : n < 0 ? -1 : 0`).
fn sign(n: f64) -> i8 {
    if n > 0.0 {
        1
    } else if n < 0.0 {
        -1
    } else {
        0
    }
}

/// Serialises a JS number the way `JSON.stringify` prints it: integral values
/// without a fraction (`238`, not `238.0`), NaN and Infinity as null.
fn ser_js_number<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if !value.is_finite() {
        serializer.serialize_none()
    } else if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f64(*value)
    }
}

// ---- bot duo, scoped matchups, lane opponents -------------------------------

/// Result of [`derive_bot_duo`]: the enemy carry and support, as the original
/// champ-select entries.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BotDuo {
    pub carry: Value,
    pub support: Value,
    pub pair: [Value; 2],
}

/// ui/shared.js:64 — the enemy bot duo from the champ select enemy positions
/// (`[{ championId, name, position }]`). The first ADC and the first support
/// win; `None` when either is missing or the input is no array.
pub fn derive_bot_duo(positions: &Value) -> Option<BotDuo> {
    let mut carry = None;
    let mut support = None;
    for entry in positions.as_array()? {
        match norm_role(entry.get("position")).as_str() {
            "ADC" if carry.is_none() => carry = Some(entry),
            "SUPPORT" if support.is_none() => support = Some(entry),
            _ => {}
        }
    }
    let (carry, support) = (carry?.clone(), support?.clone());
    Some(BotDuo {
        pair: [carry.clone(), support.clone()],
        carry,
        support,
    })
}

/// Result of [`scope_matchups`]; the lists keep the original provider entries.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScopedMatchups {
    pub role: String,
    pub synergies: Vec<Value>,
    pub favored: Vec<Value>,
    pub counters: Vec<Value>,
    pub matchups: Vec<Value>,
}

/// ui/shared.js:79 — matchup data for the active lane. Items must belong to
/// the lane (an item without a position inherits the data's own); ARAM and
/// Arena have no lane semantics and keep everything; in the bot lane the duo
/// synergies come only from real support entries. A falsy `data` gives the
/// empty view; an empty `active_role` falls back to `data.position`.
pub fn scope_matchups(data: &Value, active_role: &str) -> ScopedMatchups {
    if !js_truthy(data) {
        return ScopedMatchups {
            role: String::new(),
            synergies: Vec::new(),
            favored: Vec::new(),
            counters: Vec::new(),
            matchups: Vec::new(),
        };
    }
    let data_position = data.get("position");
    let role = if active_role.is_empty() {
        norm_role(data_position)
    } else {
        normalize_role(active_role)
    };
    let role_matches = |item: &Value| {
        let position = item
            .get("position")
            .filter(|v| js_truthy(v))
            .or(data_position);
        role.is_empty() || role == "ARAM" || role == "ARENA" || norm_role(position) == role
    };
    let list = |key: &str| -> Vec<Value> {
        data.get(key)
            .and_then(Value::as_array)
            .map(|items| items.to_vec())
            .unwrap_or_default()
    };
    let scoped = |key: &str| -> Vec<Value> {
        list(key)
            .into_iter()
            .filter(|item| role_matches(item))
            .collect()
    };
    let synergies = if role == "ADC" {
        list("synergies")
            .into_iter()
            .filter(|item| norm_role(item.get("position")) == "SUPPORT")
            .collect()
    } else {
        list("synergies")
    };
    ScopedMatchups {
        favored: scoped("favored"),
        counters: scoped("counters"),
        // The full lane list; older cache entries lack it and it stays empty.
        matchups: scoped("matchups"),
        synergies,
        role,
    }
}

/// One entry of [`matchup_win_rates`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WinRate {
    #[serde(rename = "winRate", serialize_with = "ser_js_number")]
    pub win_rate: f64,
    #[serde(serialize_with = "ser_js_number")]
    pub games: f64,
}

/// ui/shared.js:101 — win rates against specific opponents, keyed by the JS
/// string form of the champion id (the JS object key). Source order is the
/// full lane list, then favored, then counters; the first usable entry per
/// champion wins. Opponents without an entry are absent: the UI shows a dash,
/// never an invented value.
pub fn matchup_win_rates(data: &Value, active_role: &str) -> BTreeMap<String, WinRate> {
    let scoped = scope_matchups(data, active_role);
    let mut out = BTreeMap::new();
    for list in [&scoped.matchups, &scoped.favored, &scoped.counters] {
        for entry in list {
            let id = entry.get("championId").map_or(f64::NAN, js_number);
            if id.is_nan() || id == 0.0 {
                continue;
            }
            let key = js_number_string(id);
            let win_rate = entry.get("winRate").map_or(f64::NAN, js_number);
            if out.contains_key(&key) || !win_rate.is_finite() {
                continue;
            }
            out.insert(
                key,
                WinRate {
                    win_rate,
                    games: count(entry.get("games")),
                },
            );
        }
    }
    out
}

/// One enemy of [`lane_opponents`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LaneOpponent {
    #[serde(rename = "championId", serialize_with = "ser_js_number")]
    pub champion_id: f64,
    /// `entry.name || ""`: the JS keeps whatever truthy value the entry carried.
    pub name: Value,
    pub role: String,
}

/// ui/shared.js:118 — lane opponents for the player's own pick from the enemy
/// positions. Solo lanes return the opponent in the same lane, ADC and
/// support return the enemy bot duo (carry first). Without lane semantics
/// (ARAM, Arena, blind pick) the result is empty. The order is deterministic.
pub fn lane_opponents(role: &str, enemy_positions: &Value) -> Vec<LaneOpponent> {
    let mine = normalize_role(role);
    let Some(entries) = enemy_positions.as_array().filter(|_| !mine.is_empty()) else {
        return Vec::new();
    };
    let wanted: Vec<&str> = if mine == "ADC" || mine == "SUPPORT" {
        vec!["ADC", "SUPPORT"]
    } else {
        vec![mine.as_str()]
    };
    let mut out = Vec::new();
    for want in wanted {
        for entry in entries {
            let id = entry.get("championId").map_or(f64::NAN, js_number);
            if id.is_nan() || id == 0.0 || norm_role(entry.get("position")) != want {
                continue;
            }
            out.push(LaneOpponent {
                champion_id: id,
                name: entry
                    .get("name")
                    .filter(|v| js_truthy(v))
                    .cloned()
                    .unwrap_or_else(|| Value::String(String::new())),
                role: want.to_owned(),
            });
        }
    }
    out
}

// ---- draft intel: traits, normalisation, trinket, wards, prediction ---------

/// ui/shared.js `DRAFT_TRAITS`: the fixed trait order; the keys double as i18n
/// suffixes (`trait.<key>`).
pub const DRAFT_TRAITS: [&str; 5] = ["engage", "frontline", "peel", "scaling", "burst"];

/// ui/shared.js `DRAFT_POSITIONS`.
const DRAFT_POSITIONS: [&str; 5] = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];

/// ui/shared.js:1329 — revealed champions on a team; a missing team object or
/// non-numeric value counts as 0.
pub fn draft_team_known(team: &Value) -> f64 {
    count(team.get("known"))
}

/// ui/shared.js:1334 — revealed picks the backend cannot name yet.
pub fn draft_team_unknown(team: &Value) -> f64 {
    count(team.get("unknown"))
}

/// A trait count of the team's `traits` object (`draftTraitCount`).
fn draft_trait_count(traits: &Value, key: &str) -> f64 {
    count(traits.get(key))
}

/// One row of [`draft_trait_rows`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraitRow {
    pub key: &'static str,
    #[serde(serialize_with = "ser_js_number")]
    pub count: f64,
}

/// ui/shared.js:1341 — trait rows of one team in [`DRAFT_TRAITS`] order, or
/// `None` for a missing team object (the caller hides the column). A count of
/// 0 is real data and keeps its row. Arrays are objects in JS, so an array
/// team gives all-zero rows.
pub fn draft_trait_rows(team: &Value) -> Option<Vec<TraitRow>> {
    if !matches!(team, Value::Object(_) | Value::Array(_)) {
        return None;
    }
    Some(
        DRAFT_TRAITS
            .iter()
            .map(|&key| TraitRow {
                key,
                count: count(team.get(key)),
            })
            .collect(),
    )
}

/// One row of [`draft_trait_compare`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraitCompareRow {
    pub key: &'static str,
    #[serde(serialize_with = "ser_js_number")]
    pub ally: f64,
    #[serde(serialize_with = "ser_js_number")]
    pub enemy: f64,
    /// 1 = we lead, -1 = the enemy leads, 0 = equal.
    pub edge: i8,
}

/// ui/shared.js:137 (`draftTraitCompare`) — both teams per trait with the
/// sign of the lead; `None` when either team is missing entirely.
pub fn draft_trait_compare(ally: &Value, enemy: &Value) -> Option<Vec<TraitCompareRow>> {
    let ally_rows = draft_trait_rows(ally)?;
    let enemy_rows = draft_trait_rows(enemy)?;
    Some(
        ally_rows
            .iter()
            .zip(&enemy_rows)
            .map(|(a, e)| TraitCompareRow {
                key: a.key,
                ally: a.count,
                enemy: e.count,
                edge: if a.count > e.count {
                    1
                } else if a.count < e.count {
                    -1
                } else {
                    0
                },
            })
            .collect(),
    )
}

/// ui/shared.js:1347 — the CSS class of the matchup chip; an unknown or
/// missing verdict is neutral.
pub fn matchup_verdict_class(verdict: Option<&str>) -> &'static str {
    match verdict {
        Some("FAVORED") => "verdict-favored",
        Some("UNFAVORED") => "verdict-unfavored",
        _ => "verdict-even",
    }
}

/// Result of [`normalize_draft_intel`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftIntel {
    pub heuristic: bool,
    pub ally: Option<Value>,
    pub enemy: Option<Value>,
    pub matchups: Vec<Value>,
    #[serde(serialize_with = "ser_js_number")]
    pub ally_known: f64,
    #[serde(serialize_with = "ser_js_number")]
    pub enemy_known: f64,
    pub warnings: Vec<String>,
}

/// ui/shared.js:1357 — the backend draft-intel answer as a clean object, or
/// `None` when the section should be hidden: malformed intel, or no matchups
/// and 0 known champions on both teams. Matchups without a championId or a
/// string verdict are dropped, warnings keep only non-empty strings.
pub fn normalize_draft_intel(intel: &Value) -> Option<DraftIntel> {
    // An array passes the JS `typeof` check but has no fields, which ends in
    // the "nothing to show" null below as well.
    if !intel.is_object() {
        return None;
    }
    let team = |key: &str| {
        intel
            .get(key)
            .filter(|v| matches!(v, Value::Object(_) | Value::Array(_)))
            .cloned()
    };
    let (ally, enemy) = (team("ally"), team("enemy"));
    let matchups: Vec<Value> = intel
        .get("matchups")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|m| {
                    m.get("championId").is_some_and(|id| !id.is_null())
                        && m.get("verdict").is_some_and(Value::is_string)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let known = |team: &Option<Value>| team.as_ref().map_or(0.0, draft_team_known);
    let (ally_known, enemy_known) = (known(&ally), known(&enemy));
    if matchups.is_empty() && ally_known == 0.0 && enemy_known == 0.0 {
        return None;
    }
    Some(DraftIntel {
        heuristic: intel.get("heuristic").is_some_and(js_truthy),
        ally,
        enemy,
        matchups,
        ally_known,
        enemy_known,
        warnings: intel
            .get("warnings")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|w| !w.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// Result of [`trinket_advice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrinketAdvice {
    pub trinket: &'static str,
    pub reason_key: &'static str,
}

/// ui/shared.js:1396 — the trinket recommendation, or `None` for a missing or
/// unknown position. Fixed table: support and jungle take the sweeper; a lane
/// against heavy burst (enemy `burst` >= 2) swaps to the sweeper after the
/// laning phase; every other lane keeps the yellow trinket.
pub fn trinket_advice(position: &str, enemy_traits: &Value) -> Option<TrinketAdvice> {
    let pos = normalize_role(position);
    if !DRAFT_POSITIONS.contains(&pos.as_str()) {
        return None;
    }
    let (trinket, reason_key) = if pos == "SUPPORT" {
        ("sweeper", "draft.trinket.reason.visionControl")
    } else if pos == "JUNGLE" {
        ("sweeper", "draft.trinket.reason.jungleTracking")
    } else if draft_trait_count(enemy_traits, "burst") >= 2.0 {
        ("sweeper", "draft.trinket.reason.burstSwap")
    } else {
        ("yellow", "draft.trinket.reason.standard")
    };
    Some(TrinketAdvice {
        trinket,
        reason_key,
    })
}

/// ui/shared.js:1409 (`WARD_TIPS`): three general map positions per role, as i18n
/// keys. They are not champion-specific.
fn base_ward_tips(position: &str) -> Option<[&'static str; 3]> {
    Some(match position {
        "TOP" => [
            "draft.ward.top.riverBush",
            "draft.ward.top.triBush",
            "draft.ward.top.flank",
        ],
        "JUNGLE" => [
            "draft.ward.jungle.buffEntrances",
            "draft.ward.jungle.objectivePits",
            "draft.ward.jungle.crossmap",
        ],
        "MID" => [
            "draft.ward.middle.sideBushes",
            "draft.ward.middle.riverEntrances",
            "draft.ward.middle.roamTracking",
        ],
        "ADC" => [
            "draft.ward.bottom.riverBush",
            "draft.ward.bottom.triBush",
            "draft.ward.bottom.dragonSetup",
        ],
        "SUPPORT" => [
            "draft.ward.utility.laneBushes",
            "draft.ward.utility.riverControl",
            "draft.ward.utility.roamCoverage",
        ],
        _ => return None,
    })
}

/// ui/shared.js:1420 — the role's ward tips, plus one defensive tip when the
/// enemy has heavy engage (`engage` >= 2). Duplicates are removed in order and
/// the list is capped at 4. An empty or unknown position returns `[]`, which
/// hides the block.
pub fn ward_tips(position: &str, enemy_traits: &Value) -> Vec<&'static str> {
    let Some(base) = base_ward_tips(&normalize_role(position)) else {
        return Vec::new();
    };
    let mut tips = base.to_vec();
    if draft_trait_count(enemy_traits, "engage") >= 2.0 {
        tips.push("draft.ward.engage.defensive");
    }
    let mut unique: Vec<&'static str> = Vec::with_capacity(tips.len());
    for tip in tips {
        if !unique.contains(&tip) {
            unique.push(tip);
        }
    }
    unique.truncate(4);
    unique
}

// ---- level plan -------------------------------------------------------------

/// The lane phase of a plan level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanPhase {
    /// Levels 1–8.
    Early,
    /// Levels 9–11, the transition.
    Mid,
    /// Levels 12–18.
    Late,
}

/// One level of [`generate_level_plan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanEntry {
    pub level: u8,
    pub advantage: i8,
    pub spike: bool,
    pub action_key: &'static str,
}

/// ui/shared.js:1481 — the fixed action table. Spike levels come first (ult
/// versus skill max), otherwise the advice is generic per phase and chosen by
/// advantage. Nothing is champion-specific.
pub fn plan_action_key(phase: PlanPhase, spike: bool, ult: bool, advantage: i8) -> &'static str {
    if spike {
        return if ult {
            "draft.plan.action.spikeUlt"
        } else {
            "draft.plan.action.spikePower"
        };
    }
    match phase {
        PlanPhase::Early => match advantage.cmp(&0) {
            std::cmp::Ordering::Greater => "draft.plan.action.earlyAggro",
            std::cmp::Ordering::Less => "draft.plan.action.earlySafe",
            std::cmp::Ordering::Equal => "draft.plan.action.earlyFarm",
        },
        PlanPhase::Mid => "draft.plan.action.midRotate",
        PlanPhase::Late if advantage < 0 => "draft.plan.action.lateDefensive",
        PlanPhase::Late => "draft.plan.action.lateGroup",
    }
}

/// ui/shared.js:1442 — the level-by-level lane plan (18 levels) from the full
/// skill order (`"Q"|"W"|"E"|"R"` per level) and the aggregated early and late
/// advantage, each reduced to its sign.
///
/// Advantage: levels 1–8 use `early_adv`, 12–18 use `late_adv`; the transition
/// 9–11 is 0 unless both share a non-zero sign. Spikes: the ult levels 6, 11
/// and 16 only where the order really puts R, plus the level where the first
/// basic skill reaches rank 5. A missing or unusable order (fewer than 18
/// entries, an entry outside Q/W/E/R) returns `None`, which hides the section.
pub fn generate_level_plan(
    skill_order: &Value,
    early_adv: f64,
    late_adv: f64,
) -> Option<Vec<PlanEntry>> {
    let entries = skill_order.as_array().filter(|a| a.len() >= 18)?;
    let mut order = [' '; 18];
    for (slot, entry) in order.iter_mut().zip(entries) {
        *slot = match entry.as_str()? {
            "Q" => 'Q',
            "W" => 'W',
            "E" => 'E',
            "R" => 'R',
            _ => return None,
        };
    }
    let (early, late) = (sign(early_adv), sign(late_adv));

    let mut spikes = [false; 19];
    for level in [6usize, 11, 16] {
        if order[level - 1] == 'R' {
            spikes[level] = true;
        }
    }
    let mut ranks = [0u8; 3];
    let mut first_max_level = 0usize;
    for (i, skill) in order.iter().enumerate() {
        let index = match skill {
            'Q' => 0,
            'W' => 1,
            'E' => 2,
            _ => continue,
        };
        ranks[index] += 1;
        if first_max_level == 0 && ranks[index] >= 5 {
            first_max_level = i + 1;
        }
    }
    if first_max_level != 0 {
        spikes[first_max_level] = true;
    }

    Some(
        (1u8..=18)
            .map(|level| {
                let phase = match level {
                    1..=8 => PlanPhase::Early,
                    9..=11 => PlanPhase::Mid,
                    _ => PlanPhase::Late,
                };
                let advantage = match phase {
                    PlanPhase::Early => early,
                    PlanPhase::Late => late,
                    // Transition: only a shared non-zero sign carries over.
                    PlanPhase::Mid if early != 0 && early == late => early,
                    PlanPhase::Mid => 0,
                };
                let spike = spikes[usize::from(level)];
                let ult = order[usize::from(level) - 1] == 'R';
                PlanEntry {
                    level,
                    advantage,
                    spike,
                    action_key: plan_action_key(phase, spike, ult, advantage),
                }
            })
            .collect(),
    )
}

/// Result of [`aggregate_matchup_adv`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchupAdv {
    pub early_adv: i8,
    pub late_adv: i8,
}

/// ui/shared.js:1492 — the early and late advantage across all matchups: each
/// phase's values are summed and reduced to a sign. No matchups (or no array)
/// gives 0/0.
pub fn aggregate_matchup_adv(matchups: &Value) -> MatchupAdv {
    let Some(list) = matchups.as_array().filter(|l| !l.is_empty()) else {
        return MatchupAdv {
            early_adv: 0,
            late_adv: 0,
        };
    };
    let sum = |key: &str| list.iter().fold(0.0, |acc, m| acc + count(m.get(key)));
    MatchupAdv {
        early_adv: sign(sum("early")),
        late_adv: sign(sum("late")),
    }
}

/// Result of [`game_prediction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePrediction {
    pub early: i8,
    pub late: i8,
    pub tip_key: &'static str,
}

/// ui/shared.js:1503 — the heuristic game prediction from the trait counts.
/// Early comes from engage plus burst, late from scaling. `None` when either
/// team has no known champions, because the comparison would not hold up.
pub fn game_prediction(ally: &Value, enemy: &Value) -> Option<GamePrediction> {
    if draft_team_known(ally) == 0.0 || draft_team_known(enemy) == 0.0 {
        return None;
    }
    let c = draft_trait_count;
    let early = sign(c(ally, "engage") + c(ally, "burst") - c(enemy, "engage") - c(enemy, "burst"));
    let late = sign(c(ally, "scaling") - c(enemy, "scaling"));
    let tip_key = if early > 0 && late < 0 {
        "draft.pred.tip.endEarly"
    } else if early < 0 && late > 0 {
        "draft.pred.tip.scaleSafe"
    } else if early > 0 || late > 0 {
        "draft.pred.tip.pressLead"
    } else if early < 0 || late < 0 {
        "draft.pred.tip.playCareful"
    } else {
        "draft.pred.tip.even"
    };
    Some(GamePrediction {
        early,
        late,
        tip_key,
    })
}
