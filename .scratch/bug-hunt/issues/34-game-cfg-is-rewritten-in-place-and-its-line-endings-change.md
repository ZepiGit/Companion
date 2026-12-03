# 34 — game.cfg is rewritten in place, and its line endings change
Status: resolved
Severity: low
Kind: bug
Confidence: confirmed (traced)
Slice: BackendPersistence
Type: task

- Location: crates/companion-backend/src/game_config.rs:335-362
- What: `tokio::fs::write(config_path, lines.join("\n"))` truncates the user's file and writes it again. It does not use a temp file plus rename, even though `settings.rs::atomic_write` already does exactly that. `content.lines()` also strips the CRLF endings, the file is joined with LF, and the trailing newline is lost.
- Trigger: A crash, kill or AV lock in the middle of the write leaves `game.cfg` empty or partial, and League then regenerates defaults. Every successful toggle also converts the file from CRLF to LF.
- Fix sketch: Reuse the temp-file, fsync and rename pattern from `settings.rs`. Keep the original line separator and the trailing newline.

## Comments

- 2026-12-03 — fixed: game.cfg written via atomic_write; line endings and trailing newline kept.
