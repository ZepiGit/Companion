# Ticket A-core-06

## Owned paths
- `crates/companion-core/src/overlay/app_locale/data.rs`
- `crates/companion-core/src/overlay/augments.rs`
- `crates/companion-core/src/overlay/callouts.rs`
- `crates/companion-core/src/overlay/inhibitors.rs`
- `crates/companion-core/src/overlay/item_diff.rs`
- `crates/companion-core/src/overlay/item_diff/view.rs`
- `crates/companion-core/src/overlay/jungle_route.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-06.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-06.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (180 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/overlay/app_locale/data.rs` (10)

1 | architecture | 149 | Alias-Tabellen unfilteriert exportiert, obwohl nur Edge-erreichbare Regeln wirken können | 40 | korrigiert
2 | config | 1–3 | Generator unterstützt `--check`, aber kein Gate ruft ihn auf — „Regenerate instead of editing“ ist unverdrahtet | 80 | bestätigt
3 | duplication | 1121–1130 | Fünf `SCRIPT_REGIONS`-Zeilen für die COMPLEX_TERRITORY-Wahl wirkungslos | 20 | neu
4 | duplication | 2, 6 | CLDR-Commit-Hash dreifach identisch geführt (Generator, Kopfkommentar, Konstante) | 85 | korrigiert
5 | duplication | 593, 915 | TERRITORY_ALIASES und COMPLEX_TERRITORY_ALIASES teilen Schlüsselraum und Wertelisten (Beobachtung, keine Zusammenführung vorgeschlagen) | 70 | neu
6 | unused-export | 5–6 | CLDR_COMMIT ist ein Provenienz-Marker ohne Produktaufrufer | 85 | korrigiert
7 | unused-export | 6 | `CLDR_COMMIT` ist ein reiner Test-Export ohne Produktaufrufer | 90 | bestätigt
8 | unused-export | 5–6 | `CLDR_COMMIT` ist ein nur von einem Test benutzter Export und dupliziert den Pin des Generators | 85 | korrigiert
9 | unused-export | 6 | `CLDR_COMMIT` nur über Re-Export und Test-Assertion genutzt | 20 | bestätigt
10 | unused-export | 13 | `EDGE_LOCALES` ist breiter als nötig exportiert — der `pub`-Re-Export wird nur vom Integrationstest genutzt | 70 | neu

### `crates/companion-core/src/overlay/augments.rs` (44)

11 | architecture | 148–165 | JSON-Umweg im Produktpfad der Plate-Geometrie | 55 | korrigiert
12 | architecture | 895 | Zwei identische `Origin`-Typen (`augments::Origin` und `minimap_layer::Origin`) im selben Elternmodul | 80 | korrigiert
13 | architecture | 1148, 200, 908 | `badges()` serialisiert typisierte Eingaben (`Origin`, Viewport) erst zu JSON, `layout()` parst sie zurück | 60 | korrigiert
14 | architecture | 148, 182, 200, 169, 1165 | Nur `layout`/`Layout` sind extern ungenutzt — `card_anchor`/`badge_layout`/`dispatch` sind die (frozen-)Golden-API eines Integrationstests | 70 | korrigiert
15 | dead-code | 129–144 | Golden-JSON-Schicht (badge_layout, metrics_json, dispatch) im Produktcode — schmaler als gemeldet | 40 | korrigiert
16 | docs | 1–13 | Doku verweist auf entfernte JS-Quellen und einen fehlenden Golden-Generator | 90 | korrigiert
17 | duplication | 383–479 | `source_matches` zweimal implementiert (core::overlay vs. champs_model) | 85 | korrigiert
18 | duplication | 288–481 | Blitz-Quellenprüfung `source_matches` ist zweimal in companion-core implementiert, URL-Bau vierfach | 80 | korrigiert
19 | duplication | 383–475, 336–380 | `source_matches` samt Helfern doppelt implementiert (augments vs. champs_model) | 85 | korrigiert
20 | duplication | 381–481 | source_matches ist in augments.rs und champs_model::augment_source fast vollständig dupliziert | 70 | neu
21 | duplication | 288–334 | JS-Werthelfer (`truthy`, `finite`, `strict_eq`) mehrfach kopiert | 90 | korrigiert
22 | duplication | 263–275 | Duplizierte JS-Helfer (truthy, js_trim, json_map, json_num) im Core | 80 | korrigiert
23 | duplication | 1001–1030 | `js_trim` und `to_fixed_2` doppelt — kanonische Fassungen existieren bereits | 85 | bestätigt
24 | duplication | 1015, 37, 41, 308 | Datei-interne JS-Helfer duplizieren bereits existierende Crate-Helfer (`js_trim`, `truthy`, `finite`, `clamp`) | 85 | korrigiert
25 | duplication | 1013–1029 | `js_trim` in augments.rs ist eine exakte Kopie von `profile_overview::js_trim` — zwei weitere Kopien gleicher Semantik übersehen/abgewertet | 90 | korrigiert
26 | duplication | 148–275 | `layout()` parst Geometrie/Origin mehrfach (JSON-Roundtrip über `card_anchor`) | 80 | bestätigt
27 | duplication | 1013–1029 | `js_trim` ist mehrfach implementiert | 90 | korrigiert
28 | duplication | 263–275 | `json_num`/`json_map` in drei Overlay-Modulen kopiert | 95 | korrigiert
29 | duplication | 263–275 | `json_num` und `json_map` sind in Overlay-Modulen kopiert | 90 | korrigiert
30 | duplication | 41–43 | `json_num`/`json_map` sind identische Kopien in drei Overlay-Modulen; `round2`/`clamp` nur teilweise zusammenführbar | 75 | korrigiert
31 | duplication | 263–276 | `json_num`/`json_map`-Helfer doppelt zu jungle_route und jungler | 90 | korrigiert
32 | duplication | 998–1011 | `to_fixed_2` dupliziert `format::js_fixed(value, 2)` | 85 | bestätigt
33 | duplication | 1015–1029 | `js_trim` dreimal vorhanden (zwei wortgleich, eine äquivalent umformuliert) | 95 | korrigiert
34 | duplication | 1017–1032 | Drittes textgleiches JS-Whitespace-Duplikat in `overlay/augments.rs` (von Lauf 1 übersehen) | 92 | neu
35 | duplication | 998–1013 | `to_fixed_2` ist `format::js_fixed(value, 2)` | 90 | bestätigt
36 | duplication | 295–318 | `truthy` und `finite_number` doppelt zu builds_model/rec_model | 90 | korrigiert
37 | duplication | 321–336 | `strict_eq` doppelt zu `strict_equals` in timeline | 80 | neu
38 | duplication | 895–913 | `Origin`-Typ in augments doppelt zu minimap_layer::Origin | 75 | neu
39 | duplication | 46–57 | Rect-Parser (`rect`/`rect_of`) validiert „brauchbares Rect“ zweimal | 65 | neu
40 | duplication | 295–297 | Truthiness- und Finite-Helfer sind im Crate mehrfach kopiert | 85 | korrigiert
41 | duplication | 319–333 | `strict_eq` in augments.rs dupliziert `strict_equals` in timeline.rs | 80 | neu
42 | duplication | 1001–1011 | `to_fixed_2` dupliziert `format::js_fixed(value, 2)` — nur im aufgerufenen Wertebereich äquivalent | 85 | korrigiert
43 | duplication | 33–35 | Rundungs-Helfer (to_fixed_2 in augments, js_round/to_fixed_1 im Core) ohne gemeinsame Basis | 30 | korrigiert
44 | duplication | 307–316 | `truthy` existiert in mindestens elf unabhängigen Implementierungen | 85 | korrigiert
45 | duplication | 59–69 | Origin-Validierung ist doppelt, und der Origin läuft als JSON durch `layout` | 65 | korrigiert
46 | duplication | 288–297 | `strict_eq`, `finite_number` und `integer` duplizieren Overlay- bzw. Core-Helfer | 70 | neu
47 | duplication | 895–917 | `Origin`-Typ doppelt im Overlay-Modell | 65 | korrigiert
48 | quality | 200–261 | Der Render-Pfad serialisiert Origin und Viewport je `badges()`-Aufruf nach JSON und parst sie pro Karte mehrfach zurück | 45 | korrigiert
49 | quality | 148–166 | `card_anchor` wird in `layout` als JSON erzeugt und sofort wieder ausgelesen | 70 | bestätigt
50 | quality | 169–178 | `Badge` wiederholt die Felder von `Layout` | 45 | bestätigt
51 | sonstige | 33–43 | Sammelfinding kleiner Helfer und Wrapper | 40 | korrigiert
52 | test-redundancy | 1164–1174 | Golden-`dispatch` und Helfer liegen im Produktcode — repo-weites Muster, kein augments-Sonderweg | 40 | korrigiert
53 | unused-export | 129–144 | `badge_layout`, `layout`, `card_anchor`, `dispatch` sind nur für den Golden-Harness öffentlich | 50 | korrigiert
54 | unused-export | 148–261, 1165–1174 | `pub fn card_anchor`/`badge_layout`/`layout` nur vom Golden-Dispatcher genutzt | 75 | korrigiert

### `crates/companion-core/src/overlay/callouts.rs` (18)

55 | architecture | 83, 109–111 | `Callouts::spoken`/`spoken()` ist reine Test-Buchführung ohne Produktleser | 88 | korrigiert
56 | dead-code | 83 | `Callouts::spoken()`-Zähler wird produktionstechnisch nie gelesen | 35 | korrigiert
57 | docs | 2 | Doc-Kommentare verweisen auf entfernte JS-Quellen und Oracle-Tool | 90 | korrigiert
58 | duplication | 261–627 | Die 61 Jungle-Ortnamen stehen zweimal — Core (Speech) und Backend (Graph) | 82 | korrigiert
59 | duplication | 196–204 | Zwei lokale `js_number`-Kopien neben `format::js_number_string` (erweitert) | 60 | korrigiert
60 | duplication | 628–650 | Zwei BCP-47-Parser im selben Modul (callouts vs. app_locale) – Klärung nötig | 35 | korrigiert
61 | duplication | 199–205 | `js_number` in `callouts.rs` dupliziert `format::js_number_string` (+ `loadscreen::js_number`) | 85 | bestätigt
62 | duplication | 197–205 | js_number() in callouts.rs ist identisch zu loadscreen::js_number | 75 | bestätigt
63 | duplication | 196–205 | `callouts::js_number` ist identisch mit `loadscreen::js_number` (dritte Variante in minimap_layer) | 80 | korrigiert
64 | duplication | 199–204 | `callouts::js_number` dupliziert `format::js_number_string` | 92 | bestätigt
65 | duplication | 629–650 | Nur die Subtag-Prädikate in `callouts::language_tag` duplizieren `app_locale` — die Parser selbst nicht | 55 | korrigiert
66 | duplication | 671–673 | Alias-Konstante FALLBACK_APP_LOCALE nur für Tests | 85 | bestätigt
67 | unused-export | 109 | Nur von Integrationstests genutzte `pub`-Einstiege `Callouts::spoken()` und `item_diff::compute()` (von Lauf 1 übersehen) | 65 | neu
68 | unused-export | 670–673 | `FALLBACK_APP_LOCALE` ist ein Test-only-Alias ohne Produktaufruf | 90 | korrigiert
69 | unused-export | 673 | Mehrere `pub`-Items sind nur datei- oder testintern genutzt und zu weit exportiert – aber `MAX_AGE_MS` muss `pub` bleiben | 75 | korrigiert
70 | unused-export | 673 | `FALLBACK_APP_LOCALE` — nur testgenutzter Re-Export von `app_locale::FALLBACK` | 95 | bestätigt
71 | unused-export | 673 | `FALLBACK_APP_LOCALE` ist ein ungenutzter Re-Export von `app_locale::FALLBACK` | 96 | bestätigt
72 | unused-export | 671–673 | `callouts::FALLBACK_APP_LOCALE` ist ein reiner Test-Re-Export | 92 | bestätigt

### `crates/companion-core/src/overlay/inhibitors.rs` (14)

73 | architecture | 238–258 | `inhibitors::PlacementGeometry` ist eine doppelte Geometry-Schicht mit JSON-Roundtrip via `Value` | 78 | bestätigt
74 | architecture | 199–232 | Inhibitoren machen einen unnötigen `InhibitorTimer → InhibitorTimerRow → spans`-JSON-Roundtrip im produktiven Minimap-Pfad | 80 | bestätigt
75 | duplication | 248–260 | Geometrie-Anker-Konvertierung doppelt in `inhibitors` und `relics` | 92 | bestätigt
76 | duplication | 96–105 | Inhibitor-Label-Formatter dupliziert `timers::clock_text` | 90 | bestätigt
77 | duplication | 96–105 | `inhibitors::format_label` ist identisch mit `timers::clock_text` | 90 | bestätigt
78 | duplication | 245–258 | Geometrie-zu-Anker-Konvertierung doppelt (inhibitors ↔ relics, jscpd-Paar) | 88 | bestätigt
79 | duplication | 98–106, 189 | `inhibitors::format_label` dupliziert `timers::clock_text` am einzigen Aufrufort | 85 | neu
80 | duplication | 245–259 | `From<&Geometry>`-Ankerkonvertierung 1:1 in `inhibitors.rs` und `relics.rs` (jscpd-Paar) | 90 | bestätigt
81 | duplication | 98–104 | `inhibitors::format_label` dupliziert `timers::clock_text` | 92 | bestätigt
82 | duplication | 98–105 | `format_label` (inhibitors) dupliziert `timers::clock_text` exakt — nicht nur `format::fmt_time` | 90 | korrigiert
83 | duplication | 245–258 | Anchor-Konvertierung `Geometry -> JSON-Map` ist doppelt implementiert (inkl. `unwrap()` in Bibliothekscode) | 85 | korrigiert
84 | quality | 18 | Mehrere `pub`-Items in `inhibitors.rs` werden nur dateiintern verwendet (Lauf-1-F9) | 60 | korrigiert
85 | unused-export | 18 | Inhibitor-Konstanten und `placement()`/`Placement` sind ohne externen Aufrufer `pub` | 90 | bestätigt
86 | unused-export | 16–40 | Überflüssige `pub`-Sichtbarkeit in inhibitors.rs (ohne MAX_AGE_MS) | 75 | korrigiert

### `crates/companion-core/src/overlay/item_diff.rs` (9)

87 | architecture | 34–57, 255–263 | `item_diff::compute` + `CatalogEntry`/`ItemCatalog` sind eine test-only Katalogschicht ohne Produktnutzer | 88 | bestätigt
88 | architecture | 143–151, 160–167, 292–300 | `ItemDiffModel.leader`/`Leader` wird produktiv nie gelesen – nur vom Golden-Serializer benötigt | 85 | korrigiert
89 | architecture | 111–165 | Weitere nur vom Golden-Serializer gelesene Felder an `ItemDiffModel`-Teiltypen (`key`, `deaths`, `assists`, `team`, `index`, `slot`) – Beobachtung | 50 | neu
90 | dead-code | 42–46 | `CatalogEntry::new` hat keinen Aufrufer | 90 | bestätigt
91 | test-obsolete | 33–63 | `item_diff::compute` mit `ItemCatalog`/`CatalogEntry` ist nur Testadapter | 80 | bestätigt
92 | test-redundancy | 36–57 | `compute`, `ItemCatalog` und `CatalogEntry` werden nur vom Golden-Test genutzt | 70 | bestätigt
93 | unused-export | 33–57 | Test-only Katalogpfad `item_diff::compute` mit `ItemCatalog` und `CatalogEntry` | 90 | korrigiert
94 | unused-export | 42–46 | `CatalogEntry::new` ungenutzt (löschen); `placement`/`Placement`/`SHADOW_DIRS`/`DURATION_S`/`KEYS` nur dateiintern (Sichtbarkeit senken, nicht löschen) | 85 | korrigiert
95 | unused-export | 42–57 | `CatalogEntry::new` ungenutzt; `compute`/`ItemCatalog` nur Test-API | 80 | korrigiert

### `crates/companion-core/src/overlay/item_diff/view.rs` (34)

96 | architecture | 74–145 | DOM-Render-Schicht der ItemDiffView hat keinen Produktkonsumenten — nur das JS-Golden | 85 | korrigiert
97 | architecture | 74–174 | Große Teile von ItemDiffView werden in der Produktion nicht gelesen (Migrationsrest) | 75 | korrigiert
98 | architecture | 37–63 | AssetVersions überlappt die Versionsfelder von Assets, ist aber kein Drop-in | 35 | korrigiert
99 | architecture | 33–64 | Asset-URL-Helfer im Item-Diff-Modul, teils Duplikat zu assets_url.rs | 70 | korrigiert
100 | dead-code | 73–83 | Sammel: View-Felder ohne Produktverbraucher, nur durch Golden-Test erreichbar | 65 | bestätigt
101 | dead-code | 114–155 | Slot-, Namen- und Porträt-Pfad des Item-Diff-Modells ohne Renderer | 90 | korrigiert
102 | dead-code | 74–111 | Delta-, Kills- und Team-Textpfad ohne Produktnutzung | 85 | korrigiert
103 | docs | 1–15 | Modul-Doku verweist auf entfernte JS-Dateien und auf ein Panel, das es nicht mehr gibt | 90 | korrigiert
104 | duplication | 38–65, 398–453 | Data-Dragon-URL-Builder duplizieren `assets_url.rs` (inkl. doppelter Versions-Fallback-Typ und CDN-Literal) | 85 | bestätigt
105 | duplication | 245–254 | `whole()` (String(Math.round)) ist mehrfach vorhanden — mit abweichender Semantik an zwei Stellen; Produktnutzung in Lauf 1 falsch | 75 | korrigiert
106 | duplication | 398–411, 417–433, 440–453 | Icon-URL-Bau und Patch-Fallback-Logik doppelt zu `assets_url.rs` | 75 | korrigiert
107 | duplication | 52–63 | Asset-URL-Bau und Patch-Fallback doppelt zu assets_url.rs | 85 | korrigiert
108 | duplication | 398–411 | Item- und Champion-Icon-URLs in view.rs parallel zu assets_url.rs | 85 | korrigiert
109 | duplication | 245–254 | `js_round` (Math.round) mehrfach als Produktivcode definiert; `whole` ist eine Kopie | 70 | korrigiert
110 | duplication | 267–296, 74–223 | Delta-Klassifikation existiert zweimal — View berechnet Text/Art/Pfeil, die egui-Scoreboard-Kopfliste rechnet sie aus Rohwerten neu | 65 | bestätigt
111 | duplication | 33–64 | AssetVersions dupliziert die Patch-Felder von Assets und ItemDb | 55 | korrigiert
112 | duplication | 47–66 | Data-Dragon-Versionsfallback, Jade-Offset und URL-Bau doppelt zu assets_url.rs | 80 | korrigiert
113 | duplication | 267–299 | Delta-Klassifikation (Vorzeichen/Pfeil) zweimal, Textformate inkompatibel | 50 | korrigiert
114 | duplication | 440–453, 417–433 | `portrait_url` durchsucht Slugs linear und formatiert die Champion-URL ein zweites Mal — innerhalb derselben Datei dupliziert | 90 | neu
115 | duplication | 267–299 | Delta-Pfeil im Overlay-Panel parallel zu DeltaView | 55 | korrigiert
116 | duplication | 387–393 | Item-Namens-Fallback doppelt, über die Crate-Grenze hinweg | 65 | korrigiert
117 | duplication | 245–254 | Math.round-Logik mehrfach implementiert – mit drei verschiedenen Semantiken | 65 | korrigiert
118 | duplication | 247–254 | `whole()` (String(Math.round)) kopiert verstreute `js_round`-Varianten; kein Helfer in `format.rs` | 65 | korrigiert
119 | duplication | 422–428 | +60000-Offset-Auflösung der Champion-ID doppelt | 85 | bestätigt
120 | duplication | 240–243 | `whole_id` dupliziert den JS-Ganzzahl-Check (`fract() == 0` + Safe-Integer-Grenze) | 80 | bestätigt
121 | duplication | 31 | `TIMER_MODES`-Konstante dupliziert (`MODES` in view.rs vs. timeline.rs) | 95 | bestätigt
122 | duplication | 241–243 | `whole_id()` reimplementiert die Ganzzahligkeitsprüfung mit abweichender Grenze und ohne Negativ-Sperre | 70 | korrigiert
123 | duplication | 241–243 | whole_id dupliziert das kernweite JS-Ganzzahl-Muster mit abweichender Schranke | 40 | neu
124 | duplication | 30–31 | `MODES` dupliziert `TIMER_MODES` aus `timeline.rs` | 95 | bestätigt
125 | duplication | 241–243 | `whole_id` dupliziert den Safe-Integer-Id-Guard | 50 | neu
126 | duplication | 30–31 | Konstante TIMER_MODES zweimal definiert | 85 | bestätigt
127 | duplication | 30–31 | Doppelte Konstante TIMER_MODES | 95 | bestätigt
128 | frontend | 124–155 | Egui-Panel malt keine Slots, Icons, Kills und Porträts; Mapping-Doku verweist auf fehlende Panel-Tests | 65 | korrigiert
129 | unused-export | 247 | `whole` ist nur per Integrationstest öffentlich — Sichtbarkeit ohne Produktnutzer | 95 | bestätigt

### `crates/companion-core/src/overlay/jungle_route.rs` (51)

130 | architecture | 399–413 | Geometrie und Origin laufen über `serde_json::Value` hin und her, obwohl die Typen vorliegen | 60 | korrigiert
131 | architecture | 1252–1284 | Geometrie und Origin werden für `compute_points` in JSON gewandelt und zurückgelesen | 50 | bestätigt
132 | architecture | 187–288 | `admit` liest `admit_live`-JSON zurück in eine Struktur | 55 | bestätigt
133 | architecture | 1196–1203 | `view()` serialisiert typisierte Geometrie zu JSON und liest Punkte als JSON zurück statt typisiert zu rechnen | 80 | korrigiert
134 | architecture | 187–280 | `admit_live` (pub, Value) und `admit` (privat, typisiert) sind dieselbe Admission zweimal — die pub-Value-Variante existiert nur fürs Oracle | 90 | korrigiert
135 | architecture | 262–287 | Admission wird in `admit_live` als JSON gebaut und in `admit` sofort wieder gelesen | 55 | korrigiert
136 | dead-code | 323–338 | Golden-only JSON-Dispatch-Schicht im Produktionsmodul | 75 | korrigiert
137 | dead-code | 325–338 | Golden-Oracle-Wrapper und -Dispatcher im Produktcode | 70 | korrigiert
138 | dead-code | 34–35 | Farbstrings, Tone::css, Side::as_str (und Status::as_str) nur für Tests/Golden | 60 | korrigiert
139 | docs | 1–2 | Kommentare verweisen auf gelöschte `ui/`-Dateien und JS-Funktionen | 90 | bestätigt
140 | docs | 1–2 | Doku verweist auf nicht mehr vorhandene JS-Dateien | 95 | bestätigt
141 | duplication | 37–155 | Kamp-Lokatoren doppelt in jungle_route.rs und timers.rs | 90 | korrigiert
142 | duplication | 31 | Camp-Locator-Tabelle (12 Riot-Camps) doppelt zu `timers::SR_LOCATORS`, Weltgröße dreifach | 90 | bestätigt
143 | duplication | 46–155 | Map-11-Camp-Locator-Tabelle doppelt (CAMPS und SR_LOCATORS) | 80 | korrigiert
144 | duplication | 713–730 | Typisierter Produktpfad läuft über JSON-Roundtrips (`admit`, `geometry_value`/`origin_value`, Punkte-Rückbau in `view`) | 75 | neu
145 | duplication | 31 | Zwölf Camp-Koordinaten doppelt gepflegt (core jungle_route, core timers; ID-Liste zusätzlich im Backend) | 88 | korrigiert
146 | duplication | 1288–1322 | Howard-Hinnant-Civil-Datum fünfmal implementiert (nicht dreimal) | 80 | korrigiert
147 | duplication | 448–496 | Typed-Projektion läuft über Value-Roundtrip (`geometry_value`/`origin_value` + Rücklesen) | 80 | korrigiert
148 | duplication | 164–166 | Identische JSON-Helfer `finite`, `num`/`json_num` und `json_map` in mehreren overlay-Modulen | 90 | korrigiert
149 | duplication | 33 | `iso_string` kopiert `civil_from_days` (Hinnant) aus `profile_overview/clock.rs`; `MAX_DATE_MS` dreifach | 90 | bestätigt
150 | duplication | 164–166 | Identische JSON-Helfer finite/num/json_map – engerer identischer Kern als Lauf 1 annahm | 85 | korrigiert
151 | duplication | 164–166 | JSON-Kleinhelfer `finite`/`num`/`json_map` wortgleich in drei Overlay-Modulen | 90 | korrigiert
152 | duplication | 164–166 | `finite`/`num`/`json_map` — identische Value-Helfer auch in `jungler.rs` und `augments.rs` | 95 | korrigiert
153 | duplication | 1288–1322 | Zivildatum-Algorithmus (Hinnant) doppelt, auch in anderen Crates | 85 | korrigiert
154 | duplication | 596–613 | Drei `blue/red`-Enums für dieselbe Sache (core `Side`, ipc `JungleRouteSide`, Backend `JungleRouteSide`) | 80 | korrigiert
155 | duplication | 1288–1320 | Hinnant-`civil_from_days` zum dritten Mal implementiert statt `profile_overview/clock.rs` zu nutzen | 90 | korrigiert
156 | duplication | 1288–1322 | `iso_string` dupliziert den Hinnant-Algorithmus `civil_from_days` aus `profile_overview/clock.rs` | 85 | bestätigt
157 | duplication | 1288–1322 | `iso_string` dupliziert den `civil_from_days`-Algorithmus aus `profile_overview/clock.rs` | 85 | korrigiert
158 | duplication | 299–321 | `copy_steps` und `point_steps` — zwei fast identische Step-Parser in einer Datei | 85 | korrigiert
159 | duplication | 297–319 | Schritt-Parsing zweimal in einer Datei – eine der Kopien fehlt die i32-Bereichsprüfung | 82 | bestätigt
160 | duplication | 299–321 | Zwei Step-Parser mit divergierender Validierung (point_steps ohne i32-Bereichsprüfung) | 60 | neu
161 | duplication | 299–319 | `copy_steps` und `point_steps` — zwei fast identische Step-Parser mit divergierender `campId`-Prüfung | 75 | korrigiert
162 | duplication | 499–504 | Drei `m:ss`-Uhren in der Overlay-Familie (ceil, ceil-geclampt, floor) | 75 | bestätigt
163 | duplication | 499–504 | Clock-Formatierer – ceil-Varianten vereinigbar, Rückfrage aus Lauf 1 aufgelöst | 75 | korrigiert
164 | duplication | 31 | Map-11-Weltgröße 14850 mehrfach literalisiert | 75 | korrigiert
165 | duplication | 499–504 | `format_clock` dupliziert `timers::clock_text` (ceil + `m:ss`) | 70 | korrigiert
166 | duplication | 499–504 | `format_clock` dupliziert `timers::clock_text` (Ceil + m:ss) | 80 | neu
167 | duplication | 168–170 | `valid_champion` und Schritt-Validierung im Backend wortgleich nachgebaut | 80 | korrigiert
168 | duplication | 169–171 | `valid_champion` doppelt zu `valid_champion_key` im Backend | 85 | neu
169 | duplication | 26 | `SOURCE`-Tag und `CAMP_IDS`-Liste doppelt im Backend (`blitz-junglePaths`, 12 Blitz-IDs) | 90 | neu
170 | quality | 448–497 | view() baut Value-Geometrie, um sie sofort wieder in At-Punkte zurückzulesen | 65 | neu
171 | quality | 187–283 | `admit_live` → JSON-`Value` → `admit()` zurücklesen (Roundtrip statt typisierter Admission) | 75 | bestätigt
172 | quality | 299–321 | Camp-ID-Prüfung in `copy_steps` und `point_steps` uneinheitlich | 85 | bestätigt
173 | quality | 187–288 | admit-Pipeline serialisiert zwischen Admitted-Struktur und Value hin und her | 55 | korrigiert
174 | quality | 508–516 | `metrics`, `Metrics` und `RingMetrics` sind `pub`, werden aber nur in der Datei genutzt | 80 | bestätigt
175 | test-obsolete | 1324–1344 | Golden-Oracle-Dispatcher und Helfer in Produktcode, nur für Parität mit gelöschter JS-Datei | 75 | korrigiert
176 | test-obsolete | 34–35 | Nur von Tests genutzte Hilfsmethoden und zu weit sichtbare Items | 60 | korrigiert
177 | unused-export | 1325 | Vier test-only `dispatch`-Shims in der Produktions-API der Overlay-Modelle | 90 | korrigiert
178 | unused-export | 187 | Neun nur fürs Golden-Oracle bzw. nur dateiintern genutzte `pub` Items — Produktpfad nutzt die internen/typisierten Entsprechungen | 90 | korrigiert
179 | unused-export | 187 | Rein golden-/testbediente `pub`-Funktionen ohne Produktaufrufer außerhalb des Moduls | 85 | korrigiert
180 | unused-export | 187 | Nur fürs Golden benötigte `pub`-Oberfläche (7 Funktionen plus `Metrics`/`RingMetrics`) | 75 | korrigiert
