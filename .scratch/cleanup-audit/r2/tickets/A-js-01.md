# Ticket A-js-01

## Owned paths
- `.design-sync/build.mjs`
- `.design-sync/verify-grid.mjs`
- `playwright.config.js`
- `scripts/build-standalone.mjs`
- `scripts/dev.mjs`
- `scripts/gates.sh`
- `scripts/launch-latest.ps1`
- `scripts/live-build.mjs`
- `scripts/mapping-check.mjs`
- `scripts/next-build.mjs`
- `scripts/next-parity.cjs`
- `tests/preview/boundaries.spec.js`
- `tests/preview/champ-detail.spec.js`
- `tests/preview/fullscreen-card.spec.js`
- `tests/preview/interaction-contract.spec.js`
- `tests/preview/interaction-manifest.js`
- `tests/preview/live-suite.fixture.js`
- `tests/preview/next-parity.json`
- `tests/preview/next-parity.spec.js`
- `tests/preview/next/builds.spec.js`
- `tests/preview/next/champs-detail.spec.js`
- `tests/preview/next/champs-left.spec.js`
- `tests/preview/next/collection.spec.js`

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

## Extra rules for this ticket (JavaScript tooling and the Playwright preview suite)
- `tests/preview/next-parity.json`, `tests/preview/interaction-manifest.js` and the fixture JSON files are contracts of the suite:
  change them only together with the spec they describe and only when both are in your owned paths.
- The preview mocks (`tools/preview/*`, `tools/standalone/*`) simulate the backend for tests. The name `window.__TAURI__` and the
  command/event names stay. Mock behavior the specs rely on stays.
- An environment variable that is read but never set anywhere in the repo, CI workflow or docs may be removed with its reader only
  when the default branch stays exactly as it is today.
- You cannot run Playwright. A spec may be changed only under rule 6; shared-helper merges only between files you own.

## Output (both files are mandatory; write them with the write tool; they are outside "Owned paths" on purpose)
1. `.scratch/cleanup-audit/r2/verdicts/A-js-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-js-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (180 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `.design-sync/build.mjs` (4)

1 | dependency | 48–58 | `build.mjs` kopiert die per `@font-face` referenzierten Font-Dateien nicht ins Bundle | 90 | neu
2 | duplication | 98–102 | A11Y-Guard in `build.mjs` ist durch Rust-Kontrasttests abgedeckt — FONT_REMOTE-Guard ist es nicht | 65 | korrigiert
3 | quality | 96 | Das in NOTES.md beschriebene [APP_COVERAGE]-Gate fehlt in build.mjs; die Coverage-Zeile ist tautologisch | 90 | korrigiert
4 | quality | 96 | Gate `[APP_COVERAGE]` existiert nicht, Coverage-Zeile tautologisch, `tauri-config.spec` fehlt | 95 | bestätigt

### `.design-sync/verify-grid.mjs` (2)

5 | dead-code | 1–82 | `verify-grid.mjs` wird nirgends ausgeführt — nur syntaktisch geprüft | 90 | bestätigt
6 | quality | 16–17 | Zwei getrennte Imports aus `node:url` in verify-grid.mjs | 95 | neu

### `playwright.config.js` (5)

7 | config | 34–36 | `PLAYWRIGHT_EXECUTABLE`-Umschalter ohne jeden Setter im Repo | 65 | bestätigt
8 | docs | 6–7 | Ticket-/Build-Nummern und deutsche Kommentare entgegen CLAUDE.md | 85 | bestätigt
9 | docs | 6, 17–30, 34, 40–42, 57, 79 | Ticket-Nummern, deutsche Kommentare UND deutsche Ausgabe-Strings gegen die CLAUDE.md-Konvention | 90 | korrigiert
10 | duplication | 70 | Projektname `app:<datei>` an drei Stellen selbst gebildet, obwohl `projectName()` existiert | 85 | korrigiert
11 | duplication | 31 | Manifest `next-parity.json` an zwei Runner-Stellen identisch gelesen und ausgewertet | 45 | korrigiert

### `scripts/build-standalone.mjs` (5)

12 | config | 24 | Override-Variable `NEXT_DIST_DIR` ist nirgends gesetzt (zwei Leser, null Setzer) | 35 | bestätigt
13 | dead-code | 18, 86, 57, 59, 245 | Mikro-Unsauberkeiten in den Node-Skripten (ungenutzter Import, toter Filter, Script-Literal-Umweg, redundantes VITE_PORT) | 85 | korrigiert
14 | dead-code | 18 | Ungenutzter Import statSync in build-standalone.mjs | 95 | bestätigt
15 | dead-code | 18 | Ungenutzter Import `statSync` in build-standalone.mjs | 100 | bestätigt
16 | duplication | 69–83 | `walk`-Helfer (rekursive Verzeichnisliste) in `build-standalone.mjs` und `boundaries.spec.js` doppelt | 80 | korrigiert

### `scripts/dev.mjs` (1)

17 | config | 21–28 | Dev-Watcher beobachtet `crates/companion-core/assets` nicht (i18n.json wird per include_str! eingebettet) | 90 | bestätigt

### `scripts/gates.sh` (2)

18 | config | 51 | Die Advisory-Ignore-Liste in `gates.sh` weicht von `deny.toml` ab | 80 | korrigiert
19 | quality | 7 | Ticket-Nummern in Kommentaren meiner Dateien verletzen die Konvention | 75 | korrigiert

### `scripts/launch-latest.ps1` (7)

20 | config | 123 | `launch-latest.ps1` trägt einen hardcodierten Versions-Fallback, der mit dem Manifest doppelt gepflegt wird | 55 | neu
21 | dead-code | 16–17 | Ungenutzte Schalter -ResolveOnly und -RecreateShortcut in launch-latest.ps1 | 25 | korrigiert
22 | dead-code | 16–17 | `launch-latest.ps1` hat zwei Parameter ohne Aufrufer | 55 | korrigiert
23 | dead-code | 40 | Veralteter dx-Suchpfad in `launch-latest.ps1` | 60 | bestätigt
24 | docs | 4, 123, 169 | `launch-latest.ps1` trägt eine veraltete `WebView2Loader.dll`-Pflichtbehauptung und einen toten Versions-Fallback | 85 | korrigiert
25 | duplication | 61–77 | Wiederholte Idiome in `launch-latest.ps1` — Verzeichnis-Anlage und Buildnummer-Parsing mehrfach inline | 70 | korrigiert
26 | duplication | 64 | Build-Nummern-Muster in `launch-latest.ps1` doppelt inline geschrieben | 60 | bestätigt

### `scripts/live-build.mjs` (1)

27 | duplication | 15–19 | Wiederholter `spawnSync`-Wrapper mit Exit-Status-Weitergabe in drei Build-Skripten | 20 | bestätigt

### `scripts/mapping-check.mjs` (12)

28 | config | 83–106 | `mapping-check.mjs` läuft in keinem Gate — die dokumentierte Prüfung der Zuordnungstabellen ist rein manuell | 85 | bestätigt
29 | dead-code | 108–198 | Toter Alt-Zweig in `mapping-check.mjs` nach dem Cutover unerreichbar | 85 | korrigiert
30 | dead-code | 31–58 | Unerreichbarer Altsuite-Zweig in mapping-check.mjs | 25 | korrigiert
31 | dead-code | 23–198 | Toter Legacy-Zweig in `mapping-check.mjs` — `ui/tests/` existiert nicht mehr, Bedingung per Cutover-Check verboten | 85 | korrigiert
32 | dead-code | 108–197 | `mapping-check.mjs` enthält einen seit dem Cutover unerreichbaren Zweig | 75 | korrigiert
33 | dead-code | 26–31 | Toter Legacy-Zweig in `mapping-check.mjs` — der `ui/tests`-Pfad ist seit dem Cutover unerreichbar | 65 | korrigiert
34 | dead-code | 108 | Ungenutzte Variable `haystack` in `mapping-check.mjs` (toter Zweig ist laut Kopfkommentar zu behalten) | 85 | korrigiert
35 | docs | 1, 6 | Ticket-/Build-Nummern in Skript-Kommentaren widersprechen der Repo-Konvention | 65 | neu
36 | duplication | 60–68 | Abschnitts- und Fragment-Helfer in `mapping-check.mjs` und `merge-mapping.mjs` doppelt | 50 | bestätigt
37 | duplication | 17 | Repo-Wurzel-Konstante in sechs Skripten identisch wiederholt (von Lauf 1 übersehen) | 50 | neu
38 | duplication | 17 | Übersehene scripts-interne Duplikate — Fragment-Discovery doppelt, ungenutzter `statSync`-Import in `build-standalone.mjs` | 85 | neu
39 | test-obsolete | 112–198 | `mapping-check.mjs` — der komplette Pre-Cutover-Zweig ist im laufenden Baum unerreichbar | 70 | korrigiert

### `scripts/next-build.mjs` (1)

40 | duplication | 16–24 | `spawnSync`-Prozesslaufzeit-Boilerplate dreifach in `scripts/` (`next-build`, `next-test`, `live-build`) | 80 | korrigiert

### `scripts/next-parity.cjs` (2)

41 | duplication | 30–32, 55 | `projectName()`-Export in `next-parity.cjs` wird nur vom Testserver, nicht vom Produktcode genutzt — Formel `app:<datei>` dreimal dupliziert | 90 | bestätigt
42 | duplication | 30–32 | `projectName`-Helfer existiert, wird aber von beiden Konsumenten umgangen (inline `` `app:${file}` ``) | 90 | bestätigt

### `tests/preview/boundaries.spec.js` (2)

43 | duplication | 18–26 | Rekursiver Verzeichnis-Walker zweimal implementiert (Test und Build-Skript) | 60 | korrigiert
44 | duplication | 15–16 | Test-Helfer `repo` und `read` identisch in zwei Spec-Dateien | 75 | korrigiert

### `tests/preview/champ-detail.spec.js` (17)

45 | duplication | 1–632 | champ-detail.spec.js (632 Zeilen) ist zur Hälfte Alt-Parallelimplementierung zu next/champs-detail.spec.js + next/draft.spec.js; die andere Hälfte sichert über die wasm32-Web-Hook… | 60 | korrigiert
46 | duplication | 7–16 | `expectStableScreenshot` dreifach kopiert plus inline, `expectInViewport` zweifach | 85 | bestätigt
47 | duplication | 7–18 | expectStableScreenshot als CSS-Block mehrfach kopiert (inkl. Inline-Variante) | 85 | korrigiert
48 | duplication | 7–16 | Helfer in champ-detail, preview.spec und next/-Specs mehrfach kopiert | 60 | korrigiert
49 | duplication | 20–26 | Champion-Auswahl-Helfer in fünf Varianten | 60 | bestätigt
50 | duplication | 52–61 | expectInViewport identisch in zwei Specs | 90 | bestätigt
51 | duplication | 20–26 | `browseChampion`/`pick` — Champion-Suche per Autocomplete doppelt implementiert | 70 | neu
52 | duplication | 148–156 | Nautilus-Ability-Icon-Prüfung doppelt, mit fest verdrahteter Dateiliste | 50 | korrigiert
53 | test-redundancy | 63 | `champ-detail.spec.js` — 7 Tests sind reine Duplikate der `next/`-Specs, 2 weitere nur teilweise einzigartig | 85 | korrigiert
54 | test-redundancy | 467–510 | Draft-Board-Test läuft doppelt zu next/draft.spec.js | 85 | korrigiert
55 | test-redundancy | 63–100 | Scroll-Test der Champs-Seite ist vollständig im Port abgedeckt und im Gate flaky | 85 | korrigiert
56 | test-redundancy | 298–361 | ARAM/Mayhem/Arena-Abschnitt in „Belegte Build-Varianten“ überlappt den Port | 50 | korrigiert
57 | test-redundancy | 412–435 | Onboarding-Test ist im Settings-Port vollständig enthalten | 80 | bestätigt
58 | test-redundancy | 268–297 | Mode-Selektor-Test überlappt next/champs-left.spec.js und den ARAM-Fall des Ports | 40 | neu
59 | test-redundancy | 140–157 | Nautilus-Skill-Order-Test doppelt zu next/champs-detail.spec.js | 80 | korrigiert
60 | test-redundancy | 116–129 | Auto-Import-Argumente werden doppelt geprüft | 85 | bestätigt
61 | test-redundancy | 540–547 | Draft-Board außerhalb Champ Select: Original hat zwei Assertions mehr als der Port | 65 | korrigiert

### `tests/preview/fullscreen-card.spec.js` (4)

62 | duplication | 7 | `callsOf`/`invokeCalls`/`calls`-Invoke-Helfer 9× kopiert plus `configCalls`, statt in der Fixture | 90 | korrigiert
63 | duplication | 7 | Command-Filter `invokeCalls.filter(...)` als Muster in vielen Specs | 75 | korrigiert
64 | duplication | 9–14 | `openOverlaySettings` nahezu wortgleich dupliziert (Fullscreen-Card vs. Settings-Previews), Boot-Helfer `bootedApp` vierfach mit abweichenden Körpern | 75 | korrigiert
65 | duplication | 9–14 | openOverlaySettings in zwei Dateien mit gleicher Navigation | 80 | bestätigt

### `tests/preview/interaction-contract.spec.js` (5)

66 | duplication | 8–18 | Axe-Aufruf mit identischen WCAG-Tags und Log-Schleife mehrfach kopiert | 80 | korrigiert
67 | duplication | 8–17 | Axe-Tagliste an 12 Stellen wiederholt (`waitForBoot`/`axeViolations` nur hier) | 75 | korrigiert
68 | test-obsolete | 55–78, 80–94 | Ausgelassene Interaction-Contract-Tests sind durch next/-Specs abgedeckt (toter Ballast im Gate) | 85 | korrigiert
69 | test-obsolete | 191–217 | Axe-Gesamttest enthält zwei tote Routen(/overlay.html, /loadscreen.html) und läuft deshalb gar nicht | 75 | korrigiert
70 | test-redundancy | 55–78 | Drei Tests in interaction-contract.spec.js sind laut eigener Registry ausgelassene Duplikate und laufen im App-Gate nie | 85 | bestätigt

### `tests/preview/interaction-manifest.js` (2)

71 | quality | 15 | Manifest-Eintrag `preflight-change` behauptet Verhaltensprüfung, die nicht existiert | 80 | korrigiert
72 | quality | 7, 23 | Zwei weitere Manifest-Einträge sind als `static` klassifiziert, obwohl ihr Verhalten automatisiert läuft (Gegenrichtung zu F3) | 85 | neu

### `tests/preview/live-suite.fixture.js` (4)

73 | config | 111–113 | Hostliste der Image-Stubs weicht von der CSP ab (Drift, Kommentar falsch) | 75 | korrigiert
74 | duplication | 70–95 | Handgerollter Console-Fehler-Collector in `champs-left.spec.js` dupliziert den Fixture-Listener | 65 | korrigiert
75 | duplication | 102–105 | Byte-identisches 1×1-PNG in Fixture und `collection.spec.js` | 90 | bestätigt
76 | duplication | 102–105 | Gleiches 1x1-PNG-Literal in Fixture und collection-Spec kopiert | 90 | korrigiert

### `tests/preview/next-parity.json` (1)

77 | duplication | 142–178 | Identische `omitted`-Begründungstexte 8× bzw. 2× in `next-parity.json` | 75 | korrigiert

### `tests/preview/next-parity.spec.js` (3)

78 | duplication | 32–160 | Lange Testtitel-Literale bis zu 10× exakt (14× als Teilstring) im selben Spec wiederholt | 80 | korrigiert
79 | duplication | 221 | Manifest-Lesen und Pfad-Regex in drei Dateien doppelt | 60 | korrigiert
80 | duplication | 221 | Datei-Pfad-Muster für `--list`-Filter dupliziert die Escaping-Logik aus `scripts/next-parity.cjs` | 70 | korrigiert

### `tests/preview/next/builds.spec.js` (25)

81 | docs | 522–523 | Testkommentare verweisen auf nicht vorhandene Dateien ui/main.js, ui/probuilds.js, ui/onboarding.js | 85 | neu
82 | duplication | 399 | Wiederholte Inline-Helfer statt vorhandener Suite-Muster (invokeCalls, Sprachwechsel, Uhr, Routen) | 80 | korrigiert
83 | duplication | 672–695 | `__TAURI__`-Invoke-Interception dreifach im selben Repo-Muster implementiert (Hold/Fail/Zähler/Uhr-Skew) | 70 | korrigiert
84 | duplication | 672–695 | Interceptor für `__TAURI__` und Uhr-Umschaltung sind mehrfach kopiert | 75 | neu
85 | duplication | 672–695 | Init-Script-Wrapper für `__TAURI__` und `Date.now`-Versatz mehrfach implementiert | 75 | korrigiert
86 | duplication | 672–706 | Hold-/Release-Harness in drei Protokoll-Varianten parallel implementiert | 45 | korrigiert
87 | duplication | 10–15 | Helfer `callsOf`, `stored`, `bootedApp` in fast jeder Spec neu definiert; builds zählt zusätzlich inline | 80 | korrigiert
88 | duplication | 398–400 | `invokeCalls`-Filterung inline wiederholt statt `callsOf`/`callCount`-Helfer | 95 | korrigiert
89 | duplication | 529–543 | Keystone-Anfragezähler und Zuklapp-/Wiederöffnen-Sequenz dupliziert | 60 | korrigiert
90 | duplication | 757–758 | Sprachwechsel-Sequenz (`storage_set uiLang_v1` + `app-storage-changed`) mehrfach ausgeschrieben | 70 | korrigiert
91 | duplication | 486–509 | Zwei Escape-Fokusfälle in derselben Datei als parametrisierte Cases falten | 75 | korrigiert
92 | duplication | 10–15 | `bootedApp`/`stored`-Boilerplate pro Spec neu definiert statt in der geteilten Fixture | 60 | korrigiert
93 | duplication | 537–543 | Kopierter Block "Einklappen, Wiederöffnen" zu champs-detail.spec.js | 85 | korrigiert
94 | duplication | 530–533 | Kaputte-Bild-Route (`Electrocute.png`) zweimal, plus dieselbe Open/Collapse-Sequenz wie champs-detail | 90 | korrigiert
95 | duplication | 121–126 | Build-Anlage per Dialog in fünf Tests inline wiederholt | 50 | korrigiert
96 | duplication | 757–758 | Sprachwechsel-Sequenz (`storage_set` + `app-storage-changed`) viermal wiederholt | 95 | korrigiert
97 | duplication | 488–490 | Setup „erste Pro-Zeile öffnen“ dreimal identisch, einmal im Dispatch-Variant | 85 | korrigiert
98 | duplication | 488–490 | Öffnen der ersten Pro-Zeile in den Escape-Tests jeweils ausgeschrieben | 60 | korrigiert
99 | quality | 399–401 | Inline-Zähler für `fetch_*`-Aufrufe sind mehrfach kopiert | 70 | neu
100 | quality | 969 | Hartkodierte Mock-Patch-Version „16.18.1“ im Partial-Rebuild-Test | 80 | korrigiert
101 | quality | 340–343 | Schwache Toast- und Listen-Assertions im Import-Fehlerpfad | 85 | bestätigt
102 | test-redundancy | 524–544 | ProBuilds-Detail „lazy built, only hidden“ auf Champion-Seite stärker abgesichert; Accordion-Fälle parametrisierbar | 55 | korrigiert
103 | test-redundancy | 486–495 | Escape-Tests 486 und 497 sind im Champs-Spec doppelt abgedeckt | 55 | korrigiert
104 | test-redundancy | 919–926 | Sprachwechsel-Test wiederholt Schritte aus dem Test "+ Build" und hat zwei einmalige Assertions | 55 | bestätigt
105 | test-redundancy | 366–368 | Round-trip-Assertion ist durch die Literalprüfung impliziert | 65 | bestätigt

### `tests/preview/next/champs-detail.spec.js` (33)

106 | docs | 4 | Veraltete Quellverweise auf ui/ (Kommentare) | 70 | korrigiert
107 | duplication | 22–83 | Der Hold/Settle-Rennen-Harness wird mehrfach kopiert – auch zweimal in der eigenen Datei | 85 | korrigiert
108 | duplication | 22–83 | Hold/Settle-IPC-Interception in drei Specs dupliziert (champs-detail, trends, draft), plus weitere Varianten in builds/champs-left/context-repair | 90 | korrigiert
109 | duplication | 22–50 | Bridge-Installer (`__TAURI__`-Setter mit Hold/Transform) dreifach in dieser Datei, in 9 Specs | 85 | bestätigt
110 | duplication | 22–50 | Gemeinsame Preview-Helfer in next/* mehrfach implementiert (von Lauf 1 übersehen) | 70 | neu
111 | duplication | 740–758 | Weitere IPC-Interceptor nach dem `__TAURI__`-Setter-Muster (renameOnLocale, partial-item-db, overrideCommands-Paar) plus `page.route`-Bildbruch mit Zwillingen in builds | 82 | korrigiert
112 | duplication | 85–153 | Navigations- und Screenshot-Helfer werden in jeder Spec neu definiert | 80 | korrigiert
113 | duplication | 91–120 | Navigations-Helfer open/pick/openPage/setMode in drei Specs kopiert | 88 | korrigiert
114 | duplication | 85–120 | Seiten-Harness (openChamps, pick, setMode, callsOf) in drei Spec-Dateien kopiert | 80 | korrigiert
115 | duplication | 85–89 | `callsOf`-Familie neunfach als benannte Definition; `stored`-Helfer in zwei Varianten | 92 | korrigiert
116 | duplication | 131–153 | `expectStableScreenshot` dreimal, `expectInViewport` zweimal dupliziert | 85 | korrigiert
117 | duplication | 131–141 | expectStableScreenshot mehrfach kopiert (vier Stellen, nicht drei) | 75 | korrigiert
118 | duplication | 131–153 | expectStableScreenshot und expectInViewport kopiert (auch in champ-detail.spec.js und preview.spec.js) | 85 | bestätigt
119 | duplication | 22–50 | Test-Bridge `__TAURI__` dreimal in derselben Datei | 60 | bestätigt
120 | duplication | 829–892 | Partielle Itemtabelle in zwei Dateien ähnlich getestet – Helfer teilen, Tests behalten | 55 | bestätigt
121 | duplication | 392 | Sprachwechsel (emit "locale") vierfach inline; Fremdfenster-Sync als Helfer und inline | 70 | korrigiert
122 | duplication | 550–558 | Zwei Auto-Import-Tests umgehen den vorhandenen Helfer openPatchedPage | 60 | neu
123 | duplication | 5 | Kleine Helfer in der Datei, die in der Suite mehrfach als Einzeiler existieren (DICTIONARY-Laden, Locale-Emit, generisches `emit`, Other-Window-Emit) | 85 | korrigiert
124 | duplication | 764–771 | Helfer für ein kaputtes Bild (route.fulfill mit „not an image“) dreifach verwendet | 70 | korrigiert
125 | duplication | 683–702 | Escape-Test enthält zwei fast identische Hälften | 65 | bestätigt
126 | duplication | 682–706 | Die zwei Hälften des „one Escape closes only the first"-Tests sind ein interner Klon | 75 | neu
127 | duplication | 1–5 | DICTIONARY-Lader (i18n.json als Orakel) dreifach in Next-Specs kopiert | 85 | neu
128 | duplication | 195 | Snapshot-Baseline ist byte-identisch mit dem Baseline-PNG des Schwester-Specs (Beobachtung, nicht ändern) | 60 | korrigiert
129 | quality | 139 | Feste `waitForTimeout`-Wartezeiten an zehn Stellen | 65 | korrigiert
130 | quality | 375 | Feste Wartezeiten als Negativ-Assertion – nur teils ersetzbar | 40 | korrigiert
131 | test-redundancy | 216–255 | ARAM-, Mayhem- und Arena-Abschnitt doppelt (Legacy) – Umfang größer als in Lauf 1 | 75 | korrigiert
132 | test-redundancy | 154–195 | Teilüberlappung dreier Fälle mit der alten Spec – gegen denselben Dioxus-Build | 55 | korrigiert
133 | test-redundancy | 154–196 | Durchgehende Champs-Seite doppelt in champ-detail.spec.js | 85 | bestätigt
134 | test-redundancy | 645–738 | Escape-/ProRow-Verhalten wird gegen Builds-Tab und Champs-Tab doppelt geprüft | 70 | korrigiert
135 | test-redundancy | 523–577 | Auto-Import-Fälle mit handkopiertem Aufbau statt parametrisierter Tabelle | 65 | bestätigt
136 | test-redundancy | 484–497 | Auto-Import-Payload doppelt geprüft (Legacy) | 85 | bestätigt
137 | test-redundancy | 257–269 | Nautilus-Skill-Order doppelt | 80 | bestätigt
138 | test-redundancy | 605–613 | rec-act-overlay-Klick doppelt zu preview.spec.js – mit Caveat | 65 | korrigiert

### `tests/preview/next/champs-left.spec.js` (21)

139 | architecture | 1 | Datei umgeht das gemeinsame Fixture und dupliziert dessen Console-Sammler | 60 | bestätigt
140 | duplication | 40–53 | Hold-/Override-Harness für die Invoke-Grenze ist dateiübergreifend mehrfach implementiert — champs-left ist die schwächste Variante | 55 | neu
141 | duplication | 732–734 | Wiederholte Meta-Lock-Sequenzen innerhalb der Datei ohne Helfer (Locale-Emits, Clock-Skew, Retry-Polls) | 80 | korrigiert
142 | duplication | 40–53 | `holdRequests` ist eine zweite, schwächere Implementierung von `holdCommands` | 70 | korrigiert
143 | duplication | 187–194 | Inline-Monkeypatches auf `core.invoke` statt vorhandenem `overrideCommands`-Muster | 70 | korrigiert
144 | duplication | 13–27 | `openChamps`/`setMode` als dritte Varianten derselben Navigation | 70 | korrigiert
145 | duplication | 29–30 | Identischer `invokeCalls`-Helfer in neun Spec-Dateien (unter drei Namen) | 90 | korrigiert
146 | duplication | 29–36 | `callsOf`/`storageWrites` identisch in neun Specs kopiert | 90 | korrigiert
147 | duplication | 13–26 | `openChamps`/`setMode` in drei Dateien mit abweichenden Assertions — nur `setMode` hat ein identisches Paar | 45 | korrigiert
148 | duplication | 718–726 | `Date.now`-Skew-Snippet viermal kopiert — Lauf 1s „einzigartig“ gilt nur für den Namen `skewClock` | 85 | neu
149 | duplication | 202–205 | Wiederholte Navigations-Vorläufe und Mayhem-Champion-Picks ohne Helfer | 65 | neu
150 | duplication | 187–195 | Invoke-Stub-Muster nur innerhalb der Datei — drei Inline-Stubs sind vereinheitlichbar, die zwei benannten Helfer nicht ohne Weiteres | 45 | korrigiert
151 | duplication | 540 | Mayhem-`emit` mit Statusobjekt viermal inline wiederholt | 70 | korrigiert
152 | quality | 218 | Feste `waitForTimeout`-Sleeps — teilweise ersetzbar, Negativ-Warte legitimiert | 50 | korrigiert
153 | quality | 552–565 | Titel verspricht "marks the data as partial", Anzeige kennt kein Partial | 90 | bestätigt
154 | quality | 162–168 | Titel "the role filter … is sent" — Request nur indirekt, nicht direkt geprüft | 60 | korrigiert
155 | quality | 218 | 14 feste Wartezeiten (`waitForTimeout`) | 50 | korrigiert
156 | test-redundancy | 567–609 | Drawer-Test überschneidet interaction-contract "Deep-Dive-Drawer" stärker als berichtet | 70 | korrigiert
157 | test-redundancy | 797–827 | Zweiter Meta-Lock-Fall (:797) — nicht streichen, aber Setup mit :751 zusammenlegen | 55 | korrigiert
158 | test-redundancy | 162–168 | Rollenfilter-Test :162 ist durch :134, Core-Schleife und Golden abgedeckt | 80 | korrigiert
159 | test-redundancy | 55–71 | Mode-Host-Test teilweise doppelt zu champ-detail "Mode-Selektor" | 80 | korrigiert

### `tests/preview/next/collection.spec.js` (21)

160 | duplication | 12–13 | Harness-Helfer `invokeCalls`/`overrideCommands` und Delay-Quellen in mehreren Specs kopiert | 92 | korrigiert
161 | duplication | 12–41 | Identische Preview-Helfer in collection.spec.js und history.spec.js (jscpd-Klon, 20 Zeilen) | 95 | bestätigt
162 | duplication | 12–13 | invokeCalls/callsOf-Kopie in 9 Specs als benannte Definition, plus Inline-Filter in builds/draft | 92 | korrigiert
163 | duplication | 123–134 | Overflow- und Axe-Blöcke mehrfach in collection.spec.js | 85 | korrigiert
164 | duplication | 36–41 | `openProfile` in vier Dateien definiert, dazu Inline-Nachbauten in collection.spec.js selbst | 85 | korrigiert
165 | duplication | 123–134, 510–521 | Overflow-/Axe-Block in `collection.spec.js` zweimal kopiert | 85 | bestätigt
166 | duplication | 123–132 | Horizontaler Overflow-Prüfblock 2× in der Datei (jscpd-interner Klon), auch in profile/history/profile-v2-contract | 93 | korrigiert
167 | duplication | 87–90 | Inline-Navigation zur Profil-Übersicht statt openPool/openCollection (3 Stellen) | 90 | korrigiert
168 | duplication | 123–133 | Overflow-Schleife zweimal identisch in collection.spec.js, gleiches Muster in drei weiteren Specs | 85 | korrigiert
169 | duplication | 529–530 | Sprachwechsel-Sequenz (storage_set + app-storage-changed für uiLang_v1) 3× in der Datei, ≥10× repo-weit | 93 | korrigiert
170 | duplication | 134 | AxeBuilder-WCAG-Tagliste dreifach in collection.spec.js, elffach in tests/ | 80 | bestätigt
171 | duplication | 529–530 | Sprachwechsel-Sequenz (`storage_set` + `app-storage-changed`) dreimal in collection.spec.js, mehrfach in tests/ | 85 | korrigiert
172 | duplication | 134 | Axe-Tagliste und Scan-Aufruf 3× in der Datei, 12× repo-weit kopiert | 95 | bestätigt
173 | duplication | 228 | Inline-Override-Strings für get_collection wiederholen das „nur wenn catalog“-Verzögerungsmuster (3×) | 88 | korrigiert
174 | duplication | 380 | CSP-Bildhosts und 1×1-PNG in collection.spec.js neu definiert statt aus der Fixture importiert | 65 | korrigiert
175 | duplication | 118 | Viewport-Paar [{1080×720},{1568×1029}] 2× in der Datei, ≥9 Dateien repo-weit (Mikro-Duplikat, Sammel-Finding) | 85 | bestätigt
176 | quality | 98–104 | `openPool(...).catch(() => {})` verschluckt Fehler und kostet Timeout-Zeit | 85 | bestätigt
177 | quality | 98–104 | `openPool(page).catch(() => {})` in `collection.spec.js` wartet den vollen Expect-Timeout ab und klickt doppelt | 85 | neu
178 | quality | 280–287 | Testname passt nicht zum Inhalt | 85 | bestätigt
179 | test-redundancy | 527–556, 593–607 | Sprachwechsel-Fälle in `collection.spec.js` — Zusammenlegung nur der Fälle :540+:593 sinnvoll | 60 | korrigiert
180 | test-redundancy | 401–443 | Lightbox-Fokus-Kern überlappt profile-v2-contract; Suche nicht redundant | 55 | korrigiert
