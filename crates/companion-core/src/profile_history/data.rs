//! The typed form of the match history payloads: the match rows of
//! `get_match_history` and the client window, the participants of a match
//! detail, and the two timelines. The producers (`match_json`,
//! `participant_json`, `parse_match_detail`, `parse_match_timeline` and
//! `parse_v5_timeline` of the backend) leave out what they do not know and
//! never write `null`, so every field here is optional and skipped when
//! absent: a payload read and written again keeps its key set.
//!
//! The readers are as tolerant as the JS that consumes the rows
//! (`profileNumber`, `Array.isArray`, `typeof`): a value of the wrong type
//! reads as unknown instead of failing the whole payload, because a snapshot
//! stored by an older build or a hand-written fixture can carry one.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::profile::MatchRow;

/// An `f64` that is written without a fraction when it is integral, the way
/// `JSON.stringify` writes it; any other JSON type reads as unknown.
mod num {
    use serde::{Deserializer, Serializer};

    use crate::profile_overview::lenient;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<f64>, D::Error> {
        lenient::opt_number(deserializer)
    }

    pub fn serialize<S: Serializer>(value: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error> {
        lenient::serialize_number(value, serializer)
    }
}

/// An integral JSON number; a fraction, a string or any other type reads as
/// unknown.
mod int {
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::Value;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<i64>, D::Error> {
        Ok(integer_of(&Value::deserialize(deserializer)?))
    }

    pub fn serialize<S: Serializer>(value: &Option<i64>, serializer: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => serializer.serialize_i64(*value),
            None => serializer.serialize_none(),
        }
    }

    /// `Number.isInteger` over a JSON number (the safe-integer range keeps
    /// the cast exact).
    pub fn integer_of(value: &Value) -> Option<i64> {
        let number = value.as_f64()?;
        (number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0).then_some(number as i64)
    }
}

/// A JSON string; anything else reads as unknown.
mod text {
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::Value;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<String>, D::Error> {
        Ok(match Value::deserialize(deserializer)? {
            Value::String(text) => Some(text),
            _ => None,
        })
    }

    pub fn serialize<S: Serializer>(
        value: &Option<String>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => serializer.serialize_str(value),
            None => serializer.serialize_none(),
        }
    }
}

/// A JSON boolean (`typeof m.win === "boolean"`); anything else is no result.
mod flag {
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::Value;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<bool>, D::Error> {
        Ok(match Value::deserialize(deserializer)? {
            Value::Bool(value) => Some(value),
            _ => None,
        })
    }

    pub fn serialize<S: Serializer>(
        value: &Option<bool>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => serializer.serialize_bool(*value),
            None => serializer.serialize_none(),
        }
    }
}

/// The integral entries of an array of ids (items); the list keeps its order,
/// an entry that is no integer carries no icon either way and drops out.
mod ids {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_json::Value;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Vec<i64>>, D::Error> {
        Ok(match Value::deserialize(deserializer)? {
            Value::Array(entries) => {
                Some(entries.iter().filter_map(super::int::integer_of).collect())
            }
            _ => None,
        })
    }

    pub fn serialize<S: Serializer>(
        value: &Option<Vec<i64>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.serialize(serializer)
    }
}

/// An array of ids that keeps its slots (summoner spells): the player minis
/// show the first two slots, so an empty slot must hold its place.
mod slots {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_json::Value;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Vec<Option<i64>>>, D::Error> {
        Ok(match Value::deserialize(deserializer)? {
            Value::Array(entries) => Some(entries.iter().map(super::int::integer_of).collect()),
            _ => None,
        })
    }

    pub fn serialize<S: Serializer>(
        value: &Option<Vec<Option<i64>>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.serialize(serializer)
    }
}

/// An array of objects, each read leniently; a non-array reads as unknown, an
/// entry that is no object reads as an empty record.
fn records<'de, D, T>(deserializer: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(entries) => Some(
            entries
                .into_iter()
                .map(|entry| serde_json::from_value(entry).unwrap_or_default())
                .collect(),
        ),
        _ => None,
    })
}

/// A JSON object (the rune set): kept raw, normalized where it is shown.
fn object<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Ok(Some(Value::deserialize(deserializer)?).filter(|value| !value.is_null()))
}

/// One match row of the own history (`get_match_history`) or of the client
/// window (`get_profile`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub game_id: Option<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Option::is_none")]
    pub puuid: Option<String>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub participant_id: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub subteam_id: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub placement: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub champion_id: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub queue_id: Option<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Option::is_none")]
    pub game_mode: Option<String>,
    #[serde(default, with = "flag", skip_serializing_if = "Option::is_none")]
    pub win: Option<bool>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub kills: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub deaths: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub assists: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub gold: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub damage_dealt: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub damage_taken: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub vision_score: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub cs: Option<f64>,
    #[serde(default, with = "text", skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, with = "text", skip_serializing_if = "Option::is_none")]
    pub lane: Option<String>,
    /// The lane the match history derives from role and lane (Rift only).
    #[serde(default, with = "text", skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
    #[serde(default, with = "ids", skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<i64>>,
    #[serde(default, with = "slots", skip_serializing_if = "Option::is_none")]
    pub spells: Option<Vec<Option<i64>>>,
    #[serde(
        default,
        deserialize_with = "object",
        skip_serializing_if = "Option::is_none"
    )]
    pub runes: Option<Value>,
}

impl HistoryRow {
    /// The rows of a payload as typed rows. An entry that is no object stays
    /// a default row: it still counts as a game, with every statistic unknown.
    pub fn from_values(values: &[Value]) -> Vec<Self> {
        values
            .iter()
            .map(|value| serde_json::from_value(value.clone()).unwrap_or_default())
            .collect()
    }

    /// The fields the shared derivations (recap, most played, badges, the
    /// performance chart) read.
    pub fn match_row(&self) -> MatchRow {
        MatchRow {
            champion_id: self.champion_id,
            game_id: self.game_id,
            queue_id: self.queue_id,
            game_mode: self.game_mode.clone(),
            duration_sec: self.duration_sec,
            kills: self.kills,
            deaths: self.deaths,
            assists: self.assists,
            win: self.win,
            cs: self.cs,
            damage_dealt: self.damage_dealt,
            gold: self.gold,
        }
    }
}

/// One participant of a match detail (`get_match_detail`,
/// `get_match_details`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Participant {
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub participant_id: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub team_id: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub subteam_id: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub placement: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub champion_id: Option<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Option::is_none")]
    pub puuid: Option<String>,
    #[serde(default, with = "text", skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub profile_icon_id: Option<i64>,
    #[serde(default, with = "flag", skip_serializing_if = "Option::is_none")]
    pub win: Option<bool>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub kills: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub deaths: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub assists: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub cs: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub gold: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub damage_dealt: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    #[serde(default, with = "ids", skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<i64>>,
    #[serde(default, with = "slots", skip_serializing_if = "Option::is_none")]
    pub spells: Option<Vec<Option<i64>>>,
    #[serde(
        default,
        deserialize_with = "object",
        skip_serializing_if = "Option::is_none"
    )]
    pub runes: Option<Value>,
}

/// A match detail: the metadata and every participant of both teams.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchDetail {
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub game_id: Option<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Option::is_none")]
    pub game_mode: Option<String>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub queue_id: Option<i64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    /// Missing or not a list: the panel says there are no details.
    #[serde(
        default,
        deserialize_with = "records",
        skip_serializing_if = "Option::is_none"
    )]
    pub participants: Option<Vec<Participant>>,
}

/// One skill level-up of `get_match_timeline`: when (ms) and which of the
/// four slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SkillPoint {
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub slot: Option<i64>,
}

/// What `get_match_timeline` knows about one participant: the skill order
/// (the panel reads it) and the item events (kept for the item history).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParticipantTimeline {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<Value>>,
    #[serde(
        default,
        deserialize_with = "records",
        skip_serializing_if = "Option::is_none"
    )]
    pub skills: Option<Vec<SkillPoint>>,
}

/// `get_match_timeline`: the item and skill timeline per participant id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub participants: Option<BTreeMap<String, ParticipantTimeline>>,
}

impl Timeline {
    /// The skill points of one participant, in the order the backend wrote
    /// them; empty without any.
    pub fn skills_of(&self, participant_id: i64) -> &[SkillPoint] {
        self.participants
            .as_ref()
            .and_then(|participants| participants.get(&participant_id.to_string()))
            .and_then(|participant| participant.skills.as_deref())
            .unwrap_or_default()
    }
}

/// One frame of the gold curve: seconds into the game and the total gold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GoldPoint {
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub g: Option<f64>,
}

/// One event of the V5 timeline; only kills are written, on the killer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V5Event {
    #[serde(default, with = "num", skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
    #[serde(
        default,
        rename = "type",
        with = "text",
        skip_serializing_if = "Option::is_none"
    )]
    pub kind: Option<String>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub killer_id: Option<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Option::is_none")]
    pub victim_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assists: Option<Vec<i64>>,
}

/// The gold curve and the kills of one participant.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct V5Participant {
    #[serde(
        default,
        deserialize_with = "records",
        skip_serializing_if = "Option::is_none"
    )]
    pub gold: Option<Vec<GoldPoint>>,
    #[serde(
        default,
        deserialize_with = "records",
        skip_serializing_if = "Option::is_none"
    )]
    pub events: Option<Vec<V5Event>>,
}

/// `get_match_v5_timeline`: the Riot Match-V5 timeline reduced to the gold
/// curve view.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct V5Timeline {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub participants: Option<BTreeMap<String, V5Participant>>,
}

impl V5Timeline {
    pub fn participant(&self, participant_id: i64) -> Option<&V5Participant> {
        self.participants.as_ref()?.get(&participant_id.to_string())
    }
}
