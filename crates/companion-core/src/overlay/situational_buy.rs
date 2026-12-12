//! Situational buy alternatives: at most a few short, reasoned options
//! under the normal next-buy target, derived only from confirmed enemy
//! inventories and the Data Dragon tags of the catalog. The signal never
//! claims a measured heal share or damage split (the live payload carries
//! none) and never tells the player to buy; it names observed gear.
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

use super::next_buy::icon_url;
use crate::build::net_cost;
use crate::i18n::{t, Lang};
use crate::items::{ItemContext, ItemDb, ItemMode, Purpose, COMPLETE_MIN_GOLD};

/// Distinct enemies that must carry the tagged gear before a rule fires.
pub const ENEMY_THRESHOLD: u32 = 2;

/// Hard cap of the alternatives under the primary target.
pub const MAX_ALTERNATIVES: usize = 2;

/// Wound options (Mortal Reminder, Morellonomicon, Chempunk Chainsword)
/// plus Thornmail: any of them owned, in the active build or the current
/// target already covers the wound answer.
const WOUND_IDS: [i64; 4] = [3033, 3165, 6609, 3075];

/// Penetration options (Mortal Reminder, Lord Dominik's Regards,
/// Serylda's Grudge) plus Black Cleaver: any of them owned, in the active
/// build or the current target leaves no competing penetration option.
const PENETRATION_IDS: [i64; 4] = [3033, 3036, 6694, 3071];

/// Why an alternative is shown. The texts stay with the i18n catalog; the
/// model only carries the key and the number of distinct enemies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SituationalSignal {
    /// At least two enemies carry a finished `LifeSteal` item.
    EnemyLifesteal,
    /// At least two enemies carry a finished `Armor` item.
    EnemyArmor,
}

impl SituationalSignal {
    /// The i18n dictionary key of the reason sentence (`{n}` = enemies).
    pub fn reason_key(&self) -> &'static str {
        match self {
            Self::EnemyLifesteal => "live.buy.enemyLifesteal",
            Self::EnemyArmor => "live.buy.enemyArmor",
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
    if context.mode == ItemMode::Unknown {
        return Vec::new();
    }
    let Some(own_team) = live["team"]
        .as_str()
        .filter(|team| matches!(*team, "ORDER" | "CHAOS"))
    else {
        return Vec::new();
    };
    if patch_conflict(live, db, context) {
        return Vec::new();
    }
    let Some(target_item) = db.item(target) else {
        return Vec::new();
    };
    let has = |tag: &str| target_item.tags.iter().any(|t| t == tag);
    let (damage, crit, spell) = (has("Damage"), has("CriticalStrike"), has("SpellDamage"));
    // The conservative rule table: physical-critical, physical without
    // critical, or magical without physical. A hybrid target (Damage and
    // SpellDamage) matches no row.
    let lifesteal_candidate = if damage && crit && !spell {
        Some(3033)
    } else if damage && !crit && !spell {
        Some(6609)
    } else if spell && !damage {
        Some(3165)
    } else {
        None
    };
    let armor_candidate = if damage && crit && !spell {
        Some(3036)
    } else if damage && !crit && !spell {
        Some(6694)
    } else {
        None
    };
    if lifesteal_candidate.is_none() && armor_candidate.is_none() {
        return Vec::new();
    }

    let evidence = enemy_evidence(live, db, context, own_team);
    if evidence.lifesteal < ENEMY_THRESHOLD && evidence.armor < ENEMY_THRESHOLD {
        return Vec::new();
    }
    let blocked: BTreeSet<i64> = owned
        .iter()
        .chain(build.iter())
        .chain(std::iter::once(&target))
        .copied()
        .collect();

    let mut out: Vec<AlternativeBuy> = Vec::new();
    // Wounds before armor; Mortal Reminder (3033) and Lord Dominik's
    // Regards (3036) never appear together.
    if let Some(id) = lifesteal_candidate {
        if evidence.lifesteal >= ENEMY_THRESHOLD {
            if let Some(alt) = candidate(
                id,
                db,
                context,
                owned,
                &blocked,
                SituationalSignal::EnemyLifesteal,
                evidence.lifesteal,
            ) {
                out.push(alt);
            }
        }
    }
    if let Some(id) = armor_candidate {
        if evidence.armor >= ENEMY_THRESHOLD
            && !out.iter().any(|alt| alt.item_id == 3033 && id == 3036)
        {
            if let Some(alt) = candidate(
                id,
                db,
                context,
                owned,
                &blocked,
                SituationalSignal::EnemyArmor,
                evidence.armor,
            ) {
                out.push(alt);
            }
        }
    }
    out.truncate(MAX_ALTERNATIVES);
    out
}

/// The candidate gate: known, complete, mode-allowed, priceable, tagged
/// as the remedy it claims to be, and not already owned, planned, the
/// current target or covered by a competing option.
fn candidate(
    id: i64,
    db: &ItemDb,
    context: &ItemContext,
    owned: &[i64],
    blocked: &BTreeSet<i64>,
    signal: SituationalSignal,
    enemy_count: u32,
) -> Option<AlternativeBuy> {
    if blocked.contains(&id) {
        return None;
    }
    let item = db.item(id)?;
    if !confirmed_complete(db, context, id) || !db.can_price_item(id, Some(context)) {
        return None;
    }
    // The remedy tag: the wound items deal their damage type; every
    // penetration candidate is a physical item.
    let remedy_tag = if id == 3165 { "SpellDamage" } else { "Damage" };
    if !item.tags.iter().any(|tag| tag == remedy_tag) {
        return None;
    }
    // 3033 sits in both sets: as a wound candidate it is also blocked by
    // an owned penetration option, and the penetration candidates are
    // blocked by an owned wound option only through 3033 itself.
    let sets: [&[i64]; 2] = match signal {
        SituationalSignal::EnemyLifesteal => {
            if id == 3033 {
                [&WOUND_IDS, &PENETRATION_IDS]
            } else {
                [&WOUND_IDS, &[]]
            }
        }
        SituationalSignal::EnemyArmor => [&PENETRATION_IDS, &[]],
    };
    if sets
        .iter()
        .any(|ids| ids.iter().any(|other| blocked.contains(other)))
    {
        return None;
    }
    let net = net_cost(db, id, owned, Some(context))?.max(0);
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
        net_cost: net,
    })
}

/// A confirmed complete item: final, not consumable, at least
/// [`COMPLETE_MIN_GOLD`] gold and a legal direct purchase target in the
/// mode (which also pins the asset patch and the map).
fn confirmed_complete(db: &ItemDb, context: &ItemContext, id: i64) -> bool {
    let Some(item) = db.item(id) else {
        return false;
    };
    item.is_final
        && !item.consumable
        && item.gold >= COMPLETE_MIN_GOLD
        && db.item_allowed(id, context, Purpose::Target)
}

#[derive(Default)]
struct Evidence {
    lifesteal: u32,
    armor: u32,
}

/// Distinct confirmed enemies per tag. Only the confirmed opposite side
/// counts: `isMe` explicitly false, a non-empty globally unique player
/// key and a verified (non-null) inventory. One hit per player per tag,
/// whatever the inventory holds across slots.
fn enemy_evidence(live: &Value, db: &ItemDb, context: &ItemContext, own_team: &str) -> Evidence {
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
        let Some(items) = player["items"].as_array() else {
            continue;
        };
        let mut lifesteal = false;
        let mut armor = false;
        let mut unknown = false;
        for entry in items {
            let Some(id) = entry["id"].as_i64() else {
                unknown = true;
                break;
            };
            match entry["count"].as_i64() {
                // A depleted trinket says nothing about the other slots.
                Some(0) => continue,
                Some(1..) => {}
                _ => {
                    unknown = true;
                    break;
                }
            }
            if !confirmed_complete(db, context, id) {
                continue;
            }
            let item = db.item(id).expect("confirmed items exist in the table");
            lifesteal |= item.tags.iter().any(|tag| tag == "LifeSteal");
            armor |= item.tags.iter().any(|tag| tag == "Armor");
        }
        if unknown {
            continue;
        }
        evidence.lifesteal += u32::from(lifesteal);
        evidence.armor += u32::from(armor);
    }
    evidence
}

/// A patch conflict between the live payload and the item rules: the
/// payload's patch family (`16.24` of `16.24.1`) disagrees with the
/// context pin or with the patch the table prices with.
fn patch_conflict(live: &Value, db: &ItemDb, context: &ItemContext) -> bool {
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
