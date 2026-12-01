//! The JS value semantics the detail page relies on: truthiness, `String()`,
//! finite numbers and `Number#toLocaleString`.

use serde_json::Value;

use crate::builds_model::grouped_number;
use crate::format::js_number_string;
use crate::i18n::{t, Lang};

/// JS truthiness of a JSON value.
pub(crate) fn truthy(value: &Value) -> bool {
    crate::builds_model::truthy(value)
}

/// `typeof x === "number" && isFinite(x)`.
pub fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

/// `String(value)` of a JSON value the old UI joins into a text.
pub(crate) fn js_text(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number
            .as_f64()
            .map_or_else(|| number.to_string(), js_number_string),
        Value::String(text) => text.clone(),
        // Arrays and objects never reach the joined texts of the page.
        other => other.to_string(),
    }
}

/// `replaceTokens(template, { [key]: value })` of ui/profile-view.js.
pub(crate) fn replace_token(template: &str, key: &str, value: &str) -> String {
    crate::champs_model::replace_tokens(template, &[(key, value)])
}

/// The value of `a || b`: the first truthy one, else the last.
pub(crate) fn or_else<'a>(first: &'a Value, second: &'a Value) -> &'a Value {
    if truthy(first) {
        first
    } else {
        second
    }
}

/// `Number#toLocaleString(lang)` for the counts of the page. Integers group
/// like the builds manager's totals; a fraction keeps at most three digits,
/// with the decimal sign of the language.
pub fn locale_number(value: f64, lang: Lang) -> String {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        return grouped_number(value as i64, lang);
    }
    let rounded = (value * 1000.0).round() / 1000.0;
    let whole = rounded.trunc();
    let fraction = format!("{:.3}", (rounded - whole).abs());
    let digits = fraction
        .trim_start_matches('0')
        .trim_start_matches('.')
        .trim_end_matches('0');
    let integer = grouped_number(whole as i64, lang);
    if digits.is_empty() {
        return integer;
    }
    let point = match lang {
        Lang::En | Lang::Ko => '.',
        Lang::De | Lang::Es | Lang::Fr => ',',
    };
    let sign = if value < 0.0 && whole == 0.0 { "-" } else { "" };
    format!("{sign}{integer}{point}{digits}")
}

/// `${n.toLocaleString(lang)} ${I18N.t("stat.games")}` for a truthy count.
pub(crate) fn games_text(games: &Value, lang: Lang) -> Option<String> {
    let count = games
        .as_f64()
        .filter(|count| *count != 0.0 && !count.is_nan())?;
    Some(format!(
        "{} {}",
        locale_number(count, lang),
        t("stat.games", lang)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_format_like_to_locale_string() {
        assert_eq!(locale_number(8200.0, Lang::En), "8,200");
        assert_eq!(locale_number(8200.0, Lang::Es), "8200");
        assert_eq!(locale_number(12500.0, Lang::Es), "12.500");
        assert_eq!(locale_number(1.5, Lang::De), "1,5");
        assert_eq!(locale_number(1234.125, Lang::En), "1,234.125");
    }

    #[test]
    fn strings_of_values_follow_js() {
        assert_eq!(js_text(&json!(16.0)), "16");
        assert_eq!(js_text(&json!(16.18)), "16.18");
        assert_eq!(js_text(&json!("KR")), "KR");
        assert!(games_text(&json!(0), Lang::En).is_none());
        assert!(games_text(&Value::Null, Lang::En).is_none());
    }
}
