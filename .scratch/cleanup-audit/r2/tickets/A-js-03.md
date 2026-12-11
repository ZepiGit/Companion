# Ticket A-js-03

## Owned paths
- `tests/preview/runtime-contract.spec.js`
- `tests/preview/settings-previews.spec.js`
- `tests/preview/settings-previews.spec.js-snapshots/settings-graphics-1080-app-settings-previews-spec-js-linux.png`
- `tests/preview/settings-previews.spec.js-snapshots/settings-graphics-1568-app-settings-previews-spec-js-linux.png`
- `tests/preview/standalone.spec.js`
- `tests/preview/versions.spec.js`
- `tools/augment-probe/fixtures.json`
- `tools/locale/export-cldr-locale-data.mjs`
- `tools/preview/dev-preview.html`
- `tools/preview/fixtures.js`
- `tools/preview/mock-bootstrap.js`
- `tools/standalone/asset-shim.js`
- `tools/standalone/backend.js`
- `vite.next.config.mjs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-js-03.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-js-03.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (138 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `tests/preview/runtime-contract.spec.js` (1)

1 | quality | 24–32 | `runtime-contract.spec.js` — zwei der vier angeblichen Befunde entfallen: `standaloneBackend()`-Loader und `wireNames()` sind hier einzigartig, aber die `replay()`-Tests duplizier… | 95 | bestätigt

### `tests/preview/settings-previews.spec.js` (5)

2 | duplication | 76–118 | Toggle-Doppeldruck-Muster („Space → Zustand → Space → zurück“) sechsmal von Hand — aber nur vier echte Checkbox-Toggles, zwei der Stellen sind semantisch anders | 75 | korrigiert
3 | duplication | 13–18 | `openOverlaySettings()` doppelt — `settings-previews.spec.js` vs. `fullscreen-card.spec.js` (bitgleich bis auf die Karten-Zahl) | 90 | korrigiert
4 | duplication | 28 | Viewport-Paar als Literal in vier Stellen der Scope-Dateien wiederholt | 70 | neu
5 | test-obsolete | 374–375 | Such-Refresh-Assertion in settings-previews prüft einen No-op-Testhook statt Produktverhalten | 90 | korrigiert
6 | test-redundancy | 361–386 | Teilredundanz in settings-previews.spec.js (Such-Test und Heal-Karten-Test) | 45 | neu

### `tests/preview/settings-previews.spec.js-snapshots/settings-graphics-1080-app-settings-previews-spec-js-linux.png` (3)

7 | test-obsolete | – | Veraltete 1080er-Baseline (Item-Diff-Umbau Build 47) — Regeneration nötig, kein Duplikat | 90 | korrigiert
8 | test-obsolete | 1 | Baseline-Inhalt veraltet (Build-47-Text zur Scoreboard-Anzeige nicht eingearbeitet) | 85 | korrigiert
9 | test-obsolete | 1 | Linux-Baseline settings-graphics-1080 nach Build 47 inhaltlich veraltet (Test notwendig, Baseline regenerieren) | 75 | korrigiert

### `tests/preview/settings-previews.spec.js-snapshots/settings-graphics-1568-app-settings-previews-spec-js-linux.png` (2)

10 | test-obsolete | – | PNG-Baseline 1568 mutmaßlich veraltet (Build-47-Änderungen) – nur per D-45-Doppellauf regenerieren, nicht löschen | 70 | neu
11 | test-obsolete | 1 | Linux-Baseline settings-graphics-1568 seit Build 47 inhaltlich veraltet, Höhenkommentar seit Build 41 falsch | 95 | korrigiert

### `tests/preview/standalone.spec.js` (5)

12 | docs | 6–9 | Ticket-Nummer im Kommentar von standalone.spec.js | 90 | bestätigt
13 | duplication | 23–24 | `goto(pageUrl())` + Tab-Zählung in `standalone.spec.js` wiederholt | 85 | korrigiert
14 | duplication | 24 | `standalone.spec.js` wiederholt die Fünf-Tabs-Zählung dreimal – kleine Konsolidierung statt Streichung | 85 | korrigiert
15 | duplication | 23–24 | `standalone.spec.js` wiederholt `goto(pageUrl())` + Tab-Zählung in drei Tests | 80 | korrigiert
16 | quality | 1 | standalone.spec.js ohne Live-Suite-Fixture – nur pageerror-Collector statt voller Runtime-Prüfung | 50 | neu

### `tests/preview/versions.spec.js` (4)

17 | duplication | 8–9 | `get_app_version`-Abfrage und Semver-Regex in `versions.spec.js` zweimal | 60 | korrigiert
18 | test-redundancy | 26–34 | `versions.spec.js` Test 3 prüft zweimal dasselbe Mock-Verhalten und tautologisch gegen die harte Konstante `0.2.0` | 90 | korrigiert
19 | test-redundancy | 26–34 | versions.spec.js Test 3 mit falschem Titel und Teilredundanz | 70 | korrigiert
20 | test-redundancy | 26–34 | `versions.spec.js` — dritter Test wiederholt die Versions-Abfrage des ersten bis auf eine Assertion | 70 | korrigiert

### `tools/augment-probe/fixtures.json` (6)

21 | dead-code | 1 | Verwaiste Augment-Probe-Fixtures ohne ausführenden Verbraucher | 65 | korrigiert
22 | dead-code | 1–47 | Verwaiste Augment-Fixtures ohne Konsumenten | 30 | bestätigt
23 | dead-code | 1–47 | Augment-Probe-Fixtures ohne lebenden Runner — bewusst als Referenz behaltene Labels, aber weder Runner noch Bilder im Repo | 60 | korrigiert
24 | dead-code | 1–47 | `tools/augment-probe/*.json` hat keinen Leser, und die Doku verweist auf einen fehlenden Reproducer | 65 | korrigiert
25 | dead-code | 1–47 | Augment-Probe-Fixtures haben keinen ausführenden Runner mehr (totes Testdaten-Duplikat) | 70 | korrigiert
26 | dead-code | 1–47 | Augment-Fixture-JSONs ohne Verbraucher im Repo | 60 | korrigiert

### `tools/locale/export-cldr-locale-data.mjs` (8)

27 | config | 5 | Generator-Drift-Check `--check` ist in keinem Gate, Script oder CI-Schritt verdrahtet | 75 | bestätigt
28 | config | 62, 348–364 | CLDR-Generator erzeugt `data.rs` — aber sein `--check`-Modus läuft in keinem Gate | 55 | neu
29 | config | 62 | Der CLDR-Drift-Check `--check` ist in keinem Gate verdrahtet | 60 | bestätigt
30 | duplication | 94–119 | Regex-Prädikate im CLDR-Generator doppelt definiert | 85 | bestätigt
31 | duplication | 101–119 | Subtag-Klassifizierung im CLDR-Exporter doppelt hinterlegt (inline-Regex + Helfer-Konstanten) | 85 | korrigiert
32 | quality | 350–365 | `--check`-Driftguard des CLDR-Generators wird nirgends ausgeführt | 80 | korrigiert
33 | quality | 62 | `--check`-Modus des CLDR-Exporters wird von keinem Gate aufgerufen | 85 | bestätigt
34 | quality | 62 | `--check`-Modus des CLDR-Exporters wird von keinem Gate aufgerufen | 85 | neu

### `tools/preview/dev-preview.html` (6)

35 | docs | 22 | Irreführende „mock Tauri runtime“-Formulierung im Preview-Panel | 85 | korrigiert
36 | docs | 22, 45, 54 | Veraltete Texte in der Preview-Panel-Seite — „mock Tauri runtime“, falscher Exe-Name und duplizierte Tabs-Zeile | 90 | korrigiert
37 | docs | 22 | Einleitungstext nennt die „mock Tauri runtime" | 80 | korrigiert
38 | duplication | 27–51 | Szenarien-Katalog mehrfach handgepflegt (Panel, Fixture-Registry, Test, Doku) | 55 | korrigiert
39 | duplication | 25–26 | Bereichs-Styles und Tab-Zeile dreifach inline wiederholt statt CSS-Klassen | 85 | korrigiert
40 | duplication | 25–26 | Identische Inline-Styles dreimal wiederholt, Farbdeklaration redundant | 70 | korrigiert

### `tools/preview/fixtures.js` (40)

41 | dead-code | 732–743, 746–758, 763–773, 808–811 | Unerreichbare Varianten-Zweige der `w2`-Builder (Item-Varianten, Session B, Negativ-Probes) | 65 | bestätigt
42 | dead-code | 732–739 | Varianten und Optionen der w2-Builder ohne Aufrufer | 50 | korrigiert
43 | dead-code | 732–757 | Unerreichbare Varianten im w2-Item- und Ward-Builder | 35 | korrigiert
44 | dead-code | 248–254 | augmentSelectionEvents und nur von ihr erreichbare Stage-Zweige | 85 | bestätigt
45 | dead-code | 490–511, 518–520 | Vier der sechs `foreignProfilesFixture`-Einträge werden nie gelesen | 90 | bestätigt
46 | dead-code | 490–510, 495–508, 518–520 | Vier von sechs `foreignProfilesFixture`-Einträgen werden gebaut und verworfen | 60 | neu
47 | dead-code | 227–245 | Stage-Zweige `unknown`, `upgrade`, `alt-tab` von `augmentSelectionSnapshot` ohne Aufrufer | 60 | neu
48 | dead-code | 248–254, 1511 | Toter Export `augmentSelectionEvents` | 95 | bestätigt
49 | dead-code | 167–169, 263, 713, 1032, 1049 | Legacy-Extras `summonerSpells`/`runes` im `livePayload` ohne Leser | 65 | korrigiert
50 | dead-code | 251–254, 1511 | `augmentSelectionEvents` ist ein toter Export | 95 | bestätigt
51 | dead-code | 248–254, 1511 | `augmentSelectionEvents` ist exportiert, aber nirgends aufgerufen | 90 | bestätigt
52 | docs | 868–869 | Kommentare beschreiben Testnutzung und Negativ-Probes, die es nicht gibt | 80 | neu
53 | docs | 53 | Kommentare verweisen auf entfernte ui/-Pfade und falsche Dateiorte | 95 | korrigiert
54 | duplication | 33, 1488–1493, 1538–1540, 1543–1558 | Duplizierte Fixture-Bausteine in Szenario- und Seed-Tabellen | 55 | korrigiert
55 | duplication | 56–105, 663–691 | Zwei parallele 10-Spieler-Roster-Builder (liveRoster vs. w2Players) für dieselbe Spielerform | 85 | korrigiert
56 | duplication | 890–1136 | Identische Szenario-Paare, disconnected-Trio und Verbindungs-Präludium | 70 | korrigiert
57 | duplication | 56 | Draft-Zellbauer, Rollenliste und Payload-Skelett dreifach | 70 | korrigiert
58 | duplication | 1543–1560 | `seeds`-Block wiederholt 15× denselben Ahri-Datensatz | 90 | bestätigt
59 | duplication | 1542–1562 | `seeds`-Einträge sind 15× wortgleich kopiert (Ahri-Standardausstattung) | 95 | korrigiert
60 | duplication | 56, 335, 416 | Rollen-Konstante `["TOP","JUNGLE","MID","ADC","SUPPORT"]` dreimal lokal definiert | 90 | bestätigt
61 | duplication | 1543–1558 | Ahri-Seed 15-mal identisch kopiert | 90 | korrigiert
62 | duplication | 1488–1491 | Identische Seed-Literale und doppelte Always-Hold-Map | 90 | bestätigt
63 | duplication | 454–457, 1263–1266, 1323–1328 | Rune-Page-Konstanten dreimal dupliziert | 90 | korrigiert
64 | duplication | 57–66, 663–668 | Zwei identische Roster-Konstanten (`LIVE_ROSTER` und `W2_PLAYERS`) | 75 | korrigiert
65 | duplication | 696–719 | `w2Live` erzeugt generischen Roster über `livePayload` und verwirft ihn sofort wieder | 90 | neu
66 | duplication | 454–477 | Profil-Fixtures: Runenseiten und Match-Zeilen doppelt, Identität bewusst getrennt | 55 | korrigiert
67 | duplication | 454–457, 1263–1266, 1323–1328 | Drei identische Rune-Page-Definitionen in einer Datei | 95 | korrigiert
68 | duplication | 1443–1467 | `collectionFixture` dupliziert Skin-Einträge zwischen `skins` und `catalog` | 90 | korrigiert
69 | duplication | 1488–1493 | Always-hold-Map in Fixtures (2×) und Mock (1×) | 60 | korrigiert
70 | duplication | 121–127 | Ereignis-Builder dreimal, DragonKill-Literal zweimal | 50 | korrigiert
71 | duplication | 57–65 | Roster-Championfolge in `LIVE_ROSTER` und `W2_PLAYERS` doppelt | 65 | neu
72 | quality | 167–169, 713, 1049 | Tote Produkt-fremde Felder im generischen Live-Payload (`summonerSpells`, flache `runes`) — nicht mit dem Produktvertrag deckungsgleich | 80 | korrigiert
73 | quality | 205 | Geometrie-Literale mehrfach (1920×1080, Minimap-Rect) | 55 | korrigiert
74 | unused-export | 878–887, 1512 | Größter Teil der exportierten `w2`-Objektfläche hat keine Konsumenten | 85 | bestätigt
75 | unused-export | 878–887 | Window-Export mit Schlüsseln ohne externe Konsumenten | 50 | korrigiert
76 | unused-export | 635–642 | Ungenutzte `w2`-Exporte und `jungleRouteLive` – dokumentierte Test-API | 35 | korrigiert
77 | unused-export | 248–254, 1511 | Export `augmentSelectionEvents` ohne Verbraucher, Kommentar verweist auf falschen Namen | 95 | korrigiert
78 | unused-export | 878–887, 1516 | Exportierte w2-Builder und `jungleRouteLive` ohne externe Verbraucher | 75 | korrigiert
79 | unused-export | 248–254 | `augmentSelectionEvents` ist ohne Verbraucher exportiert | 70 | bestätigt
80 | unused-export | 1516 | `jungleRouteLive` ist ein ungenutzter Export | 90 | neu

### `tools/preview/mock-bootstrap.js` (16)

81 | config | 340–342 | Query-Parameter `replayGap` ohne Verbraucher, Kommentar verweist auf entferntes Orakel | 80 | korrigiert
82 | dead-code | 820–831 | `__TAURI__.window.getCurrentWindow()`-Stub in beiden Mocks ohne jeden Konsumenten | 60 | neu
83 | dead-code | 821–833 | Stub `window.__TAURI__.window.getCurrentWindow()` ohne Verbraucher | 85 | korrigiert
84 | dead-code | 836 | Unbenutzte Test-Hooks im Preview-Mock und toter Query-Parameter replayGap | 85 | bestätigt
85 | dead-code | 821–831 | `window.__TAURI__.window.getCurrentWindow()`-Stub wird nie gerufen | 85 | korrigiert
86 | dead-code | 340–342 | Ungenutzte `previewRuntime`-Hooks und ein toter URL-Parameter | 85 | bestätigt
87 | dead-code | 836 | Ungenutzte Mitglieder des `previewRuntime`-Test-Hooks | 80 | korrigiert
88 | dead-code | 836 | Teile des `previewRuntime`-Hooks werden von keiner Spec genutzt | 75 | neu
89 | dead-code | 9 | dataset.preview am html-Element ohne Leser | 40 | bestätigt
90 | duplication | 479–485 | Zwei Mock-Backends mit ~150 Zeilen duplizierter Handler-Logik und belegter Drift | 85 | korrigiert
91 | duplication | 245–251 | Preview-Mock und Standalone-Backend implementieren die Wire-API zweimal parallel | 80 | korrigiert
92 | duplication | 538 | Identisches 1×1-PNG-Base64-Literal doppelt (nur in dieser Datei deduplizierbar) | 90 | korrigiert
93 | duplication | 487 | Die kopierten Handler sind bereits gedriftet – abweichendes Verhalten statt nur abweichender Form | 80 | korrigiert
94 | quality | 700 | Abweichende Patch-Literale `14.1.1` und `16.20` gegenüber dem Fixture-Patch | 45 | korrigiert
95 | quality | 619 | Falsch eingerückte `case`-Zeile im `switch` | 95 | bestätigt
96 | unused-export | 836 | Unbenutzte Runtime-Hooks und Tauri-Oberfläche in beiden Mocks | 85 | korrigiert

### `tools/standalone/asset-shim.js` (4)

97 | dead-code | 62–65 | Asset-Shim-Override für `CSSStyleDeclaration.setProperty` ohne Aufrufer | 65 | korrigiert
98 | dead-code | 61–65 | setProperty-Override in asset-shim.js wirkt nie und sein Kommentar ist veraltet | 50 | korrigiert
99 | dead-code | 61–65 | `CSSStyleDeclaration.setProperty`-Patch im Asset-Shim ist wirkungslos und ohne Aufrufer | 75 | korrigiert
100 | dead-code | 61–65 | `setProperty`-Patch im Asset-Shim ohne Aufrufer und ohne Wirkung für `url(...)`-Werte | 60 | neu

### `tools/standalone/backend.js` (24)

101 | backend | 126–142 | Standalone-Empfehlungsantwort entspricht nicht dem Wire-Typ | 60 | korrigiert
102 | dead-code | 481–496 | Toter window-Stub und event.emit in beiden Mocks | 90 | bestätigt
103 | dead-code | 126–142 | Standalone-`recommendation()` liefert die tote Vor-Cutover-Form – `primary/sample/picks` liest niemand | 85 | bestätigt
104 | dead-code | 482–495 | `__TAURI__.window.getCurrentWindow`-Stub und `event.emit` ohne Aufrufer | 80 | korrigiert
105 | dead-code | 484–495 | Ungenutzter `window.__TAURI__.window`-Shim im Standalone-Backend | 85 | korrigiert
106 | dead-code | 500–505 | Test-Hooks in den Mocks ohne Verbraucher | 65 | korrigiert
107 | dead-code | 497–505 | `window.standaloneRuntime` wird nirgends verwendet | 90 | bestätigt
108 | dead-code | 30, 474–480 | Overlay-Persistenz wird gelesen, aber nie geschrieben | 85 | bestätigt
109 | dead-code | 30 | Standalone liest Overlay-Control aus localStorage, schreibt aber nie dorthin — Lese-Pfad tot | 95 | bestätigt
110 | dead-code | 498–505 | Test-Hook window.standaloneRuntime ohne Konsumenten | 90 | bestätigt
111 | dead-code | 483 | Ungenutzte Exporte `window.standaloneRuntime` und `__TAURI__.event.emit` | 75 | korrigiert
112 | dead-code | 30 | Toter Boot-Lesepfad für localStorage-Key standaloneOverlayControl_v1 | 80 | bestätigt
113 | dead-code | 499–505 | `standaloneRuntime`-Testhook wird nirgends benutzt | 90 | bestätigt
114 | dead-code | 30 | Standalone liest den Overlay-Schlüssel, schreibt ihn aber nie | 80 | korrigiert
115 | duplication | 228–319 | Fixture-Antworten in beiden Mocks parallel gepflegt (Sammel-Finding) | 65 | korrigiert
116 | duplication | 184–190 | Mock-Antworten doppelt in backend.js und mock-bootstrap.js, bereits divergent | 85 | korrigiert
117 | duplication | 228–315 | Demo-Daten in backend.js duplizieren die Preview-Mock-Daten (Teilmenge) | 50 | korrigiert
118 | duplication | 41–52 | Tauri-Shim-Rumpf und Event-Bus in beiden Mocks identisch | 75 | korrigiert
119 | duplication | 388–414 | Overlay- und Loadscreen-Schalter parallel implementiert, Move-Mode-Guard nur im Mock | 55 | korrigiert
120 | duplication | 205–219 | Fixture-Lookup-Handler mit gleicher Logik, plus zwei übersehene Abweichungen | 55 | korrigiert
121 | duplication | 85–103 | Replay-Rahmen zweifach implementiert, `replayGap` ohne Verbraucher | 35 | korrigiert
122 | duplication | 175–190 | Settings-Import/Export und Storage-Handler wortgleich | 80 | bestätigt
123 | duplication | 434–441 | Jungle-Route-Antwort zweifach, mit unterschiedlichen Quellen und Prüfungen | 50 | korrigiert
124 | duplication | 31 | Konstanten mehrfach statt einmal | 85 | korrigiert

### `vite.next.config.mjs` (14)

125 | config | 13 | `NEXT_DIST_DIR` ist halb verdrahtet – Leser ohne Setzer, Builder hartcodiert `dist-next` | 70 | neu
126 | config | 13 | NEXT_DIST_DIR ist halb verdrahtet (nie gesetzt, Erzeuger ignoriert ihn) | 85 | bestätigt
127 | config | 149 | `VITE_HOST` wird doppelt gelesen – die Config-Zeile wirkt, `dev.mjs` liest nur fürs Log | 65 | korrigiert
128 | config | 13 | NEXT_DIST_DIR wird nur in zwei von drei Stellen gelesen | 70 | korrigiert
129 | docs | 9–11, 16, 90, 122–125 | Kommentare verweisen auf gelöschte `vite.config.mjs` und `ui/`-Server | 90 | korrigiert
130 | docs | 9, 11, 15–22, 125, 29 | Kommentare nennen die entfernte vite.config.mjs, falsche Pfade und toten `ui/`-Bezug | 92 | korrigiert
131 | docs | 8–9 | Kommentare verweisen auf die nicht vorhandene `vite.config.mjs` | 95 | bestätigt
132 | docs | 9, 125 | Kommentare verweisen auf die gelöschte `vite.config.mjs` (und veralteten Pfadnamen) | 85 | korrigiert
133 | docs | 8–11, 125 | Kommentare verweisen auf nicht mehr vorhandene `vite.config.mjs` | 90 | korrigiert
134 | duplication | 48 | Pfadparsing, Containment-Prüfung und Datei-Auslieferung dreifach kopiert | 75 | korrigiert
135 | duplication | 88–141 | Static-File-Auslieferung dreimal parallel implementiert (Fixtures, Preview-Routen, Asset-Fallback) | 70 | korrigiert
136 | duplication | 54 | `Cache-Control: no-store` fünfmal manuell gesetzt statt einmal global | 55 | neu
137 | duplication | 13 | Pfad-Konstanten (dist-, fixtures-, preview-, assets-Root) auch in `scripts/build-standalone.mjs` gepflegt — nur teilweise deckungsgleich | 50 | korrigiert
138 | quality | 48 | Dreimal dieselbe Pfadzerlegung und fünfmal dasselbe 200-plus-no-store-Muster in den Middlewares | 45 | korrigiert
