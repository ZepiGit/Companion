//! Oracle for the path helpers (ticket 40).
//!
//! With `COMPANION_DATA_DIR` set, both directories must live under that root,
//! so tests and smoke runs can keep every persisted file in one place.

use companion_backend::paths::{data_dir, log_dir};

#[test]
fn companion_data_dir_override_places_every_file_below_the_root() {
    let root = std::env::temp_dir().join(format!(
        "companion-backend-paths-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::env::set_var("COMPANION_DATA_DIR", &root);
    let data = data_dir().expect("Datenverzeichnis");
    let logs = log_dir().expect("Log-Verzeichnis");

    // One file of each kind the app persists; both must land below the root.
    let settings = data.join("settings.json");
    std::fs::write(&settings, b"{}").unwrap();
    let log = logs.join("companion.log");
    std::fs::write(&log, b"line").unwrap();

    assert_eq!(
        data, root,
        "Daten liegen direkt unter dem Wurzelverzeichnis"
    );
    assert_eq!(logs, root.join("logs"), "Logs liegen in <Wurzel>/logs");
    assert!(settings.starts_with(&root), "settings.json liegt darunter");
    assert!(log.starts_with(&root), "companion.log liegt darunter");

    std::env::remove_var("COMPANION_DATA_DIR");
    let _ = std::fs::remove_dir_all(&root);
}
