//! Event names and the event envelope. The strings are the wire contract
//! (`contract.md` section 2, taken from the `app.emit(...)` call sites):
//! windows listen for them byte for byte, so a renamed event silently
//! reaches nobody. `tests/names.rs` pins every spelling.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::RawValue;
use std::fmt;
use std::str::FromStr;

/// Every event name the backend emits, in `contract.md` table order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventName {
    Status,
    Gameflow,
    Locale,
    Summoner,
    ChampSelect,
    MatchHistory,
    AugmentPicks,
    Live,
    LoadingScreen,
    RelicTimers,
    JungleTracker,
    ScoreboardGeometry,
    AugmentSelection,
    MoveMode,
    OverlayControl,
    OverlayHint,
    GlobalKey,
    MayhemTiers,
    AppStorageChanged,
}

impl EventName {
    /// All 19 events, in `contract.md` table order.
    pub const ALL: [EventName; 19] = [
        Self::Status,
        Self::Gameflow,
        Self::Locale,
        Self::Summoner,
        Self::ChampSelect,
        Self::MatchHistory,
        Self::AugmentPicks,
        Self::Live,
        Self::LoadingScreen,
        Self::RelicTimers,
        Self::JungleTracker,
        Self::ScoreboardGeometry,
        Self::AugmentSelection,
        Self::MoveMode,
        Self::OverlayControl,
        Self::OverlayHint,
        Self::GlobalKey,
        Self::MayhemTiers,
        Self::AppStorageChanged,
    ];

    /// The exact wire spelling of the event.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Gameflow => "gameflow",
            Self::Locale => "locale",
            Self::Summoner => "summoner",
            Self::ChampSelect => "champ-select",
            Self::MatchHistory => "match-history",
            Self::AugmentPicks => "augment-picks",
            Self::Live => "live",
            Self::LoadingScreen => "loading-screen",
            Self::RelicTimers => "relic-timers",
            Self::JungleTracker => "jungle-tracker",
            Self::ScoreboardGeometry => "scoreboard-geometry",
            Self::AugmentSelection => "augment-selection",
            Self::MoveMode => "move-mode",
            Self::OverlayControl => "overlay-control",
            Self::OverlayHint => "overlay-hint",
            Self::GlobalKey => "global-key",
            Self::MayhemTiers => "mayhem-tiers",
            Self::AppStorageChanged => "app-storage-changed",
        }
    }
}

impl fmt::Display for EventName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EventName {
    type Err = crate::UnknownName;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .iter()
            .copied()
            .find(|name| name.as_str() == s)
            .ok_or_else(|| crate::UnknownName(s.to_owned()))
    }
}

impl Serialize for EventName {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EventName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::from_str(&name).map_err(serde::de::Error::custom)
    }
}

/// One event on the seam: the wire name plus the payload JSON, untouched.
/// `Box<RawValue>` keeps the payload byte-identical instead of rebuilding it
/// from a parsed tree; consumers deserialize their own typed view of it
/// (`payloads`), and the pipe backend can forward what it received.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppEvent {
    pub name: EventName,
    pub payload: Box<RawValue>,
}
