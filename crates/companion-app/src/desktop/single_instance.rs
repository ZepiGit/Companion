//! One running instance.
//!
//! The first start owns a named mutex. A second start finds it taken, writes
//! one fixed message on the first instance's pipe and exits. The first
//! instance reads that message and brings its window forward. Nothing else
//! travels over the pipe, so a stray writer cannot drive the app.

/// What a start is, once the mutex has been looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceRole {
    /// This process owns the instance. It listens for [`SHOW_MESSAGE`].
    Primary,
    /// Another process already owns it. This one only sends [`SHOW_MESSAGE`].
    Secondary,
}

/// The single line a secondary start writes. Matched in full, so a longer or
/// different payload is ignored.
pub const SHOW_MESSAGE: &str = "show";

/// The instance mutex of a normal start.
const MUTEX_NAME: &str = r"Local\LoLCompanion.SingleInstance";

/// The show pipe of a normal start.
const SHOW_PIPE_NAME: &str = r"\\.\pipe\LoLCompanion.Show";

/// The mutex and the show pipe for this start. A start with
/// `COMPANION_DATA_DIR` keeps all of its files under that directory, so it is
/// its own instance: both names carry a hash of the directory. A smoke or
/// measurement run then neither exits into a running Companion nor brings its
/// window forward. Without the override both names are the shipped ones.
pub fn instance_names(data_dir_override: Option<&str>) -> (String, String) {
    match data_dir_override.filter(|dir| !dir.is_empty()) {
        None => (MUTEX_NAME.to_owned(), SHOW_PIPE_NAME.to_owned()),
        Some(dir) => {
            let scope = fnv1a64(dir.as_bytes());
            (
                format!("{MUTEX_NAME}.{scope:016x}"),
                format!("{SHOW_PIPE_NAME}.{scope:016x}"),
            )
        }
    }
}

/// FNV-1a: a stable hash without a dependency. It only separates names; it is
/// not a security boundary (the pipe refuses remote clients either way).
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Whether `bytes` are the show request, with or without the trailing newline
/// a pipe writer appends.
pub fn is_show_request(bytes: &[u8]) -> bool {
    let text = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    text == SHOW_MESSAGE.as_bytes()
}

/// How many times a second start opens the show pipe before it gives up.
///
/// The first process creates the mutex, then the pipe. A second start that
/// lands in that window, or while the pipe's one instance is taken, must
/// retry. One attempt that ignores the error exits without a show request.
pub const SHOW_ATTEMPTS: u32 = 50;

/// Pause between show-pipe attempts. Fifty attempts cover the boot window
/// without holding a second start open for long. The Windows pipe loop is
/// the only caller; the rule tests assert the count, not the pause.
#[cfg(windows)]
pub const SHOW_RETRY: std::time::Duration = std::time::Duration::from_millis(100);

/// A second start keeps trying while the pipe is missing or busy.
pub fn retry_show(attempt: u32, pipe_missing_or_busy: bool) -> bool {
    pipe_missing_or_busy && attempt + 1 < SHOW_ATTEMPTS
}

/// The Win32 code behind a failed call.
///
/// The `windows` crate reports every failure as an `HRESULT`, even for APIs
/// whose natural result is a Win32 code. That code sits in the low 16 bits,
/// and it is the only thing that says *why* the call failed. An `io::Error`
/// built any other way (`io::Error::other(error.to_string())`) has
/// `kind() == Other` and `raw_os_error() == None`, so a caller cannot tell
/// "the pipe is not there yet" from "access denied".
pub fn win32_error_code(hresult: i32) -> i32 {
    hresult & 0xFFFF
}

/// A failed Win32 call as an `io::Error` that keeps its code, which is what
/// [`pipe_missing_or_busy`] reads back.
pub fn win32_io_error(hresult: i32) -> std::io::Error {
    std::io::Error::from_raw_os_error(win32_error_code(hresult))
}

/// A failed show-pipe open a second start may retry.
///
/// `ERROR_FILE_NOT_FOUND` (2) is the window between the first process taking
/// the mutex and creating the pipe; `ERROR_PIPE_BUSY` (231) is its one
/// instance being taken. Every other failure would repeat unchanged, so the
/// loop must stop instead of holding the second start open.
pub fn pipe_missing_or_busy(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(231)
}
