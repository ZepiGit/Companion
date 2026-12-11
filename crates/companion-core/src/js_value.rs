//! The JavaScript value semantics the view-models rely on, in one place:
//! truthiness of a JSON value, `Number(value)`, `String(value)` and the
//! ECMAScript whitespace set behind `String.prototype.trim`.
//!
//! These helpers were ported from the old `ui/*.js` models and copied into
//! many modules. The copies agree on every input a `serde_json::Value` can
//! carry, except where a module noted its own reading (the Rust-parse number
//! coercion below, and the copies that stayed in their modules). Keeping the
//! merged readings here means a fix lands once; the golden tests pin the
//! recorded JS results either way.

use serde_json::Value;

use crate::format::js_number_string;

/// The ECMAScript `\s` character class (WhiteSpace plus U+FEFF, per spec):
/// U+FEFF is in, U+0085 (NEL) is out, unlike `char::is_whitespace`.
pub(crate) fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// JS `String.prototype.trim`: strip the ECMAScript whitespace set, which is
/// not exactly the Unicode `White_Space` Rust trims.
pub(crate) fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_whitespace)
}

/// JS truthiness of a JSON value. A `serde_json::Number` can never be NaN
/// (JSON has no NaN), so the `is_nan` guard changes nothing for a parsed
/// value; it keeps the JS reading (`NaN` is falsy) explicit, as the copies
/// that spelled it out did.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number
            .as_f64()
            .is_some_and(|number| number != 0.0 && !number.is_nan()),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JS truthiness of an optional member: a missing member is `undefined`,
/// which is falsy.
pub(crate) fn truthy_opt(value: Option<&Value>) -> bool {
    value.is_some_and(truthy)
}

/// JS `Number(string)` (StringToNumber): empty is 0, `0x`/`0o`/`0b` literals,
/// `Infinity`, decimal literals, everything else NaN. Rust's own parser also
/// accepts `inf` and `nan`, which JS rejects, so the character set is checked
/// first.
fn string_to_number(text: &str) -> f64 {
    let t = text.trim_matches(is_js_whitespace);
    if t.is_empty() {
        return 0.0;
    }
    for (prefixes, radix) in [(["0x", "0X"], 16u32), (["0o", "0O"], 8), (["0b", "0B"], 2)] {
        for prefix in prefixes {
            if let Some(digits) = t.strip_prefix(prefix) {
                if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                    return f64::NAN;
                }
                return digits.chars().fold(0.0, |acc, c| {
                    acc * f64::from(radix) + f64::from(c.to_digit(radix).unwrap_or(0))
                });
            }
        }
    }
    if t.strip_prefix(['+', '-']).unwrap_or(t) == "Infinity" {
        return if t.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
    {
        return f64::NAN;
    }
    t.parse().unwrap_or(f64::NAN)
}

/// JS `Number(value)` for a JSON value.
pub(crate) fn number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(flag) => f64::from(u8::from(*flag)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => string_to_number(s),
        // ToPrimitive on an array is its join, so [] is 0 and [5] is 5.
        Value::Array(_) => string_to_number(&js_string(value)),
        Value::Object(_) => f64::NAN,
    }
}

/// The simple `Number(value)` reading of the mayhem, matchup and trends
/// models: a missing member is NaN, `null` and booleans coerce, a string is
/// trimmed (Rust whitespace) and parsed by Rust, and arrays and objects are
/// NaN. Unlike [`number`] this is not the JS `Number()`: `"0x10"` is NaN,
/// `"inf"`/`"Infinity"` parse to infinity (Rust accepts both spellings), a
/// leading U+FEFF is not trimmed while U+0085 is, and `[]`/`[5]` are NaN
/// instead of 0/5. The copies that shared this reading merged here; the
/// ones that read a string, boolean or array differently stayed in their
/// modules.
pub(crate) fn number_simple_opt(value: Option<&Value>) -> f64 {
    match value {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(flag)) => f64::from(u8::from(*flag)),
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() {
                0.0
            } else {
                text.parse().unwrap_or(f64::NAN)
            }
        }
        Some(_) => f64::NAN,
    }
}

/// JS `String(value)` for a JSON value.
pub(crate) fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => js_number_string(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// JS `String(value)` of an optional member: a missing member is `undefined`,
/// spelled out as in a template literal.
pub(crate) fn js_string_opt(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_owned(),
        Some(value) => js_string(value),
    }
}

/// JS `String.length`: the number of UTF-16 code units.
pub(crate) fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A finite JSON number, or `None` for every other value.
pub fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

/// A finite `f64` as a JSON number; non-finite becomes `null`, as in JS.
pub(crate) fn json_num(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

/// An object value from ordered key/value pairs.
pub(crate) fn json_map(entries: &[(&str, Value)]) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in entries {
        map.insert((*key).to_owned(), value.clone());
    }
    Value::Object(map)
}

/// A JS number as JSON: integral values below 2^53 serialize as integers,
/// everything else as `f64` (non-finite becomes `null` under serde_json).
pub(crate) struct JsNumber(pub(crate) f64);

impl serde::Serialize for JsNumber {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.fract() == 0.0 && self.0.abs() < 9_007_199_254_740_992.0 {
            serializer.serialize_i64(self.0 as i64)
        } else {
            serializer.serialize_f64(self.0)
        }
    }
}

/// JS `Math.round`: halves go toward +∞ (`-2.5` reads `-2`), and NaN and the
/// infinities pass through. A result of zero is always `+0`: JS keeps the
/// sign (`Math.round(-0.4)` is `-0`) but prints it as `0`, and every caller
/// here formats or casts the result, where Rust would print `-0`.
/// `(x + 0.5).floor()` is not this function: the
/// addition itself rounds, so the largest double below a half
/// (`0.49999999999999994`) would read `1`. Comparing against the floor keeps
/// the tie rule on the exact value; the subtraction is exact because a value
/// of at least 2^52 is already an integer and below that its fractional part
/// fits in a double.
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let floor = x.floor();
    let rounded = if x - floor >= 0.5 { floor + 1.0 } else { floor };
    // `-0.0 + 0.0` is `+0.0`; every other value is unchanged.
    rounded + 0.0
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    // The expected results are derived from the function bodies above. Where
    // a body deliberately deviates from JS (the Rust-parse reading of
    // `number_simple_opt`, the `-0` of `js_number_string`), the body wins
    // and the comment says so. NaN cannot occur in a `serde_json::Value`, so
    // no truthiness row can carry it; where a result is NaN it is asserted
    // with `is_nan`.
    #[test]
    fn truthy_table() {
        for (value, expected) in [
            (Value::Null, false),
            (json!(true), true),
            (json!(false), false),
            (json!(0), false),
            (json!(-0.0), false),
            (json!(1), true),
            (json!(9007199254740993_i64), true),
            (json!(""), false),
            (json!(" "), true),
            (json!("0"), true),
            (json!("abc"), true),
            (json!([]), true),
            (json!([1]), true),
            (json!({}), true),
            (json!({"a": 1}), true),
        ] {
            assert_eq!(truthy(&value), expected, "{value}");
        }
    }

    #[test]
    fn truthy_opt_table() {
        for (value, expected) in [
            (None, false),
            (Some(Value::Null), false),
            (Some(json!(true)), true),
            (Some(json!(false)), false),
            (Some(json!(0)), false),
            (Some(json!(-0.0)), false),
            (Some(json!("")), false),
            (Some(json!("0")), true),
            (Some(json!([])), true),
            (Some(json!({})), true),
        ] {
            assert_eq!(truthy_opt(value.as_ref()), expected, "{value:?}");
        }
    }

    #[test]
    fn is_js_whitespace_uses_the_ecmascript_set() {
        for c in [
            '\t', '\n', '\u{0B}', '\u{0C}', '\r', ' ', '\u{A0}', '\u{1680}', '\u{2000}',
            '\u{2007}', '\u{200A}', '\u{2028}', '\u{2029}', '\u{202F}', '\u{205F}', '\u{3000}',
            '\u{FEFF}',
        ] {
            assert!(is_js_whitespace(c), "U+{:04X} is JS whitespace", c as u32);
        }
        for c in ['a', '0', '\0', '\u{85}', '\u{200B}'] {
            assert!(
                !is_js_whitespace(c),
                "U+{:04X} is not JS whitespace",
                c as u32
            );
        }
    }

    #[test]
    fn js_trim_table() {
        for (text, expected) in [
            ("", ""),
            (" 12 ", "12"),
            ("\u{FEFF} a \u{3000}", "a"),
            ("\u{A0}x\u{2028}", "x"),
            ("\u{85}a\u{85}", "\u{85}a\u{85}"),
            (" a b ", "a b"),
            ("abc", "abc"),
        ] {
            assert_eq!(js_trim(text), expected, "{text:?}");
        }
    }

    #[test]
    fn number_table() {
        for (value, expected) in [
            (Value::Null, 0.0),
            (json!(true), 1.0),
            (json!(false), 0.0),
            (json!(0), 0.0),
            (json!(-0.0), -0.0),
            (json!(9007199254740993_i64), 9007199254740992.0),
            (json!(""), 0.0),
            (json!(" "), 0.0),
            (json!("0"), 0.0),
            (json!("abc"), f64::NAN),
            (json!(" 12 "), 12.0),
            (json!("0x10"), 16.0),
            (json!("1e3"), 1000.0),
            (json!("Infinity"), f64::INFINITY),
            (json!("-Infinity"), f64::NEG_INFINITY),
            (json!("inf"), f64::NAN),
            (json!([]), 0.0),
            (json!([1]), 1.0),
            (json!([1, 2]), f64::NAN),
            (json!({}), f64::NAN),
            // The JS trim strips U+FEFF and keeps U+0085.
            (json!("\u{feff}12\u{feff}"), 12.0),
            (json!("\u{85}12\u{85}"), f64::NAN),
        ] {
            let result = number(&value);
            if expected.is_nan() {
                assert!(result.is_nan(), "{value} -> {result}");
            } else {
                assert_eq!(result, expected, "{value}");
            }
        }
        assert!(number(&json!(-0.0)).is_sign_negative());
    }

    #[test]
    fn number_simple_opt_table() {
        // Expectations follow the Rust-parse body, not JS: "0x10" is NaN,
        // "inf" and "Infinity" are infinite, and arrays are NaN.
        for (value, expected) in [
            (None, f64::NAN),
            (Some(Value::Null), 0.0),
            (Some(json!(true)), 1.0),
            (Some(json!(false)), 0.0),
            (Some(json!(0)), 0.0),
            (Some(json!(9007199254740993_i64)), 9007199254740992.0),
            (Some(json!("")), 0.0),
            (Some(json!(" ")), 0.0),
            (Some(json!("0")), 0.0),
            (Some(json!("abc")), f64::NAN),
            (Some(json!(" 12 ")), 12.0),
            (Some(json!("0x10")), f64::NAN),
            (Some(json!("1e3")), 1000.0),
            (Some(json!("Infinity")), f64::INFINITY),
            (Some(json!("inf")), f64::INFINITY),
            (Some(json!([])), f64::NAN),
            (Some(json!([1])), f64::NAN),
            (Some(json!({})), f64::NAN),
            // The Rust trim keeps U+FEFF and strips U+0085: the opposite of
            // `number`, which is why the two readings stay separate.
            (Some(json!("\u{feff}12\u{feff}")), f64::NAN),
            (Some(json!("\u{85}12\u{85}")), 12.0),
        ] {
            let result = number_simple_opt(value.as_ref());
            if expected.is_nan() {
                assert!(result.is_nan(), "{value:?} -> {result}");
            } else {
                assert_eq!(result, expected, "{value:?}");
            }
        }
        assert!(number_simple_opt(Some(&json!(-0.0))).is_sign_negative());
    }

    #[test]
    fn js_string_table() {
        // `-0` follows the body (`js_number_string` prints Rust's `-0`), where
        // JS String(-0) is "0"; the port limit is recorded in `format`.
        for (value, expected) in [
            (Value::Null, "null"),
            (json!(true), "true"),
            (json!(false), "false"),
            (json!(0), "0"),
            (json!(-0.0), "-0"),
            (json!(9007199254740993_i64), "9007199254740992"),
            (json!(1.5), "1.5"),
            (json!(-2.25), "-2.25"),
            (json!(""), ""),
            (json!(" "), " "),
            (json!("abc"), "abc"),
            (json!([]), ""),
            (json!([1]), "1"),
            (json!([1, Value::Null, "x"]), "1,,x"),
            (json!([[1, 2], 3]), "1,2,3"),
            (json!({}), "[object Object]"),
            (json!({"a": 1}), "[object Object]"),
        ] {
            assert_eq!(js_string(&value), expected, "{value}");
        }
    }

    #[test]
    fn js_string_opt_table() {
        for (value, expected) in [
            (None, "undefined"),
            (Some(Value::Null), "null"),
            (Some(json!(true)), "true"),
            (Some(json!("x")), "x"),
            (Some(json!([1])), "1"),
            (Some(json!({})), "[object Object]"),
        ] {
            assert_eq!(js_string_opt(value.as_ref()), expected, "{value:?}");
        }
    }

    #[test]
    fn js_round_table() {
        // JS `Math.round`: halves toward +∞; a zero result is `+0` (see the
        // function); the value just below a half stays below it, which
        // `(x + 0.5).floor()` misses.
        for (value, expected) in [
            (2.5, 3.0),
            (-2.5, -2.0),
            (0.5, 1.0),
            (-0.5, 0.0),
            (-0.4, 0.0),
            (0.4, 0.0),
            (0.49999999999999994, 0.0),
            (-1.5, -1.0),
            (1e20, 1e20),
            (-0.0, 0.0),
            (f64::INFINITY, f64::INFINITY),
            (f64::NEG_INFINITY, f64::NEG_INFINITY),
        ] {
            let rounded = js_round(value);
            assert_eq!(rounded, expected, "Math.round({value})");
            assert_eq!(
                rounded.is_sign_negative(),
                expected.is_sign_negative(),
                "Math.round({value}) sign"
            );
        }
        assert!(js_round(f64::NAN).is_nan());
    }
}
