# Ticket A-docs-01

## Owned paths
- `.design-sync/conventions.md`
- `AGENTS.md`
- `CHANGELOG.md`
- `CLAUDE.md`
- `GLOSSARY.md`
- `README.md`
- `docs/APP_TESTS.md`
- `docs/DECISIONS.md`
- `docs/DEVELOPMENT.md`
- `docs/HISTORY.md`
- `docs/OVERLAY_TESTS.md`
- `docs/README.md`
- `docs/RESEARCH-SUMMARY.md`
- `docs/adr/0001-rust-rewrite-dioxus-egui.md`
- `docs/agents/issue-tracker.md`
- `docs/agents/triage-labels.md`
- `docs/architecture/CRATES.md`
- `docs/architecture/UI_ARCHITECTURE_AND_ANNOTATIONS.html`
- `docs/architecture/lolcompanion-runtime.architecture.json`
- `docs/architecture/lolcompanion-runtime.html`
- `docs/architecture/lolcompanion-runtime.visual-check.1440x900.dark.png`
- `docs/architecture/lolcompanion-runtime.visual-check.1440x900.light.png`
- `docs/architecture/lolcompanion-runtime.visual-check.html`
- `docs/architecture/lolcompanion-runtime.visual-check.json`
- `docs/archive/audits/AUDIT.md`
- `docs/archive/handoffs/2026-08-14-convergence-plan.md`
- `docs/archive/handoffs/2026-08-14-ui-overhaul-8areas.md`
- `docs/archive/handoffs/2026-08-15-deepseek-behavior-preserving-optimization.md`
- `docs/archive/handoffs/2026-08-15-glm5-livesuite-hardening.md`
- `docs/archive/handoffs/2026-08-15-lolcompanion-research.md`
- `docs/archive/handoffs/2026-08-15-worker-pairing-setup.md`
- `docs/archive/handoffs/2026-08-20-improvement-run.md`
- `docs/archive/handoffs/2026-08-21-superdesign-lolcompanion-project.md`
- `docs/archive/handoffs/2026-08-22-opendesign-endstand-port.md`
- `docs/archive/handoffs/2026-09-01-12-bugfixes.md`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-docs-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-docs-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (150 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `.design-sync/conventions.md` (9)

1 | docs | 10–11 | `.design-sync`-Begleitdoku beschreibt die gelöschte Tauri-App statt der Rust-App | 95 | korrigiert
2 | docs | 10 | `.design-sync`-Doku beschreibt gelöschte `ui/`-Welt, erfundene Klassen und tote Themes | 90 | korrigiert
3 | docs | 61 | `.design-sync`-Doku (conventions.md aktuell, NOTES.md teils historisch) beschreibt den gelöschten `ui/`-Baum und feste Stylesheet-Listen statt der dynamischen `SHELL_CSS`-Ableitung | 90 | korrigiert
4 | docs | 35 | conventions.md dokumentiert die Klasse .skel-block, die im Repo nicht existiert | 85 | korrigiert
5 | docs | 61 | conventions.md (wird als README ins Designprojekt kopiert) nennt eine falsche Stylesheet-Liste und ui/-Quellpfade | 95 | korrigiert
6 | docs | 10–11 | DS-Doku beschreibt Phantom-Themes, die App kennt nur `terminal` | 90 | korrigiert
7 | docs | 61 | Stylesheet-Liste, `ui/`-Pfade und Tauri-Vokabular in DS-Doku veraltet (7 statt 11 Sheets) | 95 | korrigiert
8 | docs | 43 | Klasse `.skel-block` existiert nicht (erfundene Klasse in der DS-Doku) | 95 | korrigiert
9 | docs | 64–66 | design-sync-Doku verweist auf nicht existierendes `ui/`, falsche Stylesheet-Zahl und Phantom-`index.css` | 90 | korrigiert

### `AGENTS.md` (3)

10 | docs | 8–10 | Read-only-Kurzfassung und Rust-Gate lassen die in CLAUDE.md genannten Ausnahmen und den zweiten Workspace aus | 85 | neu
11 | docs | 8 | Read-only-Kurzfassung ohne Ausnahme und D-01-Spannung | 75 | korrigiert
12 | docs | 9–10 | Rust-Verifikation nur für den Wurzel-Workspace genannt | 85 | korrigiert

### `CHANGELOG.md` (8)

13 | docs | 1485–1533 | Der `[Unreleased]`-Block vom 2026-08-05 trägt einen offenen Status, ist aber erledigt und in HISTORY.md gedoppelt | 85 | korrigiert
14 | docs | 1485–1533 | Pre-Build-200-Block „[Unreleased]“ (2026-08-05) steht außerhalb der per CLAUDE.md definierten CHANGELOG-Historie | 80 | korrigiert
15 | docs | 1535–1547 | Abschnitt „[0.2.0] - Previous Release“ enthält fremde Doku-Review-Einträge und einen storage.js-Verweis | 80 | korrigiert
16 | docs | 333, 349 | Ticket-09-Eintrag „Dioxus-Shell-Spike“ steht zweimal im selben Rewrite-Block | 95 | korrigiert
17 | docs | 1535–1547 | Zwei zugehörige Review-Notizen hängen falsch unter „[0.2.0] – Previous Release“ am Dateiende | 95 | korrigiert
18 | docs | 238, 314, 327, 331, 339, 349, 358, 364,… | Zeitbezogene Push-/Branch-Status stehen als Gegenwartsbehauptungen im Text | 85 | korrigiert
19 | docs | 600–620 | Zweiter „[Unreleased]“-Block (Ponytail-Bereinigung, 2026-09-27) ist erledigt, heißt aber weiterhin unreleased | 80 | neu
20 | docs | 1385 | Sieben Verweise auf das nicht mehr existierende Verzeichnis docs/agent-handoffs/ | 95 | bestätigt

### `CLAUDE.md` (1)

21 | docs | 142–145 | CLAUDE.md-Liste der Events lässt scoreboard-geometry aus | 95 | korrigiert

### `GLOSSARY.md` (5)

22 | docs | 13–17, 39–59 | GLOSSARY beschreibt den abgeschlossenen Rewrite als laufenden Zustand | 85 | korrigiert
23 | docs | 44–47 | Glossar-Eintrag „Phasen-Branch" ist ein überholter Rewrite-Prozessbegriff | 80 | korrigiert
24 | docs | 38–42 | Glossar-Eintrag „Overlay-Host" beschreibt falsches Konzept plus toten Tauri-Satz | 85 | korrigiert
25 | docs | 13–23 | Glossar-Begriffe „Orakel", „Parität", „Golden-Datei" beziehen sich im Präsens auf die entfernte JS-UI | 60 | korrigiert
26 | docs | 10 | Verweis „(`contract.md`)" im Glossar ohne Verzeichnis | 70 | korrigiert

### `README.md` (14)

27 | docs | 103–120 | Abgeschlossene Build-Abnahmeprotokolle im Nutzer-README | 90 | bestätigt
28 | docs | 103–120, 122–154, 726–752 | README enthält überholte Build-Abnahmeblöcke der gelöschten Tauri-Shell | 85 | korrigiert
29 | docs | 707–718 | README-Abnahmetabelle verweist teilweise auf gelöschte Nachweisdateien und nicht ausgelieferte Routen | 90 | korrigiert
30 | docs | 6–17 | Einleitung beschreibt den DirectX-Renderer als laufend | 70 | korrigiert
31 | docs | 409, 470, 481–482, 604 | README nennt JS-APIs (`LolData.*`) für Rust-Code und verweist auf die falsche Entscheidung | 85 | korrigiert
32 | docs | 775–779 | Roadmap in der README ist in mehreren Punkten überholt | 90 | korrigiert
33 | docs | 200 | „WebView-Overlay" im Jungle-Tracker-Eintrag widerspricht dem egui-Overlay | 65 | korrigiert
34 | docs | 779 | Roadmap-Punkt „Auto-Update" widerspricht der dokumentierten Entscheidung | 70 | korrigiert
35 | docs | 200 | README spricht im Präsens vom „WebView-Overlay“, das es nicht mehr gibt | 95 | bestätigt
36 | docs | 485 | Source-of-Truth-Zeile nennt falsche/unvollständige crate-Pfade | 85 | neu
37 | docs | 707–718 | Abnahme-Tabelle nennt gelöschte Testdateien und tote Preview-Routen | 95 | korrigiert
38 | docs | 12–17 | Zeitgebundener Auftragsblock als „aktuell" bezeichnet | 50 | bestätigt
39 | docs | 485 | „Source of Truth"-Pfadangaben für Events/Tests sind falsch | 95 | neu
40 | docs | 499 | `gates.sh`-Stufenaufzählung lässt die `js`-Stufe weg | 90 | neu

### `docs/APP_TESTS.md` (15)

41 | docs | 499, 503–511 | Next-Parity-Abschnitt behauptet einen nicht existierenden Zustand und hat 9/9 falsche Zeilenanker | 95 | bestätigt
42 | docs | 602, 607, 654 | „Entfällt – kein Standalone-Build"-Begründungen sind sachlich falsch | 80 | korrigiert
43 | docs | 586–587 | Tote Renderer-Schalter-Referenzen im Abschnitt `overlay-native-renderer.test.mjs` | 95 | bestätigt
44 | docs | 559 | Zweiter toter Testname — `the_native_switch_writes_its_key_one_save_at_a_time` existiert nicht | 95 | neu
45 | docs | 586–587, 503–511 | Zeilenanker in `APP_TESTS.md` sind systematisch ungeprüft und teils massiv veraltet | 85 | korrigiert
46 | docs | 619 | Item-Diff-Zeile zitiert drei nicht existierende Tests | 95 | korrigiert
47 | docs | 586–587 | Renderer-Zeilen beschreiben retiriertes Verhalten und zitieren einen nicht existierenden Test | 90 | korrigiert
48 | docs | 559 | Inhibitor-Zeile zitiert einen nicht existierenden Test | 95 | korrigiert
49 | docs | 5–953 | Zeilennummern in Testverweisen sind veraltet (Ausmaß von Lauf 1 nicht exakt reproduzierbar) | 85 | korrigiert
50 | docs | 465–470 | Mehrdeutige Kurzverweise ohne Pfad | 85 | bestätigt
51 | docs | 125 | Veralteter Umgebungspfad in neun Abschnittsköpfen | 95 | korrigiert
52 | docs | 260–276 | Item-Diff-Abschnitt zitiert durchgängig Tests der ersetzten alten panel_item_diff.rs | 95 | neu
53 | docs | 28 | Zeilennummern der overlay_ssr-Verweise in den Doku-Dateien veraltet — deutlich mehr Stellen als Lauf 1 nannte | 90 | korrigiert
54 | docs | 365–366 | Zeilenverweise in docs/APP_TESTS.md und docs/mapping/*.md auf die Scope-Dateien sind veraltet | 90 | korrigiert
55 | duplication | – | `APP_TESTS.md` dupliziert `docs/mapping/*.md` fast vollständig | 85 | korrigiert

### `docs/DECISIONS.md` (12)

56 | docs | 601–624 | DECISIONS.md §D „Offene Punkte" — Stand 2026-09-02, teils erledigt, teils mit toten Scopes | 85 | korrigiert
57 | docs | 367–368, 393–394 | DECISIONS.md — tote Belegpfade in D-57/D-58 (`ui/shared.js`, `ui/profile-view.js`, `ui/tests/…`) | 90 | korrigiert
58 | docs | 8–12 | DECISIONS.md-Kopf: Herkunftsliste nennt 8 nicht mehr existierende bzw. verschobene Pfade | 95 | korrigiert
59 | docs | 616–617 | Offene Punkte führen erledigte Tauri-Punkte weiter (TD-5/A-2; TD-12 unsicher) | 85 | korrigiert
60 | docs | 370–375 | D-58 nennt Fenster von 50 Matches, Code und Test nutzen 100 | 90 | bestätigt
61 | docs | 8–13 | DECISIONS-Belege zeigen auf gelöschte `ui/`-Dateien und veraltete Pfade — Präzisierung der Archiv-Lage | 85 | korrigiert
62 | docs | 87 | Tauri/JS-Entscheidungen ohne Überholt-Vermerk — je Eintrag differenziert | 65 | korrigiert
63 | docs | 442 | Eintrag D-61 fehlt, CHANGELOG verweist darauf (D-69-Lücke dagegen erklärt) | 85 | korrigiert
64 | docs | 615 | Zählung „~290 unwrap()“ in den Offenen Punkten ist veraltet — genaue Zahl in Lauf 2 nicht reproduzierbar | 60 | korrigiert
65 | docs | 1–3 | Die Build-41-Entscheidung steht nicht in `docs/DECISIONS.md` | 85 | bestätigt
66 | docs | 24–25 | DECISIONS.md nennt für `set_borderless_windowed` den falschen Wert WindowMode=1 | 95 | bestätigt
67 | docs | 335–337 | DECISIONS D-56 nennt falsche Ablageorte der Provider-Fixtures | 90 | korrigiert

### `docs/DEVELOPMENT.md` (4)

68 | docs | 77, 132–154 | DEVELOPMENT.md dokumentiert Messwerkzeuge außerhalb des Repos (C:\Temp) — nicht reproduzierbar | 85 | korrigiert
69 | docs | 24, 35, 44–58 | DEVELOPMENT.md — falsche Tab-Liste und tote `?tight=`-Override-Zeile (restliche Overrides leben) | 85 | korrigiert
70 | docs | 22–43 | DEVELOPMENT.md — Routen-Tabelle unvollständig gegenüber dem Preview-Panel | 85 | neu
71 | docs | 24 | DEVELOPMENT nennt einen „Tiers“-Tab, den es nicht gibt | 95 | korrigiert

### `docs/HISTORY.md` (3)

72 | docs | 4–6, 153 | HISTORY.md — Quellenangaben zeigen auf nicht mehr existierende Pfade | 90 | bestätigt
73 | docs | 4–5 | HISTORY verweist auf nicht vorhandene Quellenpfade (Handoffs + Session-Dokumente) | 90 | korrigiert
74 | docs | 110 | Pfad docs/archive/audits/AUDIT.md wurde überschrieben, drei Verweise meinen das Redesign-Audit | 85 | bestätigt

### `docs/OVERLAY_TESTS.md` (5)

75 | docs | 22–23 | OVERLAY_TESTS.md verweist auf gelöschtes Prüfwerkzeug `tools/oracle/` | 95 | korrigiert
76 | docs | 40, 77 | OVERLAY_TESTS.md verweist auf 7 nicht mehr existierende panel_item_diff-Tests | 90 | korrigiert
77 | docs | 40, 77 | OVERLAY_TESTS.md — `panel_item_diff.rs::`-Referenzen zeigen auf nicht mehr existierende Testfunktionen | 95 | neu
78 | docs | 40 | OVERLAY_TESTS item-diff-Zeilen nennen Tests, die es (in `panel_item_diff.rs`) nicht gibt — jetzt zwei Zeilen betroffen | 95 | korrigiert
79 | docs | 22–23 | OVERLAY_TESTS verweist auf ein nicht vorhandenes Prüfskript — Ersatz existiert (`mapping-check.mjs`) | 97 | korrigiert

### `docs/README.md` (2)

80 | docs | 23 | Gesamtordner 2026-10-16 als „aktive Welle“ etikettiert, obwohl abgeschlossen — Shard-Dateien auf gelöschtem Tauri-Stand bzw. ohne Abschlussstatus | 95 | korrigiert
81 | docs | 23, 30 | docs/README.md (Index) — veraltete Wellen-Angabe, fehlende Einträge 2026-10-19 und MEASURING.md | 75 | korrigiert

### `docs/RESEARCH-SUMMARY.md` (10)

82 | docs | 3–5 | RESEARCH-SUMMARY verlinkt Quellenpools, die im Repo nicht (mehr) existieren | 95 | korrigiert
83 | docs | 3 | RESEARCH-SUMMARY-Gesamtstand 2026-09-03 beschreibt Tauri-/`ui/`-App als Gegenwart | 92 | korrigiert
84 | docs | 117 | RESEARCH-SUMMARY §4.2-Status ist teilweise überholt (Summoner-Lookup umgesetzt; §7.3 Chroma) | 85 | neu
85 | docs | 163 | Abschnitt 7.1 nennt gelöschten ui/-Pfad und einen Widerspruch, der aufgelöst ist | 85 | bestätigt
86 | docs | 39 | Stat-Websites-Zeile übernimmt Lolalytics-Aussage, die seit D-50 überholt ist | 85 | bestätigt
87 | docs | 29 | Companion-Zeile in der Wettbewerbermatrix nennt Tauri 2 als Technik | 85 | bestätigt
88 | docs | 100, 125 | Verweise auf nicht vorhandene .agents/TASKS.md und docs/SUMMONER_PROFILE.md | 90 | bestätigt
89 | docs | 3–5, 16, 22–23, 150, 159 | Quellenverweise der Konsolidierung zeigen auf entfernte Dateien; INGAME_OVERLAYS-Pfad verschoben; §5 verweist auf gelöschte Wissensbasis | 85 | korrigiert
90 | docs | 3, 89, 136 | RESEARCH-SUMMARY: Kopf-Stand 2026-09-03 passt nicht zum Eintrag vom 2026-09-23 | 70 | korrigiert
91 | docs | 74, 106, 108, 125, 169 | Parse.bot wird in RESEARCH-SUMMARY als aktueller Mechanismus geführt, ist aber seit D-50 abgelöst | 90 | neu

### `docs/adr/0001-rust-rewrite-dioxus-egui.md` (2)

92 | docs | 8–9 | ADR 0001 nennt `src-tauri/`/`ui/`, Strangler-Übergang und `companion-overlay.exe` als Ist-Zustand | 95 | korrigiert
93 | docs | 38 | ADR 0001 nennt insta als neue Dev-Dependency, die im Projekt nicht vorkommt | 80 | korrigiert

### `docs/agents/issue-tracker.md` (2)

94 | docs | 8–11 | issue-tracker.md: Ablagekonvention weicht in zwei .scratch-Ordnern ab | 70 | korrigiert
95 | docs | 1–44 | Kein Archivierungsritual für resolved Tickets im Tracker definiert | 90 | korrigiert

### `docs/agents/triage-labels.md` (1)

96 | docs | 3–12 | triage-labels.md beschreibt fünf Standardrollen, die im Ticket-Bestand nicht vorkommen | 60 | bestätigt

### `docs/architecture/CRATES.md` (4)

97 | docs | 13–28 | CRATES.md behauptet falsche `companion-win`-Abhängigkeitsrichtung und Overlay-App-Unabhängigkeit | 90 | neu
98 | docs | 95–97 | CRATES.md „Build outputs" beschreibt zwei ausgelieferte Exen, die es so nicht gibt | 98 | korrigiert
99 | docs | 33–36 | CRATES.md doppelt die Zeile zu `overlay_cards` im companion-core-Abschnitt | 65 | neu
100 | docs | 94–96 | CRATES.md (und ADR 0001) beschreiben Build-Ausgabe anders, als live-build.mjs sie erzeugt | 90 | korrigiert

### `docs/architecture/UI_ARCHITECTURE_AND_ANNOTATIONS.html` (11)

101 | docs | – | Veraltete Build-183-UI-Architektur-HTML vollständig obsolet (Tauri-Portrait, 7 Tabs, Theme-Katalog) — löschen oder als Historie archivieren | 90 | korrigiert
102 | docs | 679 | Hauptfenster zeigt 7 Tabs, Tier-Liste und Mayhem-Hub sind keine eigenen Tabs mehr | 95 | korrigiert
103 | docs | 718 | Settings-Subtabs „Design“/„General“ und die Themes/Varianten (Slate, Midnight, Void, Cyberpunk; Standard, Compact, Flat) existieren nicht mehr | 97 | korrigiert
104 | docs | 783–799 | Tote Selektoren `#profile-bar`/`#profile-chip` und `.champ-banner` – beide Bauteile sind umgezogen/gestrichen | 92 | neu
105 | docs | 897 | Draft-Intelligenz und 18-Level-Plan sind im Doku-Tab „Champions“ verortet, im Code aber im Live-Tab (Draft-Board) | 94 | korrigiert
106 | docs | 813–823 | Live-Tab-Karten „Overlay-Preflight Pill“ und „Live-Käufe (Consumables)“ sind im Live-Board nicht vorhanden | 85 | korrigiert
107 | docs | 678 | Fenstergröße 477×848 (9:16 Portrait, gesperrt) ist überholt | 97 | korrigiert
108 | docs | 768 | Titelleisten-Tag „Tauri Drag Region“ ist sachlich falsch – Hauptfenster ist Dioxus, Attribut wird nicht gelesen | 90 | korrigiert
109 | docs | 780 | Modi-Beschreibung stimmt nicht (Classic, ARAM & Arena zusammengefasst, Mayhem fehlt, Tab-Zahl pro Modus) | 92 | korrigiert
110 | docs | 6 | „Build 183“-Stempel ist nicht belegbar – weder im aktuellen CHANGELOG (Build 47) noch in der Build-Historie (ab Build 200) | 75 | korrigiert
111 | docs | 1122 | Loadscreen-IDs `.player-card` und `#stage` existieren im egui-Loadscreen nicht | 88 | neu

### `docs/architecture/lolcompanion-runtime.architecture.json` (7)

112 | docs | – | Veraltete Archify-Quelle der Tauri-Architektur — Inhalt durch D-71 überholt, kein Konsument im Repo | 90 | bestätigt
113 | docs | 1–51 | Gesamter Architektur-Artefaktsatz ist veraltet, wird aber noch als aktuell geführt | 80 | korrigiert
114 | docs | 25 | Nicht existierende Pfade `src-tauri` und `ui/main.js` | 96 | korrigiert
115 | docs | 9 | Tauri-Begriffe bei Transport und Prozessgrenze; Overlay im falschen Prozess | 90 | korrigiert
116 | docs | 49 | Fenstervorgabe „festes Hochformat 9:16“ ist überholt | 94 | korrigiert
117 | docs | 33 | Kanten zeigen falsche Ziele und Mechanismen (Lockfile, Runtime-Events) | 80 | neu
118 | docs | 48 | Karten-Aussagen über local_http und AppState sind falsch | 88 | neu

### `docs/architecture/lolcompanion-runtime.html` (11)

119 | docs | 7 | Gesamtes Runtime-Diagramm beschreibt die gelöschte Tauri-Architektur (src-tauri / „Tauri-Prozess") | 95 | korrigiert
120 | docs | 4913–5122 | Laufzeitdiagramm ist überholt, steht aber als aktueller Doku-Bestand im Index | 90 | korrigiert
121 | docs | 5049–5064 | Diagramm-Knoten `ui/main.js`, festes 9:16-Hauptfenster und Overlay im selben Prozess existieren nicht mehr | 95 | bestätigt
122 | docs | 5 | Generierte Datei ohne jede Build-/Test-Referenz; ~95 % Archify-Boilerplate — Handpflege ist sinnlos | 85 | korrigiert
123 | docs | 4843 | Tauri-Gruppenlabels und Kontext an allen Backend-Knoten | 92 | bestätigt
124 | docs | 4929–4930 | Frontend-Knoten und Ausgabe-Infokarte falsch (WebView, ui/main.js, 9:16, Overlay als WebView) | 95 | bestätigt
125 | docs | 4928 | Zustands- und Persistenzaussage vereinfacht – PrefStore/Write-Queue und App-seitiges AppState fehlen | 70 | korrigiert
126 | docs | 4886–5155 | Unvollständig: companion-ipc, Dioxus-Fenster, Overlay-Prozess und Provider fehlen | 85 | korrigiert
127 | docs | 4980–4981 | „Basic Auth"-Tag am falschen Knoten (local_http statt lcu_client/game_watcher) | 90 | korrigiert
128 | docs | 4920–4924 | Falsche Kantenziele – data_dragon und live_client fehlen als Knoten, „lockfile lesen"/„GET allgamedata"/„champion.json" zeigen auf local_http bzw. recommendations | 88 | neu
129 | docs | 5346 | Zwei Infokarten-Aussagen falsch – „local_http bündelt alle TLS-Aufrufe" und „Live-Client-Data-API nur während der Partie" | 85 | neu

### `docs/architecture/lolcompanion-runtime.visual-check.1440x900.dark.png` (1)

130 | docs | 1 | Veraltete Architektur-Screenshots (Tauri-Stand, vor D-71-Rewrite) | 90 | bestätigt

### `docs/architecture/lolcompanion-runtime.visual-check.1440x900.light.png` (1)

131 | docs | 1 | Visual-Check-PNGs zeigen veraltete Tauri-Architektur | 95 | korrigiert

### `docs/architecture/lolcompanion-runtime.visual-check.html` (1)

132 | docs | 1–32 | Visual-Check-Artefakte zeigen die abgelöste Tauri-Architektur | 85 | korrigiert

### `docs/architecture/lolcompanion-runtime.visual-check.json` (1)

133 | docs | 1–143 | Archify-Visual-Check-Artefakte zum Tauri-Runtime-Diagramm veraltet, Review offen | 85 | korrigiert

### `docs/archive/audits/AUDIT.md` (1)

134 | docs | 1–258 | Performance-Audit 2026-09-24 ist umgesetzt; als Archivbestand zu behalten (kein Entfernungsvorschlag unter aktueller Politik) | 60 | korrigiert

### `docs/archive/handoffs/2026-08-14-convergence-plan.md` (2)

135 | docs | 1–180 | Integrationsplan 2026-08 ist überholt; referenzierte Pfade und .agents/ fehlen | 55 | korrigiert
136 | docs | 1–180 | Beide 2026-08-14-Handoffs ohne Archiv-Banner, mit toten Tauri-/Multi-Agent-Anweisungen | 85 | korrigiert

### `docs/archive/handoffs/2026-08-14-ui-overhaul-8areas.md` (1)

137 | docs | 58–66 | Handoff ui-overhaul-8areas trägt den offenen Live-Prüfauftrag zu backgroundSkinId (nicht die einzige Stelle) | 80 | korrigiert

### `docs/archive/handoffs/2026-08-15-deepseek-behavior-preserving-optimization.md` (3)

138 | docs | 19–48 | Tauri/JS-Implementierungs-Handoffs, deren gesamter Codepfad gelöscht ist | 85 | korrigiert
139 | docs | 1–84 | Tauri-Ära-Handoffs mit toten `src-tauri/`- und `ui/`-Pfaden | 60 | korrigiert
140 | docs | 1 | Falls behalten: fehlender „historisch/überholt“-Banner in allen 17 Dateien | 90 | korrigiert

### `docs/archive/handoffs/2026-08-15-glm5-livesuite-hardening.md` (2)

141 | docs | 24–94 | Feature-Handoffs mit migrierten Symbolen, aber gelöschten Pfaden und veralteten Checklisten | 90 | korrigiert
142 | docs | 1–117 | glm5-livesuite-hardening: Blocker und Prüfliste beziehen sich auf entfernte JS-UI und fehlende Skripte | 75 | bestätigt

### `docs/archive/handoffs/2026-08-15-lolcompanion-research.md` (1)

143 | docs | 1–56 | lolcompanion-research: Research-Artefakte entfernt, Inhalt in RESEARCH-SUMMARY.md ersetzt | 85 | bestätigt

### `docs/archive/handoffs/2026-08-15-worker-pairing-setup.md` (2)

144 | docs | 38–43 | Agenten-Infrastruktur-Handoffs zu gelöschten Systemen (Herdr/error-watcher/Superdesign) | 90 | bestätigt
145 | docs | 1–87 | Herdr-Pairing- und Error-Watcher-Handoffs ohne vorhandenes Tooling | 85 | bestätigt

### `docs/archive/handoffs/2026-08-20-improvement-run.md` (1)

146 | docs | 50–58 | improvement-run: offene P2-Produktkandidaten nur in einem fehlenden Dokument | 60 | korrigiert

### `docs/archive/handoffs/2026-08-21-superdesign-lolcompanion-project.md` (1)

147 | docs | 1–59 | superdesign-lolcompanion-project: Handoff zu einem Artefakt außerhalb des Repos | 60 | bestätigt

### `docs/archive/handoffs/2026-08-22-opendesign-endstand-port.md` (2)

148 | docs | 14–24 | Design-Port-Handoffs zu gelöschtem `ui/`-CSS und externen Design-Projekten | 82 | korrigiert
149 | docs | 1–73 | Design-Port-Handoffs durch .design-sync/NOTES.md und ausgeführte Ports ersetzt | 75 | korrigiert

### `docs/archive/handoffs/2026-09-01-12-bugfixes.md` (1)

150 | docs | 1–65 | Zwei Handoffs werden nur wegen eines toten CHANGELOG-Links behalten | 40 | neu
