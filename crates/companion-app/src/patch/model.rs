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

use companion_core::assets_url::{Assets, ChampionAsset};
use companion_core::patch::{ChampionChange, PatchBlock};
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
        return slug_matches(champion, slug);
    }
    let title = change.title.trim();
    !title.is_empty() && (title == champion.name.trim() || title == champion.title.trim())
}

/// Whether an article slug names exactly this catalog champion: equal
/// case-insensitively, or the one Wukong ↔ MonkeyKing alias the article
/// forces (its sections never name the catalog key MonkeyKing).
fn slug_matches(champion: &ChampionAsset, slug: &str) -> bool {
    slug.eq_ignore_ascii_case(&champion.slug)
        || (slug.eq_ignore_ascii_case("wukong") && champion.slug.eq_ignore_ascii_case("MonkeyKing"))
        || (slug.eq_ignore_ascii_case("MonkeyKing") && champion.slug.eq_ignore_ascii_case("wukong"))
}

/// The one catalog champion an article slug names. Zero or several
/// matches are no identity — nothing is guessed.
pub fn champion_for_slug<'a>(
    champs: &'a BTreeMap<i64, ChampionAsset>,
    slug: &str,
) -> Option<(i64, &'a ChampionAsset)> {
    let mut hits = champs
        .iter()
        .filter(|(_, champion)| slug_matches(champion, slug));
    let first = hits.next()?;
    hits.next().is_none().then_some((*first.0, first.1))
}

/// The spell icon of an ability heading: only when the heading's exact
/// image file name is listed by this champion's catalog entry under
/// exactly one ability key. The URL comes from the catalog, never from
/// the article.
pub fn ability_icon(assets: &Assets, champion: &ChampionAsset, file: &str) -> Option<String> {
    let mut keys = champion
        .abilities
        .iter()
        .filter(|(_, listed)| listed.as_str() == file)
        .map(|(key, _)| key);
    let key = keys.next()?;
    if keys.next().is_some() || !matches!(key.as_str(), "Q" | "W" | "E" | "R") {
        return None;
    }
    assets.ability_icon_url_of(champion, key)
}

/// The icon of one block for a known champion: the ability icon of an
/// ability heading (level 4+), nothing for any other block.
pub fn ability_icon_for_block(
    assets: &Assets,
    champion: Option<&ChampionAsset>,
    block: &PatchBlock,
) -> Option<String> {
    match block {
        PatchBlock::Heading {
            level,
            ability_file: Some(file),
            ..
        } if *level >= 4 => ability_icon(assets, champion?, file),
        _ => None,
    }
}

enum NamedAsset {
    Item(i64),
    Spell(i64),
    Rune(i64),
}

/// The article supplies no mode for a name. Even a single Rift row among
/// several identically named variants is not enough to pick one.
fn named_asset(assets: &Assets, text: &str) -> Option<NamedAsset> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let items = assets
        .items
        .iter()
        .flatten()
        .filter(|(_, item)| item.name.trim() == text)
        .map(|(&id, _)| (id > 0).then_some(NamedAsset::Item(id)));
    let spells = assets
        .spells
        .iter()
        .flatten()
        .filter(|(_, spell)| spell.name.trim() == text)
        .map(|(&id, spell)| {
            (id > 0 && !spell.img.trim().is_empty()).then_some(NamedAsset::Spell(id))
        });
    let runes = assets
        .runes
        .iter()
        .flatten()
        .filter(|(_, rune)| rune.name.trim() == text)
        .map(|(&id, rune)| {
            (id > 0 && !rune.icon.trim().is_empty()).then_some(NamedAsset::Rune(id))
        });
    let mut hits = items.chain(spells).chain(runes);
    let hit = hits.next()??;
    if hits.next().is_some()
        || assets
            .champs
            .iter()
            .flatten()
            .any(|(_, champion)| champion.name.trim() == text || champion.title.trim() == text)
    {
        return None;
    }
    Some(hit)
}

/// The exact localized item heading shared by the article and saved builds.
pub fn item_id(assets: &Assets, text: &str) -> Option<i64> {
    match named_asset(assets, text)? {
        NamedAsset::Item(id) => Some(id),
        _ => None,
    }
}

/// Unlike an inventory slot, an article ID must have a catalog image.
pub fn item_icon(assets: &Assets, id: i64) -> Option<String> {
    if id <= 0 {
        return None;
    }
    assets.icon_url(id)
}

fn named_icon(assets: &Assets, section: Option<&str>, text: &str) -> Option<String> {
    match named_asset(assets, text)? {
        NamedAsset::Item(id) if section == Some("patch-items") => item_icon(assets, id),
        NamedAsset::Spell(id) if section == Some("patch-summoner-spells") => {
            assets.spell_icon_url(id)
        }
        NamedAsset::Rune(id) if section == Some("patch-runes") => assets.rune_icon_url(id),
        _ => None,
    }
}

/// One optional icon URL per article block. A validated champion heading
/// owns its ability headings until the next level-1–3 heading. Explicit
/// evidence never falls back to a different identity by name.
pub fn article_icons(
    blocks: &[PatchBlock],
    changes: &[ChampionChange],
    assets: &Assets,
) -> Vec<Option<String>> {
    let mut current = None;
    let mut section = None;
    blocks
        .iter()
        .map(|block| {
            let PatchBlock::Heading {
                level,
                text,
                anchor,
                ability_file,
                item_id,
            } = block
            else {
                return None;
            };
            if *level <= 3 {
                current = None;
            }
            if let Some(id) = item_id {
                return item_icon(assets, *id);
            }
            if *level < 3 {
                section = anchor.as_deref();
                return None;
            }
            if *level == 3 && anchor.is_some() {
                let mut slugs = changes
                    .iter()
                    .filter(|change| change.anchor == *anchor && change.title == *text)
                    .filter_map(|change| change.slug.as_deref());
                if let Some(slug) = slugs.next() {
                    if !slugs.all(|other| other.eq_ignore_ascii_case(slug)) {
                        return None;
                    }
                    if let Some((id, champion)) = assets
                        .champs
                        .as_ref()
                        .and_then(|champs| champion_for_slug(champs, slug))
                    {
                        current = Some(champion);
                        return assets.champ_icon_url(id);
                    }
                    return None;
                }
            }
            if current.is_some() || ability_file.is_some() {
                return ability_icon_for_block(assets, current, block);
            }
            named_icon(assets, section, text)
        })
        .collect()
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

    fn heading(level: u8, text: &str, anchor: Option<&str>, file: Option<&str>) -> PatchBlock {
        PatchBlock::Heading {
            level,
            text: text.to_owned(),
            anchor: anchor.map(str::to_owned),
            ability_file: file.map(str::to_owned),
            item_id: None,
        }
    }

    fn catalog_assets() -> Assets {
        use companion_core::assets_url::{parse_item_db, StaticMeta};
        use serde_json::json;

        let items = parse_item_db(&json!({
            "3031": {"name": "Klinge der Unendlichkeit", "image": "3031.png", "assetVersion": "16.23.1"},
            "1036": {"name": "Langschwert", "image": "1036.png", "sr": true},
            "771036": {"name": "Langschwert", "image": "771036.png"},
            "1001": {"name": "Gleich", "image": "1001.png"}
        }))
        .expect("item rows");
        let meta = StaticMeta::from_value(&json!({
            "version": "16.24.1",
            "champions": {},
            "spells": {
                "4": {"name": "Blitz", "img": "SummonerFlash.png"},
                "1": {"name": "Gleich", "img": "Cleanse.png"}
            },
            "runes": {
                "8010": {"name": "Eroberer", "icon": "perk-images/Styles/Precision/Conqueror/Conqueror.png"},
                "8001": {"name": "Doppelt", "icon": "a.png"},
                "8002": {"name": "Doppelt", "icon": "b.png"}
            }
        }))
        .expect("localized meta");
        Assets::from_catalogs(Some(items), Some(meta))
    }

    #[test]
    fn localized_headings_use_catalog_images_and_not_article_text_as_paths() {
        let assets = catalog_assets();
        let blocks = [
            heading(2, "Items", Some("patch-items"), None),
            heading(3, "Klinge der Unendlichkeit", None, None),
            heading(2, "Zauber", Some("patch-summoner-spells"), None),
            heading(3, "Blitz", None, None),
            heading(2, "Runen", Some("patch-runes"), None),
            heading(4, "Eroberer", None, None),
            heading(3, "Blitz", None, None),
            PatchBlock::Paragraph {
                text: "Blitz".into(),
            },
            heading(3, "Blitz geändert", None, None),
            heading(3, "blitz", None, None),
            heading(3, "SummonerFlash.png", None, None),
            heading(3, "https://example.com/3031.png", None, None),
        ];
        let all = article_icons(&blocks, &[], &assets);
        let icons = [&all[1], &all[3], &all[5]];
        assert_eq!(item_id(&assets, "Klinge der Unendlichkeit"), Some(3031));
        assert_eq!(item_id(&assets, "Klinge"), None);
        assert_eq!(
            icons[0].as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.23.1/img/item/3031.png")
        );
        assert_eq!(
            icons[1].as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/spell/SummonerFlash.png")
        );
        assert_eq!(
            icons[2].as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/img/perk-images/Styles/Precision/Conqueror/Conqueror.png")
        );
        assert!(all[6..].iter().all(Option::is_none));
    }

    #[test]
    fn only_a_catalogued_item_id_can_disambiguate_mode_variants() {
        let assets = catalog_assets();
        let by_id = |id, text: &str| PatchBlock::Heading {
            level: 3,
            text: text.into(),
            anchor: None,
            ability_file: None,
            item_id: Some(id),
        };
        let blocks = [
            heading(3, "Langschwert", None, None),
            heading(3, "Gleich", None, None),
            heading(3, "Doppelt", None, None),
            by_id(9999, "Blitz"),
            by_id(771036, "Langschwert"),
        ];
        assert_eq!(item_id(&assets, "Langschwert"), None);
        assert_eq!(item_id(&assets, "Gleich"), None);
        let icons = article_icons(&blocks, &[], &assets);
        assert!(icons[..4].iter().all(Option::is_none));
        assert_eq!(
            icons[4].as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/item/771036.png")
        );
    }

    fn icon_assets(champion: ChampionAsset) -> Assets {
        Assets::from_catalogs(
            None,
            Some(companion_core::assets_url::StaticMeta {
                version: "16.24.1".into(),
                champions: BTreeMap::from([(266, champion)]),
                ..Default::default()
            }),
        )
    }

    #[test]
    fn icons_need_the_exact_slug_and_a_catalog_listed_ability_file() {
        let mut aatrox = asset("Aatrox", "Aatrox", "");
        aatrox.abilities.insert("E".into(), "AatroxE.png".into());
        let assets = icon_assets(aatrox);
        let sections = vec![ChampionChange {
            slug: Some("aatrox".into()),
            anchor: Some("patch-aatrox".into()),
            title: "Aatrox".into(),
            blocks: Vec::new(),
        }];
        let blocks = vec![
            heading(3, "Aatrox", Some("patch-aatrox"), None),
            heading(4, "E", None, Some("AatroxE.png")),
            // The file is not in the catalog entry: no icon, no guess.
            heading(4, "Q", None, Some("AatroxQ.png")),
            // A heading that is no validated section ends the context.
            heading(3, "Aatrox", Some("patch-other"), None),
            heading(4, "E", None, Some("AatroxE.png")),
        ];
        let icons = article_icons(&blocks, &sections, &assets);
        assert_eq!(
            icons[0].as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/champion/Aatrox.png")
        );
        assert_eq!(
            icons[1].as_deref(),
            Some("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/spell/AatroxE.png")
        );
        assert_eq!(icons[2], None);
        assert_eq!(icons[3], None);
        assert_eq!(icons[4], None);
    }

    #[test]
    fn ability_headings_never_fall_back_to_named_icons() {
        let mut assets = catalog_assets();
        let mut champion = asset("Ahri", "Ahri", "");
        champion.abilities = BTreeMap::from([
            ("Q".into(), "Shared.png".into()),
            ("W".into(), "Shared.png".into()),
            ("E".into(), "AhriE.png".into()),
        ]);
        assets.champs = Some(BTreeMap::from([(103, champion)]));
        let mut section = change(Some("ahri"), "Ahri");
        section.anchor = Some("patch-ahri".into());
        let blocks = [
            heading(3, "Ahri", Some("patch-ahri"), None),
            heading(4, "Blitz", None, Some("Shared.png")),
            heading(4, "Blitz", None, None),
            heading(3, "Blitz", None, None),
            heading(4, "Eroberer", None, Some("AhriE.png")),
        ];
        let icons = article_icons(&blocks, &[section], &assets);
        assert_eq!(icons[0], assets.champ_icon_url(103));
        assert_eq!(icons[1], None);
        assert_eq!(icons[2], None);
        assert_eq!(icons[3], None);
        assert_eq!(icons[4], None);
    }

    #[test]
    fn a_title_only_section_gets_no_champion_icon() {
        let assets = icon_assets(asset("Aatrox", "Aatrox", ""));
        let sections = vec![ChampionChange {
            slug: None,
            anchor: Some("patch-aatrox".into()),
            title: "Aatrox".into(),
            blocks: Vec::new(),
        }];
        let icons = article_icons(
            &[heading(3, "Aatrox", Some("patch-aatrox"), None)],
            &sections,
            &assets,
        );
        assert_eq!(icons, [None]);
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
