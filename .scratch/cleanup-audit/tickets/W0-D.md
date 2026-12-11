# Ticket W0-D: guard test for LCU write calls

## Owned paths
- `crates/companion-backend/tests/lcu_write_guard.rs` (new file; nothing else)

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
The app is strictly read-only towards the game client, with one user-triggered opt-in: importing a rune page and summoner spells.
Today exactly three write calls to the LCU exist, all in `crates/companion-backend/src/game_watcher.rs`, issued through the
`LcuWriteApi` trait and the functions `lcu_post`, `lcu_delete`, `lcu_patch`: POST `/lol-perks/v1/pages`,
DELETE `/lol-perks/v1/pages/{id}`, PATCH `/lol-champ-select/v1/session/my-selection`. No test prevents a new write path.

## Change
Add an integration test file that fails when a new LCU write path appears. It reads the Rust sources from disk
(`env!("CARGO_MANIFEST_DIR")`, walk `src/` of `companion-backend` and, via `..`, of `companion-win`, `companion-overlay`,
`companion-ipc` and `companion-app`). Read `game_watcher.rs`, `lcu_client.rs`, `live_client.rs`, `local_http.rs` first and derive the
exact inventory from the code; assert at least:
1. `lcu_post`, `lcu_delete`, `lcu_patch` and `LcuWriteApi` are defined in `game_watcher.rs` and named in no other source file of any crate.
2. Inside `game_watcher.rs` the write methods are invoked at exactly the three known call sites with exactly the three endpoint
   literals above (compare the endpoint strings, not line numbers).
3. No other backend source file that talks to the local game client (files that build a `https://127.0.0.1:` URL, use `lcu.port`,
   `local_client()` or the live client port) contains an HTTP write verb on a request builder (`.post(`, `.put(`, `.patch(`,
   `.delete(`, `Method::POST|PUT|PATCH|DELETE`, `.request(`). Provider code that posts to public APIs (for example the GraphQL
   call in `mobalytics_direct.rs`) is not a game-client write: keep it out of scope by the criterion above, not by a file allow-list
   that would also hide a future LCU call in that file.
4. `companion-win`, `companion-overlay`, `companion-ipc` and `companion-app` sources contain none of the names from point 1.
Failure messages must name the file and line and say that a new write path needs an explicit product decision (docs/DECISIONS.md D-01).
Strip nothing clever: plain line scanning is enough; ignore lines inside `#[cfg(test)]` modules only if you need to, and say so in
a comment. The test must pass on the current code and must fail if, for example, a line `lcu_post(&lcu, "/lol-lobby/v2/lobby", &body)`
is added to `lcu_client.rs` (reason it through; do not run anything).
Use only `std` (no new dependencies). English comments that explain why. No builds, tests, formatters or writing git commands.

## Report
Write `.scratch/cleanup-audit/reports/W0-D.md` and repeat a short summary as your final answer: the inventory you found (file,
function, endpoint), the assertions, and what the orchestrator should run.
