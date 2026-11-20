//! How the arguments of a command are bound, written to match Tauri's own
//! binding of command parameters, so the UI reads the same errors from either
//! backend.
//!
//! Tauri (2.11.2) parses a command's parameters one by one in declaration
//! order and answers with the first failure. The key of a parameter is its name
//! in camelCase. The error text is
//! `invalid args `{key}` for command `{command}`: {error}` (`src/error.rs:59`).
//! A key that is missing from the argument object is the error
//! `command {command} missing required key {key}` (`src/ipc/command.rs:99-102`),
//! except for an `Option` parameter, which takes a missing key as `None`
//! (`src/ipc/command.rs:134-143`); an explicit `null` is `None` as well, and any
//! other value is handed to serde_json's `Value` deserializer, which words the
//! type errors. Keys the command does not name are ignored, and an argument
//! value that is not an object has no keys at all (`Value::get`).
//!
//! [`bind`] is the whole binding step of a command and has no effect. The
//! in-process backend runs a command only from the [`Call`] it returns, so the
//! argument structs here are the single definition of what each command
//! accepts: the dispatch cannot bind one struct and run another.

use crate::jungle_route::JungleRouteSide;
use crate::jungle_tracker;
use companion_ipc::CommandName;
use serde::de::{DeserializeOwned, Deserializer, Error as _, Visitor};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// A command whose arguments are bound; run by the in-process backend. Opaque
/// outside the crate, but `Debug`, so tests can compare what a binding holds.
#[derive(Debug)]
pub struct BoundCall(pub(crate) Call);

/// Binds the JSON arguments of `cmd` without running it.
pub fn bind(cmd: CommandName, args: &Value) -> Result<BoundCall, String> {
    Binder {
        command: cmd.as_str(),
        args: args.as_object(),
    }
    .call(cmd)
    .map(BoundCall)
}

struct Binder<'a> {
    command: &'static str,
    args: Option<&'a Map<String, Value>>,
}

impl Binder<'_> {
    /// One parameter, as Tauri's `CommandArg` binds it.
    fn arg<T: DeserializeOwned>(&self, key: &'static str) -> Result<T, String> {
        let item = Item {
            command: self.command,
            key,
            value: self.args.and_then(|args| args.get(key)),
        };
        T::deserialize(item).map_err(|error| {
            format!(
                "invalid args `{key}` for command `{}`: {error}",
                self.command
            )
        })
    }
}

/// A parameter's place in the argument object; the twin of Tauri's
/// `CommandItem` deserializer.
struct Item<'a> {
    command: &'static str,
    key: &'static str,
    value: Option<&'a Value>,
}

impl<'a> Item<'a> {
    fn present(&self) -> Result<&'a Value, serde_json::Error> {
        self.value.ok_or_else(|| {
            serde_json::Error::custom(format!(
                "command {} missing required key {}",
                self.command, self.key
            ))
        })
    }
}

/// Forwards a deserializer method to the value, or fails when there is none.
macro_rules! pass {
    ($method:ident $(, $arg:ident: $ty:ty)*) => {
        fn $method<V: Visitor<'de>>(self $(, $arg: $ty)*, visitor: V) -> Result<V::Value, Self::Error> {
            self.present()?.$method($($arg,)* visitor)
        }
    };
}

impl<'de> Deserializer<'de> for Item<'de> {
    type Error = serde_json::Error;

    pass!(deserialize_any);
    pass!(deserialize_bool);
    pass!(deserialize_i8);
    pass!(deserialize_i16);
    pass!(deserialize_i32);
    pass!(deserialize_i64);
    pass!(deserialize_i128);
    pass!(deserialize_u8);
    pass!(deserialize_u16);
    pass!(deserialize_u32);
    pass!(deserialize_u64);
    pass!(deserialize_u128);
    pass!(deserialize_f32);
    pass!(deserialize_f64);
    pass!(deserialize_char);
    pass!(deserialize_str);
    pass!(deserialize_string);
    pass!(deserialize_bytes);
    pass!(deserialize_byte_buf);
    pass!(deserialize_unit);
    pass!(deserialize_unit_struct, name: &'static str);
    pass!(deserialize_newtype_struct, name: &'static str);
    pass!(deserialize_seq);
    pass!(deserialize_tuple, len: usize);
    pass!(deserialize_tuple_struct, name: &'static str, len: usize);
    pass!(deserialize_map);
    pass!(deserialize_struct, name: &'static str, fields: &'static [&'static str]);
    pass!(deserialize_enum, name: &'static str, variants: &'static [&'static str]);
    pass!(deserialize_identifier);
    pass!(deserialize_ignored_any);

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self.value {
            Some(value) => value.deserialize_option(visitor),
            None => visitor.visit_none(),
        }
    }
}

/// The parameters of one command, bound in the order they are written.
trait Bind: Sized {
    fn bind(binder: &Binder<'_>) -> Result<Self, String>;
}

/// Declares the argument struct of a command: each field is a parameter, with
/// the key it has on the wire. Written in the order of the Tauri wrapper's
/// signature, because the first parameter that fails is the one reported.
macro_rules! args {
    ($name:ident { $($field:ident: $ty:ty = $key:literal),+ $(,)? }) => {
        #[derive(Debug)]
        pub(crate) struct $name {
            $(pub(crate) $field: $ty),+
        }

        impl Bind for $name {
            fn bind(binder: &Binder<'_>) -> Result<Self, String> {
                Ok(Self { $($field: binder.arg($key)?),+ })
            }
        }
    };
}

args!(EnabledArgs {
    enabled: bool = "enabled"
});
args!(EnableArgs {
    enable: bool = "enable"
});
args!(ShowArgs {
    show: bool = "show"
});
args!(KeysArgs { keys: Vec<String> = "keys" });

/// The native overlay bridge exists on Windows only; elsewhere the frame is not
/// interpreted.
#[cfg(windows)]
pub(crate) type MinimapFrame = crate::native_overlay_bridge::MinimapFrame;
#[cfg(not(windows))]
pub(crate) type MinimapFrame = Value;
args!(FrameArgs {
    frame: MinimapFrame = "frame"
});

args!(ImportRunesArgs {
    name: String = "name",
    primary_style: i64 = "primaryStyle",
    sub_style: i64 = "subStyle",
    perks: Vec<i64> = "perks",
});
args!(ImportSpellsArgs {
    spell1: i64 = "spell1",
    spell2: i64 = "spell2"
});
args!(AugmentTiersArgs {
    champion_id: i64 = "championId",
    mode: String = "mode",
    mode_variant: Option<String> = "modeVariant",
});
args!(JungleConfigArgs {
    config: jungle_tracker::Config = "config"
});
args!(JungleRouteArgs {
    champion_key: String = "championKey",
    side: JungleRouteSide = "side"
});
args!(GameIdArgs {
    game_id: i64 = "gameId"
});
args!(QueryArgs {
    query: String = "query"
});
args!(PuuidArgs {
    puuid: String = "puuid"
});
args!(OptionalPuuidArgs { puuid: Option<String> = "puuid" });
args!(CollectionArgs { puuid: Option<String> = "puuid", catalog: Option<bool> = "catalog" });
args!(UrlArgs {
    url: String = "url"
});
args!(MatchHistoryArgs {
    limit: u32 = "limit",
    offset: u32 = "offset",
    queue_id: Option<u32> = "queueId",
});
args!(ProfileStatsArgs { puuid: Option<String> = "puuid", limit: u32 = "limit" });
args!(RankHistoryArgs {
    puuid: String = "puuid",
    queue: String = "queue",
    limit: u32 = "limit"
});
args!(RiotBackfillArgs { region: String = "region", count: Option<u32> = "count" });
args!(RecommendationsArgs {
    slug: String = "slug",
    champion_id: i64 = "championId",
    position: String = "position",
    tier: Option<String> = "tier",
    region: Option<String> = "region",
    mode_variant: Option<String> = "modeVariant",
});
args!(SynergiesArgs {
    slug: String = "slug",
    position: String = "position",
    tier: Option<String> = "tier",
    region: Option<String> = "region",
});
args!(TrendsArgs {
    slug: String = "slug",
    position: String = "position",
    tier: Option<String> = "tier",
    region: Option<String> = "region",
    champion_id: Option<i64> = "championId",
});
args!(TierListArgs {
    queue: String = "queue",
    role: Option<String> = "role",
    tier: Option<String> = "tier",
    region: Option<String> = "region",
});
args!(SlugChampionArgs {
    slug: String = "slug",
    champion_id: i64 = "championId"
});
args!(DraftIntelArgs {
    my_champion_id: i64 = "myChampionId",
    ally_ids: Vec<i64> = "allyIds",
    enemy_ids: Vec<i64> = "enemyIds",
});
args!(PickSuggestionsArgs {
    enemy_ids: Vec<i64> = "enemyIds",
    position: Option<String> = "position",
    tier: Option<String> = "tier",
    region: Option<String> = "region",
});
args!(StorageInitializeArgs {
    legacy_entries: BTreeMap<String, String> = "legacyEntries",
    legacy_read_succeeded: bool = "legacyReadSucceeded",
});
args!(StorageSetArgs {
    key: String = "key",
    value: String = "value",
    source_id: String = "sourceId",
});
args!(StorageRemoveArgs {
    key: String = "key",
    source_id: String = "sourceId"
});
args!(ImportSettingsArgs {
    json_str: String = "jsonStr",
    mode: String = "mode"
});
// The catalog commands: the locale, whether the caller asks for the load
// status next to the catalog, whether a failure of the newest patch may fall
// back to its predecessor, the patch to load and the predecessor a cold load
// of it takes (`companion_ipc::payloads::catalog`).
args!(CatalogArgs {
    locale: Option<String> = "locale",
    with_status: Option<bool> = "withStatus",
    allow_fallback: Option<bool> = "allowFallback",
    version: Option<String> = "version",
    fallback_version: Option<String> = "fallbackVersion",
});

/// The arguments of a catalog command, bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogCall {
    pub locale: Option<String>,
    pub with_status: Option<bool>,
    pub allow_fallback: Option<bool>,
    pub version: Option<String>,
    pub fallback_version: Option<String>,
}

/// The arguments of a catalog command (`get_item_db`, `get_static_meta`)
/// bound as the Tauri wrapper binds them, or the error of the first parameter
/// that fails. The overlay pipe dispatch binds through here, so its callers
/// read the same answer as a webview's.
pub fn catalog_args(cmd: CommandName, args: &Value) -> Result<CatalogCall, String> {
    let bound = CatalogArgs::bind(&Binder {
        command: cmd.as_str(),
        args: args.as_object(),
    })?;
    Ok(CatalogCall {
        locale: bound.locale,
        with_status: bound.with_status,
        allow_fallback: bound.allow_fallback,
        version: bound.version,
        fallback_version: bound.fallback_version,
    })
}

/// Declares [`Call`], one variant per command with the arguments it was bound
/// to, and the `match` that binds them. Both come from the one list below, and
/// `Binder::call` has no wildcard: a command added to `companion-ipc` does not
/// compile until it is listed.
macro_rules! calls {
    ($($variant:ident $(($args:ty))?),+ $(,)?) => {
        #[derive(Debug)]
        pub(crate) enum Call {
            $($variant $(($args))?),+
        }

        impl Binder<'_> {
            fn call(&self, cmd: CommandName) -> Result<Call, String> {
                Ok(match cmd {
                    $(CommandName::$variant => calls!(@make self, $variant $(($args))?)),+
                })
            }
        }
    };
    (@make $binder:ident, $variant:ident) => { Call::$variant };
    (@make $binder:ident, $variant:ident ($args:ty)) => {
        Call::$variant(<$args as Bind>::bind($binder)?)
    };
}

calls! {
    // Overlay and window
    GetOverlayControl,
    SetOverlayControl(EnabledArgs),
    SetOverlayMoveMode(EnableArgs),
    PreviewOverlay(ShowArgs),
    SetMonitoredKeys(KeysArgs),
    PublishNativeOverlayMinimap(FrameArgs),
    SetLoadscreenEnabled(EnableArgs),
    GetLoadscreenEnabled,
    SetLoadscreenLiveEnabled(EnableArgs),
    GetLoadscreenLiveEnabled,
    GetLoadscreenLiveOnlyEnabled,
    SetLoadscreenLiveOnlyEnabled(EnableArgs),
    ReplayRuntimeSnapshot,
    // Game configuration (opt-in)
    CheckGameConfig,
    GetGameWindowMode,
    SetBorderlessWindowed,
    RestoreGameConfig,
    ImportRunes(ImportRunesArgs),
    ImportSpells(ImportSpellsArgs),
    // Tracker
    GetAugmentSelectionSnapshot,
    SetAugmentOverlayEnabled(EnabledArgs),
    FetchChampionAugmentTiers(AugmentTiersArgs),
    GetJungleTrackerSnapshot,
    SetJungleTrackerConfig(JungleConfigArgs),
    DetectJungleTrackerCalibration,
    GetJungleRoute(JungleRouteArgs),
    GetRelicTimersSnapshot,
    SetRelicTrackerEnabled(EnabledArgs),
    // Profile and history
    GetProfile,
    GetMatchDetail(GameIdArgs),
    GetMatchTimeline(GameIdArgs),
    SearchSummoner(QueryArgs),
    GetProfileFor(PuuidArgs),
    GetSeasonRanks(OptionalPuuidArgs),
    GetCollection(CollectionArgs),
    GetCollectionAsset(UrlArgs),
    SyncMatchHistory,
    GetMatchHistory(MatchHistoryArgs),
    GetMatchDetails(GameIdArgs),
    GetProfileStats(ProfileStatsArgs),
    GetRankHistory(RankHistoryArgs),
    RiotBackfill(RiotBackfillArgs),
    GetMatchV5Timeline(GameIdArgs),
    // Recommendations and draft
    FetchRecommendations(RecommendationsArgs),
    FetchSynergies(SynergiesArgs),
    FetchChampionTrends(TrendsArgs),
    FetchTierList(TierListArgs),
    FetchProbuilds(SlugChampionArgs),
    FetchMayhemAugments(SlugChampionArgs),
    GetMayhemTiers,
    GetDraftIntel(DraftIntelArgs),
    GetPickSuggestions(PickSuggestionsArgs),
    // App, updates, storage
    CheckUpdate,
    OpenRelease(UrlArgs),
    StorageInitialize(StorageInitializeArgs),
    StorageSet(StorageSetArgs),
    StorageRemove(StorageRemoveArgs),
    ExportSettings,
    ImportSettings(ImportSettingsArgs),
    // Static catalogs
    GetItemDb(CatalogArgs),
    GetStaticMeta(CatalogArgs),
    GetImage(UrlArgs),
    GetDataDragonVersion,
}
