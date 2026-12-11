//! The skill order of a match (`appendSkillPanel`, ui/profile-view.js:1023,
//! and `fullSkillOrder`, ui/dom.js:208): the max priority as a chain of
//! ability tiles, the actual levels of the ultimate, and the 18-level grid.
//! Priority is the order of skill points spent, ties going to the skill
//! picked first; it comes from the match timeline, not from a provider
//! statistic.

use std::collections::BTreeMap;

use super::data::SkillPoint;
use super::UNKNOWN;
use crate::profile_overview::replace_tokens;

/// The skill slots of the timeline contract.
fn slot_letter(slot: Option<i64>) -> Option<&'static str> {
    match slot? {
        1 => Some("Q"),
        2 => Some("W"),
        3 => Some("E"),
        4 => Some("R"),
        _ => None,
    }
}

/// `fullSkillOrder`: pads a skill order to 18 levels. R is fixed at levels
/// 6, 11 and 16; the basic skills come from the order itself, and missing
/// slots are filled from the max priority. An empty entry is a level
/// nothing is known for.
pub fn full_skill_order(order: &[String], priority: &[String]) -> Vec<String> {
    let order: Vec<&str> = order
        .iter()
        .map(String::as_str)
        .filter(|key| !key.is_empty())
        .collect();
    let has_full_r = order.iter().filter(|key| **key == "R").count() >= 3;
    if order.len() >= 18 && has_full_r {
        return order[..18].iter().map(|key| (*key).to_owned()).collect();
    }
    let basics: Vec<&str> = order.iter().copied().filter(|key| *key != "R").collect();
    let priority: Vec<&str> = priority
        .iter()
        .map(String::as_str)
        .filter(|key| *key != "R")
        .collect();
    // Only the three basic skills can be taken, five times at most.
    let mut taken: BTreeMap<&str, u32> = [("Q", 0), ("W", 0), ("E", 0)].into_iter().collect();
    let mut take = |key: &str| -> bool {
        match taken.get_mut(key) {
            Some(count) if *count < 5 => {
                *count += 1;
                true
            }
            _ => false,
        }
    };
    let mut next_basic_index = 0;
    let mut next_basic = || -> String {
        while next_basic_index < basics.len() {
            let key = basics[next_basic_index];
            next_basic_index += 1;
            if take(key) {
                return key.to_owned();
            }
        }
        for key in &priority {
            if take(key) {
                return (*key).to_owned();
            }
        }
        String::new()
    };
    (1..=18)
        .map(|level| {
            if matches!(level, 6 | 11 | 16) {
                "R".to_owned()
            } else {
                next_basic()
            }
        })
        .collect()
}

/// The skill panel of one player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillPanel {
    /// The max priority of Q, W and E, highest first.
    pub priority: Vec<&'static str>,
    /// The levels the ultimate was taken at (three at most).
    pub r_levels: Vec<usize>,
    /// The subtitle naming the ultimate levels; absent before level 6.
    pub sub: Option<String>,
    /// The accessible summary of the grid.
    pub aria: String,
    /// The skill taken at each of the 18 levels; empty for an unknown one.
    pub order: Vec<String>,
}

/// `appendSkillPanel` once the timeline arrived: `None` without a single
/// usable skill point, which removes the panel.
pub fn skill_panel(points: &[SkillPoint], t: &dyn Fn(&str) -> String) -> Option<SkillPanel> {
    let mut sorted: Vec<&SkillPoint> = points.iter().collect();
    sorted.sort_by(|a, b| {
        a.t.get()
            .unwrap_or(0.0)
            .partial_cmp(&b.t.get().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let raw: Vec<&'static str> = sorted
        .iter()
        .filter_map(|point| slot_letter(point.slot.get()))
        .collect();
    if raw.is_empty() {
        return None;
    }

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut first_at: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, key) in raw.iter().enumerate() {
        if *key != "R" {
            *counts.entry(key).or_default() += 1;
        }
        first_at.entry(key).or_insert(index);
    }
    let count = |key: &str| counts.get(key).copied().unwrap_or(0);
    let first = |key: &str| first_at.get(key).copied().unwrap_or(0);
    let mut priority: Vec<&'static str> = ["Q", "W", "E"]
        .into_iter()
        .filter(|key| count(key) > 0)
        .collect();
    priority.sort_by(|a, b| count(b).cmp(&count(a)).then(first(a).cmp(&first(b))));
    let r_levels: Vec<usize> = raw
        .iter()
        .enumerate()
        .filter(|(_, key)| **key == "R")
        .map(|(index, _)| index + 1)
        .take(3)
        .collect();
    let levels = r_levels
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(" / ");
    let sub = (!r_levels.is_empty())
        .then(|| replace_tokens(&t("profile.skill.sub"), &[("levels", levels.clone())]));
    let order = full_skill_order(
        &raw.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>(),
        &priority
            .iter()
            .map(|key| (*key).to_owned())
            .collect::<Vec<_>>(),
    );
    let aria = format!(
        "{}: {}{}",
        t("profile.match.skillOrder"),
        if priority.is_empty() {
            UNKNOWN.to_owned()
        } else {
            priority.join(" \u{203a} ")
        },
        if r_levels.is_empty() {
            String::new()
        } else {
            format!(" \u{b7} R {levels}")
        }
    );
    Some(SkillPanel {
        priority,
        r_levels,
        sub,
        aria,
        order,
    })
}
