//! Context helpers from the `LolData` global (`ui/shared.js`).

/// ui/shared.js:19 — lowercase the input, then strip apostrophes, whitespace,
/// hyphens and periods. Item names and champion names share this normalized
/// key space (search, cache keys, provider matching).
///
/// The JS regex class `['’\s\-.]` strips the ECMAScript `\s` set, which is
/// NOT `char::is_whitespace()`: JS includes U+FEFF but not U+0085. The set is
/// therefore spelled out to keep golden parity instead of reusing the Rust
/// predicate.
pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| !is_js_whitespace(*c) && !matches!(*c, '\'' | '’' | '-' | '.'))
        .collect()
}

/// The ECMAScript `\s` character class (WhiteSpace plus U+FEFF, per spec).
fn is_js_whitespace(c: char) -> bool {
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
