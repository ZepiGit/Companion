//! Dezenter Update-Check gegen die GitHub-Releases-API. Läuft in Rust (nicht
//! im Webview) — die Frontend-CSP bleibt dadurch unberührt. Fehler (offline,
//! Rate-Limit, kein Release, Layout-Änderung) sind bewusst KEIN Fehler fürs
//! Frontend: dann kommt schlicht Null zurück und der Hinweis erscheint nicht.

use serde_json::{json, Value};

/// GitHub verlangt einen aussagekräftigen User-Agent (App-Name + Version).
const GH_UA: &str = concat!("LoLCompanion/", env!("CARGO_PKG_VERSION"));

const RELEASES_URL: &str = "https://api.github.com/repos/ZepiGit/LoLCompanion/releases/latest";

/// Release-Identität aus Semver und der von GitHub Actions eingebetteten
/// Buildnummer. Nur das von unserem Workflow erzeugte Suffix `-build.N` ist
/// innerhalb derselben Semver-Version geordnet; andere Pre-/Build-Suffixe
/// bleiben für den Updatekanal neutral.
fn parse_release_version(s: &str) -> ((u64, u64, u64), u64) {
    let normalized = s.trim().trim_start_matches(['v', 'V']);
    let core = normalized.split(['-', '+']).next().unwrap_or("");
    let mut it = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    let semver = (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    );
    // Groß-/Kleinschreibung des Build-Tags ist im Release-Tag nicht garantiert
    // ('-Build.85' kam real vor): die Suche läuft deshalb auf einer lowercase-
    // Kopie. Die Semver-Teile oben bleiben original; Ziffern ändert
    // to_ascii_lowercase ohnehin nicht.
    let build = normalized
        .to_ascii_lowercase()
        .split_once("-build.")
        .and_then(|(_, value)| value.split(['-', '+']).next())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    (semver, build)
}

fn installed_release() -> String {
    let version = env!("CARGO_PKG_VERSION");
    match option_env!("LOLCOMPANION_BUILD_NUMBER")
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|build| *build > 0)
    {
        Some(build) => format!("{version}-build.{build}"),
        None => version.to_string(),
    }
}

/// Vergleicht zuerst Semver und danach die Buildnummer. Damit wird z. B.
/// `v0.1.0-build.85` von einem installierten Build 84 erkannt.
fn is_newer(latest: &str, current: &str) -> bool {
    parse_release_version(latest) > parse_release_version(current)
}

/// Prüft die neueste GitHub-Release gegen die laufende Version. Gibt bei
/// verfügbarem Update { current, latest, url } zurück, sonst Null. Alle Fehler
/// werden zu Null geschluckt — das Frontend bekommt nie einen Error.
#[tauri::command]
pub async fn check_update() -> Option<Value> {
    match latest_release().await {
        Ok(Value::Null) | Err(_) => None,
        Ok(val) => Some(val),
    }
}

async fn latest_release() -> anyhow::Result<Value> {
    let current = installed_release();
    // Geteilten Client wiederverwenden (Connection-Pool), aber mit einem
    // eigenen User-Agent-Header überschreiben — die GitHub-API verlangt den.
    let v: Value = crate::recommendations::http()
        .get(RELEASES_URL)
        .header(reqwest::header::USER_AGENT, GH_UA)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let tag = v["tag_name"].as_str().unwrap_or("");
    let latest = tag.trim_start_matches(['v', 'V']);
    if !latest.is_empty() && is_newer(tag, &current) {
        let mut out = json!({
            "current": current,
            "latest": latest,
            "url": v["html_url"].as_str().unwrap_or(""),
        });
        // Direkter Installer-Link (Phase 5): das UI kennzeichnet damit, dass
        // ein fertiges Windows-Artefakt bereitliegt, statt nur die Release-
        // Seite anzubieten. Ein echter In-App-Updater (tauri-plugin-updater +
        // minisign-Signaturen + latest.json in CI) bleibt bewusst außen vor —
        // die Signatur-Infrastruktur rechtfertigt sich erst bei größerer
        // Nutzerzahl; siehe README (Distribution).
        if let Some(asset) = first_windows_asset(&v) {
            out["assetUrl"] = json!(asset);
        }
        Ok(out)
    } else {
        Ok(Value::Null)
    }
}

/// Erstes Windows-Installer-Asset einer Release-Antwort (.exe/.msi/.nsis.zip).
/// Rein und testbar; `None`, wenn die Release keine passende Datei trägt.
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

/// Öffnet die Release-Seite im Standardbrowser. Bewusst eng gefasst: nur
/// https-URLs des eigenen Repos werden akzeptiert (die einzige Quelle ist
/// check_update), damit hier keine beliebigen URLs/Kommandos landen können.
///
/// Nur https-URLs des eigenen Repos UND nur ein enger Zeichensatz: cmd.exe
/// parst die Kommandozeile selbst, Rusts Arg-Quoting neutralisiert Metazeichen
/// wie & ^ | < > " nicht — die dürfen daher gar nicht erst durch. '%' ist
/// bewusst ebenfalls verboten: cmd expandiert %VAR% zur Parse-Zeit, BEVOR die
/// Tokenisierung läuft — ein durchgelassenes '%' öffnet den Metazeichen-Block
/// wieder, wenn es zu einem definierten Variablennamen passt.
fn valid_release_url(url: &str) -> bool {
    url.starts_with("https://github.com/ZepiGit/LoLCompanion/")
        && url
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/.:-_#".contains(c))
}

#[tauri::command]
pub fn open_release(url: String) -> Result<(), String> {
    if !valid_release_url(&url) {
        return Err("ungültige Release-URL".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: kein aufblitzendes Konsolenfenster.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Leeres erstes Argument = Fenstertitel für das cmd-Builtin `start`.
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
        // Fremde Pre-/Build-Suffixe definieren keine CI-Buildreihenfolge.
        assert_eq!(parse_release_version("1.4.0-beta.2"), ((1, 4, 0), 0));
        assert_eq!(parse_release_version("2.0.0+build.7"), ((2, 0, 0), 0));
        // Fehlende Stellen und Müll fallen auf 0
        assert_eq!(parse_release_version("3"), ((3, 0, 0), 0));
        assert_eq!(parse_release_version("3.5"), ((3, 5, 0), 0));
        assert_eq!(parse_release_version(""), ((0, 0, 0), 0));
        assert_eq!(parse_release_version("v.x.y"), ((0, 0, 0), 0));
    }

    #[test]
    fn valid_release_url_rejects_foreign_hosts_and_metachars() {
        assert!(valid_release_url(
            "https://github.com/ZepiGit/LoLCompanion/releases/tag/v0.2.0"
        ));
        // Fremde Hosts/Repos
        assert!(!valid_release_url("https://evil.example/x"));
        assert!(!valid_release_url("https://github.com/Other/Repo/releases"));
        // cmd.exe-Metazeichen und Leerzeichen
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/LoLCompanion/releases&calc"
        ));
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/LoLCompanion/a^b"
        ));
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/LoLCompanion/a b"
        ));
        // '%' wäre über %VAR%-Expansion ein Metazeichen-Tunnel: cmd setzt
        // Umgebungsvariablen ein, BEVOR die blockierten Zeichen wirken.
        assert!(!valid_release_url(
            "https://github.com/ZepiGit/LoLCompanion/a%PATH%b"
        ));
    }

    #[test]
    fn is_newer_compares_major_minor_patch() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("v0.2.0", "0.1.0")); // Präfix-tolerant
                                              // Gleichstand und ältere Versionen sind KEIN Update
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("0.9.9", "1.0.0"));
    }

    #[test]
    fn is_newer_compares_ci_builds_within_same_semver() {
        assert!(is_newer("v0.1.0-build.85", "0.1.0-build.84"));
        assert!(!is_newer("v0.1.0-build.84", "0.1.0-build.84"));
        assert!(!is_newer("v0.1.0-build.83", "0.1.0-build.84"));
        // Schreibweise des Build-Tags ist nicht garantiert — auch '-Build.85'
        // muss als Build 85 erkannt und als neuer eingestuft werden.
        assert_eq!(parse_release_version("0.1.0-Build.85"), ((0, 1, 0), 85));
        assert!(is_newer("v0.1.0-Build.85", "0.1.0-build.84"));
    }

    #[test]
    fn windows_asset_picks_the_installer_and_rejects_foreign_urls() {
        let release = json!({ "assets": [
            { "name": "sources.zip",
              "browser_download_url": "https://github.com/ZepiGit/LoLCompanion/releases/download/v1/sources.zip" },
            { "name": "LoLCompanion_0.2.0_x64-setup.exe",
              "browser_download_url": "https://github.com/ZepiGit/LoLCompanion/releases/download/v1/setup.exe" },
        ] });
        assert_eq!(
            first_windows_asset(&release).as_deref(),
            Some("https://github.com/ZepiGit/LoLCompanion/releases/download/v1/setup.exe")
        );

        // Fremd-Host: gleiche Prüfung wie open_release — nie durchreichen.
        let foreign = json!({ "assets": [
            { "name": "evil.exe", "browser_download_url": "https://evil.example/evil.exe" },
        ] });
        assert!(first_windows_asset(&foreign).is_none());

        // Keine Assets / keine Installer-Datei ⇒ None (Feld fehlt dann ganz).
        assert!(first_windows_asset(&json!({})).is_none());
        let no_installer = json!({ "assets": [
            { "name": "notes.txt",
              "browser_download_url": "https://github.com/ZepiGit/LoLCompanion/releases/download/v1/notes.txt" },
        ] });
        assert!(first_windows_asset(&no_installer).is_none());
    }
}
