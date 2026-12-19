//! Official patch-notes fetch, parse and disk cache (feature 06 slice).
//!
//! The only network host this module may talk to is
//! `www.leagueoflegends.com`, only over HTTPS on the default port, and
//! only for the two path families the patch tab needs: the locale index
//! `/{locale}/news/tags/patch-notes/` and the article
//! `/{locale}/news/game-updates/league-of-legends-patch-{n}-{n}-notes`.
//! Callers pass a validated [`PatchFamily`]/[`PatchLocale`] — never a URL.
//!
//! Fail-closed rules (plan 06-B):
//! - the Data Dragon → official number mapping lives in `companion-core`:
//!   confirmed `16.n` → `26.n`, and for a new season the candidate
//!   `major + 10` (D1 option B), which is used only when exactly one
//!   index entry matches its slug and title number;
//! - the article is chosen from the official index by exact slug **and**
//!   exact display-number title token, exactly one match required —
//!   never "the newest/first article";
//! - after fetching, the article title is re-checked against the same
//!   display number before any text is trusted;
//! - at most 2 MiB uncompressed per response, streamed and counted; one
//!   redirect at most, and only onto the same URL plus a trailing `/`;
//! - unrecognized structure (no/duplicate container, missing/mismatched
//!   title, oversized or empty body) is an error, never a partial text.
//!
//! HTML parsing uses `scraper` (html5ever 0.29, the version already in
//! the app lockfile graph) — backend-only, no JS, no regex scraping.

use companion_core::patch::{
    candidate_display_number, contains_number_token, CacheStatus, ChampionChange, PatchBlock,
    PatchFamily, PatchLocale, PatchRelease,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

/// The one host patch notes may be fetched from or opened on.
pub const OFFICIAL_HOST: &str = "www.leagueoflegends.com";

/// Hard cap per HTTP response, counted on the uncompressed stream.
pub const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

/// Default total budget for one `get_patch_notes` call (index + article +
/// optional language fallback), inside the 5 s IPC deadline.
pub const DEFAULT_BUDGET: Duration = Duration::from_secs(4);

/// How long a cached article counts as fresh before revalidation.
pub const CACHE_TTL_SECS: u64 = 3600;

/// Families retained in the disk cache (current + previous).
const CACHE_KEEP_FAMILIES: usize = 2;

/// Browser user agent, matching the provider clients in `http.rs`.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

/// Why a patch-notes lookup produced no document. Kept separate from the
/// cache status so the UI can still offer the official index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchUnavailable {
    /// No confirmed Data Dragon → official mapping for this season.
    UnsupportedSeason,
    /// The official index carried no exact match for this family.
    ArticleNotFound,
    /// Fetch failed (offline, timeout, non-2xx, wrong content type).
    FetchFailed,
    /// The response was not a recognizable patch article.
    InvalidResponse,
}

impl PatchUnavailable {
    fn from_error(error: &PatchError) -> Self {
        match error {
            PatchError::UnsupportedSeason => Self::UnsupportedSeason,
            PatchError::ArticleNotFound | PatchError::AmbiguousArticle => Self::ArticleNotFound,
            PatchError::Fetch(_) => Self::FetchFailed,
            _ => Self::InvalidResponse,
        }
    }
}

/// Failures of the strict patch-notes pipeline. Messages are for logs;
/// the UI branches on [`PatchUnavailable`]/[`CacheStatus`], not text.
#[derive(Debug, thiserror::Error)]
pub enum PatchError {
    #[error("keine bestätigte offizielle Nummer für diese Saison")]
    UnsupportedSeason,
    #[error("kein passender Artikel im offiziellen Index")]
    ArticleNotFound,
    #[error("mehrere Artikel im offiziellen Index")]
    AmbiguousArticle,
    #[error("Artikeltitel stimmt nicht mit der Patchnummer überein")]
    TitleMismatch,
    #[error("unerwartete oder unvollständige Artikelstruktur")]
    UnrecognizedStructure,
    #[error("Antwort zu groß")]
    TooLarge,
    #[error("Abruf fehlgeschlagen: {0}")]
    Fetch(String),
    #[error("Cache ungültig: {0}")]
    Cache(String),
}

/// The result of one `get_patch_notes` lookup, ready to be mapped onto
/// the IPC payload by the integrator.
#[derive(Debug, Clone, PartialEq)]
pub struct PatchNotesOutcome {
    /// The validated article, when one is available.
    pub release: Option<PatchRelease>,
    pub status: CacheStatus,
    /// The locale the caller asked for.
    pub requested_locale: PatchLocale,
    /// True when `release` is the English article served because the
    /// requested locale yielded none — the UI must show a language hint.
    pub language_fallback: bool,
    /// Set iff `release` is `None`.
    pub unavailable: Option<PatchUnavailable>,
    /// Always the official index path for the requested locale, so the
    /// UI can offer the source even when no article matched.
    pub index_path: String,
}

impl PatchNotesOutcome {
    /// What the UI shows as the article date (none when unavailable).
    pub fn date(&self) -> Option<&str> {
        self.release.as_ref().and_then(|r| r.date.as_deref())
    }

    /// The validated article path (none when unavailable). This is the
    /// only path the "open article" action may use.
    pub fn source_path(&self) -> Option<&str> {
        self.release.as_ref().map(|r| r.source_path.as_str())
    }
}

fn unavailable(
    family: PatchFamily,
    locale: PatchLocale,
    reason: PatchUnavailable,
) -> PatchNotesOutcome {
    let _ = family;
    PatchNotesOutcome {
        release: None,
        status: CacheStatus::Unavailable,
        requested_locale: locale,
        language_fallback: false,
        unavailable: Some(reason),
        index_path: locale.index_path(),
    }
}

// ---- official URL handling ---------------------------------------------------

/// Splits an href into its path under the strict official rules, or
/// `None`. Accepts a root-relative path or an absolute
/// `https://www.leagueoflegends.com` URL. Rejects credentials, any port,
/// query, fragment, backslashes, percent-escapes, protocol-relative and
/// `..`/empty path segments. A single trailing slash is normalized away.
pub fn official_path(href: &str) -> Option<String> {
    if href.is_empty()
        || href.len() > 512
        || href
            .bytes()
            .any(|b| b <= b' ' || b == b'\\' || b == b'%' || b == b'?' || b == b'#')
    {
        return None;
    }
    let path = if let Some(rest) = href.strip_prefix('/') {
        if rest.starts_with('/') {
            return None; // protocol-relative
        }
        href.to_string()
    } else {
        let url = reqwest::Url::parse(href).ok()?;
        if url.scheme() != "https"
            || url.host_str() != Some(OFFICIAL_HOST)
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        url.path().to_string()
    };
    if path.contains("//") {
        return None;
    }
    let trimmed = path.strip_suffix('/').unwrap_or(&path);
    // The leading slash makes the first split segment empty by
    // construction; every segment after it must be a real one.
    if trimmed
        .split('/')
        .skip(1)
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'.' | b'_'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// The kind of an official patch path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchTarget {
    Index,
    Article,
}

/// Parses an exact official patch path into `(locale, target)`. Article
/// slugs must carry a display number that round-trips through the
/// display mapping (confirmed `26.n` → `16.n`, or a `major + 10`
/// candidate for a new season); nothing else is an article.
pub fn parse_official_patch_path(path: &str) -> Option<(PatchLocale, PatchTarget)> {
    let canonical = official_path(path)?;
    for locale in PatchLocale::ALL {
        if canonical == locale.index_path().trim_end_matches('/') {
            return Some((locale, PatchTarget::Index));
        }
    }
    let segments: Vec<&str> = canonical.split('/').collect();
    // ["", locale, "news", "game-updates", slug]
    if segments.len() != 5 || segments[2] != "news" || segments[3] != "game-updates" {
        return None;
    }
    let locale = PatchLocale::ALL
        .into_iter()
        .find(|l| l.as_str() == segments[1])?;
    let slug = segments[4]
        .strip_prefix("league-of-legends-patch-")?
        .strip_suffix("-notes")?;
    let mut numbers = slug.split('-');
    let major = strict_number(numbers.next()?)?;
    let minor = strict_number(numbers.next()?)?;
    if numbers.next().is_some() {
        return None;
    }
    // Reverse of the display mapping: the confirmed season (26.n → 16.n)
    // or a candidate new season (display = family major + 10, D1 option
    // B). The round-trip must reproduce the slug exactly; accepting the
    // path shape here never accepts the article — the index match and
    // the title check gate that.
    let family = PatchFamily {
        major: major.checked_sub(10)?,
        minor,
    };
    if candidate_display_number(family) != Some((major, minor)) {
        return None;
    }
    if locale.candidate_article_path(family)? != canonical {
        return None;
    }
    Some((locale, PatchTarget::Article))
}

fn strict_number(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 4 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return None;
    }
    s.parse().ok()
}

/// The full official URL for a locale index.
pub fn index_url(locale: PatchLocale) -> String {
    format!("https://{OFFICIAL_HOST}{}", locale.index_path())
}

/// The full official URL for a family's article under its candidate
/// display number (confirmed season or `major + 10`, D1 option B). The
/// path is only fetched or opened after the exactly-one index match
/// (fetch) or a validated cache entry (open) proved it.
pub fn article_url(locale: PatchLocale, family: PatchFamily) -> Option<String> {
    locale
        .candidate_article_path(family)
        .map(|path| format!("https://{OFFICIAL_HOST}{path}"))
}

/// Resolves an index href to the canonical article path iff it is,
/// under the strict rules, exactly the expected article path.
pub fn resolve_index_href(href: &str, locale: PatchLocale, family: PatchFamily) -> Option<String> {
    let expected = locale.candidate_article_path(family)?;
    (official_path(href)? == expected).then_some(expected)
}

/// Validates a complete URL for the system-browser open action. Only the
/// exact index URL for `locale` or the exact article URL for
/// `(family, locale)` pass, built internally — a caller-supplied URL is
/// never opened as-is.
pub fn browser_url(
    locale: PatchLocale,
    family: PatchFamily,
    target: PatchTarget,
) -> Option<String> {
    match target {
        PatchTarget::Index => Some(index_url(locale)),
        PatchTarget::Article => article_url(locale, family),
    }
}

/// Opens a previously validated official URL in the system browser. The
/// URL is re-validated as an official patch path first; because only
/// `[a-z0-9/-]` paths reach the command line, no shell metacharacter can
/// be present (same discipline as `updates::open_release`).
pub fn open_official_url(url: &str) -> Result<(), String> {
    let path = official_path(url).ok_or_else(|| "ungültige Patch-URL".to_string())?;
    if parse_official_patch_path(&path).is_none() {
        return Err("ungültige Patch-URL".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(opener)
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---- index selection ---------------------------------------------------------

fn parse_html(html: &str) -> Result<scraper::Html, PatchError> {
    if html.len() > MAX_RESPONSE_BYTES {
        return Err(PatchError::TooLarge);
    }
    let document = scraper::Html::parse_document(html);
    // Bound the entire DOM before any recursive extraction, including text
    // inside headings, lists, and table cells. The parser owns a flat arena.
    let mut stack = vec![document.tree.root().children()];
    let mut nodes = 0;
    while let Some(children) = stack.last_mut() {
        let Some(node) = children.next() else {
            stack.pop();
            continue;
        };
        nodes += 1;
        if nodes > MAX_NODES {
            return Err(PatchError::TooLarge);
        }
        if node.has_children() {
            stack.push(node.children());
        }
    }
    Ok(document)
}

/// Rejects a container nested deeper than [`MAX_DEPTH`] below itself before
/// any recursive walk runs. Iterative on purpose: `walk_children` checks depth
/// only for block elements, while inline text (`collect_text`) and headings
/// carry no depth limit of their own, so the bound must cover every node.
/// Depth is measured from the container, not the document, so a page's own
/// wrapper scaffolding above the article does not count against it.
fn check_depth(container: scraper::ElementRef<'_>) -> Result<(), PatchError> {
    let mut stack = vec![(container.children(), 0usize)];
    while let Some((children, depth)) = stack.last_mut() {
        let depth = *depth;
        let Some(node) = children.next() else {
            stack.pop();
            continue;
        };
        if node.has_children() {
            if depth + 1 > MAX_DEPTH {
                return Err(PatchError::TooLarge);
            }
            stack.push((node.children(), depth + 1));
        }
    }
    Ok(())
}

fn visible(el: scraper::ElementRef<'_>) -> bool {
    !el.ancestors()
        .filter_map(scraper::ElementRef::wrap)
        .any(|parent| is_skipped(parent.value().name()))
}

/// The same subtree policy applies to text, inline images and heading links.
/// Iterative on purpose: the index anchors and the article `<h1>` are read
/// outside the container that [`check_depth`] bounds, so the nesting here is
/// whatever the page sends (up to [`MAX_NODES`] levels). A walk that recursed
/// once per level would overflow the stack, which aborts the process.
fn collect_text(el: scraper::ElementRef<'_>, out: &mut String) -> bool {
    let mut has_text = false;
    let mut stack = vec![el.children()];
    while let Some(children) = stack.last_mut() {
        let Some(child) = children.next() else {
            stack.pop();
            continue;
        };
        match child.value() {
            scraper::Node::Text(text) => {
                has_text |= !text.text.trim().is_empty();
                push_pending(out, &text.text);
            }
            scraper::Node::Element(element) if element.name() == "img" => {
                if let Some(alt) = element.attr("alt") {
                    push_pending(out, alt);
                }
            }
            scraper::Node::Element(element) if !is_skipped(element.name()) => {
                stack.push(child.children());
            }
            _ => {}
        }
    }
    has_text
}

fn inline_text(el: scraper::ElementRef<'_>) -> String {
    let mut out = String::new();
    collect_text(el, &mut out);
    out
}

/// Picks the one article link for `family` out of the official index
/// HTML. A link matches iff its href is exactly the expected article
/// path (strictly resolved) **and** its `aria-label` or link text
/// carries the display number as a standalone token. Zero matches is
/// `ArticleNotFound`, more than one is `AmbiguousArticle` — there is no
/// newest-article fallback.
pub fn find_article_path(
    index_html: &str,
    locale: PatchLocale,
    family: PatchFamily,
) -> Result<String, PatchError> {
    let display = PatchLocale::candidate_display(family).ok_or(PatchError::UnsupportedSeason)?;
    let document = parse_html(index_html)?;
    let selector = scraper::Selector::parse("a[href]")
        .map_err(|e| PatchError::Cache(format!("interner Selektor ungültig: {e}")))?;
    let mut found: Vec<String> = Vec::new();
    for anchor in document.select(&selector).filter(|el| visible(*el)) {
        let Some(href) = anchor.attr("href") else {
            continue;
        };
        let Some(path) = resolve_index_href(href, locale, family) else {
            continue;
        };
        let title_hit = anchor
            .attr("aria-label")
            .is_some_and(|label| contains_number_token(label, &display))
            || contains_number_token(&inline_text(anchor), &display);
        if title_hit {
            found.push(path);
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(PatchError::ArticleNotFound),
        _ => Err(PatchError::AmbiguousArticle),
    }
}

// ---- article parsing ---------------------------------------------------------

const MAX_BLOCKS: usize = 4096;
const MAX_BLOCK_TEXT: usize = 32 * 1024;
const MAX_TOTAL_TEXT: usize = 1024 * 1024;
const MAX_NODES: usize = 300_000;
const MAX_DEPTH: usize = 64;

#[derive(Default)]
struct WalkCtx {
    blocks: Vec<PatchBlock>,
    champions: Vec<ChampionChange>,
    current: Option<ChampionChange>,
    champion_section: bool,
    lines: usize,
    total_text: usize,
}

impl WalkCtx {
    fn check_text(&mut self, text: &str) -> Result<(), PatchError> {
        self.total_text += text.len();
        if text.len() > MAX_BLOCK_TEXT || self.total_text > MAX_TOTAL_TEXT {
            return Err(PatchError::TooLarge);
        }
        Ok(())
    }

    fn push_block(&mut self, block: PatchBlock) -> Result<(), PatchError> {
        self.lines += match &block {
            PatchBlock::List { items, .. } => items.len(),
            PatchBlock::Table { rows, .. } => rows.len(),
            _ => 1,
        };
        if self.lines > MAX_BLOCKS {
            return Err(PatchError::TooLarge);
        }
        match &block {
            PatchBlock::List { items, .. } => {
                items.iter().try_for_each(|item| self.check_text(item))?;
            }
            PatchBlock::Table { rows, .. } => {
                rows.iter()
                    .flatten()
                    .try_for_each(|cell| self.check_text(cell))?;
            }
            _ => self.check_text(block.text())?,
        }
        if let Some(current) = &mut self.current {
            current.blocks.push(block.clone());
        }
        self.blocks.push(block);
        Ok(())
    }

    fn finish_champion(&mut self) {
        if let Some(done) = self.current.take() {
            if !done.blocks.is_empty() {
                self.champions.push(done);
            }
        }
    }
}

fn is_skipped(tag: &str) -> bool {
    matches!(
        tag,
        "script"
            | "style"
            | "nav"
            | "noscript"
            | "template"
            | "iframe"
            | "object"
            | "embed"
            | "form"
            | "button"
            | "input"
            | "svg"
            | "head"
    )
}

fn is_inline(tag: &str) -> bool {
    matches!(
        tag,
        "a" | "span"
            | "strong"
            | "b"
            | "em"
            | "i"
            | "code"
            | "small"
            | "sub"
            | "sup"
            | "abbr"
            | "time"
            | "mark"
    )
}

/// Validates and extracts a champion slug from an `href` of the form
/// `/{any-locale}/champions/{slug}/` on the official host (the article
/// links point at the English champion pages even in localized texts).
fn champion_link_slug(href: &str) -> Option<String> {
    let path = official_path(href)?;
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() != 4 || segments[2] != "champions" {
        return None;
    }
    let locale_shape = segments[1];
    let valid_locale = locale_shape.len() == 5
        && locale_shape.as_bytes()[2] == b'-'
        && locale_shape
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b == b'-');
    let slug = segments[3];
    let valid_slug = !slug.is_empty()
        && slug.len() <= 32
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    (valid_locale && valid_slug).then(|| slug.to_string())
}

/// The Data Dragon spell image file (`AkshanE.png`) named by an ability
/// heading's icon `src`. Accepts only the official shapes
/// `https://ddragon.leagueoflegends.com/cdn/{x.y.z}/img/spell/{File}.png`,
/// optionally behind the `https://am-a.akamaihd.net/image?f=` proxy the
/// article uses; anything else is no evidence.
fn catalog_image_path(src: &str) -> Option<&str> {
    let rest = src
        .strip_prefix("https://am-a.akamaihd.net/image?f=")
        .unwrap_or(src);
    let rest = rest.strip_prefix("https://ddragon.leagueoflegends.com/cdn/")?;
    let (version, rest) = rest.split_once('/')?;
    let mut parts = version.split('.');
    for _ in 0..3 {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    parts.next().is_none().then_some(rest)
}

fn spell_image_file(src: &str) -> Option<String> {
    let file = catalog_image_path(src)?.strip_prefix("img/spell/")?;
    let stem = file.strip_suffix(".png")?;
    (!stem.is_empty()
        && stem.len() <= 48
        && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    .then(|| file.to_owned())
}

fn heading_block(
    el: scraper::ElementRef<'_>,
    level: u8,
) -> (PatchBlock, Option<String>, Option<String>) {
    let text = inline_text(el);
    let anchor = el.attr("id").filter(|id| {
        !id.is_empty()
            && id.len() <= 64
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    });
    let link_slug = el
        .descendent_elements()
        .filter(|desc| desc.value().name() == "a" && visible(*desc))
        .find_map(|desc| desc.attr("href").and_then(champion_link_slug));
    // Only an official ability heading carries spell-icon evidence; the
    // file name is all that is kept, never the remote URL.
    let ability_file = el
        .attr("class")
        .is_some_and(|class| class.split_whitespace().any(|c| c == "ability-title"))
        .then(|| {
            el.descendent_elements()
                .filter(|desc| desc.value().name() == "img" && visible(*desc))
                .find_map(|desc| desc.attr("src").and_then(spell_image_file))
        })
        .flatten();
    let item_id = if level == 3 && link_slug.is_none() {
        let mut images = el
            .descendent_elements()
            .filter(|desc| desc.value().name() == "img" && visible(*desc));
        images.next().and_then(|image| {
            if images.next().is_some() {
                return None;
            }
            let digits = catalog_image_path(image.attr("src")?)?
                .strip_prefix("img/item/")?
                .strip_suffix(".png")?;
            if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            digits.parse().ok()
        })
    } else {
        None
    };
    (
        PatchBlock::Heading {
            level,
            text,
            anchor: anchor.map(str::to_string),
            ability_file,
            item_id,
        },
        anchor.map(str::to_string),
        link_slug,
    )
}

fn push_pending(pending: &mut String, text: &str) {
    for word in text.split_whitespace() {
        if !pending.is_empty() {
            pending.push(' ');
        }
        pending.push_str(word);
    }
}

fn push_text(ctx: &mut WalkCtx, text: String, quoted: bool) -> Result<(), PatchError> {
    if text.is_empty() {
        return Ok(());
    }
    ctx.push_block(if quoted {
        PatchBlock::Quote { text }
    } else {
        PatchBlock::Paragraph { text }
    })
}

fn walk_children(
    el: scraper::ElementRef<'_>,
    ctx: &mut WalkCtx,
    quoted: bool,
    depth: usize,
) -> Result<(), PatchError> {
    if depth > MAX_DEPTH {
        return Err(PatchError::TooLarge);
    }
    let mut pending = String::new();
    for child in el.children() {
        match child.value() {
            scraper::Node::Text(text) => push_pending(&mut pending, &text.text),
            scraper::Node::Element(element) if !is_skipped(element.name()) => {
                let Some(child_el) = scraper::ElementRef::wrap(child) else {
                    continue;
                };
                if is_inline(element.name()) {
                    collect_text(child_el, &mut pending);
                    continue;
                }
                push_text(ctx, std::mem::take(&mut pending), quoted)?;
                walk_node(child_el, ctx, quoted, depth + 1)?;
            }
            _ => {}
        }
    }
    push_text(ctx, pending, quoted)
}

fn walk_node(
    el: scraper::ElementRef<'_>,
    ctx: &mut WalkCtx,
    quoted: bool,
    depth: usize,
) -> Result<(), PatchError> {
    let tag = el.value().name();
    match tag {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = tag.as_bytes()[1] - b'0';
            let (block, anchor, link_slug) = heading_block(el, level);
            if quoted {
                return ctx.push_block(block);
            }
            if level <= 2 {
                ctx.finish_champion();
                ctx.champion_section = anchor.as_deref() == Some("patch-champions");
            } else if level == 3
                && el
                    .attr("class")
                    .is_some_and(|class| class.split_whitespace().any(|c| c == "change-title"))
            {
                ctx.finish_champion();
                let anchor_slug = anchor.as_deref().and_then(|id| {
                    let slug = id.strip_prefix("patch-")?;
                    (!slug.is_empty()
                        && slug.len() <= 32
                        && slug
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
                    .then(|| slug.to_owned())
                });
                // A title alone is evidence only under the official champion
                // section: item headings use the same change-title class.
                let slug = link_slug.or(anchor_slug);
                if (slug.is_some() || ctx.champion_section)
                    && !block.text().is_empty()
                    && !matches!(
                        block,
                        PatchBlock::Heading {
                            item_id: Some(_),
                            ..
                        }
                    )
                {
                    let title = block.text().to_owned();
                    ctx.push_block(block)?;
                    ctx.current = Some(ChampionChange {
                        slug,
                        anchor,
                        title,
                        blocks: Vec::new(),
                    });
                    return Ok(());
                }
            }
            ctx.push_block(block)
        }
        "p" => {
            let mut text = String::new();
            let has_text = collect_text(el, &mut text);
            if !has_text && !text.is_empty() {
                ctx.push_block(PatchBlock::Image { alt: text })
            } else {
                push_text(ctx, text, quoted)
            }
        }
        "blockquote" => walk_children(el, ctx, true, depth + 1),
        "ul" | "ol" => {
            let ordered = tag == "ol";
            let mut items: Vec<String> = Vec::new();
            for child in el.child_elements() {
                if child.value().name() == "li" {
                    let text = inline_text(child);
                    if !text.is_empty() {
                        items.push(text);
                    }
                }
            }
            if items.is_empty() {
                Ok(())
            } else {
                ctx.push_block(PatchBlock::List { ordered, items })
            }
        }
        "table" => {
            let mut rows = Vec::new();
            let mut headers = Vec::new();
            for section in el.child_elements() {
                if !matches!(section.value().name(), "thead" | "tbody" | "tfoot") {
                    continue;
                }
                for tr in section
                    .child_elements()
                    .filter(|tr| tr.value().name() == "tr")
                {
                    let mut row = Vec::new();
                    let mut labels = Vec::new();
                    for cell in tr.child_elements() {
                        if matches!(cell.value().name(), "th" | "td") {
                            labels.push(cell.value().name() == "th");
                            row.push(inline_text(cell));
                        }
                    }
                    if !row.is_empty() {
                        headers.push(labels);
                        rows.push(row);
                    }
                }
            }
            if rows.is_empty() {
                Ok(())
            } else {
                ctx.push_block(PatchBlock::Table { rows, headers })
            }
        }
        "img" => match el.attr("alt") {
            Some(alt) if !alt.trim().is_empty() => ctx.push_block(PatchBlock::Image {
                alt: alt.trim().to_string(),
            }),
            _ => Ok(()),
        },
        "hr" | "br" => Ok(()),
        _ => walk_children(el, ctx, quoted, depth + 1),
    }
}

/// A well-formed published instant: `YYYY-MM-DDTHH:MM:SS(.f)?Z`.
fn valid_date(s: &str) -> bool {
    crate::fetch::utc_seconds(s, 6).is_some()
}

fn first_heading_text(document: &scraper::Html) -> Option<String> {
    let selector = scraper::Selector::parse("h1").expect("static selector");
    document
        .select(&selector)
        .find(|el| visible(*el))
        .map(|h| inline_text(h))
        .filter(|t| !t.is_empty())
}

fn first_time(document: &scraper::Html) -> Option<String> {
    let selector = scraper::Selector::parse("time[datetime]").expect("static selector");
    document
        .select(&selector)
        .find(|el| visible(*el))
        .and_then(|t| t.attr("datetime"))
        .filter(|value| valid_date(value))
        .map(str::to_string)
}

/// Parses and validates one official article. `source_path` is the
/// resolved index path the HTML was fetched from; the resulting release
/// is only produced when the article title carries the expected display
/// number and the body container is present and non-trivial.
pub fn parse_article(
    html: &str,
    locale: PatchLocale,
    family: PatchFamily,
    source_path: &str,
) -> Result<PatchRelease, PatchError> {
    let display = PatchLocale::candidate_display(family).ok_or(PatchError::UnsupportedSeason)?;
    let expected_path = locale
        .candidate_article_path(family)
        .ok_or(PatchError::UnsupportedSeason)?;
    if official_path(source_path).as_deref() != Some(expected_path.as_str()) {
        return Err(PatchError::UnrecognizedStructure);
    }
    let document = parse_html(html)?;
    // Fail closed on a truncated document: the HTML parser forgives
    // unclosed tags, so a body cut mid-article would otherwise parse as
    // a plausible shorter article. A complete page ends with `</html>`.
    let trimmed = html.trim_end();
    if !trimmed
        .get(trimmed.len().saturating_sub(7)..)
        .is_some_and(|end| end.eq_ignore_ascii_case("</html>"))
    {
        return Err(PatchError::UnrecognizedStructure);
    }
    let title = first_heading_text(&document).ok_or(PatchError::TitleMismatch)?;
    if !contains_number_token(&title, &display) {
        return Err(PatchError::TitleMismatch);
    }
    let selector = scraper::Selector::parse("#patch-notes-container")
        .map_err(|_| PatchError::UnrecognizedStructure)?;
    let mut containers = document.select(&selector).filter(|el| visible(*el));
    let container = containers.next().ok_or(PatchError::UnrecognizedStructure)?;
    if containers.next().is_some() {
        return Err(PatchError::UnrecognizedStructure);
    }
    check_depth(container)?;
    let mut ctx = WalkCtx::default();
    ctx.check_text(&title)?;
    walk_children(container, &mut ctx, false, 0)?;
    ctx.finish_champion();
    if !ctx.blocks.iter().any(PatchBlock::has_content) {
        return Err(PatchError::UnrecognizedStructure);
    }
    Ok(PatchRelease {
        family: family.as_str(),
        display,
        locale: locale.as_str().to_string(),
        title,
        date: first_time(&document),
        source_path: expected_path,
        index_path: locale.index_path(),
        blocks: ctx.blocks,
        champion_changes: ctx.champions,
    })
}

// ---- disk cache ----------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct CacheEnvelope {
    fetched_at_unix: u64,
    release: PatchRelease,
}

/// Disk cache of validated articles, one file per `(family, locale)`:
/// `<root>/{family}-{locale}.json`. Writes go through a temp file +
/// rename; at most the two newest families are kept.
#[derive(Debug, Clone)]
pub struct PatchCache {
    root: PathBuf,
}

impl PatchCache {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The default location under the app data dir (`cache/patch-notes`).
    pub fn in_data_dir() -> Result<Self, PatchError> {
        crate::paths::data_dir()
            .map(|dir| Self::new(dir.join("cache").join("patch-notes")))
            .map_err(PatchError::Cache)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The cache file for one `(family, locale)` pair.
    pub fn path_for(&self, family: PatchFamily, locale: PatchLocale) -> PathBuf {
        self.root
            .join(format!("{}-{}.json", family.as_str(), locale.as_str()))
    }

    /// Loads a cached release iff the envelope parses and every
    /// identifying field matches the request. Anything else is a miss.
    pub fn load(&self, family: PatchFamily, locale: PatchLocale) -> Option<(PatchRelease, u64)> {
        let bytes = read_capped(&self.path_for(family, locale))?;
        let envelope: CacheEnvelope = serde_json::from_slice(&bytes).ok()?;
        envelope
            .release
            .matches(family, locale)
            .then_some((envelope.release, envelope.fetched_at_unix))
    }

    /// Stores a validated release atomically, then prunes to the two
    /// newest families. A release that does not match its own family
    /// and locale is refused.
    pub fn store(&self, release: &PatchRelease, now_unix: u64) -> Result<(), PatchError> {
        let family = PatchFamily::parse_family(&release.family)
            .ok_or_else(|| PatchError::Cache("ungültige Familie".into()))?;
        let locale = PatchLocale::from_ui_lang(&release.locale)
            .ok_or_else(|| PatchError::Cache("ungültige Locale".into()))?;
        if !release.matches(family, locale) {
            return Err(PatchError::Cache(
                "Release passt nicht zu Familie/Locale".into(),
            ));
        }
        let envelope = CacheEnvelope {
            fetched_at_unix: now_unix,
            release: release.clone(),
        };
        let bytes = serde_json::to_vec(&envelope).map_err(|e| PatchError::Cache(e.to_string()))?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err(PatchError::TooLarge);
        }
        store_atomic(&self.path_for(family, locale), &bytes)?;
        self.prune();
        Ok(())
    }

    /// [`load`](Self::load) on the blocking pool. The async lookup runs on the
    /// UI thread for the window, and its budget timeout can only fire at an
    /// await, so the file read must not run inline. A failed task is a miss.
    async fn load_blocking(
        &self,
        family: PatchFamily,
        locale: PatchLocale,
    ) -> Option<(PatchRelease, u64)> {
        let cache = self.clone();
        tokio::task::spawn_blocking(move || cache.load(family, locale))
            .await
            .ok()
            .flatten()
    }

    /// [`store`](Self::store) (write and prune) on the blocking pool, for the
    /// same reason as [`load_blocking`](Self::load_blocking).
    async fn store_blocking(
        &self,
        release: &PatchRelease,
        now_unix: u64,
    ) -> Result<(), PatchError> {
        let (cache, release) = (self.clone(), release.clone());
        tokio::task::spawn_blocking(move || cache.store(&release, now_unix))
            .await
            .map_err(|error| PatchError::Cache(error.to_string()))?
    }

    /// Deletes cache files of all but the `CACHE_KEEP_FAMILIES` newest
    /// families. Unreadable files are removed too (they can never load).
    fn prune(&self) {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return;
        };
        let mut by_family: HashMap<String, (u64, Vec<PathBuf>)> = HashMap::new();
        // The folder holds a few files per family; a bound keeps a flooded
        // folder from turning one store into an unbounded scan.
        for entry in entries.flatten().take(MAX_PRUNE_ENTRIES) {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Some(family) = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.split_once('-'))
                .and_then(|(family, _)| PatchFamily::parse_family(family))
                .map(|f| f.as_str())
            else {
                let _ = std::fs::remove_file(&path);
                continue;
            };
            let fetched = read_capped(&path)
                .and_then(|bytes| serde_json::from_slice::<CacheEnvelope>(&bytes).ok())
                .map(|env| env.fetched_at_unix)
                .unwrap_or(0);
            let slot = by_family.entry(family).or_insert((0, Vec::new()));
            slot.0 = slot.0.max(fetched);
            slot.1.push(path);
        }
        let mut families: Vec<(&String, &u64)> =
            by_family.iter().map(|(f, (at, _))| (f, at)).collect();
        families.sort_by(|a, b| b.1.cmp(a.1));
        for (family, _) in families.into_iter().skip(CACHE_KEEP_FAMILIES) {
            if let Some((_, paths)) = by_family.get(family) {
                for path in paths {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }
}

/// Directory entries one prune inspects at most.
const MAX_PRUNE_ENTRIES: usize = 256;

/// A cache file's bytes, or `None` when it is missing, unreadable or larger
/// than `MAX_RESPONSE_BYTES` (which `store` never writes). The size is checked
/// before the read, so an oversized file is not read into memory. Blocking.
fn read_capped(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_RESPONSE_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_RESPONSE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= MAX_RESPONSE_BYTES).then_some(bytes)
}

fn store_atomic(path: &Path, bytes: &[u8]) -> Result<(), PatchError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| PatchError::Cache(e.to_string()))?;
    }
    static TEMP_NAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = TEMP_NAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(PatchError::Cache(e.to_string()));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        if !path.is_file() {
            return Err(PatchError::Cache(e.to_string()));
        }
    }
    Ok(())
}

/// Whether a cached entry fetched at `fetched_at_unix` is still fresh at
/// `now_unix`. A fetched time in the future (clock skew) counts fresh.
pub fn is_fresh(fetched_at_unix: u64, now_unix: u64) -> bool {
    now_unix.saturating_sub(fetched_at_unix) < CACHE_TTL_SECS || fetched_at_unix >= now_unix
}

// ---- fetch orchestration ---------------------------------------------------------

/// Byte source for official pages. The production implementation is
/// [`ReqwestPatchSource`]; tests inject recorded fixtures.
pub trait PatchSource: Send + Sync {
    fn fetch(&self, url: &str) -> impl Future<Output = Result<Vec<u8>, PatchError>> + Send;
}

/// Production source: a reqwest client limited to the official host and
/// patch paths, one redirect at most onto another official patch path,
/// `text/html` 2xx only, streamed with the 2 MiB cap counted as bytes
/// arrive.
#[derive(Debug, Clone)]
pub struct ReqwestPatchSource {
    client: Option<reqwest::Client>,
    budget: Duration,
}

/// The one redirect the fetch may follow: exactly one hop, and only onto
/// the previous URL with a single trailing `/` added to its path — same
/// scheme, host and port, still an official patch path, no credentials,
/// query or fragment. `previous` is the URLs already visited (in reqwest
/// the first redirect already carries the original URL there), so a
/// second hop (`previous.len() > 1`) is refused, as is any hop that is
/// not the trailing-slash twin of the previous URL.
pub fn redirect_allowed(previous: &[&str], target: &str) -> bool {
    if previous.len() != 1 {
        return false;
    }
    let (Ok(previous_url), Ok(target_url)) = (
        reqwest::Url::parse(previous[0]),
        reqwest::Url::parse(target),
    ) else {
        return false;
    };
    let clean = |url: &reqwest::Url| {
        url.scheme() == "https"
            && url.host_str() == Some(OFFICIAL_HOST)
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    };
    clean(&previous_url)
        && clean(&target_url)
        && target_url.path() == format!("{}/", previous_url.path())
        && !previous_url.path().ends_with('/')
        && parse_official_patch_path(target_url.path()).is_some()
}

impl ReqwestPatchSource {
    /// Builds with a redirect policy that allows the single
    /// trailing-slash hop ([`redirect_allowed`]) and nothing else (the
    /// final URL is still checked exactly by callers).
    pub fn new(budget: Duration) -> Self {
        let client = reqwest::Client::builder()
            .timeout(budget)
            .connect_timeout(budget.min(Duration::from_secs(5)))
            .user_agent(USER_AGENT)
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                let previous: Vec<&str> =
                    attempt.previous().iter().map(|url| url.as_str()).collect();
                if redirect_allowed(&previous, attempt.url().as_str()) {
                    attempt.follow()
                } else {
                    attempt.error("Redirect nicht erlaubt")
                }
            }))
            .build()
            .ok();
        Self { client, budget }
    }
}

impl PatchSource for ReqwestPatchSource {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, PatchError> {
        let _ = self.budget;
        let path =
            official_path(url).ok_or_else(|| PatchError::Fetch("nicht-offizielle URL".into()))?;
        let (locale, target) = parse_official_patch_path(&path)
            .ok_or_else(|| PatchError::Fetch("fremder Pfad".into()))?;
        let _ = (locale, target);
        let client = self
            .client
            .as_ref()
            .ok_or_else(|| PatchError::Fetch("HTTP-Client nicht verfügbar".into()))?;
        let mut response = client
            .get(url)
            .send()
            .await
            .map_err(|e| PatchError::Fetch(e.to_string()))?;
        // The redirect policy already constrained the target; verify the
        // landing path is still an official patch path and is the
        // requested one (modulo the single trailing slash).
        let final_path = official_path(response.url().as_str())
            .ok_or_else(|| PatchError::Fetch("fremde Ziel-URL".into()))?;
        if final_path != path {
            return Err(PatchError::Fetch("Redirect auf fremden Pfad".into()));
        }
        if !response.status().is_success() {
            return Err(PatchError::Fetch(format!(
                "HTTP {}",
                response.status().as_u16()
            )));
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let media_type = content_type.split(';').next().map(str::trim);
        if media_type != Some("text/html") {
            return Err(PatchError::Fetch("kein text/html".into()));
        }
        let mut bytes: Vec<u8> = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| PatchError::Fetch(e.to_string()))?
        {
            if bytes.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(PatchError::TooLarge);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
}

/// One locale's full lookup: index selection, article fetch and parse.
/// The validated release is stored in the cache (best effort — the disk
/// cache is an optimization and must not fail a good fetch).
async fn fetch_locale<S: PatchSource>(
    source: &S,
    cache: &PatchCache,
    family: PatchFamily,
    locale: PatchLocale,
    now_unix: u64,
) -> Result<PatchRelease, PatchError> {
    if candidate_display_number(family).is_none() {
        return Err(PatchError::UnsupportedSeason);
    }
    let index_bytes = source.fetch(&index_url(locale)).await?;
    let index_html = String::from_utf8(index_bytes)
        .map_err(|_| PatchError::Fetch("Index ist kein UTF-8".into()))?;
    let path = find_article_path(&index_html, locale, family)?;
    let article = article_url(locale, family).ok_or(PatchError::UnsupportedSeason)?;
    let article_bytes = source.fetch(&article).await?;
    let article_html = String::from_utf8(article_bytes)
        .map_err(|_| PatchError::Fetch("Artikel ist kein UTF-8".into()))?;
    let release = parse_article(&article_html, locale, family, &path)?;
    if let Err(error) = cache.store_blocking(&release, now_unix).await {
        tracing::warn!("patch notes cache write failed: {error}");
    }
    Ok(release)
}

// Same-request coalescing: concurrent lookups for one (family, locale)
// serialize on a per-key lock; the loser re-checks the fresh cache after
// acquiring it and serves that instead of fetching again.
type InflightLocks = HashMap<(String, String), Arc<tokio::sync::Mutex<()>>>;

static INFLIGHT: LazyLock<tokio::sync::Mutex<InflightLocks>> =
    LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

/// The shared per-key lock. The caller keeps the `Arc` alive while it
/// holds the guard, so no 'static guard is ever manufactured.
async fn inflight_lock(family: PatchFamily, locale: PatchLocale) -> Arc<tokio::sync::Mutex<()>> {
    let mut map = INFLIGHT.lock().await;
    map.entry((family.as_str(), locale.as_str().to_string()))
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

async fn get_inner<S: PatchSource>(
    source: &S,
    cache: &PatchCache,
    family: PatchFamily,
    locale: PatchLocale,
    now_unix: u64,
) -> PatchNotesOutcome {
    if candidate_display_number(family).is_none() {
        return unavailable(family, locale, PatchUnavailable::UnsupportedSeason);
    }
    if let Some((release, fetched_at)) = cache.load_blocking(family, locale).await {
        if is_fresh(fetched_at, now_unix) {
            return PatchNotesOutcome {
                release: Some(release),
                status: CacheStatus::Cached,
                requested_locale: locale,
                language_fallback: false,
                unavailable: None,
                index_path: locale.index_path(),
            };
        }
    }
    let lock = inflight_lock(family, locale).await;
    let _guard = lock.lock().await;
    if let Some((release, fetched_at)) = cache.load_blocking(family, locale).await {
        if is_fresh(fetched_at, now_unix) {
            return PatchNotesOutcome {
                release: Some(release),
                status: CacheStatus::Cached,
                requested_locale: locale,
                language_fallback: false,
                unavailable: None,
                index_path: locale.index_path(),
            };
        }
    }
    match fetch_locale(source, cache, family, locale, now_unix).await {
        Ok(release) => PatchNotesOutcome {
            release: Some(release),
            status: CacheStatus::Fresh,
            requested_locale: locale,
            language_fallback: false,
            unavailable: None,
            index_path: locale.index_path(),
        },
        Err(primary_error) => {
            if !locale.is_english_fallback() {
                if let Ok(release) =
                    fetch_locale(source, cache, family, PatchLocale::EnUs, now_unix).await
                {
                    return PatchNotesOutcome {
                        release: Some(release),
                        status: CacheStatus::Fresh,
                        requested_locale: locale,
                        language_fallback: true,
                        unavailable: None,
                        index_path: locale.index_path(),
                    };
                }
            }
            if let Some((release, _)) = cache.load_blocking(family, locale).await {
                PatchNotesOutcome {
                    release: Some(release),
                    status: CacheStatus::Stale,
                    requested_locale: locale,
                    language_fallback: false,
                    unavailable: None,
                    index_path: locale.index_path(),
                }
            } else {
                unavailable(family, locale, PatchUnavailable::from_error(&primary_error))
            }
        }
    }
}

/// Looks up the validated patch article for one family/locale, honoring
/// the cache TTL, the total `budget` (index + article + fallback), and
/// the offline rule: failures serve the last validated cache entry for
/// exactly this family/locale as `Stale`, never another version.
pub async fn get_patch_notes<S: PatchSource>(
    source: &S,
    cache: &PatchCache,
    family: PatchFamily,
    locale: PatchLocale,
    now_unix: u64,
    budget: Duration,
) -> PatchNotesOutcome {
    match tokio::time::timeout(budget, get_inner(source, cache, family, locale, now_unix)).await {
        Ok(outcome) => outcome,
        Err(_) => {
            if let Some((release, fetched_at)) = cache.load_blocking(family, locale).await {
                let status = if is_fresh(fetched_at, now_unix) {
                    CacheStatus::Cached
                } else {
                    CacheStatus::Stale
                };
                PatchNotesOutcome {
                    release: Some(release),
                    status,
                    requested_locale: locale,
                    language_fallback: false,
                    unavailable: None,
                    index_path: locale.index_path(),
                }
            } else {
                unavailable(family, locale, PatchUnavailable::FetchFailed)
            }
        }
    }
}

// ---- current time helper -------------------------------------------------------

/// Seconds since the Unix epoch now (the only clock read in this module;
/// cache logic otherwise takes `now_unix` as a parameter).
pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cache file larger than anything `store` writes is a miss, decided by
    /// its size before it is read.
    #[test]
    fn an_oversized_cache_file_is_a_miss() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PatchCache::new(dir.path());
        let family = PatchFamily::parse_family("16.24").unwrap();
        let path = cache.path_for(family, PatchLocale::DeDe);
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_RESPONSE_BYTES as u64 + 1).unwrap();
        drop(file);
        assert_eq!(read_capped(&path), None);
        assert!(cache.load(family, PatchLocale::DeDe).is_none());
        std::fs::write(&path, b"{}").unwrap();
        assert_eq!(read_capped(&path), Some(b"{}".to_vec()));
    }

    #[test]
    fn date_shape_is_strict() {
        assert!(valid_date("2026-12-08T19:00:00.000Z"));
        assert!(valid_date("2026-12-08T19:00:00Z"));
        assert!(!valid_date("2026-12-08"));
        assert!(!valid_date("2026-12-08T19:00:00+01:00"));
        assert!(!valid_date("x026-12-08T19:00:00Z"));
        assert!(valid_date("2024-02-29T23:59:59.123456Z"));
        assert!(!valid_date("2026-02-29T19:00:00Z"));
        assert!(!valid_date("2026-00-01T19:00:00Z"));
        assert!(!valid_date("2026-01-01T24:00:00Z"));
        assert!(!valid_date("2026-01-01T12:00:00.1234567Z"));
    }

    #[test]
    fn official_paths_round_trip() {
        let family = PatchFamily {
            major: 16,
            minor: 24,
        };
        assert_eq!(
            parse_official_patch_path(
                "/de-de/news/game-updates/league-of-legends-patch-26-24-notes/"
            ),
            Some((PatchLocale::DeDe, PatchTarget::Article))
        );
        assert_eq!(
            parse_official_patch_path("/en-us/news/tags/patch-notes/"),
            Some((PatchLocale::EnUs, PatchTarget::Index))
        );
        // A candidate new-season slug (major + 10) is a patch path shape;
        // a display major below the candidate range is not.
        assert_eq!(
            parse_official_patch_path(
                "/de-de/news/game-updates/league-of-legends-patch-27-1-notes"
            ),
            Some((PatchLocale::DeDe, PatchTarget::Article))
        );
        assert!(parse_official_patch_path(
            "/de-de/news/game-updates/league-of-legends-patch-9-1-notes"
        )
        .is_none());
        assert!(parse_official_patch_path(
            "https://www.leagueoflegends.com.evil.example/de-de/news/tags/patch-notes/"
        )
        .is_none());
        assert!(parse_official_patch_path(
            "https://user@www.leagueoflegends.com/de-de/news/tags/patch-notes/"
        )
        .is_none());
        assert!(parse_official_patch_path(
            "/de-de/news/game-updates/league-of-legends-patch-26-024-notes"
        )
        .is_none());
        let _ = family;
    }

    #[test]
    fn fresh_window() {
        assert!(is_fresh(1000, 1000 + CACHE_TTL_SECS - 1));
        assert!(!is_fresh(1000, 1000 + CACHE_TTL_SECS));
        assert!(is_fresh(2000, 1000));
    }

    /// Live check against the official site; ignored by default because
    /// the whole point of the fixture suite is that it never needs the
    /// network. Run explicitly: `cargo test -p companion-backend patch_notes::tests::live_official -- --ignored`.
    #[tokio::test]
    #[ignore = "live network"]
    async fn live_official_article_parses() {
        let family = PatchFamily {
            major: 16,
            minor: 24,
        };
        let source = ReqwestPatchSource::new(DEFAULT_BUDGET);
        let cache = PatchCache::new(std::env::temp_dir().join("companion-patch-live-test"));
        let outcome = get_patch_notes(
            &source,
            &cache,
            family,
            PatchLocale::DeDe,
            now_unix(),
            DEFAULT_BUDGET,
        )
        .await;
        assert!(outcome.release.is_some(), "{outcome:?}");
    }
}
