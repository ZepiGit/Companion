//! Which sections of the page show (`applyElementVisibility`,
//! `applyMatchupsVisibility`): each element has its own switch
//! (`recElem_<elem>_v1`, on unless it holds `"0"`), the alternate modes swap
//! the rune area for the build variants and have no ProBuilds and no matchups,
//! and the sections a mode has no source for stay hidden.

use crate::shell::Mode;

/// The `data-elem` sections of `#rec-content`, in the order of the switches.
pub const ELEMENTS: [&str; 8] = [
    "runes",
    "spells",
    "skills",
    "variants",
    "starter",
    "completed",
    "probuilds",
    "matchups",
];

/// The switch the champs dedup dropped (the build order moved to the Builds
/// tab).
pub const LEGACY_ITEMS_KEY: &str = "recElem_items_v1";

/// The storage key of an element's switch.
pub fn element_key(elem: &str) -> String {
    format!("recElem_{elem}_v1")
}

/// `recElementOn`: only an explicit `"0"` turns an element off.
pub fn element_on(stored: Option<&str>) -> bool {
    stored != Some("0")
}

/// The one-time migration at start: a stored `"0"` of the old items switch
/// turns starter, completed and variants off, as far as they were never set.
/// Returns the keys that get `"0"`.
pub fn legacy_element_writes(get: impl Fn(&str) -> Option<String>) -> Vec<String> {
    if get(LEGACY_ITEMS_KEY).as_deref() != Some("0") {
        return Vec::new();
    }
    ["starter", "completed", "variants"]
        .into_iter()
        .map(element_key)
        .filter(|key| get(key).is_none())
        .collect()
}

fn alt_position(position: &str) -> bool {
    matches!(position, "ARAM" | "ARENA" | "MAYHEM")
}

/// `isAltGameMode`: the mode chip or the lane scope names ARAM, Arena or
/// Mayhem.
pub fn is_alt_game_mode(mode: Mode, rec_pos: &str) -> bool {
    mode != Mode::Rift || alt_position(rec_pos)
}

/// `modeHidesRunes(position)`: the alternate modes use the rune area for the
/// build variants. This is the same alternate-mode test as
/// [`is_alt_game_mode`], kept under the name the rune area reads.
pub fn mode_hides_runes(mode: Mode, position: &str) -> bool {
    is_alt_game_mode(mode, position)
}

/// What `applyElementVisibility` reads besides the switches.
pub struct VisibilityInput<'a> {
    pub mode: Mode,
    pub rec_pos: &'a str,
    /// `lastSpellsNotApplicable`.
    pub spells_not_applicable: bool,
    /// `lastHiddenSections`: the elements a mode has no source for.
    pub hidden: &'a super::HiddenSections,
    /// `matchupsHaveData`.
    pub matchups_have_data: bool,
}

/// The applied visibility: `hidden` per element of [`ELEMENTS`], the rune
/// shortcut of the detail tabs and the matchups shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visibility {
    pub hidden: [bool; 8],
    /// `champions.view.runes` or, in the alternate modes, `champions.view.variants`.
    pub runes_view_key: &'static str,
    /// `sec-runes`, or `rec-variants-sec` when the rune area is not there.
    pub runes_view_controls: &'static str,
    pub matchups_view_hidden: bool,
}

impl Visibility {
    /// The visibility of an element by name.
    pub fn is_hidden(&self, elem: &str) -> bool {
        ELEMENTS
            .iter()
            .position(|known| *known == elem)
            .is_some_and(|index| self.hidden[index])
    }
}

impl Default for Visibility {
    /// The page before the first pass: every section shows, the matchups wait
    /// for data (`#sec-matchups` starts hidden in the markup).
    fn default() -> Self {
        let mut hidden = [false; 8];
        let matchups = ELEMENTS
            .iter()
            .position(|elem| *elem == "matchups")
            .expect("ELEMENTS lists matchups");
        hidden[matchups] = true;
        Self {
            hidden,
            runes_view_key: "champions.view.runes",
            runes_view_controls: "sec-runes",
            matchups_view_hidden: false,
        }
    }
}

/// `applyElementVisibility` over the switches `on`.
pub fn visibility(input: &VisibilityInput<'_>, on: impl Fn(&str) -> bool) -> Visibility {
    let no_runes = is_alt_game_mode(input.mode, input.rec_pos);
    let hidden = &input.hidden;
    let shows = |elem: &str| match elem {
        "runes" => on("runes") && !no_runes,
        "spells" => on("spells") && !input.spells_not_applicable && !hidden.spells,
        "skills" => on("skills") && !hidden.skills,
        "variants" => on("variants") && !hidden.variants,
        "starter" => on("starter") && !hidden.starter,
        "completed" => on("completed"),
        "probuilds" => on("probuilds") && !no_runes,
        "matchups" => on("matchups") && input.matchups_have_data,
        _ => true,
    };
    Visibility {
        hidden: ELEMENTS.map(|elem| !shows(elem)),
        runes_view_key: if no_runes {
            "champions.view.variants"
        } else {
            "champions.view.runes"
        },
        runes_view_controls: if no_runes {
            "rec-variants-sec"
        } else {
            "sec-runes"
        },
        matchups_view_hidden: no_runes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rec_model::HiddenSections;

    fn input<'a>(mode: Mode, rec_pos: &'a str, hidden: &'a HiddenSections) -> VisibilityInput<'a> {
        VisibilityInput {
            mode,
            rec_pos,
            spells_not_applicable: false,
            hidden,
            matchups_have_data: true,
        }
    }

    #[test]
    fn the_alternate_modes_swap_the_runes_for_the_variants() {
        let hidden = HiddenSections::default();
        let rift = visibility(&input(Mode::Rift, "MID", &hidden), |_| true);
        assert!(!rift.is_hidden("runes") && !rift.is_hidden("probuilds"));
        assert_eq!(rift.runes_view_controls, "sec-runes");
        let aram_tab = visibility(&input(Mode::Rift, "ARAM", &hidden), |_| true);
        assert!(aram_tab.is_hidden("runes") && aram_tab.is_hidden("probuilds"));
        assert!(aram_tab.matchups_view_hidden);
        assert_eq!(aram_tab.runes_view_key, "champions.view.variants");
    }

    #[test]
    fn only_an_explicit_zero_turns_an_element_off() {
        assert!(element_on(None));
        assert!(element_on(Some("1")));
        assert!(element_on(Some("")));
        assert!(!element_on(Some("0")));
    }

    #[test]
    fn the_legacy_switch_migrates_only_unset_keys() {
        let writes = legacy_element_writes(|key| match key {
            LEGACY_ITEMS_KEY => Some("0".to_owned()),
            "recElem_starter_v1" => Some("1".to_owned()),
            _ => None,
        });
        assert_eq!(writes, ["recElem_completed_v1", "recElem_variants_v1"]);
        assert!(legacy_element_writes(|_| None).is_empty());
    }
}
