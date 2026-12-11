# Ticket D-trends

## Owned paths
- `crates/companion-backend/src/recommendations/trends.rs`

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
6. Write `.scratch/cleanup-audit/r2/reports/D-trends.md` with: `## Analysis` (what you verified, with file:line evidence),
   `## Done`, `## Deleted tests`, `## New or changed tests`, `## Needs the orchestrator`, `## Risks`.

## Decision
Remove the OP.GG **HTML fallback** of the champion trends. Today `fetch_champion_trends` takes `champion_id: Option<i64>`; only
when it is `None` on the ranked (Rift) path does it scrape the OP.GG page (`opgg_champion_trends` → `parse_opgg_trends`,
`opgg_role_population`, `json_array_at`, `data_arrays`, `json_number`, `take_series_near`, `normalize_patch_series`,
`normalize_game_length`, `trend_rate`, `trend_rank` … as far as they serve only that path). The app always sends the id
(`companion_core::trends` `FetchArgs.champion_id: i64`), so the fallback is dead in the product.

## Change
1. Analyse first: draw the call graph of `fetch_champion_trends` and mark every function and test that is reachable ONLY through
   the `champion_id == None` HTML path. Helpers that the API paths (`opgg_api_trends`, `checked_opgg_api_trends`, `build_trends`,
   Lolalytics, cache) also use stay.
2. Keep the public signature `fetch_champion_trends(..., champion_id: Option<i64>, ...)` exactly as it is (its caller in
   `inproc.rs` and the wire args are not yours). A request without `championId` now returns an `Err` with a clear English message
   (follow the style of the existing `id <= 0` rejection in the same function); it must not reach the network.
3. Delete the HTML path and everything only it used, including its unit tests (`trends_parser_*`, the `#[ignore]`d live test
   `live_champion_trends_top_and_adc_match_contract` if it only drives the HTML path — check) and now-unused imports.
4. Add one unit test: a request without champion id is rejected before any fetch (model it on the existing test for invalid ids,
   if there is one; it must not need the network).
5. Check `trends_cache_key`, `validate_trend_champion`, `cached_trends`: where `Option<i64>` only existed for the fallback and
   every remaining caller passes `Some`, simplify to `i64` INSIDE this file only.
6. Report every place outside your file that still describes the fallback (docs, README command table, comments in
   `companion-ipc/tests/trends.rs`, `companion-backend/tests/contract.rs`) under "Needs the orchestrator" with the exact sentence.
