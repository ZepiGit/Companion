//! Evidence-bound augment mechanics for Arena and Mayhem.
//!
//! This module deliberately knows only the checked 16.24 catalog excerpts. A
//! missing mode, patch, augment, item database, or live fact suppresses the
//! corresponding contextual claim instead of turning absence into a guess.

use crate::i18n::Lang;
use crate::items::{ItemContext, ItemDb, Purpose};
use serde_json::Value;

const CHECKED_PATCH: crate::patch::PatchFamily = crate::patch::PatchFamily {
    major: 16,
    minor: 24,
};

/// The localized, evidence-bound explanation for one augment.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Advice {
    pub reason: Option<String>,
    pub ability: Option<String>,
    pub item: Option<String>,
    pub risk: Option<String>,
    pub interaction: Option<String>,
}

const EMPTY_TAGS: &[&str] = &[];
const AH_TAGS: &[&str] = &["AbilityHaste"];
const AP_AH_TAGS: &[&str] = &["AbilityHaste", "SpellDamage"];
const HEALTH_TAGS: &[&str] = &["Health"];

fn supported(mode: &str, patch: &str) -> bool {
    matches!(mode, "ARENA" | "MAYHEM")
        && crate::patch_impact::family_of_game_version(patch) == Some(CHECKED_PATCH)
}

/// Data Dragon tags that describe the item-stat surface touched by an augment.
/// The result is empty for an unverified mode, patch, or augment.
pub fn tags(mode: &str, patch: &str, id: i64) -> &'static [&'static str] {
    if !supported(mode, patch) {
        return EMPTY_TAGS;
    }
    match (mode, id) {
        ("ARENA", 4) => AP_AH_TAGS,
        ("ARENA", 11) => EMPTY_TAGS,
        ("ARENA", 13) => HEALTH_TAGS,
        ("ARENA", 19) => AH_TAGS,
        ("ARENA", 30) => AP_AH_TAGS,
        ("MAYHEM", 1004) => AP_AH_TAGS,
        ("MAYHEM", 1011) => EMPTY_TAGS,
        ("MAYHEM", 1013) => HEALTH_TAGS,
        ("MAYHEM", 1019) => AH_TAGS,
        ("MAYHEM", 1030) => AP_AH_TAGS,
        ("MAYHEM", 1098) => AH_TAGS,
        ("MAYHEM", 1103 | 1150 | 1151) => AH_TAGS,
        _ => EMPTY_TAGS,
    }
}

fn translated(lang: Lang, key: &str) -> String {
    crate::i18n::t(key, lang).into_owned()
}

fn id(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn ids_from(value: &Value, out: &mut Vec<i64>) {
    let Some(rows) = value.as_array() else {
        return;
    };
    for row in rows {
        let found = id(row).or_else(|| id(&row["id"]));
        if let Some(found) = found {
            out.push(found);
        }
    }
}

fn inventory_ids(live: &Value) -> Vec<i64> {
    let mut ids = Vec::new();
    ids_from(&live["items"], &mut ids);
    if let Some(players) = live["players"].as_array() {
        for player in players {
            if player["isMe"] == Value::Bool(true) {
                ids_from(&player["items"], &mut ids);
            }
        }
    }
    ids
}

/// An owned item of the local player that is legal here carries `tag`.
pub(crate) fn has_item_tag(live: &Value, db: &ItemDb, rules: &ItemContext, tag: &str) -> bool {
    inventory_ids(live).into_iter().any(|item_id| {
        db.item(item_id).is_some_and(|item| {
            db.availability(item_id, rules, Purpose::Recommendation)
                .legal
                && item.tags.iter().any(|item_tag| item_tag == tag)
        })
    })
}

fn has_mark(ids: &[i64], id: i64) -> bool {
    ids.contains(&id)
}

/// Explains a checked augment and adds contextual links only where the live
/// payload independently proves them. `marked` is an explicit user-provided
/// pick list; closing an offer never counts as a pick.
#[allow(clippy::too_many_arguments)]
pub fn advice(
    mode: &str,
    patch: &str,
    id: i64,
    live: &Value,
    db: Option<&ItemDb>,
    rules: &ItemContext,
    marked: &[i64],
    lang: Lang,
) -> Advice {
    if !supported(mode, patch) {
        return Advice::default();
    }

    let mut result = Advice::default();
    match (mode, id) {
        ("ARENA", 4) | ("MAYHEM", 1004) => {
            result.reason = Some(translated(lang, "live.arena.synergy.backToBasics.reason"));
            let mut risk = translated(lang, "live.arena.synergy.backToBasics.ability");
            if has_mark(marked, if id == 4 { 11 } else { 1011 }) {
                risk.push(' ');
                risk.push_str(&translated(lang, "live.arena.synergy.backToBasics.risk"));
            }
            result.risk = Some(risk);
        }
        ("ARENA", 11) | ("MAYHEM", 1011) => {
            result.reason = Some(translated(lang, "live.arena.synergy.cantTouchThis.reason"));
            result.ability = Some(translated(lang, "live.arena.synergy.cantTouchThis.ability"));
            if has_mark(marked, if id == 11 { 4 } else { 1004 }) {
                result.risk = Some(translated(lang, "live.arena.synergy.cantTouchThis.risk"));
            }
        }
        ("ARENA", 13) | ("MAYHEM", 1013) => {
            result.reason = Some(translated(lang, "live.arena.synergy.health.reason"));
            if db.is_some_and(|db| has_item_tag(live, db, rules, "Health")) {
                result.item = Some(translated(lang, "live.arena.synergy.health.item"));
            }
            result.risk = Some(translated(lang, "live.arena.synergy.health.risk"));
        }
        ("ARENA", 19) | ("MAYHEM", 1019) => {
            result.reason = Some(translated(lang, "live.arena.synergy.dashing.reason"));
            result.ability = Some(translated(lang, "live.arena.synergy.dashing.ability"));
            if live["championId"].as_i64() == Some(103) {
                result.interaction =
                    Some(translated(lang, "live.arena.synergy.dashing.interaction"));
            }
        }
        ("ARENA", 30) | ("MAYHEM", 1030) => {
            result.reason = Some(translated(lang, "live.arena.synergy.eureka.reason"));
            if db.is_some_and(|db| has_item_tag(live, db, rules, "SpellDamage")) {
                result.item = Some(translated(lang, "live.arena.synergy.eureka.item"));
            }
        }
        ("MAYHEM", 1098) => {
            result.reason = Some(translated(lang, "live.arena.synergy.withHaste.reason"));
            if db.is_some_and(|db| has_item_tag(live, db, rules, "AbilityHaste")) {
                result.item = Some(translated(lang, "live.arena.synergy.withHaste.item"));
            }
        }
        ("MAYHEM", 1103 | 1150 | 1151) => {
            let key = match id {
                1103 => "Q",
                1150 => "W",
                _ => "E",
            };
            result.reason = Some(translated(lang, "live.arena.synergy.basicAbility.reason"));
            result.ability = Some(format!(
                "{} {}",
                translated(lang, "live.arena.synergy.basicAbility.label"),
                key
            ));
        }
        // No checked record for this augment: nothing is claimed.
        _ => return Advice::default(),
    }
    result
}
