//! Typed preferences: the storage-mirror logic of `ui/storage.js` plus the
//! storage key catalog.
//!
//! `PrefStore` owns the in-memory map, applies `app-storage-changed` events,
//! ignores its own echoes and rolls a visible value back when the backend
//! reports a failed write — the observable behaviour of `ui/storage.js`,
//! recorded in `tests/golden/prefs.json`. The transports around it (`invoke`,
//! `listen`, the localStorage migration, the boot watchdog, degraded mode)
//! stay in the frontend and the Tauri backend; this module models their
//! decisions, not their I/O.
//!
//! The write model mirrors the serial write queue: every accepted mutation
//! issues a `WriteCommand` plus a `WriteTicket`; the caller reports the
//! backend's completion with `write_succeeded`/`write_failed`. Completion
//! order per key is issue order, exactly like the JS write chain.
//!
//! Typed reads are best-effort like the JS property reads: a corrupt stored
//! value yields `None` instead of the per-field salvage some helpers (e.g.
//! `getBuildHotkeys`) do in the UI; the structs here only shape values that
//! were written through the same shape.

use std::collections::{BTreeMap, VecDeque};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Message of the `AggregateError` that `AppStorage.flush` rejects with
/// after at least one failed write (ui/storage.js).
pub const WRITE_FAILURE_MESSAGE: &str = "Mindestens ein SQLite-Schreibvorgang ist fehlgeschlagen";

/// The storage keys. The spelling is a byte-level contract: keys are never
/// renamed, values keep their exact shape. The three parametric families are
/// built from a suffix; `KEYS` (test support) lists every key once for the
/// count test.
pub mod keys {
    /// Overlay-Schalter (`"1"`/`"0"`).
    pub const TIMERS_V1: &str = "timers_v1";
    pub const INHIBITORS_V1: &str = "inhibitors_v1";
    pub const SKILLS_V1: &str = "skills_v1";
    pub const ITEMDIFF_V1: &str = "itemdiff_v1";
    pub const WARDS_V1: &str = "wards_v1";
    pub const JUNGLE_ROUTE_V1: &str = "jungleRoute_v1";
    pub const MAYHEM_TIER_V1: &str = "mayhemTier_v1";
    pub const ITEM_PROGRESS_V1: &str = "itemProgress_v1";
    /// Overlay-Darstellung.
    pub const OVERLAY_OPACITY_V1: &str = "overlayOpacity_v1";
    pub const OVERLAY_HOLD_V1: &str = "overlayHold_v1";
    pub const OVERLAY_ITEM_MODE_V1: &str = "overlayItemMode_v1";
    pub const TARGET_MODE_V1: &str = "targetMode_v1";
    pub const BUILD_HOTKEYS_V1: &str = "buildHotkeys_v1";
    pub const OVERLAY_PANEL_POS_V1: &str = "overlayPanelPos_v1";
    /// Retired renderer choice; its value is ignored. Kept in the stable key
    /// catalog so old stores and settings backups remain compatible.
    pub const OVERLAY_RENDERER_V1: &str = "overlayRenderer_v1";
    /// Minimap und Loadscreen.
    pub const MINIMAP_CALIBRATION_V1: &str = "minimapCalibration_v1";
    pub const MINIMAP_DURATION_V1: &str = "minimapDuration_v1";
    pub const LOADING_CALIBRATION_V1: &str = "loadingCalibration_v1";
    /// Tracker.
    pub const JUNGLE_TRACKER_V1: &str = "jungleTracker_v1";
    pub const RELIC_TRACKER_V1: &str = "relicTracker_v1";
    /// Geheimnisse.
    pub const RIOT_API_KEY_V1: &str = "riotApiKey_v1";
    pub const PARSEBOT_API_KEY_V1: &str = "parsebotApiKey_v1";
    /// Sprache, Region.
    pub const UI_LANG_V1: &str = "uiLang_v1";
    pub const REC_REGION_V1: &str = "recRegion_v1";
    pub const REC_TIER_V1: &str = "recTier_v1";
    pub const REC_PROVIDER_V1: &str = "recProvider_v1";
    pub const MODE_V1: &str = "mode_v1";
    pub const LOCALE_V1: &str = "locale_v1";
    /// Builds.
    pub const BUILDS_V2: &str = "builds_v2";
    pub const SKIPS_V1: &str = "skips_v1";
    pub const SKILL_ORDER_V1: &str = "skillOrder_v1";
    pub const FLEX_TARGET_V1: &str = "flexTarget_v1";
    pub const CURRENT_CHAMP: &str = "currentChamp";
    pub const LAST_CHAMP_V1: &str = "lastChamp_v1";
    pub const FAV_CHAMPS_V1: &str = "favChamps_v1";
    pub const QUICK_PICK_OPEN_V1: &str = "quickPickOpen_v1";
    /// Layout und UI.
    pub const LIVE_LAYOUT_V1: &str = "liveLayout_v1";
    pub const LIVE_HIDDEN_V1: &str = "liveHidden_v1";
    pub const SETTINGS_SUBTAB_V3: &str = "settingsSubtab_v3";
    pub const ONBOARDED_V1: &str = "onboarded_v1";
    pub const UI_ANIM_V1: &str = "uiAnim_v1";
    pub const UI_AUTOSCALE_V1: &str = "uiAutoscale_v1";
    /// Legacy, nur Aufräumen.
    pub const UI_THEME_V1: &str = "uiTheme_v1";
    pub const UI_VARIANT_V1: &str = "uiVariant_v1";
    pub const THEME_TIGHT_V1: &str = "themeTight_v1";
    /// Profil.
    pub const PROFILE_OWN_ACCOUNT_V1: &str = "profile_own_account_v1";
    pub const PROFILE_FAVORITES_V1: &str = "profile_favorites_v1";
    pub const PROFILE_RECENT_ACCOUNTS_V1: &str = "profile_recent_accounts_v1";
    /// Haustier.
    pub const PET_SETTINGS_V1: &str = "petSettings_v1";
    pub const PET_BOND_V1: &str = "petBond_v1";
    /// Desktop-shell switches (`"1"`/`"0"`, default off): minimize to the tray
    /// and start with Windows. The settings tab writes them; the desktop shell
    /// reads them.
    pub const MINIMIZE_TRAY_V1: &str = "minimizeTray_v1";
    pub const AUTO_START_V1: &str = "autoStart_v1";
    /// Patch tab (`patchSeen_v1`): the highest patch family (`"16.24"`) seen
    /// at a start; the start waterline of feature 06. Installation-local:
    /// never exported, and an import never overwrites it.
    pub const PATCH_SEEN_V1: &str = "patchSeen_v1";
    /// Champion notebook document: the same spelling as
    /// `crate::notes::CHAMPION_NOTES_KEY`. Installation-local like
    /// [`Self::PATCH_SEEN_V1`]: never exported, imports skip it.
    pub const CHAMPION_NOTES_V1: &str = "championNotes_v1";
    /// Adaptive overlay profiles document: the same spelling as
    /// `crate::overlay::profiles::PROFILES_KEY`.
    pub const OVERLAY_PROFILES_V1: &str = "overlayProfiles_v1";
    /// Opt-in personal live performance history (`"1"` enables it).
    pub const LIVE_PROGRESS_V1: &str = "liveProgress_v1";

    /// Runtime key of the `lsField_<field>` loadscreen switches.
    pub fn ls_field(field: &str) -> String {
        format!("lsField_{field}")
    }

    /// Runtime key of the `recElem_<elem>_v1` recommendation switches.
    pub fn rec_elem(elem: &str) -> String {
        format!("recElem_{elem}_v1")
    }

    /// Runtime key of the `profile_cache_v1_<puuid>` profile caches.
    pub fn profile_cache(puuid: &str) -> String {
        format!("profile_cache_v1_{puuid}")
    }

    /// All 59 keys exactly once: the 56 constants plus the three parametric
    /// families written with their placeholder. The count test pins this
    /// list.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub const KEYS: [&str; 59] = [
        TIMERS_V1,
        INHIBITORS_V1,
        SKILLS_V1,
        ITEMDIFF_V1,
        WARDS_V1,
        JUNGLE_ROUTE_V1,
        MAYHEM_TIER_V1,
        ITEM_PROGRESS_V1,
        OVERLAY_OPACITY_V1,
        OVERLAY_HOLD_V1,
        OVERLAY_ITEM_MODE_V1,
        TARGET_MODE_V1,
        BUILD_HOTKEYS_V1,
        OVERLAY_PANEL_POS_V1,
        OVERLAY_RENDERER_V1,
        MINIMAP_CALIBRATION_V1,
        MINIMAP_DURATION_V1,
        LOADING_CALIBRATION_V1,
        "lsField_<field>",
        JUNGLE_TRACKER_V1,
        RELIC_TRACKER_V1,
        RIOT_API_KEY_V1,
        PARSEBOT_API_KEY_V1,
        UI_LANG_V1,
        REC_REGION_V1,
        REC_TIER_V1,
        REC_PROVIDER_V1,
        MODE_V1,
        LOCALE_V1,
        BUILDS_V2,
        SKIPS_V1,
        SKILL_ORDER_V1,
        FLEX_TARGET_V1,
        CURRENT_CHAMP,
        LAST_CHAMP_V1,
        FAV_CHAMPS_V1,
        QUICK_PICK_OPEN_V1,
        LIVE_LAYOUT_V1,
        LIVE_HIDDEN_V1,
        SETTINGS_SUBTAB_V3,
        "recElem_<elem>_v1",
        ONBOARDED_V1,
        UI_ANIM_V1,
        UI_AUTOSCALE_V1,
        UI_THEME_V1,
        UI_VARIANT_V1,
        THEME_TIGHT_V1,
        PROFILE_OWN_ACCOUNT_V1,
        PROFILE_FAVORITES_V1,
        PROFILE_RECENT_ACCOUNTS_V1,
        "profile_cache_v1_<puuid>",
        PET_SETTINGS_V1,
        PET_BOND_V1,
        MINIMIZE_TRAY_V1,
        AUTO_START_V1,
        PATCH_SEEN_V1,
        CHAMPION_NOTES_V1,
        OVERLAY_PROFILES_V1,
        LIVE_PROGRESS_V1,
    ];
}

/// Payload of `app-storage-changed` (storage.rs `StorageChange`, camelCase on
/// the wire; value `null` means the key was removed, sourceId is "backend"
/// for backend-owned keys).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RemoteChange {
    pub key: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default, rename = "sourceId")]
    pub source_id: String,
}

/// One visible map change — the `change` event of AppStorage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageChange {
    pub key: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
}

/// The backend write a local mutation triggers (`storage_set`/
/// `storage_remove`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteCommand {
    Set { key: String, value: String },
    Remove { key: String },
}

impl WriteCommand {
    /// The Tauri command name on the wire.
    pub fn command(&self) -> &'static str {
        match self {
            Self::Set { .. } => "storage_set",
            Self::Remove { .. } => "storage_remove",
        }
    }
}

/// Identity of one queued write, handed back to the completion report. It
/// carries the issue-time state the rollback needs, like the operation object
/// of ui/storage.js.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteTicket {
    pub(crate) key: String,
    pub(crate) seq: u64,
    pub(crate) old_value: Option<String>,
    pub(crate) desired_value: Option<String>,
}

impl WriteTicket {
    /// The key the write is for.
    pub fn key(&self) -> &str {
        &self.key
    }
}

/// A change plus its write: what set_item/remove_item return when the map
/// actually moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mutation {
    pub change: StorageChange,
    pub write: WriteCommand,
    pub ticket: WriteTicket,
}

/// One queued write, waiting for the backend's confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingWrite {
    seq: u64,
    old_value: Option<String>,
    desired_value: Option<String>,
}

/// The synchronous mirror of the SQLite persistence (ui/storage.js).
#[derive(Debug, Clone)]
pub struct PrefStore {
    source_id: String,
    values: BTreeMap<String, String>,
    /// Unresolved writes per key; the head is the oldest.
    pending: BTreeMap<String, VecDeque<PendingWrite>>,
    /// Per key, the writes whose success was reported before their own
    /// `app-storage-changed` echo arrived. The backend publishes the echo
    /// before it answers, but the answer and the event reach the store on
    /// separate paths, so either may come first. The first of the two retires
    /// the write; the late echo of a write retired this way is counted off
    /// here instead of retiring the next write of the key.
    unechoed: BTreeMap<String, usize>,
    revisions: BTreeMap<String, u64>,
    next_seq: u64,
    /// Keys of the writes the backend reported as failed, in failure order
    /// (the writeFailures list of ui/storage.js).
    write_errors: Vec<String>,
}

impl PrefStore {
    /// An empty store for one window identity.
    pub fn new(source_id: impl Into<String>) -> Self {
        Self {
            source_id: source_id.into(),
            values: BTreeMap::new(),
            pending: BTreeMap::new(),
            unechoed: BTreeMap::new(),
            revisions: BTreeMap::new(),
            next_seq: 0,
            write_errors: Vec::new(),
        }
    }

    /// A store loaded from the `storage_initialize` snapshot (values are
    /// strings on the wire; the snapshot replaces the map, like init does).
    pub fn with_snapshot<I, K, V>(source_id: impl Into<String>, snapshot: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut store = Self::new(source_id);
        store.values = snapshot
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        store
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Tracking is opt-in. Neither absent nor malformed storage grants consent.
    pub fn live_progress(&self) -> bool {
        self.get(keys::LIVE_PROGRESS_V1) == Some("1")
    }

    /// Snapshot requests pin this generation, including same-value foreign
    /// events: an intervening A → B → A must still invalidate an old answer.
    pub fn key_revision(&self, key: &str) -> u64 {
        self.revisions.get(key).copied().unwrap_or_default()
    }

    fn advance_revision(&mut self, key: &str) {
        if let Some(revision) = self.revisions.get_mut(key) {
            *revision += 1;
        } else {
            self.revisions.insert(key.to_owned(), 1);
        }
    }

    /// Every visible entry in key order; the web build mirrors them into the
    /// test hook that stands in for the old `AppStorage` global.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.values.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Typed read of the `"1"`/`"0"` switches. Anything else (absent, other
    /// spellings) is `None`; the caller applies the key's default.
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        }
    }

    /// Typed read of a decimal number string (`overlayOpacity_v1`,
    /// `minimapDuration_v1`). Absent or unparsable is `None` — the UI's
    /// `Number(x || default)` keeps its default at the caller. An empty string
    /// is the JS falsy value (default at the caller); a whitespace-only string
    /// is truthy and `Number(" ")` is 0, so it reads as `0.0`.
    pub fn get_number(&self, key: &str) -> Option<f64> {
        let raw = self.get(key)?;
        if raw.is_empty() {
            return None;
        }
        if raw.trim().is_empty() {
            return Some(0.0);
        }
        raw.trim().parse().ok()
    }

    /// Typed read of a JSON value. Absent or unparsable is `None`; the
    /// remove-on-corrupt behaviour of `LolData.readJSON` stays a UI decision,
    /// the store does not mutate on read.
    pub fn get_json<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_str(self.get(key)?).ok()
    }

    /// `AppStorage.setItem`: writing the visible value again is a no-op,
    /// otherwise the map updates optimistically and a write is queued.
    pub fn set_item(&mut self, key: &str, value: &str) -> Option<Mutation> {
        let old_value = self.values.get(key).cloned();
        if old_value.as_deref() == Some(value) {
            return None;
        }
        self.values.insert(key.to_owned(), value.to_owned());
        let ticket = self.push_pending(key.to_owned(), old_value.clone(), Some(value.to_owned()));
        Some(Mutation {
            change: StorageChange {
                key: key.to_owned(),
                old_value,
                new_value: Some(value.to_owned()),
            },
            write: WriteCommand::Set {
                key: key.to_owned(),
                value: value.to_owned(),
            },
            ticket,
        })
    }

    /// `AppStorage.removeItem`: removing an absent key is a no-op, otherwise
    /// the map drops the key and a removal is queued.
    pub fn remove_item(&mut self, key: &str) -> Option<Mutation> {
        let old_value = self.values.get(key)?.clone();
        self.values.remove(key);
        let ticket = self.push_pending(key.to_owned(), Some(old_value.clone()), None);
        Some(Mutation {
            change: StorageChange {
                key: key.to_owned(),
                old_value: Some(old_value),
                new_value: None,
            },
            write: WriteCommand::Remove {
                key: key.to_owned(),
            },
            ticket,
        })
    }

    /// `applyRemoteChange` of an `app-storage-changed` payload. An own echo
    /// retires its own write (see [`Self::take_own_echo`]) and never touches
    /// the map; a foreign event loses against a pending local write;
    /// otherwise the map takes the remote value (null removes the key) and
    /// reports a change if it moved.
    pub fn apply_remote_change(&mut self, change: &RemoteChange) -> Option<StorageChange> {
        if change.source_id == self.source_id {
            self.take_own_echo(&change.key, change.value.as_deref());
            return None;
        }
        if self
            .pending
            .get(&change.key)
            .is_some_and(|queue| !queue.is_empty())
        {
            // A local write is already visible optimistically and runs
            // serially in the backend after this foreign event, so its value
            // wins.
            return None;
        }
        self.advance_revision(&change.key);
        if self.get(&change.key) == change.value.as_deref() {
            return None;
        }
        let old_value = match &change.value {
            None => self.values.remove(&change.key),
            Some(value) => self.values.insert(change.key.clone(), value.clone()),
        };
        Some(StorageChange {
            key: change.key.clone(),
            old_value,
            new_value: change.value.clone(),
        })
    }

    /// The backend confirmed the write. Removing an already-consumed ticket
    /// is a no-op, like removePending by identity: its echo came first and
    /// retired it.
    pub fn write_succeeded(&mut self, ticket: &WriteTicket) {
        let Some(queue) = self.pending.get_mut(&ticket.key) else {
            return;
        };
        let Some(index) = queue.iter().position(|p| p.seq == ticket.seq) else {
            return;
        };
        queue.remove(index);
        if queue.is_empty() {
            self.pending.remove(&ticket.key);
        }
        // The echo of this write is still on its way.
        *self.unechoed.entry(ticket.key.clone()).or_default() += 1;
    }

    /// An own `app-storage-changed` echo for `key` carrying `value`. Writes
    /// leave one at a time, each after the previous one was answered, and the
    /// backend publishes every echo before its answer, in commit order. So
    /// when an echo arrives, every older write is settled and every older
    /// echo has arrived: the echo belongs either to a write whose success was
    /// reported first (counted in `unechoed`, nothing left to retire) or to
    /// the oldest pending write of the key. That write is retired only when
    /// the echo carries the value it stored; an echo of anything else, like a
    /// write that was abandoned before the host answered but still landed,
    /// leaves the newer write pending.
    fn take_own_echo(&mut self, key: &str, value: Option<&str>) {
        if let Some(owed) = self.unechoed.get_mut(key) {
            *owed -= 1;
            if *owed == 0 {
                self.unechoed.remove(key);
            }
            return;
        }
        let Some(queue) = self.pending.get_mut(key) else {
            return;
        };
        if queue
            .front()
            .is_some_and(|head| head.desired_value.as_deref() == value)
        {
            queue.pop_front();
            if queue.is_empty() {
                self.pending.remove(key);
            }
        }
    }

    /// The backend rejected the write. The visible value rolls back to the
    /// ticket's issue-time value — but only when no newer write for the key
    /// is queued and the visible value is still what this write wanted. The
    /// failure is always recorded (writeFailures / persistence-error).
    pub fn write_failed(&mut self, ticket: &WriteTicket) -> Option<StorageChange> {
        let rolled_back = self.rollback_ticket(ticket);
        self.write_errors.push(ticket.key.clone());
        rolled_back
    }

    /// The backend refused the write as a storage conflict (its current
    /// value differed from the `expected` the write carried): the ticket
    /// rolls back exactly like [`Self::write_failed`], but nothing is
    /// recorded — a conflict is the other writer winning, not a storage
    /// failure, so it must not downgrade the store. The caller adopts the
    /// winning value from a fresh snapshot afterwards, because a foreign
    /// echo that arrived while this write was pending was dropped.
    pub fn write_conflict(&mut self, ticket: &WriteTicket) -> Option<StorageChange> {
        self.rollback_ticket(ticket)
    }

    /// Retires one pending write and rolls its visible value back to the
    /// ticket's issue-time value, unless a newer write for the key is
    /// queued or the visible value moved on. Callers with per-ticket results
    /// use this directly instead of accumulating failures for a global flush.
    pub fn rollback_ticket(&mut self, ticket: &WriteTicket) -> Option<StorageChange> {
        let has_newer_operation = self
            .pending
            .get_mut(&ticket.key)
            .and_then(|queue| {
                let index = queue.iter().position(|pending| pending.seq == ticket.seq)?;
                queue.remove(index);
                Some(index < queue.len())
            })
            .unwrap_or(false);
        if self
            .pending
            .get(&ticket.key)
            .is_some_and(|queue| queue.is_empty())
        {
            self.pending.remove(&ticket.key);
        }

        let visible = self.values.get(&ticket.key).cloned();
        let mut rolled_back = None;
        if !has_newer_operation && visible == ticket.desired_value {
            match &ticket.old_value {
                None => self.values.remove(&ticket.key),
                Some(old) => self.values.insert(ticket.key.clone(), old.clone()),
            };
            if visible != ticket.old_value {
                self.advance_revision(&ticket.key);
                rolled_back = Some(StorageChange {
                    key: ticket.key.clone(),
                    old_value: visible,
                    new_value: ticket.old_value.clone(),
                });
            }
        }
        rolled_back
    }

    /// The keys of the failed writes since the last drain (ui/storage.js
    /// resets writeFailures on every flush; a non-empty list is what flush
    /// rejects with, see [`WRITE_FAILURE_MESSAGE`]).
    pub fn take_write_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.write_errors)
    }

    fn push_pending(
        &mut self,
        key: String,
        old_value: Option<String>,
        desired_value: Option<String>,
    ) -> WriteTicket {
        self.advance_revision(&key);
        let seq = self.next_seq;
        self.next_seq += 1;
        self.pending
            .entry(key.clone())
            .or_default()
            .push_back(PendingWrite {
                seq,
                old_value: old_value.clone(),
                desired_value: desired_value.clone(),
            });
        WriteTicket {
            key,
            seq,
            old_value,
            desired_value,
        }
    }
}

/// Value of `buildHotkeys_v1` as written by `LolData.setBuildHotkeys`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BuildHotkeys {
    #[serde(default)]
    pub previous: String,
    #[serde(default)]
    pub next: String,
}

impl BuildHotkeys {
    /// `LolData.getBuildHotkeys`: a next key equal to the previous one is
    /// unbound on purpose; absent fields stay empty.
    pub fn normalized(&self) -> Self {
        let next = if !self.next.is_empty() && self.next == self.previous {
            String::new()
        } else {
            self.next.clone()
        };
        Self {
            previous: self.previous.clone(),
            next,
        }
    }
}

/// One `overlayHold_v1` entry: `{ mode, key }` as written by overlay-cards.js.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct OverlayHoldEntry {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
}

/// The full `overlayHold_v1` value: hold config per panel id.
pub type OverlayHold = BTreeMap<String, OverlayHoldEntry>;

/// The resolved hold behaviour of one panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldConfig {
    pub mode: HoldMode,
    pub key: String,
}

/// "always" stays visible, "hold" shows the panel only while its key is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldMode {
    Hold,
    Always,
}

/// `LolData.holdConfigFor`: a missing or corrupt entry defaults to hold on
/// Tab — the user asked for that default.
pub fn hold_config_for(all: &OverlayHold, panel_id: &str) -> HoldConfig {
    all.get(panel_id)
        .map(|entry| entry.hold_config())
        .unwrap_or_else(default_hold_config)
}

impl OverlayHoldEntry {
    fn hold_config(&self) -> HoldConfig {
        HoldConfig {
            mode: if self.mode.as_deref() == Some("always") {
                HoldMode::Always
            } else {
                HoldMode::Hold
            },
            key: match &self.key {
                Some(key) if !key.is_empty() => key.clone(),
                _ => default_hold_config().key,
            },
        }
    }
}

fn default_hold_config() -> HoldConfig {
    HoldConfig {
        mode: HoldMode::Hold,
        key: "Tab".to_owned(),
    }
}

/// Value of `loadingCalibration_v1`: the switch plus scale, x and y in
/// percent. One definition with the loadscreen's reader.
pub use crate::overlay::loadscreen::Calibration as LoadingCalibration;
