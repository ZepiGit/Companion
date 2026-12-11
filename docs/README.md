# Documentation index

Current documents are at the top of `docs/`. Older material lives under `docs/archive/`.

## Current

- `docs/DECISIONS.md`: decision log (D-01 onward), with the reason for each decision.
- `docs/HISTORY.md`: project chronology from June to September 2026.
- `docs/DEVELOPMENT.md`: commands and scenario URLs for the web build, the preview mocks and the native overlay preview.
- `docs/LIVE_SUITE.md`: policy and architecture of the preview suite that verifies the wasm build.
- `docs/APP_TESTS.md`: every one of the 680 old node cases and the test that carries it today.
- `docs/OVERLAY_TESTS.md`: the old overlay cases and the native tests/snapshots that carry them.
- `docs/mapping/`: the per-source-file mapping rows behind `APP_TESTS.md`.
- `docs/architecture/CRATES.md`: one page per crate — what it owns, what it must not own.
- `docs/RESEARCH-SUMMARY.md`: consolidated product and competitor research from July and August 2026.
- `docs/MEASURING.md`: measurement notes.

## Folders

- `docs/agents/`: configuration for agent skills (domain docs, issue tracker, triage labels).
- `docs/architecture/`: `CRATES.md` (text overview), UI architecture and annotation map (HTML), runtime architecture dump, and visual-check images.
- `docs/mockups/`: PNG mockups of the Builds, Live, and ProBuilds screens.
- `docs/reference/`: `docs/reference/INGAME_OVERLAYS.md` (review of proposed in-game overlay features; current). `docs/reference/TESTING_STRATEGY.md` describes the pre-cutover Tauri/JS workflow and is kept as history only — the current gates are in `CLAUDE.md` and `docs/DEVELOPMENT.md`.
- `docs/research/`: research notes. `docs/research/overlays/` holds the overlay investigation. Its `docs/research/overlays/2026-10-16/` subfolder was the active wave (completed), with briefs, specs, implementation notes, tickets, and the verification log; `docs/research/overlays/2026-10-19/` holds the preview-design note.
- `docs/archive/`: superseded or historical material, kept for reference.
  - `docs/archive/audits/AUDIT.md`: performance and stability audit of 2026-09-24.
  - `docs/archive/handoffs/`: 27 agent handoff notes from August and September 2026.
  - `docs/archive/reference/ACCESSIBILITY_AUDIT.md`: WCAG audit of 2026-08-05.
  - `docs/archive/reference/DIRECTX_OVERLAY_IMPLEMENTATION.md` and `docs/archive/reference/FULLSCREEN_OVERLAY_SOLUTION.md`: overlay approaches, marked rejected or partly rejected.

The other files in `docs/research/overlays/` (for example `docs/research/overlays/blitz.md`, `docs/research/overlays/opgg.md`, `docs/research/overlays/ugg.md`, `docs/research/overlays/hexgate.md`, `docs/research/overlays/feature-matrix.md`, and `docs/research/overlays/validation.md`) are the October 2026 overlay research that the active wave builds on.
