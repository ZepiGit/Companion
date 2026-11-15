//! The application locale Chromium derives from the language it is given:
//! `l10n_util::GetApplicationLocale` (ui/base/l10n/l10n_util.cc), which
//! resolves a requested locale to one of the locales the browser ships
//! (`CheckAndResolveLocale`) through `ui_l10n::GetPlatformLanguageMatcher()`
//! (ui/base/l10n/chromium_language_matcher.cc), a
//! `base::i18n::LanguageTagMatcher` (base/i18n/language_tag_matcher.cc) over
//! the platform's locale list. The matcher is a graph: every shipped locale
//! hangs below its fallback chain (ICU4X `LocaleFallbacker`, language
//! priority), with a few weighted and extra edges; a requested locale goes to
//! the closest shipped locale below it, or below the first of its own
//! fallbacks that is in the graph. Nothing matches: `en-US`.
//!
//! The fallback chain is rebuilt here from the two CLDR tables ICU4X reads:
//! `parentLocales` (common/supplemental/supplementalData.xml) and the likely
//! scripts of `likelySubtags.xml`, restricted to the languages of the
//! shipped locales; a language outside them has no shipped locale to reach.
//! Pure: the caller hands in the requested name.

use std::collections::HashMap;

/// Chromium's last resort when nothing resolves
/// (`GetApplicationLocaleInternal`: `return "en-US"`).
pub const FALLBACK: &str = "en-US";

/// The locales Chromium ships on Windows desktop: `all_chrome_locales` minus
/// `extended_locales` and the pseudolocales of an official build
/// (build/config/locales.gni). The WebView2 runtime is Microsoft Edge, whose
/// own build list is not public; Microsoft documents Edge's display
/// languages separately.
pub const WINDOWS_LOCALES: [&str; 55] = [
    "af", "am", "ar", "bg", "bn", "ca", "cs", "da", "de", "el", "en-GB", "en-US", "es", "es-419",
    "et", "fa", "fi", "fil", "fr", "gu", "he", "hi", "hr", "hu", "id", "it", "ja", "kn", "ko",
    "lt", "lv", "ml", "mr", "ms", "nb", "nl", "pl", "pt-BR", "pt-PT", "ro", "ru", "sk", "sl", "sr",
    "sv", "sw", "ta", "te", "th", "tr", "uk", "ur", "vi", "zh-CN", "zh-TW",
];

/// Deprecated language codes the tag parser replaces (CLDR
/// supplementalMetadata.xml `languageAlias`; `iw` is parsed as `he`, `tl` as
/// `fil`, see ui/base/l10n/l10n_util_unittest.cc).
const LANGUAGE_ALIAS: [(&str, &str); 6] = [
    ("in", "id"),
    ("iw", "he"),
    ("ji", "yi"),
    ("jw", "jv"),
    ("mo", "ro"),
    ("tl", "fil"),
];

/// `parentLocales` of CLDR (supplementalData.xml): a locale whose parent is
/// not the locale without its last subtag.
const PARENT_LOCALES: [(&str, &[&str]); 7] = [
    (
        "en-001",
        &[
            "en-150", "en-AG", "en-AI", "en-AU", "en-BB", "en-BM", "en-BS", "en-BW", "en-BZ",
            "en-CC", "en-CK", "en-CM", "en-CX", "en-CY", "en-DG", "en-DM", "en-ER", "en-FJ",
            "en-FK", "en-FM", "en-GB", "en-GD", "en-GG", "en-GH", "en-GI", "en-GM", "en-GS",
            "en-GY", "en-HK", "en-ID", "en-IE", "en-IL", "en-IM", "en-IN", "en-IO", "en-JE",
            "en-JM", "en-KE", "en-KI", "en-KN", "en-KY", "en-LC", "en-LR", "en-LS", "en-MG",
            "en-MO", "en-MS", "en-MT", "en-MU", "en-MV", "en-MW", "en-MY", "en-NA", "en-NF",
            "en-NG", "en-NR", "en-NU", "en-NZ", "en-PG", "en-PK", "en-PN", "en-PW", "en-RW",
            "en-SB", "en-SC", "en-SD", "en-SG", "en-SH", "en-SL", "en-SS", "en-SX", "en-SZ",
            "en-TC", "en-TK", "en-TO", "en-TT", "en-TV", "en-TZ", "en-UG", "en-VC", "en-VG",
            "en-VU", "en-WS", "en-ZA", "en-ZM", "en-ZW",
        ],
    ),
    (
        "en-150",
        &[
            "en-AT", "en-BE", "en-CH", "en-CZ", "en-DE", "en-DK", "en-EE", "en-ES", "en-FI",
            "en-FR", "en-GE", "en-HU", "en-IT", "en-LT", "en-LV", "en-NL", "en-NO", "en-PL",
            "en-PT", "en-RO", "en-SE", "en-SI", "en-SK", "en-UA",
        ],
    ),
    ("en-IN", &["hi-Latn"]),
    (
        "es-419",
        &[
            "es-AR", "es-BO", "es-BR", "es-BZ", "es-CL", "es-CO", "es-CR", "es-CU", "es-DO",
            "es-EC", "es-GT", "es-HN", "es-JP", "es-MX", "es-NI", "es-PA", "es-PE", "es-PR",
            "es-PY", "es-SV", "es-US", "es-UY", "es-VE",
        ],
    ),
    ("no", &["nb", "nn", "no-NO"]),
    (
        "pt-PT",
        &[
            "pt-AO", "pt-CH", "pt-CV", "pt-FR", "pt-GQ", "pt-GW", "pt-LU", "pt-MO", "pt-MZ",
            "pt-ST", "pt-TL",
        ],
    ),
    ("zh-Hant-HK", &["zh-Hant-MO"]),
];

/// The likely script of every language of [`WINDOWS_LOCALES`] and `no`/`nn` (CLDR
/// likelySubtags.xml, `<likelySubtag from="xx" …>`).
const LIKELY_SCRIPT: [(&str, &str); 53] = [
    ("af", "Latn"),
    ("am", "Ethi"),
    ("ar", "Arab"),
    ("bg", "Cyrl"),
    ("bn", "Beng"),
    ("ca", "Latn"),
    ("cs", "Latn"),
    ("da", "Latn"),
    ("de", "Latn"),
    ("el", "Grek"),
    ("en", "Latn"),
    ("es", "Latn"),
    ("et", "Latn"),
    ("fa", "Arab"),
    ("fi", "Latn"),
    ("fil", "Latn"),
    ("fr", "Latn"),
    ("gu", "Gujr"),
    ("he", "Hebr"),
    ("hi", "Deva"),
    ("hr", "Latn"),
    ("hu", "Latn"),
    ("id", "Latn"),
    ("it", "Latn"),
    ("ja", "Jpan"),
    ("kn", "Knda"),
    ("ko", "Kore"),
    ("lt", "Latn"),
    ("lv", "Latn"),
    ("ml", "Mlym"),
    ("mr", "Deva"),
    ("ms", "Latn"),
    ("nb", "Latn"),
    ("nl", "Latn"),
    ("nn", "Latn"),
    ("no", "Latn"),
    ("pl", "Latn"),
    ("pt", "Latn"),
    ("ro", "Latn"),
    ("ru", "Cyrl"),
    ("sk", "Latn"),
    ("sl", "Latn"),
    ("sr", "Cyrl"),
    ("sv", "Latn"),
    ("sw", "Latn"),
    ("ta", "Taml"),
    ("te", "Telu"),
    ("th", "Thai"),
    ("tr", "Latn"),
    ("uk", "Cyrl"),
    ("ur", "Arab"),
    ("vi", "Latn"),
    ("zh", "Hans"),
];

/// Regions in which those languages are written in another script by
/// default (`<likelySubtag from="xx_RR" …>`).
const REGIONAL_SCRIPT: [(&str, &str, &str); 19] = [
    ("ms", "CC", "Arab"),
    ("sr", "ME", "Latn"),
    ("sr", "RO", "Latn"),
    ("sr", "TR", "Latn"),
    ("zh", "AU", "Hant"),
    ("zh", "BN", "Hant"),
    ("zh", "GB", "Hant"),
    ("zh", "GF", "Hant"),
    ("zh", "HK", "Hant"),
    ("zh", "ID", "Hant"),
    ("zh", "MO", "Hant"),
    ("zh", "PA", "Hant"),
    ("zh", "PF", "Hant"),
    ("zh", "PH", "Hant"),
    ("zh", "SR", "Hant"),
    ("zh", "TH", "Hant"),
    ("zh", "TW", "Hant"),
    ("zh", "US", "Hant"),
    ("zh", "VN", "Hant"),
];

/// A language tag as the matcher compares it: language, a script only where
/// it is not the likely one, region. Variants and extensions are dropped,
/// as the language-priority fallback drops them first.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Tag {
    language: String,
    script: Option<String>,
    region: Option<String>,
}

impl Tag {
    fn text(&self) -> String {
        let mut text = self.language.clone();
        for part in [&self.script, &self.region].into_iter().flatten() {
            text.push('-');
            text.push_str(part);
        }
        text
    }
}

/// The likely script of `language`, in `region` if given.
fn likely_script(language: &str, region: Option<&str>) -> Option<&'static str> {
    region
        .and_then(|region| {
            REGIONAL_SCRIPT
                .iter()
                .find(|(l, r, _)| *l == language && *r == region)
                .map(|(_, _, script)| *script)
        })
        .or_else(|| {
            LIKELY_SCRIPT
                .iter()
                .find(|(l, _)| *l == language)
                .map(|(_, script)| *script)
        })
}

/// Parses a BCP 47 tag (or a POSIX-ish one with `_`, `.` or `@` parts) into
/// the matcher's form; `None` for something that is no tag.
fn parse(text: &str) -> Option<Tag> {
    let text = text.trim();
    let text = text.split(['.', '@']).next().unwrap_or("");
    let mut parts = text.split(['-', '_']);
    let language = parts.next()?.to_ascii_lowercase();
    if !(2..=3).contains(&language.len()) || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let language = LANGUAGE_ALIAS
        .iter()
        .find(|(old, _)| *old == language)
        .map_or(language, |(_, new)| (*new).to_owned());
    let mut script = None;
    let mut region = None;
    for part in parts {
        let alpha = part.chars().all(|c| c.is_ascii_alphabetic());
        let digits = part.chars().all(|c| c.is_ascii_digit());
        if script.is_none() && region.is_none() && part.len() == 4 && alpha {
            let mut chars = part.chars();
            let first = chars.next()?.to_ascii_uppercase();
            script = Some(
                std::iter::once(first)
                    .chain(chars.map(|c| c.to_ascii_lowercase()))
                    .collect::<String>(),
            );
        } else if region.is_none() && ((part.len() == 2 && alpha) || (part.len() == 3 && digits)) {
            region = Some(part.to_ascii_uppercase());
        } else {
            // A variant, an extension or a sort order: the fallback drops it.
            break;
        }
    }
    // A script that is the likely one says nothing; the matcher's tags
    // leave it out.
    let likely = likely_script(&language, region.as_deref());
    let script = script.filter(|script| likely != Some(script.as_str()));
    Some(Tag {
        language,
        script,
        region,
    })
}

/// The CLDR parent of `tag`, if `parentLocales` names one.
fn explicit_parent(tag: &Tag) -> Option<Tag> {
    let text = tag.text();
    PARENT_LOCALES
        .iter()
        .find(|(_, children)| {
            children
                .iter()
                .any(|child| parse(child).is_some_and(|child| child.text() == text))
        })
        .and_then(|(parent, _)| parse(parent))
}

/// ICU4X `LocaleFallbacker` with language priority: the chain of `tag`'s
/// fallbacks, without `tag` itself and without the root. A region goes
/// first (to its CLDR parent where there is one), keeping a script that is
/// not the language's own; a script that is not the likely one falls to the
/// root (`localeRules="nonlikelyScript"`).
fn fallbacks(tag: &Tag) -> Vec<Tag> {
    let mut chain = Vec::new();
    let mut current = tag.clone();
    while let Some(next) = parent(&current) {
        chain.push(next.clone());
        current = next;
    }
    chain
}

fn parent(tag: &Tag) -> Option<Tag> {
    if let Some(parent) = explicit_parent(tag) {
        return Some(parent);
    }
    if let Some(region) = &tag.region {
        let effective = tag
            .script
            .clone()
            .or_else(|| likely_script(&tag.language, Some(region)).map(str::to_owned));
        let own = likely_script(&tag.language, None);
        let script = effective.filter(|script| own.is_some_and(|own| own != script));
        return Some(Tag {
            language: tag.language.clone(),
            script,
            region: None,
        });
    }
    None
}

/// `GetEdgeWeight`: the weighted edges of the graph; every other is 1.
fn edge_weight(source: &str, target: &str) -> f32 {
    match (source, target) {
        ("es-419", "es-MX") => 0.8,
        ("en-001", "en-GB") => 0.8,
        ("en-001", "en-US") => 0.9,
        ("en", "en-US") => 0.8,
        ("en", "en-GB") => 0.9,
        ("es", "es-419") => 0.8,
        ("pt", "pt-BR") => 0.8,
        ("zh", "zh-CN") => 0.8,
        ("zh-Hant", "zh-TW") => 0.8,
        _ => 1.0,
    }
}

/// `LanguageTagMatcher`: for every node of the graph its closest shipped
/// locale.
#[derive(Clone, Debug)]
pub struct Matcher {
    shipped: Vec<String>,
    closest: HashMap<String, String>,
}

impl Matcher {
    /// `LanguageTagMatcher::Create(supported)`.
    pub fn new(supported: &[&str]) -> Self {
        let mut edges: Vec<(String, Vec<String>)> = Vec::new();
        let mut nodes: Vec<String> = Vec::new();
        let mut distance: HashMap<String, f32> = HashMap::new();
        let mut closest: HashMap<String, String> = HashMap::new();
        fn add_edge(
            edges: &mut Vec<(String, Vec<String>)>,
            nodes: &mut Vec<String>,
            source: String,
            target: String,
        ) {
            match edges.iter_mut().find(|(node, _)| *node == source) {
                Some((_, targets)) => targets.push(target),
                None => edges.push((source.clone(), vec![target])),
            }
            if !nodes.contains(&source) {
                nodes.push(source);
            }
        }
        let mut shipped = Vec::new();
        for locale in supported {
            let Some(tag) = parse(locale) else { continue };
            let text = tag.text();
            let mut previous = text.clone();
            for fallback in fallbacks(&tag) {
                let fallback = fallback.text();
                add_edge(&mut edges, &mut nodes, fallback.clone(), previous);
                previous = fallback;
            }
            distance.insert(text.clone(), 0.0);
            closest.insert(text.clone(), text.clone());
            if !nodes.contains(&text) {
                nodes.push(text.clone());
            }
            shipped.push(text);
        }
        // Liberian and Philippine English favour en-US, Canadian English
        // en-GB, and `en` reaches en-GB without en-US.
        for (source, target) in [
            ("en-PH", "en-US"),
            ("en-LR", "en-US"),
            ("en-CA", "en-GB"),
            ("en", "en-GB"),
        ] {
            add_edge(&mut edges, &mut nodes, source.to_owned(), target.to_owned());
        }
        for node in nodes.clone() {
            dfs(&node, &edges, &mut distance, &mut closest);
        }
        Self { shipped, closest }
    }

    /// `LanguageTagMatcher::Match`: the node itself, else the first of its
    /// fallbacks in the graph.
    pub fn find(&self, requested: &str) -> Option<String> {
        let tag = parse(requested)?;
        std::iter::once(tag.clone())
            .chain(fallbacks(&tag))
            .find_map(|candidate| self.closest.get(&candidate.text()).cloned())
    }

    /// `CheckAndResolveLocale(…, kVerifyLocalizationDataExists)`: a shipped
    /// locale as it is, else its match.
    pub fn resolve(&self, requested: &str) -> Option<String> {
        let text = parse(requested)?.text();
        if self.shipped.contains(&text) {
            return Some(text);
        }
        self.find(requested)
    }
}

/// The memoized depth-first search of `ComputeClosestSupportedTag`: the
/// cheapest shipped locale below `node`; on equal cost the first child wins.
fn dfs(
    node: &str,
    edges: &[(String, Vec<String>)],
    distance: &mut HashMap<String, f32>,
    closest: &mut HashMap<String, String>,
) -> Option<(f32, String)> {
    if let (Some(cost), Some(best)) = (distance.get(node), closest.get(node)) {
        return Some((*cost, best.clone()));
    }
    let mut best: Option<(f32, String)> = None;
    let children = edges
        .iter()
        .find(|(source, _)| source == node)
        .map(|(_, targets)| targets.clone())
        .unwrap_or_default();
    for child in children {
        if let Some((cost, found)) = dfs(&child, edges, distance, closest) {
            let total = cost + edge_weight(node, &child);
            if best.as_ref().is_none_or(|(top, _)| total < *top) {
                best = Some((total, found));
            }
        }
    }
    if let Some((cost, found)) = &best {
        distance.insert(node.to_owned(), *cost);
        closest.insert(node.to_owned(), found.clone());
    }
    best
}

/// `GetApplicationLocale` for a requested locale on a runtime that ships
/// `matcher`'s locales: the resolved locale, else [`FALLBACK`].
pub fn application_locale(matcher: &Matcher, requested: Option<&str>) -> String {
    requested
        .and_then(|requested| matcher.resolve(requested))
        .unwrap_or_else(|| FALLBACK.to_owned())
}

/// The matcher over [`WINDOWS_LOCALES`].
pub fn windows() -> &'static Matcher {
    static MATCHER: std::sync::OnceLock<Matcher> = std::sync::OnceLock::new();
    MATCHER.get_or_init(|| Matcher::new(&WINDOWS_LOCALES))
}
