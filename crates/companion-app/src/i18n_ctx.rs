//! Language seam (Ticket 46): the UI language lives in the `uiLang_v1` storage
//! key and the dictionary lookup is `companion_core::i18n` — the port of the
//! `I18N` global in ui/i18n.js. There is no separate provider component: the
//! language derives from the PrefStore signal, so a language switch re-renders
//! every reader.

use std::borrow::Cow;

use companion_core::i18n::{t, Lang};
use companion_core::prefs::keys as PrefKeys;
use companion_core::prefs::PrefStore;

/// The window's language: `uiLang_v1` when it holds a known code, English
/// otherwise (the selector rule of ui/i18n.js).
pub fn lang_of(prefs: &PrefStore) -> Lang {
    prefs
        .get(PrefKeys::UI_LANG_V1)
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En)
}

/// `I18N.t(key)`: a missing key renders the key itself; the lang → en → key
/// fallback chain lives in companion-core, as does the French Easter Egg.
pub fn tr(lang: Lang, key: &str) -> Cow<'_, str> {
    t(key, lang)
}
