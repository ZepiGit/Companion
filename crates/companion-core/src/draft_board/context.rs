//! The running match (`activeMatchContext` of ui/main.js): the context
//! `updateMatchContext` builds from a champ-select or live payload, its
//! identity key (`dataContextKey`) and the check that a recommendation
//! answers it (`recommendationMatches`).

use serde_json::{Map, Value};

use crate::context::{normalize_context, normalize_role, GameContext};
use crate::items::ItemContext;

/// `activeMatchContext`: the normalized game context of the payload plus the
/// identity of the session and the browse filters at the time it was built.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchContext {
    pub game: GameContext,
    /// `payload.gamePatch ?? null` and the three identity members.
    pub game_patch: Value,
    pub session_key: Value,
    pub game_id: Value,
    pub generation: Value,
    /// `recRegion()` and `recTier()`.
    pub region: String,
    pub tier: String,
    /// `LolData.itemVersion || LolData.version`; `None` is `undefined`.
    pub asset_version: Option<String>,
}

/// JS `Number(value) || 0` for an id-like member: a number, a numeric
/// string, `true`; `NaN` and everything else is 0.
pub(crate) fn number_or_zero(value: Option<&Value>) -> f64 {
    let number = match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() {
                0.0
            } else {
                text.parse().unwrap_or(0.0)
            }
        }
        Some(Value::Bool(true)) => 1.0,
        _ => 0.0,
    };
    if number.is_nan() {
        0.0
    } else {
        number
    }
}

/// `payload[key] ?? null`.
fn member(payload: &Value, key: &str) -> Value {
    payload.get(key).cloned().unwrap_or(Value::Null)
}

impl MatchContext {
    /// `updateMatchContext(payload)`: the champion is
    /// `Number(payload.championId) || LolData.champId(payload.champion) || null`.
    pub fn from_payload(
        payload: &Value,
        champ_id_of: &dyn Fn(&str) -> Option<i64>,
        region: &str,
        tier: &str,
        asset_version: Option<&str>,
    ) -> Self {
        let number = number_or_zero(payload.get("championId"));
        let champion = if number != 0.0 {
            if number.fract() == 0.0 && number.abs() < 9e15 {
                Value::from(number as i64)
            } else {
                Value::from(number)
            }
        } else {
            payload
                .get("champion")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .and_then(champ_id_of)
                .map_or(Value::Null, Value::from)
        };
        let mut input = payload.clone();
        if let Some(object) = input.as_object_mut() {
            object.insert("championId".to_owned(), champion);
        } else {
            input = serde_json::json!({ "championId": champion });
        }
        Self {
            game: normalize_context(&input),
            game_patch: member(payload, "gamePatch"),
            session_key: member(payload, "sessionKey"),
            game_id: member(payload, "gameId"),
            generation: member(payload, "contextGeneration"),
            region: region.to_owned(),
            tier: tier.to_owned(),
            asset_version: asset_version.map(str::to_owned),
        }
    }

    pub fn champion_id(&self) -> Option<i64> {
        self.game.champion_id
    }

    pub fn mode(&self) -> &'static str {
        self.game.mode
    }

    pub fn role(&self) -> Option<&'static str> {
        self.game.role
    }

    /// The object as the JS holds it: the normalized context with region,
    /// tier and asset version replaced in place, then the four identity
    /// members. An `undefined` asset version leaves its key out, as
    /// `JSON.stringify` does.
    pub fn to_json(&self) -> Value {
        let mut object = match serde_json::to_value(&self.game) {
            Ok(Value::Object(object)) => object,
            _ => Map::new(),
        };
        object.insert("region".to_owned(), Value::from(self.region.clone()));
        object.insert("tier".to_owned(), Value::from(self.tier.clone()));
        match &self.asset_version {
            Some(version) => {
                object.insert("assetVersion".to_owned(), Value::from(version.clone()));
            }
            None => {
                object.shift_remove("assetVersion");
            }
        }
        object.insert("gamePatch".to_owned(), self.game_patch.clone());
        object.insert("sessionKey".to_owned(), self.session_key.clone());
        object.insert("gameId".to_owned(), self.game_id.clone());
        object.insert("generation".to_owned(), self.generation.clone());
        Value::Object(object)
    }

    /// `dataContextKey(context)`: the normalized context has no `position`,
    /// so that member of the key is always `null`.
    pub fn key(&self) -> String {
        serde_json::json!([
            self.game.champion_id,
            self.game.mode,
            self.game.mode_variant,
            self.game.role,
            null,
            self.region,
            self.tier,
            self.asset_version,
            self.session_key,
            self.game_id,
            self.generation,
        ])
        .to_string()
    }

    /// The item rules of the match (`itemAvailability(id, activeMatchContext)`).
    pub fn item_context(&self) -> ItemContext {
        ItemContext::from_json(&self.to_json())
    }

    /// The item rules of `compatibleRecommendation`: the context with the
    /// version of the loaded item table.
    pub fn item_context_with(&self, asset_version: Option<&str>) -> ItemContext {
        let mut json = self.to_json();
        if let Some(object) = json.as_object_mut() {
            match asset_version {
                Some(version) => {
                    object.insert("assetVersion".to_owned(), Value::from(version));
                }
                None => {
                    object.shift_remove("assetVersion");
                }
            }
        }
        ItemContext::from_json(&json)
    }
}

/// `recommendationMatches(rec, context)` for the running match: the
/// champion, the mode, the variant and, in Rift with a lane, the lane.
pub fn recommendation_matches(rec: &Value, context: &MatchContext) -> bool {
    if !rec.is_object() || context.mode() == "UNKNOWN" {
        return false;
    }
    // `Number(rec.championId ?? rec.context?.championId)`.
    let raw = rec
        .get("championId")
        .filter(|id| !id.is_null())
        .or_else(|| rec.pointer("/context/championId"));
    let id = match raw {
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    };
    let id_ok =
        matches!((id, context.champion_id()), (Some(id), Some(champion)) if id == champion as f64);
    let variant = rec
        .pointer("/context/modeVariant")
        .filter(|value| !value.is_null())
        .cloned()
        .unwrap_or(Value::Null);
    let wanted = context
        .game
        .mode_variant
        .clone()
        .map_or(Value::Null, Value::from);
    let lane_ok = context.mode() != "RIFT"
        || context.role().is_none_or(|role| {
            normalize_role(rec.get("position").and_then(Value::as_str).unwrap_or("")) == role
        });
    id_ok
        && crate::builds_model::recommendation_mode(rec) == context.mode()
        && variant == wanted
        && lane_ok
}
