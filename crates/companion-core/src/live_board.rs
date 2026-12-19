//! The live board of the live tab (`#live-rec`), the no-game hint
//! (`#live-empty`) and the customize drawer (`#customize-drawer`), ported
//! from ui/main.js and ui/tab-router.js: `renderLivePanel` with its card
//! renderers, the matchup card behind its signature gate, the next-buy card
//! (`updateGoldTarget`, over the gold logic of [`crate::build`]), the Mayhem
//! card (`renderLiveMayhem`, the live augment selection, the end-of-game
//! picks), the `live` listener's lifecycle writes (`currentChamp`, the skips
//! of a new match, the bought manual target) and the whole customize block
//! (order, hidden widgets, toast with undo, drag and keyboard moves, the
//! drawer's focus). Pinned against the running JS through
//! `tests/golden/live_board.json` (`tools/oracle/cases/live_board.mjs`).

pub mod aram;
pub mod arena;
pub mod board;
pub mod build_window;
pub mod dashboard;
pub mod facts;
pub mod mayhem;
pub mod next_buy;
pub mod panel;
pub mod performance;
pub mod synergy;
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub mod script;

pub use board::{live_event, Effect, Env, Hosts, LiveBoard, MatchupsCard, Outcome};
pub use dashboard::{Dashboard, Focus, Rect, Toast, CARDS, MAYHEM_CARD};
pub use facts::{team_facts, Channel, KitCounts, SideFacts, TeamFacts};
pub use mayhem::{AdviceLine, MarkedPick, MayhemRow, MayhemView, OfferKey, OfferSlot, TierScope};
pub use next_buy::NextBuyView;
pub use panel::{DataStatus, Freshness, LiveAugment, PanelView, SkillsHost, SourceMark};

/// Percentages in physical, magic, true order. Never mix live totals with
/// averages from a different population, even if just one player is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageShare {
    pub percentages: [u8; 3],
    /// Channels included in the profile; false means telemetry was missing.
    pub available: [bool; 3],
    pub estimated: bool,
}

pub fn team_damage(live: &serde_json::Value) -> [Option<DamageShare>; 2] {
    let Some(players) = live["players"].as_array() else {
        return [None; 2];
    };
    let sides = match live["team"].as_str() {
        Some("ORDER") => ["ORDER", "CHAOS"],
        Some("CHAOS") => ["CHAOS", "ORDER"],
        _ => return [None; 2],
    };
    if players
        .iter()
        .any(|p| !matches!(p["team"].as_str(), Some("ORDER" | "CHAOS")))
    {
        return [None; 2];
    }
    sides.map(|side| {
        let share = |estimated| {
            let key = if estimated {
                "damageEstimate"
            } else {
                "damageToChampions"
            };
            if !players.iter().any(|p| p["team"] == side) {
                return None;
            }
            let mut sums = [0.0; 3];
            let mut available = [true; 3];
            for player in players.iter().filter(|p| p["team"] == side) {
                let damage = &player[key];
                for ((sum, present), field) in sums
                    .iter_mut()
                    .zip(available.iter_mut())
                    .zip(["physical", "magic", "true"])
                {
                    if let Some(value) = damage[field].as_f64().filter(|value| *value >= 0.0) {
                        *sum += value;
                    } else {
                        // A missing channel cannot be treated as zero. Drop it
                        // for the whole team rather than undercounting it.
                        *present = false;
                    }
                }
            }
            let total = sums
                .iter()
                .zip(available)
                .filter_map(|(sum, present)| present.then_some(*sum))
                .sum::<f64>();
            if total <= 0.0 || !total.is_finite() {
                return None;
            }
            let exact = sums.map(|value| value / total * 100.0);
            let mut percentages = [0; 3];
            for (percentage, (value, present)) in
                percentages.iter_mut().zip(exact.into_iter().zip(available))
            {
                if present {
                    *percentage = value.floor() as u8;
                }
            }
            let mut order = [0, 1, 2];
            order.sort_unstable_by(|&a, &b| exact[b].fract().total_cmp(&exact[a].fract()));
            for i in order.into_iter().filter(|&i| available[i]).take(
                100 - percentages
                    .iter()
                    .map(|&value| usize::from(value))
                    .sum::<usize>(),
            ) {
                percentages[i] += 1;
            }
            Some(DamageShare {
                percentages,
                available,
                estimated,
            })
        };
        share(false).or_else(|| share(true))
    })
}

#[cfg(test)]
mod damage_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn damage_uses_whole_teams_and_never_blends_sources() {
        let mut live = json!({"team":"CHAOS", "players":[
            {"team":"ORDER","damageToChampions":{"physical":4,"magic":0}},
            {"team":"CHAOS","damageToChampions":{"physical":900,"magic":0,"true":0},"damageEstimate":{"physical":10,"magic":30,"true":20}},
            {"team":"CHAOS","damageEstimate":{"physical":0,"magic":30,"true":10}}
        ]});
        assert_eq!(
            team_damage(&live),
            [
                Some(DamageShare {
                    percentages: [10, 60, 30],
                    available: [true, true, true],
                    estimated: true
                }),
                Some(DamageShare {
                    percentages: [100, 0, 0],
                    available: [true, true, false],
                    estimated: false
                })
            ]
        );
        live["players"][2]["damageToChampions"] = json!({"physical":0,"magic":50});
        assert_eq!(
            team_damage(&live),
            [
                Some(DamageShare {
                    percentages: [95, 5, 0],
                    available: [true, true, false],
                    estimated: false
                }),
                Some(DamageShare {
                    percentages: [100, 0, 0],
                    available: [true, true, false],
                    estimated: false
                })
            ]
        );
        live["players"][2]["damageToChampions"] = json!({"physical":0,"magic":50,"true":50});
        assert_eq!(
            team_damage(&live)[0],
            Some(DamageShare {
                percentages: [90, 5, 5],
                available: [true, true, true],
                estimated: false
            })
        );
        live["team"] = json!("");
        assert_eq!(team_damage(&live), [None; 2]);
    }
}
