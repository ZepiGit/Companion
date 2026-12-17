# Documentation index

Current documents are at the top of `docs/`. Older material is listed under "Historical". The gates and working rules for this repository are in `AGENTS.md` at the repository root.

## Current

- `docs/DECISIONS.md`: decision log (D-01 onward), with the reason for each decision.
- `docs/adr/`: architecture decision records. `docs/adr/0001-rust-rewrite-dioxus-egui.md` records the Rust rewrite.
- `docs/DEVELOPMENT.md`: commands and scenario URLs for the web build, the preview mocks and the native overlay preview.
- `docs/LIVE_SUITE.md`: policy and architecture of the preview suite that verifies the wasm build.
- `docs/APP_TESTS.md`: every one of the 680 old node cases and the test that carries it today.
- `docs/OVERLAY_TESTS.md`: the old overlay cases and the native tests/snapshots that carry them.
- `docs/mapping/`: the per-source-file mapping rows behind `APP_TESTS.md`.
- `docs/architecture/CRATES.md`: one page per crate — what it owns, what it must not own.
- `docs/FEATURE_DEMAND.md`: feature demand notes.
- `docs/RESEARCH-SUMMARY.md`: consolidated product and competitor research from July and August 2026.
- `docs/MEASURING.md`: measurement notes.
- `docs/reference/INGAME_OVERLAYS.md`: review of proposed in-game overlay features.
- `docs/agents/`: configuration for agent skills (domain docs, issue tracker, triage labels).

## Research

- `docs/research/overlays/`: the October 2026 overlay research (for example `docs/research/overlays/blitz.md`, `docs/research/overlays/opgg.md`, `docs/research/overlays/ugg.md`, `docs/research/overlays/hexgate.md`, `docs/research/overlays/feature-matrix.md`, and `docs/research/overlays/validation.md`).
- `docs/research/overlays/2026-10-16/`: what remains of the completed overlay wave — its `README.md`, the decision log, the verification log, the augment parity evidence, and the ult memory-read plan (proposed only).
- `docs/research/overlays/2026-10-19/PREVIEW-DESIGN.md`: the preview-design note.

## Historical

- `docs/HISTORY.md`: project chronology from June to September 2026.
- `docs/archive/audits/AUDIT.md`: performance and stability audit of 2026-09-24.
- `docs/archive/reference/ACCESSIBILITY_AUDIT.md`: WCAG audit of 2026-08-05.
- `docs/archive/reference/DIRECTX_OVERLAY_IMPLEMENTATION.md` and `docs/archive/reference/FULLSCREEN_OVERLAY_SOLUTION.md`: overlay approaches, marked rejected or partly rejected.
