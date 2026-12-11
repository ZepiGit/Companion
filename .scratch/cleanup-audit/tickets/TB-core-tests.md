# Ticket TB-core-tests: merge duplicated test helpers

## Owned paths
- `crates/companion-core/tests/**`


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
Write `.scratch/cleanup-audit/reports/TB-core-tests.md` and repeat a short summary as your final answer: `## Done` (item id, files, lines removed/added),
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

## Findings (8 rows; several rows describe the same helper)
Format: `id (lead verdict) location | claim || lead's verification note`

- TEST-core-a-muse:F5 (bestätigt) `crates/companion-core/tests/champs_model_rules.rs:1003-1010` | Drei `replace_tokens`-Implementierungen im Produkt, der Test folgt der Dopplung || Deckt sich mit replace_tokens 2× im Produkt (schon bestätigt).
- TEST-core-a-muse:F3 (bestätigt) `crates/companion-core/tests/common/mod.rs:50-84` | `assert_json_close` wortgleich in `companion-core` und `companion-ipc` gespiegelt || assert_json_close steht in core/tests/common und ipc/tests/common (jscpd, wortgleich). Teilen ginge nur über eine Test-Support-Crate oder #[path], also Testinfrastruktur (E3).
- TEST-core-b-muse:F1 (bestätigt) crates/companion-core/tests/overlay_item_diff_view.rs:29, crates/companion-core/tests/over… | Identische Testhelfer `fixture`/`apply_edits`/`assets_of`/`lang_of` in mehreren Test-Binaries dupliziert || Testhelfer kopiert (jscpd-Paare, deckt sich mit TEST-core-a F2). Kandidat für tests/common (E3).
- TEST-core-b-terra:F1 (bestätigt) `crates/companion-core/tests/overlay_item_diff_view.rs:29-58`, `crates/companion-core/test… | Wiederholte Preview-Katalog- und Edit-Helfer zusammenführen || jscpd 36-Z.-Klon overlay_item_diff_view.rs:24-59 <-> overlay_next_buy.rs:25-60
- TEST-core-b-terra:F2 (abgeschwächt) `crates/companion-core/tests/overlay_timeline.rs:84-103`, `crates/companion-core/tests/ove… | Golden-Vergleichsschleife mit vollständiger Fehlerliste gemeinsam implementieren || Vergleichsschleifen ähnlich, aber pro Test unterschiedliche Fallauswahl; Konsolidierung ok, geringer Nutzen
- TEST-core-a-muse:F2 (bestätigt) `crates/companion-core/tests/profile_collection.rs:29-60`, `crates/companion-core/tests/mi… | Exakt duplizierte Test-Helfer (`case`, `assets_of`, `lang_of`, `parse`) statt `common` || Testhelfer laut jscpd und Muse wortgleich (profile_collection, profile_pool, parse 3×). Kandidat für tests/common (E3).
- TEST-core-a-terra:F1 (bestätigt) `crates/companion-core/tests/profile_collection.rs:29-60`, `crates/companion-core/tests/pr… | Doppelte Golden-Testhelfer innerhalb von `companion-core` zusammenführen || jscpd 27-Z.-Klon profile_collection.rs:36-62 <-> profile_pool.rs:30-56
- TEST-core-b-terra:F3 (bestätigt) `crates/companion-core/tests/profile_pool.rs:22-54`; Vergleich: `crates/companion-core/tes… | Gleiche Profil-Golden-Helfer teilen || Duplikat von TEST-core-a-terra F1