//! The personal block of the patch tab (feature 06), computed: the
//! caller's most-played champions over all queues (from the local match
//! history of the stored own account, via
//! `champion_summary_from_matches`) joined with the champion sections
//! of the official article.
//!
//! Matching is exact only: when a section carries a slug, it decides —
//! it must equal the catalog slug (case-insensitive — the article links
//! carry lowercase slugs like `akshan`, the catalog keys `MonkeyKing`).
//! Only a section without a slug may match on its heading title equalling
//! the catalog name/title exactly.
//! The one alias the official article forces is Wukong: the heading
//! slug/title say `wukong`, the catalog key is `MonkeyKing`. Substring
//! matching never happens.

use std::collections::BTreeMap;

use companion_core::assets_url::ChampionAsset;
use companion_core::patch::ChampionChange;
use companion_core::profile::ChampionSummary;

/// One most-played champion with the article sections that change it.
#[derive(Debug, Clone, PartialEq)]
pub struct TopChampionHit {
    pub champion_id: i64,
    /// The catalog name, or `#<id>` while no catalog knows the champion.
    pub name: String,
    pub games: i64,
    /// The champion's sections, in article order.
    pub changes: Vec<ChampionChange>,
}

/// Whether one article section is exactly this champion's. When the
/// section carries a slug, the slug alone decides (with the Wukong ↔
/// MonkeyKing alias) — a heading title that merely looks right never
/// overrides a mismatched slug. Title matching applies only to sections
/// without a slug.
pub fn section_matches(champion: &ChampionAsset, change: &ChampionChange) -> bool {
    if let Some(slug) = change.slug.as_deref() {
        if slug.eq_ignore_ascii_case(&champion.slug) {
            return true;
        }
        // The article's Wukong sections never name the catalog key
        // MonkeyKing; the pairing is by the champion's public name.
        return (slug.eq_ignore_ascii_case("wukong")
            && champion.slug.eq_ignore_ascii_case("MonkeyKing"))
            || (slug.eq_ignore_ascii_case("MonkeyKing")
                && champion.slug.eq_ignore_ascii_case("wukong"));
    }
    let title = change.title.trim();
    !title.is_empty() && (title == champion.name.trim() || title == champion.title.trim())
}

/// The top summaries (already ranked by
/// `champion_summary_from_matches`, capped here at five positive ids)
/// with their article sections. Champions without a catalog row keep
/// their rank slot with no sections — the catalog, not the article,
/// decides identity.
pub fn top_champion_hits(
    summaries: &[ChampionSummary],
    champs: Option<&BTreeMap<i64, ChampionAsset>>,
    changes: &[ChampionChange],
) -> Vec<TopChampionHit> {
    summaries
        .iter()
        .filter(|summary| summary.champion_id > 0)
        .take(5)
        .map(|summary| {
            let asset = champs.and_then(|champs| champs.get(&summary.champion_id));
            let matched: Vec<ChampionChange> = match asset {
                Some(asset) => changes
                    .iter()
                    .filter(|change| {
                        section_matches(asset, change)
                            && (change.slug.is_some()
                                || champs.is_some_and(|catalog| {
                                    !catalog.iter().any(|(id, other)| {
                                        *id != summary.champion_id && section_matches(other, change)
                                    })
                                }))
                    })
                    .cloned()
                    .collect(),
                None => Vec::new(),
            };
            TopChampionHit {
                champion_id: summary.champion_id,
                name: asset.map_or_else(
                    || format!("#{}", summary.champion_id),
                    |asset| asset.name.clone(),
                ),
                games: summary.games,
                changes: matched,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::patch::PatchBlock;

    fn asset(slug: &str, name: &str, title: &str) -> ChampionAsset {
        ChampionAsset {
            slug: slug.to_owned(),
            name: name.to_owned(),
            title: title.to_owned(),
            abilities: BTreeMap::new(),
        }
    }

    fn change(slug: Option<&str>, title: &str) -> ChampionChange {
        ChampionChange {
            slug: slug.map(str::to_owned),
            anchor: None,
            title: title.to_owned(),
            blocks: vec![PatchBlock::Paragraph {
                text: "Arbeit".to_owned(),
            }],
        }
    }

    fn summary(champion_id: i64, games: i64) -> ChampionSummary {
        ChampionSummary {
            champion_id,
            games,
            wins: None,
            result_games: 0,
            kda_games: 0,
            k: 0.0,
            d: 0.0,
            a: 0.0,
            kda: None,
        }
    }

    #[test]
    fn an_exact_slug_matches_case_insensitively() {
        let wukong_asset = asset("MonkeyKing", "Wukong", "The Monkey King");
        // The catalog name is the title the German article prints.
        assert!(section_matches(
            &wukong_asset,
            &change(Some("monkeyking"), "Wukong")
        ));
        let ahri = asset("Ahri", "Ahri", "the Nine-Tailed Fox");
        assert!(section_matches(&ahri, &change(Some("ahri"), "Ahri")));
        assert!(!section_matches(&ahri, &change(Some("ahris"), "Ahri")));
    }

    #[test]
    fn wukong_is_the_monkeyking_alias() {
        let wukong_asset = asset("MonkeyKing", "Wukong", "The Monkey King");
        // Article slug wukong, catalog key MonkeyKing: the pairing the
        // official article (id="patch-wukong") forces.
        assert!(section_matches(
            &wukong_asset,
            &change(Some("wukong"), "Wukong")
        ));
        assert!(section_matches(
            &wukong_asset,
            &change(Some("Wukong"), "irrelevant")
        ));
    }

    #[test]
    fn an_exact_title_matches_but_a_substring_never_does() {
        let asset = asset("MonkeyKing", "Wukong", "The Monkey King");
        assert!(section_matches(&asset, &change(None, "Wukong")));
        assert!(section_matches(&asset, &change(None, "The Monkey King")));
        assert!(!section_matches(&asset, &change(None, "Wuk")));
        assert!(!section_matches(&asset, &change(None, "Wukong Prime")));
        assert!(!section_matches(&asset, &change(None, "wukong")));
    }

    #[test]
    fn a_title_only_section_must_identify_one_catalog_entry() {
        let champs = BTreeMap::from([
            (1, asset("One", "Allein", "Gleich")),
            (2, asset("Two", "Gleich", "Gleich")),
        ]);
        let sections = [
            change(None, "Allein"),
            change(None, "Gleich"),
            change(None, "allein"),
        ];
        let hits = top_champion_hits(&[summary(1, 4), summary(2, 1)], Some(&champs), &sections);
        assert_eq!(hits[0].changes, sections[..1]);
        assert!(hits[1].changes.is_empty());
    }

    #[test]
    fn hits_keep_rank_article_order_and_the_five_cap() {
        let mut champs = BTreeMap::new();
        champs.insert(62, asset("MonkeyKing", "Wukong", "The Monkey King"));
        champs.insert(103, asset("Ahri", "Ahri", "the Nine-Tailed Fox"));
        let sections = vec![
            change(Some("ahri"), "Ahri"),
            change(Some("wukong"), "Wukong"),
            change(Some("ahri"), "Ahri"),
        ];
        let summaries: Vec<ChampionSummary> = (0..7)
            .map(|i| summary(1000 + i, 10 - i))
            .chain([summary(103, 2), summary(62, 1)])
            .collect();
        let hits = top_champion_hits(&summaries, Some(&champs), &sections);
        // The cap cuts by rank: the first five summaries win their slots
        // (unknown to the catalog, hence unnamed and changeless), and
        // Ahri/Wukong behind them do not appear.
        assert_eq!(hits.len(), 5);
        assert_eq!(hits[0].name, "#1000");
        assert!(hits[0].changes.is_empty());

        let hits = top_champion_hits(
            &[
                summary(62, 9),
                summary(103, 8),
                summary(-1, 7),
                summary(0, 6),
            ],
            Some(&champs),
            &sections,
        );
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].name, "Wukong");
        assert_eq!(hits[0].changes.len(), 1);
        assert_eq!(
            hits[1].changes.len(),
            2,
            "both Ahri sections, article order"
        );
        assert_eq!(hits[1].games, 8);
    }
}
