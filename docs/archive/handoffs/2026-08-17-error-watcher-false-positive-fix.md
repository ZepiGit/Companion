# Error-watcher false-positive poke loop fix

## Scope and acceptance criteria

Fix `.agents/error-watcher.js` so it stops re-poking healthy agents forever.
Acceptance: a pane whose terminal tail merely *discusses* errors (e.g. a
session debugging rate limits) is poked at most `ESCALATE_AFTER` (3) times,
then left quiet for 6h; a genuinely recovered pane regains full protection.

## Root cause

The watcher pokes any `idle`/`done`/`blocked` pane whose last 25 lines match
`ERROR_PATTERNS` (which includes `rate.?limit(ed)?`, `429`, `quota ...`).
Two defects made this self-perpetuating:

1. **Self-match.** `POKE_PROMPT` itself contains the phrase "rate limit", and
   healthy sessions that discuss errors match the patterns too. Once poked, a
   pane's tail permanently matches.
2. **Defeated loop-breakers.**
   - Dedup hashed the *full tail* (`hash(t)`), but each poke appends text, so
     the hash changed every cycle and dedup never fired.
   - The `working`-transition reset cleared `pokes`, `escalatedUntil` and
     `lastTailHash`. But each poke *causes* a `working` transition (the agent
     responds), so the escalation counter never reached `ESCALATE_AFTER`.

Observed in `.agents/error-watcher.log`: `w38:p1` poked at 23:50, 23:58,
00:05 — every cycle, forever.

## Design and implementation decisions

- `stripOwnPrompts(text)`: removes `POKE_PROMPT`/`RESTART_PROMPT` verbatim and
  drops lines beginning with `Watchdog:` before matching/hashing. Applied in
  `readTail()` so both the error-match and the dedup hash see cleaned text.
- `working` transition now resets only `restarts` (crash recovery), not poke
  backoff. Poke backoff is reset on a **clean settle** instead: `done`/`idle`
  with no error in tail (`status !== 'blocked'`).
- Poke escalation now goes quiet for `POKE_GIVEUP_MS` (6h) instead of the
  30-min `ESCALATION_PAUSE_MS`, because a healthy-but-matching pane would
  otherwise resume the loop after 30 min. Restart escalation keeps 30 min.

## Changed files

- `.agents/error-watcher.js` — the only file changed.
  - Added `POKE_GIVEUP_MS` constant.
  - Added `stripOwnPrompts()`; wired into `readTail()`.
  - `working`-transition reset narrowed to `restarts` only.
  - Clean-settle branch resets `pokes`/`escalatedUntil`/`lastTailHash`.
  - `poke()` escalation uses `POKE_GIVEUP_MS`.

## Verification

- `node --check .agents/error-watcher.js` → passes.
- Watcher restarted via `pwsh -NoProfile -File .agents/start-error-watcher.ps1 -Force`
  → running detached (pid 29160), lock file updated, log shows
  `error-watcher started pid=29160 ... exclude=w38:p1`.
- Post-restart agent sweep: 0 blocked agents; router (pid 19940) still
  listening on 15722.

## Limitations and non-goals

- Did not change `ERROR_PATTERNS` themselves; they remain broad by design.
  The fix targets the loop mechanics, not pattern sensitivity.
- `stripOwnPrompts` matches the exact prompt strings; if `POKE_PROMPT` is
  edited later, keep it in sync (the `Watchdog:` line filter is the fallback).

## Integration notes

- Single-file change on `main` (infra fix, not product code). Commit `83b00bf`.
- No merge conflicts expected; no other file references the changed internals.

## Reviewer checklist

1. `node --check .agents/error-watcher.js` passes.
2. Confirm `readTail()` calls `stripOwnPrompts()`.
3. Confirm the `working`-transition reset no longer clears `pokes`.
4. Confirm clean-settle branch resets poke backoff only when `status !== 'blocked'`.
5. Watch `.agents/error-watcher.log`: a healthy pane should not be re-poked
   every cycle; escalation should log "going quiet 360 min".
