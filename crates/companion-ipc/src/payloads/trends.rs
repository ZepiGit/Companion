//! `fetch_champion_trends`, the answer the trends view of the champion page
//! renders (`recommendations/trends.rs` and the Arena source of the backend).
//!
//! The answer has four forms: an `available` one with the series, an
//! `unavailable` one for modes without a public series, an `error` one with a
//! `reason`, and the page scrape without a `status`. The members the view
//! reads are named; the rest (`rateUnit`, `metadata`, `sections`, provider
//! extras of the points) travels in `extra`, so an answer re-serializes
//! unchanged. Every named member is a [`Field`]: the producers write `null`
//! for a rank, a rate, a population or a position they have no value for,
//! and leave keys out elsewhere, and both forms must survive a roundtrip.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::recommendations::{RecContext, SectionState};
use super::Field;

/// One point of a patch or day series.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendPoint {
    /// The patch (`16.15`) or, in a daily series, the day.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub version: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub date: Field<String>,
    /// In percent; `null` where the source has no value for the point.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub rate: Field<f64>,
    /// `null` in the modes that rank nothing.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub rank: Field<u64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub games: Field<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One bucket of the win rate by game length.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LengthPoint {
    /// The start of the bucket in minutes: 0, 25, 30, 35 or 40.
    #[serde(
        default,
        rename = "game_length",
        skip_serializing_if = "Field::is_absent"
    )]
    pub game_length: Field<u64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub rate: Field<f64>,
    /// The champion's average over all buckets; `null` where the source has none.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub average: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub rank: Field<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The three series of the view.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendMetrics {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub win_rate: Field<Vec<TrendPoint>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub pick_rate: Field<Vec<TrendPoint>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub ban_rate: Field<Vec<TrendPoint>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// How far the rank of each metric moved against the patch before.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankDelta {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub win_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub pick_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub ban_rate: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The current value of each metric; the page scrape adds the rank deltas.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendSummary {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub win_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub pick_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub ban_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub rank_delta: Field<RankDelta>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `fetch_champion_trends`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionTrendsPayload {
    /// `available`, `unavailable` or `error`; the page scrape has none.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub status: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub reason: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub source: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub mode: Field<String>,
    /// The lane in Rift; `null` in the other modes.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub position: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub patch: Field<String>,
    /// `daily` for the Arena series; the others run by patch.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub series_kind: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub tier: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub region: Field<String>,
    /// `true` when a cached answer stands in for a failed fetch.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub stale: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub summary: Field<TrendSummary>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub metrics: Field<TrendMetrics>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub game_length: Field<Vec<LengthPoint>>,
    /// The number of champions ranked in the lane; `null` without one.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub population: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub context: Field<RecContext>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub sections: Field<BTreeMap<String, SectionState>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
