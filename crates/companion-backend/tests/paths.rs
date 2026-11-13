//! Oracle for the path helpers (ticket 40, second review round adds the
//! Windows defaults).
//!
//! - With `COMPANION_DATA_DIR` set, both directories must live under that
//!   root, so tests and smoke runs can keep every persisted file in one place.
//! - Without the override, Windows must get exactly the previous Tauri
//!   locations (`%APPDATA%` and `%LOCALAPPDATA%\<id>\logs`, derived from the
//!   environment, which the test overrides).

use companion_backend::paths::{data_dir, log_dir};
use std::sync::{Mutex, MutexGuard};

/// The environment is process-global. Both tests in this binary serialize on
/// this lock so they cannot undo each other's setup.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn lock_env() -> MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "companion-backend-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&root);
    root
}

#[test]
fn companion_data_dir_override_places_every_file_below_the_root() {
    let _env = lock_env();
    let root = temp_root("paths");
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

/// Windows-only: without the override, the directories must match the
/// locations Tauri derived before the move (`app_config_dir` /
/// `app_log_dir` for the bundle identifier), read from the environment the
/// test overrides.
#[test]
#[cfg(windows)]
fn windows_defaults_match_the_previous_tauri_locations() {
    let _env = lock_env();
    let saved_appdata = std::env::var("APPDATA").ok();
    let saved_local = std::env::var("LOCALAPPDATA").ok();
    // The override would mask the defaults under test.
    std::env::remove_var("COMPANION_DATA_DIR");
    let base = temp_root("paths-win");
    let roaming = base.join("roaming");
    let local = base.join("local");
    std::env::set_var("APPDATA", &roaming);
    std::env::set_var("LOCALAPPDATA", &local);

    assert_eq!(
        data_dir().unwrap(),
        roaming.join("dev.miche.lolcompanion"),
        "Daten liegen unter %APPDATA%\\dev.miche.lolcompanion"
    );
    assert_eq!(
        log_dir().unwrap(),
        local.join("dev.miche.lolcompanion").join("logs"),
        "Logs liegen unter %LOCALAPPDATA%\\dev.miche.lolcompanion\\logs"
    );
    // Both directories were created on demand, like the Tauri callers.
    assert!(roaming.join("dev.miche.lolcompanion").is_dir());
    assert!(local.join("dev.miche.lolcompanion").join("logs").is_dir());

    match saved_appdata {
        Some(value) => std::env::set_var("APPDATA", value),
        None => std::env::remove_var("APPDATA"),
    }
    match saved_local {
        Some(value) => std::env::set_var("LOCALAPPDATA", value),
        None => std::env::remove_var("LOCALAPPDATA"),
    }
    let _ = std::fs::remove_dir_all(&base);
}
