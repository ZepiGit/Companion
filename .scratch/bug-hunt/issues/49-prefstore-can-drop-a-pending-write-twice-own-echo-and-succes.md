# 49 — `PrefStore` can drop a pending write twice: own echo and success both remove one
Status: resolved
Severity: low
Kind: concurrency
Confidence: likely
Slice: CoreDomain
Type: task

- Location: `crates/companion-core/src/prefs.rs:404-412` (own echo does `queue.pop_front()`) and `:442-451` (`write_succeeded` removes by `seq`)
- What: each confirmed write is removed twice: once by its `storage_set` result (by seq) and once by its own `app-storage-changed` echo. The echo carries no seq, so it removes whatever entry is oldest. If the result arrives before the echo, which the app does not prevent (`companion-app/src/state.rs:168` and `:616` run on separate paths), the echo for write A removes the still-unsent write B. The pending guard for that key is then gone too early.
- Trigger: two quick writes A then B to one key. `Ok(A)` is handled, then echo(A) removes B. A foreign change to that key (another window, or a backend-owned write) arrives before B is persisted. It replaces the visible value; B is then persisted, and B's own echo is ignored. The UI keeps the foreign value while SQLite holds B, until the next change. The JS original had the same double removal.
- Fix sketch: put the write's seq into the event's `sourceId` (or a new field) and remove exactly that entry on echo. Alternatively, rely on only one of the two signals to retire a pending write.

## Comments

- 2026-12-03 — fixed: Per-key unechoed counter: an own echo retires only its own pending write.
