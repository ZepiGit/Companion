//! The champion select part of the topbar: the compact lane line `#champ-vs`
//! and the matchup chips `#banner-matchup` (`refreshBannerMatchup` of
//! ui/main.js with `LiveMatchup.renderBanner` of ui/live-matchup.js), and the
//! second banner line `#phase` (`applyBannerSecondLine`).

use serde_json::Value;

use crate::assets_url::{champ_id, Assets};
use crate::draft::live_matchup::{self, LaneKind, LiveMatch, Slot};
use crate::format::{fmt_time, pct};
use crate::i18n::{t, Lang};
use crate::shell::Mode;

use super::session::{DraftSession, Env};
use super::view::{ImgView, Tagged};

/// One `champChip` of the matchup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchupChip {
    pub icon: ImgView,
    pub name: String,
    pub role: Option<String>,
    /// The win rate badge (`mu-wr good|bad`).
    pub wr: Option<Tagged>,
    /// The badge's title.
    pub wr_title: String,
}

/// `#banner-matchup` when it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchupView {
    pub own: MatchupChip,
    pub partner: Option<MatchupChip>,
    pub vs: String,
    pub opponents: Vec<MatchupChip>,
}

/// The four topbar nodes the champ select touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannerView {
    /// `#champ`.
    pub champ: String,
    /// `#champ-vs`; `None` hides it.
    pub vs: Option<String>,
    /// `#banner-matchup`; `None` hides it.
    pub matchup: Option<MatchupView>,
    /// `#phase`; empty hides it.
    pub phase: String,
}

const SR_ROLES: [&str; 5] = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];

// Unlike js_value::number_simple_opt, a boolean and ""/" " are NaN here, not 1/0.
fn js_number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(f64::NAN),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}

/// The slots of `entries` in order, skipping the ids the filter drops
/// (`id != 0 && !isNaN(id)` after `Number(championId)`).
fn enemy_slots<'a>(entries: impl Iterator<Item = &'a Value>, role: &str) -> Vec<Slot> {
    entries
        .map(|entry| js_number(entry.get("championId")))
        .filter(|id| *id != 0.0 && !id.is_nan())
        .map(|id| Slot {
            id: id as i64,
            role: role.to_owned(),
        })
        .collect()
}

/// The catalog name of `id`, resolved through `Assets::champ_by_id` (a
/// 60000+ display id answers for its base champion).
fn catalog_name(assets: &Assets, id: i64) -> Option<String> {
    assets
        .champ_by_id(id)
        .map(|champ| champ.name.clone())
        .filter(|name| !name.is_empty())
}

/// `roleLabel(role)` of ui/live-matchup.js.
fn role_label(role: &str, lang: Lang) -> String {
    let key = match role {
        "TOP" => Some("pos.top"),
        "JUNGLE" => Some("pos.jungle"),
        "MID" => Some("pos.mid"),
        "ADC" | "BOTTOM" => Some("pos.adc"),
        "SUPPORT" | "UTILITY" => Some("pos.sup"),
        _ => None,
    };
    match key {
        Some(key) => t(key, lang).into_owned(),
        None => role.to_owned(),
    }
}

/// The lane label of the versus line: `role_label`, plus `MIDDLE` (the
/// spelling the live event uses) read as the mid lane. Only the versus
/// line maps it; the chip keeps the raw spelling.
fn versus_label(role: &str, lang: Lang) -> String {
    match role {
        "MIDDLE" => t("pos.mid", lang).into_owned(),
        other => role_label(other, lang),
    }
}

/// `champChip(entry, withRole, wr)`.
fn chip(assets: &Assets, lang: Lang, slot: &Slot, with_role: bool, wr: Option<f64>) -> MatchupChip {
    let name = catalog_name(assets, slot.id);
    MatchupChip {
        icon: ImgView {
            src: assets.champ_icon_url(slot.id),
            class: Some("mu-icon".to_owned()),
            title: name.clone().unwrap_or_default(),
        },
        name: name.unwrap_or_else(|| format!("#{}", slot.id)),
        role: (with_role && !slot.role.is_empty()).then(|| role_label(&slot.role, lang)),
        wr: wr
            .filter(|wr| wr.is_finite())
            .map(|wr| Tagged::new(if wr >= 0.5 { "mu-wr good" } else { "mu-wr bad" }, pct(wr))),
        wr_title: t("stat.winrate", lang).into_owned(),
    }
}

/// Unlike the draft board, the chips use only counters, last entry per champion.
pub(super) fn counter_rates(
    syn: &Value,
    role: &str,
) -> std::collections::BTreeMap<i64, Option<f64>> {
    crate::draft::scope_matchups(syn, role)
        .counters
        .iter()
        .filter_map(|counter| {
            let id = js_number(counter.get("championId"));
            id.is_finite()
                .then(|| (id as i64, counter.get("winRate").and_then(Value::as_f64)))
        })
        .collect()
}

/// `refreshBannerMatchup()`: the lane line and the chips.
pub(crate) fn banner_matchup(
    session: &DraftSession,
    env: &Env,
    own_id: Option<i64>,
) -> (Option<String>, Option<MatchupView>) {
    let assets = env.assets;
    let lang = env.lang;
    let rec_pos = env.banner.rec_pos;
    let mut spec: Option<LiveMatch> = None;
    let live = session.live().filter(|live| {
        live.get("inGame")
            .is_some_and(|flag| flag.as_bool().unwrap_or(false))
            && live.get("players").is_some_and(Value::is_array)
    });
    if let Some(live) = live {
        let resolve = |name: &str| champ_id(assets, name);
        spec = live_matchup::resolve(live, &resolve);
    } else if !session.enemies().is_empty() {
        if let Some(own_id) = own_id {
            let lane_position = match rec_pos {
                "MID" => "MIDDLE",
                "ADC" => "BOTTOM",
                "SUPPORT" => "UTILITY",
                other => other,
            };
            let lane_opponents: Vec<Slot> = if SR_ROLES.contains(&rec_pos) {
                enemy_slots(
                    session
                        .enemy_positions()
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|entry| {
                            entry
                                .get("position")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_uppercase()
                                == lane_position
                        }),
                    rec_pos,
                )
            } else {
                Vec::new()
            };
            let has_lane = lane_opponents.len() == 1;
            let role = if has_lane {
                rec_pos.to_owned()
            } else {
                String::new()
            };
            spec = Some(LiveMatch {
                own_id,
                role: role.clone(),
                kind: if has_lane {
                    LaneKind::SoloLane
                } else {
                    LaneKind::NoLane
                },
                allies: vec![Slot { id: own_id, role }],
                opponents: if has_lane {
                    lane_opponents
                } else {
                    enemy_slots(session.enemies().iter(), "")
                },
            });
        }
    }
    let lane = spec
        .as_ref()
        .filter(|spec| spec.kind.has_lane() && spec.opponents.len() == 1)
        .map(|spec| &spec.opponents[0]);
    let opponent_name = lane
        .and_then(|lane| catalog_name(assets, lane.id))
        .unwrap_or_default();
    let vs = (!opponent_name.is_empty()).then(|| {
        let role = spec.as_ref().map(|spec| spec.role.as_str()).unwrap_or("");
        let label = if role.is_empty() {
            String::new()
        } else {
            versus_label(role, lang)
        };
        format!(
            "· {}{} {opponent_name}",
            if label.is_empty() {
                String::new()
            } else {
                format!("{label} ")
            },
            t("banner.vs", lang)
        )
    });
    let Some(spec) = spec.filter(|_| opponent_name.is_empty()) else {
        return (vs, None);
    };
    if spec.opponents.is_empty() {
        return (vs, None);
    }
    // A running Rift match owns its counters even while its answer is pending.
    // The Champs page can be unloaded or showing a different champion.
    let browse_rates;
    let rates = if let Some(rates) = session.live_banner_rates() {
        rates
    } else {
        let role = if rec_pos == "AUTO" {
            env.banner.browse_position.unwrap_or_default()
        } else {
            rec_pos
        };
        browse_rates = env
            .banner
            .browse_synergies
            .map(|syn| counter_rates(syn, role))
            .unwrap_or_default();
        &browse_rates
    };
    let rate = |id: i64| rates.get(&id).copied().flatten();
    let own = chip(
        assets,
        lang,
        &Slot {
            id: spec.own_id,
            role: spec.role.clone(),
        },
        true,
        None,
    );
    let partner = spec
        .allies
        .iter()
        .find(|ally| ally.id != spec.own_id)
        .map(|ally| chip(assets, lang, ally, true, None));
    let opponents = spec
        .opponents
        .iter()
        .map(|opponent| {
            chip(
                assets,
                lang,
                opponent,
                !spec.kind.has_lane(),
                rate(opponent.id),
            )
        })
        .collect();
    (
        vs,
        Some(MatchupView {
            own,
            partner,
            vs: t("compare.vs", lang).into_owned(),
            opponents,
        }),
    )
}

/// `applyBannerSecondLine`: the map and the clock in game, else the lane of
/// the match, else a whitelisted phase, else the map of the selected mode.
pub(crate) fn second_line(session: &DraftSession, mode: Mode, lang: Lang) -> String {
    let context = session.context();
    let role = context
        .filter(|context| context.mode() == "RIFT")
        .and_then(|context| {
            context
                .role()
                .map(str::to_owned)
                .or_else(|| session.live_rec_position())
        })
        .unwrap_or_default();
    if let Some(live) = session.live().filter(|_| session.in_game()) {
        let mode = context.map_or_else(
            || crate::context::normalize_context(live).mode,
            |c| c.mode(),
        );
        let key = match mode {
            "RIFT" => "map.rift",
            "ARAM" | "MAYHEM" => "map.aram",
            "ARENA" => "map.arena",
            _ => "queue.unknown",
        };
        let time = live.get("gameTime").and_then(Value::as_f64).unwrap_or(0.0);
        return format!("{} · {}", t(key, lang), fmt_time(time));
    }
    if !role.is_empty() {
        return match role.as_str() {
            "TOP" => t("pos.top", lang).into_owned(),
            "JUNGLE" => t("pos.jungle", lang).into_owned(),
            "MID" => t("pos.mid", lang).into_owned(),
            "ADC" => t("pos.adc", lang).into_owned(),
            "SUPPORT" => t("pos.sup", lang).into_owned(),
            other => other.to_owned(),
        };
    }
    match crate::shell::banner_line(session.phase(), mode) {
        crate::shell::BannerLine::Phase(key) => t(key, lang).into_owned(),
        crate::shell::BannerLine::ModeMap(label) => label.to_owned(),
    }
}

/// What the banner reads from the page around the session: the mode chip,
/// the Champs page's lane tab, last synergies and recommendation lane
/// (`recPos`, `lastSyn`, `lastRec?.position`), the stored last pick and the
/// champion of the profile's most recent match.
#[derive(Debug, Clone, Copy)]
pub struct BannerEnv<'a> {
    pub mode: Mode,
    pub rec_pos: &'a str,
    pub browse_synergies: Option<&'a Value>,
    pub browse_position: Option<&'a str>,
    pub last: Option<(i64, &'a str)>,
    pub recent: Option<i64>,
}

impl Default for BannerEnv<'_> {
    fn default() -> Self {
        Self {
            mode: Mode::Rift,
            rec_pos: "AUTO",
            browse_synergies: None,
            browse_position: None,
            last: None,
            recent: None,
        }
    }
}

impl BannerView {
    /// The topbar of ui/index.html before the first refresh.
    pub(crate) fn initial() -> Self {
        Self {
            champ: "No pick".to_owned(),
            vs: None,
            matchup: None,
            phase: "–".to_owned(),
        }
    }
}

/// `resolveBannerChampion()`: the running game, the champ select, the banner
/// pick, the last pick and the profile's most recent champion.
pub(crate) fn resolve_champion(
    session: &DraftSession,
    assets: &Assets,
    banner: &BannerEnv,
) -> Option<(i64, String)> {
    let live = session
        .live()
        .filter(|_| session.in_game())
        .and_then(|live| live.get("champion").and_then(Value::as_str))
        .filter(|name| !name.is_empty());
    let pick = session.banner_pick().and_then(|(id, name)| {
        let id = id.as_f64().filter(|id| *id != 0.0)? as i64;
        Some((id, name.as_str().unwrap_or("")))
    });
    let sources = crate::shell::BannerSources {
        live: live.map(|name| (champ_id(assets, name), name)),
        match_context: session.context().map(|context| context.champion_id()),
        draft_name: session.draft_name(),
        banner: pick,
        last: banner.last,
        recent: banner.recent,
    };
    crate::shell::banner_champion(&sources, |id| catalog_name(assets, id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets_url::ChampionAsset;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn assets_with_two_champions() -> Assets {
        let champion = |slug: &str| ChampionAsset {
            slug: slug.to_owned(),
            name: slug.to_owned(),
            title: String::new(),
            abilities: BTreeMap::new(),
        };
        Assets {
            champs: Some(BTreeMap::from([
                (15, champion("Sivir")),
                (103, champion("Ahri")),
            ])),
            ..Assets::default()
        }
    }

    #[test]
    fn a_jade_id_resolves_to_its_base_champion_name() {
        let assets = assets_with_two_champions();
        assert_eq!(catalog_name(&assets, 60015).as_deref(), Some("Sivir"));
    }

    #[test]
    fn every_lane_role_has_a_translation_not_a_raw_key() {
        for (role, label) in [
            ("SUPPORT", "Sup"),
            ("UTILITY", "Sup"),
            ("BOTTOM", "ADC"),
            ("MID", "Mid"),
        ] {
            assert_eq!(role_label(role, Lang::En), label, "{role}");
        }
    }

    #[test]
    fn the_versus_line_translates_every_lane_spelling() {
        let assets = assets_with_two_champions();
        let env = Env {
            assets: &assets,
            lang: Lang::En,
            region: "",
            tier: "",
            now_ms: 0.0,
            live_tab_visible: true,
            banner: BannerEnv::default(),
        };
        for (role, enemy_role, label) in [
            ("UTILITY", "ADC", "Sup"),
            ("BOTTOM", "SUPPORT", "ADC"),
            ("SUPPORT", "ADC", "Sup"),
            ("MIDDLE", "MIDDLE", "Mid"),
        ] {
            let live = json!({
                "inGame": true,
                "champion": "Sivir",
                "team": "blue",
                "position": role,
                "players": [
                    { "champion": "Ahri", "team": "red", "position": enemy_role },
                ],
            });
            let mut session = DraftSession::new();
            session.live_snapshot(&live, &env);
            let (vs, _) = banner_matchup(&session, &env, Some(15));
            assert_eq!(
                vs.as_deref(),
                Some(format!("· {label} vs Ahri").as_str()),
                "{role}"
            );
        }
    }

    #[test]
    fn the_chip_keeps_the_raw_spelling_of_middle() {
        let assets = assets_with_two_champions();
        let chip = chip(
            &assets,
            Lang::En,
            &Slot {
                id: 15,
                role: "MIDDLE".to_owned(),
            },
            true,
            None,
        );
        assert_eq!(chip.role.as_deref(), Some("MIDDLE"));
    }
}
