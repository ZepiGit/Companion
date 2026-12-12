//! Item legality: `itemAvailability`, `itemAllowed` and `canPriceItem`
//! (ui/shared.js:687-731).

use super::db::{Acquisition, ItemDb};
use super::present_version;
use crate::context::{normalize, normalize_context, GameContext};
use serde::Serialize;
use serde_json::Value;

/// What an item is asked for. The JS takes a string and answers
/// `unknown-purpose` for anything else; see [`ItemDb::availability_named`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// May the item be listed in the shop picker?
    Shop,
    /// May the item be recommended (default of the JS)?
    Recommendation,
    /// May the item be a direct purchase target for gold math?
    Target,
}

impl Purpose {
    /// The exact JS spellings; anything else, including other casing, is `None`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "shop" => Some(Self::Shop),
            "recommendation" => Some(Self::Recommendation),
            "target" => Some(Self::Target),
            _ => None,
        }
    }
}

/// The reason string of `itemAvailability`, one variant per JS value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    UnknownMode,
    ContextMapMismatch,
    UnknownPurpose,
    UnknownItem,
    AssetVersionMismatch,
    MapNotProven,
    VariantUnverified,
    UnsupportedVariant,
    AllyRestrictionUnverified,
    ChampionRestriction,
    Consumable,
    NotDirectPurchase,
    ArenaOfferNotDirectPurchase,
    TransformationBaseUnavailable,
    Transformation,
    NotPurchasable,
    DirectPurchase,
}

impl Reason {
    /// Every reason, so a test can check the golden file exercises them all.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub const ALL: [Reason; 17] = [
        Self::UnknownMode,
        Self::ContextMapMismatch,
        Self::UnknownPurpose,
        Self::UnknownItem,
        Self::AssetVersionMismatch,
        Self::MapNotProven,
        Self::VariantUnverified,
        Self::UnsupportedVariant,
        Self::AllyRestrictionUnverified,
        Self::ChampionRestriction,
        Self::Consumable,
        Self::NotDirectPurchase,
        Self::ArenaOfferNotDirectPurchase,
        Self::TransformationBaseUnavailable,
        Self::Transformation,
        Self::NotPurchasable,
        Self::DirectPurchase,
    ];
}

/// The verdict of `itemAvailability`: JSON-identical to the JS
/// `{ legal, acquisition, reason }`. `acquisition` is the item's own class
/// (`unavailable` when the item is unknown or the mode refused first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Availability {
    pub legal: bool,
    pub acquisition: Acquisition,
    pub reason: Reason,
}

/// The four game modes that have an item map; everything else is `Unknown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemMode {
    Rift,
    Aram,
    Mayhem,
    Arena,
    #[default]
    Unknown,
}

impl ItemMode {
    pub(crate) fn known(name: &str) -> Option<Self> {
        match name {
            "RIFT" => Some(Self::Rift),
            "ARAM" => Some(Self::Aram),
            "MAYHEM" => Some(Self::Mayhem),
            "ARENA" => Some(Self::Arena),
            _ => None,
        }
    }

    /// The Data Dragon map the mode buys from (Mayhem shares ARAM's map).
    fn map_id(self) -> Option<i64> {
        match self {
            Self::Rift => Some(11),
            Self::Aram | Self::Mayhem => Some(12),
            Self::Arena => Some(30),
            Self::Unknown => None,
        }
    }
}

/// The context fields item legality reads: the game identity (mode, map,
/// champion) plus the asset and variant pins.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemContext {
    pub mode: ItemMode,
    pub map_id: Option<i64>,
    /// Pins the asset patch; an empty string counts as absent, like in JS.
    pub asset_version: Option<String>,
    pub mode_variant: Option<String>,
    pub champion_id: Option<i64>,
}

impl From<&GameContext> for ItemContext {
    fn from(context: &GameContext) -> Self {
        Self {
            mode: ItemMode::known(context.mode).unwrap_or_default(),
            map_id: context.map_id,
            asset_version: context.asset_version.clone(),
            mode_variant: context.mode_variant.clone(),
            champion_id: context.champion_id,
        }
    }
}

impl ItemContext {
    /// The context the JS builds from a raw object (`itemAvailability` line
    /// 691): an object that already names one of the four modes is used as it
    /// is; anything else (`null`, `{}`, a queue id, an unknown mode) goes
    /// through `normalizeContext`. `Value::Null` stands for the JS `undefined`
    /// context and admits nothing.
    pub fn from_json(context: &Value) -> Self {
        let Some(mode) = context["mode"].as_str().and_then(ItemMode::known) else {
            return Self::from(&normalize_context(context));
        };
        Self {
            mode,
            // A mapId that is present but no integer can never equal a real
            // map id in JS (strict comparison), so it must never match here.
            map_id: match &context["mapId"] {
                Value::Null => None,
                other => Some(other.as_i64().unwrap_or(i64::MIN)),
            },
            asset_version: context["assetVersion"].as_str().map(str::to_owned),
            mode_variant: context["modeVariant"].as_str().map(str::to_owned),
            champion_id: context["championId"].as_i64(),
        }
    }
}

impl ItemDb {
    /// ui/shared.js:689 `itemAvailability`: one ID contract for search,
    /// imports, recommendations and live purchase targets.
    /// `sourcePatch` is statistics provenance and never an asset version.
    ///
    /// Checks run in the JS order (mode, map, purpose, item, asset version,
    /// map flag, variants, restrictions, consumables, acquisition) and the
    /// first failing one names the reason.
    pub fn availability(&self, id: i64, context: &ItemContext, purpose: Purpose) -> Availability {
        self.availability_for(id, context, Some(purpose))
    }

    /// Like [`availability`](Self::availability) for a purpose given as the JS
    /// string: an unknown name is denied as `unknown-purpose`, but only after
    /// the mode and map checks, exactly as in JS.
    pub fn availability_named(
        &self,
        id: i64,
        context: &ItemContext,
        purpose: &str,
    ) -> Availability {
        self.availability_for(id, context, Purpose::parse(purpose))
    }

    /// ui/shared.js:721 `itemAllowed`.
    pub fn item_allowed(&self, id: i64, context: &ItemContext, purpose: Purpose) -> bool {
        self.availability(id, context, purpose).legal
    }

    /// ui/shared.js:727 `canPriceItem`. Without a context historic gold math
    /// stays callable: any known, non-consumable direct purchase prices, and
    /// offers and transformations never do. With a context (even an empty
    /// one) the item must be a legal purchase target in it.
    pub fn can_price_item(&self, id: i64, context: Option<&ItemContext>) -> bool {
        match context {
            Some(context) => self.item_allowed(id, context, Purpose::Target),
            None => self
                .items
                .get(&id)
                .is_some_and(|item| !item.consumable && item.acquisition == Acquisition::Purchase),
        }
    }

    fn availability_for(
        &self,
        id: i64,
        context: &ItemContext,
        purpose: Option<Purpose>,
    ) -> Availability {
        let deny = |reason, acquisition| Availability {
            legal: false,
            acquisition,
            reason,
        };
        let Some(map) = context.mode.map_id() else {
            return deny(Reason::UnknownMode, Acquisition::Unavailable);
        };
        if context.map_id.is_some_and(|context_map| context_map != map) {
            return deny(Reason::ContextMapMismatch, Acquisition::Unavailable);
        }
        let Some(purpose) = purpose else {
            return deny(Reason::UnknownPurpose, Acquisition::Unavailable);
        };
        let Some(item) = self.items.get(&id) else {
            return deny(Reason::UnknownItem, Acquisition::Unavailable);
        };
        // Items always carry an acquisition here; the JS fallback to
        // "unavailable" only exists for hand-built items without one.
        let acquisition = item.acquisition;
        let version = present_version(&context.asset_version)
            .or_else(|| present_version(&self.item_version))
            .or_else(|| present_version(&self.version));
        let item_version = present_version(&self.item_version);
        if version != Some(item.asset_version.as_str())
            || item_version.is_some_and(|installed| item.asset_version != installed)
        {
            return deny(Reason::AssetVersionMismatch, acquisition);
        }
        if item.maps.get(&map.to_string()) != Some(&Value::Bool(true)) {
            return deny(Reason::MapNotProven, acquisition);
        }
        let variant_mode = matches!(context.mode, ItemMode::Mayhem | ItemMode::Arena);
        if variant_mode && (!item.provenance.variant_known || item.provenance.catalog.is_none()) {
            return deny(Reason::VariantUnverified, acquisition);
        }
        let context_variant = context.mode_variant.as_deref().unwrap_or("").to_lowercase();
        if item.mode_variant.as_deref() == Some("project_jade")
            || matches!(
                context_variant.as_str(),
                "project_jade" | "jade" | "league_classic"
            )
        {
            return deny(Reason::UnsupportedVariant, acquisition);
        }
        if item.required_ally.is_some() {
            return deny(Reason::AllyRestrictionUnverified, acquisition);
        }
        if let Some(required) = &item.required_champion {
            let slug = context
                .champion_id
                .and_then(|champion| self.champion_slugs.get(&champion));
            if !slug.is_some_and(|slug| normalize(slug) == normalize(required)) {
                return deny(Reason::ChampionRestriction, acquisition);
            }
        }
        if item.consumable && purpose != Purpose::Shop {
            return deny(Reason::Consumable, acquisition);
        }
        match acquisition {
            Acquisition::ArenaOffer => {
                if context.mode == ItemMode::Arena && purpose == Purpose::Recommendation {
                    Availability {
                        legal: true,
                        acquisition,
                        reason: Reason::ArenaOfferNotDirectPurchase,
                    }
                } else {
                    deny(Reason::NotDirectPurchase, acquisition)
                }
            }
            Acquisition::Transformation => {
                if purpose != Purpose::Recommendation {
                    return deny(Reason::NotDirectPurchase, acquisition);
                }
                // The recursion asks for the shop, which a transformation
                // never passes, so it cannot loop even on a cyclic recipe.
                let base_legal = item.special_recipe != 0
                    && self
                        .availability_for(item.special_recipe, context, Some(Purpose::Shop))
                        .legal;
                if base_legal {
                    Availability {
                        legal: true,
                        acquisition,
                        reason: Reason::Transformation,
                    }
                } else {
                    deny(Reason::TransformationBaseUnavailable, acquisition)
                }
            }
            _ if acquisition != Acquisition::Purchase || !item.purchasable || !item.in_store => {
                deny(Reason::NotPurchasable, acquisition)
            }
            _ => Availability {
                legal: true,
                acquisition,
                reason: Reason::DirectPurchase,
            },
        }
    }
}
