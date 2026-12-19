//! Situational alternatives under the normal target. Confirmed enemy gear
//! takes priority over an estimated kit or a team profile. An item tag is
//! evidence of a purchase, not of measured healing or total resistance.
//!
//! An enemy item counts as evidence only when it is a confirmed complete
//! item for the mode: mode-allowed (`Purpose::Target`), `is_final`,
//! not consumable and at least [`COMPLETE_MIN_GOLD`] gold, the same
//! threshold the item search uses. Starters (Doran's Blade, 450 g),
//! elixirs (consumable, 500 g) and cheap finished boots (Steelcaps,
//! 1200 g) therefore never count, however final they are.
//!
//! The candidate ids are the small catalog-pinned table of the feature
//! plan (Data Dragon 16.24.1): 3072/3153 carry `LifeSteal`, 3143/3075
//! carry `Armor`, 3036 carries `ArmorPenetration`, and 3033/3165/6609
//! name wounds in their descriptions. There is no anti-heal tag in the
//! catalog, so no description search happens here.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::item_diff::inventory_slots;
use super::next_buy::icon_url;
use crate::build::net_cost;
use crate::i18n::{t, Lang};
use crate::items::{ItemContext, ItemDb, ItemMode, Purpose, COMPLETE_MIN_GOLD};
use crate::live_board::{facts, Channel, TeamFacts};

/// Distinct enemies that must carry the tagged gear before a rule fires.
pub const ENEMY_THRESHOLD: u32 = 2;

/// Hard cap of the alternatives under the primary target.
pub const MAX_ALTERNATIVES: usize = 2;

/// Wound options (Mortal Reminder, Morellonomicon, Chempunk Chainsword)
/// plus Thornmail: any of them owned, in the active build or the current
/// target already covers the wound answer.
pub(crate) const WOUND_IDS: [i64; 4] = [3033, 3165, 6609, 3075];

/// Penetration options (Mortal Reminder, Lord Dominik's Regards,
/// Serylda's Grudge) plus Black Cleaver: any of them owned, in the active
/// build or the current target leaves no competing penetration option.
const PENETRATION_IDS: [i64; 5] = [3033, 3036, 6694, 3071, 3302];
// Percent penetration and MR reduction, not flat penetration or recipe pieces.
const MAGIC_PENETRATION_IDS: [i64; 5] = [3135, 3137, 3302, 4010, 8010];

/// Why an alternative is shown. The texts stay with the i18n catalog; the
/// model only carries the key and the number of distinct enemies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SituationalSignal {
    /// At least two enemies carry a finished `LifeSteal` item.
    EnemyLifesteal,
    /// At least two enemies carry a finished `Armor` item.
    EnemyArmor,
    EnemyMagicResist,
    HealingPotential,
    PhysicalProfile(&'static str),
    MagicProfile(&'static str),
    NoFrontline(&'static str),
}

impl SituationalSignal {
    /// The i18n dictionary key of the reason sentence (`{n}` = enemies).
    pub fn reason_key(&self) -> &'static str {
        match self {
            Self::EnemyLifesteal => "live.buy.enemyLifesteal",
            Self::EnemyArmor => "live.buy.enemyArmor",
            Self::EnemyMagicResist => "live.buy.enemyMagicResist",
            Self::HealingPotential => "live.buy.healingPotential",
            Self::PhysicalProfile(_) => "live.buy.physicalProfile",
            Self::MagicProfile(_) => "live.buy.magicProfile",
            Self::NoFrontline(_) => "live.buy.noFrontline",
        }
    }

    /// The localized reason sentence with the enemy count filled in. A key
    /// the catalog does not carry yet reads as the key itself, like every
    /// other `t` lookup in this crate.
    pub fn localized(&self, lang: Lang, enemy_count: u32) -> String {
        t(self.reason_key(), lang).replace("{n}", &enemy_count.to_string())
    }
}

/// One situational alternative under the primary target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlternativeBuy {
    pub item_id: i64,
    pub name: String,
    /// Data Dragon icon URL (the renderer only asks for it in icon mode).
    pub icon_url: Option<String>,
    pub signal: SituationalSignal,
    /// The i18n key of the reason; kept next to the signal so renderers
    /// that only hold this row can localize without the enum match.
    pub reason_key: &'static str,
    /// How many distinct enemies carry the tagged complete item.
    pub enemy_count: u32,
    /// Net cost against the owned components, independent of the primary
    /// target's purse.
    pub net_cost: i64,
}

impl AlternativeBuy {
    /// The localized reason sentence for this alternative.
    pub fn reason_text(&self, lang: Lang) -> String {
        self.signal.localized(lang, self.enemy_count)
    }
}

/// The pure decision: which alternatives, if any, the confirmed enemy
/// inventories justify under `target`.
///
/// `live` is the current live payload (`team`, `players` with `key`,
/// `team`, `isMe` and `items: [{id, count, slot}]`, optionally
/// `gamePatch`). `owned` and `build` are the player's owned ids and the
/// active build's item ids; `target` is the already resolved primary
/// target. Anything unconfirmed — a missing own side, an unknown mode,
/// a patch conflict, a hybrid (physical + magical) target, an ambiguous
/// or duplicated enemy row, a null inventory, an illegal, owned, planned
/// or competing item — yields no evidence and no alternative.
pub fn alternatives(
    live: &Value,
    db: &ItemDb,
    context: &ItemContext,
    owned: &[i64],
    build: &[i64],
    target: i64,
) -> Vec<AlternativeBuy> {
    contextual_alternatives(live, db, context, owned, build, target, None)
}

/// The board already has validated team facts and a session-bound recommendation.
/// The compact overlay only has the live inventories.
pub(crate) fn contextual_alternatives(
    live: &Value,
    db: &ItemDb,
    context: &ItemContext,
    owned: &[i64],
    build: &[i64],
    target: i64,
    board: Option<(&TeamFacts, Option<&Value>)>,
) -> Vec<AlternativeBuy> {
    if matches!(context.mode, ItemMode::Unknown | ItemMode::Arena)
        || !db.can_price_item(target, Some(context))
        || patch_conflict(live, db, context)
    {
        return Vec::new();
    }
    let Some(own_team) = live["team"]
        .as_str()
        .filter(|s| matches!(*s, "ORDER" | "CHAOS"))
    else {
        return Vec::new();
    };
    let Some(item) = db.item(target) else {
        return Vec::new();
    };
    let has = |tag: &str| item.tags.iter().any(|t| t == tag);
    let (wound, penetration, damage_tag) = match (has("Damage"), has("SpellDamage")) {
        (true, false) if has("CriticalStrike") => (3033, 3036, "Damage"),
        (true, false) => (6609, 6694, "Damage"),
        (false, true) => (3165, 3135, "SpellDamage"),
        _ => return Vec::new(),
    };
    let evidence = enemy_evidence(live, db, context, own_team);
    let mut blocked: BTreeSet<i64> = owned.iter().chain(build).copied().collect();
    blocked.insert(target);
    let mut out = Vec::new();
    let (resist, signal) = if penetration == 3135 {
        (evidence.magic_resist, SituationalSignal::EnemyMagicResist)
    } else {
        (evidence.armor, SituationalSignal::EnemyArmor)
    };
    for (id, count, reason) in [
        (wound, evidence.lifesteal, SituationalSignal::EnemyLifesteal),
        (penetration, resist, signal),
    ] {
        if count >= ENEMY_THRESHOLD {
            if let Some(alt) = candidate(id, db, context, owned, &blocked, reason, count) {
                blocked.insert(id);
                out.push(alt);
            }
        }
    }
    let Some((team, rec)) =
        board.filter(|(team, _)| team.roster_ok && out.len() < MAX_ALTERNATIVES)
    else {
        return out;
    };
    let [ally, enemy] = &team.sides;
    let aram = matches!(context.mode, ItemMode::Aram | ItemMode::Mayhem);
    if aram && enemy.stale == Some(false) && evidence.lifesteal < ENEMY_THRESHOLD {
        if let Some(kit) = enemy
            .kit
            .as_ref()
            .filter(|kit| kit.heal >= 2 || kit.heal_top)
        {
            if let Some(alt) = candidate(
                wound,
                db,
                context,
                owned,
                &blocked,
                SituationalSignal::HealingPotential,
                u32::from(kit.heal),
            ) {
                blocked.insert(wound);
                out.push(alt);
            }
        }
    }
    let Some(rec) = rec.filter(|rec| {
        out.len() < MAX_ALTERNATIVES && rec["stale"] != true && rec["patchStatus"] != "stale"
    }) else {
        return out;
    };
    // Class tags do not establish measured damage on Rift. Use them only for
    // a versioned frontline estimate and only in roles that can provide one.
    let support_front = context.mode == ItemMode::Rift
        && ally.frontline == Some(0)
        && live["traitsSource"]["provider"] == "Data Dragon"
        && live["traitsSource"]["version"]
            .as_str()
            .is_some_and(|v| Some(v) == db.rules_patch())
        && matches!(
            live["position"]
                .as_str()
                .and_then(crate::context::canonical_role),
            Some("TOP" | "JUNGLE" | "SUPPORT")
        );
    let channel = enemy.dominant.filter(|_| {
        aram && enemy.damage.as_ref().is_some_and(|damage| {
            damage.available == [true; 3] && (!damage.estimated || enemy.stale == Some(false))
        })
    });
    if channel.is_none() && !support_front {
        return out;
    }
    let ids = |section| crate::rec_model::list(rec, section).iter();
    let candidates = ids("late")
        .map(|v| ("late", v))
        .chain(ids("core").flat_map(|row| {
            crate::rec_model::list(row, "ids")
                .iter()
                .map(|v| ("core", v))
        }))
        .chain(ids("itemRecommendations").map(|row| ("itemRecommendations", &row["id"])));
    let behind = context.mode == ItemMode::Rift
        && facts::item_delta(live, db).is_some_and(|delta| delta < 0.0);
    let mut best: Option<AlternativeBuy> = None;
    for (section, value) in candidates {
        if rec["provenance"][section]["stale"] == true
            || rec["sections"][section]["status"] == "unavailable"
        {
            continue;
        }
        let Some(id) = value.as_i64() else { continue };
        let Some(item) = db.item(id) else { continue };
        let has = |name: &str| item.tags.iter().any(|t| t == name);
        if !has(damage_tag) && (has("Damage") || has("SpellDamage")) {
            continue;
        }
        let reason = match channel {
            Some(Channel::Physical) => SituationalSignal::PhysicalProfile(section),
            Some(Channel::Magic) => SituationalSignal::MagicProfile(section),
            None => SituationalSignal::NoFrontline(section),
        };
        let Some(alt) = candidate(id, db, context, owned, &blocked, reason, 0) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|current| alt.net_cost < current.net_cost)
        {
            best = Some(alt);
        }
        if !behind {
            break;
        }
    }
    out.extend(best);
    out
}

fn candidate(
    id: i64,
    db: &ItemDb,
    context: &ItemContext,
    owned: &[i64],
    blocked: &BTreeSet<i64>,
    signal: SituationalSignal,
    enemy_count: u32,
) -> Option<AlternativeBuy> {
    if blocked.contains(&id) || !confirmed_complete(db, context, id) {
        return None;
    }
    let item = db.item(id)?;
    let has = |tag: &str| item.tags.iter().any(|t| t == tag);
    let tagged = match signal {
        SituationalSignal::EnemyLifesteal | SituationalSignal::HealingPotential => {
            has(if id == 3165 { "SpellDamage" } else { "Damage" })
        }
        SituationalSignal::EnemyArmor => has("Damage") && has("ArmorPenetration"),
        SituationalSignal::EnemyMagicResist => has("SpellDamage") && has("MagicPenetration"),
        SituationalSignal::PhysicalProfile(_) => has("Armor"),
        SituationalSignal::MagicProfile(_) => has("SpellBlock"),
        SituationalSignal::NoFrontline(_) => has("Health") && (has("Armor") || has("SpellBlock")),
    };
    if !tagged
        || [&WOUND_IDS[..], &PENETRATION_IDS, &MAGIC_PENETRATION_IDS]
            .iter()
            .any(|family| {
                family.contains(&id) && family.iter().any(|other| blocked.contains(other))
            })
    {
        return None;
    }
    Some(AlternativeBuy {
        item_id: id,
        name: if item.name.is_empty() {
            format!("#{id}")
        } else {
            item.name.clone()
        },
        icon_url: icon_url(db, id),
        signal,
        reason_key: signal.reason_key(),
        enemy_count,
        net_cost: net_cost(db, id, owned, Some(context))?.max(0),
    })
}

/// A confirmed complete item: final, not consumable, at least
/// [`COMPLETE_MIN_GOLD`] gold and a legal direct purchase target in the
/// mode (which also pins the asset patch and the map).
pub(crate) fn confirmed_complete(db: &ItemDb, context: &ItemContext, id: i64) -> bool {
    let Some(item) = db.item(id) else {
        return false;
    };
    item.is_final
        && !item.consumable
        && item.gold >= COMPLETE_MIN_GOLD
        && db.item_allowed(id, context, Purpose::Target)
}

#[derive(Default)]
pub(crate) struct Evidence {
    pub(crate) lifesteal: u32,
    pub(crate) armor: u32,
    pub(crate) magic_resist: u32,
}

/// Distinct confirmed enemies per tag. Only the confirmed opposite side
/// counts: `isMe` explicitly false, a non-empty globally unique player
/// key and a verified (non-null) inventory. One hit per player per tag,
/// whatever the inventory holds across slots.
pub(crate) fn enemy_evidence(
    live: &Value,
    db: &ItemDb,
    context: &ItemContext,
    own_team: &str,
) -> Evidence {
    let enemy_team = if own_team == "ORDER" {
        "CHAOS"
    } else {
        "ORDER"
    };
    let Some(players) = live["players"].as_array() else {
        return Evidence::default();
    };
    // First pass: count keys across ALL players, whatever team or `isMe`
    // a row claims. A key carried by two rows anywhere — on both teams,
    // or with conflicting `isMe` — is ambiguous and none of its rows
    // counts, even an otherwise eligible enemy row.
    let mut key_rows: BTreeMap<&str, usize> = BTreeMap::new();
    for player in players {
        if let Some(key) = player["key"].as_str().filter(|key| !key.is_empty()) {
            *key_rows.entry(key).or_default() += 1;
        }
    }
    let mut evidence = Evidence::default();
    for player in players {
        if player["team"].as_str() != Some(enemy_team) || player["isMe"] != Value::Bool(false) {
            continue;
        }
        let Some(key) = player["key"].as_str().filter(|key| !key.is_empty()) else {
            continue;
        };
        if key_rows.get(key) != Some(&1) {
            continue;
        }
        // A null or malformed inventory is unknown, never empty evidence.
        let Some(slots) = player["items"]
            .as_array()
            .and_then(|items| inventory_slots(items))
        else {
            continue;
        };
        let mut lifesteal = false;
        let mut armor = false;
        let mut magic_resist = false;
        for slot in slots.iter().flatten() {
            let id = slot.id as i64;
            if !confirmed_complete(db, context, id) {
                continue;
            }
            if let Some(item) = db.item(id) {
                lifesteal |= item.tags.iter().any(|tag| tag == "LifeSteal");
                armor |= item.tags.iter().any(|tag| tag == "Armor");
                magic_resist |= item.tags.iter().any(|tag| tag == "SpellBlock");
            }
        }
        evidence.magic_resist += u32::from(magic_resist);
        evidence.lifesteal += u32::from(lifesteal);
        evidence.armor += u32::from(armor);
    }
    evidence
}

/// A patch conflict between the live payload and the item rules: the
/// payload's patch family (`16.24` of `16.24.1`) disagrees with the
/// context pin or with the patch the table prices with.
pub(crate) fn patch_conflict(live: &Value, db: &ItemDb, context: &ItemContext) -> bool {
    fn family(patch: &str) -> (&str, Option<&str>) {
        let mut parts = patch.split('.');
        (parts.next().unwrap_or_default(), parts.next())
    }
    let live_patch = live["gamePatch"]
        .as_str()
        .or_else(|| live["assetVersion"].as_str())
        .filter(|patch| !patch.is_empty());
    let Some(live_patch) = live_patch else {
        return false;
    };
    let pinned = context
        .asset_version
        .as_deref()
        .filter(|patch| !patch.is_empty());
    if let Some(pinned) = pinned {
        return family(live_patch) != family(pinned);
    }
    db.rules_patch()
        .is_some_and(|rules| family(live_patch) != family(rules))
}
