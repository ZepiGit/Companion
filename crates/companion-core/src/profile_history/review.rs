//! The review of one finished match: the numbers the stored history already
//! holds, put next to each other. Per-minute rates come from the own row,
//! the shares of the team from the match detail, the skill priority from the
//! skill timeline, and gold at fixed minutes and the death times from the
//! Riot timeline.
//!
//! Comparisons use only earlier games of the same account, queue and role. A missing, mistyped
//! or incomplete input shows `–`, never a guess. A team share needs every
//! member of the team to carry the value; a rate needs a duration between one
//! minute and three hours; Arena has no CS/min.

use super::data::{HistoryRow, MatchDetail, Participant, Timeline, V5Timeline};
use super::detail::participants_of;
use super::field::Field;
use super::gold::gold_at;
use super::skills::skill_panel;
use super::UNKNOWN;
use crate::context::{canonical_role, GameContext};
use crate::format::{fmt_time, js_fixed, js_number_string};
use crate::profile::{
    fmt_compact, profile_duration_minutes, profile_kda, profile_number, KdaTriple,
};

/// One line of the review: the translation key of its label and its text
/// (`–` while unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewStat {
    pub label: &'static str,
    pub value: String,
}

/// The review of a match, in the order it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewModel {
    pub stats: Vec<ReviewStat>,
    pub insights: Vec<ReviewInsight>,
    pub goal: Option<ReviewGoal>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewInsight {
    pub metric: &'static str,
    pub current: String,
    pub average: String,
    pub sample: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewGoal {
    pub metric: &'static str,
    pub average: String,
}

/// A stored number the shared guard accepts.
fn known(value: Field<f64>) -> Option<f64> {
    value.get().and_then(profile_number)
}

/// The members of the player's side: the Arena subteam, otherwise the team.
/// `None` when the player's own side is not recorded.
fn side_of<'a>(
    participants: &'a [Participant],
    me: &Participant,
    arena: bool,
) -> Option<Vec<&'a Participant>> {
    // Like the teams of the detail: an id of zero or less is no team.
    let key = |part: &Participant| {
        if arena {
            part.subteam_id.get()
        } else {
            part.team_id.get()
        }
        .filter(|id| *id > 0)
    };
    let mine = key(me)?;
    Some(
        participants
            .iter()
            .filter(|part| key(part) == Some(mine))
            .collect(),
    )
}

/// The sum of one value over the side; unknown as soon as one member lacks
/// it, because a partial sum would inflate every share.
fn side_total(side: &[&Participant], field: impl Fn(&Participant) -> Option<f64>) -> Option<f64> {
    side.iter().map(|part| field(part)).sum::<Option<f64>>()
}

/// `part` of `total` as a whole percent; unknown without both or for an empty
/// total.
fn share(part: Option<f64>, total: Option<f64>) -> String {
    match (part, total) {
        (Some(part), Some(total)) if total > 0.0 => {
            format!("{}%", js_fixed(part / total * 100.0, 0))
        }
        _ => UNKNOWN.to_owned(),
    }
}

/// The seconds at which the player died, from the kill events of the whole
/// Riot timeline (a kill is stored on the killer). `None` without the
/// player's own frames; also `None` when the events do not add up to the
/// deaths of the row, since an execution or a missing time would leave a hole
/// that must not read as complete.
fn death_times(v5: &V5Timeline, participant_id: i64, deaths: Option<f64>) -> Option<Vec<f64>> {
    let all = v5.participants.value()?;
    all.get(&participant_id.to_string())?;
    let mut times: Vec<f64> = all
        .values()
        .flat_map(|part| part.events.iter().flatten())
        .filter(|event| {
            event.kind.as_deref() == Some("kill") && event.victim_id.get() == Some(participant_id)
        })
        .filter_map(|event| event.t.get())
        .collect();
    if deaths? != times.len() as f64 {
        return None;
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(times)
}

/// What a review reads: the own row, the detail of the match, the index of
/// the player in it, and the timelines once they are loaded.
#[derive(Clone, Copy)]
pub struct ReviewInput<'a> {
    pub row: &'a HistoryRow,
    pub detail: &'a MatchDetail,
    /// The index into the participants of the detail.
    pub me: Option<usize>,
    pub timeline: Option<&'a Timeline>,
    pub v5: Option<&'a V5Timeline>,
    /// The already loaded history selection. No request is made for comparisons.
    pub history: &'a [HistoryRow],
    pub context: &'a GameContext,
    /// The language code of `fmtCompact`.
    pub lang: &'a str,
}

/// The review of the player `me` points at. `None` without a known player:
/// the numbers of someone else must not pass for the player's own.
pub fn review(input: &ReviewInput<'_>, t: &dyn Fn(&str) -> String) -> Option<ReviewModel> {
    let ReviewInput {
        row,
        detail,
        me,
        timeline,
        v5,
        history,
        context,
        lang,
    } = *input;
    let participants = participants_of(detail);
    let me_part = participants.get(me?)?;
    let participant_id = me_part.participant_id.get();
    let arena = context.mode == "ARENA";
    let minutes = row
        .duration_sec
        .get()
        .and_then(profile_duration_minutes)
        .or_else(|| detail.duration_sec.get().and_then(profile_duration_minutes));
    let rate = |total: Option<f64>, digits: usize| match (total, minutes) {
        (Some(total), Some(minutes)) => js_fixed(total / minutes, digits),
        _ => UNKNOWN.to_owned(),
    };
    let mut stats = Vec::with_capacity(12);
    let mut push = |label: &'static str, value: String| stats.push(ReviewStat { label, value });

    let kills = known(row.kills);
    let deaths = known(row.deaths);
    let assists = known(row.assists);
    let kda = match (
        kills,
        deaths,
        assists,
        profile_kda(&KdaTriple {
            kills,
            deaths,
            assists,
        }),
    ) {
        (Some(k), Some(d), Some(a), Some(ratio)) => format!(
            "{}/{}/{} \u{b7} {}",
            js_number_string(k),
            js_number_string(d),
            js_number_string(a),
            js_fixed(ratio, 2)
        ),
        _ => UNKNOWN.to_owned(),
    };
    push("profile.kda", kda);
    if !arena {
        push("profile.csmin", rate(known(row.cs), 1));
    }
    push("profile.gpm", rate(known(row.gold), 0));
    push("profile.dpm", rate(known(row.damage_dealt), 0));
    push("profile.review.visionMin", rate(known(row.vision_score), 1));

    let side = side_of(participants, me_part, arena);
    let team = |field: &dyn Fn(&Participant) -> Option<f64>| {
        side.as_deref().and_then(|side| side_total(side, field))
    };
    let kill_part = known(me_part.kills)
        .zip(known(me_part.assists))
        .map(|(k, a)| k + a);
    let team_kills = team(&|part| known(part.kills));
    push("profile.review.kp", share(kill_part, team_kills));
    push(
        "profile.review.damageShare",
        share(
            known(me_part.damage_dealt),
            team(&|part| known(part.damage_dealt)),
        ),
    );
    push(
        "profile.review.goldShare",
        share(known(me_part.gold), team(&|part| known(part.gold))),
    );

    let skills = participant_id
        .zip(timeline)
        .and_then(|(id, timeline)| skill_panel(timeline.skills_of(id), t))
        .map(|panel| {
            let priority = panel.priority.join(" \u{203a} ");
            let ultimate = panel
                .r_levels
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(" / ");
            match (priority.is_empty(), ultimate.is_empty()) {
                (_, true) => priority,
                (true, false) => format!("R {ultimate}"),
                (false, false) => format!("{priority} \u{b7} R {ultimate}"),
            }
        })
        .filter(|text| !text.is_empty());
    push(
        "profile.match.skillOrder",
        skills.unwrap_or_else(|| UNKNOWN.to_owned()),
    );

    let own_gold = participant_id
        .zip(v5)
        .and_then(|(id, v5)| v5.participant(id))
        .and_then(|part| part.gold.as_deref());
    let gold_after = |minute: f64| {
        own_gold
            .and_then(|gold| gold_at(gold, minute * 60.0))
            .map_or_else(|| UNKNOWN.to_owned(), |gold| fmt_compact(gold, lang))
    };
    push("profile.review.gold10", gold_after(10.0));
    push("profile.review.gold15", gold_after(15.0));

    let died = participant_id
        .zip(v5)
        .and_then(|(id, v5)| death_times(v5, id, deaths))
        .map_or_else(
            || UNKNOWN.to_owned(),
            |times| {
                if times.is_empty() {
                    t("profile.review.noDeaths")
                } else {
                    times
                        .into_iter()
                        .map(fmt_time)
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            },
        );
    push("profile.review.deaths", died);

    let account = row.puuid.as_deref().filter(|id| !id.trim().is_empty());
    let role = row.position.as_deref().and_then(canonical_role);
    let queue = row.queue_id.get().filter(|id| *id > 0);
    let mut sums = [(0.0, 0usize); 4];
    let totals = |game: &HistoryRow| [game.cs, game.vision_score, game.gold, game.damage_dealt];
    if let (Some(account), Some(role), Some(queue), Some(created), Some(game_id)) = (
        account,
        role,
        queue,
        row.created_at.get(),
        row.game_id.get(),
    ) {
        let mut seen = std::collections::HashSet::new();
        for previous in history {
            let Some(id) = previous.game_id.get() else {
                continue;
            };
            if arena
                || game_id <= 0
                || id <= 0
                || id == game_id
                || previous.puuid.as_deref() != Some(account)
                || previous.queue_id.get() != Some(queue)
                || previous.position.as_deref().and_then(canonical_role) != Some(role)
                || !previous
                    .created_at
                    .get()
                    .is_some_and(|time| time > 0.0 && time < created)
                || !seen.insert(id)
            {
                continue;
            }
            let Some(duration) = previous
                .duration_sec
                .get()
                .and_then(profile_duration_minutes)
            else {
                continue;
            };
            for ((sum, count), total) in sums.iter_mut().zip(totals(previous)) {
                if let Some(value) = known(total) {
                    *sum += value / duration;
                    *count += 1;
                }
            }
        }
    }
    let metrics = [
        ("profile.csmin", 1),
        ("profile.review.visionMin", 1),
        ("profile.gpm", 0),
        ("profile.dpm", 0),
    ];
    let mut baselines = Vec::new();
    for (((metric, digits), total), (sum, count)) in metrics.into_iter().zip(totals(row)).zip(sums)
    {
        if count == 0 {
            continue;
        }
        if let Some((value, duration)) = known(total).zip(minutes) {
            let current = value / duration;
            let average = sum / count as f64;
            let priority = if average > 0.0 {
                (current - average).abs() / average
            } else {
                0.0
            };
            baselines.push((priority, metric, current, average, count, digits));
        }
    }
    baselines.sort_by(|a, b| b.0.total_cmp(&a.0));
    let insights = baselines
        .iter()
        .take(3)
        .map(
            |(_, metric, current, average, sample, digits)| ReviewInsight {
                metric,
                current: js_fixed(*current, *digits),
                average: js_fixed(*average, *digits),
                sample: *sample,
            },
        )
        .collect();
    let goal = baselines
        .iter()
        .find(|(_, _, current, average, _, digits)| {
            current < average && js_fixed(*current, *digits) != js_fixed(*average, *digits)
        })
        .map(|(_, metric, _, average, _, digits)| ReviewGoal {
            metric,
            average: js_fixed(*average, *digits),
        });
    Some(ReviewModel {
        stats,
        insights,
        goal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_history::row::game_context;
    use serde_json::{json, Value};

    fn keys(key: &str) -> String {
        key.to_owned()
    }

    fn part(id: i64, team: i64, kills: i64, assists: i64, damage: i64, gold: i64) -> Value {
        json!({
            "participantId": id, "teamId": team, "kills": kills, "deaths": 1,
            "assists": assists, "damageDealt": damage, "gold": gold, "cs": 100
        })
    }

    /// Ten players; the player (participant 1) has 5 kills and 7 assists of
    /// the 15 kills of team 100.
    fn detail(mut tweak: impl FnMut(&mut Vec<Value>)) -> MatchDetail {
        let mut parts = vec![
            part(1, 100, 5, 7, 24_000, 12_000),
            part(2, 100, 4, 0, 12_000, 9_000),
            part(3, 100, 3, 0, 12_000, 9_000),
            part(4, 100, 2, 0, 12_000, 9_000),
            part(5, 100, 1, 0, 12_000, 9_000),
            part(6, 200, 3, 0, 1, 1),
            part(7, 200, 3, 0, 1, 1),
            part(8, 200, 3, 0, 1, 1),
            part(9, 200, 3, 0, 1, 1),
            part(10, 200, 3, 0, 1, 1),
        ];
        tweak(&mut parts);
        serde_json::from_value(json!({ "gameId": 1, "participants": parts })).expect("a detail")
    }

    fn row(patch: Value) -> HistoryRow {
        let mut base = json!({
            "gameId": 1, "participantId": 1, "kills": 5, "deaths": 2, "assists": 7,
            "cs": 210, "gold": 12_000, "damageDealt": 24_000, "visionScore": 30,
            "durationSec": 1800, "queueId": 420, "gameMode": "CLASSIC"
        });
        for (key, value) in patch.as_object().expect("an object") {
            base[key] = value.clone();
        }
        serde_json::from_value(base).expect("a row")
    }

    fn context_of(row: &HistoryRow, detail: &MatchDetail) -> GameContext {
        super::super::detail::detail_context(row, detail)
    }

    fn run(
        row: &HistoryRow,
        detail: &MatchDetail,
        timeline: Option<&Timeline>,
        v5: Option<&V5Timeline>,
    ) -> Option<ReviewModel> {
        run_as(row, detail, Some(0), timeline, v5)
    }

    fn run_as(
        row: &HistoryRow,
        detail: &MatchDetail,
        me: Option<usize>,
        timeline: Option<&Timeline>,
        v5: Option<&V5Timeline>,
    ) -> Option<ReviewModel> {
        let context = context_of(row, detail);
        let input = ReviewInput {
            row,
            detail,
            me,
            timeline,
            v5,
            history: &[],
            context: &context,
            lang: "en",
        };
        review(&input, &keys)
    }

    #[test]
    fn comparison_only_counts_distinct_earlier_games_with_confirmed_identity() {
        let current = row(json!({"puuid":"me","createdAt":20,"position":"MID"}));
        let earlier = row(
            json!({"gameId":2,"puuid":"me","createdAt":10,"position":"MID","cs":240,"gold":6000}),
        );
        let mut games = vec![earlier.clone(), earlier];
        for (index, bad) in [
            json!({"createdAt":21}),
            json!({"createdAt":null}),
            json!({"puuid":"other"}),
            json!({"queueId":440}),
            json!({"position":"TOP"}),
        ]
        .into_iter()
        .enumerate()
        {
            let mut data = json!({"gameId":index+3,"puuid":"me","createdAt":10,"position":"MID"});
            data.as_object_mut()
                .unwrap()
                .extend(bad.as_object().unwrap().clone());
            games.push(row(data));
        }
        let detail = detail(|_| {});
        let context = context_of(&current, &detail);
        let input = ReviewInput {
            row: &current,
            detail: &detail,
            me: Some(0),
            timeline: None,
            v5: None,
            history: &games,
            context: &context,
            lang: "en",
        };
        let model = review(&input, &keys).unwrap();
        assert_eq!(model.insights.len(), 3);
        assert!(model.insights.iter().all(|i| i.sample == 1));
        assert_eq!(
            model.goal,
            Some(ReviewGoal {
                metric: "profile.csmin",
                average: "8.0".into()
            })
        );
        let missing = row(json!({"createdAt":20}));
        assert!(review(
            &ReviewInput {
                row: &missing,
                ..input
            },
            &keys
        )
        .unwrap()
        .insights
        .is_empty());
    }

    fn value<'a>(model: &'a ReviewModel, label: &str) -> Option<&'a str> {
        model
            .stats
            .iter()
            .find(|stat| stat.label == label)
            .map(|stat| stat.value.as_str())
    }

    #[test]
    fn a_complete_rift_game_shows_rates_and_team_shares() {
        let row = row(json!({}));
        let model = run(&row, &detail(|_| {}), None, None).expect("a review");
        assert_eq!(value(&model, "profile.kda"), Some("5/2/7 \u{b7} 6.00"));
        assert_eq!(value(&model, "profile.csmin"), Some("7.0"));
        assert_eq!(value(&model, "profile.gpm"), Some("400"));
        assert_eq!(value(&model, "profile.dpm"), Some("800"));
        assert_eq!(value(&model, "profile.review.visionMin"), Some("1.0"));
        // 12 of 15 team kills, 24k of 72k damage, 12k of 48k gold.
        assert_eq!(value(&model, "profile.review.kp"), Some("80%"));
        assert_eq!(value(&model, "profile.review.damageShare"), Some("33%"));
        assert_eq!(value(&model, "profile.review.goldShare"), Some("25%"));
        // No timeline loaded: unknown, not zero.
        for label in [
            "profile.match.skillOrder",
            "profile.review.gold10",
            "profile.review.gold15",
            "profile.review.deaths",
        ] {
            assert_eq!(value(&model, label), Some(UNKNOWN), "{label}");
        }
    }

    #[test]
    fn arena_has_no_cs_per_minute() {
        let row = row(json!({ "queueId": 1700, "gameMode": "CHERRY" }));
        let model = run(&row, &detail(|_| {}), None, None).expect("a review");
        assert_eq!(value(&model, "profile.csmin"), None);
        assert!(value(&model, "profile.gpm").is_some());
    }

    #[test]
    fn missing_or_implausible_inputs_stay_unknown_instead_of_zero() {
        // No CS stored, and a 30 s game carries no rate at all.
        let missing = row(json!({ "cs": null }));
        let model = run(&missing, &detail(|_| {}), None, None).expect("a review");
        assert_eq!(value(&model, "profile.csmin"), Some(UNKNOWN));
        assert_eq!(value(&model, "profile.gpm"), Some("400"));
        let short = row(json!({ "durationSec": 30 }));
        let model = run(&short, &detail(|_| {}), None, None).expect("a review");
        for label in [
            "profile.csmin",
            "profile.gpm",
            "profile.dpm",
            "profile.review.visionMin",
        ] {
            assert_eq!(value(&model, label), Some(UNKNOWN), "{label}");
        }
        // An incomplete KDA triple shows no ratio.
        let partial = row(json!({ "deaths": null }));
        let model = run(&partial, &detail(|_| {}), None, None).expect("a review");
        assert_eq!(value(&model, "profile.kda"), Some(UNKNOWN));
    }

    #[test]
    fn a_team_share_needs_the_whole_team_and_a_non_empty_total() {
        let row = row(json!({}));
        // One teammate without damage: the damage share is unknown, kill
        // participation is not affected.
        let gap = detail(|parts| parts[2]["damageDealt"] = Value::Null);
        let model = run(&row, &gap, None, None).expect("a review");
        assert_eq!(value(&model, "profile.review.damageShare"), Some(UNKNOWN));
        assert_eq!(value(&model, "profile.review.kp"), Some("80%"));
        // A team without any kill has no participation to speak of.
        let none = detail(|parts| {
            for part in parts.iter_mut().take(5) {
                part["kills"] = json!(0);
                part["assists"] = json!(0);
            }
        });
        let model = run(&row, &none, None, None).expect("a review");
        assert_eq!(value(&model, "profile.review.kp"), Some(UNKNOWN));
        // No team recorded for the player: every share is unknown.
        let teamless = detail(|parts| parts[0]["teamId"] = Value::Null);
        let model = run(&row, &teamless, None, None).expect("a review");
        for label in [
            "profile.review.kp",
            "profile.review.damageShare",
            "profile.review.goldShare",
        ] {
            assert_eq!(value(&model, label), Some(UNKNOWN), "{label}");
        }
    }

    #[test]
    fn no_known_player_means_no_review() {
        let row = row(json!({}));
        let detail = detail(|_| {});
        assert_eq!(run_as(&row, &detail, None, None, None), None);
        assert_eq!(run_as(&row, &detail, Some(99), None, None), None);
    }

    #[test]
    fn the_timelines_fill_skills_gold_and_death_times() {
        let row = row(json!({}));
        let timeline: Timeline =
            serde_json::from_value(json!({ "participants": { "1": { "skills": [
            { "t": 1000, "slot": 1 }, { "t": 2000, "slot": 3 }, { "t": 3000, "slot": 1 },
            { "t": 4000, "slot": 2 }, { "t": 5000, "slot": 1 }, { "t": 6000, "slot": 4 }
        ] } } }))
            .expect("a timeline");
        let v5: V5Timeline = serde_json::from_value(json!({ "participants": {
            "1": { "gold": [{ "t": 0, "g": 500 }, { "t": 600, "g": 3000 }, { "t": 900, "g": 5000 }], "events": [] },
            "6": { "gold": [], "events": [
                { "t": 900, "type": "kill", "killerId": 7, "victimId": 1, "assists": [] },
                { "t": 300, "type": "kill", "killerId": 6, "victimId": 1, "assists": [] },
                { "t": 450, "type": "kill", "killerId": 6, "victimId": 2, "assists": [] }
            ] }
        } }))
        .expect("a v5 timeline");
        let model = run(&row, &detail(|_| {}), Some(&timeline), Some(&v5)).expect("a review");
        assert_eq!(
            value(&model, "profile.match.skillOrder"),
            Some("Q \u{203a} E \u{203a} W \u{b7} R 6")
        );
        assert_eq!(
            value(&model, "profile.review.gold10"),
            Some(fmt_compact(3000.0, "en").as_str())
        );
        assert_eq!(
            value(&model, "profile.review.gold15"),
            Some(fmt_compact(5000.0, "en").as_str())
        );
        // Sorted, and only the player's own deaths.
        assert_eq!(value(&model, "profile.review.deaths"), Some("5:00, 15:00"));
    }

    #[test]
    fn death_times_that_do_not_add_up_to_the_deaths_are_not_shown() {
        // The row says three deaths, the kill events only know two (an
        // execution leaves no killer): the list would read as complete.
        let row = row(json!({ "deaths": 3 }));
        let v5: V5Timeline = serde_json::from_value(json!({ "participants": {
            "1": { "gold": [], "events": [] },
            "6": { "gold": [], "events": [
                { "t": 300, "type": "kill", "killerId": 6, "victimId": 1, "assists": [] },
                { "t": 900, "type": "kill", "killerId": 6, "victimId": 1, "assists": [] }
            ] }
        } }))
        .expect("a v5 timeline");
        let model = run(&row, &detail(|_| {}), None, Some(&v5)).expect("a review");
        assert_eq!(value(&model, "profile.review.deaths"), Some(UNKNOWN));
        // A game without deaths says so, from the events and the row.
        let clean = self::row(json!({ "deaths": 0 }));
        let quiet: V5Timeline = serde_json::from_value(json!({ "participants": {
            "1": { "gold": [], "events": [] }
        } }))
        .expect("a v5 timeline");
        let model = run(&clean, &detail(|_| {}), None, Some(&quiet)).expect("a review");
        assert_eq!(
            value(&model, "profile.review.deaths"),
            Some("profile.review.noDeaths")
        );
    }

    #[test]
    fn a_game_context_without_a_mode_still_reviews() {
        // `game_context` is the shared normalization; an unknown mode keeps
        // the CS/min line (only Arena drops it).
        let row = row(json!({ "queueId": null, "gameMode": null }));
        let detail = detail(|_| {});
        let context = game_context(None, None, None);
        let input = ReviewInput {
            row: &row,
            detail: &detail,
            me: Some(0),
            timeline: None,
            v5: None,
            history: &[],
            context: &context,
            lang: "en",
        };
        let model = review(&input, &keys).expect("a review");
        assert_eq!(value(&model, "profile.csmin"), Some("7.0"));
    }
}
