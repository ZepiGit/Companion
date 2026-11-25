//! Lifetime of the overlay child, as decisions the host and the overlay page
//! both follow.
//!
//! The child is bound to this process: quit ends it, and a child that dies
//! before the pipe connects does not hold the next start. The overlay page
//! ends its window when the host pipe closes.

/// What the host does with one overlay start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildWatch {
    /// The process is in the kill-on-close job before `accept` returns.
    BoundBeforeConnect,
    /// The child ended, or the handshake failed. The next start may begin.
    Ended,
}

/// `bound` is true once the child is in the job. `connected` is true once
/// `accept` returned. A child that exits before the connect is still `Ended`:
/// the host must not keep waiting on that pid.
pub fn watch_child(bound: bool, connected: bool, child_exited: bool) -> ChildWatch {
    if child_exited || !connected {
        return ChildWatch::Ended;
    }
    if bound {
        ChildWatch::BoundBeforeConnect
    } else {
        ChildWatch::Ended
    }
}
