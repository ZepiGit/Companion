# Ticket B-be-10

## Owned paths
- `crates/companion-backend/src/recommendations/cache.rs`
- `crates/companion-backend/src/recommendations/deeplol.rs`
- `crates/companion-backend/src/recommendations/mod.rs`
- `crates/companion-backend/src/recommendations/normalize.rs`
- `crates/companion-backend/src/recommendations/opgg.rs`
- `crates/companion-backend/src/recommendations/probuilds.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-10.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-10.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (148 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/recommendations/cache.rs` (20)

1 | architecture | 33 | `write_snapshot`-Hook in `RecCache`/`PersistJob` existiert nur für einen Test | 70 | korrigiert
2 | docs | 93–95 | Kommentare zu Parse.bot-TTL (12 h) beschreiben einen Aufrufer, den es nicht mehr gibt | 90 | bestätigt
3 | docs | 92–94 | Kommentare in cache.rs beschreiben entfernte Parse.bot-Quelle und 12-h-TTL | 90 | bestätigt
4 | docs | 59–62 | Veraltete Parse.bot-Kommentare in `cache.rs` | 90 | bestätigt
5 | duplication | 345–763 | Cache-Tests wiederholen Setup und einen identischen wait_until/gated-write-Harnisch (auch gegen mayhem.rs) | 85 | korrigiert
6 | duplication | 345–346, 372–373, 394–395, 431–432, 577… | Wiederholtes Temp-Datei-Setup/Teardown in den Cache-Tests | 90 | bestätigt
7 | duplication | 345–350 | Test-Aufbau in cache.rs ist mehrfach dupliziert (jscpd-Paare) und Doppel-Imports | 50 | korrigiert
8 | duplication | 563–571 | Test-Helfer `wait_until` und Stall-Writer in cache.rs und mayhem.rs dupliziert | 85 | korrigiert
9 | duplication | 563–573 | Testhelfer `wait_until` identisch in `cache.rs` und `mayhem.rs` dupliziert (neu) | 70 | neu
10 | duplication | 563–571 | Test-Helfer `wait_until` ist in cache.rs und mayhem.rs textgleich | 85 | korrigiert
11 | duplication | 74–79 | `now_secs`-Muster inline in augment_provider statt Helfer | 70 | korrigiert
12 | duplication | 50–55 | Atomares Schreiben in fünf Varianten, nur eine mit fsync | 50 | korrigiert
13 | duplication | 263–275 | cache_get_ttl und cache_get_stale sind dieselbe Funktion mit/ohne Filter | 85 | bestätigt
14 | duplication | 52–55 | mayhem.rs schreibt Cache-Datei nicht-atomar, cache.rs hat write_atomic — Konsolidierung prüfen | 50 | korrigiert
15 | duplication | 52–55, 563–573 | Zwei parallele Persistenzmaschinen (RecCache vs. MayhemTiers) inkl. kopierter Testhelfer | 85 | korrigiert
16 | quality | 563–573, 345 | Cache-Test-Harness dupliziert Helfer und nutzt feste globale Temp-Pfade | 90 | korrigiert
17 | quality | 263–275, 227–235 | Jeder Cache-Lesezugriff klont das komplette `Value` unter gehaltenem Lock; Persistenz serialisiert die ganze Map | 70 | korrigiert
18 | quality | 17, 84, 155, 263, 271, 277 | Sichtbarkeiten in cache.rs sind weiter als nötig (`pub`, `pub(crate)` statt `pub(super)`) | 75 | korrigiert
19 | test-redundancy | 563–571 | Test-Helfer `wait_until` doppelt, Gate-/Stall-Writer ähnliches Muster, Temp-Pfad-Setup wiederholt | 65 | korrigiert
20 | unused-export | 18 | `RecCache.map` ist `pub(super)`, wird aber außerhalb von `cache.rs` nur in `deeplol.rs`-Tests gelesen | 85 | korrigiert

### `crates/companion-backend/src/recommendations/deeplol.rs` (25)

21 | dead-code | 297–308 | favored/counters-Retain in deeplol_matchups ist wirkungslos | 95 | bestätigt
22 | dead-code | 297–308 | Zwei `retain`-Aufrufe in `deeplol_matchups` entfernen nie etwas | 92 | korrigiert
23 | dead-code | 297–304 | `favored`/`counters`-`retain` in `deeplol_matchups` ist wirkungslos (No-Op) | 80 | neu
24 | dead-code | 264–266 | ARAM-Zweig in deeplol_matchups ist im Produktpfad unerreichbar | 95 | korrigiert
25 | dead-code | 263–266 | ARAM-Guard in `deeplol_matchups` ist über den einzigen Aufruf unerreichbar | 85 | korrigiert
26 | dead-code | 264–266 | ARAM-Zweig in deeplol_matchups ist unerreichbar und redundant | 80 | korrigiert
27 | duplication | 7–27 | Positions-/Lane-Vokabular wird in mehreren Provider-Dateien parallel nachgebaut | 60 | korrigiert
28 | duplication | 32–73 | Data-Dragon-`versions.json` wird an vier Stellen eigenständig gefetcht; Major.Minor-Ableitung dreifach handgeschrieben | 70 | korrigiert
29 | duplication | 32–77 | versions.json vierfach geladen und Major.Minor-Extraktion mehrfach implementiert (Data Dragon) | 70 | korrigiert
30 | duplication | 32–37 | Versionslisten-Fetch (ddragon `versions.json`) vierfach, davon einmal im Scope hardcodiert | 55 | korrigiert
31 | duplication | 266–340 | Matchup-Aufbereitung (Top-8 favored/counters, Sortierung nach Spielen) in deeplol und opgg getrennt implementiert | 65 | korrigiert
32 | duplication | 32–77 | Die Liste versions.json wird an vier Stellen geladen und geparst | 45 | korrigiert
33 | duplication | 263–330 | Matchup-Hülle (favored/counters/matchups) in deeplol parallel zu opgg-Envelope | 45 | korrigiert
34 | duplication | 287–309 | `deeplol_matchups`: tote Retain-Schleifen und duplizierte Envelope-Logik zu `opgg::matchup_envelope` | 90 | korrigiert
35 | duplication | 7–27 | Lane-/Positions-Mappings als drei getrennte Tabellen über denselben fünf kanonischen Positionen | 60 | korrigiert
36 | duplication | 104 | Tier-Encoding `replace('+', "%2B")` doppelt | 55 | korrigiert
37 | duplication | 104 | `%2B`-Escaping des Tier-Strings an zwei Stellen handgeschrieben statt über einen gemeinsamen Helfer | 75 | korrigiert
38 | quality | 299–308 | Zwei retain()-Aufrufe in deeplol_matchups sind No-Ops | 90 | bestätigt
39 | quality | 299–308 | Tote `retain`-Schleifen in `deeplol_matchups` (No-Op-Filter nach Dedup) | 95 | korrigiert
40 | quality | 281, 316 | Magische Schwelle `150` zweimal hartkodiert (Matchup-Mindestgames) | 90 | bestätigt
41 | test-obsolete | 410–411 | Test pinnt Lesepfad für Legacy-Schlüssel "auto:v3:ddg" ohne Produzenten | 70 | korrigiert
42 | test-redundancy | 457–458 | Doppelte deeplol_tier-Assertions im Test | 85 | bestätigt
43 | test-redundancy | 457–458 | Redundante Assertions im deeplol-Gold-Test | 85 | korrigiert
44 | test-redundancy | 457–462 | Doppelte Testassertions zur Deeplol-Tier-Abbildung | 70 | korrigiert
45 | test-redundancy | 457–458 | Doppelte Tier-Assertions in zwei Tests (nur `deeplol_tier`, übrige sind abgedeckt) | 90 | bestätigt

### `crates/companion-backend/src/recommendations/mod.rs` (8)

46 | docs | 38–39 | Dokumentation in mod.rs widerspricht der Implementierung zu Synergien | 90 | bestätigt
47 | duplication | 79 | `skill_letter` existiert zweifach — `normalize.rs` (mit `"?"`-Platzhalter) und eigenes `Option`-Duplikat in mobalytics_direct.rs | 70 | neu
48 | duplication | 85 | `pub use transport::http` — Singleton-Wrapper um `crate::http::external(12s)` existiert doppelt zur Client-Fabrik | 70 | korrigiert
49 | unused-export | 78 | OPGG_REGIONS ist außerhalb von normalize.rs ungenutzt (Re-Export wirkungslos) | 85 | korrigiert
50 | unused-export | 78 | OPGG_REGIONS-Re-Export ohne externen Nutzer | 80 | korrigiert
51 | unused-export | 78 | `pub use normalize::OPGG_REGIONS` ohne Produktnutzer außerhalb von normalize.rs | 90 | bestätigt
52 | unused-export | 78 | Re-Export OPGG_REGIONS in mod.rs hat keinen Verbraucher | 95 | korrigiert
53 | unused-export | 78 | `OPGG_REGIONS` ist über `mod.rs` re-exportiert, wird aber nirgends extern benutzt | 85 | korrigiert

### `crates/companion-backend/src/recommendations/normalize.rs` (32)

54 | backend | 174 | Numerisches `metadata.population` wird von `source_context` als String gelesen und fällt immer auf den Fallback zurück | 90 | korrigiert
55 | dead-code | 185 | `fallbackMode`-Guard in `candidate_compatible` hat keinen Produzenten mehr | 90 | bestätigt
56 | dead-code | 185 | fallbackMode-Guard in candidate_compatible hat keinen Produzenten mehr | 65 | korrigiert
57 | dead-code | 287–288 | Redundante Trends-Bedingung in describe_sections | 95 | bestätigt
58 | duplication | 346–412 | Kanonische Rank-Normalisierung ist sechsmal implementiert — die Eingabe-Normalisierung (trim/lowercase/Fallback) ist uneinheitlich | 80 | korrigiert
59 | duplication | 128–131 | Patch-Versionen (`major.minor`) werden an mindestens fünf validierenden Stellen unabhängig geparst, mit divergierenden Akzeptanzregeln | 85 | korrigiert
60 | duplication | 414–425 | ID-Listen-Parsing (`ids_vec`/`ids_of`/`ids`) dreimal mit Providerspezifika | 60 | bestätigt
61 | duplication | 6–23 | Die 12/13-Regionen-Liste ist dreimal kodiert (OPGG_REGIONS vs. Mobalytics REGIONS vs. Lolalytics region_code) | 82 | bestätigt
62 | duplication | 128–131 | Patch-Aufspaltung (`major.minor`) und Patch-Parsing an mehreren Stellen von Hand | 70 | korrigiert
63 | duplication | 335–344 | Slug-Normalisierung (lowercase + MonkeyKing-Sonderfall) in mehreren Dateien nachgebaut | 60 | korrigiert
64 | duplication | 427–436 | Skill-Buchstaben-Mapping `1/2/3/4 → Q/W/E/R` existiert dreimal mit drei verschiedenen Unbekannt-Semantiken | 85 | korrigiert
65 | duplication | 333–343 | Champion-Slug-Normalisierung mit MonkeyKing-/Renata-Sonderfällen ist zweimal implementiert — und die Kopien widersprechen sich | 80 | korrigiert
66 | duplication | 428–437 | `skill_letter` existiert zweimal mit leicht abweichender Semantik | 85 | korrigiert
67 | duplication | 414–424 | Drei Helfer für „JSON-Wert → Vec<i64>-ID-Liste" mit divergierenden Filterregeln (ids_vec / ids_of / ids) | 70 | neu
68 | duplication | 427–437 | `skill_letter` existiert zweimal mit unterschiedlicher Unbekannt-Semantik | 75 | korrigiert
69 | duplication | 428–436 | skill_letter doppelt implementiert (normalize vs. mobalytics_direct) | 85 | korrigiert
70 | duplication | 428–436 | `skill_letter` ist zweimal implementiert, mit unterschiedlichem Verhalten bei Unbekanntem | 65 | bestätigt
71 | duplication | 128–131 | Patch-Version „major.minor“ als Zahlenpaar dreifach inline geparst | 80 | korrigiert
72 | duplication | 427–436 | `skill_letter` zweimal mit unterschiedlicher Fehlersemantik | 80 | korrigiert
73 | duplication | 387–412 | Deeplol-Tier-Zuordnung doppelt, mit unerreichbarem Zweig und doppelten Testasserts | 65 | korrigiert
74 | duplication | 335–343 | MonkeyKing-Slug-Alias in lolalytics_direct kopiert | 45 | neu
75 | duplication | 34–39 | Queue-zu-Mode-Abbildung SR→RIFT zweimal in normalize.rs | 75 | korrigiert
76 | duplication | 286–287 | Redundante trends-Bedingung in describe_sections (von section_present bereits abgedeckt) | 95 | neu
77 | quality | 287–288 | Redundante `trends`-Bedingung in `describe_sections` | 95 | bestätigt
78 | quality | 345–348 | Zentraler Rate-Helfer heißt `f` – Ein-Zeichen-Name in geteilter Normalisierungsdatei | 80 | korrigiert
79 | quality | 174 | Numerisches `metadata.population` wird in `source_context` still verworfen | 50 | korrigiert
80 | test-redundancy | 496–512 | `deeplol_tier_mapping` (normalize.rs) dupliziert `deeplol_gold_maps_to_emerald_bucket_and_context` (deeplol.rs) | 85 | korrigiert
81 | test-redundancy | 497–511 | Deeplol-Tier-Assertions doppelt getestet (Lauf-1-F5) | 60 | bestätigt
82 | unused-export | 7 | `OPGG_REGIONS` ist als `pub` re-exportiert, hat aber keinen externen Konsumenten | 95 | bestätigt
83 | unused-export | 7–9 | OPGG_REGIONS ist `pub` re-exportiert, hat aber keinen Konsumenten außerhalb seiner Datei | 95 | bestätigt
84 | unused-export | 7–9 | Ungenutzter Re-Export `OPGG_REGIONS` | 90 | korrigiert
85 | unused-export | 7 | `OPGG_REGIONS` und `normalize_region` unnötig `pub` exportiert | 95 | korrigiert

### `crates/companion-backend/src/recommendations/opgg.rs` (46)

86 | architecture | 294 | distinct_item_builds ist pub(crate), wird aber nur in opgg.rs genutzt | 85 | bestätigt
87 | dead-code | 68–80 | Unerreichbarer MAYHEM-Zweig in `opgg_mode_url` | 75 | korrigiert
88 | dead-code | 68–80, 850–856 | MAYHEM-Zweig in `opgg_mode_url` ist in der Produktion nicht erreichbar (samt Test) | 85 | korrigiert
89 | docs | 696–698 | Doku-Kommentar an falschem Test; redundanter Import im Testmodul | 75 | korrigiert
90 | docs | 696–699 | Doc-Kommentar über falschem Test | 85 | bestätigt
91 | docs | 696–699 | Doc-Kommentar am falschen Test | 90 | bestätigt
92 | docs | 767–775 | Testname widerspricht der Assertion | 80 | bestätigt
93 | duplication | 15–25, 90–111, 562–575 | Slug-Kandidaten-Wiederholungsschleife in opgg.rs dreimal und in probuilds.rs einmal handgestrickt | 80 | korrigiert
94 | duplication | 116–144 | Next.js-Flight-/Apollo-Extraktion zweimal implementiert (opgg.rs vs. season_archive.rs) | 70 | korrigiert
95 | duplication | 116–144 | Next-Flight-Chunk-Extraktion zweimal implementiert (opgg vs. season_archive) | 65 | korrigiert
96 | duplication | 116–144 | Zwei Next-Flight-Chunk-Decoder mit unterschiedlicher Toleranz | 60 | bestätigt
97 | duplication | 116–140 | Zwei Parser für denselben Next-Flight-Stream (op.gg Mayhem und Saison-Archiv) | 75 | korrigiert
98 | duplication | 15–26 | Slug-Kandidaten-Schleife in fünf Varianten | 45 | korrigiert
99 | duplication | 15–26 | Slug-Kandidaten-Schleife fünfmal ausgeschrieben | 45 | korrigiert
100 | duplication | 15–26 | Slug-Kandidaten-Schleife mehrfach dupliziert, aber nur teilweise vereinheitlichbar | 40 | korrigiert
101 | duplication | 654–671 | Matchup-Envelope-Sortierung in opgg.rs und deeplol.rs doppelt | 40 | neu
102 | duplication | 498–508 | „Late-Items sammeln und deduplizieren"-Schleife in opgg.rs und blitz.rs mehrfach handgestrickt | 55 | neu
103 | duplication | 15–26 | Slug-Kandidaten-Schleife fünfmal mit abweichender Fehlerbehandlung | 50 | korrigiert
104 | duplication | 257–268 | Item-Set-Identität an drei Stellen getrennt berechnet | 40 | korrigiert
105 | duplication | 498–507 | „Late-Items dedupliziert sammeln“ bei op.gg und blitz nachgebaut | 85 | korrigiert
106 | duplication | 431 | Win-Rate-Formel viermal kopiert, opgg_normalize ist 146 Zeilen lang | 75 | korrigiert
107 | duplication | 593–594, 660–665 | Sortieren + Truncieren nach winRate/games in `matchup_envelope` und `opgg_synergies` wiederholt | 75 | korrigiert
108 | duplication | 431 | Win-Rate-Formel `win / max(play, 1)` viermal in opgg.rs | 35 | korrigiert
109 | duplication | 431 | Win-Rate-Formel viermal in opgg.rs, abweichende Validierung in distinct_item_builds | 70 | korrigiert
110 | duplication | 431, 448, 492, 639 | Winrate-Formel `f(win) / f(play).max(1.0)` viermal inline in opgg.rs | 90 | korrigiert
111 | duplication | 431 | Winrate-Bruchrechnung `f(win)/f(play).max(1.0)` viermal im selben Normalizer | 90 | korrigiert
112 | quality | 345–350 | Überflüssige Duplikat-Prüfung vor dem Overlap-Gate in `distinct_item_builds` | 90 | bestätigt
113 | quality | 190–192 | `parse_opgg_mayhem_page` nutzt in Durchlauf 1 eine leere Map; Erfolgspfad ungetestet | 35 | bestätigt
114 | quality | 294 | `distinct_item_builds` ist `pub(crate)`, wird aber nur in opgg.rs selbst benutzt | 95 | bestätigt
115 | quality | 294 | `pub(crate)`-Sichtbarkeit von distinct_item_builds breiter als nötig | 90 | bestätigt
116 | quality | 189–192 | Leer-Map im ersten Flight-Walk unkommentiert und irreführend benannt | 40 | korrigiert
117 | quality | 190–192 | Leere Referenz-Tabelle im ersten `walk_flight`-Lauf — wahrscheinlich Absicht, aber undokumentiert | 45 | korrigiert
118 | quality | 659–665 | `matchup_envelope` klont die volle Matchup-Liste zweimal komplett | 45 | korrigiert
119 | quality | 476–486 | Skill-Order-Fallback nur durch Live-Test abgedeckt | 85 | bestätigt
120 | quality | 38–52 | AUTO-Lane-Auswahl und Synergy-Filter in Netzwerkfunktionen ohne Test | 75 | korrigiert
121 | quality | 501 | Magische Zahl 8 (Listenlänge) ohne Konstante | 40 | bestätigt
122 | quality | 190 | Lesbarkeit von parse_opgg_mayhem_page | 50 | korrigiert
123 | quality | 628–646 | Beobachtung: Matchups ohne Mindeststichprobe | 25 | korrigiert
124 | quality | 237–272 | Mayhem-Parser-Erfolgspfad ohne Offline-Test | 80 | neu
125 | quality | 116–144 | Stilles Schlucken fehlerhafter Flight-Zeilen in flight_values | 35 | neu
126 | test-redundancy | 900–914 | Teilredundanz zwischen zwei Live-Tests für ARAM/ARENA | 40 | korrigiert
127 | test-redundancy | 900–913, 869–888 | Zwei Live-Tests für `opgg_aram` (ARAM/ARENA) überlappen teilweise | 50 | korrigiert
128 | unused-export | 294 | `distinct_item_builds` ist `pub(crate)`, wird aber nur in der eigenen Datei genutzt | 95 | bestätigt
129 | unused-export | 397 | `opgg_normalize` ist `pub(super)`, extern nur für Tests gebraucht | 85 | bestätigt
130 | unused-export | 294 | `distinct_item_builds` ist `pub(crate)`, wird aber nur in opgg.rs genutzt | 85 | korrigiert
131 | unused-export | 294 | `distinct_item_builds` ist `pub(crate)`, wird aber nur in opgg.rs selbst benutzt | 93 | bestätigt

### `crates/companion-backend/src/recommendations/probuilds.rs` (17)

132 | architecture | 19–23 | Single-Flight-Muster an neun Stellen, zweite Cache-Prüfung je Provider verschieden | 30 | korrigiert
133 | dead-code | 79 | `champion_id == 0`-Sonderpfad in `probuildstats()` wird produktiv nie ausgelöst | 65 | korrigiert
134 | dead-code | 79 | Unerreichbarer `champion_id == 0`-Zweig in probuildstats | 55 | neu
135 | dead-code | 79 | Dead-Branch `\|\| champion_id == 0` im probuildstats-Filter — ID 0 ist produktiv nicht erreichbar | 65 | korrigiert
136 | duplication | 10–38 | Single-Flight/Cache/Stale-Gerüst um Provider-Fetches kopiert | 80 | korrigiert
137 | duplication | 19–33 | Stale-Markierung sechsfach ausgeschrieben (Single-Flight nur teilweise zusammenführbar) | 70 | korrigiert
138 | duplication | 42–51 | Slug-Kandidaten-Abfragefolge fünfmal von Hand implementiert | 75 | korrigiert
139 | duplication | 27–32 | Stale-Markierung (`"stale": true`) an sechs Stellen kopiert | 85 | korrigiert
140 | duplication | 10–38 | Single-Flight- und Stale-Cache-Boilerplate in `fetch_probuilds` mehrfach implementiert | 80 | korrigiert
141 | duplication | 27–33 | Stale-Cache-Idiom in `fetch_probuilds` ist 7-zeiliges Duplikat zu synergies.rs | 70 | korrigiert
142 | duplication | 27–32 | Stale-Markierungsblock dupliziert (probuilds.rs ↔ synergies.rs, zusätzlich trends.rs) | 80 | korrigiert
143 | duplication | 27–31 | Die Stale-Insert-Sequenz ist 4× im Recommendation-System kopiert (nicht 3×) | 95 | korrigiert
144 | duplication | 27–31 | Stale-Markierung nach Cache-Fallback ist mehrfach kopiert, Nettoeinsparung aber klein | 40 | korrigiert
145 | quality | 40–50 | Fehlerursache beim probuildstats-Abruf verworfen | 80 | korrigiert
146 | quality | 40–136 | probuildstats-Parser ohne Offline-Test (0 % Abdeckung) | 90 | bestätigt
147 | unused-export | 10 | `fetch_probuilds` ist `pub`, wird aber nur über den inproc-Command aufgerufen | 95 | bestätigt
148 | unused-export | 10 | Zu weite Sichtbarkeit von `fetch_probuilds` (und neu: `distinct_item_builds`) | 85 | korrigiert
