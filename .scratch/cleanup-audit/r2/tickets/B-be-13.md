# Ticket B-be-13

## Owned paths
- `crates/companion-backend/src/season_archive.rs`
- `crates/companion-backend/src/settings.rs`
- `crates/companion-backend/src/shell_commands.rs`
- `crates/companion-backend/src/startup.rs`
- `crates/companion-backend/src/state.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-13.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-13.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (130 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/season_archive.rs` (25)

1 | duplication | 37–58 | Region → Provider-Slug ist mehrfach separat kodiert (season_archive, lolalytics, mobalytics, normalize/core, riot_api) | 70 | korrigiert
2 | duplication | 155–180 | Next-Flight-Chunk-Dekodierung doppelt implementiert (season_archive vs. opgg-Mayhem-Parser) | 60 | bestätigt
3 | duplication | 155–179 | Zwei Next.js-Flight-Decoder (`flight_stream` vs. `flight_values`) | 80 | bestätigt
4 | duplication | 37–58 | Drei Region-Tabellen für op.gg-Slugs (`opgg_region`, `region_code`, `OPGG_REGIONS`) | 75 | bestätigt
5 | duplication | 93–148 | JSON-Array-Klammer-Scanner doppelt — parse_archive dupliziert trends::json_array_at | 70 | neu
6 | duplication | 153–181 | Next.js-Flight-Stream-Dekodierung zweimal (season_archive vs. opgg-Provider) | 75 | bestätigt
7 | duplication | 293–304 | Cache-Eviction „ältesten Eintrag entfernen“ ist dreifach kopiert | 50 | bestätigt
8 | duplication | 235–250 | Single-Flight-Lock aus season_archive dupliziert source_lock der Recommendations | 85 | bestätigt
9 | duplication | 153–180 | Zwei Decoder für Next.js-Flight-Chunks (season_archive vs. opgg.rs) | 45 | korrigiert
10 | duplication | 235–249 | Weak-Lock-Coalescing (`fetch_lock`) ist eine Kopie von `source_lock` | 92 | bestätigt
11 | duplication | 293–305 | Älteste-Eintrag-Eviction bei Füllstand in drei Backend-Caches kopiert | 60 | korrigiert
12 | duplication | 155–182 | Next-Flight-Text-Extraktion zweimal implementiert (neu) | 55 | neu
13 | duplication | 232–248 | `season_archive::fetch_lock` ist eine zeilenidentische Kopie von `recommendations::resolver::source_lock` | 90 | bestätigt
14 | duplication | 153–180 | Flight-Stream-Dekodierung (`__next_f.push`) ist zweimal implementiert | 60 | neu
15 | duplication | 100–128 | Bracket-Scanner für JSON-Arrays mit String-/Escape-Behandlung ist zweimal implementiert | 55 | neu
16 | duplication | 239–248 | Keyed-Lock-Helper in season_archive.rs dupliziert source_lock | 85 | korrigiert
17 | duplication | 37–56 | Region→op.gg-Präfix-Tabelle doppelt und bereits divergiert | 60 | korrigiert
18 | duplication | 230–248 | fetch_lock dupliziert source_lock (Weak-Mutex-Helfer) | 85 | korrigiert
19 | duplication | 294–303 | Eviction des ältesten Eintrags bei Kapazitätsgrenze dreimal kopiert | 50 | bestätigt
20 | duplication | 232–250 | Weak-Reference Lock-Coalescing doppelt implementiert (season_archive vs. recommendations::resolver) | 90 | korrigiert
21 | duplication | 239–248 | Keyed-Lock-Helfer `fetch_lock` und `source_lock` sind identisch | 90 | korrigiert
22 | duplication | 260–264 | Doppelter Cache-Lookup in `season_archive::fetch` und Reset-Blöcke in `scoreboard_probe` | 80 | korrigiert
23 | duplication | 74–88 | Lose Integer-Konvertierung (i64 oder String) zweimal kopiert | 60 | neu
24 | quality | 93–131 | Handgeschriebener Klammerzähler in parse_archive statt serde_json-Streaming | 75 | korrigiert
25 | unused-export | 37 | `pub(crate)`-Items ohne Aufrufer außerhalb der eigenen Datei | 90 | bestätigt

### `crates/companion-backend/src/settings.rs` (7)

26 | dead-code | 14–20 | `OverlayPos.x_px`/`y_px` werden nie gelesen – aber persistierte JSON-Form (Naht), nur als Beobachtung tragbar | 95 | korrigiert
27 | docs | 3–5 | Kommentare beschreiben die entfernte Tauri-Shell als aktuell | 85 | korrigiert
28 | docs | 15–20 | Doku von `OverlayPos.x_px`/`y_px` ist falsch, die Felder werden geschrieben | 95 | bestätigt
29 | duplication | 54–84 | Temp-File-plus-Rename-Schreibhelfer existieren sechsmal in companion-backend (statt fünfmal) | 55 | korrigiert
30 | duplication | 120–139 | Handgerolltes Temp-Verzeichnis im `settings`-Test statt des vorhandenen `tempfile` | 85 | bestätigt
31 | duplication | 119–138 | Im Test von `settings.rs` wird das Temp-Verzeichnis von Hand gebaut, andere Backend-Tests nutzen `tempfile` | 90 | korrigiert
32 | test-redundancy | 119–138 | Handgebaute Temp-Pfade in zwei Tests, obwohl `tempfile` als Dev-Dependency da ist | 80 | bestätigt

### `crates/companion-backend/src/shell_commands.rs` (16)

33 | architecture | 1–10 | Shell-Parametrisierung (`Emit` + `config_dir`-Closure) überlebt ohne ihre zweite Shell | 90 | bestätigt
34 | architecture | 32–38 | `Emit`-Callback und `config_dir`-Closures für zwei Shells, nun ein einziger Aufrufer | 55 | korrigiert
35 | docs | 1–11 | Kommentare und ein Testname beschreiben die entfernte Tauri-Shell als laufenden Zustand | 80 | korrigiert
36 | duplication | 163–181 | Drei Loadscreen-Setter in `shell_commands.rs` sind nahezu identische Klone | 85 | korrigiert
37 | duplication | 163–245 | Drei Loadscreen-Setter in shell_commands.rs mit identischem Lock/Persistenz/Stores-Rumpf; Sichtbarkeitsregel doppelt | 80 | korrigiert
38 | duplication | 163–178 | Drei Loadscreen-Mutatoren (und der Master-Schalter) wiederholen Lock → Clone → Save → Runtime-Update → `sync_loading_settings` | 85 | korrigiert
39 | duplication | 163–180, 190–214, 222–245 | Drei Loadscreen-Setter duplizieren das Lock→Mutieren→Speichern→Store→Sync-Muster | 85 | korrigiert
40 | duplication | 163–178 | Drei Loadscreen-Setter in shell_commands.rs wiederholen denselben Lock-Persist-Store-Ablauf | 50 | bestätigt
41 | duplication | 264–288 | Reine Durchreich-Wrapper für `game_config` in `shell_commands.rs` (nur ein Aufrufer) plus veraltete Modul-Doku | 80 | korrigiert
42 | duplication | 163–178 | Drei Loadscreen-Setter wiederholen dasselbe Lock/Klonen/Speichern/Synchronisieren-Gerüst | 75 | bestätigt
43 | duplication | 163–178 | Drei Setter in shell_commands.rs wiederholen dieselbe Persistenz- und Runtime-Sequenz | 65 | korrigiert
44 | duplication | 182–185 | Loadscreen-Atomics werden verstreut nackt gelesen; die `shell_commands`-Getter duplizieren Zugriffe mit inkonsistenter Ordering | 75 | korrigiert
45 | duplication | 45–62 | Hide-Guard in Move-Mode und Preview kopiert die Logik von `AppState::overlay_visible` — mit einer Master-Aus-Abweichung | 75 | korrigiert
46 | duplication | 55–59 | Sichtbarkeits-Guards in shell_commands.rs doppeln die Regel aus `state::overlay_visible`/`hide_overlay` – aber nicht deckungsgleich | 35 | korrigiert
47 | duplication | 55–57 | Gleiche „Overlay ausblenden, wenn nichts mehr aktiv“-Bedingung zweimal kopiert | 65 | korrigiert
48 | unused-export | 32 | Tauri-Zeit-Parameter (`config_dir`-Closure) und überbreite `pub`-Sichtbarkeiten in shell_commands.rs; ungenutzter Re-Export in lib.rs | 70 | korrigiert

### `crates/companion-backend/src/startup.rs` (32)

49 | architecture | 31–132 | `Task`/`plan()`/`launch()`-Indirektion in startup.rs — eine Enum, die 1:1 auf eine gerade Sequenz abgebildet wird | 80 | korrigiert
50 | dead-code | 282–296 | `quit_sequence` hat keinen Produktaufrufer, Quit-Reihenfolge ist in der Desktop-Shell nachgebaut | 90 | korrigiert
51 | dead-code | 287–297 | `startup::quit_sequence` ohne Produktaufrufer – nur noch von eigenen Unit-Tests genutzt | 95 | korrigiert
52 | dead-code | 282–296 | `quit_sequence` hat keinen Produktaufrufer, nur Tests | 90 | bestätigt
53 | dead-code | 287–297 | `quit_sequence` ist tote Produktionsabstraktion — die echte Quit-Reihenfolge lebt in der App-Hülle | 92 | korrigiert
54 | dead-code | 282–296 | `quit_sequence` wird nur von eigenen Tests benutzt, der Produktions-Quit umgeht es | 80 | korrigiert
55 | dead-code | 287–297 | `quit_sequence` ist produktiv tot — die Desktop-Shell fährt eine eigene, abweichende Quit-Kette | 92 | korrigiert
56 | dead-code | 282–296 | `quit_sequence` ist in der Produktion nicht verdrahtet, die echte Beendigungsreihenfolge liegt in companion-app | 80 | korrigiert
57 | dead-code | 287–296 | `quit_sequence` ist produktiv unbenutzt und dupliziert die Quit-Reihenfolge der App-Shell | 90 | korrigiert
58 | dead-code | 281–296 | `startup::quit_sequence` wird nur von Tests genutzt; die Produktion fährt eine parallele QuitStep-Liste | 75 | korrigiert
59 | dead-code | 163–168 | `startup::init_storage` ist ein Einzeiler-Wrapper, den nur Integrationstests nutzen | 25 | korrigiert
60 | docs | 1–13 | Der `startup.rs`-Modulkopf beschreibt die Tauri-`setup`-Hook-Welt und „beide Shells" — es gibt nur eine Shell | 88 | neu
61 | docs | 1–3 | Doku beschreibt die entfernte Tauri-Shell als gültigen Rahmen | 85 | korrigiert
62 | duplication | 287–297 | Quit-Reihenfolge zweimal orchestriert — `startup::quit_sequence` ist produktiv tot, die App führt eine eigene Kopie aus | 85 | bestätigt
63 | duplication | 223–234 | Die Loadscreen-Flags werden in `load_settings` und in den Settern aus `OverlayPos` gesetzt — zwei Orte, zwei Ordnungen | 55 | korrigiert
64 | duplication | 354–362 | Headless-Backend-Setup im Test ist mehrfach dupliziert | 45 | korrigiert
65 | duplication | 319–325 | Terminal-Phase-Liste („PreEndOfGame \| EndOfGame \| TerminatedInError“) dreimal als Literal | 80 | neu
66 | duplication | 319–324 | Die Menge der terminalen Gameflow-Phasen ist an drei Produktionsstellen als String-Tripel kopiert (plus Testkopie) | 90 | korrigiert
67 | performance | 214–236 | Synchrone Datei-IO im Setup-Pfad, inkonsistent zur Storage-Init | 30 | bestätigt
68 | quality | 201–211 | `load_tracker_configs` ist ein Closure-Test-Seam ohne zweiten Produktnutzer | 55 | bestätigt
69 | quality | 150 | Mehrere `pub`-Funktionen/-Konstanten in `startup.rs` werden nur innerhalb der Datei (bzw. nur von In-Modul-Tests) genutzt — Sichtbarkeit einengen | 85 | korrigiert
70 | quality | 239–248 | Cache-Init verschluckt Fehler still (`let _ =`, `if let Ok`) | 70 | korrigiert
71 | quality | 150 | Intern genutzte `pub`-Items in startup.rs sind überbreit sichtbar | 60 | korrigiert
72 | quality | 241 | Verworfene Fehler beim Cache-Verzeichnis und bei der Status-Meldung | 40 | bestätigt
73 | quality | 353–388 | Wanduhr-abhängige Grenzen in den startup-Tests | 25 | bestätigt
74 | unused-export | 163–168 | `init_storage` ist ein öffentlicher Wrapper, den nur Integrationstests nutzen | 55 | korrigiert
75 | unused-export | 150 | Acht `pub`-Helfer in startup.rs sind nur dateiintern (oder testintern) genutzt — Sichtbarkeiten überzogen | 93 | korrigiert
76 | unused-export | 150 | Überweite `pub`-API in `startup`, `shell_commands`, `settings` und `lock_ext` – nur dateiintern, über `inproc.rs` oder gar nicht extern genutzt | 90 | korrigiert
77 | unused-export | 166–168 | `startup::init_storage` ist `pub` ohne Produktaufrufer – nur Integrationstests (Contract-Fixture) | 85 | korrigiert
78 | unused-export | 150 | Pub-Items, die nur in der eigenen Datei genutzt werden (Sichtbarkeit zu weit) — mit Korrektur zu lock_ext | 85 | korrigiert
79 | unused-export | 150 | Mehrere `pub`-Helfer in `startup.rs`/`shell_commands.rs` haben keinen externen Produktaufrufer | 95 | korrigiert
80 | unused-export | 150 | Startup-interne Schritte sind unnötig `pub` — Sichtbarkeit bis auf Crate-Ebene zu weit | 96 | korrigiert

### `crates/companion-backend/src/state.rs` (50)

81 | architecture | 288–291 | Gameflow-Phase wird dreifach gespeichert; die Speicher driften | 45 | korrigiert
82 | architecture | 190–192 | `LoadingState.active` ist aus `lifecycle` ableitbar, wird aber mehrfach separat geschrieben | 40 | korrigiert
83 | architecture | 228 | gameflow-Phase ist doppelt gespeichert (AppState.gameflow_phase und QueueModeState.phase) | 35 | korrigiert
84 | architecture | 233 | Gleichnamiger AppState in companion-app | 30 | korrigiert
85 | dead-code | 177 | Write-only Felder `game_started` und `start_cause` (nie produktiv gelesen) | 95 | korrigiert
86 | dead-code | 250 | `AppState.game_started` wird nur geschrieben, nie produktiv gelesen | 80 | neu
87 | dead-code | 177 | `LoadingState.start_cause` wird gesetzt, aber nie gelesen | 95 | korrigiert
88 | dead-code | 177 | `LoadingState.start_cause` wird nur geschrieben | 90 | bestätigt
89 | dead-code | 177 | `LoadingState.start_cause` wird nur geschrieben | 80 | korrigiert
90 | dead-code | 177 | `LoadingState.start_cause` wird nur geschrieben | 70 | bestätigt
91 | dead-code | 32 | `OverlayControl` in state.rs trägt ein ungenutztes `Deserialize`-Derive | 65 | neu
92 | docs | 1–22 | Veraltete Modul-Doku in `state.rs` (Tauri-Ära, falsche Codeverweise) | 95 | korrigiert
93 | docs | 257–260 | Historische Kommentare ohne Erklärwert (eingeschränkt) | 40 | korrigiert
94 | docs | 1–25 | Der `state.rs`-Modulkopf beschreibt eine abgeschaffte Welt (Tauri-`manage()`, `app.emit`) und veraltete statics | 90 | korrigiert
95 | docs | 16–21 | Modul-Doku nennt falsche Orte der `CLIENT`-OnceLocks | 90 | bestätigt
96 | docs | 20–22 | Doc-Kommentar nennt falsche Module für die `OnceLock<reqwest::Client>`-Pools | 95 | bestätigt
97 | docs | 20–22 | Header-Liste der OnceLock-Client-Singletons ist veraltet | 85 | bestätigt
98 | docs | 231–232 | Doc behauptet Registrierung per .manage(), das es im Code nicht gibt | 80 | bestätigt
99 | docs | 15–22 | Modul-Doku von state.rs nennt veraltete Statics und Orte | 85 | bestätigt
100 | duplication | 101–135 | `LoadingLifecycle`/`LoadingPresentation`/`LoadingReason` sind wortgleich in Backend und IPC definiert | 95 | korrigiert
101 | duplication | 99–134 | Loading-Enums in state.rs duplizieren companion-ipc | 85 | bestätigt
102 | duplication | 98–134 | Die drei Loading-Enums in state.rs spiegeln companion-ipc 1:1 | 55 | korrigiert
103 | duplication | 32–36 | IPC-Spiegeltypen im Backend — duplizierte Enum-Definitionen (Deserialize-Seite ist **nicht** ungenutzt) | 70 | korrigiert
104 | duplication | 95–134 | Drei Loading-Enums sind doppelt definiert (state.rs und companion-ipc) | 90 | korrigiert
105 | duplication | 101–136 | Loading-Enums (`LoadingLifecycle/-Presentation/-Reason`) doppelt in backend-state und companion-ipc definiert | 85 | korrigiert
106 | duplication | 98–135 | Drei Loading-Enums sind zweifach definiert — state.rs (Serialize-only) und companion-ipc (die Draht-Wahrheit) | 85 | korrigiert
107 | duplication | 99–135 | Loading-Enums in companion-ipc und companion-backend identisch definiert | 55 | bestätigt
108 | duplication | 33–46 | `(enabled, revision)` des Master-Schalters ist dreifach modelliert: Backend-Struct, IPC-Payload und Core-Snapshot | 85 | korrigiert
109 | duplication | 33–48 | `OverlayControl` in `state.rs` ist eine exakte Kopie von `OverlayControlPayload` in companion-ipc | 85 | bestätigt
110 | duplication | 168–210 | `LoadingState.active` ist ein manuell synchron gehaltener, aus `lifecycle` ableitbarer Bool | 65 | korrigiert
111 | duplication | 30–45 | OverlayControl in state.rs spiegelt OverlayControlPayload | 75 | bestätigt
112 | duplication | 197–198 | LCU-Credentials in LoadingState parallel zu current_lcu | 45 | korrigiert
113 | duplication | 33–46 | OverlayControl in backend state.rs parallel zum ipc-Payload definiert | 65 | neu
114 | duplication | 243 | Zwei Spiegel desselben Gameflow-Zustands (`runtime.gameflow` vs. `gameflow_phase`) – plus dritte Spur `queue_mode.phase` aus Lauf 1 übersehen | 65 | korrigiert
115 | duplication | 31–47 | `OverlayControl` (state.rs) und `OverlayControlPayload` (companion-ipc) sind feldgleiche Zwillings-Typen | 82 | korrigiert
116 | duplication | 50–53 | LCU-Credentials doppelt modelliert – `Lcu{port,token}` und `LoadingState{lcu_port,lcu_token}` mit wiederholtem paarweisen Vergleich/Zuweisung | 70 | bestätigt
117 | duplication | 190–192 | LoadingState.active ist ein gespeichertes Duplikat von lifecycle | 60 | korrigiert
118 | duplication | 384–397 | `set_overlay_move` und `set_overlay_preview` sind identische Gated-Store-Muster | 80 | korrigiert
119 | duplication | 190–192 | `LoadingState.active` ist eine zweite, driften könnende Quelle zur `lifecycle` (Invarianten-Dublette) | 65 | korrigiert
120 | duplication | 400–410 | Sichtbarkeits-Gate doppelt implementiert – `AppState::overlay_visible` und `visibility_reason` in overlay_window | 65 | korrigiert
121 | duplication | 55–72 | Einmal-Flags als AtomicBool statt OnceLatch | 40 | korrigiert
122 | duplication | 190–192 | LoadingState.active ist aus lifecycle ableitbar | 45 | neu
123 | duplication | 197–198 | LCU-Credentials doppelt in LoadingState und current_lcu, Transport-Zuweisung wiederholt | 45 | korrigiert
124 | duplication | 384–396 | set_overlay_move und set_overlay_preview haben identische Struktur | 50 | korrigiert
125 | duplication | 256 | Generationszähler-Idiom `fetch_add(1)+1` an 7 Stellen ohne Helfer in state.rs; drei atomare Zähler werden nackt exponiert | 60 | korrigiert
126 | duplication | 59–73 | `OnceLatch` (state.rs) wird nur für den Fullscreen-Hint genutzt; das identische `swap(true)`-Idiom steht roh an 5 weiteren Stellen | 55 | korrigiert
127 | quality | 190–192 | `LoadingState.active` ist ein abgeleiteter Zustand, der mit `lifecycle` doppelt geführt wird | 82 | korrigiert
128 | quality | 384–396 | set_overlay_move und set_overlay_preview mit gleichem Muster | 35 | bestätigt
129 | quality | 363–408 | Overlay-Sichtbarkeitsprüfungen laden den Control-Lock bei jedem Aufruf – Lauf-1-Nichtbefund korrigiert | 35 | neu
130 | unused-export | 50 | Zu weite Sichtbarkeit — `pub` bis Crate-Rand, wo `pub(crate)` genügt (nur für einen Teil der Items tragfähig) | 75 | korrigiert
