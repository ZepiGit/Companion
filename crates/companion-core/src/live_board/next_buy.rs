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
use crate::items::{ItemContext, ItemDb};
use crate::live_board::facts::TeamFacts;
use crate::overlay::item_diff::inventory_slots;
use crate::overlay::next_buy::{active_build, percent, shown_target};
use crate::overlay::situational_buy::{contextual_alternatives, SituationalSignal};
use crate::prefs::{keys, PrefStore};
use crate::rec_model::Img;

/// The target track exists only with both a known purse and a known price.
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
    pub source: String,
    /// Gold missing from the same purse as the primary target.
    pub detail: String,
    pub item_id: i64,
    pub enemy_count: u32,
    pub reason_key: &'static str,
}

/// What the card's hosts hold.
#[derive(Debug, Clone, PartialEq)]
pub struct NextBuyView {
    /// The currently displayed whole-item target, when one is legal.
    pub target_id: Option<i64>,
    /// The target's net cost after known owned components.
    pub target_net: Option<i64>,
    pub inventory_unknown: bool,
    pub spike_remaining: Option<usize>,
    /// Dynamic situational evidence has expired and must not be reactivated by a gold refresh.
    pub stale: bool,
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
            target_id: None,
            target_net: None,
            inventory_unknown: false,
            spike_remaining: None,
            stale: false,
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
    pub owned: Option<&'a [i64]>,
    pub gold: Option<f64>,
    /// The current live snapshot the situational alternatives read
    /// (`team` + `players` + `gamePatch`); `None` shows none.
    pub live: Option<&'a Value>,
    /// The accepted live recommendation, used only for contextual candidates.
    pub rec: Option<&'a Value>,
    /// Shared live facts for the current snapshot.
    pub team: &'a TeamFacts,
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

/// The original wire shape used the flat list as the authoritative build
/// progress. New snapshots can also prove it against the local player's slots.
pub(super) fn owned_items(live: &Value) -> Option<Vec<i64>> {
    let mut ids = live["items"]
        .as_array()?
        .iter()
        .map(|id| id.as_i64().filter(|id| *id >= 0))
        .collect::<Option<Vec<_>>>()?;
    if live.get("players").is_none() && live.get("validity").is_none() {
        return Some(ids);
    }
    let mut local = live["players"]
        .as_array()?
        .iter()
        .filter(|p| p["isMe"] == true);
    let me = local.next()?;
    if local.next().is_some() || me["team"] != live["team"] {
        return None;
    }
    let items = me["items"].as_array()?;
    let slots = inventory_slots(items)?;
    if live.get("validity").is_some() {
        // The flat compatibility list may retain empty slots (ID 0), while the
        // validated slot projection deliberately omits them. Compare only
        // occupied IDs so an otherwise valid snapshot is not downgraded.
        let mut flat = ids
            .into_iter()
            .filter(|id| {
                *id != 0
                    && items.iter().any(|entry| {
                        entry["id"].as_i64() == Some(*id)
                            && entry["count"].as_i64().unwrap_or(0) > 0
                    })
            })
            .collect::<Vec<_>>();
        let mut slotted = slots
            .iter()
            .flatten()
            .map(|slot| slot.id as i64)
            .collect::<Vec<_>>();
        flat.sort_unstable();
        slotted.sort_unstable();
        if flat != slotted {
            return None;
        }
        ids = slotted;
    }
    Some(ids)
}

fn gold_gap(gold: Option<f64>, net: i64, lang: Lang) -> String {
    match gold {
        None => t("live.buy.goldUnknown", lang).into_owned(),
        Some(value) if value >= net as f64 => t("live.buyable", lang).into_owned(),
        Some(value) => {
            t("live.goldToGo", lang).replace("{g}", &js_number_string((net as f64 - value).ceil()))
        }
    }
}

fn source(signal: SituationalSignal, input: &GoldInputs<'_>, db: &ItemDb) -> String {
    let lang = input.lang;
    let enemy = &input.team.sides[1];
    let mut section = None;
    let key = match signal {
        SituationalSignal::EnemyArmor
        | SituationalSignal::EnemyLifesteal
        | SituationalSignal::EnemyMagicResist => "live.buy.inventorySource",
        SituationalSignal::HealingPotential => "live.buy.estimateSource",
        SituationalSignal::PhysicalProfile(name) | SituationalSignal::MagicProfile(name) => {
            section = Some(name);
            if enemy.damage.as_ref().is_some_and(|damage| damage.estimated) {
                "live.buy.estimateSource"
            } else {
                "live.buy.damageSource"
            }
        }
        SituationalSignal::NoFrontline(name) => {
            section = Some(name);
            "live.buy.traitsSource"
        }
    };
    let mut text = t(key, lang).replace("{patch}", enemy.source_patch.as_deref().unwrap_or("–"));
    if let Some(patch) = db.rules_patch() {
        text.push_str(" · Data Dragon ");
        text.push_str(patch);
    }
    if let (Some(rec), Some(section)) = (input.rec, section) {
        text.push_str(" · ");
        text.push_str(&super::panel::source_text(rec, section, lang));
        text.push_str(" · ");
        text.push_str(&t(
            if rec["patchStatus"] == "current" {
                "rec.current"
            } else {
                "rec.freshnessUnknown"
            },
            lang,
        ));
    }
    text
}

/// `updateGoldTarget(currentGold)` for the current inventory.
pub fn update_gold_target(view: &mut NextBuyView, store: &PrefStore, input: &GoldInputs<'_>) {
    view.renders += 1;
    let lang = input.lang;
    let context = input.context;
    view.inventory_unknown = input.live.is_some() && input.owned.is_none();
    let owned = input.owned.unwrap_or_default();
    let build = input
        .db
        .map(|db| active_build(db, store, input.live_champion, context))
        .unwrap_or_default();
    let shown = input.db.and_then(|db| {
        let id = shown_target(db, store, &build, input.owned?, context)?;
        db.item(id).map(|item| (id, item, db))
    });
    let Some((target, item, db)) = shown else {
        view.target_id = None;
        view.target_net = None;
        view.progress = None;
        view.track = None;
        view.components.clear();
        view.then.clear();
        view.row_hidden = true;
        view.components_hidden = true;
        view.then_hidden = true;
        view.alternatives.clear();
        return;
    };
    let net = net_cost(db, target, owned, Some(context)).map(|cost| cost.max(0));
    view.target_id = Some(target);
    view.target_net = net;
    let gold = input.gold.filter(|g| g.is_finite() && *g >= 0.0);
    let progress = gold.zip(net).map(|(gold, net)| percent(gold, net));
    view.row_hidden = false;
    view.name = item.name.clone();
    view.total = format!("{} g", grouped_number(item.gold, lang));
    view.gold = net.map_or_else(
        || t("rec.sectionUnavailable", lang).into_owned(),
        |cost| gold_gap(gold, cost, lang),
    );
    view.progress =
        progress.map(|pct| format!("transform: scaleX({});", js_number_string(pct / 100.0)));
    view.track = progress.map(|pct| TrackAria {
        label: format!("{} · {}", item.name, view.gold),
        now: js_number_string(pct.round()),
    });
    view.icon = item_icon(input.assets, target);
    view.icon_alt = item.name.clone();
    view.icon_sets += 1;
    view.tag = live_build_label(store, input.live_champion, lang);

    let rows: Vec<ComponentRow> = gold
        .into_iter()
        .flat_map(|gold| component_gold_rows(db, target, owned, Some(gold), Some(context)))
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
            let pct = percent(row.gold_before, row.cost);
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
    view.held = gold.map_or_else(String::new, |value| {
        t("live.heldGold", lang)
            .replace("{g}", &crate::rec_model::locale_number(value.floor(), lang))
    });

    let remaining = remaining_build_targets(db, &build, owned, None);
    let then = match remaining.iter().position(|id| *id == target) {
        Some(index) => &remaining[index + 1..],
        None => &remaining[..],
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
    view.alternatives = if view.stale {
        Vec::new()
    } else {
        match input.live {
            Some(live) => contextual_alternatives(
                live,
                db,
                context,
                owned,
                &build,
                target,
                Some((input.team, input.rec)),
            )
            .into_iter()
            .enumerate()
            .map(|(index, alt)| AlternativeRow {
                img: Img::new(item_icon(input.assets, alt.item_id), None, Some(&alt.name)),
                reason: alt.reason_text(lang),
                name: alt.name,
                reason_id: format!("next-alt-reason-{index}"),
                source: source(alt.signal, input, db),
                detail: gold_gap(gold, alt.net_cost, lang),
                item_id: alt.item_id,
                enemy_count: alt.enemy_count,
                reason_key: alt.reason_key,
            })
            .collect(),
            None => Vec::new(),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn slot_evidence_distinguishes_empty_missing_conflicting_and_spent_stacks() {
        let mut live = json!({
            "validity":{"gold":true}, "team":"ORDER", "items":[],
            "players":[{"team":"ORDER", "isMe":true, "items":[]}]
        });
        assert_eq!(owned_items(&live), Some(Vec::new()));
        live["players"][0]["items"] = Value::Null;
        assert_eq!(owned_items(&live), None);
        live["players"][0]["items"] = json!([
            {"id":3340,"slot":6,"count":0}, {"id":1058,"slot":0,"count":1}
        ]);
        assert_eq!(owned_items(&live), None);
        live["items"] = json!([1058, 3340]);
        assert_eq!(owned_items(&live), Some(vec![1058]));
        live["players"][0]["items"][0] = json!({"id":3340,"slot":0,"count":1});
        assert_eq!(owned_items(&live), None);
        live["players"][0]["items"][0]["slot"] = json!(6);
        let duplicate = live["players"][0].clone();
        live["players"].as_array_mut().unwrap().push(duplicate);
        assert_eq!(owned_items(&live), None);
    }
}
