# Ticket C-app-09

## Owned paths
- `crates/companion-app/src/profile/collection_state.rs`
- `crates/companion-app/src/profile/collection_tests.rs`
- `crates/companion-app/src/profile/history/backfill.rs`
- `crates/companion-app/src/profile/history/chain_tests.rs`
- `crates/companion-app/src/profile/history/detail.rs`
- `crates/companion-app/src/profile/history/gold_curve.rs`
- `crates/companion-app/src/profile/history/mod.rs`
- `crates/companion-app/src/profile/history/row.rs`
- `crates/companion-app/src/profile/history/ssr_tests.rs`
- `crates/companion-app/src/profile/history/state.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-09.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-09.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (157 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/profile/collection_state.rs` (11)

1 | architecture | 231–265 | `Finished` und der `bool` von `WardImages::finish` werden in der Produktion verworfen | 60 | korrigiert
2 | dead-code | 160–163 | `CollectionState::cached` ist außerhalb von Tests ungenutzt | 95 | bestätigt
3 | dead-code | 161–163 | `CollectionState::cached` ist test-only, aber ohne `#[cfg(test)]` als Produktions-API exponiert | 90 | korrigiert
4 | dead-code | 160–163 | `CollectionState::cached()` wird nur von Tests benutzt | 85 | korrigiert
5 | dead-code | 160–163 | `CollectionState::cached` ist nur für Tests da und steht im Produktionscode | 90 | korrigiert
6 | duplication | 141–169, 222–246, 406–450 | Handgerollte Request-Zähler in `collection_state.rs` statt `LoadSequence` | 65 | korrigiert
7 | quality | 55–68, 367 | Ungenutzte Fehlermeldung im Cache-Enum `Answer::Failed(String)` zur Einheitvariante vereinfachen | 85 | korrigiert
8 | quality | 38, 95, 138, 405 | `FetchKey.account` wird nirgends gelesen; `PartialEq`-Derives auf `Page`/`CollectionState`/`WardImages` ohne Wertvergleich | 65 | neu
9 | quality | 59 | `Answer::Failed(String)` speichert eine Fehlermeldung, die nie gelesen wird | 35 | bestätigt
10 | quality | 54–70 | Unparsbare Objekt-Antworten werden still zum Leer-Zustand (`NoData`/`Empty`) | 35 | korrigiert
11 | test-obsolete | 161–164, 231–265, 354–364, 398, 463 | Nur von Tests konsumierte API `CollectionState::cached()` und Rückgabewert `Finished` von `finish()` entfernen | 80 | korrigiert

### `crates/companion-app/src/profile/collection_tests.rs` (27)

12 | docs | 3–5 | Kommentar verweist auf ein nicht vorhandenes Oracle-Skript | 90 | korrigiert
13 | duplication | 251–268 | Fehlende lokale Helfer – wiederholte Setups innerhalb der Datei (jscpd-Paare Z. 86/106/131) | 85 | korrigiert
14 | duplication | 53–128 | `HoldBackend` dupliziert `test_support::Script` inkl. `calls_of` und leerem `subscribe` | 80 | korrigiert
15 | duplication | 53–128, 131–158 | Eigene Backend-/Poll-Infrastruktur (`HoldBackend`, `Chains`) statt gemeinsamer `test_support`-Helfer | 75 | korrigiert
16 | duplication | 131–158 | `Chains` dupliziert den `settle`-Executor in `state.rs` (nicht die Inline-Polls) | 70 | korrigiert
17 | duplication | 33–48 | Golden-Datei-Parsing pro Modul mehrfach neu implementiert | 85 | korrigiert
18 | duplication | 591–596 | `ChampionAsset`-Builder in mehreren Profil-Testdateien kopiert | 50 | korrigiert
19 | duplication | 587–602 | Katalog-Assets inline statt `catalog_of("Ahri")` | 95 | bestätigt
20 | duplication | 588–604 | Inline gebaute Ahri-Assets duplizieren den vorhandenen Helfer catalog_of | 85 | neu
21 | duplication | 589–601, 742–760 | `catalog_of()` wird nicht wiederverwendet – identischer Inline-Bau in `every_render_takes_the_catalog…` | 90 | bestätigt
22 | duplication | 589–602, 742–756 | Inline-`ChampionAsset`-Aufbau dupliziert den vorhandenen Helfer `catalog_of` | 90 | neu
23 | duplication | 29–48 | Golden-Loader und Preview-Fixture doppelt in `collection_tests.rs` und `collection_ssr_tests.rs` | 85 | korrigiert
24 | duplication | 866–874 | `summoner()`-Fixture doppelt (collection_tests vs. chain_tests) | 90 | bestätigt
25 | duplication | 76–83 | `calls_of` und Aufrufaufzeichnung doppelt zu `test_support::Script` | 70 | korrigiert
26 | duplication | 340–346 | Wiederholtes Setup „älterer Request, neuerer Request“ in zwei Tests | 60 | bestätigt
27 | duplication | 866–874 | `summoner()`-Helfer zweimal, in `chain_tests.rs` und `collection_tests.rs` | 60 | bestätigt
28 | duplication | 251–257 | Duplizierte Fixture-Antwort-Auswahl in `replay` | 90 | bestätigt
29 | duplication | 866–874 | Lokaler `summoner`-Helfer dupliziert den identischen Helfer in `chain_tests.rs` | 70 | neu
30 | duplication | 329–331 | `ahri_page()` dupliziert `ahri_collection()` aus lifecycle_tests | 95 | bestätigt
31 | duplication | 329–331 | Ahri-Skin-JSON an drei Stellen | 70 | korrigiert
32 | duplication | 76–83 | Doppelter `calls_of`-Helfer in HoldBackend und test_support | 80 | korrigiert
33 | duplication | 250–256 | Identische Antwort-Auflösung für Owned und Catalog in replay() | 85 | korrigiert
34 | duplication | 700–703 | Ward-Chain-Spawn ohne `Session`-Methode zweimal | 80 | korrigiert
35 | duplication | 340–346 | Gleiche Zwei-Anfragen-Vorbereitung in zwei Tests | 85 | korrigiert
36 | duplication | 699–702 | Der Ward-Chain-Spawn steht zweimal, mit wiederholtem Klonen von host und backend | 75 | korrigiert
37 | quality | 284–298 | replay() ignoriert 88 der ~137 Golden-Aktionen, der Testname behauptet mehr | 50 | korrigiert
38 | test-redundancy | 642–652 | Gone-Card-Prüfung auf WardImages-Ebene teilweise durch Kettentest und Gleichheitstest abgedeckt | 35 | bestätigt

### `crates/companion-app/src/profile/history/backfill.rs` (15)

39 | duplication | 40–83 | `run_sync` und `run_backfill` teilen den kompletten Lauf-Rahmen (jscpd-Paar) | 90 | bestätigt
40 | duplication | 40–54 | run_sync und run_backfill wiederholen dieselbe Kettenlogik | 65 | bestätigt
41 | duplication | 40–54 | Gleicher Run-Ablauf in run_sync und run_backfill | 85 | korrigiert
42 | duplication | 40–54 | Sync- und Backfill-Lauf mit gleichem Rumpf in backfill.rs | 70 | bestätigt
43 | duplication | 40–83 | `run_sync`/`run_backfill` (backfill.rs) sind bis auf Command und Outcome-Funktion identisch — Skelett einmal extrahieren | 85 | korrigiert
44 | duplication | 40–54, 60–81 | `run_sync` und `run_backfill` teilen dieselbe Invoke-Shell | 80 | korrigiert
45 | duplication | 40–83 | `run_sync` und `run_backfill` teilen den identischen Abschluss der Lauf-Kette | 85 | korrigiert
46 | duplication | 40–54 | Gleicher Lauf-Rumpf in run_sync und run_backfill | 80 | korrigiert
47 | duplication | 147–153, 155–163 | Die beiden Sync-Buttons sind fast identisches rsx!-Markup | 55 | korrigiert
48 | duplication | 114–118, 141 | Redundanter Leerstring-Zweig beim Decode der Queue-Auswahl; Encode/Decode nur implizit inverse | 90 | korrigiert
49 | duplication | 33–35 | Parallele JSON-Lese-Helfer für Backend-Antworten — nur die `Option`-Variante ist zusammenführbar | 60 | korrigiert
50 | duplication | 65 | stored_region dreifach identisch zu region_or_default und rec_region (GLOBAL-Default) | 80 | neu
51 | duplication | 87 | Identische i18n-Closure `let t = …` an 35 Stellen (Sammel-Finding, Anker in dieser Datei) | 30 | korrigiert
52 | duplication | 87 | Übersetzungs-Closure `let t = move \|key\| i18n_ctx::tr(lang, key).into_owned()` ist im Profil-Baum kopiert (5× in den Scope-Dateien) | 70 | korrigiert
53 | quality | 64–70 | expect im Laufzeit-Befehlspfad von run_backfill | 65 | korrigiert

### `crates/companion-app/src/profile/history/chain_tests.rs` (21)

54 | docs | 1–7 | Veraltete Verweise auf gelöschtes `ui/` und fehlenden Oracle | 85 | korrigiert
55 | duplication | 541–562 | Riot-/Skill-Timeline-Verzweigung statt vorhandenem ask()-Helfer | 80 | korrigiert
56 | duplication | 534–575, 621–649, 908–958, 977–1035, 26… | Riot/Skill-Dispatch (`ask`, Command-Name, Cache-IDs) wiederholt | 85 | korrigiert
57 | duplication | 22–46 | Golden-Datei-Helfer doppelt und mehrfach geparst | 85 | korrigiert
58 | duplication | 542–546 | Wiederholte Riot/Skill-Verzweigung und Park-Muster trotz vorhandenem `ask`-Helfer | 50 | korrigiert
59 | duplication | 24–46 | Wiederholte Golden-Parses, fünf Waker-Konstruktionen und ungenutzter `ask()`-Helfer — in Testhelfer ziehen | 70 | korrigiert
60 | duplication | 22–46, 312, 450 | Golden-Loader vierfach in der Datei, wortgleich in `ssr_tests.rs` | 90 | korrigiert
61 | duplication | 265–282 | Sync-/Backfill-Verzweigung zweimal ausgeschrieben | 90 | korrigiert
62 | duplication | 168–173 | Park-Idiom und Neu-Öffnen mehrfach ausgeschrieben | 75 | korrigiert
63 | duplication | 502–512 | Fünf handgerollte Cache-Füllschleifen (50 Spiele) — ein `fill`-Helfer fehlt, `ask()` wird nur an vier Stellen genutzt | 60 | neu
64 | duplication | 793–825, 833–871 | Parked-erster-Detail-Request-Aufbau zweimal (`stale_detail` vs. Cache-Test) | 75 | neu
65 | duplication | 169–172, 802–803, 845–854, 924–925, 100… | Parked-Poll-Boilerplate (`Context::from_waker(Waker::noop())` + `is_pending`) wiederholt | 85 | korrigiert
66 | duplication | 407–411 | Kleine Lese- und Assert-Helfer inline wiederholt | 55 | korrigiert
67 | duplication | 209–216 | Own-Profile-Fixture zweimal per JSON-Literal gebaut | 70 | neu
68 | duplication | 25–47 | `golden()` und `golden_args()` duplizieren Golden-Parsing und Case-Lookup | 65 | neu
69 | duplication | 209–241 | Setup-Duplikat im Event-Test statt gemeinsamem Helfer für das Own-Profil | 45 | korrigiert
70 | duplication | 210–215, 675–680 | Own-Profile-Fixture zweimal gebaut (Closure in Test vs. `after_the_event`) | 70 | korrigiert
71 | quality | 331 | SyncKind fünfmal voll qualifiziert statt importiert | 95 | bestätigt
72 | quality | 651–662 | Unlesbare Timeline-Antwort ist ungetestet — das vorgeschlagene Shape `json!([])` scheitert aber nachweislich | 70 | korrigiert
73 | test-redundancy | 152–158 | `a_host_starts_empty_until_its_first_fill` ist durch SSR-Test plus Rebuild-Asserts an :229-230 bereits abgedeckt | 70 | korrigiert
74 | test-redundancy | 134–138 | Assertion gegen die Golden-Datei statt gegen Produktcode | 40 | korrigiert

### `crates/companion-app/src/profile/history/detail.rs` (18)

75 | dead-code | 345 | Tote Suffixe/Klassen in detail.rs und mod.rs (`md-champbtn`, `shard-dot on`, `data-team-id`/`data-unknown-team`, `match-list`, `.profile-chart-wrap canvas`) | 75 | neu
76 | dead-code | 418 | `.md-team-name.theirs` wird nie gesetzt | 80 | korrigiert
77 | dead-code | 345 | Zwei verwaiste DOM-Hooks ohne Konsument (md-champbtn, data-unknown-team) | 70 | korrigiert
78 | duplication | 36–91 | Die Detail-Hülle (`div#match-detail` + Notiz) ist in `MatchDetailPanel` fünfmal ausgeschrieben | 75 | korrigiert
79 | duplication | 255–317 | `Loadout`, `Strip` und `RunesBox` bauen parallele Icon-Schleifen über drei Enums in core | 60 | korrigiert
80 | duplication | 50–80, 172–205, 352–355 | Wiederholte Mini-Render-Muster in `detail.rs` (Klassenbau, Hinweiszeilen, Champion-Icon, Shard-Punkt) | 85 | korrigiert
81 | duplication | 51–61 | detail.rs: doppelte Klassenberechnung und vierfach wiederholter Panel-Wrapper | 75 | bestätigt
82 | duplication | 172–206 | `OptionView`/`TreeImage` duplizieren die `on`-Klassenlogik; `TreeImage` ist ein reiner Pass-through | 95 | bestätigt
83 | duplication | 172–206 | `OptionView`/`TreeImage` sind bis auf das umschließende Element identisch — eine Komponente mit `bare`-Zweig genügt | 75 | korrigiert
84 | duplication | 171–206 | `OptionView` und `TreeImage` duplizieren die „on“-Klassenbildung | 85 | korrigiert
85 | duplication | 178–182 | Klassen-Zusammenbau "on" zweimal in detail.rs | 60 | korrigiert
86 | duplication | 177–181 | Identische Lit-Klassenberechnung in `OptionView` und `TreeImage` | 50 | neu
87 | duplication | 68–71 | Inline-Kopie der Komponente ProviderDiagnostic | 85 | korrigiert
88 | duplication | 38 | Der `t`-Closure-Einzeiler „`move \|key\| i18n_ctx::tr(lang, key).into_owned()`“ steht in jeder Komponente neu | 55 | korrigiert
89 | frontend | 136–142 | StripSource kopiert die Runen aller Teilnehmer in jede Spieler-Zeile | 30 | korrigiert
90 | quality | 117–119 | Verschachteltes Option<Option<Board>> für das Runen-Brett | 70 | korrigiert
91 | quality | 283–289, 427 | `StripSource`/`strips` wird pro Spieler tief geklont (JSON-Runen aller Teilnehmer), obwohl nur ein Index gelesen wird | 80 | bestätigt
92 | quality | 223, 230, 239, 424 | `BoardView`/`Teams` klonen mit `iter().cloned()`, obwohl die Eingaben owned sind — und klonen danach erneut in den Zeilen | 70 | neu

### `crates/companion-app/src/profile/history/gold_curve.rs` (2)

93 | dead-code | 37 | Tote data-i18n-Attribute auf Rust-gerenderten Panel-Titeln (gold_curve.rs, row.rs) | 60 | neu
94 | duplication | 24 | Translator-Closure `let t = move \|key\| i18n_ctx::tr(lang, key).into_owned()` im Profil-Tab wiederholt | 95 | korrigiert

### `crates/companion-app/src/profile/history/mod.rs` (19)

95 | architecture | 50 | Sichtbarkeit zu weit für Items, die nur innerhalb von `history` genutzt werden | 65 | korrigiert
96 | duplication | 50–100 | Sechs `spawn_*`-Wrapper in history/mod.rs wiederholen `host_of` + `spawn_forever` | 85 | bestätigt
97 | duplication | 112–124 | SVG-Shape-Renderer zweimal implementiert (ShapeNode vs. SparkShapeNode) | 90 | korrigiert
98 | duplication | 50–101 | Sechs `spawn_*`-Wrapper in mod.rs wiederholen denselben `spawn_forever`-Rahmen | 85 | bestätigt
99 | duplication | 50–99 | Sechs fast gleiche spawn-Wrapper in history/mod.rs | 65 | korrigiert
100 | duplication | 111–123 | Zwei nahezu identische SVG-Shape-Komponenten (`ShapeNode` / `SparkShapeNode`) | 85 | bestätigt
101 | duplication | 110–123 | Zwei SVG-`ShapeNode`-Implementierungen nebeneinander (`history/mod.rs` vs. `profile/lp_chart.rs`) | 70 | korrigiert
102 | duplication | 50–99 | Elffach identisches `host_of` + `spawn_forever`-Muster in `profile/` | 45 | korrigiert
103 | duplication | 112–123 | Zwei SVG-Shape-Modelle und zwei Shape-Renderer | 80 | korrigiert
104 | duplication | 112–124 | `ShapeNode` (history) und `SparkShapeNode` (lp_chart) sind dieselbe Komponente | 90 | bestätigt
105 | duplication | 110–123 | ShapeNode und SparkShapeNode sind dieselbe SVG-Knotenkomponente | 65 | korrigiert
106 | duplication | 48–99 | Sechs spawn_*-Wrapper mit identischem Gerüst | 40 | korrigiert
107 | duplication | 50–100 | Sechs `spawn_*`-Wrapper in `history/mod.rs` mit identischem `host_of`+`spawn_forever`-Gerüst | 60 | korrigiert
108 | frontend | 162–168 | Trefferliste und Shapes werden pro Render vollständig geklont (Sammelfinding, nur Beobachtung) | 20 | korrigiert
109 | quality | 212, 159–164 | `MatchesSection` klont alle HistoryRows für `Recap`, obwohl das Modell nur `&[HistoryRow]` braucht | 85 | korrigiert
110 | quality | 112–121 | ShapeNode-/Iteration-Klone in Perf- und Gold-Diagrammen: jede `SvgShape` wird zweimal tief kopiert | 70 | korrigiert
111 | quality | 159 | HistoryView ist pub, wird aber nur intern und in Tests genutzt | 70 | bestätigt
112 | quality | 14–18 | Fünf history-Untermodule sind pub, obwohl nur profile-interne und Test-Module darauf zugreifen (Sammelfinding, neu) | 60 | neu
113 | unused-export | 14–20, 112, 50–112 | `pub`-Module und -Komponenten auf `pub(crate)`/`pub(super)` einschränken (Sammel-Finding) | 85 | korrigiert

### `crates/companion-app/src/profile/history/row.rs` (1)

114 | duplication | 120 | Panel-ID `match-detail-{game_id}` zweimal formatiert (aria-controls-Vertrag) | 90 | bestätigt

### `crates/companion-app/src/profile/history/ssr_tests.rs` (21)

115 | docs | 3–5 | Doc-Kommentar verweist auf nicht vorhandene Datei `ui/profile-view.js` | 55 | korrigiert
116 | duplication | 89–93 | Helfer `render`, `count` und `position` in mindestens zehn Testmodulen kopiert — vorhandenes `test_support` nicht genutzt | 60 | korrigiert
117 | duplication | 466–515 | Detail-Panel-Seeds in zwei Tests duplizieren `panel_over` weitgehend von Hand | 80 | korrigiert
118 | duplication | 89–137 | Identische SSR-Helfer (`render`/`count`/`position`) im Profil-Modulbaum dupliziert | 85 | korrigiert
119 | duplication | 89–93 | `render`-Helfer (VirtualDom + dioxus-ssr) in zahlreichen Testdateien wortgleich kopiert | 90 | korrigiert
120 | duplication | 129–136 | `count`/`position`-Helfer in mehreren profile-Testmodulen kopiert | 90 | korrigiert
121 | duplication | 474–480 | Detail-Panel-Seeding (`PanelSlot`-Insert plus `MatchDetailPanel`-rsx) dreifach in derselben Datei | 75 | korrigiert
122 | duplication | 46–87 | Tabellenbau in `assets()` vierfach mit identischem Closure-Muster | 90 | korrigiert
123 | duplication | 31–44 | `golden()`-Helfer und `GOLDEN`-Konstante identisch zu `history/chain_tests.rs` | 80 | neu
124 | duplication | 89–95 | Generische SSR-Helfer `render`/`count`/`position` mehrfach kopiert | 95 | korrigiert
125 | duplication | 511–513 | Panel- und Eigenprofil-Setup innerhalb der Datei mehrfach ausgeschrieben | 65 | korrigiert
126 | duplication | 32–43 | `golden(id)`-Extraktor mehrfach kopiert, parst die GOLDEN-Datei bei jedem Aufruf neu | 95 | korrigiert
127 | duplication | 31–43 | `golden(id)`-Loader in history/ssr_tests.rs verbatim identisch mit history/chain_tests.rs | 90 | bestätigt
128 | duplication | 99–127 | App-Kontext-Harness `render_in_app_over` dupliziert das Grundgerüst von `render_panel_in_year` | 40 | korrigiert
129 | duplication | 613–633 | img-Tag-Parser `images_of` dupliziert das Attribut-Extraktionsmuster von `sources_of`/`img_labels` | 45 | korrigiert
130 | duplication | 34–43 | Golden-Case-Lookup ein drittes Mal in `chain_tests::golden_args` nachgebaut | 80 | neu
131 | duplication | 431–435 | Profil-JSON-Fixture des eigenen Spielers inline wiederholt | 35 | korrigiert
132 | quality | 31–43 | `golden()` parst die komplette Golden-Datei bei jedem Aufruf neu | 95 | korrigiert
133 | quality | 356–379 | Hook-Schleife der Spaltenreihenfolge prüft per Substring, drei Hooks kollidieren mit Container-Klassen | 75 | korrigiert
134 | test-redundancy | 241–256 | Gleiche Eingabe wird mehrfach gerendert — disjunkte Assertions in einem Render zusammenfassen | 70 | korrigiert
135 | test-redundancy | 887–896 | Testname verspricht „both profiles“, Test ist Teilmenge bestehender Tests | 65 | korrigiert

### `crates/companion-app/src/profile/history/state.rs` (22)

136 | dead-code | 321–334 | Drei test-only `pub`-Accessoren in Produktionscode | 90 | bestätigt
137 | dead-code | 321–334 | Drei Cache-Accessoren nur von Tests genutzt, im Produktions-`impl` | 90 | korrigiert
138 | dead-code | 322–334 | Drei Cache-Accessoren nur von Tests genutzt | 90 | korrigiert
139 | dead-code | 322–332 | Drei Test-Accessoren stehen als `pub fn` in der Produktionsdatei | 85 | bestätigt
140 | docs | 4–6 | Modul-Doku verweist auf gelöschte `ui/`-Dateien | 80 | korrigiert
141 | duplication | 434–480 | Timeline-Zwillinge in state.rs (begin/finish/ensure für Timeline und V5Timeline) | 80 | bestätigt
142 | duplication | 434–478, 555–592 | Parallele Timeline- und TimelineV5-Ketten in `history/state.rs` doppelt verdrahtet | 75 | korrigiert
143 | duplication | 434–480 | `TimelineBook<T>` ist generisch, aber `begin_timeline`/`finish_timeline`/`timeline` und `*_v5` sind zwei fast identische Wrapper-Paare — `begin_*`/`timeline*` zudem `pub` ohne Pro… | 70 | korrigiert
144 | duplication | 434–478 | Parallele Timeline-Ladepfade (Skill-Timeline und Riot-Timeline) | 55 | korrigiert
145 | duplication | 564–576 | Parallele Timeline-Ketten (Skill- und Riot-Timeline) mit gleichem Gerüst | 35 | korrigiert
146 | duplication | 553–592 | `ensure_timeline`/`ensure_timeline_v5` und `read_timeline`/`read_timeline_v5` sind deckungsgleiche Duplikate | 65 | korrigiert
147 | duplication | 434–478 | Timeline-Ladepfad für Skill-Timeline (v4) und Riot-Timeline (v5) doppelt geführt | 70 | bestätigt
148 | duplication | 555–562 | Zwei identische `read_timeline`-Einzeiler, vierfaches `expect("args serialize")` — nur drei davon teilbar | 65 | korrigiert
149 | duplication | 554–561 | `read_timeline` und `read_timeline_v5` haben identische Körper | 85 | korrigiert
150 | duplication | 555–561 | Zwei identische Lesefunktionen für Timelines | 65 | korrigiert
151 | quality | 194–223 | Kleine Mehrfachlogik in `TimelineBook::begin` und beim Listen-Reset | 35 | korrigiert
152 | quality | 520–526 | `read_detail` maskiert Parse-Fehler als leeres Detail und vergiftet damit den Session-Cache | 60 | bestätigt
153 | quality | 519–525 | `read_detail` ersetzt unlesbare Antworten still durch einen leeren Default, der gecacht wird und den Mirror-Fallback überspringt | 55 | korrigiert
154 | unused-export | 322–334 | Drei Cache-Inspektionsmethoden ohne jeden Produktivaufrufer | 90 | korrigiert
155 | unused-export | 322–335 | `cached_*_ids`-Zugriffe sind nur von Tests benutzt, aber als `pub` Produkte-API exponiert | 95 | bestätigt
156 | unused-export | 66–71 | `Slot<T>`, `SyncRun` und `is_mounted` sind `pub`, werden aber nur innerhalb von `history/state.rs` bzw. `history/` gebraucht | 80 | neu
157 | unused-export | 47 | Überzogene `pub`-Sichtbarkeit und test-only API in fünf Dateien (Sammelfinding) | 85 | korrigiert
