//! The skill order panel (`#skills`) as a pure model, ported from
//! `renderSkills` in `ui/overlay.js` and the readers it calls in
//! `ui/shared.js` (`getSkillOrder`, `normalizeContext`, `champId`).
//!
//! The live payload, the champion table and the stored prefs go in; the four
//! keys and the line under them come out. The golden file
//! `tests/golden/overlay_skills.json` records what the real JS leaves in
//! `#skills` for the same inputs. Visibility (master switch, `skills_v1`, hold
//! key) is the shell's decision, not the model's.
//!
//! The model is stateless: it draws from the latest payload and the current
//! prefs on every call. The next key is the earliest unsatisfied entry, so
//! free ranks never skip basic skills and deviations still follow the saved
//! order. The JS keeps the box it built while a signature of the points and
//! the order stays equal, and the language is not part of that signature;
//! here a language switch shows at once. Where the saved order has
//! an entry that is no skill, the panel hides as the JS comment says it does:
//! the JS test (`"QWER".includes(next)`) lets an empty string and any run of
//! letters through and then draws an empty "Next: ".

use std::collections::BTreeMap;

use serde_json::Value;

use crate::context::{normalize, normalize_context, GameContext};
use crate::format::js_number_string;
use crate::i18n::{t as tr, ui_lang, Lang};
use crate::js_value::truthy;
use crate::overlay::next_buy::opacity_percent;
use crate::prefs::{keys, PrefStore};

/// `LolData.champs` reduced to what `champId` reads (ui/shared.js:1032): the
/// champion whose normalized name or slug is the normalized live name. It
/// comes from `get_static_meta` alone, so the panel does not depend on the item
/// table, which loads separately (ui/shared.js:253-256).
///
/// The index walks the champions by ascending id, name before slug, and a
/// later entry replaces an earlier one under the same key; the walk is
/// reproduced so a shared key resolves to the same champion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChampionTable {
    index: BTreeMap<String, i64>,
    slugs: BTreeMap<i64, String>,
}

impl ChampionTable {
    /// The table of a `get_static_meta` reply; `None` when the reply has no
    /// champion object.
    pub fn from_meta(meta: &Value) -> Option<Self> {
        let champions = meta["champions"].as_object()?;
        let mut by_id: BTreeMap<i64, (Option<&str>, Option<&str>)> = BTreeMap::new();
        let mut slugs = BTreeMap::new();
        for (id, champion) in champions {
            let Ok(id) = id.parse() else { continue };
            let slug = champion["slug"].as_str().filter(|slug| !slug.is_empty());
            by_id.insert(id, (champion["name"].as_str(), slug));
            if let Some(slug) = slug {
                slugs.insert(id, slug.to_owned());
            }
        }
        let mut index = BTreeMap::new();
        for (id, (name, slug)) in by_id {
            for text in [name, slug].into_iter().flatten() {
                index.insert(normalize(text), id);
            }
        }
        Some(Self { index, slugs })
    }

    /// `LolData.champId(name)`.
    pub fn champion_id(&self, name: &str) -> Option<i64> {
        self.index.get(&normalize(name)).copied()
    }

    /// Champion id -> slug, what the items bound to a champion are checked
    /// against: the same map `ItemDb::with_champion_slugs` takes, read from the
    /// table in use instead of from one reply.
    pub fn slugs(&self) -> &BTreeMap<i64, String> {
        &self.slugs
    }
}

/// `SK_CAP` (ui/overlay.js:631): the keys in row order with their rank caps.
const SKILLS: [(char, f64); 4] = [('Q', 5.0), ('W', 5.0), ('E', 5.0), ('R', 3.0)];

/// Validates the complete Arena order emitted by the provider. Partial or
/// malformed orders are not safe inputs for a concrete next-point hint.
pub fn valid_arena_skill_order(order: &[i64]) -> bool {
    if order.len() != 18 || !order.iter().all(|point| (1..=4).contains(point)) {
        return false;
    }
    let mut counts = [0usize; 4];
    for &point in order {
        counts[point as usize - 1] += 1;
    }
    let ultimate_levels: Vec<usize> = order
        .iter()
        .enumerate()
        .filter_map(|(index, point)| (*point == 4).then_some(index))
        .collect();
    counts[..3] == [5, 5, 5]
        && counts[3] == 3
        && matches!(ultimate_levels.as_slice(), [5, 9, 15] | [5, 10, 15])
}

/// Returns the first still-unfilled point of a verified order.
pub fn next_point(order: &[char], ranks: [u8; 4]) -> Option<char> {
    if order.len() != 18 {
        return None;
    }
    next_saved_point(order, ranks)
}

/// The saved plan may be partial; never suggest a point beyond its last entry.
pub(crate) fn next_saved_point(order: &[char], ranks: [u8; 4]) -> Option<char> {
    if !order.iter().all(|key| matches!(key, 'Q' | 'W' | 'E' | 'R')) {
        return None;
    }
    let caps = [5u8, 5, 5, 3];
    let keys = ['Q', 'W', 'E', 'R'];
    order.iter().enumerate().find_map(|(position, key)| {
        let index = keys.iter().position(|candidate| candidate == key)?;
        let used = order[..position]
            .iter()
            .filter(|seen| **seen == *key)
            .count();
        (used >= usize::from(ranks[index]) && ranks[index] < caps[index]).then_some(*key)
    })
}

#[cfg(test)]
mod arena_skill_order_tests {
    use super::next_point;

    fn order() -> Vec<char> {
        "QWEQQRQQWRWWWEEREE".chars().collect()
    }

    #[test]
    fn next_point_tracks_ranks_caps_and_ultimate_levels() {
        let cases = [
            ([0, 0, 0, 0], Some('Q')),
            ([1, 1, 1, 0], Some('Q')),
            ([5, 5, 5, 0], Some('R')),
            ([5, 5, 5, 3], None),
            ([5, 5, 4, 2], Some('R')),
        ];
        for (ranks, expected) in cases {
            assert_eq!(next_point(&order(), ranks), expected, "ranks: {ranks:?}");
        }
        let order_11 = "QWEQQRQQWRWWWEEREE".chars().collect::<Vec<_>>();
        assert_eq!(next_point(&order_11, [5, 5, 5, 2]), Some('R'));
    }

    #[test]
    fn saved_points_follow_partial_plans_without_relaxing_the_arena_contract() {
        for (plan, ranks, expected) in [
            ("QWEQ", [1, 0, 1, 0], Some('W')),
            ("QQQQQQ", [5, 0, 0, 0], None),
            ("QWEX", [1, 0, 1, 0], None),
            ("QWEQQRQQWRWWWEEREE", [1, 0, 1, 0], Some('W')),
        ] {
            let keys: Vec<_> = plan.chars().collect();
            assert_eq!(super::next_saved_point(&keys, ranks), expected, "{plan}");
            let arena = if keys.len() == 18 { expected } else { None };
            assert_eq!(next_point(&keys, ranks), arena, "{plan}");
        }
    }

    /// A Rift order is never the order of an ARAM game, so the performance
    /// verdict cannot judge ARAM ranks against it.
    #[test]
    fn saved_order_keys_belong_to_the_mode_they_were_saved_for() {
        let saved = serde_json::json!({"103": {
            "order": ["Q", "W", "E", "Q"],
            "context": {"mode": "RIFT", "modeVariant": null}
        }});
        let prefs = crate::prefs::PrefStore::with_snapshot(
            "main",
            [(crate::prefs::keys::SKILL_ORDER_V1, saved.to_string())],
        );
        let rift = serde_json::json!({"queueId": 420, "gameMode": "CLASSIC", "mapId": 11});
        let aram = serde_json::json!({"queueId": 450, "gameMode": "ARAM", "mapId": 12});
        assert_eq!(
            super::saved_order_keys(&prefs, 103, &rift),
            Some(vec!['Q', 'W', 'E', 'Q'])
        );
        assert_eq!(super::saved_order_keys(&prefs, 103, &aram), None);
    }
}

/// One of the four keys of the row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillKey {
    pub key: char,
    /// The skill to put the next point into.
    pub next: bool,
    /// The skill is at its rank cap.
    pub max: bool,
}

/// The line under the keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// Every entry of the saved order is met by the live ranks.
    Maxed(String),
    /// The word and the skill it names.
    Next { label: String, key: char },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skills {
    pub title: String,
    pub keys: [SkillKey; 4],
    pub line: Line,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    /// Not in a game, no champion table, no saved order for this champion and
    /// mode, or no skill named for the next point: nothing is guessed.
    Hidden,
    Shown(Skills),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SkillsModel {
    pub view: View,
    /// The plate's opacity slider (`overlayOpacity_v1`).
    pub opacity_percent: f64,
}

impl SkillsModel {
    /// `renderSkills(p)` of ui/overlay.js:635-690 for the latest `live`
    /// payload. `champions` is the table `LolData.champs` is: the champion
    /// the payload names is looked up in it by name or slug.
    pub fn build(
        live: Option<&Value>,
        champions: Option<&ChampionTable>,
        prefs: &PrefStore,
    ) -> Self {
        let view =
            skills_of(live, champions, prefs, ui_lang(prefs)).map_or(View::Hidden, View::Shown);
        Self {
            view,
            opacity_percent: opacity_percent(prefs),
        }
    }
}

fn skills_of(
    live: Option<&Value>,
    champions: Option<&ChampionTable>,
    prefs: &PrefStore,
    lang: Lang,
) -> Option<Skills> {
    let live = live.filter(|live| truthy(&live["inGame"]))?;
    let abilities = &live["abilities"];
    if !truthy(abilities) {
        return None;
    }
    let champion = champions?.champion_id(&champion_name(&live["champion"])?)?;
    let order = saved_order(prefs, champion, &normalize_context(live))?;

    let ranks = SKILLS.map(|(key, _)| points_of(&abilities[key.to_string().as_str()]));
    if ranks.iter().any(|rank| rank.fract() != 0.0 || *rank < 0.0) {
        return None;
    }
    let mut required = [0; 4];
    let mut next = None;
    // Free ranks do not spend entries; a deviating player gets the earliest missing entry.
    for index in 0..order.len() {
        let key = order.skill_at(index)?;
        let at = SKILLS.iter().position(|(skill, _)| *skill == key)?;
        required[at] += 1;
        if f64::from(required[at]) > ranks[at] {
            next = Some(key);
            break;
        }
    }
    let line = match next {
        None => Line::Maxed(tr("overlay.skillsMaxed", lang).into_owned()),
        Some(key) => Line::Next {
            label: tr("overlay.skillsNext", lang).into_owned(),
            key,
        },
    };
    Some(Skills {
        title: tr("overlay.panel.skills", lang).into_owned(),
        keys: std::array::from_fn(|index| {
            let (key, cap) = SKILLS[index];
            SkillKey {
                key,
                next: next == Some(key),
                max: ranks[index] >= cap,
            }
        }),
        line,
    })
}

/// `String(p.champion)` for what `LolData.champId` receives; a missing or null
/// champion is no key.
fn champion_name(value: &Value) -> Option<String> {
    match value {
        Value::String(name) => Some(name.clone()),
        Value::Number(number) => Some(js_number_string(number.as_f64()?)),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// `a.Q || 0`: a count that is no number reads as no points.
fn points_of(value: &Value) -> f64 {
    value.as_f64().unwrap_or(0.0)
}

/// The order of a saved entry: the list the main window writes, or a string of
/// letters, which the JS reads the same way.
enum Order {
    List(Vec<Value>),
    Text(Vec<u16>),
}

impl Order {
    fn len(&self) -> usize {
        match self {
            Self::List(list) => list.len(),
            Self::Text(units) => units.len(),
        }
    }

    /// The skill at `index`, when it is exactly one of Q, W, E and R.
    fn skill_at(&self, index: usize) -> Option<char> {
        let skill = match self {
            Self::List(list) => {
                let mut letters = list.get(index)?.as_str()?.chars();
                letters.next().filter(|_| letters.next().is_none())?
            }
            Self::Text(units) => char::from_u32(u32::from(*units.get(index)?))?,
        };
        SKILLS.iter().any(|(key, _)| *key == skill).then_some(skill)
    }
}

/// The saved skill order of `champion` as letters, only while it was saved for
/// the running game's mode and variant (the same check the overlay panel
/// does). `None` for an order of another mode, so a Rift order is never
/// judged in ARAM.
pub fn saved_order_keys(prefs: &PrefStore, champion: i64, live: &Value) -> Option<Vec<char>> {
    let order = saved_order(prefs, champion, &normalize_context(live))?;
    let keys: Vec<char> = (0..order.len())
        .map_while(|index| order.skill_at(index))
        .collect();
    (!keys.is_empty()).then_some(keys)
}

/// `LolData.getSkillOrder(champId, normalizeContext(p))` (ui/shared.js:1048)
/// reduced to the order the panel reads. The entry is the champion's, and only
/// while the context it was saved for is the running game's: the same mode and
/// the same mode variant, where a variant the entry does not name at all
/// (`undefined`) is not the `null` of a game without one.
fn saved_order(prefs: &PrefStore, champion: i64, context: &GameContext) -> Option<Order> {
    // The JS `readJSON` also removes a key it cannot parse; the overlay only
    // reads, and an unreadable order shows the same as none.
    let all: Value = prefs.get_json(keys::SKILL_ORDER_V1).unwrap_or(Value::Null);
    let entry = match &all {
        Value::Object(map) => map.get(&champion.to_string()),
        Value::Array(list) => usize::try_from(champion).ok().and_then(|at| list.get(at)),
        _ => None,
    }?;
    if !truthy(entry) {
        return None;
    }
    let saved = &entry["context"];
    if saved["mode"].as_str() != Some(context.mode) {
        return None;
    }
    match (saved.get("modeVariant"), context.mode_variant.as_deref()) {
        (Some(Value::Null), None) => {}
        (Some(Value::String(saved)), Some(running)) if saved == running => {}
        _ => return None,
    }
    match &entry["order"] {
        Value::Array(list) if !list.is_empty() => Some(Order::List(list.clone())),
        Value::String(text) if !text.is_empty() => Some(Order::Text(text.encode_utf16().collect())),
        _ => None,
    }
}
