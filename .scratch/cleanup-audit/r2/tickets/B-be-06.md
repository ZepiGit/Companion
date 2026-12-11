# Ticket B-be-06

## Owned paths
- `crates/companion-backend/src/jungle_tracker.rs`
- `crates/companion-backend/src/jungle_vision.rs`
- `crates/companion-backend/src/lib.rs`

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

## Output (both files are mandatory; write them with the write tool; they are outside "Owned paths" on purpose)
1. `.scratch/cleanup-audit/r2/verdicts/B-be-06.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-06.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (150 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/jungle_tracker.rs` (95)

1 | architecture | 1588–1956 | observe_loop ist 369 Zeilen lang, die Tick-Closure ~189 Zeilen | 70 | korrigiert
2 | architecture | 1479–1507, 518–585, 1864–1901 | Capture-Start und Vordergrund-/Geometrie-Revalidierung in drei Beobachtern | 55 | korrigiert
3 | architecture | 258–287 | Live und CalibrationContext teilen Felder und Übergangslogik | 30 | korrigiert
4 | architecture | 1008–1345 | Asset-Laden lebt in der Zustandsdatei | 45 | bestätigt
5 | backend | 253–257, 843–847 | `Identity.name` und `Identity.asset` sind immer derselbe String | 85 | bestätigt
6 | backend | 394–421 | `load_config` hält den Tracker-Mutex über SQLite-Lesezugriff und JSON-Parse | 80 | korrigiert
7 | dead-code | 711–717 | Toter Store von `snapshot.game_time` in `on_live` | 95 | korrigiert
8 | duplication | 769–910 | `prepare_live` und `prepare_calibration` parsen denselben HUD-Kontext zweimal | 85 | bestätigt
9 | duplication | 769–910, 911–967 | `prepare_live` und `prepare_calibration` validieren dieselben Felder zweimal — gemeinsamer Parse-Kern fehlt | 80 | bestätigt
10 | duplication | 769–909, 911–967 | HUD-Geometrie und Layout-Key doppelt in prepare_live und prepare_calibration | 85 | korrigiert
11 | duplication | 1164–1225 | Item-Goldpreise werden separat aus item.json geladen statt über static_data/ItemDb | 45 | korrigiert
12 | duplication | 769–910 | Live- und Kalibrierungsvalidierung in prepare_live und prepare_calibration doppelt | 85 | korrigiert
13 | duplication | 769–967 | `prepare_live` und `prepare_calibration` parsen denselben Live-Kontext zweimal | 75 | korrigiert
14 | duplication | 769–909 | `prepare_live` und `prepare_calibration` parsen dieselben Rift-Felder zweimal pro Tick | 78 | korrigiert
15 | duplication | 1164–1201, 1269–1312 | Atomares Cache-Schreiben (SHA-Digest + Temp + Rename) doppelt | 85 | bestätigt
16 | duplication | 769–966 | prepare_live und prepare_calibration parsen HUD-Geometrie doppelt | 75 | bestätigt
17 | duplication | 769–910 | `prepare_live` und `prepare_calibration` duplizieren die komplette Kontext-Vorverarbeitung | 70 | neu
18 | duplication | 1164–1199 | Cache-Schreibpfad (Digest, Temp-Datei, Rename) zweimal kopiert | 85 | bestätigt
19 | duplication | 375–391 | read_value und unix_ms wortgleich zu relic_tracker, native_overlay_bridge und jungle_route kopiert | 90 | korrigiert
20 | duplication | 1030–1068 | Data-Dragon-Versionsauflösung und Patch-Präfix dreifach implementiert | 65 | korrigiert
21 | duplication | 1164–1200 | Cache-Datei-Schreiben in `fetch_item_prices` und `fetch_optional_png` doppelt (zwei SERIAL-Zähler) | 85 | korrigiert
22 | duplication | 1187–1199 | Atomares Schreiben mit Prozess-/Zähler-Tempname zweimal kopiert statt image_cache::store | 75 | korrigiert
23 | duplication | 1164–1201 | Cache-Schreib- und Lesemuster für Preise und PNGs doppelt implementiert | 80 | korrigiert
24 | duplication | 474–493, 1536–1551, 1957–1965 | Frische-Prädikate current / current_without_lock / calibration_current überlappen | 75 | korrigiert
25 | duplication | 1613–1673, 1906–1948 | Reset-Blöcke in observe_loop (inaktiv / Generationswechsel / paused / Fehler) mehrfach kopiert | 70 | neu
26 | duplication | 968–992 | `parse_rect`/`valid_minimap` sind dritte Implementierung des HUD-Rect-Themas | 65 | korrigiert
27 | duplication | 474–492 | Frische-Prüfung der Live-Bindung dreimal codiert (`current`, `current_without_lock`, `calibration_current`) | 80 | korrigiert
28 | duplication | 873–877 | `jungle_tracker` baut den Layout-Key zweimal selbst und parst Kalibrierungs-Rects parallel zu Core | 70 | korrigiert
29 | duplication | 872–877 | Layout-Schlüssel wird im Tracker selbst gebaut statt companion-core zu nutzen | 55 | korrigiert
30 | duplication | 1256–1343 | Jungle-Icon-Abruf reimplementiert optionalen Fetch und Bildcache teilweise | 40 | korrigiert
31 | duplication | 1188–1200, 1299–1310 | Atomares Cache-Schreiben (tmp + SERIAL + rename) zweimal identisch | 85 | korrigiert
32 | duplication | 381–392 | `read_value` identisch in jungle- und relic-Tracker; dieselbe SELECT-Abfrage in weiteren Dateien | 90 | korrigiert
33 | duplication | 409–414 | Status-Mapper `if enabled { "waiting_game" } else { "disabled" }` viermal in derselben Datei | 90 | korrigiert
34 | duplication | 1202–1225 | Item-Preisliste (`parse_item_prices`) parallel zum `ItemDb` aus `companion-core` | 65 | bestätigt
35 | duplication | 381–393 | read_value ist eine exakte Kopie von relic_tracker; ähnliches Lesen an weiteren Stellen | 70 | korrigiert
36 | duplication | 1042–1071 | Data-Dragon-Versionsauswahl handgestrickt statt geteilter Manifest-/Patch-Logik | 70 | korrigiert
37 | duplication | 1345–1360 | spawn_observer-Boilerplate in allen drei Beobachtern kopiert | 65 | bestätigt
38 | duplication | 115–126 | `CaptureLifecycle::observe_frame` ist ein Klon von `augment_overlay::FrameWatchdog` | 70 | korrigiert
39 | duplication | 1623–1645 | Reset-Sequenzen in der Observer-Schleife an vier Stellen handwiederholt | 60 | korrigiert
40 | duplication | 381–392 | `read_value` identisch in jungle_tracker und relic_tracker | 90 | bestätigt
41 | duplication | 1186–1200, 1297–1310 | Atomares Cache-Schreiben (Temp-Datei + Rename) dreifach kopiert, je mit eigenem `SERIAL`-Zähler | 85 | korrigiert
42 | duplication | 381–392 | read_value für app_state ist in relic_tracker.rs byte-gleich | 90 | korrigiert
43 | duplication | 1627–1640 | Zustands-Reset der Aufnahme mehrfach ausgeschrieben | 80 | korrigiert
44 | duplication | 381–391 | `read_value` ist eine wortgleiche Kopie aus `relic_tracker.rs` | 92 | bestätigt
45 | duplication | 381–391 | `read_value` ist ein bytegleicher Klon in `relic_tracker` | 90 | bestätigt
46 | duplication | 381–392, 877–890 | Kalibrierungs-DB-Lesepfad läuft pro Live-Poll — `read_value` dupliziert und SQLite-Abfrage bei jeder `on_live`-Auswertung | 85 | bestätigt
47 | duplication | 409–413, 445–449, 600–604, 613–618 | Idle-Status „waiting_game/disabled“ vierfach berechnet | 95 | bestätigt
48 | duplication | 1796–1804 | Sighting-Gültigkeitsprüfung doppelt, Schwelle 0,35 an drei Stellen | 55 | bestätigt
49 | duplication | 409–412 | Vierfach identische Status-Berechnung "waiting_game"/"disabled" | 90 | bestätigt
50 | duplication | 115–125 | Frame-Watchdog-Logik doppelt in jungle (`CaptureLifecycle::observe_frame`) und augment (`FrameWatchdog`) | 55 | neu
51 | duplication | 1345–1359 | `spawn_observer` (Spawn-once-Guard) in `relic_tracker` nahezu identisch | 75 | korrigiert
52 | duplication | 410–418 | Status-Ternär `waiting_game`/`disabled` viermal in derselben Datei | 90 | bestätigt
53 | duplication | 1042–1069 | versions.json wird an vier Stellen abgerufen, ohne gemeinsamen Cache | 60 | korrigiert
54 | duplication | 854 | Mindest-Clientgröße und Minimap-Bereich als Literale in mehreren Dateien | 65 | korrigiert
55 | duplication | 1536–1551 | current() wiederholt die Prüfung von current_without_lock() | 80 | bestätigt
56 | duplication | 375–380 | `unix_ms()` in jungle_tracker und native_overlay_bridge semantisch identisch | 70 | korrigiert
57 | duplication | 869–878 | Layout-Key und Storage-Key `minimapCalibration_v1` ohne gemeinsame Konstante/Formatfunktion | 80 | korrigiert
58 | duplication | 1170–1174 | SHA-256-Digest der Asset-Cache-Namen zweimal identisch gebildet | 85 | neu
59 | duplication | 488–490 | Frischeprüfung für Live-Daten mehrfach ausgeschrieben | 65 | korrigiert
60 | duplication | 1536–1552, 1957–1963 | `current()` dupliziert die TTL-/Aktiv-Prüfung von `current_without_lock()` | 75 | neu
61 | duplication | 375–380 | `unix_ms()` vierfach implementiert (drei Null-/Saturation-Varianten, eine `Option`-Variante) | 85 | bestätigt
62 | duplication | 375–379 | `unix_ms()` mehrfach definiert | 85 | korrigiert
63 | duplication | 375–379 | unix_ms wird im Backend an über 20 Stellen einzeln formuliert | 65 | korrigiert
64 | duplication | 1345–1358 | `spawn_observer`-Muster (AtomicBool-Guard + Thread-Spawn + Flag-Reset) in jungle und relic gleich aufgebaut | 50 | korrigiert
65 | duplication | 968–991 | Zahl-Lesehelfer (`finite`/`number`) in drei Dateien; Rect-Regeln bewusst verschieden | 30 | korrigiert
66 | duplication | 800–806 | Teamseiten-Strings statt jungle_map::Side — nur teilweise gleichwertig | 35 | korrigiert
67 | duplication | 253–257 | Identity.name und Identity.asset sind immer identisch | 85 | bestätigt
68 | duplication | 1536–1551 | Frische-Prüfung in `current()` teilweise identisch mit `current_without_lock` — aber mit zusätzlichem Revisions-Gate | 60 | korrigiert
69 | duplication | 1054 | Patch-Präfix-Ausdruck identisch zu static_data `patch_of` | 75 | korrigiert
70 | duplication | 1797–1798 | Konfidenzschwelle 0.35 als Literal dreimal, Tracker-Prüfung delegierbar | 50 | korrigiert
71 | duplication | 169 | Gültigkeitsbereich lostAfterSeconds im Backend neu getippt | 75 | korrigiert
72 | duplication | 1796–1798 | Zweite Konfidenzschwelle 0.35 wiederholt die Vision-Schwelle | 45 | korrigiert
73 | performance | 1736 | find_game() läuft in jedem Aufnahme-Tick | 35 | korrigiert
74 | performance | 878–879 | Minimap-Kalibrierung wird bei jedem Live-Poll aus SQLite gelesen und geparst | 25 | korrigiert
75 | quality | 1629–1652, 1679–1689, 1828–1844, 1917–1… | Der identische Pipeline-Reset steht viermal in `observe_loop` | 75 | korrigiert
76 | quality | 1509–1532, 405–412, 443–450, 598–604, 6… | Sammel-Kleinkram — toter `clear`-Parameter, vierfache Statusableitung, doppelte Retry-Dauer | 85 | bestätigt
77 | quality | 488–490 | Frischeprüfung (LIVE_TTL/CLOCK_TTL/tracker_active) mehrfach gestreut | 70 | korrigiert
78 | quality | 1509–1533 | Parameter `clear` von set_status ist konstant true | 90 | bestätigt
79 | quality | 409–413 | Leerlauf-Status `if enabled { "waiting_game" } else { "disabled" }` viermal inline | 85 | korrigiert
80 | quality | 1345 | Übergroßes `pub` bei `spawn_observer` und redundantes Identity-Feldpaar | 60 | korrigiert
81 | quality | 715–717 | Redundante Zustandsschreibungen und Felder | 65 | korrigiert
82 | quality | 1256–1264 | fetch_png ist ein Wrapper mit einem einzigen Aufrufer | 75 | bestätigt
83 | quality | 175 | Wiederholte Literale für Map-ID, Mindestgröße, Byte-Limits und Fehlertext | 50 | korrigiert
84 | quality | 1008–1011 | AssetSet.detector ist eine Option nur für einmaliges take() | 60 | korrigiert
85 | quality | 417, 462–464, 628, 671, 766, 1534, 1560… | Neun stille `let _ = publish_sync(...)` — Publish-Fehler nur an einer Stelle geloggt | 75 | bestätigt
86 | quality | 1030–1343, 1239–1254, 1202–1225 | Reine Parser ohne einen einzigen Test — Asset-Download bleibt komplett unabgedeckt | 90 | korrigiert
87 | quality | 1637, 1833, 1922, 1944 | Vierfaches stilles `let _ = estimator.clear();` — Rückgabewert (letzter ProbabilityFrame) wird verworfen | 70 | neu
88 | quality | 417 | Publish-Fehler werden an acht Stellen still verworfen | 50 | korrigiert
89 | quality | 53–113 | CaptureLifecycle::step mit zwei Bool-Parametern und mehreren Aufrufevarianten | 30 | bestätigt
90 | test-redundancy | 2370–2404 | Redundante Teilabdeckung im Backoff-Test | 35 | korrigiert
91 | unused-export | 1345 | Modul und Items unnötig `pub` exportiert (`spawn_observer` u. a.) | 70 | korrigiert
92 | unused-export | 1345–1357 | pub fn spawn_observer wird nur in der eigenen Datei genutzt | 90 | bestätigt
93 | unused-export | 148 | Gesamte pub-Oberfläche wird nur crate-intern genutzt | 55 | neu
94 | unused-export | 148, 187, 193, 206, 219, 296, 469, 1345 | Gesamte `pub`-Oberfläche ist nur crate-intern genutzt — Sichtbarkeiten lassen sich ohne Konsumentenverlust verengen | 80 | korrigiert
95 | unused-export | 1345 | spawn_observer ist pub, wird aber nur dateiintern aufgerufen | 85 | neu

### `crates/companion-backend/src/jungle_vision.rs` (32)

96 | architecture | 30 | Sichtbarkeit `pub` bei drei Konstanten, die nur in dieser Datei gebraucht werden | 90 | bestätigt
97 | backend | 302–304 | PNG-Bytes werden je Referenz zweimal vollständig dekodiert (Validierung, dann Aufbau) | 28 | korrigiert
98 | dead-code | 445–455, 690–692 | Ungenutzte Accessoren an Template und Detector | 95 | bestätigt
99 | dead-code | 445–455, 690–692 | Nicht genutzte und nur testseitig genutzte pub-Accessoren | 90 | korrigiert
100 | dead-code | 445–451, 690–692 | Drei ungenutzte Accessoren (`Template::name`, `Template::icon_size`, `Detector::icon_size`) | 94 | bestätigt
101 | dead-code | 445–451 | Drei öffentliche Accessoren ohne Aufrufer (`Template::name`, `Template::icon_size`, `Detector::icon_size`) | 85 | bestätigt
102 | dead-code | 453–455 | Nur-Test-Accessor `Template::variant_count` (Test kann das private Feld direkt lesen) | 80 | bestätigt
103 | dead-code | 453–455 | `Template::variant_count` nur von einem Test benutzt, liegt in Produktionscode | 85 | korrigiert
104 | duplication | 308–377 | PNG-Decoder in companion-backend und companion-overlay doppelt implementiert | 50 | korrigiert
105 | duplication | 77–84 | Zwei strukturell identische Sighting-Typen (jungle_vision vs. jungle_estimator) mit manueller Feldkopie im Aufrufer | 90 | korrigiert
106 | duplication | 308–384 | Parallele PNG-Dekodierung in Backend und Overlay mit abweichender Semantik | 60 | korrigiert
107 | duplication | 78–85 | Sighting-Struct doppelt definiert, Feld-für-Feld-Kopie im Tracker | 85 | korrigiert
108 | duplication | 77–86 | Doppelte `Sighting`-Struktur (Vision vs. Estimator) mit Hand-Kopie im Tracker | 75 | korrigiert
109 | duplication | 77–84 | Doppelter Sighting-Typ mit Feld-für-Feld-Kopie im Tracker | 88 | korrigiert
110 | duplication | 78–85 | Zwei `Sighting`-Strukturen plus Feld-für-Feld-Kopie im Tracker | 82 | bestätigt
111 | duplication | 308–378 | PNG-Dekodierung zweimal implementiert (jungle_vision::decode_png vs. companion-overlay::icons::decode_png) | 40 | korrigiert
112 | duplication | 77–85 | Doppelte `Sighting`-Struktur (`jungle_vision` vs. `jungle_estimator`) | 88 | bestätigt
113 | duplication | 457–477 | Drei `round2` mit verschiedener Rundungssemantik — Vereinheitlichung nur mit expliziten Varianten | 97 | korrigiert
114 | duplication | 70 | Confidence-Schwelle 0,35 dreifach als Konstanten/Literal gepflegt | 50 | neu
115 | duplication | 70 | Schwellwert 0.35 in `jungle_tracker.rs` hart dupliziert statt `MIN_CLASSIFICATION_CONFIDENCE` zu nutzen | 90 | korrigiert
116 | quality | 867–925, 1037 | Per-Frame-Allokationen in `annulus_centers` (und `score_and_assign`) | 70 | korrigiert
117 | quality | 749–927 | `annulus_centers` ist eine ~180-zeilige Monolith-Funktion mit fünf Phasen | 80 | korrigiert
118 | quality | 749–926 | `annulus_centers` ist 178 Zeilen lang und vermischt vier Stufen | 63 | bestätigt
119 | quality | 1300–1310 | Test ohne Assertion auf das Rückgabewert von `score_and_assign` (Odd-Edge-Test) | 58 | korrigiert
120 | quality | 438–443 | Erfolgreicher Mehrvarianten-Pfad (`add_variant_png` + Best-Variant-Auswahl) ohne jeden Test | 85 | neu
121 | test-redundancy | 1405–1602 | Test-Oracle dupliziert die Produktionslogik (eingefrorene Referenzimplementierung) | 25 | korrigiert
122 | unused-export | 445–455, 690–692, 30–33 | Ungenutzte pub-Accessoren und überöffentlichte Konstanten in `jungle_vision` | 88 | bestätigt
123 | unused-export | 30–33, 445–455, 690–692 | Vier ungenutzte pub-Getter und drei pub-Konstanten in jungle_vision (nur interne/testseitige Nutzung) | 80 | korrigiert
124 | unused-export | 30–33, 445–455, 690–692 | Ungenutzte `pub`-Getter und überbreite `pub`-Konstanten in `jungle_vision` | 92 | bestätigt
125 | unused-export | 30–33, 445–455, 690–692 | Ungenutzte pub-Getter und zu weite pub-Konstanten | 95 | bestätigt
126 | unused-export | 30 | Überflüssige `pub`-Sichtbarkeit für drei Konstanten, nur in der eigenen Datei genutzt | 70 | bestätigt
127 | unused-export | 30–33 | pub-Konstanten nur innerhalb der Datei genutzt | 85 | bestätigt

### `crates/companion-backend/src/lib.rs` (23)

128 | architecture | 64 | `pub mod lolalytics_direct` ohne Konsumenten außerhalb des Crates (Beobachtung) | 90 | korrigiert
129 | architecture | 20–90 | `pub`-Sichtbarkeit für crate-interne Module ohne externen Aufrufer | 85 | korrigiert
130 | architecture | 20–90 | 39 `pub mod` in lib.rs ohne Nutzung außerhalb des Crates (Sammel-Finding, korrigierte Zählung) | 75 | korrigiert
131 | architecture | 89–90 | `pub mod updates` und `pub mod url` in `lib.rs` sind ohne externen Consumer — Sichtbarkeit weiter als nötig | 90 | bestätigt
132 | docs | 1–7 | Veraltete Modul-Doku am Crate-Root („does not need Tauri“, Tauri-Wachstum) | 75 | korrigiert
133 | docs | 1 | Veralteter Tauri-Bezug im Modul-Doc-Kommentar (lib.rs:1) | 75 | neu
134 | docs | 1–5, 11–16 | Veraltete Tauri- und „shell“-Verweise im Crate-Dokument und bei `LOG_DIRECTIVE` | 80 | korrigiert
135 | duplication | 92 | Re-Export `pub use inproc::InProcBackend` ohne jeden Konsumenten – zweiter Erreichbarkeitspfad für dieselbe Type | 95 | bestätigt
136 | quality | 62, 90 | Zwei Importpfade für `url_encode` (Modul `local_http` und Modul `url`), `pub mod url` unnötig breit | 75 | korrigiert
137 | quality | 53–57 | Modulweites `allow(dead_code)` für Nicht-Windows verdeckt ungenutzten Code | 35 | korrigiert
138 | unused-export | 91–92 | Ungenutzter Root-Re-Export `InProcBackend` | 95 | bestätigt
139 | unused-export | 92 | Root-Re-Export `InProcBackend` ohne Produktaufrufer | 95 | bestätigt
140 | unused-export | 92 | Root-Re-Export `InProcBackend` ohne Nutzer | 90 | bestätigt
141 | unused-export | 92 | Root-Re-Export `pub use inproc::InProcBackend;` ohne Rust-Konsumenten | 95 | bestätigt
142 | unused-export | 92 | Ungenutzter Root-Re-Export `InProcBackend` | 95 | bestätigt
143 | unused-export | 19–92 | `lib.rs` exportiert das halbe Backend flächig `pub` und einen ungenutzten Re-Export | 75 | korrigiert
144 | unused-export | 26 | Modul `augment_selection` als `pub mod` ohne externe Konsumenten – Sichtbarkeiten durchgehend zu weit | 85 | bestätigt
145 | unused-export | 30 | `pub mod` nur für Integrationstests nötig – Sichtbarkeit könnte test-only werden | 70 | korrigiert
146 | unused-export | 19–90 | 39 `pub mod` ohne externen Konsumenten – Sichtbarkeit dupliziert die interne Nutzung (sichere Teilmenge: 29 Module) | 70 | korrigiert
147 | unused-export | 89–90 | `pub mod updates` / `pub mod url` exponieren Backend-Interna nach außen, genutzt wird nur crate-intern | 85 | korrigiert
148 | unused-export | 48 | `pub mod jungle_objectives` ohne externen Konsumenten – Sichtbarkeit unnötig breit | 90 | korrigiert
149 | unused-export | 20–39 | Sammel-Finding – ~24 weitere `pub mod` ohne externen benannten Konsumenten überbreit publiziert | 60 | neu
150 | unused-export | 89–90 | pub mod url/updates ohne externen Konsumenten | 70 | neu
