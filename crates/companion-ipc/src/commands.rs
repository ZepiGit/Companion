//! Command names and the argument objects of the overlay commands.
//! The command strings are the wire contract (`contract.md` section 1,
//! taken from `tauri::generate_handler!`); `tests/names.rs` pins every
//! spelling against the source of truth.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

/// Every command the backend registers, in `contract.md` table order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandName {
    // Overlay and window
    GetOverlayControl,
    SetOverlayControl,
    SetOverlayMoveMode,
    PreviewOverlay,
    SetMonitoredKeys,
    PublishNativeOverlayMinimap,
    SetLoadscreenEnabled,
    GetLoadscreenEnabled,
    SetLoadscreenLiveEnabled,
    GetLoadscreenLiveEnabled,
    GetLoadscreenLiveOnlyEnabled,
    SetLoadscreenLiveOnlyEnabled,
    ReplayRuntimeSnapshot,
    // Game configuration (Vanguard-relevant, opt-in)
    CheckGameConfig,
    GetGameWindowMode,
    SetBorderlessWindowed,
    RestoreGameConfig,
    ImportRunes,
    ImportSpells,
    // Tracker
    GetAugmentSelectionSnapshot,
    SetAugmentOverlayEnabled,
    FetchChampionAugmentTiers,
    GetJungleTrackerSnapshot,
    SetJungleTrackerConfig,
    DetectJungleTrackerCalibration,
    GetJungleRoute,
    GetRelicTimersSnapshot,
    SetRelicTrackerEnabled,
    // Profile and history
    GetProfile,
    GetMatchDetail,
    GetMatchTimeline,
    SearchSummoner,
    GetProfileFor,
    GetSeasonRanks,
    GetCollection,
    GetCollectionAsset,
    SyncMatchHistory,
    GetMatchHistory,
    GetMatchDetails,
    GetProfileStats,
    GetRankHistory,
    RiotBackfill,
    GetMatchV5Timeline,
    // Recommendations and draft
    FetchRecommendations,
    FetchSynergies,
    FetchChampionTrends,
    FetchTierList,
    FetchProbuilds,
    FetchMayhemAugments,
    GetMayhemTiers,
    GetDraftIntel,
    GetPickSuggestions,
    // App, updates, storage
    CheckUpdate,
    OpenRelease,
    StorageInitialize,
    StorageSet,
    StorageRemove,
    ExportSettings,
    ImportSettings,
    // Static catalogs (ticket 25)
    GetItemDb,
    GetStaticMeta,
    GetImage,
    GetDataDragonVersion,
}

impl CommandName {
    /// All 63 commands, in `contract.md` table order.
    pub const ALL: [CommandName; 63] = [
        Self::GetOverlayControl,
        Self::SetOverlayControl,
        Self::SetOverlayMoveMode,
        Self::PreviewOverlay,
        Self::SetMonitoredKeys,
        Self::PublishNativeOverlayMinimap,
        Self::SetLoadscreenEnabled,
        Self::GetLoadscreenEnabled,
        Self::SetLoadscreenLiveEnabled,
        Self::GetLoadscreenLiveEnabled,
        Self::GetLoadscreenLiveOnlyEnabled,
        Self::SetLoadscreenLiveOnlyEnabled,
        Self::ReplayRuntimeSnapshot,
        Self::CheckGameConfig,
        Self::GetGameWindowMode,
        Self::SetBorderlessWindowed,
        Self::RestoreGameConfig,
        Self::ImportRunes,
        Self::ImportSpells,
        Self::GetAugmentSelectionSnapshot,
        Self::SetAugmentOverlayEnabled,
        Self::FetchChampionAugmentTiers,
        Self::GetJungleTrackerSnapshot,
        Self::SetJungleTrackerConfig,
        Self::DetectJungleTrackerCalibration,
        Self::GetJungleRoute,
        Self::GetRelicTimersSnapshot,
        Self::SetRelicTrackerEnabled,
        Self::GetProfile,
        Self::GetMatchDetail,
        Self::GetMatchTimeline,
        Self::SearchSummoner,
        Self::GetProfileFor,
        Self::GetSeasonRanks,
        Self::GetCollection,
        Self::GetCollectionAsset,
        Self::SyncMatchHistory,
        Self::GetMatchHistory,
        Self::GetMatchDetails,
        Self::GetProfileStats,
        Self::GetRankHistory,
        Self::RiotBackfill,
        Self::GetMatchV5Timeline,
        Self::FetchRecommendations,
        Self::FetchSynergies,
        Self::FetchChampionTrends,
        Self::FetchTierList,
        Self::FetchProbuilds,
        Self::FetchMayhemAugments,
        Self::GetMayhemTiers,
        Self::GetDraftIntel,
        Self::GetPickSuggestions,
        Self::CheckUpdate,
        Self::OpenRelease,
        Self::StorageInitialize,
        Self::StorageSet,
        Self::StorageRemove,
        Self::ExportSettings,
        Self::ImportSettings,
        Self::GetItemDb,
        Self::GetStaticMeta,
        Self::GetImage,
        Self::GetDataDragonVersion,
    ];

    /// The exact wire spelling of the command.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GetOverlayControl => "get_overlay_control",
            Self::SetOverlayControl => "set_overlay_control",
            Self::SetOverlayMoveMode => "set_overlay_move_mode",
            Self::PreviewOverlay => "preview_overlay",
            Self::SetMonitoredKeys => "set_monitored_keys",
            Self::PublishNativeOverlayMinimap => "publish_native_overlay_minimap",
            Self::SetLoadscreenEnabled => "set_loadscreen_enabled",
            Self::GetLoadscreenEnabled => "get_loadscreen_enabled",
            Self::SetLoadscreenLiveEnabled => "set_loadscreen_live_enabled",
            Self::GetLoadscreenLiveEnabled => "get_loadscreen_live_enabled",
            Self::GetLoadscreenLiveOnlyEnabled => "get_loadscreen_live_only_enabled",
            Self::SetLoadscreenLiveOnlyEnabled => "set_loadscreen_live_only_enabled",
            Self::ReplayRuntimeSnapshot => "replay_runtime_snapshot",
            Self::CheckGameConfig => "check_game_config",
            Self::GetGameWindowMode => "get_game_window_mode",
            Self::SetBorderlessWindowed => "set_borderless_windowed",
            Self::RestoreGameConfig => "restore_game_config",
            Self::ImportRunes => "import_runes",
            Self::ImportSpells => "import_spells",
            Self::GetAugmentSelectionSnapshot => "get_augment_selection_snapshot",
            Self::SetAugmentOverlayEnabled => "set_augment_overlay_enabled",
            Self::FetchChampionAugmentTiers => "fetch_champion_augment_tiers",
            Self::GetJungleTrackerSnapshot => "get_jungle_tracker_snapshot",
            Self::SetJungleTrackerConfig => "set_jungle_tracker_config",
            Self::DetectJungleTrackerCalibration => "detect_jungle_tracker_calibration",
            Self::GetJungleRoute => "get_jungle_route",
            Self::GetRelicTimersSnapshot => "get_relic_timers_snapshot",
            Self::SetRelicTrackerEnabled => "set_relic_tracker_enabled",
            Self::GetProfile => "get_profile",
            Self::GetMatchDetail => "get_match_detail",
            Self::GetMatchTimeline => "get_match_timeline",
            Self::SearchSummoner => "search_summoner",
            Self::GetProfileFor => "get_profile_for",
            Self::GetSeasonRanks => "get_season_ranks",
            Self::GetCollection => "get_collection",
            Self::GetCollectionAsset => "get_collection_asset",
            Self::SyncMatchHistory => "sync_match_history",
            Self::GetMatchHistory => "get_match_history",
            Self::GetMatchDetails => "get_match_details",
            Self::GetProfileStats => "get_profile_stats",
            Self::GetRankHistory => "get_rank_history",
            Self::RiotBackfill => "riot_backfill",
            Self::GetMatchV5Timeline => "get_match_v5_timeline",
            Self::FetchRecommendations => "fetch_recommendations",
            Self::FetchSynergies => "fetch_synergies",
            Self::FetchChampionTrends => "fetch_champion_trends",
            Self::FetchTierList => "fetch_tier_list",
            Self::FetchProbuilds => "fetch_probuilds",
            Self::FetchMayhemAugments => "fetch_mayhem_augments",
            Self::GetMayhemTiers => "get_mayhem_tiers",
            Self::GetDraftIntel => "get_draft_intel",
            Self::GetPickSuggestions => "get_pick_suggestions",
            Self::CheckUpdate => "check_update",
            Self::OpenRelease => "open_release",
            Self::StorageInitialize => "storage_initialize",
            Self::StorageSet => "storage_set",
            Self::StorageRemove => "storage_remove",
            Self::ExportSettings => "export_settings",
            Self::ImportSettings => "import_settings",
            Self::GetItemDb => "get_item_db",
            Self::GetStaticMeta => "get_static_meta",
            Self::GetImage => "get_image",
            Self::GetDataDragonVersion => "get_data_dragon_version",
        }
    }
}

impl fmt::Display for CommandName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CommandName {
    type Err = crate::UnknownName;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .iter()
            .copied()
            .find(|name| name.as_str() == s)
            .ok_or_else(|| crate::UnknownName(s.to_owned()))
    }
}

impl Serialize for CommandName {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for CommandName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::from_str(&name).map_err(serde::de::Error::custom)
    }
}

/// Mirror of `src-tauri/src/jungle_route.rs::JungleRouteSide` on the wire:
/// lowercase `"blue"` / `"red"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JungleRouteSide {
    Blue,
    Red,
}

// The twelve overlay commands from `contract.md` section 3 and their argument
// objects. Tauri rewrites Rust argument names to camelCase (contract.md
// section 1), so every multi-word field carries that spelling; the unit test
// below pins the JSON keys.

/// Arguments of `get_overlay_control` (none — Tauri still receives `{}`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetOverlayControlArgs {}

/// Arguments of `set_overlay_move_mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetOverlayMoveModeArgs {
    pub enable: bool,
}

/// Arguments of `publish_native_overlay_minimap`. The frame type itself is
/// modelled when the native overlay ticket adds it; until then it passes
/// through untyped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishNativeOverlayMinimapArgs {
    pub frame: Value,
}

/// Arguments of `get_jungle_route`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetJungleRouteArgs {
    pub champion_key: String,
    pub side: JungleRouteSide,
}

/// Arguments of `get_relic_timers_snapshot` (none — Tauri still receives `{}`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetRelicTimersSnapshotArgs {}

/// Arguments of `get_jungle_tracker_snapshot` (none — Tauri still receives `{}`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetJungleTrackerSnapshotArgs {}

/// Arguments of `set_jungle_tracker_config`. The tracker `Config` type itself
/// is modelled with the tracker ticket; until then it passes through untyped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetJungleTrackerConfigArgs {
    pub config: Value,
}

/// Arguments of `get_augment_selection_snapshot` (none — Tauri still receives `{}`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetAugmentSelectionSnapshotArgs {}

/// Arguments of `storage_initialize`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInitializeArgs {
    pub legacy_entries: BTreeMap<String, String>,
    pub legacy_read_succeeded: bool,
}

/// Arguments of `storage_set`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSetArgs {
    pub key: String,
    pub value: String,
    pub source_id: String,
}

/// Arguments of `storage_remove`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageRemoveArgs {
    pub key: String,
    pub source_id: String,
}

/// Arguments of `replay_runtime_snapshot` (none — Tauri still receives `{}`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayRuntimeSnapshotArgs {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Tauri expects camelCase argument keys; the structs must produce them.
    #[test]
    fn argument_structs_serialize_the_camel_case_keys_tauri_expects() {
        assert_eq!(
            serde_json::to_value(SetOverlayMoveModeArgs { enable: true }).unwrap(),
            json!({ "enable": true })
        );
        assert_eq!(
            serde_json::to_value(GetJungleRouteArgs {
                champion_key: "Ahri".to_owned(),
                side: JungleRouteSide::Red,
            })
            .unwrap(),
            json!({ "championKey": "Ahri", "side": "red" })
        );
        assert_eq!(
            serde_json::to_value(StorageInitializeArgs {
                legacy_entries: BTreeMap::from([("uiLang_v1".to_owned(), "en".to_owned())]),
                legacy_read_succeeded: true,
            })
            .unwrap(),
            json!({ "legacyEntries": { "uiLang_v1": "en" }, "legacyReadSucceeded": true })
        );
        assert_eq!(
            serde_json::to_value(StorageSetArgs {
                key: "timers_v1".to_owned(),
                value: "1".to_owned(),
                source_id: "main".to_owned(),
            })
            .unwrap(),
            json!({ "key": "timers_v1", "value": "1", "sourceId": "main" })
        );
        assert_eq!(
            serde_json::to_value(StorageRemoveArgs {
                key: "timers_v1".to_owned(),
                source_id: "main".to_owned(),
            })
            .unwrap(),
            json!({ "key": "timers_v1", "sourceId": "main" })
        );
    }

    /// Argument-free commands serialize to the empty object Tauri receives.
    #[test]
    fn argument_free_commands_serialize_an_empty_object() {
        assert_eq!(
            serde_json::to_value(GetOverlayControlArgs {}).unwrap(),
            json!({})
        );
    }
}
