# Ticket B-be-07

## Owned paths
- `crates/companion-backend/src/loadscreen_manager.rs`
- `crates/companion-backend/src/local_http.rs`
- `crates/companion-backend/src/lock_ext.rs`
- `crates/companion-backend/src/lolalytics_direct.rs`
- `crates/companion-backend/src/match_history.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-07.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-07.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (182 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/loadscreen_manager.rs` (62)

1 | backend | 1089 | `prevTier` wird im Loadscreen-Pfad nie produziert, obwohl Wire-Typ und Fixtures das Feld führen | 90 | korrigiert
2 | dead-code | 1048–1053 | Der `botDifficulty`-Zweig in `stream_player_stats` ist für Roster-Zeilen unerreichbar | 95 | korrigiert
3 | dead-code | 219 | Feld `start_cause` wird geschrieben, aber nie gelesen, nicht serialisiert und nicht im Wire-Typ | 95 | korrigiert
4 | duplication | 1031–1198 | Spieler-Stats-Fetch des Loadscreens reimplementiert profile_parser/game_watcher-Logik | 70 | korrigiert
5 | duplication | 1083–1158 | Ranked-/Mastery-Parsing im Loading-Flow dupliziert `profile_parser` | 75 | korrigiert
6 | duplication | 1161–1195 | Recent-Results-Schleife dupliziert Participant-Lookup/Sortieren (bereits als Helfer vorhanden) | 85 | korrigiert
7 | duplication | 1112–1126 | Mastery-Endpunkt mit Fallback dreifach vorhanden (Loadscreen + 2× game_watcher) | 85 | korrigiert
8 | duplication | 1001–1017, 1031–1050, 1232–1244 | Test-Seam `stream_player_stats`/`run_player_jobs` nur für Tests generalisiert | 65 | bestätigt
9 | duplication | 1171–1184 | Teilnehmer-Lookup für recentResults – vierfache Implementierung | 85 | korrigiert
10 | duplication | 76–80, 528–548, 962–971 | Ticket-Aktiv-/Generation-Prüfungen ohne gemeinsamen Helfer wiederholt | 80 | korrigiert
11 | duplication | 38–44 | Gameflow-Phasenklassifikation mehrfach von Hand gematcht | 80 | korrigiert
12 | duplication | 38–46 | Gameflow-Phasen-Klassifikation in sechs Modulen verstreut | 45 | bestätigt
13 | duplication | 259–265, 820–830 | `own`-Puuid per `localPlayerCellId` zweimal bytegleich aus dem Draft gelesen | 85 | korrigiert
14 | duplication | 258–267 | Eigener Spieler im Draft wird dreimal gesucht (zweimal in dieser Datei) | 80 | bestätigt
15 | duplication | 48–51 | Eligibility-/Guard-Prüfungen inline wiederholt (inkl. queue_generation-Ladungen) | 75 | bestätigt
16 | duplication | 1083–1102 | Ranked-queueMap-Mapping parallel zu profile_parser | 50 | korrigiert
17 | duplication | 594–599 | Game-ID- und Map-ID-Extraktion aus der Session doppelt | 90 | bestätigt
18 | duplication | 76–81 | Ticket-/Currency-Prädikat mehrfach von Hand geprüft statt Helfer zu nutzen | 85 | bestätigt
19 | duplication | 594–599 | Game-ID- und Map-ID-Extraktion identisch in lcu_client | 80 | bestätigt
20 | duplication | 1111–1126 | Mastery-Fallback-Kette in drei Dateien identisch | 65 | korrigiert
21 | duplication | 1165–1187 | Teilnehmersuche in Match-Historie viermal kopiert – Helfer existiert bereits | 75 | korrigiert
22 | duplication | 349–351, 421–423, 444–446, 477–479 | LCU-Rebind-Tripel (`lcu_port`/`lcu_token`/`connection_revision`) viermal handgeschrieben | 75 | neu
23 | duplication | 258–266 | Eigen-PUUID aus Draft-Zelle zweimal identisch aufgelöst | 90 | bestätigt
24 | duplication | 82–88 | Wiederholte LoadingScreen-Publikation als Boilerplate | 70 | bestätigt
25 | duplication | 528–534 | Doppelte Prädikatsprüfung in `current()` und `request_context()` | 85 | bestätigt
26 | duplication | 1606–1607 | Live-only- und Native-Prädikate inline, obwohl ein Helfer existiert | 85 | korrigiert
27 | duplication | 259–266 | Lokaler Spieler aus `myTeam` per `cellId` an zwei Stellen dupliziert | 80 | korrigiert
28 | duplication | 84–87 | Pulse- und Emit-Muster `publish_sync(EventName::LoadingScreen, ...)` viermal kopiert | 85 | bestätigt
29 | duplication | 38–46 | Endphasen-Klassifikation dreimal als String-Match | 85 | bestätigt
30 | duplication | 1606–1607 | Overlay-/LiveOnly-Gate-Prädikate in drei Varianten wiederholt | 70 | neu
31 | duplication | 125–143 | Endzustands-Block in `terminal` und `apply_loading_start` doppelt | 65 | neu
32 | duplication | 1070–1076 | Name#Tag-Formatierung weicht von `profile_display_name` und profile_parser ab | 65 | korrigiert
33 | duplication | 1414–1421 | app_state-Lesen per SQL an mindestens zehn Stellen, kein gemeinsamer Helper | 60 | bestätigt
34 | duplication | 1606–1607 | Live-Only-Eignungsausdruck dreifach inline statt benannter Helfer | 80 | bestätigt
35 | duplication | 1382–1385 | Calibration-`enabled`-Parsing doppelt zu companion-core | 80 | bestätigt
36 | duplication | 611 | Bot-Erkennung dreifach mit zwei Regeln | 55 | bestätigt
37 | duplication | 1606–1607 | Gate-Prädikat „nativ aktiv und nicht live-only" dreifach ausgeschrieben | 85 | bestätigt
38 | duplication | 1382–1385 | `calibration_value` parst `loadingCalibration_v1` ein zweites Mal | 90 | bestätigt
39 | duplication | 594–599 | `positive_game_id` dupliziert die gameId-Extraktion aus lcu_client | 85 | korrigiert
40 | duplication | 1606–1607 | Gleiche „eligible/live-only“-Formel ist dreimal handgeschrieben statt einer Stelle | 85 | korrigiert
41 | duplication | 528–534 | `current()` und `request_context()` prüfen dieselbe Generation/Queue-Bedingung | 80 | korrigiert
42 | duplication | 1451 | Liste der unterstützten Spielmodi zweimal hartkodiert (Backend ↔ Core) | 90 | korrigiert
43 | duplication | 1447–1454 | Supported-Mode-Liste dupliziert `companion_core` MODES | 90 | bestätigt
44 | duplication | 1450–1453 | Modus-Allowlist für das Layout-Gate doppelt, Kopie in companion-core | 85 | korrigiert
45 | duplication | 40–41 | Phasenmenge „GameStart" \| „InProgress" doppelt | 70 | bestätigt
46 | duplication | 1609–1610 | Probe-Prädikat „Ziel vorhanden, mit Rahmen, im Vordergrund" zweimal | 70 | bestätigt
47 | quality | 713–731 | Handgerollte Parallel-Insertion-Sort in `merge_roster` | 70 | bestätigt
48 | quality | 90–115 | `commit()` gibt einen bool zurück, den kein Aufrufer liest | 85 | bestätigt
49 | quality | 231–250 | `observe_loading_start` gibt einen bool zurück, den kein Aufrufer liest | 75 | neu
50 | quality | 1398 | Storage-Key `loadingCalibration_v1` als Literal statt Konstante (zwei Stellen) | 80 | korrigiert
51 | quality | 2557 | Tautologische Assertion im Envelope-Test | 95 | korrigiert
52 | quality | 1597–1691 | Dichter, nicht rustfmt-konformer Block in `sync_window` und `schedule_pulses` | 55 | korrigiert
53 | quality | 1606–1610 | Verdichtete Blöcke in `schedule_pulses`/`sync_window` mutmaßlich nicht rustfmt-konform | 60 | korrigiert
54 | test-obsolete | 1796 | Der Test `loadscreen_activation_precedes_requests` misst nichts Zeitbezogenes | 97 | bestätigt
55 | test-obsolete | 1883 | Zwei Literal-Asserts pinnen nur Konstantenwerte statt Verhalten | 85 | korrigiert
56 | test-redundancy | 1738–2574, 2576–2697 | Zwei `#[cfg(test)]`-Module mit überlappenden Fixtures | 60 | korrigiert
57 | unused-export | 1730 | `hide_loadscreen` ist `pub`, wird aber nur in dieser Datei (und ihren Tests) aufgerufen | 98 | bestätigt
58 | unused-export | 1730–1735 | `pub fn hide_loadscreen` wird nur in der eigenen Datei benutzt | 90 | korrigiert
59 | unused-export | 48, 117, 162, 403, 1730 | `pub`-Sichtbarkeiten überzogen — nur `sync_window` wird extern gebraucht | 95 | korrigiert
60 | unused-export | 1730–1735 | `hide_loadscreen` ist `pub`, hat aber keinen Aufrufer außerhalb dieser Datei | 80 | neu
61 | unused-export | 1730–1735 | `hide_loadscreen` ist `pub`, hat aber keine Aufrufer außerhalb der Datei | 80 | neu
62 | unused-export | 1730–1735 | `pub fn hide_loadscreen` wird nur innerhalb der Datei genutzt | 90 | bestätigt

### `crates/companion-backend/src/local_http.rs` (8)

63 | architecture | 12–14 | Re-Export von `url_encode` in local_http mit veraltetem Kommentar | 90 | bestätigt
64 | architecture | 8–14 | `local_http` re-exportiert `url_encode` als zweiten Importpfad — und widerspricht seiner eigenen Modul-Doku | 70 | korrigiert
65 | duplication | 14 | `url_encode`-Re-Export in `local_http` – zwei Importpfade für dieselbe Funktion | 90 | korrigiert
66 | duplication | 12–14 | `url_encode` hat zwei Import-Pfade (`crate::url::` und Re-Export `crate::local_http::`) | 80 | bestätigt
67 | duplication | 7–8 | Redundanter `url_encode`-Re-Export, Modul-Doku widerspricht sich | 90 | bestätigt
68 | duplication | 12–14 | Veralteter url_encode-Re-Export in local_http (Legacy-Pfad, zwei Nutzer) | 90 | bestätigt
69 | quality | 12–14 | local_http-Re-Export von url_encode ist redundant und widerspricht der Modul-Doku | 80 | neu
70 | unused-export | 14 | `pub`-Sichtbarkeiten in `local_http.rs` und `lock_ext.rs` sind breiter als jede tatsächliche Nutzung (Kommentar veraltet) | 88 | bestätigt

### `crates/companion-backend/src/lock_ext.rs` (6)

71 | architecture | 1–39 | `LockExt` liegt in companion-backend; companion-overlay hat 33 Kopien des Poison-Musters | 60 | korrigiert
72 | docs | 11–12 | Veralteter Kommentar nennt einen nicht existierenden App-Konsumenten | 90 | bestätigt
73 | duplication | 13–40 | Poison-Recovery-Traits liegen im Backend-Crate, der Overlay-Prozess kopiert die Logik 24× inline | 85 | korrigiert
74 | duplication | 13–39 | Poison-Recovery-Helfer wird in companion-overlay und companion-ipc inline dupliziert | 70 | korrigiert
75 | duplication | 13–40 | Poison-Recovery (`lock_ext`) existiert als Trait nur im Backend — ipc/overlay kopieren das `unwrap_or_else(PoisonError::into_inner)`-Idiom an 19 Prod-Stellen | 85 | korrigiert
76 | duplication | 47–73 | Die zwei Unit-Tests duplizieren das Poison-Aufbau-Boilerplate | 80 | korrigiert

### `crates/companion-backend/src/lolalytics_direct.rs` (46)

77 | architecture | 744–750 | Queue-Normalisierung an drei Stellen, `trends()` mit Fixwert-Parameter | 50 | korrigiert
78 | backend | 20–48 | BUILD_FIELDS wird auch für die Trends-Pages aufgelöst — Modus-Duplikat und unnötige Graph-Arbeit | 85 | bestätigt
79 | backend | 47 | `response.valid`-Gate löst einen ungenutzten `response`-Subgraphen auf | 55 | korrigiert
80 | backend | 20–48 | Build-Pfad materialisiert Trend-Daten (`graph`), Trend-Pfad alle Build-Felder | 40 | korrigiert
81 | backend | 312–336 | ARENA-Seite bei Tier „all" potentiell doppelt geladen (kein Seiten-Cache) | 25 | korrigiert
82 | backend | 85–118 | Qwik-Graph wird ohne Memoisierung expandiert | 20 | korrigiert
83 | config | 319 | Hartkodierte User-Agent-Version statt Produktversion | 40 | korrigiert
84 | config | 317–320 | Hartkodierte Produktversion im Lolalytics-User-Agent | 55 | bestätigt
85 | dead-code | 38 | Fallback-Schlüssel skill18 widerspricht dokumentierter Live-Abdeckung | 35 | korrigiert
86 | dead-code | 49–51 | CONTEXT_FIELDS enthält zwei nie gelesene Felder (`champion`, `page`) | 95 | bestätigt
87 | dead-code | 50 | Unerreichbare Format-Aliase und ungelesene Context-Felder | 80 | korrigiert
88 | dead-code | 49–51 | Ungenutzte Schlüssel `champion` und `page` in `CONTEXT_FIELDS` | 85 | bestätigt
89 | docs | 3–4 | Veraltete Modulkopfzeile verweist auf nicht existierendes recommendations.rs | 95 | bestätigt
90 | docs | 1–5 | Doku in lolalytics_direct verweist auf nicht existierende Datei recommendations.rs | 90 | bestätigt
91 | docs | 3–4 | Doku-Kommentar verweist auf nicht existierende Datei `recommendations.rs` | 95 | bestätigt
92 | duplication | 312–336 | Bounded-Body-Reader fünffach kopiert, plus sechste `.bytes()`-Variante | 80 | korrigiert
93 | duplication | 230–311 | Lolalytics-Slug/Lane/Rank/Region/Mapping dupliziert geteilte Provider-Primitive | 70 | korrigiert
94 | duplication | 134–169 | Zwei HTML-Attribut-Lexer in derselben Crate | 45 | bestätigt
95 | duplication | 134–169 | Zweiter handgeschriebener HTML-Attribut-Lexer (`attribute` vs. `attr`) | 75 | bestätigt
96 | duplication | 312–336 | Bounded-Body-Lesen (Content-Length + Chunk-Schleife) an fünf Stellen handkopiert; nur lolalytics ohne `saturating_add` | 90 | korrigiert
97 | duplication | 247–268 | Lane-Alias-Mapping existiert mehrfach mit driftenden Alias-Mengen | 88 | korrigiert
98 | duplication | 247–268 | Lane-/Rollen-Alias-Tabelle mehrfach ausgeschrieben – Core hat die Zentralfunktion bereits | 65 | korrigiert
99 | duplication | 230–244 | Provider-Mapping für Tier, Region, Queue und Slug verstreut – Tabellen sind nicht identisch | 35 | korrigiert
100 | duplication | 230–310 | Mapping-Helfer duplizieren `normalize.rs`/`trends.rs` (slug, lane, rank, region) statt sie zu teilen | 65 | korrigiert
101 | duplication | 407–440 | Prozent-/Win-Rate- und ID-Parsing-Helfer je Provider neu erfunden | 65 | korrigiert
102 | duplication | 313–336 | Begrenzter Text-Fetch in Lolalytics statt geteiltem `get_text_bounded` | 75 | korrigiert
103 | duplication | 270–310 | Rank-Tier-Mapping (`rank`) dupliziert die Provider-Tier-Funktionen — mit widersprüchlicher Fehlerpolitik | 65 | korrigiert
104 | duplication | 270–278 | Queue-Abbildung in lolalytics_direct mehrfach im selben File nachgebaut (mode / build / metadata / tier_list-Rückabbildung) | 75 | neu
105 | duplication | 247–268 | Rollen-Alias-Auflösung in mindestens vier Varianten — kanonische Funktion existiert bereits in companion-core | 60 | korrigiert
106 | duplication | 293–310 | Regionsliste dreifach kopiert (lolalytics `region_code`, OPGG_REGIONS, Mobalytics REGIONS) | 50 | neu
107 | duplication | 863–891, 908–930 | Test-Boilerplate für `Graph`- und Arena-`Page`-Konstruktion mehrfach dupliziert | 85 | bestätigt
108 | duplication | 312–336 | Begrenztes Lesen des Antwortkörpers ist mehrfach kopiert | 65 | korrigiert
109 | duplication | 230–245 | Slug-Normalisierung mehrfach vorhanden — lolalytics verschärft stillschweigend (Filter statt Ablehnung) | 85 | bestätigt
110 | duplication | 279–291 | Kanonische Tier-Eingabemenge in fünf Varianten, davon eine strikt-validierend in lolalytics | 40 | neu
111 | duplication | 407–416 | Percentage/WinRate-Konvertierung dupliziert (`percentage`/`win_rate` vs. Mobalytics `ratio`) | 70 | korrigiert
112 | duplication | 407–416 | Prozentwert-zu-Anteil in zwei Varianten, eine ohne NaN-Schutz | 35 | bestätigt
113 | duplication | 535–562 | Rune-Aufteilung 4+2+3 in zwei Providern, mit unterschiedlicher Längen-Semantik | 35 | korrigiert
114 | duplication | 230–245 | Lolalytics-Alias für MonkeyKing dupliziert, mit abweichender Kandidaten-Semantik | 60 | korrigiert
115 | duplication | 312–321 | Provider-UA in lolalytics hartkodiert mit falscher Version (`LoLCompanion/0.2` bei Crate-Version 0.1.0) — statt abgeleiteter Konstante | 70 | korrigiert
116 | quality | 247–310, 338–379, 577–582, 689, 735–765… | Queue/Lane/Tier/Region werden als Strings mehrfach aufgelöst; `lane`/`canonical_lane` kodieren dieselbe Tabelle invers doppelt | 55 | korrigiert
117 | quality | 600–608 | ARENA-Startitems doppelt berechnet, Boots-IDs literal und ungetestet | 75 | bestätigt
118 | quality | 742–749 | Queue-Ableitung und ARAM/ARENA-Mapping an drei Stellen in lolalytics_direct | 35 | korrigiert
119 | quality | 601–630 | ARENA-`boots` berechnet `rows(&data["startItem"], …)` ein zweites Mal statt die `starter`-Rows wiederzuverwenden | 85 | korrigiert
120 | quality | 768–786 | Konstanter Parameter `queue` in `trends()` mit redundantem Guard | 80 | korrigiert
121 | quality | 49–51, 211–217, 788–822 | `parse_page` expandiert für Trends das volle Build-Feldset, obwohl `normalize_trends` nur `header`/`graph` liest; `CONTEXT_FIELDS` enthält nie gelesene Felder | 70 | korrigiert
122 | quality | 423 | Magische Zahl 9999 (Unknown-Sentinel) viermal literal | 70 | korrigiert

### `crates/companion-backend/src/match_history.rs` (60)

123 | architecture | 612–625 | Position aus lane/role in zwei Vokabularen — und mit unterschiedlicher Ableitungslogik | 50 | korrigiert
124 | architecture | 612–625 | Zwei Positionsableitungen mit unterschiedlichem Wertevorrat – Core normalisiert beide bereits | 65 | korrigiert
125 | architecture | 1156–1158 | Queue-ID-Klassifikation in SQL-Literalen statt aus der Quelle | 55 | korrigiert
126 | architecture | 626–709 | Parallele Zeilen-zu-Vertrag-Mapper (DB-Pfad und LCU-Pfad) | 35 | korrigiert
127 | dead-code | 143 | `total_damage_dealt` wird geparst und in beide Tabellen geschrieben, aber nirgends gelesen | 85 | bestätigt
128 | dead-code | 143 | `total_damage_dealt` wird geparst und geschrieben, aber nie gelesen (write-only) | 55 | neu
129 | docs | 8–9 | Veraltete Kommentare (`INSERT OR REPLACE`, Migrationsstand) widersprechen dem Code; deutsche Testtexte | 90 | korrigiert
130 | docs | 45–47 | Veraltete Kommentare (INSERT OR REPLACE, count_for, sync-Rückgabe, LcuReader, State) | 90 | korrigiert
131 | duplication | 365–403, 454–487, 498–530 | Die drei vollständigen COALESCE-Upsert-Listen in `upsert_game` sind generierbar | 75 | neu
132 | duplication | 347–570 | Upsert-SQL in `upsert_game` dreifach kopiert (Spaltenlisten + COALESCE-SET-Klauseln) | 80 | korrigiert
133 | duplication | 188–243 | `parse_match_row`/`parse_participant_rows` (DB) und `parse_profile_matches`/`parse_match_detail` (JSON) — gleiche LCU-Feld-Extraktion zweimal, nur einmal als Typ | 60 | korrigiert
134 | duplication | 35–44 | Zwei identische `DetailFetch`-Enums mit Übersetzungsschicht | 95 | bestätigt
135 | duplication | 35–43 | Zwei identische `DetailFetch`-Enums mit manueller Konvertierung in `game_watcher` | 90 | bestätigt
136 | duplication | 104–115 | `own_participant`-Auflösung (puuid → participantId → Teilnehmer) vierfach implementiert, Gegenrichtung zweifach | 90 | korrigiert
137 | duplication | 645–647 | `match_json`/`participant_json` teilen identische Blöcke; CS-Formel auch in den Live-Parsern dupliziert | 80 | korrigiert
138 | duplication | 457–487 | ON-CONFLICT-Klauseln für `match_participants` (Promotion/Normalpfad) fast identisch | 55 | korrigiert
139 | duplication | 104–116 | Teilnehmer-Lookup über puuid vierfach kopiert (nicht dreifach) | 85 | korrigiert
140 | duplication | 678–685 | CS-Summe (minions + neutral) viermal als Rust-Code | 85 | korrigiert
141 | duplication | 196–204 | Subteam-/Placement-Auflösung vierfach, eine Kopie ohne `>0`-Filter | 70 | korrigiert
142 | duplication | 35–45 | `DetailFetch`-Enum existiert wortgleich zweimal (`match_history` vs. `lcu_client`), Mapping-Brücke in `game_watcher` | 95 | korrigiert
143 | duplication | 33–43 | DetailFetch-Enum doppelt, plus Umschlag-Match im Watcher | 85 | korrigiert
144 | duplication | 188–244, 246–326 | Stats-Extraktion in `parse_match_row`/`parse_participant_rows` doppelt | 80 | bestätigt
145 | duplication | 104–115 | `own_participant` — dieselbe Zwei-Schritt-Auflösung (Identities→participantId→Participants) dreimal im Backend | 90 | korrigiert
146 | duplication | 612–626 | Zwei Positions-Dialekte (`roleid_position` vs. `parse_profile_matches`) für denselben JSON-Vertrag – Konsument kanonisiert beide | 80 | korrigiert
147 | duplication | 205 | Stats-Extraktion in `parse_match_row` und `parse_participant_rows` doppelt | 70 | neu
148 | duplication | 612–625 | Zwei Positions-Vokabulare für dieselbe Sache — `roleid_position` (DB) vs. `canonical_role` (live/core) | 75 | korrigiert
149 | duplication | 632–710 | `match_json` und `participant_json` duplizieren CS- und Runes-Logik wortgleich | 90 | bestätigt
150 | duplication | 86–98 | Bounded-Map mit „ältesten Eintrag entfernen“ dreimal im Backend | 60 | korrigiert
151 | duplication | 196–204 | Subteam-/Placement-Fallback-Kette viermal ausgeschrieben | 75 | korrigiert
152 | duplication | 400 | Upsert-SQL: Runes-Merge-Ausdruck dreimal, Participant-Upsert doppelt | 60 | korrigiert
153 | duplication | 678–688, 750–760, 699–703, 759–763 | CS- und Runen-JSON-Blöcke in `match_json`/`participant_json` dupliziert | 90 | korrigiert
154 | duplication | 199–207 | `subteam_id`/`placement`-Extraktion in `parse_match_row` und `parse_participant_rows` dupliziert | 85 | bestätigt
155 | duplication | 645–647 | Duplizierte Mapping-Blöcke in `match_json` und `participant_json` | 60 | korrigiert
156 | duplication | 399–403, 483–487, 526–530 | Runen-Merge-SQL-CASE dreimal in `upsert_game` | 85 | bestätigt
157 | duplication | 831–855, 1967–1980 | Produktions-Hook `write_page_transaction_with` existiert nur für einen Test | 70 | korrigiert
158 | duplication | 104–117 | `own_participant`-Auflösung in `parse_profile_matches` inline dupliziert | 75 | neu
159 | duplication | 188–245 | Gemeinsame Participant-Feldübernahme in `parse_match_row` und `parse_participant_rows` — NEU | 55 | neu
160 | duplication | 1156–1157, 1242–1251 | Ausgeschlossene Arena/Mayhem-Queues+Modi doppelt (SQL-Literale vs. core-Konstanten) | 75 | bestätigt
161 | duplication | 58 | Paging-Konstante und Match-History-Pfad werden dreimal getrennt gebaut (mit Encoding-Divergenz) | 85 | korrigiert
162 | duplication | 678–686 | CS-Summenblock (`minions_killed` + `neutral_minions_killed`) in `match_json` und `participant_json` dupliziert | 90 | neu
163 | duplication | 400–403 | `runes_json`-Merge-CASE im SQL dreifach identisch | 75 | bestätigt
164 | duplication | 1156–1157 | Queue-ID-Mengen im SQL spiegeln companion-core ohne gemeinsame Konstante | 50 | korrigiert
165 | duplication | 328–334 | `now_secs` existiert zweimal in der Crate (i64 vs. u64) | 90 | korrigiert
166 | duplication | 328–334, 1111–1113 | Mikro-Helfer `now_secs` — zweite Kopie trotz existierender geteilter Version im selben Crate; `round2` nur eingeschränkt zusammenführbar | 85 | korrigiert
167 | duplication | 1156–1159 | Queue→Mode-Listen in SQL zweimal in derselben Datei und ein drittes Mal in `companion_core::context::mode` | 55 | neu
168 | duplication | 454–455 | Spaltenliste für `match_participants` dreimal kopiert, Konfliktklauseln gegensätzlich priorisiert | 25 | korrigiert
169 | duplication | 3213–3217 | Test-Helfer `memory_storage()` identisch in zwei Modulen | 75 | bestätigt
170 | duplication | 327–334 | Zweite Epochensekunden-Funktion in `match_history.rs` | 55 | bestätigt
171 | duplication | 1111–1113 | `round2` als Einzeiler in drei Crates/Modulen (eine davon bewusst anders) | 85 | bestätigt
172 | duplication | 1111–1113 | `round2` identisch in companion-core dupliziert | 80 | bestätigt
173 | duplication | 327–333 | now_secs doppelt, obwohl der Kommentar der Zweitkopie die Einmaligkeit fordert | 80 | korrigiert
174 | duplication | 1111–1113 | Rundungsformel `round2` in mehreren Crates — mit Gegenbeispielen | 35 | korrigiert
175 | quality | 831–855 | Generischer Test-Hook `write_page_transaction_with` in Produktionscode | 65 | korrigiert
176 | quality | 831–855 | Generischer Commit-Hook in `write_page_transaction_with` nur für einen Test | 30 | korrigiert
177 | test-redundancy | 1634–1675, 2802–2832 | Test-Fixtures `game()` und `list_game_only_self()` sind fast identisch | 80 | korrigiert
178 | test-redundancy | 1921–1942 | Test `upsert_is_idempotent_and_reports_novelty` überschneidet sich mit anderen Tests | 40 | korrigiert
179 | test-redundancy | 1634–1673 | Test-Fixture für das Einzel-Spiel-Listenformat dupliziert `game()` | 80 | bestätigt
180 | test-redundancy | 2021–2043, 794–802 | Test `history_account_is_the_last_synced_one_not_the_last_played` reimplementiert `latest_puuid` statt es zu rufen | 95 | bestätigt
181 | test-redundancy | 2021–2042 | Test prüft eine Kopie der Produktions-SQL statt `latest_puuid` | 85 | bestätigt
182 | unused-export | 35 | Alle Moduleinträge `pub` statt `pub(crate)` — kein Aufrufer außerhalb des Crates | 90 | bestätigt
