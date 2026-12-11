# TB-ipc-tests report: merge duplicated test helpers (companion-ipc tests)

## Done

- **C-09 / TEST-be-ipc-muse:F2 / TEST-be-ipc-terra:F3** — the duplicated
  `fixture()` / `roundtrip()` / `FixedEvents` / `repo_root()` helpers inside
  `crates/companion-ipc/tests/**` are merged into the existing shared
  `tests/common/mod.rs`. No test case was lost, renamed or weakened; every
  `#[test]`/`#[tokio::test]` keeps its name, assertions and inputs (same
  fixture files, same golden cases). Only helper bodies moved.

  New/parameterized helpers in `crates/companion-ipc/tests/common/mod.rs`
  (+67 lines net, 83 → 150):
  - `fixture_in(relative_dir, name)` — loads one JSON fixture under a
    repo-root-relative directory. Parameterizes the former per-file
    `fixture()` copies, which differed only by directory (and, in
    `catalog_status`/`probuilds`/`static_meta`, by resolving through
    `CARGO_MANIFEST_DIR/tests/fixtures` — the same directory) and by panic
    wording. The shared loader uses the majority wording
    (`{name}: {error}` / `{name} is JSON: {error}`); pass/fail behavior and
    the loaded values are unchanged.
  - `golden_case(relative_path, id)` — loads one recorded `cases` entry's
    `result` from a golden file. Replaces the copy-pasted
    read/parse/find/clone bodies in `profile_roundtrip`, `history_roundtrip`
    (its `preview()`), and `collection_roundtrip` (`preview_collection()`
    plus the inline `profile-stats` block). This also resolves
    **TEST-be-ipc-terra:F2**: the `profile-stats` fixture is now read through
    the same helper (`golden_case(PROFILE_PAYLOADS, "profile-stats")` in
    `collection_roundtrip`, `golden_case(GOLDEN, "profile-stats")` in
    `profile_roundtrip`) instead of two separate inline loaders.
  - `roundtrip<T: Serialize + DeserializeOwned>(payload) -> T` — the shared
    deserialize → `assert_json_close` → return-typed-value helper. The local
    copies differed in bounds (some required `Debug`, some did not) and in
    panic wording; the shared bound drops `Debug` (a relaxation — every
    previously accepted type still works) and uses the majority panic wording
    (`payload deserializes into the typed shape: {error}: {payload}` /
    `typed payload serializes`). Callers that relied on the concrete return
    type (`augment_picks_roundtrip`, `trends`, `static_meta`) now annotate
    the binding (`let x: PayloadType = roundtrip(...)`) or use a turbofish;
    all other callers already carried annotations.
  - `FixedEvents` — the identical `VecDeque`-backed `Stream` stand-in from
    `protocol.rs` and `pipe_windows.rs`, moved verbatim (field made `pub`
    because `protocol.rs` constructs it as `FixedEvents(VecDeque::new())`).

  Per-file changes (owned path `crates/companion-ipc/tests/**` only):
  - `augment_picks_roundtrip.rs`: local `fixture`/`roundtrip` deleted;
    `fixture_in(AUGMENTS, …)` + annotated `roundtrip`.
  - `catalog_status.rs`: local `fixture` deleted; `fixture_in(FIXTURES, …)`.
  - `collection_roundtrip.rs`: `producer_fixture`, `preview_collection`,
    the inline golden block and local `roundtrip` deleted; `fixture_in` /
    `golden_case` / shared `roundtrip`.
  - `command_payloads.rs`: local `fixture`/`roundtrip` deleted (the
    test-local `each_state` helper inside one test is unique to that test
    and stays).
  - `draft_roundtrip.rs`: local `fixture`/`roundtrip` deleted.
  - `history_roundtrip.rs`: local `fixture` (which appended `.json`) and
    `preview()` deleted; callers pass the full file name to `fixture_in`
    and the golden path to `golden_case` — same files read.
  - `names.rs`: local `repo_root()` copy deleted; uses `common::repo_root`
    behind the existing `#[allow(dead_code)] mod common;` pattern.
  - `pipe_windows.rs`: local `FixedEvents` deleted; now-unused imports
    (`futures_core::Stream`, `VecDeque`, `Pin`, `Context`/`Poll`) removed.
  - `probuilds.rs`: local `fixture` deleted; `fixture_in(FIXTURES, …)`.
  - `profile_roundtrip.rs`: local golden `fixture`/`roundtrip` deleted;
    `golden_case(GOLDEN, …)` + shared `roundtrip`.
  - `protocol.rs`: local `FixedEvents` deleted (its other imports are still
    used by `FixedWindows`/`MirrorChannel` and stay).
  - `recommendations.rs`: local `fixture`/`roundtrip` deleted.
  - `roundtrip.rs`: local `roundtrip` deleted; the match arms now wrap the
    shared (value-returning) helper in blocks so the arms stay unit-typed —
    same assertions per arm. `#[allow(dead_code)]` added to its
    `mod common;` (it previously used every helper; it now uses only the
    scenario ones), following the pattern of the other oracle files.
  - `static_meta.rs`: `backend_answer()` + concrete `roundtrip` deleted;
    `fixture_in(FIXTURES, "static_meta_backend.json")` + annotated shared
    `roundtrip`.
  - `trends.rs`: local `fixture`/`roundtrip` deleted; annotated bindings
    added where the concrete return type was inferred before.

  Each file keeps a `const` naming its fixture directory / golden path
  (path strings only, no logic). Unused imports left behind by deleted
  helpers (`serde` traits, `std::fs`, `PathBuf`, `Value` where no longer
  referenced) were removed per file.

  Line totals (owned tree): 4155 → 4009 lines (net −146). Test files shrank
  by 213 lines (4072 → 3859); `common/mod.rs` grew by 67 (83 → 150).
  Per file (before → after): augment_picks_roundtrip 58→46,
  catalog_status 242→236, collection_roundtrip 227→186,
  command_payloads 310→291, draft_roundtrip 149→133,
  history_roundtrip 292→264, names 153→151, pipe_windows 247→230,
  probuilds 139→133, profile_roundtrip 250→223, protocol 1400→1387,
  recommendations 165→149, roundtrip 166→178 (+12: match-arm blocks and
  the `allow(dead_code)` comment outweigh the deleted helper),
  static_meta 121→110, trends 153→142, common/mod.rs 83→150.

## Test counts

Per file `#[test]`/`#[tokio::test]` count before → after (must be equal;
verified by counting, not by running):

| File | Before | After |
|---|---|---|
| augment_picks_roundtrip.rs | 2 | 2 |
| catalog_status.rs | 10 | 10 |
| collection_roundtrip.rs | 9 | 9 |
| command_payloads.rs | 10 | 10 |
| draft_roundtrip.rs | 5 | 5 |
| history_roundtrip.rs | 10 | 10 |
| names.rs | 4 | 4 |
| pipe_windows.rs | 5 | 5 |
| probuilds.rs | 7 | 7 |
| profile_roundtrip.rs | 14 | 14 |
| protocol.rs | 15 | 15 |
| recommendations.rs | 6 | 6 |
| roundtrip.rs | 5 | 5 |
| static_meta.rs | 4 | 4 |
| trends.rs | 7 | 7 |
| common/mod.rs | 0 | 0 |
| **Total** | **113** | **113** |

## Skipped

- None of the three findings. All items (C-09 scope limited to this crate's
  `tests/`, TEST-be-ipc-muse:F2, TEST-be-ipc-terra:F3, and the profile-stats
  duplicate in TEST-be-ipc-terra:F2) were implemented inside the owned path.
- `command_payloads.rs` keeps its test-local `each_state` helper: it exists
  once, inside a single test, and is not a copy of anything — not a merge
  candidate.

## Needs another area

- The wider C-09 sweep outside this ticket's owned path was not touched:
  `repo_root`/`install_test_fonts` copies and Replay scaffolds in other
  crates' `tests/` (`companion-core`, `companion-backend`,
  `companion-overlay`, `companion-app`), Playwright helpers
  (`tests/preview/helpers`), and the app test executor belong to their own
  tickets. Within `companion-ipc/tests` no copy remains (grep-verified:
  no local `fn fixture(`, `fn roundtrip`, `fn repo_root`,
  `struct FixedEvents`, `producer_fixture`, `preview_collection`,
  `backend_answer` or `preview(` definitions outside `common`).

## Checks for the orchestrator

- No builds, tests, linters or formatters were run (ticket rule 7).
  Suggested runs, in order:
  1. `cargo fmt --all -- --check` (root workspace) — a few rewritten lines
     (e.g. the long `golden_case` closure line in `history_roundtrip.rs`)
     may need `cargo fmt`; formatting was not applied here.
  2. `cargo clippy -p companion-ipc --all-targets --all-features -- -D warnings`
     (root workspace; on this machine from Git Bash use the
     `+stable-x86_64-pc-windows-gnu` toolchain per CLAUDE.md).
  3. `cargo test -p companion-ipc` — all 113 tests above; in particular
     `pipe_windows` (Windows-only, `#![cfg(windows)]`) and `protocol`
     (the `FixedEvents(VecDeque::new())` tuple constructions) prove the
     `common::FixedEvents` move.
  4. `scripts/gates.sh rust` for the full both-workspaces gate before commit.
- Behavior notes for review: panic wording of the shared helpers is unified
  (see Done); assertions, fixture files and golden cases are unchanged.
  `history_roundtrip` callers now spell the `.json` suffix explicitly.
