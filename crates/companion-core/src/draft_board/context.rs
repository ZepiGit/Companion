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
    pub(crate) session_key: Value,
    pub(crate) game_id: Value,
    pub(crate) generation: Value,
    /// `recRegion()` and `recTier()`.
    pub(crate) region: String,
    pub(crate) tier: String,
    /// `LolData.itemVersion || LolData.version`; `None` is `undefined`.
    pub asset_version: Option<String>,
}

/// JS `Number(value) || 0` for an id-like member: a number, a numeric
/// string, `true`; `NaN` and everything else is 0.
fn number_or_zero(value: Option<&Value>) -> f64 {
    // The shared simple reading, with NaN (and a missing member) folded to 0:
    // same result on every JSON shape this id-like member can carry.
    let number = crate::js_value::number_simple_opt(value);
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
    pub(crate) fn from_payload(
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
        // `normalize_context` of the payload with `championId` replaced: the
        // same reading of the one member, without a copy of the payload.
        let mut game = normalize_context(payload);
        game.champion_id = crate::overlay::js_integer(&champion)
            .map(|n| n as i64)
            .filter(|id| *id > 0);
        Self {
            game,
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

    /// The item rules of the match (`itemAvailability(id, activeMatchContext)`):
    /// what `ItemContext::from_json(&self.to_json())` reads, taken from the
    /// typed context directly.
    pub fn item_context(&self) -> ItemContext {
        self.item_context_with(self.asset_version.as_deref())
    }

    /// The item rules of `compatibleRecommendation`: the context with the
    /// version of the loaded item table.
    pub(crate) fn item_context_with(&self, asset_version: Option<&str>) -> ItemContext {
        ItemContext {
            asset_version: asset_version.map(str::to_owned),
            ..ItemContext::from(&self.game)
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The payload with `championId` replaced, normalized: the path
    /// `from_payload` took before it stopped copying the payload.
    fn game_of_a_copy(payload: &Value, champion: Value) -> GameContext {
        let mut input = payload.clone();
        match input.as_object_mut() {
            Some(object) => {
                object.insert("championId".to_owned(), champion);
            }
            None => input = json!({ "championId": champion }),
        }
        normalize_context(&input)
    }

    fn payloads() -> Vec<Value> {
        vec![
            json!({"queueId": 420, "gameMode": "CLASSIC", "mapId": 11, "position": "MIDDLE", "championId": 103, "players": [{"x": 1}], "events": [1, 2, 3]}),
            json!({"queueId": 2400, "gameMode": "KIWI", "mapId": 12, "modeVariant": "mayhem-v2", "champion": "Ahri"}),
            json!({"queueId": 450, "gameMode": "ARAM", "mapId": 12, "championId": 0, "champion": "Unknown"}),
            json!({"gameMode": "TUTORIAL", "mapId": 99, "championId": 7.0, "assetVersion": "16.1.1"}),
            json!({"queueId": 1700, "gameMode": "CHERRY", "mapId": 30, "championId": "12"}),
            json!({}),
            json!(null),
            json!([1, 2]),
        ]
    }

    fn champ(name: &str) -> Option<i64> {
        (name == "Ahri").then_some(103)
    }

    /// The champion comes from the numeric id, then the name, then nothing;
    /// reading it without a copy of the payload gives the same context.
    #[test]
    fn the_context_without_a_payload_copy_is_the_same() {
        for payload in payloads() {
            let context = MatchContext::from_payload(&payload, &champ, "euw", "emerald", None);
            let by_name = payload
                .get("champion")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .and_then(champ)
                .map_or(Value::Null, Value::from);
            let number = number_or_zero(payload.get("championId"));
            let raw = if number != 0.0 {
                if number.fract() == 0.0 && number.abs() < 9e15 {
                    Value::from(number as i64)
                } else {
                    Value::from(number)
                }
            } else {
                by_name
            };
            assert_eq!(context.game, game_of_a_copy(&payload, raw), "{payload}");
        }
    }

    /// The typed item rules equal the JSON round trip they replace, for
    /// every mode, an unknown one, a variant, a missing champion and each
    /// asset version form.
    #[test]
    fn the_item_rules_equal_the_json_round_trip() {
        for payload in payloads() {
            for version in [None, Some(""), Some("16.2.1")] {
                let context = MatchContext::from_payload(&payload, &champ, "euw", "gold", version);
                assert_eq!(
                    context.item_context(),
                    ItemContext::from_json(&context.to_json()),
                    "{payload} {version:?}"
                );
                for table in [None, Some("16.3.1")] {
                    let mut copy = context.clone();
                    copy.asset_version = table.map(str::to_owned);
                    assert_eq!(
                        context.item_context_with(table),
                        ItemContext::from_json(&copy.to_json()),
                        "{payload} {table:?}"
                    );
                }
            }
        }
    }
}
