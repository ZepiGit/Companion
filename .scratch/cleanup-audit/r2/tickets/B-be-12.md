# Ticket B-be-12

## Owned paths
- `crates/companion-backend/src/relic_tracker.rs`
- `crates/companion-backend/src/relic_vision.rs`
- `crates/companion-backend/src/riot_api.rs`
- `crates/companion-backend/src/scoreboard_probe.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-12.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-12.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (181 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/relic_tracker.rs` (56)

1 | architecture | 18 | `Publish`-Parameter ist eine Indirektion ohne zweite Implementierung, durch sieben Funktionen gereicht | 75 | bestätigt
2 | backend | 331–343 | `frame(…, fresh: bool, …)` — Parameter wird produktiv immer `true` übergeben, nur Tests setzen `false` | 88 | korrigiert
3 | backend | 18 | `Publish`-fn-Pointer-Indirektion hat genau einen Wert — direkt `publish_relic_snapshot` verwenden | 95 | bestätigt
4 | backend | 231–243 | `apply_config(Result<Config, String>)` — der `Err`-Zweig wird nur von einem Test gespeist | 90 | bestätigt
5 | backend | 580–603 | `binding_matches` prüft die Live-Ownership doppelt — `stale_reason(live)` und `stale_reason(current)` auf demselben Datensatz kerngleich | 85 | korrigiert
6 | dead-code | 336 | Parameter `fresh` in `Inner::frame` ist in Produktion immer `true` | 60 | korrigiert
7 | dead-code | 686–688 | `View::start` prüft das Client-Rect ein zweites Mal | 80 | korrigiert
8 | dead-code | 274–277 | stale_live-Prüfung in `Inner::admit` im Produktivpfad unerreichbar | 45 | korrigiert
9 | docs | 429 | Ticket-Nummern in Kommentaren und Testnamen (Verstoß gegen CLAUDE.md-Konvention) | 90 | bestätigt
10 | duplication | 667–708 | Fenster-/Capture-Pipeline in vier Modulen parallel implementiert (Lauf 1: F10) | 45 | korrigiert
11 | duplication | 389–400 | Tracker-Gerüst (Storage-Read, Zeitstempel, Observer-Spawn, Config-Ablauf) mehrfach im Backend | 80 | korrigiert
12 | duplication | 991–1005 | Test-Helfer-Wiederholungen im `mod tests` (Admission-Paare, Evidence-Leere-Assertions) | 80 | korrigiert
13 | duplication | 457–461 | Safe-Integer-Prüfung (`fract() == 0.0` plus Bereichsgrenze) ist über viele Stellen in mehreren Crates kopiert | 55 | korrigiert
14 | duplication | 389–400 | `read_value`/`set_owned`-Persistenz in beiden Trackern wortgleich dupliziert | 90 | bestätigt
15 | duplication | 389–407 | read_value (app_state-JSON) identisch in relic_tracker und jungle_tracker, Config-Decode als Inline-Kopie | 90 | korrigiert
16 | duplication | 462–486 | Mehrere Parser für denselben `gameClientRectPx`-JSON-Wert mit divergenter Semantik | 75 | korrigiert
17 | duplication | 18 | `Publish`-Fn-Zeiger ist eine Abstraktion mit genau einer Implementierung | 90 | bestätigt
18 | duplication | 736–790 | Capture-Gültigkeitsprüfungen in der Windows-`observe_loop` wiederholt kopiert | 70 | korrigiert
19 | duplication | 454–486 | JSON-Zahl- und Rect-Parser zweifach (Relic vs. Vision/Jungle) mit subtil unterschiedlichen Semantiken | 70 | korrigiert
20 | duplication | 462–487 | Client-Rect-Parsing aus JSON zweimal implementiert (relic client_rect vs. jungle parse_rect) | 60 | neu
21 | duplication | 22 | Zahlen-Helfer, MAX_SAFE-Konstante und 1200-ms-Fenster in Backend, Core und Overlay mehrfach definiert | 65 | korrigiert
22 | duplication | 462–487 | Rect-Parser für `gameClientRectPx` ist mehrfach implementiert, mit abweichender Semantik | 45 | korrigiert
23 | duplication | 389–400 | Identische Kopie von `read_value` in jungle_tracker | 85 | bestätigt
24 | duplication | 374–387 | Singleton-Spawning des Observer-Threads in Relic- und Jungle-Tracker kopiert | 85 | bestätigt
25 | duplication | 628–634 | unix_ms in vier Varianten definiert | 80 | korrigiert
26 | duplication | 389–400 | `read_value` ist in relic_tracker und jungle_tracker identisch kopiert; Storage-Key-Literale duplizieren Core-Konstanten | 90 | korrigiert
27 | duplication | 628–634 | `unix_ms` existiert im Backend in drei Varianten mit unterschiedlicher Fehlerbehandlung, dazu Inline-Stellen | 70 | korrigiert
28 | duplication | 389–399 | `read_value` identisch mit `jungle_tracker` — als Beobachtung, kein Eigenbefund | 70 | bestätigt
29 | duplication | 628–634 | `unix_ms` dreimal implementiert, plus Inline-Variante in `live_client.rs` | 85 | korrigiert
30 | duplication | 898–913 | Singleton-Guard für den Beobachter-Thread doppelt (relic_tracker und jungle_tracker) | 65 | bestätigt
31 | duplication | 275 | Stale-Live- und Clock-Prüfungen sind im Modul fünfmal ausgeschrieben | 65 | korrigiert
32 | duplication | 628–634 | `unix_ms` dreifach in companion-backend | 55 | korrigiert
33 | duplication | 21–25 | TTL-Konstanten als Millisekunden-`u64` statt `Duration`, Clock-TTL zum Jungle-Tracker dupliziert | 75 | korrigiert
34 | duplication | 440–453 | Identische Reset-Wrapper `on_game_end`/`invalidate` (Clock leeren, Binding zurücksetzen, Revision fortschreiben) | 70 | korrigiert
35 | duplication | 296–304 | Binding-Gleichheit wird in `admit` und `binding_owned` zweimal feldweise verglichen | 70 | neu
36 | duplication | 93–97 | `relic_tracker::Config` und `companion-core::prefs::RelicTrackerSettings` beschreiben dasselbe JSON; der Core-Typ ist produktiv ungenutzt | 65 | korrigiert
37 | duplication | 440–453 | `on_game_end` und `invalidate` sind bis auf Status/Reason identische 6-Zeiler | 85 | korrigiert
38 | duplication | 144–145 | Relik-Konstanten (`ASSUMPTION`, `SPAWN_OFFSET`, IDs) werden im Backend — und einmal im Core selbst — als Literale wiederholt | 85 | korrigiert
39 | duplication | 454–456 | finite-Number-Helfer in relic_tracker und relic_vision identisch | 85 | neu
40 | duplication | 20 | Storage-Key-Literal im Backend doppelt zur Core-Konstante (zwei Backend-Stellen) | 85 | korrigiert
41 | duplication | 238–242 | Reset-Sequenz clock/reset_binding/advance an drei Stellen | 35 | korrigiert
42 | quality | 18 | Publish-Parameter als Injektionsnaht, nur mit einem Wert belegt | 70 | bestätigt
43 | quality | 787–791 | Fenster-Gegenprüfung zweimal identisch im Beobachtungs-Loop | 80 | bestätigt
44 | quality | 240–241 | Reset-Sequenz und Altersvergleich als Kleinmuster wiederholt | 50 | korrigiert
45 | quality | 418–419 | Redundante `let snapshot`-Bindung in `load_config`/`set_enabled` | 65 | neu
46 | test-redundancy | 991–1004 | Testmodul wiederholt Admit-Setup, Evidence-Reset- und Reset-Asserts | 85 | korrigiert
47 | test-redundancy | 1346–1383 | Test-Redundanz bei den TTL-Grenzen in `relic_freshness_boundaries` (nur teilweise) | 40 | korrigiert
48 | test-redundancy | 998–999 | Test-Setup `admission(&raw(t), &c, master()).unwrap()` + `resolve_geometry(&c, None).unwrap()` an ~14 Stellen wiederholt | 75 | neu
49 | test-redundancy | 1370–1382 | `clock_stalled`-Fall in `admit` durch zwei Tests abgesichert | 45 | korrigiert
50 | test-redundancy | 1760–1776 | Test mit Selbstbezug statt Produktaufruf (relic_capture_coordinates) | 65 | korrigiert
51 | test-redundancy | 1463–1466 | Wortgleiche Evidence-Leer-Assertions an drei Teststellen — in einen Helfer in `assert_unknown` falten | 95 | korrigiert
52 | unused-export | 17–18 | `EVENT`, `Publish` und `on_game_end` überbreit `pub`; übrige Funktionen teils extern nötig | 65 | korrigiert
53 | unused-export | 17 | `EVENT`, `RelicTimer`, `RelicState` und die Felder `id/state/assumption` von `RelicTimer` sind `pub`, werden extern aber nie gelesen — Sichtbarkeit verengen | 85 | korrigiert
54 | unused-export | 17–18 | Überbreite Sichtbarkeit von `EVENT`, `Publish`, `on_game_end`, `on_live`, `spawn_observer` | 95 | bestätigt
55 | unused-export | 95–97 | `Config` ist `pub(crate)` mit `pub`-Feld, wird aber nur in dieser Datei verwendet | 95 | neu
56 | unused-export | 440 | `pub` ohne externen Aufrufer: `on_game_end` und `EVENT` | 65 | bestätigt

### `crates/companion-backend/src/relic_vision.rs` (38)

57 | dead-code | 22–32 | `RelicGeometry.layout_key` und `.source` werden nirgends produktiv gelesen | 75 | bestätigt
58 | dead-code | 21–32 | Produktionsfelder RelicGeometry.layout_key und .source sowie GeometrySource werden nur in Tests gelesen | 80 | korrigiert
59 | dead-code | 24 | Feld `RelicGeometry::source` wird in Produktion nie gelesen | 75 | korrigiert
60 | dead-code | 22–32 | Ungenutztes Feld `RelicGeometry.source` wird in der Produktion nur geschrieben | 30 | korrigiert
61 | docs | 145–147 | Veraltete Quellverweise im Measured-Profil-Kommentar (ui/-Pfad und Capture-Name) | 55 | korrigiert
62 | duplication | 36–199 | Backend-`relic_vision::resolve_geometry` implementiert die Core-Minimap-Geometrie ein zweites Mal | 85 | bestätigt
63 | duplication | 7–176 | Map12-Geometrie-Auflösung ist eine zweite, abweichende Kopie von `companion-core::minimap` | 85 | korrigiert
64 | duplication | 40–176 | Map12-Geometrie in relic_vision.rs dupliziert companion-core::minimap | 65 | korrigiert
65 | duplication | 7 | Map12-Messprofil, Layout-Key, ID-Liste und JSON-Helfer doppelt zu companion-core | 70 | korrigiert
66 | duplication | 40–176 | Map12-Geometrie, Layout-Key und JSON-Parser doppelt zu companion-core | 75 | korrigiert
67 | duplication | 46–66 | Map12-Profil, Layout-Key und Kalibrierungsprüfung doppelt zu companion-core | 65 | korrigiert
68 | duplication | 40–176 | Map12-Geometrie und Messprofil sind in `relic_vision.rs` dupliziert statt `companion-core::minimap` zu nutzen | 65 | korrigiert
69 | duplication | 79–140 | `resolve_geometry`-Gerüst (Layout-Key-Bau, Nutzerkalibrierung, Rect-/Anker-Validierung) parallel zu `companion-core::minimap::{layout_key, valid_reference, resolve_geometry}` | 75 | korrigiert
70 | duplication | 142–175 | Gemessenes Map12-Profil (Key, Rect, heal-Anker) doppelt zu `companion-core::minimap::MAP12_MEASURED_PROFILE` | 95 | bestätigt
71 | duplication | 367–398 | Flood-Fill-Komponentensuche dupliziert augment_vision::CardScanner | 45 | korrigiert
72 | duplication | 307–318 | Luma-/Statistikschleifen für Disk- und Ringpixel fast wortgleich (jscpd-Paar) | 90 | bestätigt
73 | duplication | 307–318 | Pixel-Luma- und Kanalextraktion doppelt in `Region::observe` (jscpd-Paar) | 95 | bestätigt
74 | duplication | 307–317 | Luma-/Dunkel-/Hell-Statistik in Disk- und Ring-Schleife dupliziert | 85 | bestätigt
75 | duplication | 9–20 | Eigene Typen `Point` und `FloatRect` duplizieren `companion-core::minimap::{Point, Rect}` | 70 | neu
76 | duplication | 46–59 | JS-`String(number)`-Formatierung (`LayoutNumber`) als korrigierte Parallelimplementierung zu `companion_core::format::js_number_string` | 85 | korrigiert
77 | duplication | 307–324 | Luma-, Dunkel- und Hell-Zählung in Region::observe doppelt (Disk und Ring) | 70 | bestätigt
78 | duplication | 369–398 | Flood-Fill-Komponentensuche wie in augment_vision (zusätzlich core pet.rs) | 30 | korrigiert
79 | duplication | 307–318 | Luma-Statistik-Block doppelt in Region::observe | 80 | korrigiert
80 | duplication | 40–41 | `finite()` ist wortidentisches Duplikat von `relic_tracker::number()` — und beides dupliziert `companion_core::rec_model::finite` | 95 | korrigiert
81 | duplication | 3 | Zweimal definierter Rect-Typ im Backend, Verbreitung über augment_vision-Modul | 40 | korrigiert
82 | duplication | 307–340 | Luma-/Helligkeitsakkumulation in `Region::observe` zweimal dupliziert (jscpd-Paar) | 80 | korrigiert
83 | duplication | 307–324 | Luma- und Zählschleife in observe() doppelt ausgeschrieben | 85 | bestätigt
84 | duplication | 384–391 | 8-Nachbarschafts-Schleife der Flood-Fill/BFS-Komponentensuche doppelt zu `augment_vision::CardScanner` | 60 | korrigiert
85 | duplication | 449–454 | Anker-Finite-/0..=1-Prüfung in `Detector::new` wiederholt die Logik von `point()` (dateiintern) | 80 | neu
86 | duplication | 7 | RELIC_IDS dupliziert die Konstante companion_core::overlay::relics::IDS | 90 | neu
87 | duplication | 307–336 | Luma-/Pixel-Lese-Akkumulation für Disk und Ring dupliziert | 90 | korrigiert
88 | quality | 297–427 | `Region::observe` (~131 Zeilen) mischt Scannen, Referenzabgleich, BFS und Zustandsmaschine | 55 | korrigiert
89 | quality | 297–430 | Methode `Region::observe` mit 134 Zeilen und vier Phasen, Flood-Fill inline | 55 | korrigiert
90 | quality | 413 | Magische Zahl 3 für die Referenzframes an zwei gekoppelten Stellen | 40 | korrigiert
91 | test-redundancy | 548–687 | Geometrie-Tests in relic_vision doppeln die core-Minimap-Tests | 80 | korrigiert
92 | test-redundancy | 549–592 | Test-Overlap in relic_geometry_measured / relic_geometry_user_priority | 45 | korrigiert
93 | unused-export | 7–473 | Gesamte `pub`-Oberfläche von `relic_vision` ist crate-intern — Sichtbarkeit zu weit | 90 | bestätigt
94 | unused-export | 7–38 | Gesamte pub-API nur für ein Modul nötig — `pub(crate)` genügt | 90 | bestätigt

### `crates/companion-backend/src/riot_api.rs` (51)

95 | architecture | 171 | `parse_match_v5_row` und `parse_v5_timeline` sind `pub(crate)`, obwohl nur die Datei sie nutzt; im Tupel-Array steht ein redundantes Element | 85 | korrigiert
96 | backend | 475–485 | `total` bedeutet im Erfolgs- und Fehlerpfad Verschiedenes – und wird nirgends gelesen | 80 | korrigiert
97 | backend | 398–409, 420–443 | Backfill-Anlaufphase verschluckt Identitäts- und Listenfehler und meldet Erfolg | 85 | bestätigt
98 | backend | 398–409 | Riot-Fehler 403/429 in Account-Lookup und ID-Liste verschluckt, App zeigt „aktuell“ statt Fehler | 85 | korrigiert
99 | backend | 30–33 | Standardlauf mit 102 Requests überschreitet das Dev-Key-Budget 100 req/120 s; nur das 20-req/s-Limit wird gepacet | 55 | korrigiert
100 | backend | 448–456 | DB-Schreibfehler der Detail-Schleife werden verschluckt — Erfolg vorgetäuscht | 80 | neu
101 | backend | 449–473 | Backfill zählt `Rejected`-Spiele nicht – reiner Reject-Lauf erscheint als „Up to date“ | 90 | bestätigt
102 | backend | 412 | Kein `truncated`-Flag – bei Erreichen des `want`-Deckels wirkt Teilergebnis wie vollständige Historie | 65 | neu
103 | backend | 31–32 | Pacing unterschreitet das Dev-Key-Limit nicht, ein Standard-Backfill braucht 102 Requests in ca. 7 s | 75 | korrigiert
104 | dead-code | 207–218 | Legacy-Feld-Fallbacks `damageDealtToChampions`/`minionsKilled` im V5-Parser – Existenz im aktuellen Riot-Schema unbewiesen | 50 | korrigiert
105 | duplication | 91–106, 509–523 | Einzelwert aus app_state wird an acht Stellen von Hand per SQL gelesen | 85 | korrigiert
106 | duplication | 91–106, 510–523 | App-State-Reads über `SELECT value FROM app_state` an drei Scope-Stellen dupliziert (plus gleiches Muster backendweit) | 85 | korrigiert
107 | duplication | 146–163 | Patch-major.minor-Parsing in mindestens neun Varianten (Lauf 1: „fünf“) | 80 | korrigiert
108 | duplication | 28, 91–108, 510–523 | Storage-Keys als Literale dupliziert statt `PrefKeys::*` aus companion-core | 95 | korrigiert
109 | duplication | 91–106, 510–523 | `app_state`-Lesen ohne gemeinsamen `Storage`-Getter — zwei Kopien in `riot_api.rs`, sechs weitere im Backend | 85 | bestätigt
110 | duplication | 28, 91–106, 510–524 | Zweimal derselbe `app_state`-Single-Value-Read plus doppelte Storage-Key-Literale in einer Datei | 85 | korrigiert
111 | duplication | 148–157 | Patch-Parser „major.minor“ — ein exaktes Duplikat-Trio, daneben bewusst verschiedene Varianten | 75 | korrigiert
112 | duplication | 41–67 | Zwei parallele Region-Tabellen in riot_api (Cluster-Host und Platform-Code) als interne Doppelpflege | 85 | korrigiert
113 | duplication | 28 | App-State-Lesecode und Storage-Keys sind dupliziert, obwohl `PrefKeys` bereits existiert | 90 | korrigiert
114 | duplication | 348–358 | `store_backfill_match` dupliziert `write_page_transaction` in `match_history` | 75 | bestätigt
115 | duplication | 91–106 | Zwei Lesewege für app_state-Werte in riot_api.rs | 75 | korrigiert
116 | duplication | 41–68 | Zwei parallele Region-Tabellen (`riot_cluster_host` + `riot_platform_code`) über demselben Region-Set | 75 | korrigiert
117 | duplication | 261–345 | `parse_v5_timeline` gruppiert Kill-Events erst nach Opfer, um sie dann nach Killer umzuschlüsseln | 70 | korrigiert
118 | duplication | 474–486 | Backfill-Gesamtzahl `SELECT COUNT(*) FROM matches WHERE puuid = ?1` dupliziert `match_history::count_for` | 85 | neu
119 | duplication | 474–483 | Inline-`COUNT(*)` in `riot_backfill` dupliziert `match_history::count_for` | 90 | bestätigt
120 | duplication | 181–222 | `parse_match_v5_row` — zwei Stats-Schleifen mit identischer Null-Filter-/Clone-Logik | 60 | korrigiert
121 | duplication | 261–345 | Timeline-Frame-Iteration in parse_v5_timeline und parse_match_timeline — nur das Gerüst ist parallel | 45 | korrigiert
122 | duplication | 146–162 | Patch-Major/Minor-Parse in `v5_game_duration_secs` dupliziert `normalize::patch_number` | 80 | korrigiert
123 | duplication | 375–386 | Summoner-Identität (puuid/gameName/tagLine) wird in `riot_backfill` von Hand entpackt statt `riot_id_of` zu nutzen | 60 | neu
124 | duplication | 41–68 | Riot-Routing führt zwei parallele Match-Tabellen über dieselben Regionen | 65 | korrigiert
125 | duplication | 348–358 | `store_backfill_match` dupliziert den Transaktions-Wrapper aus `match_history` | 65 | korrigiert
126 | performance | 264–267 | Unnötige Klone der Timeline-Frames und Events in `parse_v5_timeline` | 75 | korrigiert
127 | quality | 261–348 | `parse_v5_timeline` schlüsselt Kill-Events zweimal um (Opfer → Killer) | 88 | korrigiert
128 | quality | 269 | parse_v5_timeline gruppiert Kill-Events über eine nie gelesene Victim-Map um | 85 | korrigiert
129 | quality | 269 | Zwischen-Map `events` in `parse_v5_timeline` ist ein Umweg zur Neuschlüsselung nach Killer | 70 | korrigiert
130 | quality | 268–269 | `parse_v5_timeline` sortiert Kill-Events zweimal um | 90 | korrigiert
131 | quality | 268–320 | parse_v5_timeline hat eine Zwischen-Map, die nur zum Umschlüsseln dient | 75 | korrigiert
132 | quality | 91–129 | Netzwerkfunktionen ohne einen einzigen Testtreffer; doppelte Storage-Lese-Query, beide Keys als Literale statt `PrefKeys` | 80 | korrigiert
133 | quality | 273–275 | Kill-Zeitpunkte abgeschnitten, Frame-Zeitpunkte gerundet | 25 | korrigiert
134 | quality | 27–28, 514 | Storage-Schlüssel-Literale stehen ohne gemeinsame Konstante im Backend verstreut | 50 | korrigiert
135 | quality | 171, 261 | `pub(crate)`-Sichtbarkeit von parse_match_v5_row / parse_v5_timeline ist ungenutzt | 90 | neu
136 | quality | 103 | Stilles Fehler-Verschlucken an fünf Stellen – 403/429 in Listen- und Account-Phase wird zu leerem `Ok` | 90 | korrigiert
137 | quality | 264–266 | `parse_v5_timeline` klont das komplette Frames- und jedes Events-Array | 45 | bestätigt
138 | quality | 451–457 | DB-Schreibfehler im Detail-Loop werden still verschluckt – Lauf meldet Erfolg mit `synced=0` | 95 | neu
139 | quality | 407–409 | Riot-Fehler im Backfill werden verschluckt, Key- und Rate-Limit-Fehler erscheinen als "aktuell" | 90 | korrigiert
140 | quality | 128–129 | Backend-Fehlertexte für die Nutzer sind nur auf Deutsch und werden roh angezeigt | 60 | korrigiert
141 | quality | 414–437 | Pagination-Schleife zählt `start` falsch bei kurzen Seiten und bricht bei leerer Seite vorzeitig ab | 80 | neu
142 | test-redundancy | 746–779 | Rollback-Test in `riot_api` dupliziert die Transaktions-Tests in `match_history` (bedingt durch F1) | 55 | neu
143 | test-redundancy | 684–687, 734 | `Rejected`-Assertion im Identity-Test ist doppelt gedeckt | 65 | bestätigt
144 | unused-export | 171, 261 | `pub(crate)`-Parser werden nur in der eigenen Datei genutzt – Sichtbarkeit zu weit | 97 | bestätigt
145 | unused-export | 171 | Beide Parser sind `pub(crate)`, werden aber nur in eigener Datei benutzt | 95 | bestätigt

### `crates/companion-backend/src/scoreboard_probe.rs` (36)

146 | backend | 349–368 | Fehler beim Lesen überschreibt den gesamten persistierten Geometrie-Cache | 80 | korrigiert
147 | backend | 154–192 | refresh_geometry hält den State-Lock über DB-Lesen und vollständiges Cache-Parsen | 65 | neu
148 | duplication | 154–192, 322–376 | Scoreboard-Cache-Map wird in scoreboard_probe zweimal komplett gelesen/geparst/geschrieben | 90 | bestätigt
149 | duplication | 380–397 | Geometrie-Fixture `board()` ist identisch mit dem Overlay-Test | 35 | korrigiert
150 | duplication | 380–394 | `ScoreboardGeometry`-Testfixture in zwei Crates wortgleich kopiert | 85 | bestätigt
151 | duplication | 87–95 | Geometrie-Cache wird zweimal identisch gelesen und geparst; `stored`-Muster ist crate-weit verstreut | 70 | korrigiert
152 | duplication | 168–178, 349–358 | Wiederholte Cache-Parse-Sequenzen zu einem lokalen Helfer zusammenfassen | 75 | korrigiert
153 | duplication | 380–395 | Identische Scoreboard-Test-Fixture in backend- und overlay-Tests (jscpd-Paar) | 65 | korrigiert
154 | duplication | 166–178, 349–358, 103–127 | scoreboard_probe.rs wiederholt Cache-Map-Lesen und State-Reset innerhalb der Datei | 85 | korrigiert
155 | duplication | 167–178 | Cache-Datei `CACHE_KEY` wird zweimal identisch geparst; verschachtelter Option-Rückgabewert in `finish` | 80 | bestätigt
156 | duplication | 87–95 | `stored()` + Geometrie-Cache-Parse zweimal in scoreboard_probe (und als `read_value` in Tracker-Schwestern) | 85 | korrigiert
157 | duplication | 38–45 | Patch-`major.minor`-Parsing mehrfach kopiert, zentrale `patch_prefix` wird im Backend nicht genutzt | 60 | korrigiert
158 | duplication | 166–178 | Cache-Lade-/Dekodierlogik ist zweifach dupliziert (Lesen in `refresh_geometry`, Lesen+Schreiben in `finish`) | 90 | bestätigt
159 | duplication | 87–95 | `stored()` dupliziert die `app_state`-Lesequery, die in mehreren Modulen bereits als eigener Helfer existiert | 70 | korrigiert
160 | duplication | 298–311 | Capture-Warteschleife („latest Frame oder Timeout") doppelt — scoreboard_probe vs. Jungle-Kalibrierung | 70 | korrigiert
161 | duplication | 168–179 | Persistierte Scoreboard-Geometrien werden zweimal identisch gelesen (neu) | 75 | neu
162 | duplication | 38–46 | Patch-major.minor-Parsing dreimal implementiert, mit leicht abweichender Strenge | 65 | korrigiert
163 | duplication | 140–148 | Die Schalter-Auswertung für `itemdiff_v1` weicht von Overlay/Gate ab | 60 | korrigiert
164 | duplication | 9 | Storage-Keys als Literale statt `PrefKeys`-Konstanten aus `companion-core` | 45 | neu
165 | duplication | 141 | Storage-Keys `itemdiff_v1`/`overlayHold_v1` hartcodiert statt `companion_core::prefs::keys` | 55 | neu
166 | quality | 154–191 | Fehlendes HUD erzeugt Generations-Churn und Publish-Spam pro Poll; Cache-Lesung unter dem Scoreboard-Lock | 75 | korrigiert
167 | quality | 321–373 | `finish` verschachtelt `Option<Option<…>>` und bettet das Speichern unnötig ein | 55 | bestätigt
168 | quality | 234–261 | `on_key` liest bei jeder globalen Tasten-Kante zwei SQLite-Werte, auch beim Loslassen | 65 | korrigiert
169 | quality | 114–127 | Pro Live-Poll unnötige String-Allokationen in `on_live`/`refresh_geometry` | 60 | korrigiert
170 | quality | 48–85 | Linux-/wasm-Build ohne dead_code-Absicherung für Windows-only-Verbraucher | 70 | korrigiert
171 | quality | 141 | Storage-Key-Literale duplizieren die kanonischen `PrefKeys`-Konstanten aus companion-core | 90 | bestätigt
172 | quality | 87–95 | Die Persistenz-/Cache-Pfade sind ohne einzigen Testtreffer (Coverage-Lücke exakt an F1/F3) | 85 | korrigiert
173 | quality | 154–192 | on_live publiziert bei fehlendem HUD jeden Live-Poll erneut | 85 | korrigiert
174 | quality | 140–152 | DB-Lesefehler fallen still auf „Probe aktiv“, Publish-Fehler werden verworfen | 35 | korrigiert
175 | test-redundancy | 380–397 | Die Test-Geometrie `board()` ist zwischen Backend und Overlay kopiert | 55 | bestätigt
176 | test-redundancy | 380–395 | Scoreboard-Testfixture zwischen Backend und Overlay-Test kopiert | 65 | korrigiert
177 | test-redundancy | 500–512 | Payload-Clear-Test ist weitgehend durch den Game-End-Test abgedeckt | 70 | bestätigt
178 | test-redundancy | 499–511 | Testredundanz beim Payload-Löschsignal | 60 | korrigiert
179 | test-redundancy | 499–511 | Test `scoreboard_unknown_payload_explicitly_clears_previous_geometry` ist durch den Bus-Test praktisch abgedeckt | 60 | bestätigt
180 | unused-export | 20, 97, 113, 215, 233 | Vier `pub fn` und Feld `ProbeState.key` ohne externen Konsumenten verengen | 90 | korrigiert
181 | unused-export | 12–26 | `pub`-Sichtbarkeiten ohne externen Konsumenten — Funktionen und `key`-Feld enger fassbar, Modul/Struktur bleiben `pub` | 70 | korrigiert
