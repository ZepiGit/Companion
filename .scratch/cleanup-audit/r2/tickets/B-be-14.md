# Ticket B-be-14

## Owned paths
- `crates/companion-backend/src/static_data.rs`
- `crates/companion-backend/src/storage.rs`
- `crates/companion-backend/src/updates.rs`
- `crates/companion-backend/src/url.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-14.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-14.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (159 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/static_data.rs` (62)

1 | architecture | 103–116 | data_dragon.rs lädt Champion-Daten parallel zu static_data.rs (Architektur-Doppelung) | 35 | korrigiert
2 | backend | 1378–1390, 1359, 997, 1044, 904, 1327–1… | Synchrone Datei-I/O (inkl. rekursivem Löschen) auf dem Async-Pfad, inkonsistent zum eigenen `read_cached` | 90 | bestätigt
3 | backend | 1378–1389 | Synchrones Schreiben, Serialisieren und Löschen im async-Pfad, Lesen dagegen über `spawn_blocking` | 55 | bestätigt
4 | backend | 346–361 | Doppelte Vollkopien großer JSON-Bäume im Antwortpfad | 30 | bestätigt
5 | backend | 1065–1097 | Die drei Meta-Dokumente werden bei Kaltstart seriell geladen | 40 | bestätigt
6 | backend | 1003–1008 | Evidence-Teile (Plugin + Katalog) werden bei Kaltstart seriell hintereinander geladen | 35 | neu
7 | dead-code | 85–98 | Test-only Wrapper ohne Produktaufrufer (item_db, static_meta, item_db_load, static_meta_load, VersionsCache::versions) | 85 | bestätigt
8 | dead-code | 85–98 | Pub-Wrapper nur für Tests in der Produktions-API | 50 | korrigiert
9 | dead-code | 51–64 | `StaticMeta` (Backend) leitet `Deserialize` ab, wird aber nirgends deserialisiert | 90 | korrigiert
10 | duplication | 177–228, 247–284 | Fallback-Maschine für Item-DB und Static-Meta zweimal gebaut | 85 | bestätigt
11 | duplication | 85–343 | Zwillingspaare `item_db_*` / `static_meta_*` — identischer Fallback-Ablauf zweimal implementiert | 85 | bestätigt
12 | duplication | 34 | `versions.json` wird an vier Stellen unabhängig beschafft, geparst und beschnitten | 70 | korrigiert
13 | duplication | 34, 699–831 | versions.json wird an vier Stellen unabhängig geladen — der VersionsCache gilt nur für static_data | 60 | korrigiert
14 | duplication | 576–583, 1315–1317 | Patch-String-Operationen sind backendweit verstreut — mehr als fünf Teil-Semantiken | 70 | korrigiert
15 | duplication | 1327–1349 | Cache-Dateisystem-Muster (Prune + atomares Schreiben) parallel zu `image_cache.rs` und `recommendations/cache.rs` | 75 | korrigiert
16 | duplication | 457–483 | Plan/ManifestView duplizieren news/failure (inkl. into_load_failure und ManifestView-Literal) | 80 | korrigiert
17 | duplication | 177–229 | Item- und Meta-Ladepfad mit parallelem Kontrollfluss | 50 | korrigiert
18 | duplication | 457–484, 618–642 | `Plan::news/failure` und `ManifestView::news/failure` sind zeilengleich | 90 | bestätigt
19 | duplication | 177–229 | Doppelter Fallback-Ablauf in `item_db_load_with` und `static_meta_load_with` | 60 | bestätigt
20 | duplication | 454–484 | `Plan::news/failure` und `ManifestView::news/failure` bauen dieselben News-/Failure-Werte | 90 | korrigiert
21 | duplication | 34 | versions.json wird viermal separat geholt, obwohl D-57 Dedup verlangt | 60 | korrigiert
22 | duplication | 177–229 | Predecessor-Fallback in `item_db_load_with` und `static_meta_load_with` dupliziert | 60 | bestätigt
23 | duplication | 457–483 | `ManifestNews`-/`LoadFailure`-Konstruktoren für `Plan` und `ManifestView` doppelt | 60 | korrigiert
24 | duplication | 1327–1349, 1378–1391 | Disk-Cache-Primitive (atomar schreiben, alte Einträge prunen) mehrfach gebaut — fester Tmp-Name in static_data | 65 | korrigiert
25 | duplication | 405–423 | Retry-After-Extraktion dreimal inline statt über `FetchError::retry_at` | 85 | korrigiert
26 | duplication | 457–483, 618–641, 653–670 | Doppelte Konstruktion von `ManifestNews`/`FailureReport` in `Plan` und `ManifestView` | 85 | korrigiert
27 | duplication | 470–483 | Dreifach gebaute `LoadFailure`-Konstruktion (`Plan::failure`, `ManifestView::failure`, inline in `plan_of`) | 75 | bestätigt
28 | duplication | 68–81 | Zwei Locale-Abbildungen auf Data-Dragon-Locale mit entgegengesetztem Fallback | 70 | bestätigt
29 | duplication | 1378–1389 | Atomares Schreiben im Cache mehrfach dupliziert; Cache-Variante mit festem Temp-Namen | 70 | korrigiert
30 | duplication | 448–484 | `Plan::news`/`failure` und `ManifestView::news`/`failure` duplizieren die Antwort-Konstruktion | 55 | korrigiert
31 | duplication | 405–419 | Retry-After-Restzeit und FetchError::retry_at in static_data.rs mehrfach selbst berechnet | 80 | bestätigt
32 | duplication | 765–769 | Kleine übersehene Wiederholungen: `ManifestView`-Bau, Retry-After-ms-Umrechnung, Versions-Mismatch-Prüfung | 70 | neu
33 | duplication | 1315–1317 | Patch-Major.Minor-Extraktion und Patch-Validierung mehrfach implementiert | 85 | korrigiert
34 | duplication | 68–80 | Zwei Locale-Abbildungen mit widersprechendem Fallback | 80 | bestätigt
35 | duplication | 1100–1255 | `parse_meta` wiederholt Versionsabgleich und Tabellen-Extraktion je Dokument | 80 | korrigiert
36 | duplication | 37–43 | Manifest-TTL und Fehler-Backoff als Konstanten ein zweites Mal in core definiert | 65 | neu
37 | duplication | 295–318 | item_db_answer und static_meta_answer haben dieselbe Match-Struktur | 35 | korrigiert
38 | duplication | 1327–1350 | Cache-Pruning nach Änderungsdatum zweimal implementiert | 30 | korrigiert
39 | duplication | 295–318 | `item_db_answer` und `static_meta_answer` mit identischer Vierfach-Match-Struktur | 40 | korrigiert
40 | duplication | 68–80 | Locale-Mapping ist zweimal implementiert mit unterschiedlichem Fallback | 55 | bestätigt
41 | duplication | 400–402 | `field_of`-Helfer (backend) dupliziert die `Option`→`Field`-Abbildung in catalog.rs | 80 | neu
42 | duplication | 1315–1317 | Patch-Präfix (`major.minor`) fünfmal implementiert — `patch_of` hier gegen `patch_prefix` in core | 85 | korrigiert
43 | duplication | 52–64 | Backend-`StaticMeta` (rohe `Value`-Tabellen) dupliziert die typisierte Core-Form `assets_url::StaticMeta` | 65 | korrigiert
44 | quality | 295–318 | Positionelle Bool-Parameter und doppeltes Antwort-Gerüst in `item_db_answer`/`static_meta_answer` | 40 | bestätigt
45 | quality | 1100–1258 | `parse_meta` hat 159 Zeilen, drei unabhängige Sektionen und eine doppelte Versionsprüfung | 55 | bestätigt
46 | quality | 1065–1097, 1003–1008 | Unabhängige Dokumente werden sequentiell geladen statt parallel (3× Meta, 2× Evidence) | 80 | korrigiert
47 | quality | 1100–1257 | `parse_meta` ist eine ~155 Zeilen lange Drei-in-eins-Transformation | 70 | korrigiert
48 | quality | 1385–1387, 935–947, 962–1028 | Parallele Loads desselben Dokuments teilen sich denselben Temp-Dateinamen (`write_cached`) | 85 | korrigiert
49 | quality | 1385–1387 | Temp-Dateiname `json.tmp` ist fest; gleichzeitiges Schreiben auf denselben Pfad kann scheitern | 30 | korrigiert
50 | quality | 904 | Magische Zahl `2` (behaltene Patches) an zwei Stellen ohne Konstante | 35 | bestätigt
51 | quality | 997 | Stilles Verschlucken von Fehlern bei Cache-Schreibvorgängen und Serialisierung | 25 | korrigiert
52 | test-redundancy | 1398–1422 | Mehrere Fetch-Testmocks mit ähnlicher Aufgabe | 25 | korrigiert
53 | unused-export | 85–118, 156–175, 232–244, 699–716 | Test-only pub-API: Lade-Wrapper, `VersionsCache::versions`/`manifest` haben keinen Produktaufrufer | 85 | korrigiert
54 | unused-export | 85–118 | Sieben nur von Tests genutzte `pub`-Wrapper ohne Produktaufrufer | 90 | korrigiert
55 | unused-export | 89–118 | Wrapper `item_db`/`static_meta` (plus `VersionsCache::versions`) nur von Tests genutzt | 85 | korrigiert
56 | unused-export | 85–98 | Test-only pub-Wrapper `item_db`, `static_meta`, `VersionsCache::versions` | 75 | korrigiert
57 | unused-export | 88–98, 102–114, 697–712 | Drei `pub`-Convenience-Wrapper ohne Produktaufrufer (`item_db`, `static_meta`, `VersionsCache::versions`) | 75 | korrigiert
58 | unused-export | 85–117 | `item_db`/`static_meta` sind nur Test-Wrapper ohne Produktaufrufer | 92 | bestätigt
59 | unused-export | 156–166 | `item_db_load`/`static_meta_load` (allow_fallback=true) sind test-only `pub`; `*_reply`/`failure_text` deshalb nicht einfach abprivatisierbar | 75 | korrigiert
60 | unused-export | 609–670 | `VersionsCache::versions` nur von Tests genutzt; Sichtbarkeits-Sweep der Manifest-Typen inkonsistent angegeben | 80 | korrigiert
61 | unused-export | 846–850 | `clear_version_cache` und `clear_evidence_cache` sind öffentliche Test-Hooks in der Produktionsdatei | 70 | bestätigt
62 | unused-export | 609–613, 645–651, 715–716 | `ManifestView`, `ManifestFailure` und `VersionsCache::manifest` sind unnötig `pub` | 85 | korrigiert

### `crates/companion-backend/src/storage.rs` (67)

63 | architecture | 230–239 | Privater `StorageChange`-Typ dupliziert `AppStorageChangedPayload` aus companion-ipc | 85 | korrigiert
64 | architecture | 464–470 | Busy-Poll-API `is_initialized`/`init_error` nur für die Warte-Schleife in inproc (Beobachtung) | 45 | korrigiert
65 | dead-code | 289–331 | Altwert-Import aus localStorage ist in der Produktion unerreichbar | 85 | korrigiert
66 | dead-code | 291–331 | Legacy-Import-Parameter von `import_legacy` sind produktseitig tot | 70 | korrigiert
67 | dead-code | 291–331 | Legacy-Import-Pfad ist produktiv tot — kein produktiver Sender liefert mehr Daten | 82 | korrigiert
68 | dead-code | 289–331 | Legacy-localStorage-Import im Produkt unerreichbar | 60 | korrigiert
69 | dead-code | 291–331 | Legacy-Import-Schreibzweig im ausgelieferten Pfad nicht erreichbar | 60 | korrigiert
70 | docs | 289–290 | Doc-Kommentare beschreiben die Tauri-Ära und ein Block ist doppelt | 90 | korrigiert
71 | docs | 289–290 | Veraltete Tauri- und ui-Verweise sowie Doppel-Doku in storage.rs | 95 | korrigiert
72 | docs | 761–768 | Doppelter Doc-Kommentar und veraltete Tauri-Verweise in storage.rs | 95 | korrigiert
73 | docs | 761–768 | Doppelter Doc-Kommentar an `redacted_snapshot` | 95 | bestätigt
74 | docs | 761–768 | Doppelter Doc-Absatz bei `redacted_snapshot` und gemischter Kommentarstil bei `SECRET_STORAGE_KEYS` | 95 | bestätigt
75 | docs | 289–290 | Veraltete „Tauri shell“-Verweise und doppelter Doc-Absatz in storage.rs | 90 | korrigiert
76 | docs | 762–769, 290, 342–346, 779, 792 | Doc-Kommentar zu `redacted_snapshot` doppelt vorhanden, „Tauri shell“-Verweise veraltet | 90 | bestätigt
77 | docs | 5–8 | Veraltete Verweise auf entfernte Tauri-Shell und `ui/main.js` | 90 | korrigiert
78 | duplication | 476–502 | Vier nahezu identische Timeline-Cache-Funktionen | 85 | korrigiert
79 | duplication | 476–503, 505–518, 521–550, 644–657 | Timeline-Caches (LCU v5 und Riot-V5) sind zeilenidentische Klone bis auf den Tabellennamen | 95 | bestätigt
80 | duplication | 476–519 | Vier Timeline-Cache-Methoden sind bis auf den Tabellennamen identisch | 90 | korrigiert
81 | duplication | 476–517 | Timeline-Cache für LCU und V5 als Zwillingsmethoden | 85 | bestätigt
82 | duplication | 476–520, 521–565, 644–657 | LCU- und V5-Timeline-Cache sind zeilenidentische Duplikate | 93 | korrigiert
83 | duplication | 262–273 | Zentraler Lesezugriff auf `app_state` fehlt — identische SQL-Query in sieben Modulen wiederholt | 90 | korrigiert
84 | duplication | 476–548 | LCU- und V5-Timeline-Cache sind identische Kopien bis auf den Tabellennamen | 90 | korrigiert
85 | duplication | 476–517 | Timeline-Cache je zweimal kopiert (LCU und V5, Schreiben und Lesen) | 80 | bestätigt
86 | duplication | 476–518, 521–554, 644–657 | LCU- und V5-Timeline-Cache sind zeilenidentische Parallelimplementierungen | 95 | korrigiert
87 | duplication | 476–501, 505–519, 521–554, 644–656 | Timeline-Cache für LCU und V5 als Copy-Paste dupliziert | 90 | bestätigt
88 | duplication | 476–518, 521–550, 644–657 | LCU- und V5-Timeline-Cache sind zeilenidentische Duplikate | 90 | korrigiert
89 | duplication | 355–365 | Publish-Closures und Verbindungs-Boilerplate im Schreibpfad doppelt | 70 | korrigiert
90 | duplication | 348–366 | Upsert-SQL und Publish-Closures mehrfach kopiert, uneinheitliche Fehlertexte | 70 | korrigiert
91 | duplication | 574, 596 | `app_state`-Lese-Boilerplate in sechs Backend-Modulen wiederholt (Anker: storage.rs) | 85 | neu
92 | duplication | 386–388, 605–607, 627–629 | Identisches Upsert-SQL dreimal in storage.rs (set_and_notify, import_entries, Secret-Restore) | 85 | korrigiert
93 | duplication | 388, 607, 629, 574 | Upsert-SQL dreifach und `app_state`-Lesen zweifach ausgeschrieben | 70 | korrigiert
94 | duplication | 348–365 | Schreibpfad-Boilerplate: Upsert dreimal, Publish-Closure zweimal, Init-Fehlertext siebenmal | 70 | korrigiert
95 | duplication | 230–239 | `StorageChange` dupliziert `companion_ipc::AppStorageChangedPayload` | 85 | korrigiert
96 | duplication | 348–366, 405–423 | Publish-Closure in `set_and_publish`/`remove_and_publish` doppelt — kleiner gemeinsamer Helfer fehlt | 95 | bestätigt
97 | duplication | 977–981, 1216–1220 | Migrations-Seeding-Schleife in zwei Tests dupliziert (take(7) vs. take(10)) | 80 | neu
98 | duplication | 355–365 | Zwei fast identische Publish-Closures für Set und Remove | 90 | korrigiert
99 | duplication | 975–985, 1214–1231, 1034 | Migrations-Test-Boilerplate dreimal ausgeschrieben (neu) | 80 | neu
100 | duplication | 974–980, 1214–1231 | Migrations-Präfix-Aufbau in den v8-/v11-Tests doppelt implementiert | 80 | neu
101 | duplication | 823–827 | Test-Helfer `memory_storage()` in mehreren Dateien kopiert bzw. inline wiederholt | 75 | korrigiert
102 | duplication | 235–241 | Privater StorageChange im Backend parallel zum ipc-Payload | 75 | neu
103 | duplication | 348–366, 405–423 | Publish-Closures in `set_and_publish`/`remove_and_publish` dupliziert | 85 | neu
104 | duplication | 313, 386–389, 605–608, 627–630 | Upsert-SQL für `app_state` gestreut (DO NOTHING / DO UPDATE / Restore) | 85 | korrigiert
105 | duplication | 355–365, 411–422 | Publish+Warn-Block in set_and_publish und remove_and_publish dupliziert | 85 | neu
106 | duplication | 977–982, 1216–1221 | Test-Helfer zum Bauen einer Pre-Migration-DB zweimal implementiert | 85 | korrigiert
107 | duplication | 269, 299, 384, 434, 447, 456, 564 | „Nicht initialisiert“-Fehlerstring und Lock-Prolog wiederholt (Textvariante vor Angleichung klären) | 85 | korrigiert
108 | duplication | 387–388 | Upsert-SQL dreimal wiederholt | 65 | korrigiert
109 | duplication | 348–364, 405–421, 269 | Publish-Closures identisch, Lock-Fehlermeldung inkonsistent | 70 | korrigiert
110 | duplication | 977–982 | Migrationsschleife in zwei Tests kopiert | 85 | korrigiert
111 | duplication | 788 | Secret-Key-Literale doppelt geführt | 80 | korrigiert
112 | duplication | 788, 596, 611 | Secret-Storage-Keys als String-Literale statt PrefKeys-Konstanten aus companion-core | 90 | korrigiert
113 | quality | 296–299 | Wiederholter Connection-Lock-Block mit zwei verschiedenen Fehlermeldungen | 75 | korrigiert
114 | quality | 758–769 | Doppelt übernommener Doc-Kommentar bei `redacted_snapshot` (Mini-Duplikat, Kosmetik) | 100 | bestätigt
115 | quality | 6–8, 289–290, 342–346, 761–768, 783, 792 | Veralteter Tauri-/Shell-/`ui/main.js`-Kommentarstand und doppelter Doc-Absatz in `storage.rs` | 90 | korrigiert
116 | quality | 299, 384, 434, 447, 456, 564, 759–768 | Wiederholte Fehlermeldung und dupliziertes Doc-Kommentar in storage.rs | 90 | korrigiert
117 | quality | 521–548 | V5-Timeline-Cache hat keinen Unit-Test | 90 | bestätigt
118 | quality | 245–755 | Fehler-Mapping und „nicht initialisiert“-Literal vielfach wiederholt | 65 | korrigiert
119 | quality | 1013–1028 | Schema-Reopen-Test nutzt festen Temp-Pfad ohne Prozess-/Zeitqualifier | 60 | korrigiert
120 | quality | 1013–1029 | Fester Dateiname im Reopen-Test | 35 | bestätigt
121 | quality | 944 | Roher `.lock().unwrap()` im Timeline-Test statt `lock_recover` | 85 | neu
122 | test-redundancy | 1159–1172, 1386–1395 | Zwei Tests mit überlappender Abdeckung | 30 | korrigiert
123 | test-redundancy | 1130–1156 | Zwei Tests prüfen, was ein anderer Test bereits abdeckt | 60 | korrigiert
124 | test-redundancy | 1385–1395 | Testredundanz: `replace_import_derives_inhibitor_settings_from_imported_timers` | 55 | korrigiert
125 | test-redundancy | 1131, 1159, 1178 | Drei Riot-Key-Tests mit überlappendem Verhalten (Kandidat, keine Entfernung empfohlen) | 20 | korrigiert
126 | unused-export | 276 | cfg(test)-Helfer `initialize_in_memory`/`test_connection` brauchen nur crate-interne Sichtbarkeit | 85 | korrigiert
127 | unused-export | 276, 691 | Test-Helfer sind `pub` statt crate-intern — ohne jeden externen Aufrufer | 94 | korrigiert
128 | unused-export | 274–278 | Test-Helfer mit `pub` statt `pub(crate)` | 85 | korrigiert
129 | unused-export | 276, 691, 769, 780, 793 | `pub`-Sichtbarkeit ohne Produkt-Aufrufer außerhalb der Crate | 95 | bestätigt

### `crates/companion-backend/src/updates.rs` (20)

130 | dead-code | 94–108 | Ungelesene JSON-Felder `assetUrl` und `current` im Update-Ergebnis | 85 | korrigiert
131 | dead-code | 99–126, 256–282 | `assetUrl` wird gesetzt, aber nirgends gelesen – `first_windows_asset` und sein Test sind toter Codepfad | 90 | korrigiert
132 | docs | 6–8 | Dateikopf-Kommentar behauptet ein privates Repo – der Update-Check ist längst aktiv | 85 | neu
133 | docs | 129–131 | Doc-Kommentar zu `valid_release_url` nennt `check_update` als einzige Quelle, ist aber veraltet | 85 | bestätigt
134 | docs | 99–103 | Verweis "See README (Distribution)" zeigt auf einen nicht vorhandenen README-Abschnitt | 75 | korrigiert
135 | duplication | 50–58 | CI-Build-Nummer wird in Backend und App mit zwei Semantiken gelesen/formatiert (`LOLCOMPANION_BUILD_NUMBER`) | 65 | korrigiert
136 | duplication | 21–25 | Kanonische Repo-URL ist in zwei Crates hartcodiert (backend `REPO` vs. app `CANONICAL_REPOSITORY_URL`) | 75 | korrigiert
137 | duplication | 21 | Kanonischer Repository-Slug hartcodiert in Backend und App (plus Cargo-Metadaten) | 90 | korrigiert
138 | duplication | 21 | Repo-Identität steht als Literal in backend `REPO` und im App-Crate `CANONICAL_REPOSITORY_URL` | 65 | korrigiert
139 | duplication | 14–16 | Produkt-User-Agent an zweiter Stelle hartcodiert und veraltet (`LoLCompanion/0.2 …`) | 55 | korrigiert
140 | duplication | 18–21 | Repo-Name an mehreren Stellen getrennt hart kodiert | 40 | korrigiert
141 | duplication | 21 | Repo-URL-Literal ist in zwei Crates dupliziert (`REPO` vs. `CANONICAL_REPOSITORY_URL`) | 65 | neu
142 | quality | 70–75 | Doppeltes "kein Update"-Signal und redundante Leere-Prüfung in `check_update`/`latest_release` | 65 | bestätigt
143 | quality | 70–76 | `check_update` schluckt jeden Fehler kommentarlos — Fehlersuche im Update-Check ist unmöglich | 80 | korrigiert
144 | quality | 135–140 | `valid_release_url` allokiert pro Aufruf ein `format!`-Präfix — im Asset-Loop mehrfach | 70 | korrigiert
145 | quality | 50–58 | Build-Nummer-Zweig von `installed_release` ungetestet, Test dupliziert die Produktionslogik | 75 | korrigiert
146 | test-redundancy | 285–295 | Test `the_user_agent_and_the_installed_release_carry_the_callers_version` dupliziert Verzweigung von `installed_release` | 70 | korrigiert
147 | test-redundancy | 285–295 | Test für installed_release kopiert die Implementierungslogik statt sie zu prüfen | 70 | korrigiert
148 | test-redundancy | 285–295 | Test dupliziert die Produktionslogik von `installed_release` statt sie unabhängig zu prüfen | 70 | korrigiert
149 | test-redundancy | 50–58 | Test für installed_release spiegelt die Implementierung | 65 | korrigiert

### `crates/companion-backend/src/url.rs` (10)

150 | architecture | 9 | Zwei Importpfade für `url_encode` | 30 | korrigiert
151 | architecture | 9 | url_encode ist über zwei Importpfade erreichbar (Re-Export-Migrationsrest) | 75 | korrigiert
152 | architecture | 3–9 | url_encode über Re-Export in local_http doppelt erreichbar (Re-Export-Rest) | 90 | bestätigt
153 | architecture | 1 | `url_encode` über zwei Importpfade erreichbar; Modul-Doku veraltet | 55 | bestätigt
154 | dependency | 3–25 | Handgeschriebener Prozent-Encoder, obwohl `percent-encoding` bereits transitiv im Lockfile liegt (optional) | 35 | korrigiert
155 | duplication | 9–25 | Zwei Percent-Encoding-Implementierungen mit unterschiedlichem Allowlist (backend `url_encode` vs. core `encode_uri_component`) | 85 | korrigiert
156 | duplication | 9–25 | Zwei Prozent-Encoder mit gleicher Schleife in backend und core | 45 | korrigiert
157 | duplication | 9–25 | Zwei Prozent-Encoder mit unterschiedlichem Unreserved-Set | 30 | bestätigt
158 | duplication | 9–25 | Zwei Percent-Encoding-Schleifen mit unterschiedlichen Unreserved-Sets (backend `url_encode` vs. core `encode_uri_component`) | 80 | korrigiert
159 | unused-export | 9 | `url_encode` ist zu weit sichtbar (`pub` statt `pub(crate)`) – gleiches Muster bei `check_update`/`open_release` | 92 | korrigiert
