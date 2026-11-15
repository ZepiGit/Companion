//! The application locale as Chromium resolves it
//! (`l10n_util::GetApplicationLocale`), against the expectations of
//! ui/base/l10n/l10n_util_unittest.cc. Those tests run on a fixed set of
//! locale files (`kDefaultLocalesOnDisk`); the same set is the matcher's
//! here. The production list, Chromium's Windows desktop locales, has its
//! own cases below.

use companion_core::overlay::app_locale::{application_locale, windows, Matcher, WINDOWS_LOCALES};

/// `kDefaultLocalesOnDisk` of l10n_util_unittest.cc.
const ON_DISK: [&str; 14] = [
    "am", "ca", "en-GB", "en-US", "es", "es-419", "fil", "fr", "he", "nb", "pt-BR", "pt-PT",
    "zh-CN", "zh-TW",
];

fn resolved(matcher: &Matcher, requested: &str) -> String {
    application_locale(matcher, Some(requested))
}

#[test]
fn the_platform_default_locale_cases_of_chromium() {
    // GetAppLocale_PlatformHasDefaultLocale and GetAppLocale_NoPlatformHasDefaultLocale.
    let matcher = Matcher::new(&ON_DISK);
    for (requested, expected) in [
        ("en-GB", "en-GB"),
        ("fr-CA", "fr"),
        ("es-MX", "es-419"),
        ("es-AR", "es-419"),
        ("es-ES", "es"),
        ("es", "es"),
        ("pt-PT", "pt-PT"),
        ("pt-BR", "pt-BR"),
        ("pt-AO", "pt-PT"),
        ("pt", "pt-BR"),
        ("zh-HK", "zh-TW"),
        ("zh-MO", "zh-TW"),
        ("zh-SG", "zh-CN"),
        ("zh", "zh-CN"),
        ("en-CA", "en-GB"),
        ("en-AU", "en-GB"),
        ("en-NZ", "en-GB"),
        ("en-ZA", "en-GB"),
        ("en-LR", "en-US"),
        ("en-PH", "en-US"),
        ("iw", "he"),
        ("tl", "fil"),
        ("en-US", "en-US"),
        ("xx", "en-US"),
    ] {
        assert_eq!(resolved(&matcher, requested), expected, "{requested}");
    }
}

#[test]
fn the_locale_preference_cases_of_chromium() {
    // GetAppLocale_SupportsLocalePreference, GetAppLocaleWin, the Nb test.
    let matcher = Matcher::new(&ON_DISK);
    for (requested, expected) in [
        ("fr", "fr"),
        ("fr-CA", "fr"),
        ("iw", "he"),
        ("no", "nb"),
        ("tl", "fil"),
        ("es-419", "es-419"),
        ("es-ES", "es"),
        ("es-AR", "es-419"),
        ("es", "es"),
        ("zh-CN", "zh-CN"),
        ("en", "en-US"),
        ("xx", "en-US"),
        ("en-US", "en-US"),
        ("am", "am"),
    ] {
        assert_eq!(resolved(&matcher, requested), expected, "{requested}");
    }
}

#[test]
fn the_environment_spellings_of_chromium() {
    // GetAppLocale_HasDefaultLocale_UseLocaleFromEnvironment: the entries
    // of LANGUAGE that resolve.
    let matcher = Matcher::new(&ON_DISK);
    for (requested, expected) in [
        ("fr_CA", "fr"),
        ("en_gb.utf-8@quot", "en-GB"),
        ("zh-hk", "zh-TW"),
        ("zh_CN", "zh-CN"),
        ("ca", "ca"),
        ("ca-ES", "ca"),
        ("ca_ES@valencia", "ca"),
        ("ca_ES.UTF8@valencia", "ca"),
        ("yy", "en-US"),
    ] {
        assert_eq!(resolved(&matcher, requested), expected, "{requested}");
    }
}

#[test]
fn nothing_requested_is_en_us() {
    assert_eq!(application_locale(windows(), None), "en-US");
    assert_eq!(application_locale(windows(), Some("")), "en-US");
    assert_eq!(application_locale(windows(), Some("1234")), "en-US");
}

#[test]
fn windows_user_interface_languages_on_the_desktop_locale_list() {
    assert_eq!(WINDOWS_LOCALES.len(), 55);
    for (requested, expected) in [
        ("de-DE", "de"),
        ("de-AT", "de"),
        ("de-CH", "de"),
        ("en-US", "en-US"),
        ("en-GB", "en-GB"),
        ("en-AU", "en-GB"),
        ("en-IN", "en-GB"),
        ("en-IE", "en-GB"),
        ("en-DE", "en-GB"),
        ("en-CA", "en-GB"),
        ("en-PH", "en-US"),
        ("en", "en-US"),
        ("fr-FR", "fr"),
        ("fr-CA", "fr"),
        ("es-ES", "es"),
        ("es-MX", "es-419"),
        ("es-US", "es-419"),
        ("ko-KR", "ko"),
        ("ja-JP", "ja"),
        ("pt-BR", "pt-BR"),
        ("pt-PT", "pt-PT"),
        ("pt-MZ", "pt-PT"),
        ("nb-NO", "nb"),
        ("nn-NO", "nb"),
        ("zh-CN", "zh-CN"),
        ("zh-TW", "zh-TW"),
        ("zh-HK", "zh-TW"),
        ("zh-Hans", "zh-CN"),
        ("zh-Hant", "zh-TW"),
        ("sr-Cyrl-RS", "sr"),
        ("sr-Latn-RS", "en-US"),
        ("es-ES_tradnl", "es"),
        ("ga-IE", "en-US"),
        ("is-IS", "en-US"),
    ] {
        assert_eq!(
            application_locale(windows(), Some(requested)),
            expected,
            "{requested}"
        );
    }
}
