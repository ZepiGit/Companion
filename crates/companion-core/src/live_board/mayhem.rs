//! The Mayhem card of the live board (`renderLiveMayhem` and
//! `renderPickedAugments` of ui/main.js): during a running Arena or Mayhem
//! game the offer the augment selection holds for exactly this game, with the
//! Blitz tier of each card; after the game the augments the end-of-game
//! stats name as picked by the local player.

use serde_json::Value;

use crate::assets_url::Assets;
use crate::context::normalize_context;
use crate::i18n::{t, Lang};
use crate::overlay::augments::Controller;

/// One row of the card's list.
#[derive(Debug, Clone, PartialEq)]
pub enum MayhemRow {
    /// `p.settings-hint` (the offer line) or `div.mayhem-champ-tiers-head`
    /// (the picked line).
    Hint(String),
    Head(String),
    /// A card of the offer: the tier, the name and, when rated, its scope.
    Offer {
        tier: String,
        name: String,
        scope: Option<String>,
    },
    /// A picked augment.
    Picked(String),
    /// The source disclosure of the offer.
    Sources {
        summary: String,
        base: String,
        rating: Option<String>,
    },
}

/// The list and the mode tag as the last render left them.
#[derive(Debug, Clone, PartialEq)]
pub struct MayhemView {
    pub mode: String,
    pub rows: Vec<MayhemRow>,
    /// Remount key for `#live-mayhem-list`. A pass that rebuilds the same
    /// rows must not close an open source disclosure.
    pub rows_epoch: u64,
    /// How often the list was built anew.
    pub renders: u64,
}

impl Default for MayhemView {
    fn default() -> Self {
        Self {
            mode: "\u{2013}".to_owned(),
            rows: Vec::new(),
            rows_epoch: 0,
            renders: 0,
        }
    }
}

/// What a render decides for the card's runtime visibility.
pub enum Shown {
    Visible,
    Hidden,
    /// No change.
    Keep,
}

/// `LolData.modeLabel(mode)`.
pub fn mode_label(mode: &str, lang: Lang) -> String {
    let key = match mode {
        "RIFT" => "queue.rift",
        "ARAM" => "queue.aram",
        "MAYHEM" => "queue.mayhem",
        "ARENA" => "queue.arena",
        _ => "queue.unknown",
    };
    t(key, lang).into_owned()
}

fn scope_key(rating: Option<&Value>) -> &'static str {
    if rating
        .and_then(|rating| rating.get("scope"))
        .and_then(Value::as_str)
        == Some("mode")
    {
        "overlay.augments.modeTierShort"
    } else {
        "overlay.augments.championTierShort"
    }
}

/// `renderPickedAugments(picks)` for the game `observed`.
pub fn picked(view: &mut MayhemView, picks: &Value, observed: Option<i64>, lang: Lang) -> Shown {
    let players = picks.get("players").and_then(Value::as_array);
    let same_game = observed.is_some_and(|observed| {
        let game = picks.get("gameId");
        let shown = match game {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => number
                .as_f64()
                .map_or_else(|| number.to_string(), crate::format::js_number_string),
            Some(Value::Null) => "null".to_owned(),
            Some(other) => other.to_string(),
            None => "undefined".to_owned(),
        };
        shown == observed.to_string()
    });
    if players.is_none_or(Vec::is_empty) || !same_game {
        return Shown::Hidden;
    }
    let Some(local) = players
        .into_iter()
        .flatten()
        .find(|player| crate::builds_model::truthy(&player["local"]))
    else {
        return Shown::Keep;
    };
    let ids = local.get("ids").and_then(Value::as_array);
    let labels: Vec<String> = local
        .get("names")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(index, name)| match name {
            Value::String(text) if !text.is_empty() => text.clone(),
            _ => {
                let id = ids.and_then(|ids| ids.get(index));
                match id {
                    None | Some(Value::Null) => "#".to_owned(),
                    Some(Value::String(text)) => format!("#{text}"),
                    Some(other) => format!("#{other}"),
                }
            }
        })
        .filter(|label| !label.is_empty())
        .collect();
    if labels.is_empty() {
        return Shown::Keep;
    }
    view.mode = if picks.get("mode").and_then(Value::as_str) == Some("arena") {
        t("tiers.queue.arena", lang).into_owned()
    } else {
        t("mayhem.mode.aram", lang).into_owned()
    };
    let rows: Vec<MayhemRow> = std::iter::once(MayhemRow::Head(
        t("live.augments.picked", lang).into_owned(),
    ))
    .chain(labels.into_iter().map(MayhemRow::Picked))
    .collect();
    let same = view.rows == rows;
    view.rows = rows;
    view.renders += 1;
    if !same {
        view.rows_epoch += 1;
    }
    Shown::Visible
}

/// What the offer render reads.
pub struct OfferInputs<'a> {
    pub assets: &'a Assets,
    pub selection: &'a Controller,
    /// `performance.now()` and `Date.now() / 1000`.
    pub now_ms: f64,
    pub wall_now_s: f64,
    pub enabled: bool,
    pub lang: Lang,
}

/// `renderLiveMayhem(p)` for a running game: the offer of this game.
pub fn offer(view: &mut MayhemView, live: &Value, input: &OfferInputs<'_>) -> Shown {
    let mut payload = live.clone();
    let id = number(live.get("championId"));
    let champion_id = if id != 0.0 && !id.is_nan() {
        Some(if id.fract() == 0.0 && id.abs() < 9e15 {
            Value::from(id as i64)
        } else {
            Value::from(id)
        })
    } else {
        live.get("champion")
            .and_then(Value::as_str)
            .and_then(|name| crate::draft_board::champ_id(input.assets, name))
            .map(Value::from)
    };
    if let Some(object) = payload.as_object_mut() {
        object.insert("championId".to_owned(), champion_id.unwrap_or(Value::Null));
    }
    let context = normalize_context(&payload);
    let snapshot = input.selection.get(input.now_ms);
    let game_id = number(live.get("gameId"));
    let safe = game_id.fract() == 0.0 && game_id.abs() <= 9_007_199_254_740_991.0;
    let same = safe
        && game_id > 0.0
        && context.augments_applicable
        && snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.get("mode").and_then(Value::as_str) == Some(&context.mode.to_lowercase())
                && context.champion_id.is_some()
                && snapshot.get("championId").and_then(Value::as_i64) == context.champion_id
                && snapshot.get("matchSessionId").and_then(Value::as_str)
                    == Some(&format!(
                        "{}:{}",
                        game_id as i64,
                        context.champion_id.unwrap_or_default()
                    ))
        })
        && input.selection.is_open();
    if !same || !input.enabled {
        return Shown::Hidden;
    }
    let snapshot = snapshot.expect("an open offer");
    view.mode = mode_label(context.mode, input.lang);
    let phase = snapshot.get("phase").and_then(Value::as_str);
    let mut rows = vec![MayhemRow::Hint(
        t(
            if phase == Some("pending_visible") {
                "live.augments.offer"
            } else {
                "live.augments.hidden"
            },
            input.lang,
        )
        .into_owned(),
    )];
    let choices = snapshot
        .get("choices")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut first_rating: Option<Value> = None;
    for (slot, choice) in choices.iter().enumerate() {
        let label = input
            .selection
            .choice(slot)
            .and_then(|choice| input.selection.rating(choice, input.wall_now_s));
        let rating = choice.get("rating");
        if label.is_some() && first_rating.is_none() {
            first_rating = rating.cloned();
        }
        rows.push(MayhemRow::Offer {
            tier: label.unwrap_or("\u{2013}").to_owned(),
            name: choice
                .get("localizedName")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            scope: label.map(|_| format!("Blitz \u{b7} {}", t(scope_key(rating), input.lang))),
        });
    }
    let rating = first_rating.map(|rating| {
        let text = |key: &str| {
            rating
                .get(key)
                .filter(|value| crate::builds_model::truthy(value))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        [
            text("provider"),
            Some(t(scope_key(Some(&rating)), input.lang).into_owned()),
            text("sourceVariant"),
            Some(
                text("sourcePatch")
                    .unwrap_or_else(|| t("rec.patchUnknown", input.lang).into_owned()),
            ),
            text("region"),
        ]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
    });
    rows.push(MayhemRow::Sources {
        summary: t("rec.sources", input.lang).into_owned(),
        base: t("overlay.augments.baseTier", input.lang).into_owned(),
        rating,
    });
    let same_rows = view.rows == rows;
    view.rows = rows;
    view.renders += 1;
    if !same_rows {
        view.rows_epoch += 1;
    }
    Shown::Visible
}

/// JS `Number(value)`.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    fn picks(name: &str) -> Value {
        serde_json::json!({
            "mode": "mayhem",
            "gameId": 101,
            "players": [{
                "name": "Zeptarus",
                "champion": "Ahri",
                "championId": 103,
                "local": true,
                "ids": [1041],
                "names": [name]
            }]
        })
    }

    #[test]
    fn the_same_picks_do_not_advance_the_row_epoch() {
        let mut view = MayhemView::default();
        picked(&mut view, &picks("Game A"), Some(101), Lang::En);
        let (epoch, rows) = (view.rows_epoch, view.rows.clone());
        picked(&mut view, &picks("Game A"), Some(101), Lang::En);
        assert_eq!(view.rows, rows);
        assert_eq!(view.rows_epoch, epoch);
        assert_eq!(view.renders, 2);
        picked(&mut view, &picks("Game B"), Some(101), Lang::En);
        assert_ne!(view.rows, rows);
        assert_eq!(view.rows_epoch, epoch + 1);
    }
}
