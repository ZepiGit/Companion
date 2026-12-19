//! Update check against the GitHub Releases API. Runs in Rust rather than in
//! the webview, so the frontend CSP is untouched. Failures (offline, rate limit,
//! no release, changed response layout) are not errors for the frontend. The
//! call returns null and no update hint is shown.

use serde_json::{json, Value};

/// GitHub requires a descriptive User-Agent (app name and version). The
/// version is the shell's package version, which the caller passes in: this
/// crate's own version is not the product's.
fn user_agent(version: &str) -> String {
    format!("LoLCompanion/{version}")
}

/// The repo was renamed from `ZepiGit/LoLCompanion` to `ZepiGit/Companion`. Both
/// the releases endpoint and the asset-URL prefix derive from this one constant,
/// so the name cannot drift between the two checks again.
const REPO: &str = "ZepiGit/Companion";

fn releases_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}

/// Splits a release tag into its semver triple and CI build number. Only the
/// `-build.N` suffix written by our workflow orders releases within the same
/// semver version. Other pre-release and build suffixes count as build 0.
fn parse_release_version(s: &str) -> ((u64, u64, u64), u64) {
    let normalized = s.trim().trim_start_matches(['v', 'V']);
    let core = normalized.split(['-', '+']).next().unwrap_or("");
    let mut it = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    let semver = (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    );
    // Tag case is not guaranteed ('-Build.85' has occurred), so the build search
    // runs on a lowercase copy. Lowercasing leaves digits unchanged.
    let build = normalized
        .to_ascii_lowercase()
        .split_once("-build.")
        .and_then(|(_, value)| value.split(['-', '+']).next())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    (semver, build)
}

fn installed_release(version: &str) -> String {
    match option_env!("LOLCOMPANION_BUILD_NUMBER")
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|build| *build > 0)
    {
        Some(build) => format!("{version}-build.{build}"),
        None => version.to_string(),
    }
}

/// Compares semver first, then the build number. For example, `v0.1.0-build.85`
/// is newer than an installed build 84.
fn is_newer(latest: &str, current: &str) -> bool {
    parse_release_version(latest) > parse_release_version(current)
}

/// Compares the latest GitHub release with the running version. Returns
/// { current, latest, url } when an update is available, otherwise null. All
/// errors are swallowed as null, so the frontend never receives an error.
/// `version` is the running app's package version.
pub(crate) async fn check_update(version: &str) -> Option<Value> {
    latest_release(version)
        .await
        .ok()
        .filter(|value| !value.is_null())
}

async fn latest_release(version: &str) -> anyhow::Result<Value> {
    let current = installed_release(version);
    // Reuse the shared client for its connection pool, but override the
    // User-Agent header, which the GitHub API requires.
    let response = crate::recommendations::http()
        .get(releases_url())
        .header(reqwest::header::USER_AGENT, user_agent(version))
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?;
    // Far more than one release with its notes and asset list needs.
    const MAX_BODY: usize = 1024 * 1024;
    let body = crate::http::read_bounded(response, MAX_BODY)
        .await
        .map_err(|error| match error {
            crate::http::BodyError::TooLarge => anyhow::anyhow!("release document too large"),
            crate::http::BodyError::Transport(error) => error.into(),
        })?;
    let v: Value = serde_json::from_slice(&body)?;

    let tag = v["tag_name"].as_str().unwrap_or("");
    let latest = tag.trim_start_matches(['v', 'V']);
    if !latest.is_empty() && is_newer(tag, &current) {
        let mut out = json!({
            "current": current,
            "latest": latest,
            // The same gate as the click: a page outside this repository
            // never enters the answer.
            "url": v["html_url"]
                .as_str()
                .filter(|url| valid_release_url(url))
                .unwrap_or(""),
        });
        // Direct installer link. The UI can offer a ready Windows artifact
        // instead of only the release page. This check only queries the
        // GitHub Releases API and links the installer; an in-app updater that
        // downloads and installs is deliberately not used because it would
        // need signing infrastructure, which only pays off with a larger
        // user base. See README (Download).
        if let Some(asset) = first_windows_asset(&v) {
            out["assetUrl"] = json!(asset);
        }
        Ok(out)
    } else {
        Ok(Value::Null)
    }
}

/// Returns the first Windows installer asset (.exe, .msi or .nsis.zip) of a
/// release response, or `None` if there is none.
fn first_windows_asset(release: &Value) -> Option<String> {
    release["assets"].as_array()?.iter().find_map(|asset| {
        let url = asset["browser_download_url"].as_str()?;
        let name = asset["name"].as_str().unwrap_or("").to_ascii_lowercase();
        let installer =
            name.ends_with(".exe") || name.ends_with(".msi") || name.ends_with(".nsis.zip");
        if installer && valid_release_url(url) {
            Some(url.to_string())
        } else {
            None
        }
    })
}

/// Only https URLs of this repo pass, and only a narrow character set. The
/// URLs reach this check from `check_update` (the release page and its
/// assets) and from the app's canonical repository link, all of them through
/// `open_release`. Metacharacters must never reach
/// `cmd /C start`, because cmd parses the command line itself and Rust's argument
/// quoting does not neutralize `&`, `^`, `|`, `<`, `>` or `"`. `%` is also
/// rejected: cmd expands `%VAR%` before tokenizing, so a `%` matching a defined
/// variable name would reopen the metacharacter path.
///
/// The prefix alone does not keep a URL inside this repository: the browser
/// resolves `.` and `..` segments before it sends the request, so
/// `…/Companion/../../other/repo/…` would open another repository. Those
/// segments and empty ones are refused, as `patch_notes::official_path` does;
/// one trailing slash and a fragment stay allowed.
fn valid_release_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://github.com/")
        .and_then(|rest| rest.strip_prefix(REPO))
        .filter(|rest| rest.starts_with('/'))
    else {
        return false;
    };
    let path = rest.split_once('#').map_or(rest, |(path, _)| path);
    let path = path.strip_suffix('/').unwrap_or(path);
    // The leading slash makes the first split segment empty by construction.
    path.split('/')
        .skip(1)
        .all(|segment| !matches!(segment, "" | "." | ".."))
        && url
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/.:-_#".contains(c))
}

pub(crate) fn open_release(url: String) -> Result<(), String> {
    if !valid_release_url(&url) {
        return Err("ungültige Release-URL".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashes up.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // The empty first argument is the window title that `start` expects.
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(opener)
            .arg(&url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_release_version_handles_prefix_suffix_and_ci_build() {
        assert_eq!(parse_release_version("v1.2.3"), ((1, 2, 3), 0));
        assert_eq!(parse_release_version("1.2.3"), ((1, 2, 3), 0));
        assert_eq!(parse_release_version("V0.1.0"), ((0, 1, 0), 0));
        assert_eq!(parse_release_version("v0.1.0-build.85"), ((0, 1, 0), 85));
        // Foreign pre-release and build suffixes do not define CI build order.
        assert_eq!(parse_release_version("1.4.0-beta.2"), ((1, 4, 0), 0));
        assert_eq!(parse_release_version("2.0.0+build.7"), ((2, 0, 0), 0));
        // Missing parts and garbage fall back to 0
        assert_eq!(parse_release_version("3"), ((3, 0, 0), 0));
        assert_eq!(parse_release_version("3.5"), ((3, 5, 0), 0));
        assert_eq!(parse_release_version(""), ((0, 0, 0), 0));
        assert_eq!(parse_release_version("v.x.y"), ((0, 0, 0), 0));
    }

    #[test]
    fn valid_release_url_rejects_foreign_hosts_and_metachars() {
        assert!(valid_release_url(
            "https://github.com/ZepiGit/Companion/releases/tag/v1"
        ));
        // The repo was renamed; asset URLs under the old name must no longer pass.
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/LoLCompanion/releases/tag/v1"
        ));
        assert!(valid_release_url(
            "https://github.com/ZepiGit/Companion/releases/tag/v0.2.0"
        ));
        // Foreign hosts and repos
        assert!(!valid_release_url("https://evil.example/x"));
        assert!(!valid_release_url("https://github.com/Other/Repo/releases"));
        // cmd.exe metacharacters and spaces
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/Companion/releases&calc"
        ));
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/Companion/a^b"
        ));
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/Companion/a b"
        ));
        // '%' would tunnel metacharacters through %VAR% expansion: cmd expands
        // environment variables before the blocked characters take effect.
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/Companion/a%PATH%b"
        ));
        // The about card's click target (`settings::app::CANONICAL_REPOSITORY_URL`,
        // pinned by `desktop_shell.rs`): the trailing slash is what makes it a
        // URL under this repository. The anchor's own href keeps the old name
        // and is never opened.
        assert!(valid_release_url("https://github.com/ZepiGit/Companion/"));
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/LoLCompanion"
        ));
        // Dot segments: the browser resolves them before the request, so the
        // URL would leave this repository although its prefix matches.
        for outside in [
            "https://github.com/ZepiGit/Companion/../../Other/Repo/releases/download/v9/setup.exe",
            "https://github.com/ZepiGit/Companion/./../x",
            "https://github.com/ZepiGit/Companion/releases/..",
            "https://github.com/ZepiGit/Companion/../",
            "https://github.com/ZepiGit/Companion/..#/releases",
            "https://github.com/ZepiGit/Companion//releases",
        ] {
            assert!(!valid_release_url(outside), "{outside}");
        }
        // Dots inside a name and a fragment are no path segments of their own.
        assert!(valid_release_url(
            "https://github.com/ZepiGit/Companion/releases/download/v1/a..b.exe"
        ));
        assert!(valid_release_url(
            "https://github.com/ZepiGit/Companion/releases/tag/v0.2.0#assets"
        ));
    }

    #[test]
    fn is_newer_compares_major_minor_patch() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("v0.2.0", "0.1.0")); // Tolerates a 'v' prefix
                                              // Equal or older versions are not updates
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("0.9.9", "1.0.0"));
    }

    #[test]
    fn is_newer_compares_ci_builds_within_same_semver() {
        assert!(is_newer("v0.1.0-build.85", "0.1.0-build.84"));
        assert!(!is_newer("v0.1.0-build.84", "0.1.0-build.84"));
        assert!(!is_newer("v0.1.0-build.83", "0.1.0-build.84"));
        // Build tag case is not guaranteed. '-Build.85' must still parse as
        // build 85 and count as newer.
        assert_eq!(parse_release_version("0.1.0-Build.85"), ((0, 1, 0), 85));
        assert!(is_newer("v0.1.0-Build.85", "0.1.0-build.84"));
    }

    #[test]
    fn windows_asset_picks_the_installer_and_rejects_foreign_urls() {
        let release = json!({ "assets": [
            { "name": "sources.zip",
              "browser_download_url": "https://github.com/ZepiGit/Companion/releases/download/v1/sources.zip" },
            { "name": "LoLCompanion_0.2.0_x64-setup.exe",
              "browser_download_url": "https://github.com/ZepiGit/Companion/releases/download/v1/setup.exe" },
        ] });
        assert_eq!(
            first_windows_asset(&release).as_deref(),
            Some("https://github.com/ZepiGit/Companion/releases/download/v1/setup.exe")
        );

        // Foreign host: same check as open_release. Never pass it through.
        let foreign = json!({ "assets": [
            { "name": "evil.exe", "browser_download_url": "https://evil.example/evil.exe" },
        ] });
        assert!(first_windows_asset(&foreign).is_none());
        // Another repository reached through dot segments is foreign too.
        let traversal = json!({ "assets": [
            { "name": "setup.exe",
              "browser_download_url": "https://github.com/ZepiGit/Companion/../../Other/Repo/releases/download/v9/setup.exe" },
        ] });
        assert!(first_windows_asset(&traversal).is_none());

        // No assets or no installer file gives None, so the field is omitted.
        assert!(first_windows_asset(&json!({})).is_none());
        let no_installer = json!({ "assets": [
            { "name": "notes.txt",
              "browser_download_url": "https://github.com/ZepiGit/Companion/releases/download/v1/notes.txt" },
        ] });
        assert!(first_windows_asset(&no_installer).is_none());
    }

    #[test]
    fn the_user_agent_and_the_installed_release_carry_the_callers_version() {
        // The shell passes its own package version; this crate's would be wrong.
        assert_eq!(user_agent("0.2.0"), "LoLCompanion/0.2.0");
        let build = option_env!("LOLCOMPANION_BUILD_NUMBER")
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|build| *build > 0);
        match build {
            Some(build) => assert_eq!(installed_release("0.2.0"), format!("0.2.0-build.{build}")),
            None => assert_eq!(installed_release("0.2.0"), "0.2.0"),
        }
    }
}
