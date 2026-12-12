//! `timeAgo` of ui/dom.js in every UI language.
//!
//! dom.js builds `Intl.RelativeTimeFormat(lang, { numeric: "auto" })`, which is
//! locale data this crate cannot call. The strings are rebuilt instead, and
//! `tests/relative_time.rs` pins them to what the running `timeAgo` answers
//! with the ICU data of node (`tools/oracle/cases/relative_time.mjs`): every
//! unit, the singular and plural forms, the special words of `numeric: "auto"`
//! ("now", "yesterday" and, in German, Spanish and Korean, the day before
//! yesterday) and the digit grouping of each language.
//!
//! A host with a live `Intl` (the web build) could ask it instead; this port
//! keeps both renderers on one code path and testable without a browser. The
//! price is that the strings follow the ICU release the golden was recorded
//! with, not the one of the user's webview.
//!
//! The buckets are the ones of dom.js, including its quirk that a future
//! timestamp always lands in the seconds bucket (its diff is negative, and
//! `Math.floor` of a negative diff is always `< 60`).
//! French is the baguette Easter egg: dom.js formats in English and
//! baguettifies.

use crate::builds_model::grouped_number;
use crate::i18n::{baguettify, Lang};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Second,
    Minute,
    Hour,
    Day,
}

/// What dom.js hands to `rtf.format(value, unit)`, by the sign of `value`.
enum Elapsed {
    /// `value` is zero: only the seconds bucket can be.
    Now,
    /// A negative value: the time lies in the past.
    Ago(Unit, u64),
    /// A positive value, in seconds: a future stamp never leaves the seconds
    /// bucket, because its elapsed time is negative and so below 60.
    Ahead(u64),
}

/// The signed floored value in its unit, in the JS order of the buckets.
fn elapsed(ts: f64, now: f64) -> Elapsed {
    let sec = ((now - ts) / 1000.0).floor();
    let min = (sec / 60.0).floor();
    let hour = (min / 60.0).floor();
    let days = (hour / 24.0).floor();
    let (value, unit) = if sec < 60.0 {
        (-sec, Unit::Second)
    } else if min < 60.0 {
        (-min, Unit::Minute)
    } else if hour < 24.0 {
        (-hour, Unit::Hour)
    } else {
        (-days, Unit::Day)
    };
    let value = value as i64;
    match value {
        0 => Elapsed::Now,
        value if value < 0 => Elapsed::Ago(unit, value.unsigned_abs()),
        value => Elapsed::Ahead(value.unsigned_abs()),
    }
}

/// `timeAgo(ts)` with `Date.now()` replaced by `now`, in the language of the
/// UI.
pub fn time_ago_in(ts: f64, now: f64, lang: Lang) -> String {
    match lang {
        Lang::En => english(&elapsed(ts, now)),
        Lang::Fr => baguettify(&english(&elapsed(ts, now))),
        Lang::De => german(&elapsed(ts, now)),
        Lang::Es => spanish(&elapsed(ts, now)),
        Lang::Ko => korean(&elapsed(ts, now)),
    }
}

fn number(n: u64, lang: Lang) -> String {
    grouped_number(n as i64, lang)
}

/// The English `numeric: "auto"` strings: "now", "yesterday", the singular
/// forms and the "{n} {unit}s ago" / "in {n} {unit}s" patterns.
fn english(elapsed: &Elapsed) -> String {
    let unit = |unit: Unit| match unit {
        Unit::Second => "second",
        Unit::Minute => "minute",
        Unit::Hour => "hour",
        Unit::Day => "day",
    };
    match *elapsed {
        Elapsed::Now => "now".to_owned(),
        Elapsed::Ago(Unit::Day, 1) => "yesterday".to_owned(),
        Elapsed::Ago(u, 1) => format!("1 {} ago", unit(u)),
        Elapsed::Ago(u, n) => format!("{} {}s ago", number(n, Lang::En), unit(u)),
        Elapsed::Ahead(n) => format!(
            "in {} second{}",
            number(n, Lang::En),
            if n == 1 { "" } else { "s" }
        ),
    }
}

fn german(elapsed: &Elapsed) -> String {
    let unit = |unit: Unit, n: u64| match (unit, n == 1) {
        (Unit::Second, true) => "Sekunde",
        (Unit::Second, false) => "Sekunden",
        (Unit::Minute, true) => "Minute",
        (Unit::Minute, false) => "Minuten",
        (Unit::Hour, true) => "Stunde",
        (Unit::Hour, false) => "Stunden",
        // A single day is "gestern", so only the plural dative is left.
        (Unit::Day, _) => "Tagen",
    };
    match *elapsed {
        Elapsed::Now => "jetzt".to_owned(),
        Elapsed::Ago(Unit::Day, 1) => "gestern".to_owned(),
        Elapsed::Ago(Unit::Day, 2) => "vorgestern".to_owned(),
        Elapsed::Ago(u, n) => format!("vor {} {}", number(n, Lang::De), unit(u, n)),
        Elapsed::Ahead(n) => format!("in {} {}", number(n, Lang::De), unit(Unit::Second, n)),
    }
}

fn spanish(elapsed: &Elapsed) -> String {
    let unit = |unit: Unit, n: u64| match (unit, n == 1) {
        (Unit::Second, true) => "segundo",
        (Unit::Second, false) => "segundos",
        (Unit::Minute, true) => "minuto",
        (Unit::Minute, false) => "minutos",
        (Unit::Hour, true) => "hora",
        (Unit::Hour, false) => "horas",
        (Unit::Day, true) => "día",
        (Unit::Day, false) => "días",
    };
    match *elapsed {
        Elapsed::Now => "ahora".to_owned(),
        Elapsed::Ago(Unit::Day, 1) => "ayer".to_owned(),
        Elapsed::Ago(Unit::Day, 2) => "anteayer".to_owned(),
        Elapsed::Ago(u, n) => format!("hace {} {}", number(n, Lang::Es), unit(u, n)),
        Elapsed::Ahead(n) => format!(
            "dentro de {} {}",
            number(n, Lang::Es),
            unit(Unit::Second, n)
        ),
    }
}

fn korean(elapsed: &Elapsed) -> String {
    let unit = |unit: Unit| match unit {
        Unit::Second => "초",
        Unit::Minute => "분",
        Unit::Hour => "시간",
        Unit::Day => "일",
    };
    match *elapsed {
        Elapsed::Now => "지금".to_owned(),
        Elapsed::Ago(Unit::Day, 1) => "어제".to_owned(),
        Elapsed::Ago(Unit::Day, 2) => "그저께".to_owned(),
        Elapsed::Ago(u, n) => format!("{}{} 전", number(n, Lang::Ko), unit(u)),
        Elapsed::Ahead(n) => format!("{}{} 후", number(n, Lang::Ko), unit(Unit::Second)),
    }
}
