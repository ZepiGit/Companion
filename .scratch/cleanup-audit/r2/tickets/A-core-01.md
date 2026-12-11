# Ticket A-core-01

## Owned paths
- `crates/companion-core/src/assets_url.rs`
- `crates/companion-core/src/build.rs`
- `crates/companion-core/src/builds_model.rs`
- `crates/companion-core/src/builds_model/catalog.rs`
- `crates/companion-core/src/builds_model/champions.rs`
- `crates/companion-core/src/builds_model/import.rs`
- `crates/companion-core/src/builds_model/pro_load.rs`
- `crates/companion-core/src/builds_model/quick_pick.rs`
- `crates/companion-core/src/builds_model/view.rs`
- `crates/companion-core/src/catalog_loads.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (142 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/assets_url.rs` (19)

1 | dead-code | 275–278 | `ability_icon_url` (ohne `_of`) nur im Golden-Test genutzt | 55 | korrigiert
2 | duplication | 21 | Data-Dragon-URL-Bau ist mehrfach parallel implementiert (Assets vs. ItemDb-/Versionen-Pfade) | 55 | korrigiert
3 | duplication | 21 | Data-Dragon-URL-Bau (Champion/Item-Icon, JADE-+60000, Versions-Fallback) mehrfach implementiert | 80 | korrigiert
4 | duplication | 264–272 | Parallele Data-Dragon-Builder im Overlay (Item-/Champion-Icon, Versions-Fallback) | 65 | korrigiert
5 | duplication | 119–137 | `id_table` und `parse_item_db` enthalten dieselbe Schleife | 90 | bestätigt
6 | duplication | 164–175 | Patch-Präfix-Bildung (`major.minor`) ist mehrfach mit abweichender Validierung implementiert | 60 | neu
7 | duplication | 119–137 | ID-Tabellen-Parsing zweimal implementiert | 85 | bestätigt
8 | duplication | 119–160 | `parse_item_db` dupliziert die Schleife von `id_table` in derselben Datei | 90 | bestätigt
9 | duplication | 264–272 | Champion-Portrait in `rec_model/skills.rs` nutzt nur `version`, nicht `meta_version \|\| version` | 45 | korrigiert
10 | duplication | 123–157 | `parse_item_db` und `id_table` rollen dieselbe ID-Tabellen-Schleife zweimal | 60 | neu
11 | duplication | 164–175 | Patch-Kürzung (`16.18.1` → `16.18`) mehrfach in/außerhalb von companion-core nachgebaut | 70 | korrigiert
12 | duplication | 294–321 | Item-Icon-Fallback-Kette an sieben Stellen einzeln ausgeschrieben | 80 | korrigiert
13 | duplication | 369–380 | `skin_splash_url` dupliziert die Splash-URL von `Assets::profile_background_url` | 65 | korrigiert
14 | duplication | 164–173 | Major.Minor-Kürzung an vier Stellen ohne `patch_prefix` — mit drei verschiedenen Semantiken | 55 | korrigiert
15 | duplication | 369–380 | Splash-URL zweimal gebaut, Host doppelt (zweiter Bauort im Backend) | 75 | korrigiert
16 | quality | 267 | Versionsauflösung dreimal von Hand | 50 | korrigiert
17 | quality | 21–22 | Data-Dragon- und CommunityDragon-Basis als Literale, Konstanten privat | 75 | korrigiert
18 | unused-export | 274–278 | ability_icon_url (id-Form) nur im Golden-Harness | 55 | bestätigt
19 | unused-export | 275–279 | `ability_icon_url` (id-Variante) ist produktiv unbenutzt, nur der Golden-Test nutzt sie | 65 | bestätigt

### `crates/companion-core/src/build.rs` (21)

20 | architecture | 40–150 | builds_v2-Formprüfung nur aus Tests erreichbar | 65 | korrigiert
21 | architecture | 34–66 | `BuildData::parse` (Formprüfung) läuft in der Produktion nicht | 60 | korrigiert
22 | dead-code | 213–251 | BuildStore nur aus Tests erreichbar | 75 | bestätigt
23 | dead-code | 74–82 | BuildData::default_container und BuildData::champion ohne Aufrufer | 90 | korrigiert
24 | dead-code | 74–82 | `BuildData::default_container` und `BuildData::champion` ohne Aufrufer | 85 | bestätigt
25 | dead-code | 70–72 | BuildData::to_json nur aus Tests und BuildStore erreichbar | 80 | neu
26 | dead-code | 47–50 | `BuildData::to_json` hat keinen Produktionsaufrufer | 70 | neu
27 | docs | 32 | Doku- und Schlüsselfehler in build.rs | 90 | korrigiert
28 | docs | 30–33 | Kaputter Intra-Doc-Link auf eine nicht existierende Methode | 90 | bestätigt
29 | duplication | 320–375 | `next_targets` und `remaining_build_targets` iterieren identisch über offene Build-Einträge | 85 | bestätigt
30 | duplication | 182–194 | `JsNumber`-Serializer in build.rs dupliziert das JS-Number-Idiom aus draft.rs (und zwei weiteren Core-Stellen) | 80 | korrigiert
31 | duplication | 184–195 | JS-Zahlserialisierung (`JsNumber`) ist mehrfach implementiert | 75 | korrigiert
32 | duplication | 320–347 | next_targets und remaining_build_targets teilen die Schleife (jscpd-Paar) | 80 | bestätigt
33 | duplication | 270–275 | Besitz-Verbrauch-Muster fünfmal inline | 75 | bestätigt
34 | duplication | 320–348, 352–378 | `next_targets` und `remaining_build_targets` iterieren mit identischem Gerüst | 85 | korrigiert
35 | duplication | 320–347 | Gleiche Konsumier-Schleife in `next_targets` und `remaining_build_targets` | 75 | bestätigt
36 | duplication | 507–515 | progress_counts in zwei anderen Modulen nachgebaut | 90 | bestätigt
37 | duplication | 509–515 | `progress_counts` in build.rs ist in zwei Modulen wörtlich nachgebaut | 85 | bestätigt
38 | test-obsolete | 213–251 | `BuildStore` ist nur im Test genutzt; sein Korrupt-Lösch-Verhalten fehlt in der Produktion | 70 | korrigiert
39 | unused-export | 75–83 | `BuildData::default_container`/`champion` und der ganze `BuildStore` sind produktiv unbenutzt | 85 | korrigiert
40 | unused-export | 75–82, 217–251 | Nur von Tests/Oracle genutzte pub-API in beiden Scope-Dateien (`BuildStore`, `default_container`, `BuildData::champion`, `ability_icon_url`) | 90 | korrigiert

### `crates/companion-core/src/builds_model.rs` (18)

41 | duplication | 637 | JS-Truthiness mehrfach kopiert statt einmal in `companion-core` | 90 | korrigiert
42 | duplication | 637–645 | JS-Truthiness in 14 benannten Definitionen plus Inline-Kopie im Crate-Umfeld kopiert | 85 | korrigiert
43 | duplication | 637 | JS-Truthiness-Helfer in mindestens elf Dateien kopiert – deutlich mehr als in Lauf 1 gezählt | 70 | korrigiert
44 | duplication | 636–645 | JS-Truthiness-Helfer in elf Implementierungen über zwei Crates verteilt | 90 | korrigiert
45 | duplication | 637–646 | JS-Truthiness existiert als kanonische Kopie plus mindestens neun wortgleiche Nachbauten in companion-core | 85 | korrigiert
46 | duplication | 340 | ECMAScript-Whitespace/`js_trim` mehrfach kopiert statt `context::is_js_whitespace` | 88 | neu
47 | duplication | 396–405, 419–429, 455–464 | Off-Remapping in Remove/Move/Step dreimal von Hand kopiert | 95 | bestätigt
48 | duplication | 300–349 | Namenssuche, Upsert und „Pro:“-Name in builds_model.rs dreifach gebaut | 82 | korrigiert
49 | duplication | 483–488 | Pro-Build-Namensbildung und Favorit-Toggle-Vorhersage in der App dupliziert (inkl. dritter Stelle) | 75 | korrigiert
50 | duplication | 322–335 | Build-Listen-Muster doppelt ausgeschrieben (Upsert nach Name, Anhängen mit Aktivierung) | 70 | korrigiert
51 | duplication | 296–337, 339–350, 468–496, 498–551, 577… | Build-Anlage, Upsert-per-Name und „Pro:“-Namensbildung mehrfach implementiert | 80 | korrigiert
52 | duplication | 554–574 | Favoriten-Indexsuche und -Markierung in core und app parallel implementiert | 65 | neu
53 | duplication | 576–590 | Champ-Container-Erstellung („Build 1“ + js_ordered) in core und app parallel | 55 | korrigiert
54 | duplication | 322–336 | Wiederholtes Upsert-by-name-Muster und leerer Build-Literal innerhalb von builds_model.rs | 60 | korrigiert
55 | duplication | 396–404 | Off-Positions-Remapping dreifach ausgeschrieben (remove/move/step) | 65 | neu
56 | duplication | 142, 340, 354 | Leer-Name-Prüfung in `redraws_manager` benutzt Rust-Trim statt des JS-Trims der beiden Handler | 90 | bestätigt
57 | test-redundancy | 668–1131 | Inline-Unit-Tests in builds_model.rs wiederholen Golden-Mutationsfälle (Liste erweitert, ein Kandidat verworfen) | 60 | korrigiert
58 | unused-export | 37–40 | Re-Export-Duplikat: `gold_total`, `TAG_PRESETS` und `BuildEntry` ohne externe Namensnutzung | 65 | korrigiert

### `crates/companion-core/src/builds_model/catalog.rs` (15)

59 | docs | 35 | Doc-Kommentare verweisen auf nicht vorhandene `ui/*.js`-Dateien | 95 | korrigiert
60 | duplication | 18, 98–115, 118–127 | `narrow()` in catalog.rs kopiert Tags-/Maps-Extraktion und die 900-Gold-Bootregel aus items/db.rs | 85 | korrigiert
61 | duplication | 18 | Boots-Preisgrenze und Tag-/Map-Extraktion doppelt in catalog.rs und items/db.rs | 90 | korrigiert
62 | duplication | 95–127 | `narrow()` dupliziert den Item-Aufbau aus `from_data_dragon` | 55 | bestätigt
63 | duplication | 98–112 | Feldextraktion aus der Rohzeile (tags, maps, from) doppelt | 70 | korrigiert
64 | duplication | 18 | catalog.rs und items/db.rs parsen Data-Dragon-Zeilen doppelt, inkl. Boots-Schwelle 900 | 70 | korrigiert
65 | duplication | 105–113 | `maps`-Klonierung dupliziert `items/db.rs` | 90 | bestätigt
66 | duplication | 98–113 | Duplizierte Extraktion von `maps` und `tags` aus Rohzeilen (catalog.rs ↔ items/db.rs) | 85 | korrigiert
67 | quality | 18 | Regel „Stiefel über 900 Gold sind fertig“ als Konstante und Literal doppelt | 85 | bestätigt
68 | unused-export | 25–31 | `item_db_from_catalog` ist ein reiner Test-Wrapper ohne Produktaufrufer | 95 | korrigiert
69 | unused-export | 25–31, 33 | `item_db_from_catalog` hat keinen Produktaufrufer | 90 | bestätigt
70 | unused-export | 25–31 | `item_db_from_catalog` ist ein nur von eigenen Tests genutzter Wrapper | 95 | korrigiert
71 | unused-export | 25–31 | `item_db_from_catalog` ist pub, wird aber nur von Tests aufgerufen | 90 | bestätigt
72 | unused-export | 25–31 | `item_db_from_catalog` ist nur ein Test-Wrapper ohne Produktaufrufer | 90 | korrigiert
73 | unused-export | 25–31 | Wrapper `item_db_from_catalog` ohne Produktaufrufer | 95 | korrigiert

### `crates/companion-core/src/builds_model/champions.rs` (15)

74 | duplication | 19–47 | Champion-Suche und locale_compare doppelt implementiert (Builds vs. Champs) | 85 | korrigiert
75 | duplication | 77–137 | Zwei `locale_compare`-Implementierungen (ICU-Root-Kollation) mit leicht abweichenden Tabellen | 80 | bestätigt
76 | duplication | 79–137 | Zwei locale_compare-Implementierungen, Builds-Version in der Profil-Sammlung genutzt | 75 | bestätigt
77 | duplication | 19–137 | Zweite Collation-/Autocomplete-Implementierung in `champs_model.rs` dupliziert `champions.rs` (von Lauf 1 übersehen) | 60 | neu
78 | duplication | 81–140 | `locale_compare` zweimal implementiert (builds- und champs-Modell) | 85 | bestätigt
79 | duplication | 78–138 | Zwei `locale_compare`-Implementierungen mit abweichender Akzenttabelle | 90 | korrigiert
80 | duplication | 11–77 | Champion-Autocomplete und Name-Lookup doppelt (Builds vs. Champs) | 85 | bestätigt
81 | duplication | 79–137 | Zwei Root-Collation-Implementierungen (`locale_compare`) mit abweichendem Verhalten | 80 | korrigiert
82 | duplication | 19–75 | Champion-Filter, -Lookup und `locale_compare` in Core doppelt (builds_model vs. champs_model) | 70 | korrigiert
83 | duplication | 19–79 | Champion-Autocomplete zweimal – `filter_champions`/`champion_by_name` parallel zu `filter_champs`/`champ_by_name` | 80 | bestätigt
84 | duplication | 19–77 | `filter_champs`/`champ_by_name` (champs_model) und `filter_champions`/`champion_by_name` (builds) sind parallele Implementierungen | 70 | neu
85 | duplication | 19–76 | Champion-Filter + Name-Lookup doppelt (`filter_champions`/`champion_by_name` vs. `filter_champs`/`champ_by_name`) | 80 | korrigiert
86 | quality | 19–47, 52–79, 86–137 | Champion-Autocomplete allokiert pro Tastenschlag und pro Vergleich | 70 | korrigiert
87 | quality | 42–43 | `locale_compare` allokiert pro Vergleich sechs Vektoren; `champion_by_name` normalisiert bei Miss doppelt | 15 | korrigiert
88 | test-redundancy | 143–214 | Champion-Tests in builds_model/champions.rs duplizieren Goldens und Champs-Regeltests (teils) | 55 | korrigiert

### `crates/companion-core/src/builds_model/import.rs` (9)

89 | dead-code | 74, 88, 11–29 | `export_text`/`export_item_set` und `ImportOutcome`-Felder sind nur Test-Oberfläche | 85 | bestätigt
90 | dead-code | 74–109 | `export_text`/`export_item_set` ohne Produktaufrufer (nur eigene Tests + Re-Export) | 70 | korrigiert
91 | dead-code | 72–110 | Build-Export (`export_text`, `export_item_set`) hat keinen Produktaufrufer | 80 | korrigiert
92 | dead-code | 74–110 | export_text und export_item_set ohne Produktaufrufer | 40 | bestätigt
93 | dead-code | 9–28 | Felder `ImportOutcome.source`, `.title`, `.unrecognized` werden in der Produktion nicht gelesen | 70 | korrigiert
94 | dead-code | 9–60 | ImportOutcome-Felder source, title, unrecognized nur in Tests gelesen | 50 | korrigiert
95 | dead-code | 11–28 | ImportOutcome-Felder source, title und unrecognized werden in der Produktion nicht gelesen | 35 | bestätigt
96 | unused-export | 72–110 | export_text und export_item_set ohne Produktaufrufer | 80 | bestätigt
97 | unused-export | 74–111 | `export_text` und `export_item_set` ohne Produktaufrufer | 90 | korrigiert

### `crates/companion-core/src/builds_model/pro_load.rs` (4)

98 | architecture | 27–92 | Sequenz- und Cache-Muster in ProLoad und QuickPick doppelt | 25 | korrigiert
99 | duplication | 28 | Sequenz-Guard mehrfach umgangen — `LoadSequence` wird von `rec_model::DetailPage`, `trends::Page` und `overlay::Timers` nicht genutzt | 85 | korrigiert
100 | quality | 56, 80 | `ProLoad::sync` klont den kompletten Antwortwert bei jedem redundanten Abgleich | 80 | bestätigt
101 | quality | 56 | `ProLoad` und die ProBuildsCard klonen die Antwort mehrfach pro Render | 35 | korrigiert

### `crates/companion-core/src/builds_model/quick_pick.rs` (7)

102 | architecture | 213–231 | `recommendation_matches` existiert zweimal mit abweichender ID-/Varianten-Semantik | 50 | bestätigt
103 | docs | 2–4 | Doc-Kommentare verweisen auf die nicht mehr vorhandene `ui/main.js` | 45 | korrigiert
104 | duplication | 213–230 | recommendation_matches doppelt mit abweichender Varianten- und ID-Regel | 65 | korrigiert
105 | duplication | 213–231 | `recommendation_matches` zweimal – mit divergierender Champion-ID-Parsing-Semantik | 75 | korrigiert
106 | duplication | 213–230 | recommendation_matches doppelt (Builds-Quick-Pick und Draft-Board), mit drei Abweichungen | 70 | korrigiert
107 | duplication | 189–211 | dataContextKey-Serialisierung doppelt (QuickPickContext::key vs. MatchContext::key) | 45 | neu
108 | duplication | 31–47 | Die App liest `itemPopularity` roh, obwohl `popularity_rows` die Parse-Regel besitzt – und parst doppelt | 35 | korrigiert

### `crates/companion-core/src/builds_model/view.rs` (26)

109 | duplication | 345–367 | Tausendergruppierung dreifach implementiert | 85 | korrigiert
110 | duplication | 348–368 | `grouped_number` und `locale_int` sind dieselbe Funktion — zwei Implementierungen für `Number#toLocaleString(lang)` | 95 | bestätigt
111 | duplication | 348–366 | Zahlengruppierung doppelt implementiert (`grouped_number` vs. `locale_int`) | 80 | neu
112 | duplication | 348–368 | `grouped_number` und `locale_int` sind dieselbe Funktion unter zwei Namen | 95 | bestätigt
113 | duplication | 348–368 | `grouped_number` existiert zweimal mit identischer Semantik (`overlay::locale_int`) | 95 | korrigiert
114 | duplication | 28–35 | ID-Parser-Regel in core, backend und Test mehrfach implementiert | 55 | korrigiert
115 | duplication | 30–36 | i64-ID-Parsing (Zahl oder numerischer String) an drei Stellen kopiert, mit Trim-Abweichung; `draft_board/context.rs` ist eine f64-Variante | 65 | korrigiert
116 | duplication | 89–101 | Default-Champion-Container „Build 1“ dreifach definiert | 65 | korrigiert
117 | duplication | 272–279 | Semantische Duplikation der „Plan ohne abgewählte Positionen und Skips“-Berechnung | 65 | korrigiert
118 | duplication | 339 | Gold-Label `"{} g"` an sechs Stellen wiederholt | 75 | korrigiert
119 | duplication | 30–35 | Item-ID aus JSON wird dreimal mit drei Varianten geparst | 85 | korrigiert
120 | duplication | 37–42 | `text_of`/`str_or_null`/`str_of` — identischer „nicht-leerer String“-Helfer dreimal | 90 | korrigiert
121 | duplication | 83–88 | `BuildList::of` serialisiert das ganze `BuildData`-Dokument, statt `BuildData::champion()` zu nutzen | 90 | bestätigt
122 | duplication | 309–312 | Goldpreis-Ableitung in `row_views` und `gold_total` doppelt, aber nicht summenfähig | 65 | korrigiert
123 | performance | 83–86 | `BuildList::of` kopiert das gesamte Build-Dokument bei jedem Aufruf | 45 | korrigiert
124 | quality | 264–329 | `row_views` und `gold_total` prüfen Verfügbarkeit und Item-Lookup pro Zeile doppelt – im selben Render | 80 | korrigiert
125 | quality | 44–72, 84–89 | `BuildList::of` serialisiert und klont bei jedem Aufruf das gesamte `builds_v2`-Dokument | 90 | korrigiert
126 | quality | 199–223 | Deutsche UI-Texte in Core statt i18n-Schlüsseln | 70 | bestätigt
127 | quality | 199 | Tag-Chip-Titel und Add-Chip hart auf Deutsch statt i18n | 85 | korrigiert
128 | quality | 126, 349 | Kleine, vermeidbare Allokationen auf Render- und Vergleichspfaden (Sammelfinding) | 60 | korrigiert
129 | quality | 188–229 | Tag-Chip-Texte und Tooltips sind hart auf Deutsch | 85 | korrigiert
130 | unused-export | 12 | Pub-Items ohne externe Nutzung | 70 | bestätigt
131 | unused-export | 12, 318–329 | `TAG_PRESETS` und `gold_total` sind `pub` (re-exportiert), haben aber keinen Aufrufer außerhalb ihrer Datei | 90 | bestätigt
132 | unused-export | 12 | `TAG_PRESETS` ist `pub` (inkl. Re-Export), wird aber nur dateiintern benutzt | 95 | korrigiert
133 | unused-export | 12 | `TAG_PRESETS` und `gold_total` sind `pub` ohne Produktaufrufer | 95 | bestätigt
134 | unused-export | 12 | Drei `pub`-Exporte ohne Aufrufer außerhalb der eigenen Module (Sichtbarkeit zu weit) | 80 | neu

### `crates/companion-core/src/catalog_loads.rs` (8)

135 | architecture | 170–226 | Consumer wiederholen das Protokoll „Waiting → Manifest-Call → take_items/take_meta“ | 35 | korrigiert
136 | dead-code | 88 | Feld `Waiting::Meta.locale` wird nie gelesen | 30 | korrigiert
137 | dead-code | 86–90 | `Waiting::Meta.locale` wird geschrieben, aber nie gelesen | 60 | korrigiert
138 | dead-code | 85–88 | Feld `Waiting::Meta::locale` wird geschrieben, nie gelesen | 90 | neu
139 | duplication | 280–283, 185–190 | `catalog_loads.rs`: zwei Intra-Datei-Duplikate (Fehlerzustand und Call-Order) | 70 | korrigiert
140 | duplication | 281–284 | Doppelte Prüfung „Manifest-Version fehlt, Fehler gespeichert“ | 80 | bestätigt
141 | unused-export | 77–82 | `MetaStep::began` hat keinen Produktaufrufer, nur Testaufrufer | 85 | neu
142 | unused-export | 76–82 | `MetaStep::began` hat keinen Produktaufrufer — nur App-Tests nutzen den Wrapper | 85 | neu
