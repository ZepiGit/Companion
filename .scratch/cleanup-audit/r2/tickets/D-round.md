# Ticket D-round

## Owned paths
- (you determine them in the analysis: every file that defines or should call a JS-style rounding helper, in `crates/companion-core/src` and `crates/companion-overlay/src` — list them in the report before editing)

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
6. Write `.scratch/cleanup-audit/r2/reports/D-round.md` with: `## Analysis` (what you verified, with file:line evidence),
   `## Done`, `## Deleted tests`, `## New or changed tests`, `## Needs the orchestrator`, `## Risks`.

## Decision
One JS-faithful rounding function everywhere. JavaScript `Math.round(x)` rounds halves toward +infinity (`-2.5 → -2`,
`2.5 → 3`, `-0.4 → -0`), Rust `f64::round` rounds halves away from zero (`-2.5 → -3`). The repo has several private `js_round`
copies in `companion-core` (and one in `companion-overlay/src/layout.rs`) in up to three semantics, and at least two places
(`overlay/panels.rs`, `overlay/jungler.rs` in core) that port JS `Math.round` but call `f64::round`.

## Change
1. Analyse first: list every definition (`rg -n "fn js_round|fn round_half|Math.round" crates`) with its exact semantics for the
   inputs `2.5, -2.5, 0.5, -0.5, -0.4, NaN, ±Infinity, 1e20, -0.0` (read the code; tabulate in the report), every call site, and
   every `.round()` call whose comment or surrounding code says it ports JS `Math.round`.
2. Put ONE canonical `pub fn js_round(x: f64) -> f64` into `crates/companion-core/src/js_value.rs` (the existing home of the
   JS-semantics helpers; if a correct public one already exists in `format.rs` or elsewhere, keep that one as canonical and do
   not add a second). Semantics exactly `Math.round`: `(x + 0.5).floor()` is NOT enough for large values and for values just
   below .5 (e.g. 0.49999999999999994) — implement it correctly (e.g. `let r = x.round(); if r - x == 0.5 && x < 0.0 ... ` or
   floor-based with the tie rule) and keep NaN/Infinity/-0.0 behavior of JS. Add a table test for the inputs above.
3. Replace every private copy by the canonical function. For a copy whose semantics differ from `Math.round` and for the
   `f64::round` sites that port `Math.round`: switch them too — this is the decided behavior change (only negative halves change).
   Callers that need an integer keep their own cast.
4. HARD LIMIT: golden files and snapshots must stay byte-identical; you cannot run them, so for every switched site state in the
   report which inputs can be negative halves there (pixel coordinates, deltas, percentages …) and which golden/snapshot test
   covers the site. If a site's value can never be negative, say so.
5. `companion-overlay` depends on `companion-core`: its copy in `layout.rs` calls the core function.
6. Do not touch rounding that is not a `Math.round` port (banker's rounding, `toFixed`, integer division, egui pixel snapping
   that has no JS origin).
