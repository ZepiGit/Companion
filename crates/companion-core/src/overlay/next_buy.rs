//! The next-buy panel (`#panel`) as a pure model, ported from `render`,
//! `row` and `updateRowContent` in `ui/overlay.js`, the build and target
//! readers of `ui/shared.js` (`activeBuildSource`, `getBuild`, `resolveTarget`,
//! `getBuildHotkeys`) and the `global-key` handler of `ui/main.js`.
//!
//! The live payload, the item table and the stored prefs go in; rows and
//! texts come out. Every number comes from [`crate::build`], and the golden
//! file `tests/golden/overlay_next_buy.json` records what the real JS leaves
//! in `#panel` for the same inputs. The egui panel and the later Dioxus board
//! only turn the rows into widgets.
//!
//! The language is not a parameter: the texts and the thousands separators
//! both follow [`crate::i18n::ui_lang`], the one validated choice
//! `I18N.getLang()` makes.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

use super::situational_buy::{AlternativeBuy, SituationalSignal};
use crate::build::{
    component_gold_rows, cycle_build_target, effective_build, net_cost, next_targets,
    progress_counts,
};
use crate::context::normalize_context;
use crate::i18n::{t as tr, ui_lang, Lang};
use crate::items::{Item, ItemContext, ItemDb, Purpose};
use crate::js_value::{js_round, truthy};
use crate::prefs::{keys, BuildHotkeys, Mutation, PrefStore};

/// Default of the opacity slider when the key is absent (ui/overlay.js:70).
pub const DEFAULT_OPACITY_PERCENT: f64 = 55.0;

/// The plate's opacity slider (`overlayOpacity_v1`), with its default.
pub(crate) fn opacity_percent(prefs: &PrefStore) -> f64 {
    prefs
        .get_number(keys::OVERLAY_OPACITY_V1)
        .unwrap_or(DEFAULT_OPACITY_PERCENT)
}

/// One row: the item, its bar and its gold text.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    pub name: String,
    /// Data Dragon icon URL; only set in icon mode.
    pub icon_url: Option<String>,
    /// Bar fill in whole percent (`Math.round(frac * 100)`).
    pub percent: u8,
    /// Nothing left to pay: owned, or the purse covers it.
    pub ready: bool,
    /// The component is already in the inventory.
    pub done: bool,
    /// `✓`, the buyable word or the missing gold as `−N g`.
    pub gold_text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    /// Not in a game, no item table yet, or the build is fully bought.
    Hidden,
    /// `${floor(gold)} G — reason`: the build is missing or cannot be priced.
    Note(String),
    Rows {
        target: Row,
        components: Vec<Row>,
    },
}

/// One situational alternative row of the panel: the model-localized
/// reason under the normal target. The pure decision (which item, why)
/// is [`AlternativeBuy`]; this row only adds the language of the frame,
/// the icon-mode URL the rows carry and the formatted net cost.
#[derive(Clone, Debug, PartialEq)]
pub struct AlternativeRow {
    pub id: i64,
    pub name: String,
    pub icon_url: Option<String>,
    /// The localized reason sentence, enemy count filled in.
    pub reason: String,
    pub signal: SituationalSignal,
    pub reason_key: &'static str,
    pub enemy_count: u32,
    pub net_cost: i64,
    /// The net cost in the UI language's grouping (`3.000 g` in German),
    /// like the `gold_text` of a primary row.
    pub cost_text: String,
}

impl From<(AlternativeBuy, Lang)> for AlternativeRow {
    fn from((alt, lang): (AlternativeBuy, Lang)) -> Self {
        let reason = alt.reason_text(lang);
        let cost_text = format!("{} g", locale_int(alt.net_cost, lang));
        Self {
            id: alt.item_id,
            name: alt.name,
            icon_url: alt.icon_url,
            reason,
            signal: alt.signal,
            reason_key: alt.reason_key,
            enemy_count: alt.enemy_count,
            net_cost: alt.net_cost,
            cost_text,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NextBuyModel {
    pub view: View,
    /// `overlayItemMode_v1 === "icon"`.
    pub icon_mode: bool,
    /// The plate's opacity slider (`overlayOpacity_v1`).
    pub opacity_percent: f64,
    /// The build is fully bought: the renderer empties the panel
    /// (`panel.innerHTML = ""`, ui/overlay.js:397-401). Every other reason
    /// for [`View::Hidden`] (no game, no item table) only hides it and
    /// leaves what it last showed in place.
    pub emptied: bool,
    /// Situational alternatives under the primary target; empty unless
    /// the view shows rows and confirmed enemy gear justifies one.
    pub alternatives: Vec<AlternativeRow>,
}

impl NextBuyModel {
    /// `render(p)` of ui/overlay.js:356-439 for the latest `live` payload.
    /// Visibility (master switch, `itemProgress_v1`, hold key, freshness) is
    /// the shell's decision, not the model's.
    pub fn build(live: Option<&Value>, items: Option<&ItemDb>, prefs: &PrefStore) -> Self {
        let lang = ui_lang(prefs);
        let icon_mode = prefs.get(keys::OVERLAY_ITEM_MODE_V1) == Some("icon");
        let (view, emptied, alternatives) = match (live.filter(|live| in_game(live)), items) {
            (Some(live), Some(db)) => view_of(live, db, prefs, lang, icon_mode),
            _ => (View::Hidden, false, Vec::new()),
        };
        Self {
            view,
            emptied,
            alternatives,
            icon_mode,
            opacity_percent: opacity_percent(prefs),
        }
    }
}

/// `p.inGame`.
pub fn in_game(live: &Value) -> bool {
    live["inGame"] == Value::Bool(true)
}

/// The view and whether the build is fully bought ([`NextBuyModel::emptied`]).
fn view_of(
    live: &Value,
    db: &ItemDb,
    prefs: &PrefStore,
    lang: Lang,
    icon_mode: bool,
) -> (View, bool, Vec<AlternativeRow>) {
    let owned = owned_ids(live);
    let gold = live["gold"].as_f64().unwrap_or(0.0);
    let game = normalize_context(live);
    let context = ItemContext::from(&game);
    let champion = live["champion"].as_str();
    let source = active_build_source(prefs, champion);
    let build = build_from_source(db, prefs, &source, &context);

    let target = resolve_target(db, prefs, &build, &owned, &context)
        .filter(|id| db.item_allowed(*id, &context, Purpose::Target));
    let Some(target) = target else {
        if !build.is_empty() {
            // The build is fully bought.
            return (View::Hidden, true, Vec::new());
        }
        // A saved build can be unverified rather than gone, when the mode is
        // unknown or the item data does not vouch for it.
        let reason = if game.mode == "UNKNOWN" {
            "live.buildContextUnknown"
        } else if !source.list.is_empty() {
            "live.buildUnverified"
        } else {
            "live.noBuild"
        };
        let note = format!("{} G \u{2014} {}", gold.floor() as i64, tr(reason, lang));
        return (View::Note(note), false, Vec::new());
    };

    let url = |id: i64| icon_mode.then(|| icon_url(db, id)).flatten();
    let target_cost = net_cost(db, target, &owned, Some(&context)).unwrap_or(0);
    let target_row = row_of(
        RowInput {
            id: target,
            name: db
                .item(target)
                .map(|item| item.name.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| format!("Item {target}")),
            icon_url: url(target),
            cost: target_cost as f64,
            current_gold: gold,
            done: false,
        },
        lang,
    );
    // The cheapest component first; each one priced against what is left of
    // the purse after the cheaper ones (`componentGoldRows`).
    let components = component_gold_rows(db, target, &owned, Some(gold), Some(&context))
        .into_iter()
        .map(|row| {
            row_of(
                RowInput {
                    id: row.id,
                    name: if row.name.is_empty() {
                        format!("Item {}", row.id)
                    } else {
                        row.name
                    },
                    icon_url: url(row.id),
                    cost: if row.owned { 0.0 } else { row.cost as f64 },
                    current_gold: row.gold_before,
                    done: row.owned,
                },
                lang,
            )
        })
        .collect();
    // Only after the regular target stands do the situational
    // alternatives join it; they price their own components and never
    // touch the primary target's purse.
    let alternatives =
        super::situational_buy::alternatives(live, db, &context, &owned, &build, target)
            .into_iter()
            .map(|alt| {
                let mut row = AlternativeRow::from((alt, lang));
                if !icon_mode {
                    row.icon_url = None;
                }
                row
            })
            .collect();
    (
        View::Rows {
            target: target_row,
            components,
        },
        false,
        alternatives,
    )
}

struct RowInput {
    id: i64,
    name: String,
    icon_url: Option<String>,
    cost: f64,
    current_gold: f64,
    done: bool,
}

/// `updateRowContent` (ui/overlay.js:289-301).
fn row_of(input: RowInput, lang: Lang) -> Row {
    let RowInput {
        id,
        name,
        icon_url,
        cost,
        current_gold,
        done,
    } = input;
    let missing = cost - current_gold;
    let ready = done || missing <= 0.0;
    let fraction = if done {
        1.0
    } else if cost > 0.0 {
        (current_gold / cost).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let gold_text = if done {
        "\u{2713}".to_owned()
    } else if ready {
        tr("live.buyable", lang).into_owned()
    } else {
        format!("\u{2212}{} g", locale_int(missing.ceil() as i64, lang))
    };
    Row {
        id,
        name,
        icon_url,
        percent: js_round(fraction * 100.0) as u8,
        ready,
        done,
        gold_text,
    }
}

/// `iconUrl(id) || itemIconUrl(id)` (ui/shared.js:399, :429): the Data Dragon
/// file of the item at the asset patch it was normalized for.
pub(crate) fn icon_url(db: &ItemDb, id: i64) -> Option<String> {
    let item = db.item(id)?;
    if item.asset_version.is_empty() {
        return None;
    }
    let file = item
        .image
        .clone()
        .filter(|image| !image.is_empty())
        .unwrap_or_else(|| format!("{id}.png"));
    Some(format!(
        "https://ddragon.leagueoflegends.com/cdn/{}/img/item/{file}",
        item.asset_version
    ))
}

/// `Number.prototype.toLocaleString(lang)` for a whole number. English and
/// Korean group by comma, German by dot, Spanish only from five digits (its
/// minimum grouping is two) and French with a narrow no-break space.
pub fn locale_int(value: i64, lang: Lang) -> String {
    crate::builds_model::grouped_number(value, lang)
}

/// The `get_item_db` reply (the item table keyed by id, the shape
/// `LolData.items` has after `normalizeItemData`) and the optional
/// `get_static_meta` reply as an [`ItemDb`]. The item reply carries no patch
/// number, so the database takes the asset version most items name as both the
/// latest and the installed one; an item of another patch is then not a legal
/// target, exactly as in the JS. The champion table of the meta reply is what
/// `requiredChampion` items are checked against (`LolData.champs`); without it
/// such items are never legal.
pub fn item_db_from_replies(items: &Value, meta: Option<&Value>) -> Option<ItemDb> {
    let items: BTreeMap<i64, Item> = serde::Deserialize::deserialize(items)
        .ok()
        .filter(|items: &BTreeMap<i64, Item>| !items.is_empty())?;
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for item in items.values() {
        *counts.entry(item.asset_version.as_str()).or_default() += 1;
    }
    let version = counts
        .iter()
        .max_by_key(|(version, count)| (**count, **version))
        .map(|(version, _)| (*version).to_owned())
        .filter(|version| !version.is_empty())?;
    Some(
        ItemDb::from_parts(items, BTreeMap::new())
            .with_versions(Some(version.clone()), Some(version))
            .with_champion_slugs(
                meta.and_then(crate::overlay::skills::ChampionTable::from_meta)
                    .map(|table| table.slugs().clone())
                    .unwrap_or_default(),
            ),
    )
}

/// `LolData.REVALIDATE_BACKOFF_MS` (ui/shared.js:160): how long after a failed
/// or incomplete load no live tick asks again.
pub const REVALIDATE_BACKOFF: Duration =
    Duration::from_millis(crate::item_status::REVALIDATE_BACKOFF_MS);

/// `LolData.itemStatus.state`; the rules that set it live in
/// [`crate::item_status`].
pub use crate::item_status::CatalogStatus;

/// The item ids of the live payload's `items` (`p.items || []`).
pub(crate) fn owned_ids(live: &Value) -> Vec<i64> {
    ids_of(&live["items"])
}

fn ids_of(value: &Value) -> Vec<i64> {
    value
        .as_array()
        .map(|items| items.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

/// The saved build behind the panel: its item list and the deselected
/// positions into that list.
struct BuildSource {
    list: Vec<i64>,
    off: Vec<i64>,
}

/// The picked champion's own build (favourite over active, with items):
/// its `perChamp` key, item list and deselected positions.
fn picked_build(
    builds: &Value,
    current: &Value,
    live_champion: Option<&str>,
) -> Option<(String, Vec<i64>, Vec<i64>)> {
    let live_champion = live_champion.filter(|name| !name.is_empty());
    let picked_is_live = live_champion.is_none_or(|name| current["name"].as_str() == Some(name));
    if !current.is_object() || !picked_is_live {
        return None;
    }
    let id = match &current["id"] {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        _ => return None,
    };
    let container = builds["perChamp"].get(&id)?;
    let list = container["builds"].as_array();
    // A favourite takes priority over the active build.
    let favourite = list.and_then(|list| list.iter().find(|build| truthy(&build["fav"])));
    let active = container["active"]
        .as_u64()
        .and_then(|index| list.and_then(|list| list.get(index as usize)));
    let build = favourite.or(active)?;
    let items = ids_of(&build["items"]);
    (!items.is_empty()).then(|| (id, items, ids_of(&build["off"])))
}

/// `activeBuildSource` (ui/shared.js:1134): the champion's favourite (or
/// active) build while the picked champion is the live one, else the default
/// build.
fn active_build_source(prefs: &PrefStore, live_champion: Option<&str>) -> BuildSource {
    let builds: Value = prefs.get_json(keys::BUILDS_V2).unwrap_or(Value::Null);
    let current: Value = prefs.get_json(keys::CURRENT_CHAMP).unwrap_or(Value::Null);
    if let Some((_, list, off)) = picked_build(&builds, &current, live_champion) {
        return BuildSource { list, off };
    }
    let default = &builds["default"];
    let build = default["active"]
        .as_u64()
        .and_then(|index| default["builds"].as_array()?.get(index as usize));
    match build {
        Some(build) => BuildSource {
            list: ids_of(&build["items"]),
            off: ids_of(&build["off"]),
        },
        None => BuildSource {
            list: Vec::new(),
            off: Vec::new(),
        },
    }
}

/// `activeBuildSource(liveChampName).champId`: the stored pick whose own
/// build (favourite or active, with items) the gold logic uses, as the key of
/// `builds_v2.perChamp`; `None` when the default build applies.
pub fn active_build_champion(prefs: &PrefStore, live_champion: Option<&str>) -> Option<String> {
    let builds: Value = prefs.get_json(keys::BUILDS_V2).unwrap_or(Value::Null);
    let current: Value = prefs.get_json(keys::CURRENT_CHAMP).unwrap_or(Value::Null);
    picked_build(&builds, &current, live_champion).map(|(id, _, _)| id)
}

/// `getBuild` (ui/shared.js:1156): the active build without the deselected
/// positions and the skipped steps, limited to legal purchase targets.
pub fn active_build(
    db: &ItemDb,
    prefs: &PrefStore,
    live_champion: Option<&str>,
    context: &ItemContext,
) -> Vec<i64> {
    let source = active_build_source(prefs, live_champion);
    build_from_source(db, prefs, &source, context)
}

/// [`active_build`] over a source the caller already read, so one view of a
/// frame does not parse the stored builds twice.
fn build_from_source(
    db: &ItemDb,
    prefs: &PrefStore,
    source: &BuildSource,
    context: &ItemContext,
) -> Vec<i64> {
    let kept: Vec<i64> = source
        .list
        .iter()
        .enumerate()
        .filter(|(index, _)| !source.off.contains(&(*index as i64)))
        .map(|(_, id)| *id)
        .collect();
    let skips: Vec<i64> = prefs.get_json(keys::SKIPS_V1).unwrap_or_default();
    effective_build(&kept, &skips)
        .into_iter()
        .filter(|id| db.item_allowed(*id, context, Purpose::Target))
        .collect()
}

/// The manual target of `flexTarget_v1`, `LolData.getFlexTarget`.
pub(crate) fn flex_target(prefs: &PrefStore) -> Option<i64> {
    prefs.get_json(keys::FLEX_TARGET_V1)
}

pub(crate) fn manual_mode(prefs: &PrefStore) -> bool {
    prefs.get(keys::TARGET_MODE_V1) == Some("manual")
}

/// The target `updateGoldTarget` shows: the stored manual target while it is
/// legal, otherwise [`resolve_target`]; nothing unless the result is legal.
/// The settings preview and the Live card share it.
pub(crate) fn shown_target(
    db: &ItemDb,
    prefs: &PrefStore,
    build: &[i64],
    owned: &[i64],
    context: &ItemContext,
) -> Option<i64> {
    let legal = |id: &i64| db.item_allowed(*id, context, Purpose::Target);
    manual_mode(prefs)
        .then(|| flex_target(prefs))
        .flatten()
        .filter(legal)
        .or_else(|| resolve_target(db, prefs, build, owned, context))
        .filter(legal)
}

/// `part / whole` as a percentage in 0..=100; a whole of zero is complete.
pub(crate) fn percent(part: f64, whole: i64) -> f64 {
    if whole > 0 {
        (part / whole as f64 * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    }
}

/// `resolveTarget` (ui/shared.js:1074): the manual target while it is priced
/// and not owned, otherwise the next whole item of the build.
pub fn resolve_target(
    db: &ItemDb,
    prefs: &PrefStore,
    build: &[i64],
    owned: &[i64],
    context: &ItemContext,
) -> Option<i64> {
    if manual_mode(prefs) {
        if let Some(target) = flex_target(prefs).filter(|id| db.can_price_item(*id, Some(context)))
        {
            let counts = progress_counts(db, owned);
            if counts.get(&target).copied().unwrap_or(0) <= 0 {
                return Some(target);
            }
        }
    }
    let next = next_targets(db, build, owned, Some(context));
    next.final_.or(next.step)
}

/// `getBuildHotkeys` (ui/shared.js:875): a field that is no string is
/// unbound, and a next key equal to the previous one is unbound on purpose.
pub fn build_hotkeys(prefs: &PrefStore) -> BuildHotkeys {
    let raw: Value = prefs
        .get_json(keys::BUILD_HOTKEYS_V1)
        .unwrap_or(Value::Null);
    BuildHotkeys {
        previous: raw["previous"].as_str().unwrap_or("").to_owned(),
        next: raw["next"].as_str().unwrap_or("").to_owned(),
    }
    .normalized()
}

/// The `global-key` handler of ui/main.js:5886 for one press edge. A press of
/// a bound key moves the companion target one step through the open build
/// entries and stores it as `setManualTarget(id, "hotkey")` does:
/// `flexTarget_v1` first, then `targetMode_v1`. The prefs take the new values
/// at once; the returned mutations are what the caller hands to its write
/// chain, in order.
///
/// Nothing happens outside a game or without an item table
/// (`!wasInGame || !LolData.items`), for a key that is not bound, or when no
/// build entry is open.
pub fn press_build_hotkey(
    prefs: &mut PrefStore,
    items: Option<&ItemDb>,
    live: Option<&Value>,
    key: &str,
) -> Vec<Mutation> {
    let (Some(db), Some(live)) = (items, live.filter(|live| in_game(live))) else {
        return Vec::new();
    };
    if key.is_empty() {
        return Vec::new();
    }
    let hotkeys = build_hotkeys(prefs);
    let direction = if key == hotkeys.previous {
        -1
    } else if key == hotkeys.next {
        1
    } else {
        return Vec::new();
    };
    let owned = owned_ids(live);
    let context = ItemContext::from(&normalize_context(live));
    let champion = live["champion"].as_str();
    let build = active_build(db, prefs, champion, &context);
    let current = if manual_mode(prefs) {
        flex_target(prefs)
    } else {
        resolve_target(db, prefs, &build, &owned, &context)
    };
    let Some(target) = cycle_build_target(db, &build, &owned, current, direction, Some(&context))
    else {
        return Vec::new();
    };
    // `setManualTarget` refuses an item that is no legal target.
    if !db.item_allowed(target, &context, Purpose::Target) {
        return Vec::new();
    }
    let mut writes = Vec::new();
    writes.extend(prefs.set_item(keys::FLEX_TARGET_V1, &target.to_string()));
    writes.extend(prefs.set_item(keys::TARGET_MODE_V1, "manual"));
    writes
}
