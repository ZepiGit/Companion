# Ticket W0-A: scoreboard probe (item diff in the Tab scoreboard)

## Owned paths
- `crates/companion-backend/src/scoreboard_probe.rs` (only this file)

## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root is the current working
directory. Crates: `companion-core` (pure logic), `companion-backend` (LCU, live client, providers, SQLite), `companion-app`
(Dioxus app, OWN cargo workspace, depends on core, ipc, backend, overlay, win), `companion-overlay` (egui overlay, depends on core, ipc),
`companion-ipc` (wire contract), `companion-win` (Win32 layer, depends on backend, ipc). The same app crate also builds for wasm
(`#[cfg(target_arch = "wasm32")]`) for the preview/Playwright suite. `#[cfg(windows)]` code is live product code.

You implement findings of a read-only cleanup audit that the audit lead verified against the code at commit `5d12682`.
Three commits landed since, so line numbers may have shifted and locations are often truncated ("…"): locate every item by its
symbol names. The items below are grouped by file. The same issue is often reported by several auditors; treat those as one item.


## Background
The item diff paints into the game's Tab scoreboard. Its placement is learned by `scoreboard_probe.rs`: a key edge from
`hold_keys` calls `on_key`, which starts a capture thread; two agreeing detections are persisted under the storage key
`scoreboardGeometry_v1`, in a map keyed by `cache_key` = client size × HUD scale × patch `major.minor`.

In a live game on 2026-12-10 (build 49, Summoner's Rift, 2560×1440) the panel was on and Tab was held with the scoreboard open,
yet no capture started, nothing was logged and nothing was stored. Read-only trace: `ProbeState::press` requires
`cache_key.is_some()`. The key needs a patch; `on_live` takes it from `context["gamePatch"]`, which
`live_client.rs::live_context_bound` fills from the live client's `gameData.gameVersion`/`gamePatch` or, only when the game id is
bound to the LCU queue, from `queue.game_patch`. The live client of that game sent no `gameVersion`, `gameId` or `queueId`.
With `gamePatch` null the key is `None` for the whole session and every key press returns silently. This cause is an inference
from the code plus the observed absence of any log and storage row; it was not observed directly.

## Changes (all in `scoreboard_probe.rs`)

### 1. One diagnostic log line per blocked precondition (finding F2)
Every precondition in `on_key`/`press` fails silently today. On a key-down edge of the probe key, when the panel is enabled and
not yet confirmed and not busy, but a precondition is missing, log one `tracing::warn!` per probe session and reason, in the style of
the existing German lines (for example `Scoreboard-Erkennung übersprungen grund=… patch=… massstab=… client=…x… sitzung=…`).
Reasons that must be distinguished: no cache key (say which part is missing: patch, HUD scale, client rectangle), no session,
not in game, overlays disabled. Do NOT log for: key up, another key, panel disabled by the user, already confirmed, busy.
The "already logged" memory resets wherever `failure_logged` resets today (new session, changed geometry key). No log spam: a held
or repeatedly pressed key logs each reason once per session.
Also add one `tracing::info!` when a geometry is persisted (cache key in the line), because the success path is silent today.
Make the decision testable: let the gate return a small private enum (start / blocked with reason / ignore) instead of a bare bool,
and keep `press`'s existing edge semantics exactly (the three existing tests about `press` and `learn` must keep passing unchanged
in what they assert; adapt only the call syntax if the return type changes).

### 2. Patch fallback for the cache key (finding F1)
When the live context provides no patch that yields a cache key, use the game patch the LCU reports:
`crate::lcu_client::lcu_get(&lcu, "/lol-patch/v1/game-version")` (read-only GET, already used by `augment_overlay.rs`) parsed with
`crate::augment_overlay::reported_game_patch` (already `pub(crate)`, returns `major.minor`). Read how `augment_overlay.rs::startup_patch`
calls both, including its timeout, and follow that pattern. `lcu_client.rs` and `augment_overlay.rs` are NOT yours to edit.
Requirements:
- The patch from the live context always wins when it yields a cache key. The fallback is used only when it does not.
- The fallback is requested at most once at a time, only while a probe session exists and an LCU connection is known
  (`state.current_lcu`), from the async context `on_live` runs in (see how other backend modules spawn async work from `Handle`;
  do not block the live poll). A failed or empty answer may be retried no sooner than 30 seconds later. The result is dropped when
  the probe session changed in the meantime (compare the session string or generation captured at request time).
- The fallback patch lives in `ProbeState` and is cleared with the session. When it arrives, the geometry key is refreshed and the
  state is published exactly as a changed live context would do (`refresh_geometry` + `publish`).
- No guessing: never derive a patch from Data Dragon or a constant. If neither source has a patch, the key stays `None` and
  change 1 logs it.
- The cache key format and the storage key do not change.

### 3. Do not wipe the stored placements after a read error (audit finding, data loss)
In `finish`, the stored map is read with `.ok().flatten()…unwrap_or_default()` and then written back with only the new entry. A
failed read therefore deletes every other stored placement. Fix:
- read error from storage → do not write, log a `tracing::warn!` once, keep the in-memory confirmed geometry and still publish;
- no stored row → start from an empty map (today's behavior);
- stored text that does not parse → it is unreadable for `refresh_geometry` too, so replace it with the new entry and warn.
Extract the merge into a pure private function (`Result<Option<String>, String>` + key + geometry → text to store, or an error)
and unit-test the three cases plus "existing other entries survive".

## Tests to add (unit tests in the same file, deterministic, no real capture)
- gate decision: each blocked reason, the ignore cases, and that each reason is reported once per session;
- patch precedence: live patch wins; fallback used when the live patch is missing or not `major.minor`; no key without both;
- stale fallback result (session changed) is dropped;
- the merge function cases from change 3.
Use the existing `crate::host::fake` helpers the file's tests already use where a handle is needed.

## Report
Write `.scratch/cleanup-audit/reports/W0-A.md` and repeat a short summary as your final answer: what changed per change 1–3, the new
tests by name, anything you could not do and why, and the checks the orchestrator should run. Rules: only the owned file, no builds,
tests, formatters or writing git commands, English comments that explain why, no ticket ids in code, log texts German like the
existing ones. Do your own searches; do not spawn other agents.
