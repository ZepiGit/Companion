//! The relative time of a match row (`profileTimeAgo`, ui/profile-view.js:595).
//!
//! `timeAgo` of ui/dom.js formats through `Intl.RelativeTimeFormat` in the UI
//! language; [`crate::relative_time`] rebuilds those strings for every UI
//! language, so the language enters here exactly as it does in the JS.

use super::UNKNOWN;
use crate::i18n::Lang;
use crate::relative_time::time_ago_in;

/// The largest instant a JS `Date` can hold (ms since the epoch).
pub(crate) const MAX_DATE_MS: f64 = 8.64e15;

/// `timeAgo(ts)` for the language code of the UI; an unknown code reads as
/// English, like the language selector.
fn time_label(timestamp: f64, now: f64, lang: &str) -> String {
    time_ago_in(timestamp, now, Lang::from_code(lang).unwrap_or(Lang::En))
}

/// `profileTimeAgo`: the time since a game; `–` for a missing, zero,
/// negative or impossible timestamp.
pub fn profile_time_ago(created_at: Option<f64>, now: f64, lang: &str) -> String {
    match created_at {
        Some(timestamp) if timestamp.is_finite() && timestamp > 0.0 && timestamp <= MAX_DATE_MS => {
            time_label(timestamp, now, lang)
        }
        _ => UNKNOWN.to_owned(),
    }
}
