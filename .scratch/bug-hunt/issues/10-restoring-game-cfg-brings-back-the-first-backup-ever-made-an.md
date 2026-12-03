# 10 — Restoring game.cfg brings back the first backup ever made and throws away later settings
Status: resolved
Severity: medium
Kind: bug
Confidence: confirmed (traced)
Slice: BackendPersistence
Type: task

- Location: crates/companion-backend/src/game_config.rs:325-330, 369-385
- What: `set_borderless_at` writes a backup only when none exists: `if !backup_path.exists() { tokio::fs::copy(config_path, &backup_path) }`. `restore_original_config` does `fs::copy(&backup_path, &config_path)` and leaves the backup in place. So the backup is never refreshed. Every later restore overwrites the whole `game.cfg` with the copy from the very first borderless switch. That covers all `[General]`, `[HUD]` and sound/interface settings, not just `WindowMode`.
- Trigger: The user clicks "borderless" (backup made with WindowMode=0). Weeks later they change graphics or HUD settings in game, then click "restore" (`inproc.rs:366` → `shell_commands::restore_game_config`). Every setting changed since the first click is reverted. Using borderless and restore again repeats it, because the stale backup is never replaced.
- Fix sketch: On restore, only set `WindowMode` back to the original value, which is the only key this code changes. Or refresh the backup on each borderless switch and delete it after a successful restore.

## Comments

- 2026-12-03 — fixed: Restore writes back only WindowMode; backup refreshed per switch and removed after restore. Four game_config tests.
