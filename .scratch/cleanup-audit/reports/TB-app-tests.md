# TB-app-tests report

Owned paths only: `crates/companion-app/tests/**` (plus this report). No builds, tests,
linters or formatters were run, per ticket rule 7.

## Done

- **C-08 (DU-01) — done for `live_draft_ssr.rs`.** The copied canonical-DOM block
  (BOOLEAN/VOID/`Node`/`decode`/`parse`/`merged`/hidden handling/`lines`/`find`/
  `lines_of`/`strings`/`compare`, 321 lines) is deleted; the file now includes
  `tests/common/dom_lines.rs` via `#[path]` like its neighbours and imports
  `compare`/`lines_of`/`strings` from it. The copy differed from the shared module
  only by the missing `pub` on those three functions (verified by diff), so no
  behaviour changes. The one test that walked the raw tree now uses
  `dom_lines::parse` and `dom_lines::Node`; to serve it, `Node` and `parse` in
  `common/dom_lines.rs` became `pub` (2 lines changed there; `parse`/`Node` are
  otherwise unused by the old callers).
- **TEST-app-int-muse:F2 / TEST-app-int-terra:F3 / DUP-tests-js-muse:F5 — done,
  structs shared, macros kept per file.** New `tests/common/event_fakes.rs`
  holds the identical copies: `TestKey` + its keyboard impls, `TestMouse` + its
  mouse impls (the superset), `RecordingDocument` + `FinishedEval`, with `pub`
  structs/fields and the crate pattern `#![allow(dead_code)]` (the mouse payload
  is unused in `champs_events`). `champs_events.rs` and `overlay_card_disclosure.rs`
  import them via `event_fakes::{RecordingDocument, TestKey[, TestMouse]}`.
  The `body!`/`test_converter!` macro pair stays in each file because the copies
  differ: `overlay_card_disclosure` serves `convert_mouse_data` with `TestMouse`,
  `champs_events` falls through to `unimplemented!` for every non-keyboard group
  — sharing the mouse arm would change `champs_events` behaviour for mouse events
  (never delivered there, but the ticket forbids silent behaviour change).
  Now-unused imports were removed from both files.
- **DUP-tests-js-terra:F3 / TEST-app-int-muse:F3 / TEST-app-int-terra:F2 — done,
  parameterized.** New `tests/common/preview_support.rs` holds the identical
  catalog fixture (`VERSION`, `item_rows()`, Diana `meta()`), the mounted
  `Page` harness (`dom`/`state`/`host`, `pub`), the preview `page()` mount and
  the `settle()`/`shown()` methods. The two mounts differ only in the stored
  `builds_v2` content and in `live_match_context` additionally writing
  `mode_v1 = "rift"`, so `preview_support::page(builds_v2: String, rift_mode: bool)`
  is parameterized on exactly those two; each test file keeps a thin local
  `page()` wrapper carrying its original JSON literal (Arena `[223074]` + `true`
  vs. Mond `[3077, 3074]` + `false`) and its original doc comment, so every test
  body is byte-identical. `Page`-specific methods stay in the files (`run` in
  live_match_context; `preview_target`/`live`/`cycle`/`chain`/`store` in
  overlay_preview). The fixture path in the shared file is
  `../../../companion-core/tests/fixtures/items-16.18.1.json` (one `../` more,
  because the file lives in `tests/common/`); content is unchanged.
- **TEST-app-int-muse:F5 — done for the identical copies.** New
  `tests/common/ssr_render.rs` holds `render` (the plain rebuilt-`VirtualDom`
  mount, byte-identical in `ssr`, `settings_ssr`, `live_board_ssr`,
  `live_draft_ssr`, `overlay_card_disclosure`, `overlay_ssr`) and
  `render_without_style` (the style-stripping variant, byte-identical in
  `champs_ssr` and `champs_detail_ssr`, imported there as `render` so call
  sites are unchanged). The component-specific wrappers stay local and were
  not helpers copies: `champs_trends_ssr::render(content, lang)` (builds a
  `TrendsBody`) and `builds_ssr::render_tab`/`render_list*`.
- **TEST-app-int-muse:F7 — done.** The two structurally identical WCAG tests in
  `theme_tokens.rs` now call one parameterized
  `assert_token_meets_wcag_aa(token)`; both `#[test]` functions keep their
  names, inputs (`--off` / `--muted`) and produced panic/assert messages
  (the token name is interpolated from the parameter).

Line totals (tracked files + new shared files):
13 tracked files changed with 100 insertions / 858 deletions, plus 3 new files
in `tests/common/` (299 lines: `event_fakes.rs` 128, `preview_support.rs` 143,
`ssr_render.rs` 28) → **≈399 lines added / 858 lines removed** in owned paths.
Largest single removals: `live_draft_ssr.rs`, `overlay_card_disclosure.rs`,
`live_match_context.rs`, `overlay_preview.rs`, `champs_events.rs`.

No golden/snapshot/fixture file was touched. No `#[test]` function was renamed,
removed or weakened; only helper code moved.

## Test counts

`grep -c '#\[test\]'` per file, before → after (must be equal — they are):

| file | before → after |
|---|---|
| builds_ssr.rs | 33 → 33 |
| champs_detail_ssr.rs | 8 → 8 |
| champs_events.rs | 3 → 3 |
| champs_ssr.rs | 25 → 25 |
| champs_trends_ssr.rs | 9 → 9 |
| desktop_assets.rs | 4 → 4 |
| desktop_quit.rs | 3 → 3 |
| desktop_shell.rs | 21 → 21 |
| live_board_ssr.rs | 1 → 1 |
| live_draft_ssr.rs | 3 → 3 |
| live_match_context.rs | 3 → 3 |
| overlay_card_disclosure.rs | 2 → 2 |
| overlay_chains.rs | 20 → 20 |
| overlay_preview.rs | 2 → 2 |
| overlay_ssr.rs | 20 → 20 |
| settings_backup.rs | 7 → 7 |
| settings_game_config.rs | 3 → 3 |
| settings_ssr.rs | 15 → 15 |
| ssr.rs | 6 → 6 |
| theme_tokens.rs | 6 → 6 |

## Skipped

- **C-08, `overlay_ssr.rs` variant ONLY — skipped; not behaviorally identical**
  (the ticket's condition). Verified differences against `common/dom_lines.rs`:
  `VOID` lacks `"img"`; comments are not skipped; the open-element stack is not
  flushed at EOF; `lines()` keeps whitespace-only text (`!text.is_empty()`
  instead of the shared trim check); it does not omit children of hidden
  elements below the root and has no root parameter (single-id `host_lines`);
  it excludes `selected` on `<option>` from the canonical form; boolean
  attributes render bare only when the value is empty; `compare` has a
  different signature (`Vec` by value, `what` first, context from the actual
  lines) and its `lines_of(Value)` is the shared `strings`. Switching it to
  `dom_lines` would change the golden comparison for `overlay_cards.json`.
  Only its `render` helper was shared (see F5 above).
- **Event-converter macros — partially skipped** (see Done): `body!` differs by
  the mouse arm; both copies kept deliberately.
- **TEST-app-int-muse:F8 (`SHELL` list in `theme_tokens.rs` duplicates
  `SHELL_CSS` in `src/app.rs`) — skipped, needs another area** (below). Note
  the lists are currently identical (same 11 sheets, same order); the drift
  risk is real but the fix is outside the owned paths.
- **C-09 cross-crate parts — nothing to do inside owned paths.** Grep over
  `crates/companion-app/tests/**` finds no `repo_root`, no `install_test_fonts`,
  no replay scaffolds and no Playwright helpers in this crate; those copies
  live in the other crates / `tests/preview` (see "Needs another area").

## Needs another area

- **F8 fix (owner: `crates/companion-app/src/`):** make `SHELL_CSS` in
  `src/app.rs:39` `pub` (the module is already `pub mod app`), then
  `theme_tokens.rs` can delete its local `SHELL` concat and read
  `companion_app::app::SHELL_CSS` from the alias-consumption test. Until then
  the duplicated 11-file list stays as-is.
- **C-09 remainder (owners: the other crates' `tests/` trees):**
  `repo_root` ×12 and `install_test_fonts` ×8 copies, backend in-file test
  helpers, replay scaffolds, and the Playwright helpers (`stored`, `callsOf`,
  `openProfile`, `expectStableScreenshot`) sit outside `crates/companion-app/tests/**`
  and were not touched.
- **Optional follow-up (same owner, not done):** `overlay_ssr.rs` could migrate
  later if its golden is regenerated with beleg for the changed canonical
  rules listed under Skipped; not recommended as a pure move.

## Checks for the orchestrator

No check was run by this worker (ticket rule 7). Please run, in order:

1. App workspace: `cargo fmt --all` (apply mode first — my hand-written
   wrappers/imports were not formatter-verified; watch
   `tests/common/preview_support.rs`, the two `page()` wrappers and
   `overlay_card_disclosure.rs` import grouping), then
   `cargo clippy --all-targets --all-features -- -D warnings` and
   `cargo test` from `crates/companion-app`. Watch specifically for:
   unused-import warnings in `champs_events.rs` / `overlay_card_disclosure.rs`
   (imports trimmed by hand), `dead_code` on `TestMouse` in the
   `champs_events` crate (covered by the module's `#![allow(dead_code)]`),
   visibility of `dom_lines::Node` variant fields from `live_draft_ssr`,
   and the `settle`/`shown` inherent methods defined in `preview_support`.
2. Focused: `cargo test --test live_draft_ssr` (3), `--test champs_events` (3),
   `--test overlay_card_disclosure` (2), `--test live_match_context` (3),
   `--test overlay_preview` (2), `--test theme_tokens` (6),
   `--test overlay_ssr` (20), `--test ssr`, `--test settings_ssr`,
   `--test live_board_ssr`, `--test champs_ssr`, `--test champs_detail_ssr` —
   counts per the table above.
3. Full gates per CLAUDE.md: `scripts/gates.sh rust` and `npm run verify`
   (the ticket's C-09 also names `gates.sh rust` / `npm run verify` /
   `cargo test -- --list` for the cross-crate helper work, which belongs to
   the other areas).

Incident note for the reviewer: during the sed-based block deletions one
range in `overlay_card_disclosure.rs` over-deleted to EOF (end marker missed
a backtick). It was detected by the before/after test-count comparison and
restored verbatim from `HEAD` (from the `body!` macro to EOF) before any
other edit to that section; final counts are 2 → 2 as listed, and the
restored section is unchanged original text.
