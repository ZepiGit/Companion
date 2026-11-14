//! The relative time of a match row (`profileTimeAgo`, ui/profile-view.js:595).
//!
//! `timeAgo` of ui/dom.js formats through `Intl.RelativeTimeFormat` in the UI
//! language. This crate has no locale data, and the per-language strings are
//! not in the main line yet, so [`time_label`] is the one place the language
//! enters: English for every language (French through the baguette Easter
//! egg, like dom.js), until a per-language formatter replaces its body.

use crate::format::time_ago;
use crate::i18n::baguettify;

/// The largest instant a JS `Date` can hold (ms since the epoch).
const MAX_DATE_MS: f64 = 8.64e15;

/// `timeAgo(ts)` for the language of the UI.
pub fn time_label(timestamp: f64, now: f64, lang: &str) -> String {
    let english = time_ago(timestamp, now);
    if lang == "fr" {
        baguettify(&english)
    } else {
        english
    }
}

/// `profileTimeAgo`: the time since a game; `–` for a missing, zero,
/// negative or impossible timestamp.
pub fn profile_time_ago(created_at: Option<f64>, now: f64, lang: &str) -> String {
    match created_at {
        Some(timestamp) if timestamp.is_finite() && timestamp > 0.0 && timestamp <= MAX_DATE_MS => {
            time_label(timestamp, now, lang)
        }
        _ => "\u{2013}".to_owned(),
    }
}
