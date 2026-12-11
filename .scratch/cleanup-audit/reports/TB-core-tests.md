# TB-core-tests report: merge duplicated test helpers (companion-core tests)

Owned paths only: `crates/companion-core/tests/**`. No test function was
removed, renamed or weakened; helpers were moved into `tests/common/mod.rs`
(the existing `mod common;` pattern with `#![allow(dead_code)]`, retained
because each test binary is its own crate and not every helper is used by
every binary).

## Done

- **TEST-core-a-terra:F1 / TEST-core-b-terra:F3 / TEST-core-b-muse:F1 /
  TEST-core-a-muse:F2 (profile part)** — the identical `case`, `assets_of`
  and strict `lang_of` helpers of `profile_collection.rs` and
  `profile_pool.rs` moved to `common::case`, `common::assets_of`,
  `common::lang_of`. Call sites unchanged (same names imported).
  Files: `crates/companion-core/tests/common/mod.rs`,
  `profile_collection.rs`, `profile_pool.rs`.
- **TEST-core-a-muse:F2 (parse part)** — the identical strict `parse`
  (`from_value(...).expect("typed argument")`) of `minimap.rs`, `profile.rs`,
  `profile_history.rs`, `profile_overview.rs` moved to `common::parse`.
- **TEST-core-a-muse:F2 (lenient lang part)** — the identical lenient
  `lang_of` of `builds_model.rs` and `champs_model.rs` (missing/unknown code
  falls back to English) moved to `common::lang_of_or_en`; the strict
  profile variant keeps the name `common::lang_of` (unknown code panics).
  The two behaviors differ, so they are two named helpers, not one
  parameterized helper. Call sites in the two lenient files renamed
  `lang_of(spec)` → `lang_of_or_en(spec)`; unused `Lang`/`BTreeMap`/`Assets`
  imports dropped where they became unused.
- **TEST-core-b-terra:F1 / TEST-core-b-muse:F1 (preview part)** — the
  identical `fixture` + `apply_edits` clone (36 lines) of
  `overlay_item_diff_view.rs` and `overlay_next_buy.rs` moved to
  `common::preview_fixture` and `common::apply_edits`.
  `overlay_wards_panel.rs` shares the same preview fixture and now uses
  `common::preview_fixture` too; its `apply_edits` stays local because it
  differs (extra `{ path, copy }` sibling-copy op).
- **TEST-core-b-terra:F2 (golden comparison loop, lead verdict:
  abgeschwächt)** — the "collect every diverging case id, then assert"
  loop of `overlay_timeline.rs`, `overlay_skills.rs`,
  `overlay_item_diff_view.rs`, `overlay_next_buy.rs`,
  `overlay_wards_panel.rs` moved to `common::diverging_cases`, parameterized
  by an `expected` closure returning `Option<Value>`: `None` skips the case
  without running it (next-buy's `itemLoad` cases, replayed in
  companion-backend), `Some` carries each file's own expected transform
  (portrait-slug rewrite, skills `deviation`, next-buy `comparable`,
  plain timeline result). As before, only the JSON comparison is caught;
  a panic from `run` itself still propagates, and every caller keeps its
  exact assertion message (`cases diverge from the golden: {diverging:?}`).

Totals over the owned paths (`git diff --shortstat`):
14 files changed, 162 insertions(+), 260 deletions(-) — 13 test files plus
`tests/common/mod.rs`.

Kept local because behavior differs (verified by reading both copies):

- `overlay_wards_panel.rs::apply_edits` — `copy` sibling op, split/pop path
  walk instead of `rsplit_once`.
- `items.rs::fixture` / `apply_edits` — non-preview fixture
  (`items-16.18.1.json`), `copyFrom`, array indexing, dot-less paths.
- `overlay_a.rs::parse` — lenient `unwrap_or_default` with
  `DeserializeOwned + Default` bounds (the "unusable payload" fallback),
  not the strict `expect` parse.
- `assets_url.rs::assets_of(spec)` — a different builder (spec fields →
  `Assets`), not the profile catalog loader.
- `overlay_cards.rs::lang_of(code)` — takes a code, not a spec.

No dead helpers were found in the touched files, so none were deleted and
the `#![allow(dead_code)]` in `common` stays (still needed: helpers unused
by a given test binary).

## Test counts

`#[test]` functions per touched file, before → after (must be equal):

| File | Before | After |
|---|---|---|
| `profile_collection.rs` | 11 | 11 |
| `profile_pool.rs` | 4 | 4 |
| `builds_model.rs` | 2 | 2 |
| `champs_model.rs` | 3 | 3 |
| `minimap.rs` | 9 | 9 |
| `profile.rs` | 18 | 18 |
| `profile_history.rs` | 25 | 25 |
| `profile_overview.rs` | 18 | 18 |
| `overlay_item_diff_view.rs` | 4 | 4 |
| `overlay_next_buy.rs` | 2 | 2 |
| `overlay_wards_panel.rs` | 12 | 12 |
| `overlay_timeline.rs` | 5 | 5 |
| `overlay_skills.rs` | 3 | 3 |
| `common/mod.rs` | 0 | 0 |

Assertions and inputs at every call site are unchanged; only helper
definitions moved and imports adjusted.

## Skipped

- **TEST-core-a-muse:F5** (`replace_tokens` duplication,
  `champs_model_rules.rs:1003-1010`) — verified against current code: the
  test calls the product function `companion_core::champs_model::replace_tokens`
  (`&[(&str, &str)]`); `profile_overview` has its own product
  `replace_tokens` (`&[(&str, String)]`) with its own test. The duplication
  is in product code under `crates/companion-core/src/`, outside the owned
  `tests/**` paths, so nothing was changed here (see "Needs another area").
- **TEST-core-a-muse:F3** (`assert_json_close` mirrored in
  `companion-core` and `companion-ipc`) — verified: the copy in
  `crates/companion-ipc/tests/common` is outside the owned paths. Sharing
  across crates needs a test-support crate or `#[path]` (lead note E3),
  which is an orchestrator/infrastructure decision, not an edit inside
  `companion-core/tests`. Within core the helper already lives in
  `tests/common` and is used as before.

## Needs another area

- **F5** product-side dedup of `replace_tokens`:
  `crates/companion-core/src/champs_model.rs` (`pub fn replace_tokens`,
  values `&[(&str, &str)]`) vs
  `crates/companion-core/src/profile_overview/mod.rs`
  (`pub fn replace_tokens`, values `&[(&str, String)]`) — signatures differ,
  so a merge needs a product API decision in `src/`.
- **F3** cross-crate `assert_json_close` sharing:
  `crates/companion-ipc/tests/common/mod.rs` — needs its owning ticket /
  test-support-crate decision (E3).
- **C-09 remainder** (orchestrator decision: only helpers inside the owned
  paths): `repo_root` copies in other crates' tests, `install_test_fonts`,
  Replay scaffolding in other crates, Backend in-file helpers,
  Playwright helpers (`stored`, `callsOf`, `openProfile`,
  `expectStableScreenshot`), the app test executor — all outside
  `crates/companion-core/tests/**`.

## Checks for the orchestrator

Not run here (per ticket rules); suggested, in order:

1. `cargo fmt --all -- --check` in the root workspace (new common helpers
   and import lines were written fmt-shaped, but one long `use common::{...}`
   line in `overlay_item_diff_view.rs`/`overlay_next_buy.rs` may want
   wrapping).
2. `scripts/gates.sh rust` (fmt check, clippy `-D warnings`, tests of both
   workspaces) — the clippy run is the one that proves no unused-import or
   dead-code warnings snuck in from the moved helpers.
3. `cargo test -p companion-core --test <each touched binary> -- --list`
   count comparison against the table above, then the full core suite.
4. `npm run verify` (ticket C-09 lists it; the touched files are Rust-side
   goldens, so the Rust gates should cover it, but verify is the repo's
   pre-commit gate).
