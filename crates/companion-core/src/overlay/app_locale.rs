//! The application locale Chromium derives from the language it is given:
//! `l10n_util::GetApplicationLocale` (ui/base/l10n/l10n_util.cc), which
//! resolves a requested locale to one of the locales the browser ships
//! (`CheckAndResolveLocale`) through `ui_l10n::GetPlatformLanguageMatcher()`
//! (ui/base/l10n/chromium_language_matcher.cc), a
//! `base::i18n::LanguageTagMatcher` (base/i18n/language_tag_matcher.cc) over
//! the platform's locale list. Every tag passes `LanguageTagConverter`
//! (base/i18n/tag_converters.cc) first, which canonicalizes it with ICU4X
//! `LocaleCanonicalizer::new_extended()`. The matcher is a graph: every
//! shipped locale hangs below its fallback chain (ICU4X `LocaleFallbacker`,
//! language priority), with a few weighted and extra edges; a requested
//! locale goes to the closest shipped locale below it, or below the first of
//! its own fallbacks that is in the graph. Nothing matches: `en-US`.
//!
//! The canonicalization and the fallback chain are rebuilt here from the
//! CLDR tables ICU4X reads, generated into [`data`] by
//! tools/locale/export-cldr-locale-data.mjs: the alias rules of
//! supplementalMetadata.xml, `parentLocales` of supplementalData.xml and
//! likelySubtags.xml (the likely subtags only for the languages of the
//! shipped locales; a language outside them has no shipped locale to reach).
//! Pure: the caller hands in the requested name.

use std::collections::HashMap;

mod data;

pub use data::EDGE_LOCALES;
use data::{
    COMPLEX_TERRITORY_ALIASES, LANGUAGE_ALIASES, LANGUAGE_VARIANT_ALIASES, LIKELY_SUBTAGS,
    PARENT_LOCALES, REGIONAL_SCRIPTS, SCRIPT_ALIASES, SCRIPT_REGIONS, SIGN_LANGUAGE_ALIASES,
    TERRITORY_ALIASES, VARIANT_ALIASES,
};

/// The CLDR commit the tables were generated from.
pub const CLDR_COMMIT: &str = data::CLDR_COMMIT;

/// Chromium's last resort when nothing resolves
/// (`GetApplicationLocaleInternal`: `return "en-US"`).
pub const FALLBACK: &str = "en-US";

/// A language tag: language, script, region and the sorted variants, each
/// subtag in its canonical case. Extensions are dropped; the fallback drops
/// them first.
#[derive(Clone)]
struct Tag {
    language: String,
    script: Option<String>,
    region: Option<String>,
    variants: Vec<String>,
}

impl Tag {
    fn text(&self) -> String {
        let mut text = self.language.clone();
        for part in [&self.script, &self.region]
            .into_iter()
            .flatten()
            .chain(&self.variants)
        {
            text.push('-');
            text.push_str(part);
        }
        text
    }
}

fn is_alpha(part: &str) -> bool {
    part.chars().all(|c| c.is_ascii_alphabetic())
}

fn is_script(part: &str) -> bool {
    part.len() == 4 && is_alpha(part)
}

fn is_region(part: &str) -> bool {
    (part.len() == 2 && is_alpha(part))
        || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
}

fn is_variant(part: &str) -> bool {
    let alphanumeric = part.chars().all(|c| c.is_ascii_alphanumeric());
    alphanumeric
        && ((5..=8).contains(&part.len())
            || (part.len() == 4 && part.starts_with(|c: char| c.is_ascii_digit())))
}

fn title_case(part: &str) -> String {
    let mut chars = part.chars();
    chars
        .next()
        .map(|first| first.to_ascii_uppercase())
        .into_iter()
        .chain(chars.map(|c| c.to_ascii_lowercase()))
        .collect()
}

/// The subtags of a BCP 47 tag (or of a POSIX-ish one with `_`, `.` or `@`
/// parts) as they are written; `None` for something that is no tag. The
/// tag ends at the first subtag that does not fit its place (an extension
/// singleton, private use).
fn subtags(text: &str) -> Option<Tag> {
    let text = text.trim();
    let text = text.split(['.', '@']).next().unwrap_or("");
    let mut parts = text.split(['-', '_']).peekable();
    let language = parts.next()?.to_ascii_lowercase();
    if !(2..=3).contains(&language.len()) || !is_alpha(&language) {
        return None;
    }
    let script = parts.next_if(|part| is_script(part)).map(title_case);
    let region = parts
        .next_if(|part| is_region(part))
        .map(str::to_ascii_uppercase);
    let mut variants: Vec<String> = parts
        .map_while(|part| is_variant(part).then(|| part.to_ascii_lowercase()))
        .collect();
    sort_variants(&mut variants);
    Some(Tag {
        language,
        script,
        region,
        variants,
    })
}

/// The likely script and region of `language`.
fn likely(language: &str) -> Option<(&'static str, &'static str)> {
    LIKELY_SUBTAGS
        .binary_search_by(|(l, _, _)| (*l).cmp(language))
        .ok()
        .map(|index| (LIKELY_SUBTAGS[index].1, LIKELY_SUBTAGS[index].2))
}

/// The likely script of `language`, in `region` if given.
fn likely_script(language: &str, region: Option<&str>) -> Option<&'static str> {
    region
        .and_then(|region| {
            REGIONAL_SCRIPTS
                .binary_search_by(|(l, r, _)| (*l, *r).cmp(&(language, region)))
                .ok()
                .map(|index| REGIONAL_SCRIPTS[index].2)
        })
        .or_else(|| likely(language).map(|(script, _)| script))
}

/// The region ICU4X `LocaleExpander::maximize` adds to `language` written in
/// `script`.
fn likely_region(language: &str, script: Option<&str>) -> Option<&'static str> {
    script
        .and_then(|script| {
            SCRIPT_REGIONS
                .binary_search_by(|(l, s, _)| (*l, *s).cmp(&(language, script)))
                .ok()
                .map(|index| SCRIPT_REGIONS[index].2)
        })
        .or_else(|| likely(language).map(|(_, region)| region))
}

fn lookup<'a, V>(table: &'a [(&str, V)], key: &str) -> Option<&'a V> {
    table
        .binary_search_by(|(k, _)| (*k).cmp(key))
        .ok()
        .map(|index| &table[index].1)
}

fn sort_variants(variants: &mut Vec<String>) {
    variants.sort();
    variants.dedup();
}

/// UTS #35 replacement (ICU4X `uts35_replacement`): a subtag the rule names
/// is replaced, one it does not name is only filled where `tag` lacks it;
/// the rule's variants make way for the replacement's.
fn replace(tag: &mut Tag, has_language: bool, variants: Option<&[&str]>, replacement: &Tag) {
    if has_language || (tag.language == "und" && replacement.language != "und") {
        tag.language.clone_from(&replacement.language);
    }
    if tag.script.is_none() && replacement.script.is_some() {
        tag.script.clone_from(&replacement.script);
    }
    if tag.region.is_none() && replacement.region.is_some() {
        tag.region.clone_from(&replacement.region);
    }
    if let Some(variants) = variants {
        tag.variants
            .retain(|variant| !variants.contains(&variant.as_str()));
        tag.variants.extend(replacement.variants.iter().cloned());
        sort_variants(&mut tag.variants);
    }
}

/// ICU4X `LocaleCanonicalizer::canonicalize` over CLDR's alias rules, until
/// none applies: language rules (with variants first, sign languages of a
/// region, then a bare language), script, territory (several replacements:
/// the likely region of the language if it is one of them, else the first)
/// and variant aliases.
fn canonicalize(tag: &mut Tag) {
    // CLDR's rules reach a fixed point in a few steps; the bound only stops
    // a cycle the data must not have.
    for _ in 0..32 {
        if !tag.variants.is_empty() {
            let rule = LANGUAGE_VARIANT_ALIASES
                .iter()
                .filter(|(language, variants, _)| {
                    (*language == "und" || *language == tag.language)
                        && variants
                            .iter()
                            .all(|variant| tag.variants.iter().any(|own| own == variant))
                })
                .find_map(|(language, variants, replacement)| {
                    subtags(replacement).map(|replacement| (*language, *variants, replacement))
                });
            if let Some((language, variants, replacement)) = rule {
                replace(tag, language != "und", Some(variants), &replacement);
                continue;
            }
        }
        if tag.language != "und" {
            if tag.language == "sgn" {
                let sign = tag
                    .region
                    .as_deref()
                    .and_then(|region| lookup(&SIGN_LANGUAGE_ALIASES, region));
                if let Some(sign) = sign {
                    tag.language = (*sign).to_owned();
                    tag.region = None;
                    continue;
                }
            }
            let replacement = lookup(&LANGUAGE_ALIASES, &tag.language).and_then(|r| subtags(r));
            if let Some(replacement) = replacement {
                replace(tag, true, None, &replacement);
                continue;
            }
        }
        if let Some(script) = tag
            .script
            .as_deref()
            .and_then(|script| lookup(&SCRIPT_ALIASES, script))
        {
            tag.script = Some((*script).to_owned());
            continue;
        }
        if let Some(region) = tag.region.clone() {
            if let Some(replacement) = lookup(&TERRITORY_ALIASES, &region) {
                tag.region = Some((*replacement).to_owned());
                continue;
            }
            if let Some(regions) = lookup(&COMPLEX_TERRITORY_ALIASES, &region) {
                let likely = (tag.language != "und")
                    .then(|| likely_region(&tag.language, tag.script.as_deref()))
                    .flatten()
                    .filter(|likely| regions.contains(likely));
                if let Some(chosen) = likely.or_else(|| regions.first().copied()) {
                    tag.region = Some(chosen.to_owned());
                    continue;
                }
            }
        }
        let mut variants = tag.variants.clone();
        for variant in &mut variants {
            if let Some(replacement) = lookup(&VARIANT_ALIASES, variant) {
                *variant = (*replacement).to_owned();
            }
        }
        if variants != tag.variants {
            sort_variants(&mut variants);
            tag.variants = variants;
            continue;
        }
        break;
    }
}

/// Parses a tag into the matcher's form: canonicalized, and without a
/// script that is the likely one, which says nothing.
fn parse(text: &str) -> Option<Tag> {
    let mut tag = subtags(text)?;
    canonicalize(&mut tag);
    let likely = likely_script(&tag.language, tag.region.as_deref());
    if tag
        .script
        .as_deref()
        .is_some_and(|script| likely == Some(script))
    {
        tag.script = None;
    }
    Some(tag)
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
/// fallbacks, without `tag` itself and without the root. Variants go first,
/// then a region (to its CLDR parent where there is one), keeping a script
/// that is not the language's own; a script that is not the likely one falls
/// to the root (`localeRules="nonlikelyScript"`).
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
    if !tag.variants.is_empty() {
        return Some(Tag {
            variants: Vec::new(),
            ..tag.clone()
        });
    }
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
            variants: Vec::new(),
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
pub struct Matcher {
    /// The shipped locales, canonical form to the name they were given as.
    shipped: HashMap<String, String>,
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
        let mut shipped = HashMap::new();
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
            shipped.entry(text).or_insert_with(|| (*locale).to_owned());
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

    /// `LanguageTagMatcher::Match` of an already parsed tag: the node
    /// itself, else the first of its fallbacks in the graph; the shipped
    /// locale under the name it was given as.
    fn find_tag(&self, tag: &Tag) -> Option<String> {
        let chain = fallbacks(tag);
        std::iter::once(tag)
            .chain(chain.iter())
            .find_map(|candidate| self.closest.get(&candidate.text()))
            .and_then(|found| self.shipped.get(found).cloned())
    }

    /// `LanguageTagMatcher::Match`: the node itself, else the first of its
    /// fallbacks in the graph; the shipped locale under the name it was
    /// given as.
    pub fn find(&self, requested: &str) -> Option<String> {
        self.find_tag(&parse(requested)?)
    }

    /// `CheckAndResolveLocale(…, kVerifyLocalizationDataExists)`: a shipped
    /// locale as it is, else its match.
    pub fn resolve(&self, requested: &str) -> Option<String> {
        let tag = parse(requested)?;
        if let Some(name) = self.shipped.get(&tag.text()) {
            return Some(name.clone());
        }
        self.find_tag(&tag)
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

/// The matcher of the WebView2 runtime on Windows, over [`EDGE_LOCALES`]:
/// WebView2 runs on the binaries of Microsoft Edge, whose exact list of
/// locale files is not public; Microsoft documents Edge's display languages.
pub fn windows() -> &'static Matcher {
    static MATCHER: std::sync::OnceLock<Matcher> = std::sync::OnceLock::new();
    MATCHER.get_or_init(|| Matcher::new(&EDGE_LOCALES))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_language_has_its_likely_subtags() {
        // The generated likely subtags cover the languages of the shipped
        // locales (and their parent `no`) and nothing else; a language
        // without them would lose its scripts in the fallback.
        for locale in EDGE_LOCALES.iter().chain(&["no"]) {
            let tag = parse(locale).expect(locale);
            assert!(likely(&tag.language).is_some(), "{locale}");
        }
    }

    #[test]
    fn the_tables_are_sorted_for_the_binary_search() {
        fn sorted<T: PartialOrd>(keys: impl Iterator<Item = T>) -> bool {
            let keys: Vec<T> = keys.collect();
            keys.windows(2).all(|pair| pair[0] < pair[1])
        }
        assert!(sorted(LIKELY_SUBTAGS.iter().map(|row| row.0)));
        assert!(sorted(REGIONAL_SCRIPTS.iter().map(|row| (row.0, row.1))));
        assert!(sorted(SCRIPT_REGIONS.iter().map(|row| (row.0, row.1))));
        assert!(sorted(LANGUAGE_ALIASES.iter().map(|row| row.0)));
        assert!(sorted(SIGN_LANGUAGE_ALIASES.iter().map(|row| row.0)));
        assert!(sorted(SCRIPT_ALIASES.iter().map(|row| row.0)));
        assert!(sorted(TERRITORY_ALIASES.iter().map(|row| row.0)));
        assert!(sorted(COMPLEX_TERRITORY_ALIASES.iter().map(|row| row.0)));
        assert!(sorted(VARIANT_ALIASES.iter().map(|row| row.0)));
    }

    #[test]
    fn canonical_forms() {
        let canonical = |text: &str| parse(text).map(|tag| tag.text());
        assert_eq!(canonical("prs-AF").as_deref(), Some("fa-AF"));
        assert_eq!(canonical("prs").as_deref(), Some("fa-AF"));
        assert_eq!(canonical("sh").as_deref(), Some("sr-Latn"));
        assert_eq!(canonical("sr-Latn-CS").as_deref(), Some("sr-Latn-RS"));
        assert_eq!(canonical("sr-Cyrl-RS").as_deref(), Some("sr-RS"));
        assert_eq!(
            canonical("ja-Latn-hepburn-heploc").as_deref(),
            Some("ja-Latn-alalc97")
        );
        assert_eq!(canonical("sgn-BR").as_deref(), Some("bzs"));
        assert_eq!(canonical("el-polytoni").as_deref(), Some("el-polyton"));
        assert_eq!(canonical("en-Qaai-DD").as_deref(), Some("en-Zinh-DE"));
        assert_eq!(
            canonical("ca-ES-VALENCIA").as_deref(),
            Some("ca-ES-valencia")
        );
        assert_eq!(canonical("x"), None);
    }
}
