//! Draft intelligence: team traits and lane matchups, computed from static Data
//! Dragon data (tags and info values). It is purely heuristic and deterministic,
//! with no live or statistics provider, so responses are marked
//! `"heuristic": true`. Read-only and Vanguard-safe: it only uses the already
//! loaded champion.json.
//!
//! Values are never invented. Champions that Data Dragon does not know yet add to
//! no trait and are counted only in `unknown`.
//!
//! Traits per champion, derived from tags and info:
//!   frontline : tags ⊇ "Tank"      OR info_defense >= 7
//!   engage    : tags ⊇ "Tank"      OR (tags ⊇ "Fighter" AND info_defense >= 6)
//!   peel      : tags ⊇ "Support"
//!   burst     : tags ⊇ "Assassin"  OR (tags ⊇ "Mage" AND info_magic >= 8)
//!   scaling   : tags ⊇ "Marksman"  OR info_magic >= 9
//! A champion can satisfy several traits at once. Each satisfied trait adds
//! exactly +1 to the team sum.
//!
//! Damage type per champion, used for comp warnings:
//!   physical : Marksman, Assassin or Fighter without Mage, or info_attack >= info_magic+2
//!   magic    : Mage without Marksman or Assassin, or info_magic >= info_attack+2
//!   hybrid   : both damage types at once (Kayle, Corki, ...)
//! The tags above decide first. The info values decide only when no tag class
//! applies (the grey zone), and a difference below 2 there also gives hybrid.
//! Comp warnings, only with enough known picks and never invented:
//!   comp.noAp / comp.noAd  with at least 3 known allies and 0 magic / 0 physical
//!                         and 0 hybrid (hybrid counts as both damage types)
//!   comp.noFrontline       with at least 4 known allies and 0 frontline
//!
//! Phase profile per champion, used for lane matchups:
//!   early-leaning : tags ⊇ "Assassin" OR "Fighter"
//!   late-leaning  : tags ⊇ "Marksman" OR (tags ⊇ "Mage" AND info_magic >= 8)
//!   otherwise     : neutral
//! Early takes precedence: a champion that meets both conditions counts as early.
//! `early` and `late` of a matchup are in {-1, 0, 1}. They are the advantage of
//! my champion in that phase against this opponent: my lean minus the opponent's lean.

use crate::backend::Backend;
use crate::data_dragon::ChampInfo;
use crate::lock_ext::RwLockExt;
use serde::Serialize;
use std::collections::HashMap;

/// Trait contributions of one champion. Each `true` adds +1 to the team sum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Traits {
    pub(crate) engage: bool,
    pub(crate) frontline: bool,
    peel: bool,
    scaling: bool,
    burst: bool,
}

fn has(tags: &[String], tag: &str) -> bool {
    tags.iter().any(|t| t == tag)
}

/// Mage burst predicate shared by the trait and the phase derivation: a Mage
/// with a high magic rating bursts and leans late.
fn mage_burst(c: &ChampInfo) -> bool {
    has(&c.tags, "Mage") && c.info_magic >= 8
}

/// Derives a champion's traits from tags and info. See the module doc for the rules.
pub(crate) fn derive_traits(c: &ChampInfo) -> Traits {
    let tank = has(&c.tags, "Tank");
    Traits {
        frontline: tank || c.info_defense >= 7,
        engage: tank || (has(&c.tags, "Fighter") && c.info_defense >= 6),
        peel: has(&c.tags, "Support"),
        burst: has(&c.tags, "Assassin") || mage_burst(c),
        scaling: has(&c.tags, "Marksman") || c.info_magic >= 9,
    }
}

/// Primary damage type. Exactly one variant. Hybrid only when both damage paths
/// are clearly present. Unknown champions never reach this.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Damage {
    Physical,
    Magic,
    Hybrid,
}

/// Damage type from tags and info. Mage without a physical class gives Magic.
/// Marksman, Assassin or Fighter without Mage gives Physical. Both give Hybrid.
/// The info values decide only the grey zone, where the difference is at least 2.
pub(crate) fn derive_damage(c: &ChampInfo) -> Damage {
    let mage = has(&c.tags, "Mage");
    let physical_class =
        has(&c.tags, "Marksman") || has(&c.tags, "Assassin") || has(&c.tags, "Fighter");
    if mage && physical_class {
        return Damage::Hybrid;
    }
    if mage {
        return Damage::Magic;
    }
    if physical_class {
        return Damage::Physical;
    }
    if c.info_magic >= c.info_attack.saturating_add(2) {
        Damage::Magic
    } else if c.info_attack >= c.info_magic.saturating_add(2) {
        Damage::Physical
    } else {
        Damage::Hybrid
    }
}

/// Game-phase lean of a champion. Exactly one variant. Early takes precedence.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Early,
    Late,
    Neutral,
}

/// Derives a champion's phase profile from tags and info. See the module doc.
fn derive_phase(c: &ChampInfo) -> Phase {
    let early = has(&c.tags, "Assassin") || has(&c.tags, "Fighter");
    if early {
        return Phase::Early;
    }
    let late = has(&c.tags, "Marksman") || mage_burst(c);
    if late {
        Phase::Late
    } else {
        Phase::Neutral
    }
}

impl Phase {
    fn leans_early(self) -> bool {
        self == Phase::Early
    }
    fn leans_late(self) -> bool {
        self == Phase::Late
    }
}

/// Matchup advantage of my champion against the opponent, per phase, in {-1, 0, 1}.
/// It is my lean minus the opponent's lean.
fn matchup_advantage(mine: Phase, enemy: Phase) -> (i8, i8) {
    let early = mine.leans_early() as i8 - enemy.leans_early() as i8;
    let late = mine.leans_late() as i8 - enemy.leans_late() as i8;
    (early, late)
}

/// Verdict from the phase advantages. Sum > 0 gives FAVORED, sum < 0 gives
/// UNFAVORED, and anything else gives EVEN.
fn verdict(early: i8, late: i8) -> &'static str {
    match (early + late).cmp(&0) {
        std::cmp::Ordering::Greater => "FAVORED",
        std::cmp::Ordering::Less => "UNFAVORED",
        std::cmp::Ordering::Equal => "EVEN",
    }
}

/// Aggregated trait counts for one team. `known` and `unknown` count champions
/// found and not found in Data Dragon. Unknown champions add to no trait.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
struct TeamTraits {
    engage: u32,
    frontline: u32,
    peel: u32,
    scaling: u32,
    burst: u32,
    physical: u32,
    magic: u32,
    hybrid: u32,
    known: u32,
    unknown: u32,
}

/// Sums the traits over one team. IDs missing from `map` only increase `unknown`.
fn aggregate_team(ids: &[i64], map: &HashMap<i64, ChampInfo>) -> TeamTraits {
    let mut t = TeamTraits::default();
    for &id in ids {
        match map.get(&id) {
            Some(c) => {
                let tr = derive_traits(c);
                t.known += 1;
                t.engage += u32::from(tr.engage);
                t.frontline += u32::from(tr.frontline);
                t.peel += u32::from(tr.peel);
                t.scaling += u32::from(tr.scaling);
                t.burst += u32::from(tr.burst);
                match derive_damage(c) {
                    Damage::Physical => t.physical += 1,
                    Damage::Magic => t.magic += 1,
                    Damage::Hybrid => t.hybrid += 1,
                }
            }
            None => t.unknown += 1,
        }
    }
    t
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Matchup {
    #[serde(rename = "championId")]
    champion_id: i64,
    name: String,
    verdict: &'static str,
    early: i8,
    late: i8,
}

/// Lane matchups of my champion against each KNOWN opponent. Unknown opponents are
/// skipped entirely and never filled with placeholders. If my champion is unknown
/// or 0, the list stays empty.
fn build_matchups(
    my_champion_id: i64,
    enemy_ids: &[i64],
    map: &HashMap<i64, ChampInfo>,
) -> Vec<Matchup> {
    let Some(me) = map.get(&my_champion_id) else {
        return Vec::new();
    };
    let my_phase = derive_phase(me);
    enemy_ids
        .iter()
        .filter_map(|&id| {
            let enemy = map.get(&id)?;
            let (early, late) = matchup_advantage(my_phase, derive_phase(enemy));
            Some(Matchup {
                champion_id: id,
                name: enemy.name.clone(),
                verdict: verdict(early, late),
                early,
                late,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct DraftIntel {
    heuristic: bool,
    ally: TeamTraits,
    enemy: TeamTraits,
    matchups: Vec<Matchup>,
    warnings: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    candidates: Option<Vec<BenchCandidate>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct BenchCandidate {
    champion_id: i64,
    warnings: Vec<&'static str>,
}

/// Comp warnings use known allies only. The thresholds prevent false alarms
/// during the early ban phase, when only one or two picks are known.
fn compose_warnings(ally: &TeamTraits) -> Vec<&'static str> {
    let mut out = Vec::new();
    if ally.known >= 3 {
        if ally.magic == 0 && ally.hybrid == 0 {
            out.push("comp.noAp");
        }
        if ally.physical == 0 && ally.hybrid == 0 {
            out.push("comp.noAd");
        }
    }
    if ally.known >= 4 && ally.frontline == 0 {
        out.push("comp.noFrontline");
    }
    out
}

/// Computes draft intel for the current champ select from the already loaded Data
/// Dragon data. Deterministic, always `heuristic: true`.
fn compute(
    my_champion_id: i64,
    ally_ids: &[i64],
    enemy_ids: &[i64],
    map: &HashMap<i64, ChampInfo>,
) -> DraftIntel {
    let ally = aggregate_team(ally_ids, map);
    let warnings = compose_warnings(&ally);
    DraftIntel {
        heuristic: true,
        ally,
        enemy: aggregate_team(enemy_ids, map),
        matchups: build_matchups(my_champion_id, enemy_ids, map),
        warnings,
        candidates: None,
    }
}

fn bench_candidates(
    local: i64,
    allies: &[i64],
    candidates: &[i64],
    map: &HashMap<i64, ChampInfo>,
) -> Vec<BenchCandidate> {
    let Ok(mut team) = <[i64; 5]>::try_from(allies) else {
        return Vec::new();
    };
    let Some(slot) = team.iter().position(|&id| id == local) else {
        return Vec::new();
    };
    // Missing class data must not make a swap appear to resolve a warning.
    let known = |id: &i64| *id > 0 && map.get(id).is_some_and(ChampInfo::has_traits);
    if team
        .iter()
        .enumerate()
        .any(|(i, id)| !known(id) || team[..i].contains(id))
    {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for &champion_id in candidates {
        if !known(&champion_id)
            || allies.contains(&champion_id)
            || rows
                .iter()
                .any(|row: &BenchCandidate| row.champion_id == champion_id)
        {
            continue;
        }
        team[slot] = champion_id;
        rows.push(BenchCandidate {
            champion_id,
            warnings: compose_warnings(&aggregate_team(&team, map)),
        });
    }
    rows
}

/// Command: team traits and lane matchups from the loaded champion data.
/// Read-only, with no live query. See `DraftIntel` for the response shape.
pub(crate) async fn get_draft_intel(
    backend: &Backend<'_>,
    my_champion_id: i64,
    ally_ids: Vec<i64>,
    enemy_ids: Vec<i64>,
    candidate_ids: Option<Vec<i64>>,
) -> DraftIntel {
    crate::data_dragon::ensure(backend).await;
    let map = backend.champions.read_recover();
    let mut intel = compute(my_champion_id, &ally_ids, &enemy_ids, &map);
    intel.candidates =
        candidate_ids.map(|ids| bench_candidates(my_champion_id, &ally_ids, &ids, &map));
    intel
}

/// Heuristic matchup score of a candidate against the known opponents: the mean of
/// (early + late) / 2 over all opponents that Data Dragon knows, in [-1, 1].
/// Returns `None` if the candidate or every opponent is unknown. Used by the pick
/// advisor in pick_advisor.rs.
pub(crate) fn advisor_matchup_score(
    my_champion_id: i64,
    enemy_ids: &[i64],
    map: &HashMap<i64, ChampInfo>,
) -> Option<f64> {
    // The same mean build_matchups would produce, without building the list
    // (and its cloned names) just to average it: same opponents, same order,
    // same per-matchup term.
    let me = map.get(&my_champion_id)?;
    let my_phase = derive_phase(me);
    let (mut sum, mut count) = (0.0_f64, 0_usize);
    for &id in enemy_ids {
        let Some(enemy) = map.get(&id) else {
            continue;
        };
        let (early, late) = matchup_advantage(my_phase, derive_phase(enemy));
        sum += f64::from(early + late) / 2.0;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    Some(sum / count as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn champ(name: &str, tags: &[&str], attack: u8, defense: u8, magic: u8) -> ChampInfo {
        ChampInfo {
            name: name.to_string(),
            slug: name.to_string(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            info_attack: attack,
            info_defense: defense,
            info_magic: magic,
        }
    }

    #[test]
    fn traits_tank_is_frontline_and_engage() {
        let t = derive_traits(&champ("Leona", &["Tank", "Support"], 4, 6, 5));
        assert!(t.frontline);
        assert!(t.engage);
        assert!(t.peel);
        assert!(!t.burst);
        assert!(!t.scaling);
    }

    #[test]
    fn traits_fighter_engage_needs_defense() {
        // A Fighter engages at defense 6 but not at 5.
        let engaging = derive_traits(&champ("Sett", &["Fighter", "Tank"], 8, 7, 4));
        assert!(engaging.engage); // Tank engages regardless
        let bruiser = derive_traits(&champ("Riven", &["Fighter", "Assassin"], 8, 5, 1));
        assert!(!bruiser.engage); // Fighter, but defense < 6 and not a Tank
        assert!(bruiser.burst); // Assassin gives burst
    }

    #[test]
    fn traits_high_defense_frontline_without_tag() {
        // defense >= 7 gives frontline even without the Tank tag.
        let t = derive_traits(&champ("Ornn", &["Fighter"], 5, 9, 3));
        assert!(t.frontline);
    }

    #[test]
    fn traits_mage_burst_and_scaling() {
        // Mage with magic 8 gives burst. Magic 9 also gives scaling.
        let veigar = derive_traits(&champ("Veigar", &["Mage"], 2, 2, 10));
        assert!(veigar.burst);
        assert!(veigar.scaling);
        // Mage with magic 7 gives neither burst nor scaling.
        let low = derive_traits(&champ("LowMage", &["Mage"], 2, 3, 7));
        assert!(!low.burst);
        assert!(!low.scaling);
    }

    #[test]
    fn traits_marksman_scaling() {
        let t = derive_traits(&champ("Jinx", &["Marksman"], 9, 2, 4));
        assert!(t.scaling);
        assert!(!t.frontline);
        assert!(!t.engage);
    }

    fn sample_map() -> HashMap<i64, ChampInfo> {
        let mut m = HashMap::new();
        m.insert(1i64, champ("Leona", &["Tank", "Support"], 4, 6, 5)); // frontline, engage, peel
        m.insert(2i64, champ("Jinx", &["Marksman"], 9, 2, 4)); // scaling
        m.insert(3i64, champ("Zed", &["Assassin"], 6, 3, 1)); // burst
        m
    }

    #[test]
    fn aggregate_counts_traits_and_unknowns() {
        let map = sample_map();
        let t = aggregate_team(&[1, 2, 3, 999], &map);
        assert_eq!(t.known, 3);
        assert_eq!(t.unknown, 1);
        assert_eq!(t.frontline, 1);
        assert_eq!(t.engage, 1);
        assert_eq!(t.peel, 1);
        assert_eq!(t.scaling, 1);
        assert_eq!(t.burst, 1);
    }

    #[test]
    fn aggregate_empty_and_all_unknown() {
        let map = sample_map();
        assert_eq!(aggregate_team(&[], &map), TeamTraits::default());
        let t = aggregate_team(&[100, 101], &map);
        assert_eq!(t.known, 0);
        assert_eq!(t.unknown, 2);
        assert_eq!(t.frontline, 0);
    }

    #[test]
    fn phase_profiles() {
        assert_eq!(
            derive_phase(&champ("Zed", &["Assassin"], 6, 3, 1)),
            Phase::Early
        );
        assert_eq!(
            derive_phase(&champ("Riven", &["Fighter"], 8, 5, 1)),
            Phase::Early
        );
        assert_eq!(
            derive_phase(&champ("Jinx", &["Marksman"], 9, 2, 4)),
            Phase::Late
        );
        assert_eq!(
            derive_phase(&champ("Veigar", &["Mage"], 2, 2, 9)),
            Phase::Late
        );
        // A Mage with magic below 8 is not late-leaning.
        assert_eq!(
            derive_phase(&champ("Lulu", &["Mage", "Support"], 4, 5, 7)),
            Phase::Neutral
        );
        // Assassin takes precedence, even with Marksman as well.
        assert_eq!(
            derive_phase(&champ("Mixed", &["Assassin", "Marksman"], 7, 3, 2)),
            Phase::Early
        );
    }

    #[test]
    fn matchup_early_vs_late() {
        // Early vs Late: early +1, late -1. The sum is 0, so the verdict is EVEN.
        let (e, l) = matchup_advantage(Phase::Early, Phase::Late);
        assert_eq!((e, l), (1, -1));
        assert_eq!(verdict(e, l), "EVEN");
    }

    #[test]
    fn matchup_verdicts() {
        // Early vs Neutral: early +1, late 0, so FAVORED.
        let (e, l) = matchup_advantage(Phase::Early, Phase::Neutral);
        assert_eq!((e, l), (1, 0));
        assert_eq!(verdict(e, l), "FAVORED");
        // Neutral vs Late: early 0, late -1, so UNFAVORED.
        let (e, l) = matchup_advantage(Phase::Neutral, Phase::Late);
        assert_eq!((e, l), (0, -1));
        assert_eq!(verdict(e, l), "UNFAVORED");
        // Same phase gives 0/0, so EVEN.
        let (e, l) = matchup_advantage(Phase::Early, Phase::Early);
        assert_eq!((e, l), (0, 0));
        assert_eq!(verdict(e, l), "EVEN");
    }

    #[test]
    fn build_matchups_skips_unknown_enemies() {
        let map = sample_map();
        // Me: Zed (Assassin, early). Opponents: Jinx (late, known) and 999 (unknown).
        let m = build_matchups(3, &[2, 999], &map);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].champion_id, 2);
        assert_eq!(m[0].name, "Jinx");
        assert_eq!(m[0].early, 1);
        assert_eq!(m[0].late, -1);
        assert_eq!(m[0].verdict, "EVEN");
    }

    #[test]
    fn build_matchups_empty_when_my_champ_unknown_or_zero() {
        let map = sample_map();
        assert!(build_matchups(0, &[2, 3], &map).is_empty());
        assert!(build_matchups(999, &[2, 3], &map).is_empty());
    }

    #[test]
    fn compute_full_shape() {
        let map = sample_map();
        // Me: Zed. Allies: [Zed, Leona, Jinx]. Enemies: [Jinx, unknown].
        let intel = compute(3, &[3, 1, 2], &[2, 999], &map);
        assert!(intel.heuristic);
        assert_eq!(intel.ally.known, 3);
        assert_eq!(intel.ally.frontline, 1);
        assert_eq!(intel.ally.burst, 1);
        assert_eq!(intel.ally.scaling, 1);
        assert_eq!(intel.enemy.known, 1);
        assert_eq!(intel.enemy.unknown, 1);
        assert_eq!(intel.matchups.len(), 1);
        assert_eq!(intel.ally.physical, 2); // Jinx and Zed
        assert_eq!(intel.ally.hybrid, 1); // Leona (Support, in the info grey zone)
        assert!(intel.warnings.is_empty()); // Hybrid counts as having magic access
    }

    #[test]
    fn damage_marksman_physical_mage_magic_both_hybrid() {
        assert_eq!(
            derive_damage(&champ("Jinx", &["Marksman"], 9, 2, 4)),
            Damage::Physical
        );
        assert_eq!(
            derive_damage(&champ("Veigar", &["Mage"], 2, 2, 10)),
            Damage::Magic
        );
        assert_eq!(
            derive_damage(&champ("Kayle", &["Mage", "Marksman"], 6, 3, 7)),
            Damage::Hybrid
        );
    }

    #[test]
    fn bench_replaces_only_the_local_pick_and_keeps_unresolved_warnings() {
        let mut map = sample_map();
        for id in 4..=6 {
            map.insert(id, champ("Fighter", &["Fighter"], 8, 5, 1));
        }
        map.insert(7, champ("Mage", &["Mage"], 2, 2, 9));
        map.insert(8, ChampInfo::default());
        let team = [2, 3, 4, 5, 6];
        let rows = bench_candidates(4, &team, &[7, 1, 7, 999, 8, 2, 0], &map);
        assert_eq!(
            serde_json::to_value(rows).unwrap(),
            serde_json::json!([
                {"championId":7, "warnings":["comp.noFrontline"]},
                {"championId":1, "warnings":[]}
            ])
        );
        let with_tank = [2, 3, 1, 5, 6];
        assert_eq!(
            bench_candidates(1, &with_tank, &[7], &map)[0].warnings,
            ["comp.noFrontline"]
        );
        for invalid in [
            &[2, 3, 4, 5][..],
            &[2, 3, 4, 5, 4],
            &[2, 3, 4, 5, 999],
            &[2, 3, 4, 5, 8],
            &[2, 3, 1, 5, 6],
        ] {
            assert!(bench_candidates(4, invalid, &[7], &map).is_empty());
        }
    }

    #[test]
    fn warnings_all_ad_team_no_ap() {
        let mut map = HashMap::new();
        map.insert(2, champ("Jinx", &["Marksman"], 9, 2, 4));
        map.insert(3, champ("Zed", &["Assassin"], 6, 3, 1));
        map.insert(4, champ("Riven", &["Fighter"], 8, 5, 1));
        let intel = compute(2, &[2, 3, 4], &[], &map);
        assert_eq!(intel.ally.physical, 3);
        assert_eq!(intel.ally.magic, 0);
        assert_eq!(intel.ally.hybrid, 0);
        assert_eq!(intel.warnings, vec!["comp.noAp"]);
    }

    #[test]
    fn warnings_skip_early_draft() {
        let map = sample_map();
        // Only 2 known allies, so no comp warning.
        let intel = compute(2, &[2, 3], &[], &map);
        assert!(intel.warnings.is_empty());
    }

    #[test]
    fn warnings_all_ap_team_no_ad() {
        let mut map = HashMap::new();
        map.insert(1, champ("Veigar", &["Mage"], 2, 2, 10));
        map.insert(2, champ("Annie", &["Mage"], 2, 3, 10));
        map.insert(3, champ("Brand", &["Mage"], 2, 2, 9));
        let intel = compute(1, &[1, 2, 3], &[], &map);
        assert_eq!(intel.ally.magic, 3);
        assert_eq!(intel.warnings, vec!["comp.noAd"]);
    }

    #[test]
    fn warnings_four_squishies_no_frontline() {
        let mut map = HashMap::new();
        map.insert(1, champ("Jinx", &["Marksman"], 9, 2, 4));
        map.insert(2, champ("Zed", &["Assassin"], 6, 3, 1));
        map.insert(3, champ("Ahri", &["Mage", "Assassin"], 3, 4, 8));
        map.insert(4, champ("Ashe", &["Marksman"], 7, 3, 2));
        let intel = compute(1, &[1, 2, 3, 4], &[], &map);
        assert!(intel.warnings.contains(&"comp.noFrontline"));
    }
}
