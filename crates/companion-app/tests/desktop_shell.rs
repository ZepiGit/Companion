//! Oracle for the desktop shell's pure rules (ticket 62).
//!
//! The window, the tray and the registry write need Windows. What they decide
//! does not: which URL the webview may open, where the files land, what a
//! second start is, what closing does, and the exact string the Run key gets.

#[path = "../../companion-backend/tests/common/env_lock.rs"]
mod env_lock;

use companion_app::desktop::{
    instance_names, is_show_request, navigation_allowed, overlay_process_wanted,
    pipe_missing_or_busy, registry_value, respawn_pause, restore_steps, retry_show,
    stored_after_click, tray_action, webview_data_dir, win32_error_code, win32_io_error, ShowStep,
    TrayAction, APP_ORIGIN, MENU_QUIT, MENU_SHOW, RUN_KEY_NAME, SHOW_MESSAGE,
};
use companion_app::settings::app;
use companion_core::prefs::{keys, PrefStore};
use env_lock::{lock_env, temp_root};
use std::path::Path;
use std::time::Duration;

#[test]
fn only_an_explicit_environment_off_disables_the_overlay_process() {
    for value in [
        None,
        Some(""),
        Some("native"),
        Some("webview"),
        Some("other"),
    ] {
        assert!(overlay_process_wanted(value), "environment: {value:?}");
    }
    for value in [Some("off"), Some(" OFF ")] {
        assert!(!overlay_process_wanted(value), "environment: {value:?}");
    }
}

#[test]
fn overlay_child_restarts_use_the_existing_one_two_five_second_ladder() {
    let mut deaths = 0;
    let mut quick_deaths = 0;
    for seconds in [1, 2, 5, 5, 5, 5] {
        assert_eq!(
            respawn_pause(
                &mut deaths,
                &mut quick_deaths,
                Duration::from_secs(10),
                false
            ),
            Some(Duration::from_secs(seconds))
        );
    }
}

#[test]
fn a_minute_lived_overlay_child_resets_both_crash_counters() {
    let mut deaths = 0;
    let mut quick_deaths = 0;
    for _ in 0..4 {
        assert!(respawn_pause(&mut deaths, &mut quick_deaths, Duration::ZERO, false).is_some());
    }
    assert_eq!(
        respawn_pause(
            &mut deaths,
            &mut quick_deaths,
            Duration::from_secs(60),
            false
        ),
        Some(Duration::from_secs(1))
    );
    assert_eq!(deaths, 1);
    assert_eq!(quick_deaths, 0);
    assert_eq!(
        respawn_pause(&mut deaths, &mut quick_deaths, Duration::ZERO, false),
        Some(Duration::from_secs(2))
    );
}

#[test]
fn five_consecutive_quick_overlay_deaths_stop_restarts() {
    let mut deaths = 0;
    let mut quick_deaths = 0;
    let lived = Duration::from_millis(9_999);
    for seconds in [1, 2, 5, 5] {
        assert_eq!(
            respawn_pause(&mut deaths, &mut quick_deaths, lived, false),
            Some(Duration::from_secs(seconds))
        );
    }
    assert_eq!(
        respawn_pause(&mut deaths, &mut quick_deaths, lived, false),
        None
    );
}

#[test]
fn a_ten_second_lifetime_breaks_the_quick_death_streak_without_resetting_backoff() {
    let mut deaths = 0;
    let mut quick_deaths = 0;
    for _ in 0..4 {
        assert!(respawn_pause(&mut deaths, &mut quick_deaths, Duration::ZERO, false).is_some());
    }
    assert_eq!(
        respawn_pause(
            &mut deaths,
            &mut quick_deaths,
            Duration::from_secs(10),
            false
        ),
        Some(Duration::from_secs(5))
    );
    for _ in 0..4 {
        assert_eq!(
            respawn_pause(&mut deaths, &mut quick_deaths, Duration::ZERO, false),
            Some(Duration::from_secs(5))
        );
    }
    assert_eq!(
        respawn_pause(&mut deaths, &mut quick_deaths, Duration::ZERO, false),
        None
    );
}

#[test]
fn a_lifetime_shorter_than_a_minute_does_not_reset_overlay_backoff() {
    let mut deaths = 0;
    let mut quick_deaths = 0;
    assert_eq!(
        respawn_pause(&mut deaths, &mut quick_deaths, Duration::ZERO, false),
        Some(Duration::from_secs(1))
    );
    assert_eq!(
        respawn_pause(
            &mut deaths,
            &mut quick_deaths,
            Duration::from_millis(59_999),
            false,
        ),
        Some(Duration::from_secs(2))
    );
}

#[test]
fn shutdown_blocks_overlay_restarts_without_advancing_crash_counters() {
    for lived in [
        Duration::ZERO,
        Duration::from_secs(10),
        Duration::from_secs(60),
    ] {
        for (mut deaths, mut quick_deaths) in [(0, 0), (3, 2), (4, 4)] {
            let before = (deaths, quick_deaths);
            assert_eq!(
                respawn_pause(&mut deaths, &mut quick_deaths, lived, true),
                None
            );
            assert_eq!((deaths, quick_deaths), before);
        }
    }
}

#[test]
fn only_the_app_origin_may_navigate() {
    assert_eq!(APP_ORIGIN, "dioxus://");
    assert!(navigation_allowed("dioxus://index.html"));
    assert!(navigation_allowed(&format!(
        "{APP_ORIGIN}assets/brand-mark.svg"
    )));
    // Dioxus's own wrapper refuses these prefixes before this handler runs
    // (`dioxus-desktop-0.7.10/src/webview.rs`); the rule keeps them refused
    // as the second net for any caller that reaches it directly.
    assert!(!navigation_allowed("http://dioxus.invalid/index.html"));
    assert!(!navigation_allowed(
        "https://dioxus.example/assets/brand-mark.svg"
    ));
    // A release page, and any other http(s) URL, stays out of the webview.
    assert!(!navigation_allowed(
        "https://github.com/ZepiGit/Companion/releases/tag/v0.2.0"
    ));
    assert!(!navigation_allowed("http://127.0.0.1:5174/"));
    assert!(!navigation_allowed("mailto:dev@example.com"));
    // The shell's scheme with a host the shell does not serve.
    assert!(!navigation_allowed("dioxus://evil.example/x"));
    assert!(!navigation_allowed("dioxus://evil.example"));
    assert!(!navigation_allowed("dioxus://user@evil.example/x"));
    assert!(!navigation_allowed(""));
}

#[test]
fn the_webview_profile_lives_under_the_data_root() {
    let _env = lock_env();
    let root = temp_root("desktop-paths");
    std::env::set_var("COMPANION_DATA_DIR", &root);

    let webview = webview_data_dir().expect("WebView2-Verzeichnis");

    assert_eq!(webview, root.join("webview2"));
    assert!(webview.is_dir(), "das Profilverzeichnis wird angelegt");

    std::env::remove_var("COMPANION_DATA_DIR");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_webview_path_that_is_a_file_is_a_start_error() {
    let _env = lock_env();
    let root = temp_root("desktop-webview-file");
    std::fs::create_dir_all(&root).expect("root");
    let blocked = root.join("webview2");
    std::fs::write(&blocked, b"not a directory").expect("file");
    std::env::set_var("COMPANION_DATA_DIR", &root);

    let error = webview_data_dir().expect_err("a file is not a profile directory");
    assert!(
        error.contains("webview2"),
        "the error names the path, got {error}"
    );

    std::env::remove_var("COMPANION_DATA_DIR");
    let _ = std::fs::remove_dir_all(&root);
}

/// The close rule both close paths read: `minimizeTray_v1` through
/// `get_bool(..).unwrap_or(false)`, so only the stored `"1"` hides.
#[test]
fn closing_quits_unless_the_tray_switch_is_exactly_on() {
    let hides = |stored: Option<&'static str>| {
        let entries = stored
            .map(|value| vec![(keys::MINIMIZE_TRAY_V1, value)])
            .unwrap_or_default();
        PrefStore::with_snapshot("main", entries)
            .get_bool(keys::MINIMIZE_TRAY_V1)
            .unwrap_or(false)
    };
    assert!(!hides(None));
    assert!(!hides(Some("0")));
    assert!(!hides(Some("")));
    assert!(!hides(Some("true")));
    assert!(hides(Some("1")));
}

#[test]
fn the_autostart_value_is_the_executable_path_as_one_string() {
    assert_eq!(RUN_KEY_NAME, "LoL Companion");
    let plain = Path::new(r"C:\Companion\lol-companion-next.exe");
    assert_eq!(
        registry_value(plain),
        r"C:\Companion\lol-companion-next.exe"
    );
    // A space would split the Run key's command line, so the path is quoted.
    let spaced = Path::new(r"C:\Program Files\LoL Companion\lol-companion-next.exe");
    assert_eq!(
        registry_value(spaced),
        r#""C:\Program Files\LoL Companion\lol-companion-next.exe""#
    );
}

/// NTFS names may hold an unpaired surrogate. The Run key must get exactly
/// those UTF-16 units, not U+FFFD, or Windows starts another path at logon.
#[cfg(windows)]
#[test]
fn the_autostart_value_keeps_a_path_that_is_not_unicode() {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let units: Vec<u16> = r"C:\Lo Dir\"
        .encode_utf16()
        .chain([0xD800])
        .chain(r"\lol-companion-next.exe".encode_utf16())
        .collect();
    let path = OsString::from_wide(&units);
    let mut expected = vec![u16::from(b'"')];
    expected.extend_from_slice(&units);
    expected.push(u16::from(b'"'));
    assert_eq!(
        registry_value(Path::new(&path))
            .encode_wide()
            .collect::<Vec<u16>>(),
        expected
    );
}

#[test]
fn the_show_request_is_the_fixed_pipe_message() {
    assert!(is_show_request(SHOW_MESSAGE.as_bytes()));
    assert!(is_show_request(b"show\n"));
    assert!(!is_show_request(b"quit"));
    assert!(!is_show_request(b"show-extra"));
}

#[test]
fn a_data_dir_override_is_its_own_instance() {
    let shipped = (
        r"Local\LoLCompanion.SingleInstance".to_owned(),
        r"\\.\pipe\LoLCompanion.Show".to_owned(),
    );
    assert_eq!(
        instance_names(None),
        shipped,
        "a normal start keeps the shipped names"
    );
    assert_eq!(
        instance_names(Some("")),
        shipped,
        "an empty override is no override"
    );
    let (mutex, pipe) = instance_names(Some(r"C:\perf\a"));
    assert!(mutex.starts_with(&format!("{}.", shipped.0)), "{mutex}");
    assert!(pipe.starts_with(&format!("{}.", shipped.1)), "{pipe}");
    assert_eq!(
        instance_names(Some(r"C:\perf\a")),
        (mutex.clone(), pipe.clone()),
        "the same directory is the same instance"
    );
    let (other_mutex, other_pipe) = instance_names(Some(r"C:\perf\b"));
    assert_ne!(mutex, other_mutex, "another directory is another instance");
    assert_ne!(pipe, other_pipe);
}

#[test]
fn the_tray_menu_only_shows_and_quits() {
    assert_eq!(tray_action(MENU_SHOW), Some(TrayAction::Show));
    assert_eq!(tray_action(MENU_QUIT), Some(TrayAction::Quit));
    assert_eq!(tray_action("other"), None);
}

#[test]
fn a_failed_registry_write_keeps_the_stored_switch_value() {
    // Only the click writes the Run key, and a failed write keeps the old
    // value so the switch does not claim a registration that did not happen.
    assert_eq!(stored_after_click(Some("0"), true, true), "1");
    assert_eq!(stored_after_click(Some("1"), true, false), "0");
    assert_eq!(stored_after_click(Some("0"), false, true), "0");
    assert_eq!(stored_after_click(Some("1"), false, false), "1");
    assert_eq!(stored_after_click(None, false, true), "0");
    // The click target is the URL `open_release` accepts; the backend test
    // `valid_release_url_rejects_foreign_hosts_and_metachars` pins the same
    // string. The anchor keeps the old name that `ui/index.html:803` shows.
    assert_eq!(
        app::CANONICAL_REPOSITORY_URL,
        "https://github.com/ZepiGit/Companion/"
    );
}

#[test]
fn showing_the_window_unminimizes_before_it_focuses() {
    assert_eq!(
        restore_steps(),
        [ShowStep::Unminimize, ShowStep::Visible, ShowStep::Focus]
    );
}

#[test]
fn a_second_start_retries_a_missing_or_busy_show_pipe() {
    assert!(retry_show(0, true));
    assert!(!retry_show(0, false));
    assert!(!retry_show(49, true));
}

#[test]
fn a_failed_show_pipe_open_keeps_its_win32_code() {
    // `ERROR_FILE_NOT_FOUND`: the primary has the mutex but not the pipe yet.
    let missing = win32_io_error(0x8007_0002_u32 as i32);
    assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
    assert!(pipe_missing_or_busy(&missing));
    // `ERROR_PIPE_BUSY`: the pipe's one instance is taken.
    let busy = win32_io_error(0x8007_00E7_u32 as i32);
    assert_eq!(busy.raw_os_error(), Some(231));
    assert!(pipe_missing_or_busy(&busy));
    // `ERROR_ACCESS_DENIED` would repeat unchanged, so the loop stops.
    let denied = win32_io_error(0x8007_0005_u32 as i32);
    assert!(!pipe_missing_or_busy(&denied));
    // The code sits in the low 16 bits of the HRESULT the crate reports.
    assert_eq!(win32_error_code(0x8007_0002_u32 as i32), 2);
    assert_eq!(win32_error_code(0x8007_00E7_u32 as i32), 231);
    // An error without a code is not a retry reason either.
    assert!(!pipe_missing_or_busy(&std::io::Error::other("no code")));
}

/// The Content-Security-Policy value of the desktop index.
fn shipped_csp(html: &str) -> &str {
    html.split_once("Content-Security-Policy\" content=\"")
        .and_then(|(_, rest)| rest.split_once("\""))
        .expect("the desktop index ships a Content-Security-Policy")
        .0
}

/// D-35 promised a Content Security Policy; the Tauri config carried it and
/// the cutover lost it silently. The desktop index is the only document the
/// shipped app loads, so its policy is the shipped policy.
#[test]
fn the_desktop_index_carries_the_shipped_csp() {
    let html = companion_app::desktop::index::index_html();
    let csp = shipped_csp(&html);
    for required in [
        "default-src 'self'",
        "script-src 'self'",
        "object-src 'none'",
        "base-uri 'self'",
    ] {
        assert!(csp.contains(required), "CSP misses {required}: {csp}");
    }
    // Exactly the five hosts of the image-cache allowlist, nothing wider:
    // the whole `img-src` token list is compared, so an extra host anywhere
    // in it fails here instead of passing a `contains` check.
    let img_src = csp
        .split(';')
        .find(|directive| directive.trim_start().starts_with("img-src"))
        .expect("img-src directive present");
    let img_tokens: Vec<&str> = img_src.split_whitespace().skip(1).collect();
    assert_eq!(
        img_tokens,
        [
            "'self'",
            "data:",
            "https://ddragon.leagueoflegends.com",
            "https://raw.communitydragon.org",
            "https://blitz-cdn.blitz.gg",
            "https://blitz-cdn-plain.blitz.gg",
            "https://cdn.communitydragon.org",
        ],
        "img-src carries exactly the image-cache allowlist: {csp}"
    );
    // No remote scripts and no remote fonts: both are local files.
    assert!(csp.contains("font-src 'self'"), "fonts are local: {csp}");
    assert!(
        !csp.contains("script-src 'self' https"),
        "no remote script host belongs in the policy: {csp}"
    );
}

/// The dioxus desktop runtime (0.7.10) appends two inline
/// `<script type="module">` blocks to whatever index it serves, and streams
/// edits into the page over a WebSocket on a dynamic localhost port
/// (`ws://127.0.0.1:{port}/{webview_id}/{key}`). A policy that keeps
/// `script-src 'self'` and a `connect-src` without that WebSocket blocks
/// both, and the window stays blank on Windows. `document::eval` compiles
/// `new AsyncFunction` inside the webview for every pushed effect. The
/// regression: the shipped policy must admit exactly those three things and
/// nothing remote.
#[test]
fn the_shipped_csp_admits_the_dioxus_desktop_loader() {
    let html = companion_app::desktop::index::index_html();
    let csp = shipped_csp(&html);

    let script_src = csp
        .split(';')
        .find(|d| d.trim_start().starts_with("script-src"))
        .expect("script-src directive present");
    for keyword in ["'self'", "'unsafe-inline'", "'unsafe-eval'"] {
        assert!(
            script_src.contains(keyword),
            "script-src must keep {keyword} for the injected loader modules and document::eval: {script_src}"
        );
    }

    let connect_src = csp
        .split(';')
        .find(|d| d.trim_start().starts_with("connect-src"))
        .expect("connect-src directive present");
    assert!(
        connect_src.contains("ws://127.0.0.1:*"),
        "connect-src must admit the localhost edits WebSocket: {connect_src}"
    );

    // Still no remote capability: script-src names no host at all, and the
    // connect hosts stay the two ddragon names the image allowlist carries.
    let script_hosts: Vec<&str> = script_src
        .split_whitespace()
        .filter(|t| t.contains("http") || t.ends_with(":*") || t.starts_with("ws"))
        .collect();
    assert!(
        script_hosts.is_empty(),
        "script-src must stay host-free (no remote scripts): {script_src}"
    );
    let remote_connects: Vec<&str> = connect_src
        .split_whitespace()
        .skip(1)
        .filter(|t| t.starts_with("https://"))
        .collect();
    assert_eq!(
        remote_connects,
        vec![
            "https://ddragon.leagueoflegends.com",
            "https://raw.communitydragon.org"
        ],
        "connect-src keeps exactly the two ddragon hosts, nothing wider: {connect_src}"
    );
}

/// The window the shell opens must fit a 1080p desktop with the taskbar.
/// The old shell pinned this in `main.rs`; the constants survived the cutover,
/// the guard did not.
#[test]
fn the_window_fits_a_1080p_desktop() {
    let (width, height) = (
        companion_app::desktop::index::WINDOW_WIDTH,
        companion_app::desktop::index::WINDOW_HEIGHT,
    );
    assert_eq!((width, height), (1080.0, 720.0));
    // 1080p minus the taskbar leaves ~1040 px of height; 1080 minus chrome
    // ~1080 px of width, so 1080x720 fits both.
}
