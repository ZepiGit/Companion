//! Build recommendations from external statistics providers, fetched live so
//! they match the current patch. Read-only, no Riot API key.
//!
//! Automatic resolver (no user-selected provider). The resolver queries the
//! sources in a sensible order and takes the first complete, fresh,
//! context-compatible result. If a source fails, the next one takes over: a
//! fresh fallback comes before an old stale cache entry. Each source's field
//! coverage is labeled honestly:
//!   opgg        lol-api-champion.op.gg — region and mode as requested
//!   blitz       data.v2.iesdev.com — builds without rank filter, roles per region
//!   deeplol     b2c-api-cdn.deeplol.gg — KR dataset (region:"KR"), lane "Middle"
//!   mobalytics  extwidget.mobalytics.gg widget GQL — global population (region:"GLOBAL"),
//!               exact tier build per rank enum, tier list only as LOW/HIGH aggregate
//!   lolalytics  lolalytics.com SSR — global population (region:"GLOBAL")
//! ProBuilds (probuildstats.com) stays a separate pro population.
//!
//! u.gg and leagueofgraphs.com block non-browser clients through Cloudflare, so
//! they are not implemented.
//!
//! All providers are normalized into one shared JSON:
//! {
//!   provider, patch, position, positions: ["ADC", ...],
//!   provenance: { runePages|spells|skills|starter|boots|core|late:
//!                 { provider, patch, region, tier, queue, stale? } },
//!   context: { position, tier, region, queue, patch },
//!   requestedContext: { position, tier, region, queue },
//!   runePages: [{ runes: [4 primary incl. keystone], secondary: [2],
//!                 shards: [3], pickRate, winRate, games }],
//!   spells:  [{ ids: [2], pickRate, winRate }],
//!   skills:  { priority: ["Q","W","E"], order: ["Q","W",...], winRate, pickRate },
//!   starter: [{ ids, pickRate, winRate }],
//!   boots:   [{ ids, pickRate, winRate }],
//!   core:    [{ ids, pickRate, winRate, games }],
//!   late:    [itemId, ...],
//! }
//! Each section keeps its origin visible. Rates from different populations are
//! never averaged, and foreign regions are never declared as requested.
//! Synergies and counters come separately via fetch_synergies (op.gg primary,
//! the only provider with duo data; on failure the cached Deeplol KR matchups
//! take over, labeled via fallbackSource). Deeplol KR counters also add to
//! the build response, labeled separately. Champion trends are loaded
//! separately too: the public
//! OP.GG trends page embeds its historical series server-side and is normalized
//! here into a small provider-independent contract.

// One file per provider adapter plus the shared pieces (cache, transport,
// normalization, resolver). Offline fixture tests (default `cargo test`, no
// network) sit next to the code they cover and run the pure normalizers against
// hand-trimmed, recorded provider responses, including the regression case of
// an empty deeplol build list, which must not panic. Live network tests are
// `#[ignore]` (`cargo test -- --ignored`) and stay out of the default suite.

mod blitz;
mod cache;
mod deeplol;
mod normalize;
mod opgg;
mod probuilds;
mod resolver;
mod sources;
mod synergies;
mod tier_list;
mod transport;
mod trends;

#[cfg(test)]
pub(crate) mod test_support;

use blitz::*;
use cache::*;
use deeplol::*;
use normalize::*;
use opgg::*;
use resolver::*;
use sources::*;
use transport::*;
use trends::*;

/// The trends rank filter: the requested tier when it is a rank option,
/// otherwise the honest Emerald+ default.
pub(crate) fn trends_tier(tier: Option<&str>) -> &'static str {
    let tier = tier.unwrap_or("emerald").trim().to_ascii_lowercase();
    companion_core::champs_model::RANK_OPTIONS
        .iter()
        .find(|option| option.value == tier)
        .map(|option| option.value)
        .unwrap_or("emerald")
}

/// A champion slug for the trends endpoints: trimmed, lowercased, plain
/// alphanumeric, so it can go into a URL path unchanged.
pub(crate) fn trends_slug(slug: &str) -> anyhow::Result<String> {
    let normalized = slug.trim().to_ascii_lowercase();
    anyhow::ensure!(
        !normalized.is_empty()
            && normalized.len() <= 64
            && normalized
                .chars()
                .all(|character| character.is_ascii_alphanumeric()),
        "ungültiger Champion-Slug"
    );
    Ok(normalized)
}

pub(crate) use blitz::fetch_mayhem_augments;
pub(crate) use cache::now_secs;
pub use cache::RecCache;
pub(crate) use normalize::normalize_region;
pub(crate) use normalize::patch_number;
pub(crate) use normalize::{skill_letter, strip_restricted_outcomes, tier_rank};
pub(crate) use probuilds::fetch_probuilds;
pub use resolver::fetch_recommendations;
pub(crate) use resolver::weak_keyed_lock;
pub use synergies::fetch_synergies;
pub(crate) use synergies::matchups_cached;
pub(crate) use tier_list::fetch_tier_list;
pub(crate) use transport::http;
pub(crate) use transport::provider_body;
pub(crate) use transport::provider_request;
pub use trends::fetch_champion_trends;

#[cfg(test)]
use test_support::assert_rec;
