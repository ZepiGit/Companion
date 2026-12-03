# 35 — `Storage::is_initialized` reports false forever once the connection mutex is poisoned
Status: resolved
Severity: low
Kind: bug
Confidence: confirmed (traced)
Slice: BackendPersistence
Type: task

- Location: crates/companion-backend/src/storage.rs:461-463
- What: `self.connection.lock().map(|g| g.is_some()).unwrap_or(false)`. Every other accessor uses `lock_recover()`, and the test `storage_survives_poisoned_connection_lock` shows recovery after a poison is intended. A std mutex stays poisoned, so after any panic inside a `with_connection` closure (27 call sites outside storage.rs), `is_initialized()` returns false for good. Storage itself keeps working.
- Trigger: After such a panic, every later `storage_initialize` loops for 60 s and fails with "SQLite-Speicher Time-out" (`inproc.rs:648-659`). `storage_initialize` is on the overlay process's allowed command list, so this hits any overlay reconnect. `desktop/host.rs:640` `wait_for_native` also waits 60 s and then decides "not native".
- Fix sketch: `self.connection.lock_recover().is_some()`.

## Comments

- 2026-12-03 — fixed: is_initialized uses lock_recover.
