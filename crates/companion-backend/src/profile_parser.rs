//! Pure transformations from LCU JSON to the frontend contracts.
//!
//! No I/O, no state, and no `AppHandle`. Every function here can be tested from
//! its arguments alone. That is why it has its own module: the transport
//! (`lcu_client`) and the window control change often, while these mappings change
//! only when Riot changes the response format.
//!
//! Degradation rule throughout: when a field is missing it is OMITTED, never
//! invented. Empty or zero slots for items, spells and perks are dropped.

use serde_json::{json, Value};

/// The account's own participant in one LCU game: resolved through
/// `participantIdentities` (puuid → participantId), then looked up in
/// `participants`. `None` when the puuid is not in the game or the participant
/// row is missing.
pub(crate) fn own_participant<'a>(game: &'a Value, puuid: &str) -> Option<(&'a Value, i64)> {
    let pid = game["participantIdentities"]
        .as_array()
        .and_then(|ids| {
            ids.iter()
                .find(|pi| pi["player"]["puuid"].as_str() == Some(puuid))
        })
        .and_then(|pi| pi["participantId"].as_i64())?;
    let part = game["participants"]
        .as_array()
        .and_then(|ps| ps.iter().find(|p| p["participantId"].as_i64() == Some(pid)))?;
    Some((part, pid))
}

/// The account's games from one match-history payload, newest first and
/// deduplicated by gameId. Games without the account's own participant are
/// dropped before deduplication, so only games that count consume a gameId
/// slot; a game without a gameId is kept and never deduplicated.
fn ordered_own_games<'a>(games: &'a [Value], puuid: &str) -> Vec<(&'a Value, &'a Value, i64)> {
    let mut ordered: Vec<&Value> = games.iter().collect();
    ordered.sort_by_key(|g| std::cmp::Reverse(g["gameCreation"].as_i64().unwrap_or(0)));
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for game in ordered {
        let Some((part, pid)) = own_participant(game, puuid) else {
            continue;
        };
        if let Some(id) = game["gameId"].as_i64() {
            if !seen.insert(id) {
                continue;
            }
        }
        out.push((game, part, pid));
    }
    out
}

/// Stat shards named in a `perks.statPerks` object, in contract order
/// [offense, flex, defense]; missing or non-positive entries are dropped.
fn stat_shards(perks: &Value) -> Vec<i64> {
    ["offense", "flex", "defense"]
        .into_iter()
        .filter_map(|key| perks["statPerks"][key].as_i64().filter(|id| *id > 0))
        .collect()
}

/// Legacy primary rune style from `stats`: `perkPrimaryStyle`, falling back
/// to the older `perkStyle` name for the same field.
fn legacy_primary_style(stats: &Value) -> Option<i64> {
    stats["perkPrimaryStyle"]
        .as_i64()
        .filter(|&v| v > 0)
        .or_else(|| stats["perkStyle"].as_i64().filter(|&v| v > 0))
}

/// Legacy rune ids `perk0..perk5` from `stats`, in slot order, dropping
/// missing or non-positive slots.
fn legacy_perk_ids(stats: &Value) -> Vec<i64> {
    (0..=5)
        .filter_map(|i| stats[format!("perk{i}")].as_i64())
        .filter(|&v| v > 0)
        .collect()
}

/// Filled item slots `item0..item6` from `stats`, in slot order.
fn item_ids(stats: &Value) -> Vec<i64> {
    (0..=6)
        .filter_map(|i| stats[format!("item{i}")].as_i64())
        .filter(|id| *id > 0)
        .collect()
}

/// Filled summoner spell slots of one participant (`spell1Id`, `spell2Id` sit
/// on the participant, not in `stats`), in slot order.
fn spell_ids(part: &Value) -> Vec<i64> {
    [part["spell1Id"].as_i64(), part["spell2Id"].as_i64()]
        .into_iter()
        .flatten()
        .filter(|id| *id > 0)
        .collect()
}

/// Total CS from the two filled minion fields; `None` when either is missing
/// or negative.
fn cs_value(stats: &Value) -> Option<i64> {
    stats["totalMinionsKilled"]
        .as_i64()
        .zip(stats["neutralMinionsKilled"].as_i64())
        .filter(|(lane, neutral)| *lane >= 0 && *neutral >= 0)
        .map(|(lane, neutral)| lane + neutral)
}

/// Inserts the shared win/KDA/CS/gold fields of one participant row, in this
/// order. Both the profile row and the match-detail participant carry exactly
/// these fields from `stats`.
fn insert_kda_cs_gold(out: &mut serde_json::Map<String, Value>, stats: &Value) {
    if let Some(w) = stats["win"].as_bool() {
        out.insert("win".into(), json!(w));
    }
    if let Some(k) = stats["kills"].as_i64() {
        out.insert("kills".into(), json!(k));
    }
    if let Some(d) = stats["deaths"].as_i64() {
        out.insert("deaths".into(), json!(d));
    }
    if let Some(a) = stats["assists"].as_i64() {
        out.insert("assists".into(), json!(a));
    }
    if let Some(cs) = cs_value(stats) {
        out.insert("cs".into(), json!(cs));
    }
    if let Some(g) = stats["goldEarned"].as_i64() {
        out.insert("gold".into(), json!(g));
    }
}

/// Pulls extra stats for a player from the LCU match history (best-effort,
/// read-only). Form is the win rate of the last 10 games. Win rate and average
/// KDA are computed on the currently picked champion, from the most recent games.
/// A missing value is left out, never invented.
pub(crate) fn parse_match_history(mh: &Value, puuid: &str, champion_id: i64) -> Value {
    let Some(games) = mh["games"]["games"].as_array() else {
        return Value::Null;
    };
    let (mut recent_w, mut recent_n, mut recent_known) = (0i64, 0i64, 0i64);
    let (mut cw, mut cl, mut cg, mut ckda) = (0i64, 0i64, 0i64, 0i64);
    let (mut ck, mut cd, mut ca) = (0i64, 0i64, 0i64);
    for (_game, part, _pid) in ordered_own_games(games, puuid) {
        let stats = &part["stats"];
        let win = stats["win"].as_bool();
        if recent_n < 10 {
            recent_n += 1;
            if let Some(win) = win {
                recent_known += 1;
                recent_w += i64::from(win);
            }
        }
        if part["championId"].as_i64() == Some(champion_id) {
            cg += 1;
            if let Some(win) = win {
                if win {
                    cw += 1;
                } else {
                    cl += 1;
                }
            }
            if let (Some(k), Some(d), Some(a)) = (
                stats["kills"].as_i64(),
                stats["deaths"].as_i64(),
                stats["assists"].as_i64(),
            ) {
                if k >= 0 && d >= 0 && a >= 0 {
                    ckda += 1;
                    ck += k;
                    cd += d;
                    ca += a;
                }
            }
        }
    }
    let mut out = json!({});
    if recent_n > 0 {
        out["recentGames"] = json!(recent_n);
        out["recentResultGames"] = json!(recent_known);
        if recent_known == recent_n {
            out["recentWinRate"] = json!(recent_w as f64 / recent_n as f64);
        }
    }
    if cg > 0 {
        out["champGames"] = json!(cg);
        out["champResultGames"] = json!(cw + cl);
        if cw + cl == cg {
            out["champWins"] = json!(cw);
            out["champLosses"] = json!(cl);
        }
        out["champKdaGames"] = json!(ckda);
        if ckda > 0 {
            out["champKda"] = json!({ "k": ck as f64 / ckda as f64, "d": cd as f64 / ckda as f64, "a": ca as f64 / ckda as f64 });
        }
    }
    out
}

/// Maps one ranked queue (solo or flex) to the frontend schema. An unranked tier
/// ("", "NONE" or "UNRANKED") gives `None`, so the whole queue is dropped. Missing
/// fields are omitted. "NA" as a division counts as missing, because Master and
/// above have no division.
pub(crate) fn ranked_queue(q: &Value) -> Option<Value> {
    let tier = q["tier"].as_str().unwrap_or("");
    if tier.is_empty() || tier == "NONE" || tier == "UNRANKED" {
        return None;
    }
    let mut e = serde_json::Map::new();
    e.insert("tier".into(), json!(tier));
    if let Some(d) = q["division"]
        .as_str()
        .filter(|x| !x.is_empty() && *x != "NA")
    {
        e.insert("division".into(), json!(d));
    }
    if let Some(lp) = q["leaguePoints"].as_i64() {
        e.insert("lp".into(), json!(lp));
    }
    if let Some(w) = q["wins"].as_i64() {
        e.insert("wins".into(), json!(w));
    }
    if let Some(l) = q["losses"].as_i64() {
        e.insert("losses".into(), json!(l));
    }
    // Previous-season end: omit the tier when it is empty, "NONE" or "UNRANKED".
    // The division depends on the tier, so insert it only when a previous-season
    // tier exists and the division is not "NA".
    if let Some(pt) = q["previousSeasonEndTier"]
        .as_str()
        .filter(|x| !x.is_empty() && *x != "NONE" && *x != "UNRANKED")
    {
        e.insert("prevSeasonEndTier".into(), json!(pt));
        if let Some(pd) = q["previousSeasonEndDivision"]
            .as_str()
            .filter(|x| !x.is_empty() && *x != "NA")
        {
            e.insert("prevSeasonEndDivision".into(), json!(pd));
        }
    }
    Some(Value::Object(e))
}

/// Maps a participant's runes to the full frontend contract:
/// `runes: { keystone, primary: [ids], secondary: [ids], primaryStyle,
/// secondaryStyle, shards: [offense, flex, defense] }`.
///
/// The LCU sends one of three shapes depending on endpoint and age. All are
/// read defensively.
///   0) Match-V5: `participants[].perks.styles[]` with `description`
///      "primaryStyle"/"subStyle". Each style's `selections[].perk` are its
///      runes (the primary style's first selection is the keystone) and its
///      `style` is the tree id. Shards come from `perks.statPerks` as in A.
///      This form is checked first; an incomplete primary style must never
///      shift secondary runes into primary slots.
///   A) Modern: `participants[].perks { perkIds[], perkPrimaryStyle,
///      perkSubStyle, statPerks { offense, flex, defense } }`. `perkIds` has
///      6 entries (runes) or 9 (runes plus shards at the end). Stat shards (ID
///      range 5000 to 5999) are always split off.
///   B) Legacy: `participants[].stats { perk0..perk5, perkPrimaryStyle
///      (or perkStyle), perkSubStyle, statPerkOffense/Flex/Defense }`, the
///      match history v1 shape.
///
/// The non-shard perks come in a fixed order: keystone, 3 primary runes, then
/// 2 secondary runes. The split is purely positional, because the LCU no longer
/// sends a tree for each rune. Shard order in the contract is
/// [offense, flex, defense], the same as the recommendation column. If nothing
/// is present, the result is `None`, so the field is omitted entirely.
pub(crate) fn parse_participant_runes(p: &Value) -> Option<Value> {
    // Match-V5 names both trees. An incomplete primary page must therefore never
    // shift secondary runes into primary slots.
    if let Some(styles) = p["perks"]["styles"]
        .as_array()
        .filter(|styles| !styles.is_empty())
    {
        let mut runes = serde_json::Map::new();
        for (description, field, style_field) in [
            ("primaryStyle", "primary", "primaryStyle"),
            ("subStyle", "secondary", "secondaryStyle"),
        ] {
            if let Some(style) = styles
                .iter()
                .find(|s| s["description"].as_str() == Some(description))
            {
                let ids: Vec<i64> = style["selections"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s["perk"].as_i64().filter(|id| *id > 0))
                    .collect();
                if field == "primary" {
                    if let Some(id) = ids.first() {
                        runes.insert("keystone".into(), json!(id));
                    }
                }
                if !ids.is_empty() {
                    runes.insert(field.into(), json!(ids));
                }
                if let Some(id) = style["style"].as_i64().filter(|id| *id > 0) {
                    runes.insert(style_field.into(), json!(id));
                }
            }
        }
        let shards = stat_shards(&p["perks"]);
        if !shards.is_empty() {
            runes.insert("shards".into(), json!(shards));
        }
        return (!runes.is_empty()).then_some(Value::Object(runes));
    }
    // Form A (modern): closed perks structure on the participant.
    let modern_ids: Vec<i64> = p["perks"]["perkIds"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_i64())
                .filter(|&v| v > 0)
                .collect()
        })
        .unwrap_or_default();
    // Form B (legacy): flat perk0..perk5 fields in stats.
    let legacy_ids = legacy_perk_ids(&p["stats"]);

    let stats = &p["stats"];
    let perks = &p["perks"];
    let (rune_ids, mut shards, primary_style, secondary_style) = if !modern_ids.is_empty() {
        // Shards can be hidden in perkIds (the 9-entry shape) or named in statPerks.
        // Read both. Duplicates are filtered below. Rune IDs sit at 8000 and up,
        // while stat shards sit in the 5000 to 5999 block. The shard test is a range
        // check, not a single >= comparison.
        let (runes, inline_shards): (Vec<i64>, Vec<i64>) = modern_ids
            .into_iter()
            .partition(|&v| !(5000..6000).contains(&v));
        let named_shards = stat_shards(perks);
        // One source wins wholesale: the named statPerks when present, else the
        // inline shards. Values within the chosen source are kept as-is (the
        // same shard in two slots is valid), so no shard is deduplicated.
        let shards = if named_shards.is_empty() {
            inline_shards
        } else {
            named_shards
        };
        (
            runes,
            shards,
            perks["perkPrimaryStyle"].as_i64().filter(|&v| v > 0),
            perks["perkSubStyle"].as_i64().filter(|&v| v > 0),
        )
    } else if !legacy_ids.is_empty() {
        // perkPrimaryStyle is the documented name in match history v1. perkStyle is
        // an older name for the same field. Accept both.
        let primary = legacy_primary_style(stats);
        let mut shards = Vec::new();
        for key in ["statPerkOffense", "statPerkFlex", "statPerkDefense"] {
            if let Some(v) = stats[key].as_i64().filter(|&v| v > 0) {
                shards.push(v);
            }
        }
        (
            legacy_ids,
            shards,
            primary,
            stats["perkSubStyle"].as_i64().filter(|&v| v > 0),
        )
    } else {
        return None;
    };
    // Cap shards at the contract length. The UI cannot show more than three, and
    // the LCU does not send more.
    shards.truncate(3);

    let mut runes = serde_json::Map::new();
    if let Some(&keystone) = rune_ids.first() {
        runes.insert("keystone".into(), json!(keystone));
    }
    // Positional split: the first 4 non-shard perks belong to the primary tree
    // (keystone plus 3 slot rows), and the next 2 to the secondary tree. Shorter
    // lists, from participants without a full rune page, are not padded. Nothing
    // is invented.
    let primary_len = rune_ids.len().min(4);
    if primary_len > 0 {
        let primary: Vec<Value> = rune_ids[..primary_len].iter().map(|&v| json!(v)).collect();
        runes.insert("primary".into(), json!(primary));
    }
    let secondary: Vec<Value> = rune_ids[primary_len..]
        .iter()
        .take(2)
        .map(|&v| json!(v))
        .collect();
    if !secondary.is_empty() {
        runes.insert("secondary".into(), json!(secondary));
    }
    if let Some(ps) = primary_style {
        runes.insert("primaryStyle".into(), json!(ps));
    }
    if let Some(ss) = secondary_style {
        runes.insert("secondaryStyle".into(), json!(ss));
    }
    if !shards.is_empty() {
        let shard_values: Vec<Value> = shards.iter().map(|&v| json!(v)).collect();
        runes.insert("shards".into(), json!(shard_values));
    }
    if runes.is_empty() {
        None
    } else {
        Some(Value::Object(runes))
    }
}

/// Maps the LCU match history to the profile list. Newest first, sorted explicitly
/// by gameCreation descending, because the LCU order is not guaranteed. See
/// `parse_match_history`. At most 50 games, matching the "last 50 games" profile
/// window of the OpenDesign reference layout. The player's own participant is
/// found through participantIdentities and participantId, as in
/// `parse_match_history`. A game without a match is dropped. A missing field is
/// omitted. CS is computed only from two filled minion fields.
pub(crate) fn parse_profile_matches(mh: &Value, puuid: &str) -> Vec<Value> {
    let Some(games) = mh["games"]["games"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (game, part, pid) in ordered_own_games(games, puuid) {
        let stats = &part["stats"];
        let mut e = serde_json::Map::new();
        e.insert("puuid".into(), json!(puuid));
        e.insert("participantId".into(), json!(pid));
        for (key, value) in [
            (
                "subteamId",
                part["playerSubteamId"]
                    .as_i64()
                    .or_else(|| stats["playerSubteamId"].as_i64()),
            ),
            (
                "placement",
                part["placement"]
                    .as_i64()
                    .or_else(|| stats["subteamPlacement"].as_i64())
                    .or_else(|| stats["placement"].as_i64()),
            ),
            ("level", stats["champLevel"].as_i64()),
            ("damageDealt", stats["totalDamageDealtToChampions"].as_i64()),
        ] {
            if let Some(value) = value {
                e.insert(key.into(), json!(value));
            }
        }
        let lane = part["timeline"]["lane"].as_str().unwrap_or("");
        let role = part["timeline"]["role"].as_str().unwrap_or("");
        let position = if role == "DUO_SUPPORT" {
            Some("SUPPORT")
        } else {
            crate::game_context::role(lane).or_else(|| crate::game_context::role(role))
        };
        let context = crate::game_context::normalize(&json!({
            "queueId": game["queueId"], "gameMode": game["gameMode"], "position": position,
        }));
        if let Some(role) = context["role"].as_str() {
            e.insert("position".into(), json!(role));
        }
        e.insert("items".into(), json!(item_ids(stats)));
        e.insert("spells".into(), json!(spell_ids(part)));
        // gameId for the expandable detail view (get_match_detail). If it is missing,
        // it is omitted and the row cannot be expanded.
        if let Some(id) = game["gameId"].as_i64() {
            e.insert("gameId".into(), json!(id));
        }
        if let Some(c) = part["championId"].as_i64() {
            e.insert("championId".into(), json!(c));
        }
        if let Some(q) = game["queueId"].as_i64() {
            e.insert("queueId".into(), json!(q));
        }
        if let Some(m) = game["gameMode"].as_str() {
            e.insert("gameMode".into(), json!(m));
        }
        insert_kda_cs_gold(&mut e, stats);
        if let Some(d) = game["gameDuration"].as_i64() {
            e.insert("durationSec".into(), json!(d));
        }
        if let Some(c) = game["gameCreation"].as_i64() {
            e.insert("createdAt".into(), json!(c));
        }
        // Runes for the row preview (keystone and minis, OpenDesign v2). Reads both
        // LCU shapes. If nothing is present, the field is omitted.
        if let Some(runes) = parse_participant_runes(part) {
            e.insert("runes".into(), runes);
        }
        out.push(Value::Object(e));
        if out.len() == 50 {
            break;
        }
    }
    out
}

/// Maps one LCU game object, from /lol-match-history/v1/games/{id} with the same
/// structure as a match history entry, to the expandable detail view. It contains
/// the metadata and ALL participants from both teams, with stats, items, spells
/// and runes. It is pure and testable. It does no I/O, since the network part
/// lives in `fetch_match_detail`. Degradation rule throughout: a missing field is
/// OMITTED, never invented. Empty or zero item, spell and perk slots are dropped.
pub(crate) fn parse_match_detail(game: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(id) = game["gameId"].as_i64() {
        out.insert("gameId".into(), json!(id));
    }
    if let Some(m) = game["gameMode"].as_str() {
        out.insert("gameMode".into(), json!(m));
    }
    if let Some(q) = game["queueId"].as_i64() {
        out.insert("queueId".into(), json!(q));
    }
    if let Some(d) = game["gameDuration"].as_i64() {
        out.insert("durationSec".into(), json!(d));
    }

    // Read the identities once. Each participant's name is resolved through them by
    // participantId, as in `parse_match_history` and `parse_profile_matches`.
    let identities = game["participantIdentities"].as_array();
    if let Some(parts) = game["participants"].as_array() {
        let list: Vec<Value> = parts
            .iter()
            .map(|p| {
                let stats = &p["stats"];
                let mut e = serde_json::Map::new();
                let pid = p["participantId"].as_i64();
                if let Some(pid) = pid {
                    e.insert("participantId".into(), json!(pid));
                }
                if let Some(t) = p["teamId"].as_i64() {
                    e.insert("teamId".into(), json!(t));
                }
                if let Some(id) = p["playerSubteamId"]
                    .as_i64()
                    .or_else(|| stats["playerSubteamId"].as_i64())
                    .filter(|id| *id > 0)
                {
                    e.insert("subteamId".into(), json!(id));
                }
                if let Some(rank) = p["placement"]
                    .as_i64()
                    .or_else(|| stats["subteamPlacement"].as_i64())
                    .or_else(|| stats["placement"].as_i64())
                    .filter(|rank| *rank > 0)
                {
                    e.insert("placement".into(), json!(rank));
                }
                if let Some(c) = p["championId"].as_i64() {
                    e.insert("championId".into(), json!(c));
                }
                // Name from participantIdentities: gameName #tagLine when both are present,
                // otherwise summonerName. If neither exists, the field is omitted.
                if let (Some(pid), Some(ids)) = (pid, identities) {
                    if let Some(player) = ids
                        .iter()
                        .find(|pi| pi["participantId"].as_i64() == Some(pid))
                        .map(|pi| &pi["player"])
                    {
                        let g = player["gameName"].as_str().filter(|s| !s.is_empty());
                        let t = player["tagLine"].as_str().filter(|s| !s.is_empty());
                        let name = match (g, t) {
                            (Some(g), Some(t)) => Some(format!("{g} #{t}")),
                            (Some(g), None) => Some(g.to_string()),
                            _ => player["summonerName"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .map(String::from),
                        };
                        if let Some(name) = name {
                            e.insert("name".into(), json!(name));
                        }
                        // PUUID per participant, so a foreign profile can be opened from
                        // the match details. If it is empty or missing, omit the field.
                        if let Some(pu) = player["puuid"].as_str().filter(|s| !s.is_empty()) {
                            e.insert("puuid".into(), json!(pu));
                        }
                        // The DB-sourced detail carries the icon the same way
                        // (profileIconId > 0); a live detail without it would
                        // show no icon where the stored one does.
                        if let Some(icon) = player["profileIconId"].as_i64().filter(|i| *i > 0) {
                            e.insert("profileIconId".into(), json!(icon));
                        }
                    }
                }
                insert_kda_cs_gold(&mut e, stats);
                // Damage to champions drives the damage bars in the team view (share of
                // team damage). totalDamageDealt is deliberately NOT used. It also counts
                // minions and monsters, so a farming jungler would look like a damage
                // carry, and the number would differ from the client's post-game screen.
                // If it is missing, the bar is omitted.
                if let Some(dmg) = stats["totalDamageDealtToChampions"].as_i64() {
                    e.insert("damageDealt".into(), json!(dmg));
                }
                if let Some(taken) = stats["totalDamageTaken"].as_i64() {
                    e.insert("damageTaken".into(), json!(taken));
                }
                if let Some(l) = stats["champLevel"].as_i64() {
                    e.insert("level".into(), json!(l));
                }
                e.insert("items".into(), json!(item_ids(stats)));
                // Summoner spells: spell1Id and spell2Id sit on the participant, NOT in
                // stats. Only filled slots (> 0), in order.
                e.insert("spells".into(), json!(spell_ids(p)));
                // Runes: an additive extension (OpenDesign v2). The old compact form
                // (primaryStyle, subStyle, perks) stays for existing consumers. The full
                // form (keystone, primary, secondary, secondaryStyle, shards, from either
                // LCU shape) comes from `parse_participant_runes` on top. If nothing is
                // found, the whole runes object is omitted.
                let mut runes = serde_json::Map::new();
                if let Some(ps) = legacy_primary_style(stats) {
                    runes.insert("primaryStyle".into(), json!(ps));
                }
                if let Some(ss) = stats["perkSubStyle"].as_i64().filter(|&v| v > 0) {
                    runes.insert("subStyle".into(), json!(ss));
                }
                let perks = legacy_perk_ids(stats);
                if !perks.is_empty() {
                    runes.insert("perks".into(), json!(perks));
                }
                if let Some(Value::Object(full)) = parse_participant_runes(p) {
                    for (key, value) in full {
                        runes.insert(key, value);
                    }
                }
                if !runes.is_empty() {
                    e.insert("runes".into(), Value::Object(runes));
                }
                Value::Object(e)
            })
            .collect();
        out.insert("participants".into(), json!(list));
    }

    Value::Object(out)
}

/// Copies the identity fields (puuid, gameName, tagLine, level, profileIconId,
/// backgroundSkinId) of an LCU summoner object into the profile schema. gameName
/// falls back to displayName, because older clients send only the combined display
/// name. A missing field is omitted. `fetch_profile` (own summoner) and
/// `build_foreign_profile` (other summoner) both use this. Both endpoints
/// (current-summoner and v2/summoners/puuid) use the same field names.
/// backgroundSkinId is the profile background image the summoner picked in the
/// League client (image 6). The field name matches the documented LCU response.
/// It still needs verification on the first live run. If it is missing, the
/// frontend uses its neutral fallback.
pub(crate) fn insert_summoner_identity(out: &mut serde_json::Map<String, Value>, summoner: &Value) {
    // The PUUID is the stable local profile ID. Riot IDs can change, so a frontend
    // cache must never merge accounts by display name. If it is empty or missing,
    // it is omitted like every other optional field.
    if let Some(puuid) = summoner["puuid"].as_str().filter(|x| !x.is_empty()) {
        out.insert("puuid".into(), json!(puuid));
    }
    if let Some(g) = summoner["gameName"]
        .as_str()
        .filter(|x| !x.is_empty())
        .or_else(|| summoner["displayName"].as_str().filter(|x| !x.is_empty()))
    {
        out.insert("gameName".into(), json!(g));
    }
    if let Some(t) = summoner["tagLine"].as_str().filter(|x| !x.is_empty()) {
        out.insert("tagLine".into(), json!(t));
    }
    if let Some(l) = summoner["summonerLevel"].as_i64() {
        out.insert("level".into(), json!(l));
    }
    if let Some(i) = summoner["profileIconId"].as_i64() {
        out.insert("profileIconId".into(), json!(i));
    }
    // The profile background image the summoner picked (image 6). It is encoded as
    // championId * 1000 + skinNum, and the frontend derives the splash URL from it.
    // If it is missing or ≤ 0, there is no background, and the frontend shows its
    // neutral fallback.
    if let Some(bg) = summoner["backgroundSkinId"].as_i64().filter(|x| *x > 0) {
        out.insert("backgroundSkinId".into(), json!(bg));
    }
}

/// Maps the champion mastery list to the top 5 by points, descending. The LCU order
/// is not guaranteed, so it is sorted explicitly. An entry without a championId is
/// dropped, since nothing is invented. level and points are each optional. It is
/// pure and testable, and both the own and the foreign profile use it.
pub(crate) fn parse_mastery_top5(mastery: &Value) -> Vec<Value> {
    let Some(arr) = mastery.as_array() else {
        return Vec::new();
    };
    let mut items: Vec<&Value> = arr.iter().collect();
    items.sort_by_key(|m| -m["championPoints"].as_i64().unwrap_or(0));
    items
        .into_iter()
        .filter_map(|m| {
            let champion_id = m["championId"].as_i64()?;
            let mut e = serde_json::Map::new();
            e.insert("championId".into(), json!(champion_id));
            if let Some(l) = m["championLevel"].as_i64() {
                e.insert("level".into(), json!(l));
            }
            if let Some(p) = m["championPoints"].as_i64() {
                e.insert("points".into(), json!(p));
            }
            Some(Value::Object(e))
        })
        .take(5)
        .collect()
}

/// Maps ranked stats in queueMap form, from /lol-ranked/v1/ranked-stats/{puuid} as
/// on the loading screen path, to { solo, flex }. Each queue goes through the same
/// `ranked_queue` mapper as the own profile. An unranked queue is dropped entirely.
/// Returns `None` when neither queue is placed. Foreign profiles use this endpoint
/// instead of current-ranked-stats (the queues array), which is why it has its own
/// decomposition. It is pure and testable.
pub(crate) fn parse_ranked_by_queuemap(ranked: &Value) -> Option<Value> {
    let mut r = serde_json::Map::new();
    if let Some(entry) = ranked_queue(&ranked["queueMap"]["RANKED_SOLO_5x5"]) {
        r.insert("solo".into(), entry);
    }
    if let Some(entry) = ranked_queue(&ranked["queueMap"]["RANKED_FLEX_SR"]) {
        r.insert("flex".into(), entry);
    }
    if r.is_empty() {
        None
    } else {
        Some(Value::Object(r))
    }
}

/// Builds a foreign summoner profile from the partial LCU replies that were already
/// fetched. The output has the SAME shape as `fetch_profile`, so the frontend
/// renderer can treat the own and foreign profiles identically. It is pure and
/// testable, with no I/O. Ranked data comes from /lol-ranked/v1/ranked-stats/{puuid}
/// in queueMap form, through `parse_ranked_by_queuemap`, instead of
/// current-ranked-stats. Mastery and matches share their decomposition with the own
/// profile. If a section is missing (None or empty), its key is omitted.
pub(crate) fn build_foreign_profile(
    summoner: &Value,
    ranked: Option<&Value>,
    mastery: Option<&Value>,
    matches: Option<&Value>,
    puuid: &str,
) -> Value {
    let mut out = serde_json::Map::new();
    insert_summoner_identity(&mut out, summoner);
    if let Some(ranked) = ranked {
        if let Some(r) = parse_ranked_by_queuemap(ranked) {
            out.insert("ranked".into(), r);
        }
    }
    if let Some(mastery) = mastery {
        let list = parse_mastery_top5(mastery);
        if !list.is_empty() {
            out.insert("mastery".into(), json!(list));
        }
    }
    if let Some(matches) = matches {
        let list = parse_profile_matches(matches, puuid);
        if !list.is_empty() {
            out.insert("matches".into(), json!(list));
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn profile_rows_deduplicate_valid_account_matches_and_keep_missing_stats_absent() {
        let partial = json!({
            "gameId": 1, "gameCreation": 10, "gameDuration": 600,
            "queueId": 1740, "gameMode": "CHERRY",
            "participantIdentities": [{ "participantId": 7, "player": { "puuid": "me", "gameName": "Own" } }],
            "participants": [{ "participantId": 7, "championId": 103, "playerSubteamId": 3,
                "timeline": { "lane": "TOP" }, "stats": { "subteamPlacement": 2, "totalMinionsKilled": 40, "item0": 999999 }
            }]
        });
        let malformed = json!({ "gameId": 2, "participants": [{ "stats": { "kills": 99 } }] });
        let mh = json!({ "games": { "games": [partial.clone(), partial.clone(), malformed] } });
        let rows = parse_profile_matches(&mh, "me");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["participantId"], 7);
        assert_eq!(rows[0]["puuid"], "me");
        assert_eq!(rows[0]["placement"], 2);
        assert_eq!(rows[0]["subteamId"], 3);
        assert_eq!(rows[0]["items"], json!([999999]));
        for field in ["win", "cs", "position", "kills", "damageDealt"] {
            assert!(rows[0].get(field).is_none(), "{field}");
        }
        assert!(parse_profile_matches(&mh, "other").is_empty());
        let detail = parse_match_detail(&partial);
        assert_eq!(detail["participants"][0]["name"], "Own");
        assert!(detail["participants"][0].get("cs").is_none());
        let form = parse_match_history(&mh, "me", 103);
        assert_eq!(form["recentGames"], 1);
        assert_eq!(form["recentResultGames"], 0);
        assert!(form.get("recentWinRate").is_none());
        assert!(form.get("champKda").is_none());
    }

    #[test]
    fn runes_legacy_stats_form_maps_full_contract() {
        // Match history v1: perk0..5, perkPrimaryStyle and perkSubStyle, plus one
        // statPerk field each. Expected: keystone, primary and secondary split by
        // position, and shards in contract order [offense, flex, defense].
        let p = json!({
            "stats": {
                "perk0": 8005, "perk1": 8009, "perk2": 9104,
                "perk3": 8014, "perk4": 8126, "perk5": 8138,
                "perkPrimaryStyle": 8000, "perkSubStyle": 8100,
                "statPerkOffense": 5008, "statPerkFlex": 5007, "statPerkDefense": 5001
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["keystone"], json!(8005));
        assert_eq!(out["primary"], json!([8005, 8009, 9104, 8014]));
        assert_eq!(out["secondary"], json!([8126, 8138]));
        assert_eq!(out["primaryStyle"], json!(8000));
        assert_eq!(out["secondaryStyle"], json!(8100));
        assert_eq!(out["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn runes_modern_perks_form_maps_full_contract() {
        // Modern shape: participants[].perks { perkIds, perkPrimaryStyle,
        // perkSubStyle, statPerks }. Same starting point, different field names.
        let p = json!({
            "perks": {
                "perkIds": [8112, 8126, 8138, 8135, 8009, 8014],
                "perkPrimaryStyle": 8100,
                "perkSubStyle": 8000,
                "statPerks": { "offense": 5005, "flex": 5013, "defense": 5002 }
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["keystone"], json!(8112));
        assert_eq!(out["primary"], json!([8112, 8126, 8138, 8135]));
        assert_eq!(out["secondary"], json!([8009, 8014]));
        assert_eq!(out["primaryStyle"], json!(8100));
        assert_eq!(out["secondaryStyle"], json!(8000));
        assert_eq!(out["shards"], json!([5005, 5013, 5002]));
    }

    #[test]
    fn runes_modern_nine_entry_perk_ids_inline_shards() {
        // 9-entry perkIds shape: shards (IDs >= 5000) sit at the end of the list and
        // must be split off instead of landing as runes.
        let p = json!({
            "perks": {
                "perkIds": [8005, 8009, 9104, 8014, 8126, 8138, 5008, 5007, 5001],
                "perkPrimaryStyle": 8000,
                "perkSubStyle": 8100
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["primary"], json!([8005, 8009, 9104, 8014]));
        assert_eq!(out["secondary"], json!([8126, 8138]));
        assert_eq!(out["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn runes_legacy_perk_style_alias_is_accepted() {
        // The older stats shape names the primary field only perkStyle. It has the
        // same meaning and must be read too.
        let p = json!({
            "stats": {
                "perk0": 8112, "perk1": 8126, "perk2": 8138, "perk3": 8135,
                "perk4": 8009, "perk5": 8014,
                "perkStyle": 8100, "perkSubStyle": 8000
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["primaryStyle"], json!(8100));
        assert_eq!(out["secondaryStyle"], json!(8000));
        assert!(
            out.get("shards").is_none(),
            "ohne statPerks kein shards-Feld"
        );
    }

    #[test]
    fn runes_partial_page_is_not_padded() {
        // Only a keystone, for example after a remake: primary = [keystone], no
        // secondary, and nothing padded.
        let p =
            json!({ "stats": { "perk0": 8214, "perkPrimaryStyle": 8200, "perkSubStyle": 8000 } });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["keystone"], json!(8214));
        assert_eq!(out["primary"], json!([8214]));
        assert!(out.get("secondary").is_none());
    }

    #[test]
    fn runes_missing_everything_is_none() {
        assert!(parse_participant_runes(&json!({})).is_none());
        assert!(parse_participant_runes(&json!({ "stats": { "kills": 3 } })).is_none());
        // A perkIds list with only zero values does not count as a rune page.
        assert!(parse_participant_runes(&json!({ "perks": { "perkIds": [0, 0] } })).is_none());
    }

    #[test]
    fn profile_matches_carry_runes_for_row_preview() {
        // Profile list rows must carry the rune preview fields (OpenDesign v2). This
        // test uses the legacy shape that match history v1 returns.
        let mh = json!({
            "games": { "games": [
                {
                    "gameId": 51,
                    "gameCreation": 1_750_000_000_000i64,
                    "participantIdentities": [
                        { "participantId": 7, "player": { "puuid": "pu-own" } }
                    ],
                    "participants": [
                        {
                            "participantId": 7, "championId": 222,
                            "stats": {
                                "win": true, "kills": 4, "deaths": 1, "assists": 9,
                                "totalMinionsKilled": 200,
                                "perk0": 8005, "perk1": 8009, "perk2": 9104,
                                "perk3": 8014, "perk4": 8126, "perk5": 8138,
                                "perkPrimaryStyle": 8000, "perkSubStyle": 8100,
                                "statPerkOffense": 5008, "statPerkFlex": 5007,
                                "statPerkDefense": 5001
                            }
                        }
                    ]
                }
            ]}
        });
        let rows = parse_profile_matches(&mh, "pu-own");
        assert_eq!(rows.len(), 1);
        let runes = &rows[0]["runes"];
        assert_eq!(runes["keystone"], json!(8005));
        assert_eq!(runes["primary"], json!([8005, 8009, 9104, 8014]));
        assert_eq!(runes["secondary"], json!([8126, 8138]));
        assert_eq!(runes["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn match_detail_runestack_keeps_legacy_and_adds_full_contract() {
        // The detail contract is additive: primaryStyle, subStyle and perks (old), plus
        // keystone, primary, secondary, secondaryStyle and shards (new). The unchanged
        // contract test in game_watcher keeps reading the old fields.
        let game = json!({
            "gameId": 9,
            "participants": [
                {
                    "participantId": 1, "teamId": 100, "championId": 222,
                    "perks": {
                        "perkIds": [8005, 8009, 9104, 8014, 8126, 8138],
                        "perkPrimaryStyle": 8000, "perkSubStyle": 8100,
                        "statPerks": { "offense": 5008, "flex": 5007, "defense": 5001 }
                    },
                    "stats": {
                        "win": true,
                        "perk0": 8005, "perk1": 8009, "perk2": 9104,
                        "perk3": 8014, "perk4": 8126, "perk5": 8138,
                        "perkPrimaryStyle": 8000, "perkSubStyle": 8100
                    }
                }
            ]
        });
        let out = parse_match_detail(&game);
        let runes = &out["participants"][0]["runes"];
        // Old fields, kept for existing consumers:
        assert_eq!(runes["primaryStyle"], json!(8000));
        assert_eq!(runes["subStyle"], json!(8100));
        assert_eq!(runes["perks"], json!([8005, 8009, 9104, 8014, 8126, 8138]));
        // New full form:
        assert_eq!(runes["keystone"], json!(8005));
        assert_eq!(runes["secondary"], json!([8126, 8138]));
        assert_eq!(runes["secondaryStyle"], json!(8100));
        assert_eq!(runes["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn match_detail_modern_only_participant_gets_full_contract_without_legacy() {
        // A participant with ONLY the modern perks shape: the old fields are then
        // absent entirely (nothing is mixed or invented), and the new full form is present.
        let game = json!({
            "gameId": 10,
            "participants": [
                {
                    "participantId": 2, "teamId": 200, "championId": 103,
                    "perks": {
                        "perkIds": [8112, 8126, 8138, 8135, 8009, 8014],
                        "perkPrimaryStyle": 8100, "perkSubStyle": 8000
                    }
                }
            ]
        });
        let out = parse_match_detail(&game);
        let runes = &out["participants"][0]["runes"];
        assert!(runes.get("perks").is_none(), "keine Legacy-perks erfinden");
        assert!(runes.get("subStyle").is_none());
        assert_eq!(runes["keystone"], json!(8112));
        assert_eq!(runes["primary"], json!([8112, 8126, 8138, 8135]));
        assert_eq!(runes["secondary"], json!([8009, 8014]));
        assert_eq!(runes["primaryStyle"], json!(8100));
        assert_eq!(runes["secondaryStyle"], json!(8000));
    }

    #[test]
    fn runes_match_v5_styles_form_maps_full_contract() {
        // Match-V5 shape: perks.styles[] naming both trees by description, each
        // style's selections are its runes and `style` is the tree id.
        let p = json!({
            "perks": {
                "styles": [
                    { "description": "primaryStyle", "style": 8000, "selections": [
                        { "perk": 8005 }, { "perk": 8009 }, { "perk": 9104 }, { "perk": 8014 }
                    ]},
                    { "description": "subStyle", "style": 8100, "selections": [
                        { "perk": 8126 }, { "perk": 8138 }
                    ]}
                ],
                "statPerks": { "offense": 5008, "flex": 5007, "defense": 5001 }
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["keystone"], json!(8005));
        assert_eq!(out["primary"], json!([8005, 8009, 9104, 8014]));
        assert_eq!(out["secondary"], json!([8126, 8138]));
        assert_eq!(out["primaryStyle"], json!(8000));
        assert_eq!(out["secondaryStyle"], json!(8100));
        assert_eq!(out["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn match_detail_drops_empty_spell_slots() {
        let game = json!({
            "gameId": 11,
            "participants": [
                { "participantId": 1, "spell1Id": 4, "spell2Id": 0, "stats": {} }
            ]
        });
        let out = parse_match_detail(&game);
        assert_eq!(out["participants"][0]["spells"], json!([4]));
    }

    #[test]
    fn summoner_identity_drops_nonpositive_background() {
        let mut out = serde_json::Map::new();
        insert_summoner_identity(&mut out, &json!({ "puuid": "me", "backgroundSkinId": 0 }));
        assert!(out.get("backgroundSkinId").is_none());

        let mut out = serde_json::Map::new();
        insert_summoner_identity(
            &mut out,
            &json!({ "puuid": "me", "backgroundSkinId": 12345 }),
        );
        assert_eq!(out["backgroundSkinId"], json!(12345));
    }

    #[test]
    fn mastery_top5_filters_missing_champion_before_the_cap() {
        // The highest-points entry has no championId; the cap must apply after
        // filtering, so five valid entries survive instead of four.
        let mastery = json!([
            { "championPoints": 100 },
            { "championId": 1, "championPoints": 90 },
            { "championId": 2, "championPoints": 80 },
            { "championId": 3, "championPoints": 70 },
            { "championId": 4, "championPoints": 60 },
            { "championId": 5, "championPoints": 50 },
            { "championId": 6, "championPoints": 40 }
        ]);
        let out = parse_mastery_top5(&mastery);
        let ids: Vec<i64> = out
            .iter()
            .map(|e| e["championId"].as_i64().unwrap())
            .collect();
        assert_eq!(ids, vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn match_detail_carries_the_identity_profile_icon() {
        // The DB path emits profileIconId > 0 per participant; the live-LCU
        // detail must carry the same field from the identity, and omit it at 0.
        let game = json!({
            "gameId": 12,
            "participantIdentities": [
                { "participantId": 1, "player": { "puuid": "a", "profileIconId": 1234 } },
                { "participantId": 2, "player": { "puuid": "b", "profileIconId": 0 } }
            ],
            "participants": [
                { "participantId": 1, "stats": {} },
                { "participantId": 2, "stats": {} }
            ]
        });
        let out = parse_match_detail(&game);
        assert_eq!(out["participants"][0]["profileIconId"], json!(1234));
        assert!(out["participants"][1].get("profileIconId").is_none());
    }
    /// Minimal game in the LCU match-history format. It has only the fields that
    /// parse_profile_matches reads.
    fn game(creation: i64, pid: i64, puuid: &str, champ: i64, win: bool) -> Value {
        json!({
            "gameCreation": creation,
            "gameDuration": 1800,
            "queueId": 450,
            "gameMode": "ARAM",
            "participantIdentities": [
                { "participantId": pid, "player": { "puuid": puuid } }
            ],
            "participants": [
                { "participantId": pid, "championId": champ, "stats": {
                    "win": win, "kills": 5, "deaths": 3, "assists": 10,
                    "totalMinionsKilled": 120, "neutralMinionsKilled": 60,
                    "goldEarned": 12000
                }}
            ]
        })
    }

    #[test]
    fn profile_matches_sorted_newest_first_and_mapped() {
        // Deliberately unsorted input. The output must still be sorted by
        // gameCreation, descending.
        let mh = json!({ "games": { "games": [
            game(1000, 1, "ME", 111, true),
            game(3000, 1, "ME", 333, false),
            game(2000, 1, "ME", 222, true),
        ]}});
        let out = parse_profile_matches(&mh, "ME");
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["championId"], json!(333));
        assert_eq!(out[1]["championId"], json!(222));
        assert_eq!(out[2]["championId"], json!(111));
        // Check the full field mapping on the newest game.
        assert_eq!(out[0]["queueId"], json!(450));
        assert_eq!(out[0]["gameMode"], json!("ARAM"));
        assert_eq!(out[0]["win"], json!(false));
        assert_eq!(out[0]["kills"], json!(5));
        assert_eq!(out[0]["deaths"], json!(3));
        assert_eq!(out[0]["assists"], json!(10));
        assert_eq!(out[0]["cs"], json!(180)); // 120 + 60
        assert_eq!(out[0]["gold"], json!(12000));
        assert_eq!(out[0]["durationSec"], json!(1800));
        assert_eq!(out[0]["createdAt"], json!(3000));
    }

    #[test]
    fn profile_matches_omits_missing_fields_but_computes_cs() {
        // No goldEarned, no gameMode, and only one minion field present.
        let mut mh = json!({ "games": { "games": [
            {
                "gameCreation": 5000,
                "gameDuration": 900,
                "queueId": 400,
                "participantIdentities": [
                    { "participantId": 7, "player": { "puuid": "ME" } }
                ],
                "participants": [
                    { "participantId": 7, "championId": 99, "stats": {
                        "win": true, "kills": 1, "deaths": 2, "assists": 3,
                        "totalMinionsKilled": 50
                    }}
                ]
            }
        ]}});
        let out = parse_profile_matches(&mh, "ME");
        assert_eq!(out.len(), 1);
        let m = &out[0];
        assert!(
            m.get("gold").is_none(),
            "gold muss fehlen, wenn nicht geliefert"
        );
        assert!(
            m.get("gameMode").is_none(),
            "gameMode muss fehlen, wenn nicht geliefert"
        );
        assert!(
            m.get("cs").is_none(),
            "a missing neutral count is not a measured zero"
        );
        mh["games"]["games"][0]["participants"][0]["stats"]["neutralMinionsKilled"] = json!(0);
        assert_eq!(
            parse_profile_matches(&mh, "ME")[0]["cs"],
            json!(50),
            "50 + an observed zero"
        );
        mh["games"]["games"][0]["participants"][0]["stats"]["totalMinionsKilled"] = json!(0);
        assert_eq!(
            parse_profile_matches(&mh, "ME")[0]["cs"],
            json!(0),
            "two observed zero counts stay zero"
        );
        assert_eq!(m["championId"], json!(99));
    }

    #[test]
    fn profile_matches_skips_games_without_own_participant() {
        let mh = json!({ "games": { "games": [
            game(1000, 1, "SOMEONE_ELSE", 111, true),
        ]}});
        assert!(parse_profile_matches(&mh, "ME").is_empty());
    }

    #[test]
    fn profile_matches_capped_at_50() {
        let games: Vec<Value> = (0..60)
            .map(|i| game(1000 + i, 1, "ME", 100 + i, true))
            .collect();
        let mh = json!({ "games": { "games": games }});
        let out = parse_profile_matches(&mh, "ME");
        assert_eq!(out.len(), 50);
        // Newest first: gameCreation 1059 gives championId 159.
        assert_eq!(out[0]["championId"], json!(159));
    }

    #[test]
    fn profile_matches_empty_when_no_games_array() {
        assert!(parse_profile_matches(&json!({}), "ME").is_empty());
    }

    #[test]
    fn profile_matches_carries_game_id_when_present() {
        // gameId must be passed through for the expandable row. If it is missing, the field stays absent.
        let mut g = game(1000, 1, "ME", 111, true);
        g["gameId"] = json!(555000);
        let mh = json!({ "games": { "games": [g, game(2000, 1, "ME", 222, false)] }});
        let out = parse_profile_matches(&mh, "ME");
        // The newest game (2000) has no gameId, so the field is absent. The older game has one.
        assert!(out[0].get("gameId").is_none(), "kein gameId ⇒ Feld fehlt");
        assert_eq!(out[1]["gameId"], json!(555000));
    }

    #[test]
    fn match_detail_maps_full_contract() {
        // Two participants from different teams, fully populated. Checks the whole
        // contract: items drop empty slots, rune shape, both name variants, the cs
        // total, and spells on the participant.
        let game = json!({
            "gameId": 987654,
            "gameMode": "CLASSIC",
            "queueId": 420,
            "gameDuration": 1800,
            "participantIdentities": [
                { "participantId": 1, "player": { "gameName": "Alpha", "tagLine": "EUW", "puuid": "puuid-alpha" } },
                { "participantId": 2, "player": { "summonerName": "BravoLegacy" } }
            ],
            "participants": [
                {
                    "participantId": 1, "teamId": 100, "championId": 266,
                    "spell1Id": 4, "spell2Id": 12,
                    "stats": {
                        "win": true, "kills": 1, "deaths": 2, "assists": 3,
                        "totalMinionsKilled": 150, "neutralMinionsKilled": 50,
                        "goldEarned": 12000, "champLevel": 18,
                        "item0": 1055, "item1": 3078, "item2": 3111,
                        "item3": 0, "item4": 0, "item5": 0, "item6": 3340,
                        "perkPrimaryStyle": 8000, "perkSubStyle": 8100,
                        "perk0": 8005, "perk1": 9111, "perk2": 9104,
                        "perk3": 8014, "perk4": 8009, "perk5": 8017
                    }
                },
                {
                    "participantId": 2, "teamId": 200, "championId": 103,
                    "spell1Id": 4, "spell2Id": 0,
                    "stats": {
                        "win": false, "kills": 7, "deaths": 4, "assists": 8,
                        "totalMinionsKilled": 200, "neutralMinionsKilled": 0,
                        "goldEarned": 13500, "champLevel": 17,
                        "item0": 6653, "item1": 0, "item2": 0,
                        "item3": 0, "item4": 0, "item5": 0, "item6": 0,
                        "perkPrimaryStyle": 8200, "perkSubStyle": 8000,
                        "perk0": 8214
                    }
                }
            ]
        });
        let out = parse_match_detail(&game);
        assert_eq!(out["gameId"], json!(987654));
        assert_eq!(out["gameMode"], json!("CLASSIC"));
        assert_eq!(out["queueId"], json!(420));
        assert_eq!(out["durationSec"], json!(1800));
        let ps = out["participants"].as_array().expect("participants");
        assert_eq!(ps.len(), 2);

        let p1 = &ps[0];
        assert_eq!(p1["participantId"], json!(1));
        assert_eq!(p1["teamId"], json!(100));
        assert_eq!(p1["championId"], json!(266));
        assert_eq!(p1["name"], json!("Alpha #EUW")); // gameName #tagLine
        assert_eq!(p1["puuid"], json!("puuid-alpha"));
        assert_eq!(p1["win"], json!(true));
        assert_eq!(p1["cs"], json!(200)); // 150 + 50
        assert_eq!(p1["gold"], json!(12000));
        assert_eq!(p1["level"], json!(18));
        // Only filled item slots (> 0), in slot order. Empty slots 3 to 5 are dropped.
        // The filled trinket slot 6 (3340) stays at the end.
        assert_eq!(p1["items"], json!([1055, 3078, 3111, 3340]));
        assert_eq!(p1["spells"], json!([4, 12]));
        assert_eq!(p1["runes"]["primaryStyle"], json!(8000));
        assert_eq!(p1["runes"]["subStyle"], json!(8100));
        assert_eq!(
            p1["runes"]["perks"],
            json!([8005, 9111, 9104, 8014, 8009, 8017])
        );

        let p2 = &ps[1];
        assert_eq!(p2["teamId"], json!(200));
        assert_eq!(p2["name"], json!("BravoLegacy")); // falls back to summonerName
        assert!(
            p2.get("puuid").is_none(),
            "kein puuid in der Identität ⇒ Feld fehlt"
        );
        assert_eq!(p2["win"], json!(false));
        assert_eq!(p2["cs"], json!(200)); // 200 + 0 (neutralMinionsKilled 0)
        assert_eq!(p2["items"], json!([6653])); // only one filled slot
        assert_eq!(p2["spells"], json!([4])); // spell2Id 0 is dropped
        assert_eq!(p2["runes"]["perks"], json!([8214])); // perk1 to perk5 missing, so only perk0
    }

    #[test]
    fn match_detail_omits_missing_fields_without_panic() {
        // A participant with no stats object and no identity. Scalar stats keys are
        // dropped, runes and cs are absent, and items and spells are empty. No panic.
        let mut game = json!({
            "gameId": 1,
            "participants": [
                { "participantId": 1, "teamId": 100, "championId": 42 }
            ]
        });
        let out = parse_match_detail(&game);
        assert_eq!(out["gameId"], json!(1));
        assert!(out.get("gameMode").is_none(), "gameMode muss fehlen");
        assert!(out.get("queueId").is_none(), "queueId muss fehlen");
        let p = &out["participants"][0];
        assert_eq!(p["championId"], json!(42));
        assert!(p.get("win").is_none(), "win muss fehlen ohne stats");
        assert!(p.get("gold").is_none(), "gold muss fehlen ohne stats");
        assert!(p.get("level").is_none(), "level muss fehlen ohne stats");
        assert!(p.get("name").is_none(), "name muss fehlen ohne Identität");
        assert!(p.get("runes").is_none(), "runes muss ganz wegfallen");
        assert!(
            p.get("cs").is_none(),
            "missing minion counts are not a measured zero"
        );
        assert_eq!(p["items"], json!([])); // no items
        assert_eq!(p["spells"], json!([])); // no spells
        game["participants"][0]["stats"] =
            json!({ "totalMinionsKilled": 0, "neutralMinionsKilled": 0 });
        assert_eq!(parse_match_detail(&game)["participants"][0]["cs"], json!(0));
    }

    #[test]
    fn ranked_queue_omits_unranked_and_na_division() {
        assert!(ranked_queue(&json!({ "tier": "" })).is_none());
        assert!(ranked_queue(&json!({ "tier": "NONE" })).is_none());
        assert!(ranked_queue(&json!({ "tier": "UNRANKED" })).is_none());

        let master = ranked_queue(&json!({
            "tier": "MASTER", "division": "NA", "leaguePoints": 320,
            "wins": 90, "losses": 70
        }))
        .expect("ranked");
        assert_eq!(master["tier"], json!("MASTER"));
        assert!(
            master.get("division").is_none(),
            "NA-Division muss wegfallen"
        );
        assert_eq!(master["lp"], json!(320));

        let gold = ranked_queue(&json!({
            "tier": "GOLD", "division": "II", "leaguePoints": 45,
            "wins": 120, "losses": 110
        }))
        .expect("ranked");
        assert_eq!(gold["division"], json!("II"));
        assert_eq!(gold["wins"], json!(120));
        assert_eq!(gold["losses"], json!(110));

        // Previous season: tier and division are taken over.
        let placed = ranked_queue(&json!({
            "tier": "DIAMOND", "division": "IV", "leaguePoints": 12,
            "previousSeasonEndTier": "PLATINUM", "previousSeasonEndDivision": "I"
        }))
        .expect("ranked");
        assert_eq!(placed["prevSeasonEndTier"], json!("PLATINUM"));
        assert_eq!(placed["prevSeasonEndDivision"], json!("I"));

        // Previous season "NONE": the tier is dropped. The division depends on the tier, so
        // it is dropped too, even though it is set.
        let no_prev = ranked_queue(&json!({
            "tier": "GOLD", "division": "II",
            "previousSeasonEndTier": "NONE", "previousSeasonEndDivision": "IV"
        }))
        .expect("ranked");
        assert!(
            no_prev.get("prevSeasonEndTier").is_none(),
            "NONE-Vorsaison-Tier weg"
        );
        assert!(
            no_prev.get("prevSeasonEndDivision").is_none(),
            "Division ohne Vorsaison-Tier weg"
        );

        // Previous-season tier is present and division is "NA" (Master and above). Only the tier remains.
        let na_div = ranked_queue(&json!({
            "tier": "GOLD", "division": "I",
            "previousSeasonEndTier": "MASTER", "previousSeasonEndDivision": "NA"
        }))
        .expect("ranked");
        assert_eq!(na_div["prevSeasonEndTier"], json!("MASTER"));
        assert!(
            na_div.get("prevSeasonEndDivision").is_none(),
            "NA-Vorsaison-Division weg"
        );
    }

    #[test]
    fn ranked_by_queuemap_maps_solo_and_flex() {
        let ranked = json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "PLATINUM", "division": "IV", "leaguePoints": 20, "wins": 10, "losses": 5 }
        }});
        let r = parse_ranked_by_queuemap(&ranked).expect("ranked");
        assert_eq!(r["solo"]["tier"], json!("PLATINUM"));
        assert_eq!(r["solo"]["division"], json!("IV"));
        assert!(r.get("flex").is_none(), "keine Flex-Queue ⇒ Key fehlt");
        // No queueMap, or both queues unranked, gives None. The whole ranked block is dropped.
        assert!(parse_ranked_by_queuemap(&json!({})).is_none());
        assert!(parse_ranked_by_queuemap(&json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "NONE" }, "RANKED_FLEX_SR": {}
        }}))
        .is_none());
    }

    #[test]
    fn mastery_top5_sorts_by_points_and_caps() {
        // Deliberately unsorted, with more than 5 entries. The result is the top 5 by points, descending.
        let mastery = json!([
            { "championId": 1, "championLevel": 3, "championPoints": 100 },
            { "championId": 2, "championLevel": 7, "championPoints": 900 },
            { "championId": 3, "championLevel": 5, "championPoints": 500 },
            { "championId": 4, "championLevel": 4, "championPoints": 400 },
            { "championId": 5, "championLevel": 6, "championPoints": 600 },
            { "championId": 6, "championLevel": 2, "championPoints": 50 },
        ]);
        let out = parse_mastery_top5(&mastery);
        assert_eq!(out.len(), 5);
        assert_eq!(out[0]["championId"], json!(2)); // 900 points first
        assert_eq!(out[0]["points"], json!(900));
        assert_eq!(out[0]["level"], json!(7));
        // Top 5 by points: 900, 600, 500, 400, 100. The sixth entry (50 points) is dropped.
        // 100 points is the lowest of the top 5.
        assert_eq!(out[4]["championId"], json!(1));
        // An entry without championId is dropped (nothing invented), and nothing panics.
        let sparse = parse_mastery_top5(&json!([{ "championPoints": 10 }]));
        assert!(sparse.is_empty());
        assert!(parse_mastery_top5(&json!({})).is_empty()); // no array gives empty
    }

    #[test]
    fn foreign_profile_maps_full_contract() {
        // A foreign profile with every section has the same shape as the own profile:
        // identity, ranked { solo, flex }, mastery (sorted), and matches.
        let summoner = json!({
            "puuid": "ME", "gameName": "Alpha", "tagLine": "EUW",
            "summonerLevel": 250, "profileIconId": 4321, "summonerId": 777
        });
        let ranked = json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "GOLD", "division": "II", "leaguePoints": 45, "wins": 120, "losses": 110 },
            "RANKED_FLEX_SR": { "tier": "SILVER", "division": "I", "leaguePoints": 12, "wins": 30, "losses": 25 }
        }});
        let mastery = json!([
            { "championId": 10, "championLevel": 5, "championPoints": 100_000 },
            { "championId": 20, "championLevel": 7, "championPoints": 200_000 }
        ]);
        let matches = json!({ "games": { "games": [
            game(3000, 1, "ME", 333, false),
            game(1000, 1, "ME", 111, true)
        ]}});
        let out = build_foreign_profile(
            &summoner,
            Some(&ranked),
            Some(&mastery),
            Some(&matches),
            "ME",
        );
        // Identity uses the same field names as the own profile. The puuid stays the
        // stable local cache ID, even though the name and tag can change.
        assert_eq!(out["puuid"], json!("ME"));
        assert_eq!(out["gameName"], json!("Alpha"));
        assert_eq!(out["tagLine"], json!("EUW"));
        assert_eq!(out["level"], json!(250));
        assert_eq!(out["profileIconId"], json!(4321));
        // Ranked solo and flex go through the shared ranked_queue mapper.
        assert_eq!(out["ranked"]["solo"]["tier"], json!("GOLD"));
        assert_eq!(out["ranked"]["solo"]["lp"], json!(45));
        assert_eq!(out["ranked"]["flex"]["tier"], json!("SILVER"));
        // Mastery sorted by points, descending (200k before 100k).
        assert_eq!(out["mastery"][0]["championId"], json!(20));
        assert_eq!(out["mastery"][1]["championId"], json!(10));
        // Matches, newest first (gameCreation 3000 gives championId 333).
        assert_eq!(out["matches"].as_array().expect("matches").len(), 2);
        assert_eq!(out["matches"][0]["championId"], json!(333));
    }

    #[test]
    fn foreign_profile_omits_missing_sections_without_panic() {
        // Identity without name fields, and every extra section empty or None. The result
        // is an empty object with no section keys, and nothing panics.
        let summoner = json!({ "puuid": "ME", "summonerId": 0 });
        let out = build_foreign_profile(&summoner, None, None, None, "ME");
        assert_eq!(out["puuid"], json!("ME"));
        assert!(out.get("gameName").is_none());
        assert!(out.get("tagLine").is_none());
        assert!(out.get("level").is_none());
        assert!(out.get("profileIconId").is_none());
        assert!(out.get("ranked").is_none());
        assert!(out.get("mastery").is_none());
        assert!(out.get("matches").is_none());

        // Sections that are present but empty (unranked, empty mastery, no games array) are
        // also dropped. Nothing is invented, and nothing panics.
        let ranked = json!({ "queueMap": { "RANKED_SOLO_5x5": { "tier": "NONE" } } });
        let out = build_foreign_profile(
            &summoner,
            Some(&ranked),
            Some(&json!([])),
            Some(&json!({})),
            "ME",
        );
        assert!(out.get("ranked").is_none());
        assert!(out.get("mastery").is_none());
        assert!(out.get("matches").is_none());
    }
}
