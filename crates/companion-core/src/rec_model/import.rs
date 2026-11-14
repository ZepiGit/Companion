//! The Auto-Import button (`#btn-auto-import`): the first rune page of the
//! shown recommendation as the 4 + 2 + 3 page the client takes, and the first
//! summoner spell pair. Only the button click asks; nothing imports by itself
//! (DECISIONS D-01).

use serde::Serialize;
use serde_json::{json, Value};

use super::js::truthy;
use super::visibility::mode_hides_runes;
use crate::assets_url::Assets;
use crate::shell::Mode;

/// The arguments of `import_runes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunesImport {
    pub name: String,
    pub primary_style: i64,
    pub sub_style: i64,
    pub perks: Vec<i64>,
}

/// The arguments of `import_spells`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SpellsImport {
    pub spell1: i64,
    pub spell2: i64,
}

/// What a click sends, and the log line of a page that cannot be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPlan {
    pub runes: Option<RunesImport>,
    pub spells: Option<SpellsImport>,
    /// The old UI's log line when nothing or not all of it can go out.
    pub log: Option<&'static str>,
}

impl RunesImport {
    pub fn args(&self) -> Value {
        json!(self)
    }
}

impl SpellsImport {
    pub fn args(&self) -> Value {
        json!(self)
    }
}

fn first<'a>(page: Option<&'a Value>, key: &str, count: usize) -> Vec<&'a Value> {
    page.and_then(|page| page.get(key))
        .and_then(Value::as_array)
        .map(|ids| ids.iter().take(count).collect())
        .unwrap_or_default()
}

/// The click on `#btn-auto-import` with the shown recommendation and its
/// champion name (`lastRec`, `lastRecChampObj`), in the mode and the lane
/// scope of the page.
pub fn auto_import(
    rec: Option<&Value>,
    champion: Option<&str>,
    assets: &Assets,
    mode: Mode,
    rec_pos: &str,
) -> ImportPlan {
    let (Some(rec), Some(champion)) = (rec, champion) else {
        return ImportPlan {
            runes: None,
            spells: None,
            log: Some("Keine Empfehlung zum Importieren gefunden."),
        };
    };
    let position = rec
        .get("position")
        .filter(|position| truthy(position))
        .map(super::js::js_text)
        .unwrap_or_default();
    let name = format!("Companion: {champion} {position}")
        .trim()
        .to_owned();
    let page = rec
        .get("runePages")
        .and_then(Value::as_array)
        .and_then(|pages| pages.first());
    let primary = first(page, "runes", 4);
    let secondary = first(page, "secondary", 2);
    let shards = first(page, "shards", 3);
    let tree = |id: Option<&&Value>| -> Option<i64> {
        let id = id?.as_i64()?;
        assets
            .runes
            .as_ref()?
            .get(&id)?
            .tree
            .filter(|tree| *tree != 0)
    };
    let perks: Vec<&Value> = primary
        .iter()
        .chain(&secondary)
        .chain(&shards)
        .copied()
        .collect();
    let numbers: Option<Vec<i64>> = perks.iter().map(|id| id.as_i64()).collect();
    let mut log = None;
    let runes = match (tree(primary.first()), tree(secondary.first()), numbers) {
        (Some(primary_style), Some(sub_style), Some(perks)) if perks.len() == 9 => {
            Some(RunesImport {
                name,
                primary_style,
                sub_style,
                perks,
            })
        }
        _ => {
            // `modeHidesRunes(lastRec.position)`: a missing position takes
            // the default parameter, the lane scope.
            let position = match rec.get("position") {
                None => rec_pos,
                Some(position) => position.as_str().unwrap_or_default(),
            };
            if !mode_hides_runes(mode, position) {
                log = Some("Runen-Import \u{fc}bersprungen: Empfehlung ist unvollst\u{e4}ndig.");
            }
            None
        }
    };
    let spells = rec
        .get("spells")
        .and_then(Value::as_array)
        .and_then(|spells| spells.first())
        .and_then(|spell| spell.get("ids"))
        .and_then(Value::as_array)
        .filter(|ids| ids.len() >= 2)
        .and_then(|ids| {
            Some(SpellsImport {
                spell1: ids[0].as_i64()?,
                spell2: ids[1].as_i64()?,
            })
        });
    ImportPlan { runes, spells, log }
}

/// The log line after `import_runes` answered.
pub fn runes_import_log(result: &Result<Value, String>) -> String {
    match result {
        Ok(_) => "Runen erfolgreich importiert.".to_owned(),
        Err(error) => format!("Fehler beim Runen-Import: {error}"),
    }
}

/// The log line after `import_spells` answered.
pub fn spells_import_log(result: &Result<Value, String>) -> String {
    match result {
        Ok(_) => "Spells erfolgreich importiert.".to_owned(),
        Err(error) => format!("Fehler beim Spell-Import: {error}"),
    }
}
