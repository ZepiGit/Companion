//! Versioned SQLite persistence for frontend state.
//!
//! After startup the UI works from a synchronous in-memory copy. These functions
//! are the durable source of truth. They distribute changes to the main window,
//! the overlay, and the loading screen through `app-storage-changed`: backend-owned
//! writes publish on the event bus, the command wrappers emit the same event
//! directly; they live in `inproc.rs`, not in this module.

use crate::events::EventBus;
use crate::lock_ext::LockExt;
use companion_core::prefs::keys::{
    CHAMPION_NOTES_V1, PARSEBOT_API_KEY_V1, PATCH_SEEN_V1, RIOT_API_KEY_V1,
};
use companion_ipc::commands::STORAGE_CONFLICT_PREFIX;
use companion_ipc::{AppStorageChangedPayload, EventName};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
};

const MAX_KEY_BYTES: usize = 128;
const MAX_VALUE_BYTES: usize = 5 * 1024 * 1024;

/// The one upsert of the write and import paths: overwrite the value of an
/// existing key. The legacy import's `DO NOTHING` insert is a different
/// operation and stays separate.
const UPSERT_SQL: &str = "INSERT INTO app_state (key, value) VALUES (?1, ?2) \
    ON CONFLICT(key) DO UPDATE SET value = excluded.value";

/// Error text of every accessor that needs the open connection. The
/// `with_connection` variant below is intentionally different and stays.
const NOT_INITIALIZED: &str = "SQLite-Speicher ist nicht initialisiert";

// Derives missing inhibitor settings from the timer settings. Existing inhibitor
// values always win (DO NOTHING or IS NULL). Missing timer values create nothing.
// This is the content of the shipped migration v11 and is reused by the import
// paths, so legacy and pre-v11 imports get the same protection. Never change it.
// New semantics need a new constant and a new migration.
const INHIBITOR_SETTINGS_FROM_TIMERS_SQL: &str = r#"
    INSERT INTO app_state (key, value)
    SELECT 'inhibitors_v1', value FROM app_state WHERE key = 'timers_v1'
    ON CONFLICT(key) DO NOTHING;
    UPDATE app_state
    SET value = json_set(value, '$.inhibitors', json(json_extract(value, '$.timers')))
    WHERE key = 'overlayHold_v1' AND json_valid(value)
      AND json_type(value, '$.timers') = 'object'
      AND json_type(value, '$.inhibitors') IS NULL;
"#;

// Forward-only migrations. Shipped entries stay unchanged. New schema changes are
// appended at the end and activated through user_version.
const MIGRATIONS: &[&str] = &[
    r#"
    CREATE TABLE app_state (
        key TEXT PRIMARY KEY NOT NULL,
        value TEXT NOT NULL
    ) WITHOUT ROWID;

    CREATE TABLE storage_meta (
        key TEXT PRIMARY KEY NOT NULL,
        value TEXT NOT NULL
    ) WITHOUT ROWID;
"#,
    // v2: local match history (see match_history.rs). The LCU only exposes a sliding
    // window of the last ~20 games. This table keeps them.
    //
    // The primary key is (game_id, puuid), not game_id alone. With two accounts on the
    // same machine, a shared duo game would otherwise overwrite the other account's row
    // and drop it from that account's history. A single account behaves the same.
    r#"
    CREATE TABLE matches (
        game_id                INTEGER NOT NULL,
        puuid                  TEXT    NOT NULL,
        game_creation          INTEGER,
        game_duration          INTEGER,
        game_mode              TEXT,
        queue_id               INTEGER,
        champion_id            INTEGER,
        win                    INTEGER,
        kills                  INTEGER,
        deaths                 INTEGER,
        assists                INTEGER,
        champ_level            INTEGER,
        item0                  INTEGER,
        item1                  INTEGER,
        item2                  INTEGER,
        item3                  INTEGER,
        item4                  INTEGER,
        item5                  INTEGER,
        item6                  INTEGER,
        spell1_id              INTEGER,
        spell2_id              INTEGER,
        total_damage_dealt     INTEGER,
        total_damage_taken     INTEGER,
        gold_earned            INTEGER,
        minions_killed         INTEGER,
        neutral_minions_killed INTEGER,
        vision_score           INTEGER,
        role                   TEXT,
        lane                   TEXT,
        created_at             INTEGER,
        PRIMARY KEY (game_id, puuid)
    );

    -- Die Profilliste liest immer 'ein Account, neueste zuerst', optional auf
    -- eine Queue eingeschränkt — genau darauf liegen die Indizes.
    CREATE INDEX idx_matches_puuid_created
        ON matches (puuid, game_creation DESC);
    CREATE INDEX idx_matches_puuid_queue_created
        ON matches (puuid, queue_id, game_creation DESC);

    CREATE TABLE match_participants (
        game_id            INTEGER NOT NULL,
        puuid              TEXT    NOT NULL,
        summoner_name      TEXT,
        tag_line           TEXT,
        champion_id        INTEGER,
        team_id            INTEGER,
        win                INTEGER,
        kills              INTEGER,
        deaths             INTEGER,
        assists            INTEGER,
        total_damage_dealt INTEGER,
        gold_earned        INTEGER,
        item0              INTEGER,
        item1              INTEGER,
        item2              INTEGER,
        item3              INTEGER,
        item4              INTEGER,
        item5              INTEGER,
        item6              INTEGER,
        spell1_id          INTEGER,
        spell2_id          INTEGER,
        participant_id     INTEGER,
        PRIMARY KEY (game_id, puuid)
    );

    CREATE INDEX idx_participants_game ON match_participants (game_id);
"#,
    // v3: participant CS. v2 had no minion columns, so the offline detail view showed
    // "0 CS" for all ten players. The renderer falls back to 0 when the field is
    // missing, which invented a number. Rows from v2 stay NULL and render as "–"
    // instead of claiming a 0. Newly synced games carry the real value.
    r#"
    ALTER TABLE match_participants ADD COLUMN minions_killed INTEGER;
    ALTER TABLE match_participants ADD COLUMN neutral_minions_killed INTEGER;
"#,
    // v4: damage to champions. total_damage_dealt (v2) also counts minions and monsters,
    // so a farming jungler looked like a damage carry, and the number differed from the
    // client's post-game screen. The bars now read total_damage_to_champions, which is
    // what the client shows.
    //
    // The old columns stay. They are filled and cost nothing, and a DROP COLUMN would
    // only destroy data. Rows from v2 and v3 have NULL in the new column and show no
    // bar, rather than a differently defined number. The next sync fills them in (see
    // needs_damage_backfill in match_history.rs).
    r#"
    ALTER TABLE matches            ADD COLUMN total_damage_to_champions INTEGER;
    ALTER TABLE match_participants ADD COLUMN total_damage_to_champions INTEGER;
"#,
    // v5: item and skill timelines that were already fetched. The match list can be read
    // offline from v2 on, but its expandable detail still needed a running LCU. Only the
    // reduced frontend contract is stored, never the full LCU response. The 200-entry cap
    // matches the largest locally synced history and bounds disk use.
    r#"
    CREATE TABLE match_timelines (
        game_id   INTEGER PRIMARY KEY NOT NULL,
        timeline  TEXT    NOT NULL,
        cached_at INTEGER NOT NULL
    );
    CREATE INDEX idx_match_timelines_cached_at
        ON match_timelines (cached_at DESC);
"#,
    // v6: rank snapshot history (see match_history.rs). The frontend shows an LP sparkline
    // per queue. The LCU only returns the current rank, so the backend writes a snapshot
    // here on every change. One row per (puuid, queue) and timestamp. The index covers
    // exactly the read query, which is a queue's history in ascending time order. `queue`
    // is TEXT on purpose (for example "RANKED_SOLO_5x5"), not the numeric queue_id, because
    // the rank endpoint returns the queue as a named constant.
    r#"
    CREATE TABLE rank_history (
        id          INTEGER PRIMARY KEY,
        puuid       TEXT    NOT NULL,
        queue       TEXT    NOT NULL,
        tier        TEXT,
        division    TEXT,
        lp          INTEGER,
        wins        INTEGER,
        losses      INTEGER,
        captured_at INTEGER NOT NULL
    );

    CREATE INDEX idx_rank_history_puuid_queue_captured
        ON rank_history (puuid, queue, captured_at);
"#,
    // v7: Riot Match-V5 timelines (riot_api.rs). Kept apart from the LCU timeline cache
    // (v5), which has a different raw format and a different frontend contract. This table
    // holds the gold curves and kill events from the Riot web API. The v5 table holds the
    // LCU item and skill steps. Like the LCU cache, it stores only the reduced frontend
    // contract, capped at 200 entries to limit disk growth.
    r#"
    CREATE TABLE match_timelines_v5 (
        game_id   INTEGER PRIMARY KEY NOT NULL,
        timeline  TEXT    NOT NULL,
        cached_at INTEGER NOT NULL
    );
    CREATE INDEX idx_match_timelines_v5_cached_at
        ON match_timelines_v5 (cached_at DESC);
"#,
    // v8: summoner icon last seen per participant in the local LCU match detail. If a source
    // lacks the field, it stays NULL. Existing history is not backfilled with made-up values.
    // It fills in gradually during later local detail syncs.
    r#"
    ALTER TABLE match_participants ADD COLUMN profile_icon_id INTEGER;
"#,
    // v9: Arena duos and placement stay separate from the 5v5 team IDs. Old rows stay
    // unknown. Teams are not derived.
    r#"
    ALTER TABLE match_participants ADD COLUMN subteam_id INTEGER;
    ALTER TABLE match_participants ADD COLUMN placement INTEGER;
"#,
    // v10: keep the taken runes and the own Arena identity available offline.
    r#"
    ALTER TABLE matches ADD COLUMN participant_id INTEGER;
    ALTER TABLE matches ADD COLUMN subteam_id INTEGER;
    ALTER TABLE matches ADD COLUMN placement INTEGER;
    ALTER TABLE matches ADD COLUMN runes_json TEXT;
    ALTER TABLE match_participants ADD COLUMN runes_json TEXT;
"#,
    // v11: separate inhibitor toggle. Existing profiles keep timers_v1 and
    // overlayHold_v1.timers for inhibitors as well.
    INHIBITOR_SETTINGS_FROM_TIMERS_SQL,
    // v12: the game build of each own match (`16.24.735.1234`), the base of the personal
    // patch impact. Old rows stay NULL, unknown. They are not backfilled with a guess;
    // a later sync that sees the game again fills the column in.
    r#"
    ALTER TABLE matches ADD COLUMN game_version TEXT;
"#,
    // v13: durable proof that a complete Match-V5 detail was imported for one account.
    // The full platform-prefixed ID avoids conflating another numeric game ID, and the
    // account PUUID keeps the proof scoped to the importing account. A proven match is never
    // fetched again, so a migration that adds a V5-sourced field, or a change to what
    // `parse_match_v5_row` reads that should reach stored games, must clear this table.
    r#"
    CREATE TABLE riot_match_v5_complete (
        match_id TEXT NOT NULL,
        puuid TEXT NOT NULL,
        PRIMARY KEY (match_id, puuid)
    );
"#,
];

#[derive(Default)]
pub struct Storage {
    /// Shared so `with_connection_blocking` can hand the connection to the
    /// blocking pool, which needs an owned (`'static`) handle.
    connection: Arc<Mutex<Option<Connection>>>,
    /// Permanent init error (permissions, disk, or a schema that is too new). `None`
    /// while the blocking task is still running or has succeeded.
    init_error: Mutex<Option<String>>,
    /// Woken once initialization has settled, with a connection or an error.
    settled: tokio::sync::Notify,
    pub(crate) overlay_prefs: crate::overlay_demand::Preferences,
}

/// Publishes one `app-storage-changed` mirror event. Both writers
/// (`set_and_publish`, `remove_and_publish`) build the ipc payload here, so
/// the event reaches the bus from one place; a failed publish is only logged.
fn publish_change(events: &EventBus, key: &str, value: Option<&str>, source_id: &str) {
    let change = AppStorageChangedPayload {
        key: key.to_string(),
        value: value.map(str::to_string),
        source_id: source_id.to_string(),
    };
    if let Err(error) = events.publish(EventName::AppStorageChanged, &change) {
        tracing::warn!("app-storage-changed für {key} nicht gesendet: {error}");
    }
}

impl Storage {
    pub fn initialize(&self, path: &Path) -> Result<(), String> {
        let result = (|| {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let connection = Connection::open(path).map_err(|e| e.to_string())?;
            self.install(connection)
        })();
        if let Err(e) = &result {
            *self.init_error.lock_recover() = Some(e.clone());
        }
        self.settled.notify_waiters();
        result
    }

    /// Gives code outside this module (`match_history`) access to the open connection.
    /// It is a closure rather than a getter on purpose. The `MutexGuard` then never
    /// leaves this module, and it cannot be held across an `await` by mistake.
    ///
    /// Returns `Err` until `initialize` has finished. Initialization runs in a blocking
    /// task at startup, so an early call is possible. It must fail cleanly instead of blocking.
    pub fn with_connection<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let guard = self.connection.lock_recover();
        let connection = guard
            .as_ref()
            .ok_or("Storage ist noch nicht initialisiert")?;
        f(connection)
    }

    /// [`with_connection`](Self::with_connection) on tokio's blocking pool, for
    /// async callers. A transaction waits on the storage mutex and on SQLite's
    /// `busy_timeout` (up to 5 s under a foreign file lock), and that wait must
    /// not hold the thread that polls the caller: a runtime worker, or the UI
    /// thread for a window command. Same result and same "not initialized"
    /// error as `with_connection`; a panic in `f` is resumed on the caller.
    pub(crate) async fn with_connection_blocking<T, F>(&self, f: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, String> + Send + 'static,
    {
        let connection = Arc::clone(&self.connection);
        let task = tokio::task::spawn_blocking(move || {
            let guard = connection.lock_recover();
            let connection = guard
                .as_ref()
                .ok_or("Storage ist noch nicht initialisiert")?;
            f(connection)
        });
        match task.await {
            Ok(result) => result,
            Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// The raw text of one `app_state` value: `Ok(None)` when the key is
    /// absent, `Err` on a storage failure. The one read every module needs;
    /// callers that only care about presence map the error as they did with
    /// their own inline queries.
    pub(crate) fn raw_app_value(&self, key: &str) -> Result<Option<String>, String> {
        self.with_connection(|connection| {
            connection
                .query_row("SELECT value FROM app_state WHERE key = ?1", [key], |row| {
                    row.get(0)
                })
                .optional()
                .map_err(|error| error.to_string())
        })
    }

    /// One plain-string `app_state` value, trimmed and unquoted: the value
    /// the renderer stored, or a JSON-stringified one. `None` when the key
    /// is absent, empty, or unreadable.
    pub(crate) fn read_app_state_string(&self, key: &str) -> Option<String> {
        let value = self.raw_app_value(key).ok()??;
        let trimmed = value.trim().trim_matches('"');
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    /// In-memory variant for the crate's own tests (`relic_tracker`,
    /// `game_watcher`). Gated like `test_connection` below.
    #[cfg(test)]
    pub(crate) fn initialize_in_memory(&self) -> Result<(), String> {
        let result = self.install(Connection::open_in_memory().map_err(|e| e.to_string())?);
        self.settled.notify_waiters();
        result
    }

    fn install(&self, mut connection: Connection) -> Result<(), String> {
        connection
            .execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;")
            .map_err(|e| e.to_string())?;
        run_migrations(&mut connection)?;
        *self.connection.lock_recover() = Some(connection);
        self.overlay_prefs.invalidate();
        Ok(())
    }

    /// Legacy import. `pub(crate)` because `storage_initialize` (the
    /// in-process backend's command) is its other caller.
    pub(crate) fn import_legacy(
        &self,
        legacy_entries: &BTreeMap<String, String>,
        legacy_read_succeeded: bool,
    ) -> Result<BTreeMap<String, String>, String> {
        let mut guard = self.connection.lock_recover();
        let connection = guard.as_mut().ok_or(NOT_INITIALIZED)?;
        let already_imported: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM storage_meta WHERE key = 'legacy_local_storage_v1')",
                [],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if already_imported || !legacy_read_succeeded {
            return snapshot(connection);
        }
        let transaction = connection.transaction().map_err(|e| e.to_string())?;
        {
            let mut insert = transaction
                .prepare("INSERT INTO app_state (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO NOTHING")
                .map_err(|e| e.to_string())?;
            for (key, value) in legacy_entries {
                validate_entry(key, value)?;
                insert
                    .execute(params![key, value])
                    .map_err(|e| e.to_string())?;
            }
        }
        derive_inhibitor_settings(&transaction)?;
        transaction
            .execute(
                "INSERT INTO storage_meta (key, value) VALUES ('legacy_local_storage_v1', '1')",
                [],
            )
            .map_err(|e| e.to_string())?;
        transaction.commit().map_err(|e| e.to_string())?;
        self.overlay_prefs.invalidate();
        snapshot(connection)
    }

    /// Writes a key owned by the backend and mirrors it to every `AppStorage`
    /// window through `app-storage-changed`. Returns `Err` only if the write
    /// failed. After the commit the value is authoritative. A failed mirror
    /// event is only logged.
    pub fn set_owned(&self, events: &EventBus, key: &str, value: &str) -> Result<(), String> {
        self.set_and_publish(events, key, value, "backend")
    }

    /// Write plus one ordered mirror event on the bus. Backend-owned writes
    /// ([`Self::set_owned`]) and the command path share this single path, so
    /// every `app-storage-changed` leaves through one channel and reaches its
    /// receivers in SQLite commit order: the publish runs while the storage
    /// lock is held (see `set_and_notify`), and receivers read the bus in
    /// publish order. Returns `Err` only if the write failed; a failed
    /// publish is only logged.
    pub fn set_and_publish(
        &self,
        events: &EventBus,
        key: &str,
        value: &str,
        source_id: &str,
    ) -> Result<(), String> {
        self.set_and_publish_expected(events, key, value, source_id, None)
    }

    /// [`Self::set_and_publish`] with the optional `expected` guard of
    /// `storage_set`: `Some(None)` expects no entry yet, `Some(Some(v))`
    /// expects exactly `v`, `None` writes unguarded (old writers). A
    /// mismatch under the same SQLite lock refuses the write with
    /// `Err("storage-conflict: <key>")` — no change, no event.
    pub fn set_and_publish_expected(
        &self,
        events: &EventBus,
        key: &str,
        value: &str,
        source_id: &str,
        expected: Option<Option<String>>,
    ) -> Result<(), String> {
        self.set_and_notify_expected(key, value, expected, || {
            publish_change(events, key, Some(value), source_id);
            Ok(())
        })
    }

    #[cfg(test)]
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.set_and_notify_expected(key, value, None, || Ok(()))
    }

    /// Write plus mirror callback, without a fixed event shape. Private: the
    /// real writers go through `set_and_publish`; the eventless variant only
    /// serves this module's tests. The guard is compared against the stored
    /// value while the connection lock is held, before the upsert.
    fn set_and_notify_expected<F>(
        &self,
        key: &str,
        value: &str,
        expected: Option<Option<String>>,
        notify: F,
    ) -> Result<(), String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        validate_entry(key, value)?;
        let mut guard = self.connection.lock_recover();
        let connection = guard.as_mut().ok_or(NOT_INITIALIZED)?;
        if let Some(expected) = &expected {
            let current: Option<String> = connection
                .query_row(
                    "SELECT value FROM app_state WHERE key = ?1",
                    params![key],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if current != *expected {
                return Err(format!("{STORAGE_CONFLICT_PREFIX}{key}"));
            }
        }
        connection
            .execute(UPSERT_SQL, params![key, value])
            .map_err(|e| e.to_string())?;
        // The mirror (the bus publish) runs while the same lock is still held.
        // That keeps the event order identical to the SQLite commit order, even
        // for writes from several windows.
        self.overlay_prefs.changed(key);
        notify()
    }

    #[cfg(test)]
    fn remove(&self, key: &str) -> Result<(), String> {
        self.remove_and_notify(key, || Ok(()))
    }

    /// Delete plus one ordered mirror event on the bus, symmetric to
    /// `set_and_publish` (see there for the ordering argument).
    pub fn remove_and_publish(
        &self,
        events: &EventBus,
        key: &str,
        source_id: &str,
    ) -> Result<(), String> {
        self.remove_and_notify(key, || {
            publish_change(events, key, None, source_id);
            Ok(())
        })
    }

    /// Delete plus mirror callback, without a fixed event shape. Private, like
    /// `set_and_notify`.
    fn remove_and_notify<F>(&self, key: &str, notify: F) -> Result<(), String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        validate_key(key)?;
        let mut guard = self.connection.lock_recover();
        let connection = guard.as_mut().ok_or(NOT_INITIALIZED)?;
        connection
            .execute("DELETE FROM app_state WHERE key = ?1", params![key])
            .map_err(|e| e.to_string())?;
        self.overlay_prefs.changed(key);
        notify()
    }

    #[cfg(test)]
    fn values(&self) -> Result<BTreeMap<String, String>, String> {
        let guard = self.connection.lock_recover();
        snapshot(guard.as_ref().ok_or(NOT_INITIALIZED)?)
    }

    #[cfg(test)]
    fn schema_version(&self) -> Result<i64, String> {
        let guard = self.connection.lock_recover();
        guard
            .as_ref()
            .ok_or_else(|| NOT_INITIALIZED.to_string())?
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| e.to_string())
    }

    /// Recovers a poisoned lock like every other accessor: a panic inside a
    /// `with_connection` closure leaves the connection usable, and a `false`
    /// here would make every later `storage_initialize` wait out its timeout.
    pub(crate) fn is_initialized(&self) -> bool {
        self.connection.lock_recover().is_some()
    }

    pub(crate) fn init_error(&self) -> Option<String> {
        self.init_error.lock_recover().clone()
    }

    /// Woken (`notify_waiters`) when initialization settles. A waiter enables
    /// its `notified()` before it checks the verdict, so a settle between the
    /// check and the wait is not missed.
    pub(crate) fn settled(&self) -> &tokio::sync::Notify {
        &self.settled
    }

    /// Stores an already validated match timeline snapshot, reduced to the frontend
    /// contract. The cache is kept small and holds at most the last 200 games opened in
    /// the UI. `cached_at` is a monotonic sequence value, not wall-clock time. Access
    /// order stays unambiguous even for several clicks within the same second.
    pub fn cache_match_timeline(&self, game_id: i64, timeline: &Value) -> Result<(), String> {
        self.cache_timeline("match_timelines", game_id, timeline)
    }

    /// Stores a timeline snapshot in the given cache table: the same upsert
    /// plus the 200-entry rotation for both tables. The table name is an
    /// internal constant, never user input.
    fn cache_timeline(&self, table: &str, game_id: i64, timeline: &Value) -> Result<(), String> {
        let timeline = serde_json::to_string(timeline).map_err(|e| e.to_string())?;
        self.with_connection(|connection| {
            connection
                .execute(
                    &format!(
                        "INSERT INTO {table} (game_id, timeline, cached_at)
                         VALUES (?1, ?2, COALESCE((SELECT MAX(cached_at) + 1 FROM {table}), 1))
                         ON CONFLICT(game_id) DO UPDATE SET
                             timeline = excluded.timeline,
                             cached_at = (SELECT COALESCE(MAX(cached_at), 0) + 1 FROM {table})"
                    ),
                    params![game_id, timeline],
                )
                .map_err(|e| e.to_string())?;
            connection
                .execute(
                    &format!(
                        "DELETE FROM {table}
                         WHERE game_id NOT IN (
                             SELECT game_id FROM {table}
                             ORDER BY cached_at DESC, game_id DESC
                             LIMIT 200
                         )"
                    ),
                    [],
                )
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// Loads the most recently saved timeline snapshot. An unreadable cache entry counts as a miss.
    pub fn cached_match_timeline(&self, game_id: i64) -> Result<Option<Value>, String> {
        self.cached_timeline("match_timelines", game_id)
    }

    /// Reads a timeline snapshot from the given cache table; an unreadable
    /// entry counts as a cache miss.
    fn cached_timeline(&self, table: &str, game_id: i64) -> Result<Option<Value>, String> {
        self.with_connection(|connection| {
            let timeline: Option<String> = connection
                .query_row(
                    &format!("SELECT timeline FROM {table} WHERE game_id = ?1"),
                    params![game_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            Ok(timeline.and_then(|value| serde_json::from_str(&value).ok()))
        })
    }

    /// Caches a V5 timeline (Riot web API). Same rules as the LCU timeline cache: only the
    /// reduced frontend contract, capped at 200 entries. Public for riot_api.
    pub fn cache_v5_timeline(&self, game_id: i64, timeline: &Value) -> Result<(), String> {
        self.cache_timeline("match_timelines_v5", game_id, timeline)
    }

    /// Writes settings-import pairs in ONE transaction. With `replace`, the table is
    /// emptied first. Otherwise only the imported keys are overwritten. Local secrets
    /// (SECRET_STORAGE_KEYS) survive both modes. The export is redacted on purpose,
    /// so restoring a backup must not silently delete the locally stored Riot key, and
    /// a shared file someone added a key to must not silently replace it.
    ///
    /// The installation-local keys (LOCAL_STORAGE_KEYS: `patchSeen_v1`,
    /// `championNotes_v1`) are stricter still: an incoming entry is skipped
    /// without effect even when no local value exists, a local value survives
    /// a replace, and a merge leaves them untouched.
    ///
    /// Returns the number of rows written. After the commit, while the
    /// storage lock is still held, one `app-storage-changed` per actually
    /// changed key is published (new value, `null` for a deletion, source
    /// `settings-import`) — in key order, never for unchanged or protected
    /// values, and never on a rollback — so a running overlay process picks
    /// the import up without a restart. The frontend still reloads its
    /// mirror afterwards; the two paths agree.
    pub fn import_entries(
        &self,
        events: &EventBus,
        entries: &BTreeMap<String, String>,
        replace: bool,
    ) -> Result<usize, String> {
        let mut guard = self.connection.lock_recover();
        let connection = guard.as_mut().ok_or(NOT_INITIALIZED)?;
        let transaction = connection.transaction().map_err(|e| e.to_string())?;
        // The pre-import state, for the changed-key diff after the commit.
        let before = snapshot(&transaction)?;
        // Read the local secrets BEFORE any write, inside the SAME transaction. A raw
        // DELETE FROM app_state (replace) would otherwise remove the Riot key, which the
        // redacted export never contains, and the upsert (merge) would overwrite it with a
        // copy the payload carries. If no key is set locally, the import stays in full control.
        let mut secrets: Vec<(String, String)> = Vec::new();
        for key in SECRET_STORAGE_KEYS {
            let value: Option<String> = transaction
                .query_row(
                    "SELECT value FROM app_state WHERE key = ?1",
                    params![key],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(value) = value {
                secrets.push((key.to_string(), value));
            }
        }
        // The installation-local values, rescued the same way: a replace
        // must not delete them, and (unlike the secrets) an incoming copy
        // is skipped even on a profile that has none yet.
        let mut locals: Vec<(String, String)> = Vec::new();
        for key in LOCAL_STORAGE_KEYS {
            if let Some(value) = before.get(key) {
                locals.push((key.to_string(), value.clone()));
            }
        }
        if replace {
            transaction
                .execute("DELETE FROM app_state", [])
                .map_err(|e| e.to_string())?;
        }
        // On merge, read the stored inhibitor hold BEFORE the upsert. The upsert replaces
        // overlayHold_v1 as a whole string.
        let existing_hold: Option<String> = if replace {
            None
        } else {
            transaction
                .query_row(
                    "SELECT value FROM app_state WHERE key = 'overlayHold_v1'",
                    [],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
        };
        {
            let mut insert = transaction.prepare(UPSERT_SQL).map_err(|e| e.to_string())?;
            for (key, value) in entries {
                // Installation-local keys never enter through an import —
                // not even as a first value on a fresh profile.
                if LOCAL_STORAGE_KEYS.contains(&key.as_str()) {
                    continue;
                }
                let value = if key == "overlayHold_v1" {
                    carry_inhibitor_hold(existing_hold.as_deref(), value)
                } else {
                    Cow::Borrowed(value.as_str())
                };
                validate_entry(key, &value)?;
                insert
                    .execute(params![key, value.as_ref()])
                    .map_err(|e| e.to_string())?;
            }
        }
        // Write the secrets back AFTER the import inserts, in the same transaction. This
        // keeps the commit atomic: a bad import rolls back, DELETE included. The local key
        // also wins when an import payload carries its own copy.
        if !secrets.is_empty() {
            let mut restore = transaction.prepare(UPSERT_SQL).map_err(|e| e.to_string())?;
            for (key, value) in &secrets {
                restore
                    .execute(params![key, value])
                    .map_err(|e| e.to_string())?;
            }
        }
        // The rescued local values go back in with the same atomicity; on a
        // merge they were never touched (their incoming copies were
        // skipped), so this only matters after the replace DELETE.
        if replace && !locals.is_empty() {
            let mut restore = transaction.prepare(UPSERT_SQL).map_err(|e| e.to_string())?;
            for (key, value) in &locals {
                restore
                    .execute(params![key, value])
                    .map_err(|e| e.to_string())?;
            }
        }
        derive_inhibitor_settings(&transaction)?;
        transaction.commit().map_err(|e| e.to_string())?;
        // One event per key whose stored value actually changed, published
        // while the lock is still held so event order stays commit order.
        // Protected values did not change by construction and stay silent.
        let after = snapshot(connection)?;
        let mut changed: Vec<&String> = before
            .keys()
            .filter(|key| before.get(*key) != after.get(*key))
            .collect();
        changed.extend(
            after
                .keys()
                .filter(|key| !before.contains_key(*key))
                .collect::<Vec<_>>(),
        );
        changed.sort();
        changed.dedup();
        for key in changed {
            self.overlay_prefs.changed(key);
            publish_change(
                events,
                key,
                after.get(key).map(String::as_str),
                "settings-import",
            );
        }
        Ok(entries.len())
    }

    /// Reads the cached V5 timeline; an unreadable entry counts as a cache miss.
    pub fn cached_v5_timeline(&self, game_id: i64) -> Result<Option<Value>, String> {
        self.cached_timeline("match_timelines_v5", game_id)
    }
}

fn run_migrations(connection: &mut Connection) -> Result<(), String> {
    // rusqlite no longer maps INTEGER to usize by default. Converting by hand
    // with the same error variant keeps the old message for a negative
    // user_version ("Integer -1 out of range at index 0").
    let current: usize = connection
        .query_row("PRAGMA user_version", [], |row| {
            let value: i64 = row.get(0)?;
            usize::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, value))
        })
        .map_err(|e| e.to_string())?;
    if current > MIGRATIONS.len() {
        return Err(format!(
            "SQLite-Schema v{current} ist neuer als die unterstuetzte Version v{}",
            MIGRATIONS.len()
        ));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let version = index + 1;
        let transaction = connection.transaction().map_err(|e| e.to_string())?;
        transaction.execute_batch(sql).map_err(|e| e.to_string())?;
        transaction
            .execute_batch(&format!("PRAGMA user_version = {version};"))
            .map_err(|e| e.to_string())?;
        transaction.commit().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// An initialized in-memory `Storage` for the crate's own tests, the shared
/// form of the helper each test module used to spell out.
#[cfg(test)]
pub(crate) fn memory_storage() -> Storage {
    let storage = Storage::default();
    storage.initialize_in_memory().unwrap();
    storage
}

/// Freshly migrated in-memory DB for the crate's own tests (`riot_api`,
/// `match_history`). Gated like `initialize_in_memory` so the shipped binary
/// carries no test helper.
#[cfg(test)]
pub(crate) fn test_connection() -> Connection {
    let mut connection = Connection::open_in_memory().expect("In-Memory-DB");
    run_migrations(&mut connection).expect("Migrationen");
    connection
}

fn validate_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > MAX_KEY_BYTES {
        return Err(format!(
            "Ungueltiger Storage-Key (1-{MAX_KEY_BYTES} Bytes erwartet)"
        ));
    }
    Ok(())
}

/// Derives missing inhibitor settings inside the running import transaction. The
/// transaction derefs to Connection. It runs after the import and before commit or
/// snapshot, so no window sees an intermediate state.
fn derive_inhibitor_settings(connection: &Connection) -> Result<(), String> {
    connection
        .execute_batch(INHIBITOR_SETTINGS_FROM_TIMERS_SQL)
        .map_err(|e| e.to_string())
}

/// Merge import: an imported overlayHold_v1 without "inhibitors" (a pre-v11 export)
/// keeps the stored inhibitor hold instead of losing it in the upsert. An imported
/// inhibitor hold wins. If a side is not a JSON object, the imported value stays unchanged.
fn carry_inhibitor_hold<'a>(existing: Option<&str>, imported: &'a str) -> Cow<'a, str> {
    let Some(kept) = existing
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .and_then(|mut value| value.as_object_mut()?.remove("inhibitors"))
    else {
        return Cow::Borrowed(imported);
    };
    match serde_json::from_str::<Value>(imported) {
        Ok(Value::Object(mut map)) if !map.contains_key("inhibitors") => {
            map.insert("inhibitors".to_string(), kept);
            Cow::Owned(Value::Object(map).to_string())
        }
        _ => Cow::Borrowed(imported),
    }
}

fn validate_entry(key: &str, value: &str) -> Result<(), String> {
    validate_key(key)?;
    if value.len() > MAX_VALUE_BYTES {
        return Err(format!(
            "Storage-Wert fuer '{key}' ist groesser als {MAX_VALUE_BYTES} Bytes"
        ));
    }
    Ok(())
}

fn snapshot(connection: &Connection) -> Result<BTreeMap<String, String>, String> {
    let mut statement = connection
        .prepare("SELECT key, value FROM app_state ORDER BY key")
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut values = BTreeMap::new();
    for row in rows {
        let (key, value) = row.map_err(|e| e.to_string())?;
        values.insert(key, value);
    }
    Ok(values)
}

/// Export snapshot without secrets, using the same path as `export_settings`.
/// It is a separate function rather than an inline filter in the command.
/// That lets the redaction contract be tested on the real path, not on a copy
/// of the filter logic that could drift apart. `pub(crate)` because the
/// in-process backend's `export_settings` command is its caller.
pub(crate) fn redacted_snapshot(
    connection: &Connection,
) -> Result<BTreeMap<String, String>, String> {
    let mut keys = snapshot(connection)?;
    for key in SECRET_STORAGE_KEYS {
        keys.remove(key);
    }
    for key in LOCAL_STORAGE_KEYS {
        keys.remove(key);
    }
    Ok(keys)
}

/// Current format version of the settings export. Unknown versions are rejected on
/// import rather than misread silently. `pub(crate)` because the
/// `export_settings` command stamps it into the payload.
pub(crate) const EXPORT_VERSION: i64 = 1;

/// Keys that must NEVER go into a settings export. The export is a shareable backup
/// file, which the settings export downloads as lolcompanion-settings-*.json. The
/// personal API keys (Riot, Parse.bot) stay only in the local SQLite. import_entries
/// also keeps the local ones in both modes on purpose (see there).
// Even a key left over from an older install must never reach a shareable backup after
// the provider cutover. No active Parse.bot code remains.
const SECRET_STORAGE_KEYS: [&str; 2] = [RIOT_API_KEY_V1, PARSEBOT_API_KEY_V1];

/// Installation-local keys that must never travel through a settings
/// export or enter through an import: the patch waterline and the
/// champion notebook are facts about this installation, not settings to
/// share or restore. Unlike the secrets, an incoming entry is skipped
/// even when no local value exists yet.
const LOCAL_STORAGE_KEYS: [&str; 2] = [PATCH_SEEN_V1, CHAMPION_NOTES_V1];

/// Pure parser for the export format. It checks the version and the keys object, then
/// returns the validated pairs. No I/O, so it can be tested on its own.
/// `pub(crate)` because the `import_settings` command is its other caller.
pub(crate) fn parse_settings_export(json_str: &str) -> Result<BTreeMap<String, String>, String> {
    let parsed: Value =
        serde_json::from_str(json_str).map_err(|e| format!("Import: kein gültiges JSON ({e})"))?;
    let version = parsed["version"].as_i64().unwrap_or(0);
    if version != EXPORT_VERSION {
        return Err(format!(
            "Import: unbekannte Exportversion {version} (erwartet {EXPORT_VERSION})"
        ));
    }
    let keys = parsed["keys"]
        .as_object()
        .ok_or_else(|| "Import: 'keys' fehlt oder ist kein Objekt".to_string())?;
    let mut out = BTreeMap::new();
    for (key, value) in keys {
        // Strings only. AppStorage stores strings exclusively, and JSON values are already
        // serialized. Other types are a format error, not a lossless conversion, so report
        // them instead of converting silently.
        let value = value
            .as_str()
            .ok_or_else(|| format!("Import: Wert für '{key}' ist kein String"))?;
        validate_entry(key, value)?;
        out.insert(key.clone(), value.to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock_ext::LockExt;

    #[test]
    fn storage_survives_poisoned_connection_lock() {
        let storage = Storage::default();
        storage.initialize_in_memory().expect("init");
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _: Result<(), String> = storage.with_connection(|_| panic!("boom"));
        }));
        assert!(result.is_err());
        storage
            .with_connection(|_| Ok(()))
            .expect("nach Poison wieder funktionsfähig");
        // storage_initialize waits for this flag; a poisoned lock must not hide
        // the open connection from it.
        assert!(storage.is_initialized());
    }

    #[tokio::test]
    async fn with_connection_blocking_matches_with_connection() {
        let storage = Storage::default();
        assert_eq!(
            storage.with_connection_blocking(|_| Ok(())).await,
            Err("Storage ist noch nicht initialisiert".to_string())
        );
        storage.initialize_in_memory().expect("init");
        let answer = storage
            .with_connection_blocking(|conn| {
                conn.query_row("SELECT 41 + 1", [], |row| row.get::<_, i64>(0))
                    .map_err(|error| error.to_string())
            })
            .await;
        assert_eq!(answer, Ok(42));
        // A panic in the closure reaches the caller, as it does inline.
        let caller = tokio::spawn(async move {
            let _: Result<(), String> = storage.with_connection_blocking(|_| panic!("boom")).await;
        });
        assert!(caller.await.unwrap_err().is_panic());
    }

    #[test]
    fn a_negative_schema_version_keeps_the_range_error() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch("PRAGMA user_version = -1;")
            .unwrap();
        assert_eq!(
            run_migrations(&mut connection),
            Err("Integer -1 out of range at index 0".to_string())
        );
    }

    #[test]
    fn initializes_schema_and_round_trips_values() {
        let storage = memory_storage();
        // Check against MIGRATIONS.len(), not a fixed number. Otherwise the test breaks
        // with every new migration even though it does not check the migration itself.
        // Here it only matters that all of them ran.
        assert_eq!(storage.schema_version().unwrap(), MIGRATIONS.len() as i64);

        storage.set("uiTheme_v1", "oled").unwrap();
        assert_eq!(
            storage.values().unwrap().get("uiTheme_v1"),
            Some(&"oled".to_string())
        );

        storage.remove("uiTheme_v1").unwrap();
        assert!(!storage.values().unwrap().contains_key("uiTheme_v1"));
    }

    #[test]
    fn legacy_import_only_fills_missing_keys() {
        let storage = memory_storage();
        storage.set("recProvider_v1", "opgg").unwrap();
        let legacy = BTreeMap::from([
            ("recProvider_v1".to_string(), "blitz".to_string()),
            ("uiLang_v1".to_string(), "de".to_string()),
        ]);

        let values = storage.import_legacy(&legacy, true).unwrap();
        assert_eq!(values.get("recProvider_v1"), Some(&"opgg".to_string()));
        assert_eq!(values.get("uiLang_v1"), Some(&"de".to_string()));
    }

    #[test]
    fn completed_legacy_import_never_resurrects_removed_values() {
        let storage = memory_storage();
        let legacy = BTreeMap::from([("uiLang_v1".to_string(), "de".to_string())]);
        storage.import_legacy(&legacy, true).unwrap();
        storage.remove("uiLang_v1").unwrap();

        storage.import_legacy(&legacy, true).unwrap();
        assert!(!storage.values().unwrap().contains_key("uiLang_v1"));
    }

    #[test]
    fn failed_legacy_read_does_not_mark_import_complete() {
        let storage = memory_storage();
        storage.import_legacy(&BTreeMap::new(), false).unwrap();
        let legacy = BTreeMap::from([("uiLang_v1".to_string(), "de".to_string())]);

        let values = storage.import_legacy(&legacy, true).unwrap();
        assert_eq!(values.get("uiLang_v1"), Some(&"de".to_string()));
    }

    #[test]
    fn rejects_oversized_keys() {
        let storage = memory_storage();
        let key = "x".repeat(MAX_KEY_BYTES + 1);
        assert!(storage.set(&key, "value").is_err());
    }

    #[test]
    fn change_payload_uses_frontend_field_names() {
        let value = serde_json::to_value(AppStorageChangedPayload {
            key: "uiTheme_v1".to_string(),
            value: Some("oled".to_string()),
            source_id: "main".to_string(),
        })
        .unwrap();
        assert_eq!(value["sourceId"], "main");
        assert_eq!(value["value"], "oled");
    }

    #[test]
    fn match_timeline_cache_round_trips_and_bounds_entries() {
        let storage = memory_storage();
        let timeline = serde_json::json!({ "participants": { "1": {
            "items": [{ "t": 100, "itemId": 1055, "kind": "buy" }],
            "skills": [{ "t": 200, "slot": 1 }]
        }}});
        storage.cache_match_timeline(7, &timeline).unwrap();
        assert_eq!(
            storage.cached_match_timeline(7).unwrap(),
            Some(timeline.clone())
        );
        assert_eq!(storage.cached_match_timeline(8).unwrap(), None);

        {
            let guard = storage.connection.lock_recover();
            guard
                .as_ref()
                .unwrap()
                .execute(
                    "INSERT INTO match_timelines (game_id, timeline, cached_at) VALUES (?1, ?2, ?3)",
                    params![9, "not valid JSON", 2],
                )
                .unwrap();
        }
        assert_eq!(storage.cached_match_timeline(9).unwrap(), None);

        for game_id in 8..=207 {
            storage
                .cache_match_timeline(game_id, &serde_json::json!({ "participants": {} }))
                .unwrap();
        }
        storage.cache_match_timeline(7, &timeline).unwrap();
        storage
            .cache_match_timeline(208, &serde_json::json!({ "participants": {} }))
            .unwrap();
        assert_eq!(
            storage.cached_match_timeline(8).unwrap(),
            None,
            "der nach einem Refresh älteste Eintrag muss nach 200 Snapshots verschwinden"
        );
        assert_eq!(storage.cached_match_timeline(7).unwrap(), Some(timeline));
        assert!(storage.cached_match_timeline(208).unwrap().is_some());
    }

    #[test]
    fn v5_timeline_cache_round_trips_in_its_own_table() {
        let storage = memory_storage();
        let timeline = serde_json::json!({ "participants": {} });
        storage.cache_v5_timeline(11, &timeline).unwrap();
        assert_eq!(storage.cached_v5_timeline(11).unwrap(), Some(timeline));
        // The LCU cache is a different table and stays empty for this game.
        assert_eq!(storage.cached_match_timeline(11).unwrap(), None);
    }

    /// A fresh in-memory database after the first `count` migrations, at
    /// `user_version = count`.
    fn connection_after_migrations(count: usize) -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        for (index, migration) in MIGRATIONS.iter().take(count).enumerate() {
            connection.execute_batch(migration).unwrap();
            connection
                .execute_batch(&format!("PRAGMA user_version = {};", index + 1))
                .unwrap();
        }
        connection
    }

    #[test]
    fn v8_profile_icon_migration_preserves_existing_participants() {
        let mut connection = connection_after_migrations(7);
        connection
            .execute(
                "INSERT INTO match_participants (game_id, puuid, summoner_name)
                 VALUES (1, 'buddy', 'Buddy')",
                [],
            )
            .unwrap();

        run_migrations(&mut connection).unwrap();
        assert_eq!(
            connection
                .query_row(
                    "SELECT profile_icon_id FROM match_participants
                     WHERE game_id = 1 AND puuid = 'buddy'",
                    [],
                    |row| row.get::<_, Option<i64>>(0),
                )
                .unwrap(),
            None
        );
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM match_participants", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn v12_game_version_migration_leaves_existing_matches_unknown() {
        let mut connection = connection_after_migrations(11);
        connection
            .execute(
                "INSERT INTO matches (game_id, puuid, champion_id) VALUES (1, 'me', 64)",
                [],
            )
            .unwrap();

        run_migrations(&mut connection).unwrap();
        let (version, champion): (Option<String>, i64) = connection
            .query_row(
                "SELECT game_version, champion_id FROM matches WHERE game_id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((version, champion), (None, 64));
    }

    #[test]
    fn reopening_current_schema_file_is_accepted() {
        // A file created earlier is accepted when it is reopened and stays on the currently
        // supported version. Newer migrations bring it up to date. The expected value comes
        // from MIGRATIONS, so the test does not break when a new migration is appended.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lolcompanion-schema-reopen.sqlite3");
        {
            let storage = Storage::default();
            storage.initialize(&path).unwrap();
            assert_eq!(storage.schema_version().unwrap(), MIGRATIONS.len() as i64);
        }
        let storage = Storage::default();
        storage.initialize(&path).unwrap();
        assert_eq!(storage.schema_version().unwrap(), MIGRATIONS.len() as i64);
    }

    #[test]
    fn rejects_schema_newer_than_supported() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(&format!("PRAGMA user_version = {};", MIGRATIONS.len() + 1))
            .unwrap();
        let err = run_migrations(&mut connection).unwrap_err();
        assert!(err.contains("neuer als die unterstuetzte Version"), "{err}");
    }

    #[test]
    fn settings_export_parses_back_into_the_same_pairs() {
        let storage = memory_storage();
        storage.set("uiTheme_v1", "oled").unwrap();
        storage.set("recRegion_v1", "EUW").unwrap();

        let keys = storage.with_connection(snapshot).unwrap();
        let json = serde_json::to_string(&serde_json::json!({
            "version": EXPORT_VERSION,
            "exportedAt": 0,
            "keys": keys,
        }))
        .unwrap();

        let parsed = parse_settings_export(&json).unwrap();
        assert_eq!(parsed.get("uiTheme_v1"), Some(&"oled".to_string()));
        assert_eq!(parsed.get("recRegion_v1"), Some(&"EUW".to_string()));
    }

    #[test]
    fn settings_import_merge_keeps_untouched_keys_replace_clears_them() {
        let storage = memory_storage();
        storage.set("uiTheme_v1", "oled").unwrap();
        storage.set("recProvider_v1", "blitz").unwrap();

        let mut incoming = BTreeMap::new();
        incoming.insert("uiTheme_v1".to_string(), "minimal".to_string());

        // merge: an existing key that was not imported survives, and the imported one is overwritten.
        assert_eq!(
            storage
                .import_entries(&EventBus::default(), &incoming, false)
                .unwrap(),
            1
        );
        let after_merge = storage.values().unwrap();
        assert_eq!(after_merge.get("uiTheme_v1"), Some(&"minimal".to_string()));
        assert_eq!(
            after_merge.get("recProvider_v1"),
            Some(&"blitz".to_string())
        );

        // replace: everything except the imported keys disappears.
        assert_eq!(
            storage
                .import_entries(&EventBus::default(), &incoming, true)
                .unwrap(),
            1
        );
        let after_replace = storage.values().unwrap();
        assert_eq!(
            after_replace.get("uiTheme_v1"),
            Some(&"minimal".to_string())
        );
        assert!(!after_replace.contains_key("recProvider_v1"));
    }

    #[test]
    fn settings_import_rejects_bad_payloads() {
        // Not JSON
        assert!(parse_settings_export("nope").is_err());
        // Wrong version: never misread it silently.
        let wrong_version = serde_json::json!({ "version": 99, "keys": {} }).to_string();
        let err = parse_settings_export(&wrong_version).unwrap_err();
        assert!(err.contains("unbekannte Exportversion"), "{err}");
        // keys is missing
        let no_keys = serde_json::json!({ "version": EXPORT_VERSION }).to_string();
        assert!(parse_settings_export(&no_keys).is_err());
        // A non-string value is a format error, not a silent conversion.
        let bad_value =
            serde_json::json!({ "version": EXPORT_VERSION, "keys": { "a": 5 } }).to_string();
        let err = parse_settings_export(&bad_value).unwrap_err();
        assert!(err.contains("kein String"), "{err}");
        // Oversized values fail the same validation as storage_set.
        let huge = "x".repeat(MAX_VALUE_BYTES + 1);
        let too_big =
            serde_json::json!({ "version": EXPORT_VERSION, "keys": { "a": huge } }).to_string();
        assert!(parse_settings_export(&too_big).is_err());
    }

    #[test]
    fn settings_export_redacts_the_riot_key() {
        let storage = memory_storage();
        storage.set("riotApiKey_v1", "RGAPI-x").unwrap();
        storage.set("parsebotApiKey_v1", "pmx_x").unwrap();
        storage.set("uiTheme_v1", "oled").unwrap();

        // The export path (redacted_snapshot) must not contain any key. Personal API keys
        // never belong in the shareable backup file.
        let keys = storage.with_connection(redacted_snapshot).unwrap();
        assert!(!keys.contains_key("riotApiKey_v1"));
        assert!(!keys.contains_key("parsebotApiKey_v1"));
        assert_eq!(keys.get("uiTheme_v1"), Some(&"oled".to_string()));

        // The keys stay unredacted in SQLite. The export deletes nothing. It only omits them.
        let values = storage.values().unwrap();
        assert_eq!(values.get("riotApiKey_v1"), Some(&"RGAPI-x".to_string()));
        assert_eq!(values.get("parsebotApiKey_v1"), Some(&"pmx_x".to_string()));
    }

    #[test]
    fn replace_import_preserves_the_local_riot_key() {
        let storage = memory_storage();
        storage.set("riotApiKey_v1", "RGAPI-local").unwrap();
        storage.set("parsebotApiKey_v1", "pmx_local").unwrap();
        storage.set("uiLang_v1", "de").unwrap();

        // A redacted export does not contain the keys. Without protection, replace would
        // silently erase them.
        let mut incoming = BTreeMap::new();
        incoming.insert("uiLang_v1".to_string(), "en".to_string());
        assert_eq!(
            storage
                .import_entries(&EventBus::default(), &incoming, true)
                .unwrap(),
            1
        );

        let after = storage.values().unwrap();
        assert_eq!(
            after.get("riotApiKey_v1"),
            Some(&"RGAPI-local".to_string()),
            "replace-Import darf den lokal gesetzten Riot-Key nicht löschen"
        );
        assert_eq!(
            after.get("parsebotApiKey_v1"),
            Some(&"pmx_local".to_string()),
            "replace-Import darf den lokal gesetzten Parse.bot-Key nicht löschen"
        );
        assert_eq!(after.get("uiLang_v1"), Some(&"en".to_string()));
        assert_eq!(after.len(), 3, "nur Import-Keys + geschützte Geheimnisse");
    }

    #[test]
    fn merge_import_leaves_the_riot_key_untouched() {
        let storage = memory_storage();
        storage.set("riotApiKey_v1", "RGAPI-local").unwrap();

        // merge overwrites only the imported keys. The Riot key is not in the payload and
        // stays untouched.
        let mut incoming = BTreeMap::new();
        incoming.insert("uiTheme_v1".to_string(), "oled".to_string());
        assert_eq!(
            storage
                .import_entries(&EventBus::default(), &incoming, false)
                .unwrap(),
            1
        );

        let after = storage.values().unwrap();
        assert_eq!(after.get("riotApiKey_v1"), Some(&"RGAPI-local".to_string()));
        assert_eq!(after.get("uiTheme_v1"), Some(&"oled".to_string()));
    }

    /// A shared settings file someone added keys to must not replace the local
    /// ones, in merge (the UI default) as in replace mode. A profile without a
    /// local key takes the imported one.
    #[test]
    fn an_import_never_replaces_a_local_key_with_the_payloads_copy() {
        let shared = BTreeMap::from([
            ("riotApiKey_v1".to_string(), "RGAPI-shared".to_string()),
            ("parsebotApiKey_v1".to_string(), "pmx_shared".to_string()),
            ("uiTheme_v1".to_string(), "oled".to_string()),
        ]);
        for replace in [false, true] {
            let storage = memory_storage();
            storage.set("riotApiKey_v1", "RGAPI-local").unwrap();
            storage.set("parsebotApiKey_v1", "pmx_local").unwrap();
            assert_eq!(
                storage
                    .import_entries(&EventBus::default(), &shared, replace)
                    .unwrap(),
                3
            );
            let after = storage.values().unwrap();
            assert_eq!(
                after.get("riotApiKey_v1"),
                Some(&"RGAPI-local".to_string()),
                "replace={replace}"
            );
            assert_eq!(
                after.get("parsebotApiKey_v1"),
                Some(&"pmx_local".to_string()),
                "replace={replace}"
            );
            assert_eq!(after.get("uiTheme_v1"), Some(&"oled".to_string()));

            let fresh = memory_storage();
            fresh
                .import_entries(&EventBus::default(), &shared, replace)
                .unwrap();
            assert_eq!(
                fresh.values().unwrap().get("riotApiKey_v1"),
                Some(&"RGAPI-shared".to_string()),
                "replace={replace}"
            );
        }
    }

    /// Database at the state before v11 (all migrations except the last one), seeded
    /// with the given rows. Only v11 runs on top of it afterwards.
    fn values_after_v11(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut connection = connection_after_migrations(10);
        for (key, value) in rows {
            connection
                .execute(
                    "INSERT INTO app_state (key, value) VALUES (?1, ?2)",
                    params![key, value],
                )
                .unwrap();
        }
        run_migrations(&mut connection).unwrap();
        snapshot(&connection).unwrap()
    }

    fn json_value(values: &BTreeMap<String, String>, key: &str) -> Value {
        serde_json::from_str(values.get(key).unwrap_or_else(|| panic!("{key} fehlt"))).unwrap()
    }

    #[test]
    fn v11_derives_inhibitor_switch_from_timer_switch() {
        let off = values_after_v11(&[("timers_v1", "0")]);
        assert_eq!(off.get("inhibitors_v1"), Some(&"0".to_string()));
        let on = values_after_v11(&[("timers_v1", "1")]);
        assert_eq!(on.get("inhibitors_v1"), Some(&"1".to_string()));
    }

    #[test]
    fn v11_never_overwrites_existing_inhibitor_switch() {
        let values = values_after_v11(&[("timers_v1", "0"), ("inhibitors_v1", "1")]);
        assert_eq!(values.get("inhibitors_v1"), Some(&"1".to_string()));
    }

    #[test]
    fn v11_copies_timer_hold_as_json_object() {
        let values = values_after_v11(&[(
            "overlayHold_v1",
            r#"{"panel":{"mode":"hold","key":"Tab"},"timers":{"mode":"always","key":"X"}}"#,
        )]);
        let hold = json_value(&values, "overlayHold_v1");
        assert_eq!(
            hold["inhibitors"],
            serde_json::json!({"mode": "always", "key": "X"})
        );
        assert_eq!(
            hold["timers"],
            serde_json::json!({"mode": "always", "key": "X"})
        );
        assert_eq!(
            hold["panel"],
            serde_json::json!({"mode": "hold", "key": "Tab"})
        );
    }

    #[test]
    fn v11_keeps_existing_inhibitor_hold() {
        let values = values_after_v11(&[(
            "overlayHold_v1",
            r#"{"timers":{"mode":"always","key":"X"},"inhibitors":{"mode":"hold","key":"Y"}}"#,
        )]);
        assert_eq!(
            json_value(&values, "overlayHold_v1")["inhibitors"],
            serde_json::json!({"mode": "hold", "key": "Y"})
        );
    }

    #[test]
    fn v11_leaves_invalid_or_timerless_hold_byte_identical() {
        for raw in ["not json {", r#"{"panel":{"mode":"always","key":"Tab"}}"#] {
            let values = values_after_v11(&[("overlayHold_v1", raw)]);
            assert_eq!(values.get("overlayHold_v1").map(String::as_str), Some(raw));
            assert!(!values.contains_key("inhibitors_v1"));
        }
    }

    #[test]
    fn v11_creates_nothing_on_a_fresh_profile() {
        assert!(values_after_v11(&[]).is_empty());
    }

    #[test]
    fn legacy_import_derives_inhibitor_settings() {
        let storage = memory_storage();
        let legacy = BTreeMap::from([
            ("timers_v1".to_string(), "0".to_string()),
            (
                "overlayHold_v1".to_string(),
                r#"{"timers":{"mode":"hold","key":"X"}}"#.to_string(),
            ),
        ]);
        let values = storage.import_legacy(&legacy, true).unwrap();
        assert_eq!(values.get("inhibitors_v1"), Some(&"0".to_string()));
        assert_eq!(
            json_value(&values, "overlayHold_v1")["inhibitors"],
            serde_json::json!({"mode": "hold", "key": "X"})
        );

        let other = memory_storage();
        let legacy = BTreeMap::from([(
            "overlayHold_v1".to_string(),
            r#"{"timers":{"mode":"always","key":"Tab"}}"#.to_string(),
        )]);
        let values = other.import_legacy(&legacy, true).unwrap();
        assert_eq!(
            json_value(&values, "overlayHold_v1")["inhibitors"],
            serde_json::json!({"mode": "always", "key": "Tab"})
        );
        assert!(!values.contains_key("inhibitors_v1"));
    }

    #[test]
    fn legacy_import_keeps_existing_inhibitor_settings() {
        let storage = memory_storage();
        storage.set("inhibitors_v1", "1").unwrap();
        storage
            .set(
                "overlayHold_v1",
                r#"{"timers":{"mode":"always","key":"Tab"},"inhibitors":{"mode":"hold","key":"X"}}"#,
            )
            .unwrap();
        let legacy = BTreeMap::from([
            ("timers_v1".to_string(), "0".to_string()),
            (
                "overlayHold_v1".to_string(),
                r#"{"timers":{"mode":"hold","key":"Z"}}"#.to_string(),
            ),
        ]);
        let values = storage.import_legacy(&legacy, true).unwrap();
        assert_eq!(values.get("inhibitors_v1"), Some(&"1".to_string()));
        // The existing hold wins (DO NOTHING) and keeps its own field.
        assert_eq!(
            json_value(&values, "overlayHold_v1")["inhibitors"],
            serde_json::json!({"mode": "hold", "key": "X"})
        );
    }

    #[test]
    fn legacy_import_without_successful_read_derives_nothing() {
        let storage = memory_storage();
        let legacy = BTreeMap::from([("timers_v1".to_string(), "0".to_string())]);
        let values = storage.import_legacy(&legacy, false).unwrap();
        assert!(values.is_empty());
    }

    fn pre_t51_payload() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("timers_v1".to_string(), "0".to_string()),
            (
                "overlayHold_v1".to_string(),
                r#"{"timers":{"mode":"always","key":"Tab"}}"#.to_string(),
            ),
        ])
    }

    fn storage_with_own_inhibitor_settings() -> Storage {
        let storage = memory_storage();
        storage.set("inhibitors_v1", "1").unwrap();
        storage
            .set(
                "overlayHold_v1",
                r#"{"timers":{"mode":"hold","key":"Tab"},"inhibitors":{"mode":"hold","key":"X"}}"#,
            )
            .unwrap();
        storage
    }

    #[test]
    fn replace_import_derives_inhibitor_settings_from_imported_timers() {
        let storage = memory_storage();
        assert_eq!(
            storage
                .import_entries(&EventBus::default(), &pre_t51_payload(), true)
                .unwrap(),
            2
        );
        let values = storage.values().unwrap();
        assert_eq!(values.get("inhibitors_v1"), Some(&"0".to_string()));
        assert_eq!(
            json_value(&values, "overlayHold_v1")["inhibitors"],
            serde_json::json!({"mode": "always", "key": "Tab"})
        );
    }

    #[test]
    fn merge_import_keeps_stored_inhibitor_hold_and_switch() {
        let storage = storage_with_own_inhibitor_settings();
        assert_eq!(
            storage
                .import_entries(&EventBus::default(), &pre_t51_payload(), false)
                .unwrap(),
            2
        );
        let values = storage.values().unwrap();
        assert_eq!(values.get("inhibitors_v1"), Some(&"1".to_string()));
        let hold = json_value(&values, "overlayHold_v1");
        assert_eq!(
            hold["timers"],
            serde_json::json!({"mode": "always", "key": "Tab"})
        );
        assert_eq!(
            hold["inhibitors"],
            serde_json::json!({"mode": "hold", "key": "X"})
        );

        // If the payload carries its own inhibitor values, the imported values win.
        let own = BTreeMap::from([
            ("inhibitors_v1".to_string(), "0".to_string()),
            (
                "overlayHold_v1".to_string(),
                r#"{"timers":{"mode":"always","key":"Tab"},"inhibitors":{"mode":"always","key":"Tab"}}"#
                    .to_string(),
            ),
        ]);
        assert_eq!(
            storage
                .import_entries(&EventBus::default(), &own, false)
                .unwrap(),
            2
        );
        let values = storage.values().unwrap();
        assert_eq!(values.get("inhibitors_v1"), Some(&"0".to_string()));
        assert_eq!(
            json_value(&values, "overlayHold_v1")["inhibitors"],
            serde_json::json!({"mode": "always", "key": "Tab"})
        );
    }

    #[test]
    fn replace_import_is_wholesale_for_the_inhibitor_hold() {
        let storage = storage_with_own_inhibitor_settings();
        assert_eq!(
            storage
                .import_entries(&EventBus::default(), &pre_t51_payload(), true)
                .unwrap(),
            2
        );
        let values = storage.values().unwrap();
        assert_eq!(values.get("inhibitors_v1"), Some(&"0".to_string()));
        assert_eq!(
            json_value(&values, "overlayHold_v1")["inhibitors"],
            serde_json::json!({"mode": "always", "key": "Tab"})
        );
    }

    #[test]
    fn merge_import_writes_non_json_hold_unchanged() {
        // The imported value is not JSON, so it stays as imported.
        let storage = storage_with_own_inhibitor_settings();
        let garbage = BTreeMap::from([("overlayHold_v1".to_string(), "garbage".to_string())]);
        storage
            .import_entries(&EventBus::default(), &garbage, false)
            .unwrap();
        assert_eq!(
            storage.values().unwrap().get("overlayHold_v1"),
            Some(&"garbage".to_string())
        );

        // The stored value is not JSON, so the imported value stays unchanged.
        let storage = memory_storage();
        storage.set("overlayHold_v1", "garbage").unwrap();
        let imported = r#"{"timers":{"mode":"always","key":"Tab"}}"#;
        let payload = BTreeMap::from([("overlayHold_v1".to_string(), imported.to_string())]);
        storage
            .import_entries(&EventBus::default(), &payload, false)
            .unwrap();
        let values = storage.values().unwrap();
        let hold = json_value(&values, "overlayHold_v1");
        assert_eq!(
            hold["timers"],
            serde_json::json!({"mode": "always", "key": "Tab"})
        );
        // No stored inhibitor hold to carry over, so it is derived from the timer hold.
        assert_eq!(hold["inhibitors"], hold["timers"]);
    }

    #[test]
    fn the_expected_guard_conflicts_without_writing() {
        let storage = memory_storage();
        let events = EventBus::new();
        // First writer: expects no entry yet (value: null) and wins.
        storage
            .set_and_publish_expected(&events, "timers_v1", "1", "main", Some(None))
            .unwrap();
        // Second writer with the same expectation loses with the pinned
        // conflict text and changes nothing.
        let conflict = storage
            .set_and_publish_expected(&events, "timers_v1", "0", "overlay", Some(None))
            .unwrap_err();
        assert_eq!(conflict, "storage-conflict: timers_v1");
        assert_eq!(
            storage.values().unwrap().get("timers_v1"),
            Some(&"1".to_string())
        );
        // Expecting the current value writes; expecting a stale one does not.
        storage
            .set_and_publish_expected(
                &events,
                "timers_v1",
                "0",
                "overlay",
                Some(Some("1".to_owned())),
            )
            .unwrap();
        assert_eq!(
            storage
                .set_and_publish_expected(
                    &events,
                    "timers_v1",
                    "1",
                    "overlay",
                    Some(Some("1".to_owned())),
                )
                .unwrap_err(),
            "storage-conflict: timers_v1"
        );
        assert_eq!(
            storage.values().unwrap().get("timers_v1"),
            Some(&"0".to_string())
        );
        // Unguarded writes (old writers) behave as before.
        storage
            .set_and_publish_expected(&events, "timers_v1", "1", "main", None)
            .unwrap();
        assert_eq!(
            storage.values().unwrap().get("timers_v1"),
            Some(&"1".to_string())
        );
    }

    #[test]
    fn imports_never_touch_the_local_keys_and_the_export_excludes_them() {
        for replace in [false, true] {
            let storage = memory_storage();
            storage.set(PATCH_SEEN_V1, "16.23").unwrap();
            storage.set(CHAMPION_NOTES_V1, "{\"1\":{}}").unwrap();
            let incoming = BTreeMap::from([
                (PATCH_SEEN_V1.to_string(), "99.99".to_string()),
                (CHAMPION_NOTES_V1.to_string(), "{\"2\":{}}".to_string()),
                ("uiLang_v1".to_string(), "en".to_string()),
            ]);
            storage
                .import_entries(&EventBus::default(), &incoming, replace)
                .unwrap();
            let after = storage.values().unwrap();
            assert_eq!(
                after.get(PATCH_SEEN_V1),
                Some(&"16.23".to_string()),
                "replace={replace}"
            );
            assert_eq!(
                after.get(CHAMPION_NOTES_V1),
                Some(&"{\"1\":{}}".to_string()),
                "replace={replace}"
            );
            assert_eq!(after.get("uiLang_v1"), Some(&"en".to_string()));

            // Without a local value the incoming copy is skipped, not taken.
            let fresh = memory_storage();
            fresh
                .import_entries(&EventBus::default(), &incoming, replace)
                .unwrap();
            let after = fresh.values().unwrap();
            assert!(!after.contains_key(PATCH_SEEN_V1), "replace={replace}");
            assert!(!after.contains_key(CHAMPION_NOTES_V1), "replace={replace}");

            // And neither key ever reaches a shareable export.
            let exported = storage.with_connection(redacted_snapshot).unwrap();
            assert!(!exported.contains_key(PATCH_SEEN_V1));
            assert!(!exported.contains_key(CHAMPION_NOTES_V1));
        }
    }

    #[test]
    fn an_import_publishes_one_event_per_changed_key() {
        let storage = memory_storage();
        storage.set("uiTheme_v1", "oled").unwrap();
        storage.set("recProvider_v1", "blitz").unwrap();
        storage.set(PATCH_SEEN_V1, "16.23").unwrap();
        let events = EventBus::new();
        let mut received = events.subscribe_lossless();
        let incoming = BTreeMap::from([
            ("uiTheme_v1".to_string(), "minimal".to_string()),
            // Unchanged value: no event.
            ("recProvider_v1".to_string(), "blitz".to_string()),
            ("uiLang_v1".to_string(), "de".to_string()),
            // Local key: skipped, and protected values stay silent.
            (PATCH_SEEN_V1.to_string(), "99.99".to_string()),
        ]);
        storage.import_entries(&events, &incoming, false).unwrap();
        let drained: Vec<Value> = std::iter::from_fn(|| received.try_recv().ok())
            .map(|event| serde_json::from_str(event.payload.get()).unwrap())
            .collect();
        assert_eq!(
            drained,
            vec![
                serde_json::json!({"key": "uiLang_v1", "value": "de", "sourceId": "settings-import"}),
                serde_json::json!({"key": "uiTheme_v1", "value": "minimal", "sourceId": "settings-import"}),
            ]
        );

        // A replace that deletes keys publishes null for each deletion.
        let mut received = events.subscribe_lossless();
        storage
            .import_entries(&events, &BTreeMap::new(), true)
            .unwrap();
        let drained: Vec<Value> = std::iter::from_fn(|| received.try_recv().ok())
            .map(|event| serde_json::from_str(event.payload.get()).unwrap())
            .collect();
        assert_eq!(
            drained,
            vec![
                serde_json::json!({"key": "recProvider_v1", "value": null, "sourceId": "settings-import"}),
                serde_json::json!({"key": "uiLang_v1", "value": null, "sourceId": "settings-import"}),
                serde_json::json!({"key": "uiTheme_v1", "value": null, "sourceId": "settings-import"}),
            ]
        );
        // The local waterline survived the replace.
        assert_eq!(
            storage.values().unwrap().get(PATCH_SEEN_V1),
            Some(&"16.23".to_string())
        );
    }

    #[test]
    fn empty_imports_on_an_empty_profile_write_no_inhibitor_keys() {
        let legacy_target = memory_storage();
        let values = legacy_target.import_legacy(&BTreeMap::new(), true).unwrap();
        assert!(!values.contains_key("inhibitors_v1"));
        assert!(!values.contains_key("overlayHold_v1"));

        let replace_target = memory_storage();
        assert_eq!(
            replace_target
                .import_entries(&EventBus::default(), &BTreeMap::new(), true)
                .unwrap(),
            0
        );
        let values = replace_target.values().unwrap();
        assert!(!values.contains_key("inhibitors_v1"));
        assert!(!values.contains_key("overlayHold_v1"));
    }
}
