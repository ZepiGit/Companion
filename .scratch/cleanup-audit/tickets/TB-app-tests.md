# Ticket TB-app-tests: merge duplicated test helpers

## Owned paths
- `crates/companion-app/tests/**`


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
Write `.scratch/cleanup-audit/reports/TB-app-tests.md` and repeat a short summary as your final answer: `## Done` (item id, files, lines removed/added),
`## Test counts` (per file: before → after), `## Skipped` (item id, reason), `## Needs another area`,
`## Checks for the orchestrator`.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-08** — orchestrator decision: replace the copied DOM helper in `live_draft_ssr.rs` (and the variant in `overlay_ssr.rs` only if it is behaviorally identical; it is reported to lack the root parameter) by `tests/common/dom_lines.rs`.
  - Kategorie: Test-Infrastruktur
  - Datei:Zeile: app/tests/live_draft_ssr.rs:25-345 ↔ app/tests/common/dom_lines.rs:10-329
  - Beschreibung: 1:1-Kopie des SSR-DOM-Helfers
  - Nachweis: diff über 321 Zeilen: nur 3× `pub` und eine Leerzeile
  - Empfehlung: per `#[path]` einbinden wie die Nachbardateien
  - notwendige Tests: `cargo test --test live_draft_ssr` mit gleicher Fallzahl
  - Quell-IDs: DU-01
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-09** — orchestrator decision: only the helpers inside your paths.
  - Kategorie: Test-Infrastruktur
  - Datei:Zeile: crates/*/tests (repo_root ×12, install_test_fonts ×8, Replay-Gerüste), Backend-In-File-Helfer, Playwright-Helfer (stored, callsOf, openProfile, expectStableScreenshot), App-Test-Executor
  - Beschreibung: Test-Helfer mehrfach kopiert; keine Testfälle betroffen
  - Nachweis: jscpd (Rust-Tests 2,99 %, JS 4,75 %), Funktions-Skript
  - Empfehlung: `tests/common` je Crate, `#[cfg(test)] test_support`, `tests/preview/helpers`; Fallzahl vorher/nachher vergleichen
  - notwendige Tests: `gates.sh rust`, `npm run verify`, `cargo test -- --list`
  - Quell-IDs: DU-22, T-15, DU-16 (Testteil), DU-21 (Spec-Helfer), T-05 (Helfer)
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

## Findings (12 rows; several rows describe the same helper)
Format: `id (lead verdict) location | claim || lead's verification note`

- TEST-app-int-muse:F2 (bestätigt) crates/companion-app/tests/champs_events.rs:23-104, crates/companion-app/tests/champs_even… | Event-Fakes (`TestKey`, `TestConverter`, `RecordingDocument`) in champs_events und overlay_card_disclosure dup… || Event-Fakes doppelt in champs_events.rs und overlay_card_disclosure.rs. Nur Testcode (E3).
- TEST-app-int-terra:F3 (bestätigt) `crates/companion-app/tests/champs_events.rs:23-104`, `:166-191`; `crates/companion-app/te… | Event-Testdoubles für Tastatur und Document zentralisieren || jscpd Klone 34/31/28 Z. champs_events.rs <-> overlay_card_disclosure.rs
- DUP-tests-js-muse:F5 (abgeschwächt) crates/companion-app/tests/champs_events.rs:24-106, crates/companion-app/tests/overlay_car… | TestKey/TestConverter/RecordingDocument-Makro-Harness doppelt (champs_events vs. overlay_card_disclosure) || TestKey/RecordingDocument-Harness ähnlich, aber für verschiedene Events; teilweise teilbar
- DUP-tests-js-muse:F1 (bestätigt) crates/companion-app/tests/live_draft_ssr.rs:25-344, crates/companion-app/tests/overlay_ss… | Kanonischer DOM-Zeilen-Parser dreifach implementiert (live_draft_ssr und overlay_ssr kopieren tests/common/dom… || deckt sich mit T6 und erweitert ihn: neben live_draft_ssr.rs hat auch overlay_ssr.rs einen eigenen parse/lines-Parser (Variante ohne root-Parameter) neben tests/common/dom_lines.rs; Varianten-Unterschiede beim Zusammenle…
- TEST-app-int-muse:F1 (bestätigt) crates/companion-app/tests/live_draft_ssr.rs:25-344, crates/companion-app/tests/overlay_ss… | DOM-Parser dreimal vorhanden — `live_draft_ssr` und `overlay_ssr` kopieren `common/dom_lines.rs` || Deckt sich mit dem bestätigten Befund zum DOM-Parser (overlay_ssr), live_draft_ssr kommt hinzu. Nur Testcode (E3).
- TEST-app-int-terra:F1 (bestätigt) `crates/companion-app/tests/live_draft_ssr.rs:25-344`; Vergleich: `crates/companion-app/te… | Draft-SSR dupliziert den vorhandenen DOM-Orakelhelfer || jscpd 282-Z.-Klon live_draft_ssr.rs:25-306 <-> tests/common/dom_lines.rs:10-291 (+20-Z.-Klon :325-344)
- DUP-tests-js-terra:F3 (bestätigt) `crates/companion-app/tests/live_match_context.rs:24-56,78-154`; `crates/companion-app/tes… | Overlay-Preview-Tests wiederholen dieselbe Katalog-Fixture und Teile des Mounts || Duplikat von TEST-app-int-terra F2
- TEST-app-int-muse:F3 (bestätigt) crates/companion-app/tests/live_match_context.rs:26-154, crates/companion-app/tests/overla… | Preview-Page-Harness in live_match_context und overlay_preview fast identisch || Preview-Harness fast gleich: live_match_context und overlay_preview haben dieselben Hilfsfunktionen in denselben Zeilen (26/41/7x). Nur Testcode (E3).
- TEST-app-int-terra:F2 (bestätigt) `crates/companion-app/tests/live_match_context.rs:24-58`, `crates/companion-app/tests/over… | Gleiche Item- und Diana-Katalog-Fixtures mehrfach aufgebaut || jscpd 47-Z.-Klon live_match_context.rs:13-59 <-> overlay_preview.rs:13-54
- TEST-app-int-muse:F5 (bestätigt) crates/companion-app/tests/ssr.rs:13-17, crates/companion-app/tests/champs_ssr.rs:30-41, c… | `render()`- und Kleinhelfer in neun Testdateien kopiert || render-Helfer mehrfach in den Testdateien. Typische SSR-Testdopplung, gering.
- TEST-app-int-muse:F8 (bestätigt) crates/companion-app/tests/theme_tokens.rs:15-29, crates/companion-app/src/app.rs:39-53 | SHELL_CSS-Dateiliste in theme_tokens dupliziert app.rs — Drift-Risiko || Drift-Risiko echt: SHELL_CSS steht in app.rs:39 privat, die Liste in theme_tokens.rs:15 kopiert sie. Abhilfe bräuchte pub-Export oder include (E3 und API).
- TEST-app-int-muse:F7 (abgeschwächt) crates/companion-app/tests/theme_tokens.rs:200-221, crates/companion-app/tests/theme_token… | WCAG-Tests für `--off` und `--muted` in theme_tokens sind strukturell identisch || Zwei WCAG-Tests mit gleicher Struktur, aber eigener Aussage je Token (E3).