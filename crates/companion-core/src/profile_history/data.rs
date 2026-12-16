//! The typed form of the match history payloads: the match rows of
//! `get_match_history` and the client window, the participants of a match
//! detail, and the two timelines (`match_json`, `participant_json`,
//! `parse_match_detail`, `parse_match_timeline`, `parse_v5_timeline` of the
//! backend, and the preview mock that stands in for them in the Live Suite).
//!
//! Every field is a [`Field`]: a key the producer never wrote, an explicit
//! `null`, or a value. The backend leaves out what it does not know, the mock
//! writes `null` in places (`position: null` of an ARAM row), and the old UI
//! reads both as unknown — but a payload read and written again keeps the
//! difference, key for key.
//!
//! The readers are as tolerant as the JS that consumes the rows
//! (`profileNumber`, `Array.isArray`, `typeof`): a value of the wrong type
//! reads as a key that was not there instead of failing the whole payload,
//! because a snapshot stored by an older build or a hand-written fixture can
//! carry one.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::field::Field;
use crate::profile::MatchRow;

/// An `f64` that is written without a fraction when it is integral, the way
/// `JSON.stringify` writes it.
pub(crate) mod num {
    use serde::{Deserializer, Serializer};

    use super::Field;
    use crate::profile_overview::lenient;

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Field<f64>, D::Error> {
        Field::read(deserializer, |value| value.as_f64())
    }

    pub fn serialize<S: Serializer>(value: &Field<f64>, serializer: S) -> Result<S::Ok, S::Error> {
        match value {
            Field::Value(number) => lenient::serialize_number(&Some(*number), serializer),
            _ => serializer.serialize_none(),
        }
    }
}

/// An integral JSON number; a fraction, a string or any other type reads as
/// a missing key.
pub(crate) mod int {
    use serde::{Deserializer, Serializer};
    use serde_json::Value;

    use super::Field;

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Field<i64>, D::Error> {
        Field::read(deserializer, integer_of)
    }

    pub fn serialize<S: Serializer>(value: &Field<i64>, serializer: S) -> Result<S::Ok, S::Error> {
        crate::profile_history::field::serialize_value(value, serializer)
    }

    /// `Number.isInteger` over a JSON number (the safe-integer range keeps
    /// the cast exact).
    pub fn integer_of(value: &Value) -> Option<i64> {
        let number = value.as_f64()?;
        (number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0).then_some(number as i64)
    }
}

/// A JSON string; anything else reads as a missing key.
pub(crate) mod text {
    use serde::{Deserializer, Serializer};

    use super::Field;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Field<String>, D::Error> {
        Field::read(deserializer, |value| value.as_str().map(str::to_owned))
    }

    pub fn serialize<S: Serializer>(
        value: &Field<String>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        crate::profile_history::field::serialize_value(value, serializer)
    }
}

/// A JSON boolean (`typeof m.win === "boolean"`); anything else is no result.
pub(crate) mod flag {
    use serde::{Deserializer, Serializer};

    use super::Field;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Field<bool>, D::Error> {
        Field::read(deserializer, |value| value.as_bool())
    }

    pub fn serialize<S: Serializer>(value: &Field<bool>, serializer: S) -> Result<S::Ok, S::Error> {
        crate::profile_history::field::serialize_value(value, serializer)
    }
}

/// The integral entries of an array of ids (items); the list keeps its order,
/// an entry that is no integer carries no icon either way and drops out.
mod ids {
    use serde::{Deserializer, Serializer};

    use super::Field;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Field<Vec<i64>>, D::Error> {
        Field::read(deserializer, |value| {
            Some(
                value
                    .as_array()?
                    .iter()
                    .filter_map(super::int::integer_of)
                    .collect(),
            )
        })
    }

    pub fn serialize<S: Serializer>(
        value: &Field<Vec<i64>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        crate::profile_history::field::serialize_value(value, serializer)
    }
}

/// An array of ids that keeps its slots (summoner spells): the player minis
/// show the first two slots, so an empty slot must hold its place.
mod slots {
    use serde::{Deserializer, Serializer};

    use super::Field;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Field<Vec<Option<i64>>>, D::Error> {
        Field::read(deserializer, |value| {
            Some(
                value
                    .as_array()?
                    .iter()
                    .map(super::int::integer_of)
                    .collect(),
            )
        })
    }

    pub fn serialize<S: Serializer>(
        value: &Field<Vec<Option<i64>>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        crate::profile_history::field::serialize_value(value, serializer)
    }
}

/// An array of objects, each read leniently; a non-array reads as a missing
/// key, an entry that is no object reads as an empty record.
pub(crate) mod records {
    use serde::de::DeserializeOwned;
    use serde::{Deserializer, Serialize, Serializer};

    use super::Field;

    pub fn deserialize<'de, D, T>(deserializer: D) -> Result<Field<Vec<T>>, D::Error>
    where
        D: Deserializer<'de>,
        T: DeserializeOwned + Default,
    {
        Field::read(deserializer, |value| {
            Some(
                value
                    .as_array()?
                    .iter()
                    .map(|entry| serde::Deserialize::deserialize(entry).unwrap_or_default())
                    .collect(),
            )
        })
    }

    pub fn serialize<S: Serializer, T: Serialize>(
        value: &Field<Vec<T>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        crate::profile_history::field::serialize_value(value, serializer)
    }
}

/// Any JSON value (the rune set): kept raw, normalized where it is shown.
mod object {
    use serde::{Deserializer, Serializer};
    use serde_json::Value;

    use super::Field;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Field<Value>, D::Error> {
        Field::read(deserializer, |value| Some(value.clone()))
    }

    pub fn serialize<S: Serializer>(
        value: &Field<Value>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        crate::profile_history::field::serialize_value(value, serializer)
    }
}

/// One match row of the own history (`get_match_history`) or of the client
/// window (`get_profile`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub game_id: Field<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub puuid: Field<String>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub participant_id: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub subteam_id: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub placement: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub champion_id: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub queue_id: Field<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub game_mode: Field<String>,
    #[serde(default, with = "flag", skip_serializing_if = "Field::is_missing")]
    pub win: Field<bool>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub kills: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub deaths: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub assists: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub level: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub gold: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub damage_dealt: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub damage_taken: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub vision_score: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub duration_sec: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub created_at: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub cs: Field<f64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub role: Field<String>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub lane: Field<String>,
    /// The lane the match history derives from role and lane (Rift only).
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub position: Field<String>,
    #[serde(default, with = "ids", skip_serializing_if = "Field::is_missing")]
    pub items: Field<Vec<i64>>,
    #[serde(default, with = "slots", skip_serializing_if = "Field::is_missing")]
    pub spells: Field<Vec<Option<i64>>>,
    #[serde(default, with = "object", skip_serializing_if = "Field::is_missing")]
    pub runes: Field<Value>,
    /// The game build the match was played on (`16.24.735.1234`). Missing for
    /// rows stored before schema v12 and for sources that do not report it.
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub game_version: Field<String>,
    #[serde(default, with = "ids", skip_serializing_if = "Field::is_missing")]
    pub opponent_champion_ids: Field<Vec<i64>>,
}

impl HistoryRow {
    /// The rows of a payload as typed rows. An entry that is no object stays
    /// a default row: it still counts as a game, with every statistic unknown.
    pub fn from_values(values: &[Value]) -> Vec<Self> {
        values
            .iter()
            .map(|value| serde::Deserialize::deserialize(value).unwrap_or_default())
            .collect()
    }

    /// The fields the shared derivations (recap, most played, badges, the
    /// performance chart) read.
    pub fn match_row(&self) -> MatchRow {
        MatchRow {
            champion_id: self.champion_id.get(),
            game_id: self.game_id.get(),
            queue_id: self.queue_id.get(),
            game_mode: self.game_mode.value().cloned(),
            duration_sec: self.duration_sec.get(),
            kills: self.kills.get(),
            deaths: self.deaths.get(),
            assists: self.assists.get(),
            win: self.win.get(),
            cs: self.cs.get(),
            damage_dealt: self.damage_dealt.get(),
            gold: self.gold.get(),
        }
    }
}

/// One participant of a match detail (`get_match_detail`,
/// `get_match_details`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Participant {
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub participant_id: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub team_id: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub subteam_id: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub placement: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub champion_id: Field<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub puuid: Field<String>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub name: Field<String>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub profile_icon_id: Field<i64>,
    #[serde(default, with = "flag", skip_serializing_if = "Field::is_missing")]
    pub win: Field<bool>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub kills: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub deaths: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub assists: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub cs: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub gold: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub damage_dealt: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub damage_taken: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub level: Field<f64>,
    #[serde(default, with = "ids", skip_serializing_if = "Field::is_missing")]
    pub items: Field<Vec<i64>>,
    #[serde(default, with = "slots", skip_serializing_if = "Field::is_missing")]
    pub spells: Field<Vec<Option<i64>>>,
    #[serde(default, with = "object", skip_serializing_if = "Field::is_missing")]
    pub runes: Field<Value>,
}

/// A match detail: the metadata and every participant of both teams.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchDetail {
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub game_id: Field<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub game_mode: Field<String>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub queue_id: Field<i64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub duration_sec: Field<f64>,
    /// Missing or not a list: the panel says there are no details.
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub participants: Field<Vec<Participant>>,
}

/// One skill level-up of `get_match_timeline`: when (ms) and which of the
/// four slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SkillPoint {
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub t: Field<f64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub slot: Field<i64>,
}

/// What `get_match_timeline` knows about one participant: the skill order
/// (the panel reads it) and the item events (kept for the item history).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParticipantTimeline {
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub items: Field<Vec<Value>>,
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub skills: Field<Vec<SkillPoint>>,
}

/// `get_match_timeline`: the item and skill timeline per participant id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    /// The game the preview mock tags its answer with (the backend writes the
    /// participants only).
    #[serde(
        default,
        rename = "gameId",
        with = "int",
        skip_serializing_if = "Field::is_missing"
    )]
    pub game_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub participants: Field<BTreeMap<String, ParticipantTimeline>>,
}

impl Timeline {
    /// The skill points of one participant, in the order the backend wrote
    /// them; empty without any.
    pub fn skills_of(&self, participant_id: i64) -> &[SkillPoint] {
        self.participants
            .value()
            .and_then(|participants| participants.get(&participant_id.to_string()))
            .and_then(|participant| participant.skills.value())
            .map_or(&[], Vec::as_slice)
    }
}

/// One frame of the gold curve: seconds into the game and the total gold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GoldPoint {
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub t: Field<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub g: Field<f64>,
}

/// One event of the V5 timeline; only kills are written, on the killer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V5Event {
    #[serde(default, with = "num", skip_serializing_if = "Field::is_missing")]
    pub t: Field<f64>,
    #[serde(
        default,
        rename = "type",
        with = "text",
        skip_serializing_if = "Field::is_missing"
    )]
    pub kind: Field<String>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub killer_id: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub victim_id: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub assists: Field<Vec<i64>>,
}

/// The gold curve and the kills of one participant.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct V5Participant {
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub gold: Field<Vec<GoldPoint>>,
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub events: Field<Vec<V5Event>>,
}

/// `get_match_v5_timeline`: the Riot Match-V5 timeline reduced to the gold
/// curve view.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct V5Timeline {
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub participants: Field<BTreeMap<String, V5Participant>>,
}

impl V5Timeline {
    pub fn participant(&self, participant_id: i64) -> Option<&V5Participant> {
        self.participants.value()?.get(&participant_id.to_string())
    }
}
