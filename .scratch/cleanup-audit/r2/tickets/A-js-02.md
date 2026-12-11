# Ticket A-js-02

## Owned paths
- `tests/preview/next/context-repair.spec.js`
- `tests/preview/next/data.spec.js`
- `tests/preview/next/draft.spec.js`
- `tests/preview/next/history.spec.js`
- `tests/preview/next/live.spec.js`
- `tests/preview/next/native-smoke.spec.js`
- `tests/preview/next/overlay.spec.js`
- `tests/preview/next/pet-bond-store.spec.js`
- `tests/preview/next/pet-life.spec.js`
- `tests/preview/next/pet-measure.spec.js`
- `tests/preview/next/pet-notice.spec.js`
- `tests/preview/next/profile.spec.js`
- `tests/preview/next/settings.spec.js`
- `tests/preview/next/shell.spec.js`
- `tests/preview/next/trends.spec.js`
- `tests/preview/overlay-control.spec.js`
- `tests/preview/pet-bond.spec.js`
- `tests/preview/preview.spec.js`
- `tests/preview/profile-repair.spec.js`
- `tests/preview/profile-v2-contract.spec.js`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-js-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-js-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (169 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `tests/preview/next/context-repair.spec.js` (4)

1 | docs | 3–4 | Kopfkommentar verweist auf fehlende Datei | 90 | bestätigt
2 | duplication | 111–117 | selectMode/setMode in vier Specs gleich umgesetzt | 85 | korrigiert
3 | quality | 245 | Testtitel „SS10 …" in `context-repair.spec.js` ist für Leser ohne Alt-Suite-Kontext nichtssagend | 70 | korrigiert
4 | quality | 142–143 | Bedingte Späte-Antwort-Prüfung ohne Warten | 60 | bestätigt

### `tests/preview/next/data.spec.js` (5)

5 | docs | 1–61 | Ausschlussgrund in next-parity.json nennt nicht existierenden data-Test; Ersatz deckt nur Teil | 90 | korrigiert
6 | duplication | 1 | `callsOf`/`invokeCalls`, Boot-Wartehelfer, `emit` und Fixture-Import nicht vereinheitlicht | 92 | korrigiert
7 | duplication | 15–19 | `callsOf`/`invokeCalls`/`calls` in neun Dateien identisch | 90 | korrigiert
8 | quality | 1 | `data.spec.js` umgeht die Runtime-Failure-Fixture | 90 | bestätigt
9 | quality | 1 | data.spec.js umgeht die Laufzeitfehler-Prüfung der Fixture | 80 | bestätigt

### `tests/preview/next/draft.spec.js` (12)

10 | docs | 4 | Veraltete Quellenangabe ui/i18n.js im Kommentar von draft.spec.js | 95 | korrigiert
11 | duplication | 19–61 | IPC-Hold-Harness (`holdCommands`/`settle`/`answer`/`pending`+`release`) mehrfach implementiert | 85 | korrigiert
12 | duplication | 19–61 | Hold-/Settle-Harness in vier Varianten kopiert | 85 | bestätigt
13 | duplication | 19–67 | `holdCommands`/`settle`, `overrideCommands` und Kleinsthelfer mehrfach kopiert statt geteilt | 75 | korrigiert
14 | duplication | 19–39 | `__TAURI__`-Abfangung mehrfach implementiert (Hold, Override, plus Varianten) | 85 | korrigiert
15 | duplication | 5–6 | i18n-Wörterbuch und `tr`-Oracle in draft-Spec lokal nachgebaut | 90 | korrigiert
16 | duplication | 63–65 | Scenario-Event-Zugriff in draft.spec.js sechsmal wiederholt (neu) | 90 | neu
17 | duplication | 66–68 | Ereignis-Emitter `emit` in draft.spec.js und live.spec.js identisch | 90 | neu
18 | test-redundancy | 70–106 | Draft-Board-Doppelgänger in `champ-detail.spec.js` stilllegen, einzigartige Assertions in `next/draft.spec.js` übernehmen | 60 | korrigiert
19 | test-redundancy | 70–106 | Draft-Board-Test doppelt zu champ-detail | 85 | korrigiert
20 | test-redundancy | 116–147 | Szenario-Boot-Prüfungen überlappen die Control-Panel-Schleife | 75 | korrigiert
21 | test-redundancy | 108–114 | Außerhalb Champ Select unsichtbar, doppelt zu champ-detail | 90 | korrigiert

### `tests/preview/next/history.spec.js` (17)

22 | duplication | 342–382 | Layout-/Overflow-/Axe-Gates (`profile`, `inside`, `separateChildren`, Overflow-Scan, Axe-Tags) mehrfach kopiert | 88 | korrigiert
23 | duplication | 342–381, 531–556 | Layout-/Overflow-Helfer zwischen history.spec.js und den alten Profil-Specs dupliziert (fast wortgleich, nicht wortgleich) | 75 | korrigiert
24 | duplication | 16–17 | Identische Kleinhelfer in mehreren Specs (overrideCommands, invokeCalls/callsOf, DICTIONARY/tr, emit, bootedApp, SLOW) | 90 | korrigiert
25 | duplication | 342–381 | Layout-Helfer und Long-Row-Tests in history.spec.js sind Port der Legacy-Specs | 85 | korrigiert
26 | duplication | 15–36 | Helfer `invokeCalls`/`overrideCommands`/`stored`/`callsOf` in jeder Spec kopiert statt geteilt | 80 | neu
27 | duplication | 21–38 | `overrideCommands` wortgleich in history- und collection-Spec, plus identische `SLOW`-Konstante | 95 | korrigiert
28 | duplication | 21–38 | `overrideCommands` als identischer 18-Zeilen-Klon in history.spec.js und collection.spec.js (von Lauf 1 übersehen, nur als „Muster“ abgehakt) | 90 | neu
29 | duplication | 528–554 | Overflow-Gate-Schleife in vier Next-Specs kopiert | 90 | bestätigt
30 | duplication | 166–172 | Match-History-Event-Vorlauf dreimal im selben Spec | 85 | bestätigt
31 | duplication | 187–212 | Wiederholtes Event-Setup in den zwei STORED_LATER-Tests von history.spec.js | 85 | bestätigt
32 | duplication | 16–17 | `stored`/`invokeCalls`/`callsOf` in jeder next-Spec neu definiert | 85 | korrigiert
33 | quality | 564 | WCAG-Tag-Liste und Referenz-Viewport-Arrays als Literale wiederholt | 80 | korrigiert
34 | quality | 40–47 | openProfile in history.spec.js mit ungenutzten Parametern und Kopie in collection.spec.js | 85 | bestätigt
35 | quality | 178 | Feste Wartezeiten vor Negativprüfungen | 75 | bestätigt
36 | quality | 65 | Schwache Assertions (Teilstring „8“, „1 games“, nur Hidden-Check) | 65 | korrigiert
37 | test-redundancy | 317–338 | Item-Icon-Retry spiegelt Profil-Icon-Retry mit geteilter Komponente | 55 | korrigiert
38 | test-redundancy | 530–554 | Overflow-Gate teilweise durch Long-Values-Gate abgedeckt | 60 | korrigiert

### `tests/preview/next/live.spec.js` (3)

39 | docs | 7–9 | Kommentar verweist auf fehlendes `ui/tests/customize.test.mjs` | 95 | bestätigt
40 | duplication | 11–24 | Suite-weite Duplikation der Preview-Test-Helfer `stored`, `callsOf`, `emit` und des Pet-Harness | 90 | korrigiert
41 | duplication | 19–24 | `emit`-Helfer und Live-Snapshot-Zugriff sind teils doppelt, teils inline ausgeschrieben | 70 | korrigiert

### `tests/preview/next/native-smoke.spec.js` (4)

42 | duplication | 12–16 | native-smoke.spec.js baut seinen Konsolen- und Fehlerfänger neu, obwohl die Fixture einen hat | 40 | korrigiert
43 | quality | 39 | Native-Smoke pinnt die App-Version hartkodiert (`0.2.0`) statt sie aus der laufenden App zu lesen | 70 | korrigiert
44 | quality | 39 | native-smoke pinnt die App-Version als Literal „0.2.0“ — native Empfehlung aus Lauf 1 so nicht umsetzbar | 90 | korrigiert
45 | quality | 39 | Hartkodierte Version 0.2.0 im Smoke-Test | 90 | korrigiert

### `tests/preview/next/overlay.spec.js` (4)

46 | architecture | 1 | overlay.spec.js läuft ohne den Failure-Collector — Discoveries erwarteter Fehler bleiben implizit | 50 | korrigiert
47 | duplication | 21–30 | Identische Page-Helfer `callsOf`, `stored` und `backendStored` in sieben Spec-Dateien | 85 | korrigiert
48 | duplication | 12–19 | Boot-Sequenz (`goto` + Ladebildschirm-Warte) in `bootedApp`-Varianten und in `openOverlay` mehrfach implementiert | 70 | neu
49 | duplication | 21 | Storage-Lese-Einzeiler `stored`/`backendStored` in fünf Dateien, mit Namensfalle | 85 | neu

### `tests/preview/next/pet-bond-store.spec.js` (2)

50 | duplication | 79–88 | Identischer Fütterungs-Ablauf zweimal in pet-bond-store.spec.js (jscpd-interner Klon) | 90 | bestätigt
51 | duplication | 72 | pet-bond-store.spec.js wiederholt Bond-Literal, Öffnen und Klick-Idle-Block zweimal | 85 | bestätigt

### `tests/preview/next/pet-life.spec.js` (11)

52 | dead-code | 10–11 | Ungenutzter bond-Helfer und tote Optionen in den Pet-Specs | 90 | bestätigt
53 | dead-code | 10–11 | Toter Helfer `bond` und fünffach wiederholter Settings-Seed in pet-life.spec.js | 90 | korrigiert
54 | duplication | 144–152 | Cover-Aufbau und -Entfernung viermal inline gebaut statt `coverPose` zu benutzen | 95 | bestätigt
55 | duplication | 18–30 | Ähnliche openPet-/openProfile-Boot-Helfer in mehreren Specs nicht konsolidiert | 65 | korrigiert
56 | duplication | 13–30 | `openPet`, `state`, `grass` und `touch` in den Pet-Specs mehrfach implementiert | 80 | korrigiert
57 | duplication | 352–362 | Cover-Helfer `coverPose` in pet-life.spec.js existiert, wird aber nur teilweise genutzt | 90 | korrigiert
58 | duplication | 175–176 | Drag-Ziele mehrfach als Roh-Zentrum gerechnet — geklemmte Variante `tuftPoint` wird nur an drei Stellen benutzt | 85 | korrigiert
59 | duplication | 145–152 | Inline-Abdeckung statt parametrisiertem coverPose-Helfer | 85 | korrigiert
60 | duplication | 9 | Seed `petSettings_v1` und das Settings-Literal sind in den Pet-Specs mehrfach ausgeschrieben | 80 | korrigiert
61 | test-obsolete | 10–11 | Toter Helfer `bond` in pet-life.spec.js | 95 | bestätigt
62 | test-redundancy | 138–169 | Cover-Basistest überlappt mit Cover-während-Auswahl (Trap-Fälle eigenständig) | 45 | korrigiert

### `tests/preview/next/pet-measure.spec.js` (2)

63 | duplication | 9–251 | Identisches Boot-Ritual in allen 9 pet-measure-Tests inline wiederholt | 85 | neu
64 | duplication | 10–13 | pet-measure.spec.js wiederholt Boot-, Match- und Stub-Code | 80 | korrigiert

### `tests/preview/next/pet-notice.spec.js` (7)

65 | dead-code | 9 | Ungenutzte Optionen in openPet (pet-notice) und openProfile-Parameter (profile.spec.js) | 60 | korrigiert
66 | duplication | 9–25 | `openPet`-Bootsequenz 4× kopiert (pet-notice ↔ pet-bond/pet-life/pet-bond-store) und in pet-measure 9× inline wiederholt | 90 | korrigiert
67 | duplication | 9–22 | openPet-Familie in vier Pet-Specs — Varianten präzisiert | 80 | korrigiert
68 | duplication | 9–25 | Helfer state/grass/touch/openPet in mehreren Pet-Specs dupliziert | 75 | korrigiert
69 | duplication | 21 | Lokale stored-Duplikate und ungenutzter saveSnapshot-Rückgabewert in pet-notice.spec.js | 80 | neu
70 | duplication | 11 | Tote `saveSnapshot`-Rückgabe in `openPet` (pet-notice) | 95 | bestätigt
71 | test-obsolete | 9–22 | Toter Rückgabewert und ungenutzte Optionen in pet-notice.spec.js | 90 | korrigiert

### `tests/preview/next/profile.spec.js` (16)

72 | duplication | 101–118 | overrideCommands doppelt, plus inline __TAURI__-Wrapper in profile.spec.js | 80 | korrigiert
73 | duplication | 22–23 | Spec-Lesehelfer (invokeCalls/callsOf, stored) in neun Dateien — Zählung korrigiert | 85 | korrigiert
74 | duplication | 158–228 | Image-Retry-Boilerplate in profile.spec.js dreifach und gegenüber history.spec.js eigenständig gebaut | 55 | korrigiert
75 | duplication | 103–115 | `__TAURI__`-Interceptor-Gerüst 2× in profile.spec.js (und 11× shard-weit) – bereits zweimal als `overrideCommands` zentralisiert | 80 | korrigiert
76 | duplication | 418–433 | axe-Scan-Block und WCAG-Tag-Liste mehrfach ausgeschrieben | 75 | korrigiert
77 | duplication | 398–416 | Horizontale Overflow-Prüfung dupliziert in profile.spec.js und history.spec.js | 85 | bestätigt
78 | duplication | 158–228 | Image-Failure-Route-Gerüst 3× in profile.spec.js (ICON_29-Tests) – Routine pro Fall neu verdrahtet | 80 | neu
79 | duplication | 14–20 | openProfile- und bootedApp-Varianten in acht Specs | 70 | korrigiert
80 | duplication | 399–416 | Overflow-Loop in profile.spec.js und history.spec.js dupliziert – aber kein Obermengen-Gate | 55 | korrigiert
81 | duplication | 399–415 | Overflow-Gate-`evaluate`-Schleife dupliziert (profile ↔ history/collection/profile-v2-contract) | 85 | korrigiert
82 | duplication | 158–228 | Icon-29-Tests in profile.spec.js wiederholen URL- und Route-Stub-Logik | 65 | korrigiert
83 | duplication | 421–429 | Axe-Scan-Boilerplate (Animations-Settle + WCAG-Tagliste) je Datei neu gebaut – Settle ist nicht überall gleich | 85 | korrigiert
84 | test-redundancy | 398–416 | Overflow-Gate der Übersicht ist Teilmenge von profile-v2 und history | 85 | korrigiert
85 | test-redundancy | 25–52 | Übersichtszählungen überschneiden sich mit v2-Manifestprüfung | 75 | korrigiert
86 | test-redundancy | 74–93 | Recap-/Stichprobenfenster ist Teilmenge von profile-v2-contract | 85 | korrigiert
87 | test-redundancy | 54–60 | Vergangenheitsränge sind Teilmenge von profile-v2-contract | 80 | bestätigt

### `tests/preview/next/settings.spec.js` (13)

88 | docs | 227 | interaction-manifest verweist für vier Overlay-Schalter auf settings.spec.js — dort existiert keine Bedienung; zudem Zeilendrift an fünf Stellen und Verweis auf ausgelassenen Lega… | 85 | korrigiert
89 | duplication | 11–28 | Identische Helfer `stored`, `callsOf` und `bootedApp` in mehreren Specs dupliziert – aber zwei verschiedene `stored`-Semantiken | 80 | korrigiert
90 | duplication | 11–28 | `invokeCalls`/`stored`/`bootedApp` steht in (fast) jeder `next/*.spec.js` neu — statt im Fixture | 95 | korrigiert
91 | duplication | 11–28 | Boot-/Storage-Helfer in settings/shell wortgleich dupliziert — aber zwei verschiedene `stored`-Varianten im Suite-Verband | 80 | korrigiert
92 | duplication | 529–568 | Tastatur-Dispatch und Escape-Abschluss im Onboarding-Block — kleiner als gemeldet | 50 | korrigiert
93 | duplication | 435–436 | Gleiche Schließ-Assertionen (Overlay weg + `onboarded_v1 == "1"`) fünfmal wiederholt | 70 | korrigiert
94 | duplication | 1 | `settings.spec.js` (und vier Schwester-Dateien) importieren `@playwright/test` direkt statt `live-suite.fixture.js` – kein Runtime-Failure-Gate | 85 | korrigiert
95 | quality | 1 | settings/shell importieren nacktes `@playwright/test` statt der Suite-Fixture (kein Runtime-Failure-Sammeln, kein CDN-Bild-Stub) | 65 | bestätigt
96 | quality | 403–409 | Titel des Log-Tests behauptet „opens“, der Test prüft das Gegenteil | 80 | korrigiert
97 | test-obsolete | 438–440 | Persistenz-Aussagen („merkt sich“, „for good“) werden vom Mock nicht geprüft | 85 | bestätigt
98 | test-redundancy | 412–441 | Onboarding-Test in champ-detail.spec.js ist Subset von settings.spec.js | 90 | bestätigt
99 | test-redundancy | 468–478 | Zwei Klick-Varianten prüfen denselben „Fokus hinter dem Dialog“-Pfad | 35 | korrigiert
100 | test-redundancy | 190–194, 508–523 | `?scale=0`-Schwanz in settings:190-194 redundant; Titelbar-Klick-Test (508) nur als optionale Probe, nicht als gesicherte Streichung | 60 | korrigiert

### `tests/preview/next/shell.spec.js` (3)

101 | duplication | 9–15 | `bootedApp` vierfach kopiert, dazu Storage-Emit ohne Helfer in shell | 85 | bestätigt
102 | duplication | 9–14 | Seitenstart-Helfer (`bootedApp`, `openChamps`, `openOverlay`) mit gemeinsamem `goto` + Loader-Wait | 75 | korrigiert
103 | quality | 122–125 | Layout-Test startet ohne Warten auf den Loader | 30 | bestätigt

### `tests/preview/next/trends.spec.js` (18)

104 | dead-code | 53–68 | trends.spec.js: `answer`-Option `patch` wird nirgends benutzt | 85 | neu
105 | docs | 5 | trends.spec.js: Kommentare verweisen auf entferntes ui/ und nennen eine Ticket-Nummer | 95 | korrigiert
106 | duplication | 24–68 | Hold-/Settle-Harness für IPC-Commands mehrfach kopiert (inkl. dreier Varianten in trends selbst) | 90 | korrigiert
107 | duplication | 54–68 | Settle-/Release-Helfer in fünf Varianten (drei Dateien) | 65 | korrigiert
108 | duplication | 22–68 | trends.spec.js: `holdCommands`/`held`/`heldCount`/`answer` duplizieren die Helfer der Schwester-Specs (jscpd-Familie) | 70 | neu
109 | duplication | 73–124 | Champs-Navigations-Helfer (`openChamps`/`pick`/`openPage`/`setMode`) in trends dupliziert — und in trends selbst teils umgangen | 80 | korrigiert
110 | duplication | 24–44 | `holdCommands`-Installer (addInitScript + `__TAURI__`-Hook) dreifach kopiert | 85 | korrigiert
111 | duplication | 24–98 | Hold- und Öffnungshelfer der Trends-Spec sind in anderen Preview-Specs kopiert (mit abweichender Zähl­semantik) | 65 | korrigiert
112 | duplication | 70–71 | Einzeiler `callsOf`/`calls`/`invokeCalls` in neun Dateien identisch, plus `DICTIONARY`-Lader in drei Dateien | 85 | korrigiert
113 | duplication | 73–98 | Champion-Seiten-Helfer in trends.spec.js und champs-detail.spec.js nahezu identisch | 80 | korrigiert
114 | duplication | 479–486 | Arena-/ARAM-Vorlauf in drei trends-Tests identisch, `openHeldTrends` kann den Modus nicht übernehmen | 80 | korrigiert
115 | duplication | 70–71 | `calls`/`callsOf`-Lesehelfer für `previewRuntime.invokeCalls` zehnfach kopiert | 80 | neu
116 | duplication | 336–347 | trends.spec.js: Alternativmodus-Tests wiederholen dieselbe Setup-Sequenz | 60 | korrigiert
117 | duplication | 728–744 | Screenshot-Stabilitäts-Stylesheet inline in trends kopiert statt `expectStableScreenshot` | 80 | korrigiert
118 | duplication | 479–487, 500–507 | Die beiden Arena-Fälle der Trends-Spec wiederholen denselben achtzeiligen Aufbau | 60 | neu
119 | quality | 279, 288, 329, 548, 561, 581, 605, 739 | Negative Trends-Assertions verlassen sich auf feste 300-ms- beziehungsweise 500-ms-Wartezeiten | 50 | bestätigt
120 | test-redundancy | 759–783 | trends.spec.js: Überlauf-Tests prüfen dieselben Viewports wie die Layout-Tests | 40 | korrigiert
121 | test-redundancy | 648–666, 759–783 | Overflow-Prüfung der Trends-Diagramme wiederholt die Layout-Prüfung an denselben Viewports | 70 | korrigiert

### `tests/preview/overlay-control.spec.js` (3)

122 | duplication | 12 | Modul-Key-Liste in overlay-control inline verdoppelt (in next/overlay schon als Konstante vorhanden) | 70 | korrigiert
123 | test-obsolete | 9–55 | overlay-control.spec.js: drei Tests laufen nie (Web-Overlay-Seiten) | 95 | korrigiert
124 | test-obsolete | 9–55, 57–65, 93–101 | Drei ausgelassene und ersetzte Overlay-Control-Fälle bleiben als nicht laufender Altcode stehen | 90 | korrigiert

### `tests/preview/pet-bond.spec.js` (6)

125 | docs | 161–164 | Kommentar in `pet-bond.spec.js` verweist auf nicht existierendes `ui/pet.js` und nennt nicht nachprüfbare Zahlen | 80 | korrigiert
126 | duplication | 4–22 | `openPet`-Fixture in pet-bond und pet-notice identisch (Familie von vier `openPet`-Varianten) | 90 | korrigiert
127 | duplication | 4–20 | `openPet`-Setup in `pet-bond.spec.js` und `next/pet-notice.spec.js` kopiert (die anderen beiden Pet-Specs sind Varianten) | 70 | korrigiert
128 | duplication | 4–20 | openPet-Helfer von pet-bond.spec.js ist eine Kopie von next/pet-notice.spec.js | 85 | korrigiert
129 | duplication | 4–16 | `openPet` in pet-bond.spec.js identisch mit `openPet` in pet-notice.spec.js (plus `pet.js`-Route-Präfix in zwei weiteren Dateien) | 90 | bestätigt
130 | duplication | 18–29 | Pet-Selektoren und Drag-Sequenz mehrfach definiert | 85 | bestätigt

### `tests/preview/preview.spec.js` (17)

131 | dead-code | 447–490 | Niemals aufgerufene Augment-Badge-Layout-Helfer in preview.spec.js (toter Code mit Verweis auf gelöschte Suite) | 95 | bestätigt
132 | dead-code | 447–490 | Tote Augment-Helfer `augmentMetrics`/`augmentExpected` werden nirgends aufgerufen | 95 | neu
133 | dead-code | 447–489 | Augment-Formel-Helfer ohne Aufrufer | 92 | bestätigt
134 | dead-code | 447–487 | Tote Augment-Badge-Formelhelfer ohne einen einzigen Aufrufer | 97 | bestätigt
135 | duplication | 3–13 | `expectStableScreenshot` in drei Spec-Dateien kopiert, vierte Teilkopie in trends.spec.js | 92 | korrigiert
136 | duplication | 3–13 | `expectStableScreenshot` existiert dreifach (plus Teilkopie in trends) | 90 | korrigiert
137 | duplication | 498 | Wiederholter Live-Fixture-Lookup und `inGame: false`-Emit in der Datei | 45 | korrigiert
138 | test-obsolete | 41–43 | Sieben als Duplikat ausgelassene, nie ausgeführte Tests in preview.spec.js — Ersatzabdeckung nur teilweise belegt | 88 | korrigiert
139 | test-obsolete | 45–91, 120–157, 327–356, 377–437 | Vier ausgelassene Tests sind heute tot, bergen aber einzelne einzigartige Assertions – erst migrieren, dann löschen (und Manifest-Begründungen korrigieren) | 80 | korrigiert
140 | test-obsolete | 93–104, 159–194, 284–322 | Drei ausgelassene Tests sind obsolete Duplikate oder gegen den Dioxus-Build falsch | 90 | korrigiert
141 | test-obsolete | 120–157 | Omitted Overlay-Opacity- und Hotkey-Tests nutzen Legacy-Globals der alten UI | 65 | neu
142 | test-obsolete | 324–354 | Omitted Companion-Test enthält Assertions ohne Gegenstück (`freq`-Persistenz, Kartenkopf, Occupancy) | 70 | korrigiert
143 | test-obsolete | 93–103 | Omitted Settings-Test widerspricht aktuellem Verhalten (`#auto-start`/`#minimize-tray` existieren) | 90 | bestätigt
144 | test-redundancy | 377–433 | Omitted Degraded-Backend-Test – falsche Dublette im `omitted`-Grund, Diagnose-Details ohne Gegenstück | 65 | korrigiert
145 | test-redundancy | 43–91 | Omitted Test „every main tab activates" – großteils Duplikat, aber Overlay-Karten-Zählungen ohne Gegenstück | 60 | neu
146 | test-redundancy | 284–322 | Omitted Terminal/Autoscale-Test ist vollständiges Duplikat von `next/settings.spec.js` | 90 | bestätigt
147 | test-redundancy | 25–31 | Leerzustands-Flow in selektiertem Test `main preview boots` dupliziert `next/live.spec.js` | 85 | bestätigt

### `tests/preview/profile-repair.spec.js` (8)

148 | duplication | 3–44 | `profile()`/`inside()`/`separateChildren()` bitgleich in `profile-repair.spec.js` und `next/history.spec.js` — toter Code im alten Spec | 85 | korrigiert
149 | duplication | 3–42 | inside/separateChildren/profile sind in zwei Specs kopiert | 90 | bestätigt
150 | duplication | 5–44 | Helfer-Tripel (profile/inside/separateChildren) ist in profile-repair und next/history dupliziert | 80 | korrigiert
151 | duplication | 3–42 | Öffnungs- und Geometrie-Helfer mehrfach dupliziert (inkl. wortgleicher Kopie in next/history) | 70 | korrigiert
152 | test-obsolete | 45–126 | 10 tote Loop-Tests in `profile-repair.spec.js` laufen nie (nur „omitted“), ihr Verhalten ist in `next/history.spec.js` portiert | 90 | korrigiert
153 | test-obsolete | 44–122, 172–233 | Zehn Stress- und Scroll-Tests in profile-repair.spec.js laufen nie und nutzen fehlende JS-Globals | 98 | korrigiert
154 | test-obsolete | 44–123, 172–233 | Nie laufende Testgeneratoren in profile-repair (10 Fälle) sind tote Kopien der next/history-Fälle | 95 | bestätigt
155 | test-obsolete | 44–122 | Zehn nicht selektierte Tests in profile-repair.spec.js sind veraltet | 95 | bestätigt

### `tests/preview/profile-v2-contract.spec.js` (14)

156 | duplication | 20–80 | Drei Overview-Fälle von `profile-v2-contract.spec.js` sind in `next/profile.spec.js` portiert — aber die Portierung ist **keine** durchgängige Obermenge; die Scope-Datei läuft tro… | 70 | korrigiert
157 | duplication | 235–267 | Horizontale-Overflow-Schleife (`scrollWidth > clientWidth + 2`) fünfmal von Hand in den Profile-Specs | 90 | korrigiert
158 | duplication | 276–281 | Axe-Wrapper `withTags([...wcag2a…wcag22aa]).analyze()` in jedem Spec einzeln nachgebaut statt einmal im Fixture | 90 | korrigiert
159 | duplication | 8–14 | `openProfile()`-Familie vierfach implementiert (drei Varianten im Scope-Umfeld, eine bitgleich) | 95 | korrigiert
160 | duplication | 8–14 | Seiten-Öffner-Helfer sind in mehreren Dateien kopiert | 80 | korrigiert
161 | duplication | 237–254 | Overflow-Scan-Block in profile-v2-contract ist in next/history kopiert | 75 | neu
162 | test-redundancy | 24–287 | profile-v2-contract ist großteils durch next-Specs und Rust-SSR abgedeckt — einzigartige Assertions migrieren, Datei löschen | 70 | korrigiert
163 | test-redundancy | 231–269 | Overflow- und Axe-Gates in profile-v2-contract.spec.js in next-Specs abgedeckt | 55 | korrigiert
164 | test-redundancy | 44–64 | Fenstergrößen-Test (100 Spiele / 37 Spiele) doppelt | 80 | korrigiert
165 | test-redundancy | 24–42 | Overview-Zählungen in profile-v2-contract.spec.js sind Teilmenge von next/profile.spec.js | 65 | korrigiert
166 | test-redundancy | 154–170 | Lightbox-Test in profile-v2-contract.spec.js teilweise doppelt | 60 | bestätigt
167 | test-redundancy | 97–105 | Ein-Strang-Verhalten der Spielerleiste doppelt | 60 | korrigiert
168 | test-redundancy | 66–73 | Doppelter Skin-Hintergrund-Test in profile-v2-contract.spec.js | 75 | korrigiert
169 | test-redundancy | 174–178 | Zwei exakte Teilassertionsgruppen in der Champion-Pool-Prüfung doppelt | 85 | bestätigt
