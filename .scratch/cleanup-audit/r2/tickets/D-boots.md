# Ticket D-boots

## Owned paths
- `crates/companion-backend/src/recommendations/blitz.rs`
- `crates/companion-backend/src/mobalytics_direct.rs`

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
6. Write `.scratch/cleanup-audit/r2/reports/D-boots.md` with: `## Analysis` (what you verified, with file:line evidence),
   `## Done`, `## Deleted tests`, `## New or changed tests`, `## Needs the orchestrator`, `## Risks`.

## Decision
One shared boots id list for the Blitz and the Mobalytics provider — but only with ids that Data Dragon marks as boots, and with
a test. Today `recommendations/blitz.rs` has `BOOTS_IDS` with 9 ids, `mobalytics_direct.rs` has `BOOTS_IDS` with 20 ids (adds
2422, 3005, 3008, 3013, 3168, 3170, 3171, 3173, 3174, 3175, 3176). The third inline list in `lolalytics_direct.rs` (Arena) is
NOT part of this change.

## Change
1. Analyse first: (a) how each provider uses its list (Blitz: `boots_by_id` bucket built from item paths; Mobalytics: boots slot
   and the `1001 | 2422` starter rule) and what changes for Blitz when its list grows; (b) find proof in the repo for each of the
   20 ids that it is a boots item: Data Dragon item data with the tag `"Boots"` (search fixtures and goldens: `rg -l '"Boots"'`,
   item catalogs under `crates/*/tests`, `tools/preview`, `crates/companion-core/tests/golden`, embedded catalogs). Record per id:
   proven (file + evidence), or not provable from the repo.
2. Build ONE list `pub(crate) const BOOTS_IDS` in `mobalytics_direct.rs` (it stays there; `blitz.rs` imports it via
   `crate::mobalytics_direct::BOOTS_IDS`). It contains exactly the ids that are in today's Mobalytics list. Mobalytics behavior
   must not change at all.
3. Blitz: use the shared list ONLY for the ids you could prove as boots in step 1 plus its nine existing ids. If some of the 11
   extra ids are not provable, Blitz filters the shared list through an explicit, commented exclusion (or keeps a derived
   sub-list) so that it treats exactly {its 9 ids} ∪ {proven ids} as boots. State the final Blitz set in the report.
4. Tests (unit, in `blitz.rs`): a Blitz item path that contains a newly recognised boots id (e.g. a tier-3 boot) lands in the
   boots bucket; an unknown id still does not. Reuse the existing test helpers/fixtures of that file; no network.
5. Update the doc comments of both lists (why one list, where new boots are added).
