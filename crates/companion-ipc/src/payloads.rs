//! Typed payloads for the events the overlay and main windows read
//! (contract.md section 2). Conventions:
//!
//! - Unknown fields are ignored (no `deny_unknown_fields`), so the backend
//!   may add fields without breaking older windows.
//! - Missing `Option` fields deserialize to `None`; keys the backend emits
//!   as explicit `null` stay `null` on re-serialization.
//! - Events without a typed payload here still travel inside `AppEvent` as
//!   raw JSON; UI tickets add their types in this module and extend the
//!   match in `tests/roundtrip.rs`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod history;
pub mod profile;

/// `status` — lifecycle of one backend source (data dragon, game watcher, LCU).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusPayload {
    /// Source id, e.g. `"ddragon"` or `"lcu"`.
    pub source: String,
    /// Human-readable state line, passed through verbatim.
    pub state: String,
}

/// `gameflow` — phase change of the LCU client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameflowPayload {
    /// Raw phase, e.g. `"MainMenu"`, `"ChampSelect"`, `"InProgress"`.
    pub phase: String,
}

/// `locale` — client language change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalePayload {
    pub locale: String,
}

/// `summoner` — login or account switch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummonerPayload {
    pub puuid: String,
    /// Riot id game name, falling back to the display name, `""` if unknown.
    pub game_name: String,
    /// Riot tag line, `""` if unknown.
    pub tag_line: String,
    /// Summoner level; `0` when the client reports nothing.
    pub level: i64,
    /// Profile icon id; `0` when the client reports nothing.
    pub profile_icon_id: i64,
}

/// `move-mode` — overlay drag mode toggled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveModePayload {
    pub on: bool,
}

/// `global-key` — hold-key edge; the poller runs at 16–100 ms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalKeyPayload {
    /// Logical key name, e.g. `"F8"`.
    pub key: String,
    /// `true` on the press edge, `false` on the release edge.
    pub down: bool,
}

/// `app-storage-changed` — one storage change, broadcast to every window.
/// Mirrors `storage.rs::StorageChange`: a removal carries `value: null`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStorageChangedPayload {
    pub key: String,
    pub value: Option<String>,
    /// Id of the writing window; windows ignore their own `source_id`.
    pub source_id: String,
}

/// `overlay-control` — master switch. Mirrors `state.rs::OverlayControl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayControlPayload {
    pub enabled: bool,
    /// Increments on every change so stale replies can be dropped.
    pub revision: u64,
}

/// `live` — the in-game snapshot at up to 1 Hz, or the explicit "no game"
/// marker. Untagged: the marker shape carries a single boolean field, the
/// snapshot always carries the full field set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LivePayload {
    /// `{ "inGame": false }` — nothing live; the overlay clears its state.
    Idle {
        #[serde(rename = "inGame")]
        in_game: NotInGame,
    },
    /// Full snapshot while a game runs (contract: `ActiveLiveSnapshot`).
    /// Boxed to keep the enum small — most events arrive while idle.
    InGame(Box<ActiveLiveSnapshot>),
}

/// Marker type for the `"inGame": false` field: deserializes only the JSON
/// boolean `false`, so the untagged enum cannot swallow an in-game snapshot
/// into the idle variant. Serializes back as `false`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotInGame;

impl<'de> Deserialize<'de> for NotInGame {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let flag = bool::deserialize(deserializer)?;
        if flag {
            Err(serde::de::Error::custom(
                "expected the \"inGame\": false marker",
            ))
        } else {
            Ok(Self)
        }
    }
}

impl Serialize for NotInGame {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_bool(false)
    }
}

/// In-game `live` snapshot (contract: `ActiveLiveSnapshot`). The field set is
/// what the overlay and main window read; the emit in `live_client.rs`
/// always carries every key, but some values may be `null`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveLiveSnapshot {
    /// Always `true` inside `LivePayload::InGame`.
    #[serde(rename = "inGame")]
    pub in_game: bool,
    /// Seconds since game start; the Live Client reports a double.
    pub game_time: f64,
    /// Raw game mode of the client, e.g. `"CLASSIC"`.
    pub game_mode: String,
    /// Normalized mode key, e.g. `"RIFT"`, `"ARAM"`, `"ARENA"`.
    pub mode: String,
    pub queue_id: Option<i64>,
    pub map_id: Option<i64>,
    /// `gameData.mapNumber` of the Live Client, independent of `map_id`.
    pub map_number: Option<i64>,
    /// Terrain suffix for map art; capped to 64 characters by the backend.
    pub map_terrain: Option<String>,
    pub game_id: Option<i64>,
    pub game_patch: Option<String>,
    /// Arena/Mayhem variant, e.g. `"MAYHEM"`.
    pub mode_variant: Option<String>,
    /// Increments whenever the game context is rebuilt from scratch.
    pub context_generation: u64,
    /// Stable key of the live session; stale replies are dropped by it.
    pub session_key: String,
    pub champion_id: Option<i64>,
    /// Own lane on Summoner's Rift; empty in ARAM, Arena, custom games.
    pub role: Option<String>,
    /// Current gold of the active player.
    pub gold: f64,
    /// Display name of the active player's champion, `"?"` if unknown.
    pub champion: String,
    /// Flat list of carried item ids, kept for existing users.
    pub items: Vec<i64>,
    /// Items with counts, used to detect stackable purchases.
    pub inventory: Vec<InventoryItem>,
    /// `"ORDER"` or `"CHAOS"`.
    pub team: String,
    /// Own lane, same values as `role`; feeds the compare tab.
    pub position: Option<String>,
    /// All players as a read-only scoreboard equivalent.
    pub players: Vec<LivePlayer>,
    /// Objective and inhibitor events for the respawn timers.
    pub events: Vec<LiveEvent>,
    /// `true` when the minimap history covers the whole game.
    pub timer_history_complete: bool,
    /// Own ability levels and champion level, for the skill order hint.
    pub abilities: Abilities,
    /// Wall-clock receipt time of the raw reply; `null` when unknown.
    pub observed_at_unix_ms: Option<u64>,
    /// Binding of the native overlay frame to this snapshot; `null` when
    /// the native bridge has nothing recorded.
    pub evidence_binding: Option<Value>,
    /// Client geometry and scales for the native overlay; `null` when unknown.
    pub hud: Option<Hud>,
    // The six fields below are recorded in the scenario fixtures but are not
    // part of the emit today. They stay optional and are skipped on
    // serialize, so the fixture roundtrip reproduces both shapes unchanged.
    /// Kills of the active player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kills: Option<i64>,
    /// Deaths of the active player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deaths: Option<i64>,
    /// Assists of the active player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assists: Option<i64>,
    /// Champion level of the active player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<i64>,
    /// Perk ids of the active player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runes: Option<Vec<i64>>,
    /// Summoner spell ids of the active player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summoner_spells: Option<Vec<i64>>,
}

/// One carried item with its count (top-level `inventory`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryItem {
    pub id: i64,
    pub count: i64,
}

/// One player row of the scoreboard. Mirrors `live_client.rs::player_summary`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePlayer {
    /// Display name of the champion, `""` if unknown.
    pub champion: String,
    /// `"ORDER"` or `"CHAOS"`.
    pub team: String,
    /// Lane assignment; `null` outside Summoner's Rift.
    pub position: Option<String>,
    pub level: i64,
    /// Seconds until respawn; `> 0` means dead.
    pub respawn: f64,
    /// Sum of carried item prices, for the item value difference.
    pub item_gold: i64,
    /// Riot id fallback chain result; unique per player.
    pub key: String,
    /// `true` for the active player.
    pub is_me: bool,
    /// Champion key from `rawChampionName`; `null` when unknown.
    pub champion_key: Option<String>,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    /// Ward score; `null` when the client reports none.
    pub ward_score: Option<f64>,
    /// Two summoner spell display names; entries may be `null`.
    pub spells: [Option<String>; 2],
    /// Carried items with slots; `null` when the items are unreadable.
    pub items: Option<Vec<PlayerItem>>,
}

/// One item entry of a player row: id, count, and slot (0–6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerItem {
    pub id: i64,
    pub count: i64,
    pub slot: i64,
}

/// One objective/inhibitor event for the minimap respawn timers.
/// Mirrors `live_client.rs::minimap_events`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEvent {
    /// Raw `EventID`; `null` when the client omits it.
    pub id: Option<u64>,
    /// Raw `EventName`, e.g. `"DragonKill"`, `"InhibKilled"`.
    pub name: String,
    /// In-game seconds; the backend filters to `[0, game_time]`.
    pub time: f64,
    /// Dragon type; `""` for non-dragon events.
    pub dragon: String,
    /// Raw inhibitor string; `""` for non-inhibitor events.
    pub inhib: String,
    /// Killer team `"ORDER"`/`"CHAOS"`; `null` when ambiguous.
    pub killer_team: Option<String>,
    pub inhib_team: Option<String>,
    pub inhib_lane: Option<String>,
}

/// Own ability levels and champion level (`Q`, `W`, `E`, `R`, `level`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abilities {
    #[serde(rename = "Q")]
    pub q: i64,
    #[serde(rename = "W")]
    pub w: i64,
    #[serde(rename = "E")]
    pub e: i64,
    #[serde(rename = "R")]
    pub r: i64,
    /// Champion level.
    pub level: i64,
}

/// Client geometry and UI scales for the native overlay.
/// Mirrors `live_client.rs::minimap_hud`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hud {
    /// League game client rectangle in pixels.
    pub game_client_rect_px: GameClientRectPx,
    /// Emitted by the backend but absent from the recorded fixtures, so it
    /// must not reappear when re-serializing them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_foreground: Option<bool>,
    pub flip_minimap: bool,
    pub minimap_scale_milli: i64,
    pub global_scale_milli: i64,
}

/// Client rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameClientRectPx {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

/// `loading-screen` — the state of one loading-screen session. Mirrors the
/// JSON of `loadscreen_manager.rs::payload`; the backend always emits every
/// key, `players` is `[]` while the session is inactive.
///
/// Receivers compare `generation` and `revision` and drop late payloads: an
/// older snapshot never replaces a newer one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadingScreenSnapshot {
    /// Exactly in `awaitTarget`, `loading` and `reconnecting`.
    pub active: bool,
    /// Session counter; a new game bumps it.
    pub generation: u64,
    /// Monotonic within a generation, starting at 1.
    pub revision: u64,
    pub lifecycle: LoadingLifecycle,
    pub presentation: LoadingPresentation,
    /// Why the tracks are suppressed or the session ended; `null` when none.
    pub reason: Option<LoadingReason>,
    /// Raw mode of the gameflow session, e.g. `"CLASSIC"`.
    pub mode: Option<String>,
    pub map_id: Option<i64>,
    pub players: Vec<LoadingPlayer>,
}

/// `LoadingLifecycle` of `state.rs`, spelled as the backend serializes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadingLifecycle {
    Idle,
    Armed,
    AwaitTarget,
    Loading,
    Reconnecting,
    Started,
    Ended,
}

/// `LoadingPresentation` of `state.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadingPresentation {
    Hidden,
    Visible,
    LoadingSuppressed,
}

/// `LoadingReason` of `state.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadingReason {
    Disabled,
    LiveOnly,
    AlreadyStarted,
    UnsupportedLayout,
    AwaitTarget,
    NotForeground,
    IdentityPending,
    RosterPending,
    Reconnecting,
    SessionEnded,
}

/// One player row of a loading screen. The roster fields come first; the
/// profile fields arrive one request at a time, so each of them is absent
/// until its reply was merged and is skipped on serialize.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadingPlayer {
    /// 1 or 2, in gameflow order.
    pub team: i64,
    /// Card position inside the team, 0 to 4.
    pub slot: i64,
    /// `true` for the local player.
    #[serde(rename = "self")]
    pub is_self: bool,
    pub bot: bool,
    pub champion_id: i64,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub division: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wins: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub losses: Option<i64>,
    /// Tier of the previous split, when the client reports one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mastery_points: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mastery_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_games: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_result_games: Option<i64>,
    /// Share of the recent games won, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_win_rate: Option<f64>,
    /// Up to ten results, newest first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_results: Option<Vec<LoadingRecentResult>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub champ_games: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub champ_result_games: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub champ_wins: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub champ_losses: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub champ_kda_games: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub champ_kda: Option<LoadingChampKda>,
}

/// One recent game of a player: the result and the champion, `null` when the
/// match history did not carry it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadingRecentResult {
    pub win: bool,
    pub champion_id: Option<i64>,
}

/// Average kills, deaths and assists on the current champion.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadingChampKda {
    pub k: f64,
    pub d: f64,
    pub a: f64,
}

/// `fetch_probuilds` — the latest pro matches of a champion, at most 15. The
/// backend always carries every key of a match, with `null` where the provider
/// had no value, and the type re-serializes that shape. The preview mock
/// leaves the keys it has no data for out; those read as absent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProBuildsResponse {
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub matches: Vec<ProMatch>,
}

/// A list the backend copies straight from the provider: the list itself and
/// every slot may be `null`. The positions carry meaning (slot 0 of the
/// primary runes is the keystone, and the old UI stores the lists as sent), so
/// the wire form stays as received and the render lists are derived from it.
/// A key the preview mock leaves out reads as `null`.
pub type Slots = Option<Vec<Option<i64>>>;

/// The slot of the keystone in `ProRunes::primary`.
pub const KEYSTONE_SLOT: usize = 0;

/// The ids that exist in a slot list, in order; `null` slots and a `null`
/// list contribute nothing.
fn present(slots: &Slots) -> impl Iterator<Item = i64> + '_ {
    slots.iter().flatten().flatten().copied()
}

/// One pro match. The lists the backend builds itself (`skillOrder`,
/// `finalBuild`, `itemPath`) tolerate a `null` and read as empty; the lists it
/// copies from the provider (`spells`, the runes) keep their `null`s.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProMatch {
    #[serde(default)]
    pub match_id: Option<Value>,
    pub win: Option<bool>,
    pub name: Option<String>,
    pub team: Option<String>,
    pub league: Option<String>,
    pub kills: Option<i64>,
    pub deaths: Option<i64>,
    pub assists: Option<i64>,
    #[serde(default)]
    pub cs: Option<i64>,
    #[serde(default)]
    pub gold: Option<i64>,
    #[serde(default)]
    pub duration_sec: Option<i64>,
    /// Epoch milliseconds of the match.
    pub timestamp: Option<f64>,
    pub opponent_champion_id: Option<i64>,
    #[serde(default)]
    pub spells: Slots,
    #[serde(default)]
    pub runes: ProRunes,
    /// One skill key per champion level.
    #[serde(default, deserialize_with = "list_or_empty")]
    pub skill_order: Vec<String>,
    /// The seven item slots at the end of the game, empty slots left out.
    #[serde(default, deserialize_with = "list_or_empty")]
    pub final_build: Vec<i64>,
    /// Purchases in chronological order.
    #[serde(default, deserialize_with = "list_or_empty")]
    pub item_path: Vec<i64>,
}

impl ProMatch {
    /// The summoner spell ids that exist, in order.
    pub fn spell_ids(&self) -> impl Iterator<Item = i64> + '_ {
        present(&self.spells)
    }
}

/// The rune page of a pro match, as the backend sends it: the primary page
/// always has four slots, the secondary page two, and an empty slot is `null`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProRunes {
    #[serde(default)]
    pub primary: Slots,
    #[serde(default)]
    pub secondary: Slots,
    #[serde(default)]
    pub shards: Slots,
    #[serde(default)]
    pub primary_style: Option<i64>,
    #[serde(default)]
    pub sub_style: Option<i64>,
}

impl ProRunes {
    /// The primary runes that exist with their slot, so the keystone stays
    /// recognizable when an earlier slot is empty ([`KEYSTONE_SLOT`]).
    pub fn primary_slots(&self) -> impl Iterator<Item = (usize, i64)> + '_ {
        self.primary
            .iter()
            .flatten()
            .enumerate()
            .filter_map(|(slot, id)| id.map(|id| (slot, id)))
    }

    /// The secondary rune ids that exist, in order.
    pub fn secondary_ids(&self) -> impl Iterator<Item = i64> + '_ {
        present(&self.secondary)
    }

    /// Every slot of the stat shard list in order, empty ones included: the
    /// old UI labels each slot of the list, so an empty one reads as an
    /// unknown shard instead of vanishing.
    pub fn shard_slots(&self) -> impl Iterator<Item = Option<i64>> + '_ {
        self.shards.iter().flatten().copied()
    }
}

/// A list the backend builds as an array of present values: a `null` list is
/// tolerated and reads as empty, a `null` entry is dropped.
fn list_or_empty<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    let entries: Option<Vec<Option<T>>> = Option::deserialize(deserializer)?;
    Ok(entries.into_iter().flatten().flatten().collect())
}
