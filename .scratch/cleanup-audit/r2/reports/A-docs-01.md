# A-docs-01 report

All 150 findings verified against the current code (repo-wide grep for every named
symbol/path, `node scripts/mapping-check.mjs` read-only). Only owned living documents
were edited; historical records, decided entries, research notes and generated/binary
artifacts were left untouched per the ticket's extra doc rules.

## Done

- `.design-sync/conventions.md` (#4): removed the `.skel-block` entry from the class
  vocabulary. Proof: grep for `skel-block` found only this document; no CSS rule and
  no `rsx!`/eval usage exists.
- `AGENTS.md` (#10): added the D-01 read-only exceptions (`import_runes`/`import_spells`,
  `set_borderless_windowed`) and the second-workspace gate line
  (`cd crates/companion-app && cargo fmt --all && cargo clippy ... && cargo test`),
  mirroring `CLAUDE.md`.
- `CLAUDE.md` (#21): added `scoreboard-geometry` to the `EventName` enumeration.
  Proof: `EventName::ScoreboardGeometry` exists in `crates/companion-ipc/src/events.rs`
  and was the only one of the 19 events missing.
- `README.md` (#27, #28): deleted the finished acceptance blocks — Build-27 paragraph
  and the "Frühere native Abnahmegrenzen (Build 16)" section, plus the "Historisch —
  Build 34" and "Historisch — Native Release-/CDP-Abnahme (Build 32)" paragraphs.
  Their present-tense claims (`%OUT%\lol-companion.exe` equals the build-27/32/34
  archive with a fixed SHA-256) are stale in a living user document.
- `README.md` (#30): intro DirectX sentence put into past tense ("sollte … verändern");
  the WinError-5 blockage and the historical note below it were already there.
- `README.md` (#31): replaced current-code `LolData.itemAvailability(...)` with the Rust
  `availability(id, context, purpose)` in `companion-core`
  (`crates/companion-core/src/items/availability.rs`, `pub fn availability`), replaced
  `LolData.items[id].gold` with the Data-Dragon `gold.total` wording, and marked
  `LolData.loadVersion` as the former name of `get_data_dragon_version()`.
- `README.md` (#32): roadmap Phase 4 corrected — code signing stays open, the NSIS
  installer exists via `dx bundle` (CLAUDE.md build section), auto-update is recorded
  as dropped per decision D-05.
- `README.md` (#33): jungle-tracker entry now says the tracker uses the external
  egui overlay (overlay process) instead of a "WebView-Overlay".
- `README.md` (#36): source-of-truth line now names the full paths
  `crates/companion-ipc/src/events.rs` and `crates/companion-ipc/tests/names.rs`
  (both verified to exist).
- `README.md` (#40): `scripts/gates.sh` enumeration now includes the `js` stage
  (usage line in `scripts/gates.sh` lists `rust|win|js|next|supply|all`).
- `docs/APP_TESTS.md` (#41, #45): stripped all `:NNN` line anchors from references
  (`file.rs:NNN::name` → `file.rs::name`, `file.rs:NNN name` → `file.rs name`,
  short `:NNN name` → `name`). Proof of staleness: a scripted check over the 639
  `file:line::name` references found 308 whose cited line no longer is the test's
  `fn` line; after the strip, `node scripts/mapping-check.mjs` reports 1824 code
  references, 0 problems (the strip also exposed two references to nonexistent
  tests, fixed under #43/#44). Section intros promising "`fn`-Zeilen" were adjusted
  ("Verweise ohne Zeilenanker").
- `docs/APP_TESTS.md` (#43): rewrote the two `overlay-native-renderer.test.mjs` rows.
  The cited `the_renderer_switch_writes_the_two_values_the_backend_reads` does not
  exist (grep over `crates/`); the switch is retired —
  `crates/companion-app/tests/overlay_ssr.rs::retired_renderer_values_do_not_change_overlay_settings`
  now covers `overlayRenderer_v1` having no effect. The surviving window-handover
  tests in `overlay_windows.rs` are still cited.
- `docs/APP_TESTS.md` (#44): removed the trailing clause citing
  `the_native_switch_writes_its_key_one_save_at_a_time`. Proof: grep found that name
  only in this document (and in `docs/mapping/`, see Cross).
- `docs/APP_TESTS.md` (#51): replaced all 9 "/home/Companion" section heads with
  "Pfade sind repo-relativ" (references are repo-relative `crates/…` paths).
- `docs/DECISIONS.md` (#59): removed the open-points bullet "19 Tauri-`listen()`-
  Aufrufe ohne `unlisten()` (TD-5); Single-Writer-per-Key über drei Fenster
  nicht erzwungen (A-2)". Proof: the Tauri shell and its three windows are deleted
  (D-71/cutover); no Tauri `listen()` call sites remain.
- `docs/DEVELOPMENT.md` (#51): "repo root (`C:\Users\miche\Desktop\Companion`…)"
  replaced by "repo root" (the path lacks the actual folder name).
- `docs/DEVELOPMENT.md` (#68): deleted the whole "Performance-Messung Jungle
  Tracker" section. Proof: all named tools (`C:\Temp\perf-bench-live`,
  `perf-audit-opus-bench`, probes) exist only in this document (grep), i.e. the
  instructions are not reproducible from the repo.
- `docs/DEVELOPMENT.md` (#70): added the 12 routes the preview panel
  (`tools/preview/dev-preview.html`) lists but the table omitted: `onboarding`,
  `saved-profile`, `tier-top20`, `loading-live`, `loading-roster`, `loading-ended`,
  `draft-active`, `draft-empty`, `draft-ended`, `champ-select-prepick`,
  `champ-select-nautilus`, `ingame-aram-mayhem` (wordings taken from the panel;
  every route exists in `tools/preview/fixtures.js` scenarios).
- `docs/README.md` (#80, #81): the 2026-10-16 subfolder is now labeled the completed
  wave and the 2026-10-19 subfolder (PREVIEW-DESIGN.md, verified present) is
  mentioned; added the missing `docs/MEASURING.md` entry (file verified present).
- `docs/agents/issue-tracker.md` (#95): added the archive ritual — resolved tickets
  stay in their `issues/` folder (`Status: resolved` / `## Answer`), no separate
  archiving or moving.
- `docs/agents/triage-labels.md` (#96): noted the five standard labels do not occur
  in the current ticket stock (grep over `.scratch/`) and stay reserved as standard
  vocabulary, so the doc no longer implies active use.
- `docs/architecture/CRATES.md` (#99): removed the duplicated `overlay_cards`
  mention from the `live_board` bullet; the dedicated `overlay_cards` bullet below
  it remains.

## Deleted tests

none — no test files were edited or removed. Two documentation references to
nonexistent tests were removed/rewritten instead (#43, #44); the tests themselves
were already gone.

## Cross

- #54 (docs/mapping line anchors): `docs/APP_TESTS.md` anchors are stripped, but
  `docs/mapping/*.md` still carries `:NNN::name` anchors (including the same dead
  `the_native_switch_writes_its_key_one_save_at_a_time` reference in
  `docs/mapping/overlay-cards.md`). Those files are not owned by this ticket. Exact
  change for the owner: in each `docs/mapping/*.md`, strip line anchors the same way
  (`sed -E 's/:[0-9]+::/::/g; s/(\.(rs|js)):[0-9]+/\1/g'` plus short `:NNN name`
  forms), delete the dead `the_native_switch_writes_its_key_one_save_at_a_time`
  clause, and re-run `node scripts/mapping-check.mjs` (it covers `docs/mapping/`).

## Bugs

none — no finding in this ticket was a verifiable runtime-behavior bug; the
doc-vs-code mismatches (DECISIONS D-58 window 50 vs `LIMIT 100` in
`match_history.rs`; D-01 `WindowMode=1` vs code value 2 for borderless) sit in
decided entries and are recorded as RULE verdicts, not BUGs, because the ticket
forbids rewriting decided entries.

## Checks for the orchestrator

- `node scripts/mapping-check.mjs` (already run read-only here after the edits:
  1824 references, 0 problems).
- `npm test` (mapping-check is wired into it) and, per CLAUDE.md, `npm run verify`
  before committing, since living docs changed.
- Spot-check the rendered `README.md` around the removed acceptance blocks and
  `docs/DEVELOPMENT.md` route table (no markup structure changed beyond deletions
  and table rows).
- No Rust code was touched, so `cargo fmt/clippy/test` are unaffected by this
  ticket; the usual gates still apply to the branch as a whole.
