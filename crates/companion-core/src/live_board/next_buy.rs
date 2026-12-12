//! The next-buy card (`updateGoldTarget(currentGold)` of ui/main.js): the
//! target of the active build — or the manual target — with its price, the
//! gold still missing, the progress bar as `transform: scaleX()`, the
//! component rows priced against the purse and the targets after it. The
//! gold logic is `companion_core::build`, the same functions the overlay's
//! next-buy panel runs.

use serde_json::Value;

use crate::assets_url::Assets;
use crate::build::{component_gold_rows, net_cost, remaining_build_targets};
use crate::builds_model::grouped_number;
use crate::format::js_number_string;
use crate::i18n::{t, Lang};
use crate::items::{ItemContext, ItemDb, Purpose};
use crate::overlay::next_buy::{active_build, resolve_target};
use crate::prefs::{keys, PrefStore};
use crate::rec_model::Img;

/// The ARIA of the progress track; the page sets it once a target showed and
/// never takes it back.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackAria {
    pub label: String,
    pub now: String,
}

/// One component row (`componentGoldRow`).
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentRow {
    pub affordable: bool,
    pub img: Img,
    pub name: String,
    pub text: String,
    /// The track: its label, `aria-valuenow` and the fill width.
    pub label: String,
    pub now: String,
    pub width: String,
}

/// One situational alternative of the card (`#next-alternative` rows):
/// the candidate under the normal target with its localized reason. The
/// reason text element carries `reason_id`, which the row references
/// with `aria-describedby`.
#[derive(Debug, Clone, PartialEq)]
pub struct AlternativeRow {
    pub img: Img,
    pub name: String,
    /// The localized reason sentence, enemy count filled in.
    pub reason: String,
    /// DOM id of the reason element (`next-alt-reason-<index>`).
    pub reason_id: String,
    /// The net cost as its own remaining-gold text (`2,900 g`).
    pub detail: String,
    pub item_id: i64,
    pub enemy_count: u32,
    pub reason_key: &'static str,
}

/// What the card's hosts hold.
#[derive(Debug, Clone, PartialEq)]
pub struct NextBuyView {
    pub row_hidden: bool,
    pub components_hidden: bool,
    pub then_hidden: bool,
    pub name: String,
    pub total: String,
    pub gold: String,
    /// The inline style of `#next-progress`.
    pub progress: Option<String>,
    pub track: Option<TrackAria>,
    /// `#next-icon`: its source and `alt`.
    pub icon: Option<String>,
    pub icon_alt: String,
    /// How often the icon got a source set (`setImgSrc`): a failed image
    /// takes a fresh attempt at each.
    pub icon_sets: u64,
    pub tag: String,
    pub components: Vec<ComponentRow>,
    /// Remount key for `#next-components`. A gold pass that rebuilds the same
    /// rows must not remount them.
    pub components_epoch: u64,
    pub held: String,
    pub then: Vec<Img>,
    /// Remount key for `#next-then`, advanced only when the image list changes.
    pub then_epoch: u64,
    /// Situational alternatives under the target; empty whenever no
    /// target shows or no confirmed enemy gear justifies one.
    pub alternatives: Vec<AlternativeRow>,
    /// How often the hosts were built.
    pub renders: u64,
}

impl Default for NextBuyView {
    fn default() -> Self {
        let dash = "\u{2013}".to_owned();
        Self {
            row_hidden: true,
            components_hidden: true,
            then_hidden: true,
            name: dash.clone(),
            total: dash.clone(),
            gold: dash.clone(),
            progress: None,
            track: None,
            icon: None,
            icon_alt: String::new(),
            icon_sets: 0,
            tag: String::new(),
            components: Vec::new(),
            components_epoch: 0,
            held: dash,
            then: Vec::new(),
            then_epoch: 0,
            alternatives: Vec::new(),
            renders: 0,
        }
    }
}

/// What the pass reads besides the stored values.
pub struct GoldInputs<'a> {
    pub assets: &'a Assets,
    pub db: Option<&'a ItemDb>,
    pub lang: Lang,
    /// The champion of the running game while one runs (`#live-champ`).
    pub live_champion: Option<&'a str>,
    /// `activeMatchContext || buildsDataContext()`.
    pub context: &'a ItemContext,
    pub owned: &'a [i64],
    pub gold: f64,
    /// The current live snapshot the situational alternatives read
    /// (`team` + `players` + `gamePatch`); `None` shows none.
    pub live: Option<&'a Value>,
}

pub(crate) fn item_icon(assets: &Assets, id: i64) -> Option<String> {
    assets.icon_url(id).or_else(|| assets.item_icon_url(id))
}

/// `liveBuildLabel(liveName)`: the favourite or the active build of the
/// champion the build comes from, else the generic label.
pub fn live_build_label(store: &PrefStore, live_champion: Option<&str>, lang: Lang) -> String {
    let builds: Value = store.get_json(keys::BUILDS_V2).unwrap_or(Value::Null);
    if let Some(champion) = crate::overlay::next_buy::active_build_champion(store, live_champion) {
        let container = &builds["perChamp"][&champion];
        let list = container["builds"].as_array();
        let favourite = list.and_then(|list| {
            list.iter()
                .find(|build| crate::builds_model::truthy(&build["fav"]))
        });
        if let Some(name) = favourite
            .and_then(|build| build["name"].as_str())
            .filter(|name| !name.is_empty())
        {
            return format!("\u{2605} {name}");
        }
        let active = container["active"]
            .as_u64()
            .and_then(|index| list?.get(index as usize));
        if let Some(name) = active
            .and_then(|build| build["name"].as_str())
            .filter(|name| !name.is_empty())
        {
            return format!("\u{2605} {name}");
        }
    }
    t("live.activeBuild", lang).into_owned()
}

/// `updateGoldTarget(currentGold)` over the card as it stands.
pub fn update_gold_target(view: &mut NextBuyView, store: &PrefStore, input: &GoldInputs<'_>) {
    view.renders += 1;
    let lang = input.lang;
    let context = input.context;
    let build = input
        .db
        .map(|db| active_build(db, store, input.live_champion, context))
        .unwrap_or_default();
    let mut target = None;
    if let Some(db) = input.db {
        if store.get(keys::TARGET_MODE_V1) == Some("manual") {
            let manual: Option<i64> = store.get_json(keys::FLEX_TARGET_V1);
            if let Some(manual) = manual.filter(|id| db.item_allowed(*id, context, Purpose::Target))
            {
                target = Some(manual);
            }
        }
        if target.is_none() {
            target = resolve_target(db, store, &build, input.owned, context);
        }
    }
    let shown = match (target, input.db) {
        (Some(id), Some(db)) if db.item_allowed(id, context, Purpose::Target) => {
            db.item(id).map(|item| (id, item, db))
        }
        _ => None,
    };
    let Some((target, item, db)) = shown else {
        view.row_hidden = true;
        view.components_hidden = true;
        view.then_hidden = true;
        view.alternatives.clear();
        return;
    };
    let net = net_cost(db, target, input.owned, Some(context))
        .unwrap_or(0)
        .max(0);
    let gold = input.gold;
    let missing = (net as f64 - gold).max(0.0);
    let progress = if net > 0 {
        (gold / net as f64 * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    };
    view.row_hidden = false;
    view.name = item.name.clone();
    let total = if item.gold != 0 { item.gold } else { net };
    view.total = format!("{} g", grouped_number(total, lang));
    view.gold = if missing <= 0.0 {
        t("live.buyable", lang).into_owned()
    } else {
        // The page puts the bare number in here, not the localized one.
        t("live.goldToGo", lang).replace("{g}", &js_number_string(missing.ceil()))
    };
    view.progress = Some(format!(
        "transform: scaleX({});",
        js_number_string(progress / 100.0)
    ));
    view.track = Some(TrackAria {
        label: format!("{} \u{b7} {}", item.name, view.gold),
        now: js_number_string(progress.round()),
    });
    view.icon = item_icon(input.assets, target);
    view.icon_alt = item.name.clone();
    view.icon_sets += 1;
    view.tag = live_build_label(store, input.live_champion, lang);

    let rows: Vec<ComponentRow> =
        component_gold_rows(db, target, input.owned, Some(gold), Some(context))
            .into_iter()
            .map(|row| {
                let text = if row.owned {
                    t("live.componentOwned", lang).into_owned()
                } else if row.affordable {
                    t("live.buyable", lang).into_owned()
                } else {
                    t("live.goldToGo", lang).replace(
                        "{g}",
                        &crate::rec_model::locale_number(row.missing.ceil(), lang),
                    )
                };
                let pct = if row.cost > 0 {
                    (row.gold_before / row.cost as f64 * 100.0).clamp(0.0, 100.0)
                } else {
                    100.0
                };
                ComponentRow {
                    affordable: row.affordable,
                    img: Img::new(item_icon(input.assets, row.id), None, Some(&row.name)),
                    label: format!("{} \u{b7} {text}", row.name),
                    name: row.name,
                    text,
                    now: js_number_string(pct.round()),
                    width: format!("width: {}%;", js_number_string(pct)),
                }
            })
            .collect();
    let same_identity = rows.len() == view.components.len()
        && rows
            .iter()
            .zip(&view.components)
            .all(|(new, old)| new.img == old.img && new.name == old.name);
    view.components = rows;
    if !same_identity {
        view.components_epoch += 1;
    }
    view.components_hidden = view.components.is_empty();
    view.held = t("live.heldGold", lang)
        .replace("{g}", &crate::rec_model::locale_number(gold.floor(), lang));

    let remaining = remaining_build_targets(db, &build, input.owned, None);
    let then: Vec<i64> = match remaining.iter().position(|id| *id == target) {
        Some(index) => remaining[index + 1..].to_vec(),
        None => remaining,
    };
    let next_then: Vec<Img> = then
        .iter()
        .map(|id| {
            let name = db
                .item(*id)
                .map(|item| item.name.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| id.to_string());
            Img::new(item_icon(input.assets, *id), None, Some(&name))
        })
        .collect();
    if next_then != view.then {
        view.then_epoch += 1;
    }
    view.then = next_then;
    view.then_hidden = view.then.is_empty();

    // Situational alternatives from the current live snapshot only: the
    // browse recommendation never feeds them, and a missing snapshot
    // (or an unjustified one) clears what a previous pass showed.
    view.alternatives = match input.live {
        Some(live) => crate::overlay::situational_buy::alternatives(
            live,
            db,
            context,
            input.owned,
            &build,
            target,
        )
        .into_iter()
        .enumerate()
        .map(|(index, alt)| AlternativeRow {
            img: Img::new(item_icon(input.assets, alt.item_id), None, Some(&alt.name)),
            name: alt.name.clone(),
            reason: alt.reason_text(lang),
            reason_id: format!("next-alt-reason-{index}"),
            detail: format!("{} g", grouped_number(alt.net_cost, lang)),
            item_id: alt.item_id,
            enemy_count: alt.enemy_count,
            reason_key: alt.reason_key,
        })
        .collect(),
        None => Vec::new(),
    };
}
