//! Re-export of the lock-poison recovery traits, moved to `companion-backend`
//! (ticket 40). The traits are `pub` there so this module can hand them to the
//! same `use crate::lock_ext::…` call sites as before.
pub use companion_backend::lock_ext::{LockExt, RwLockExt};
