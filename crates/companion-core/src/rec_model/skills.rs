//! The skill order of a recommendation (`renderSkillsInto`): a statistics chip
//! and the priority sentence in the section header, the max-priority chain as
//! ability tiles, and the 18 × 4 grid with the ability icon as row header.

use serde::Serialize;
use serde_json::Value;

use super::js::{finite, games_text, truthy};
use super::render::Img;
use crate::assets_url::{Assets, ChampionAsset};
use crate::format::pct;
use crate::i18n::{t, Lang};
use crate::profile_history::skills::full_skill_order;

/// The levels of a champion: the level row and the 18 cells of every ability
/// row of the grid.
const LEVELS: i64 = 18;

/// The header of the section: the chip and the sentence.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillHead {
    /// `(win rate, games)` when either is known.
    pub chip: Option<(Option<String>, Option<String>)>,
    pub expl: String,
}

/// One entry of the priority chain.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PrioItem {
    Sep,
    /// An ability face with its corner badge.
    Icon {
        key: String,
        img: Img,
    },
    /// The letter when there is no ability file.
    Key {
        key: String,
    },
}

/// One row of the grid: the header and the 18 levels.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillGridRow {
    /// The header image (ability or champion) or, without one, `None`.
    pub head: Option<Img>,
    /// The ability key of the row; `None` for the level row.
    pub key: Option<String>,
    /// The 18 cells: the level number in the level row, the key where the
    /// level takes it, empty otherwise.
    pub cells: Vec<String>,
    /// Which cells are taken (always false in the level row).
    pub taken: Vec<bool>,
}

/// The skill section of a recommendation with a priority.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillsView {
    pub head: SkillHead,
    pub prio_aria: String,
    pub prio: Vec<PrioItem>,
    pub grid_aria: String,
    pub rows: Vec<SkillGridRow>,
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|entry| match entry {
            Value::String(text) => text.clone(),
            other => super::js::js_text(other),
        })
        .collect()
}

/// `renderSkillsInto(container, rec, champ, headSlot)` for a recommendation
/// whose skills carry a priority; `None` when there is none (the section then
/// shows its no-data card).
pub fn skills_view(
    assets: &Assets,
    rec: &Value,
    champ: Option<&ChampionAsset>,
    lang: Lang,
) -> Option<SkillsView> {
    let skills = rec.get("skills").filter(|skills| truthy(skills))?;
    let priority = strings(skills.get("priority"));
    if priority.is_empty() {
        return None;
    }
    let wr = skills.get("winRate").and_then(finite).map(pct);
    let games = skills
        .get("games")
        .and_then(|games| games_text(games, lang));
    let chip = (wr.is_some() || games.is_some()).then_some((wr, games));
    // `String#replace` with a string pattern replaces the first match only.
    let expl = t("rec.skillPriority", lang).replacen("{skills}", &priority.join(" \u{2192} "), 1);
    let ability = |key: &str| champ.and_then(|champ| assets.ability_icon_url_of(champ, key));

    let mut prio = Vec::new();
    for (index, key) in priority.iter().enumerate() {
        if index > 0 {
            prio.push(PrioItem::Sep);
        }
        prio.push(match ability(key) {
            Some(url) => PrioItem::Icon {
                key: key.clone(),
                img: Img::new(Some(url), None, Some(key)),
            },
            None => PrioItem::Key { key: key.clone() },
        });
    }

    // The champion portrait is built from the slug and `LolData.version`.
    let champ_url = champ
        .filter(|champ| !champ.slug.is_empty())
        .and_then(|champ| {
            assets
                .version
                .as_deref()
                .filter(|version| !version.is_empty())
                .map(|version| {
                    format!(
                        "https://ddragon.leagueoflegends.com/cdn/{version}/img/champion/{}.png",
                        champ.slug
                    )
                })
        });
    let mut rows = vec![SkillGridRow {
        head: champ_url.map(|url| {
            Img::new(
                Some(url),
                Some("g-head champ"),
                champ.map(|champ| champ.name.as_str()),
            )
        }),
        key: None,
        cells: (1..=LEVELS).map(|level| level.to_string()).collect(),
        taken: vec![false; LEVELS as usize],
    }];
    let order = strings(skills.get("order"));
    let full = full_skill_order(&order, &priority);
    for key in ["Q", "W", "E", "R"] {
        let taken: Vec<bool> = (0..LEVELS as usize)
            .map(|level| full.get(level).is_some_and(|skill| skill == key))
            .collect();
        rows.push(SkillGridRow {
            head: ability(key).map(|url| Img::new(Some(url), Some("g-head"), Some(key))),
            key: Some(key.to_owned()),
            cells: taken
                .iter()
                .map(|on| if *on { key.to_owned() } else { String::new() })
                .collect(),
            taken,
        });
    }
    Some(SkillsView {
        head: SkillHead { chip, expl },
        prio_aria: format!(
            "{}: {}",
            t("rec.skillPrioAria", lang),
            priority.join(" \u{203a} ")
        ),
        prio,
        grid_aria: t("rec.skillGridAria", lang).into_owned(),
        rows,
    })
}
