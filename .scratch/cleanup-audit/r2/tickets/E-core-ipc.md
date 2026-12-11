# Ticket E-core-ipc

## Owned paths
- `crates/companion-core/**`
- `crates/companion-ipc/**`

## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root = current working
directory. Crates in dependency order: `companion-core`, `companion-ipc`, `companion-backend`, `companion-win`,
`companion-overlay` (uses core, ipc), `companion-app` (own cargo workspace under `crates/companion-app`; uses all others; also
builds for wasm). A swarm verified about 9 000 audit candidates and implemented what fit into single files. What is left for
your area is in `.scratch/cleanup-audit/r2/cross/core-ipc.md`: **verified** findings that need edits in several files (CROSS) and verified defects (BUG).
The exact change per row is written in the report of its source ticket (`.scratch/cleanup-audit/r2/reports/<ticket>.md`,
sections `## Cross` and `## Bugs`). Read the list, then the sections of every ticket it names.

## What you may run (you are the only one editing these paths right now)
- `cargo fmt --all`
- `cargo clippy -j 6 --workspace --all-targets --all-features -- -D warnings`
- `cargo clippy -j 6 --workspace --lib --bins -- -D warnings`
- `cargo test -j 6 -p companion-core -p companion-ipc`
- `(in crates/companion-app) cargo clippy -j 6 --all-targets -- -D warnings`
- `(in crates/companion-app) cargo clippy -j 6 --lib --bins -- -D warnings`
Set `CARGO_TERM_COLOR=never`. Always pass `-j 6` to cargo build/test/clippy (the machine runs other work). Nothing else: no
`cargo build --release`, no Playwright, no git command that writes (`git diff`, `git show HEAD:<path>`, `git log` are fine).
Do not spawn other agents. Compile after every few changes; run the tests of what you touched; at the end everything listed
above must pass.
Known environmental failures: the three tests of `crates/companion-ipc/tests/pipe_windows.rs` fail while the user's app is running (the pipe name is taken). Ignore exactly these three.

## Rules (binding)
1. Edit only owned paths. Exception: when a change in core/ipc (rename, visibility, removed re-export) needs a call site in `companion-backend`, `companion-win`, `companion-overlay` or `companion-app` to follow, make that minimal call-site edit there (imports and paths only) so that every clippy command above stays green. Rows marked "home is another crate" ask you to provide something (make a helper reachable, host a shared helper): do the provider side only when the row's instruction is unambiguous and additive.
2. Re-verify every row against the current code first (the code moved since the note was written). Wrong or already done →
   verdict SKIP/ALREADY.
3. Allowed changes for CROSS rows — runtime behavior stays exactly as it is:
   - merge copies that behave identically for every input onto the most central existing one (lowest crate; inside a crate the
     existing shared module); copies that differ in an edge case stay (SKIP, name the difference);
   - delete code with zero references (tests included); delete a production item used only by tests together with those tests
     ONLY if the tests exercise nothing else (list each deleted test by name with proof); otherwise gate it;
   - test-only production API: `#[cfg(test)]` when only unit tests of the crate use it; when integration tests (`tests/`) use
     it, put it behind a cargo feature `test-support` of the crate (model: `crates/companion-core/Cargo.toml` and the
     `#[cfg(any(test, feature = "test-support"))]` attribute; the crate enables its own feature through a self dev-dependency
     as `companion-overlay` does). Adding that feature is the only manifest change allowed. The feature-less build must stay
     warning-free and must not need the feature;
   - narrow visibility; fix false comments; shared test helpers into the crate's existing `tests/common` files;
   - small behavior-preserving simplifications the row describes.
4. BUG rows — the only behavior changes allowed, each under ALL of these conditions: (a) the defect is deterministic and you can
   show it with a unit test that fails before your fix and passes after; (b) the fix is local and changes nothing but the
   faulty case; (c) it is a correctness defect, not a performance, concurrency-design, async-I/O or product-design question;
   (d) it is not in `lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `game_config.rs`, `win_overlay.rs`,
   `native_overlay_bridge.rs`, `bridge_frame.rs`. Otherwise SKIP with the reason. Write the test first.
5. Never touch: IPC command/event names, payload JSON shapes and serde attributes, storage keys, SQLite `MIGRATIONS`, CLI flags,
   golden and snapshot files, the LCU write path (`lcu_post`, `lcu_delete`, `lcu_patch`, `import_runes`, `import_spells`),
   `set_borderless_windowed`, `native_overlay_bridge.rs`, `bridge_frame.rs`, `native-overlay/`. Rows about the shell-window
   layer (`OverlaySwitch`, `LoadscreenSwitch`, `NoWindow`, `NoShellWindow`), the native bridge, the OP.GG trends HTML fallback,
   boots id lists and `js_round` are already decided elsewhere → SKIP "handled centrally".
6. Tests: never weaken or `#[ignore]` a test; an existing assertion changes only when the refactoring changes the shape it
   reads, never its meaning. A failing golden or snapshot test means your change altered behavior: undo the change.
   Never add `#[allow(...)]` to silence a lint.
7. Markup classes, attributes, CSS rules, JS hooks: remove only when no `rsx!`, CSS, JS/eval string, SSR test or Playwright spec
   under `tests/preview` mentions them (you cannot run Playwright, so search).
8. Comments English, explain why, no ticket ids. No new dependencies. When in doubt, SKIP: a skipped row with a clear reason
   is a good result.

## Output
- `.scratch/cleanup-audit/r2/verdicts/E-core-ipc.tsv`: one line per row of the list: `<ticket>#<number>\t<DONE|ALREADY|SKIP>\t<note>`.
- `.scratch/cleanup-audit/r2/reports/E-core-ipc.md`: `## Done` (grouped), `## Bug fixes` (defect, fix, test name), `## Deleted tests`
  (name + proof, or "none"), `## Skipped` (grouped by reason), `## Final checks` (each command above with its exit code and
  the pass/fail counts).

## Extra items (explicit)
- `crates/companion-ipc/src/payloads/trends.rs` (docs around lines 6, 92, 112) and `crates/companion-ipc/tests/trends.rs` (header lines 9–11): they describe an OP.GG page scrape through `opgg_champion_trends`. That HTML path was removed from the backend; `fetch_champion_trends` now requires `championId`. Correct the comments. The fixture `trends_rift_page.json` and its test stay if they still pin the wire shape (decide and say why).
