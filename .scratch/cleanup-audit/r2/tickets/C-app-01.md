# Ticket C-app-01

## Owned paths
- `crates/companion-app/src/app.rs`
- `crates/companion-app/src/backend_web.rs`
- `crates/companion-app/src/builds/escape.rs`
- `crates/companion-app/src/builds/image_tests.rs`
- `crates/companion-app/src/builds/import_export.rs`
- `crates/companion-app/src/builds/list.rs`
- `crates/companion-app/src/builds/mod.rs`
- `crates/companion-app/src/builds/patch_tests.rs`
- `crates/companion-app/src/builds/probuilds_card.rs`
- `crates/companion-app/src/builds/search.rs`
- `crates/companion-app/src/champs/detail/actions.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (157 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/app.rs` (9)

1 | docs | 34 | Doku verweist auf gelöschte JS-Dateien ui/ (storage.js, main.js, probuilds.js, shared.js) | 90 | bestätigt
2 | duplication | 39–53 | SHELL_CSS-Assetliste in app.rs und theme_tokens.rs doppelt gepflegt (jscpd 15 Zeilen) | 70 | neu
3 | duplication | 39–53 | SHELL_CSS-Konkatenation im Token-Test dupliziert die Reihenfolge aus app.rs | 90 | bestätigt
4 | duplication | 39–51 | SHELL_CSS-Sheetliste in tests/theme_tokens.rs dupliziert app.rs | 65 | bestätigt
5 | duplication | 39–51 | SHELL_CSS-Dateiliste in app.rs und im Theme-Test dupliziert | 90 | bestätigt
6 | duplication | 39–51 | SHELL_CSS-Dateiliste im Theme-Test dupliziert | 90 | bestätigt
7 | frontend | 214–215 | Hart kodierte UI-Texte in app.rs umgehen den i18n-Katalog | 88 | bestätigt
8 | frontend | 129–136 | Möglicher Funktionsverlust: Ziffern-Shortcuts 1–5 sind auf dem Desktop-Build nicht verdrahtet | 65 | bestätigt
9 | frontend | 214–215 | Drei sichtbare Texte in app.rs hart kodiert, umgehen die i18n-Regel | 85 | korrigiert

### `crates/companion-app/src/backend_web.rs` (22)

10 | architecture | 43–72, 202–208 | `replay_after_loading_listener` dreifach implementiert, statt Default-Methode auf dem `Backend`-Trait | 75 | korrigiert
11 | dead-code | 74–78, 209–213 | Drei ungenutzte `Default`-Impls für die Backend-Typen | 90 | bestätigt
12 | dead-code | 74–78 | Drei ungenutzte `Default`-Implementierungen für die Backend-Typen | 75 | neu
13 | dead-code | 74–78, 209–213 | Unbenutzte Default-Impls für WebMockBackend/StubBackend | 85 | bestätigt
14 | dead-code | 74–78 | `Default`-Impls von `WebMockBackend`/`StubBackend` ohne Aufrufer | 90 | bestätigt
15 | docs | 8–11 | Veraltete Moduldoku: "bis der Desktop-Shell InProcBackend verdrahtet" | 92 | korrigiert
16 | docs | 191–192 | Veralteter Platzhalter-Kommentar zum Stub-Backend | 60 | korrigiert
17 | docs | 8–10 | Veraltete „Placeholder until …“-Texte zum `StubBackend` | 90 | korrigiert
18 | docs | 7–11 | Doku und Fehlertext in backend_web.rs beschreiben das Desktop-Backend als unverdrahtet | 80 | bestätigt
19 | duplication | 43–70 | `replay_after_loading_listener` dreimal implementiert (wasm, Stub, Desktop) | 85 | bestätigt
20 | duplication | 43–54 | Replay-Helfer in drei Backends dupliziert, Fehlerbehandlung uneinheitlich | 50 | bestätigt
21 | duplication | 61–70 | Replay-Schritt nach dem Loading-Listener in wasm- und Desktop-Backend dupliziert | 45 | korrigiert
22 | duplication | 202–208 | `StubBackend::replay_after_loading_listener` dupliziert den `DesktopBackend`-Replay — Lauf-1-Empfehlung (Trait-Default mit Logging) so nicht umsetzbar | 70 | korrigiert
23 | test-obsolete | 236–248 | Testname behauptet Command-Fehler, die nicht geprüft werden | 90 | bestätigt
24 | test-redundancy | 245–252 | Redundanter Längen-Test der Event-Brücke in backend_web.rs | 95 | bestätigt
25 | test-redundancy | 248–254 | Test `the_web_event_stream_knows_every_contract_event` ist redundant zu companion-ipc | 85 | bestätigt
26 | test-redundancy | 248–253 | Redundanter EventName-ALL-Zähltest in backend_web.rs | 92 | korrigiert
27 | test-redundancy | 249–254 | Längen-Test dupliziert den IPC-Vertragstest | 95 | bestätigt
28 | test-redundancy | 249–254 | Test prüft Anzahl der Events, die bereits in companion-ipc getestet wird | 90 | bestätigt
29 | test-redundancy | 249–254 | Test `the_web_event_stream_knows_every_contract_event` dupliziert den IPC-Vertragstest | 95 | bestätigt
30 | test-redundancy | 250–254 | Zähl-Test zu `EventName::ALL` doppelt, Testname passt nicht zum Inhalt | 75 | bestätigt
31 | test-redundancy | 238–254 | backend_web-Testmodul: Zählassertion doppelt, Testname „fails_commands“ überclaimt | 90 | korrigiert

### `crates/companion-app/src/builds/escape.rs` (17)

32 | architecture | 32 | Interne `pub`-Items der Escape-Bridge und von ProRowOpen sind zu weit sichtbar | 70 | korrigiert
33 | duplication | 148–170 | Test-Helfer `in_runtime` sechsfach kopiert | 85 | korrigiert
34 | duplication | 151–170 | Test-Helfer `in_runtime` sechsfach kopiert | 85 | bestätigt
35 | duplication | 72–142 | Escape-Bridge-Plumbing doppelt — generisches Modul existiert bereits in live/draft/bridges.rs | 80 | korrigiert
36 | duplication | 151–173 | Testhelfer `in_runtime` existiert in fünf wortgleichen Kopien (plus einer in der Integrations-Crate) | 90 | korrigiert
37 | duplication | 148–170 | Testhelfer `in_runtime` fünffach kopiert | 92 | korrigiert
38 | duplication | 151–173 | Testhelfer `in_runtime` ist in fünf Unit-Test-Modulen (plus Integrationstest) kopiert | 90 | bestätigt
39 | duplication | 38–149 | Escape-Bridge-Maschinerie ein zweites Mal implementiert — generische Bridge in `live/draft/bridges.rs` existiert bereits | 85 | korrigiert
40 | duplication | 38–143 | Pro-Row-Escape-Bridge baut das generische Bridge-Framework aus `live/draft` erneut nach | 88 | korrigiert
41 | duplication | 38–141 | Escape-Bridge in builds/escape.rs dupliziert den generischen Bridge-Frame aus live/draft/bridges.rs | 90 | bestätigt
42 | duplication | 38–82 | Escape-Bridge-Protokoll in drei Modulen kopiert, zwei Trap-Bridges nutzen ein zweites Release-Muster | 75 | korrigiert
43 | duplication | 32–144 | builds-Escape-Bridge ebenso auf `use_bridge` migrieren (drittes Frame-Duplikat) | 85 | korrigiert
44 | duplication | 65–146 | Escape-Bridge in builds/escape.rs baut dieselbe Install/Teardown-Maschinerie wie live/draft/bridges.rs nach | 60 | korrigiert
45 | duplication | 151–173 | `in_runtime`-Testhelfer in builds/escape.rs identisch zu patch_tests.rs — zentraler Host `dom_tests::Page` wird im Modulbaum bereits benutzt | 75 | bestätigt
46 | test-redundancy | 216–225 | Bridge-Test-Assertions in builds/escape.rs und champs/escape.rs doppelt | 75 | korrigiert
47 | unused-export | 32 | Überbreite `pub`-Sichtbarkeit in builds/escape.rs (und SHELL_ROOT_CLASS) ohne externe Nutzer | 90 | korrigiert
48 | unused-export | 32–130 | Überweite `pub`-Sichtbarkeit in builds/escape.rs und builds/mod.rs (Sammel-Finding) — `pub(crate)` genügt fast überall, nur die Integrationstest-API muss `pub` bleiben | 85 | korrigiert

### `crates/companion-app/src/builds/image_tests.rs` (9)

49 | duplication | 17–58 | `meta()`/`item_rows()`/`patch_tests::rows()`/Katalog-Seeding in image_tests, lane_tests, patch_tests (und den Integrationstests) kopiert | 90 | korrigiert
50 | duplication | 25–78 | Testhelfer `meta`/`item_rows`/`img_tag`/`Scripted`/`in_runtime` in mehreren Modulen kopiert | 85 | korrigiert
51 | duplication | 25–56 | Builds-Testfixtures (`item_rows`, `meta`, Diana-Setup) in drei Dateien dupliziert | 85 | korrigiert
52 | duplication | 25–56 | `item_rows()` und `meta()` in image_tests.rs und lane_tests.rs identisch – plus drei Integrations-Kopien | 90 | korrigiert
53 | duplication | 69–79 | `img_tag()` in image_tests und pro_detail_tests wortgleich dupliziert | 95 | bestätigt
54 | duplication | 293–308 | Katalog-Vorladeblock in image_tests.rs und lane_tests.rs gleich | 85 | korrigiert
55 | duplication | 69–78 | `img_tag` identisch in image_tests.rs und pro_detail_tests.rs | 85 | korrigiert
56 | quality | 356–369 | Plain-img-Guard prüft eine unvollständige Dateiliste | 50 | korrigiert
57 | test-obsolete | 355–369 | Quelltext-Scan-Test `no_builds_component_renders_a_plain_img` prüft einen String statt DOM-Verhalten | 55 | korrigiert

### `crates/companion-app/src/builds/import_export.rs` (3)

58 | dead-code | 4–5 | Export-Funktionen ohne Produktaufrufer, Modul-Doku behauptet das Gegenteil | 45 | korrigiert
59 | frontend | 25 | Hartcodierter englischer Platzhalter in der Import-Box | 95 | neu
60 | quality | 25 | Import-Placeholder hartkodiert auf Englisch, ohne i18n-Schlüssel und ohne `data-i18n-ph` | 85 | neu

### `crates/companion-app/src/builds/list.rs` (7)

61 | duplication | 218–221 | Icon-Fallback-Kette `icon_url().or_else(item_icon_url)` sechsmal wiederholt | 60 | korrigiert
62 | duplication | 414 | Hartcodierte deutsche/englische UI-Texte umgehen die i18n-Schlüssel (builds/list.rs, builds/import_export.rs, app.rs) | 85 | korrigiert
63 | duplication | 414 | Sichtbare Texte hartkodiert, obwohl i18n-Schlüssel existieren oder fehlen | 85 | korrigiert
64 | frontend | 414 | Hartkodierte deutsche Button-Titel und englischer Placeholder statt i18n-Keys — Placeholder-String ist in `builds_ssr.rs:428` festgenagelt | 95 | bestätigt
65 | frontend | 377 | Hartcodierte deutsche Tooltips in der Build-Liste, Drag-Handle mit falschem Schlüssel | 90 | korrigiert
66 | quality | 414 | Hartcodierte deutsche/englische UI-Texte in list.rs und import_export.rs statt i18n-Schlüssel | 90 | bestätigt
67 | quality | 414 | Sichtbare Tooltips hartkodiert statt über i18n | 85 | korrigiert

### `crates/companion-app/src/builds/mod.rs` (24)

68 | dead-code | 363–369 | Toter Parameter `lang` in `show_toast` — Funktion ignoriert ihn explizit | 95 | korrigiert
69 | dead-code | 404 | Klasse `builds-order-card` ohne Konsumenten | 80 | bestätigt
70 | duplication | 521–685 | Zweite Champion-Combobox im Builds-Tab parallel zu `ChampAutocomplete` | 80 | korrigiert
71 | duplication | 516–685 | ChampionSearch reimplementiert die Champion-Autocomplete-Komponente | 60 | korrigiert
72 | duplication | 521–685 | Champion-Suche im Builds-Tab ist ein zweites, abweichendes Autocomplete | 80 | korrigiert
73 | duplication | 522–685 | `ChampionSearch` in builds/mod.rs reimplementiert eine Combobox — vorhandener `ChampAutocomplete` ist aber an `ChampsCtx` gebunden | 55 | korrigiert
74 | duplication | 335–379 | Drei Clock-Wege und zwei Focus-Helfer in builds/mod.rs — plus identischer `wall_clock_ms`-Zwilling in `data/static_data.rs` | 80 | korrigiert
75 | duplication | 329–358 | Wanduhr mehrfach implementiert, dazu ein zweiter Async-Pfad auf dieselbe Uhr | 80 | korrigiert
76 | duplication | 335–359 | Uhrzeit-Erzeugung mehrfach implementiert — builds-Kopien von `wall_clock_ms` und asynchronem `now_ms` | 85 | korrigiert
77 | duplication | 335–351 | `wall_clock_ms` byte-gleich doppelt (builds/mod.rs vs. data/static_data.rs) | 95 | bestätigt
78 | duplication | 370–380 | Fokus-Helfer über `document::eval` mehrfach implementiert | 70 | korrigiert
79 | duplication | 334–358 | Epochen-Millisekunden mehrfach implementiert (wall_clock_ms, now_ms, profile::now_ms) | 85 | korrigiert
80 | duplication | 520–685 | ChampionSearch (builds) dupliziert ChampAutocomplete (champs), inklusive SVG-Icon | 65 | korrigiert
81 | duplication | 560–571 | Lupen-SVG-Block in builds/mod.rs und champs/picker.rs identisch | 85 | bestätigt
82 | duplication | 335–351 | `wall_clock_ms` (builds) dupliziert das `cfg`-Paar in data/static_data.rs | 85 | neu
83 | duplication | 371–379 | `focus_element` doppelt (builds und settings) | 88 | bestätigt
84 | duplication | 371–380 | `focus_element` doppelt – settings-Modul und builds-Modul mit abweichender Eval-Semantik | 85 | korrigiert
85 | duplication | 371–378 | Zwei `focus_element`-Implementierungen mit unterschiedlicher Await-Semantik | 80 | bestätigt
86 | duplication | 370–379 | focus_element existiert zweimal (builds und settings) mit unterschiedlicher Abarbeitung | 80 | korrigiert
87 | duplication | 371–379 | `focus_element` in builds/mod.rs dupliziert settings::focus_element — mit Timing-Unterschied | 45 | korrigiert
88 | duplication | 521–685 | `ChampionSearch` (builds) implementiert eine Champion-Combobox parallel zu `ChampAutocomplete` (champs) | 25 | korrigiert
89 | quality | 363–368 | `show_toast` verwirft seinen `lang`-Parameter | 90 | bestätigt
90 | quality | 359–368 | `show_toast` nimmt einen ungenutzten Parameter `lang` entgegen | 90 | bestätigt
91 | quality | 363–368 | show_toast nimmt einen Parameter `lang` entgegen, den es verwirft | 95 | korrigiert

### `crates/companion-app/src/builds/patch_tests.rs` (8)

92 | docs | 1–3 | Veraltete `ui/`-Verweise in Test-Kommentaren und index.html | 90 | korrigiert
93 | duplication | 150–173 | `in_runtime()` sechsmal kopiert (Scope: patch_tests) — fünf Unit-Kopien nach `dom_tests` zusammenführbar | 90 | korrigiert
94 | duplication | 150–173 | `in_runtime`-Helfer sechsfach kopiert | 95 | korrigiert
95 | duplication | 70–101 | Patch-Sequenz und Diana-Meta im Detail-Test von patch_tests.rs doppelt | 90 | bestätigt
96 | duplication | 70–101 | Patch-Ladefolge und Diana-Meta im Test wiederholt | 85 | bestätigt
97 | duplication | 151–170 | `in_runtime`-Helfer in sechs Dateien, semantisch identisch | 70 | korrigiert
98 | duplication | 70–84, 179–192 | patch_tests wiederholt die Zwei-Patch-Ladesequenz intern (Meta-Teil über F1 abgedeckt) | 85 | korrigiert
99 | test-redundancy | 103–140, 235–242 | Patch-Tests 1 und 3 duplizieren die Core-Tests zu `rules_patch`/gemergter Tabelle | 75 | korrigiert

### `crates/companion-app/src/builds/probuilds_card.rs` (42)

100 | dead-code | 564, 554 | `ProDetail` erhält eine `lang`-Prop, die im Rumpf nie gelesen wird | 85 | bestätigt
101 | dead-code | 564 | Ungenutzter Prop `lang` in `ProDetail` | 80 | bestätigt
102 | duplication | 371–410 | „Save as favorite“ eines Pro-Matches fast gleich zweimal implementiert (+ Namensnormalisierung mehrfach) | 90 | bestätigt
103 | duplication | 371–413 | Pro-Favorit-Speichern zweimal implementiert (Builds-Karte und Champion-Detail) | 90 | bestätigt
104 | duplication | 303–347 | Pro-Listen-Toggle mit Scroll-Skript und Accordion-Umschalter doppelt (jscpd-Paar) | 90 | bestätigt
105 | duplication | 38–63 | Hartkodierte deutsche Shard-Tabelle dupliziert i18n-Katalog + Core-Helfer | 85 | korrigiert
106 | duplication | 371–413 | „★ Favorit"-Speicherlogik zweimal implementiert (Builds-Card und Detail-Actions) | 80 | bestätigt
107 | duplication | 371–414 | Pro-Favorit-Speicherung doppelt, inklusive Umschalt-Entscheidung aus dem Core | 80 | korrigiert
108 | duplication | 37–63 | Stat-Shard-Labels in der Pro-Karte handgeschrieben statt Core-`shard_key` plus i18n | 80 | korrigiert
109 | duplication | 319–347 | ProList-Toggle-Button inkl. Scroll-Skript doppelt (Builds-Karte vs. Champion-Detail) | 85 | bestätigt
110 | duplication | 321–342 | ProBuilds-Listen-Toggle (Expand/Collapse-Button inkl. Scroll-Reset) dupliziert | 70 | korrigiert
111 | duplication | 68–78, 499, 565–581, 633 | Katalog-Lookups (Item-/Runen-/Zaubername, Icon-Fallback-Kette) statt in `Assets` in der App nachgebaut | 75 | korrigiert
112 | duplication | 37–63 | Shard-Label-Tabelle dupliziert den Core-Schlüsselkatalog (Legacy-Deutsch) | 85 | korrigiert
113 | duplication | 319–342 | ProBuilds-Toggle-Knopf zwischen Builds-Tab und Champion-Seite dupliziert | 70 | korrigiert
114 | duplication | 161–188 | Slug-Ermittlung im Pro-Loader zweimal inline + dritter Weg im Quick-Request | 90 | bestätigt
115 | duplication | 41–67 | Zweite Shard-Label-Tabelle mit hartkodierten deutschen Namen in companion-app | 60 | neu
116 | duplication | 38–63 | SHARD_LABELS-Tabelle dupliziert die i18n-Keys `rune.shard.*` als deutsche Literale | 80 | bestätigt
117 | duplication | 388–405 | Pro-Favorit-Name und Entfernen-Entscheidung in App und Core mehrfach implementiert | 85 | korrigiert
118 | duplication | 566–581 | Rune- und Spell-Namenslookup als App-Closures statt Assets-Helfer (drei Varianten in Core) | 75 | korrigiert
119 | duplication | 161–170 | `start_waiting` dupliziert `slug_of` inline | 90 | bestätigt
120 | duplication | 38–60 | SHARD_LABELS-Tabelle dupliziert Core-Helfer und i18n-Schlüssel | 75 | neu
121 | duplication | 37–63 | Shard-Namen in probuilds_card.rs als eigene deutsche Tabelle neben dem Core-Katalog | 75 | korrigiert
122 | duplication | 161–170 | Slug-Lookup `slug_of` und Lookup in `start_waiting` sind identisch bis auf read/peek | 85 | bestätigt
123 | duplication | 456–457 | Sammelfund kleine Duplikate in probuilds_card.rs (Icon-Fallback-Kette, Dash-Helfer, Katalog-Namenslookups) | 70 | korrigiert
124 | duplication | 68–76 | `item_title` dupliziert die Core-Item-Titel-Fallback-Logik | 65 | neu
125 | duplication | 161–170, 177–185 | Slug-Lookup in derselben Datei zweimal (getrackt und per peek) | 90 | bestätigt
126 | duplication | 68–76, 566–581 | Lokale Titel-/Namens-Lookups (`item_title`, `rune_name`) duplizieren Core-Fallbacks | 60 | neu
127 | duplication | 326–341 | Einklappen mit Scroll-nach-oben doppelt implementiert | 80 | bestätigt
128 | duplication | 566–581 | Namensnachschlag `rune_name`/`spell_name` in ProDetail kopiert Core-Muster | 80 | korrigiert
129 | duplication | 161–169 | Champion-Slug wird in derselben Datei zweimal aus dem Meta-Katalog gelesen | 80 | neu
130 | duplication | 499 | Item-oder-Icon-Fallback an sieben Stellen statt Assets-Helfer | 85 | korrigiert
131 | duplication | 161–171, 173–189 | Slug-Auflösung in derselben Datei zweimal implementiert | 80 | korrigiert
132 | duplication | 330–338 | Collapse-Scroll-Skript der Pro-Liste doppelt (Builds und Champs) | 90 | korrigiert
133 | duplication | 499, 633 | Icon-Fallback `icon_url(id).or_else(\|\| item_icon_url(id))` mehrfach von Hand gebaut | 80 | korrigiert
134 | duplication | 35 | Builds-Tab baut die Pro-Listen-Regel nach, die der Core schon kapselt | 70 | bestätigt
135 | duplication | 499 | Icon-Fallback-Kette `icon_url().or_else(item_icon_url)` dreifach wiederholt | 70 | neu
136 | duplication | 499 | Icon-Fallback „icon_url oder item_icon_url“ an sechs Stellen dupliziert | 85 | korrigiert
137 | quality | 222 | Match-Liste pro Render mehrfach geklont | 55 | korrigiert
138 | quality | 541 | Deutsche Literale in der Pro-Karte statt i18n – nur der Favorit-Titel ist ein echter Bruch | 45 | korrigiert
139 | quality | 94 | Drei `pub`-Items nur in der eigenen Datei genutzt | 85 | bestätigt
140 | unused-export | 94 | rebuild_pro_list ist `pub`, wird aber nur im Modul genutzt | 90 | bestätigt
141 | unused-export | 94 | Überweite `pub`-Sichtbarkeit an rein internen Items (Sammel-Finding) | 90 | korrigiert

### `crates/companion-app/src/builds/search.rs` (8)

142 | duplication | 257–302 | `load_quick_pick` umgeht das typgeprüfte `fetch_recommendations` (Roh-Invoke + eigene Status-Logik) | 60 | neu
143 | duplication | 119 | Item-Icon-Fallback-Kette `icon_url(id).or_else(\|\| item_icon_url(id))` an 6 Stellen | 90 | korrigiert
144 | duplication | 119 | Item-Icon-Fallback `icon_url(id).or_else(\|\| item_icon_url(id))` an sieben Stellen inline oder als Closure | 90 | korrigiert
145 | duplication | 264–271 | FetchRecommendations-Argumentobjekt in Schnellauswahl und Detail-Chain handgebaut | 55 | korrigiert
146 | frontend | 141–152, 107–116 | Enter in der Item-Suche nimmt den Top-Treffer vor dem Quick-Pick-Filter | 55 | bestätigt
147 | frontend | 157 | Hart kodierte UI-Texte trotz i18n-Regel | 75 | korrigiert
148 | quality | 157 | Hartkodierte sichtbare Texte in search.rs, actions.rs und im Pro-Favorit-Knopf (Verstoß gegen i18n-Regel) | 75 | korrigiert
149 | quality | 234 | Sichtbare Texte hart kodiert statt über i18n | 90 | korrigiert

### `crates/companion-app/src/champs/detail/actions.rs` (8)

150 | duplication | 240–284 | Favoriten-Speichern pro Match in zwei App-Pfaden plus Core-Regel nachgebaut | 85 | bestätigt
151 | duplication | 240–285 | Pro-Favorit-Logik dreifach implementiert (Detailseite, Builds-Karte, Core-Toggle) | 85 | korrigiert
152 | duplication | 240–284 | Pro-Favorit-Speichern ist dreifach implementiert | 85 | korrigiert
153 | duplication | 240–285 | Favorit-Toggle und „Pro: “-Name in App und Core doppelt implementiert | 75 | korrigiert
154 | duplication | 93–121 | Zwei nahezu identische async-Blöcke für Runen- und Zauber-Import in `run_auto_import` | 45 | korrigiert
155 | quality | 129 | Stille `document::eval`-Fehler in der Aktionszeile | 70 | bestätigt
156 | quality | 259–261 | `save_pro_favorite` kehrt bei defekten Build-Daten still zurück | 70 | neu
157 | quality | 211–214 | Stille Early-Returns ohne Log | 60 | korrigiert
