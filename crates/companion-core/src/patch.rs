//! Patch-family identity, the Data Dragon → official display-number mapping
//! and the typed patch-notes model (feature 06, backend/core slice).
//!
//! Pure data: no I/O, no clock, no network. The backend (`patch_notes`)
//! owns fetching and the disk cache; the app owns the `patchSeen_v1`
//! waterline write. Everything here is strict on purpose: a version or a
//! locale that does not parse exactly is unknown, never guessed.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// A Data Dragon patch family `(major, minor)`, e.g. `16.24` for the
/// release line `16.24.1`. The patch component never distinguishes
/// families: `16.24.1 == 16.24.2` as a family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchFamily {
    pub major: u32,
    pub minor: u32,
}

impl PatchFamily {
    /// Parses a strict numeric component: ASCII digits only, no sign, no
    /// leading zero (except the single digit `0` itself), bounded so a
    /// corrupt stored value cannot smuggle in an absurd family.
    fn component(s: &str) -> Option<u32> {
        if s.is_empty() || s.len() > 4 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if s.len() > 1 && s.starts_with('0') {
            return None;
        }
        s.parse().ok()
    }

    fn from_parts(parts: &[&str]) -> Option<Self> {
        Some(Self {
            major: Self::component(parts[0])?,
            minor: Self::component(parts[1])?,
        })
    }

    /// Parses a full Data Dragon version `M.m.p` (exactly three numeric
    /// components). Anything else — `16.24`, `v16.24.1`, a suffix — is not
    /// a live manifest version and yields `None`.
    pub fn parse_version(manifest_version: &str) -> Option<Self> {
        let parts: Vec<&str> = manifest_version.split('.').collect();
        if parts.len() != 3 || Self::component(parts[2]).is_none() {
            return None;
        }
        Self::from_parts(&parts)
    }

    /// Parses a stored family `M.m` (exactly two numeric components), the
    /// shape persisted under `patchSeen_v1`.
    pub fn parse_family(family: &str) -> Option<Self> {
        let parts: Vec<&str> = family.split('.').collect();
        if parts.len() != 2 {
            return None;
        }
        Self::from_parts(&parts)
    }

    /// The persisted/displayed family string, e.g. `16.24`.
    pub fn as_str(&self) -> String {
        format!("{}.{}", self.major, self.minor)
    }
}

impl std::fmt::Display for PatchFamily {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

// Numeric family order: 16.9 < 16.10 (a string compare would invert them).
impl PartialOrd for PatchFamily {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PatchFamily {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor).cmp(&(other.major, other.minor))
    }
}

/// The official leagueoflegends.com display number for a Data Dragon
/// family. This is an explicit, evidence-backed table for the confirmed
/// season only — Data Dragon `16.n` publishes as `26.n` (versions list
/// `16.24.1`, index/article `26.24`). There is deliberately no year
/// arithmetic: a future season is added here only once its mapping is
/// confirmed, and until then the result is `None` (no article is guessed).
pub fn official_display_number(family: PatchFamily) -> Option<(u32, u32)> {
    match family.major {
        16 => Some((26, family.minor)),
        _ => None,
    }
}

/// The one display number a family may be looked up under: the confirmed
/// mapping when there is one, otherwise the candidate `major + 10`
/// (decision D1, option B — e.g. Data Dragon `17.1` is tried as official
/// `27.1`). A candidate is only ever a lookup key: the backend may use
/// it solely when exactly one official index entry matches both the
/// candidate slug and the candidate title number, so nothing unverified
/// is ever shown for a new season.
pub fn candidate_display_number(family: PatchFamily) -> Option<(u32, u32)> {
    match official_display_number(family) {
        Some(display) => Some(display),
        None => family
            .major
            .checked_add(10)
            .map(|major| (major, family.minor)),
    }
}

/// Whether `text` contains `needle` as a standalone number token: the
/// characters before and after the match (if any) are neither ASCII digits
/// nor `.`. This keeps `26.24` from matching inside `126.24`, `26.240`
/// or `26.24.1` while still accepting localized titles such as
/// "League of Legends – Patchnotizen 26.24".
pub fn contains_number_token(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find(needle) {
        let start = from + at;
        let end = start + needle.len();
        let before_ok =
            start == 0 || !(bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.');
        let after_ok = end >= bytes.len() || !(bytes[end].is_ascii_digit() || bytes[end] == b'.');
        if before_ok && after_ok {
            return true;
        }
        from = start + 1;
    }
    false
}

// ---- start waterline -------------------------------------------------------

/// What one fresh, non-stale manifest answer means for the stored
/// waterline. The app persists `Initialise`/`NewPatch` immediately; for
/// every other outcome it writes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartDecision {
    /// No (usable) stored family: adopt the manifest family silently.
    /// Covers first install and repair of a corrupt stored value — neither
    /// shows the "new" badge.
    Initialise,
    /// The manifest family is newer than the stored one: persist it now
    /// and show the badge for this start only.
    NewPatch,
    /// Same family as stored (hotfixes within a family count as same).
    Unchanged,
    /// The manifest family is older than the stored one: keep the stored
    /// waterline, write nothing.
    Regressed,
    /// No usable evidence (stale manifest, malformed version): unknown,
    /// no badge, no write.
    Unknown,
}

/// The outcome of comparing one start manifest answer with the stored
/// waterline. `family` is the manifest family whenever it parsed, even
/// for `Unknown` due to staleness, so callers can log it; only
/// `Initialise`/`NewPatch` may be persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartEvaluation {
    pub decision: StartDecision,
    pub family: Option<PatchFamily>,
}

/// Pure start check. Only a valid three-part numeric manifest version
/// with `manifest_stale == false` counts as evidence; a corrupt stored
/// value is treated like no stored value (adopt silently, no badge).
pub fn evaluate_start(
    stored: Option<&str>,
    manifest_version: &str,
    manifest_stale: bool,
) -> StartEvaluation {
    let family = PatchFamily::parse_version(manifest_version);
    if manifest_stale {
        return StartEvaluation {
            decision: StartDecision::Unknown,
            family,
        };
    }
    let Some(family) = family else {
        return StartEvaluation {
            decision: StartDecision::Unknown,
            family: None,
        };
    };
    let stored_family = stored.and_then(PatchFamily::parse_family);
    let decision = match stored_family {
        None => StartDecision::Initialise,
        Some(stored) if family > stored => StartDecision::NewPatch,
        Some(stored) if family == stored => StartDecision::Unchanged,
        Some(_) => StartDecision::Regressed,
    };
    StartEvaluation {
        decision,
        family: Some(family),
    }
}

// ---- locale ----------------------------------------------------------------

/// A leagueoflegends.com locale the patch tab can serve. The UI languages
/// `en/de/es/ko` map to `en-us/de-de/es-es/ko-kr`; the `fr` easter egg
/// falls back to English (it has no localized patch index in the set the
/// plan verified).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PatchLocale {
    EnUs,
    DeDe,
    EsEs,
    KoKr,
}

impl PatchLocale {
    /// All served locales.
    pub const ALL: [Self; 4] = [Self::EnUs, Self::DeDe, Self::EsEs, Self::KoKr];

    /// From a UI language code (`en`, `de`, `es`, `ko`, easter-egg `fr`)
    /// or a full locale (`en-us`, …). Case-insensitive, surrounding
    /// whitespace ignored. Unknown codes yield `None` — callers must not
    /// invent a locale.
    pub fn from_ui_lang(lang: &str) -> Option<Self> {
        match lang.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "fr" | "fr-fr" => Some(Self::EnUs),
            "de" | "de-de" => Some(Self::DeDe),
            "es" | "es-es" => Some(Self::EsEs),
            "ko" | "ko-kr" => Some(Self::KoKr),
            _ => None,
        }
    }

    /// The URL locale segment, e.g. `de-de`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::EnUs => "en-us",
            Self::DeDe => "de-de",
            Self::EsEs => "es-es",
            Self::KoKr => "ko-kr",
        }
    }

    /// Whether this locale is the English fallback the plan allows when a
    /// localized article is missing.
    pub fn is_english_fallback(&self) -> bool {
        matches!(self, Self::EnUs)
    }

    /// The official patch-notes index path for this locale.
    pub fn index_path(&self) -> String {
        format!("/{}/news/tags/patch-notes/", self.as_str())
    }

    /// The expected article path for a family in this locale, or `None`
    /// when the family's official display number is not confirmed. The
    /// slug uses the official display number (`26-24`), never the Data
    /// Dragon number.
    pub fn article_path(&self, family: PatchFamily) -> Option<String> {
        let (major, minor) = official_display_number(family)?;
        Some(format!(
            "/{}/news/game-updates/league-of-legends-patch-{major}-{minor}-notes",
            self.as_str()
        ))
    }

    /// The expected display number string (`26.24`) for a family.
    pub fn display_number(family: PatchFamily) -> Option<String> {
        official_display_number(family).map(|(m, n)| format!("{m}.{n}"))
    }

    /// The article path under the family's candidate display number
    /// ([`candidate_display_number`]): the confirmed path for `16.n`,
    /// the `major + 10` path for a new season. Callers gate a candidate
    /// behind the exactly-one index match; this only names the path.
    pub fn candidate_article_path(&self, family: PatchFamily) -> Option<String> {
        let (major, minor) = candidate_display_number(family)?;
        Some(format!(
            "/{}/news/game-updates/league-of-legends-patch-{major}-{minor}-notes",
            self.as_str()
        ))
    }

    /// The candidate display number string (`27.1` for family `17.1`).
    pub fn candidate_display(family: PatchFamily) -> Option<String> {
        candidate_display_number(family).map(|(m, n)| format!("{m}.{n}"))
    }
}

impl std::fmt::Display for PatchLocale {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

// ---- typed article model -----------------------------------------------------

/// One ordered block of the official article body. Text only: no HTML, no
/// remote URLs. Images keep their alt text; tables keep cell text; lists
/// keep item text in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PatchBlock {
    Heading {
        /// 1–6, the source heading level.
        level: u8,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor: Option<String>,
        /// The Data Dragon spell image file name (`AkshanE.png`) the
        /// heading's own icon named, validated as `[A-Za-z0-9_]+.png`.
        /// Evidence only, never a URL: the app builds the icon from its
        /// own catalog and shows it only when the champion's catalog
        /// entry lists exactly this file. Cached files written before the
        /// field existed read as `None`.
        #[serde(
            default,
            rename = "abilityFile",
            skip_serializing_if = "Option::is_none"
        )]
        ability_file: Option<String>,
        #[serde(default, rename = "itemId", skip_serializing_if = "Option::is_none")]
        item_id: Option<i64>,
    },
    Paragraph {
        text: String,
    },
    /// One text run of a blockquote, interleaved with its lists and tables.
    Quote {
        text: String,
    },
    List {
        ordered: bool,
        items: Vec<String>,
    },
    Table {
        rows: Vec<Vec<String>>,
        /// Mirrors `rows`: a `<th>` can also label a row among data cells.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        headers: Vec<Vec<bool>>,
    },
    Image {
        /// Alt text only; the remote source is never retained or loaded.
        alt: String,
    },
}

impl PatchBlock {
    /// Headings alone are an article skeleton, not a usable release.
    pub fn has_content(&self) -> bool {
        let visible = |text: &String| !text.trim().is_empty();
        match self {
            Self::Heading { .. } => false,
            Self::List { items, .. } => items.iter().any(visible),
            Self::Table { rows, .. } => rows.iter().flatten().any(visible),
            Self::Paragraph { text } | Self::Quote { text } | Self::Image { alt: text } => {
                visible(text)
            }
        }
    }

    /// The first visible string, not a measure of the whole block.
    pub fn text(&self) -> &str {
        match self {
            PatchBlock::Heading { text, .. }
            | PatchBlock::Paragraph { text }
            | PatchBlock::Quote { text }
            | PatchBlock::Image { alt: text } => text,
            PatchBlock::List { items, .. } => items.first().map(String::as_str).unwrap_or(""),
            PatchBlock::Table { rows, .. } => rows
                .iter()
                .flat_map(|row| row.iter())
                .next()
                .map(String::as_str)
                .unwrap_or(""),
        }
    }
}

/// The changes under one champion heading (`h3.change-title[id^=patch-…]`
/// in the official markup). `slug` is the validated champion-link slug
/// when the heading links to a champion page; `anchor` is the validated
/// heading id. Both are `None` only when the source carried neither, in
/// which case the UI must match on the exact localized `title` alone —
/// never on a substring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    pub title: String,
    pub blocks: Vec<PatchBlock>,
}

/// A fully parsed, validated patch article. `source_path` is the exact
/// official article path the text came from (validated against the index
/// and the article title before this value can exist).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchRelease {
    /// Data Dragon family, e.g. `16.24`.
    pub family: String,
    /// Official display number, e.g. `26.24`.
    pub display: String,
    /// Locale the article text is in, e.g. `de-de`.
    pub locale: String,
    /// Article title as published (contains `display` as a token).
    pub title: String,
    /// Publication instant as published (`2026-12-08T19:00:00.000Z`), when
    /// the article carried a well-formed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Exact official article path, e.g.
    /// `/de-de/news/game-updates/league-of-legends-patch-26-24-notes`.
    pub source_path: String,
    /// Official index path for the locale.
    pub index_path: String,
    /// The complete article body in publication order.
    pub blocks: Vec<PatchBlock>,
    /// Champion sections, in article order. A champion may appear more
    /// than once (e.g. Classic-mode sections use detail headings and are
    /// not grouped here; only `patch-` change-title sections are).
    #[serde(default)]
    pub champion_changes: Vec<ChampionChange>,
}

impl PatchRelease {
    /// Re-derives every identifying field from `family` + `locale` and
    /// checks this release against it. Used to validate disk-cache
    /// entries: a cached file that does not match the family/locale it
    /// was asked for is a miss, never a result.
    pub fn matches(&self, family: PatchFamily, locale: PatchLocale) -> bool {
        // The candidate display covers the confirmed season (16.n → 26.n)
        // and, for a new season, the major+10 number the backend verified
        // against exactly one index entry before storing the release.
        let Some(display) = PatchLocale::candidate_display(family) else {
            return false;
        };
        let Some(article_path) = locale.candidate_article_path(family) else {
            return false;
        };
        self.family == family.as_str()
            && self.display == display
            && self.locale == locale.as_str()
            && self.source_path == article_path
            && self.index_path == locale.index_path()
            && contains_number_token(&self.title, &display)
            && self.blocks.iter().any(PatchBlock::has_content)
    }
}

/// Where a patch-notes answer stands freshness-wise. `Stale` always means
/// "last validated document served because revalidation failed"; a stale
/// answer must never be presented as the current patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CacheStatus {
    /// Fetched and validated during this request.
    Fresh,
    /// Served from disk cache within the revalidation window.
    Cached,
    /// Served from disk cache past the window because revalidation
    /// failed (offline, fetch or parse error).
    Stale,
    /// No document available for this family/locale.
    Unavailable,
}
