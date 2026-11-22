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

/// `mutex_created` is what `CreateMutex` reports: `true` when this call
/// created it, `false` when it already existed.
pub fn second_start(mutex_created: bool) -> InstanceRole {
    if mutex_created {
        InstanceRole::Primary
    } else {
        InstanceRole::Secondary
    }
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
#[cfg_attr(not(windows), allow(dead_code))]
pub const SHOW_RETRY: std::time::Duration = std::time::Duration::from_millis(100);

/// A second start keeps trying while the pipe is missing or busy.
pub fn retry_show(attempt: u32, pipe_missing_or_busy: bool) -> bool {
    pipe_missing_or_busy && attempt + 1 < SHOW_ATTEMPTS
}
