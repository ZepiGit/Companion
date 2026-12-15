//! The live-tab loading list.
//!
//! A snapshot is kept only when its generation is newer, or the same
//! generation has not ended and its revision moved forward. An older
//! generation, a repeated revision, and anything after `active: false`
//! leave the accepted snapshot alone.

use companion_core::overlay::loadscreen::FieldSwitches;
use companion_ipc::{LoadingPlayer, LoadingScreenSnapshot};
use dioxus::prelude::*;

/// `#live-loading`. Hidden until a snapshot of this generation is accepted
/// and the live switch is on. The list itself is the accepted snapshot.
#[component]
pub(crate) fn LoadingHost() -> Element {
    let state = use_context::<crate::state::AppState>();
    let gate = state.loading.read();
    let Some(snapshot) = gate.snapshot().filter(|_| state.overlay.is_bound()) else {
        return rsx! { div { id: "live-loading", hidden: true } };
    };
    let live_on = state
        .overlay
        .read(|model| model.loadscreen.live_view().live_checked);
    rsx! {
        LoadingSwitches {}
        if live_on {
            {loading_list(&state, snapshot)}
        } else {
            div { id: "live-loading", hidden: true }
        }
    }
}

fn loading_list(state: &crate::state::AppState, snapshot: &LoadingScreenSnapshot) -> Element {
    let switches = field_switches(state);
    let players = &snapshot.players;
    let own = players
        .iter()
        .find(|player| player.is_self)
        .map(|player| player.team);
    let order = if own == Some(2) { [2, 1] } else { [1, 2] };
    rsx! {
        div { id: "live-loading",
            if players.is_empty() {
                div { "loading" }
            }
            div { class: "lv-teams",
                for team in order {
                    section { class: "lv-team",
                        key: "{team}",
                        div { class: "lv-rows",
                            for (index, player) in players.iter().enumerate().filter(|(_, player)| player.team == team) {
                                div { key: "{index}", class: if player.is_self { "lv-row lv-row--self" } else { "lv-row" },
                                    div { class: "lv-icon" }
                                    div { class: "lv-main",
                                        span { class: "lv-name", "{player.name}" }
                                    }
                                    div { class: "lv-stats",
                                        for stat in visible_stats(player, switches) {
                                            span { class: "lv-stat", "data-field": "{stat.field}", "{stat.text}" }
                                        }
                                    }
                                    if switches.form {
                                        if let Some(chips) = recent_chips(player) {
                                            div { class: "lv-recent", role: "img",
                                                for win in chips {
                                                    span { class: if win { "lv-res win" } else { "lv-res loss" },
                                                        if win { "W" } else { "L" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Mount once per loading phase, not on every revision or overlay notification.
/// Once started, both getters must settle the shared model's busy flag even
/// if the user switches to Settings before the replies arrive.
#[component]
fn LoadingSwitches() -> Element {
    let state = use_context::<crate::state::AppState>();
    let host = crate::settings::overlay::use_host();
    use_hook(move || {
        dioxus::core::spawn_forever(async move {
            if super::draft::live_tab_shown(&state)
                && state.loading.peek().snapshot().is_some()
                && state.overlay.is_bound_peek()
            {
                crate::settings::overlay::runtime::hydrate_live_switches(&host).await;
            }
        });
    });
    rsx! {}
}

/// `lsField_<field>`. A field is on unless its key holds the literal `"0"`.
fn field_switches(state: &crate::state::AppState) -> FieldSwitches {
    let prefs = state.prefs();
    let store = prefs.read();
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
        if let Some(text) = form_text(player) {
            stats.push(Stat {
                field: "form",
                text,
            });
        }
    }
    if switches.kda {
        if let Some(kda) = player
            .champ_kda
            .filter(|kda| kda.k.is_finite() && kda.d.is_finite() && kda.a.is_finite())
        {
            let ratio = if kda.d == 0.0 {
                if kda.k + kda.a > 0.0 {
                    "∞"
                } else {
                    "0.0"
                }
            } else {
                &format!("{:.1}", (kda.k + kda.a) / kda.d)
            };
            stats.push(Stat {
                field: "kda",
                text: format!("{:.1} / {:.1} / {:.1} ({ratio})", kda.k, kda.d, kda.a),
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

/// `formText`: a real result sequence wins. The rate is only the fallback.
fn form_text(player: &LoadingPlayer) -> Option<String> {
    if let Some(run) = player.recent_results.as_ref().filter(|run| !run.is_empty()) {
        let wins = run.iter().filter(|result| result.win).count();
        return Some(format!("{wins}/{}", run.len()));
    }
    let games = player.recent_games?;
    let rate = player.recent_win_rate?;
    if games <= 0 || !(0.0..=1.0).contains(&rate) {
        return None;
    }
    Some(format!(
        "{}/{}",
        (rate * games as f64).round() as i64,
        games
    ))
}

/// The W/L chips of a real result sequence (`recentChips`).
fn recent_chips(player: &LoadingPlayer) -> Option<Vec<bool>> {
    player
        .recent_results
        .as_ref()
        .filter(|run| !run.is_empty())
        .map(|run| run.iter().map(|result| result.win).collect())
}

/// `playerRow`: millions with one decimal, thousands rounded, else the number.
fn mastery_text(points: i64) -> String {
    if points >= 1_000_000 {
        format!("{:.1} M", points as f64 / 1_000_000.0)
    } else if points >= 1_000 {
        let thousands = (points as f64 / 1000.0).round() as i64;
        // Rounding can reach 1000 k just below a million; that reads as 1.0 M.
        if thousands >= 1_000 {
            format!("{:.1} M", points as f64 / 1_000_000.0)
        } else {
            format!("{thousands} k")
        }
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
    pub(crate) fn receive(&mut self, payload: &LoadingScreenSnapshot) -> bool {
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
    pub(crate) fn snapshot(&self) -> Option<&LoadingScreenSnapshot> {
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
    fn mastery_points_just_below_a_million_promote_to_millions() {
        assert_eq!(mastery_text(999_499), "999 k");
        assert_eq!(mastery_text(999_500), "1.0 M");
        assert_eq!(mastery_text(999_999), "1.0 M");
        assert_eq!(mastery_text(1_500), "2 k");
        assert_eq!(mastery_text(1_000_000), "1.0 M");
    }

    #[test]
    fn a_result_sequence_beats_the_rate_and_a_zero_death_kda_is_infinite() {
        let mut top = player();
        top.name = "TopLaner".to_owned();
        top.recent_games = Some(10);
        top.recent_win_rate = Some(0.6);
        top.recent_results = Some(vec![
            companion_ipc::LoadingRecentResult {
                win: true,
                champion_id: None,
            },
            companion_ipc::LoadingRecentResult {
                win: false,
                champion_id: None,
            },
            companion_ipc::LoadingRecentResult {
                win: true,
                champion_id: None,
            },
            companion_ipc::LoadingRecentResult {
                win: false,
                champion_id: None,
            },
            companion_ipc::LoadingRecentResult {
                win: true,
                champion_id: None,
            },
        ]);
        let form = visible_stats(&top, FieldSwitches::default())
            .into_iter()
            .find(|stat| stat.field == "form")
            .map(|stat| stat.text);
        assert_eq!(
            form.as_deref(),
            Some("3/5"),
            "the five results win over 6/10"
        );
        assert_eq!(
            recent_chips(&top).as_deref(),
            Some(&[true, false, true, false, true][..])
        );
        let mut perfect = player();
        perfect.champ_kda = Some(companion_ipc::LoadingChampKda {
            k: 4.0,
            d: 0.0,
            a: 2.0,
        });
        let kda = visible_stats(&perfect, FieldSwitches::default())
            .into_iter()
            .find(|stat| stat.field == "kda")
            .map(|stat| stat.text);
        assert_eq!(kda.as_deref(), Some("4.0 / 0.0 / 2.0 (∞)"));
    }
}
