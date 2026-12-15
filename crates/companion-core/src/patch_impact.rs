//! Personal patch impact: how the player's own games split around one patch.
//!
//! Pure derivation over the bounded history window the profile already
//! reads (`get_match_history {limit: 100, offset: 0}`); no I/O, no clock, no
//! new command. Each eligible game falls into one bucket by the patch family
//! of its stored `gameVersion`:
//!
//! - `before`   — a family older than the patch,
//! - `on_patch` — the patch's own family,
//! - `after`    — a newer family (the patch is no longer the latest),
//! - `unknown`  — no usable `gameVersion` (rows stored before schema v12 are
//!   NULL there). They are counted and shown as unknown, never guessed into
//!   a bucket and never part of a comparison.
//!
//! The only metrics are the two the profile already defines: the win rate over
//! games with a known result, and the aggregate KDA `(k+a)/max(1,d)` over
//! games with a complete triple (`champion_summary_from_matches`). Each
//! bucket carries its sample sizes next to the numbers, and no minimum sample
//! size is invented: the delta exists as soon as both sides have a value, and
//! the caller shows the sizes with it.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use crate::patch::PatchFamily;
use crate::profile::{profile_kda, KdaTriple};
use crate::profile_history::data::HistoryRow;

/// Rows of the history window the derivation reads: the 100 newest games the
/// profile requests. Rows beyond it are ignored, never silently widened.
pub const WINDOW_ROWS: usize = 100;

/// The patch family of a stored game version such as `16.24.735.1234` or
/// `17.1.1+branch.releases-17-1`. Only the first two numeric components
/// count; anything that does not start with `major.minor` is unknown.
pub fn family_of_game_version(version: &str) -> Option<PatchFamily> {
    let version = version.trim();
    let first = version.find('.')?;
    let rest = &version[first + 1..];
    let end = first + 1 + rest.find('.').unwrap_or(rest.len());
    PatchFamily::parse_family(&version[..end])
}

/// One side of the comparison: sample sizes first, then the two metrics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    /// Games in the bucket.
    pub games: i64,
    /// Games with a known result (the win rate's denominator).
    pub result_games: i64,
    pub wins: i64,
    /// Games with a complete kills/deaths/assists triple (the KDA's sample).
    pub kda_games: i64,
    /// `wins / result_games` in `0..=1`; `None` without a known result.
    pub win_rate: Option<f64>,
    /// `(k + a) / max(1, d)` over the summed complete triples; `None` without one.
    pub kda: Option<f64>,
    #[serde(skip)]
    kills: f64,
    #[serde(skip)]
    deaths: f64,
    #[serde(skip)]
    assists: f64,
}

impl Sample {
    fn add(&mut self, row: &HistoryRow) {
        self.games += 1;
        if let Some(win) = row.win.get() {
            self.result_games += 1;
            self.wins += i64::from(win);
        }
        let triple = KdaTriple {
            kills: row.kills.get(),
            deaths: row.deaths.get(),
            assists: row.assists.get(),
        };
        // A complete, valid triple is the only thing that counts; partial
        // input stays unknown exactly like in the champion summary.
        if profile_kda(&triple).is_some() {
            self.kda_games += 1;
            self.kills += triple.kills.unwrap_or(0.0);
            self.deaths += triple.deaths.unwrap_or(0.0);
            self.assists += triple.assists.unwrap_or(0.0);
        }
    }

    fn finish(&mut self) {
        self.win_rate =
            (self.result_games > 0).then(|| self.wins as f64 / self.result_games as f64);
        self.kda = (self.kda_games > 0).then(|| (self.kills + self.assists) / self.deaths.max(1.0));
    }
}

/// `on_patch` minus `before`. A side that is `None` stays `None`: a missing
/// number is never read as zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delta {
    /// Win rate change as a ratio difference (`0.1` is ten percentage points).
    pub win_rate: Option<f64>,
    pub kda: Option<f64>,
}

#[derive(Clone, Copy)]
enum Slot {
    Before,
    OnPatch,
    After,
    Unknown,
}

/// The four buckets of one population (all games, or one champion's games).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Buckets {
    pub before: Sample,
    pub on_patch: Sample,
    pub after: Sample,
    /// Games without a usable `gameVersion`; never compared.
    pub unknown: Sample,
    pub delta: Delta,
}

impl Buckets {
    fn sample_mut(&mut self, slot: Slot) -> &mut Sample {
        match slot {
            Slot::Before => &mut self.before,
            Slot::OnPatch => &mut self.on_patch,
            Slot::After => &mut self.after,
            Slot::Unknown => &mut self.unknown,
        }
    }

    fn finish(&mut self) {
        for sample in [
            &mut self.before,
            &mut self.on_patch,
            &mut self.after,
            &mut self.unknown,
        ] {
            sample.finish();
        }
        self.delta = Delta {
            win_rate: self
                .on_patch
                .win_rate
                .zip(self.before.win_rate)
                .map(|(on, before)| on - before),
            kda: self
                .on_patch
                .kda
                .zip(self.before.kda)
                .map(|(on, before)| on - before),
        };
    }

    /// All games of the population, unknown ones included.
    pub fn games(&self) -> i64 {
        self.before.games + self.on_patch.games + self.after.games + self.unknown.games
    }
}

/// One champion's buckets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceBuckets {
    pub before: i64,
    pub on_patch: i64,
    pub after: i64,
    pub unknown: i64,
}

impl EvidenceBuckets {
    fn add(&mut self, slot: Slot) {
        match slot {
            Slot::Before => self.before += 1,
            Slot::OnPatch => self.on_patch += 1,
            Slot::After => self.after += 1,
            Slot::Unknown => self.unknown += 1,
        }
    }

    /// Evidence usable for the current patch view; later and unversioned
    /// games are retained for diagnostics but never presented as relevance.
    pub fn known_for_patch(&self) -> i64 {
        self.before + self.on_patch
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionImpact {
    pub champion_id: i64,
    pub buckets: Buckets,
}

/// The derivation's answer for one patch.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchImpact {
    pub patch: PatchFamily,
    /// Own games read from the window (deduplicated by game id).
    pub window_games: i64,
    /// Window rows rejected because they are not confirmed as the own
    /// account's (a different or missing puuid).
    pub foreign_rows: i64,
    /// Every own game, whatever the champion.
    pub overall: Buckets,
    /// Champions with at least one own game, most played first, ties by id.
    pub champions: Vec<ChampionImpact>,
    /// Only known, non-conflicting queues. Never compare across queue IDs.
    pub queues: BTreeMap<i64, Buckets>,
    /// Distinct games against each champion, based on confirmed enemy teams,
    /// split by patch slot. Foreign rows never enter these buckets.
    pub opponents: BTreeMap<i64, EvidenceBuckets>,
    /// Distinct games ending with the item, not the number of copies owned,
    /// split by patch slot.
    pub items: BTreeMap<i64, EvidenceBuckets>,
}

impl PatchImpact {
    pub fn champion(&self, champion_id: i64) -> Option<&ChampionImpact> {
        self.champions
            .iter()
            .find(|entry| entry.champion_id == champion_id)
    }
}

fn slot_of(row: &HistoryRow, patch: PatchFamily) -> Slot {
    match row.game_version.as_str().and_then(family_of_game_version) {
        None => Slot::Unknown,
        Some(family) if family < patch => Slot::Before,
        Some(family) if family == patch => Slot::OnPatch,
        Some(_) => Slot::After,
    }
}

/// Derives the impact of `patch` from the history window. Only rows whose
/// puuid equals `own_puuid` count: the stored history answers for the last
/// synced account, which need not be the one on screen, so an unconfirmed row
/// is rejected rather than attributed.
pub fn derive(rows: &[HistoryRow], own_puuid: &str, patch: PatchFamily) -> PatchImpact {
    let mut seen = HashSet::new();
    let mut overall = Buckets::default();
    let mut by_champion: BTreeMap<i64, Buckets> = BTreeMap::new();
    let mut queues: BTreeMap<i64, Buckets> = BTreeMap::new();
    let mut opponents = BTreeMap::new();
    let mut items = BTreeMap::new();
    let (mut window_games, mut foreign_rows) = (0, 0);
    for row in rows.iter().take(WINDOW_ROWS) {
        if own_puuid.is_empty() || row.puuid.as_str() != Some(own_puuid) {
            foreign_rows += 1;
            continue;
        }
        let Some(game_id) = row.game_id.get() else {
            continue;
        };
        let queue = row.queue_id.get();
        let raw = row.game_mode.as_str().unwrap_or_default();
        // Reject random picks even when queue and mode disagree.
        if game_id <= 0
            || crate::profile::pool_match_excluded(queue, Some(raw))
            || crate::context::mode(queue, "") == "ARAM"
            || raw.trim().eq_ignore_ascii_case("ARAM")
            || !seen.insert(game_id)
        {
            continue;
        }
        window_games += 1;
        let slot = slot_of(row, patch);
        overall.sample_mut(slot).add(row);
        if let Some(id) = queue.filter(|_| crate::context::mode(queue, raw) == "RIFT") {
            queues.entry(id).or_default().sample_mut(slot).add(row);
            count_once(&mut opponents, row.opponent_champion_ids.as_deref(), slot);
        }
        count_once(&mut items, row.items.as_deref(), slot);
        if let Some(champion_id) = row.champion_id.get().filter(|id| *id > 0) {
            by_champion
                .entry(champion_id)
                .or_default()
                .sample_mut(slot)
                .add(row);
        }
    }
    overall.finish();
    for buckets in queues.values_mut() {
        buckets.finish();
    }
    let mut champions: Vec<ChampionImpact> = by_champion
        .into_iter()
        .map(|(champion_id, mut buckets)| {
            buckets.finish();
            ChampionImpact {
                champion_id,
                buckets,
            }
        })
        .collect();
    // Stable: the map already ordered the ties by champion id.
    champions.sort_by_key(|entry| std::cmp::Reverse(entry.buckets.games()));
    PatchImpact {
        patch,
        window_games,
        foreign_rows,
        overall,
        champions,
        queues,
        opponents,
        items,
    }
}

fn count_once(counts: &mut BTreeMap<i64, EvidenceBuckets>, ids: Option<&[i64]>, slot: Slot) {
    if let Some(ids) = ids {
        for (index, &id) in ids.iter().enumerate() {
            if id > 0 && !ids[..index].contains(&id) {
                counts.entry(id).or_default().add(slot);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn patch(family: &str) -> PatchFamily {
        PatchFamily::parse_family(family).expect("a family")
    }

    struct Game {
        id: i64,
        champion: Option<i64>,
        version: Option<&'static str>,
        win: Option<bool>,
        kda: Option<(f64, f64, f64)>,
        puuid: Option<&'static str>,
    }

    fn game(id: i64, champion: i64, version: Option<&'static str>, win: Option<bool>) -> Game {
        Game {
            id,
            champion: Some(champion),
            version,
            win,
            kda: Some((1.0, 1.0, 1.0)),
            puuid: Some("me"),
        }
    }

    fn row(game: Game) -> HistoryRow {
        let (kills, deaths, assists) = game
            .kda
            .map_or((None, None, None), |(k, d, a)| (Some(k), Some(d), Some(a)));
        HistoryRow {
            game_id: Some(game.id).into(),
            champion_id: game.champion.into(),
            game_version: game.version.map(str::to_owned).into(),
            win: game.win.into(),
            kills: kills.into(),
            deaths: deaths.into(),
            assists: assists.into(),
            puuid: game.puuid.map(str::to_owned).into(),
            ..HistoryRow::default()
        }
    }

    #[test]
    fn a_game_version_reads_as_its_first_two_components_or_stays_unknown() {
        assert_eq!(
            family_of_game_version("16.24.735.1234"),
            Some(patch("16.24"))
        );
        assert_eq!(
            family_of_game_version("17.1.1+branch.releases-17-1"),
            Some(patch("17.1"))
        );
        assert_eq!(family_of_game_version(" 16.9 "), Some(patch("16.9")));
        for unknown in [
            "", "16", "16.", "abc", "16.x.1", "016.24.1", "16.24+x", ".24.1",
        ] {
            assert_eq!(family_of_game_version(unknown), None, "{unknown:?}");
        }
    }

    #[test]
    fn the_buckets_follow_the_numeric_family_order_not_the_text_order() {
        // As text "16.9" sorts after "16.10"; numerically it is older.
        let rows = [
            row(game(1, 64, Some("16.9.1.1"), Some(true))),
            row(game(2, 64, Some("16.10.1.1"), Some(true))),
            row(game(3, 64, Some("16.11.1.1"), Some(false))),
        ];
        let impact = derive(&rows, "me", patch("16.10"));
        let overall = impact.overall;
        assert_eq!(
            (
                overall.before.games,
                overall.on_patch.games,
                overall.after.games,
                overall.unknown.games
            ),
            (1, 1, 1, 0)
        );
        assert_eq!(overall.after.wins, 0);
    }

    #[test]
    fn old_rows_without_a_version_are_unknown_and_never_enter_the_comparison() {
        let rows = [
            row(game(1, 64, None, Some(true))),
            row(game(2, 64, None, Some(true))),
            row(game(3, 64, Some("16.23.1.1"), Some(false))),
            row(game(4, 64, Some("16.24.1.1"), Some(true))),
            // A version that is not a family is as unknown as a missing one.
            row(game(5, 64, Some("garbage"), Some(true))),
        ];
        let impact = derive(&rows, "me", patch("16.24"));
        let champion = impact.champion(64).expect("champion").buckets;
        assert_eq!(champion.unknown.games, 3);
        assert_eq!(champion.unknown.wins, 3);
        assert_eq!((champion.before.games, champion.on_patch.games), (1, 1));
        assert_eq!(champion.before.win_rate, Some(0.0));
        assert_eq!(champion.on_patch.win_rate, Some(1.0));
        // The two unknown wins would have lifted `before` to 2/3 had they been guessed into it.
        assert_eq!(champion.delta.win_rate, Some(1.0));
        assert_eq!(impact.window_games, 5);
    }

    #[test]
    fn a_side_without_data_gives_no_delta_but_keeps_its_sample_sizes() {
        // Nobody has played on the new patch yet.
        let rows = [
            row(game(1, 64, Some("16.23.1.1"), Some(true))),
            row(game(2, 64, Some("16.23.1.1"), None)),
        ];
        let buckets = derive(&rows, "me", patch("16.24"))
            .champion(64)
            .unwrap()
            .buckets;
        assert_eq!(buckets.on_patch, Sample::default());
        assert_eq!(buckets.delta, Delta::default());
        assert_eq!(buckets.before.games, 2);
        // The game without a result is a game, but not part of the win rate.
        assert_eq!(buckets.before.result_games, 1);
        assert_eq!(buckets.before.win_rate, Some(1.0));
    }

    #[test]
    fn a_bucket_without_any_known_result_has_no_win_rate_instead_of_zero() {
        let rows = [row(game(1, 64, Some("16.24.1.1"), None))];
        let buckets = derive(&rows, "me", patch("16.24")).overall;
        assert_eq!(buckets.on_patch.games, 1);
        assert_eq!(buckets.on_patch.win_rate, None);
    }

    #[test]
    fn kda_is_the_summed_triple_over_complete_games_only() {
        let mut partial = game(3, 64, Some("16.24.1.1"), Some(true));
        partial.kda = None;
        let mut a = game(1, 64, Some("16.24.1.1"), Some(true));
        a.kda = Some((10.0, 2.0, 4.0));
        let mut b = game(2, 64, Some("16.24.1.1"), Some(false));
        b.kda = Some((2.0, 0.0, 2.0));
        let rows = [row(a), row(b), row(partial)];
        let on_patch = derive(&rows, "me", patch("16.24")).overall.on_patch;
        assert_eq!((on_patch.games, on_patch.kda_games), (3, 2));
        // (12 + 6) / max(1, 2) = 9, the same aggregate the champion summary uses.
        assert_eq!(on_patch.kda, Some(9.0));
    }

    #[test]
    fn only_rows_of_the_confirmed_own_account_count() {
        let mut stranger = game(1, 64, Some("16.24.1.1"), Some(true));
        stranger.puuid = Some("someone-else");
        let mut nameless = game(2, 64, Some("16.24.1.1"), Some(true));
        nameless.puuid = None;
        let rows = [
            row(stranger),
            row(nameless),
            row(game(3, 64, Some("16.24.1.1"), Some(false))),
        ];
        let impact = derive(&rows, "me", patch("16.24"));
        assert_eq!((impact.window_games, impact.foreign_rows), (1, 2));
        assert_eq!(impact.overall.on_patch.wins, 0);
        // Without a confirmed account nothing is attributed at all.
        let none = derive(&rows, "", patch("16.24"));
        assert_eq!((none.window_games, none.foreign_rows), (0, 3));
        assert!(none.champions.is_empty());
    }

    #[test]
    fn a_game_listed_twice_counts_once() {
        let rows = [
            row(game(7, 64, Some("16.24.1.1"), Some(true))),
            row(game(7, 64, Some("16.24.1.1"), Some(true))),
        ];
        assert_eq!(
            derive(&rows, "me", patch("16.24")).overall.on_patch.games,
            1
        );
    }

    #[test]
    fn only_distinct_own_games_count_and_unknown_teams_never_supply_opponents() {
        let rows = HistoryRow::from_values(&[
            json!({"gameId":1,"puuid":"me","queueId":420,"gameVersion":"16.24.1","opponentChampionIds":[9,9,0],"items":[10,10,-1]}),
            json!({"gameId":1,"puuid":"me","queueId":420,"gameVersion":"16.24.1","opponentChampionIds":[9],"items":[10]}),
            json!({"gameId":2,"puuid":"other","queueId":420,"gameVersion":"16.24.1","opponentChampionIds":[9]}),
            json!({"gameId":3,"puuid":"me","queueId":450,"gameVersion":"16.24.1","opponentChampionIds":[9,5],"items":[10]}),
            json!({"gameId":4,"puuid":"me","queueId":420,"gameVersion":"16.24.1"}),
            json!({"puuid":"me","queueId":420,"gameVersion":"16.24.1","opponentChampionIds":[5]}),
            json!({"gameId":5,"puuid":"me","queueId":1700,"gameVersion":"16.24.1","opponentChampionIds":[5]}),
            json!({"gameId":6,"puuid":"me","queueId":420,"gameVersion":"16.24.1","gameMode":"ARAM","opponentChampionIds":[5]}),
        ]);
        let impact = derive(&rows, "me", patch("16.24"));
        assert_eq!(impact.window_games, 2);
        assert_eq!(impact.items[&10].on_patch, 1);
        assert!(!impact.opponents.contains_key(&5));
        assert_eq!(impact.opponents[&9].on_patch, 1);
        assert_eq!(impact.opponents[&9].known_for_patch(), 1);
    }

    #[test]
    fn random_modes_leave_every_patch_metric_and_evidence_bucket_unchanged() {
        let mut games = vec![
            json!({"gameId":1,"puuid":"me","queueId":420,"gameVersion":"16.23.1","win":false,"championId":64}),
            json!({"gameId":2,"puuid":"me","queueId":420,"gameVersion":"16.24.1","win":true,"championId":64}),
        ];
        let score = |games: &[_]| derive(&HistoryRow::from_values(games), "me", patch("16.24"));
        let baseline = score(&games);
        assert_eq!(baseline.overall.delta.win_rate, Some(1.0));
        for (queue, mode) in [
            (Some(450), ""),
            (Some(720), "CLASSIC"),
            (Some(2400), "ARAM"),
            (Some(3270), ""),
            (Some(1700), ""),
            (Some(1710), "CHERRY"),
            (Some(1740), ""),
            (None, " aram "),
            (None, "KIWI"),
            (None, "MAYHEM"),
            (None, "CHERRY"),
            (None, "ARAM_MAYHEM"),
            (Some(9999), "ARENA"),
            (Some(420), "ARAM"),
        ] {
            for version in [Some("16.23.1"), Some("16.24.1"), Some("16.25.1"), None] {
                games.push(
                    json!({"gameId":3,"puuid":"me","queueId":queue,"gameMode":mode,
                    "championId":17,"items":[10],"opponentChampionIds":[9],"gameVersion":version,
                    "win":false,"kills":20,"deaths":1,"assists":9}),
                );
                assert_eq!(score(&games), baseline, "{queue:?} {mode} {version:?}");
                assert_eq!(score(&games[2..]).window_games, 0);
                games.pop();
            }
        }
    }

    #[test]
    fn evidence_keeps_later_and_unknown_games_out_of_patch_relevance() {
        let rows = HistoryRow::from_values(&[
            json!({"gameId":1,"puuid":"me","queueId":420,"gameVersion":"16.23.1","opponentChampionIds":[9],"items":[10]}),
            json!({"gameId":2,"puuid":"me","queueId":420,"gameVersion":"16.24.1","opponentChampionIds":[9],"items":[10]}),
            json!({"gameId":3,"puuid":"me","queueId":420,"gameVersion":"16.25.1","opponentChampionIds":[9],"items":[10]}),
            json!({"gameId":4,"puuid":"me","queueId":420,"opponentChampionIds":[9],"items":[10]}),
        ]);
        let impact = derive(&rows, "me", patch("16.24"));
        assert_eq!(impact.opponents[&9].known_for_patch(), 2);
        assert_eq!(impact.opponents[&9].after, 1);
        assert_eq!(impact.opponents[&9].unknown, 1);
        assert_eq!(impact.items[&10].known_for_patch(), 2);
    }

    #[test]
    fn queue_deltas_never_borrow_a_result_from_another_queue_or_unknown_version() {
        let rows = HistoryRow::from_values(&[
            json!({"gameId":1,"puuid":"me","queueId":420,"gameVersion":"16.23.1","win":false}),
            json!({"gameId":2,"puuid":"me","queueId":440,"gameVersion":"16.24.1","win":true}),
            json!({"gameId":3,"puuid":"me","queueId":420,"win":true}),
            json!({"gameId":4,"puuid":"me","queueId":420,"gameMode":"ARAM","gameVersion":"16.24.1","win":true}),
            json!({"gameId":5,"puuid":"me","queueId":9999,"gameVersion":"16.24.1","win":true}),
        ]);
        let impact = derive(&rows, "me", patch("16.24"));
        assert_eq!(impact.queues.len(), 2);
        assert_eq!(impact.queues[&420].unknown.games, 1);
        assert_eq!(impact.queues[&420].before.win_rate, Some(0.0));
        assert_eq!(impact.queues[&420].delta.win_rate, None);
        assert_eq!(impact.queues[&440].delta.win_rate, None);
    }

    #[test]
    fn the_window_is_capped_at_the_rows_the_profile_requests() {
        let rows: Vec<HistoryRow> = (1..=WINDOW_ROWS as i64 + 5)
            .map(|id| row(game(id, 64, Some("16.24.1.1"), Some(true))))
            .collect();
        let impact = derive(&rows, "me", patch("16.24"));
        assert_eq!(impact.window_games, WINDOW_ROWS as i64);
    }

    #[test]
    fn champions_are_ordered_by_games_then_id_and_a_row_without_champion_stays_in_overall() {
        let mut no_champion = game(9, 0, Some("16.24.1.1"), Some(true));
        no_champion.champion = None;
        let rows = [
            row(game(1, 222, Some("16.24.1.1"), Some(true))),
            row(game(2, 64, Some("16.24.1.1"), Some(true))),
            row(game(3, 17, Some("16.24.1.1"), Some(true))),
            row(game(4, 17, Some("16.24.1.1"), Some(false))),
            row(no_champion),
        ];
        let impact = derive(&rows, "me", patch("16.24"));
        let order: Vec<i64> = impact.champions.iter().map(|c| c.champion_id).collect();
        assert_eq!(order, [17, 64, 222]);
        assert_eq!(impact.overall.games(), 5);
        assert_eq!(impact.window_games, 5);
    }

    #[test]
    fn the_game_version_of_a_row_round_trips_and_a_missing_key_stays_missing() {
        let with: HistoryRow =
            serde_json::from_value(json!({"gameId": 1, "gameVersion": "16.24.1.1"})).unwrap();
        assert_eq!(with.game_version.as_str(), Some("16.24.1.1"));
        assert_eq!(
            serde_json::to_value(&with).unwrap()["gameVersion"],
            "16.24.1.1"
        );
        let old: HistoryRow = serde_json::from_value(json!({"gameId": 1})).unwrap();
        assert_eq!(old.game_version.as_str(), None);
        assert!(serde_json::to_value(&old)
            .unwrap()
            .get("gameVersion")
            .is_none());
    }
}
