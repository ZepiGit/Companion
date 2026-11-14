//! What the manager draws: the build list of a champion, its chips, the tag
//! chips, the item rows with their progress state and the gold total
//! (`renderBuild`, `renderChips`, `renderTags` of ui/main.js).

use super::{as_index, truthy};
use crate::build::{effective_build, next_targets, owned_counts, BuildData};
use crate::i18n::Lang;
use crate::items::{ItemContext, ItemDb, Purpose};
use serde_json::Value;

/// The preset tag chips, in the order the manager shows them.
pub const TAG_PRESETS: [&str; 5] = ["SoloQ", "Pro", "ARAM", "Splitpush", "Flex"];

/// One saved build as the manager reads it. Fields the manager does not show
/// (`pro`, `assetVersion`, ...) stay in the document; this is a read model.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildEntry {
    pub name: String,
    pub items: Vec<i64>,
    /// Positions of `items` the include checkbox switched off.
    pub off: Vec<usize>,
    pub fav: bool,
    pub src: Option<String>,
    pub patch: Option<String>,
    pub tags: Vec<String>,
}

/// An item id as the lists read it: a number, or the numeric string an old
/// `builds_v1` document stored. Anything else reads as 0, which no item has.
fn item_id(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or(0)
}

fn text_of(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

impl BuildEntry {
    fn from_value(build: &Value) -> Self {
        let list = |key: &str| {
            build
                .get(key)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        Self {
            name: build
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            items: list("items").iter().map(item_id).collect(),
            off: list("off").iter().filter_map(as_index).collect(),
            fav: build.get("fav").is_some_and(truthy),
            src: text_of(build.get("src")),
            patch: text_of(build.get("patch")),
            tags: list("tags")
                .iter()
                .filter_map(|tag| tag.as_str().map(str::to_owned))
                .collect(),
        }
    }
}

/// The builds of one champion and which one is active.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildList {
    pub builds: Vec<BuildEntry>,
    /// Index of the active build; out of range when the stored index is.
    pub active: usize,
}

impl BuildList {
    /// The champion's container. A champion without one reads as the single
    /// empty `Build 1` the JS `scopeContainer` would create, without saving.
    pub fn of(data: &BuildData, champion: i64) -> Self {
        let root = serde_json::to_value(data).unwrap_or(Value::Null);
        let container = root
            .get("perChamp")
            .and_then(|per_champ| per_champ.get(champion.to_string()))
            .filter(|container| truthy(container));
        let Some(container) = container else {
            return Self {
                builds: vec![BuildEntry {
                    name: "Build 1".to_owned(),
                    items: Vec::new(),
                    off: Vec::new(),
                    fav: false,
                    src: None,
                    patch: None,
                    tags: Vec::new(),
                }],
                active: 0,
            };
        };
        Self {
            builds: container
                .get("builds")
                .and_then(Value::as_array)
                .map(|builds| builds.iter().map(BuildEntry::from_value).collect())
                .unwrap_or_default(),
            active: container
                .get("active")
                .and_then(as_index)
                .unwrap_or(usize::MAX),
        }
    }

    pub fn active_build(&self) -> Option<&BuildEntry> {
        self.builds.get(self.active)
    }
}

/// The i18n key of the neutral source label: the stored provider name stays
/// internal, the chip says Custom, Pro or Statistics (`neutralSourceLabel`).
pub fn neutral_source_key(src: Option<&str>) -> &'static str {
    match src {
        None | Some("") => "builds.origin.custom",
        Some(src) if src.to_ascii_lowercase().contains("probuild") => "builds.origin.pro",
        Some(_) => "builds.origin.meta",
    }
}

/// The origin tag next to the list title; absent for a hand-made build.
pub fn origin_key(entry: &BuildEntry) -> Option<&'static str> {
    entry
        .src
        .as_deref()
        .map(|src| neutral_source_key(Some(src)))
}

/// One build chip.
#[derive(Debug, Clone, PartialEq)]
pub struct ChipView {
    pub index: usize,
    pub name: String,
    pub active: bool,
    pub fav: bool,
    pub count: usize,
    pub source_key: &'static str,
    pub patch: Option<String>,
    /// At most two tags fit on a chip.
    pub tags: Vec<String>,
    /// How many further tags the `+N` marker stands for.
    pub more_tags: usize,
}

pub fn chip_views(list: &BuildList) -> Vec<ChipView> {
    list.builds
        .iter()
        .enumerate()
        .map(|(index, build)| ChipView {
            index,
            name: build.name.clone(),
            active: index == list.active,
            fav: build.fav,
            count: build.items.len(),
            source_key: neutral_source_key(build.src.as_deref()),
            patch: build.patch.clone(),
            tags: build.tags.iter().take(2).cloned().collect(),
            more_tags: build.tags.len().saturating_sub(2),
        })
        .collect()
}

/// One chip of the tag row: a preset, a removable custom tag or the add chip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagChip {
    /// The tag a click toggles; empty for the add chip.
    pub tag: String,
    pub text: String,
    pub title: &'static str,
    pub on: bool,
    pub custom: bool,
    pub add: bool,
}

/// The tag row of the active build: presets as toggles, custom tags as
/// removable chips, then the add chip. The texts and titles are the German
/// literals the old UI hard-codes. No active build, no row.
pub fn tag_chips(entry: Option<&BuildEntry>) -> Vec<TagChip> {
    let Some(entry) = entry else {
        return Vec::new();
    };
    let mut chips: Vec<TagChip> = TAG_PRESETS
        .iter()
        .map(|preset| {
            let on = entry.tags.iter().any(|tag| tag == preset);
            TagChip {
                tag: (*preset).to_owned(),
                text: (*preset).to_owned(),
                title: if on { "Tag entfernen" } else { "Tag setzen" },
                on,
                custom: false,
                add: false,
            }
        })
        .collect();
    chips.extend(
        entry
            .tags
            .iter()
            .filter(|tag| !TAG_PRESETS.contains(&tag.as_str()))
            .map(|tag| TagChip {
                tag: tag.clone(),
                text: format!("{tag} \u{d7}"),
                title: "Eigenen Tag entfernen",
                on: true,
                custom: true,
                add: false,
            }),
    );
    chips.push(TagChip {
        tag: String::new(),
        text: "+ eigener".to_owned(),
        title: "Eigenen Tag hinzuf\u{fc}gen",
        on: false,
        custom: false,
        add: true,
    });
    chips
}

/// How far a row is along the purchase plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    /// Still to buy, and not the next step.
    Open,
    /// Excluded from the plan by its checkbox.
    Off,
    /// In the live inventory.
    Owned,
    /// The next open purchase step.
    Next,
}

/// One row of the build order.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub position: usize,
    pub id: i64,
    /// The item name, or `Item <id>` while the table lacks it.
    pub name: String,
    /// Whether the item is a legal purchase target in the current mode.
    pub available: bool,
    pub state: RowState,
    /// The manual target the gold card follows.
    pub target: bool,
    /// The price shown on the row; absent for an unavailable or free item.
    pub gold: Option<i64>,
}

/// The rows of the active build. `owned_ids` is the live inventory, `skips`
/// the steps marked done, `manual_target` the clicked item while the manual
/// mode is on. The first open priceable step of the plan is the `Next` row;
/// each owned copy marks one row `Owned`, in list order.
pub fn row_views(
    db: &ItemDb,
    context: &ItemContext,
    entry: &BuildEntry,
    owned_ids: &[i64],
    skips: &[i64],
    manual_target: Option<i64>,
) -> Vec<RowView> {
    let planned: Vec<i64> = entry
        .items
        .iter()
        .enumerate()
        .filter(|(position, _)| !entry.off.contains(position))
        .map(|(_, id)| *id)
        .collect();
    let plan = effective_build(&planned, skips);
    let next = next_targets(db, &plan, owned_ids, None).step;
    let mut counts = owned_counts(owned_ids);
    let mut next_marked = false;
    entry
        .items
        .iter()
        .enumerate()
        .map(|(position, &id)| {
            let available = db.item_allowed(id, context, Purpose::Target);
            let item = db.item(id);
            let state = if entry.off.contains(&position) {
                RowState::Off
            } else if counts.get(&id).copied().unwrap_or(0) > 0 {
                *counts.entry(id).or_default() -= 1;
                RowState::Owned
            } else if Some(id) == next && !next_marked {
                next_marked = true;
                RowState::Next
            } else {
                RowState::Open
            };
            RowView {
                position,
                id,
                name: item.map_or_else(|| format!("Item {id}"), |item| item.name.clone()),
                available,
                state,
                target: manual_target == Some(id),
                gold: item
                    .filter(|_| available)
                    .map(|item| item.gold)
                    .filter(|gold| *gold > 0),
            }
        })
        .collect()
}

/// The gold of the rows that count: not switched off and a legal target.
pub fn gold_total(db: &ItemDb, context: &ItemContext, entry: &BuildEntry) -> i64 {
    entry
        .items
        .iter()
        .enumerate()
        .filter(|(position, id)| {
            !entry.off.contains(position) && db.item_allowed(**id, context, Purpose::Target)
        })
        .map(|(_, id)| db.item(*id).map_or(0, |item| item.gold))
        .sum()
}

/// The footer text: the grouped total and `g`, or a dash for an empty list.
pub fn total_label(
    db: &ItemDb,
    context: &ItemContext,
    entry: Option<&BuildEntry>,
    lang: Lang,
) -> String {
    match entry {
        Some(entry) if !entry.items.is_empty() => {
            format!("{} g", grouped_number(gold_total(db, context, entry), lang))
        }
        _ => "\u{2013}".to_owned(),
    }
}

/// `Number#toLocaleString(lang)` for an integer, in the five app languages:
/// a comma (en, ko), a point (de, es) or a narrow no-break space (fr) groups
/// the thousands, and Spanish leaves four-digit numbers ungrouped.
pub fn grouped_number(value: i64, lang: Lang) -> String {
    let digits = value.unsigned_abs().to_string();
    let separator = match lang {
        Lang::En | Lang::Ko => ',',
        Lang::De | Lang::Es => '.',
        Lang::Fr => '\u{202f}',
    };
    let groups = !(lang == Lang::Es && digits.len() < 5);
    let mut out = String::new();
    if value < 0 {
        out.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if groups && index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_groups_from_five_digits_on() {
        assert_eq!(grouped_number(9999, Lang::Es), "9999");
        assert_eq!(grouped_number(12345, Lang::Es), "12.345");
        assert_eq!(grouped_number(1234, Lang::De), "1.234");
        assert_eq!(grouped_number(-1234567, Lang::En), "-1,234,567");
    }

    #[test]
    fn the_source_label_is_neutral() {
        assert_eq!(neutral_source_key(None), "builds.origin.custom");
        assert_eq!(neutral_source_key(Some("")), "builds.origin.custom");
        assert_eq!(neutral_source_key(Some("ProBuild")), "builds.origin.pro");
        assert_eq!(
            neutral_source_key(Some("probuildstats")),
            "builds.origin.pro"
        );
        assert_eq!(neutral_source_key(Some("opgg")), "builds.origin.meta");
        assert_eq!(neutral_source_key(Some("Import")), "builds.origin.meta");
    }

    #[test]
    fn a_stored_numeric_string_reads_as_the_id() {
        assert_eq!(item_id(&serde_json::json!("3074")), 3074);
        assert_eq!(item_id(&serde_json::json!(3074)), 3074);
        assert_eq!(item_id(&serde_json::json!(null)), 0);
    }

    #[test]
    fn no_active_build_means_no_tag_row() {
        assert!(tag_chips(None).is_empty());
    }
}
