//! Poison recovery for `Mutex` and `RwLock`. Replaces `.lock().unwrap()`, which
//! would make every later access panic once one task panics while holding a lock.
//!
//! The locks covered here guard plain data (options, maps, vectors, primitive
//! fields) without multi-step invariants that a mid-mutation panic could break.
//! After poisoning the data is at worst a stale field. Rust memory safety does
//! not depend on poisoning, so recovering is safer than crashing the app.

use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

// `pub` instead of `pub(crate)`: companion-win reaches the helpers through the
// backend crate root (`companion_backend::lock_ext`) to lock the same fields.
pub trait LockExt<T> {
    /// Like `Mutex::lock().unwrap()`, but returns the last written data on a
    /// poisoned lock instead of panicking.
    fn lock_recover(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub trait RwLockExt<T> {
    fn read_recover(&self) -> RwLockReadGuard<'_, T>;
    fn write_recover(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T> RwLockExt<T> for RwLock<T> {
    fn read_recover(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_recover(&self) -> RwLockWriteGuard<'_, T> {
        self.write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic;
    use std::sync::Arc;

    #[test]
    fn lock_recover_survives_poisoning() {
        let m = Arc::new(Mutex::new(1));
        let m2 = m.clone();
        let _ = panic::catch_unwind(move || {
            let mut guard = m2.lock().unwrap();
            *guard = 2;
            panic!("simulated panic while holding lock");
        });
        assert!(m.is_poisoned());
        assert_eq!(*m.lock_recover(), 2);
    }

    #[test]
    fn read_write_recover_survive_poisoning() {
        let l = Arc::new(RwLock::new(1));
        let l2 = l.clone();
        let _ = panic::catch_unwind(move || {
            let mut guard = l2.write().unwrap();
            *guard = 2;
            panic!("simulated panic while holding write lock");
        });
        assert!(l.is_poisoned());
        assert_eq!(*l.read_recover(), 2);
        *l.write_recover() = 3;
        assert_eq!(*l.read_recover(), 3);
    }
}
