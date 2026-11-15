//! The application locale as Chromium resolves it
//! (`l10n_util::GetApplicationLocale`), against the expectations of
//! ui/base/l10n/l10n_util_unittest.cc. Those tests run on a fixed set of
//! locale files (`kDefaultLocalesOnDisk`); the same set is the matcher's
//! here. The production list, the display languages Microsoft documents for
//! Edge on Windows, has its own cases below, and so has the canonicalization
//! every tag passes first.

use companion_core::overlay::app_locale::{
    application_locale, windows, Matcher, CLDR_COMMIT, EDGE_LOCALES,
};

/// `kDefaultLocalesOnDisk` of l10n_util_unittest.cc.
const ON_DISK: [&str; 14] = [
    "am", "ca", "en-GB", "en-US", "es", "es-419", "fil", "fr", "he", "nb", "pt-BR", "pt-PT",
    "zh-CN", "zh-TW",
];

fn resolved(matcher: &Matcher, requested: &str) -> String {
    application_locale(matcher, Some(requested))
}

fn on_windows(requested: &str) -> String {
    application_locale(windows(), Some(requested))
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

// The inventory: Microsoft's list of Edge's display languages.

#[test]
fn the_inventory_is_the_documented_list_of_edge_display_languages() {
    // "Microsoft Edge supports 84 display languages on Windows."
    assert_eq!(EDGE_LOCALES.len(), 84);
    assert!(
        EDGE_LOCALES.windows(2).all(|pair| pair[0] < pair[1]),
        "sorted, without duplicates"
    );
    // The documented codes that are no plain BCP 47 spelling of their row.
    assert!(
        EDGE_LOCALES.contains(&"en-US"),
        "United States English, documented as en"
    );
    assert!(!EDGE_LOCALES.contains(&"en"));
    assert!(
        EDGE_LOCALES.contains(&"ca-ES-valencia"),
        "documented as ca-Es-VALENCIA"
    );
    for documented in [
        "fr-CA",
        "es-MX",
        "ga",
        "is",
        "sr-Latn-RS",
        "sr-Cyrl-RS",
        "sr-Cyrl-BA",
    ] {
        assert!(EDGE_LOCALES.contains(&documented), "{documented}");
    }
    // Chromium locales Edge does not list.
    for absent in ["es-419", "sw", "sr"] {
        assert!(!EDGE_LOCALES.contains(&absent), "{absent}");
    }
    assert_eq!(CLDR_COMMIT.len(), 40);
}

#[test]
fn every_shipped_locale_resolves_to_itself_under_its_own_name() {
    for locale in EDGE_LOCALES {
        assert_eq!(on_windows(locale), locale);
    }
    // Spelled otherwise, still the shipped name.
    assert_eq!(on_windows("sr_cyrl_rs"), "sr-Cyrl-RS");
    assert_eq!(on_windows("CA-es-VALENCIA"), "ca-ES-valencia");
}

#[test]
fn the_chromium_test_languages_are_edge_languages() {
    // The Chromium cases above run on languages the generated likely
    // subtags cover, because Edge ships them all.
    for locale in ON_DISK {
        let language = locale.split('-').next().unwrap();
        assert!(
            EDGE_LOCALES
                .iter()
                .any(|edge| edge.split('-').next() == Some(language)),
            "{locale}"
        );
    }
}

#[test]
fn windows_user_interface_languages_on_the_edge_list() {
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
        ("en-029", "en-US"),
        ("en", "en-US"),
        ("fr-FR", "fr"),
        ("fr-BE", "fr"),
        ("fr-CA", "fr-CA"),
        ("es-ES", "es"),
        ("es-MX", "es-MX"),
        ("es-AR", "es-MX"),
        ("es-US", "es-MX"),
        ("es-419", "es-MX"),
        ("ko-KR", "ko"),
        ("ja-JP", "ja"),
        ("pt-BR", "pt-BR"),
        ("pt-PT", "pt-PT"),
        ("pt-MZ", "pt-PT"),
        ("pt", "pt-BR"),
        ("nb-NO", "nb"),
        ("nn-NO", "nn"),
        ("no", "nb"),
        ("zh-CN", "zh-CN"),
        ("zh-TW", "zh-TW"),
        ("zh-HK", "zh-TW"),
        ("zh-SG", "zh-CN"),
        ("zh-Hans", "zh-CN"),
        ("zh-Hant", "zh-TW"),
        ("sr-Cyrl-RS", "sr-Cyrl-RS"),
        ("sr-Latn-RS", "sr-Latn-RS"),
        ("sr-Cyrl-BA", "sr-Cyrl-BA"),
        ("sr-Latn-BA", "sr-Latn-RS"),
        ("sr-Latn-ME", "sr-Latn-RS"),
        ("ga-IE", "ga"),
        ("is-IS", "is"),
        ("bn-IN", "bn-IN"),
        ("bn-BD", "bn-IN"),
        ("bs-Latn-BA", "bs"),
        ("bs-Cyrl-BA", "en-US"),
        ("az-Latn-AZ", "az"),
        ("az-Cyrl-AZ", "en-US"),
        ("pa-IN", "pa"),
        ("pa-Arab-PK", "en-US"),
        ("ca-ES-valencia", "ca-ES-valencia"),
        ("ca-AD", "ca"),
        ("es-ES_tradnl", "es"),
        ("sw-KE", "en-US"),
    ] {
        assert_eq!(on_windows(requested), expected, "{requested}");
    }
}

#[test]
fn catalan_of_spain_reaches_the_valencian_locale_files() {
    // ca-ES is the fallback of the shipped ca-ES-valencia, so the graph
    // holds it as a node, and a node answers before its fallback ca.
    assert_eq!(on_windows("ca-ES"), "ca-ES-valencia");
    assert_eq!(on_windows("ca"), "ca");
}

// The canonicalization: CLDR's alias rules as ICU4X applies them.

#[test]
fn windows_names_with_deprecated_language_codes_are_canonicalized() {
    for (requested, expected) in [
        // Dari: prs -> fa-AF, then the fallback fa.
        ("prs-AF", "fa"),
        ("prs", "fa"),
        // Quechua: quz -> qu, shipped as quz.
        ("quz-PE", "quz"),
        ("quz-BO", "quz"),
        ("quz", "quz"),
        // Montenegrin: cnr -> sr-ME, written in Latin there.
        ("cnr-ME", "sr-Latn-RS"),
        ("cnr", "sr-Latn-RS"),
        // Serbo-Croatian: sh -> sr-Latn.
        ("sh", "sr-Latn-RS"),
        ("iw-IL", "he"),
        ("in-ID", "id"),
        ("tl-PH", "fil"),
        ("mo", "ro"),
        ("no-bokmal", "nb"),
        ("no-nynorsk", "nn"),
        ("zh-guoyu", "zh-CN"),
        ("tw", "en-US"),
    ] {
        assert_eq!(on_windows(requested), expected, "{requested}");
    }
}

#[test]
fn windows_names_with_deprecated_regions_are_canonicalized() {
    // Serbia and Montenegro (CS) splits into RS and ME; the likely region of
    // Serbian decides.
    assert_eq!(on_windows("sr-Latn-CS"), "sr-Latn-RS");
    assert_eq!(on_windows("sr-Cyrl-CS"), "sr-Cyrl-RS");
    assert_eq!(on_windows("sr-YU"), "sr-Cyrl-RS");
    // A single replacement.
    let matcher = Matcher::new(&["de-DE", "ru-RU", "uk-RU", "uk-UA", "en-US"]);
    assert_eq!(resolved(&matcher, "de-DD"), "de-DE");
    // The Soviet Union: the likely region of the language if it is one of
    // the replacements, not the first of them (RU).
    assert_eq!(resolved(&matcher, "ru-SU"), "ru-RU");
    assert_eq!(resolved(&matcher, "uk-SU"), "uk-UA");
    assert_eq!(resolved(&matcher, "uk-810"), "uk-UA");
}

#[test]
fn a_replacement_only_fills_the_subtags_a_tag_lacks() {
    // prs -> fa-AF names a region, which an Iranian tag keeps.
    let persian = Matcher::new(&["fa-AF", "fa-IR"]);
    assert_eq!(resolved(&persian, "prs"), "fa-AF");
    assert_eq!(resolved(&persian, "prs-IR"), "fa-IR");
    // sh -> sr-Latn names a script, which a Cyrillic tag keeps.
    let serbian = Matcher::new(&["sr-Latn-RS", "sr-Cyrl-RS"]);
    assert_eq!(resolved(&serbian, "sh-RS"), "sr-Latn-RS");
    assert_eq!(resolved(&serbian, "sh-Cyrl-RS"), "sr-Cyrl-RS");
    // A sign language of a region replaces language and region.
    let sign = Matcher::new(&["gsg", "gsg-DE"]);
    assert_eq!(resolved(&sign, "sgn-DE"), "gsg");
}

#[test]
fn script_variant_and_variant_language_aliases_apply() {
    assert_eq!(resolved(&Matcher::new(&["sr-Zinh"]), "sr-Qaai"), "sr-Zinh");
    // With `el` shipped too, only the alias reaches the polytonic locale.
    assert_eq!(
        resolved(&Matcher::new(&["el", "el-polyton"]), "el-polytoni"),
        "el-polyton"
    );
    // A rule of two variants before the variant rule of one of them.
    let japanese = Matcher::new(&["ja-Latn-alalc97"]);
    assert_eq!(
        resolved(&japanese, "ja-Latn-hepburn-heploc"),
        "ja-Latn-alalc97"
    );
    // und rules keep the language and fill the region.
    let swedish = Matcher::new(&["sv-AX"]);
    assert_eq!(resolved(&swedish, "sv-aaland"), "sv-AX");
    assert_eq!(resolved(&Matcher::new(&["hyw"]), "hy-arevmda"), "hyw");
    assert_eq!(resolved(&Matcher::new(&["hak"]), "zh-hakka"), "hak");
}

#[test]
fn extensions_and_private_use_end_the_tag() {
    assert_eq!(on_windows("ja-JP-u-ca-japanese"), "ja");
    assert_eq!(on_windows("de-DE-x-phonebook"), "de");
    assert_eq!(on_windows("prs-AF-u-nu-arabext"), "fa");
}
