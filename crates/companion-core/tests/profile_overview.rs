//! Golden and unit tests for the `profile_overview` module: the account
//! bookkeeping, the rank card, the season stripe and the LP sparkline are
//! pinned against `tests/golden/profile_overview.json` (recorded from the
//! running ui/profile-view.js by tools/oracle/cases/profile_overview.mjs);
//! the sidebar cards and the recap are the DOM-bound derivations the oracle
//! cannot record, so they are re-run here against the cases of
//! ui/tests/profile-data.test.mjs and the preview fixtures.

mod common;

use common::{assert_case, load_golden};
use companion_core::profile::{LpPoint, MatchRow, Teammate};
use companion_core::profile_overview::accounts::{self, StringRead, StringStore};
use companion_core::profile_overview::lp_chart::{lp_sparkline, SparkShape};
use companion_core::profile_overview::ranks::{
    rank_card, season_stripe, RankCardModel, RankedEntry, SeasonRank,
};
use companion_core::profile_overview::sidebar;
use companion_core::profile_overview::{
    profile_display_name, replace_tokens, valid_puuid_value, AccountIdentity,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The pinned oracle clock (tools/oracle/load-ui.mjs ORACLE_NOW_MS).
const ORACLE_NOW_MS: i64 = 1_700_000_000_000;

fn parse<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).expect("typed argument")
}

/// The translator of the oracle: the recorded JS stubs `I18N.t` as the
/// identity, so a recorded text carries the key the port passes through.
fn key_only(key: &str) -> String {
    key.to_owned()
}

/// The storage the oracle recorded against: a plain map of raw strings.
#[derive(Default)]
struct MapStore(BTreeMap<String, String>);

impl StringRead for MapStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
}

impl StringStore for MapStore {
    fn set(&mut self, key: &str, value: &str) {
        self.0.insert(key.to_owned(), value.to_owned());
    }
    fn remove(&mut self, key: &str) {
        self.0.remove(key);
    }
}

fn identity_of(data: &Value) -> AccountIdentity {
    let text = |key: &str| data.get(key).and_then(Value::as_str).map(str::to_owned);
    AccountIdentity {
        puuid: text("puuid"),
        game_name: text("gameName"),
        tag_line: text("tagLine"),
        profile_icon_id: data.get("profileIconId").and_then(Value::as_i64),
        level: data.get("level").and_then(Value::as_i64),
    }
}

/// `"$FILL<n>"` stands for an n-character string in the recorded arguments.
fn expand_filler(value: &Value) -> Value {
    match value {
        Value::String(text) if text.starts_with("$FILL") => {
            Value::String("x".repeat(text[5..].parse().expect("filler length")))
        }
        Value::Array(items) => Value::Array(items.iter().map(expand_filler).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), expand_filler(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}

// Projections of the typed models into the shapes the oracle records.

fn project_rank_card(card: &RankCardModel, label: &str) -> Value {
    let mut copy = vec![json!({ "cls": "rank-queue", "text": label, "kids": [] })];
    if card.unranked {
        copy.push(
            json!({ "cls": "rank-tier muted", "text": key_only("profile.unranked"), "kids": [] }),
        );
    } else {
        let tier = card.tier.as_ref().expect("a ranked card has a tier");
        copy.push(
            json!({ "cls": tier.class_attr(), "text": card.tier_text(&key_only), "kids": [] }),
        );
        copy.push(json!({ "cls": "rank-lp", "text": card.lp_text(), "kids": [] }));
        let mut kids = vec![
            json!({ "cls": "rank-w", "text": card.wins_text(&key_only) }),
            json!({ "cls": "rank-l", "text": card.losses_text(&key_only) }),
        ];
        if let Some(text) = card.winrate_text(&key_only) {
            kids.push(json!({ "cls": "rank-wr", "text": text }));
        }
        copy.push(json!({ "cls": "rank-record", "text": "", "kids": kids }));
    }
    let icon = card
        .emblem
        .as_ref()
        .map(|emblem| json!({ "src": emblem.src, "title": emblem.title, "cls": "rank-card-icon" }));
    let spark = card.spark.as_ref().map(|spark| {
        json!({
            "cls": "lp-spark-wrap rank-card-spark",
            "label": spark.label(&key_only),
            "delta": spark.delta_chip().map(|chip| json!({ "cls": chip.class, "text": chip.text })),
            "aria": { "role": "img", "label": spark.aria_label(label, &key_only), "hidden": null },
        })
    });
    json!({ "cls": card.card_class(), "icon": icon, "copy": copy, "spark": spark })
}

fn project_sparkline(entries: &[LpPoint]) -> Value {
    let Some(spark) = lp_sparkline(entries) else {
        return Value::Null;
    };
    let shapes: Vec<Value> = spark
        .shapes
        .iter()
        .map(|shape| {
            let attrs: Map<String, Value> = shape
                .attrs()
                .into_iter()
                .map(|(key, value)| (key.to_owned(), Value::String(value)))
                .collect();
            json!({ "tag": shape.tag(), "attrs": attrs })
        })
        .collect();
    json!({
        "count": spark.count,
        "delta": spark.delta,
        "viewBox": spark.view_box,
        "cls": "lp-sparkline",
        "preserveAspectRatio": "none",
        "shapes": shapes,
    })
}

fn project_stripe(rows: &Value, year: i32) -> Value {
    let rows = SeasonRank::parse_rows(rows);
    let badges: Vec<Value> = season_stripe(&rows, year)
        .into_iter()
        .map(|badge| {
            let label = badge.label(&key_only);
            json!({
                "label": label,
                "title": label,
                "role": "img",
                "year": badge.year.to_string(),
                "emblem": badge.emblem,
                "rank": badge.rank,
            })
        })
        .collect();
    Value::Array(badges)
}

/// One storage-backed case: seed the map, run the named JS helper's port, and
/// return its result with the raw strings left in the storage.
fn run_storage_case(spec: &Value) -> Value {
    let seed: BTreeMap<String, String> = spec["store"]
        .as_object()
        .expect("store is an object")
        .iter()
        .map(|(key, value)| (key.clone(), value.as_str().expect("raw string").to_owned()))
        .collect();
    let mut store = MapStore(seed);
    let call = spec["call"].as_str().expect("call names the helper");
    let args: Vec<Value> = spec["args"]
        .as_array()
        .expect("args is an array")
        .iter()
        .map(expand_filler)
        .collect();
    let result = match call {
        "rememberOwnProfile" => {
            accounts::remember_own_profile(&mut store, &identity_of(&args[0]));
            Value::Null
        }
        "ownProfileAccount" => serde_json::to_value(accounts::own_account(&store)).unwrap(),
        "favoriteProfileAccounts" => {
            serde_json::to_value(accounts::favorite_accounts(&store)).unwrap()
        }
        "setProfileFavorite" => {
            accounts::set_profile_favorite(
                &mut store,
                &identity_of(&args[0]),
                args[1].as_bool().expect("favorite flag"),
            );
            Value::Null
        }
        "recentProfileAccounts" => serde_json::to_value(accounts::recent_accounts(&store)).unwrap(),
        "rememberProfileAccount" => {
            let cached_at = args.get(1).and_then(Value::as_i64);
            serde_json::to_value(accounts::remember_profile_account(
                &mut store,
                &identity_of(&args[0]),
                cached_at,
                ORACLE_NOW_MS,
            ))
            .unwrap()
        }
        "forgetProfileAccount" => {
            accounts::forget_profile_account(&mut store, args[0].as_str().expect("puuid"));
            Value::Null
        }
        "cacheProfile" => Value::Bool(accounts::cache_profile(&mut store, &args[0], ORACLE_NOW_MS)),
        "getCachedProfile" => serde_json::to_value(accounts::cached_profile(
            &store,
            args[0].as_str().expect("puuid"),
        ))
        .unwrap(),
        other => panic!("no Rust port dispatches the storage helper {other}"),
    };
    json!({ "result": result, "store": store.0 })
}

fn dispatch(name: &str, args: &[Value], case_id: &str) -> Value {
    match name {
        "validPuuid" => serde_json::to_value(valid_puuid_value(&args[0])).unwrap(),
        "profileDisplayName" => {
            let text = |key: &str| args[0].get(key).and_then(Value::as_str);
            Value::String(profile_display_name(text("gameName"), text("tagLine")))
        }
        "rankCard" => {
            let label = args[0].as_str().expect("queue label");
            let entry: Option<RankedEntry> = (!args[1].is_null()).then(|| parse(&args[1]));
            let history: Option<Vec<LpPoint>> = (!args[2].is_null()).then(|| parse(&args[2]));
            let card = rank_card(entry.as_ref(), history.as_deref());
            project_rank_card(&card, label)
        }
        "lpSparklineV2" => {
            let entries: Vec<LpPoint> = if args[0].is_null() {
                Vec::new()
            } else {
                parse(&args[0])
            };
            project_sparkline(&entries)
        }
        "seasonRankStripe" => {
            let year = args[0]["year"].as_i64().expect("year") as i32;
            project_stripe(&args[0]["rows"], year)
        }
        "storage" => run_storage_case(&args[0]),
        other => panic!("case {case_id}: no Rust port dispatches {other}"),
    }
}

#[test]
fn profile_overview_reproduces_the_js_golden() {
    let cases = load_golden("profile_overview");
    assert!(
        cases.len() >= 90,
        "at least 90 profile overview cases, has {}",
        cases.len()
    );
    for case in &cases {
        assert_eq!(
            case.function, "Date.__profileOverviewOracle",
            "oracle dispatcher"
        );
        let args = case.args.as_array().expect("args is a JSON array");
        let name = args[0].as_str().expect("args[0] names the function");
        let actual = dispatch(name, &args[1..], &case.id);
        assert_case(&case.id, &actual, &case.result);
    }
}

/// ui/tests/lp-history.test.mjs is mapped to `profile::seed_rank_history_from_ranked`
/// (tests/profile.rs, golden `seed-*`); here the merged series feeds the card.
#[test]
fn a_seeded_series_draws_one_card_sparkline() {
    let history = companion_core::profile::LpHistory {
        solo: serde_json::from_value(json!([
            { "tier": "PLATINUM", "division": "IV", "lp": 42, "capturedAt": 1000 },
            { "tier": "PLATINUM", "division": "IV", "lp": 55, "capturedAt": 2000 },
        ]))
        .unwrap(),
        flex: Vec::new(),
    };
    let ranked = json!({ "solo": { "tier": "PLATINUM", "division": "IV", "lp": 73, "wins": 254, "losses": 252 } });
    let seeded = companion_core::profile::seed_rank_history_from_ranked(
        Some(&history),
        &ranked,
        ORACLE_NOW_MS / 1000,
    );
    let entry: RankedEntry = parse(&ranked["solo"]);
    let card = rank_card(Some(&entry), Some(&seeded.solo));
    let spark = card.spark.expect("three snapshots draw a sparkline");
    assert_eq!(spark.count, 3);
    assert_eq!(spark.delta, Some(31.0), "73 - 42 within one tier");
    assert!(
        rank_card(Some(&entry), Some(&seeded.flex)).spark.is_none(),
        "an empty series draws nothing"
    );
}

/// "Eingangs-Historie wird nicht mutiert": the merge works on a copy.
#[test]
fn seeding_leaves_the_input_series_untouched() {
    let history = companion_core::profile::LpHistory {
        solo: serde_json::from_value(json!([
            { "tier": "EMERALD", "division": "II", "lp": 41, "capturedAt": 100 },
        ]))
        .unwrap(),
        flex: Vec::new(),
    };
    let before = history.clone();
    let ranked = json!({ "solo": { "tier": "EMERALD", "division": "II", "lp": 99 } });
    let seeded = companion_core::profile::seed_rank_history_from_ranked(Some(&history), &ranked, 5);
    assert_eq!(history, before, "the original series is unchanged");
    assert_eq!(seeded.solo.len(), 2);
}

// ui/tests/profile-data.test.mjs: the teammate and most-played cards.

fn teammates(rows: Value) -> Vec<Teammate> {
    parse(&rows)
}

/// "teammate threshold precedes limit; unknown results and identity ties are
/// honest": names, win rates and the `–` for an unknown record.
#[test]
fn teammate_cards_keep_threshold_order_and_unknown_results() {
    let rows = teammates(json!([
        { "puuid": "one", "name": "One", "games": 1, "wins": 1 },
        { "puuid": "invalid", "name": "Invalid", "games": 101, "wins": 70 },
        { "puuid": "b", "name": "Same", "games": 2, "wins": null, "resultGames": 1, "lastPlayedAt": 50 },
        { "puuid": "a", "name": "Renamed", "games": 2, "wins": 1, "lastPlayedAt": 50 },
        { "puuid": "top", "name": "Top", "games": 3, "wins": 0, "lastPlayedAt": 1 },
        { "puuid": "a", "name": "Stale duplicate", "games": 2, "wins": 1, "lastPlayedAt": 40 },
    ]));
    let cards = sidebar::teammate_card_rows(&rows);
    let names: Vec<&str> = cards.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["Top", "Renamed", "Same"]);
    let rates: Vec<String> = cards
        .iter()
        .map(|row| row.wr_text(&|_| "WR".to_owned()))
        .collect();
    assert_eq!(rates, ["0% WR", "50% WR", "–"]);
    assert_eq!(cards[0].wr_class(), "wr-down");
    assert_eq!(cards[1].wr_class(), "wr-up");
    assert_eq!(
        cards[2].wr_class(),
        "",
        "an unknown record has no direction"
    );
}

/// "teammates retain 51 through 100 shared games and reject 101".
#[test]
fn teammate_cards_retain_the_full_window_and_reject_101() {
    let rows = teammates(json!([
        { "puuid": "over", "name": "Outside window", "games": 101, "wins": 101 },
        { "puuid": "boundary", "name": "Full window", "games": 100, "wins": 60 },
        { "puuid": "expanded", "name": "Beyond old window", "games": 51, "wins": 51 },
    ]));
    let cards = sidebar::teammate_card_rows(&rows);
    let names: Vec<&str> = cards.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["Full window", "Beyond old window"]);
    let games: Vec<i64> = cards.iter().map(|row| row.games).collect();
    assert_eq!(games, [100, 51]);
    assert_eq!(cards[0].wr, Some(60));
}

#[test]
fn teammate_rows_name_the_tag_and_fall_back_to_a_monogram() {
    let rows = teammates(json!([
        { "puuid": "a", "name": "Nebula", "tagLine": "EUW", "games": 8, "wins": 6, "profileIconId": 29 },
        { "puuid": "b", "name": "ögr", "games": 5, "wins": 1 },
        { "puuid": "c", "games": 3, "wins": 2 },
    ]));
    let cards = sidebar::teammate_card_rows(&rows);
    assert_eq!(cards[0].name, "Nebula #EUW");
    assert_eq!(cards[0].icon_id, Some(29));
    assert_eq!(cards[1].name, "ögr");
    assert_eq!(
        cards[1].monogram, "Ö",
        "no icon id: the first letter, upper-cased"
    );
    assert_eq!(cards[2].name, "–", "no name: a dash");
    assert_eq!(cards[2].monogram, "?");
}

#[test]
fn teammate_window_label_needs_a_known_window() {
    let t = |key: &str| format!("<{key}> {{n}}");
    assert_eq!(
        sidebar::teammate_window_label(Some(8), &t),
        "<profile.window.local> 8"
    );
    assert_eq!(
        sidebar::teammate_window_label(Some(0), &t),
        "<profile.window.local> 0"
    );
    assert_eq!(sidebar::teammate_window_label(Some(-1), &t), "");
    assert_eq!(sidebar::teammate_window_label(None, &t), "");
}

fn rows(values: Value) -> Vec<MatchRow> {
    parse(&values)
}

/// The preview fixture of the overview spec: three solo champions, one flex
/// champion (tests/preview/profile-v2-contract.spec.js).
#[test]
fn most_played_follows_the_queue_tab() {
    let matches = rows(json!([
        { "gameId": 1, "championId": 40, "queueId": 450, "win": true, "kills": 1, "deaths": 1, "assists": 1 },
        { "gameId": 2, "championId": 222, "queueId": 420, "win": true, "kills": 8, "deaths": 3, "assists": 7 },
        { "gameId": 3, "championId": 222, "queueId": 420, "win": false, "kills": 2, "deaths": 4, "assists": 5 },
        { "gameId": 4, "championId": 15, "queueId": 420, "win": true, "kills": 4, "deaths": 2, "assists": 3 },
        { "gameId": 5, "championId": 51, "queueId": 420, "win": true },
        { "gameId": 6, "championId": 15, "queueId": 440, "win": true, "kills": 1, "deaths": 0, "assists": 1 },
        { "gameId": 7, "championId": 15, "queueId": 440, "win": false, "kills": 1, "deaths": 0, "assists": 1 },
    ]));
    let solo = sidebar::most_played_rows(&matches, 420);
    let ids: Vec<i64> = solo.iter().map(|row| row.champion_id).collect();
    assert_eq!(
        ids,
        [222, 15, 51],
        "games, then known wins, then champion id"
    );
    assert_eq!(solo[0].games, 2);
    assert_eq!(solo[0].wr, Some(50));
    assert_eq!(solo[0].wr_class(), "wr-up", "50 percent counts as up");
    assert_eq!(
        solo[2].kda, None,
        "no complete KDA triple, no made-up ratio"
    );
    let flex = sidebar::most_played_rows(&matches, 440);
    assert_eq!(flex.len(), 1, "the flex tab shows its own champion");
    assert_eq!(flex[0].games, 2);
    assert!(sidebar::most_played_rows(&matches, 1700).is_empty());
}

#[test]
fn most_played_text_names_kda_sample_and_games() {
    let matches = rows(json!([
        { "gameId": 1, "championId": 103, "queueId": 420, "win": true, "kills": 2, "deaths": 1, "assists": 3 },
        { "gameId": 2, "championId": 103, "queueId": 420, "win": false },
    ]));
    let row = &sidebar::most_played_rows(&matches, 420)[0];
    let t = |key: &str| match key {
        "profile.kda" => "KDA".to_owned(),
        "profile.games" => "{n} games".to_owned(),
        "profile.stats.sample" => "{n} of {total}".to_owned(),
        other => other.to_owned(),
    };
    assert_eq!(
        row.kda_text(&t),
        "5.00 KDA · 1 of 2 · 2 games",
        "a partial KDA sample names its population"
    );
    assert_eq!(row.wr_text(), "50%");
    let complete = rows(
        json!([{ "gameId": 1, "championId": 103, "queueId": 420, "kills": 1, "deaths": 1, "assists": 1 }]),
    );
    assert_eq!(
        sidebar::most_played_rows(&complete, 420)[0].kda_text(&t),
        "2.00 KDA · 1 games"
    );
    let unknown = rows(json!([{ "gameId": 1, "championId": 103, "queueId": 420 }]));
    let row = &sidebar::most_played_rows(&unknown, 420)[0];
    assert_eq!(
        row.kda_text(&t),
        "– KDA · 0 of 1 · 1 games",
        "no triple at all still names its empty sample (profileMetricSample)"
    );
    assert_eq!(row.wr_text(), "–");
    assert_eq!(row.wr_class(), "");
}

/// "aggregate KDA uses only complete triples": the champion summary behind the
/// most-played rows (golden `summary-*` in tests/profile.rs) shows 3 games and
/// 2 KDA games for the fixture rows.
#[test]
fn most_played_counts_complete_triples_only() {
    let base = json!({ "queueId": 420, "gameMode": "CLASSIC", "championId": 103, "durationSec": 1200, "kills": 10, "deaths": 0, "assists": 10 });
    let mut first = base.clone();
    first["gameId"] = json!(1);
    first["win"] = json!(true);
    let mut duplicate = first.clone();
    duplicate["gameId"] = json!(1);
    let mut unknown = base.clone();
    unknown["gameId"] = json!(2);
    unknown["kills"] = Value::Null;
    unknown["win"] = Value::Null;
    let mut loss = base.clone();
    loss["gameId"] = json!(3);
    loss["kills"] = json!(2);
    loss["deaths"] = json!(1);
    loss["assists"] = json!(3);
    loss["win"] = json!(false);
    let row = &sidebar::most_played_rows(&rows(json!([first, duplicate, unknown, loss])), 420)[0];
    assert_eq!(row.games, 3, "the duplicate game id counts once");
    assert_eq!(row.kda_games, 2);
    assert_eq!(row.kda, Some(25.0));
    assert_eq!(row.wr, None, "one unknown result hides the win rate");
}

#[test]
fn window_labels_name_the_real_population() {
    let t = |key: &str| format!("{key}:{{n}}");
    assert_eq!(
        sidebar::window_label(false, 37, &t),
        "profile.window.client:37"
    );
    assert_eq!(
        sidebar::window_label(true, 37, &t),
        "profile.window.cachedClient:37"
    );
    assert_eq!(
        sidebar::window_label(false, 140, &t),
        "profile.window.client:100",
        "the client window caps at 100 games"
    );
}

#[test]
fn the_recap_counts_known_results_and_names_its_samples() {
    let matches = vec![
        json!({ "gameId": 1, "championId": 222, "queueId": 420, "gameMode": "CLASSIC", "win": true, "kills": 8, "deaths": 3, "assists": 7, "durationSec": 1860, "cs": 210 }),
        json!({ "gameId": 2, "championId": 222, "queueId": 420, "gameMode": "CLASSIC", "win": false, "kills": 2, "deaths": 4, "assists": 5, "durationSec": 1860, "cs": 204 }),
        json!({ "gameId": 3, "championId": 15, "queueId": 440, "gameMode": "CLASSIC", "win": true }),
        json!({ "gameId": 4, "championId": 40, "queueId": 1700, "gameMode": "CHERRY", "win": null, "kills": 1, "deaths": 0, "assists": 1, "durationSec": 900, "cs": 90 }),
    ];
    let recap = sidebar::recap_model(&matches);
    assert_eq!(recap.total, 4);
    assert_eq!(recap.results, 3);
    assert_eq!(recap.wins, 2);
    assert_eq!(recap.losses, 1);
    assert_eq!(recap.wr, Some(67));
    assert_eq!(recap.kda_games, 3);
    assert_eq!(
        recap.ratio.as_deref(),
        Some("3.43"),
        "(11 kills + 13 assists) / max(1, 7 deaths) over the three complete triples"
    );
    assert_eq!(
        recap.cs_per_min.as_deref(),
        Some("6.7"),
        "Arena economies carry no CS rate"
    );
    let top: Vec<(Option<i64>, i64)> = recap.top.iter().map(|c| (c.champion_id, c.games)).collect();
    assert_eq!(top[0], (Some(222), 2));
    assert_eq!(recap.top.len(), 3);
}

/// profileRecap sorts a `Map` with a stable sort, so champions with equal game
/// counts keep the order they first appeared in (the newest game first), not
/// the order of their ids.
#[test]
fn the_recap_keeps_first_seen_order_on_equal_game_counts() {
    let game = |id: i64, champion: i64| json!({ "gameId": id, "championId": champion, "queueId": 420, "gameMode": "CLASSIC", "win": true });
    let matches = vec![
        game(1, 222),
        game(2, 15),
        game(3, 222),
        game(4, 15),
        game(5, 40),
    ];
    let recap = sidebar::recap_model(&matches);
    let order: Vec<Option<i64>> = recap.top.iter().map(|champ| champ.champion_id).collect();
    assert_eq!(order, [Some(222), Some(15), Some(40)]);
}

#[test]
fn the_recap_summary_names_the_top_champion_only_when_it_is_known() {
    let matches = vec![
        json!({ "gameId": 1, "championId": 222, "queueId": 420, "gameMode": "CLASSIC", "win": true, "kills": 4, "deaths": 2, "assists": 2 }),
        json!({ "gameId": 2, "championId": 222, "queueId": 420, "gameMode": "CLASSIC", "win": false, "kills": 4, "deaths": 2, "assists": 2 }),
    ];
    let recap = sidebar::recap_model(&matches);
    let t = |key: &str| match key {
        "profile.recapSummary" => {
            "{n} games, {wr}% wins, KDA {kda}; most {champ} ({games} games, {cwr}%)".to_owned()
        }
        "profile.recapSummaryNoChamp" => "{n} games, {wr}% wins, KDA {kda}".to_owned(),
        other => other.to_owned(),
    };
    assert_eq!(
        recap.summary(Some("Jinx"), &t),
        "2 games, 50% wins, KDA 3.00; most Jinx (2 games, 50%)"
    );
    assert_eq!(recap.summary(None, &t), "2 games, 50% wins, KDA 3.00");
    let empty = sidebar::recap_model(&[]);
    assert_eq!(empty.wr, None);
    assert_eq!(empty.summary(None, &t), "0 games, –% wins, KDA –");
}

#[test]
fn replace_tokens_fills_every_placeholder() {
    assert_eq!(
        replace_tokens(
            "{n} of {total}",
            &[("n", "3".to_owned()), ("total", "9".to_owned())]
        ),
        "3 of 9"
    );
}

#[test]
fn spark_shapes_carry_the_view_box_geometry() {
    let points: Vec<LpPoint> = parse(&json!([
        { "tier": "GOLD", "lp": 10 }, { "tier": "GOLD", "lp": 30 },
    ]));
    let spark = lp_sparkline(&points).expect("two points draw a line");
    assert_eq!(spark.view_box, "0 0 220 44");
    assert!(matches!(spark.shapes[0], SparkShape::Path { .. }));
    assert!(matches!(spark.shapes[1], SparkShape::Polyline { .. }));
    assert!(matches!(spark.shapes[2], SparkShape::Circle { .. }));
}

#[test]
fn the_lp_delta_needs_both_ends_in_one_division() {
    // A promotion from Gold IV 90 LP to Gold III 10 LP is a gain; the raw
    // numbers would read as -80.
    let promoted: Vec<LpPoint> = parse(&json!([
        { "tier": "GOLD", "division": "IV", "lp": 90 },
        { "tier": "GOLD", "division": "III", "lp": 10 },
    ]));
    let spark = lp_sparkline(&promoted).expect("two points draw a line");
    assert_eq!(spark.delta, None);
    assert_eq!(spark.delta_chip(), None);
    // A detour through another division that ends where it started compares.
    let back: Vec<LpPoint> = parse(&json!([
        { "tier": "GOLD", "division": "IV", "lp": 90 },
        { "tier": "GOLD", "division": "III", "lp": 10 },
        { "tier": "GOLD", "division": "IV", "lp": 75 },
    ]));
    assert_eq!(
        lp_sparkline(&back).and_then(|spark| spark.delta),
        Some(-15.0)
    );
    // Apex tiers carry no division and one LP scale.
    let master: Vec<LpPoint> = parse(&json!([
        { "tier": "MASTER", "lp": 120 },
        { "tier": "MASTER", "lp": 164 },
    ]));
    let spark = lp_sparkline(&master).expect("two points draw a line");
    assert_eq!(spark.delta, Some(44.0));
    assert_eq!(
        spark.delta_chip().map(|chip| chip.text),
        Some("+44 LP".to_owned())
    );
}

#[test]
fn the_season_stripe_follows_the_local_calendar_year() {
    use companion_core::profile_overview::clock::{local_year_of_ms, year_of_ms};
    let rows = SeasonRank::parse_rows(&json!([
        { "queue": "solo", "season": "2025", "tier": "GOLD", "division": "I", "current": false },
        { "queue": "solo", "season": "2024", "tier": "SILVER", "division": "II", "current": false },
    ]));
    let years = |year: i32| -> Vec<i32> {
        season_stripe(&rows, year)
            .iter()
            .map(|badge| badge.year)
            .collect()
    };
    // The last millisecond of 2025 in UTC: Auckland (+13:00) already lives in
    // 2026, so its finished years include 2025; UTC and Los Angeles (-08:00)
    // are still in 2025.
    let instant = 1_767_225_599_999;
    assert_eq!(years(year_of_ms(instant)), [2024], "UTC");
    assert_eq!(years(local_year_of_ms(instant, 13 * 60)), [2025, 2024]);
    assert_eq!(years(local_year_of_ms(instant, -8 * 60)), [2024]);
    // The first millisecond of 2026 in UTC: Los Angeles still lives in 2025.
    let instant = 1_767_225_600_000;
    assert_eq!(years(year_of_ms(instant)), [2025, 2024], "UTC");
    assert_eq!(years(local_year_of_ms(instant, -8 * 60)), [2024]);
}
