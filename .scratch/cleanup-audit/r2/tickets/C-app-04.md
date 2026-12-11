# Ticket C-app-04

## Owned paths
- `crates/companion-app/src/champs/trends/remount_tests.rs`
- `crates/companion-app/src/data/builds.rs`
- `crates/companion-app/src/data/champion.rs`
- `crates/companion-app/src/data/mod.rs`
- `crates/companion-app/src/data/static_data.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-04.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-04.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (176 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/champs/trends/remount_tests.rs` (16)

1 | duplication | 100–125 | Mount-Boilerplate fünfmal kopiert – `Page::new`-Closure mit AppState-Seeding in jeder Testdatei | 80 | bestätigt
2 | duplication | 30–38 | `meta()`-Fixture in `builds/image_tests.rs` und `builds/lane_tests.rs` wortgleich – Lauf 1 hat die Identität übersehen | 90 | korrigiert
3 | duplication | 114–125 | Mount-Boilerplate der Trends-Tests fünfmal, dazu State-Extraktion elfmal | 75 | korrigiert
4 | duplication | 76–99 | Remount-Tests wiederholen Icon-Lookup, Settle-Sequenz, Slot-Auspacken und `Page::new`-Gerüst | 85 | korrigiert
5 | duplication | 76–98 | Show-/Rebuild-Sequenz der Trends-Tests in vier Varianten (nicht fünf) | 70 | korrigiert
6 | duplication | 76–98 | Icon-und-Antwort-Ablauf in remount_tests dreimal handgeschrieben, show_page nur einmal genutzt | 80 | korrigiert
7 | duplication | 114–125 | Mount-Gerüst fünfmal kopiert – generischer Helfer braucht Setup-Closure, nicht nur Seed-Flag | 60 | korrigiert
8 | duplication | 75–97 | Icon-URL holen + `open`/`load` + `settled(answer())` dreimal kopiert | 90 | bestätigt
9 | duplication | 104–112 | `remote()`-Helfer in Profil-Tests ausgeschrieben — plus eine übersehene Teststelle in state.rs | 70 | korrigiert
10 | duplication | 343–346 | Spalten-Setup sechsmal und Ahri-Auflösung zweimal wiederholt | 75 | korrigiert
11 | duplication | 341–346 | Der fünfzeilige Mount-Prolog steht sechsmal in der Datei – `mounted_column()` liefert nur die halbe Kette | 90 | neu
12 | duplication | 40–68 | Trends-Fixtures `series()`/`answer()` doppelt zu `chain_tests.rs` (Schwester-Datei, gleiche Domäne) | 75 | korrigiert
13 | duplication | 131–139 | Fehlerschleife „Bild gibt auf“ in drei Dateien, vierte Batch-Variante separat | 65 | korrigiert
14 | duplication | 40–45 | Antwort-Fixtures `series`/`answer` in zwei Dateien desselben Moduls (ohne `meta`) | 50 | korrigiert
15 | duplication | 439–443 | `resolved` + `sync` + `open` als Setup-Sequenz zweimal kopiert | 85 | neu
16 | test-redundancy | 682–697 | Label-Zählung bei 464 px im App-Test ist Core-Wiederholung; die bei 465 px ist die Wiring-Prüfung und bleibt | 55 | korrigiert

### `crates/companion-app/src/data/builds.rs` (46)

17 | dead-code | 29–33, 127–141, 144–154, 158–174, 176–1… | Toter Legacy-Favoriten-/Skip-Schreibpfad in data/builds.rs (Core-BuildAction ersetzt ihn) | 90 | korrigiert
18 | dead-code | 29–33, 127–208, 317–321 | Tote parallele Builds-API in `data/builds.rs` (Favoriten, Scope-Container, Skips, `save`) | 95 | bestätigt
19 | dead-code | 27–32 | Favoriten-/Scope-Helfer in data/builds.rs ohne Produktaufrufer, Duplikat der Core-Logik | 95 | korrigiert
20 | dead-code | 27–33 | Favorite-Trio mit `scope_container`/`Scope` ist vom Core abgelöst | 88 | korrigiert
21 | dead-code | 124–187 | Favoriten-Helfer in builds.rs ohne Produktaufrufer, Logik liegt in companion-core (doppelt) | 90 | korrigiert
22 | dead-code | 209–241 | skill_order-Getter, SkillContext und save() ohne Produktaufrufer | 85 | korrigiert
23 | dead-code | 27–32 | Tote Favoriten- und Scope-Helfer in builds.rs (Spiegel von core `builds_model`) | 92 | korrigiert
24 | dead-code | 209–240 | builds::skill_order und SkillContext ohne Produktaufrufer, Filterlogik in companion-core | 85 | korrigiert
25 | dead-code | 210–240 | skill_order-Leser ohne Produktaufrufer (Core liest SKILL_ORDER_V1 selbst) | 90 | korrigiert
26 | dead-code | 210–241 | skill_order-Reader und SkillContext in data/builds.rs ohne Produktaufrufer | 95 | korrigiert
27 | dead-code | 210–240 | `skill_order`-Leser und `SkillContext` sind ohne Produktaufrufer | 90 | korrigiert
28 | dead-code | 210–240 | `skill_order`-Getter + `SkillContext` ohne Produktaufrufer (Setter bleibt) | 85 | neu
29 | dead-code | 214–240 | Toter Leser `skill_order()` + `SkillContext` in `data/builds.rs` | 90 | korrigiert
30 | dead-code | 142–187 | Favoriten-Schreibpfad der App nur noch in Tests, dupliziert companion-core | 95 | korrigiert
31 | dead-code | 198–207 | add_skip, clear_skips und save in data/builds.rs ohne Produktaufrufer | 95 | bestätigt
32 | dead-code | 210–241 | App-seitiger `skill_order`-Getter und `SkillContext` nur in Tests, Leser ist companion-core | 90 | korrigiert
33 | dead-code | 197–207 | add_skip/clear_skips ohne Aufrufer, Schreiber ist companion-core | 92 | bestätigt
34 | dead-code | 209–240 | Toter Skill-Order-Reader in builds.rs (Produktion liest im Core-Overlay) | 88 | bestätigt
35 | dead-code | 197–207 | `add_skip`/`clear_skips` haben keinen Produktaufrufer | 95 | korrigiert
36 | dead-code | 197–207 | add_skip und clear_skips ohne Produktaufrufer, Schreiber liegt in companion-core | 90 | korrigiert
37 | dead-code | 317–320 | `save()`-Wrapper in `data/builds.rs` + ungenutzte `Default`-Impls der Backend-Stubs | 75 | neu
38 | dead-code | 197–207 | Tote Skip-Schreibhelfer in builds.rs (Schreibpfad liegt im Core-Live-Board) | 92 | bestätigt
39 | dead-code | 197–207 | `add_skip` und `clear_skips` nur in Tests, Skip-Schreibpfad in companion-core | 88 | korrigiert
40 | dead-code | 317–320 | `save(state, builds)` ist ein toter Wrapper | 95 | bestätigt
41 | dead-code | 317–320 | builds::save ohne Aufrufer | 95 | bestätigt
42 | dead-code | 317–320 | `pub fn save` in data/builds.rs ohne Aufrufer | 95 | bestätigt
43 | duplication | 127–188 | Favoriten-Trio + `Scope`/`scope_container` in `data/builds.rs` ohne Produktaufrufer — semantisches Duplikat des Core-`apply`-Pfads | 85 | neu
44 | duplication | 127–186 | Favoriten-Schreibpfad in data/builds.rs ist nur Test-Code und dupliziert companion-core | 95 | korrigiert
45 | duplication | 127–188 | Tote Favoriten-/Container-Parallelimplementierung in `data/builds.rs` | 90 | korrigiert
46 | duplication | 34–44 | Lokale `truthy`-Kopie in `data/builds.rs` statt der Core-Wahrheit | 95 | bestätigt
47 | duplication | 34–43 | JS-Truthiness-Funktion in mehreren eigenständigen Kopien über die Crates | 85 | korrigiert
48 | duplication | 38–47 | Lokale truthy-Kopie statt companion-core::builds_model::truthy | 90 | bestätigt
49 | duplication | 35–43 | `truthy` in `data/builds.rs` dupliziert `companion_core::builds_model::truthy` wortgleich | 95 | bestätigt
50 | duplication | 34–43 | truthy in data/builds.rs ist eine Kopie eines companion-core-Helfers | 85 | korrigiert
51 | duplication | 327–329 | Testhelfer `store_with` dreifach identisch in der Data-Schicht | 85 | neu
52 | duplication | 327–329 | store_with-Testhelfer ist in drei Modulen identisch | 85 | korrigiert
53 | duplication | 326–329 | store_with-Testhelfer in drei Modulen kopiert | 50 | korrigiert
54 | quality | 296–315 | `dispatch` macht mehrere Voll-Runden über das `builds_v2`-Dokument pro Edit | 55 | korrigiert
55 | quality | 69 | Überbreite `pub`-Sichtbarkeit in `data/builds.rs` und bei `SHELL_ROOT_CLASS` | 90 | korrigiert
56 | quality | 120 | Überweite pub-Sichtbarkeit in builds.rs/app.rs ohne externen/genutzten Aufrufer-Kreis | 85 | neu
57 | test-redundancy | 197–207 | `add_skip`/`clear_skips` ohne Produktaufrufer — Schreiben/Löschen läuft über `companion-core` | 90 | korrigiert
58 | test-redundancy | 609–624 | Reihenfolgetest für Champion-Container in builds.rs doppelt zu companion-core | 65 | korrigiert
59 | test-redundancy | 327–329 | Doppelte Test-Helfer `store_with` und Mutation-Auswertung in drei Testmodulen | 80 | korrigiert
60 | test-redundancy | 481–523 | Favoriten-Tests in data/builds.rs wiederholen companion-core-Tests | 80 | korrigiert
61 | unused-export | 198–229, 317–320 | Nur von Tests benutzte Wrapper `add_skip`/`clear_skips`/`save`/`skill_order` in `data/builds.rs` | 90 | korrigiert
62 | unused-export | 69–320 | pub-Oberfläche von data::builds und SHELL_ROOT_CLASS ohne externen Konsumenten einschränken | 90 | korrigiert

### `crates/companion-app/src/data/champion.rs` (28)

63 | architecture | 147–154 | Zwei write-only Signals (`banner`, `draft_name`) spiegeln `DraftSession`-Zustand ohne jeden Leser | 90 | korrigiert
64 | architecture | 150–152 | `match_context`-Signal ist ein redundanter Spiegel der `DraftSession` | 85 | korrigiert
65 | architecture | 33–48 | Öffentliche `SelectOptions` werden von jedem externen Aufrufer nur als `::default()` konstruiert | 90 | korrigiert
66 | architecture | 67 | pub-Items nur innerhalb der eigenen Datei benutzt (Sichtbarkeit zu weit) | 75 | korrigiert
67 | dead-code | 149–154 | Signale `ChampionSelection.banner` und `draft_name` werden nie gelesen | 85 | korrigiert
68 | dead-code | 147–149 | Signal `ChampionSelection::banner` wird nur geschrieben, nie gelesen | 95 | korrigiert
69 | dead-code | 30–48 | Auch `SelectOptions.persist` ist extern nie ≠ Default — Struct ist insgesamt redundant | 60 | neu
70 | dead-code | 153–154 | Signal `ChampionSelection::draft_name` wird nie konsumiert | 90 | korrigiert
71 | dead-code | 30–48 | `SelectOptions.match_active` wird von keinem Produktaufrufer gesetzt | 70 | korrigiert
72 | dead-code | 148–150 | `ChampionSelection.banner` wird gesetzt, aber nie gelesen – Duplikat des Draft-Session-Banners | 92 | korrigiert
73 | dead-code | 153–154 | `ChampionSelection.draft_name` wird gesetzt, aber nie gelesen | 95 | korrigiert
74 | duplication | 50–65 | `id_of` (JS `Number()`→Champion-ID) dupliziert die private Core-Konvertierung `js_number`/`js_integer` | 60 | korrigiert
75 | duplication | 189–228 | `ChampionSelection::pick` und `::restore` duplizieren die Publish-Sequenz | 95 | korrigiert
76 | duplication | 251–260 | Testhelfer `sets` (champion.rs) und `writes` (builds.rs) bilden Mutations identisch ab | 65 | neu
77 | duplication | 188–209, 212–228 | Doppelte Pick-Veröffentlichung in `ChampionSelection::pick` und `::restore` | 85 | korrigiert
78 | duplication | 201–207 | Doppelte Veröffentlichungssequenz in `ChampionSelection::pick` und `::restore` | 70 | bestätigt
79 | duplication | 188–228 | `ChampionSelection::restore` dupliziert den Veröffentlichungsteil von `pick` | 75 | korrigiert
80 | duplication | 201–207, 221–226 | Publish-Block der Champion-Auswahl doppelt in `pick()` und `restore()` | 90 | korrigiert
81 | duplication | 201–207, 221–226 | Veröffentlichung eines Picks (Banner, Topbar, current) in `pick()` und `restore()` doppelt | 70 | korrigiert
82 | duplication | 17–21 | `ChampionPick` dupliziert zwei identische Core-Typen (`ChampRef` und `ChampMatch`) | 60 | korrigiert
83 | quality | 33–39 | `SelectOptions.match_active` wird von keinem Produktaufrufer gesetzt – toter Options-Zweig, Signal-Pfad deckt es ab | 78 | korrigiert
84 | unused-export | 67 | `pub`-Exporte ohne Konsumenten außerhalb der Datei + ungenutztes `Default` | 85 | bestätigt
85 | unused-export | 104 | Drei `pub`-Funktionen in champion.rs ohne Aufrufer außerhalb der Datei | 85 | neu
86 | unused-export | 67–78, 104–112, 124 | `pub`-Funktionen in champion.rs ohne Aufrufer außerhalb der Datei | 88 | bestätigt
87 | unused-export | 104 | Unter-API nur für die eigene Datei / nur für Tests – `pub` ohne Produktaufrufer einengen (`JsonRead` mit `private_bounds`-Vorbehalt) | 85 | korrigiert
88 | unused-export | 67–71 | `select_champion` ist `pub`, wird aber nur in der eigenen Datei (+ Tests) genutzt; `ChampionSelection::default` ohne Aufrufer – von Lauf 1 übersehen (Namenskollision in symbol-ref… | 80 | neu
89 | unused-export | 67 | Vier pub-Funktionen in data/champion.rs sind nur dateiintern genutzt | 85 | bestätigt
90 | unused-export | 67 | `pub`-Sichtbarkeit ohne Aufrufer ausserhalb der eigenen Datei (erweitert) | 85 | korrigiert

### `crates/companion-app/src/data/mod.rs` (12)

91 | duplication | 46–133 | `read_json`-Reparatursemantik dreimal implementiert (app `StoreAccess`, app `Peek`, core `dashboard::read_json`/`get_json`) | 75 | korrigiert
92 | duplication | 174–176 | Testhelfer `store_with` (und Mutation-Projektion) dreifach kopiert | 88 | korrigiert
93 | duplication | 174–176 | Test-Helfer `store_with`/`sets`/`writes` dreifach/vierfach dupliziert (jscpd-Paare builds↔champion, champion↔mod) | 88 | korrigiert
94 | duplication | 174–176 | Testhelfer `store_with`/`writes`/`sets` dreifach kopiert | 95 | bestätigt
95 | duplication | 54–61 | Duplizierte Parse- und Publish-Sequenzen (Peek/StoreAccess, pick/restore) | 50 | korrigiert
96 | duplication | 174–176 | `store_with`-Testhelfer in drei Testmodulen identisch | 90 | korrigiert
97 | duplication | 174–176 | Identischer Test-Helfer `store_with` in drei Testmodulen (2 davon im Scope) | 85 | bestätigt
98 | duplication | 174–176 | Identische Test-Helfer `store_with` in drei Dateien; Mutations-Mapper nur fast gleich | 85 | korrigiert
99 | duplication | 94–112 | `StoreAccess` wiederholt das Mutation-Sammlungsmuster dreimal | 75 | bestätigt
100 | duplication | 99–106 | `StoreAccess::write_json` dupliziert `PrefStore::set_json` (Serialisierung + Set statt Delegation) | 85 | neu
101 | duplication | 55–60, 119–129 | JSON-Parse in `JsonRead` für `Peek` und `StoreAccess` doppelt implementiert | 75 | korrigiert
102 | test-redundancy | 174–176 | Dreimal identische Testhelfer `store_with` (+ Mutations-Sammler) in den drei Scope-Dateien | 95 | bestätigt

### `crates/companion-app/src/data/static_data.rs` (74)

103 | architecture | 776–962 | Parallele Lade-Orchestrierung App (`reload_with`) vs. Overlay (`CatalogSync::load`) – größtenteils bewusste Trennung | 50 | korrigiert
104 | architecture | 551–564 | `assets()` kopiert die Kataloge bei jedem Aufruf – zwei Bauwege für denselben `Assets`-Wert (Beobachtung, kein Cleanup) | 30 | korrigiert
105 | architecture | 198–211 | Test-only Helfer ohne `#[cfg(test)]` im Produktionscode | 90 | korrigiert
106 | architecture | 149–167, 551–600, 1095–1110 | Kataloge im State sind owned Values – jeder Cache-Refresh vergleicht und klont Tiefenstrukturen | 50 | korrigiert
107 | dead-code | 199–211 | Drei öffentliche Helfer im Produktmodul werden nur von Tests genutzt | 80 | korrigiert
108 | dead-code | 839–846 | Testhelfer und test-only pub-Items im Produktionsmodul | 85 | bestätigt
109 | dead-code | 197–211 | `knowing_manifest` nur in Testmodulen; Doku nennt „previews“, die es nicht gibt | 90 | bestätigt
110 | dead-code | 839–846 | Freie Funktion `reload` ist nur im Testmodul verwendet | 90 | korrigiert
111 | dead-code | 249–256 | `request_items` nur von Tests genutzt, liegt im Produktionscode | 90 | bestätigt
112 | dead-code | 122–126 | `MetaReply.news` wird geschrieben, aber nie gelesen – Manifest-Angabe der Meta-Antwort geht verloren | 60 | bestätigt
113 | dead-code | 118–126 | `MetaReply.news` wird nie gelesen; Manifest-Info aus `get_static_meta` wird nicht angewendet | 75 | bestätigt
114 | dead-code | 124 | Feld `MetaReply.news` wird berechnet, aber nie gelesen | 90 | korrigiert
115 | dead-code | 124 | `MetaReply.news` wird geschrieben, aber nie gelesen | 55 | korrigiert
116 | dead-code | 694–695 | Ungenutzter Typalias `ItemWaiters` | 95 | bestätigt
117 | dead-code | 694–695 | Ungenutzter Typalias `ItemWaiters` | 95 | bestätigt
118 | dead-code | 694–695 | Typ-Alias `ItemWaiters` ist ungenutzt | 95 | bestätigt
119 | dead-code | 694–695 | Toter Typ-Alias `ItemWaiters` | 98 | bestätigt
120 | dead-code | 694–695 | Toter Typ-Alias `ItemWaiters` | 98 | bestätigt
121 | dead-code | 694–695 | Typ-Alias `ItemWaiters` ist ungenutzt | 95 | bestätigt
122 | dead-code | 199–211, 251–256 | Nur von Tests genutzte Methoden `knowing_manifest` und `request_items` im Produktions-impl | 90 | bestätigt
123 | dead-code | 839–847 | Freie Funktion `reload` (nur Tests) neben der produktiven Methode `StaticData::reload` | 85 | neu
124 | docs | 313–324 | Dokumentation kopiert: `meta_load` nennt sich "The same" | 90 | bestätigt
125 | docs | 2 | Veraltete Verweise auf nicht mehr vorhandene `ui/`-JS-Dateien in Kommentaren | 40 | korrigiert
126 | duplication | 1317–1362 | Sieben handgeschriebene Fake-Backends in den Tests → ein parametrisierbares cfg(test)-Backend | 85 | bestätigt
127 | duplication | 1317–1425, 1899–1953, 2383–2446, 3119–3… | Sieben Test-Fake-Backends mit überlappenden Fähigkeiten im Testmodul | 65 | bestätigt
128 | duplication | 1317 | Sieben Test-Fake-Backends mit fast identischem `Backend`-Boilerplate | 50 | korrigiert
129 | duplication | 1483–1502 | Test-Helfer `in_runtime` ist sechsfach kopiert | 85 | korrigiert
130 | duplication | 1428–1453 | Test-Laufzeithelfer `wait_immediate`/`park_once` mehrfach kopiert | 85 | korrigiert
131 | duplication | 1900–1948, 2383–2446 | Duplizierte Queue-Fake-Backends in den Unit-Tests (`MetaScript` vs. `QueueBackend`) | 55 | korrigiert
132 | duplication | 1428–1451 | `wait_immediate` und `park_once` wortgleich in mehreren Testmodulen kopiert | 95 | bestätigt
133 | duplication | 177–196 | `StateCell`-Trait in static_data.rs dupliziert das generische Trait in champs/mod.rs | 90 | bestätigt
134 | duplication | 1428–1451 | Test-Helfer `wait_immediate` (4×) und `park_once` (2×) sind kopiert | 80 | korrigiert
135 | duplication | 80–98 | `wall_clock_ms` byte-gleich zu builds/mod.rs — eine von beiden Kopien streichen | 100 | bestätigt
136 | duplication | 81–98 | `wall_clock_ms` mehrfach implementiert (static_data.rs, builds/mod.rs, plus profile::now_ms) | 90 | korrigiert
137 | duplication | 551–601 | `matches_assets` wiederholt die Feldliste von `assets()`/`Assets::from_catalogs` — Drift-Gefahr bei neuem Feld | 80 | bestätigt
138 | duplication | 177–194 | `StateCell`-Trait ist eine wortgleiche Kopie des generischen Traits in `champs` | 90 | bestätigt
139 | duplication | 80–96 | `wall_clock_ms` ist innerhalb von `companion-app` dupliziert (nicht mit overlay) | 80 | korrigiert
140 | duplication | 80–98 | `wall_clock_ms` wortgleich in `builds/mod.rs` und `data/static_data.rs` | 95 | korrigiert
141 | duplication | 81–96 | Dreifach implementierte Epochen-Uhr | 85 | korrigiert
142 | duplication | 646–652 | Fehlerpfad der Reply-Parser mehrfach als Klebe-Code (App ↔ Overlay ↔ ipc) | 60 | korrigiert
143 | duplication | 1317 | Sieben Fake-`Backend`-Implementierungen mit doppeltem Grundgerüst (korrigiert: Ersatz der Fakes übereinander trägt nicht) | 35 | korrigiert
144 | duplication | 172–195 | Zweiter, fast identischer `StateCell`-Trait neben dem generischen in `champs/mod.rs` | 55 | neu
145 | duplication | 909–931 | `run_item_load` und `run_meta_chain` — gleiches Skelett, zweimal geschrieben | 65 | bestätigt
146 | duplication | 858–873 | Ablauf der Chain-Schritte ist an drei Stellen doppelt | 45 | bestätigt
147 | duplication | 909–931 | `run_item_load` und `run_meta_chain` haben denselben Ablauf (korrigiert: Einsparung kleiner) | 30 | korrigiert
148 | duplication | 415–429, 1832–1846 | Zwei fast identische Meta-Wrapper (`apply_meta` und Testhelfer `apply_meta_result`) — nur teilweise zusammenführbar | 30 | korrigiert
149 | duplication | 645–651 | Doppelte LoadError-Umwandlung in `item_reply_of` und `meta_reply_of` | 60 | korrigiert
150 | frontend | 551–565 | Live-Surfaces umgehen den `Rc`-Catalog-Cache und klonen beide Kataloge pro Event/Call | 85 | korrigiert
151 | quality | 1224–1256 | Die Web-Hook-Funktion ist auf Desktop ein No-op | 30 | bestätigt
152 | quality | 551–564 | `matches_assets` spiegelt den Aufbau von `Assets` feldweise – kein Vollständigkeitstest | 40 | korrigiert
153 | quality | 916–920, 946–950, 815, 1250 | Stille Defaults an Invarianten-Grenzen (`unwrap_or` auf Load-Lookups und `take_items`) | 40 | korrigiert
154 | quality | 181–187 | Nur-Lese-Zugriffe nutzen `Signal::write` über `with_state` | 30 | bestätigt
155 | quality | 1428–1439 | Test-Executor `wait_immediate` ist eine unbegrenzte Busy-Schleife; Fakes liefern `Pending` ohne Waker | 50 | bestätigt
156 | quality | 1250 | `let _ = eval(...)` verwirft Fehler ohne Begründung | 25 | bestätigt
157 | test-redundancy | 1317–1364 | Handgebaute Fake-Backends in den Tests, überlappend über Modulgrenzen hinweg | 65 | korrigiert
158 | test-redundancy | 1900–1953 | Fake-Backends mit überlappender Logik – sechs Backends statt eines parametrisierten | 65 | korrigiert
159 | test-redundancy | 2557–2583 | Testpaar für Partial-Tabelle nach einer Minute doppelt | 75 | korrigiert
160 | test-redundancy | 1343–1350 | Doppelte Test-Fake-Helfer (`count`, Locale-Auslese) | 65 | korrigiert
161 | test-redundancy | 2556–2583 | Doppelte Prüfung der Minutengrenze für partielle Item-Tabellen | 35 | bestätigt
162 | test-redundancy | 2557–2584 | Partial-Table-Reload nach einer Minute in zwei Tests doppelt abgesichert (korrigiert: nur der Reload-Teil) | 30 | korrigiert
163 | test-redundancy | 2557–2582 | Zwei Tests prüfen überlappend den Partial-Table-Frischezyklus — aber über verschiedene Einstiege | 40 | korrigiert
164 | test-redundancy | 1955–1959, 1808–1826 | Test-Helfer-Dubletten im Testmodul (`meta_of`, `start_load`) — Kleinkram, Fixture-Teil verworfen | 35 | korrigiert
165 | unused-export | 695 | Toter Typ-Alias `ItemWaiters` plus test-only `pub`-Konvenienz-API auf externem Zustand | 75 | korrigiert
166 | unused-export | 417–429 | `apply_meta` ist reine Test-Komfort-API — Produktweg ist `apply_meta_answer` | 90 | bestätigt
167 | unused-export | 695, 297–319, 570, 776, 849 | Toter Typ-Alias `ItemWaiters` und unnötig breite `pub`-Sichtbarkeit — mit verbindlichen Ausnahmen | 85 | korrigiert
168 | unused-export | 695 | Toter Typ-Alias `ItemWaiters` ohne jede Referenz | 100 | bestätigt
169 | unused-export | 694–695 | Toter Typ-Alias `ItemWaiters` | 100 | bestätigt
170 | unused-export | 72 | Mehrere `pub`-Items sind weiter sichtbar als nötig (test-only / nur eigene Datei) | 85 | korrigiert
171 | unused-export | 297 | pub-Items sichtbar, aber nur in eigener Datei oder nur in Testmodulen genutzt (Sichtbarkeit einengen) | 70 | korrigiert
172 | unused-export | 199–212 | Test-only `pub`-Oberfläche (`knowing_manifest`, `request_items`, `reload`) — Gates/Waiters nur auf `pub(crate)` senken, NICHT auf datei-intern | 75 | korrigiert
173 | unused-export | 215–225 | `manifest_told` ist test-only, wird aber von einem Integrationstest als externer Konsument genutzt | 85 | neu
174 | unused-export | 65 | `pub`-Sichtbarkeit ohne Produktkonsumenten außerhalb der Datei — auf `pub(crate)` einschränken | 80 | korrigiert
175 | unused-export | 199–213, 251–256, 417–429, 839–846 | Vier nur von Tests genutzte Funktionen stehen in der Produktions-API | 90 | korrigiert
176 | unused-export | 270 | Weitere `pub`-Items werden nur in eigener Datei oder nur von crate-internen Tests genutzt (korrigiert: Liste und Ziel-Sichtbarkeit) | 60 | korrigiert
