# Error watcher for the Herdr session handoff

## Scope and acceptance criteria

Task: act as a persistent watcher in the Herdr session; when an agent stops due
to an error, poke it so it restarts; keep watching in the background
permanently.

Acceptance criteria:

- A watcher process runs detached from any agent session and survives the
  launching shell.
- Agents that stop with error output in their terminal tail are poked with a
  resume prompt.
- Agents whose CLI process crashed (pane back at a shell prompt) are restarted
  via `herdr agent start` and prompted to resume their claimed task.
- Clean, intentional stops are never touched; the watcher's own pane is never
  touched; repeated failures escalate to a logged human-decision line instead
  of infinite poking.

## Design and implementation decisions

- Node.js single-file watcher (`.agents/error-watcher.js`), matching the
  existing `.agents/autonomous-watcher.js` / `.agents/progress-monitor.js`
  precedent and the Orca infra layer described in `.agents/ORCA.md`.
- Detection is two-tier:
  1. **Error stop**: `herdr agent list` status in {done, blocked, idle} AND
     the last 25 lines of `herdr agent read` match strong error patterns
     (panic, traceback, non-zero exit, rate limit, 401/OAuth/token,
     ECONNREFUSED/RESET/ETIMEDOUT, "command not found", crash, ...).
     Action: `herdr agent prompt` with a resume-or-record-blocker nudge.
  2. **Hard crash**: agent gone from the pane (foreground process is a plain
     shell per `herdr pane process-info`) while last known status was
     working/blocked, or tail shows error patterns. Action:
     `herdr agent start <kind> --pane <pane>` + resume prompt.
- Safety rails: 5 min poke cooldown, 10 min restart cooldown, 3 strikes ->
  30 min pause + ESCALATION log line, recovery to `working` resets pressure,
  identical tail content (md5) is never poked twice, panes that disappear
  from the list are forgotten.
- Single instance via `.agents/error-watcher.lock` (pid liveness check).
- Launcher `.agents/start-error-watcher.ps1` is idempotent and starts the
  watcher detached (`Start-Process -WindowStyle Hidden`), so it keeps running
  after the starting session ends.

## Changed files

- `.agents/error-watcher.js` — the watcher itself (new).
- `.agents/start-error-watcher.ps1` — idempotent detached launcher (new).
- `.agents/ORCA.md` — capability table + section 1b documenting the watcher.
- `.agents/TASKS.md` — task row claimed/done.

## Verification

- `node --check .agents/error-watcher.js` — clean.
- One live cycle (`node .agents/error-watcher.js --once`): saw all 5 agent
  panes, recorded statuses, no false pokes (no error stops present).
- Launcher run: watcher started detached (pid recorded in lock file); after
  ~75s the state file showed 5 completed cycles, 0 list failures, process
  still alive.

## Manual review / rebuild steps

- Check status: `Get-Content .agents/error-watcher.log -Tail 20` and
  `Get-Content .agents/error-watcher.state.json`.
- Restart if ever dead: `pwsh -NoProfile -File .agents/start-error-watcher.ps1`
  (idempotent; use `-Force` to replace a stale lock).
- Test detection without touching real agents: run
  `node .agents/error-watcher.js --once --exclude-pane <your pane>` and
  inspect the log.

## Limitations and non-goals

- Error-pattern matching is heuristic; a novel error message that matches no
  pattern will not be poked (status-change logging still records it).
- The watcher does not re-claim or reassign tasks; a genuinely blocked agent
  is expected to record its blocker in `.agents/TASKS.md` per the poke text.
- It does not start agents in brand-new panes; it only restarts CLIs in
  panes that already exist and previously ran an agent.

## Integration notes and conflict map

- Infra-only change under `.agents/` + this handoff; no product code, no
  build impact, no merge conflicts expected.
- Complements `.agents/orca-watcher.sh` (stall detection); the two can run
  side by side since both are read-only against Herdr except for pokes.

## Reviewer checklist

- [ ] `.agents/error-watcher.js` parses (`node --check`).
- [ ] Lock file prevents double instances.
- [ ] Own pane (`HERDR_PANE_ID`) is excluded from all actions.
- [ ] ESCALATION path pauses the pane for 30 min after 3 failed attempts.
