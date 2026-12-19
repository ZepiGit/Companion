//! The Mayhem card of the live board (`renderLiveMayhem` and
//! `renderPickedAugments` of ui/main.js): during a running Arena or Mayhem
//! game the offer the augment selection holds for exactly this game, with the
//! Blitz tier of each card; after the game the augments the end-of-game
//! stats name as picked by the local player.

use serde_json::Value;

use crate::assets_url::Assets;
use crate::context::normalize_context;
use crate::i18n::{t, Lang};
use crate::js_value::number_simple_opt;
use crate::overlay::augments::Controller;

/// Stable identity of one augment offer. It is intentionally independent of
/// the stream revision so a rerender cannot silently retarget a mark.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OfferKey {
    pub match_session: String,
    pub offer_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierScope {
    Champion,
    Mode,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OfferSlot {
    pub slot: u8,
    pub id: Option<i64>,
    pub name: String,
    pub tier: Option<&'static str>,
    pub mode_tier: Option<&'static str>,
    pub scope: Option<TierScope>,
    pub pick_rate: Option<f64>,
    pub identity_confidence: Option<f64>,
    /// The card passed the identity threshold the overlay uses; only then do
    /// `id`, `tier` and `details` carry anything.
    pub identified: bool,
    /// Source-bound explanation data; absent when the offer has no checked effect.
    pub details: SlotDetails,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OfferView {
    pub key: OfferKey,
    /// The backend's `offerRevision`: it moves when a card of the offer
    /// changes (a reroll), not on every observation like the stream
    /// `revision`. Spotlight and marks are keyed on it.
    pub offer_revision: u64,
    pub visible: bool,
    /// Legacy snapshots without recognition keep the old list DOM.
    pub enhanced: bool,
    pub slots: [OfferSlot; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkedPick {
    pub key: OfferKey,
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct OfferState {
    key: Option<OfferKey>,
    revision: u64,
    ids: [Option<i64>; 3],
    spotlight_seen: bool,
    epoch: u64,
    pub release_at_ms: Option<f64>,
}

impl OfferState {
    /// Follows the observed offer. The spotlight arms once per offer
    /// identity (`offerId` + `offerRevision`) and once more when the same
    /// offer reopens after it was hidden past the release delay; further
    /// snapshots of the same offer (OCR ticks, rating updates) change nothing.
    pub fn sync_offer(&mut self, offer: &OfferView, now_ms: f64) {
        let same = self.key.as_ref() == Some(&offer.key) && self.revision == offer.offer_revision;
        if !same || self.release_at_ms.is_some_and(|at| now_ms >= at) {
            self.release_at_ms = None;
            self.spotlight_seen = false;
        }
        if offer.visible {
            self.release_at_ms = None;
            if !self.spotlight_seen {
                self.epoch += 1;
                self.spotlight_seen = true;
            }
        } else if self.spotlight_seen {
            self.release_at_ms.get_or_insert(now_ms + 600.0);
        }
        if !same {
            self.key = Some(offer.key.clone());
            self.revision = offer.offer_revision;
        }
        self.ids = offer.slots.each_ref().map(|slot| slot.id);
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn reset(&mut self, view: &mut MayhemView, marks: &mut Vec<MarkedPick>) {
        marks.clear();
        *self = Self {
            epoch: self.epoch,
            ..Self::default()
        };
        view.offer = None;
        view.marks.clear();
        view.spotlight = false;
        view.held = false;
        view.spotlight_epoch = self.epoch;
    }

    pub fn mark_pick(
        &self,
        view: &MayhemView,
        marks: &mut Vec<MarkedPick>,
        slot: u8,
        offer_revision: u64,
    ) -> bool {
        let Some(offer) = view.offer.as_ref() else {
            return false;
        };
        let Some(card) = offer.slots.get(usize::from(slot)) else {
            return false;
        };
        let Some(id) = card.id else { return false };
        if self.key.as_ref() != Some(&offer.key)
            || self.revision != offer_revision
            || offer.offer_revision != offer_revision
            || card.slot != slot
            || self.ids[usize::from(slot)] != Some(id)
        {
            return false;
        }
        let pick = MarkedPick {
            key: offer.key.clone(),
            id,
            name: card.name.clone(),
        };
        if let Some(old) = marks.iter_mut().find(|old| old.key == pick.key) {
            if old.id == id {
                return false;
            }
            *old = pick;
        } else {
            marks.push(pick);
        }
        true
    }

    pub fn unmark_pick(&self, marks: &mut Vec<MarkedPick>, key: &OfferKey) -> bool {
        let Some(index) = marks.iter().position(|pick| &pick.key == key) else {
            return false;
        };
        marks.remove(index);
        true
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SlotDetails {
    pub effect: Option<String>,
    pub lines: Vec<AdviceLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AdviceLine {
    Why(String),
    /// A synergy confirmed by an owned item; never a bare tag.
    Relation(String),
    /// A neutral reference to one of the player's abilities ("Affects your
    /// R"). It is no reason to pick: a penalty can reference an ability too.
    Ability(String),
    Risk(String),
    Pick(String),
}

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
    pub offer: Option<OfferView>,
    pub marks: Vec<MarkedPick>,
    pub spotlight: bool,
    pub held: bool,
    pub spotlight_epoch: u64,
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
            offer: None,
            marks: Vec::new(),
            spotlight: false,
            held: false,
            spotlight_epoch: 0,
            rows_epoch: 0,
            renders: 0,
        }
    }
}

/// What a render decides for the card's runtime visibility.
pub(crate) enum Shown {
    Visible,
    Hidden,
    /// No change.
    Keep,
}

/// `LolData.modeLabel(mode)`.
pub(crate) fn mode_label(mode: &str, lang: Lang) -> String {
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

/// The rows of the last render, with an epoch step when they changed.
fn commit_rows(view: &mut MayhemView, rows: Vec<MayhemRow>) {
    let same = view.rows == rows;
    view.rows = rows;
    view.renders += 1;
    if !same {
        view.rows_epoch += 1;
    }
}

/// Drop rows that no longer belong to the current live context.
///
/// The card's visibility and contents must be settled by the same render pass;
/// otherwise a closed or foreign offer can leave the previous game's rows in
/// the alternate surface after the card itself is hidden.
pub(crate) fn clear(view: &mut MayhemView) {
    if view.rows.is_empty() && view.mode == "\u{2013}" {
        return;
    }
    commit_rows(view, Vec::new());
    view.mode = "\u{2013}".to_owned();
    view.offer = None;
    view.spotlight = false;
    view.held = false;
}

/// A payload of the game `observed`: its `gameId` printed the way JS
/// `String()` prints it equals the observed id. Nothing is the same game
/// while no game was observed.
/// A positive game id as the exact integer it is. A float is taken only when
/// it is whole and inside the exactly representable range: beyond 2^53 two
/// different ids can round to the same float, and the id is what keeps the
/// picks of one game away from another.
pub(crate) fn exact_game_id(value: &Value) -> Option<i64> {
    const EXACT: f64 = 9_007_199_254_740_992.0; // 2^53
    value
        .as_i64()
        .or_else(|| {
            value
                .as_f64()
                .filter(|id| id.fract() == 0.0 && id.abs() < EXACT)
                .map(|id| id as i64)
        })
        .filter(|id| *id > 0)
}

pub(crate) fn same_game(payload: &Value, observed: Option<i64>) -> bool {
    observed.is_some_and(|observed| {
        // An integer id compares as an integer; formatting it through `f64`
        // made two ids above 2^53 look equal.
        if let Some(id) = payload.get("gameId").and_then(Value::as_i64) {
            return id == observed;
        }
        let shown = match payload.get("gameId") {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => number
                .as_f64()
                .map_or_else(|| number.to_string(), crate::format::js_number_string),
            Some(Value::Null) => "null".to_owned(),
            Some(other) => other.to_string(),
            None => "undefined".to_owned(),
        };
        shown == observed.to_string()
    })
}

/// `renderPickedAugments(picks)` for the game `observed`.
pub(crate) fn picked(
    view: &mut MayhemView,
    picks: &Value,
    observed: Option<i64>,
    lang: Lang,
) -> Shown {
    let players = picks.get("players").and_then(Value::as_array);
    if players.is_none_or(Vec::is_empty) || !same_game(picks, observed) {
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
    commit_rows(view, rows);
    Shown::Visible
}

/// What the offer render reads.
pub(crate) struct OfferInputs<'a> {
    pub(crate) assets: &'a Assets,
    pub(crate) db: Option<&'a crate::items::ItemDb>,
    pub(crate) marks: &'a [MarkedPick],
    pub(crate) selection: &'a Controller,
    /// `performance.now()` and `Date.now() / 1000`.
    pub(crate) now_ms: f64,
    pub(crate) wall_now_s: f64,
    pub(crate) enabled: bool,
    pub(crate) lang: Lang,
}

/// The effect's ability references as neutral localized lines ("Affects your
/// R"). Anything but one of the four ability keys is dropped.
fn ability_refs(effect: &Value, lang: Lang) -> impl Iterator<Item = String> + '_ {
    effect
        .get("abilityRefs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|key| matches!(*key, "Q" | "W" | "E" | "R"))
        .map(move |key| t("live.augments.affects", lang).replace("{k}", key))
}

/// The i18n key of a stat marker the effect parser emits
/// (`augment_catalog.rs::stat`); `None` for a marker without one.
fn stat_key(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "SpellDamage" => "live.augments.stat.SpellDamage",
        "Damage" => "live.augments.stat.Damage",
        "Health" => "live.augments.stat.Health",
        "Armor" => "live.augments.stat.Armor",
        "SpellBlock" => "live.augments.stat.SpellBlock",
        "Mana" => "live.augments.stat.Mana",
        "OnHit" => "live.augments.stat.OnHit",
        "AbilityHaste" => "live.augments.stat.AbilityHaste",
        "CriticalStrike" => "live.augments.stat.CriticalStrike",
        "AttackSpeed" => "live.augments.stat.AttackSpeed",
        "LifeSteal" => "live.augments.stat.LifeSteal",
        _ => return None,
    })
}

/// The effect's stat markers that an owned, legal item also carries, as
/// localized synergy lines. Without such an item no synergy is claimed.
fn owned_stats<'a>(
    effect: &'a Value,
    live: &'a Value,
    db: &'a crate::items::ItemDb,
    rules: &'a crate::items::ItemContext,
    lang: Lang,
) -> impl Iterator<Item = String> + 'a {
    effect
        .get("stats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|tag| Some((tag, stat_key(tag)?)))
        .filter(move |(tag, _)| crate::live_board::synergy::has_item_tag(live, db, rules, tag))
        .map(move |(_, key)| t("live.augments.statOwned", lang).replace("{stat}", &t(key, lang)))
}

/// `renderLiveMayhem(p)` for a running game: the offer of this game.
pub(crate) fn offer(view: &mut MayhemView, live: &Value, input: &OfferInputs<'_>) -> Shown {
    // Both gates hide the offer on their own; checked before the payload copy.
    if !input.enabled || !input.selection.is_open() {
        return Shown::Hidden;
    }
    let mut payload = live.clone();
    let id = number_simple_opt(live.get("championId"));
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
    let game_id = number_simple_opt(live.get("gameId"));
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
        });
    if !same {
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
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut first_rating = None;
    // New backend snapshots carry recognition for every accepted offer; legacy
    // snapshots do not and must retain their list shape regardless of effects.
    let enhanced = input.selection.recognition().is_some();
    let patch = live["gamePatch"]
        .as_str()
        .or_else(|| snapshot["gamePatch"].as_str());
    let marked_ids: Vec<_> = input
        .marks
        .iter()
        .filter(|pick| snapshot["matchSessionId"] == pick.key.match_session)
        .map(|pick| pick.id)
        .collect();
    let mut slots = Vec::with_capacity(3);
    for slot in 0..3 {
        let choice = choices.get(slot);
        let choice_ref = input.selection.choice(slot);
        let label = choice_ref.and_then(|choice| input.selection.rating(choice, input.wall_now_s));
        let pick_rate = input
            .selection
            .choice(slot)
            .and_then(|choice| input.selection.pick_rate(choice, input.wall_now_s));
        let rating = choice.and_then(|choice| choice.get("rating"));
        if label.is_some() && first_rating.is_none() {
            first_rating = rating;
        }
        let id = choice
            .and_then(|choice| choice.get("key"))
            .and_then(Value::as_str)
            .and_then(|key| key.parse::<i64>().ok());
        let name = choice
            .and_then(|choice| choice.get("localizedName"))
            .and_then(Value::as_str)
            .unwrap_or("–")
            .to_owned();
        rows.push(MayhemRow::Offer {
            tier: label.unwrap_or("\u{2013}").to_owned(),
            name: name.clone(),
            scope: label.map(|_| format!("Blitz \u{b7} {}", t(scope_key(rating), input.lang))),
        });
        let identity_confidence =
            choice_ref.and_then(|choice| input.selection.identity_confidence(choice));
        let identified = identity_confidence.is_some_and(|confidence| confidence >= 0.99);
        let augment_id = id.filter(|_| identified);
        let checked_advice = augment_id.and_then(|augment_id| {
            let patch = patch?;
            let rules = crate::items::ItemContext::from_json(&payload);
            Some(crate::live_board::synergy::advice(
                context.mode,
                patch,
                augment_id,
                &payload,
                input.db,
                &rules,
                &marked_ids,
                input.lang,
            ))
        });
        let effect = choice_ref
            .filter(|_| identified)
            .and_then(|choice| input.selection.effect(choice))
            .and_then(|effect| effect.get("text"))
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .map(str::to_owned);
        let mut lines = Vec::new();
        if let Some(advice) = checked_advice.as_ref() {
            if let Some(reason) = advice.reason.as_ref() {
                lines.push(AdviceLine::Why(reason.clone()));
            }
            if let Some(ability) = advice.ability.as_ref() {
                lines.push(AdviceLine::Ability(ability.clone()));
            }
            if let Some(item) = advice.item.as_ref() {
                lines.push(AdviceLine::Relation(item.clone()));
            }
            if let Some(risk) = advice.risk.as_ref() {
                lines.push(AdviceLine::Risk(risk.clone()));
            }
            if let Some(interaction) = advice.interaction.as_ref() {
                lines.push(AdviceLine::Pick(interaction.clone()));
            }
        }
        if let Some(effect_value) = choice_ref
            .filter(|_| identified)
            .and_then(|choice| input.selection.effect(choice))
        {
            // An ability reference is a fact about the card, not a reason to
            // pick it: a penalty ("cannot use your Ultimate") references R too.
            // A checked rule already names the ability in its own words.
            if checked_advice
                .as_ref()
                .is_none_or(|advice| advice.ability.is_none())
            {
                lines.extend(ability_refs(effect_value, input.lang).map(AdviceLine::Ability));
            }
            // A stat marker is a reference as well; it becomes a synergy only
            // when an owned, legal item carries the same Data Dragon tag.
            if checked_advice
                .as_ref()
                .is_none_or(|advice| advice.item.is_none())
            {
                if let Some(db) = input.db {
                    let rules = crate::items::ItemContext::from_json(&payload);
                    lines.extend(
                        owned_stats(effect_value, &payload, db, &rules, input.lang)
                            .map(AdviceLine::Relation),
                    );
                }
            }
            if let Some(risk) = effect_value
                .get("danger")
                .and_then(Value::as_array)
                .and_then(|risks| risks.first())
                .and_then(Value::as_str)
            {
                lines.push(AdviceLine::Risk(risk.to_owned()));
            }
        }
        slots.push(OfferSlot {
            slot: slot as u8,
            id: id.filter(|_| identified),
            name,
            tier: label.filter(|_| identified),
            mode_tier: choice_ref
                .filter(|_| identified)
                .and_then(|choice| input.selection.comparison(choice, input.wall_now_s)),
            scope: label.map(|_| {
                if rating.and_then(|r| r.get("scope")).and_then(Value::as_str) == Some("mode") {
                    TierScope::Mode
                } else {
                    TierScope::Champion
                }
            }),
            pick_rate,
            identity_confidence,
            identified,
            details: SlotDetails { effect, lines },
        });
    }
    let key = OfferKey {
        match_session: snapshot
            .get("matchSessionId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        offer_id: snapshot
            .get("offerId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    };
    view.offer = Some(OfferView {
        key,
        offer_revision: snapshot
            .get("offerRevision")
            .and_then(Value::as_u64)
            .unwrap_or_default(),
        visible: input.selection.is_visible(input.now_ms),
        enhanced,
        slots: [slots.remove(0), slots.remove(0), slots.remove(0)],
    });
    view.spotlight = view.offer.as_ref().is_some_and(|offer| offer.visible);
    view.held =
        !view.spotlight && snapshot.get("phase").and_then(Value::as_str) == Some("pending_hidden");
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
            Some(t(scope_key(Some(rating)), input.lang).into_owned()),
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
    commit_rows(view, rows);
    Shown::Visible
}

#[cfg(test)]
mod tests {

    #[test]
    fn game_ids_above_two_to_the_53_stay_distinct() {
        // 2^53 + 1 rounds to 2^53 as a float; both are valid i64 game ids.
        let observed = exact_game_id(&serde_json::json!(9_007_199_254_740_993_i64));
        assert_eq!(observed, Some(9_007_199_254_740_993));
        assert!(!same_game(
            &serde_json::json!({ "gameId": 9_007_199_254_740_992_i64 }),
            observed
        ));
        assert!(same_game(
            &serde_json::json!({ "gameId": 9_007_199_254_740_993_i64 }),
            observed
        ));
        // A whole float inside the exact range still counts; others do not.
        assert_eq!(exact_game_id(&serde_json::json!(42.0)), Some(42));
        assert_eq!(exact_game_id(&serde_json::json!(42.5)), None);
        assert_eq!(exact_game_id(&serde_json::json!(1e300)), None);
        assert_eq!(exact_game_id(&serde_json::json!(0)), None);
        assert_eq!(exact_game_id(&serde_json::json!("42")), None);
    }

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
