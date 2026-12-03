# 06 — Settings import leaves the app's storage mirror stale, and later edits overwrite the imported data
Status: resolved
Severity: medium
Kind: contract
Confidence: confirmed (traced)
Slice: AppPages
Type: task

- Location: crates/companion-app/src/settings/backup.rs:110-134; companion-backend/src/inproc.rs:540-548; companion-backend/src/storage.rs:552-641; consumers such as data/builds.rs:270-290 and state.rs:367-373
- What: `import()` calls `ImportSettings` and only shows a status line. `import_entries` writes SQLite in one transaction (replace mode also runs `DELETE FROM app_state`) but publishes no `app-storage-changed`. The app's `PrefStore` mirror is only filled by `storage_initialize` at boot. After an import the UI keeps showing the old settings, and every read-modify-write path works on stale data:
  - `store_builds::dispatch` reads `builds_v2` from the mirror and writes the whole document back.
  - The favorites, recents and skill-order helpers do the same.
  - `store_set` skips the write when the new value equals the stale mirror value, so SQLite can keep a value the UI no longer shows.
- Trigger: restore a backup in Replace or Merge mode that contains `builds_v2`, then edit any build. The pre-import builds plus the edit are written back, and the imported builds are lost. The old JS UI had the same gap, so this is inherited, not new.
- Fix sketch: after a successful import, re-run `storage_initialize` and replace the mirror (or have the backend publish a change for every imported or deleted key). Until then, block writes.

## Comments

- 2026-12-03 — fixed: state.rs reload_storage re-reads storage_initialize after an import and adopts the snapshot (in-flight local writes win). Tests in settings_backup + state.
