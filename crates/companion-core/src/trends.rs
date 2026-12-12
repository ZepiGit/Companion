//! The trends context pipeline of `ui/trends.js` (`normalizeContext` :95,
//! `sameContext` :115) plus the pure data helpers its render path reads.
//!
//! The trends context composes the shared rules of `ui/shared.js:34`
//! (`LolData.normalizeContext`). Those shared rules are the `context` module's
//! contract (porting map), so this port keeps the seam explicit: inputs are
//! the queue-less shapes the UI sends (`setContext`, route restore) — the
//! mode derivation below is `ui/shared.js:34` restricted to exactly that
//! shape, and a `queueId` on the input is out of scope here.

pub mod chart;
pub mod layout;
pub mod page;
pub mod route;
pub mod view;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// ui/trends.js:8 VALID_POSITIONS: roles plus the public alternative modes.
const VALID_POSITIONS: [&str; 8] = [
    "TOP", "JUNGLE", "MID", "ADC", "SUPPORT", "ARAM", "MAYHEM", "ARENA",
];
// The valid tiers are the values of `champs_model::RANK_OPTIONS` (the same
// eight, in the dropdown's order); membership is tested against them below.

/// ui/shared.js:25 `normalizeRole`: BOT/BOTTOM = ADC, UTILITY = SUPPORT,
/// MIDDLE = MID. (The full port lives with the `context` module.)
pub fn normalize_role(value: &str) -> String {
    crate::context::normalize_role(value)
}

/// The input of ui/trends.js:95 `normalizeContext`. Only the fields the UI
/// sends arrive here; a `queueId`-bearing input is the shared context module's
/// territory.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TrendsNext {
    #[serde(default)]
    pub champion_id: Option<f64>,
    #[serde(default)]
    pub position: Option<String>,
    #[serde(default)]
    pub tier: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

/// One champion table entry (LolData.champs[id]).
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct TrendsChamp {
    pub name: String,
    pub slug: String,
}

/// The normalized trends context: the shared context fields plus the trends
/// overrides (name, slug, position, region, tier).
#[derive(Clone, Debug, PartialEq)]
pub struct TrendsContext {
    pub champion_id: i64,
    pub mode: String,
    pub role: Option<String>,
    pub region: Option<String>,
    pub tier: Option<String>,
    pub name: String,
    pub slug: String,
    pub position: String,
}

/// ui/shared.js:34 `LolData.normalizeContext` for the inputs the trends UI
/// sends: a lane (or AUTO) is CLASSIC on map 11, the Rift; any other position
/// is read as a named game mode. No queueId, game mode or map ever arrives.
fn shared_mode(position: &str, lane_context: bool) -> String {
    if lane_context {
        return "RIFT".to_string();
    }
    match position.trim().to_uppercase().as_str() {
        "ARAM" => "ARAM",
        "KIWI" | "MAYHEM" => "MAYHEM",
        "CHERRY" | "ARENA" => "ARENA",
        // CLASSIC without map 11, SWIFTPLAY without queue 480 and the rest.
        _ => "UNKNOWN",
    }
    .to_string()
}

/// ui/trends.js:95 `normalizeContext`. `champ` is the LolData.champs lookup
/// for the id, `stored_tier`/`stored_region` the AppStorage fallbacks.
pub fn normalize_context(
    next: &TrendsNext,
    champ: Option<&TrendsChamp>,
    stored_tier: Option<&str>,
    stored_region: Option<&str>,
) -> Option<TrendsContext> {
    // Number(next?.championId): missing or falsy ids have no context.
    let id = next.champion_id?;
    if id == 0.0 || id.fract() != 0.0 {
        return None;
    }
    let champ = champ?;
    let id = id as i64;
    let position = normalize_role(next.position.as_deref().unwrap_or("AUTO"));
    let stored_tier = next
        .tier
        .as_deref()
        .filter(|t| !t.is_empty())
        .or(stored_tier)
        .unwrap_or("emerald")
        .to_lowercase();
    // The position is already normalized, so the canonical-role test is the
    // valid-roles membership test.
    let lane_context = crate::context::canonical_role(&position).is_some() || position == "AUTO";
    let mode = shared_mode(&position, lane_context);
    let region = next
        .region
        .as_deref()
        .filter(|r| !r.is_empty())
        .or(stored_region)
        .unwrap_or("GLOBAL")
        .to_uppercase();
    let tier = if crate::champs_model::RANK_OPTIONS
        .iter()
        .any(|option| option.value == stored_tier.as_str())
    {
        stored_tier
    } else {
        "emerald".to_string()
    };
    Some(TrendsContext {
        champion_id: id,
        mode: mode.clone(),
        role: if mode == "RIFT" {
            crate::context::canonical_role(&position).map(str::to_owned)
        } else {
            None
        },
        region: Some(region),
        tier: Some(tier),
        name: next
            .name
            .clone()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| champ.name.clone()),
        slug: champ.slug.clone(),
        position: if mode == "RIFT" { position } else { mode },
    })
}

/// ui/trends.js:115 `sameContext`: two contexts match on every identity field.
pub fn same_context(left: Option<&TrendsContext>, right: Option<&TrendsContext>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => {
            left.champion_id == right.champion_id
                && left.slug == right.slug
                && left.position == right.position
                && left.mode == right.mode
                && left.region == right.region
                && left.tier == right.tier
        }
        _ => false,
    }
}

/// The fetch_champion_trends invocation the load pipeline issues
/// (ui/trends.js:401).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FetchArgs {
    pub champion_id: i64,
    pub slug: String,
    pub position: String,
    pub tier: String,
    pub region: String,
}

fn fetch_args(ctx: &TrendsContext) -> FetchArgs {
    FetchArgs {
        champion_id: ctx.champion_id,
        slug: ctx.slug.clone(),
        position: ctx.position.clone(),
        tier: ctx.tier.clone().unwrap_or_else(|| "emerald".to_string()),
        region: ctx.region.clone().unwrap_or_else(|| "GLOBAL".to_string()),
    }
}

/// The pure controller behind setContext/openTrends/load: it keeps the current
/// context and yields exactly the fetch invocations the JS issues.
#[derive(Clone, Debug, Default)]
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub struct TrendsController {
    context: Option<TrendsContext>,
    active: bool,
}

#[cfg(any(test, feature = "test-support"))]
impl TrendsController {
    pub fn new() -> Self {
        Self::default()
    }

    /// ui/trends.js:443 `setContext`: an invalid context clears the state, an
    /// unchanged one does not refetch, and a changed one reloads only when the
    /// panel is visible.
    pub fn set_context(
        &mut self,
        next: &TrendsNext,
        champs: &BTreeMap<i64, TrendsChamp>,
        stored_tier: Option<&str>,
        stored_region: Option<&str>,
    ) -> Option<FetchArgs> {
        let champ = next
            .champion_id
            .filter(|id| id.fract() == 0.0)
            .and_then(|id| champs.get(&(id as i64)))
            .cloned();
        let normalized = normalize_context(next, champ.as_ref(), stored_tier, stored_region);
        match normalized {
            None => {
                self.context = None;
                None
            }
            Some(context) => {
                let changed = !same_context(self.context.as_ref(), Some(&context));
                self.context = Some(context);
                if self.active && changed {
                    self.load()
                } else {
                    None
                }
            }
        }
    }

    /// ui/trends.js:430 `openTrends`: the panel becomes active; without a
    /// context the rec-champ input is consulted (defaultContext).
    pub fn open(
        &mut self,
        input: &str,
        champs: &BTreeMap<i64, TrendsChamp>,
        stored_tier: Option<&str>,
        stored_region: Option<&str>,
    ) -> Option<FetchArgs> {
        if self.context.is_none() {
            self.context = default_context(input, champs, stored_tier, stored_region);
        }
        self.active = true;
        self.load()
    }

    /// ui/trends.js:391 `load`: only a ranked position fetches; AUTO and
    /// unknown positions render their empty state instead.
    fn load(&mut self) -> Option<FetchArgs> {
        let next = self.context.as_ref()?;
        if !VALID_POSITIONS.contains(&next.position.as_str()) {
            return None;
        }
        Some(fetch_args(next))
    }

    pub fn context(&self) -> Option<&TrendsContext> {
        self.context.as_ref()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }
}

/// ui/trends.js:130 `defaultContext`: find the champion by the normalized
/// input and start from AUTO.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn default_context(
    input: &str,
    champs: &BTreeMap<i64, TrendsChamp>,
    stored_tier: Option<&str>,
    stored_region: Option<&str>,
) -> Option<TrendsContext> {
    default_context_at(input, champs, "AUTO", stored_tier, stored_region)
}

/// `defaultContext` with the lane tab that is active (`.pos-tab.active`).
pub fn default_context_at(
    input: &str,
    champs: &BTreeMap<i64, TrendsChamp>,
    lane: &str,
    stored_tier: Option<&str>,
    stored_region: Option<&str>,
) -> Option<TrendsContext> {
    let needle = crate::context::normalize(input);
    let found = champs
        .iter()
        .find(|(_, champ)| crate::context::normalize(&champ.name) == needle)?;
    let next = TrendsNext {
        champion_id: Some(*found.0 as f64),
        position: Some(lane.to_owned()),
        tier: None,
        region: None,
        name: None,
    };
    normalize_context(&next, Some(found.1), stored_tier, stored_region)
}

/// `trendsPositionFor`: an explicit lane stands; AUTO takes the lane the
/// provider resolved, but only for the champion that recommendation belongs to.
pub fn position_for(
    rec_pos: &str,
    champion_slug: Option<&str>,
    recommended_slug: Option<&str>,
    recommended_position: Option<&str>,
) -> String {
    if rec_pos != "AUTO" {
        return rec_pos.to_owned();
    }
    match (champion_slug, recommended_slug) {
        (Some(champion), Some(recommended)) if champion == recommended => recommended_position
            .filter(|position| !position.is_empty())
            .unwrap_or("AUTO")
            .to_owned(),
        _ => "AUTO".to_owned(),
    }
}

// ---- pure render helpers ----------------------------------------------------

/// ui/trends.js:32 `number`.
pub fn number(value: f64) -> Option<f64> {
    if value.is_finite() {
        Some(value)
    } else {
        None
    }
}

/// ui/trends.js:33 `rate`: a number in 0..=100.
pub fn rate(value: f64) -> Option<f64> {
    number(value).filter(|v| (0.0..=100.0).contains(v))
}

/// ui/trends.js:34 `percent`: two fraction digits, an em dash without a rate.
pub fn percent(value: Option<f64>) -> String {
    match value.and_then(rate) {
        None => "—".to_string(),
        Some(_) => format!("{}%", crate::format::js_fixed(value.unwrap_or(f64::NAN), 2)),
    }
}

/// ui/trends.js:44 `ordinal`: 1st/2nd/3rd with the 11-13 exception.
pub fn ordinal(value: Option<f64>) -> String {
    let Some(n) = value.and_then(number) else {
        return "—".to_string();
    };
    if n <= 0.0 {
        return "—".to_string();
    }
    let mod100 = n % 100.0;
    let suffix = if (11.0..=13.0).contains(&mod100) {
        "th"
    } else {
        match n % 10.0 {
            1.0 => "st",
            2.0 => "nd",
            3.0 => "rd",
            _ => "th",
        }
    };
    format!("{}{suffix}", crate::format::js_number_string(n))
}

/// ui/trends.js:161 `rankTone`: good for the top third, bad for the bottom
/// third, neutral without a population or a positive rank.
pub fn rank_tone(rank: Option<f64>, population: Option<f64>) -> &'static str {
    let Some(rank) = rank.and_then(number) else {
        return "neutral";
    };
    if population.unwrap_or(0.0) == 0.0 || rank <= 0.0 {
        return "neutral";
    }
    let percentile = rank / population.unwrap_or(1.0);
    if percentile <= 0.33 {
        "good"
    } else if percentile >= 0.67 {
        "bad"
    } else {
        "neutral"
    }
}

/// ui/trends.js:40 `tierLabel`: the i18n key for "all", the tier label
/// otherwise, emerald as the fallback.
pub fn tier_label(tier: &str) -> &'static str {
    // The `all` row carries no label: its text is an i18n key, not a name.
    if tier == "all" {
        return "champions.tier.all";
    }
    crate::champs_model::RANK_OPTIONS
        .iter()
        .find(|option| option.value == tier)
        .and_then(|option| option.label)
        .unwrap_or("Emerald+")
}

/// The game-length bucket labels of makeTrendChart (ui/trends.js:254).
#[cfg(any(test, feature = "test-support"))]
pub fn game_length_label(game_length: f64) -> String {
    if game_length == 0.0 {
        "0-25".to_string()
    } else if game_length >= 40.0 {
        "40+".to_string()
    } else {
        format!(
            "{}-{}",
            crate::format::js_number_string(game_length),
            crate::format::js_number_string(game_length + 5.0)
        )
    }
}

/// The y-axis bounds of makeTrendChart: the rate charts frame the observed
/// rates with two points of margin, the game-length chart stays fixed.
pub fn axis_bounds(rates: &[Option<f64>], game_length: bool) -> (f64, f64) {
    if game_length {
        return (0.0, 100.0);
    }
    let observed: Vec<f64> = rates.iter().filter_map(|r| *r).collect();
    if observed.is_empty() {
        return (0.0, 100.0);
    }
    let min = observed.iter().copied().fold(f64::INFINITY, f64::min);
    let max = observed.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (
        0.0_f64.max((min - 2.0).floor()),
        100.0_f64.min((max + 2.0).ceil()),
    )
}

#[cfg(test)]
mod tests {
    use super::position_for;

    #[test]
    fn an_explicit_lane_stands() {
        assert_eq!(
            position_for("TOP", Some("ahri"), Some("ahri"), Some("MID")),
            "TOP"
        );
        assert_eq!(position_for("ARAM", None, None, None), "ARAM");
    }

    #[test]
    fn auto_takes_the_lane_the_provider_resolved_for_the_same_champion_only() {
        assert_eq!(
            position_for("AUTO", Some("ahri"), Some("ahri"), Some("MID")),
            "MID"
        );
        // The recommendation on screen is another champion's.
        assert_eq!(
            position_for("AUTO", Some("ahri"), Some("jinx"), Some("ADC")),
            "AUTO"
        );
        // Nothing was recommended yet, or the provider named no lane.
        assert_eq!(position_for("AUTO", Some("ahri"), None, None), "AUTO");
        assert_eq!(
            position_for("AUTO", Some("ahri"), Some("ahri"), None),
            "AUTO"
        );
        assert_eq!(
            position_for("AUTO", Some("ahri"), Some("ahri"), Some("")),
            "AUTO"
        );
        assert_eq!(
            position_for("AUTO", None, Some("ahri"), Some("MID")),
            "AUTO"
        );
    }
}
