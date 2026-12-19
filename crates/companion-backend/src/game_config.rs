use crate::lock_ext::LockExt;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use thiserror::Error;
use tracing::{info, instrument, warn};

#[cfg(windows)]
use windows::core::w;
#[cfg(windows)]
use windows::Win32::Foundation::ERROR_SUCCESS;
#[cfg(windows)]
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

/// Cached config together with the path it was read from.
struct ConfigCache {
    path: PathBuf,
    config: GameConfig,
    cached_at: Instant,
}

/// Process-wide config cache. Entries expire after `CACHE_TTL`.
static CONFIG_CACHE: OnceLock<Mutex<Option<ConfigCache>>> = OnceLock::new();
const CACHE_TTL: Duration = Duration::from_secs(5);

/// The last answer of the game.cfg lookup, found or not. The live poll asks
/// for the HUD metadata every second, and each lookup reads the registry and
/// probes every install directory.
static PATH_LOOKUP: Mutex<PathLookup> = Mutex::new(PathLookup { last: None });
/// How long the poll trusts that answer. A user action looks again right away.
const PATH_LOOKUP_TTL: Duration = Duration::from_secs(30);

#[derive(Default)]
struct PathLookup {
    last: Option<(Option<PathBuf>, Instant)>,
}

impl PathLookup {
    /// The remembered answer while it is younger than `PATH_LOOKUP_TTL`.
    fn fresh(&self, now: Instant) -> Option<Option<PathBuf>> {
        self.last
            .as_ref()
            .filter(|(_, at)| now.saturating_duration_since(*at) < PATH_LOOKUP_TTL)
            .map(|(path, _)| path.clone())
    }

    /// Remembers `path`. True when game.cfg just went missing (the first miss,
    /// or a miss after a hit): only that miss is worth a warning, not every
    /// repeated lookup during a game.
    fn remember(&mut self, path: Option<PathBuf>, now: Instant) -> bool {
        let newly_missing = path.is_none() && !matches!(self.last, Some((None, _)));
        self.last = Some((path, now));
        newly_missing
    }
}

/// Errors from reading, modifying, or restoring game.cfg.
#[derive(Error, Debug)]
pub enum GameConfigError {
    #[error("League of Legends config file not found at any known location")]
    ConfigNotFound,

    #[error("Failed to read config file: {0}")]
    ReadError(#[from] std::io::Error),

    #[error("Failed to parse WindowMode value: {0}")]
    ParseError(String),

    #[error("WindowMode is missing from [General]")]
    MissingWindowMode,

    #[error("Invalid WindowMode value: {0} (must be 0, 1, or 2)")]
    InvalidWindowMode(u8),

    #[error("Failed to create backup: {0}")]
    BackupError(String),

    #[error("Failed to write config file: {0}")]
    WriteError(String),

    #[error("No backup file found to restore")]
    NoBackup,

    #[error("Failed to restore from backup: {0}")]
    RestoreError(String),
}

/// Parser and writer for League's game.cfg, used to switch to borderless
/// windowed mode.
///
/// Riot's game.cfg format:
/// ```ini
/// [General]
/// WindowMode=2  ; 0=Fullscreen, 1=Windowed, 2=Borderless
/// Width=1920
/// Height=1080
/// ```

#[derive(Debug, Clone)]
pub struct GameConfig {
    pub window_mode: u8,
    pub flip_minimap: Option<bool>,
    pub minimap_scale_milli: Option<u32>,
    pub global_scale_milli: Option<u32>,
}

/// Returns the cached config if it is still within `CACHE_TTL`.
fn get_cached_config() -> Option<(PathBuf, GameConfig)> {
    let cache = CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    let guard = cache.lock().ok()?;

    if let Some(ref entry) = *guard {
        if entry.cached_at.elapsed() < CACHE_TTL {
            info!("Using cached config (age: {:?})", entry.cached_at.elapsed());
            return Some((entry.path.clone(), entry.config.clone()));
        } else {
            info!("Cache expired (age: {:?})", entry.cached_at.elapsed());
        }
    }
    None
}

/// Replaces the cache entry with the given path and config.
fn update_cache(path: PathBuf, config: GameConfig) {
    let cache = CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(ConfigCache {
            path,
            config,
            cached_at: Instant::now(),
        });
        info!("Updated config cache");
    }
}

/// Clears the cache. Call after the config file has been modified.
fn invalidate_cache() {
    let cache = CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = cache.lock() {
        *guard = None;
        info!("Invalidated config cache");
    }
}

/// Reads the League install location from the Windows registry.
///
/// The value is read as UTF-16 and becomes a path without any decoding step:
/// the ANSI read it replaces decoded the code-page bytes as UTF-8, so a folder
/// name outside ASCII turned into replacement characters and named a
/// different path.
#[cfg(windows)]
fn find_lol_path_from_registry() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt as _;

    // The longest path Windows takes, plus the terminating NUL.
    let mut buffer = vec![0u16; 32_768];
    let mut byte_count = u32::try_from(buffer.len() * 2).ok()?;
    // SAFETY: both names are NUL-terminated UTF-16 literals from `w!`, and
    // `pvdata`/`pcbdata` describe the same live, writable buffer: the call
    // writes at most `byte_count` bytes into it and stores the bytes written.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Riot Games\League of Legends"),
            w!("Location"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut byte_count),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    // RRF_RT_REG_SZ guarantees a terminated string; the count includes the
    // NUL. Clamp it and look for the terminator anyway.
    let units = (byte_count as usize / 2).min(buffer.len());
    let end = buffer[..units]
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units);
    if end == 0 {
        return None;
    }
    let mut path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end]));
    path.push("Config");
    path.push("game.cfg");
    path.exists().then_some(path)
}

#[cfg(not(windows))]
fn find_lol_path_from_registry() -> Option<PathBuf> {
    None
}

/// Finds game.cfg, checking the registry first and then the install
/// directories. Always looks again, for the user actions; the answer also
/// refreshes what [`cached_lol_config_path`] hands out.
#[instrument]
pub(crate) fn find_lol_config_path() -> Result<PathBuf, GameConfigError> {
    look_up_config_path(&PATH_LOOKUP, Instant::now(), probe_config_path)
}

/// [`find_lol_config_path`] for the live poll: reuses the last answer, a miss
/// included, for `PATH_LOOKUP_TTL` instead of probing every second.
pub fn cached_lol_config_path() -> Result<PathBuf, GameConfigError> {
    cached_config_path_with(&PATH_LOOKUP, Instant::now(), probe_config_path)
}

fn cached_config_path_with(
    lookup: &Mutex<PathLookup>,
    now: Instant,
    probe: impl FnOnce() -> Option<PathBuf>,
) -> Result<PathBuf, GameConfigError> {
    // Read and released before probing: the probe touches the registry and the disk.
    let fresh = lookup.lock_recover().fresh(now);
    match fresh {
        Some(path) => path.ok_or(GameConfigError::ConfigNotFound),
        None => look_up_config_path(lookup, now, probe),
    }
}

fn look_up_config_path(
    lookup: &Mutex<PathLookup>,
    now: Instant,
    probe: impl FnOnce() -> Option<PathBuf>,
) -> Result<PathBuf, GameConfigError> {
    let path = probe();
    if lookup.lock_recover().remember(path.clone(), now) {
        warn!("League of Legends config file not found at any known location or in registry");
    }
    path.ok_or(GameConfigError::ConfigNotFound)
}

fn probe_config_path() -> Option<PathBuf> {
    info!("Searching for League of Legends game.cfg");

    // The registry is the most reliable source for custom install locations.
    if let Some(path) = find_lol_path_from_registry() {
        info!(path = ?path, "Found config via Windows Registry");
        return Some(path);
    }

    let path = install_config_candidates().find(|path| path.exists())?;
    info!(path = ?path, "Found League of Legends config file");
    Some(path)
}

/// game.cfg sits in the `Config` folder of the install directory, next to the
/// client's lockfile. Probing the directories the LCU connection searches for
/// its lockfile (the `RIOT_LOL_DIR` override first, then every common drive
/// and folder) finds the config of every install the client connection finds.
fn install_config_candidates() -> impl Iterator<Item = PathBuf> {
    crate::lcu_client::lockfile_candidates()
        .into_iter()
        .filter_map(|lockfile| {
            // Off Windows a `C:\…` candidate is one relative file name with an
            // empty parent; joining onto that would probe the working directory.
            let dir = lockfile
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())?;
            Some(dir.join("Config").join("game.cfg"))
        })
}

/// Parses game.cfg, using the cached result while it is still fresh.
pub fn parse_game_config(path: &PathBuf) -> Result<GameConfig, GameConfigError> {
    if let Some((cached_path, cached_config)) = get_cached_config() {
        if &cached_path == path {
            return Ok(cached_config);
        }
    }

    let content = fs::read_to_string(path)?;

    let config = parse_config_contents(&content)?;

    update_cache(path.clone(), config.clone());

    Ok(config)
}

/// A HUD scale as written in game.cfg, in thousandths. Only the range the
/// game itself offers is kept; anything else stays unknown.
fn scale_milli(value: &str) -> Option<u32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 4.0)
        .map(|v| (v * 1000.0).round() as u32)
}

fn parse_config_contents(content: &str) -> Result<GameConfig, GameConfigError> {
    let mut window_mode = None;
    let mut flip_minimap = None;
    let mut minimap_scale_milli = None;
    let mut global_scale_milli = None;
    let mut section = "";

    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line;
            continue;
        }

        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim();
            match (section, key) {
                ("[General]", "WindowMode") => {
                    let parsed = value
                        .parse::<u8>()
                        .map_err(|_| GameConfigError::ParseError(value.to_string()))?;
                    if parsed > 2 {
                        return Err(GameConfigError::InvalidWindowMode(parsed));
                    }
                    window_mode = Some(parsed);
                }
                ("[HUD]", "FlipMiniMap") => {
                    flip_minimap = match value {
                        "0" => Some(false),
                        "1" => Some(true),
                        _ => None,
                    }
                }
                ("[HUD]", "MinimapScale") => minimap_scale_milli = scale_milli(value),
                ("[HUD]", "GlobalScale") => global_scale_milli = scale_milli(value),
                _ => {}
            }
        }
    }

    let config = GameConfig {
        window_mode: window_mode.ok_or(GameConfigError::MissingWindowMode)?,
        flip_minimap,
        minimap_scale_milli,
        global_scale_milli,
    };

    Ok(config)
}

/// Switches the user's game.cfg to borderless (`WindowMode=2`). Only runs on
/// explicit user opt-in. The file as it was right before the switch is kept as
/// the backup the restore reads the window mode from.
#[instrument]
pub async fn set_borderless_windowed() -> Result<bool, GameConfigError> {
    // Registry, disk probes and a synced write: all blocking.
    tokio::task::spawn_blocking(|| set_borderless_at(&find_lol_config_path()?))
        .await
        .map_err(|error| GameConfigError::WriteError(error.to_string()))?
}

/// Same write path as `set_borderless_windowed`, with an explicit path so tests can
/// use temp files. The decision reads the file rather than the cache: a mode changed
/// in-game during the cache TTL must not produce a false no-op.
fn set_borderless_at(config_path: &Path) -> Result<bool, GameConfigError> {
    let pinned = PinnedConfig::open(config_path)?;
    let config_path = pinned.path();
    let content = read_plain_file(config_path)?;
    if window_mode_in(&content)? == Some(2) {
        return Ok(false);
    }
    // Every switch replaces the backup: the restore puts back the window mode
    // this switch replaces, not the one from the first switch ever made.
    crate::settings::atomic_write(&backup_path(config_path), content.as_bytes())
        .map_err(GameConfigError::BackupError)?;
    crate::settings::atomic_write(config_path, with_window_mode(&content, Some(2)).as_bytes())
        .map_err(GameConfigError::WriteError)?;
    invalidate_cache();
    Ok(true)
}

/// game.cfg with every folder above it held in place while the switch or the
/// restore reads and rewrites it by path.
///
/// The install folders that [`probe_config_path`] guesses in drive roots can
/// be writable by other accounts on the machine: a folder created in a drive
/// root inherits Modify for every signed-in user. Between the read of game.cfg
/// and the writes next to it, such an account could otherwise swap `Config`,
/// or a folder above it, for a junction and send the writes, with this user's
/// rights and the content just read, into a folder of its choice.
///
/// On Windows the folder is first resolved once (a junction that the user set
/// up on purpose, say to another drive, keeps working), then every folder of
/// the resolved path below the drive root is opened as itself, never through a
/// link, and must be a plain folder. The handles share read and write but not
/// delete, and renaming or deleting a folder needs delete access, so none of
/// them can be moved until the handles close. All reads and writes then go
/// through the resolved path. Off Windows (tests only) the path is used as is.
struct PinnedConfig {
    path: PathBuf,
    _folders: Vec<fs::File>,
}

impl PinnedConfig {
    #[cfg(windows)]
    fn open(config_path: &Path) -> std::io::Result<Self> {
        use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

        let (Some(folder), Some(name)) = (config_path.parent(), config_path.file_name()) else {
            return Err(not_plain("game.cfg has no folder"));
        };
        let folder = fs::canonicalize(folder)?;
        // Top-down, so each folder is resolved through folders already held.
        // The drive root (the ancestor without a parent) cannot be swapped.
        let mut chain: Vec<&Path> = folder
            .ancestors()
            .take_while(|dir| dir.parent().is_some())
            .collect();
        chain.reverse();
        let mut folders = Vec::with_capacity(chain.len());
        for dir in chain {
            // Read access (not only attributes) is what makes the share mode
            // count against a later open for delete.
            let handle = fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(dir)?;
            let meta = handle.metadata()?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(not_plain("a folder above game.cfg is a link"));
            }
            folders.push(handle);
        }
        Ok(Self {
            path: folder.join(name),
            _folders: folders,
        })
    }

    #[cfg(not(windows))]
    fn open(config_path: &Path) -> std::io::Result<Self> {
        Ok(Self {
            path: config_path.to_path_buf(),
            _folders: Vec::new(),
        })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

fn not_plain(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, what.to_owned())
}

/// Reads a file next to game.cfg (game.cfg or its backup) and refuses a link
/// in its place.
///
/// With a link named game.cfg, the switch would read the file the link points
/// to with this user's rights and write that content back into the folder, as
/// the backup and as the new config, where another account may read it. On
/// Windows the file is opened as itself and checked on that handle, so the
/// file that was checked is the file that is read; a file with a second hard
/// link is refused too, because that link can be the same kind of pointer to
/// a file elsewhere.
fn read_plain_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read as _;

    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(not_plain("the file is a link"));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        // Opens a reparse point itself instead of what it points to, so a
        // link put in place after the check above is seen by the one below.
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(not_plain("the file is not a regular file"));
    }
    #[cfg(windows)]
    if link_count(&file)? != 1 {
        return Err(not_plain("the file has more than one name"));
    }
    let mut content = String::new();
    file.read_to_string(&mut content)?;
    Ok(content)
}

/// How many names (hard links) the open file has.
#[cfg(windows)]
fn link_count(file: &fs::File) -> std::io::Result<u32> {
    use std::os::windows::io::AsRawHandle as _;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle belongs to `file`, which stays open for the whole
    // call, and `info` is a live, writable struct of the type the call fills.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }?;
    Ok(info.nNumberOfLinks)
}

/// Puts back the window mode the last borderless switch replaced.
#[instrument]
pub(crate) async fn restore_original_config() -> Result<(), GameConfigError> {
    info!("Attempting to restore original game config from backup");
    // Registry, disk probes and a synced write: all blocking, like the switch.
    tokio::task::spawn_blocking(|| restore_at(&find_lol_config_path()?))
        .await
        .map_err(|error| GameConfigError::RestoreError(error.to_string()))??;
    info!("Successfully restored original config");
    Ok(())
}

/// `WindowMode` is the only key the switch changes, so it is the only key the
/// restore touches. Copying the whole backup back would also undo every
/// graphics, HUD and sound setting changed in game since the switch. A backup
/// without the key removes the one the switch added.
fn restore_at(config_path: &Path) -> Result<(), GameConfigError> {
    // Same folder rules as the switch (see `PinnedConfig`).
    let pinned = PinnedConfig::open(config_path)?;
    let config_path = pinned.path();
    let backup_path = backup_path(config_path);
    let backup = match read_plain_file(&backup_path) {
        Ok(backup) => backup,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            warn!("No backup file found to restore");
            return Err(GameConfigError::NoBackup);
        }
        Err(error) => return Err(GameConfigError::RestoreError(error.to_string())),
    };
    let original = window_mode_in(&backup)
        .map_err(|error| GameConfigError::RestoreError(error.to_string()))?;
    let content = read_plain_file(config_path)?;
    let restored = with_window_mode(&content, original);
    if restored != content {
        crate::settings::atomic_write(config_path, restored.as_bytes())
            .map_err(GameConfigError::RestoreError)?;
        invalidate_cache();
    }
    // The backup is spent. Left in place, a later restore would put its mode
    // back over whatever mode was picked in game since; the next switch writes
    // a new one.
    if let Err(error) = fs::remove_file(&backup_path) {
        warn!(%error, "Could not remove the restored game.cfg backup");
    }
    Ok(())
}

fn backup_path(config_path: &Path) -> PathBuf {
    config_path.with_extension("cfg.backup")
}

/// The `[General]` window mode of `content`; `None` when the key is missing.
fn window_mode_in(content: &str) -> Result<Option<u8>, GameConfigError> {
    match parse_config_contents(content) {
        Ok(config) => Ok(Some(config.window_mode)),
        Err(GameConfigError::MissingWindowMode) => Ok(None),
        Err(error) => Err(error),
    }
}

/// `content` with every `[General]` `WindowMode` set to `mode`, or removed for
/// `None`. A missing key goes right below the first `[General]` header, or
/// into a new section at the top. Every other byte stays as it was, line
/// endings included: League writes CRLF, and a switch must neither turn the
/// file into LF nor drop its last newline.
fn with_window_mode(content: &str, mode: Option<u8>) -> String {
    let newline = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = String::with_capacity(content.len() + 32);
    let mut in_general = false;
    let mut found = false;
    // Where a missing key goes, and whether that header line ends the file
    // without a line break of its own.
    let mut insert_at: Option<(usize, bool)> = None;
    for line in content.split_inclusive('\n') {
        let text = line.trim_end_matches(['\r', '\n']);
        let trimmed = text.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_general = trimmed == "[General]";
            out.push_str(line);
            if in_general && insert_at.is_none() {
                insert_at = Some((out.len(), !line.ends_with('\n')));
            }
            continue;
        }
        let window_mode = in_general
            && trimmed
                .split_once('=')
                .is_some_and(|(key, _)| key.trim() == "WindowMode");
        if !window_mode {
            out.push_str(line);
            continue;
        }
        found = true;
        if let Some(mode) = mode {
            // Writing into a String cannot fail.
            let _ = write!(out, "WindowMode={mode}");
            out.push_str(&line[text.len()..]);
        }
    }
    if let (false, Some(mode)) = (found, mode) {
        match insert_at {
            Some((at, false)) => out.insert_str(at, &format!("WindowMode={mode}{newline}")),
            Some((at, true)) => out.insert_str(at, &format!("{newline}WindowMode={mode}")),
            None => out.insert_str(0, &format!("[General]{newline}WindowMode={mode}{newline}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use tempfile::TempDir;

    /// Serializes tests that call `parse_game_config` or `invalidate_cache`. They
    /// all share the single global `CONFIG_CACHE` slot, and a parallel test
    /// overwriting it made `test_cache_invalidation` flaky.
    static CACHE_LOCK: Mutex<()> = Mutex::new(());

    fn lock_cache() -> std::sync::MutexGuard<'static, ()> {
        // A panic in one test must not poison the lock for the rest.
        CACHE_LOCK.lock_recover()
    }

    #[test]
    fn test_parse_config() {
        let _cache_guard = lock_cache();
        let test_config = r#"
[General]
WindowMode=2
Width=1920
Height=1080
"#;

        let temp_path = PathBuf::from("test_game.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 2);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_reads_minimap_hud_metadata() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=1\nWidth=1920\nHeight=1080\n[HUD]\nFlipMiniMap=1\nMinimapScale=1.4700\nGlobalScale=0.5500\n";
        let temp_path = PathBuf::from("test_minimap.cfg");
        fs::write(&temp_path, test_config).unwrap();
        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.flip_minimap, Some(true));
        assert_eq!(config.minimap_scale_milli, Some(1470));
        assert_eq!(config.global_scale_milli, Some(550));
        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_keeps_minimap_unknown_when_invalid() {
        let _cache_guard = lock_cache();
        let temp_path = PathBuf::from("test_invalid_minimap.cfg");
        fs::write(
            &temp_path,
            "[General]\nWindowMode=2\n[HUD]\nFlipMiniMap=2\nMinimapScale=0\nGlobalScale=nope\n",
        )
        .unwrap();
        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.flip_minimap, None);
        assert_eq!(config.minimap_scale_milli, None);
        assert_eq!(config.global_scale_milli, None);
        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_borderless() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=2\n";
        let temp_path = PathBuf::from("test_borderless.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 2);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_invalid_mode() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=invalid\n";
        let temp_path = PathBuf::from("test_invalid.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let result = parse_game_config(&temp_path);
        assert!(result.is_err());
        if let Err(e) = result {
            assert!(matches!(e, GameConfigError::ParseError(_)));
        }

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_rejects_out_of_range_mode() {
        let _cache_guard = lock_cache();
        let temp_path = PathBuf::from("test_out_of_range.cfg");
        fs::write(&temp_path, "[General]\nWindowMode=5\n").unwrap();

        let result = parse_game_config(&temp_path);
        assert!(matches!(result, Err(GameConfigError::InvalidWindowMode(5))));

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_missing_file() {
        let _cache_guard = lock_cache();
        let temp_path = PathBuf::from("nonexistent.cfg");
        let result = parse_game_config(&temp_path);
        assert!(result.is_err());
        if let Err(e) = result {
            assert!(matches!(e, GameConfigError::ReadError(_)));
        }
    }

    #[test]
    fn test_find_config_returns_error_when_not_found() {
        // Most systems have no game.cfg, so this usually returns Err. The
        // test only checks that it returns a Result and never panics.
        let result = find_lol_config_path();
        match result {
            Ok(_) => {} // Config found on this system
            Err(e) => assert!(matches!(e, GameConfigError::ConfigNotFound)),
        }
    }

    #[test]
    fn test_parse_config_windowed() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=1\n";
        let temp_path = PathBuf::from("test_windowed.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 1);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_fullscreen() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=0\n";
        let temp_path = PathBuf::from("test_fullscreen.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 0);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_empty_file() {
        let _cache_guard = lock_cache();
        let test_config = "";
        let temp_path = PathBuf::from("test_empty.cfg");
        fs::write(&temp_path, test_config).unwrap();

        assert!(matches!(
            parse_game_config(&temp_path),
            Err(GameConfigError::MissingWindowMode)
        ));

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_with_comments() {
        let _cache_guard = lock_cache();
        let test_config = r#"
; This is a comment
[General]
; Another comment
WindowMode=1
Width=2560
"#;
        let temp_path = PathBuf::from("test_comments.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 1);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_mixed_case() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nwindowMode=1\n"; // Keys are case-sensitive.
        let temp_path = PathBuf::from("test_case.cfg");
        fs::write(&temp_path, test_config).unwrap();

        assert!(matches!(
            parse_game_config(&temp_path),
            Err(GameConfigError::MissingWindowMode)
        ));

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_with_spaces() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode = 1 \n";
        let temp_path = PathBuf::from("test_spaces.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 1);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_error_display_messages() {
        let error = GameConfigError::ConfigNotFound;
        assert_eq!(
            error.to_string(),
            "League of Legends config file not found at any known location"
        );

        let error = GameConfigError::ParseError("abc".to_string());
        assert_eq!(error.to_string(), "Failed to parse WindowMode value: abc");

        let error = GameConfigError::InvalidWindowMode(5);
        assert_eq!(
            error.to_string(),
            "Invalid WindowMode value: 5 (must be 0, 1, or 2)"
        );

        let error = GameConfigError::NoBackup;
        assert_eq!(error.to_string(), "No backup file found to restore");
    }

    #[test]
    fn test_set_borderless_writes_two_and_backs_up_the_replaced_file_at_explicit_temp_path() {
        let _cache_guard = lock_cache();
        for mode in [0, 1] {
            let temp = TempDir::new().unwrap();
            let path = temp.path().join("game.cfg");
            let original=format!("[General]\nWindowMode = {mode} \nWidth=1920\nHeight=1080\n[HUD]\nWindowMode=0\nFlipMiniMap=1\n");
            fs::write(&path, &original).unwrap();
            assert!(set_borderless_at(&path).unwrap());
            let written = fs::read_to_string(&path).unwrap();
            assert!(written.contains("[General]\nWindowMode=2\n"));
            assert!(written.contains("[HUD]\nWindowMode=0\n"));
            assert_eq!(parse_game_config(&path).unwrap().window_mode, 2);
            let backup = backup_path(&path);
            assert_eq!(fs::read_to_string(&backup).unwrap(), original);
            // The parser has just cached mode 2. The write decision must still
            // read the file, so a mode picked in-game in the meantime is seen.
            fs::write(&path, &original).unwrap();
            assert!(set_borderless_at(&path).unwrap());
            assert_eq!(fs::read_to_string(&backup).unwrap(), original);
            assert!(!set_borderless_at(&path).unwrap());
        }
    }

    /// A link named game.cfg is refused before anything is read through it:
    /// its target is neither copied into a backup nor rewritten. Creating a
    /// link needs a privilege on Windows; without it there is nothing to test.
    #[cfg(windows)]
    #[test]
    fn test_set_borderless_refuses_a_link_named_game_cfg() {
        let _cache_guard = lock_cache();
        let temp = TempDir::new().unwrap();
        let target = temp.path().join("elsewhere.txt");
        let original = "[General]\r\nWindowMode=1\r\n";
        fs::write(&target, original).unwrap();
        let path = temp.path().join("game.cfg");
        if std::os::windows::fs::symlink_file(&target, &path).is_err() {
            return;
        }
        assert!(matches!(
            set_borderless_at(&path),
            Err(GameConfigError::ReadError(_))
        ));
        assert_eq!(fs::read_to_string(&target).unwrap(), original);
        assert!(!backup_path(&path).exists());
        assert!(fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[test]
    fn test_set_borderless_keeps_existing_two_unchanged_without_backup() {
        let _cache_guard = lock_cache();
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("game.cfg");
        let original = "[General]\r\nWindowMode=2\r\nWidth=2560\r\n";
        fs::write(&path, original).unwrap();
        assert!(!set_borderless_at(&path).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert!(!backup_path(&path).exists());
    }

    /// League writes CRLF. The switch replaces the window mode line and nothing
    /// else: the line endings and the last line break stay, a missing key gets
    /// the file's own line break, and no temp file is left next to the config.
    #[test]
    fn test_set_borderless_keeps_line_endings_and_leaves_no_temp_file() {
        let _cache_guard = lock_cache();
        for (original, expected) in [
            (
                "[General]\r\nWindowMode=0\r\nWidth=1920\r\n[HUD]\r\nFlipMiniMap=1\r\n",
                "[General]\r\nWindowMode=2\r\nWidth=1920\r\n[HUD]\r\nFlipMiniMap=1\r\n",
            ),
            (
                "[General]\nWindowMode=1\nWidth=1920",
                "[General]\nWindowMode=2\nWidth=1920",
            ),
            (
                "[General]\r\nWidth=1920\r\n",
                "[General]\r\nWindowMode=2\r\nWidth=1920\r\n",
            ),
            (
                "[HUD]\r\nGlobalScale=0.5000\r\n",
                "[General]\r\nWindowMode=2\r\n[HUD]\r\nGlobalScale=0.5000\r\n",
            ),
            (
                "Width=1920\n[General]",
                "Width=1920\n[General]\nWindowMode=2",
            ),
        ] {
            let temp = TempDir::new().unwrap();
            let path = temp.path().join("game.cfg");
            fs::write(&path, original).unwrap();
            assert!(set_borderless_at(&path).unwrap());
            assert_eq!(fs::read_to_string(&path).unwrap(), expected);
            let mut files: Vec<String> = fs::read_dir(temp.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            files.sort();
            assert_eq!(files, ["game.cfg", "game.cfg.backup"]);
        }
    }

    /// The restore puts back the window mode the switch replaced and nothing
    /// else: graphics and HUD settings changed in game since the switch stay.
    /// The backup is spent afterwards.
    #[test]
    fn test_restore_resets_only_the_window_mode() {
        let _cache_guard = lock_cache();
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("game.cfg");
        fs::write(
            &path,
            "[General]\r\nWindowMode=0\r\nWidth=1920\r\n[HUD]\r\nGlobalScale=0.5000\r\n",
        )
        .unwrap();
        assert!(set_borderless_at(&path).unwrap());
        // Changed in game while borderless.
        fs::write(
            &path,
            "[General]\r\nWindowMode=2\r\nWidth=2560\r\n[HUD]\r\nGlobalScale=0.7500\r\n",
        )
        .unwrap();
        restore_at(&path).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[General]\r\nWindowMode=0\r\nWidth=2560\r\n[HUD]\r\nGlobalScale=0.7500\r\n"
        );
        assert_eq!(parse_game_config(&path).unwrap().window_mode, 0);
        assert!(!backup_path(&path).exists());
        assert!(matches!(restore_at(&path), Err(GameConfigError::NoBackup)));
    }

    /// Each switch backs up the file it replaces, so the restore brings back the
    /// mode picked in game after an earlier switch, not the one from before the
    /// first switch ever made.
    #[test]
    fn test_every_switch_refreshes_the_backup() {
        let _cache_guard = lock_cache();
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("game.cfg");
        fs::write(&path, "[General]\nWindowMode=0\n").unwrap();
        assert!(set_borderless_at(&path).unwrap());
        fs::write(&path, "[General]\nWindowMode=1\n").unwrap();
        assert!(set_borderless_at(&path).unwrap());
        restore_at(&path).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[General]\nWindowMode=1\n"
        );
    }

    /// A config without a window mode gets one from the switch, and the
    /// restore takes exactly that line out again.
    #[test]
    fn test_restore_removes_the_window_mode_the_switch_added() {
        let _cache_guard = lock_cache();
        for original in [
            "[General]\r\nWidth=1920\r\n[HUD]\r\nWindowMode=0\r\n",
            "[General]\nWidth=1920",
        ] {
            let temp = TempDir::new().unwrap();
            let path = temp.path().join("game.cfg");
            fs::write(&path, original).unwrap();
            assert!(set_borderless_at(&path).unwrap());
            restore_at(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
    }

    #[test]
    fn test_restore_without_backup_leaves_the_config_alone() {
        let _cache_guard = lock_cache();
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("game.cfg");
        fs::write(&path, "[General]\nWindowMode=2\n").unwrap();
        assert!(matches!(restore_at(&path), Err(GameConfigError::NoBackup)));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[General]\nWindowMode=2\n"
        );
    }

    /// The live poll asks for game.cfg every second. A missing config is looked
    /// for once per TTL rather than on every poll; a user action always looks,
    /// and what it finds then serves the poll.
    #[test]
    fn test_a_missing_config_is_looked_up_once_per_ttl() {
        let lookup = Mutex::new(PathLookup::default());
        let probes = std::cell::Cell::new(0);
        let missing = || {
            probes.set(probes.get() + 1);
            None
        };
        let start = Instant::now();
        for second in 0..PATH_LOOKUP_TTL.as_secs() {
            let now = start + Duration::from_secs(second);
            assert!(matches!(
                cached_config_path_with(&lookup, now, missing),
                Err(GameConfigError::ConfigNotFound)
            ));
        }
        assert_eq!(probes.get(), 1, "one lookup serves a whole TTL of polls");
        let expired = start + PATH_LOOKUP_TTL;
        assert!(cached_config_path_with(&lookup, expired, missing).is_err());
        assert_eq!(probes.get(), 2, "an expired miss is looked up again");

        let found = PathBuf::from("game.cfg");
        let probe = || Some(found.clone());
        assert_eq!(look_up_config_path(&lookup, expired, probe).unwrap(), found);
        assert_eq!(
            cached_config_path_with(&lookup, expired, missing).unwrap(),
            found
        );
        assert_eq!(probes.get(), 2);
    }

    #[test]
    fn test_only_a_new_miss_is_worth_a_warning() {
        let mut lookup = PathLookup::default();
        let now = Instant::now();
        assert!(lookup.remember(None, now), "the first miss");
        assert!(!lookup.remember(None, now), "the same miss again");
        assert!(!lookup.remember(Some(PathBuf::from("game.cfg")), now));
        assert!(lookup.remember(None, now), "a miss after a hit");
    }

    #[test]
    fn test_missing_window_mode_is_unknown_until_explicit_temp_conversion() {
        let _cache_guard = lock_cache();
        for original in [
            "[General]\nWidth=1920\n[HUD]\nWindowMode=0\n",
            "[HUD]\nWindowMode=0\n",
        ] {
            let temp = TempDir::new().unwrap();
            let path = temp.path().join("game.cfg");
            fs::write(&path, original).unwrap();
            assert!(matches!(
                parse_game_config(&path),
                Err(GameConfigError::MissingWindowMode)
            ));
            assert!(set_borderless_at(&path).unwrap());
            assert_eq!(parse_game_config(&path).unwrap().window_mode, 2);
            assert!(fs::read_to_string(&path)
                .unwrap()
                .contains("[HUD]\nWindowMode=0"));
            assert_eq!(fs::read_to_string(backup_path(&path)).unwrap(), original);
        }
    }

    #[tokio::test]
    async fn test_cache_invalidation() {
        let _cache_guard = lock_cache();
        let temp_path = PathBuf::from("test_cache.cfg");
        let config1 = "[General]\nWindowMode=1\n";
        fs::write(&temp_path, config1).unwrap();

        let result1 = parse_game_config(&temp_path).unwrap();
        assert_eq!(result1.window_mode, 1);

        let config2 = "[General]\nWindowMode=2\n";
        fs::write(&temp_path, config2).unwrap();

        // The cache deliberately keeps the old value inside its TTL.
        let result2 = parse_game_config(&temp_path).unwrap();
        assert_eq!(result2.window_mode, 1);

        invalidate_cache();
        let result3 = parse_game_config(&temp_path).unwrap();
        assert_eq!(result3.window_mode, 2);

        invalidate_cache();

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_only_width() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWidth=1920\n";
        let temp_path = PathBuf::from("test_width_only.cfg");
        fs::write(&temp_path, test_config).unwrap();

        assert!(matches!(
            parse_game_config(&temp_path),
            Err(GameConfigError::MissingWindowMode)
        ));

        fs::remove_file(temp_path).ok();
    }
}
