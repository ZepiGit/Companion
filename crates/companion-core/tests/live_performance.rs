//! Boundary tests for the opt-in performance state.
use companion_core::items::{ItemContext, ItemDb};
use companion_core::live_board::performance::{
    Kda, ProgressInputs, ProgressLine, ProgressState, ProgressTick, SkillVerdict,
};
use serde_json::json;

fn live(time: f64) -> serde_json::Value {
    json!({
        "inGame": true, "gameTime": time, "sessionKey": "live:1", "contextGeneration": 1,
        "gameId": 42, "mode": "RIFT", "team": "ORDER", "championId": 1,
        "validity": {"gold": true, "abilities": true, "scores": true}, "gold": 2399.5,
        "abilities": {"Q": 1, "W": 0, "E": 0, "R": 0, "level": 1},
        "players": [
          {"key":"me", "team":"ORDER", "isMe":true, "position":"TOP", "championId":1,
           "champion":"Aatrox", "level":1, "kills":0, "deaths":0, "assists":0,
           "items":[], "wardScore":0},
          {"key":"enemy", "team":"CHAOS", "isMe":false, "position":"TOP", "championId":2,
           "champion":"Ahri", "level":1, "items":[]}
        ]
    })
}

fn inputs<'a>(db: &'a ItemDb, rules: &'a ItemContext) -> ProgressInputs<'a> {
    ProgressInputs {
        db,
        rules,
        target: None,
        skill_order: Some(&['Q']),
    }
}

#[test]
fn disabled_state_does_not_observe_or_create_a_view() {
    let db = ItemDb::default();
    let rules = ItemContext::default();
    let mut state = ProgressState::default();
    assert!(!state.observe(&live(1.0), &inputs(&db, &rules)));
    assert!(state.view().is_none());
}

#[test]
fn invalid_ticks_do_not_create_a_view() {
    let db = ItemDb::default();
    let rules = ItemContext::default();
    let mut state = ProgressState::new(true);
    let mut missing = live(1.0);
    missing["inGame"] = json!(false);
    assert!(!state.observe(&missing, &inputs(&db, &rules)));
    assert!(state.view().is_none());
}

#[test]
fn identical_tick_is_quiet_but_kda_change_wakes_view() {
    let db = ItemDb::default();
    let rules = ItemContext::default();
    let mut state = ProgressState::new(true);
    let first = live(60.0);
    assert!(state.observe(&first, &inputs(&db, &rules)));
    assert!(!state.observe(&first, &inputs(&db, &rules)));
    // Only the score moves; the clock stays, so the wake-up is the K/D/A.
    let mut changed = live(60.0);
    changed["players"][0]["kills"] = json!(1);
    assert!(state.observe(&changed, &inputs(&db, &rules)));
    assert!(state
        .view()
        .unwrap()
        .lines
        .contains(&ProgressLine::Kda(Kda {
            kills: 1,
            deaths: 0,
            assists: 0,
        })));
}

/// The K/D/A line is the current total of the latest tick, even a few seconds
/// after the previous one: a 5/2/3 player reads 5/2/3, never a minute delta.
#[test]
fn the_kda_line_shows_the_current_totals() {
    let db = ItemDb::default();
    let rules = ItemContext::default();
    let mut state = ProgressState::new(true);
    let mut early = live(600.0);
    early["players"][0]["kills"] = json!(4);
    early["players"][0]["deaths"] = json!(2);
    early["players"][0]["assists"] = json!(3);
    state.observe(&early, &inputs(&db, &rules));
    let mut now = early.clone();
    now["gameTime"] = json!(605.0);
    now["players"][0]["kills"] = json!(5);
    state.observe(&now, &inputs(&db, &rules));
    let view = state.view().unwrap();
    let current = Kda {
        kills: 5,
        deaths: 2,
        assists: 3,
    };
    assert!(view.lines.contains(&ProgressLine::Kda(current)));
    assert_eq!(view.observed_since_sec, 600.0);
    // Unconfirmed scores are unknown, not zero.
    now["validity"]["scores"] = json!(false);
    now["gameTime"] = json!(610.0);
    state.observe(&now, &inputs(&db, &rules));
    let view = state.view().unwrap();
    assert!(!view
        .lines
        .iter()
        .any(|line| matches!(line, ProgressLine::Kda(_))));
}

#[test]
fn alternate_modes_omit_rift_only_progress_lines() {
    let db = ItemDb::default();
    let rules = ItemContext::default();
    let mut state = ProgressState::new(true);
    let mut tick = live(60.0);
    tick["mode"] = json!("ARAM");
    tick["modeVariant"] = json!("standard");
    assert!(state.observe(&tick, &inputs(&db, &rules)));
    let view = state.view().expect("accepted ARAM tick");
    assert!(view.lines.iter().all(|line| !matches!(
        line,
        companion_core::live_board::performance::ProgressLine::Wards(_)
            | companion_core::live_board::performance::ProgressLine::Spike(_)
    )));
}

fn skill(order: &str, level: u8, ranks: [u8; 4], confirmed: bool) -> Option<SkillVerdict> {
    let (db, rules) = (ItemDb::default(), ItemContext::default());
    let mut state = ProgressState::new(true);
    let mut tick = live(60.0);
    let [q, w, e, r] = ranks;
    tick["validity"]["abilities"] = json!(confirmed);
    tick["players"][0]["level"] = json!(level);
    tick["abilities"] = json!({"Q": q, "W": w, "E": e, "R": r, "level": level});
    let order: Vec<_> = order.chars().collect();
    state.observe(
        &tick,
        &ProgressInputs {
            skill_order: Some(&order),
            ..inputs(&db, &rules)
        },
    );
    state
        .view()
        .unwrap()
        .lines
        .into_iter()
        .find_map(|line| match line {
            ProgressLine::Skill(verdict) => Some(verdict),
            _ => None,
        })
}

#[test]
fn equal_skill_totals_with_a_different_distribution_deviate() {
    assert_eq!(
        skill("QWEQQ", 5, [2, 2, 1, 0], true),
        Some(SkillVerdict::Deviates)
    );
}

#[test]
fn the_saved_rank_distribution_matches() {
    assert_eq!(
        skill("QWEQQ", 5, [3, 1, 1, 0], true),
        Some(SkillVerdict::Matches)
    );
}

#[test]
fn an_open_point_after_a_deviation_names_the_first_missing_rank() {
    assert_eq!(
        skill("QWEQ", 3, [1, 0, 1, 0], true),
        Some(SkillVerdict::Open { next: 'W' })
    );
}

#[test]
fn a_level_up_leaves_the_new_point_open() {
    assert_eq!(
        skill("QWEQQRQQWRWWWEEREE", 6, [3, 1, 1, 0], true),
        Some(SkillVerdict::Open { next: 'R' })
    );
}

#[test]
fn an_order_shorter_than_the_level_is_unknown_even_with_an_open_point() {
    for ranks in [[2, 1, 1, 0], [1, 1, 1, 0]] {
        assert_eq!(skill("QWE", 4, ranks, true), Some(SkillVerdict::Unknown));
    }
}

#[test]
fn an_open_point_without_a_usable_planned_rank_is_unknown() {
    assert_eq!(
        skill("QQQQQQ", 6, [5, 0, 0, 0], true),
        Some(SkillVerdict::Unknown)
    );
}

#[test]
fn unconfirmed_ranks_give_no_skill_line() {
    assert_eq!(skill("QWE", 3, [1, 1, 1, 0], false), None);
}

#[test]
fn duplicate_roster_keys_are_rejected() {
    let mut tick = live(1.0);
    tick["players"][1]["key"] = json!("me");
    assert!(ProgressTick::read(&tick).is_none());
}

#[test]
fn summary_is_bound_to_game_and_champion() {
    let db = ItemDb::default();
    let rules = ItemContext::default();
    let mut state = ProgressState::new(true);
    state.observe(&live(60.0), &inputs(&db, &rules));
    assert!(state.summary(42, 1).is_some());
    assert!(state.summary(43, 1).is_none());
    assert!(state.summary(42, 2).is_none());
}

#[test]
fn account_change_clears_observations() {
    let db = ItemDb::default();
    let rules = ItemContext::default();
    let mut state = ProgressState::new(true);
    assert!(state.bind_account("one"));
    state.observe(&live(60.0), &inputs(&db, &rules));
    assert!(state.bind_account("two"));
    assert!(state.view().is_none());
}
