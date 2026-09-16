//! Poison-Recovery für `Mutex`/`RwLock` — ersetzt `.lock().unwrap()`, das bei
//! einem Panic während gehaltenem Lock kaskadiert: jeder nachfolgende Zugriff
//! würde selbst wieder paniken (`PoisonError`), sobald ein einziger Task in
//! diesem Prozess je während eines Locks abgestürzt ist.
//!
//! Alle hier betroffenen Locks halten einfache Datenstrukturen (Optionen,
//! Maps, Vektoren, primitive Felder) ohne mehrschrittige Invarianten, die ein
//! Panic mitten in der Mutation ungültig lassen könnte — die Daten nach
//! Poisoning sind bestenfalls der letzte konsistente Stand, schlimmstenfalls
//! ein einzelnes veraltetes Feld, aber nie ein Sicherheits- oder
//! Speicherproblem (Rust garantiert das unabhängig vom Poisoning). Die Wiederherstellung
//! über den vergifteten Zustand hinweg zu lesen/schreiben ist daher sicherer als
//! die App auf diesem State dauerhaft zum Absturz zu bringen.

use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

pub(crate) trait LockExt<T> {
    /// Wie `Mutex::lock().unwrap()`, aber übernimmt bei einem vergifteten Lock
    /// die zuletzt geschriebenen Innendaten statt zu paniken.
    fn lock_recover(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub(crate) trait RwLockExt<T> {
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
        // lock_recover must not panic and must see the last write.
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
