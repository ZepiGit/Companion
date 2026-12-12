//! The rank cards of the overview and the season stripe of the hero
//! (`rankCard`, `seasonRankStripe`, ui/profile-view.js:1737 and :2309).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::format::js_number_string;
use crate::profile::{profile_number, stats_winrate, LpPoint};
use crate::profile_overview::js_trim;
use crate::profile_overview::lenient;
use crate::profile_overview::lp_chart::{lp_sparkline, LpSparkline};

/// One ranked queue entry of a profile (`ranked.solo`, `ranked.flex`), as
/// `ranked_queue` in profile_parser.rs emits it: unknown fields are omitted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedEntry {
    #[serde(
        default,
        deserialize_with = "lenient::opt_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub tier: Option<String>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub division: Option<String>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_number",
        serialize_with = "lenient::serialize_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub lp: Option<f64>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_number",
        serialize_with = "lenient::serialize_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub wins: Option<f64>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_number",
        serialize_with = "lenient::serialize_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub losses: Option<f64>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub prev_season_end_tier: Option<String>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub prev_season_end_division: Option<String>,
}

/// Only these tiers have their own emblem images (Contract V10); the tier text
/// carries the information for the others.
const RANK_EMBLEM_TIERS: [&str; 7] = [
    "GOLD",
    "PLATINUM",
    "EMERALD",
    "DIAMOND",
    "MASTER",
    "GRANDMASTER",
    "CHALLENGER",
];

/// `rankTierIconUrl` (ui/profile-view.js:1730).
pub fn rank_tier_icon_url(tier: &str) -> Option<String> {
    let upper = tier.to_uppercase();
    RANK_EMBLEM_TIERS
        .contains(&upper.as_str())
        .then(|| format!("assets/ranks/{}.svg", upper.to_lowercase()))
}

/// The emblem image of a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankEmblem {
    pub src: String,
    pub title: String,
}

/// The tier line of a ranked card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankTier {
    /// The upper-cased tier: `GOLD`.
    pub code: String,
    /// The division with its leading space; empty for Master and above.
    pub division: String,
}

impl RankTier {
    /// `rank-tier t-GOLD`.
    pub fn class_attr(&self) -> String {
        format!("rank-tier t-{}", self.code)
    }

    /// The translation key of the tier name.
    pub fn key(&self) -> String {
        format!("profile.tier.{}", self.code)
    }
}

/// One rank card: emblem, queue, tier, LP and record, with the LP history
/// below. A missing entry is "unranked" without a history.
#[derive(Debug, Clone, PartialEq)]
pub struct RankCardModel {
    pub unranked: bool,
    pub emblem: Option<RankEmblem>,
    pub tier: Option<RankTier>,
    /// Only a finite number counts as LP.
    pub lp: Option<f64>,
    pub wins: Option<f64>,
    pub losses: Option<f64>,
    pub winrate: Option<i64>,
    pub spark: Option<LpSparkline>,
}

fn count_text(count: Option<f64>) -> String {
    count.map_or_else(|| "\u{2013}".to_owned(), js_number_string)
}

impl RankCardModel {
    /// `rank-card`, plus `unranked` for an empty queue.
    pub fn card_class(&self) -> &'static str {
        if self.unranked {
            "rank-card unranked"
        } else {
            "rank-card"
        }
    }

    /// The translated tier name with the division: `Gold I`.
    pub fn tier_text(&self, t: &dyn Fn(&str) -> String) -> String {
        self.tier
            .as_ref()
            .map(|tier| format!("{}{}", t(&tier.key()), tier.division))
            .unwrap_or_default()
    }

    /// `73 LP`; `– LP` while the LCU reports no LP.
    pub fn lp_text(&self) -> String {
        format!("{} LP", count_text(self.lp))
    }

    pub fn wins_text(&self, t: &dyn Fn(&str) -> String) -> String {
        format!("{}{}", count_text(self.wins), t("profile.wins"))
    }

    pub fn losses_text(&self, t: &dyn Fn(&str) -> String) -> String {
        format!("{}{}", count_text(self.losses), t("profile.losses"))
    }

    /// `51% win rate`, only with a complete record.
    pub fn winrate_text(&self, t: &dyn Fn(&str) -> String) -> Option<String> {
        self.winrate
            .map(|wr| format!("{wr}% {}", t("profile.winrate")))
    }
}

/// `rankCard`: the model of one queue entry with its LP series.
pub fn rank_card(entry: Option<&RankedEntry>, history: Option<&[LpPoint]>) -> RankCardModel {
    let ranked = entry.and_then(|entry| {
        entry
            .tier
            .as_deref()
            .filter(|tier| !tier.is_empty())
            .map(|tier| (entry, tier))
    });
    let Some((entry, raw_tier)) = ranked else {
        return RankCardModel {
            unranked: true,
            emblem: None,
            tier: None,
            lp: None,
            wins: None,
            losses: None,
            winrate: None,
            spark: None,
        };
    };
    let code = raw_tier.to_uppercase();
    let apex = TIER_ORDER
        .iter()
        .position(|known| *known == code)
        .is_some_and(|index| index >= 7);
    let division = match entry.division.as_deref() {
        Some(division) if !apex && !division.is_empty() => format!(" {division}"),
        _ => String::new(),
    };
    let wins = entry.wins.and_then(profile_number);
    let losses = entry.losses.and_then(profile_number);
    let total = wins.zip(losses).map(|(wins, losses)| wins + losses);
    RankCardModel {
        unranked: false,
        emblem: rank_tier_icon_url(raw_tier).map(|src| RankEmblem {
            src,
            title: format!("{raw_tier}-Rangabzeichen"),
        }),
        tier: Some(RankTier { code, division }),
        lp: entry.lp.filter(|lp| lp.is_finite()),
        wins,
        losses,
        winrate: stats_winrate(wins, total),
        spark: history.and_then(lp_sparkline),
    }
}

/// One season row of `get_season_ranks` (game_watcher.rs `parse_season_ranks`,
/// season_archive.rs `to_rows`): the current rank, the previous season's end
/// and every earlier placement.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonRank {
    #[serde(default, deserialize_with = "lenient::text")]
    pub queue: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub season: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub tier: String,
    #[serde(
        default,
        deserialize_with = "lenient::opt_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub division: Option<String>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_number",
        serialize_with = "lenient::serialize_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub lp: Option<f64>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_number",
        serialize_with = "lenient::serialize_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub wins: Option<f64>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_number",
        serialize_with = "lenient::serialize_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub losses: Option<f64>,
    #[serde(default, deserialize_with = "lenient::flag")]
    pub current: bool,
    #[serde(
        default,
        deserialize_with = "lenient::opt_number",
        serialize_with = "lenient::serialize_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub split: Option<f64>,
    #[serde(
        default,
        deserialize_with = "lenient::opt_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub source: Option<String>,
}

impl SeasonRank {
    /// The rows of a `get_season_ranks` answer: an array whose unreadable
    /// entries are skipped; anything but an array is no data.
    pub fn parse_rows(value: &Value) -> Vec<Self> {
        value
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter(|row| row.is_object())
                    .filter_map(|row| serde::Deserialize::deserialize(row).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The `row?.season` guard of `renderProfile`: only rows that name a
    /// season replace what the profile already shows.
    pub fn names_a_season(&self) -> bool {
        !self.season.is_empty()
    }

    /// `Number(row.season)` as a whole year, else unknown.
    fn year(&self) -> Option<i32> {
        let parsed = js_trim(&self.season).parse::<f64>().ok()?;
        (parsed.fract() == 0.0 && parsed.abs() < f64::from(i32::MAX)).then_some(parsed as i32)
    }
}

const TIER_ORDER: [&str; 10] = [
    "IRON",
    "BRONZE",
    "SILVER",
    "GOLD",
    "PLATINUM",
    "EMERALD",
    "DIAMOND",
    "MASTER",
    "GRANDMASTER",
    "CHALLENGER",
];

/// `divisions[row.division] || 0`: I is the best of the four.
fn division_strength(division: Option<&str>) -> i32 {
    match division {
        Some("I" | "1") => 4,
        Some("II" | "2") => 3,
        Some("III" | "3") => 2,
        Some("IV" | "4") => 1,
        _ => 0,
    }
}

/// `strength(row)`: tier index (-1 for an unknown tier) and division rank.
fn strength(row: &SeasonRank) -> (i32, i32) {
    let tier = TIER_ORDER
        .iter()
        .position(|name| *name == row.tier.to_uppercase())
        .map_or(-1, |index| index as i32);
    (tier, division_strength(row.division.as_deref()))
}

/// The queue a stripe badge shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonQueue {
    Solo,
    Flex,
}

impl SeasonQueue {
    /// The translation key of the short queue label.
    pub fn key(self) -> &'static str {
        match self {
            Self::Solo => "profile.solo",
            Self::Flex => "profile.flex",
        }
    }
}

/// One badge of the hero stripe: the best finished rank of a past year.
#[derive(Debug, Clone, PartialEq)]
pub struct SeasonBadge {
    pub year: i32,
    pub queue: SeasonQueue,
    /// The upper-cased tier.
    pub tier: String,
    /// `GOLD I`: the tier with the raw division.
    pub rank: String,
    pub emblem: Option<String>,
}

impl SeasonBadge {
    /// `2025 · Solo/Duo · GOLD I`: the accessible name and the tooltip.
    pub fn label(&self, t: &dyn Fn(&str) -> String) -> String {
        format!(
            "{} \u{b7} {} \u{b7} {}",
            self.year,
            t(self.queue.key()),
            self.rank
        )
    }
}

fn known_lp(row: &SeasonRank) -> Option<f64> {
    row.lp.filter(|lp| lp.is_finite())
}

/// `seasonRankStripe`: per finished calendar year the highest rank reached in
/// any queue (`current_year` itself and the running season never count).
/// Unknown LP is not zero and does not decide a tie. Newest year first.
pub fn season_stripe(rows: &[SeasonRank], current_year: i32) -> Vec<SeasonBadge> {
    let mut by_year: Vec<(i32, &SeasonRank)> = Vec::new();
    for row in rows {
        let Some(year) = row.year() else { continue };
        let queue_known = row.queue == "solo" || row.queue == "flex";
        if year < 2011 || year >= current_year || row.current || !queue_known || strength(row).0 < 0
        {
            continue;
        }
        match by_year.iter().position(|(known, _)| *known == year) {
            None => by_year.push((year, row)),
            Some(index) => {
                let (a, b) = (strength(row), strength(by_year[index].1));
                let better = a.0 > b.0
                    || (a.0 == b.0
                        && (a.1 > b.1
                            || (a.1 == b.1
                                && matches!(
                                    (known_lp(row), known_lp(by_year[index].1)),
                                    (Some(new), Some(old)) if new > old
                                ))));
                if better {
                    by_year[index].1 = row;
                }
            }
        }
    }
    by_year.sort_by_key(|(year, _)| std::cmp::Reverse(*year));
    by_year
        .into_iter()
        .map(|(year, row)| {
            let tier = row.tier.to_uppercase();
            let rank = match row.division.as_deref() {
                Some(division) if !division.is_empty() => format!("{tier} {division}"),
                _ => tier.clone(),
            };
            SeasonBadge {
                year,
                queue: if row.queue == "flex" {
                    SeasonQueue::Flex
                } else {
                    SeasonQueue::Solo
                },
                emblem: rank_tier_icon_url(&tier),
                tier,
                rank,
            }
        })
        .collect()
}
