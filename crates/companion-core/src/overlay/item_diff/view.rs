//! The item value panel (`#itemdiff`) as a pure view, ported from the render
//! side of `ui/item-diff.js` and the `renderItemValue` adapter of
//! `ui/overlay.js`.
//!
//! The live payload, the item table, the champion table and the stored prefs go
//! in; texts, icon
//! URLs and the markers for unknown or incomplete inventories come out. The
//! numbers are those of [`super::compute`]: the value of the carried
//! inventory, never the team's gold (DECISIONS D-66). The golden file
//! `tests/golden/overlay_item_diff_view.json` records what the real JS leaves
//! in `#itemdiff` for the same inputs, so the egui panel only turns the view
//! into widgets.
//!
//! Texts follow [`crate::i18n::ui_lang`], the one validated choice
//! `I18N.getLang()` makes. Whether the switch, the hold key or the evidence
//! age lets the panel paint is the shell's decision; the game mode is part of
//! the view because the JS adapter decides it from the payload.

use serde::Deserialize;
use serde_json::Value;

use super::{compute_priced, ItemDiffLive, ItemDiffModel, PlayerModel, Slot, TeamTotals};
use super::{SLOT_COUNT, TEAM_SIZE, TRINKET_SLOT};
use crate::format::js_number_string;
use crate::i18n::{t, ui_lang, Lang};
use crate::items::ItemDb;
use crate::js_value::js_round;
use crate::overlay::skills::ChampionTable;
use crate::prefs::PrefStore;

/// `TIMER_MODES` of ui/overlay.js: the modes the panel is drawn in.
const MODES: [&str; 3] = ["CLASSIC", "ARAM", "KIWI"];

/// The three patches `LolData` keeps apart: the images of the panel are named
/// after them. They are no part of the item table: the JS builds an icon URL
/// from a patch alone, and a patch can be known while the table is not. An
/// unset and an empty patch both read as absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetVersions {
    /// `LolData.itemVersion`: the installed item snapshot.
    pub item_version: Option<String>,
    /// `LolData.version`: the latest Data Dragon patch.
    pub version: Option<String>,
    /// `LolData.metaVersion`: the installed champion snapshot.
    pub meta_version: Option<String>,
}

impl AssetVersions {
    fn present(version: &Option<String>) -> Option<&str> {
        version.as_deref().filter(|version| !version.is_empty())
    }

    /// `items?.[id]?.assetVersion || itemVersion || version`; `own` is the
    /// asset patch of the item in the table, when it is in there.
    fn item_icon<'a>(&'a self, own: Option<&'a str>) -> Option<&'a str> {
        own.filter(|version| !version.is_empty())
            .or_else(|| Self::present(&self.item_version))
            .or_else(|| Self::present(&self.version))
    }

    /// `metaVersion || version`, the patch of `champIconUrl`.
    fn portrait(&self) -> Option<&str> {
        Self::present(&self.meta_version).or_else(|| Self::present(&self.version))
    }
}

/// A side of the panel. The own team is always the left one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamView {
    pub known_value: f64,
    pub complete: bool,
    /// The known part of the team's value, whole.
    pub sum: String,
    pub sum_title: String,
    pub label: String,
    /// The note under an incomplete sum.
    pub incomplete: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaKind {
    /// One side is incomplete: the message only, no number and no arrow.
    Incomplete,
    /// The own team is ahead.
    Lead,
    Behind,
    Equal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeltaView {
    pub kind: DeltaKind,
    /// The signed number (`+N`, `−N` with U+2212, `0`) or the message.
    pub text: String,
    /// `"<difference>: <text>"`, the title and the accessible name of the cell.
    pub label: String,
    /// Points at the leading team; none for a tie and for incomplete data.
    pub arrow: Option<Side>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KillsView {
    pub left: String,
    pub label: String,
    pub right: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValueView {
    pub raw: Option<f64>,
    /// The whole value, or `—` for an unknown one.
    pub text: String,
    /// The tooltip; for an unknown value also its accessible name.
    pub title: String,
    pub unknown: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SlotState {
    Filled {
        /// Data Dragon icon; none while no patch is known.
        icon_url: Option<String>,
        /// The stack size, only from two.
        count: Option<String>,
    },
    /// A known empty slot.
    Empty,
    /// The slot of an inventory nobody knows: drawn dashed.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotView {
    pub trinket: bool,
    pub state: SlotState,
    /// The item name for a filled slot, otherwise the state text.
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerView {
    pub is_me: bool,
    /// The champion portrait, only for an exact `championKey` match; the
    /// panel keeps an empty box without it.
    pub portrait_url: Option<String>,
    pub name: String,
    pub value: ValueView,
    /// Always the seven slots, 0 to 5 and the trinket.
    pub slots: Vec<SlotView>,
}

/// One paired row; a cell is `None` past the end of a short team.
#[derive(Clone, Debug, PartialEq)]
pub struct RowView {
    pub left: Option<PlayerView>,
    pub right: Option<PlayerView>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemDiffView {
    pub raw_delta: Option<f64>,
    pub title: String,
    pub left: TeamView,
    pub right: TeamView,
    pub delta: DeltaView,
    pub kills: KillsView,
    /// Always five rows.
    pub rows: Vec<RowView>,
}

impl ItemDiffView {
    /// `renderItemValue(p)` of ui/overlay.js for the latest `live` payload:
    /// `None` when the panel draws nothing (no game, a mode outside the timer
    /// modes, or a roster `ItemDiff.compute` refuses).
    pub fn build(
        live: Option<&Value>,
        items: Option<&ItemDb>,
        champions: Option<&ChampionTable>,
        versions: &AssetVersions,
        prefs: &PrefStore,
    ) -> Option<Self> {
        let live = live?;
        if !live["gameMode"]
            .as_str()
            .is_some_and(|mode| MODES.contains(&mode))
        {
            return None;
        }
        let parsed = ItemDiffLive::deserialize(live).ok()?;
        let model = compute_priced(&parsed, &|id| {
            let item = items?.item(whole_id(id)?)?;
            Some(item.gold as f64)
        })?;
        Some(Self::of(&model, items, champions, versions, ui_lang(prefs)))
    }

    fn of(
        model: &ItemDiffModel,
        items: Option<&ItemDb>,
        champions: Option<&ChampionTable>,
        versions: &AssetVersions,
        lang: Lang,
    ) -> Self {
        let text = |key: &str| t(key, lang).into_owned();
        Self {
            raw_delta: model.delta,
            title: text("overlay.panel.itemdiff"),
            left: team_view(&model.left, &text("overlay.itemdiff.ally"), lang),
            right: team_view(&model.right, &text("overlay.itemdiff.enemy"), lang),
            delta: delta_view(model.delta.filter(|delta| delta.is_finite()), lang),
            kills: KillsView {
                left: js_number_string(model.left.kills),
                label: text("overlay.itemdiff.kills"),
                right: js_number_string(model.right.kills),
            },
            rows: model
                .rows
                .iter()
                .take(TEAM_SIZE)
                .map(|row| RowView {
                    left: row
                        .left
                        .as_ref()
                        .map(|player| player_view(player, items, champions, versions, lang)),
                    right: row
                        .right
                        .as_ref()
                        .map(|player| player_view(player, items, champions, versions, lang)),
                })
                .collect(),
        }
    }
}

/// The item id as the table's key, for a whole number only.
fn whole_id(id: f64) -> Option<i64> {
    (id.fract() == 0.0 && id.abs() < 9.0e15).then_some(id as i64)
}

/// `String(Math.round(n))`: halves go up (towards positive infinity, so -2.5
/// reads -2), and a rounded zero has no sign.
pub fn whole(value: f64) -> String {
    let rounded = js_round(value);
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        js_number_string(rounded)
    }
}

fn team_view(totals: &TeamTotals, label: &str, lang: Lang) -> TeamView {
    TeamView {
        known_value: totals.known_value,
        complete: totals.complete,
        sum: whole(totals.known_value),
        sum_title: t("overlay.itemdiff.value", lang).into_owned(),
        label: label.to_owned(),
        incomplete: (!totals.complete).then(|| t("overlay.itemdiff.incomplete", lang).into_owned()),
    }
}

fn delta_view(delta: Option<f64>, lang: Lang) -> DeltaView {
    let difference = t("overlay.itemdiff.difference", lang);
    let Some(delta) = delta else {
        let text = t("overlay.itemdiff.missingData", lang).into_owned();
        return DeltaView {
            kind: DeltaKind::Incomplete,
            label: format!("{difference}: {text}"),
            text,
            arrow: None,
        };
    };
    let (kind, text, arrow) = if delta > 0.0 {
        (
            DeltaKind::Lead,
            format!("+{}", whole(delta)),
            Some(Side::Left),
        )
    } else if delta < 0.0 {
        (
            DeltaKind::Behind,
            format!("\u{2212}{}", whole(-delta)),
            Some(Side::Right),
        )
    } else {
        (DeltaKind::Equal, "0".to_owned(), None)
    };
    DeltaView {
        kind,
        label: format!("{difference}: {text}"),
        text,
        arrow,
    }
}

fn player_view(
    player: &PlayerModel,
    items: Option<&ItemDb>,
    champions: Option<&ChampionTable>,
    versions: &AssetVersions,
    lang: Lang,
) -> PlayerView {
    let value = match player.value {
        Some(value) => ValueView {
            raw: Some(value),
            text: whole(value),
            title: t("overlay.itemdiff.value", lang).into_owned(),
            unknown: false,
        },
        None => ValueView {
            raw: None,
            text: "\u{2014}".to_owned(),
            title: t("overlay.itemdiff.unknown", lang).into_owned(),
            unknown: true,
        },
    };
    // With no filled slot and no value, the whole inventory is unknown.
    let inventory_unknown = player.value.is_none() && player.slots.iter().all(Option::is_none);
    PlayerView {
        is_me: player.is_me,
        portrait_url: portrait_url(player.champion_key.as_deref(), champions, versions),
        name: player.champion.clone(),
        value,
        slots: (0..SLOT_COUNT)
            .map(|index| {
                slot_view(
                    player.slots[index].as_ref(),
                    index,
                    inventory_unknown,
                    items,
                    versions,
                    lang,
                )
            })
            .collect(),
    }
}

fn slot_view(
    slot: Option<&Slot>,
    index: usize,
    inventory_unknown: bool,
    items: Option<&ItemDb>,
    versions: &AssetVersions,
    lang: Lang,
) -> SlotView {
    let trinket = index == TRINKET_SLOT;
    if let Some(slot) = slot {
        return SlotView {
            trinket,
            state: SlotState::Filled {
                icon_url: item_icon_url(slot.id, items, versions),
                count: (slot.count > 1.0).then(|| js_number_string(slot.count)),
            },
            title: item_name(slot.id, items),
        };
    }
    let label = t(
        if inventory_unknown {
            "overlay.itemdiff.unknown"
        } else {
            "overlay.itemdiff.emptySlot"
        },
        lang,
    );
    SlotView {
        trinket,
        state: if inventory_unknown {
            SlotState::Unknown
        } else {
            SlotState::Empty
        },
        title: if trinket {
            format!("{}: {label}", t("overlay.itemdiff.trinket", lang))
        } else {
            label.into_owned()
        },
    }
}

/// `itemName(id)`: the table's name, else the id itself.
fn item_name(id: f64, items: Option<&ItemDb>) -> String {
    whole_id(id)
        .and_then(|id| items?.item(id))
        .map(|item| item.name.as_str())
        .filter(|name| !name.is_empty())
        .map_or_else(|| js_number_string(id), str::to_owned)
}

/// `LolData.itemIconUrl(id)` (ui/shared.js:429): built from the id alone, so
/// it needs no item table, only a patch. The control ward panel builds its
/// icon the same way.
pub(crate) fn item_icon_url(
    id: f64,
    items: Option<&ItemDb>,
    versions: &AssetVersions,
) -> Option<String> {
    let id = whole_id(id).filter(|id| *id > 0)?;
    let own = items
        .and_then(|db| db.item(id))
        .map(|item| item.asset_version.as_str());
    let version = versions.item_icon(own)?;
    Some(format!(
        "https://ddragon.leagueoflegends.com/cdn/{version}/img/item/{id}.png"
    ))
}

/// The champion portrait URL for a slug, at the `metaVersion || version`
/// patch.
fn champion_png(slug: &str, versions: &AssetVersions) -> Option<String> {
    let version = versions.portrait()?;
    Some(format!(
        "https://ddragon.leagueoflegends.com/cdn/{version}/img/champion/{slug}.png"
    ))
}

/// `champIconUrl(championId)` (ui/shared.js:643): the portrait of a champion by
/// its id, from the champion table's slug and the patch of `metaVersion ||
/// version`. A Jade match reports ids with a `+60000` offset; the base id
/// answers for them (`champById`).
pub fn champion_icon_url(
    champion_id: i64,
    champions: Option<&ChampionTable>,
    versions: &AssetVersions,
) -> Option<String> {
    let slugs = champions?.slugs();
    let slug = slugs.get(&champion_id).or_else(|| {
        (60000..=60999)
            .contains(&champion_id)
            .then(|| slugs.get(&(champion_id - 60000)))
            .flatten()
    })?;
    champion_png(slug, versions)
}

/// `portraitUrl(championKey)` of ui/item-diff.js: only a known slug match
/// builds a URL, ignoring ASCII case but never guessing from a localized name. The slugs are the
/// champion table's (`LolData.champs`), which loads apart from the item table:
/// a portrait needs no item table. The control ward panel builds its
/// portraits the same way.
pub(crate) fn portrait_url(
    champion_key: Option<&str>,
    champions: Option<&ChampionTable>,
    versions: &AssetVersions,
) -> Option<String> {
    let key = champion_key.filter(|key| !key.is_empty())?;
    let slug = champions?
        .slugs()
        .values()
        .find(|slug| slug.eq_ignore_ascii_case(key))?;
    champion_png(slug, versions)
}
