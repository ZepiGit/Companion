//! The Auto-Import button (`#btn-auto-import`): the first rune page of the
//! shown recommendation as the 4 + 2 + 3 page the client takes, and the first
//! summoner spell pair. Only the button click asks; nothing imports by itself
//! (DECISIONS D-01).

use serde::Serialize;
use serde_json::{json, Value};

use super::js::truthy;
use super::visibility::is_alt_game_mode;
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

/// The old UI's log line when the rune page cannot be sent.
pub(crate) const RUNES_INCOMPLETE_LOG: &str =
    "Runen-Import \u{fc}bersprungen: Empfehlung ist unvollst\u{e4}ndig.";

/// What a click sends, and the log line of a page that cannot be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPlan {
    pub runes: Option<RunesImport>,
    pub spells: Option<SpellsImport>,
    /// The old UI's log line when nothing or not all of it can go out.
    pub log: Option<&'static str>,
    /// The rune page was incomplete in a mode that shows runes.
    pub incomplete: bool,
}

impl ImportPlan {
    /// The rune page could not be sent and the old UI says so in its log
    /// (not in a mode without runes).
    pub fn runes_incomplete(&self) -> bool {
        self.runes.is_none() && self.incomplete
    }
}

/// What became of one half of a click: the command went out and the client
/// took it, it went out and failed, the rune page was incomplete, or there was
/// nothing to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportOutcome {
    Sent,
    Failed,
    Incomplete,
    Absent,
}

/// The toast after a click, naming what the client got: each command reports
/// its own outcome (the old UI logs one line per command), and a click that
/// sends nothing says so.
pub fn import_feedback(runes: ImportOutcome, spells: ImportOutcome) -> &'static str {
    use ImportOutcome::{Absent, Failed, Incomplete, Sent};
    match (runes, spells) {
        (Sent, Sent) => "import.sent",
        (Sent, Failed) => "import.runesSentSpellsFailed",
        (Sent, Absent | Incomplete) => "import.runesSent",
        (Failed, Sent) => "import.spellsSentRunesFailed",
        (Incomplete, Sent) => "import.spellsSentRunesIncomplete",
        (Absent, Sent) => "import.spellsSent",
        (Incomplete, Absent | Incomplete) => "import.incomplete",
        (Absent, Absent | Incomplete) => "import.nothing",
        (Failed, _) | (_, Failed) => "import.failed",
    }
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
            incomplete: false,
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
    let mut incomplete = false;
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
            // `modeHidesRunes`: the alternate modes use the rune area for
            // the build variants.
            if !is_alt_game_mode(mode, position) {
                log = Some(RUNES_INCOMPLETE_LOG);
                incomplete = true;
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
    ImportPlan {
        runes,
        spells,
        log,
        incomplete,
    }
}

fn import_log(result: &Result<Value, String>, success: &str, failure: &str) -> String {
    match result {
        Ok(_) => success.to_owned(),
        Err(error) => format!("{failure}: {error}"),
    }
}

/// The log line after `import_runes` answered.
pub fn runes_import_log(result: &Result<Value, String>) -> String {
    import_log(
        result,
        "Runen erfolgreich importiert.",
        "Fehler beim Runen-Import",
    )
}

/// The log line after `import_spells` answered.
pub fn spells_import_log(result: &Result<Value, String>) -> String {
    import_log(
        result,
        "Spells erfolgreich importiert.",
        "Fehler beim Spell-Import",
    )
}

#[cfg(test)]
mod tests {
    use super::ImportOutcome::{Absent, Failed, Incomplete, Sent};
    use super::*;

    #[test]
    fn the_toast_names_each_command_that_went_out() {
        assert_eq!(import_feedback(Sent, Sent), "import.sent");
        assert_eq!(
            import_feedback(Sent, Absent),
            "import.runesSent",
            "runes alone"
        );
        assert_eq!(
            import_feedback(Absent, Sent),
            "import.spellsSent",
            "spells alone"
        );
        assert_eq!(
            import_feedback(Incomplete, Sent),
            "import.spellsSentRunesIncomplete",
            "the spells went out, the rune page could not"
        );
    }

    #[test]
    fn a_failed_command_is_named_next_to_the_one_that_went_out() {
        assert_eq!(
            import_feedback(Sent, Failed),
            "import.runesSentSpellsFailed"
        );
        assert_eq!(
            import_feedback(Failed, Sent),
            "import.spellsSentRunesFailed"
        );
        for (runes, spells) in [
            (Failed, Failed),
            (Failed, Absent),
            (Absent, Failed),
            (Incomplete, Failed),
        ] {
            assert_eq!(
                import_feedback(runes, spells),
                "import.failed",
                "{runes:?} {spells:?}"
            );
        }
    }

    #[test]
    fn a_click_that_sends_nothing_says_so() {
        assert_eq!(import_feedback(Absent, Absent), "import.nothing");
        assert_eq!(import_feedback(Incomplete, Absent), "import.incomplete");
    }

    #[test]
    fn every_feedback_has_a_text_in_each_language() {
        let outcomes = [Sent, Failed, Incomplete, Absent];
        for runes in outcomes {
            for spells in outcomes {
                let key = import_feedback(runes, spells);
                for lang in [
                    crate::i18n::Lang::En,
                    crate::i18n::Lang::De,
                    crate::i18n::Lang::Es,
                    crate::i18n::Lang::Ko,
                ] {
                    assert_ne!(crate::i18n::t(key, lang), key, "{key} in {lang:?}");
                }
            }
        }
    }

    #[test]
    fn only_a_page_the_mode_shows_counts_as_incomplete() {
        let assets = Assets::default();
        let rec = json!({ "position": "MID", "runePages": [{ "runes": [8112] }], "spells": [] });
        let plan = auto_import(Some(&rec), Some("Ahri"), &assets, Mode::Rift, "AUTO");
        assert!(plan.runes_incomplete());
        let aram = json!({ "position": "ARAM", "runePages": [], "spells": [] });
        let plan = auto_import(Some(&aram), Some("Ahri"), &assets, Mode::Aram, "AUTO");
        assert!(
            !plan.runes_incomplete(),
            "a mode without runes has nothing incomplete"
        );
        let plan = auto_import(None, None, &assets, Mode::Rift, "AUTO");
        assert!(
            !plan.runes_incomplete(),
            "no recommendation is not an incomplete page"
        );
    }
}
