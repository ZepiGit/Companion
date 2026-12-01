//! The matchup card of the page (`renderSynergies` → `mountMatchupsCard`):
//! favored opponents and counters of the active lane, at most four per side,
//! with the role and the rank as the tag.

use serde::Serialize;
use serde_json::Value;

use super::head::rank_label;
use super::js::{finite, games_text, js_text};
use super::render::Img;
use crate::assets_url::Assets;
use crate::draft::scope_matchups;
use crate::format::pct;
use crate::i18n::{t, Lang};

/// Opponents a side shows at most.
pub const SIDE_ROWS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MatchupRow {
    pub img: Img,
    pub name: String,
    pub games: String,
    pub wr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MatchupSide {
    pub rows: Vec<MatchupRow>,
    /// The column hides without entries.
    pub col_hidden: bool,
}

/// One mounted matchup card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MatchupsView {
    pub meta: String,
    pub favored: MatchupSide,
    pub counters: MatchupSide,
    /// `matchupsHaveData`.
    pub have_data: bool,
}

fn role_key(role: &str) -> Option<&'static str> {
    match role.to_uppercase().as_str() {
        "TOP" => Some("pos.top"),
        "JUNGLE" => Some("pos.jungle"),
        "MID" | "MIDDLE" => Some("pos.mid"),
        "ADC" | "BOTTOM" => Some("pos.adc"),
        "SUPPORT" | "UTILITY" => Some("pos.sup"),
        _ => None,
    }
}

/// `Number(x)` of a JSON value, `NaN` for what is no number.
fn number(value: Option<&Value>) -> f64 {
    match value {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(flag)) => f64::from(u8::from(*flag)),
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() {
                0.0
            } else {
                text.parse().unwrap_or(f64::NAN)
            }
        }
        Some(_) => f64::NAN,
    }
}

fn side(entries: &[&Value], assets: &Assets, lang: Lang) -> MatchupSide {
    let rows = entries
        .iter()
        .take(SIDE_ROWS)
        .map(|entry| {
            let id = number(entry.get("championId"));
            let integer = (id.is_finite() && id.fract() == 0.0).then_some(id as i64);
            let champion = integer.and_then(|id| assets.champ_by_id(id));
            let shown_id = crate::format::js_number_string(id);
            let name = champion
                .map(|champion| champion.name.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| shown_id.clone());
            MatchupRow {
                img: Img::new(
                    integer.and_then(|id| assets.champ_icon_url(id)),
                    None,
                    Some(&name),
                ),
                name,
                games: entry
                    .get("games")
                    .and_then(|games| games_text(games, lang))
                    .unwrap_or_else(|| "\u{2013}".to_owned()),
                wr: entry
                    .get("winRate")
                    .and_then(finite)
                    .map_or_else(|| "\u{2013}".to_owned(), pct),
            }
        })
        .collect();
    MatchupSide {
        rows,
        col_hidden: entries.is_empty(),
    }
}

/// `renderSynergies(syn)` with the lane scope of the page: the tab's lane, or
/// on AUTO the lane the recommendation answered for.
pub fn matchups_view(
    syn: &Value,
    rec_pos: &str,
    last_rec: Option<&Value>,
    rec_tier: &str,
    assets: &Assets,
    lang: Lang,
) -> MatchupsView {
    matchups_view_for_role(syn, None, rec_pos, last_rec, rec_tier, assets, lang)
}

/// `mountMatchupsCard(ids, syn, role)`: `role` (the running match's lane)
/// wins over the page's lane scope when it is set.
pub fn matchups_view_for_role(
    syn: &Value,
    role: Option<&str>,
    rec_pos: &str,
    last_rec: Option<&Value>,
    rec_tier: &str,
    assets: &Assets,
    lang: Lang,
) -> MatchupsView {
    let active_role = if let Some(role) = role.filter(|role| !role.is_empty()) {
        role.to_owned()
    } else if rec_pos == "AUTO" {
        let from_rec = last_rec
            .and_then(|rec| rec.get("position"))
            .filter(|position| super::js::truthy(position))
            .or_else(|| syn.get("position"))
            .filter(|position| super::js::truthy(position));
        from_rec.map(js_text).unwrap_or_default()
    } else {
        rec_pos.to_owned()
    };
    let scoped = scope_matchups(syn, &active_role);
    let derived = scoped.favored.is_empty();
    let favored: Vec<&Value> = if derived {
        let mut rows: Vec<&Value> = scoped
            .counters
            .iter()
            .filter(|entry| number(entry.get("winRate")) >= 0.5)
            .collect();
        rows.sort_by(|a, b| {
            let (a, b) = (number(a.get("winRate")), number(b.get("winRate")));
            b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal)
        });
        rows
    } else {
        scoped.favored.iter().collect()
    };
    // Counters taken over as favored opponents leave the counter side; the
    // same object can only be in both lists when it was derived.
    let counters: Vec<&Value> = scoped
        .counters
        .iter()
        .filter(|entry| !(derived && favored.iter().any(|kept| std::ptr::eq(*kept, *entry))))
        .collect();
    let favored_side = side(&favored, assets, lang);
    let counter_side = side(&counters, assets, lang);
    let role_label = match role_key(&scoped.role) {
        Some(key) => t(key, lang).into_owned(),
        None => scoped.role.clone(),
    };
    let rank = rank_label(rec_tier, lang).unwrap_or_else(|| rec_tier.to_owned());
    let meta = [role_label, rank]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    MatchupsView {
        meta,
        have_data: !favored.is_empty() || !counters.is_empty(),
        favored: favored_side,
        counters: counter_side,
    }
}
