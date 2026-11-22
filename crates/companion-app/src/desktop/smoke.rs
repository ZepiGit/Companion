//! The `--smoke` exit.
//!
//! The CI job starts the exe and expects exit 0 once the window has rendered.
//! The delay is long enough for a CDP client to attach and read the page, and
//! short enough that the job does not wait on a stuck process.

use std::time::Duration;

/// How long `--smoke` waits after the first render before it exits 0.
pub fn smoke_exit_after() -> Duration {
    Duration::from_secs(5)
}
