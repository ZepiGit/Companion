# Ticket A-docs-02

## Owned paths
- `docs/archive/handoffs/2026-09-01-aram-arena-build-variants.md`
- `docs/archive/handoffs/2026-09-01-aram-mayhem-build-variants.md`
- `docs/archive/handoffs/2026-09-01-collection-rarity-order.md`
- `docs/archive/handoffs/2026-09-01-phase-2-5-hardening.md`
- `docs/archive/handoffs/2026-09-02-draft-board.md`
- `docs/archive/handoffs/2026-09-02-elweather-terminal.md`
- `docs/archive/handoffs/2026-09-02-parsebot-sources.md`
- `docs/archive/handoffs/2026-09-06-parseresolve.md`
- `docs/archive/handoffs/2026-09-08-offene-ressourcenmassnahmen.md`
- `docs/archive/reference/ACCESSIBILITY_AUDIT.md`
- `docs/archive/reference/DIRECTX_OVERLAY_IMPLEMENTATION.md`
- `docs/archive/reference/FULLSCREEN_OVERLAY_SOLUTION.md`
- `docs/mapping/aram-heal-timers.md`
- `docs/mapping/item-diff.md`
- `docs/mapping/next-parity.md`
- `docs/mapping/overlay-cards.md`
- `docs/mapping/overlay-native-renderer.md`
- `docs/mockups/builds-redesign.png`
- `docs/reference/INGAME_OVERLAYS.md`
- `docs/reference/TESTING_STRATEGY.md`
- `docs/research/overlays/2026-10-16/BRIEF-IST.md`
- `docs/research/overlays/2026-10-16/BRIEF-RE.md`
- `docs/research/overlays/2026-10-16/DECISION-LOG.md`
- `docs/research/overlays/2026-10-16/PLAN.md`
- `docs/research/overlays/2026-10-16/README.md`
- `docs/research/overlays/2026-10-16/VERIFY-LOG.md`
- `docs/research/overlays/2026-10-16/evidence-augment-parity.md`
- `docs/research/overlays/2026-10-16/ist-aram-heal.md`
- `docs/research/overlays/2026-10-16/ist-augments.md`
- `docs/research/overlays/2026-10-16/ist-fullscreen.md`
- `docs/research/overlays/2026-10-16/ist-inhib.md`
- `docs/research/overlays/2026-10-16/ist-item-diff.md`
- `docs/research/overlays/2026-10-16/ist-jungle-route.md`
- `docs/research/overlays/2026-10-16/ist-loadscreen.md`
- `docs/research/overlays/2026-10-16/ist-overlay-tab.md`
- `docs/research/overlays/2026-10-16/ist-ult-timers.md`
- `docs/research/overlays/2026-10-16/ist-wards.md`
- `docs/research/overlays/2026-10-16/spec-aram-heal.md`
- `docs/research/overlays/2026-10-16/spec-augments.md`
- `docs/research/overlays/2026-10-16/spec-fullscreen.md`
- `docs/research/overlays/2026-10-16/spec-inhib.md`
- `docs/research/overlays/2026-10-16/spec-item-diff.md`
- `docs/research/overlays/2026-10-16/spec-jungle-route.md`
- `docs/research/overlays/2026-10-16/spec-loadscreen.md`
- `docs/research/overlays/2026-10-16/spec-ult-timers.md`
- `docs/research/overlays/2026-10-16/tickets/T1.1.md`
- `docs/research/overlays/2026-10-16/tickets/T1.2.md`
- `docs/research/overlays/2026-10-16/tickets/T2.5.md`
- `docs/research/overlays/2026-10-16/tickets/T2.6.md`
- `docs/research/overlays/2026-10-16/tickets/T2.7.md`
- `docs/research/overlays/2026-10-16/tickets/T2.8.md`
- `docs/research/overlays/2026-10-16/tickets/T2.9-HANDOVER.md`
- `docs/research/overlays/2026-10-16/tickets/T2.9.md`
- `docs/research/overlays/2026-10-16/tickets/T3.1.md`
- `docs/research/overlays/2026-10-16/tickets/T4.1.md`
- `docs/research/overlays/2026-10-16/tickets/T5.2.md`
- `docs/research/overlays/2026-10-16/tickets/TEMPLATE.md`
- `docs/research/overlays/2026-10-16/ult-memory-read-plan.md`
- `docs/research/overlays/2026-10-19/PREVIEW-DESIGN.md`
- `docs/research/overlays/augment-blitz-deep-dive.md`
- `docs/research/overlays/augment-companion-diagnosis.md`
- `docs/research/overlays/augment-implementation-validation.md`
- `docs/research/overlays/augment-opgg-deep-dive.md`
- `docs/research/overlays/blitz.md`
- `docs/research/overlays/companion-audit.md`
- `docs/research/overlays/feature-matrix.md`
- `docs/research/overlays/implementation-plan.md`
- `docs/research/overlays/technical-findings.md`
- `docs/research/overlays/validation.md`

## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). The repo root is the current working
directory. Crates, in dependency order: `companion-core` (pure logic, no I/O), `companion-ipc` (wire contract; uses core),
`companion-backend` (LCU, live client, providers, SQLite; uses core, ipc), `companion-win` (Win32 layer; uses backend, ipc),
`companion-overlay` (egui overlay process; uses core, ipc), `companion-app` (Dioxus app in its OWN cargo workspace; uses all others).
The app crate also builds for wasm (`#[cfg(target_arch = "wasm32")]`) for the preview/Playwright suite. `#[cfg(windows)]` code is
live product code. Linux does not matter.

A read-only audit produced the candidate findings below. **Nobody has verified them.** They are candidates, not facts: earlier
verification rounds found that more than half of such findings overstate or misplace the issue. A first cleanup round already
landed 17 commits after the audit, so line numbers are stale, texts are terse one-liners (German), and many items are already
fixed. Locate every item by its symbol names and the described pattern. The same issue is usually reported two to four times
(two audit strands, several passes): treat those rows as one issue.

Already in place from the first round (use them, do not rebuild them): `companion_core::js_value` (the JS-semantics helpers
`truthy`, `number`, `js_string`, whitespace); the cargo feature `test-support` of `companion-core`
(`#[cfg(any(test, feature = "test-support"))]`, enabled only through dev-dependencies of core, overlay and app); shared test helpers
in `crates/companion-{core,ipc,overlay,app}/tests/common/`.

## Your job
For EVERY finding row: (1) analyse what it claims, (2) verify the claim against the current code with repo-wide searches,
(3) if it is true and a change is allowed by the rules, make the change, (4) record a verdict. Work file by file.

## Rules (binding)
1. **Owned paths only.** Edit only files listed under "Owned paths". Other agents edit other files of the repo at the same time.
   If a true finding needs an edit outside your paths, do not make it; give it the verdict CROSS and describe the exact change
   (file, symbol, what to do). Never revert, move or reformat code you do not own. Never create new files.
2. **Verify before you change.** For every item, search the whole repo for the symbol: all six crates (`src` and `tests`),
   `tests/preview`, `tools`, `scripts`, strings inside `document::eval` / `rsx!` / JS string constants, CSS selectors, macros,
   `#[cfg(windows)]`, `#[cfg(test)]`, `#[cfg(target_arch = "wasm32")]` code, `pub use` re-exports, `docs/` tables that name tests.
   If the code contradicts the item, do nothing and give the verdict FALSE with one sentence of proof.
3. **Allowed changes, by class:**
   - DEAD: zero references anywhere, tests included → delete completely (item, imports, doc comments, re-exports, helpers that
     become unused). A struct field that is written but never read → delete field and writes, UNLESS the struct derives or
     implements `PartialEq`/`Eq`/`Hash`/`Ord`/`Debug`-compared-in-tests/`Serialize`/`Deserialize` and values of it are compared,
     hashed, serialized, sent over IPC or persisted (then the field takes part in behavior: verdict FALSE or RULE).
   - DEAD WITH OWN TESTS: the only callers are unit tests in the same file that exercise nothing but this item → delete item and
     those tests; list every deleted test by name with your search proof. If such a test also asserts behavior of live code → RULE.
   - TEST-ONLY: production item used only by `#[cfg(test)]` code of the same crate → put it behind `#[cfg(test)]` or move it into
     the test module. In `companion-core`, an item used only by integration tests (`tests/` directories of any crate) may go
     behind `#[cfg(any(test, feature = "test-support"))]` — but only if NO non-test code of any crate uses it. In the other
     crates, an item used by integration tests stays as it is → verdict CROSS with the note "needs test-support feature".
   - DUPLICATE: copies that behave identically for every input (check NaN, empty, negative, unknown value, error handling, limits,
     locale, trimming, rounding). The canonical copy is the one in the lowest crate of the dependency order above; inside one
     crate, the copy whose file path sorts first alphabetically (an existing shared module such as `js_value.rs` always wins).
     If YOU own the non-canonical copy and the canonical copy is already reachable from your file without editing its file
     (visibility and crate dependency allow it) → delete your copy and call the canonical one. If you own the canonical copy,
     do nothing in your file (verdict CROSS only if the other side needs your copy made visible — then say so; do not widen
     visibility on your own). If both copies are in your owned paths → merge them. Copies that differ in any edge case → verdict
     RULE and name the difference.
   - VISIBILITY: narrow `pub` to `pub(crate)`/private only when nothing outside the crate/module uses it (integration tests in
     `tests/` are outside the crate). Never widen visibility.
   - COMMENT/DOC: fix or remove a comment or doc sentence that states something false about the current code. Do NOT mass-edit
     provenance comments that merely cite the old `ui/*.js` or `src-tauri` sources.
   - SIMPLIFY: a local, behavior-preserving simplification the finding describes (redundant clone, double computation, needless
     wrapper with one caller, parameter that every caller passes identically) → allowed when every caller is in your owned paths
     and the observable result is identical for every input.
4. **Runtime behavior never changes in this ticket.** UI output, markup, events, persisted data, network requests, request order,
   timing, log lines and error texts stay as they are. A finding that asks for a behavior change (bug, missing check, race,
   robustness, performance trade-off) is NOT implemented here: verify it and give the verdict BUG (you can show by reading the
   code that the faulty behavior really occurs; state the trigger and the wrong result in one or two sentences) or FALSE.
5. **Never touch:** IPC command/event names (`CommandName`, `EventName`), payload JSON shapes and serde attributes, storage keys
   (`PrefKeys`, `*_v1`/`*_v2` strings), SQLite `MIGRATIONS`, CLI flags and environment variable names, golden and snapshot files
   (`tests/golden`, `*-snapshots`, `__snapshots__`), `native_overlay_bridge.rs`, `bridge_frame.rs`, everything under
   `native-overlay/`, the shell-window layer (`OverlaySwitch`, `LoadscreenSwitch`, `NoWindow`, `NoShellWindow`, `NO_WINDOW`,
   `shell_state`, `activate_with`), the OP.GG trends HTML fallback (`opgg_champion_trends`, `parse_opgg_trends`), the boots id
   lists (`BOOTS_IDS`), every `js_round` variant and every `.round()` call the finding wants to replace by it, the LCU write path
   (`lcu_post`, `lcu_delete`, `lcu_patch`, `import_runes`, `import_spells`), `set_borderless_windowed`, dependency manifests
   (`Cargo.toml`, `Cargo.lock`, `package.json`, `deny.toml`), and the five security-sensitive files `lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `game_config.rs`, `win_overlay.rs`. True findings about these get the verdict CROSS
   (they are handled centrally later) with your verification result.
6. **Tests.** Never delete, skip, `#[ignore]` or weaken a test, except: (a) rule 3 "DEAD WITH OWN TESTS"; (b) two tests in the
   same crate whose bodies are identical token for token apart from the test name → delete one and name both; (c) a test that
   calls no product code at all (it asserts only on literals or on its own fixtures) → delete it and quote the proof.
   A test that "overlaps" another one but has a different input or assertion stays (verdict RULE). Duplicate test HELPERS may be
   merged into an existing helper file of the same crate only when both files are in your owned paths.
7. **i18n catalog** (`assets/i18n.json`): a key may be deleted (in all four languages `en`, `de`, `es`, `ko`, and `fr` if present)
   only when no literal use exists anywhere and no code builds the key from parts (search every prefix of the key up to each dot,
   e.g. `"pet."`, `format!("pet.{}"`), and no golden or snapshot contains it.
8. **Markup, CSS, selectors.** A class name, attribute, id, CSS rule or custom property may be removed only when no Rust `rsx!`,
   no JS/eval string, no CSS file, no test (SSR tests pin attributes and classes) and no Playwright spec mentions it.
9. Comments are English and explain why; no ticket or finding ids in code. Keep each file's line endings and formatting style.
10. Do not run builds, tests, linters or formatters, and no git command that writes. The orchestrator runs the gates. Because you
   cannot compile: after every deletion, move or visibility change, search the symbol again across the repo and check `use`
   lists, `mod` declarations, re-exports, match arms, struct literals, trait impls and tests; remove imports that became unused
   and never leave an item that is now unused in the feature-less build (`#[cfg(test)]`-only users do not count as users of an
   ungated item). Use `lsp` references/diagnostics if available. Do your own searches; do not spawn other agents.
11. When in doubt, do not change the code: an unchanged finding with a clear verdict is a good result; a broken build or a
   changed behavior is not.

## Extra rules for this ticket (documentation)
- A sentence, table row, command or path in a LIVING document that is false about the current repo → correct it minimally after
  verifying against the code (file exists? command exists in `package.json`/`scripts/`? symbol exists?). Do not rewrite style.
- HISTORICAL records are never rewritten → verdict RULE: `CHANGELOG.md`, `docs/HISTORY.md`, `docs/handoffs/**`, `docs/archive/**`,
  decided entries of `docs/DECISIONS.md` and `docs/adr/**`, research notes, reports with a date in their name. Moving, archiving or
  deleting documents is not part of this ticket → verdict RULE.
- `docs/APP_TESTS.md`, `docs/OVERLAY_TESTS.md`, `docs/mapping/**`: every reference `crates/…rs::test_name` must name an existing
  test (the script `scripts/mapping-check.mjs` checks it; you may run `node scripts/mapping-check.mjs`, it only reads).
- Generated or binary artifacts (`*.png`, `*.html` under `docs/architecture`, `*.json` diagrams) are not edited → RULE.
- Language of each document stays as it is (most are German).

## Output (both files are mandatory; write them with the write tool; they are outside "Owned paths" on purpose)
1. `.scratch/cleanup-audit/r2/verdicts/A-docs-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-docs-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (133 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `docs/archive/handoffs/2026-09-01-aram-arena-build-variants.md` (1)

1 | docs | 73–75 | aram-arena-Nachweis nennt einen nicht mehr existierenden Testnamen | 80 | korrigiert

### `docs/archive/handoffs/2026-09-01-aram-mayhem-build-variants.md` (2)

2 | docs | 22–31 | Sechs Handoffs referenzieren die entfernte Tauri/JS-Codebasis; Inhalt weitgehend in DECISIONS/Code konsolidiert | 70 | korrigiert
3 | docs | 1–49 | Aram-Mayhem-Handoff ist abgeschlossen, die Build-Profil-Logik ist entfernt | 75 | korrigiert

### `docs/archive/handoffs/2026-09-01-collection-rarity-order.md` (1)

4 | docs | 1–140 | Collection-Rarity-Handoff ist abgeschlossen, die Entscheidung steht im Code | 80 | korrigiert

### `docs/archive/handoffs/2026-09-01-phase-2-5-hardening.md` (1)

5 | docs | 1–122 | Phase-2-5-Handoff dupliziert die offenen Punkte aus DECISIONS §D und verweist auf eine gelöschte Datei | 75 | bestätigt

### `docs/archive/handoffs/2026-09-02-draft-board.md` (1)

6 | docs | 1–93 | Draft-Board-Handoff ist abgeschlossen, das Feature lebt in companion-core weiter | 75 | bestätigt

### `docs/archive/handoffs/2026-09-02-elweather-terminal.md` (1)

7 | docs | 1–55 | Elweather-Handoff ist durch die Entscheidung vom 2026-09-04 überholt | 75 | bestätigt

### `docs/archive/handoffs/2026-09-02-parsebot-sources.md` (1)

8 | docs | 1–92 | Parse.bot-Handoff beschreibt eine entfernte Integration | 75 | korrigiert

### `docs/archive/handoffs/2026-09-06-parseresolve.md` (2)

9 | docs | 1–913 | parseresolve-Handoff (913 Zeilen) ist durch Implementierung und Code-Kommentare überholt; nur die dpm/LoG-Ablehnungsbegründung ist noch einzigartig | 75 | bestätigt
10 | docs | 1–913 | ParseResolve-Handoff ist abgeschlossen und durch D-50 überholt | 60 | korrigiert

### `docs/archive/handoffs/2026-09-08-offene-ressourcenmassnahmen.md` (5)

11 | docs | 1–113 | Handoff abgeschlossen, Kürzung oder Löschung nur nach Vorarbeit | 60 | korrigiert
12 | docs | 1 | Handoff widerspricht sich selbst — §1–§3 fordern bereits erledigte/verworfenene Maßnahmen über gelöschte Pfade | 90 | korrigiert
13 | docs | 51–56 | Anker und Pfade der Tauri-Ära existieren nicht mehr | 95 | bestätigt
14 | docs | 1 | M3-Spezifikation in §3 widerspricht §0 und dem Code | 85 | bestätigt
15 | docs | 82–101 | §3 weist alle neun IDs als „Offen und freigegeben“ aus, obwohl §0 sie entschieden hat | 85 | neu

### `docs/archive/reference/ACCESSIBILITY_AUDIT.md` (2)

16 | docs | 1–711 | ACCESSIBILITY_AUDIT ist abgeschlossen und beschreibt die gelöschte Tauri-Oberfläche | 80 | korrigiert
17 | docs | 5–711 | ACCESSIBILITY_AUDIT führt behobene WCAG-Punkte als OPEN/Release-Blocker gegen die nicht mehr existierende `ui/`-Codebasis | 85 | korrigiert

### `docs/archive/reference/DIRECTX_OVERLAY_IMPLEMENTATION.md` (3)

18 | docs | 1–507 | DIRECTX_OVERLAY_IMPLEMENTATION trägt veralteten Kopf, der D-65/D-70 und native-overlay/ widerspricht | 85 | korrigiert
19 | docs | 23–507 | DIRECTX-Plan-Körper beschreibt nie gebauten Tauri-Injector; offener „Decision Point“ am Ende ist abgeschlossen | 85 | bestätigt
20 | docs | 1–19 | DIRECTX-Banner/Frontmatter behauptet aktuelle Ablehnung, die durch D-65/D-70 überholt ist; Verweispfade tot | 95 | korrigiert

### `docs/archive/reference/FULLSCREEN_OVERLAY_SOLUTION.md` (2)

21 | docs | 1–411 | Die archivierte Fullscreen-Studie ist in Plan und Pfaden überholt | 75 | bestätigt
22 | docs | 4 | Archiv-Dokument `FULLSCREEN_OVERLAY_SOLUTION.md` zeigt auf gelöschte `src-tauri`-Pfade und nicht mehr existierende Dokumente | 90 | korrigiert

### `docs/mapping/aram-heal-timers.md` (1)

23 | docs | 5–13 | Zeilenanker der Mapping-Fragmente sind systematisch driftig — und das Prüfskript läuft in keinem Gate und prüft die Anker nicht | 92 | korrigiert

### `docs/mapping/item-diff.md` (2)

24 | docs | 8 | `item-diff.md` (und `overlay-w2-integration.md`) zitieren gelöschte Panel-Tests in `panel_item_diff.rs` — die Datei hat nur noch 12 Funktionen | 90 | neu
25 | docs | 8–40 | Die Panel-Spalte der item-diff-Zuordnung nennt Tests, die in panel_item_diff.rs nicht stehen | 90 | korrigiert

### `docs/mapping/next-parity.md` (2)

26 | docs | 3 | Einleitung von `next-parity.md` behauptet wider besseres Wissen, es gebe keinen Ersatztest | 95 | korrigiert
27 | docs | 3 | Die Einleitung der next-parity-Zuordnung behauptet, es gebe keinen Ersatztest | 95 | bestätigt

### `docs/mapping/overlay-cards.md` (1)

28 | docs | 32 | Zuordnungen nennen nicht existierende Tests oder eine Golden-ID; Zeilenanker zusätzlich gedriftet | 85 | korrigiert

### `docs/mapping/overlay-native-renderer.md` (1)

29 | docs | 5–6 | `overlay-native-renderer.md` verweist auf gelöschten Renderer-Schalter-Test und tote Webview-Welt | 95 | bestätigt

### `docs/mockups/builds-redesign.png` (1)

30 | docs | – | Die drei Mockups zeigen teils veraltete UI-Texte und eine Tab-Leiste ohne Profil (schwacher Kandidat) | 15 | korrigiert

### `docs/reference/INGAME_OVERLAYS.md` (2)

31 | docs | 1–91 | INGAME_OVERLAYS.md präsentiert abgeschlossene Wellen und die gelöschte overlay.js-Architektur als aktuellen Plan | 88 | korrigiert
32 | docs | 10–11 | INGAME_OVERLAYS.md nennt im Architekturabschnitt entfallene Komponenten und hat einen pauschalen Vanguard-Abschnitt | 80 | korrigiert

### `docs/reference/TESTING_STRATEGY.md` (2)

33 | docs | 1–377 | TESTING_STRATEGY.md beschreibt eine nicht mehr existierende Tauri-/JS-Toolchain | 95 | bestätigt
34 | docs | 1–377 | TESTING_STRATEGY.md beschreibt den Tauri/JS-Stand und ist laut Doku-Index nur noch Historie | 90 | bestätigt

### `docs/research/overlays/2026-10-16/BRIEF-IST.md` (2)

35 | docs | 1–23 | BRIEF-IST.md verweist auf alte Arbeitsbaum-Pfade und gelöschte Dateien — Stale-Kopf einer abgeschlossenen Welle | 80 | korrigiert
36 | docs | 1–23 | BRIEF-IST.md ist ein abgeschlossener Phase-1-Brief und nennt nicht mehr vorhandene Tauri-Dateien | 50 | korrigiert

### `docs/research/overlays/2026-10-16/BRIEF-RE.md` (1)

37 | docs | 1–47 | Zehn abgeschlossene Tauri-Ära-Auftragsdokumente als aktuelle Arbeitsgrundlage unmarkiert | 95 | korrigiert

### `docs/research/overlays/2026-10-16/DECISION-LOG.md` (1)

38 | docs | 1–53 | DECISION-LOG.md dupliziert DECISIONS und nennt zwei fehlende Dateien | 60 | korrigiert

### `docs/research/overlays/2026-10-16/PLAN.md` (1)

39 | docs | 1–147 | PLAN.md ist eine abgeschlossene Auftrags-Synthese mit toten Besitzlisten | 80 | bestätigt

### `docs/research/overlays/2026-10-16/README.md` (1)

40 | docs | 19 | Ordner-README enthält überholte Statusaussagen | 40 | korrigiert

### `docs/research/overlays/2026-10-16/VERIFY-LOG.md` (1)

41 | docs | 21–83 | VERIFY-LOG.md und DECISION-LOG.md suggerieren aktuellen Release-Stand (Build 34, „npm run verify exit 0“) | 92 | bestätigt

### `docs/research/overlays/2026-10-16/evidence-augment-parity.md` (2)

42 | docs | 1–83 | evidence-augment-parity.md enthält veraltete Companion-Seite | 75 | korrigiert
43 | docs | 7–83 | evidence-augment-parity.md — Companion-Ist-Teil veraltet, Blitz-Evidenz noch belegt zitiert | 90 | korrigiert

### `docs/research/overlays/2026-10-16/ist-aram-heal.md` (2)

44 | docs | 145–154 | ist-aram-heal.md ist überholt, die offene Frage ist nur hier und im Code-Kommentar dokumentiert | 65 | korrigiert
45 | docs | 7–154 | ist-*.md und PLAN.md beschreiben gelöschten Code als Ist-Stand mit toten Zeilenverweisen | 90 | korrigiert

### `docs/research/overlays/2026-10-16/ist-augments.md` (1)

46 | docs | 1–277 | ist-augments.md ist überholte Vorab-Analyse | 85 | korrigiert

### `docs/research/overlays/2026-10-16/ist-fullscreen.md` (1)

47 | docs | 1–309 | ist-fullscreen.md beschreibt einen verworfenen Desktop-/Injector-Pfad | 85 | korrigiert

### `docs/research/overlays/2026-10-16/ist-inhib.md` (1)

48 | docs | 1–162 | ist-inhib.md ist überholt und verweist auf nicht existierende Tests | 75 | korrigiert

### `docs/research/overlays/2026-10-16/ist-item-diff.md` (2)

49 | docs | 1–176 | ist-item-diff.md beschreibt gelöschten Tauri-Stand, Feature längst in Rust umgesetzt | 95 | korrigiert
50 | docs | 1–176 | ist-item-diff.md beschreibt den gelöschten Tauri/JS-Stand | 90 | korrigiert

### `docs/research/overlays/2026-10-16/ist-jungle-route.md` (2)

51 | docs | 1–175 | ist-jungle-route.md beschreibt gelöschten Tauri-Stand, Jungle-Route per D-68 umgesetzt | 95 | korrigiert
52 | docs | 1–175 | ist-jungle-route.md beschreibt den gelöschten Tauri/JS-Stand und ist durch D-68 überholt | 90 | korrigiert

### `docs/research/overlays/2026-10-16/ist-loadscreen.md` (3)

53 | docs | 1–282 | `ist-loadscreen.md` beschreibt gelöschten Tauri-Stack, Feature längst in Rust gebaut | 92 | korrigiert
54 | docs | 5 | ist-loadscreen überholt, Loadscreen umgesetzt (Tickets 38/42) | 95 | korrigiert
55 | docs | 14 | Tote `graphify-out/`-Navigationsanker in drei der fünf Dateien (von Lauf 1 übersehen) | 95 | neu

### `docs/research/overlays/2026-10-16/ist-overlay-tab.md` (2)

56 | docs | 1–284 | `ist-overlay-tab.md` beschreibt gelöschten Tauri-Stack, Karten-UI längst in Dioxus gebaut | 92 | korrigiert
57 | docs | 9 | ist-overlay-tab überholt, Kartengrid umgesetzt (Ticket 49) | 95 | korrigiert

### `docs/research/overlays/2026-10-16/ist-ult-timers.md` (2)

58 | docs | 1–145 | `ist-ult-timers.md` – Feature per Entscheid verworfen, offene Fragen überholt | 90 | korrigiert
59 | docs | 136–145 | ist-ult-timers überholt, Ticketskizzen durch D-69 (proposed) ausgesetzt | 70 | korrigiert

### `docs/research/overlays/2026-10-16/ist-wards.md` (2)

60 | docs | 1–181 | `ist-wards.md` beschreibt nicht existenten Ist-Stand, Counter ist gebaut | 93 | korrigiert
61 | docs | 9 | ist-wards überholt, „kein Wardcounter“ durch Ticket 31 widerlegt | 95 | korrigiert

### `docs/research/overlays/2026-10-16/spec-aram-heal.md` (1)

62 | docs | 1–303 | `spec-aram-heal.md` wird noch vom Produkt zitiert – nicht löschen, nur als RE-Evidenz kennzeichnen | 88 | korrigiert

### `docs/research/overlays/2026-10-16/spec-augments.md` (8)

63 | docs | 125 | spec-augments §8 und Inline-Anker verweisen auf gelöschte ui/- und src-tauri/-Dateien | 90 | bestätigt
64 | docs | 125 | Gelöschte JS-/Tauri-Dateien mit Zeilennummern als Ist-Belege in augments/inhib/item-diff | 85 | korrigiert
65 | docs | 22 | Nicht-repoerbare RE-Quellpfade, tote Session-Artefakte und REA-Evidence-IDs in den Quellenregistern | 80 | korrigiert
66 | docs | 3 | Specs ohne Historizitätsbanner — Tauri-Stand von 2026-10-16 wird als aktueller Ist verkauft | 90 | korrigiert
67 | docs | 13 | DECISIONS.md-Zeilenverweise in allen vier Specs verrutscht oder auf falsche Entscheidung zeigend | 90 | korrigiert
68 | docs | 285–302 | spec-augments §8 ticketfähige Abweichungsliste wird als offenes Backlog gelesen — Status je AUG-ID differenziert nachtragen | 75 | korrigiert
69 | docs | 153–174 | Zeilenverweise auf fortbestehende Rust-Dateien (ohne Pfadpräfix) verrutscht | 75 | neu
70 | docs | 124 | spec-augments §4.2/§5 und AUG-10 verweisen auf Zeilen in augment_overlay.rs/-capture.rs, die jetzt anderen Code enthalten | 85 | korrigiert

### `docs/research/overlays/2026-10-16/spec-fullscreen.md` (2)

71 | docs | 299–304 | spec-fullscreen „Konkrete Empfehlung und Abnahmekriterien" durch D-70 überholt | 85 | korrigiert
72 | docs | 9 | Zeilenanker auf docs/DECISIONS.md verrutscht (D-64 statt D-65, D-54 statt D-55) | 95 | korrigiert

### `docs/research/overlays/2026-10-16/spec-inhib.md` (2)

73 | docs | 3 | spec-inhib §9 und C1–C4 verweisen auf gelöschte ui/- und src-tauri/-Dateien | 90 | bestätigt
74 | docs | 14 | spec-inhib „offene" 250s/300s- und Respawn-Fragen durch D-66 entschieden | 90 | bestätigt

### `docs/research/overlays/2026-10-16/spec-item-diff.md` (2)

75 | docs | 3 | spec-item-diff §7.2 und C1 verweisen auf gelöschte Tauri-Frontend-Dateien | 90 | bestätigt
76 | docs | 177–190 | spec-item-diff §7.2/Ist und §13-Fragen durch D-66/L-05 und Umsetzung überholt | 80 | korrigiert

### `docs/research/overlays/2026-10-16/spec-jungle-route.md` (3)

77 | docs | 152 | Zeilenverweise auf docs/DECISIONS.md sind verrutscht | 90 | korrigiert
78 | docs | 30–36 | Tote Companion-Quellpfade (Tauri/ui-Ära) in spec-jungle-route und spec-loadscreen | 85 | korrigiert
79 | docs | 3 | Umsetzungsstatus und Offene Fragen in drei Specs sind überholt, ohne Vermerk | 85 | korrigiert

### `docs/research/overlays/2026-10-16/spec-loadscreen.md` (2)

80 | docs | 209 | spec-loadscreen.md enthält im Ist-/Companion-Anhang gelöschte Tauri-Details (tauri.conf.json, set_ignore_cursor_events, focusable) | 88 | bestätigt
81 | docs | 190 | spec-loadscreen behauptet eine ausdrückliche Ablösung von D-29 durch D-51, DECISIONS belegt sie nicht | 75 | bestätigt

### `docs/research/overlays/2026-10-16/spec-ult-timers.md` (2)

82 | docs | 1–289 | spec-ult-timers.md ist die einzige Spec ohne Produktumsetzung — ihr RE-Beleg wird noch vom (ebenfalls archivierten) Ult-Planung getragen | 90 | bestätigt
83 | docs | 282–289 | spec-ult-timers §13 stellt bereits entschiedene Fragen als offen dar (L-15) | 80 | neu

### `docs/research/overlays/2026-10-16/tickets/T1.1.md` (2)

84 | docs | 1–191 | T1.1.md ist ein ausgeführtes Implementierungsticket mit Besitz-/Dateilisten für gelöschte Dateien | 92 | bestätigt
85 | docs | 1–14 | Ticket T1.1 zielt auf entfernte ui/-Dateien und ist abgeschlossen | 85 | korrigiert

### `docs/research/overlays/2026-10-16/tickets/T1.2.md` (2)

86 | docs | 1 | Sieben abgeschlossene JS-/Tauri-Implementierungstickets auf gelöschte Zielpfade | 90 | korrigiert
87 | docs | 1–266 | Sieben abgeschlossene Tauri/Node-Tickets sind überholt | 85 | korrigiert

### `docs/research/overlays/2026-10-16/tickets/T2.5.md` (2)

88 | docs | 1–184 | T2.5/T2.6/T2.7/T2.8 — Implementierungstickets auf gelöschte Tauri-Pfade, Arbeit abgeschlossen | 90 | korrigiert
89 | docs | 8–12 | T2.5-Ticket: Unknown-Regel widerspricht Code, Besitzpfade gelöscht | 90 | korrigiert

### `docs/research/overlays/2026-10-16/tickets/T2.6.md` (1)

90 | docs | 8–9 | T2.6-Ticket: ui/aram-heal-timers.js gelöscht, Inhalt in companion-core umgesetzt | 90 | bestätigt

### `docs/research/overlays/2026-10-16/tickets/T2.7.md` (1)

91 | docs | 10–13 | T2.7-Ticket: Besitzpfade auf gelöschtem src-tauri/, Code und Fixture in crates/companion-backend | 90 | bestätigt

### `docs/research/overlays/2026-10-16/tickets/T2.8.md` (1)

92 | docs | 10–14 | T2.8-Ticket: ui/-Besitzdateien und Preview-Spec fehlen, Renderer in companion-core | 85 | korrigiert

### `docs/research/overlays/2026-10-16/tickets/T2.9-HANDOVER.md` (2)

93 | docs | 1–23 | T2.9-HANDOVER.md — Übergabenotizen zu einem gelöschten Boot-/Tauri-Baum, Ziel-Ticket selbst veraltet | 90 | korrigiert
94 | docs | 3 | T2.9-Übergabe: ui/-Bootketten und Modul-APIs überholt | 90 | korrigiert

### `docs/research/overlays/2026-10-16/tickets/T2.9.md` (3)

95 | docs | 1–269 | Sieben abgeschlossene Overlay-Tickets nach docs/archive verschieben | 90 | korrigiert
96 | docs | 3 | Vier abgeschlossene Frontend-Integrationstickets (T2.9, T3.2, T3.4, T3.5) beschreiben nur noch nicht existente `ui/`- und Tauri-Dateien | 80 | korrigiert
97 | test-obsolete | 17 | Tickets nennen nicht vorhandene Preview-Spec-Dateien als Abnahmeziele | 85 | korrigiert

### `docs/research/overlays/2026-10-16/tickets/T3.1.md` (1)

98 | docs | 9 | Backend-Tickets T3.1 und T5.1 nennen gelöschte `src-tauri/`-Pfade, obwohl ihre Verträge in Rust-Crates fortleben | 80 | korrigiert

### `docs/research/overlays/2026-10-16/tickets/T4.1.md` (1)

99 | docs | 1–298 | T4.1 wird noch aus der README verlinkt, verweist aber auf gelöschte JS-Testmatrix und überholte Zählungen | 85 | korrigiert

### `docs/research/overlays/2026-10-16/tickets/T5.2.md` (2)

100 | docs | 1–553 | Abgeschlossenes T5.2-Ticket verweist auf entfernte ui/ und src-tauri/-Pfade | 90 | korrigiert
101 | docs | 1–553 | Ticket T5.2 verweist durchgehend auf gelöschte Tauri/JS-Dateien und ist bereits umgesetzt | 95 | bestätigt

### `docs/research/overlays/2026-10-16/tickets/TEMPLATE.md` (2)

102 | docs | 21–30 | TEMPLATE.md beschreibt gelöschte Stacks und widerspricht dem aktuellen Issue-Tracker | 90 | korrigiert
103 | docs | 22–30 | Ticket-Vorlage mit Vanilla-JS/Tauri-Konventionen nach D-71 überholt | 80 | korrigiert

### `docs/research/overlays/2026-10-16/ult-memory-read-plan.md` (2)

104 | docs | 119–120 | Ult-Plan: aktive proposed-D-69-Quelle, aber Zeilenanker zu DECISIONS/README verdriftet | 90 | korrigiert
105 | docs | 119–120 | Zeilenanker im Ult-Planungsdokument auf README und DECISIONS veraltet | 90 | korrigiert

### `docs/research/overlays/2026-10-19/PREVIEW-DESIGN.md` (4)

106 | docs | 1–3 | Umgesetzte JS-Ära-Spec PREVIEW-DESIGN.md mit toten ui/- und src-tauri/-Pfaden (überwiegend) | 90 | korrigiert
107 | docs | 101–103 | PREVIEW-DESIGN ist eine abgeschlossene Implementierungs-Spec, formuliert aber als offener Arbeitsauftrag | 90 | korrigiert
108 | docs | 67 | Verweise auf nicht existierende Schwesterdokumente und gelöschte JS-Tests in PREVIEW-DESIGN | 88 | korrigiert
109 | docs | 3 | PREVIEW-DESIGN verweist durchgehend auf gelöschtes `ui/`-Tree statt auf die Rust-Nachfolger | 95 | bestätigt

### `docs/research/overlays/augment-blitz-deep-dive.md` (1)

110 | docs | 1–9 | augment-blitz-deep-dive ohne Statusbanner — Schnappschuss-Stand 2026-10-10, eingehende Zeilenverweise bereits verdriftet | 72 | korrigiert

### `docs/research/overlays/augment-companion-diagnosis.md` (3)

111 | docs | 1–8 | Augment-Diagnose durch ihre eigene Nachfolger-Datei überholt; Reproducer verweist auf nicht existierende Artefakte | 90 | korrigiert
112 | docs | 45–71 | Reproducer nicht mehr ausführbar, Prioritätsliste teilweise überholt | 85 | korrigiert
113 | docs | 67 | Doku verweist auf fehlendes Skript `tools/augment-probe/check-fixtures.mjs` | 90 | bestätigt

### `docs/research/overlays/augment-implementation-validation.md` (1)

114 | docs | 47 | Umsetzungsprüfung verweist auf gelöschte `src-tauri/`- und `archive/repair-evidence/`-Pfade, ist aber aktive Entscheidungs-Evidenz | 80 | korrigiert

### `docs/research/overlays/augment-opgg-deep-dive.md` (2)

115 | docs | 129–137 | OP.GG-Deep-Dive §8 verweist auf gelöschten Empfehlungspfad mit überholten Zeilennummern | 95 | bestätigt
116 | docs | 135 | Tauri-Pfade als Fundstellen in opgg-Deep-Dive und Validierungsdokument | 90 | korrigiert

### `docs/research/overlays/blitz.md` (1)

117 | docs | 3–5 | Blitz-Snapshot 3.0.7 durch den 3.0.9-Snapshot der Folgewelle überholt, ohne Überholthinweis lesbar | 85 | bestätigt

### `docs/research/overlays/companion-audit.md` (2)

118 | docs | 3–6 | Companion-Audit beschreibt den gelöschten Tauri/JS-Stand als aktuellen Bestand; P0/P1 umgesetzt, P2 weiterhin offen | 85 | korrigiert
119 | docs | 1–240 | Veraltetes Bestandsaudit des entfernten Tauri-Stands mit überwiegend umgesetzten Maßnahmen | 90 | korrigiert

### `docs/research/overlays/feature-matrix.md` (2)

120 | docs | 8 | Feature-Matrix widerspricht sich selbst — „PENDING“ für eine im selben Ordner belegte Abnahme; Companion-Spalte teils überholt, teils weiterhin zutreffend | 85 | korrigiert
121 | docs | 98 | Nachtrag markiert Build-25-Abnahme und Gates als PENDING, obwohl belegt | 80 | korrigiert

### `docs/research/overlays/implementation-plan.md` (4)

122 | docs | 60–83 | implementation-plan.md beschreibt einen abgeschlossenen Plan als Zukunft | 80 | korrigiert
123 | docs | 18 | P3-Ablehnung „Jungle-/ARAM-Relikttimer – Nicht implementieren“ durch D-66 und heutigen Code überholt | 85 | neu
124 | docs | 11–19 | Maßnahmenplan P0/P1 in Build 23 umgesetzt, nur noch ein eingehender Link | 65 | –
125 | docs | 74 | Abnahme-Pflichtprüfung verlangt Tauri-Build, der Build läuft über live:build | 70 | –

### `docs/research/overlays/technical-findings.md` (4)

126 | docs | 154–155 | „PENDING“-Status in technical-findings.md durch Build-25-Abnahme überholt | 97 | korrigiert
127 | docs | 39, 96 | Tauri/WebView2 als Companions Architektur dargestellt – heute Dioxus + egui | 75 | korrigiert
128 | docs | 39 | Companion als Tauri-Fenster beschrieben, Tauri-Shell ist entfernt | 70 | –
129 | docs | 154–155 | Build-25-Nachtest als PENDING geführt, später bestanden | 85 | –

### `docs/research/overlays/validation.md` (4)

130 | docs | 3–4 | Build-23-Verifikation (Tauri-Stand) als aktueller Stand verlinkt | 85 | korrigiert
131 | docs | 8–14, 77–108, 16 | Build-23-/Tauri-/JS-Stand wird ohne Überholt-Hinweis als aktueller Verifikationsbeleg geführt | 90 | korrigiert
132 | docs | 135–152 | „Verbleibende native Spielszenarien" (Z. 135–152) vermischen erledigte und noch offene Abnahmen — Szenario 1 nur für Mayhem erledigt | 85 | korrigiert
133 | docs | 54–58, 100–107 | Beweisartefakte liegen außerhalb des Repos und sind aus dem Checkout nicht prüfbar | 75 | korrigiert
