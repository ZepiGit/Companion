//! Versionierte SQLite-Persistenz fuer Frontend-Zustand.
//!
//! Die UI arbeitet nach dem Start mit einem synchronen In-Memory-Abbild. Diese
//! Commands sind die dauerhafte Single Source of Truth und verteilen Aenderungen
//! per Tauri-Event an Hauptfenster, Overlay und Loadscreen.

use crate::lock_ext::LockExt;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::{borrow::Cow, collections::BTreeMap, path::Path, sync::Mutex};
use tauri::{AppHandle, Emitter, State};

const MAX_KEY_BYTES: usize = 128;
const MAX_VALUE_BYTES: usize = 5 * 1024 * 1024;

// L-27/T5.1: fehlende Inhibitor-Einstellungen aus den Timer-Einstellungen
// ableiten. Vorhandene Inhibitor-Werte gewinnen immer (DO NOTHING bzw.
// IS NULL), fehlende Timer-Werte erzeugen nichts. Ist Inhalt der
// ausgelieferten Migration v11 und wird in den Importpfaden wiederverwendet,
// damit Legacy- und Vor-T5.1-Importe denselben Bestandsschutz bekommen —
// deshalb nie ändern; neue Semantik braucht eine neue Konstante + Migration.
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

// Vorwaerts-Migrationen bleiben nach Auslieferung unveraendert. Neue
// Schema-Aenderungen werden am Ende ergaenzt und ueber user_version aktiviert.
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
    // v2 — lokale Match-Historie (siehe match_history.rs). Die LCU gibt nur ein
    // gleitendes Fenster der letzten ~20 Partien heraus; hier überlebt sie das.
    //
    // Primärschlüssel ist jeweils (game_id, puuid), nicht game_id allein: bei
    // zwei Accounts auf demselben Rechner würde ein gemeinsames Duo-Spiel sonst
    // die Zeile des anderen Accounts überschreiben und aus dessen Historie
    // fallen. Für einen einzelnen Account verhält es sich identisch.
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
    // v3 — CS der Teilnehmer. In v2 fehlten die Minion-Spalten, dadurch trug
    // die Offline-Detailansicht für alle zehn Spieler „0 CS" vor (der Renderer
    // fällt auf 0 zurück, wenn das Feld fehlt) — eine erfundene Zahl. Zeilen
    // aus v2 bleiben NULL und werden als „–" dargestellt, statt eine 0 zu
    // behaupten; neu synchronisierte Partien tragen den echten Wert.
    r#"
    ALTER TABLE match_participants ADD COLUMN minions_killed INTEGER;
    ALTER TABLE match_participants ADD COLUMN neutral_minions_killed INTEGER;
"#,
    // v4 — Schaden an Champions. total_damage_dealt (v2) zählt auch Minions und
    // Monster mit; ein farmender Jungler erscheint damit als Schadens-Carry, und
    // die Zahl weicht vom Post-Game-Screen des Clients ab. Die Balken lesen
    // jetzt total_damage_to_champions, was der Client selbst anzeigt.
    //
    // Die alten Spalten bleiben stehen: sie sind gefüllt, kosten nichts und ein
    // DROP COLUMN würde nur Daten vernichten. Zeilen aus v2/v3 haben in der
    // neuen Spalte NULL und zeigen deshalb keinen Balken, statt kommentarlos
    // eine anders definierte Zahl darzustellen — der nächste Sync trägt sie
    // nach (siehe needs_damage_backfill in match_history.rs).
    r#"
    ALTER TABLE matches            ADD COLUMN total_damage_to_champions INTEGER;
    ALTER TABLE match_participants ADD COLUMN total_damage_to_champions INTEGER;
"#,
    // v5 — bereits erfolgreich abgerufene Item-/Skill-Timelines. Die
    // Match-Liste kann offline aus v2+ gelesen werden; ohne diesen Cache war
    // ihr aufklappbares Detail trotzdem an eine laufende LCU gebunden. Es wird
    // ausschließlich der reduzierte Frontend-Vertrag gespeichert, nie die
    // vollständige LCU-Antwort. 200 Einträge entsprechen der maximalen lokal
    // synchronisierten Historie und begrenzen den Plattenverbrauch.
    r#"
    CREATE TABLE match_timelines (
        game_id   INTEGER PRIMARY KEY NOT NULL,
        timeline  TEXT    NOT NULL,
        cached_at INTEGER NOT NULL
    );
    CREATE INDEX idx_match_timelines_cached_at
        ON match_timelines (cached_at DESC);
"#,
    // v6 — Rang-Snapshot-Historie (siehe match_history.rs). Das Frontend zeigt
    // eine LP-Sparkline pro Queue; die LCU liefert nur den aktuellen Rang, also
    // schreibt das Backend bei jeder Aenderung einen Snapshot hierher. Ein
    // Eintrag pro (puuid, queue) und Zeitpunkt — der Index deckt genau die
    // Leseabfrage ab (Historie einer Queue aufsteigend nach Zeit). `queue` ist
    // bewusst TEXT (z. B. "RANKED_SOLO_5x5"), nicht die numerische queue_id,
    // weil der Rang-Endpunkt die Warteschlange als Named-Konstante liefert.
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
    // v7 — Riot-Match-V5-Timelines (Phase 2, riot_api.rs). Getrennt von der
    // LCU-Timeline (v5): Anderes Rohformat, anderer Frontend-Vertrag — hier
    // liegen die Gold-Kurven/Kill-Events der Riot-Web-API, dort Item-/Skill-
    // Steps der LCU. Wie v5 der LCU-Caches: nur der reduzierte Frontend-
    // Vertrag, 200 Einträge Deckel gegen Plattenwuchs.
    r#"
    CREATE TABLE match_timelines_v5 (
        game_id   INTEGER PRIMARY KEY NOT NULL,
        timeline  TEXT    NOT NULL,
        cached_at INTEGER NOT NULL
    );
    CREATE INDEX idx_match_timelines_v5_cached_at
        ON match_timelines_v5 (cached_at DESC);
"#,
    // v8 — zuletzt vom lokalen LCU-Matchdetail beobachtetes Beschwoerer-Icon
    // je Teilnehmer. Fehlt das Feld in einer Quelle, bleibt es NULL.
    // Bestehende Historie wird nicht erfunden, sondern beim naechsten
    // lokalen Detail-Sync schrittweise angereichert.
    r#"
    ALTER TABLE match_participants ADD COLUMN profile_icon_id INTEGER;
"#,
    // v9 — Arena-Duos und Ergebnis bleiben getrennt von den 5v5-Team-IDs.
    // Alte Zeilen bleiben unbekannt; keine abgeleiteten Teams erfinden.
    r#"
    ALTER TABLE match_participants ADD COLUMN subteam_id INTEGER;
    ALTER TABLE match_participants ADD COLUMN placement INTEGER;
"#,
    // v10 — belegte Runen und eigene Arena-Identität offline erhalten.
    r#"
    ALTER TABLE matches ADD COLUMN participant_id INTEGER;
    ALTER TABLE matches ADD COLUMN subteam_id INTEGER;
    ALTER TABLE matches ADD COLUMN placement INTEGER;
    ALTER TABLE matches ADD COLUMN runes_json TEXT;
    ALTER TABLE match_participants ADD COLUMN runes_json TEXT;
"#,
    // v11 — L-27/T5.1: eigener Inhibitor-Schalter; bestehende Profile behalten
    // timers_v1 und overlayHold_v1.timers auch für Inhibitoren.
    INHIBITOR_SETTINGS_FROM_TIMERS_SQL,
];

#[derive(Default)]
pub struct Storage {
    connection: Mutex<Option<Connection>>,
    /// Permanenter Init-Fehler (Rechte, Disk, Schema zu neu). `None`, solange
    /// der Blocking-Task noch läuft oder erfolgreich war.
    init_error: Mutex<Option<String>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageChange {
    key: String,
    value: Option<String>,
    source_id: String,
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
        result
    }

    /// Die offene Verbindung für einen Leser/Schreiber außerhalb dieses Moduls
    /// zugänglich machen (`match_history`). Bewusst als Closure-Zugriff statt
    /// als Getter: so verlässt der `MutexGuard` nie dieses Modul und kann nicht
    /// versehentlich über ein `await` gehalten werden.
    ///
    /// `Err`, solange `initialize` nicht durch ist — die Initialisierung läuft
    /// beim Start in einem Blocking-Task, ein früher Aufruf ist also möglich
    /// und muss sauber scheitern statt zu blockieren.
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

    #[cfg(test)]
    pub(crate) fn initialize_in_memory(&self) -> Result<(), String> {
        self.install(Connection::open_in_memory().map_err(|e| e.to_string())?)
    }

    fn install(&self, mut connection: Connection) -> Result<(), String> {
        connection
            .execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;")
            .map_err(|e| e.to_string())?;
        run_migrations(&mut connection)?;
        *self.connection.lock_recover() = Some(connection);
        Ok(())
    }

    fn import_legacy(
        &self,
        legacy_entries: &BTreeMap<String, String>,
        legacy_read_succeeded: bool,
    ) -> Result<BTreeMap<String, String>, String> {
        let mut guard = self.connection.lock_recover();
        let connection = guard
            .as_mut()
            .ok_or("SQLite-Speicher ist nicht initialisiert")?;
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
        snapshot(connection)
    }

    /// Schreibt einen backend-eigenen Schlüssel und spiegelt ihn wie
    /// `storage_set` über `app-storage-changed` in alle `AppStorage`-Fenster.
    /// `Err` nur, wenn nicht gespeichert wurde: Nach dem Commit ist der Wert
    /// autoritativ, ein fehlgeschlagenes Spiegel-Event wird nur protokolliert.
    pub(crate) fn set_owned(&self, app: &AppHandle, key: &str, value: &str) -> Result<(), String> {
        let change = StorageChange {
            key: key.to_string(),
            value: Some(value.to_string()),
            source_id: "backend".to_string(),
        };
        self.set_and_notify(key, value, || {
            if let Err(error) = app.emit("app-storage-changed", change) {
                tracing::warn!("app-storage-changed für {key} nicht gesendet: {error}");
            }
            Ok(())
        })
    }

    #[cfg(test)]
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.set_and_notify(key, value, || Ok(()))
    }

    fn set_and_notify<F>(&self, key: &str, value: &str, notify: F) -> Result<(), String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        validate_entry(key, value)?;
        let mut guard = self.connection.lock_recover();
        let connection = guard
            .as_mut()
            .ok_or("SQLite-Speicher ist nicht initialisiert")?;
        connection
            .execute(
                "INSERT INTO app_state (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| e.to_string())?;
        // Das Event wird noch unter demselben Lock gesendet. So entspricht die
        // Event-Reihenfolge auch bei Writes aus mehreren Fenstern exakt der
        // SQLite-Commit-Reihenfolge.
        notify()
    }

    #[cfg(test)]
    fn remove(&self, key: &str) -> Result<(), String> {
        self.remove_and_notify(key, || Ok(()))
    }

    fn remove_and_notify<F>(&self, key: &str, notify: F) -> Result<(), String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        validate_key(key)?;
        let mut guard = self.connection.lock_recover();
        let connection = guard
            .as_mut()
            .ok_or("SQLite-Speicher ist nicht initialisiert")?;
        connection
            .execute("DELETE FROM app_state WHERE key = ?1", params![key])
            .map_err(|e| e.to_string())?;
        notify()
    }

    #[cfg(test)]
    fn values(&self) -> Result<BTreeMap<String, String>, String> {
        let guard = self.connection.lock_recover();
        snapshot(
            guard
                .as_ref()
                .ok_or("SQLite-Speicher ist nicht initialisiert")?,
        )
    }

    #[cfg(test)]
    fn schema_version(&self) -> Result<i64, String> {
        let guard = self.connection.lock_recover();
        guard
            .as_ref()
            .ok_or_else(|| "SQLite-Speicher ist nicht initialisiert".to_string())?
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| e.to_string())
    }

    pub fn is_initialized(&self) -> bool {
        self.connection.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn init_error(&self) -> Option<String> {
        self.init_error.lock_recover().clone()
    }

    /// Einen bereits validierten, auf den Frontend-Vertrag reduzierten
    /// Match-Timeline-Snapshot speichern. Der Cache ist bewusst klein und
    /// enthält höchstens die letzten 200 interaktiv geöffneten Spiele. `cached_at`
    /// ist ein monotoner Sequenzwert statt Wall-Clock: so bleibt die echte
    /// Zugriffsreihenfolge auch bei mehreren Klicks derselben Sekunde eindeutig.
    pub(crate) fn cache_match_timeline(
        &self,
        game_id: i64,
        timeline: &Value,
    ) -> Result<(), String> {
        let timeline = serde_json::to_string(timeline).map_err(|e| e.to_string())?;
        self.with_connection(|connection| {
            connection
                .execute(
                    "INSERT INTO match_timelines (game_id, timeline, cached_at)
                     VALUES (?1, ?2, COALESCE((SELECT MAX(cached_at) + 1 FROM match_timelines), 1))
                     ON CONFLICT(game_id) DO UPDATE SET
                         timeline = excluded.timeline,
                         cached_at = (SELECT COALESCE(MAX(cached_at), 0) + 1 FROM match_timelines)",
                    params![game_id, timeline],
                )
                .map_err(|e| e.to_string())?;
            connection
                .execute(
                    "DELETE FROM match_timelines
                     WHERE game_id NOT IN (
                         SELECT game_id FROM match_timelines
                         ORDER BY cached_at DESC, game_id DESC
                         LIMIT 200
                     )",
                    [],
                )
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// Den zuletzt erfolgreich gespeicherten Timeline-Snapshot laden. Ein
    /// unlesbarer Cache-Eintrag wird wie ein Miss behandelt.
    pub(crate) fn cached_match_timeline(&self, game_id: i64) -> Result<Option<Value>, String> {
        self.with_connection(|connection| {
            let timeline: Option<String> = connection
                .query_row(
                    "SELECT timeline FROM match_timelines WHERE game_id = ?1",
                    params![game_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            Ok(timeline.and_then(|value| serde_json::from_str(&value).ok()))
        })
    }

    /// V5-Timeline (Riot-Web-API) cachen — gleiche Disziplin wie die LCU-
    /// Timeline: nur der reduzierte Frontend-Vertrag, 200 Einträge Deckel.
    /// Pub für riot_api.
    pub fn cache_v5_timeline(&self, game_id: i64, timeline: &Value) -> Result<(), String> {
        let timeline = serde_json::to_string(timeline).map_err(|e| e.to_string())?;
        self.with_connection(|connection| {
            connection
                .execute(
                    "INSERT INTO match_timelines_v5 (game_id, timeline, cached_at)
                     VALUES (?1, ?2, COALESCE((SELECT MAX(cached_at) + 1 FROM match_timelines_v5), 1))
                     ON CONFLICT(game_id) DO UPDATE SET
                         timeline = excluded.timeline,
                         cached_at = (SELECT COALESCE(MAX(cached_at), 0) + 1 FROM match_timelines_v5)",
                    params![game_id, timeline],
                )
                .map_err(|e| e.to_string())?;
            connection
                .execute(
                    "DELETE FROM match_timelines_v5
                     WHERE game_id NOT IN (
                         SELECT game_id FROM match_timelines_v5
                         ORDER BY cached_at DESC, game_id DESC
                         LIMIT 200
                     )",
                    [],
                )
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// Settings-Import (Phase 5): validierte Paare in EINER Transaktion
    /// schreiben. `replace` leert die Tabelle vorher — sonst werden nur die
    /// importierten Keys überschrieben. Geheimnisse (SECRET_STORAGE_KEYS)
    /// überleben auch `replace`: Der Export ist bewusst redigiert, ein
    /// Zurückspielen des eigenen Backups darf den lokal hinterlegten
    /// Riot-Key nicht still auslöschen. Gibt die Anzahl geschriebener Zeilen
    /// zurück. Kein Event: das Frontend lädt nach dem Import neu, damit alle
    /// Fenster geschlossen aus SQLite booten statt Zeile für Zeile zu mirroren.
    pub(crate) fn import_entries(
        &self,
        entries: &BTreeMap<String, String>,
        replace: bool,
    ) -> Result<usize, String> {
        let mut guard = self.connection.lock_recover();
        let connection = guard
            .as_mut()
            .ok_or("SQLite-Speicher ist nicht initialisiert")?;
        let transaction = connection.transaction().map_err(|e| e.to_string())?;
        // Lokale Geheimnisse VOR dem DELETE im SELBEN with_connection lesen —
        // ein roher DELETE FROM app_state würde sonst den Riot-Key entfernen,
        // den der (redigierte) Export gar nicht enthalten kann. Ist lokal kein
        // Key gesetzt, bleibt der Import unverändert Herr des Inhalts.
        let secrets: Vec<(String, String)> = if replace {
            let mut kept = Vec::new();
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
                    kept.push((key.to_string(), value));
                }
            }
            kept
        } else {
            Vec::new()
        };
        if replace {
            transaction
                .execute("DELETE FROM app_state", [])
                .map_err(|e| e.to_string())?;
        }
        // L-27/T5.1: Beim Merge den gespeicherten Inhibitor-Hold VOR dem Upsert
        // lesen; der Upsert ersetzt overlayHold_v1 sonst als ganzen String.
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
            let mut insert = transaction
                .prepare(
                    "INSERT INTO app_state (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                )
                .map_err(|e| e.to_string())?;
            for (key, value) in entries {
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
        // Geheimnisse NACH den Import-Inserts in derselben Transaktion
        // zurückschreiben: Commit-Atomicität bleibt erhalten (fehlerhaftes
        // Import => Rollback inkl. DELETE), und der lokale Key gewinnt auch
        // dann, wenn ein Import-Payload ihn dennoch mitbringt.
        if !secrets.is_empty() {
            let mut restore = transaction
                .prepare(
                    "INSERT INTO app_state (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                )
                .map_err(|e| e.to_string())?;
            for (key, value) in &secrets {
                restore
                    .execute(params![key, value])
                    .map_err(|e| e.to_string())?;
            }
        }
        derive_inhibitor_settings(&transaction)?;
        transaction.commit().map_err(|e| e.to_string())?;
        Ok(entries.len())
    }

    /// Gecachte V5-Timeline lesen; unlesbarer Eintrag = Miss.
    pub fn cached_v5_timeline(&self, game_id: i64) -> Result<Option<Value>, String> {
        self.with_connection(|connection| {
            let timeline: Option<String> = connection
                .query_row(
                    "SELECT timeline FROM match_timelines_v5 WHERE game_id = ?1",
                    params![game_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            Ok(timeline.and_then(|value| serde_json::from_str(&value).ok()))
        })
    }
}

fn run_migrations(connection: &mut Connection) -> Result<(), String> {
    let current: usize = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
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

/// Frisch migrierte In-Memory-DB für Tests anderer Module (`match_history`).
/// Läuft dieselben MIGRATIONS wie der Produktivpfad, damit die Tests gegen das
/// echte Schema prüfen und nicht gegen eine handgepflegte Kopie davon.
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

/// Ableitung fehlender Inhibitor-Einstellungen innerhalb der laufenden
/// Importtransaktion (Transaction derefs auf Connection): nach dem
/// Einspielen, vor Commit/Snapshot, damit kein Fenster einen Zwischenstand sieht.
fn derive_inhibitor_settings(connection: &Connection) -> Result<(), String> {
    connection
        .execute_batch(INHIBITOR_SETTINGS_FROM_TIMERS_SQL)
        .map_err(|e| e.to_string())
}

/// Merge-Import: Ein importiertes overlayHold_v1 ohne "inhibitors" (Vor-T5.1-
/// Export) übernimmt den bereits gespeicherten Inhibitor-Hold, statt ihn per
/// Upsert zu verlieren. Ein mitimportierter Inhibitor-Hold gewinnt; ist eine
/// Seite kein JSON-Objekt, bleibt der importierte Wert unverändert.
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

/// Export-Snapshot ohne Geheimnisse: derselbe Pfad, den export_settings geht.
/// Eigene Funktion statt Inline-Filter im Command, damit der Redaktions-
/// Contract am echten Pfad getestet werden kann — nicht an einer Kopie der
/// Filterlogik, die still auseinanderlaufen würde.
fn redacted_snapshot(connection: &Connection) -> Result<BTreeMap<String, String>, String> {
    let mut keys = snapshot(connection)?;
    for key in SECRET_STORAGE_KEYS {
        keys.remove(key);
    }
    Ok(keys)
}

#[tauri::command]
pub async fn storage_initialize(
    state: State<'_, Storage>,
    legacy_entries: BTreeMap<String, String>,
    legacy_read_succeeded: bool,
) -> Result<BTreeMap<String, String>, String> {
    // Wait for Storage initialization (moved to background thread in main.rs)
    // Some antivirus software can block SQLite file creation for several seconds,
    // so we wait up to 60 seconds (1200 * 50ms).
    for i in 0..1200 {
        if state.is_initialized() {
            break;
        }
        if let Some(err) = state.init_error() {
            return Err(err);
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if i == 1199 {
            return Err(
                "SQLite-Speicher Time-out (wurde nach 60s nicht initialisiert)".to_string(),
            );
        }
    }
    state.import_legacy(&legacy_entries, legacy_read_succeeded)
}

#[tauri::command]
pub fn storage_set(
    app: AppHandle,
    state: State<Storage>,
    key: String,
    value: String,
    source_id: String,
) -> Result<(), String> {
    let change = StorageChange {
        key: key.clone(),
        value: Some(value.clone()),
        source_id,
    };
    state.set_and_notify(&key, &value, move || {
        app.emit("app-storage-changed", change)
            .map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn storage_remove(
    app: AppHandle,
    state: State<Storage>,
    key: String,
    source_id: String,
) -> Result<(), String> {
    let change = StorageChange {
        key: key.clone(),
        value: None,
        source_id,
    };
    state.remove_and_notify(&key, move || {
        app.emit("app-storage-changed", change)
            .map_err(|e| e.to_string())
    })
}

/// Aktuelles Austauschformat des Settings-Exports. Unbekannte Versionen
/// werden beim Import abgelehnt statt still fehlinterpretiert.
const EXPORT_VERSION: i64 = 1;

/// Keys, die NIEMALS in einen Settings-Export dürfen. Der Export ist eine
/// teilbare Backup-Datei (ui/main.js lädt sie als lolcompanion-settings-*.json
/// herunter) — die persönlichen API-Keys (Riot, Parse.bot) bleiben
/// ausschließlich in der lokalen SQLite und werden auch von
/// import_entries(mode=replace) bewusst geschützt (siehe dort).
// Auch ein Key aus einer älteren Installation darf nach dem Provider-Cutover
// niemals in ein teilbares Backup gelangen; kein aktiver Parse.bot-Code bleibt.
const SECRET_STORAGE_KEYS: [&str; 2] = ["riotApiKey_v1", "parsebotApiKey_v1"];

/// Tauri-Command: alle Settings (die `app_state`-Tabelle) als JSON-Text
/// exportieren — mit Ausnahme der Geheimnisse (SECRET_STORAGE_KEYS): Der
/// Export ist ein teilbares Backup, der Riot-Key liegt bewusst nur lokal.
/// `app_state` IST der Backing-Store jedes AppStorage-Keys — es gibt keine
/// zweite Settings-Silo. Match-/Rang-Tabellen bleiben bewusst außen vor:
/// das sind Daten, keine Einstellungen.
#[tauri::command]
pub fn export_settings(state: State<Storage>) -> Result<String, String> {
    let keys = state.with_connection(redacted_snapshot)?;
    let payload = serde_json::json!({
        "version": EXPORT_VERSION,
        "exportedAt": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        "keys": keys,
    });
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

/// Reiner Parser des Export-Formats: prüft Version und Key-Objekt und gibt
/// die validierten Paare zurück. Kein I/O — separat testbar.
fn parse_settings_export(json_str: &str) -> Result<BTreeMap<String, String>, String> {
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
        // Nur Strings: AppStorage speichert ausschließlich Strings (JSON-Werte
        // liegen bereits serialisiert vor). Andere Typen sind kein Wertverlust,
        // sondern ein Formatfehler — melden statt still konvertieren.
        let value = value
            .as_str()
            .ok_or_else(|| format!("Import: Wert für '{key}' ist kein String"))?;
        validate_entry(key, value)?;
        out.insert(key.clone(), value.to_string());
    }
    Ok(out)
}

/// Tauri-Command: Settings aus einem Export-JSON zurückspielen.
/// `mode`: "merge" (nur importierte Keys überschreiben) | "replace"
/// (Tabelle leeren, dann importieren) — beides in EINER Transaktion.
/// Laufende Fenster bleiben unverändert; der nächste App-Start liest die neuen Werte.
#[tauri::command]
pub fn import_settings(
    state: State<Storage>,
    json_str: String,
    mode: String,
) -> Result<Value, String> {
    let entries = parse_settings_export(&json_str)?;
    let replace = match mode.as_str() {
        "replace" => true,
        "merge" => false,
        other => return Err(format!("Import: unbekannter Modus '{other}'")),
    };
    let imported = state.import_entries(&entries, replace)?;
    Ok(serde_json::json!({ "imported": imported, "mode": mode }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_storage() -> Storage {
        let storage = Storage::default();
        storage.initialize_in_memory().unwrap();
        storage
    }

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
    }

    #[test]
    fn initializes_schema_and_round_trips_values() {
        let storage = memory_storage();
        // Gegen MIGRATIONS.len() prüfen, nicht gegen eine feste Zahl: sonst
        // bricht der Test bei jeder neuen Migration, obwohl er die Migration
        // gar nicht prüft (hier interessiert nur, dass alle durchgelaufen sind).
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
        let value = serde_json::to_value(StorageChange {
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
            let guard = storage.connection.lock().unwrap();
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
    fn v8_profile_icon_migration_preserves_existing_participants() {
        let mut connection = Connection::open_in_memory().unwrap();
        for (index, migration) in MIGRATIONS.iter().take(7).enumerate() {
            connection.execute_batch(migration).unwrap();
            connection
                .execute_batch(&format!("PRAGMA user_version = {};", index + 1))
                .unwrap();
        }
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
    fn reopening_current_schema_file_is_accepted() {
        // Eine zuvor angelegte Datei wird beim erneuten Öffnen akzeptiert und
        // bleibt auf der aktuell unterstuetzten Version (bei neueren Migrations
        // wird sie nachgezogen). Der Sollwert wird aus MIGRATIONS abgeleitet,
        // damit der Test beim Anhaengen einer neuen Migration nicht kippt.
        let path = std::env::temp_dir().join("lolcompanion-schema-reopen.sqlite3");
        let _ = std::fs::remove_file(&path);
        {
            let storage = Storage::default();
            storage.initialize(&path).unwrap();
            assert_eq!(storage.schema_version().unwrap(), MIGRATIONS.len() as i64);
        }
        let storage = Storage::default();
        storage.initialize(&path).unwrap();
        assert_eq!(storage.schema_version().unwrap(), MIGRATIONS.len() as i64);
        let _ = std::fs::remove_file(&path);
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

    // ---- Settings-Export/Import (Phase 5) --------------------------------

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

        // merge: bestehender Fremd-Key überlebt, importierter wird überschrieben.
        assert_eq!(storage.import_entries(&incoming, false).unwrap(), 1);
        let after_merge = storage.values().unwrap();
        assert_eq!(after_merge.get("uiTheme_v1"), Some(&"minimal".to_string()));
        assert_eq!(
            after_merge.get("recProvider_v1"),
            Some(&"blitz".to_string())
        );

        // replace: alles außer den importierten Keys verschwindet.
        assert_eq!(storage.import_entries(&incoming, true).unwrap(), 1);
        let after_replace = storage.values().unwrap();
        assert_eq!(
            after_replace.get("uiTheme_v1"),
            Some(&"minimal".to_string())
        );
        assert!(!after_replace.contains_key("recProvider_v1"));
    }

    #[test]
    fn settings_import_rejects_bad_payloads() {
        // Kein JSON
        assert!(parse_settings_export("nope").is_err());
        // Falsche Version — nie still fehlinterpretieren.
        let wrong_version = serde_json::json!({ "version": 99, "keys": {} }).to_string();
        let err = parse_settings_export(&wrong_version).unwrap_err();
        assert!(err.contains("unbekannte Exportversion"), "{err}");
        // keys fehlt
        let no_keys = serde_json::json!({ "version": EXPORT_VERSION }).to_string();
        assert!(parse_settings_export(&no_keys).is_err());
        // Nicht-String-Wert ist ein Formatfehler, keine stille Konvertierung.
        let bad_value =
            serde_json::json!({ "version": EXPORT_VERSION, "keys": { "a": 5 } }).to_string();
        let err = parse_settings_export(&bad_value).unwrap_err();
        assert!(err.contains("kein String"), "{err}");
        // Übergroße Werte fallen durch dieselbe Validierung wie storage_set.
        let huge = "x".repeat(MAX_VALUE_BYTES + 1);
        let too_big =
            serde_json::json!({ "version": EXPORT_VERSION, "keys": { "a": huge } }).to_string();
        assert!(parse_settings_export(&too_big).is_err());
    }

    // ---- Riot-Key-Redaktion (Wave 2) --------------------------------------

    #[test]
    fn settings_export_redacts_the_riot_key() {
        let storage = memory_storage();
        storage.set("riotApiKey_v1", "RGAPI-x").unwrap();
        storage.set("parsebotApiKey_v1", "pmx_x").unwrap();
        storage.set("uiTheme_v1", "oled").unwrap();

        // Der Export-Pfad (redacted_snapshot) darf keinen Key enthalten —
        // persönliche API-Keys gehören nie in die teilbare Backup-Datei.
        let keys = storage.with_connection(redacted_snapshot).unwrap();
        assert!(!keys.contains_key("riotApiKey_v1"));
        assert!(!keys.contains_key("parsebotApiKey_v1"));
        assert_eq!(keys.get("uiTheme_v1"), Some(&"oled".to_string()));

        // Unredigiert bleiben die Keys in SQLite: der Export löscht nichts, er
        // verschweigt nur.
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

        // Redigierter Export enthält die Keys nicht; replace würde sie ohne
        // Schutz still auslöschen.
        let mut incoming = BTreeMap::new();
        incoming.insert("uiLang_v1".to_string(), "en".to_string());
        assert_eq!(storage.import_entries(&incoming, true).unwrap(), 1);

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

        // merge überschreibt nur die importierten Keys — der Riot-Key liegt
        // nicht im Payload und bleibt unangetastet.
        let mut incoming = BTreeMap::new();
        incoming.insert("uiTheme_v1".to_string(), "oled".to_string());
        assert_eq!(storage.import_entries(&incoming, false).unwrap(), 1);

        let after = storage.values().unwrap();
        assert_eq!(after.get("riotApiKey_v1"), Some(&"RGAPI-local".to_string()));
        assert_eq!(after.get("uiTheme_v1"), Some(&"oled".to_string()));
    }

    // --- L-27/T5.1: Inhibitor-Einstellungen aus den Timer-Einstellungen ---

    /// Datenbank auf dem Stand vor v11 (alle Migrationen außer der letzten),
    /// mit den übergebenen Zeilen; danach läuft nur v11 darüber.
    fn values_after_v11(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut connection = Connection::open_in_memory().unwrap();
        for (index, migration) in MIGRATIONS.iter().take(10).enumerate() {
            connection.execute_batch(migration).unwrap();
            connection
                .execute_batch(&format!("PRAGMA user_version = {};", index + 1))
                .unwrap();
        }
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
        // Der bestehende Hold gewinnt (DO NOTHING) und trägt weiter sein eigenes Feld.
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
        assert_eq!(storage.import_entries(&pre_t51_payload(), true).unwrap(), 2);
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
            storage.import_entries(&pre_t51_payload(), false).unwrap(),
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

        // Bringt der Payload selbst Inhibitor-Werte mit, gewinnen die importierten.
        let own = BTreeMap::from([
            ("inhibitors_v1".to_string(), "0".to_string()),
            (
                "overlayHold_v1".to_string(),
                r#"{"timers":{"mode":"always","key":"Tab"},"inhibitors":{"mode":"always","key":"Tab"}}"#
                    .to_string(),
            ),
        ]);
        assert_eq!(storage.import_entries(&own, false).unwrap(), 2);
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
        assert_eq!(storage.import_entries(&pre_t51_payload(), true).unwrap(), 2);
        let values = storage.values().unwrap();
        assert_eq!(values.get("inhibitors_v1"), Some(&"0".to_string()));
        assert_eq!(
            json_value(&values, "overlayHold_v1")["inhibitors"],
            serde_json::json!({"mode": "always", "key": "Tab"})
        );
    }

    #[test]
    fn merge_import_writes_non_json_hold_unchanged() {
        // Importierter Wert ist kein JSON: bleibt wie importiert.
        let storage = storage_with_own_inhibitor_settings();
        let garbage = BTreeMap::from([("overlayHold_v1".to_string(), "garbage".to_string())]);
        storage.import_entries(&garbage, false).unwrap();
        assert_eq!(
            storage.values().unwrap().get("overlayHold_v1"),
            Some(&"garbage".to_string())
        );

        // Gespeicherter Wert ist kein JSON: importierter Wert bleibt unverändert.
        let storage = memory_storage();
        storage.set("overlayHold_v1", "garbage").unwrap();
        let imported = r#"{"timers":{"mode":"always","key":"Tab"}}"#;
        let payload = BTreeMap::from([("overlayHold_v1".to_string(), imported.to_string())]);
        storage.import_entries(&payload, false).unwrap();
        let values = storage.values().unwrap();
        let hold = json_value(&values, "overlayHold_v1");
        assert_eq!(
            hold["timers"],
            serde_json::json!({"mode": "always", "key": "Tab"})
        );
        // Kein gespeicherter Inhibitor-Hold zum Übernehmen: Ableitung aus dem Timer-Hold.
        assert_eq!(hold["inhibitors"], hold["timers"]);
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
                .import_entries(&BTreeMap::new(), true)
                .unwrap(),
            0
        );
        let values = replace_target.values().unwrap();
        assert!(!values.contains_key("inhibitors_v1"));
        assert!(!values.contains_key("overlayHold_v1"));
    }
}
