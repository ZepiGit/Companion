//! Pure model of the left column of the Champs tab (ui/main.js): champion
//! autocomplete, quick pick, the tier list window and the Mayhem hub, plus the
//! source binding of ui/augment-selection.js.

use std::cmp::Ordering;
use std::collections::HashSet;

use crate::context::normalize;
use crate::shell::Mode;

/// A champion as the pickers see it: id and display name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChampRef {
    pub id: i64,
    pub name: String,
}

/// The primary collation key of one character: a class that orders the
/// character groups and a weight inside the class.
fn collation_key(c: char) -> (u8, u32) {
    // CLDR root order of the punctuation that occurs in champion names and
    // search strings; everything unlisted sorts behind it by code point.
    const PUNCTUATION: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    if c.is_whitespace() {
        return (0, 0);
    }
    if let Some(position) = PUNCTUATION.find(c) {
        return (1, position as u32);
    }
    if let Some(digit) = c.to_digit(10) {
        return (3, digit);
    }
    if c.is_alphabetic() {
        let base = strip_accent(c).to_lowercase().next().unwrap_or(c);
        // Latin letters come before every other script, by their base letter.
        return if base.is_ascii_lowercase() {
            (4, base as u32)
        } else {
            (5, base as u32)
        };
    }
    (2, c as u32)
}

/// The base letter of the Latin-1 and Latin Extended-A letters that champion
/// names and their translations carry. The accent only matters at the second
/// collation level.
fn strip_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => 'A',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => 'C',
        'ď' | 'đ' => 'd',
        'Ď' | 'Đ' => 'D',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => 'E',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => 'G',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' => 'I',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => 'N',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => 'O',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'Ś' | 'Ŝ' | 'Ş' | 'Š' => 'S',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => 'U',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'Ý' | 'Ÿ' | 'Ŷ' => 'Y',
        'ź' | 'ż' | 'ž' => 'z',
        'Ź' | 'Ż' | 'Ž' => 'Z',
        other => other,
    }
}

/// `String.prototype.localeCompare` as the sorted champion lists use it, for
/// the characters champion names are made of: a three level comparison like
/// ICU's root collation. Level one compares the base characters (space and
/// punctuation before digits before letters, case and accents ignored), level
/// two the accents (a plain letter before its accented form), level three the
/// case (lowercase before uppercase). Scripts the table does not know compare
/// by code point at level one.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    // Iterator comparison is the same lexicographic order as comparing the
    // collected key vectors, without allocating them per comparison.
    a.chars()
        .map(collation_key)
        .cmp(b.chars().map(collation_key))
        .then_with(|| {
            a.chars()
                .map(|c| u32::from(strip_accent(c) != c))
                .cmp(b.chars().map(|c| u32::from(strip_accent(c) != c)))
        })
        .then_with(|| {
            a.chars()
                .map(|c| u32::from(c.is_uppercase()))
                .cmp(b.chars().map(|c| u32::from(c.is_uppercase())))
        })
}

/// The order the WebView's own collation gives the champion names.
///
/// The JS sorts with `localeCompare` and no locale argument, so the order
/// follows the default locale of the WebView (`da-DK` ends the alphabet with
/// "Aa", `cs-CZ` puts "Ch" behind "H"). [`locale_compare`] is the root order
/// only. The app therefore lets the WebView sort the names of a catalog once
/// and hands the answer here; with a table the model sorts by rank, without one
/// (until the answer is in) by [`locale_compare`].
///
/// The order of two names does not depend on the roster they were sorted with,
/// so a table stays valid for every name it holds; a sort that meets a name it
/// does not hold falls back to the root order as a whole instead of mixing the
/// two orders. The sequence number keeps an answer for an older catalog from
/// replacing the table of a newer one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NameRanks {
    seq: crate::sequence::LoadSequence,
    /// The names the pending request asked about, sorted for the comparison
    /// with the answer.
    asked: Vec<String>,
    ranks: std::collections::HashMap<String, usize>,
}

impl NameRanks {
    /// Starts the sort of a catalog's names and retires every answer still on
    /// its way. The table that is already there stays: it remains right for
    /// the names it holds.
    pub fn request(&mut self, names: &[String]) -> u64 {
        self.asked = names.to_vec();
        self.asked.sort();
        self.seq.begin()
    }

    /// Applies the sorted names the WebView answered with. An answer of an
    /// older request, and one that is not the asked names in some order, is
    /// dropped (`false`) and leaves the table as it is.
    pub fn apply(&mut self, seq: u64, order: Vec<String>) -> bool {
        if !self.seq.is_current(seq) {
            return false;
        }
        let mut answered = order.clone();
        answered.sort();
        if answered != self.asked {
            return false;
        }
        self.ranks.clear();
        for (rank, name) in order.into_iter().enumerate() {
            self.ranks.entry(name).or_insert(rank);
        }
        true
    }

    /// The position of a name in the WebView's order.
    pub fn rank(&self, name: &str) -> Option<usize> {
        self.ranks.get(name).copied()
    }

    /// Whether the table holds every one of `champs`.
    fn covers(&self, champs: &[&ChampRef]) -> bool {
        champs
            .iter()
            .all(|champ| self.ranks.contains_key(&champ.name))
    }
}

/// `localeCompare` over champion names: by the WebView's rank when the table
/// holds all of them, otherwise by the root order. The sort is stable, like
/// the one of `Array.prototype.sort`.
fn sort_by_name(champs: &mut [&ChampRef], ranks: Option<&NameRanks>) {
    match ranks.filter(|ranks| ranks.covers(champs)) {
        Some(ranks) => champs.sort_by_key(|champ| ranks.rank(&champ.name).unwrap_or(usize::MAX)),
        None => champs.sort_by(|a, b| locale_compare(&a.name, &b.name)),
    }
}

/// `filterChamps` (ui/main.js): names that start with the normalized query
/// before names that contain it, each group sorted by name, cut at `limit`.
/// An empty query gives no list — the quick pick takes over there.
pub fn filter_champs(
    champs: &[ChampRef],
    query: &str,
    limit: usize,
    ranks: Option<&NameRanks>,
) -> Vec<ChampRef> {
    let query = normalize(query);
    if query.is_empty() {
        return Vec::new();
    }
    let mut starts: Vec<&ChampRef> = Vec::new();
    let mut contains: Vec<&ChampRef> = Vec::new();
    for champ in champs {
        let name = normalize(&champ.name);
        if name.starts_with(&query) {
            starts.push(champ);
        } else if name.contains(&query) {
            contains.push(champ);
        }
    }
    sort_by_name(&mut starts, ranks);
    sort_by_name(&mut contains, ranks);
    starts
        .into_iter()
        .chain(contains)
        .take(limit)
        .cloned()
        .collect()
}

/// `champByName` (ui/main.js): the exact name under the normalized key, else
/// the shortest partial match (the first one on equal length). `champs` must
/// be in ascending id order, the iteration order of `LolData.champs`.
pub fn champ_by_name(champs: &[ChampRef], input: &str) -> Option<ChampRef> {
    let wanted = normalize(input);
    if wanted.is_empty() {
        return None;
    }
    if let Some(exact) = champs.iter().find(|champ| normalize(&champ.name) == wanted) {
        return Some(exact.clone());
    }
    let mut best: Option<(&ChampRef, usize)> = None;
    for champ in champs {
        let name = normalize(&champ.name);
        if name.contains(&wanted)
            && best.is_none_or(|(_, length)| crate::js_value::utf16_len(&name) < length)
        {
            best = Some((champ, crate::js_value::utf16_len(&name)));
        }
    }
    best.map(|(champ, _)| champ.clone())
}

/// What `get_profile` contributes to the quick pick: the champion of every
/// recent match and the mastery rows (`championId`, `points`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileUsage {
    pub match_champions: Vec<i64>,
    pub mastery: Vec<(i64, f64)>,
}

/// Compact tiles of the quick pick at most.
const QUICK_PICK_LIMIT: usize = 8;
/// Most played champions of the recent matches that make it into the tiles.
const QUICK_PICK_MOST_PLAYED: usize = 4;

/// `quickPickChampIds`: favorites first, then the last pick, then the most
/// played champions of the recent matches, filled up with the highest mastery
/// points; unknown and repeated champions drop out, the list stops at eight.
/// The most-played cut happens before the known/repeat filter, like the JS.
pub fn quick_pick_ids(
    known: &dyn Fn(i64) -> bool,
    favorites: &[i64],
    last: Option<i64>,
    profile: Option<&ProfileUsage>,
) -> Vec<i64> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut push = |id: i64| {
        if id != 0 && !seen.contains(&id) && known(id) {
            seen.insert(id);
            out.push(id);
        }
    };
    favorites.iter().copied().for_each(&mut push);
    if let Some(last) = last {
        push(last);
    }
    if let Some(profile) = profile {
        // Match counts keep first-seen order; the descending sort is stable,
        // so equal counts stay in that order.
        let mut counts: Vec<(i64, u32)> = Vec::new();
        for &id in profile.match_champions.iter().filter(|id| **id != 0) {
            match counts.iter_mut().find(|(seen_id, _)| *seen_id == id) {
                Some((_, count)) => *count += 1,
                None => counts.push((id, 1)),
            }
        }
        counts.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        counts
            .iter()
            .take(QUICK_PICK_MOST_PLAYED)
            .for_each(|(id, _)| push(*id));
        let mut mastery = profile.mastery.clone();
        mastery.sort_by(|a, b| b.1.total_cmp(&a.1));
        mastery.iter().for_each(|(id, _)| push(*id));
    }
    out.truncate(QUICK_PICK_LIMIT);
    out
}

/// `renderQpAll`: every champion by name, the favorites first.
pub fn quick_pick_all_ids(
    champs: &[ChampRef],
    favorites: &[i64],
    ranks: Option<&NameRanks>,
) -> Vec<i64> {
    // Name order first, then a stable partition: the favorites keep it.
    let mut all: Vec<&ChampRef> = champs.iter().collect();
    sort_by_name(&mut all, ranks);
    all.sort_by_key(|champ| !favorites.contains(&champ.id));
    all.into_iter().map(|champ| champ.id).collect()
}

/// `recTier()`: the stored rank filter, Emerald+ when nothing (or an empty
/// string) is stored.
pub fn rec_tier(stored: Option<&str>) -> String {
    stored
        .filter(|value| !value.is_empty())
        .unwrap_or("emerald")
        .to_owned()
}

/// `recRegion()`: the stored region filter, `GLOBAL` by default.
pub fn rec_region(stored: Option<&str>) -> String {
    stored
        .filter(|value| !value.is_empty())
        .unwrap_or("GLOBAL")
        .to_owned()
}

/// One entry of the rank dropdown. The labels are English in every language
/// on purpose; only "all ranks" goes through i18n.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankOption {
    pub value: &'static str,
    /// `None` is the i18n label `champions.tier.all`.
    pub label: Option<&'static str>,
}

pub const RANK_OPTIONS: [RankOption; 8] = [
    RankOption {
        value: "gold",
        label: Some("Gold+"),
    },
    RankOption {
        value: "platinum",
        label: Some("Platinum+"),
    },
    RankOption {
        value: "emerald",
        label: Some("Emerald+"),
    },
    RankOption {
        value: "diamond",
        label: Some("Diamond+"),
    },
    RankOption {
        value: "master",
        label: Some("Master+"),
    },
    RankOption {
        value: "grandmaster",
        label: Some("Grandmaster"),
    },
    RankOption {
        value: "challenger",
        label: Some("Challenger"),
    },
    RankOption {
        value: "all",
        label: None,
    },
];

/// `optOf`: the option of a stored value, the first one for an unknown value.
pub fn rank_option(value: &str) -> &'static RankOption {
    RANK_OPTIONS
        .iter()
        .find(|option| option.value == value)
        .unwrap_or(&RANK_OPTIONS[0])
}

/// The text of a position tab: an i18n key, or a fixed label for the two mode
/// tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PosText {
    Key(&'static str),
    Fixed(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PosTab {
    pub pos: &'static str,
    pub text: PosText,
    /// The ARAM and Arena tabs carry `.mode` and a title.
    pub mode_tab: bool,
}

/// The position tabs of `#pos-tabs` in DOM order.
pub const POS_TABS: [PosTab; 8] = [
    PosTab {
        pos: "AUTO",
        text: PosText::Key("pos.auto"),
        mode_tab: false,
    },
    PosTab {
        pos: "TOP",
        text: PosText::Key("pos.top"),
        mode_tab: false,
    },
    PosTab {
        pos: "JUNGLE",
        text: PosText::Key("pos.jungle"),
        mode_tab: false,
    },
    PosTab {
        pos: "MID",
        text: PosText::Key("pos.mid"),
        mode_tab: false,
    },
    PosTab {
        pos: "ADC",
        text: PosText::Key("pos.adc"),
        mode_tab: false,
    },
    PosTab {
        pos: "SUPPORT",
        text: PosText::Key("pos.sup"),
        mode_tab: false,
    },
    PosTab {
        pos: "ARAM",
        text: PosText::Fixed("ARAM"),
        mode_tab: true,
    },
    PosTab {
        pos: "ARENA",
        text: PosText::Fixed("Arena"),
        mode_tab: true,
    },
];

/// The scope the mode chip drives (`window.onAppModeChange`): a mode switch
/// moves `recPos` to the mode's own scope, and the way back to Rift resets an
/// alternate scope to AUTO. `None` leaves the scope as it is.
pub fn pos_after_mode_change(mode: Mode, rec_pos: &str) -> Option<&'static str> {
    let wanted = match mode {
        Mode::Arena => "ARENA",
        Mode::Aram => "ARAM",
        Mode::Mayhem => "MAYHEM",
        Mode::Rift => {
            return matches!(rec_pos, "ARAM" | "ARENA" | "MAYHEM").then_some("AUTO");
        }
    };
    (rec_pos != wanted).then_some(wanted)
}

/// The queues of the tier list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TierQueue {
    Sr,
    Aram,
    Mayhem,
    Arena,
}

impl TierQueue {
    pub const ALL: [TierQueue; 4] = [Self::Sr, Self::Aram, Self::Mayhem, Self::Arena];

    /// The wire value of `fetch_tier_list` (`queue`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sr => "SR",
            Self::Aram => "ARAM",
            Self::Mayhem => "MAYHEM",
            Self::Arena => "ARENA",
        }
    }

    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|queue| queue.as_str() == value)
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Sr => "tiers.queue.sr",
            Self::Aram => "tiers.queue.aram",
            Self::Mayhem => "tiers.queue.mayhem",
            Self::Arena => "tiers.queue.arena",
        }
    }

    /// `renderChampionOverview`: the queue follows every mode, including the
    /// dedicated MAYHEM source used by the champion statistics table.
    pub fn for_mode(mode: Mode) -> Option<Self> {
        match mode {
            Mode::Rift => Some(Self::Sr),
            Mode::Aram => Some(Self::Aram),
            Mode::Mayhem => Some(Self::Mayhem),
            Mode::Arena => Some(Self::Arena),
        }
    }
}

/// The role filter of the tier list; only Summoner's Rift has roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TierRole {
    All,
    Top,
    Jungle,
    Mid,
    Adc,
    Support,
}

impl TierRole {
    pub const ALL: [TierRole; 6] = [
        Self::All,
        Self::Top,
        Self::Jungle,
        Self::Mid,
        Self::Adc,
        Self::Support,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Top => "TOP",
            Self::Jungle => "JUNGLE",
            Self::Mid => "MID",
            Self::Adc => "ADC",
            Self::Support => "SUPPORT",
        }
    }

    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.as_str() == value)
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::All => "tiers.role.all",
            Self::Top => "tiers.role.top",
            Self::Jungle => "tiers.role.jungle",
            Self::Mid => "tiers.role.mid",
            Self::Adc => "tiers.role.adc",
            Self::Support => "tiers.role.support",
        }
    }
}

/// `tierRoleDisabled`: the role row is only live for Summoner's Rift.
pub fn tier_role_disabled(queue: TierQueue) -> bool {
    queue != TierQueue::Sr
}

/// The request of `fetch_tier_list` and the identity of its cache entry
/// (`tierListSelection`). The backend resolves the source from these four
/// values, so nothing else travels with the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierSelection {
    pub queue: TierQueue,
    /// `ALL` outside Summoner's Rift, whatever the role row holds.
    pub role: String,
    pub tier: String,
    pub region: String,
}

impl TierSelection {
    pub fn new(
        queue: TierQueue,
        role: TierRole,
        stored_tier: Option<&str>,
        stored_region: Option<&str>,
    ) -> Self {
        let role = if tier_role_disabled(queue) {
            TierRole::All.as_str()
        } else {
            role.as_str()
        };
        Self {
            queue,
            role: role.to_owned(),
            tier: if queue == TierQueue::Sr {
                rec_tier(stored_tier)
            } else {
                "all".to_owned()
            },
            region: if queue == TierQueue::Sr {
                rec_region(stored_region)
            } else {
                "GLOBAL".to_owned()
            },
        }
    }

    /// The cache key of `loadTierList`.
    pub fn cache_key(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.queue.as_str(),
            self.role,
            self.tier,
            self.region
        )
    }
}

/// One champion row of the tier list payload.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TierRow {
    pub champion_id: i64,
    pub position: Option<String>,
    pub rank: Option<i64>,
    pub tier: Option<String>,
    pub games: Option<i64>,
    pub win_rate: Option<f64>,
    pub pick_rate: Option<f64>,
    pub ban_rate: Option<f64>,
    pub lane_win_rate: Option<f64>,
    pub win_rate_change: Option<f64>,
    pub avg_placement: Option<f64>,
    pub first_place_rate: Option<f64>,
    pub top4_rate: Option<f64>,
    pub appearances: Option<i64>,
}

/// One displayed row: the tier letter, the name and the two rates as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierRowView {
    pub champion_id: i64,
    pub position: String,
    pub rank: String,
    /// Upper case; empty for an unrated champion.
    pub tier: String,
    pub name: String,
    pub games: String,
    pub win_rate: String,
    pub pick_rate: String,
    pub ban_rate: String,
    pub lane_win_rate: String,
    pub win_rate_change: String,
    pub avg_placement: String,
    pub first_place_rate: String,
    pub top4_rate: String,
    pub appearances: String,
}

/// Rows shown before the toggle expands the list.
pub const TIER_COLLAPSED_ROWS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TierSort {
    Original,
    Rank,
    Position,
    Tier,
    WinRate,
    PickRate,
    BanRate,
    LaneWinRate,
    WinRateChange,
    Games,
    AvgPlacement,
    FirstPlaceRate,
    Top4Rate,
    Appearances,
}

/// Sorts rows stably, keeping missing values after real values in either direction.
/// `best_first` follows the mode's natural meaning: lower rank/placement and
/// higher rates/games come first.
pub fn sort_tier_rows(rows: &mut [TierRow], sort: TierSort, best_first: bool) {
    if sort == TierSort::Original {
        return;
    }
    rows.sort_by(|a, b| compare_tier_rows(a, b, sort, best_first));
}

fn compare_tier_rows(a: &TierRow, b: &TierRow, sort: TierSort, best_first: bool) -> Ordering {
    let order = match sort {
        TierSort::Original => Ordering::Equal,
        TierSort::Rank => a.rank.cmp(&b.rank),
        TierSort::Position => a.position.cmp(&b.position),
        TierSort::Tier => tier_order(a.tier.as_deref()).cmp(&tier_order(b.tier.as_deref())),
        TierSort::WinRate => a
            .win_rate
            .zip(b.win_rate)
            .map_or(Ordering::Equal, |(a, b)| b.total_cmp(&a)),
        TierSort::PickRate => a
            .pick_rate
            .zip(b.pick_rate)
            .map_or(Ordering::Equal, |(a, b)| b.total_cmp(&a)),
        TierSort::BanRate => a
            .ban_rate
            .zip(b.ban_rate)
            .map_or(Ordering::Equal, |(a, b)| b.total_cmp(&a)),
        TierSort::LaneWinRate => a
            .lane_win_rate
            .zip(b.lane_win_rate)
            .map_or(Ordering::Equal, |(a, b)| b.total_cmp(&a)),
        TierSort::WinRateChange => a
            .win_rate_change
            .zip(b.win_rate_change)
            .map_or(Ordering::Equal, |(a, b)| b.total_cmp(&a)),
        TierSort::Games => b.games.cmp(&a.games),
        TierSort::AvgPlacement => a
            .avg_placement
            .zip(b.avg_placement)
            .map_or(Ordering::Equal, |(a, b)| a.total_cmp(&b)),
        TierSort::FirstPlaceRate => a
            .first_place_rate
            .zip(b.first_place_rate)
            .map_or(Ordering::Equal, |(a, b)| b.total_cmp(&a)),
        TierSort::Top4Rate => a
            .top4_rate
            .zip(b.top4_rate)
            .map_or(Ordering::Equal, |(a, b)| b.total_cmp(&a)),
        TierSort::Appearances => b.appearances.cmp(&a.appearances),
    };
    let a_missing = tier_sort_missing(a, sort);
    let b_missing = tier_sort_missing(b, sort);
    match (a_missing, b_missing) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ if best_first => order,
        _ => order.reverse(),
    }
}

fn tier_sort_missing(row: &TierRow, sort: TierSort) -> bool {
    match sort {
        TierSort::Original => false,
        TierSort::Rank => row.rank.is_none(),
        TierSort::Position => row.position.is_none(),
        TierSort::Tier => row.tier.as_deref().is_none(),
        TierSort::WinRate => row.win_rate.is_none(),
        TierSort::PickRate => row.pick_rate.is_none(),
        TierSort::BanRate => row.ban_rate.is_none(),
        TierSort::LaneWinRate => row.lane_win_rate.is_none(),
        TierSort::WinRateChange => row.win_rate_change.is_none(),
        TierSort::Games => row.games.is_none(),
        TierSort::AvgPlacement => row.avg_placement.is_none(),
        TierSort::FirstPlaceRate => row.first_place_rate.is_none(),
        TierSort::Top4Rate => row.top4_rate.is_none(),
        TierSort::Appearances => row.appearances.is_none(),
    }
}

fn tier_order(tier: Option<&str>) -> u8 {
    match tier.map(|value| value.to_ascii_uppercase()).as_deref() {
        Some("S") => 0,
        Some("A") => 1,
        Some("B") => 2,
        Some("C") => 3,
        Some("D") => 4,
        _ => 5,
    }
}

/// Apply the sample cutoff only to Champs, not to the draft's tier lookup.
/// A source that supplies only grades has no measured sample to compare.
pub fn qualify_tier_rows(rows: &mut Vec<TierRow>) {
    rows.retain(|row| row.games.is_none_or(|games| games >= 100));
    for (index, row) in rows.iter_mut().enumerate() {
        row.rank = Some(index as i64 + 1);
    }
}

/// The tier list window: the rows to draw and the size of the filtered list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierTable {
    pub rows: Vec<TierRowView>,
    /// Entries that passed the search, including those without a known name.
    pub total: usize,
}

impl TierTable {
    /// Whether the expand/collapse toggle exists.
    pub fn collapsible(&self) -> bool {
        self.total > TIER_COLLAPSED_ROWS
    }
}

fn rate_text(rate: Option<f64>) -> String {
    match rate.filter(|rate| rate.is_finite()) {
        Some(rate) => crate::format::pct(rate),
        None => "–".to_owned(),
    }
}

/// `renderTierList` without the markup: search by normalized name, the
/// backend order kept (S to D), a window of [`TIER_COLLAPSED_ROWS`] unless
/// expanded. The window cut comes before the unknown-champion skip, so a row
/// without a name still uses up a slot; with a search active, unknown
/// champions are filtered out before that.
pub fn tier_table(
    rows: &[TierRow],
    query: &str,
    name_of: &dyn Fn(i64) -> Option<String>,
    expanded: bool,
) -> TierTable {
    tier_table_sorted(
        rows,
        query,
        name_of,
        expanded,
        TierSort::Original,
        false,
        crate::i18n::Lang::En,
    )
}

pub fn tier_table_sorted(
    rows: &[TierRow],
    query: &str,
    name_of: &dyn Fn(i64) -> Option<String>,
    expanded: bool,
    sort: TierSort,
    best_first: bool,
    lang: crate::i18n::Lang,
) -> TierTable {
    let query = normalize(query);
    // Sort an index view instead of cloning every provider row. This matters
    // for the expanded table, where the provider can return hundreds of rows.
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if sort != TierSort::Original {
        order.sort_by(|&a, &b| compare_tier_rows(&rows[a], &rows[b], sort, best_first));
    }
    // With a search active the name is looked up here and kept for its view;
    // without one it is looked up only for the rows inside the window, as
    // before.
    let mut filtered: Vec<(&TierRow, Option<String>)> = Vec::new();
    for index in order {
        let row = &rows[index];
        let name = if query.is_empty() {
            None
        } else {
            name_of(row.champion_id)
        };
        if query.is_empty()
            || name
                .as_ref()
                .is_some_and(|name| normalize(name).contains(&query))
        {
            filtered.push((row, name));
        }
    }
    let window = if expanded || sort != TierSort::Original {
        filtered.len()
    } else {
        TIER_COLLAPSED_ROWS.min(filtered.len())
    };
    let views = filtered[..window]
        .iter()
        .filter_map(|(row, name)| {
            let name = match name {
                Some(name) => name.clone(),
                None => name_of(row.champion_id)?,
            };
            Some(TierRowView {
                champion_id: row.champion_id,
                position: row.position.clone().unwrap_or_default(),
                rank: row
                    .rank
                    .map_or_else(|| "–".to_owned(), |value| value.to_string()),
                tier: row.tier.clone().unwrap_or_default().to_uppercase(),
                name,
                games: row.games.map_or_else(
                    || "–".to_owned(),
                    |value| crate::builds_model::grouped_number(value, lang),
                ),
                win_rate: rate_text(row.win_rate),
                pick_rate: rate_text(row.pick_rate),
                ban_rate: rate_text(row.ban_rate),
                lane_win_rate: rate_text(row.lane_win_rate),
                win_rate_change: match row.win_rate_change {
                    Some(change) if change > 0.0 => format!("+{}", crate::format::pct(change)),
                    change => rate_text(change),
                },
                avg_placement: row
                    .avg_placement
                    .map_or_else(|| "–".to_owned(), |value| crate::format::js_fixed(value, 1)),
                first_place_rate: rate_text(row.first_place_rate),
                top4_rate: rate_text(row.top4_rate),
                appearances: row.appearances.map_or_else(
                    || "–".to_owned(),
                    |value| crate::builds_model::grouped_number(value, lang),
                ),
            })
        })
        .collect();
    TierTable {
        rows: views,
        total: filtered.len(),
    }
}

/// The i18n keys of the source line: the mode and, for Summoner's Rift with a
/// role, the role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierMeta {
    pub mode_key: String,
    pub role_key: Option<String>,
}

pub fn tier_meta_keys(queue: Option<&str>, position: Option<&str>) -> TierMeta {
    let mode = queue
        .filter(|queue| !queue.is_empty())
        .unwrap_or("SR")
        .to_lowercase();
    let role_key = match (queue, position.filter(|position| !position.is_empty())) {
        (Some("SR"), Some(position)) => Some(format!("tiers.role.{}", position.to_lowercase())),
        _ => None,
    };
    TierMeta {
        mode_key: format!("tiers.queue.{mode}"),
        role_key,
    }
}

/// The data origin line under the tier list header: patch, region, rank and
/// the stale marker of a cache served without a fresh fetch, joined by `·`.
pub fn tier_source_note(
    patch: Option<&str>,
    region: Option<&str>,
    tier: Option<&str>,
    stale: bool,
    stale_label: &str,
) -> Option<String> {
    let parts: Vec<&str> = [patch, region, tier, stale.then_some(stale_label)]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// What clicking a tier row selects as the position: the row's role for
/// Summoner's Rift (AUTO without one), the queue itself otherwise.
pub fn tier_open_position(queue: Option<&str>, position: Option<&str>) -> String {
    match queue {
        Some("SR") => match position {
            Some(position) if !position.is_empty() && position != "ALL" => position.to_owned(),
            _ => "AUTO".to_owned(),
        },
        Some(queue) => queue.to_owned(),
        None => "AUTO".to_owned(),
    }
}

/// What a tier list load asks the caller to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierRequest {
    /// The key was loaded before: the cached list is shown, nothing to fetch.
    Cached,
    /// Fetch and hand the answer back with this number.
    Fetch { seq: u64 },
}

/// Where the meta half of a tier list attempt stands when the attempt starts:
/// `LolData.loadMeta()`, the first member of the `Promise.all` of
/// `loadTierList`. The attempt keeps this half to itself from then on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaStart {
    /// The catalog is loaded: `loadMeta` resolves at once, the half is met.
    Loaded,
    /// A meta load runs or was just started: the attempt joins that load, and
    /// only its result decides the half. The number tells the loads apart. A
    /// load that a newer one overtakes still decides the half, at its own
    /// completion (it resolves, see `crate::meta_chain`).
    Chain(u64),
    /// The meta load failed and the lock after a failure is still on:
    /// `loadMeta` rejects at once with its error. Once the lock is over an
    /// ask starts a new load instead (`crate::meta_chain`).
    Failed(String),
}

/// What the tier list area shows.
#[derive(Debug, PartialEq)]
pub enum TierShown<'a, T> {
    /// Nothing was requested yet.
    Idle,
    Loading,
    Failed(&'a str),
    Ready(&'a T),
}

/// The load chain of the tier list (`loadTierList`): one cache per selection,
/// a sequence number per fetch, the expanded flag that a new selection resets.
/// Generic over the payload so the state machine tests without the wire type.
///
/// What the container shows follows the old imperative paint, not a plain
/// function of "a fetch is running": a fetch start paints the loading card
/// once, and every later paint (a search edit, a language switch) draws what
/// `tierListData` holds. That is nothing on the first load, but the previous
/// selection's list on a refetch.
///
/// Each load is an attempt of two halves, like the `Promise.all` of the old
/// code: the meta (the names) and the fetch. The attempt holds its own meta
/// half from its start ([`MetaStart`]); both halves met write the list and the
/// cache, the first half that fails ends the attempt with its error, and
/// nothing the other half or any other meta load does afterwards changes that.
#[derive(Debug, Clone)]
pub struct TierListState<T> {
    seq: crate::sequence::LoadSequence,
    view_key: String,
    expanded: bool,
    data: Option<T>,
    error: Option<String>,
    /// The loading card of a fetch start is still the last thing painted.
    loading_card: bool,
    requested: bool,
    /// The attempt neither half has decided yet.
    attempt: Option<Attempt<T>>,
    cache: std::collections::HashMap<String, T>,
}

/// An undecided attempt: what it waits for and what it already holds.
#[derive(Debug, Clone)]
struct Attempt<T> {
    key: String,
    /// The meta load the attempt waits for; `None` once its half is met.
    meta_chain: Option<u64>,
    /// The fetch answer, held back until the meta half is met.
    answer: Option<T>,
}

impl<T: Clone> Default for TierListState<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> TierListState<T> {
    pub fn new() -> Self {
        Self {
            seq: crate::sequence::LoadSequence::default(),
            view_key: String::new(),
            expanded: false,
            data: None,
            error: None,
            loading_card: false,
            requested: false,
            attempt: None,
            cache: std::collections::HashMap::new(),
        }
    }

    /// Whether a load of `key` is served from the cache. The old code asks for
    /// the meta only after this check, so a caller that has to ask (and may
    /// thereby start a load) looks here first.
    pub fn is_cached(&self, key: &str, force: bool) -> bool {
        !force && self.cache.contains_key(key)
    }

    /// Starts a load for `key`. A new key collapses the list. An already
    /// loaded key is served from the cache unless `force` asks for a refetch;
    /// the cached path also takes a number, so an answer that was still on its
    /// way for the previous selection can no longer land on the cached one.
    ///
    /// A fetch starts a new attempt that replaces the one before it, with the
    /// meta half as it stands in `meta`. A failed meta fails the attempt on the
    /// spot, the fetch still goes out like in the old code.
    pub fn request(&mut self, key: &str, force: bool, meta: MetaStart) -> TierRequest {
        if key != self.view_key {
            self.expanded = false;
            self.view_key = key.to_owned();
        }
        self.requested = true;
        let seq = self.seq.begin();
        self.error = None;
        self.attempt = None;
        if !force {
            if let Some(cached) = self.cache.get(key) {
                self.data = Some(cached.clone());
                self.loading_card = false;
                return TierRequest::Cached;
            }
        }
        // `tierListData` stays as it is: only the card is painted over it.
        self.loading_card = true;
        let meta_chain = match meta {
            MetaStart::Loaded => None,
            MetaStart::Chain(chain) => Some(chain),
            MetaStart::Failed(error) => {
                self.fail(error);
                return TierRequest::Fetch { seq };
            }
        };
        self.attempt = Some(Attempt {
            key: key.to_owned(),
            meta_chain,
            answer: None,
        });
        TierRequest::Fetch { seq }
    }

    /// Applies a finished fetch. A response of an older chain is discarded
    /// (`false`), the failed ones included, and so is the answer of an attempt
    /// that is already decided. A failure ends the attempt at once; an answer
    /// waits for the meta half and is not shown nor cached before it is met.
    pub fn apply(&mut self, seq: u64, result: Result<T, String>) -> bool {
        if !self.seq.is_current(seq) {
            return false;
        }
        let Some(mut attempt) = self.attempt.take() else {
            return false;
        };
        match result {
            Err(error) => self.fail(error),
            Ok(data) if attempt.meta_chain.is_none() => self.complete(attempt.key, data),
            Ok(data) => {
                attempt.answer = Some(data);
                self.attempt = Some(attempt);
            }
        }
        true
    }

    /// The result of the meta load `chain`, for the attempt that waits for
    /// exactly this load. The result of any other load is none of the
    /// attempt's business (`false`): a later load that fails does not fail an
    /// attempt whose half is met or waits for an earlier one, and a later one
    /// that succeeds does not meet its half or bring a failed attempt back.
    /// A success meets the half (and completes the attempt when the answer is
    /// already held), a failure ends the attempt with `result`'s error.
    pub fn meta_settled(&mut self, chain: u64, result: Result<(), String>) -> bool {
        if self.attempt.as_ref().and_then(|attempt| attempt.meta_chain) != Some(chain) {
            return false;
        }
        let Some(mut attempt) = self.attempt.take() else {
            return false;
        };
        match (result, attempt.answer.take()) {
            (Err(error), _) => self.fail(error),
            (Ok(()), Some(data)) => self.complete(attempt.key, data),
            (Ok(()), None) => {
                attempt.meta_chain = None;
                self.attempt = Some(attempt);
            }
        }
        true
    }

    /// The meta load the undecided attempt still waits for.
    pub fn waiting_on_meta(&self) -> Option<u64> {
        self.attempt.as_ref().and_then(|attempt| attempt.meta_chain)
    }

    /// Both halves met: the list is shown and cached.
    fn complete(&mut self, key: String, data: T) {
        self.loading_card = false;
        self.cache.insert(key, data.clone());
        self.data = Some(data);
        self.error = None;
    }

    /// The first half that fails decides: error card, no list, nothing cached.
    fn fail(&mut self, error: String) {
        self.loading_card = false;
        self.data = None;
        self.error = Some(error);
    }

    pub fn shown(&self) -> TierShown<'_, T> {
        if let Some(error) = &self.error {
            return TierShown::Failed(error);
        }
        if self.loading_card {
            return TierShown::Loading;
        }
        match &self.data {
            Some(data) => TierShown::Ready(data),
            None if self.requested => TierShown::Loading,
            None => TierShown::Idle,
        }
    }

    /// `renderTierList()` called for a reason of its own (a search edit): the
    /// container is drawn again from `tierListData`. With neither data nor an
    /// error that is the loading card, even before the first request.
    pub fn redraw(&mut self) {
        self.loading_card = false;
        self.requested = true;
    }

    /// The tier list statement of `onI18nApply`. The old handler repaints
    /// only with a list or an error card to translate; with neither, the
    /// repaint would be the loading card again, so nothing changes — and
    /// before the first request nothing is drawn at all (`requested` stays).
    pub fn redraw_after_language_switch(&mut self) {
        self.loading_card = false;
    }

    pub fn expanded(&self) -> bool {
        self.expanded
    }

    pub fn toggle_expanded(&mut self) {
        self.expanded = !self.expanded;
    }

    /// A search edit always collapses the list.
    pub fn collapse(&mut self) {
        self.expanded = false;
    }

    /// The `input` handler of the search box: collapse, then paint again.
    pub fn search_edited(&mut self) {
        self.collapse();
        self.redraw();
    }
}

/// JS template replacement of the i18n strings: each `{key}` of the template
/// becomes its value, in the order of `values`.
pub fn replace_tokens(template: &str, values: &[(&str, &str)]) -> String {
    values
        .iter()
        .fold(template.to_owned(), |out, (key, value)| {
            out.replace(&format!("{{{key}}}"), value)
        })
}

/// One augment of the Mayhem pool or of a champion's list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AugmentEntry {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub tier: Option<String>,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub top_champions: Vec<String>,
    pub pick_rate: Option<f64>,
}

/// The two pools of `get_mayhem_tiers`; `pool_error` is set when one of the
/// two pool statuses reports an error.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MayhemPools {
    pub aram: Vec<AugmentEntry>,
    pub arena: Vec<AugmentEntry>,
    pub pool_error: bool,
}

/// The champion the hub is filtered to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChampSel {
    pub id: i64,
    pub name: String,
    /// The Data Dragon slug the provider page is addressed by.
    pub slug: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolLoad {
    Idle,
    Loading,
    Ready,
    Partial,
    Empty,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChampLoad {
    Idle,
    Loading,
    Ready,
    Unavailable,
    Error,
}

/// What `fetch_mayhem_augments` errors mean "no data for this champion"
/// instead of "the request failed".
fn champion_error_is_unavailable(error: &str) -> bool {
    ["404", "keine Mayhem-Daten", "keine Augment-Karten"]
        .iter()
        .any(|marker| error.contains(marker))
}

/// The note above the card list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeNote {
    Mode,
    Champion(String),
}

/// A card of the hub.
#[derive(Debug, Clone, PartialEq)]
pub struct AugmentCard {
    /// The key the deep dive finds the card again by.
    pub key: String,
    pub name: String,
    /// `None` is the unrated dash.
    pub tier: Option<String>,
    /// Only https icons render; everything else takes the symbol.
    pub icon: Option<String>,
    /// The pick rate as text, `None` without a usable value.
    pub pick_rate: Option<String>,
    /// The entry the detail drawer opens for.
    pub entry: AugmentEntry,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HubView {
    Loading {
        champion: Option<String>,
    },
    Error {
        champion: bool,
    },
    Unavailable,
    NoData {
        note: ScopeNote,
    },
    Cards {
        note: ScopeNote,
        cards: Vec<AugmentCard>,
    },
}

/// Cards of the hub list that are visible before it scrolls (the CSS height
/// cap `--aug-visible`).
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub const MAYHEM_VISIBLE_CARDS: usize = 10;

fn augment_key(champion_scope: bool, entry: &AugmentEntry) -> String {
    let identity = match (entry.id, &entry.name) {
        (Some(id), _) => id.to_string(),
        (None, Some(name)) => name.clone(),
        (None, None) => String::new(),
    };
    format!(
        "{}:{identity}:{}",
        if champion_scope { "champ" } else { "mode" },
        entry.tier.as_deref().unwrap_or("")
    )
}

fn usable_pick_rate(rate: Option<f64>) -> Option<String> {
    rate.filter(|rate| rate.is_finite() && *rate > 0.0)
        .map(crate::format::pct)
}

fn https_icon(entry: &AugmentEntry) -> Option<String> {
    entry
        .icon
        .as_ref()
        .filter(|icon| icon.starts_with("https://"))
        .cloned()
}

/// The Mayhem hub: the global pool and the per-champion list, each with its
/// own load state and sequence number (`refreshMayhemData`, `loadMayhemChamp`).
#[derive(Debug, Clone)]
pub struct MayhemHub {
    pool_seq: crate::sequence::LoadSequence,
    pool_load: PoolLoad,
    pools: Option<MayhemPools>,
    champ_seq: crate::sequence::LoadSequence,
    champ: Option<ChampSel>,
    champ_load: ChampLoad,
    champ_data: Option<Vec<AugmentEntry>>,
}

impl Default for MayhemHub {
    fn default() -> Self {
        Self::new()
    }
}

impl MayhemHub {
    pub fn new() -> Self {
        Self {
            pool_seq: crate::sequence::LoadSequence::default(),
            pool_load: PoolLoad::Idle,
            pools: None,
            champ_seq: crate::sequence::LoadSequence::default(),
            champ: None,
            champ_load: ChampLoad::Idle,
            champ_data: None,
        }
    }

    // Replay/test support kept out of the shipped build: the hub draws from
    // `view`, these two getters exist for the tests that pin the load states.
    #[cfg(any(test, feature = "test-support"))]
    pub fn pool_load(&self) -> PoolLoad {
        self.pool_load
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn champ_load(&self) -> ChampLoad {
        self.champ_load
    }

    pub fn champion(&self) -> Option<&ChampSel> {
        self.champ.as_ref()
    }

    /// Starts a pool refresh and returns the number the answer carries.
    pub fn begin_pool(&mut self) -> u64 {
        self.pool_load = PoolLoad::Loading;
        self.pool_seq.begin()
    }

    /// Applies a pool answer; an answer of an older refresh is discarded.
    pub fn apply_pool(&mut self, seq: u64, result: Result<MayhemPools, String>) -> bool {
        if !self.pool_seq.is_current(seq) {
            return false;
        }
        match result {
            Ok(pools) => {
                self.pool_load = if pools.aram.is_empty() && pools.arena.is_empty() {
                    PoolLoad::Empty
                } else if pools.pool_error {
                    PoolLoad::Partial
                } else {
                    PoolLoad::Ready
                };
                self.pools = Some(pools);
            }
            Err(_) => self.pool_load = PoolLoad::Error,
        }
        true
    }

    /// Filters the hub to a champion and starts its load; the answer carries
    /// the returned number.
    pub fn select_champion(&mut self, champion: ChampSel) -> u64 {
        self.champ = Some(champion);
        self.champ_data = None;
        self.champ_load = ChampLoad::Loading;
        self.champ_seq.begin()
    }

    /// Leaves the champion filter. The number moves on, so an answer still on
    /// its way can no longer restore the cleared champion.
    pub fn clear_champion(&mut self) {
        self.champ = None;
        self.champ_data = None;
        self.champ_load = ChampLoad::Idle;
        self.champ_seq.begin();
    }

    /// Applies a champion answer; an older one is discarded. An empty list and
    /// the "no data" errors both read as unavailable.
    pub fn apply_champion(&mut self, seq: u64, result: Result<Vec<AugmentEntry>, String>) -> bool {
        if !self.champ_seq.is_current(seq) {
            return false;
        }
        match result {
            Ok(augments) => {
                self.champ_load = if augments.is_empty() {
                    ChampLoad::Unavailable
                } else {
                    ChampLoad::Ready
                };
                self.champ_data = Some(augments);
            }
            Err(error) => {
                self.champ_load = if champion_error_is_unavailable(&error) {
                    ChampLoad::Unavailable
                } else {
                    ChampLoad::Error
                };
                self.champ_data = None;
            }
        }
        true
    }

    /// What the hub draws (`renderMayhemHubTab`). `fallback_name` stands in
    /// for an augment without a name.
    pub fn view(&self, search: &str, fallback_name: &str) -> HubView {
        let (loading, failed) = match &self.champ {
            Some(_) => (
                matches!(self.champ_load, ChampLoad::Loading | ChampLoad::Idle),
                self.champ_load == ChampLoad::Error,
            ),
            None => (
                matches!(self.pool_load, PoolLoad::Loading | PoolLoad::Idle),
                self.pool_load == PoolLoad::Error,
            ),
        };
        if loading {
            return HubView::Loading {
                champion: self.champ.as_ref().map(|champ| champ.name.clone()),
            };
        }
        if failed {
            return HubView::Error {
                champion: self.champ.is_some(),
            };
        }
        if self.champ.is_some() && self.champ_load == ChampLoad::Unavailable {
            return HubView::Unavailable;
        }
        let note = match &self.champ {
            Some(champ) => ScopeNote::Champion(champ.name.clone()),
            None => ScopeNote::Mode,
        };
        // The global scope lists the ARAM pool only; the arena pool belongs
        // to the live augment display.
        let source: &[AugmentEntry] = match &self.champ {
            Some(_) => self.champ_data.as_deref().unwrap_or(&[]),
            None => self.pools.as_ref().map_or(&[], |pools| &pools.aram),
        };
        let needle = normalize(search);
        let champion_scope = self.champ.is_some();
        let cards: Vec<AugmentCard> = source
            .iter()
            .filter(|entry| {
                needle.is_empty()
                    || normalize(entry.name.as_deref().unwrap_or("")).contains(&needle)
            })
            .map(|entry| AugmentCard {
                key: augment_key(champion_scope, entry),
                name: entry
                    .name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .unwrap_or(fallback_name)
                    .to_owned(),
                tier: entry.tier.clone().filter(|tier| !tier.is_empty()),
                icon: https_icon(entry),
                pick_rate: usable_pick_rate(entry.pick_rate),
                entry: entry.clone(),
            })
            .collect();
        if cards.is_empty() {
            HubView::NoData { note }
        } else {
            HubView::Cards { note, cards }
        }
    }
}

/// The key of the deep dive drawer for an entry: scope, identity and tier.
pub fn deep_dive_key(champion_scope: bool, entry: &AugmentEntry) -> String {
    augment_key(champion_scope, entry)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiveToggle {
    Open,
    Close,
}

/// The same card toggles the drawer closed; any other key opens it.
pub fn dive_toggle(is_open: bool, open_key: Option<&str>, key: &str) -> DiveToggle {
    if is_open && open_key == Some(key) {
        DiveToggle::Close
    } else {
        DiveToggle::Open
    }
}

/// The content of the augment detail drawer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeepDiveContent {
    pub name: String,
    /// The tier letter, `–` when unrated.
    pub tier: String,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub top_champions: Vec<String>,
    /// The pick rate as text; `None` shows the "no statistics" note. Riot
    /// prohibits augment win rates, so no win rate exists here.
    pub pick_rate: Option<String>,
}

pub fn deep_dive_content(entry: &AugmentEntry, fallback_name: &str) -> DeepDiveContent {
    DeepDiveContent {
        name: entry
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(fallback_name)
            .to_owned(),
        tier: entry
            .tier
            .as_deref()
            .filter(|tier| !tier.is_empty())
            .unwrap_or("–")
            .to_owned(),
        icon: https_icon(entry),
        description: entry
            .description
            .clone()
            .filter(|description| !description.is_empty()),
        top_champions: entry.top_champions.clone(),
        pick_rate: usable_pick_rate(entry.pick_rate),
    }
}

/// The source binding of `ui/augment-selection.js`: whether a provider
/// envelope proves it belongs to the current game context, and the tier label
/// an entry may show under it. Pure over the JSON shapes the provider command
/// returns; `now` is a parameter (no clock here).
pub mod augment_source {
    use serde_json::Value;

    const TIERS: [&str; 5] = ["S", "A", "B", "C", "D"];
    const SOURCE_URL_BASE: &str = "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/";

    /// `Number.isSafeInteger(value) && value >= 0`.
    fn integer(value: &Value) -> Option<f64> {
        let number = value.as_f64()?;
        (number.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(&number))
            .then_some(number)
    }

    /// `mode()`: the game modes the augment sources know.
    fn mode(value: &Value) -> Option<&'static str> {
        match value.as_str()?.to_lowercase().as_str() {
            "arena" => Some("arena"),
            "mayhem" | "aram-mayhem" => Some("mayhem"),
            _ => None,
        }
    }

    /// `patch()`: the `major.minor` of a patch string.
    fn patch(value: &Value) -> Option<String> {
        let text = value.as_str()?;
        let mut parts = text.splitn(3, '.');
        let major = parts.next()?;
        let minor = parts.next()?;
        let digits =
            |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        // `^(\d+\.\d+)(?:\.|$)`: the minor part ends at a dot or the end.
        (digits(major) && digits(minor)).then(|| format!("{major}.{minor}"))
    }

    fn is_null(value: &Value, key: &str) -> bool {
        value.get(key) == Some(&Value::Null)
    }

    /// JS `[...].join("/")` for the scale array of an envelope.
    fn scale_text(value: &Value) -> Option<String> {
        match value {
            Value::Array(items) => Some(
                items
                    .iter()
                    .map(|item| match item {
                        Value::String(text) => text.clone(),
                        Value::Null => String::new(),
                        other => other.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join("/"),
            ),
            Value::String(text) => Some(text.clone()),
            _ => None,
        }
    }

    pub fn source_matches(value: &Value, context: &Value, now: f64) -> bool {
        if !value.is_object() || !context.is_object() {
            return false;
        }
        // `(value.provider || value.source) !== "blitz.gg"`.
        let provider = match value.get("provider") {
            Some(Value::String(text)) if !text.is_empty() => Some(text.as_str()),
            _ => value.get("source").and_then(Value::as_str),
        };
        let value_mode = mode(&value["mode"]);
        if value["metadataSchema"].as_f64() != Some(3.0)
            || provider != Some("blitz.gg")
            || value["status"] != "available"
            || value_mode.is_none()
            || value_mode != mode(&context["mode"])
            || value["applicability"] != "base-only"
            || !is_null(value, "modeVariant")
            || !is_null(value, "sourceVariant")
        {
            return false;
        }
        let champion = matches!(
            value["scope"].as_str(),
            Some("champion" | "champion-base-only")
        );
        let population = if champion {
            let context_champion = integer(&context["championId"]);
            value["sourcePopulation"] == "champion-mode"
                && context_champion.is_some_and(|id| id > 0.0)
                && value["championId"].as_f64() == context_champion
        } else {
            value["scope"] == "mode"
                && value["sourcePopulation"] == "mode"
                && is_null(value, "championId")
        };
        let source_patch = patch(&value["sourcePatch"]);
        let live_patch = &context["gamePatch"];
        let live_patch_falsy = match live_patch {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            Value::Bool(flag) => !flag,
            Value::Number(number) => number.as_f64() == Some(0.0),
            _ => false,
        };
        let patch_ok =
            source_patch.is_some() && (live_patch_falsy || patch(live_patch) == source_patch);
        let scale_ok = scale_text(&value["scale"]).as_deref() == Some(TIERS.join("/").as_str());
        let query = if value_mode == Some("arena") {
            "arena"
        } else {
            "aram_mayhem"
        };
        let expected_url = if champion {
            // The champion id of the envelope, as JS would print it.
            let id = value["championId"]
                .as_f64()
                .map_or_else(|| "null".to_owned(), |id| format!("{id}"));
            format!("{SOURCE_URL_BASE}{query}_champion?champion_id={id}")
        } else {
            format!("{SOURCE_URL_BASE}{query}_augments")
        };
        let data_version_ok = value["dataVersion"]
            .as_str()
            .is_some_and(|text| !text.is_empty());
        let (Some(generated), Some(retrieved), Some(evaluated), Some(ttl), Some(max_age)) = (
            integer(&value["sourceGeneratedAtUnixSeconds"]),
            integer(&value["retrievedAtUnixSeconds"]),
            integer(&value["evaluatedAtUnixSeconds"]),
            integer(&value["ttlSeconds"]),
            integer(&value["sourceMaxAgeSeconds"]),
        ) else {
            return false;
        };
        population
            && patch_ok
            && scale_ok
            && data_version_ok
            && value["sourceUrl"].as_str() == Some(expected_url.as_str())
            && now.is_finite()
            && generated <= retrieved
            && retrieved <= evaluated
            && evaluated <= now
            && ttl > 0.0
            && ttl <= 3600.0
            && now - retrieved < ttl
            && max_age > 0.0
            && max_age <= 172_800.0
            && now - generated < max_age
    }

    /// The tier letter an entry may show: only under a matching source, for an
    /// entry with a positive integer id, a blitz provider (or none) and a tier
    /// of the scale. Everything else is the unrated dash.
    pub fn tier_label(entry: &Value, source: &Value, context: &Value, now: f64) -> String {
        let id_ok = integer(&entry["id"]).is_some_and(|id| id > 0.0);
        let provider_ok = match entry.get("provider") {
            None | Some(Value::Null) => true,
            Some(Value::String(text)) => text.is_empty() || text == "blitz.gg",
            Some(Value::Bool(false)) => true,
            Some(Value::Number(number)) => number.as_f64() == Some(0.0),
            Some(_) => false,
        };
        let tier = entry["tier"].as_str().filter(|tier| TIERS.contains(tier));
        match tier {
            Some(tier) if id_ok && provider_ok && source_matches(source, context, now) => {
                tier.to_owned()
            }
            _ => "–".to_owned(),
        }
    }
}
