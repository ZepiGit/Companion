//! Oracle for the desktop shell's pure rules (ticket 62).
//!
//! The window, the tray and the registry write need Windows. What they decide
//! does not: which URL the webview may open, where the files land, what a
//! second start is, what closing does, and the exact string the Run key gets.

use companion_app::desktop::{
    close_action, data_root, is_show_request, navigation_allowed, registry_value, second_start,
    tray_action, webview_data_dir, AutostartChange, CloseAction, InstanceRole, TrayAction,
    APP_SCHEME, MENU_QUIT, MENU_SHOW, MINIMIZE_TRAY_ON, RUN_KEY_NAME, SHOW_MESSAGE,
};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn lock_env() -> MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "companion-app-{name}-{}-{}",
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
fn only_the_app_origin_may_navigate() {
    assert!(navigation_allowed("dioxus://index.html"));
    assert!(navigation_allowed(&format!(
        "{APP_SCHEME}assets/brand-mark.svg"
    )));
    // A release page, and any other http(s) URL, stays out of the webview.
    assert!(!navigation_allowed(
        "https://github.com/ZepiGit/Companion/releases/tag/v0.2.0"
    ));
    assert!(!navigation_allowed("http://127.0.0.1:5174/"));
    assert!(!navigation_allowed(""));
}

#[test]
fn companion_data_dir_is_the_data_root_and_holds_the_webview_profile() {
    let _env = lock_env();
    let root = temp_root("desktop-paths");
    std::env::set_var("COMPANION_DATA_DIR", &root);

    let data = data_root().expect("Datenverzeichnis");
    let webview = webview_data_dir().expect("WebView2-Verzeichnis");

    assert_eq!(data, root, "Daten liegen direkt unter COMPANION_DATA_DIR");
    assert_eq!(webview, root.join("webview2"));
    assert!(webview.is_dir(), "das Profilverzeichnis wird angelegt");

    std::env::remove_var("COMPANION_DATA_DIR");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn closing_quits_unless_the_tray_switch_is_exactly_on() {
    assert_eq!(close_action(None), CloseAction::Quit);
    assert_eq!(close_action(Some("0")), CloseAction::Quit);
    assert_eq!(close_action(Some("")), CloseAction::Quit);
    assert_eq!(close_action(Some("true")), CloseAction::Quit);
    assert_eq!(close_action(Some(MINIMIZE_TRAY_ON)), CloseAction::Hide);
}

#[test]
fn the_autostart_value_is_the_executable_path_as_one_string() {
    assert_eq!(RUN_KEY_NAME, "LoL Companion");
    let plain = Path::new(r"C:\Companion\lol-companion-next.exe");
    assert_eq!(
        registry_value(true, plain).as_deref(),
        Some(r"C:\Companion\lol-companion-next.exe")
    );
    // A space would split the Run key's command line, so the path is quoted.
    let spaced = Path::new(r"C:\Program Files\LoL Companion\lol-companion-next.exe");
    assert_eq!(
        registry_value(true, spaced).as_deref(),
        Some(r#""C:\Program Files\LoL Companion\lol-companion-next.exe""#)
    );
    // Off writes nothing. The caller removes the name instead.
    assert_eq!(registry_value(false, plain), None);
}

#[test]
fn a_second_start_is_the_process_that_did_not_create_the_mutex() {
    assert_eq!(second_start(true), InstanceRole::Primary);
    assert_eq!(second_start(false), InstanceRole::Secondary);
    assert!(is_show_request(SHOW_MESSAGE.as_bytes()));
    assert!(is_show_request(b"show\n"));
    assert!(!is_show_request(b"quit"));
    assert!(!is_show_request(b"show-extra"));
}

#[test]
fn the_tray_menu_only_shows_and_quits() {
    assert_eq!(tray_action(MENU_SHOW), Some(TrayAction::Show));
    assert_eq!(tray_action(MENU_QUIT), Some(TrayAction::Quit));
    assert_eq!(tray_action("other"), None);
}

#[test]
fn turning_the_switch_on_sets_the_run_key_and_off_removes_it() {
    assert_eq!(
        companion_app::desktop::change_for(Some("1")),
        AutostartChange::Set
    );
    assert_eq!(
        companion_app::desktop::change_for(Some("0")),
        AutostartChange::Remove
    );
    assert_eq!(
        companion_app::desktop::change_for(None),
        AutostartChange::Remove
    );
}
