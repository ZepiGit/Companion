//! Draft Intelligence: Team-Traits + Lane-Matchups aus statischen Data-Dragon-
//! Daten (Tags + info-Werte). Rein heuristisch, deterministisch und ohne jeden
//! Live-/Statistik-Provider — deshalb im Response mit `"heuristic": true`
//! gekennzeichnet. Read-only, Vanguard-safe: nur bereits geladene champion.json.
//!
//! Es werden NIE Werte erfunden: Champions, die Data Dragon (noch) nicht kennt,
//! tragen zu KEINEM Trait bei und zählen ausschließlich in `unknown` mit.
//!
//! ─── Trait-Ableitung je Champion (deterministisch aus tags + info) ───────────
//!   frontline : tags ⊇ "Tank"      ODER info_defense >= 7
//!   engage    : tags ⊇ "Tank"      ODER (tags ⊇ "Fighter" UND info_defense >= 6)
//!   peel      : tags ⊇ "Support"
//!   burst     : tags ⊇ "Assassin"  ODER (tags ⊇ "Mage" UND info_magic >= 8)
//!   scaling   : tags ⊇ "Marksman"  ODER info_magic >= 9
//! Ein Champion kann mehrere Traits gleichzeitig erfüllen; jeder erfüllte Trait
//! zählt in der Team-Summe genau +1.
//!
//! ─── Schadensart je Champion (für Comp-Warnungen) ──────────────────────────
//!   physical : Marksman/Assassin/Fighter ohne Mage, oder info_attack ≥ info_magic+2
//!   magic    : Mage ohne Marksman/Assassin, oder info_magic ≥ info_attack+2
//!   hybrid   : beide Schadensarten gleichzeitig (Kayle, Corki, …)
//! Comp-Warnungen (nur bei genug bekannten Picks, nie erfunden):
//!   comp.noAp / comp.noAd  bei ≥3 bekannten Allies und 0 Magic bzw. 0 Physical
//!   comp.noFrontline       bei ≥4 bekannten Allies und 0 Frontline

//!
//! ─── Phasen-Profil je Champion (für die Lane-Matchups) ───────────────────────
//!   early-leaning : tags ⊇ "Assassin" ODER "Fighter"
//!   late-leaning  : tags ⊇ "Marksman" ODER (tags ⊇ "Mage" UND info_magic >= 8)
//!   sonst         : neutral
//! Early hat Vorrang: erfüllt ein Champion beide Bedingungen, gilt er als early.
//! `early`/`late` eines Matchups ∈ {-1,0,1} = Vorteil MEINES Champions in der
//! jeweiligen Phase gegen diesen Gegner (mein Lean minus gegnerischer Lean).

use crate::data_dragon::{ChampInfo, ChampMap};
use crate::lock_ext::RwLockExt;
use serde::Serialize;
use std::collections::HashMap;
use tauri::State;

/// Trait-Beiträge eines einzelnen Champions (je true = trägt +1 zur Team-Summe).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Traits {
    engage: bool,
    frontline: bool,
    peel: bool,
    scaling: bool,
    burst: bool,
}

fn has(tags: &[String], tag: &str) -> bool {
    tags.iter().any(|t| t == tag)
}

/// Traits eines Champions aus tags + info ableiten. Siehe Modul-Doc für die
/// Tabelle. Rein und testbar.
fn derive_traits(c: &ChampInfo) -> Traits {
    let tank = has(&c.tags, "Tank");
    Traits {
        frontline: tank || c.info_defense >= 7,
        engage: tank || (has(&c.tags, "Fighter") && c.info_defense >= 6),
        peel: has(&c.tags, "Support"),
        burst: has(&c.tags, "Assassin") || (has(&c.tags, "Mage") && c.info_magic >= 8),
        scaling: has(&c.tags, "Marksman") || c.info_magic >= 9,
    }
}

/// Primäre Schadensart. Genau eine Variante — Hybrid nur wenn beide
/// Schadenswege klar vorhanden sind. Unbekannte Champs rufen das nie auf.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Damage {
    Physical,
    Magic,
    Hybrid,
}

/// Schadensart aus Tags + info. Mage ohne Auto-Attack-Klasse → Magic;
/// Marksman/Assassin/Fighter ohne Mage → Physical; beides → Hybrid.
/// info-Werte entscheiden nur den Graubereich (Differenz ≥ 2).
fn derive_damage(c: &ChampInfo) -> Damage {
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

/// Spielphasen-Neigung eines Champions. Genau eine Variante — Early hat Vorrang.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Early,
    Late,
    Neutral,
}

/// Phasen-Profil aus tags + info ableiten. Siehe Modul-Doc. Rein und testbar.
fn derive_phase(c: &ChampInfo) -> Phase {
    let early = has(&c.tags, "Assassin") || has(&c.tags, "Fighter");
    if early {
        return Phase::Early;
    }
    let late = has(&c.tags, "Marksman") || (has(&c.tags, "Mage") && c.info_magic >= 8);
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

/// Matchup-Vorteil meines Champions gegen den Gegner, je Phase in {-1,0,1}
/// (mein Lean minus gegnerischer Lean). Rein und testbar.
fn matchup_advantage(mine: Phase, enemy: Phase) -> (i8, i8) {
    let early = mine.leans_early() as i8 - enemy.leans_early() as i8;
    let late = mine.leans_late() as i8 - enemy.leans_late() as i8;
    (early, late)
}

/// Verdikt aus dem Phasen-Vorteil: Summe > 0 ⇒ FAVORED, < 0 ⇒ UNFAVORED,
/// sonst EVEN. Rein und testbar.
fn verdict(early: i8, late: i8) -> &'static str {
    match (early + late).cmp(&0) {
        std::cmp::Ordering::Greater => "FAVORED",
        std::cmp::Ordering::Less => "UNFAVORED",
        std::cmp::Ordering::Equal => "EVEN",
    }
}

/// Aggregierte Trait-Zählung einer Mannschaft. `known`/`unknown` = in Data Dragon
/// gefundene / nicht gefundene Champions; Unbekannte tragen zu keinem Trait bei.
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

/// Trait-Summe über eine Mannschaft bilden. Unbekannte IDs (nicht in `map`)
/// erhöhen nur `unknown`. Rein und testbar.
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

/// Lane-Matchups meines Champions gegen jeden BEKANNTEN Gegner. Unbekannte Gegner
/// werden komplett übersprungen (nie mit Platzhaltern gefüllt). Ist mein Champion
/// unbekannt/0, bleibt die Liste leer. Rein und testbar.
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
pub struct DraftIntel {
    heuristic: bool,
    ally: TeamTraits,
    enemy: TeamTraits,
    matchups: Vec<Matchup>,
    warnings: Vec<&'static str>,
}

/// Comp-Warnungen nur aus bekannten Allies. Schwellen verhindern
/// Fehlalarme in der frühen Ban-Phase (1–2 Picks).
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

/// Draft-Intel für den aktuellen Champ-Select berechnen. Rein aus den bereits
/// geladenen Data-Dragon-Daten — deterministisch, `heuristic: true`.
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
    }
}

/// Tauri-Command: Team-Traits + Lane-Matchups aus den geladenen Champion-Daten.
/// Read-only; keine Live-Abfrage. Antwortform siehe DraftIntel.
#[tauri::command]
pub fn get_draft_intel(
    my_champion_id: i64,
    ally_ids: Vec<i64>,
    enemy_ids: Vec<i64>,
    champs: State<ChampMap>,
) -> DraftIntel {
    let map = champs.read_recover();
    compute(my_champion_id, &ally_ids, &enemy_ids, &map)
}

/// Heuristischer Matchup-Score eines Kandidaten gegen die bekannten Gegner:
/// Mittel von (early+late)/2 über alle in Data Dragon bekannten Gegner,
/// im Bereich [-1, 1]. `None`, wenn Kandidat oder alle Gegner unbekannt sind
/// (nichts erfinden). Pub(crate) für den Pick-Advisor (pick_advisor.rs).
pub(crate) fn advisor_matchup_score(
    my_champion_id: i64,
    enemy_ids: &[i64],
    map: &HashMap<i64, ChampInfo>,
) -> Option<f64> {
    let matchups = build_matchups(my_champion_id, enemy_ids, map);
    if matchups.is_empty() {
        return None;
    }
    let sum: f64 = matchups
        .iter()
        .map(|m| f64::from(m.early + m.late) / 2.0)
        .sum();
    Some(sum / matchups.len() as f64)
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

    // ─── Trait-Ableitung ─────────────────────────────────────────────────────

    #[test]
    fn traits_tank_is_frontline_and_engage() {
        // Leona: Tank/Support → frontline + engage + peel.
        let t = derive_traits(&champ("Leona", &["Tank", "Support"], 4, 6, 5));
        assert!(t.frontline);
        assert!(t.engage);
        assert!(t.peel);
        assert!(!t.burst);
        assert!(!t.scaling);
    }

    #[test]
    fn traits_fighter_engage_needs_defense() {
        // Fighter mit defense 6 engaget, mit 5 nicht.
        let engaging = derive_traits(&champ("Sett", &["Fighter", "Tank"], 8, 7, 4));
        assert!(engaging.engage); // Tank ⇒ engage ohnehin
        let bruiser = derive_traits(&champ("Riven", &["Fighter", "Assassin"], 8, 5, 1));
        assert!(!bruiser.engage); // Fighter, aber defense < 6 und kein Tank
        assert!(bruiser.burst); // Assassin ⇒ burst
    }

    #[test]
    fn traits_high_defense_frontline_without_tag() {
        // defense >= 7 macht frontline, auch ohne Tank-Tag.
        let t = derive_traits(&champ("Ornn", &["Fighter"], 5, 9, 3));
        assert!(t.frontline);
    }

    #[test]
    fn traits_mage_burst_and_scaling() {
        // Mage mit magic 8 → burst; magic 9 → zusätzlich scaling.
        let veigar = derive_traits(&champ("Veigar", &["Mage"], 2, 2, 10));
        assert!(veigar.burst);
        assert!(veigar.scaling);
        // Mage mit magic 7 → weder burst noch scaling.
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

    // ─── Team-Aggregation ────────────────────────────────────────────────────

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
        // 1,2,3 bekannt + 999 unbekannt.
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

    // ─── Matchups + Verdikt ──────────────────────────────────────────────────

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
        // Mage mit magic < 8 ist nicht late-leaning.
        assert_eq!(
            derive_phase(&champ("Lulu", &["Mage", "Support"], 4, 5, 7)),
            Phase::Neutral
        );
        // Assassin hat Vorrang, auch wenn zusätzlich Marksman.
        assert_eq!(
            derive_phase(&champ("Mixed", &["Assassin", "Marksman"], 7, 3, 2)),
            Phase::Early
        );
    }

    #[test]
    fn matchup_early_vs_late() {
        // Early gegen Late: early +1, late -1 ⇒ FAVORED.
        let (e, l) = matchup_advantage(Phase::Early, Phase::Late);
        assert_eq!((e, l), (1, -1));
        assert_eq!(verdict(e, l), "EVEN"); // Summe 0 → EVEN
    }

    #[test]
    fn matchup_verdicts() {
        // Early vs Neutral: early +1, late 0 ⇒ FAVORED.
        let (e, l) = matchup_advantage(Phase::Early, Phase::Neutral);
        assert_eq!((e, l), (1, 0));
        assert_eq!(verdict(e, l), "FAVORED");
        // Neutral vs Late: early 0, late -1 ⇒ UNFAVORED.
        let (e, l) = matchup_advantage(Phase::Neutral, Phase::Late);
        assert_eq!((e, l), (0, -1));
        assert_eq!(verdict(e, l), "UNFAVORED");
        // Gleiche Phase ⇒ 0/0 ⇒ EVEN.
        let (e, l) = matchup_advantage(Phase::Early, Phase::Early);
        assert_eq!((e, l), (0, 0));
        assert_eq!(verdict(e, l), "EVEN");
    }

    #[test]
    fn build_matchups_skips_unknown_enemies() {
        let map = sample_map();
        // Ich = Zed (Assassin, early). Gegner: Jinx (late, bekannt), 999 (unbekannt).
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
        // Ich = Zed, Ally = [Zed, Leona, Jinx], Enemy = [Jinx, unknown].
        let intel = compute(3, &[3, 1, 2], &[2, 999], &map);
        assert!(intel.heuristic);
        assert_eq!(intel.ally.known, 3);
        assert_eq!(intel.ally.frontline, 1);
        assert_eq!(intel.ally.burst, 1);
        assert_eq!(intel.ally.scaling, 1);
        assert_eq!(intel.enemy.known, 1);
        assert_eq!(intel.enemy.unknown, 1);
        assert_eq!(intel.matchups.len(), 1);
        assert_eq!(intel.ally.physical, 2); // Jinx + Zed
        assert_eq!(intel.ally.hybrid, 1); // Leona (Support, info-Graubereich)
        assert!(intel.warnings.is_empty()); // Hybrid zählt als Magic-Zugang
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
        // Nur 2 bekannte Allies → keine Comp-Warnung.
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
