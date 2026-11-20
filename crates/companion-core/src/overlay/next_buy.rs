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

use crate::build::{
    component_gold_rows, credit_tree, cycle_build_target, effective_build, net_cost, next_targets,
    owned_counts,
};
use crate::context::normalize_context;
use crate::i18n::{t as tr, ui_lang, Lang};
use crate::items::{Item, ItemContext, ItemDb, Purpose};
use crate::prefs::{keys, BuildHotkeys, Mutation, PrefStore};

/// Default of the opacity slider when the key is absent (ui/overlay.js:70).
pub const DEFAULT_OPACITY_PERCENT: f64 = 55.0;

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
}

impl NextBuyModel {
    /// `render(p)` of ui/overlay.js:356-439 for the latest `live` payload.
    /// Visibility (master switch, `itemProgress_v1`, hold key, freshness) is
    /// the shell's decision, not the model's.
    pub fn build(live: Option<&Value>, items: Option<&ItemDb>, prefs: &PrefStore) -> Self {
        let lang = ui_lang(prefs);
        let icon_mode = prefs.get(keys::OVERLAY_ITEM_MODE_V1) == Some("icon");
        let (view, emptied) = match (live.filter(|live| in_game(live)), items) {
            (Some(live), Some(db)) => view_of(live, db, prefs, lang, icon_mode),
            _ => (View::Hidden, false),
        };
        Self {
            view,
            emptied,
            icon_mode,
            opacity_percent: prefs
                .get_number(keys::OVERLAY_OPACITY_V1)
                .unwrap_or(DEFAULT_OPACITY_PERCENT),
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
) -> (View, bool) {
    let owned = owned_ids(live);
    let gold = live["gold"].as_f64().unwrap_or(0.0);
    let game = normalize_context(live);
    let context = ItemContext::from(&game);
    let champion = live["champion"].as_str();
    let build = active_build(db, prefs, champion, &context);

    let target = resolve_target(db, prefs, &build, &owned, &context)
        .filter(|id| db.item_allowed(*id, &context, Purpose::Target));
    let Some(target) = target else {
        if !build.is_empty() {
            // The build is fully bought.
            return (View::Hidden, true);
        }
        // A saved build can be unverified rather than gone, when the mode is
        // unknown or the item data does not vouch for it.
        let reason = if game.mode == "UNKNOWN" {
            "live.buildContextUnknown"
        } else if !active_build_source(prefs, champion).list.is_empty() {
            "live.buildUnverified"
        } else {
            "live.noBuild"
        };
        let note = format!("{} G \u{2014} {}", gold.floor() as i64, tr(reason, lang));
        return (View::Note(note), false);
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
    (
        View::Rows {
            target: target_row,
            components,
        },
        false,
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

/// JS `Math.round`: halves go up.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// `iconUrl(id) || itemIconUrl(id)` (ui/shared.js:399, :429): the Data Dragon
/// file of the item at the asset patch it was normalized for.
fn icon_url(db: &ItemDb, id: i64) -> Option<String> {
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
    let (separator, min_digits) = match lang {
        Lang::En | Lang::Ko => (",", 4),
        Lang::De => (".", 4),
        Lang::Es => (".", 5),
        Lang::Fr => ("\u{202f}", 4),
    };
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::new();
    if digits.len() >= min_digits {
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                grouped.push_str(separator);
            }
            grouped.push(digit);
        }
    } else {
        grouped = digits;
    }
    if value < 0 {
        format!("-{grouped}")
    } else {
        grouped
    }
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
            .with_champion_slugs(meta.map(champion_slugs).unwrap_or_default()),
    )
}

/// `LolData.REVALIDATE_BACKOFF_MS` (ui/shared.js:160): how long after a failed
/// or incomplete load no live tick asks again.
pub const REVALIDATE_BACKOFF: Duration = Duration::from_secs(60);

/// `LolData.VERSION_TTL_MS` (ui/shared.js:159): how long a complete load
/// stands.
pub const VERSION_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// `LolData.itemStatus.state` (ui/shared.js:340, 379, 392), with `available`
/// named `Ready`. A loaded table is `Ready` or `Partial`; `Stale` is a table
/// that could not follow a later request, `Unavailable` is no table at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogStatus {
    Ready,
    Partial,
    Stale,
    Unavailable,
}

impl CatalogStatus {
    /// The status a freshly loaded table gets (ui/shared.js:379): `Ready`
    /// when the optional evidence was complete, else `Partial`. The JS reads
    /// that off the evidence it fetched (`plugin.length > 0` and a catalog row
    /// of type `ItemData`); the `get_item_db` reply carries only the table, so
    /// the evidence is read off what `normalizeItemData` leaves in it: the
    /// plugin url on the items the plugin knows (`provenance.plugin`) and the
    /// catalog url on the items the catalog verifies (`provenance.catalog`).
    /// Evidence rows for no item of the table do not count here.
    pub fn of_table(db: &ItemDb) -> Self {
        let provenance = || db.items().values().map(|item| &item.provenance);
        let plugin = provenance().any(|provenance| provenance.plugin.is_some());
        let catalog = provenance().any(|provenance| provenance.catalog.is_some());
        if plugin && catalog {
            Self::Ready
        } else {
            Self::Partial
        }
    }

    /// `needsEvidence` of the live tick (ui/overlay.js:753): every status but
    /// `Ready` asks for the table again.
    pub fn needs_evidence(self) -> bool {
        self != Self::Ready
    }

    /// How long after the load the next check is due (`_itemNextCheck`,
    /// ui/shared.js:380): the long wait for a complete table, the backoff for
    /// every other one.
    pub fn recheck_after(self) -> Duration {
        match self {
            Self::Ready => VERSION_TTL,
            _ => REVALIDATE_BACKOFF,
        }
    }
}

/// `LolData.champs` reduced to what items read: champion id -> slug.
fn champion_slugs(meta: &Value) -> BTreeMap<i64, String> {
    meta["champions"]
        .as_object()
        .map(|champions| {
            champions
                .iter()
                .filter_map(|(id, champion)| {
                    let slug = champion["slug"].as_str().filter(|slug| !slug.is_empty())?;
                    Some((id.parse().ok()?, slug.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The item ids of the live payload's `items` (`p.items || []`).
pub fn owned_ids(live: &Value) -> Vec<i64> {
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
pub struct BuildSource {
    pub list: Vec<i64>,
    pub off: Vec<i64>,
}

/// `activeBuildSource` (ui/shared.js:1134): the champion's favourite (or
/// active) build while the picked champion is the live one, else the default
/// build.
pub fn active_build_source(prefs: &PrefStore, live_champion: Option<&str>) -> BuildSource {
    let builds: Value = prefs.get_json(keys::BUILDS_V2).unwrap_or(Value::Null);
    let current: Value = prefs.get_json(keys::CURRENT_CHAMP).unwrap_or(Value::Null);
    let live_champion = live_champion.filter(|name| !name.is_empty());
    let picked_is_live = live_champion.is_none_or(|name| current["name"].as_str() == Some(name));
    if current.is_object() && picked_is_live {
        let id = match &current["id"] {
            Value::Number(number) => Some(number.to_string()),
            Value::String(text) => Some(text.clone()),
            _ => None,
        };
        if let Some(container) = id.and_then(|id| builds["perChamp"].get(&id)) {
            let list = container["builds"].as_array();
            // A favourite takes priority over the active build.
            let favourite =
                list.and_then(|list| list.iter().find(|build| js_truthy(&build["fav"])));
            let active = container["active"]
                .as_u64()
                .and_then(|index| list.and_then(|list| list.get(index as usize)));
            if let Some(build) = favourite.or(active) {
                let items = ids_of(&build["items"]);
                if !items.is_empty() {
                    return BuildSource {
                        list: items,
                        off: ids_of(&build["off"]),
                    };
                }
            }
        }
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
    let favourite = list.and_then(|list| list.iter().find(|build| js_truthy(&build["fav"])));
    let active = container["active"]
        .as_u64()
        .and_then(|index| list.and_then(|list| list.get(index as usize)));
    let build = favourite.or(active)?;
    (!ids_of(&build["items"]).is_empty()).then_some(id)
}

fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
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
            let mut counts = owned_counts(owned);
            for id in owned {
                credit_tree(db, *id, &mut counts);
            }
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
