//! Arena decision projection: verified recommendation data plus observed facts.
//! It never infers a pick from a visible card; picks are explicit marks only.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::items::{ItemContext, ItemDb, ItemMode, Purpose};
use crate::live_board::mayhem::{MarkedPick, OfferView, TierScope};
use crate::overlay::skills::{next_point, valid_arena_skill_order};

/// Item/augment characteristics used by the direction projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd)]
pub enum Trait {
    AbilityHaste,
    SpellDamage,
    Damage,
    AttackSpeed,
    Health,
    MagicPenetration,
}

impl Trait {
    /// Stable machine name for markup attributes; never visible text.
    pub const fn key(self) -> &'static str {
        match self {
            Self::AbilityHaste => "AbilityHaste",
            Self::SpellDamage => "SpellDamage",
            Self::Damage => "Damage",
            Self::AttackSpeed => "AttackSpeed",
            Self::Health => "Health",
            Self::MagicPenetration => "MagicPenetration",
        }
    }

    /// The i18n key of the direction this trait names.
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::AbilityHaste => "live.arena.direction.abilityHaste",
            Self::SpellDamage => "live.arena.direction.spellDamage",
            Self::Damage => "live.arena.direction.damage",
            Self::AttackSpeed => "live.arena.direction.attackSpeed",
            Self::Health => "live.arena.direction.health",
            Self::MagicPenetration => "live.arena.direction.magicPenetration",
        }
    }
}

/// An item or augment named as evidence, with the name the loaded catalog or
/// the observed offer gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaRef {
    pub id: i64,
    pub name: String,
}

/// A direction with the owned items and marked augments that carry it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaDirection {
    pub trait_kind: Trait,
    pub items: Vec<ArenaRef>,
    pub augments: Vec<ArenaRef>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaTarget {
    pub id: i64,
    pub name: String,
    /// The current direction this candidate shares a trait with.
    pub fits: Option<Trait>,
    /// A target resolved from the user's own build, not provider data.
    pub own: bool,
}

impl ArenaTarget {
    pub fn source_key(&self) -> &'static str {
        if self.own {
            "live.arena.next.own"
        } else if self.fits.is_some() {
            "live.arena.next.fits"
        } else {
            "live.arena.next.source"
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaSkill {
    /// The provider's first priority key.
    pub key: String,
    /// The next point of the complete provider order against the observed
    /// ranks; `None` without verified ranks or a complete order.
    pub next: Option<char>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArenaPriority {
    pub rank: Option<u8>,
    pub id: Option<i64>,
    pub name: String,
    /// The i18n key of the line beside the name. `None` when the tier badge
    /// is all that is known, so rows without a reason do not repeat one
    /// sentence.
    pub reason: Option<&'static str>,
    pub scope: Option<TierScope>,
    pub tier: Option<&'static str>,
    /// A direction this augment's checked mechanics share.
    pub fits: Option<Trait>,
    pub marked: bool,
}

/// An augment the player marked as chosen, with its checked mechanics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaPick {
    pub key: super::mayhem::OfferKey,
    pub id: i64,
    pub name: String,
    /// Empty when no checked rule exists for this augment, mode and patch.
    pub traits: Vec<Trait>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ArenaDecision {
    pub direction: Vec<ArenaDirection>,
    pub target: Option<ArenaTarget>,
    pub skill: Option<ArenaSkill>,
    pub priorities: Vec<ArenaPriority>,
    pub picks: Vec<ArenaPick>,
    /// The i18n key of a neutral note why no direction is shown.
    pub reason: Option<&'static str>,
}

/// Inputs to the pure Arena decision projection. `None` inventory means the
/// client did not provide a trustworthy local-player item array.
pub struct ArenaInputs<'a> {
    pub rec: &'a Value,
    pub db: Option<&'a ItemDb>,
    pub rules: &'a ItemContext,
    /// The running game's patch; augment rules exist only for checked patches.
    pub patch: Option<&'a str>,
    pub inventory: Option<&'a [i64]>,
    pub ranks: Option<[u8; 4]>,
    /// The target the next-buy card already resolved; it is never replaced.
    pub own_target: Option<i64>,
    pub skips: &'a [i64],
    pub offer: Option<&'a OfferView>,
    pub marks: &'a [MarkedPick],
}

const TRAITS: [Trait; 6] = [
    Trait::AbilityHaste,
    Trait::SpellDamage,
    Trait::Damage,
    Trait::AttackSpeed,
    Trait::Health,
    Trait::MagicPenetration,
];

fn tag_trait(tag: &str) -> Option<Trait> {
    match tag {
        "AbilityHaste" | "CooldownReduction" => Some(Trait::AbilityHaste),
        "SpellDamage" => Some(Trait::SpellDamage),
        "Damage" => Some(Trait::Damage),
        "AttackSpeed" => Some(Trait::AttackSpeed),
        "Health" => Some(Trait::Health),
        "MagicPenetration" => Some(Trait::MagicPenetration),
        _ => None,
    }
}

fn traits_of<'t>(tags: impl IntoIterator<Item = &'t str>) -> BTreeSet<Trait> {
    tags.into_iter().filter_map(tag_trait).collect()
}

/// The checked mechanics of an Arena augment; empty without a rule.
fn augment_traits(patch: Option<&str>, id: i64) -> BTreeSet<Trait> {
    patch.map_or_else(BTreeSet::new, |patch| {
        traits_of(
            crate::live_board::synergy::tags("ARENA", patch, id)
                .iter()
                .copied(),
        )
    })
}

fn arena_rows<'a>(rec: &'a Value, group: &str) -> impl Iterator<Item = (i64, &'a str)> {
    rec.get("arenaBuild")
        .and_then(|build| build.get(group))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row.get("id").and_then(Value::as_i64).filter(|id| *id > 0)?;
            let name = row
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())?;
            Some((id, name))
        })
}

fn direction(db: Option<&ItemDb>, owned: &[i64], picks: &[ArenaPick]) -> Vec<ArenaDirection> {
    fn entry(
        evidence: &mut BTreeMap<Trait, ArenaDirection>,
        trait_kind: Trait,
    ) -> &mut ArenaDirection {
        evidence
            .entry(trait_kind)
            .or_insert_with(|| ArenaDirection {
                trait_kind,
                items: Vec::new(),
                augments: Vec::new(),
            })
    }
    let mut evidence: BTreeMap<Trait, ArenaDirection> = BTreeMap::new();
    if let Some(db) = db {
        for &id in owned {
            let Some(row) = db.item(id) else { continue };
            for trait_kind in traits_of(row.tags.iter().map(String::as_str)) {
                entry(&mut evidence, trait_kind).items.push(ArenaRef {
                    id,
                    name: row.name.clone(),
                });
            }
        }
    }
    for pick in picks {
        for &trait_kind in &pick.traits {
            entry(&mut evidence, trait_kind).augments.push(ArenaRef {
                id: pick.id,
                name: pick.name.clone(),
            });
        }
    }
    // A direction needs two independent carriers; one item alone is no trend.
    TRAITS
        .into_iter()
        .filter_map(|trait_kind| evidence.remove(&trait_kind))
        .filter(|direction| direction.items.len() + direction.augments.len() >= 2)
        .take(2)
        .collect()
}

/// The next purchase from the provider's Arena rows: a legal, not owned, not
/// skipped candidate that shares a trait with the direction first, otherwise
/// the first such candidate in provider order.
fn target(
    input: &ArenaInputs<'_>,
    db: &ItemDb,
    directions: &[ArenaDirection],
) -> Option<ArenaTarget> {
    let owned = input.inventory.unwrap_or_default();
    let mut first = None;
    for (id, name) in ["common", "starting"]
        .into_iter()
        .flat_map(|group| arena_rows(input.rec, group))
    {
        if owned.contains(&id)
            || input.skips.contains(&id)
            || !db.availability(id, input.rules, Purpose::Target).legal
        {
            continue;
        }
        let Some(item) = db.item(id) else { continue };
        let tags = traits_of(item.tags.iter().map(String::as_str));
        let fits = directions
            .iter()
            .map(|direction| direction.trait_kind)
            .find(|trait_kind| tags.contains(trait_kind));
        let candidate = ArenaTarget {
            id,
            name: name.to_owned(),
            fits,
            own: false,
        };
        if fits.is_some() {
            return Some(candidate);
        }
        first.get_or_insert(candidate);
    }
    first
}

fn skill(rec: &Value, ranks: Option<[u8; 4]>) -> Option<ArenaSkill> {
    let skills = rec.get("skills")?;
    let key = skills
        .get("priority")?
        .as_array()?
        .iter()
        .find_map(Value::as_str)?;
    let order = skills
        .get("order")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|value| {
            let mut chars = value.chars();
            let key = chars.next()?;
            chars.next().is_none().then_some(key)
        })
        .collect::<Vec<_>>();
    let next = ranks.and_then(|ranks| {
        valid_arena_skill_order(
            &order
                .iter()
                .map(|key| match key {
                    'Q' => 1,
                    'W' => 2,
                    'E' => 3,
                    'R' => 4,
                    _ => 0,
                })
                .collect::<Vec<_>>(),
        )
        .then(|| next_point(&order, ranks))
        .flatten()
    });
    Some(ArenaSkill {
        key: key.to_owned(),
        next,
    })
}

fn tier_rank(tier: Option<&'static str>) -> u8 {
    match tier {
        Some("S") => 5,
        Some("A") => 4,
        Some("B") => 3,
        Some("C") => 2,
        Some("D") => 1,
        _ => 0,
    }
}

fn priority(
    offer: &OfferView,
    marks: &[MarkedPick],
    patch: Option<&str>,
    directions: &[ArenaDirection],
) -> Vec<ArenaPriority> {
    if !offer.visible {
        return Vec::new();
    }
    let rated: Vec<_> = offer
        .slots
        .iter()
        .filter(|slot| slot.tier.is_some() && slot.scope.is_some())
        .collect();
    // Ranks compare like with like: tiers of different populations are not
    // ordered against each other.
    let same_scope = rated.len() >= 2 && rated.iter().all(|slot| slot.scope == rated[0].scope);
    let mut ranked = rated;
    ranked.sort_by(|a, b| {
        tier_rank(b.tier)
            .cmp(&tier_rank(a.tier))
            .then_with(|| {
                b.pick_rate
                    .unwrap_or(0.0)
                    .total_cmp(&a.pick_rate.unwrap_or(0.0))
            })
            .then_with(|| a.slot.cmp(&b.slot))
    });
    let mut ranks = BTreeMap::new();
    if same_scope {
        let mut previous: Option<(Option<&'static str>, u64)> = None;
        let mut rank = 0u8;
        for (index, slot) in ranked.iter().enumerate() {
            let key = (slot.tier, slot.pick_rate.unwrap_or(-1.0).to_bits());
            if previous != Some(key) {
                rank = (index + 1) as u8;
                previous = Some(key);
            }
            ranks.insert(slot.slot, rank);
        }
    }
    offer
        .slots
        .iter()
        .map(|slot| {
            let marked = slot.id.is_some_and(|id| {
                marks
                    .iter()
                    .any(|pick| pick.key == offer.key && pick.id == id)
            });
            let fits = slot.id.and_then(|id| {
                let traits = augment_traits(patch, id);
                directions
                    .iter()
                    .map(|direction| direction.trait_kind)
                    .find(|trait_kind| traits.contains(trait_kind))
            });
            ArenaPriority {
                rank: ranks.get(&slot.slot).copied(),
                id: slot.id,
                name: slot.name.clone(),
                reason: if marked {
                    Some("live.arena.priority.marked")
                } else if fits.is_some() {
                    Some("live.arena.priority.fits")
                } else {
                    None
                },
                scope: slot.scope,
                tier: slot.tier,
                fits,
                marked,
            }
        })
        .collect()
}

/// The Arena decision of the running game. Outside Arena it is empty.
pub fn decide(input: &ArenaInputs<'_>) -> ArenaDecision {
    if input.rules.mode != ItemMode::Arena {
        return ArenaDecision::default();
    }
    let picks: Vec<ArenaPick> = input
        .marks
        .iter()
        .map(|mark| ArenaPick {
            key: mark.key.clone(),
            id: mark.id,
            name: mark.name.clone(),
            traits: augment_traits(input.patch, mark.id).into_iter().collect(),
        })
        .collect();
    let direction = match input.inventory {
        Some(owned) => direction(input.db, owned, &picks),
        None => Vec::new(),
    };
    let target = match (input.own_target, input.db) {
        (Some(id), Some(db)) => db.item(id).map(|item| ArenaTarget {
            id,
            name: item.name.clone(),
            fits: None,
            own: true,
        }),
        (None, Some(db)) => target(input, db, &direction),
        (_, None) => None,
    };
    let reason = if input.inventory.is_none() {
        Some("live.arena.inventoryUnknown")
    } else if direction.is_empty() {
        Some("live.arena.directionUnproven")
    } else {
        None
    };
    ArenaDecision {
        priorities: input.offer.map_or_else(Vec::new, |offer| {
            priority(offer, input.marks, input.patch, &direction)
        }),
        direction,
        target,
        skill: skill(input.rec, input.ranks),
        picks,
        reason,
    }
}

/// The own ability ranks of the wire (`abilities.Q` .. `abilities.R` as
/// integers), only when the snapshot's validity confirms them. A legacy
/// snapshot without validity, or with `abilities: false`, has no ranks.
pub fn ranks(live: &Value) -> Option<[u8; 4]> {
    if live["validity"]["abilities"] != Value::Bool(true) {
        return None;
    }
    let rank = |key: &str| live["abilities"][key].as_u64()?.try_into().ok();
    Some([rank("Q")?, rank("W")?, rank("E")?, rank("R")?])
}

#[cfg(test)]
mod tests {
    use crate::i18n::{self, Lang};

    use super::*;

    #[test]
    fn every_arena_decision_label_is_localized_in_all_supported_languages() {
        let mut keys = vec![
            "live.arena.decision.title",
            "live.arena.direction",
            "live.arena.why",
            "live.arena.next",
            "live.arena.next.fits",
            "live.arena.next.source",
            "live.arena.next.own",
            "live.arena.skill",
            "live.arena.skillNext",
            "live.arena.picks",
            "live.arena.picks.unchecked",
            "live.arena.priority",
            "live.arena.priority.marked",
            "live.arena.priority.fits",
            "live.arena.inventoryUnknown",
            "live.arena.directionUnproven",
        ];
        keys.extend(TRAITS.map(Trait::label_key));
        for key in keys {
            assert!(i18n::has_key(key), "missing Arena i18n key: {key}");
            for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko] {
                assert_ne!(
                    i18n::t(key, lang),
                    key,
                    "missing {lang:?} translation: {key}"
                );
            }
        }
    }

    #[test]
    fn ranks_follow_the_wire_shape_and_the_validity_gate() {
        let mut live = serde_json::json!({
            "validity": {"gold": true, "abilities": true, "scores": true},
            "abilities": {"Q": 2, "W": 1, "E": 1, "R": 1, "level": 5}
        });
        assert_eq!(ranks(&live), Some([2, 1, 1, 1]));
        live["validity"]["abilities"] = Value::Bool(false);
        assert_eq!(ranks(&live), None, "unconfirmed ranks are unknown");
        live.as_object_mut().unwrap().remove("validity");
        assert_eq!(ranks(&live), None, "a legacy snapshot proves no ranks");
    }
}
