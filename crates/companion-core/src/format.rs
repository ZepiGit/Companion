//! Number, time and percent formatters from `ui/dom.js`, shared by every
//! window (main, overlay, loadscreen).
//!
//! No I/O, no clock. `timeAgo` lives in [`crate::relative_time`], in every UI
//! language.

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
