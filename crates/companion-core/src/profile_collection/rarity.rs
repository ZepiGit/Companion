//! The rarity of a skin card (`collectionRarityBucket`, `COL_RARITY_ORDER` of
//! ui/profile-view.js). The backend folds the CDragon tokens into six
//! classes; a prestige skin arrives as mythic and is told apart by its name.
//! The class names the colour token of the card (`--rarity-<class>` in
//! ui/tokens.css), the order is the order of the showcase: the rarest tier
//! first.

/// The six tiers of the showcase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rarity {
    /// kMythic, kExalted and kTranscendent: the Sanctum and Hall of Legends
    /// skins, not buyable with RP.
    Mythic,
    /// 3250 RP.
    Ultimate,
    /// Mythic Essence or Battle Pass only.
    Prestige,
    /// 1820 RP.
    Legendary,
    /// 1350 RP.
    Epic,
    /// Up to 975 RP; also where an unknown future token lands, so a skin never
    /// disappears from the collection for lack of a group key.
    Rare,
}

impl Rarity {
    /// The order of the rail's rarity grid and of the rarity grouping, the
    /// rarest first (decided 2026-09-01).
    pub const ORDER: [Rarity; 6] = [
        Rarity::Mythic,
        Rarity::Ultimate,
        Rarity::Prestige,
        Rarity::Legendary,
        Rarity::Epic,
        Rarity::Rare,
    ];

    /// The class suffix: `r-<class>` on a card, a bar and a cell.
    pub fn class(self) -> &'static str {
        match self {
            Self::Mythic => "mythic",
            Self::Ultimate => "ultimate",
            Self::Prestige => "prestige",
            Self::Legendary => "legendary",
            Self::Epic => "epic",
            Self::Rare => "rare",
        }
    }

    /// The translation key of the tier's name.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Mythic => "profile.collection.rarity.mythic",
            Self::Ultimate => "profile.collection.rarity.ultimate",
            Self::Prestige => "profile.collection.rarity.prestige",
            Self::Legendary => "profile.collection.rarity.legendary",
            Self::Epic => "profile.collection.rarity.epic",
            Self::Rare => "profile.collection.rarity.rare",
        }
    }

    fn from_class(class: &str) -> Option<Self> {
        Self::ORDER
            .into_iter()
            .find(|rarity| rarity.class() == class)
    }
}

/// `/^Prestige\b/i`: the name starts with the word, in any case, and the word
/// ends there. `\b` knows only ASCII letters, digits and `_` as word
/// characters.
fn names_prestige(name: &str) -> bool {
    const WORD: &str = "prestige";
    let Some(start) = name.get(..WORD.len()) else {
        return false;
    };
    if !start.eq_ignore_ascii_case(WORD) {
        return false;
    }
    !name[WORD.len()..]
        .chars()
        .next()
        .is_some_and(|next| next.is_ascii_alphanumeric() || next == '_')
}

/// The tier of a skin: a name that starts with "Prestige" wins over whatever
/// token the backend sent; an unknown token is the default tier.
pub fn rarity_bucket(name: Option<&str>, rarity: Option<&str>) -> Rarity {
    if name.is_some_and(names_prestige) {
        return Rarity::Prestige;
    }
    rarity.and_then(Rarity::from_class).unwrap_or(Rarity::Rare)
}
