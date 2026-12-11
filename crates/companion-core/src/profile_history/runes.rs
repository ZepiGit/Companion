//! The runes of a match: the normalized rune contract, the preview of a match
//! row, the board of the detail panel and the compact strip of a player
//! (`normalizeRunes`, `matchRunesPreview`, `mdRuneBoardV2`,
//! `mdPlayerDetailStrip` of ui/profile-view.js).
//!
//! The board is the full runes-reforged board (all options of every slot, the
//! chosen ones lit) when the catalog carries the trees, and the compact one
//! (only the options the player chose) without; both end with the three rows
//! of stat shards. The catalog gets the trees from `get_static_meta`
//! (`LolData.runeTrees`, ui/shared.js `loadMeta`). The board is built from the
//! `Assets` it is given, so a catalog that gains its trees later changes no
//! board that was already built.

use serde_json::Value;

use super::{
    js_to_number, rune_icon, rune_name, shard_key, shard_label, Icon, SHARD_ROWS, UNKNOWN,
};
use crate::assets_url::Assets;
use crate::rune_trees::{RuneOption, RuneSlot, RuneTree};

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
/// items only. `t` names the stat shards.
pub fn runes_preview(
    runes: Option<&Value>,
    assets: &Assets,
    t: &dyn Fn(&str) -> String,
) -> Option<RunesPreview> {
    let runes = normalize_runes(runes)?;
    let keystone = runes.keystone?;
    let key_icon = rune_icon(assets, keystone);
    key_icon.url.as_ref()?;
    let key_name = rune_name(assets, keystone);
    let mut names: Vec<String> = key_name.map(str::to_owned).into_iter().collect();
    let mut minis = Vec::new();
    // One mini per resolved rune; unresolved ones leave names and minis alike.
    fn push_runes(
        assets: &Assets,
        ids: impl Iterator<Item = i64>,
        secondary: bool,
        names: &mut Vec<String>,
        minis: &mut Vec<Mini>,
    ) {
        for id in ids {
            let icon = rune_icon(assets, id);
            if icon.url.is_none() {
                continue;
            }
            names.extend(rune_name(assets, id).map(str::to_owned));
            minis.push(Mini::Rune { icon, secondary });
        }
    }
    push_runes(
        assets,
        runes.primary.iter().skip(1).take(3).copied(),
        false,
        &mut names,
        &mut minis,
    );
    if !runes.secondary.is_empty() {
        minis.push(Mini::Separator);
        push_runes(
            assets,
            runes.secondary.iter().take(2).copied(),
            true,
            &mut names,
            &mut minis,
        );
    }
    for id in runes.shards.iter().take(3) {
        let label = shard_label(*id, t);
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
    /// `md-rune-rowline trees`: the tree selector of the full board, one bare
    /// image per tree (class `md-tree`), the tree of the player lit.
    Trees(Vec<BoardOption>),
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

/// `rowline("keys"|"wells")` of one tree slot: every option of the slot, the
/// chosen ones lit.
fn slot_row(
    assets: &Assets,
    slot: &RuneSlot,
    keystone_row: bool,
    is_on: impl Fn(&RuneOption) -> bool,
) -> BoardLine {
    BoardLine::Row {
        keystone_row,
        options: slot
            .runes()
            .iter()
            .map(|option| BoardOption {
                class: if keystone_row { "md-ks" } else { "md-well" },
                icon: option_icon(assets, option),
                on: is_on(option),
                dot: false,
            })
            .collect(),
    }
}

/// `LolData.runeIconUrl(opt.id)` and the name the catalog gives that rune; a
/// rune the document gives no number has neither.
fn option_icon(assets: &Assets, option: &RuneOption) -> Icon {
    option.id.get().map_or_else(
        || Icon {
            url: None,
            title: String::new(),
        },
        |id| rune_icon(assets, id),
    )
}

/// The tree selector: one bare image per tree, lit when it is `lit`. The
/// image title is the name the tree document gives it, not the catalog's.
fn tree_row<'a>(
    assets: &Assets,
    trees: impl Iterator<Item = &'a RuneTree>,
    lit: Option<i64>,
) -> BoardLine {
    BoardLine::Trees(
        trees
            .map(|tree| BoardOption {
                class: "md-tree",
                icon: Icon {
                    url: tree.id.get().and_then(|id| assets.rune_icon_url(id)),
                    title: tree.name.as_str().unwrap_or_default().to_owned(),
                },
                on: tree.is(lit),
                dot: false,
            })
            .collect(),
    )
}

/// The primary and the secondary column of the full board, or `None` when the
/// catalog has no trees, or neither of the player's two trees is among them
/// (`trees.length && (primTree || secTree)`): then the compact board is
/// drawn.
///
/// The primary column holds the tree selector, then every slot of the
/// primary tree. The secondary column holds the selector without the primary
/// tree and the slots of the secondary tree after its keystone row. A tree the
/// document does not have falls back to the chosen runes of that column.
fn tree_columns(runes: &Runes, assets: &Assets) -> Option<(Vec<BoardLine>, Vec<BoardLine>)> {
    let trees = assets.rune_trees.as_deref().unwrap_or_default();
    let tree_of = |id: Option<i64>| id.and_then(|id| assets.runes.as_ref()?.get(&id)?.tree);
    let primary_id = runes.primary_style.or_else(|| tree_of(runes.keystone));
    let secondary_id = runes
        .secondary_style
        .or_else(|| tree_of(runes.secondary.first().copied()));
    let primary_tree = trees.iter().find(|tree| tree.is(primary_id));
    let secondary_tree = trees.iter().find(|tree| tree.is(secondary_id));
    if trees.is_empty() || (primary_tree.is_none() && secondary_tree.is_none()) {
        return None;
    }

    let mut primary = vec![tree_row(assets, trees.iter(), primary_id)];
    if let Some(tree) = primary_tree {
        for (index, slot) in tree.slots().iter().enumerate() {
            primary.push(slot_row(assets, slot, index == 0, |option| {
                if index == 0 {
                    option.is(runes.keystone)
                } else {
                    option.is_in(&runes.primary)
                }
            }));
        }
    } else if let Some(keystone) = runes.keystone {
        primary.push(BoardLine::Row {
            keystone_row: true,
            options: vec![chosen(assets, keystone, "md-ks")],
        });
    }

    let mut secondary = vec![tree_row(
        assets,
        trees.iter().filter(|tree| !tree.is(primary_id)),
        secondary_id,
    )];
    if let Some(tree) = secondary_tree {
        for slot in tree.slots().iter().skip(1) {
            secondary.push(slot_row(assets, slot, false, |option| {
                option.is_in(&runes.secondary)
            }));
        }
    } else if !runes.secondary.is_empty() {
        secondary.push(chosen_row(assets, &runes.secondary));
    }
    Some((primary, secondary))
}

/// The one well row of chosen runes.
fn chosen_row(assets: &Assets, ids: &[i64]) -> BoardLine {
    BoardLine::Row {
        keystone_row: false,
        options: ids
            .iter()
            .map(|id| chosen(assets, *id, "md-well"))
            .collect(),
    }
}

/// The columns of the compact board: the chosen runes only.
fn compact_columns(runes: &Runes, assets: &Assets) -> (Vec<BoardLine>, Vec<BoardLine>) {
    let mut primary = Vec::new();
    if let Some(keystone) = runes.keystone {
        primary.push(BoardLine::Row {
            keystone_row: true,
            options: vec![chosen(assets, keystone, "md-ks")],
        });
    }
    if runes.primary.len() > 1 {
        primary.push(chosen_row(assets, &runes.primary[1..]));
    }
    let mut secondary = Vec::new();
    if !runes.secondary.is_empty() {
        secondary.push(chosen_row(assets, &runes.secondary));
    }
    (primary, secondary)
}

/// `mdRuneBoardV2`: `None` without a keystone, a primary or a secondary rune.
/// With the trees of the catalog it is the full board (every option of every
/// slot, the chosen ones lit); without them the compact one (the chosen runes
/// only). Both end with the three rows of stat shards.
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
    let shard_names: Vec<String> = runes
        .shards
        .iter()
        .filter_map(|id| shard_key(*id))
        .map(t)
        .collect();
    let aria = format!(
        "{}: {}{}",
        t("profile.match.runes"),
        if names.is_empty() {
            UNKNOWN.to_owned()
        } else {
            names.join(" \u{b7} ")
        },
        if shard_names.is_empty() {
            String::new()
        } else {
            format!(" \u{b7} {}", shard_names.join(", "))
        }
    );

    let (primary, mut secondary) =
        tree_columns(&runes, assets).unwrap_or_else(|| compact_columns(&runes, assets));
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
                                title: shard_label(*id, t),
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
/// one player, the shards named with `t`; a note says what is missing.
pub fn detail_strip(
    runes_applicable: bool,
    runes: Option<&Value>,
    assets: &Assets,
    t: &dyn Fn(&str) -> String,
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
                            title: shard_label(*id, t),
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
