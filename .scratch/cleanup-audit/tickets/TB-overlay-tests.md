# Ticket TB-overlay-tests: merge duplicated test helpers

## Owned paths
- `crates/companion-overlay/tests/**`


## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root is the current working
directory. Crates: `companion-core` (pure logic), `companion-backend` (LCU, live client, providers, SQLite), `companion-app`
(Dioxus app, OWN cargo workspace, depends on core, ipc, backend, overlay, win), `companion-overlay` (egui overlay, depends on core, ipc),
`companion-ipc` (wire contract), `companion-win` (Win32 layer, depends on backend, ipc). The same app crate also builds for wasm
(`#[cfg(target_arch = "wasm32")]`) for the preview/Playwright suite. `#[cfg(windows)]` code is live product code.

You implement findings of a read-only cleanup audit that the audit lead verified against the code at commit `5d12682`.
Three commits landed since, so line numbers may have shifted and locations are often truncated ("…"): locate every item by its
symbol names. The items below are grouped by file. The same issue is often reported by several auditors; treat those as one item.


## Rules (binding)
1. **Owned paths only** (the `tests/` directory named above). Other agents edit `src/` trees and other crates at the same time; never
   edit, revert or reformat anything outside your paths. If an item needs an edit outside → skip and report under "Needs another area".
2. **No test case is lost or weakened.** Every `#[test]`/`#[tokio::test]` function that exists now exists afterwards with the same
   name, the same assertions and the same inputs. You only move duplicated helper code (fixture loaders, fake clocks, font
   installers, DOM canonicalizers, golden comparers) into the shared `tests/common` module of this crate and make the test files use
   it. Count the test functions per file before and after and put both numbers in the report; they must be equal.
3. Merge only helpers that are identical in behavior. If two copies differ (another start time, another root parameter, stricter
   parsing), either keep both or parameterize the shared helper so every caller keeps its exact old behavior; say which in the report.
4. Each file in `tests/` is its own crate: share code through the existing `mod common;` pattern of this crate (read how the
   existing `tests/common` module is declared and how it silences unused-helper warnings; clippy runs with `-D warnings`, so a
   helper that one test binary does not use must not produce a `dead_code` warning; follow the pattern already used there).
5. Dead test helpers (zero references, verify by search) may be deleted, including a now-unneeded `#![allow(dead_code)]` only if
   nothing else in that module needs it.
6. Never touch golden or snapshot files (`tests/golden`, `*-snapshots`, `tests/fixtures/*.json`) unless an item names the file.
7. English comments that explain why; no ticket ids in code. No builds, tests, linters, formatters or writing git commands.
   Do your own searches; do not spawn other agents. Line numbers are from an older commit; locate by symbol.

## Report
Write `.scratch/cleanup-audit/reports/TB-overlay-tests.md` and repeat a short summary as your final answer: `## Done` (item id, files, lines removed/added),
`## Test counts` (per file: before → after), `## Skipped` (item id, reason), `## Needs another area`,
`## Checks for the orchestrator`.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-09** — orchestrator decision: only the helpers inside your paths.
  - Kategorie: Test-Infrastruktur
  - Datei:Zeile: crates/*/tests (repo_root ×12, install_test_fonts ×8, Replay-Gerüste), Backend-In-File-Helfer, Playwright-Helfer (stored, callsOf, openProfile, expectStableScreenshot), App-Test-Executor
  - Beschreibung: Test-Helfer mehrfach kopiert; keine Testfälle betroffen
  - Nachweis: jscpd (Rust-Tests 2,99 %, JS 4,75 %), Funktions-Skript
  - Empfehlung: `tests/common` je Crate, `#[cfg(test)] test_support`, `tests/preview/helpers`; Fallzahl vorher/nachher vergleichen
  - notwendige Tests: `gates.sh rust`, `npm run verify`, `cargo test -- --list`
  - Quell-IDs: DU-22, T-15, DU-16 (Testteil), DU-21 (Spec-Helfer), T-05 (Helfer)
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-32** — orchestrator decision: delete `tests/fixtures/legacy-item-diff.css` only if a repo-wide search (Rust `include_str!`, test code, JS, docs) finds no reader; it is not a snapshot.
  - Kategorie: Tests
  - Datei:Zeile: overlay/tests/fixtures/legacy-item-diff.css
  - Beschreibung: Verwaiste CSS-Fixture seit 5d12682; Kopfkommentar falsch
  - Nachweis: rg `legacy-item-diff`: 0 Treffer (vom Lead nachgeprüft)
  - Empfehlung: erst nach Klärung C-05 entfernen oder wieder verdrahten
  - notwendige Tests: `cargo test -p companion-overlay`
  - Quell-IDs: T-06 (FE-„kein Finding“ überholt)
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- NOTE: leave `tests/smoke.rs` and anything about `demo_panel` alone. Font tests keep their files.

## Findings (16 rows; several rows describe the same helper)
Format: `id (lead verdict) location | claim || lead's verification note`

- TEST-ov-a-terra:F2 (bestätigt) `crates/companion-overlay/tests/catalog.rs:29-46`; `crates/companion-overlay/tests/panel_s… | Aufbau derselben Preview-Itemantwort zentralisieren || ItemDb::from_data_dragon-Aufbau in 5 overlay-Testdateien
- TEST-ov-c-muse:F6 (abgeschwächt) crates/companion-overlay/tests/drag.rs:12-19, crates/companion-overlay/tests/layout.rs:17-… | `drag.rs` und `layout.rs` duplizieren `SIZE`/`VIEW`/`pos()` und die End-to-End-Drag-Szenarien sind feiner gesc… || SIZE/VIEW/pos() stehen in drag.rs und layout.rs (jscpd). Dass die Drag-Szenarien zu fein geschnitten seien, ist eine Ansicht, kein Befund.
- TEST-ov-b-muse:F7 (bestätigt) crates/companion-overlay/tests/evidence_clock.rs:40-72, 91-98, 210-218 | `evidence_clock.rs` führt eine zweite, private `HandClock` + `event()` + `install_test_fonts` statt des Replay… || HandClock, event und install_test_fonts sind zusätzlich in evidence_clock.rs dupliziert. Die Startzeit der HandClock weicht ab (5000 ms), also beim Zusammenführen beachten (E3).
- TEST-ov-b-terra:F3 (abgeschwächt) `crates/companion-overlay/tests/evidence_clock.rs:113-144`, `crates/companion-overlay/test… | Doppelte Evidence-Clock-Testkonfiguration aus einer Quelle aufbauen || Doppelte Storage-Konstruktion innerhalb einer Testdatei, geringer Nutzen
- TEST-ov-c-muse:F7 (bestätigt) crates/companion-overlay/tests/fonts.rs:306-452, crates/companion-overlay/tests/system_fon… | Font-Test-Triple (`fonts.rs`, `system_fonts.rs`, `font_render.rs`) iteriert dieselben `ALL_DAMAGE`-Beschädigun… || struct Folder ist in system_fonts.rs und font_render.rs identisch (grep und jscpd). Schadens-Fixtures teilweise neben common/hangul_font.rs (E3).
- TEST-ov-c-muse:F5 (bestätigt) crates/companion-overlay/tests/hydration.rs:44-68, integration.rs:33-48, scenarios.rs:31-3… | Hydration-Replay und Integration-Rig duplizieren Clock, `repo_root`, `runtime`, `event` und Harness-Aufbau || repo_root, runtime, event und clock sind in mehreren Overlay-Testdateien kopiert (jscpd). tests/common existiert schon (E3).
- TEST-ov-b-muse:F2 (bestätigt) crates/companion-overlay/tests/jungle_route_replay/mod.rs:1-375, crates/companion-overlay/… | Die drei Replay-Harnesses duplizieren Clock, Case-Lader, `assert_close`, `install_test_fonts`, `state_of`/`ori… || Die drei Replay-Harnesses duplizieren Clock, assert_close, install_test_fonts und Case-Lader (jscpd, 19 Paare). Testinfrastruktur (E3).
- TEST-ov-b-terra:F1 (bestätigt) `crates/companion-overlay/tests/jungle_route_replay/mod.rs:57-93`, `crates/companion-overl… | Wiederholte Golden-Case-Loader zusammenführen || jscpd Klone jungle_route_replay/minimap_replay/jungler_replay (25/21 Z.)
- TEST-ov-b-muse:F1 (bestätigt) crates/companion-overlay/tests/jungler_replay/mod.rs:563-565 | Toter Test-Helfer `canvas_blobs` in `jungler_replay` || canvas_blobs: im ganzen Repo nur die Definition jungler_replay/mod.rs:563. Toter Testhelfer; Entfernen ändert keinen Test.
- TEST-ov-b-terra:F4 (bestätigt) `crates/companion-overlay/tests/jungler_replay/mod.rs:238`, `crates/companion-overlay/test… | Zwei ungenutzte Bestandteile des Jungler-Replay-Helfers entfernen || canvas_blobs 0 Refs; Run.icons nur gesetzt (mod.rs:274), versteckt durch #![allow(dead_code)] in jungler_replay/mod.rs:9
- TEST-ov-b-terra:F2 (bestätigt) `crates/companion-overlay/tests/minimap_replay/mod.rs:398-423`, `crates/companion-overlay/… | Identischen rekursiven Golden-Vergleich nur einmal definieren || jscpd 27-Z.-Klon jungler_replay/mod.rs:617-643 <-> minimap_replay/mod.rs:398-424
- TEST-ov-a-muse:F2 (bestätigt) crates/companion-overlay/tests/panel_augment_badges.rs:33 (auch panel_next_buy.rs:41, pane… | Identische Harness-Helfer in allen vier Panel-Dateien kopiert || install_test_fonts und weitere Harness-Helfer stehen in mehreren Panel-Testdateien (grep). Kandidat für tests/common (E3).
- TEST-ov-a-terra:F1 (bestätigt) `crates/companion-overlay/tests/panel_augment_badges.rs:40-45`, `:93-98`; `crates/companio… | Wiederholte Font- und Event-Helfer gemeinsam bereitstellen || install_test_fonts 10x definiert in overlay/tests (grep), nicht nur 4x
- TEST-ov-c-terra:F3 (bestätigt) `crates/companion-overlay/tests/scenarios.rs:69-74`, `crates/companion-overlay/tests/move_… | Wiederholte Installation derselben Testfonts zentralisieren || install_test_fonts 10x (siehe TEST-ov-a-terra F1)
- TEST-ov-c-muse:F1 (bestätigt) crates/companion-overlay/tests/smoke.rs:1-17, crates/companion-overlay/src/lib.rs:52-63 | `demo_panel` und `smoke.rs` sind reine Spike-Platzhalter ohne Produktreferenz || demo_panel kommt nur in lib.rs (Definition) und tests/smoke.rs vor (grep). Spike-Rest. Smoke-Test und Funktion gemeinsam entfernen bräuchte E3.
- TEST-ov-c-terra:F1 (bestätigt) `crates/companion-overlay/tests/smoke.rs:1-17`; zugehöriger Spike-Code: `crates/companion-… | Überholten Demo-Panel-Spike samt Smoke-Test entfernen || demo_panel nur smoke.rs; Spike-Test sichert nur Demo-Label (überschneidet DC-ov-b-terra F5)