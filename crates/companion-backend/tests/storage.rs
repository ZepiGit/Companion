//! Oracle for the schema version of a fresh database (ticket 40).
//!
//! A fresh database runs every shipped migration and lands on schema version
//! 11. The expected number is pinned on purpose: ticket 07 (rusqlite 0.39)
//! reuses this test as its oracle, and a changed version must be a visible
//! decision, not a side effect of the migration list.

use companion_backend::storage::Storage;

#[test]
fn fresh_database_pins_the_shipped_schema_version() {
    let path = std::env::temp_dir().join(format!(
        "companion-backend-schema-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_file(&path);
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
