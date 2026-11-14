//! Lenient serde helpers for the profile payloads. The producers (LCU
//! mappers, the SQLite readers, the preview mock) omit unknown values, but
//! cached snapshots and hand-written fixtures can carry the wrong JSON type;
//! the JS reads every field through `typeof` guards, so a malformed field
//! must read as unknown instead of failing the whole profile.

use serde::{Deserialize, Deserializer, Serializer};
use serde_json::Value;

/// A JSON number as `f64`; every other JSON type reads as unknown.
pub fn opt_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    Ok(Value::deserialize(deserializer)?.as_f64())
}

/// A JSON string; numbers stringify (JS keys like `divisions[row.division]`
/// treat `3` and `"3"` alike); every other type reads as unknown.
pub fn opt_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::String(text) => Some(text),
        Value::Number(number) => number.as_f64().map(crate::format::js_number_string),
        _ => None,
    })
}

/// Like [`opt_text`] with the empty string as the unknown value.
pub fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    opt_text(deserializer).map(Option::unwrap_or_default)
}

/// A JSON boolean; anything else is `false` (`row.current` is only truthy for
/// a real `true` in the data the backend sends).
pub fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(matches!(
        Value::deserialize(deserializer)?,
        Value::Bool(true)
    ))
}

/// Writes an unknown-free number the way `JSON.stringify` does: integral
/// values without a fraction (`73`, not `73.0`).
pub fn serialize_number<S: Serializer>(
    value: &Option<f64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(number) if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 => {
            serializer.serialize_i64(*number as i64)
        }
        Some(number) => serializer.serialize_f64(*number),
        None => serializer.serialize_none(),
    }
}
