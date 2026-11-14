//! The teams of a match detail (`mdSideTeams`, `mdPlayerEntry`,
//! `mdPlayerLoadout`, ui/profile-view.js:1183-1340): the real teams or Arena
//! subteams, the player's own first, with a loadout mini, the KDA and the
//! damage of every player. Older formats have different team counts; Arena
//! uses only populated subteam ids, never the two transport teams as if they
//! were a duo.

use serde_json::{json, Value};

use super::data::{HistoryRow, MatchDetail, Participant};
use super::row::{champion_icon, game_context, item_icon, match_result, spell_icon, ResultState};
use super::runes::normalize_runes;
use super::{rune_icon, Icon};
use crate::assets_url::Assets;
use crate::profile::{
    find_self_participant, fmt_compact, profile_number, side_teams, ProfileAccount, SideTeamLabel,
};
use crate::profile_overview::replace_tokens;

const UNKNOWN: &str = "\u{2013}";

/// One element of a player's loadout mini: keystone and secondary rune, two
/// spells, every filled item slot; a separator between the groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadoutPart {
    Keystone(Icon),
    /// The secondary rune: decorative next to the keystone.
    Rune(Icon),
    Spell(Icon),
    Item(Icon),
    Separator,
}

/// How a player's name is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerName {
    /// The player themself: "You".
    You,
    /// Another player with a puuid: the name opens that profile.
    Profile(String),
    Plain,
}

/// One player row of a team.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerView {
    /// The index into the participant list of the detail.
    pub index: usize,
    pub participant_id: Option<i64>,
    pub is_me: bool,
    pub champion: Icon,
    /// The champion name under the player name (empty while unknown).
    pub champion_name: String,
    /// The name, or the champion name, or `–`.
    pub display_name: String,
    pub name: PlayerName,
    /// The Arena placement of the player.
    pub placement: Option<String>,
    pub loadout: Option<Vec<LoadoutPart>>,
    pub kda: String,
    pub damage: String,
    /// The champion icon opens the rune strip of the player; it needs the
    /// game and the participant.
    pub expandable: bool,
}

/// One team (or Arena subteam) of the detail.
#[derive(Debug, Clone, PartialEq)]
pub struct TeamView {
    pub team_id: Option<i64>,
    pub mine: bool,
    pub label: String,
    /// The result chip: its state and text.
    pub result: Option<(ResultState, String)>,
    pub players: Vec<PlayerView>,
}

/// The participant the skill and gold panels read: they exist only for a game
/// with an id and a player the match knows by participant id.
pub fn panel_participant(game_id: Option<i64>, me: Option<&Participant>) -> Option<i64> {
    game_id?;
    me?.participant_id.get()
}

/// The participants of a detail; empty without a list.
pub fn participants_of(detail: &MatchDetail) -> &[Participant] {
    detail.participants.as_deref().unwrap_or_default()
}

/// `findSelfParticipant`: the displayed account is not necessarily the
/// logged-in account. The puuid and the participant id outrank names; the
/// champion fallback applies only when unambiguous.
pub fn find_self(
    participants: &[Participant],
    row: &HistoryRow,
    account: Option<&ProfileAccount>,
) -> Option<usize> {
    let parts: Vec<Value> = participants
        .iter()
        .map(|part| serde_json::to_value(part).expect("a participant serializes"))
        .collect();
    let probe = json!({
        "puuid": row.puuid,
        "participantId": row.participant_id,
        "championId": row.champion_id,
    });
    find_self_participant(&parts, &probe, account)
}

/// The game context of a detail: the detail's queue and mode win over the
/// row's, the lane comes from the row (`{ ...m, ...detail }`).
pub fn detail_context(row: &HistoryRow, detail: &MatchDetail) -> crate::context::GameContext {
    game_context(
        detail.queue_id.get().or(row.queue_id.get()),
        detail.game_mode.as_deref().or(row.game_mode.as_deref()),
        row.position.as_deref(),
    )
}

/// `mdPlayerLoadout`: `None` without runes, spells and items.
pub fn loadout(
    part: &Participant,
    runes_applicable: bool,
    assets: &Assets,
) -> Option<Vec<LoadoutPart>> {
    let mut parts = Vec::new();
    let runes = runes_applicable
        .then(|| normalize_runes(part.runes.as_ref()))
        .flatten();
    if let Some(runes) = &runes {
        if let Some(keystone) = runes.keystone {
            let icon = rune_icon(assets, keystone);
            if icon.url.is_some() {
                parts.push(LoadoutPart::Keystone(icon));
            }
            let secondary = runes.secondary.first().copied().or(runes.secondary_style);
            if let Some(secondary) = secondary {
                let icon = rune_icon(assets, secondary);
                if icon.url.is_some() {
                    parts.push(LoadoutPart::Rune(icon));
                }
            }
        }
    }
    let spells: Vec<Icon> = part
        .spells
        .iter()
        .flatten()
        .take(2)
        .filter_map(|id| id.and_then(|id| spell_icon(assets, id)))
        .collect();
    if !spells.is_empty() && !parts.is_empty() {
        parts.push(LoadoutPart::Separator);
    }
    parts.extend(spells.into_iter().map(LoadoutPart::Spell));
    let items: Vec<Icon> = part
        .items
        .iter()
        .flatten()
        .filter(|id| **id > 0)
        .filter_map(|id| item_icon(assets, *id))
        .collect();
    if !items.is_empty() && !parts.is_empty() {
        parts.push(LoadoutPart::Separator);
    }
    parts.extend(items.into_iter().map(LoadoutPart::Item));
    (!parts.is_empty()).then_some(parts)
}

/// What the teams of one detail need besides the participants.
#[derive(Clone, Copy)]
pub struct TeamsEnv<'a> {
    /// The game of the detail; the champion icons open the rune strip only
    /// with one.
    pub game_id: Option<i64>,
    pub context: &'a crate::context::GameContext,
    pub assets: &'a Assets,
    /// The language code of `fmtCompact`.
    pub lang: &'a str,
}

fn player_view(
    index: usize,
    part: &Participant,
    is_me: bool,
    env: &TeamsEnv<'_>,
    t: &dyn Fn(&str) -> String,
) -> PlayerView {
    let TeamsEnv {
        game_id,
        context,
        assets,
        lang,
    } = *env;
    let mode = context.mode;
    let runes_applicable = context.runes_applicable;
    let champion = champion_icon(assets, part.champion_id.get());
    let display_name = part
        .name
        .as_deref()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .or_else(|| Some(champion.title.clone()).filter(|name| !name.is_empty()))
        .unwrap_or_else(|| UNKNOWN.to_owned());
    let name = if is_me {
        PlayerName::You
    } else {
        match part.puuid.as_deref().filter(|puuid| !puuid.is_empty()) {
            Some(puuid) => PlayerName::Profile(puuid.to_owned()),
            None => PlayerName::Plain,
        }
    };
    let stat = |value: Option<f64>| {
        value
            .and_then(profile_number)
            .map_or_else(|| UNKNOWN.to_owned(), crate::format::js_number_string)
    };
    PlayerView {
        index,
        participant_id: part.participant_id.get(),
        is_me,
        champion_name: champion.title.clone(),
        champion,
        display_name,
        name,
        placement: part
            .placement
            .get()
            .filter(|place| mode == "ARENA" && *place > 0)
            .map(|place| {
                replace_tokens(&t("profile.match.placement"), &[("n", place.to_string())])
            }),
        loadout: loadout(part, runes_applicable, assets),
        kda: format!(
            "{}/{}/{}",
            stat(part.kills.get()),
            stat(part.deaths.get()),
            stat(part.assists.get())
        ),
        damage: part
            .damage_dealt
            .get()
            .and_then(profile_number)
            .map_or_else(|| UNKNOWN.to_owned(), |damage| fmt_compact(damage, lang)),
        expandable: game_id.is_some() && part.participant_id.get().is_some(),
    }
}

/// `mdSideTeams`: the teams of the detail, the player's own first.
pub fn teams(
    participants: &[Participant],
    me: Option<usize>,
    env: &TeamsEnv<'_>,
    t: &dyn Fn(&str) -> String,
) -> Vec<TeamView> {
    let context = env.context;
    let parts: Vec<Value> = participants
        .iter()
        .map(|part| serde_json::to_value(part).expect("a participant serializes"))
        .collect();
    let me_value = me.map_or(Value::Null, |index| parts[index].clone());
    let arena = context.mode == "ARENA";
    side_teams(&parts, &me_value, arena)
        .into_iter()
        .map(|group| {
            let label = match group.label {
                SideTeamLabel::Unknown => t("profile.match.unknownTeam"),
                SideTeamLabel::Yours => t("profile.match.yourTeam"),
                SideTeamLabel::Enemy => t("profile.match.enemyTeam"),
                SideTeamLabel::Numbered => replace_tokens(
                    &t("profile.detail.team"),
                    &[("n", group.team_id.unwrap_or_default().to_string())],
                ),
            };
            TeamView {
                team_id: group.team_id,
                mine: group.mine,
                label,
                result: group
                    .chip
                    .then(|| match_result(group.win, group.placement, context.mode, t)),
                players: group
                    .members
                    .iter()
                    .map(|&index| {
                        player_view(index, &participants[index], Some(index) == me, env, t)
                    })
                    .collect(),
            }
        })
        .collect()
}
