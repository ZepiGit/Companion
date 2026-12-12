//! `fetch_recommendations` and `fetch_synergies`, the two answers the
//! champion detail page renders (`recommendations.rs` of the backend:
//! `choose_candidate` and the unavailable fallback of `fetch_recommendations`,
//! `matchup_envelope` and the Deeplol fallback of `fetch_synergies`).
//!
//! The members the page reads are named; everything else (`trends`,
//! `metadata`, `selection`, `positions`, `fetchedAt`, the top-level copies of
//! region, tier and queue, provider extras of the rows) travels in `extra`, so
//! an answer re-serializes unchanged. Every named member is a [`Field`]: the
//! producers write `null` for rates, counts, providers, patches and context
//! fields they have no value for, and leave keys out in other places (Arena
//! rows lose their win rate key), and both forms must survive a roundtrip.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::Field;

/// One row of `core`, `starter`, `boots`, `prism` and `spells`: the item (or
/// spell) ids and their statistics.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionRow {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub ids: Field<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub pick_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub win_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub games: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One rune page: four primary runes, two secondary runes, three shards.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunePage {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub runes: Field<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub secondary: Field<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub shards: Field<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub pick_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub win_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub games: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The skill order: the max priority and the order per level.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skills {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub priority: Field<Vec<String>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub order: Field<Vec<String>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub pick_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub win_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub games: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One row of `itemPopularity`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemPopularity {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub pick_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub games: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub metric: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub source: Field<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One published item tier (`itemRecommendations`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemTier {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub tier: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub metric: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub source: Field<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The state of one section (`describe_sections`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionState {
    pub status: String,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub reason: Field<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The population an answer (or one of its sections) comes from
/// (`source_context`); `requestedContext` has the same shape.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecContext {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub mode: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub mode_variant: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub queue: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub position: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub role: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub region: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub tier: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub patch: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub population: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub source_patch: Field<String>,
    /// The provenance entries carry the provider, the freshness and the fetch
    /// time on top of the context.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub provider: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub stale: Field<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One row of `sources`: the first valid core build of one compatible
/// provider candidate, with the candidate's own context labels. At most
/// three ordered core ids, no rates. Every member the backend leaves
/// unknown stays `null` or absent, exactly as sent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRow {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub provider: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub mode: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub mode_variant: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub queue: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub position: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub region: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub tier: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub patch: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub stale: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub core: Field<Vec<i64>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `fetch_recommendations` — the recommendation the resolver picked for a
/// champion, lane or mode, rank and region.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationsPayload {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub position: Field<String>,
    /// `null` on the unavailable answer.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub provider: Field<String>,
    /// `null` when the source names no patch.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub patch: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub patch_status: Field<String>,
    /// `unavailable` when no source was admitted.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub status: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub stale: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub partial: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub context: Field<RecContext>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub requested_context: Field<RecContext>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub sections: Field<BTreeMap<String, SectionState>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub provenance: Field<BTreeMap<String, RecContext>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub rune_pages: Field<Vec<RunePage>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub spells: Field<Vec<OptionRow>>,
    /// `null` when the source has no usable skill order.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub skills: Field<Skills>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub starter: Field<Vec<OptionRow>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub boots: Field<Vec<OptionRow>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub core: Field<Vec<OptionRow>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub prism: Field<Vec<OptionRow>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub late: Field<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub item_popularity: Field<Vec<ItemPopularity>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub item_recommendations: Field<Vec<ItemTier>>,
    /// The failure records of the sources that were asked.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub diagnostics: Field<Vec<Value>>,
    /// The per-provider core rows snapshot before the choice (backend
    /// `source_rows`); absent on answers cached before the comparison
    /// existed, and absent while no candidate was compatible.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub sources: Field<Vec<SourceRow>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One synergy, favored opponent, counter or lane matchup.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchupEntry {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub position: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub win_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub games: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `fetch_synergies` — duo synergies and the lane matchups of a champion.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynergiesPayload {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub source: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub position: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub synergies: Field<Vec<MatchupEntry>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub favored: Field<Vec<MatchupEntry>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub counters: Field<Vec<MatchupEntry>>,
    /// The full lane list, sorted by games.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub matchups: Field<Vec<MatchupEntry>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub context: Field<RecContext>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub stale: Field<bool>,
    /// `deeplol` when the KR matchups of a build stand in for op.gg.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub fallback_source: Field<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
