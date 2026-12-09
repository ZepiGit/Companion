# PW-1 — Skills and Wards overlay panels: verify end to end, fix what is broken

Implementer: Claude Opus 5.5 (high). Reviewer afterwards: GPT 6.1 Sol (high).

## Why
Michel asked to test the in-game panels one by one after the Rust rewrite (item diff is done and
now lives inside the Tab scoreboard). Next are **Skills** (skill order / next skill to level) and
**Wards** (ward/trinket hints). Overlays were invisible for weeks after the rewrite, so these two
panels have never been checked against a real game since. Any regression between the data the
backend publishes and what the panel paints is in scope.

## Repo
`C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust; Windows 11, Git Bash). Read
`CLAUDE.md` first (crates, seam rules, read-only boundary towards the game, i18n in en/de/es/ko,
English comments that explain why, no `unwrap()` outside deliberate init).
Git Bash trap: run cargo as `cargo +stable-x86_64-pc-windows-gnu …`; `cargo fmt` with the default.

## Files in scope
- Panels: `crates/companion-overlay/src/panels/skills.rs`, `crates/companion-overlay/src/panels/wards.rs`
  plus whatever they call in `crates/companion-overlay/src/{store.rs,gate.rs,app.rs,layout.rs}`.
- Their view models / data in `crates/companion-core/src/overlay/**` and the backend producers in
  `crates/companion-backend/src/**` (find them: which event feeds each panel, which Live Client
  fields / provider data they use).
- Tests: `crates/companion-overlay/tests/panel_skills.rs`, `panel_wards.rs`, core tests of the
  view models, snapshot PNGs under `crates/companion-overlay/tests/snapshots/` (skills_*, wards_*).
- Settings cards for both panels in `crates/companion-app/src/settings/overlay/card.rs` only if a
  defect is there.

## What to do
1. Trace each panel end to end: Live Client / provider data → backend → event → overlay store →
   gate (when is it visible: always / key held / game phase) → painter. Write down the chain.
2. Look for real defects, rewrite regressions in particular (compare with the pre-rewrite JS
   overlay in git history: `git log --all -- ui/overlay*` / `src-tauri`, e.g. `git show 0db370c:ui/…`
   if present). Typical suspects: wrong field names from the Live Client API, champion/skill
   mapping, level-up detection off by one, trinket/ward item ids, stale data after game end, panel
   never passing the gate, layout off-screen at 1920×1080 / 2560×1440, missing translations.
3. Run the panels visually without a game: `target/release/lol-companion.exe overlay --preview <scenario>`
   or the scenario/snapshot tests (`cargo +stable-x86_64-pc-windows-gnu test -p companion-overlay --test panel_skills -- --test-threads=1`, same for `panel_wards`, `scenarios`).
   Look at the PNGs you produce (read tool) instead of trusting pass/fail alone.
4. Fix every confirmed defect at its root, with a test that fails before the fix. No fixes on
   suspicion (CLAUDE.md rule 6): unproven findings go into the report as observations.
5. Snapshot PNGs: regenerate only those whose change you intend (`UPDATE_SNAPSHOTS=1`, single
   test thread, Windows), then run them twice without the variable to prove stability.

## Constraints
- No League launch, no app launch except the overlay `--preview` runner; never steal foreground.
- Do NOT commit, do NOT touch `CHANGELOG.md`; no new dependencies; never edit shipped SQLite
  migrations or rename persistence keys.
- Scoped checks only: tests of the crates you touched, `cargo fmt --all -- --check`, clippy
  `-D warnings` for the touched crates (`-j 6`). No full `npm run verify`.
- No subagents except `m4` as a read-only scout.

## Acceptance
- Report at `.scratch/overlay-regression/reports/PW-1.md`: the data chain per panel; each finding
  with path:line, severity, proven vs `[INFERENCE]`; what you changed and why; test commands with
  result lines; snapshots regenerated (names) and the two stable reruns.
- Final answer: ≤20 lines — findings, changed files, test result lines.
