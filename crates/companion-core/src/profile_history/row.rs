//! The row of one match in the list (`matchRow`, ui/profile-view.js:624): the
//! champion, the queue, the result and the time, the badges, the build
//! (runes, spells, items), the stats and the KDA. The view holds every text
//! and icon the row paints; the component only lays it out.
//!
//! Unknown stays unknown: a missing, negative or mistyped value shows `–`,
//! never a guess, and a rate needs a duration between one minute and three
//! hours.

use super::data::HistoryRow;
use super::runes::{runes_preview, RunesPreview};
use super::time::profile_time_ago;
use super::{Icon, UNKNOWN};
use crate::assets_url::Assets;
use crate::context::{canonical_role, mode_with_map, GameContext};
use crate::format::{fmt_time, js_fixed, js_number_string};
use crate::profile::{
    fmt_compact, match_badges, profile_duration_minutes, profile_kda, profile_number,
};
use crate::profile_overview::replace_tokens;

/// What a row needs besides the row itself: the icon catalog, the UI
/// language and the clock.
#[derive(Clone, Copy)]
pub struct RowEnv<'a> {
    pub assets: &'a Assets,
    /// The language code of `fmtCompact` and the relative time.
    pub lang: &'a str,
    /// `Date.now()` in ms.
    pub now_ms: f64,
}

/// How a game ended: the class of the row and its tint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultState {
    Win,
    Loss,
    Unknown,
}

impl ResultState {
    /// `win`, `loss` or `unknown`: the class suffix of the row.
    pub fn class(self) -> &'static str {
        match self {
            Self::Win => "win",
            Self::Loss => "loss",
            Self::Unknown => "unknown",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Win => "profile.match.victory",
            Self::Loss => "profile.match.defeat",
            Self::Unknown => "profile.match.unknownResult",
        }
    }
}

/// The context of a game: queue, mode name and lane, normalized by the shared
/// rules (a known queue wins over a conflicting mode name).
pub fn game_context(
    queue_id: Option<i64>,
    game_mode: Option<&str>,
    position: Option<&str>,
) -> GameContext {
    let game_mode = game_mode.unwrap_or("").to_owned();
    let mode = mode_with_map(queue_id, &game_mode, None);
    GameContext {
        champion_id: None,
        mode,
        queue_id,
        game_mode,
        mode_variant: None,
        map_id: None,
        role: (mode == "RIFT")
            .then(|| canonical_role(position.unwrap_or("")))
            .flatten(),
        region: None,
        tier: None,
        source_patch: None,
        asset_version: None,
        runes_applicable: mode == "RIFT" || mode == "ARAM",
        augments_applicable: mode == "MAYHEM" || mode == "ARENA",
    }
}

/// `profileMatchResult`: the state of the game and its label. An Arena
/// placement leads the label.
pub fn match_result(
    win: Option<bool>,
    placement: Option<i64>,
    mode: &str,
    t: &dyn Fn(&str) -> String,
) -> (ResultState, String) {
    let state = match win {
        Some(true) => ResultState::Win,
        Some(false) => ResultState::Loss,
        None => ResultState::Unknown,
    };
    let result = t(state.key());
    let label = match placement {
        Some(place) if mode == "ARENA" && place > 0 => format!(
            "{} \u{b7} {result}",
            replace_tokens(&t("profile.match.placement"), &[("n", place.to_string())])
        ),
        _ => result,
    };
    (state, label)
}

/// `LolData.modeLabel` of a mode name.
pub fn mode_label(mode: &str, t: &dyn Fn(&str) -> String) -> String {
    t(match mode {
        "RIFT" => "queue.rift",
        "ARAM" => "queue.aram",
        "MAYHEM" => "queue.mayhem",
        "ARENA" => "queue.arena",
        _ => "queue.unknown",
    })
}

/// `queueLabel`: only known queues get a detail label; an unknown mode stays
/// explicitly unknown.
pub fn queue_label(row: &HistoryRow, context: &GameContext, t: &dyn Fn(&str) -> String) -> String {
    if matches!(context.mode, "ARAM" | "MAYHEM" | "ARENA" | "UNKNOWN") {
        return mode_label(context.mode, t);
    }
    let key = match row.queue_id.get() {
        Some(420) => Some("queue.solo"),
        Some(440) => Some("queue.flex"),
        Some(400 | 430 | 490) => Some("queue.normal"),
        _ => None,
    };
    key.map_or_else(|| mode_label(context.mode, t), t)
}

/// `matchLaneLabel` of the lane a context keeps.
fn lane_label(role: &str, t: &dyn Fn(&str) -> String) -> String {
    let key = match role {
        "TOP" => "pos.top",
        "JUNGLE" => "pos.jungle",
        "MID" => "pos.mid",
        "ADC" | "BOTTOM" => "pos.adc",
        "SUPPORT" | "UTILITY" => "pos.sup",
        _ => return role.to_owned(),
    };
    t(key)
}

/// One cell of the stats column: the extra class (`match-dpm`, `match-gpm`)
/// and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatCell {
    pub class: &'static str,
    pub text: String,
}

/// One badge chip: the translation key (it follows a language switch) and
/// the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub key: &'static str,
    pub text: String,
}

/// Everything a match row paints.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub game_id: Option<i64>,
    pub state: ResultState,
    pub champion: Icon,
    /// The champion level; only the local history has it.
    pub level: Option<String>,
    pub queue: String,
    pub result: String,
    pub time: String,
    /// The lane chip; only Rift games with a position have one.
    pub lane: Option<String>,
    pub badges: Vec<Badge>,
    pub runes: Option<RunesPreview>,
    pub spells: Vec<Icon>,
    pub items: Vec<Icon>,
    pub stats: Vec<StatCell>,
    pub kda: [String; 3],
    pub ratio: String,
}

impl RowView {
    /// A row with a game id opens its detail; without one it only displays.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn expandable(&self) -> bool {
        self.game_id.is_some()
    }
}

/// The icon of a champion: the name is the title and alternative text.
pub fn champion_icon(assets: &Assets, champion_id: Option<i64>) -> Icon {
    let champion = champion_id.and_then(|id| assets.champ_by_id(id));
    Icon {
        url: champion_id.and_then(|id| assets.champ_icon_url(id)),
        title: champion.map(|champ| champ.name.clone()).unwrap_or_default(),
    }
}

/// An item icon; `None` for an empty slot or an id without an icon URL.
pub fn item_icon(assets: &Assets, id: i64) -> Option<Icon> {
    if id == 0 {
        return None;
    }
    let url = assets.item_icon_url(id)?;
    Some(Icon {
        url: Some(url),
        title: assets
            .items
            .as_ref()
            .and_then(|items| items.get(&id))
            .map(|item| item.name.clone())
            .unwrap_or_default(),
    })
}

/// A summoner spell icon; `None` while the catalog does not know the spell.
pub fn spell_icon(assets: &Assets, id: i64) -> Option<Icon> {
    let url = assets.spell_icon_url(id)?;
    Some(Icon {
        url: Some(url),
        title: assets
            .spells
            .as_ref()
            .and_then(|spells| spells.get(&id))
            .map(|spell| spell.name.clone())
            .unwrap_or_default(),
    })
}

fn stat_text(value: Option<f64>) -> String {
    value.map_or_else(|| UNKNOWN.to_owned(), js_number_string)
}

/// `matchRow`: the view of one game.
pub fn row_view(row: &HistoryRow, env: &RowEnv<'_>, t: &dyn Fn(&str) -> String) -> RowView {
    let context = game_context(
        row.queue_id.get(),
        row.game_mode.as_deref(),
        row.position.as_deref(),
    );
    let (state, result) = match_result(row.win.get(), row.placement.get(), context.mode, t);
    let match_row = row.match_row();
    let triple = match_row.kda_triple();

    let badges = match_badges(&match_row, context.mode)
        .into_iter()
        .map(|key| Badge { key, text: t(key) })
        .collect();

    let runes = if context.runes_applicable {
        runes_preview(row.runes.as_ref(), env.assets, t)
    } else {
        None
    };
    let spells = row
        .spells
        .iter()
        .flatten()
        .flatten()
        .filter_map(|id| spell_icon(env.assets, *id))
        .collect();
    let items = row
        .items
        .iter()
        .flatten()
        .filter_map(|id| item_icon(env.assets, *id))
        .collect();

    // CS with CS/min after it. Without a usable duration only the raw value
    // shows; no rate is invented.
    let minutes = row.duration_sec.get().and_then(profile_duration_minutes);
    let cs = row.cs.get().and_then(profile_number);
    let gold = row.gold.get().and_then(profile_number);
    let damage = row.damage_dealt.get().and_then(profile_number);
    let cs_text = match (cs, minutes) {
        (None, _) => UNKNOWN.to_owned(),
        (Some(cs), None) => js_number_string(cs),
        (Some(cs), Some(minutes)) => format!(
            "{} ({} /min)",
            js_number_string(cs),
            js_fixed(cs / minutes, 1)
        ),
    };
    let duration = row
        .duration_sec
        .get()
        .and_then(profile_number)
        .filter(|seconds| *seconds > 0.0 && *seconds <= 10800.0)
        .map_or_else(|| UNKNOWN.to_owned(), fmt_time);
    let mut stats = vec![
        StatCell {
            class: "match-stat",
            text: format!("{} {}", cs_text, t("profile.cs")),
        },
        StatCell {
            class: "match-stat",
            text: format!(
                "{} {}",
                gold.map_or_else(|| UNKNOWN.to_owned(), |gold| fmt_compact(gold, env.lang)),
                t("profile.gold")
            ),
        },
        StatCell {
            class: "match-stat",
            text: duration,
        },
    ];
    if let Some(minutes) = minutes {
        if let Some(damage) = damage {
            stats.push(StatCell {
                class: "match-stat match-dpm",
                text: format!("{} {}", (damage / minutes).round(), t("profile.dpm")),
            });
        }
        if let Some(gold) = gold {
            stats.push(StatCell {
                class: "match-stat match-gpm",
                text: format!("{} {}", (gold / minutes).round(), t("profile.gpm")),
            });
        }
    }

    RowView {
        game_id: row.game_id.get(),
        state,
        champion: champion_icon(env.assets, row.champion_id.get()),
        level: row.level.get().map(js_number_string),
        queue: queue_label(row, &context, t),
        result,
        time: profile_time_ago(row.created_at.get(), env.now_ms, env.lang),
        lane: context.role.map(|role| lane_label(role, t)),
        badges,
        runes,
        spells,
        items,
        stats,
        kda: [row.kills.get(), row.deaths.get(), row.assists.get()]
            .map(|value| stat_text(value.and_then(profile_number))),
        ratio: format!(
            "{} {}",
            profile_kda(&triple).map_or_else(|| UNKNOWN.to_owned(), |ratio| js_fixed(ratio, 2)),
            t("profile.kda")
        ),
    }
}
