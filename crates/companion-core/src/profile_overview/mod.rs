//! The profile overview: the pure parts of the identity header, the rank
//! cards, the LP sparkline, the season stripe, the sidebar cards, the recap and
//! the account bookkeeping of the profile tab (`ui/profile-view.js`,
//! `ui/main.js` `profileRecap`/`renderProfile`).
//!
//! Everything here is data in, data out: the clock arrives as an argument and
//! the storage behind the account helpers is the [`StringStore`] seam, so the
//! Dioxus tab and the golden tests (`tools/oracle/cases/profile_overview.mjs`)
//! drive the very same functions. Text that the UI translates is composed
//! through a caller-supplied translator, never through a global.

pub mod accounts;
pub mod clock;
pub mod lenient;
pub mod lp_chart;
pub mod ranks;
pub mod sidebar;

use serde_json::Value;

/// The identity fields the account helpers read from a profile or a
/// `summoner` event. Both payloads carry the same five fields; absent ones
/// stay `None` and are never written (JS `undefined` drops out of
/// `JSON.stringify`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountIdentity {
    pub puuid: Option<String>,
    pub game_name: Option<String>,
    pub tag_line: Option<String>,
    pub profile_icon_id: Option<i64>,
    pub level: Option<i64>,
}

impl AccountIdentity {
    /// The identity fields of a profile or `summoner` JSON object.
    pub fn from_value(value: &Value) -> Self {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let number = |key: &str| value.get(key).and_then(Value::as_i64);
        Self {
            puuid: text("puuid"),
            game_name: text("gameName"),
            tag_line: text("tagLine"),
            profile_icon_id: number("profileIconId"),
            level: number("level"),
        }
    }
}

/// The ECMAScript whitespace set (`String.prototype.trim`), which is not
/// `char::is_whitespace` (U+FEFF in, U+0085 out).
fn is_js_space(c: char) -> bool {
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

/// JS `String.prototype.trim`.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_space)
}

/// `validPuuid` (ui/profile-view.js:148): the trimmed id when it is 1 to 128
/// UTF-16 units long, else unknown. The id is the stable key of every stored
/// account, so nothing else may stand in for it.
pub fn valid_puuid(value: &str) -> Option<String> {
    let puuid = js_trim(value);
    let units = puuid.encode_utf16().count();
    (units > 0 && units <= 128).then(|| puuid.to_owned())
}

/// `validPuuid` for a JSON value: JS `String(value || "")`, so `null`, `false`,
/// `0` and `""` read as empty and numbers stringify.
pub fn valid_puuid_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => valid_puuid(text),
        Value::Number(number) if number.as_f64().is_some_and(|n| n != 0.0) => {
            valid_puuid(&crate::format::js_number_string(number.as_f64()?))
        }
        Value::Bool(true) => valid_puuid("true"),
        _ => None,
    }
}

/// `profileDisplayName` (ui/profile-view.js:137): "Name #TAG", the name alone
/// without a tag, `–` without a name.
pub fn profile_display_name(game_name: Option<&str>, tag_line: Option<&str>) -> String {
    let game_name = js_trim(game_name.unwrap_or_default());
    let tag_line = js_trim(tag_line.unwrap_or_default());
    let tag_line = tag_line.strip_prefix('#').unwrap_or(tag_line);
    if game_name.is_empty() {
        return "–".to_owned();
    }
    if tag_line.is_empty() {
        game_name.to_owned()
    } else {
        format!("{game_name} #{tag_line}")
    }
}

/// `replaceTokens` (ui/profile-view.js:330): every `{key}` of the template is
/// replaced, in the order of `values`.
pub fn replace_tokens(template: &str, values: &[(&str, String)]) -> String {
    let borrowed: Vec<(&str, &str)> = values
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    crate::champs_model::replace_tokens(template, &borrowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_trim_uses_the_ecmascript_whitespace_set() {
        assert_eq!(
            js_trim("\u{FEFF} a \u{3000}"),
            "a",
            "BOM and ideographic space trim"
        );
        assert_eq!(js_trim("\u{85}a"), "\u{85}a", "NEL is not JS whitespace");
    }

    #[test]
    fn replace_tokens_replaces_every_occurrence_in_order() {
        let out = replace_tokens(
            "{n}/{total} {n}",
            &[("n", "3".into()), ("total", "9".into())],
        );
        assert_eq!(out, "3/9 3");
    }
}
