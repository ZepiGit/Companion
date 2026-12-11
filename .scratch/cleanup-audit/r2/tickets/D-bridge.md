# Ticket D-bridge

## Owned paths
- `crates/companion-backend/src/startup.rs`
- `crates/companion-backend/src/native_overlay_bridge.rs`

## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root = current working directory.
Crates in dependency order: `companion-core`, `companion-ipc`, `companion-backend`, `companion-win`, `companion-overlay`,
`companion-app` (own cargo workspace; also builds for wasm). Two cleanup rounds already landed; locate everything by symbol name.
The project owner decided this change explicitly; it is the only behavior change you may make.

## General rules (binding)
1. Edit only the files listed under "Owned paths" (plus new test code inside them). Other agents work on other files at the same
   time. If the change needs another file, stop at that boundary and report it under "Needs the orchestrator".
2. Never touch: IPC command/event names, payload JSON shapes, storage keys, SQLite `MIGRATIONS`, CLI flags, golden and snapshot
   files, the LCU write path, dependency manifests.
3. No builds, tests, linters, formatters or writing git commands; you cannot compile, so re-read every edit and search every
   changed symbol across the whole repo (all crates `src` + `tests`, `tests/preview`, `tools`). Do not spawn other agents.
4. Comments are English and explain why; no ticket ids in code. Keep unrelated code untouched.
5. Remove what the change makes obsolete completely (helpers, imports, tests that test only removed code — list each deleted
   test by name with the reason). Never delete or weaken any other test.
6. Write `.scratch/cleanup-audit/r2/reports/D-bridge.md` with: `## Analysis` (what you verified, with file:line evidence),
   `## Done`, `## Deleted tests`, `## New or changed tests`, `## Needs the orchestrator`, `## Risks`.

## Decision
The native-renderer bridge (`native_overlay_bridge.rs`: a pipe server for the frozen DirectX renderer under `native-overlay/`)
is started on every app start by `startup.rs` (`crate::native_overlay_bridge::start(handle.clone())`), although nothing shipped
starts that renderer. From now on it starts ONLY when the environment variable `COMPANION_NATIVE_BRIDGE` is set to `1`.
The code, the IPC command `publish_native_overlay_minimap`, the pipe format and `native-overlay/` stay unchanged.

## Change
1. Analyse first: what `start` spawns (threads/tasks, pipe names), what else touches the bridge when it never started
   (`record_live` from `host.rs`, `publish_native_overlay_minimap` from `inproc.rs`, `NativeOverlayBridge` state, `invalidate`):
   show that each of these is harmless without a running server (no blocking, no unbounded growth, no error surfaced to the user).
   If one of them is not harmless, describe the minimal guard INSIDE `native_overlay_bridge.rs` and add it.
2. In `startup.rs`: start the bridge only if the variable is exactly `1`. Read it through a small pure function
   (`fn native_bridge_enabled(value: Option<&str>) -> bool`) so it is unit-testable; follow how the repo reads
   `COMPANION_OVERLAY` (search `COMPANION_OVERLAY`) for style. Log one info line when the bridge starts because of the switch
   (same logging macro and German log style as the neighbouring lines); log nothing when it stays off.
3. Tests: unit test for the pure function (unset, empty, `0`, `1`, `true`, ` 1 `). Existing bridge tests call the bridge
   directly and must keep working unchanged; check that no test relies on `startup` starting it.
4. Update the module doc of `native_overlay_bridge.rs` and the comment at the call site: opt-in, why (frozen renderer, no shipped
   consumer), how to enable.
5. Report under "Needs the orchestrator" the README/docs sentences that must mention the switch (search `native-overlay`,
   `publish_native_overlay_minimap`, `COMPANION_OVERLAY` in `README.md`, `docs/`, `native-overlay/README.md`,
   `native-overlay/build.ps1`, CI workflow) — do not edit them.
