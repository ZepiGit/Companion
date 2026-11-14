//! The runes of a match: the normalized rune contract, the preview of a match
//! row, the board of the detail panel and the compact strip of a player
//! (`normalizeRunes`, `matchRunesPreview`, `mdRuneBoardV2`,
//! `mdPlayerDetailStrip` of ui/profile-view.js).
//!
//! The board is the compact one: every option the player chose, plus the
//! three rows of stat shards. The old UI draws the full runes-reforged tree
//! (all options of every slot, the chosen ones lit) when the catalog carries
//! it, and falls back to this compact form without. The old UI gets
//! `LolData.runeTrees` by fetching `runesReforged.json` from the CDN itself
//! (`loadMeta`, ui/shared.js:507). The backend downloads the same file for
//! `get_static_meta` but flattens it into the rune index (`parse_meta`,
//! static_data.rs), so no existing response carries the trees or the slots:
//! the full board has no data to draw from until the catalog keeps them. The
//! golden `board-tree-full` records what the old UI draws with trees, and
//! `the_full_rune_board_needs_trees_the_catalog_does_not_carry` pins the gap.

use serde_json::Value;

use super::{js_to_number, rune_icon, rune_name, shard_label, shard_name, Icon, SHARD_ROWS};
use crate::assets_url::Assets;

/// The one internal form of the two rune contracts: the full form
/// (keystone, primary, secondary, shards, both styles) and the compact legacy
/// form of older sources (`primaryStyle`, `subStyle`, `perks`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Runes {
    pub keystone: Option<i64>,
    pub primary: Vec<i64>,
    pub secondary: Vec<i64>,
    pub shards: Vec<i64>,
    pub primary_style: Option<i64>,
    pub secondary_style: Option<i64>,
}

fn is_shard(id: i64) -> bool {
    (5000..6000).contains(&id)
}

/// A JSON list as the positive integers it holds (`arr` of the JS); a
/// non-list is empty.
fn id_list(value: Option<&Value>) -> Vec<i64> {
    match value {
        Some(Value::Array(entries)) => entries
            .iter()
            .map(js_to_number)
            .filter(|number| number.fract() == 0.0 && *number > 0.0 && number.is_finite())
            .map(|number| number as i64)
            .collect(),
        _ => Vec::new(),
    }
}

/// `Number(value) || null`: zero and NaN read as unknown.
fn style_of(value: Option<&Value>) -> Option<i64> {
    let number = js_to_number(value?);
    (number != 0.0 && number.is_finite() && number.fract() == 0.0).then_some(number as i64)
}

/// `normalizeRunes`: `None` for no runes at all.
pub fn normalize_runes(runes: Option<&Value>) -> Option<Runes> {
    let runes = runes?.as_object()?;
    let mut primary = id_list(runes.get("primary"));
    let mut secondary = id_list(runes.get("secondary"));
    let shards: Vec<i64> = id_list(runes.get("shards"))
        .into_iter()
        .filter(|id| is_shard(*id))
        .collect();
    let mut keystone = style_of(runes.get("keystone")).or_else(|| primary.first().copied());
    if primary.is_empty() {
        if let Some(Value::Array(_)) = runes.get("perks") {
            // Legacy: perks = [keystone, 3 primary, 2 secondary], split by
            // position as in the backend.
            let perks: Vec<i64> = id_list(runes.get("perks"))
                .into_iter()
                .filter(|id| !is_shard(*id))
                .collect();
            keystone = perks.first().copied();
            primary.extend(perks.iter().take(4));
            secondary.extend(perks.iter().skip(4).take(2));
        }
    }
    if keystone.is_none() && primary.is_empty() && secondary.is_empty() && shards.is_empty() {
        return None;
    }
    Some(Runes {
        keystone,
        primary,
        secondary,
        shards,
        primary_style: style_of(runes.get("primaryStyle")),
        secondary_style: style_of(runes.get("secondaryStyle"))
            .or_else(|| style_of(runes.get("subStyle"))),
    })
}

/// One mini icon of the preview next to the keystone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mini {
    /// A primary or secondary rune.
    Rune {
        icon: Icon,
        secondary: bool,
    },
    /// The gap between the primary and the secondary runes.
    Separator,
    Shard(Icon),
}

/// The rune preview of a match row: the keystone with its name, the minis,
/// and the tooltip that names every rune.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunesPreview {
    pub keystone: Icon,
    pub name: Option<String>,
    pub minis: Vec<Mini>,
    pub title: Option<String>,
}

/// `matchRunesPreview`: `None` without a resolved keystone icon (the catalog
/// is not loaded or does not know the rune), so the row shows spells and
/// items only.
pub fn runes_preview(runes: Option<&Value>, assets: &Assets) -> Option<RunesPreview> {
    let runes = normalize_runes(runes)?;
    let keystone = runes.keystone?;
    let key_icon = rune_icon(assets, keystone);
    key_icon.url.as_ref()?;
    let key_name = rune_name(assets, keystone);
    let mut names: Vec<String> = key_name.map(str::to_owned).into_iter().collect();
    let mut minis = Vec::new();
    for id in runes.primary.iter().skip(1).take(3) {
        let icon = rune_icon(assets, *id);
        if icon.url.is_none() {
            continue;
        }
        names.extend(rune_name(assets, *id).map(str::to_owned));
        minis.push(Mini::Rune {
            icon,
            secondary: false,
        });
    }
    if !runes.secondary.is_empty() {
        minis.push(Mini::Separator);
        for id in runes.secondary.iter().take(2) {
            let icon = rune_icon(assets, *id);
            if icon.url.is_none() {
                continue;
            }
            names.extend(rune_name(assets, *id).map(str::to_owned));
            minis.push(Mini::Rune {
                icon,
                secondary: true,
            });
        }
    }
    for id in runes.shards.iter().take(3) {
        let label = shard_label(*id);
        names.push(label.clone());
        minis.push(Mini::Shard(Icon {
            url: assets.rune_shard_icon_url(*id),
            title: label,
        }));
    }
    Some(RunesPreview {
        keystone: key_icon,
        name: key_name.map(str::to_owned),
        minis,
        title: (!names.is_empty()).then(|| names.join(" \u{b7} ")),
    })
}

/// One option of the rune board: its icon (a text dot while a shard has no
/// icon), and whether the player chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardOption {
    /// The image class: `md-ks`, `md-well` or `md-shard`.
    pub class: &'static str,
    pub icon: Icon,
    pub on: bool,
    /// A shard without an icon URL shows its label as text instead.
    pub dot: bool,
}

/// One line of the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardLine {
    /// `md-rune-rowline keys|wells`.
    Row {
        keystone_row: bool,
        options: Vec<BoardOption>,
    },
    /// `md-rune-shards`: the three rows of stat shard options.
    Shards(Vec<Vec<BoardOption>>),
}

/// The board of the detail panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// The accessible summary: the rune names, then the shard names.
    pub aria: String,
    /// The primary column, then the secondary one; a column without lines
    /// is not drawn.
    pub columns: Vec<Vec<BoardLine>>,
}

fn chosen(assets: &Assets, id: i64, class: &'static str) -> BoardOption {
    BoardOption {
        class,
        icon: rune_icon(assets, id),
        on: true,
        dot: false,
    }
}

/// `mdRuneBoardV2` without tree metadata: `None` without a keystone, a
/// primary or a secondary rune.
pub fn rune_board(
    runes: Option<&Value>,
    assets: &Assets,
    t: &dyn Fn(&str) -> String,
) -> Option<Board> {
    let runes = normalize_runes(runes)?;
    if runes.keystone.is_none() && runes.primary.is_empty() && runes.secondary.is_empty() {
        return None;
    }
    let names: Vec<&str> = runes
        .keystone
        .iter()
        .chain(runes.primary.iter().skip(1))
        .chain(runes.secondary.iter())
        .filter_map(|id| rune_name(assets, *id))
        .collect();
    let shard_names: Vec<&str> = runes
        .shards
        .iter()
        .filter_map(|id| shard_name(*id))
        .collect();
    let aria = format!(
        "{}: {}{}",
        t("profile.match.runes"),
        if names.is_empty() {
            "\u{2013}".to_owned()
        } else {
            names.join(" \u{b7} ")
        },
        if shard_names.is_empty() {
            String::new()
        } else {
            format!(" \u{b7} {}", shard_names.join(", "))
        }
    );

    let mut primary = Vec::new();
    if let Some(keystone) = runes.keystone {
        primary.push(BoardLine::Row {
            keystone_row: true,
            options: vec![chosen(assets, keystone, "md-ks")],
        });
    }
    if runes.primary.len() > 1 {
        primary.push(BoardLine::Row {
            keystone_row: false,
            options: runes.primary[1..]
                .iter()
                .map(|id| chosen(assets, *id, "md-well"))
                .collect(),
        });
    }
    let mut secondary = Vec::new();
    if !runes.secondary.is_empty() {
        secondary.push(BoardLine::Row {
            keystone_row: false,
            options: runes
                .secondary
                .iter()
                .map(|id| chosen(assets, *id, "md-well"))
                .collect(),
        });
    }
    // The stat shards: every option of each row, the chosen one lit.
    if !runes.shards.is_empty() {
        let rows: Vec<Vec<BoardOption>> = SHARD_ROWS
            .iter()
            .enumerate()
            .map(|(row_index, row)| {
                row.iter()
                    .map(|id| {
                        let url = assets.rune_shard_icon_url(*id);
                        BoardOption {
                            class: "md-shard",
                            dot: url.is_none(),
                            icon: Icon {
                                url,
                                title: shard_label(*id),
                            },
                            on: runes.shards.get(row_index) == Some(id),
                        }
                    })
                    .collect()
            })
            .collect();
        secondary.push(BoardLine::Shards(rows));
    }
    let columns: Vec<Vec<BoardLine>> = [primary, secondary]
        .into_iter()
        .filter(|column| !column.is_empty())
        .collect();
    (!columns.is_empty()).then_some(Board { aria, columns })
}

/// One element of a player's compact rune strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripItem {
    Keystone(Icon),
    Rune(Icon),
    Separator,
    Shard(Icon),
    /// A note instead of icons: the translation key of its text.
    Missing(&'static str),
}

/// `mdPlayerDetailStrip`: the keystone, the remaining runes and the shards of
/// one player; a note says what is missing.
pub fn detail_strip(
    runes_applicable: bool,
    runes: Option<&Value>,
    assets: &Assets,
) -> Vec<StripItem> {
    let runes = runes_applicable.then(|| normalize_runes(runes)).flatten();
    let mut strip = Vec::new();
    if let Some(runes) = &runes {
        if let Some(keystone) = runes.keystone {
            let icon = rune_icon(assets, keystone);
            if icon.url.is_some() {
                strip.push(StripItem::Keystone(icon));
            }
            for id in runes.primary.iter().skip(1).chain(runes.secondary.iter()) {
                let icon = rune_icon(assets, *id);
                if icon.url.is_some() {
                    strip.push(StripItem::Rune(icon));
                }
            }
            if !runes.shards.is_empty() {
                strip.push(StripItem::Separator);
                for id in runes.shards.iter().take(3) {
                    if let Some(url) = assets.rune_shard_icon_url(*id) {
                        strip.push(StripItem::Shard(Icon {
                            url: Some(url),
                            title: shard_label(*id),
                        }));
                    }
                }
            }
        }
    }
    if runes_applicable && runes.is_none() {
        strip.insert(0, StripItem::Missing("profile.match.runesMissing"));
    }
    if strip.is_empty() {
        strip.push(StripItem::Missing("profile.match.noDetail"));
    }
    strip
}
