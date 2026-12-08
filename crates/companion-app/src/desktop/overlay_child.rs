//! Process selection and crash-loop backoff, independent of storage and Windows.

use std::time::Duration;

/// Only an explicit environment opt-out disables the sole overlay renderer.
pub fn overlay_process_wanted(env: Option<&str>) -> bool {
    !env.is_some_and(|value| value.trim().eq_ignore_ascii_case("off"))
}

/// Records this death and returns the next pause (1, 2, then 5 seconds).
/// `deaths` counts deaths since the last child that lived at least 60 seconds;
/// that child's death starts the ladder again at one. `quick_deaths` counts
/// consecutive lifetimes below 10 seconds, resetting on any longer lifetime.
/// Five consecutive quick deaths stop restarts, including after spawn failures.
/// Shutdown stops restarts without recording another crash.
pub fn respawn_pause(
    deaths: &mut u32,
    quick_deaths: &mut u32,
    lived: Duration,
    stopping: bool,
) -> Option<Duration> {
    if stopping {
        return None;
    }
    if lived >= Duration::from_secs(60) {
        *deaths = 0;
    }
    *deaths = deaths.saturating_add(1);
    *quick_deaths = if lived < Duration::from_secs(10) {
        quick_deaths.saturating_add(1)
    } else {
        0
    };
    if *quick_deaths >= 5 {
        return None;
    }
    Some(Duration::from_secs(match *deaths {
        1 => 1,
        2 => 2,
        _ => 5,
    }))
}
