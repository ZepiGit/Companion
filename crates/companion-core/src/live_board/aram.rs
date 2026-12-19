//! ARAM reactions use the same inventory evidence and prices as the purchase panel.

use serde_json::Value;

use super::facts::{team_values, TeamFacts};
use crate::context::mode_with_map;
use crate::items::{ItemContext, ItemDb};
use crate::overlay::item_diff::inventory_value;
use crate::overlay::situational_buy::{enemy_evidence, patch_conflict, ENEMY_THRESHOLD, WOUND_IDS};

#[derive(Clone, Debug, PartialEq)]
pub struct AramView {
    pub needs: Vec<Need>,
    pub value: Option<ItemValue>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemValue {
    pub own: f64,
    pub enemy: f64,
    pub delta: f64,
    pub patch_conflict: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub kind: NeedKind,
    pub n: u8,
    pub estimated: bool,
    pub covered: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedKind {
    EnemyLifesteal,
    EnemyArmor,
    EnemyHealing,
    EnemyPoke,
    EnemyEngage,
    NoOwnFrontline,
}

fn wounds(live: &Value, db: &ItemDb, own: &str) -> Option<bool> {
    let mut covered = false;
    for player in live["players"]
        .as_array()?
        .iter()
        .filter(|p| p["team"] == own)
    {
        let items = &player["items"];
        // Even a positive match must not mask a later unknown inventory.
        inventory_value(items, db)?;
        covered |= items.as_array()?.iter().any(|entry| {
            entry["count"].as_i64().is_some_and(|n| n > 0)
                && entry["id"]
                    .as_i64()
                    .is_some_and(|id| WOUND_IDS.contains(&id))
        });
    }
    Some(covered)
}

pub fn aram_view(live: &Value, db: Option<&ItemDb>, team: &TeamFacts) -> Option<AramView> {
    if live["inGame"] != true
        || live["mode"] != "ARAM"
        || mode_with_map(
            live["queueId"].as_i64(),
            live["gameMode"].as_str().unwrap_or("ARAM"),
            live["mapId"].as_i64(),
        ) != "ARAM"
    {
        return None;
    }
    let mut needs = Vec::new();
    let mut value = None;
    if !team.roster_ok {
        return Some(AramView { needs, value });
    }
    let own = live["team"].as_str()?;
    let [ally, enemy] = &team.sides;
    let mut push = |kind, n, estimated, covered| {
        if needs.len() < 3 {
            needs.push(Need {
                kind,
                n,
                estimated,
                covered,
            });
        }
    };
    let mut lifesteal = 0;
    let mut armor = 0;
    let mut covered = None;
    let healing = enemy
        .kit
        .as_ref()
        .filter(|kit| kit.heal >= 2 || kit.heal_top);
    if let Some(db) = db {
        let context = ItemContext::from_json(live);
        let conflict = patch_conflict(live, db, &context);
        value = team_values(live, db).map(|(own, enemy)| ItemValue {
            own,
            enemy,
            delta: own - enemy,
            patch_conflict: conflict,
        });
        if !conflict {
            let evidence = enemy_evidence(live, db, &context, own);
            lifesteal = evidence.lifesteal;
            armor = evidence.armor;
            if lifesteal >= ENEMY_THRESHOLD || healing.is_some() {
                covered = wounds(live, db, own);
            }
        }
    }
    if lifesteal >= ENEMY_THRESHOLD {
        push(NeedKind::EnemyLifesteal, lifesteal as u8, false, covered);
    }
    if armor >= ENEMY_THRESHOLD {
        push(NeedKind::EnemyArmor, armor as u8, false, None);
    }
    if let Some(kit) = healing {
        push(NeedKind::EnemyHealing, kit.heal, true, covered);
    }
    if ally.kit.as_ref().is_some_and(|kit| kit.frontline == 0) {
        push(NeedKind::NoOwnFrontline, 0, true, None);
    }
    if let Some(kit) = &enemy.kit {
        if kit.engage >= 2 {
            push(NeedKind::EnemyEngage, kit.engage, true, None);
        }
        if kit.poke >= 2 {
            push(NeedKind::EnemyPoke, kit.poke, true, None);
        }
    }
    Some(AramView { needs, value })
}
