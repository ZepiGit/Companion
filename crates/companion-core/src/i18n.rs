//! Translation lookup, ported from the `I18N` global of `ui/i18n.js`.
//!
//! The dictionary of 1.020 keys (en/de/es/ko) is embedded at compile time via
//! `include_str!` and parsed once on first use — no I/O, no clock, no network.
//! The Rust lookup takes the language explicitly: the JS side reads it from
//! `AppStorage("uiLang_v1")` (with English as default), which is the storage
//! layer's job and lives in `crate::prefs` / the frontend instead.
//!
//! Fallback rule (byte-for-byte `I18N.t`): a missing key yields the key
//! itself, French baguettifies the English base, every other language falls
//! back lang -> en -> key. The lookup lives on `Dictionary` so tests can
//! extend the embedded catalog with the oracle's synthetic entries; `t` is
//! the lookup against the embedded one.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde_json::Value;

const I18N_JSON: &str = include_str!("../assets/i18n.json");

/// The languages of `I18N.LANGS`, in selector order (English, German, the
/// French Easter Egg, Korean, Spanish).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    De,
    Fr,
    Ko,
    Es,
}

impl Lang {
    /// Maps a stored `uiLang_v1` code to its language. The JS side validates
    /// the same way (`LANGS.some`) and defaults to English outside; an
    /// unknown code is therefore not a `Lang` but a caller-side default.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "de" => Some(Self::De),
            "fr" => Some(Self::Fr),
            "ko" => Some(Self::Ko),
            "es" => Some(Self::Es),
            _ => None,
        }
    }

    /// The code `uiLang_v1` stores for this language.
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Ko => "ko",
            Self::Es => "es",
        }
    }
}

/// `I18N.getLang()` (ui/i18n.js:22): the stored `uiLang_v1` while it is
/// exactly one of the `LANGS` codes, English otherwise. A regional code such
/// as `de_DE` (the shape of the client `locale` event) is not a language
/// code, and the client locale is never a fallback.
pub fn ui_lang(prefs: &crate::prefs::PrefStore) -> Lang {
    prefs
        .get(crate::prefs::keys::UI_LANG_V1)
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En)
}

/// One dictionary entry: a translation per language, `None` where the source
/// has none. The export writes exactly the gaps the JS `e[lang] != null`
/// checks would see.
#[derive(Debug, Clone, Copy, Default)]
pub struct Entry {
    pub en: Option<&'static str>,
    pub de: Option<&'static str>,
    pub es: Option<&'static str>,
    pub ko: Option<&'static str>,
}

impl Entry {
    pub const fn new(
        en: Option<&'static str>,
        de: Option<&'static str>,
        es: Option<&'static str>,
        ko: Option<&'static str>,
    ) -> Self {
        Self { en, de, es, ko }
    }
}

/// A parsed translation dictionary in the export shape
/// `{ key: { en, de, es, ko } }`. Keys and translations are leaked once at
/// construction, so lookups stay allocation-free.
#[derive(Debug, Clone)]
pub struct Dictionary {
    entries: BTreeMap<&'static str, Entry>,
}

impl Dictionary {
    /// Parses the exported catalog shape. A non-string, non-null translation
    /// cannot happen: export-i18n.mjs rejects it, so the embedded file only
    /// holds strings or null.
    pub fn from_export(json: &str) -> Self {
        let value: Value = serde_json::from_str(json).expect("the i18n export parses");
        let entries = value
            .as_object()
            .expect("the i18n export holds an object of entries")
            .iter()
            .map(|(key, entry)| {
                let fields = entry.as_object().expect("i18n export entry is an object");
                let field = |name: &str| fields.get(name).and_then(Value::as_str).map(leak_str);
                (
                    leak_str(key),
                    Entry::new(field("en"), field("de"), field("es"), field("ko")),
                )
            })
            .collect();
        Self { entries }
    }

    /// Adds one entry (the oracle's synthetic fallback fixtures in tests).
    pub fn insert(&mut self, key: &'static str, entry: Entry) {
        self.entries.insert(key, entry);
    }

    /// Number of dictionary keys.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `I18N.t`: translation for one key. A missing key yields the key
    /// itself, French baguettifies the English base, everything else falls
    /// back lang -> en -> key.
    pub fn t<'a>(&self, key: &'a str, lang: Lang) -> Cow<'a, str> {
        let Some(entry) = self.entries.get(key) else {
            return Cow::Borrowed(key);
        };
        match lang {
            Lang::Fr => Cow::Owned(baguettify(entry.en.unwrap_or(key))),
            Lang::En => borrowed_or_key(entry.en, key),
            Lang::De => borrowed_or_key(entry.de.or(entry.en), key),
            Lang::Es => borrowed_or_key(entry.es.or(entry.en), key),
            Lang::Ko => borrowed_or_key(entry.ko.or(entry.en), key),
        }
    }
}

/// The embedded catalog, parsed once on first use.
fn catalog() -> &'static Dictionary {
    static CATALOG: OnceLock<Dictionary> = OnceLock::new();
    CATALOG.get_or_init(|| Dictionary::from_export(I18N_JSON))
}

/// `I18N.t` against the embedded dictionary (see [`Dictionary::t`]).
pub fn t(key: &str, lang: Lang) -> Cow<'_, str> {
    catalog().t(key, lang)
}

/// `I18N.DICT[key]`: whether the embedded dictionary has an entry.
pub fn has_key(key: &str) -> bool {
    catalog().entries.contains_key(key)
}

/// Number of dictionary keys, for the golden count test against the DICT.
pub fn key_count() -> usize {
    catalog().len()
}

fn borrowed_or_key<'a>(value: Option<&'static str>, key: &'a str) -> Cow<'a, str> {
    match value {
        Some(text) => Cow::Borrowed(text),
        None => Cow::Borrowed(key),
    }
}

/// `I18N.baguettify`: every maximal non-whitespace run becomes one
/// "Baguette", whitespace runs are kept exactly (`String(s).replace(/\S+/g,
/// "Baguette")`).
pub fn baguettify(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_word = false;
    for c in s.chars() {
        if is_js_whitespace(c) {
            in_word = false;
            out.push(c);
        } else if !in_word {
            in_word = true;
            out.push_str("Baguette");
        }
    }
    out
}

/// The ECMAScript `\s` character class (WhiteSpace plus U+FEFF, per spec).
/// Duplicated from context.rs on purpose: that helper is module-private and
/// this ticket may not touch existing modules, and the set is spelled out to
/// keep golden parity (`char::is_whitespace()` differs at U+FEFF/U+0085).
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

fn leak_str(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}
