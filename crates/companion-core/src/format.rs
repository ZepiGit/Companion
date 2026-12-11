//! Number, time and percent formatters from `ui/dom.js`, shared by every
//! window (main, overlay, loadscreen).
//!
//! No I/O, no clock: `time_ago` takes `now` as an explicit parameter (the JS
//! reads `Date.now()`). `RelativeTimeFormat` is locale-bound ICU the crate
//! cannot depend on; the oracle sandbox has no I18N, so dom.js always falls
//! back to `"en"` with `numeric: "auto"` — `time_ago` reproduces exactly that
//! English output, including the dom.js quirk that a future timestamp always
//! lands in the seconds bucket (its diff is negative, and `Math.floor` of a
//! negative diff is always `< 60`).

/// ui/dom.js `pct`: `(x * 100).toFixed(1) + "%"`. The multiplication runs
/// first, in the same order as the JS, so the golden values hit exactly.
pub fn pct(x: f64) -> String {
    format!("{}%", js_fixed(x * 100.0, 1))
}

/// ui/dom.js `fmtTime`: `m:ss` with zero padded seconds, floored parts.
pub fn fmt_time(seconds: f64) -> String {
    let m = (seconds / 60.0).floor();
    let s = (seconds % 60.0).floor();
    format!("{m}:{:02}", s as i64)
}

/// The elapsed bucket of `timeAgo`: the signed floored value in its unit
/// ("second", "minute", "hour" or "day"). The buckets keep the JS order: a
/// negative (future) diff always lands in the seconds bucket because it is
/// always < 60.
pub(crate) fn elapsed_bucket(ts: f64, now: f64) -> (f64, &'static str) {
    let diff = now - ts;
    let sec = (diff / 1000.0).floor();
    let min = (sec / 60.0).floor();
    let hour = (min / 60.0).floor();
    let days = (hour / 24.0).floor();
    if sec < 60.0 {
        (-sec, "second")
    } else if min < 60.0 {
        (-min, "minute")
    } else if hour < 24.0 {
        (-hour, "hour")
    } else {
        (-days, "day")
    }
}

/// ui/dom.js `timeAgo(ts)` with `Date.now()` replaced by `now`. Buckets are
/// seconds/minutes/hours/days by the floored elapsed time; the English
/// `numeric: "auto"` strings are "now", "yesterday"/"tomorrow", the singular
/// forms and the "{n} {unit}s ago" / "in {n} {unit}s" patterns, with the en
/// thousands separator (`in 3,600 seconds`).
pub fn time_ago(ts: f64, now: f64) -> String {
    let (value, unit) = elapsed_bucket(ts, now);
    let n = value as i64;
    let magnitude = n.unsigned_abs();
    if n == 0 {
        return "now".to_string();
    }
    match (unit, n < 0) {
        ("day", true) if magnitude == 1 => "yesterday".to_string(),
        ("day", false) if magnitude == 1 => "tomorrow".to_string(),
        (unit, true) if magnitude == 1 => format!("1 {unit} ago"),
        (unit, true) => format!("{} {unit}s ago", grouped(magnitude)),
        (unit, false) => format!(
            "in {} {unit}{}",
            grouped(magnitude),
            if magnitude == 1 { "" } else { "s" }
        ),
    }
}

/// Thousands-separated integer, the en grouping of RelativeTimeFormat.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// JS `Number.prototype.toFixed(digits)` on a double (values below 1e21): the
/// decimal string closest to the value with `digits` fraction digits, an exact
/// tie rounded up (away from zero for negatives).
///
/// Rust's `{:.prec$}` rounds the exact binary expansion half-to-even, so it
/// differs from the JS rule on dyadic ties such as `0.25` or `2.125`, which
/// recap ratios do hit. A tie value has a terminating expansion with a lone
/// `5` right after the kept digits, so it is found in the exact expansion and
/// nudged up by one ulp before the regular formatting.
pub fn js_fixed(value: f64, digits: usize) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    // JS tests `x < 0`, so negative zero formats without a sign.
    let sign = if value < 0.0 { "-" } else { "" };
    let magnitude = value.abs();
    let exact = format!("{magnitude:.prec$}", prec = digits + 60);
    let dot = exact.find('.').map_or(exact.len(), |at| at + 1);
    let tail = &exact[(dot + digits).min(exact.len())..];
    let is_tie = tail.starts_with('5') && tail[1..].bytes().all(|b| b == b'0');
    let rounded = if is_tie {
        magnitude.next_up()
    } else {
        magnitude
    };
    format!("{sign}{rounded:.digits$}")
}

/// JS `String(number)` for labels: the shortest round-trip decimal, which for
/// integral doubles is the plain integer form ("52", not "52.0").
///
/// Known port limit: Rust never switches to the JS exponential form
/// (>= 1e21 or < 1e-7 print as `1e21`/`0.0000001` here, `1e+21`/`1e-7` in JS)
/// and prints `-0` as `-0` where JS prints `0`. Only extreme values reach it;
/// prices, percentages and counts do not.
pub fn js_number_string(value: f64) -> String {
    format!("{value}")
}
