//! Oracles for the storage core (ticket 40, second review round).
//!
//! - A fresh database runs every shipped migration and lands on schema
//!   version 11. The expected number is pinned on purpose: ticket 07
//!   (rusqlite 0.39) reuses this test as its oracle, and a changed version
//!   must be a visible decision, not a side effect of the migration list.
//! - Backend-owned and command writes mirror `app-storage-changed` through
//!   ONE ordered path (the event bus), so receivers see the commit order.

use companion_backend::events::EventBus;
use companion_backend::storage::Storage;
use companion_ipc::EventName;
use serde_json::Value;

fn temp_db(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "companion-backend-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_file(&path);
    path
}

#[test]
fn fresh_database_pins_the_shipped_schema_version() {
    let path = temp_db("schema");
    let storage = Storage::default();
    storage
        .initialize(&path)
        .expect("frische Datenbank anlegen");
    let version: i64 = storage
        .with_connection(|connection| {
            connection
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .map_err(|error| error.to_string())
        })
        .expect("Schema-Version lesen");
    assert_eq!(
        version, 11,
        "eine frisch migrierte Datenbank hat Schema-Version 11"
    );
    let _ = std::fs::remove_file(&path);
}

/// The review's ordering case: a backend-owned write (A) and a command write
/// (B) touch the same key. Both leave through the bus, in commit order — a
/// receiver therefore never sees A behind B while SQLite holds B.
#[test]
fn backend_and_command_writes_mirror_in_commit_order_through_one_path() {
    let path = temp_db("order");
    let bus = EventBus::new();
    let mut rx = bus.subscribe();
    let storage = Storage::default();
    storage.initialize(&path).expect("Datenbank anlegen");

    storage.set_owned(&bus, "uiTheme_v1", "oled").unwrap();
    storage
        .set_and_publish(&bus, "uiTheme_v1", "minimal", "main")
        .unwrap();
    storage.set_owned(&bus, "uiLang_v1", "de").unwrap();
    storage
        .remove_and_publish(&bus, "uiLang_v1", "backend")
        .unwrap();

    let changes: Vec<(String, Option<String>, String)> = (0..4)
        .map(|_| {
            let event = rx.try_recv().expect("Event auf dem Bus");
            assert_eq!(event.name, EventName::AppStorageChanged);
            let change: Value = serde_json::from_str(event.payload.get()).unwrap();
            (
                change["key"].as_str().unwrap().to_owned(),
                change["value"].as_str().map(str::to_owned),
                change["sourceId"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        changes,
        vec![
            (
                "uiTheme_v1".to_owned(),
                Some("oled".to_owned()),
                "backend".to_owned()
            ),
            (
                "uiTheme_v1".to_owned(),
                Some("minimal".to_owned()),
                "main".to_owned()
            ),
            (
                "uiLang_v1".to_owned(),
                Some("de".to_owned()),
                "backend".to_owned()
            ),
            ("uiLang_v1".to_owned(), None, "backend".to_owned()),
        ]
    );
    assert!(rx.try_recv().is_err(), "kein weiteres Event auf dem Bus");

    // The last event matches the last committed value: the mirror never lags
    // behind SQLite, which is what the ordering invariant protects.
    let final_value: String = storage
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT value FROM app_state WHERE key = 'uiTheme_v1'",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())
        })
        .unwrap();
    assert_eq!(final_value, "minimal");
    let _ = std::fs::remove_file(&path);
}
