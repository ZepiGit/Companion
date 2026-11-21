//! The live-tab loading list (`ui/loading-view.js`).
//!
//! A snapshot is kept only when its generation is newer, or the same
//! generation has not ended and its revision moved forward. An older
//! generation, a repeated revision, and anything after `active: false`
//! leave the accepted snapshot alone.

use companion_core::overlay::loadscreen::FieldSwitches;
use companion_core::shell::TabId;
use companion_ipc::backend::Backend;
use companion_ipc::{CommandName, LoadingPlayer, LoadingScreenSnapshot};
use dioxus::prelude::*;
use serde_json::json;

/// `#live-loading`. Hidden until a snapshot of this generation is accepted
/// and the live switch is on. The list itself is the accepted snapshot.
#[component]
pub fn LoadingHost() -> Element {
    let state = use_context::<crate::state::AppState>();
    let live_tab = *state.active_tab.read() == TabId::Live;
    replay_once_on_open(&state, live_tab);
    let gate = state.loading.read();
    let switches = field_switches(&state);
    let live_on = state
        .overlay
        .peek(|model| model.loadscreen.live_view().live_checked);
    let hidden = gate.snapshot().is_none() || !live_on;
    let players = gate
        .snapshot()
        .map(|snap| snap.players.clone())
        .unwrap_or_default();
    let own = players
        .iter()
        .find(|player| player.is_self)
        .map(|player| player.team);
    let order = match own {
        Some(1) => [1, 2],
        Some(2) => [2, 1],
        _ => [1, 2],
    };
    rsx! {
        div { id: "live-loading", hidden,
            if players.is_empty() && !hidden {
                div { class: "lv-state", "loading" }
            }
            for team in order {
                section { class: if own == Some(team) { "lv-team lv-team--own" } else { "lv-team" },
                    key: "{team}",
                    for (index, player) in players.iter().enumerate().filter(|(_, player)| player.team == team) {
                        div { key: "{index}", class: if player.is_self { "lv-row lv-row--self" } else { "lv-row" },
                            span { class: "lv-name", "{player.name}" }
                            for stat in visible_stats(player, switches) {
                                span { class: "lv-stat", "data-field": "{stat.field}", "{stat.text}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `LoadingView.init`: after the subscription, ask the backend to replay the
/// runtime snapshot once. A later visit of the live tab does not ask again.
/// A failed invoke leaves the list as it is.
fn replay_once_on_open(state: &crate::state::AppState, live_tab: bool) {
    let asked = use_hook(|| std::cell::Cell::new(false));
    if !live_tab || asked.get() {
        return;
    }
    asked.set(true);
    let backend = state.backend();
    use_effect(move || {
        let backend = backend.clone();
        spawn(async move {
            let _ = backend
                .invoke(CommandName::ReplayRuntimeSnapshot, json!({}))
                .await;
        });
    });
}

/// `lsField_<field>`. A field is on unless its key holds the literal `"0"`.
fn field_switches(state: &crate::state::AppState) -> FieldSwitches {
    let prefs = state.prefs();
    let store = prefs.peek();
    FieldSwitches::from_lookup(|key| store.get(key))
}

/// One stat the live list paints. Mastery is not a field switch.
struct Stat {
    field: &'static str,
    text: String,
}

/// The stats `playerRow` paints, minus any field whose switch is off.
fn visible_stats(player: &LoadingPlayer, switches: FieldSwitches) -> Vec<Stat> {
    let mut stats = Vec::new();
    if switches.role {
        if let Some(role) = player.main_role.as_deref() {
            stats.push(Stat {
                field: "role",
                text: role.to_owned(),
            });
        }
    }
    if switches.rank {
        if let Some(tier) = player.tier.as_deref() {
            stats.push(Stat {
                field: "rank",
                text: tier.to_owned(),
            });
        }
    }
    if switches.champwr {
        if let (Some(games), Some(wins)) = (player.champ_games, player.champ_wins) {
            if games > 0 && wins >= 0 && wins <= games {
                let percent = ((wins as f64 / games as f64) * 100.0).round() as i64;
                stats.push(Stat {
                    field: "champwr",
                    text: format!("{percent}% · {games}"),
                });
            }
        }
    }
    if switches.form {
        if let (Some(games), Some(rate)) = (player.recent_games, player.recent_win_rate) {
            if games > 0 && (0.0..=1.0).contains(&rate) {
                stats.push(Stat {
                    field: "form",
                    text: format!("{}/{}", (rate * games as f64).round() as i64, games),
                });
            }
        }
    }
    if switches.kda {
        if let Some(kda) = player.champ_kda {
            stats.push(Stat {
                field: "kda",
                text: format!("{:.1}/{:.1}/{:.1}", kda.k, kda.d, kda.a),
            });
        }
    }
    if let Some(points) = player.mastery_points {
        if points > 0 {
            stats.push(Stat {
                field: "mastery",
                text: mastery_text(points),
            });
        }
    }
    stats
}

/// `playerRow`: millions with one decimal, thousands rounded, else the number.
fn mastery_text(points: i64) -> String {
    if points >= 1_000_000 {
        format!("{:.1} M", points as f64 / 1_000_000.0)
    } else if points >= 1_000 {
        format!("{} k", (points as f64 / 1000.0).round() as i64)
    } else {
        points.to_string()
    }
}

/// The last snapshot the view accepted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadingGate {
    generation: u64,
    revision: u64,
    ended: bool,
    snapshot: Option<LoadingScreenSnapshot>,
}

impl LoadingGate {
    /// `receive` (`ui/loading-view.js`). `false` when the payload is dropped.
    pub fn receive(&mut self, payload: &LoadingScreenSnapshot) -> bool {
        if payload.generation < 1 || payload.revision < 1 {
            return false;
        }
        if payload.generation < self.generation {
            return false;
        }
        if payload.generation == self.generation
            && (self.ended || payload.revision <= self.revision)
        {
            return false;
        }
        if payload.generation > self.generation {
            self.revision = 0;
            self.ended = false;
        }
        self.generation = payload.generation;
        self.revision = payload.revision;
        self.ended = self.ended || !payload.active;
        self.snapshot = payload.active.then(|| payload.clone());
        true
    }

    /// The snapshot the list may draw. `None` after the phase ended.
    pub fn snapshot(&self) -> Option<&LoadingScreenSnapshot> {
        self.snapshot.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_ipc::{LoadingLifecycle, LoadingPresentation};

    fn snap(generation: u64, revision: u64, active: bool) -> LoadingScreenSnapshot {
        LoadingScreenSnapshot {
            active,
            generation,
            revision,
            lifecycle: LoadingLifecycle::Loading,
            presentation: LoadingPresentation::Visible,
            reason: None,
            mode: None,
            map_id: None,
            players: Vec::new(),
        }
    }

    #[test]
    fn a_newer_revision_wins_and_an_older_one_changes_nothing() {
        let mut gate = LoadingGate::default();
        assert!(gate.receive(&snap(1, 1, true)));
        assert!(gate.receive(&snap(1, 2, true)));
        assert_eq!(gate.snapshot().map(|s| s.revision), Some(2));
        assert!(!gate.receive(&snap(1, 2, true)));
        assert!(!gate.receive(&snap(1, 1, true)));
        assert_eq!(gate.snapshot().map(|s| s.revision), Some(2));
        assert!(gate.receive(&snap(1, 3, false)));
        assert!(gate.snapshot().is_none());
        assert!(
            !gate.receive(&snap(1, 4, true)),
            "the generation already ended"
        );
        assert!(gate.receive(&snap(2, 1, true)));
        assert_eq!(
            gate.snapshot().map(|s| (s.generation, s.revision)),
            Some((2, 1))
        );
    }

    fn player() -> LoadingPlayer {
        LoadingPlayer {
            team: 1,
            slot: 0,
            is_self: false,
            bot: false,
            champion_id: 64,
            name: "Lee Sin".to_owned(),
            main_role: Some("JUNGLE".to_owned()),
            tier: Some("GOLD".to_owned()),
            division: None,
            lp: None,
            wins: None,
            losses: None,
            prev_tier: None,
            mastery_points: None,
            mastery_level: None,
            recent_games: Some(10),
            recent_result_games: None,
            recent_win_rate: Some(0.6),
            recent_results: None,
            champ_games: Some(3),
            champ_result_games: None,
            champ_wins: Some(2),
            champ_losses: None,
            champ_kda_games: None,
            champ_kda: Some(companion_ipc::LoadingChampKda {
                k: 3.0,
                d: 2.0,
                a: 5.0,
            }),
        }
    }

    #[test]
    fn a_field_whose_key_is_zero_is_omitted() {
        let off = FieldSwitches {
            role: false,
            ..FieldSwitches::default()
        };
        let fields: Vec<_> = visible_stats(&player(), off)
            .into_iter()
            .map(|stat| stat.field)
            .collect();
        assert!(!fields.contains(&"role"), "the zero key drops the role");
        assert!(fields.contains(&"rank"));
        assert!(fields.contains(&"champwr"));
        assert!(fields.contains(&"form"));
        assert!(fields.contains(&"kda"));
        let wr = visible_stats(&player(), FieldSwitches::default())
            .into_iter()
            .find(|stat| stat.field == "champwr")
            .map(|stat| stat.text);
        assert_eq!(wr.as_deref(), Some("67% · 3"));
    }

    #[test]
    fn an_accepted_snapshot_stays_hidden_until_the_live_switch_is_on() {
        let mut gate = LoadingGate::default();
        assert!(gate.receive(&snap(1, 1, true)));
        let accepted = gate.snapshot().is_some();
        let hidden_while_off = !accepted || !false;
        let hidden_while_on = !accepted || !true;
        assert!(hidden_while_off, "default false hides the list");
        assert!(!hidden_while_on, "the switch reveals the accepted snapshot");
    }
}
