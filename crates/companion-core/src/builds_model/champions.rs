//! The champion autocomplete of the manager's search field (`filterChamps`
//! and `champByName` of ui/main.js).

use crate::assets_url::ChampionAsset;
use crate::context::normalize;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// One champion of the suggestion list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChampMatch {
    pub id: i64,
    pub name: String,
}

/// The suggestions for a query: champions whose normalized name starts with
/// the normalized query first, then those that contain it, each group in
/// locale order, at most `limit`. An empty query suggests nothing.
pub fn filter_champions(
    champs: &BTreeMap<i64, ChampionAsset>,
    query: &str,
    limit: usize,
) -> Vec<ChampMatch> {
    let query = normalize(query);
    if query.is_empty() {
        return Vec::new();
    }
    let mut starts = Vec::new();
    let mut contains = Vec::new();
    for (id, champ) in champs {
        let name = normalize(&champ.name);
        let hit = ChampMatch {
            id: *id,
            name: champ.name.clone(),
        };
        if name.starts_with(&query) {
            starts.push(hit);
        } else if name.contains(&query) {
            contains.push(hit);
        }
    }
    starts.sort_by(|a, b| locale_compare(&a.name, &b.name));
    contains.sort_by(|a, b| locale_compare(&a.name, &b.name));
    starts.extend(contains);
    starts.truncate(limit);
    starts
}

/// Resolves a typed name: the champion whose normalized name equals the
/// input, else the one with the shortest normalized name that contains it
/// (the first of equal length).
pub fn champion_by_name(champs: &BTreeMap<i64, ChampionAsset>, input: &str) -> Option<ChampMatch> {
    let wanted = normalize(input);
    if wanted.is_empty() {
        return None;
    }
    let hit = |id: &i64, champ: &ChampionAsset| ChampMatch {
        id: *id,
        name: champ.name.clone(),
    };
    // One pass with one normalization per champion: an exact name wins over
    // every partial match seen before it, a partial only replaces the best
    // when strictly shorter, so the first of equal length stays.
    let mut best: Option<(usize, ChampMatch)> = None;
    for (id, champ) in champs {
        let name = normalize(&champ.name);
        if name == wanted {
            return Some(hit(id, champ));
        }
        // JS `length` counts UTF-16 code units.
        let length = crate::js_value::utf16_len(&name);
        if name.contains(&wanted) && best.as_ref().is_none_or(|(shortest, _)| length < *shortest) {
            best = Some((length, hit(id, champ)));
        }
    }
    best.map(|(_, found)| found)
}

/// The punctuation the ICU root collation orders before digits and letters,
/// in its order. Spaces sort before all of it.
const PUNCTUATION: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// The sort keys of one character: the primary weight (script class and
/// letter), the accent and the case. `localeCompare` compares all primary
/// weights first, then all accents, then all cases.
fn char_weights(c: char) -> ((u8, u32), u8, u8) {
    let upper = c.is_uppercase();
    let lower: char = c.to_lowercase().next().unwrap_or(c);
    let (base, accent) = fold(lower);
    let weight = if c.is_whitespace() {
        (0, 0)
    } else if let Some(index) = PUNCTUATION.find(c) {
        (1, index as u32)
    } else if c.is_ascii_digit() {
        (3, u32::from(c) - u32::from('0'))
    } else if base.is_ascii_lowercase() {
        (4, u32::from(base) - u32::from('a'))
    } else if base.is_alphabetic() {
        (5, u32::from(base))
    } else {
        (2, u32::from(c))
    };
    (weight, accent, u8::from(upper))
}

/// The base letter of an accented Latin letter and a code for the accent.
fn fold(c: char) -> (char, u8) {
    match c {
        'à'..='å' => ('a', 1 + (c as u8 - 0xe0)),
        'ç' => ('c', 1),
        'è'..='ë' => ('e', 1 + (c as u8 - 0xe8)),
        'ì'..='ï' => ('i', 1 + (c as u8 - 0xec)),
        'ñ' => ('n', 1),
        'ò'..='ö' => ('o', 1 + (c as u8 - 0xf2)),
        'ù'..='ü' => ('u', 1 + (c as u8 - 0xf9)),
        'ý' | 'ÿ' => ('y', 1 + (c as u8 - 0xfd)),
        _ => (c, 0),
    }
}

/// `String#localeCompare` for the champion names of the five app languages:
/// case-insensitive letter order, accents break ties, lower case before upper
/// case, spaces and punctuation before digits before letters, Hangul in
/// syllable order.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    // Comparing the key iterators lexicographically is the comparison of
    // the key vectors, without building them per comparison.
    a.chars()
        .map(|c| char_weights(c).0)
        .cmp(b.chars().map(|c| char_weights(c).0))
        .then_with(|| {
            a.chars()
                .map(|c| char_weights(c).1)
                .cmp(b.chars().map(|c| char_weights(c).1))
        })
        .then_with(|| {
            a.chars()
                .map(|c| char_weights(c).2)
                .cmp(b.chars().map(|c| char_weights(c).2))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn champs(names: &[&str]) -> BTreeMap<i64, ChampionAsset> {
        names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    index as i64 + 1,
                    ChampionAsset {
                        slug: (*name).to_owned(),
                        name: (*name).to_owned(),
                        title: String::new(),
                        abilities: BTreeMap::new(),
                    },
                )
            })
            .collect()
    }

    fn names(hits: &[ChampMatch]) -> Vec<&str> {
        hits.iter().map(|hit| hit.name.as_str()).collect()
    }

    #[test]
    fn prefix_matches_come_before_contains_matches() {
        let table = champs(&["Kalista", "Ahri", "Annie", "Kai'Sa", "Diana"]);
        assert_eq!(
            names(&filter_champions(&table, "an", 8)),
            ["Annie", "Diana"],
        );
        assert_eq!(
            names(&filter_champions(&table, "ka", 8)),
            ["Kai'Sa", "Kalista"],
            "the apostrophe is ignored by the query but ordered by the collation"
        );
    }

    #[test]
    fn the_limit_cuts_after_sorting() {
        let table = champs(&["Zed", "Zac", "Zoe"]);
        assert_eq!(names(&filter_champions(&table, "z", 2)), ["Zac", "Zed"]);
        assert!(filter_champions(&table, "z", 0).is_empty());
    }

    #[test]
    fn an_empty_or_unmatched_query_suggests_nothing() {
        let table = champs(&["Zed"]);
        assert!(filter_champions(&table, "", 8).is_empty());
        assert!(filter_champions(&table, " '.- ", 8).is_empty());
        assert!(filter_champions(&table, "qq", 8).is_empty());
    }

    #[test]
    fn by_name_prefers_the_exact_name_then_the_shortest_partial() {
        let table = champs(&["Karma", "Kai'Sa", "Ka"]);
        assert_eq!(champion_by_name(&table, "kai sa").map(|c| c.id), Some(2));
        assert_eq!(champion_by_name(&table, "ka").map(|c| c.id), Some(3));
        assert_eq!(champion_by_name(&table, "arm").map(|c| c.id), Some(1));
        assert_eq!(champion_by_name(&table, "zzz"), None);
        assert_eq!(champion_by_name(&table, "  "), None);
    }

    #[test]
    fn the_collation_orders_punctuation_before_letters() {
        use Ordering::{Greater, Less};
        assert_eq!(locale_compare("K'Sante", "Kai'Sa"), Less);
        assert_eq!(locale_compare("Dr. Mundo", "Draven"), Less);
        assert_eq!(locale_compare("Lee Sin", "LeBlanc"), Greater);
        assert_eq!(locale_compare("ahri", "Ahri"), Less, "lower case first");
        assert_eq!(locale_compare("Ahri", "ahrj"), Less, "letters beat case");
        assert_eq!(locale_compare("Ä", "B"), Less);
        assert_eq!(locale_compare("가", "나"), Less);
    }
}
