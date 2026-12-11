# W0-D report: guard test for LCU write calls

## Changed files

- Added `crates/companion-backend/tests/lcu_write_guard.rs` (404 lines, std-only).
- Added this report. Nothing else edited; no lines removed anywhere.
- No builds, tests, linters, formatters or git commands were run (per ticket);
  the failure example below is reasoned through, not executed.

## Inventory found in the current code (all in `crates/companion-backend/src/game_watcher.rs`)

| Helper (definition) | Reqwest builder inside the helper | Trait dispatch (`HttpLcuWriteApi`) | Only call site | Endpoint literal |
|---|---|---|---|---|
| `lcu_post` :112 | `.post(format!("https://127.0.0.1:{}{}", lcu.port, path))` :115 | `lcu_post(self.lcu, path, body)` :169 | `api.post("/lol-perks/v1/pages", &body)` in `import_runes_with` :948 | `/lol-perks/v1/pages` |
| `lcu_delete` :122 | `.delete(format!("https://127.0.0.1:{}{}", lcu.port, path))` :125 | `lcu_delete(self.lcu, path)` :173 | `api.delete(&format!("/lol-perks/v1/pages/{id}"))` in `import_runes_with` :965 | `/lol-perks/v1/pages/{id}` |
| `lcu_patch` :131 | `.patch(format!("https://127.0.0.1:{}{}", lcu.port, path))` :138 | `lcu_patch(self.lcu, path, body)` :177 | `api.patch("/lol-champ-select/v1/session/my-selection", &body)` in `import_spells_with` :982 | `/lol-champ-select/v1/session/my-selection` |

Supporting facts verified by reading `game_watcher.rs`, `lcu_client.rs`,
`live_client.rs` and `local_http.rs` plus greps over all crate `src/` trees:

- `trait LcuWriteApi` :147 (with `get`/`post`/`delete`/`patch`); the public
  entry points `import_runes`/`import_spells` pass `&HttpLcuWriteApi { lcu }`.
- The names `lcu_post`, `lcu_delete`, `lcu_patch`, `LcuWriteApi` occur in no
  other `src/` file of companion-backend, companion-win, companion-overlay,
  companion-ipc or companion-app. Inside `game_watcher.rs` they also occur in
  the `#[cfg(test)]` mock (`MockLcuApi`), which the guard ignores (below).
- Write verbs in backend `src/`: only the six lines above in
  `game_watcher.rs`, the provider GraphQL `.post(GQL_ENDPOINT)` in
  `mobalytics_direct.rs`:194 (no local-client marker, hence out of scope by
  criterion, not by allow-list), and `.request(` on a window config in
  `overlay_window.rs` tests (not a local-client file).

## Assertions (3 tests)

The test walks `src/` of companion-backend and, via `..`, of companion-win,
companion-overlay, companion-ipc and companion-app (`CARGO_MANIFEST_DIR` +
parent). It scans production lines only: lines inside a `#[cfg(test)]`
`mod` are skipped by a plain brace count (stated in a comment; the mock
implements the trait without network access). Failure messages always name
file and line and state that a new write path needs an explicit product
decision (docs/DECISIONS.md D-01).

1. `write_api_names_are_confined_to_game_watcher` — definitions
   (`fn lcu_post(`, `fn lcu_delete(`, `fn lcu_patch(`, `trait LcuWriteApi`)
   must exist in `game_watcher.rs`, and no production line in any other file
   of any of the five crates may contain `lcu_post`, `lcu_delete`,
   `lcu_patch` or `LcuWriteApi`. (Points 1 and 4 of the ticket.)
2. `game_watcher_calls_exactly_the_three_known_write_endpoints` — inside
   `game_watcher.rs`: exactly one `api.post(` line carrying the quoted
   literal `"/lol-perks/v1/pages"`, exactly one `api.delete(` line carrying
   `"/lol-perks/v1/pages/{id}"`, exactly one `api.patch(` line carrying
   `"/lol-champ-select/v1/session/my-selection"` (quoted comparison, so a
   longer path cannot borrow a known prefix; endpoint strings, not line
   numbers); no `api.put(`, `.put(` or `Method::POST|PUT|PATCH|DELETE`;
   `.post(`/`.delete(`/`.patch(` each exactly twice (builder in the helper
   plus the trait call); each `lcu_post(`/`lcu_delete(`/`lcu_patch(` exactly
   twice (definition plus dispatch). (Point 2.)
3. `no_other_local_client_file_contains_a_write_verb` — every other backend
   file is classified as local-client-talking when a production line
   contains `https://127.0.0.1:`, `http://127.0.0.1:`, `lcu.port`,
   `local_client()`, `127.0.0.1:2999` or `liveclientdata`; such files must
   contain none of `.post(`, `.put(`, `.patch(`, `.delete(`,
   `Method::POST|PUT|PATCH|DELETE`, `.request(`. `game_watcher.rs` is
   excluded here only because test 2 inventories it exactly. The test also
   asserts that `lcu_client.rs`, `live_client.rs` and `local_http.rs` are
   recognised, so the criterion cannot pass vacuously. Provider code such
   as `mobalytics_direct.rs` carries no marker and stays out of scope by
   criterion, not by a file allow-list. (Point 3.)

Expected failure example (reasoned, not run): adding
`lcu_post(&lcu, "/lol-lobby/v2/lobby", &body)` to `lcu_client.rs` fails
test 1 (name outside `game_watcher.rs`, with file and line) and test 3,
because `lcu_client.rs` is a local-client file. Adding a fourth
`api.post("/lol-lobby/...")` inside `game_watcher.rs` fails test 2 on the
call-site and verb counts. Adding `.post(...)` on `local_client()` in
`lcu_client.rs` without the helper name fails test 3.

## Skipped ticket items

None. All four numbered assertions are implemented as specified. The only
interpretation choice: "write methods invoked" in point 2 is pinned down as
the three `api.*` trait calls with their endpoint literals, plus exact
counts for the reqwest builders and the `lcu_*` dispatch calls, which
together fix every write invocation in the file.

## Checks the orchestrator should run

```bash
cargo fmt --all -- --check        # from repo root; format the new file if flagged
cargo clippy -p companion-backend --all-targets -- -D warnings
cargo test -p companion-backend --test lcu_write_guard
# mutation sanity (optional, seconds): add lcu_post(&lcu, "/lol-lobby/v2/lobby", &body)
# to lcu_client.rs, expect lcu_write_guard to fail naming that line, then revert.
scripts/gates.sh rust             # full gate before commit, per CLAUDE.md
```
