# TB-overlay-tests report

## Done

New shared module `crates/companion-overlay/tests/common/helpers.rs` (299 lines, untracked in
`git diff`) plus re-exports in `tests/common/mod.rs`. It now holds the one copy of:
`repo_root`, `event` (owned `Value`), `assert_close`, `Case` + `golden_cases`/`golden_case`
(loader parameterized by golden path and module name), `seeded_storage`, `HandClock`
(parameterized start via `at_mono`/`starting_at`; ms and `Duration` advance variants),
`MicrosClock` (the micros page/wall clock hydration and integration shared), `install_test_fonts`
(Hangul variant) and `install_test_fonts_plain` (bundled-only variant), `preview_fixture` /
`preview_items` / `preview_item_db(meta)` / `preview_runtime`, and `SIZE`/`VIEW`/`pos`.
`Folder` (the superset copy with `font()`/`path()`) moved into `tests/common/hangul_font.rs`;
its `#![allow(dead_code)]` pattern is the existing one, and the new `helpers` module carries the
same module-level allow so unused helpers in a given test binary stay warning-free.

Item by item:

- **C-09 / TEST-ov-a-terra:F2** — preview item-table construction centralized in
  `preview_items`/`preview_item_db` (meta reply parameterized for `panel_wards`); `catalog.rs`,
  `move_mode_shell.rs`, `panel_next_buy.rs`, `panel_skills.rs`, `panel_wards.rs` now delegate
  (one-line `item_db()`/`preview_items()` wrappers where the name is used throughout).
- **TEST-ov-c-muse:F6** — `SIZE`/`VIEW`/`pos()` removed from `drag.rs` and `layout.rs`, imported
  from helpers. The "drag scenarios cut too fine" sub-claim was an opinion in the lead's note; no
  test was split or merged.
- **TEST-ov-b-muse:F7** — `evidence_clock.rs` private `HandClock`, `event`, `install_test_fonts`
  replaced by the shared ones. Start-time difference preserved: `HandClock::at_mono(5_000)`;
  call sites renamed to `advance_duration`/`advance_mono_duration`; the plain (no-Hangul) font
  install preserved as `install_test_fonts_plain`, which `panel_loadscreen.rs`'s identical
  `install_bundled_fonts` also now uses.
- **TEST-ov-c-muse:F7** — `Folder` deleted from `system_fonts.rs` and `font_render.rs`, one
  shared copy in `hangul_font.rs`. Its temp prefix is now always `overlay-hangul-<pid>-<name>`
  (was `overlay-render-<pid>-…` in `font_render.rs`); names are unique per test within each
  binary and the pid differs per process, so no collision. `ALL_DAMAGE` was already shared via
  `common/hangul_font.rs` in all three font files; `fonts.rs` needed no change.
- **TEST-ov-c-muse:F5** — `hydration.rs` and `integration.rs`: `repo_root`, `runtime`
  (`preview_runtime`), `event` (their `&Value` variants became the owned shared one; the three
  call-site shapes were adjusted with `.clone()`/dropping `&`), inline font installs, and their
  identical micros `Clock` structs merged into `MicrosClock` (hydration keeps `type Clock = …`
  so its `Clock::new()` sites are unchanged; integration's one `Clock::new(&runtime)` became
  `Clock::starting_at(runtime.wall_clock_ms())`, same recorded base).
- **TEST-ov-b-muse:F2, TEST-ov-b-terra:F1, TEST-ov-b-terra:F2** — the three replay harnesses
  (`minimap_replay`, `jungler_replay`, `jungle_route_replay`) now share `Case`, the golden-case
  loader, `assert_close` (the identical 27-line recursive comparison exists once in helpers),
  `event`, `install_test_fonts`, `HandClock` (minimap/jungle-route) and `seeded_storage`.
  Public harness APIs (`case`, `cases`, `assert_close`, `event`, `install_test_fonts`,
  `HandClock`, `repo_root` in minimap) are unchanged re-exports/delegations, so the consumer
  test files (`bridge_frame`, `heatmap`, `minimap_tool`, `panel_jungler`, `panel_minimap_layer`,
  `panel_jungle_route`, `callouts`, `jungler_hydration`) needed no edits. Kept separate on
  purpose: `jungler_replay::Clock` (fractional f64-bits clock with `set_mono`/`with_wall` —
  not the same behavior as either shared clock) and each harness's `state_of` (jungler adds
  reduced-motion/speech seeding, jungle-route does not); only the storage-seeding loop they
  shared moved.
- **TEST-ov-b-muse:F1, TEST-ov-b-terra:F4** — dead `canvas_blobs` deleted from
  `jungler_replay` (repo-wide search: definition only; its `Canvas` import went with it), and
  the never-read `Run.icons` field plus its assignment deleted (verified: only written at
  construction; the used `Rig.icons` in `panel_jungler.rs` is a different struct, untouched).
- **TEST-ov-a-muse:F2, TEST-ov-a-terra:F1, TEST-ov-c-terra:F3** — `install_test_fonts` copies
  in `panel_augment_badges`, `panel_next_buy`, `panel_skills`, `panel_timers`, `panel_wards`,
  `move_mode_shell`, `scenarios` (and the inline copies in hydration/integration) deleted in
  favor of `common::install_test_fonts`; their local `repo_root`/`event` copies went the same
  way, as did those in `theme.rs` and `panel_loadscreen.rs`.
- **C-32** — `tests/fixtures/legacy-item-diff.css` deleted: repo-wide search for
  `legacy-item-diff` over crates, tools, docs, README/CHANGELOG and JS config found no reader
  (only this ticket and two old scratch review lists). It was not a snapshot.

Files changed (23 tracked, `git diff --stat` inside `crates/companion-overlay/tests`):
198 insertions / 1080 deletions across the tracked files (222 of the deletions are the
CSS fixture), plus the new 299-line `helpers.rs`. Net code roughly −490 lines. Changed files:
`catalog.rs`, `common/hangul_font.rs` (+Folder), `common/mod.rs`, `drag.rs`, `evidence_clock.rs`,
`font_render.rs`, `hydration.rs`, `integration.rs`, `jungle_route_replay/mod.rs`,
`jungler_replay/mod.rs`, `layout.rs`, `minimap_replay/mod.rs`, `move_mode_shell.rs`,
`panel_augment_badges.rs`, `panel_loadscreen.rs`, `panel_next_buy.rs`, `panel_skills.rs`,
`panel_timers.rs`, `panel_wards.rs`, `scenarios.rs`, `system_fonts.rs`, `theme.rs`, and the
deleted fixture.

## Test counts

`#[test]`/`#[tokio::test…]` per file, HEAD → now (before counts recomputed from `HEAD` with the
same regex; identical everywhere, 851 total):

| file | before → after |
|---|---|
| bridge_frame.rs | 8 → 8 |
| callouts.rs | 9 → 9 |
| catalog.rs | 58 → 58 |
| drag.rs | 21 → 21 |
| evidence_clock.rs | 18 → 18 |
| font_render.rs | 4 → 4 |
| fonts.rs | 20 → 20 |
| gate.rs | 45 → 45 |
| heatmap.rs | 15 → 15 |
| hydration.rs | 13 → 13 |
| icons.rs | 8 → 8 |
| integration.rs | 5 → 5 |
| jungler_hydration.rs | 6 → 6 |
| layout.rs | 9 → 9 |
| minimap_tool.rs | 49 → 49 |
| move_mode.rs | 21 → 21 |
| move_mode_shell.rs | 20 → 20 |
| panel_augment_badges.rs | 59 → 59 |
| panel_item_diff.rs | 9 → 9 |
| panel_jungle_route.rs | 28 → 28 |
| panel_jungler.rs | 33 → 33 |
| panel_loadscreen.rs | 38 → 38 |
| panel_minimap_layer.rs | 24 → 24 |
| panel_next_buy.rs | 73 → 73 |
| panel_skills.rs | 76 → 76 |
| panel_timers.rs | 41 → 41 |
| panel_wards.rs | 53 → 53 |
| renderer.rs | 3 → 3 |
| scenarios.rs | 9 → 9 |
| smoke.rs | 1 → 1 |
| snapshot.rs | 1 → 1 |
| speech_queue.rs | 21 → 21 |
| store.rs | 22 → 22 |
| system_fonts.rs | 19 → 19 |
| theme.rs | 6 → 6 |
| window.rs | 4 → 4 |
| writes.rs | 2 → 2 |
| jungle_route_replay/mod.rs, jungler_replay/mod.rs, minimap_replay/mod.rs, common/*.rs | 0 → 0 |

## Skipped

- **TEST-ov-b-terra:F3** (duplicate evidence-clock test configuration inside
  `evidence_clock.rs`): after inspection the file already builds its storage in exactly one
  place (`Rig::state`); there is no second copy to merge. The lead rated it weakened/low
  benefit. Nothing changed there beyond the clock/font/event sharing from F7.
- **TEST-ov-c-muse:F1 / TEST-ov-c-terra:F1** (`demo_panel` spike + `smoke.rs`): skipped per
  ticket NOTE ("leave `tests/smoke.rs` and anything about `demo_panel` alone"). `smoke.rs`
  untouched (1 test before and after).
- **TEST-ov-c-muse:F6 (second half)**: the claim that the drag end-to-end scenarios are cut
  too fine is recorded by the lead as opinion, not a finding; no test split/merged.
- `jungler_replay::Clock` and per-harness `state_of` kept separate (different behavior/extras,
  see Done) rather than force-parameterized for its own sake.
- `store.rs`'s `event(name, &str)` kept local: different payload type, not one of the
  duplicated helpers named in the findings.

## Needs another area

None. All edits stayed inside `crates/companion-overlay/tests/**`. Note for the orchestrator:
the C-05 dependency mentioned under C-32 was not needed — the no-reader search was conclusive
on its own.

## Checks for the orchestrator

Per ticket rule 7 nothing was built or run here. Please run:

- `cargo fmt --all -- --check` (import grouping in edited files follows the existing
  `use common::…` before `companion_core::…` order; a few multi-line `pub use` blocks were
  hand-formatted)
- `cargo clippy --all-targets --all-features -- -D warnings` for the root workspace, plus the
  app workspace clippy — watch specifically for unused-import warnings in the edited test
  files (imports were pruned by textual reference counts; trait imports such as
  `egui_kittest::kittest::Queryable` were deliberately kept)
- `scripts/gates.sh rust` (both workspaces' tests; overlay tests single-threaded per project
  convention)
- `cargo test -p companion-overlay -- --list` count sanity (851 test functions in
  `tests/*.rs`, unchanged)
- `npm run verify` (the preview/scenario tests exercise several migrated harnesses)

## Fix-up

Follow-up to the clippy log in `.scratch/cleanup-audit/tickets/FX-overlay-tests.clippy.log`
(`companion-overlay` test targets only). Every error class from the log, and the
hidden-error audit of the binaries the log did not name, was fixed inside
`crates/companion-overlay/tests/**`. No `#[test]`/`#[tokio::test]` function was
deleted, renamed or changed in what it asserts; no snapshot/golden/fixture file
was touched. Per-file counts are unchanged (851 total, same table as above;
re-counted after the fix-up with the broad `#\[(tokio::)?test` regex — the two
`#[tokio::test(flavor = …)]` cases in `bridge_frame.rs` and `integration.rs`
need the broad form):

| error class | fix |
|---|---|
| `E0616`: field `0` of `hangul_font::Folder` is private (`font_render.rs`, also the `minimap_replay` consumers the log anticipated) | `pub struct Folder(pub PathBuf)` in `common/hangul_font.rs` — both former per-file copies exposed `self.0` to their own file, so the merged copy now exposes the field (and keeps the superset `font()`/`path()`/`put()` methods `system_fonts.rs` uses). |
| `E0425`/`E0433`: `AtomicU64`/`Ordering` not found in `evidence_clock.rs` (the static `REVISION` at the end of the file still uses them after the local `HandClock` moved out) | Restored `use std::sync::atomic::{AtomicU64, Ordering};` (the exact HEAD import line) above the existing `std::sync` import. |
| `duplicate_mod` warnings: `common/helpers.rs` and `common/hangul_font.rs` loaded multiple times per binary via different `#[path]`/`mod` routes | Each shared file is now loaded exactly once per binary, only through that binary's single `mod common;`: `common/mod.rs` declares `pub mod hangul_font;` and `pub mod helpers;` (plain module resolution, no `#[path]`), and `helpers.rs` dropped its own `#[path = "hangul_font.rs"] pub mod hangul_font;` in favor of `super::hangul_font::`. `minimap_replay/mod.rs` and `jungler_replay/mod.rs` dropped their `#[path = "../common/…"]` declarations and now reach the helpers via `use crate::common::helpers;` / `pub use crate::common::…` (including `pub use crate::common::hangul_font;`, so `minimap_replay::hangul_font` and `jungler_replay::hangul_font` keep working for consumers). `jungle_route_replay/mod.rs` dropped its `#[path = "../minimap_replay/mod.rs"] mod minimap_replay;` inclusion entirely (it only existed to re-export the helpers, which now come from `crate::common::helpers` directly; its two `golden_cases`/`golden_case` calls are qualified as `helpers::…`). `fonts.rs`, `font_render.rs`, `system_fonts.rs` replaced `#[path = "common/hangul_font.rs"] mod hangul_font;` with `mod common;` + `use common::hangul_font::{…}`; `drag.rs`/`layout.rs` likewise with `mod common;` + `use common::helpers::{pos, SIZE, VIEW}`. The three harness consumers that had no `mod common;` of their own (`bridge_frame.rs`, `callouts.rs`, `jungler_hydration.rs`) gained one, so `crate::common` resolves in every binary that includes a harness. The only remaining `#[path]` declarations are the `common/wire_host.rs` ones, loaded once per binary and never through `common` (the HEAD pattern). |
| `unused_imports` warnings on the re-exports in `common/mod.rs:18` (every binary uses a different subset) | `#![allow(dead_code, unused_imports)]` with a one-line English comment ("Every test binary that includes this module uses a different subset of it.") in `common/mod.rs` and `common/helpers.rs`, and the same extension in `common/hangul_font.rs` (which already carried the "uses a part of it" comment). The three harness modules got the same extension for their subset re-exports (`minimap_replay`'s own doc comment already states each binary uses a part of the helpers). As part of this, `minimap_replay`'s pub use no longer re-exports the unused `golden_case`/`golden_cases` (flagged in the log); no consumer used them through that namespace — the harnesses call `helpers::golden_cases`/`helpers::golden_case` internally. |
| Hidden errors in binaries the log did not name (checked by reading every helper definition in `common/helpers.rs`/`hangul_font.rs`/`common/mod.rs` against every call site) | No further mismatches found: all `common::…` imports are re-exported by `common/mod.rs` or reached via `common::helpers::…`; `HandClock`/`MicrosClock` methods called (`at_mono`, `advance`, `advance_mono`, `advance_unix`, `advance_duration`, `advance_mono_duration`, `unix_now`, `page_clock`, `wall_clock`, `starting_at`, `wall_ms`, `state`) all exist with the signatures used; `Folder::new`/`put`/`font`/`path` and the `hangul_font` builders/`Damage`/`ALL_DAMAGE` imported by `fonts.rs`/`system_fonts.rs`/`font_render.rs` are all `pub`; harness public APIs (`case`, `cases`, `assert_close`, `event`, `install_test_fonts`, `seeded_storage`, `Case`, `HandClock`, `repo_root`, `hangul_font`) are preserved as re-exports, so no consumer test file needed changes beyond the module wiring above. |

Files changed by the fix-up (15): `common/mod.rs`, `common/helpers.rs`,
`common/hangul_font.rs`, `evidence_clock.rs`, `font_render.rs`, `fonts.rs`,
`system_fonts.rs`, `drag.rs`, `layout.rs`, `bridge_frame.rs`, `callouts.rs`,
`jungler_hydration.rs`, `minimap_replay/mod.rs`, `jungler_replay/mod.rs`,
`jungle_route_replay/mod.rs`. Per-file test counts: unchanged everywhere
(851 total; `common/*.rs` and the three harnesses remain 0).

Checks for the orchestrator (nothing was built or run here):

- `cargo clippy -p companion-overlay --all-targets --all-features -- -D warnings`
  (the acceptance command; also re-run the workspace clippy — the
  `companion-core` `needless_lifetimes` warning in the same log is outside
  this ticket's paths and was already there)
- `cargo fmt --all -- --check` (the new `crate::common::…` use groups in the
  harnesses were placed by hand; a fmt pass may reorder them)
- `scripts/gates.sh rust` / `cargo test -p companion-overlay` (overlay tests
  single-threaded per project convention)
