//! The rune pages of a recommendation (`renderRunesInto`, `runePageTab`,
//! `buildRunePage`, `runeBoard`, `runeShards`): one page at a time, page tabs
//! when there is more than one page or a page carries statistics, and per
//! page the full board of each tree — every option of every slot over the
//! runesReforged document, the chosen ones lit and checked — or the compact
//! row of the chosen runes when a tree cannot be resolved. The secondary
//! tree and the three stat shard rows share one column.

use serde::Serialize;
use serde_json::Value;

use super::js::{finite, games_text, truthy};
use super::render::Img;
use crate::assets_url::Assets;
use crate::format::pct;
use crate::i18n::{t, Lang};
use crate::profile_history::field::Field;
use crate::profile_history::shard_label;
use crate::rune_trees::RuneTree;

/// The three stat shard rows since patch 14.2. The same id may stand in two
/// rows; each row compares its own position (`LolData.SHARD_ROWS`), defined
/// once with the catalog in `profile_history`.
pub use crate::profile_history::SHARD_ROWS;

/// Tree id to the token that tints the ring of its chosen runes.
const TREE_TINTS: [(i64, &str); 5] = [
    (8000, "var(--tree-precision)"),
    (8100, "var(--tree-domination)"),
    (8200, "var(--tree-sorcery)"),
    (8300, "var(--tree-inspiration)"),
    (8400, "var(--tree-resolve)"),
];

/// One page tab of the rune header.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuneTab {
    pub icon: Option<Img>,
    pub wr: Option<String>,
    pub games: Option<String>,
}

/// One option of a slot row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuneOptionView {
    pub selected: bool,
    pub img: Img,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuneSlotView {
    pub keystone: bool,
    pub options: Vec<RuneOptionView>,
}

/// The full board of one tree.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuneBoard {
    pub primary: bool,
    /// The `--tree-tint` value, for the five known trees.
    pub tint: Option<&'static str>,
    /// The path bar: every tree, the own one marked.
    pub paths: Vec<Img>,
    pub name: String,
    pub slots: Vec<RuneSlotView>,
}

/// One option of a stat shard row: the icon, or the text when there is none.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShardOption {
    pub selected: bool,
    pub img: Option<Img>,
    pub dot: Option<String>,
}

/// A column of the page grid.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RuneColumn {
    Board(RuneBoard),
    /// The chosen runes only: the keystone and the row (primary), or the row
    /// (secondary).
    Compact {
        primary: bool,
        keystone: Option<Img>,
        row: Vec<Img>,
    },
    /// The secondary tree and the shards, one above the other.
    Stack {
        children: Vec<RuneColumn>,
    },
    Shards {
        rows: Vec<Vec<ShardOption>>,
    },
}

/// One built page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunePageView {
    pub columns: Vec<RuneColumn>,
}

/// The rune area of a recommendation: the tabs (in the section header), the
/// page that shows, and the page data a tab click builds the next page from.
#[derive(Debug, Clone, PartialEq)]
pub struct RunesView {
    pub tabs: Option<Vec<RuneTab>>,
    pub shown: usize,
    pub page: Option<RunePageView>,
    pub pages: Vec<Value>,
    /// Counts the pages built so far: every tab click builds the page anew,
    /// even the one already shown.
    pub builds: u64,
    /// The language the area was drawn in. A tab click builds the next page
    /// in it too, so the shard names match the tabs until the next render.
    pub lang: Lang,
}

fn ids(page: &Value, key: &str) -> Vec<i64> {
    page.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect()
}

pub(super) fn rune_name(assets: &Assets, id: i64) -> Option<String> {
    assets
        .runes
        .as_ref()?
        .get(&id)
        .map(|rune| rune.name.clone())
}

/// `LolData.runes?.[id]?.tree`; `None` stands for `undefined`.
fn tree_of(assets: &Assets, id: Option<i64>) -> Option<i64> {
    assets.runes.as_ref()?.get(&id?)?.tree
}

/// `tree.id === wanted`, where an unresolved tree id is `undefined`: it equals
/// a tree whose id key is missing, never one with an explicit `null`.
fn tree_matches(tree: &RuneTree, wanted: Option<i64>) -> bool {
    match (&tree.id, wanted) {
        (Field::Value(id), Some(wanted)) => *id == wanted,
        (Field::Missing, None) => true,
        _ => false,
    }
}

fn find_tree(assets: &Assets, wanted: Option<i64>) -> Option<&RuneTree> {
    assets
        .rune_trees
        .as_ref()?
        .iter()
        .find(|tree| tree_matches(tree, wanted))
}

fn rune_img(assets: &Assets, id: Option<i64>, cls: &str, title: Option<String>) -> Img {
    Img::new(
        id.and_then(|id| assets.rune_icon_url(id)),
        Some(cls),
        title.as_deref(),
    )
}

/// `runeBoard(tree, selectedIds, isPrimary)`.
fn rune_board(assets: &Assets, tree: &RuneTree, selected: &[i64], primary: bool) -> RuneBoard {
    let tint = tree.id.value().and_then(|id| {
        TREE_TINTS
            .iter()
            .find(|(tree, _)| tree == id)
            .map(|(_, token)| *token)
    });
    let paths = match assets.rune_trees.as_ref() {
        Some(trees) if !trees.is_empty() => trees
            .iter()
            .map(|other| {
                let mut cls = String::from("rune-path-icon");
                let own = match (&other.id, &tree.id) {
                    (Field::Value(a), Field::Value(b)) => a == b,
                    (Field::Null, Field::Null) | (Field::Missing, Field::Missing) => true,
                    _ => false,
                };
                if own {
                    cls.push_str(if primary {
                        " path-on-primary"
                    } else {
                        " path-on-secondary"
                    });
                }
                Img::new(
                    other.id.value().and_then(|id| assets.rune_icon_url(*id)),
                    Some(&cls),
                    other.name.as_deref(),
                )
            })
            .collect(),
        _ => Vec::new(),
    };
    let slots = tree.slots();
    let rows = if primary {
        slots
    } else {
        slots.get(1..).unwrap_or_default()
    };
    let slots = rows
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let keystone = primary && index == 0;
            RuneSlotView {
                keystone,
                options: slot
                    .runes()
                    .iter()
                    .map(|option| {
                        let on = option.is_in(selected);
                        let mut cls = String::from("rune-icon");
                        if on {
                            cls.push_str(" on");
                        }
                        if keystone {
                            cls.push_str(" keystone");
                        }
                        RuneOptionView {
                            selected: on,
                            img: rune_img(
                                assets,
                                option.id.value().copied(),
                                &cls,
                                option.name.value().cloned(),
                            ),
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    RuneBoard {
        primary,
        tint,
        paths,
        name: tree.name.value().cloned().unwrap_or_default(),
        slots,
    }
}

/// `runeShards(shardIds)`: the selection is bound to the row position; each
/// shard is named in `lang`.
fn rune_shards(assets: &Assets, shards: &[Value], lang: Lang) -> RuneColumn {
    let translate = |key: &str| t(key, lang).into_owned();
    let rows = SHARD_ROWS
        .iter()
        .enumerate()
        .map(|(row, ids)| {
            let selected = shards.get(row).and_then(Value::as_f64);
            ids.iter()
                .map(|id| {
                    let on = selected == Some(*id as f64);
                    let label = shard_label(*id, &translate);
                    let url = assets.rune_shard_icon_url(*id);
                    let (img, dot) = match url {
                        Some(url) => (
                            Some(Img::new(
                                Some(url),
                                Some(if on { "shard-icon on" } else { "shard-icon" }),
                                Some(&label),
                            )),
                            None,
                        ),
                        None => (None, Some(label)),
                    };
                    ShardOption {
                        selected: on,
                        img,
                        dot,
                    }
                })
                .collect()
        })
        .collect();
    RuneColumn::Shards { rows }
}

/// The compact row of the chosen runes, each with its catalog name.
fn compact_row(assets: &Assets, ids: &[i64]) -> Vec<Img> {
    ids.iter()
        .map(|id| rune_img(assets, Some(*id), "rune-icon", rune_name(assets, *id)))
        .collect()
}

/// `buildRunePage(page)`: the board columns of one page, built with the
/// catalog of the moment it shows, the shards named in `lang`.
pub fn build_rune_page(assets: &Assets, page: &Value, lang: Lang) -> RunePageView {
    let runes = ids(page, "runes");
    let secondary = ids(page, "secondary");
    let mut columns = Vec::new();
    // An empty page has no primary tree to find; `find_tree` itself answers
    // `None` while the catalog carries no trees.
    let primary_tree = if runes.is_empty() {
        None
    } else {
        find_tree(assets, tree_of(assets, runes.first().copied()))
    };
    match primary_tree {
        Some(tree) => columns.push(RuneColumn::Board(rune_board(assets, tree, &runes, true))),
        None => columns.push(RuneColumn::Compact {
            primary: true,
            keystone: runes.first().map(|id| {
                rune_img(
                    assets,
                    Some(*id),
                    "rune-icon keystone",
                    rune_name(assets, *id),
                )
            }),
            row: compact_row(assets, runes.get(1..).unwrap_or(&[])),
        }),
    }
    let mut stack = Vec::new();
    if !secondary.is_empty() {
        let tree = find_tree(assets, tree_of(assets, secondary.first().copied()));
        stack.push(match tree {
            Some(tree) => RuneColumn::Board(rune_board(assets, tree, &secondary, false)),
            None => RuneColumn::Compact {
                primary: false,
                keystone: None,
                row: compact_row(assets, &secondary),
            },
        });
    }
    let shards: Vec<Value> = page
        .get("shards")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !shards.is_empty() {
        stack.push(rune_shards(assets, &shards, lang));
    }
    if !stack.is_empty() {
        columns.push(RuneColumn::Stack { children: stack });
    }
    RunePageView { columns }
}

/// `runePageTab(page)`: the keystone icon and the page statistics.
fn rune_tab(assets: &Assets, page: &Value, lang: Lang) -> RuneTab {
    let keystone = page
        .get("runes")
        .and_then(Value::as_array)
        .and_then(|runes| runes.first())
        .and_then(Value::as_i64);
    let icon = keystone.and_then(|id| assets.rune_icon_url(id)).map(|url| {
        Img::new(
            Some(url),
            None,
            keystone.and_then(|id| rune_name(assets, id)).as_deref(),
        )
    });
    RuneTab {
        icon,
        wr: page.get("winRate").and_then(finite).map(pct),
        games: page.get("games").and_then(|games| games_text(games, lang)),
    }
}

/// The tabs of a page list: only when there is more than one page or a page
/// carries a win rate or a game count.
pub fn rune_tabs(assets: &Assets, pages: &[Value], lang: Lang) -> Option<Vec<RuneTab>> {
    let tabbed = pages.len() > 1
        || pages.iter().any(|page| {
            page.get("winRate").and_then(finite).is_some() || page.get("games").is_some_and(truthy)
        });
    tabbed.then(|| {
        pages
            .iter()
            .map(|page| rune_tab(assets, page, lang))
            .collect()
    })
}

/// `renderRunesInto(container, rec, headSlot)`: the first page shows.
pub fn runes_view(assets: &Assets, rec: &Value, lang: Lang) -> RunesView {
    let pages: Vec<Value> = rec
        .get("runePages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if pages.is_empty() {
        return RunesView {
            tabs: None,
            shown: 0,
            page: None,
            pages,
            builds: 0,
            lang,
        };
    }
    RunesView {
        tabs: rune_tabs(assets, &pages, lang),
        shown: 0,
        page: Some(build_rune_page(assets, &pages[0], lang)),
        pages,
        builds: 1,
        lang,
    }
}

impl RunesView {
    /// A tab click: the page is built anew with the catalog of the click, in
    /// the language the area was drawn in.
    pub fn show(&mut self, assets: &Assets, index: usize) {
        if let Some(page) = self.pages.get(index) {
            self.page = Some(build_rune_page(assets, page, self.lang));
            self.shown = index;
            self.builds += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The shard names of the page that shows, row by row: the image title,
    /// or the text of a shard without an icon.
    fn shard_names(view: &RunesView) -> Vec<Vec<String>> {
        let page = view.page.as_ref().expect("a page shows");
        let rows = page
            .columns
            .iter()
            .find_map(|column| match column {
                RuneColumn::Stack { children } => children.iter().find_map(|child| match child {
                    RuneColumn::Shards { rows } => Some(rows),
                    _ => None,
                }),
                _ => None,
            })
            .expect("the page has shard rows");
        rows.iter()
            .map(|row| {
                row.iter()
                    .map(|option| match (&option.img, &option.dot) {
                        (Some(img), _) => img.title.clone().unwrap_or_default(),
                        (None, dot) => dot.clone().unwrap_or_default(),
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn the_shards_are_named_in_the_language_the_area_was_drawn_in() {
        let assets = Assets::default();
        let rec = json!({ "runePages": [
            { "runes": [8005], "shards": [5008, 5010, 5011] },
            { "runes": [8112], "shards": [5005, 5008, 5001] },
        ]});
        let mut view = runes_view(&assets, &rec, Lang::Es);
        assert_eq!(
            shard_names(&view)[0],
            [
                "Fuerza adaptable",
                "Velocidad de ataque",
                "Velocidad de habilidades"
            ]
        );
        // A tab click builds the next page in the same language as its tabs.
        view.show(&assets, 1);
        assert_eq!(
            shard_names(&view)[2],
            [
                "Vida",
                "Tenacidad y resistencia a las ralentizaciones",
                "Progresi\u{f3}n de vida"
            ]
        );
    }
}
