//! The item database and its availability rules, ported from `LolData` in
//! `ui/shared.js` (`normalizeItemData`, `itemAvailability`, `canPriceItem`,
//! `searchItems`, `parseItemSet`, `matchItem`).
//!
//! Input are the already parsed Data Dragon `item.json` and CommunityDragon
//! evidence documents; fetching and caching them belongs to the loader, not to
//! this crate. Nothing here reads a file, the clock or the network.
//!
//! The golden file `tests/golden/items.json` pins every public function to the
//! running JS. Where JS accepts input the typed port cannot represent (item
//! keys that are not canonical integers, fractional gold, non-string tags),
//! the port refuses or drops it instead of guessing; each such place says so.
//!
//! Layout: `db` holds the data types and `normalizeItemData`, `availability`
//! the legality rules, `import` the lookups that turn user text into item ids
//! (search, item-set JSON, one-line-per-item imports).

mod availability;
mod db;
mod import;

pub use availability::{Availability, ItemContext, ItemMode, Purpose, Reason};
pub use db::{majority_patch, Acquisition, Item, ItemDataError, ItemDb, Provenance};
pub(crate) use import::COMPLETE_MIN_GOLD;
pub use import::{ItemSet, SearchHit, DEFAULT_SEARCH_LIMIT};
// Only the integration tests name the cap; the product code reads it in-module.
#[cfg(any(test, feature = "test-support"))]
pub use import::MAX_ENTRY_COUNT;

use serde_json::Value;

/// JS `Number(value)` for the shapes Data Dragon and the item-set exports
/// produce: numbers, decimal strings, null and booleans. Everything else
/// (objects, hex strings, `Infinity`) is NaN here; none of them occurs in the
/// documents this crate reads.
// Unlike js_value::number, rejects "Infinity"/"inf" (the charset has no letters) and arrays as NaN.
fn js_number(value: &Value) -> f64 {
    match value {
        Value::Number(number) => number.as_f64().unwrap_or(f64::NAN),
        Value::Null => 0.0,
        Value::Bool(flag) => f64::from(u8::from(*flag)),
        Value::String(text) => {
            let text = text.trim();
            if text.is_empty() {
                0.0
            } else if text
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
            {
                text.parse().unwrap_or(f64::NAN)
            } else {
                f64::NAN
            }
        }
        Value::Array(_) | Value::Object(_) => f64::NAN,
    }
}

/// The value as an integer when it is one (JS numbers are doubles, so only
/// values exactly representable count), else `None`.
fn js_integer(value: &Value) -> Option<i64> {
    let number = js_number(value);
    (number.is_finite() && number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0)
        .then_some(number as i64)
}

/// A non-empty string, the way `value || null` keeps one.
fn non_empty_str(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.is_empty())
}

/// A version string the way JS `a || b` sees it: empty counts as absent.
fn present_version(version: &Option<String>) -> Option<&str> {
    version.as_deref().filter(|version| !version.is_empty())
}
