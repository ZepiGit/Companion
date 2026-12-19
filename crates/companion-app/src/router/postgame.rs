//! A review belongs to the signed-in player and the game observed live, never
//! to the account displayed in Profile or the newest match in a history list.

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::context::mode;
use companion_core::profile::{side_teams, SideGroup, SideTeamLabel};
use companion_ipc::backend::Backend;
use companion_ipc::{AugmentPicksPayload, CommandName, GameIdArgs};
use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n_ctx::tr;
use crate::image::{sleep_ms, FallbackImg};
use crate::state::AppState;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Played {
    game: i64,
    champion: i64,
    queue: Option<i64>,
    mode: &'static str,
    skin: i64,
    stats: [Option<f64>; 4],
}

const STATS: [(&str, &str); 4] = [
    ("attackDamage", "postgame.attack"),
    ("maxHealth", "postgame.health"),
    ("magicResist", "rune.shard.5003"),
    ("armor", "rune.shard.5002"),
];

fn positive(value: &Value) -> Option<i64> {
    value.as_i64().filter(|n| *n > 0)
}

impl Played {
    fn from_live(live: &Value, rift_opt_in: bool) -> Option<Self> {
        let game = positive(&live["gameId"])?;
        let champion = positive(&live["championId"])?;
        let queue = positive(&live["queueId"]);
        let kind = mode(queue, live["gameMode"].as_str().unwrap_or_default());
        if !rift_opt_in && !matches!(kind, "ARAM" | "MAYHEM" | "ARENA") {
            return None;
        }
        let base = champion.checked_mul(1000)?;
        let skin = match positive(&live["skinId"]) {
            Some(id) if id < 1000 => base.checked_add(id)?,
            Some(id) if id / 1000 == champion => id,
            _ => base,
        };
        Some(Self {
            game,
            champion,
            queue,
            mode: kind,
            skin,
            stats: STATS.map(|(key, _)| live["championStats"][key].as_f64()),
        })
    }

    fn review(self, detail: Value, puuid: &str) -> Option<Review> {
        let queue = positive(&detail["queueId"]);
        if puuid.is_empty()
            || positive(&detail["gameId"]) != Some(self.game)
            || matches!((self.queue, queue), (Some(a), Some(b)) if a != b)
        {
            return None;
        }
        let raw = detail["gameMode"].as_str().unwrap_or_default();
        let kind = mode(queue.or(self.queue), raw);
        if kind != self.mode && !(self.mode == "ARAM" && self.queue.is_none() && kind == "MAYHEM") {
            return None;
        }
        let players = detail["participants"].as_array()?;
        let mut own = players
            .iter()
            .enumerate()
            .filter(|(_, p)| p["puuid"].as_str() == Some(puuid));
        let (index, player) = own.next()?;
        if own.next().is_some() || positive(&player["championId"]) != Some(self.champion) {
            return None;
        }
        let arena = kind == "ARENA";
        let mut teams = side_teams(players, player, arena);
        if !complete_teams(&teams, arena) {
            return None;
        }
        for team in &mut teams {
            team.members
                .sort_by_key(|&i| std::cmp::Reverse(players[i]["damageDealt"].as_u64()));
        }
        let peak = players
            .iter()
            .filter_map(|p| p["damageDealt"].as_u64())
            .max()
            .unwrap_or(0);
        Some(Review {
            played: Self { mode: kind, ..self },
            detail,
            index,
            teams,
            peak,
        })
    }
}

/// A detail is final only after both observed sides are present. Unknown-side
/// rows are not evidence of the enemy result and must remain retryable.
fn complete_teams(teams: &[SideGroup], arena: bool) -> bool {
    if arena {
        // Arena has observed subteams rather than a fixed two-side roster.
        teams.len() >= 2
            && teams.iter().all(|team| team.team_id.is_some())
            && teams.iter().any(|team| team.mine)
    } else {
        teams.len() == 2
            && teams.iter().all(|team| team.team_id.is_some())
            && teams.iter().any(|team| team.mine)
            && teams.iter().any(|team| !team.mine)
    }
}

pub(crate) struct Review {
    played: Played,
    detail: Value,
    index: usize,
    teams: Vec<SideGroup>,
    peak: u64,
}

#[derive(Default)]
struct Session {
    account: String,
    played: Option<Played>,
    ended: bool,
    loading: bool,
    suspended: bool,
    generation: u64,
    shown: Option<i64>,
}

impl Session {
    fn reset(&mut self) {
        self.generation += 1;
        self.played = None;
        self.ended = false;
        self.loading = false;
        self.suspended = false;
    }

    fn suspend(&mut self) {
        // A transport loss is not proof that another account owns the match.
        if self.played.is_some() && self.ended && !self.suspended {
            self.generation += 1;
            self.suspended = true;
            self.loading = false;
        }
    }

    fn confirm(&mut self, puuid: &str) {
        if puuid == self.account {
            self.suspended = false;
            return;
        }
        if !self.account.is_empty() {
            self.reset();
        }
        self.account = puuid.to_owned();
        self.suspended = false;
    }

    fn start(&mut self) -> Option<(u64, Played, String)> {
        let played = self.played?;
        if !self.ended
            || self.loading
            || self.suspended
            || self.shown == Some(played.game)
            || self.account.is_empty()
        {
            return None;
        }
        self.loading = true;
        Some((self.generation, played, self.account.clone()))
    }
}

#[derive(Clone)]
pub(crate) struct Postgame {
    session: Rc<RefCell<Session>>,
    pub(crate) visible: Signal<Option<Review>>,
    augments: Signal<Vec<String>>,
}

impl Postgame {
    pub(crate) fn new() -> Self {
        Self {
            session: Rc::default(),
            visible: Signal::new(None),
            augments: Signal::new(Vec::new()),
        }
    }

    fn reset(&self) {
        self.session.borrow_mut().reset();
        let mut visible = self.visible;
        visible.set(None);
        let mut augments = self.augments;
        augments.write().clear();
    }

    pub(crate) fn summoner(&self, app: &AppState, puuid: &str) {
        if puuid.is_empty() {
            self.session.borrow_mut().suspend();
            return;
        }
        let (should_resume, account_changed) = {
            let session = self.session.borrow();
            (
                session.suspended && session.account == puuid,
                !session.account.is_empty() && session.account != puuid,
            )
        };
        if account_changed {
            // A visible review is identity-bound too; never leave it open for
            // the next account while replacing the pending session.
            self.reset();
            self.session.borrow_mut().account = puuid.to_owned();
            return;
        }
        self.session.borrow_mut().confirm(puuid);
        if should_resume {
            // Resume only after the same confirmed identity returns.
            self.load(app);
        }
    }

    pub(crate) fn live(&self, live: &Value, rift_opt_in: bool) {
        let Some(played) = Played::from_live(live, rift_opt_in) else {
            if self.session.borrow().played.is_some_and(|last| {
                positive(&live["gameId"]).is_some_and(|game| game != last.game)
                    || live["mode"] == "RIFT"
            }) {
                self.reset();
            }
            return;
        };
        if self
            .session
            .borrow()
            .played
            .is_some_and(|last| last.game != played.game)
        {
            self.reset();
        }
        let mut session = self.session.borrow_mut();
        if !session.ended && session.shown != Some(played.game) {
            session.played = Some(played);
        }
    }

    pub(crate) fn phase(&self, app: &AppState, phase: &str) {
        match phase {
            "ChampSelect" | "GameStart" | "TerminatedInError" => self.reset(),
            "InProgress" | "Reconnect" if self.session.borrow().ended => self.reset(),
            "WaitingForStats" | "PreEndOfGame" | "EndOfGame"
                if self.session.borrow().played.is_some() =>
            {
                self.session.borrow_mut().ended = true;
                self.load(app);
            }
            _ => {}
        }
    }

    pub(crate) fn load(&self, app: &AppState) {
        let Some((generation, played, account)) = self.session.borrow_mut().start() else {
            return;
        };
        let mut handle = self.clone();
        let backend = app.backend();
        dioxus::core::spawn_forever(async move {
            // Gameflow usually arrives before Riot publishes match history. A
            // later match-history event can also resume an exhausted lookup.
            for delay in [0, 1000, 2500, 5000, 10000, 15000] {
                if delay > 0 && !sleep_ms(delay).await {
                    break;
                }
                for command in [CommandName::GetMatchDetail, CommandName::GetMatchDetails] {
                    if handle.session.borrow().generation != generation {
                        return;
                    }
                    let args = serde_json::to_value(GameIdArgs {
                        game_id: played.game,
                    })
                    .expect("game id serializes");
                    let Ok(value) = backend.invoke(command, args).await else {
                        continue;
                    };
                    let Some(review) = played.review(value, &account) else {
                        continue;
                    };
                    let mut session = handle.session.borrow_mut();
                    if session.generation != generation {
                        return;
                    }
                    session.shown = Some(played.game);
                    session.loading = false;
                    drop(session);
                    handle.visible.set(Some(review));
                    return;
                }
            }
            let mut session = handle.session.borrow_mut();
            if session.generation == generation {
                session.loading = false;
            }
        });
    }

    pub(crate) fn picks(&self, payload: &str) {
        let Some(played) = self.session.borrow().played else {
            return;
        };
        let Ok(picks) = serde_json::from_str::<AugmentPicksPayload>(payload) else {
            return;
        };
        if played.game != picks.game_id || !picks.mode.eq_ignore_ascii_case(played.mode) {
            return;
        }
        let mut local = picks.players.iter().filter(|p| p.local);
        let Some(player) = local.next() else { return };
        if local.next().is_some() || player.champion_id != played.champion {
            return;
        }
        let names = player.names.value();
        let mut augments = self.augments;
        augments.set(
            player
                .ids
                .iter()
                .enumerate()
                .filter(|(_, id)| **id > 0)
                .map(|(i, id)| {
                    names
                        .and_then(|list| list.get(i))
                        .and_then(Option::as_ref)
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .unwrap_or_else(|| format!("#{id}"))
                })
                .collect(),
        );
    }
}

fn number(value: &Value) -> String {
    value
        .as_u64()
        .map_or_else(|| "–".to_owned(), |n| n.to_string())
}

#[component]
pub(crate) fn PostgameReview() -> Element {
    let app = use_context::<AppState>();
    let mut visible = app.postgame.visible;
    let open = visible.read();
    let Some(review) = open.as_ref() else {
        return rsx! {};
    };
    let lang = app.lang();
    let t = |key: &str| tr(lang, key).into_owned();
    let assets = app.data.static_data.read_assets();
    let augments = app.postgame.augments.read();
    let played = review.played;
    let name = assets
        .champ_by_id(played.champion)
        .map(|c| c.name.as_str())
        .unwrap_or_default();
    let mode_label = t(match played.mode {
        "RIFT" => "queue.rift",
        "MAYHEM" => "queue.mayhem",
        "ARENA" => "queue.arena",
        "ARAM" => "queue.aram",
        _ => "queue.unknown",
    });
    // Only what the review header cannot show: leads and the spike as the
    // live feed last saw them. The final K/D/A already heads the dialog.
    let progress = app
        .performance
        .summary()
        .filter(|summary| summary.game_id == played.game && summary.champion_id == played.champion)
        .and_then(|summary| {
            use companion_core::live_board::performance::{ProgressLine, SpikeStatus};
            let lines = [
                summary
                    .level_delta
                    .map(|delta| ProgressLine::Level { delta }),
                summary
                    .item_value_delta
                    .zip(summary.opponent_champion.clone())
                    .map(|(delta, opponent)| ProgressLine::ItemValue { delta, opponent }),
                summary
                    .spike
                    .filter(|spike| !matches!(spike, SpikeStatus::Unknown))
                    .map(ProgressLine::Spike),
            ];
            let cells: Vec<(String, String)> = lines
                .iter()
                .flatten()
                .map(|line| crate::live::performance::stat_cell(lang, line))
                .collect();
            (!cells.is_empty()).then(|| {
                (
                    crate::live::performance::clock(summary.observed_at_sec),
                    cells,
                )
            })
        });
    let players = &review.detail["participants"];
    let me = &players[review.index];
    let kda = format!(
        "{} / {} / {}",
        number(&me["kills"]),
        number(&me["deaths"]),
        number(&me["assists"])
    );
    let duration = review.detail["durationSec"]
        .as_u64()
        .map(|s| format!("{}:{:02}", s / 60, s % 60));
    let placement = positive(&me["placement"]).filter(|_| played.mode == "ARENA");
    let items = me["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(positive);
    // Native modal focus containment and restoration work even with a hidden Live tab.
    rsx! {
        dialog {
            id: "postgame-review", class: "postgame-review", aria_label: t("profile.review.title"),
            "data-game-id": "{played.game}",
            onmounted: move |_| {
                let _ = dioxus::document::eval("document.getElementById('postgame-review')?.showModal();");
            },
            onkeydown: move |event| {
                event.stop_propagation();
                if event.key() == dioxus::html::Key::Escape {
                    visible.set(None);
                }
            },
            header { class: "postgame-hero",
                FallbackImg {
                    class: "postgame-splash".to_owned(), title: String::new(),
                    primary: assets.profile_background_url(played.skin),
                    fallback: assets.profile_background_url(played.champion * 1000),
                }
                div { class: "postgame-heading",
                    h2 { "{mode_label} · {name}" }
                    if let Some(place) = placement {
                        strong { {t("profile.match.placement").replace("{n}", &place.to_string())} }
                    } else if let Some(won) = me["win"].as_bool() {
                        strong { class: if won { "postgame-win" } else { "postgame-loss" },
                            {t(if won { "profile.match.victory" } else { "profile.match.defeat" })}
                        }
                    }
                    if let Some(duration) = duration { span { "{duration}" } }
                }
                button { id: "postgame-close", r#type: "button", onclick: move |_| visible.set(None), {t("common.close")} }
                strong { class: "postgame-damage", {number(&me["damageDealt"])} }
                span { {t("postgame.damage")} }
            }
            dl { class: "postgame-stats",
                div { dt { {t("profile.kda")} } dd { "{kda}" } }
                for ((_, key), stat) in STATS.into_iter().zip(played.stats) {
                    if let Some(value) = stat {
                        div { dt { {t(key)} } dd { "{value:.0}" } }
                    }
                }
                for (field, key) in [("damageTaken", "postgame.taken"), ("gold", "live.gold"), ("level", "scout.level")] {
                    if let Some(value) = me[field].as_u64() {
                        div { dt { {t(key)} } dd { "{value}" } }
                    }
                }
            }
            div { class: "postgame-columns",
                section {
                    h3 { {t("postgame.damage")} }
                    for team in &review.teams {
                        div { class: if team.mine { "postgame-team mine" } else { "postgame-team" },
                            h4 { {match team.label {
                                SideTeamLabel::Yours => t("profile.match.yourTeam"),
                                SideTeamLabel::Enemy => t("profile.match.enemyTeam"),
                                SideTeamLabel::Numbered => t("profile.detail.team").replace("{n}", &team.team_id.unwrap_or_default().to_string()),
                                SideTeamLabel::Unknown => "–".to_owned(),
                            }} }
                            for &index in &team.members {
                                {
                                    let p = &players[index];
                                    let champ = positive(&p["championId"]);
                                    let label = if review.index == index { t("profile.match.you") } else {
                                        champ.and_then(|id| assets.champ_by_id(id)).map(|c| c.name.as_str())
                                            .or_else(|| p["name"].as_str()).unwrap_or("–").to_owned()
                                    };
                                    let width = p["damageDealt"].as_u64().map(|d| d as f64 * 100.0 / review.peak.max(1) as f64);
                                    rsx! {
                                        div { class: if review.index == index { "postgame-player me" } else { "postgame-player" },
                                            span { FallbackImg { class: "postgame-icon".to_owned(), title: String::new(), primary: champ.and_then(|id| assets.champ_icon_url(id)) } }
                                            span { class: "name", title: "{label}", "{label}" }
                                            div { class: "postgame-bar", aria_hidden: "true",
                                                if let Some(width) = width { i { width: "{width}%" } }
                                            }
                                            strong { {number(&p["damageDealt"])} }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                aside {
                    if let Some((observed, cells)) = progress {
                        section { class: "postgame-progress-summary", "aria-labelledby": "postgame-progress-title",
                            h3 { id: "postgame-progress-title",
                                {t("postgame.progress.title")}
                                span { class: "postgame-progress-time", " · {observed}" }
                            }
                            dl { class: "live-performance-grid",
                                for (label , value) in cells {
                                    div { class: "live-performance-stat",
                                        dt { "{label}" }
                                        dd { "{value}" }
                                    }
                                }
                            }
                        }
                    }
                    if me["items"].as_array().is_some_and(|list| list.iter().any(|id| positive(id).is_some())) {
                        h3 { {t("postgame.items")} }
                        div { class: "postgame-items",
                            for id in items {
                                {
                                    let label = assets.items.as_ref().and_then(|db| db.get(&id)).map(|item| item.name.clone()).unwrap_or_else(|| format!("#{id}"));
                                    rsx! {
                                        if let Some(url) = assets.item_icon_url(id) {
                                            FallbackImg { class: "postgame-item".to_owned(), title: label, primary: Some(url), fallback: assets.icon_url(id) }
                                        } else { span { "{label}" } }
                                    }
                                }
                            }
                        }
                    }
                    if !augments.is_empty() {
                        h3 { {t("overlay.panel.mayhem")} }
                        ul { class: "postgame-augments",
                            for augment in augments.iter() { li { "{augment}" } }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn live() -> Value {
        json!({"gameId":42,"queueId":2400,"gameMode":"ARAM","championId":99,"skinId":1,
            "championStats":{"attackDamage":376.5,"maxHealth":4350,"armor":193,"magicResist":252}})
    }

    #[test]
    fn review_rejects_stale_games_rift_and_ambiguous_players() {
        let played = Played::from_live(&live(), false).unwrap();
        assert_eq!(played.skin, 99001);
        assert_eq!(played.mode, "MAYHEM");
        let mut detail = json!({"gameId":42,"queueId":2400,"gameMode":"ARAM","participants":[
            {"puuid":"me","championId":99,"damageDealt":0,"teamId":100}
        ]});
        assert!(played.review(detail.clone(), "me").is_none());
        detail["participants"].as_array_mut().unwrap().push(json!({
            "puuid":"enemy","championId":99,"damageDealt":200,"teamId":200
        }));
        let review = played.review(detail.clone(), "me").unwrap();
        assert_eq!(review.index, 0);
        assert_eq!(review.teams[0].members, [0]);
        assert_eq!(review.peak, 200);
        assert!(played.review(detail.clone(), "unknown").is_none());
        detail["gameId"] = json!(43);
        assert!(played.review(detail.clone(), "me").is_none());
        detail["gameId"] = json!(42);
        detail["queueId"] = json!(420);
        assert!(played.review(detail.clone(), "me").is_none());
        detail["queueId"] = json!(2400);
        detail["participants"][1]["puuid"] = json!("me");
        assert!(played.review(detail, "me").is_none());
    }

    #[test]
    fn incomplete_detail_keeps_session_retryable_until_complete() {
        let played = Played::from_live(&live(), false).unwrap();
        let mut session = Session {
            account: "me".into(),
            played: Some(played),
            ended: true,
            ..Session::default()
        };
        assert!(session.start().is_some());
        assert!(played
            .review(
                json!({"gameId":42,"queueId":2400,"gameMode":"ARAM","participants":[
                    {"puuid":"me","championId":99,"teamId":100}
                ]}),
                "me"
            )
            .is_none());
        session.loading = false;
        assert!(
            session.start().is_some(),
            "partial detail must not mark the match shown"
        );
        session.loading = false;
        session.shown = Some(played.game);
        assert!(
            session.start().is_none(),
            "a complete dismissed review stays closed"
        );
    }

    #[test]
    fn duplicate_end_phases_do_not_reopen_a_dismissed_match() {
        let mut session = Session {
            account: "own".into(),
            played: Played::from_live(&live(), false),
            ended: true,
            ..Session::default()
        };
        let (generation, played, _) = session.start().unwrap();
        assert!(session.start().is_none());
        session.loading = false;
        session.shown = Some(played.game);
        assert!(session.start().is_none());
        session.reset();
        assert_ne!(session.generation, generation);
        session.played = Some(Played { game: 43, ..played });
        session.ended = true;
        assert!(session.start().is_some());
    }

    #[test]
    fn transport_loss_suspends_postgame_until_the_same_identity_is_confirmed() {
        let played = Played::from_live(&live(), false).unwrap();
        let mut session = Session {
            account: "own".into(),
            played: Some(played),
            ended: true,
            ..Session::default()
        };
        session.suspend();
        assert!(
            session.start().is_none(),
            "transport loss must hide the pending match"
        );
        session.confirm("other");
        assert!(
            session.played.is_none(),
            "another account must not inherit the match"
        );
        assert!(session.start().is_none());

        let mut session = Session {
            account: "own".into(),
            played: Some(played),
            ended: true,
            ..Session::default()
        };
        session.suspend();
        session.confirm("own");
        let (_, resumed, account) = session.start().expect("same identity resumes the lookup");
        assert_eq!(resumed.game, played.game);
        assert_eq!(account, "own");
        assert!(
            session.start().is_none(),
            "resumption must still be exactly once"
        );
    }

    #[test]
    fn a_new_game_cancels_a_suspended_postgame() {
        let mut session = Session {
            account: "own".into(),
            played: Played::from_live(&live(), false),
            ended: true,
            ..Session::default()
        };
        session.suspend();
        session.reset();
        assert!(session.played.is_none());
        session.played = Some(Played::from_live(&live(), false).unwrap());
        session.ended = true;
        assert!(session.start().is_some());
    }
}
