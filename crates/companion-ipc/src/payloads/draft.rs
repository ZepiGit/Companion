//! The champion select: the `champ-select` event (`draft_snapshot`,
//! `apply_draft_context` and `clear_champ_select` of the backend's LCU client,
//! stamped with `seq` on the way out) and the two answers the draft board
//! asks for, `get_draft_intel` (`draft_intel::DraftIntel`) and
//! `get_pick_suggestions` (`pick_advisor::get_pick_suggestions`).
//!
//! The members the board reads are named; everything else (raw LCU
//! positions, the bench, reroll counts, the timer's raw fields) travels in
//! `extra`, so a snapshot re-serializes unchanged. Every named member is a
//! [`Field`]: the producer writes `null` for context fields the queue does
//! not know yet (`gameId`, `gamePatch`, `modeVariant`, the lanes outside
//! Rift), the LCU leaves keys out of unrevealed cells, and the preview
//! fixtures write `null` for unknown champions and names; all three forms
//! must survive a roundtrip.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::Field;

/// The `champ-select` payload. An ended champ select carries `active: false`
/// and an empty or missing board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampSelectSnapshot {
    /// Counts every emitted snapshot; an older one must never overwrite a
    /// newer one.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub seq: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub active: Field<bool>,
    /// The own pick, or the pick intent before the lock; `0` without one.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub name: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub mode: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub game_mode: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub queue_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub map_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub game_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub game_patch: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub mode_variant: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub context_generation: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub session_key: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub role: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub position: Field<String>,
    /// The own team's revealed picks, with the identities the LCU discloses.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub allies: Field<Vec<DraftChampion>>,
    /// The enemy team's revealed picks.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub enemies: Field<Vec<DraftChampion>>,
    /// The enemy picks with their assigned lanes.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub enemy_positions: Field<Vec<DraftChampion>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub my_team_cell: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub my_team: Field<Vec<DraftCell>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub their_team: Field<Vec<DraftCell>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub actions: Field<Vec<DraftAction>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub bans: Field<DraftBans>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub timer: Field<DraftTimer>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One entry of `allies`, `enemies` and `enemyPositions`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftChampion {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub name: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub puuid: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub position: Field<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One cell of `myTeam` or `theirTeam`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftCell {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub cell_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub slot: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_pick_intent: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id_hovered: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub spell1_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub spell2_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub assigned_position: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub selected_position: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub is_local: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub puuid: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub game_name: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub name: Field<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One pick or ban action of the draft.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftAction {
    #[serde(default, rename = "type", skip_serializing_if = "Field::is_absent")]
    pub kind: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub actor_cell_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub completed: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub is_in_progress: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub id: Field<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The bans of both teams, as champion ids.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftBans {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub my_team_bans: Field<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub their_team_bans: Field<Vec<i64>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The phase clock of the LCU.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftTimer {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub phase: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub is_finished: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub adjusted_time_left_in_phase: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `get_draft_intel`: the heuristic team analysis.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftIntelPayload {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub heuristic: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub ally: Field<TeamTraits>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub enemy: Field<TeamTraits>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub matchups: Field<Vec<IntelMatchup>>,
    /// i18n keys of the composition warnings (`comp.*`).
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub warnings: Field<Vec<String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The trait counts of one team.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamTraits {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub engage: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub frontline: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub peel: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub scaling: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub burst: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub known: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub unknown: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The heuristic lane verdict against one known enemy.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntelMatchup {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub name: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub verdict: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub early: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub late: Field<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `get_pick_suggestions`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickSuggestionsPayload {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub suggestions: Field<Vec<PickSuggestion>>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub enemy_known: Field<bool>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub pool_size: Field<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One suggested champion: the score and its parts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickSuggestion {
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub champion_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub name: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub score: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub own_win_rate: Field<f64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub own_games: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub own_wins: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub meta_win_rate: Field<f64>,
    /// `FAVORED`, `EVEN`, `UNFAVORED` or `UNKNOWN`.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub heuristic: Field<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
