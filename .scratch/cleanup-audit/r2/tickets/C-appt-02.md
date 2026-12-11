# Ticket C-appt-02

## Owned paths
- `crates/companion-app/tests/overlay_chains.rs`
- `crates/companion-app/tests/overlay_preview.rs`
- `crates/companion-app/tests/overlay_ssr.rs`
- `crates/companion-app/tests/settings_backup.rs`
- `crates/companion-app/tests/settings_game_config.rs`
- `crates/companion-app/tests/settings_ssr.rs`
- `crates/companion-app/tests/ssr.rs`
- `crates/companion-app/tests/theme_tokens.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-appt-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-appt-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (102 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/tests/overlay_chains.rs` (26)

1 | duplication | 32–124 | Skriptiertes Backend + manuelles Polling ist pro Testfamilie neu implementiert | 75 | korrigiert
2 | duplication | 41–125 | Scripted-Backend `Scripted` dreifach identisch (champs), plus sechsfach kopierter Poll-Treiber `wait` | 75 | korrigiert
3 | duplication | 310–331 | `in_runtime` sechsmal kopiert (Dioxus-Runtime-Boilerplate) | 95 | bestätigt
4 | duplication | 310–330 | `in_runtime`-Harness sechsfach kopiert (Integrations- und Unit-Tests) | 85 | korrigiert
5 | duplication | 40–58 | Harness dupliziert Warte-Futures und Settle-Muster innerhalb der Datei | 85 | korrigiert
6 | duplication | 392–551 | Skelett der beiden Golden-Replays (Host-Aufbau → Observe-Schleife → Schrittvergleich) zweimal geschrieben | 55 | neu
7 | duplication | 286–308 | `Tasks::spawn`-Boilerplate (`let x = host.clone(); tasks.spawn(async move { … &*x … })`) 37-mal | 80 | korrigiert
8 | duplication | 345–363 | Jungle-/Relic-Fixture-JSONs dupliziert mit `overlay_ssr.rs` (dort dreimal) | 85 | korrigiert
9 | duplication | 482–494 | Golden-Replay-Schleifen wiederholen Reply-Aufbau, Held-Abfrage und Call-Zählung | 90 | korrigiert
10 | duplication | 310–330 | Helfer `in_runtime` in src-Dateien kopiert | 30 | bestätigt
11 | duplication | 38 | `Wait`/`WaitFlush` und `Slot`/`Slot2` – dieselbe Future zweimal in einer Datei (repo-weit dreimal) | 95 | korrigiert
12 | duplication | 345–352 | Fixture-JSON `default_jungle()` in vier Teststellen kopiert | 70 | korrigiert
13 | duplication | 482–497 | Settle-und-Antwortmuster in den beiden Golden-Replays vierfach wiederholt | 70 | neu
14 | duplication | 375–385 | `golden_cases(prefix)` – Golden-Datei parsen und filtern, pro Testdatei neu (Familie von fünf Helfern) | 75 | korrigiert
15 | duplication | 387–389 | `lang_of` ist ein Einzeiler um `Lang::from_code` – in vielen Testdateien wiederholt | 90 | bestätigt
16 | duplication | 336–342 | Default-Master-Accept (`enabled: true, revision: 0`) viermal von Hand – in `controls/`-Replay sogar als identische if/else-Zweige | 90 | neu
17 | duplication | 38 | Zwei identische Future-Wrapper und zwei Slot-Aliase in derselben Datei | 95 | bestätigt
18 | duplication | 286–305 | Poll-Schleife `Tasks::run` dupliziert das Settle-Muster aus `state.rs` | 50 | neu
19 | duplication | 544–549 | Duplizierter Replay-Rahmen in den beiden Golden-Runnern | 50 | neu
20 | duplication | 387–389 | `lang_of`-Wrapper in vier Testdateien | 60 | korrigiert
21 | quality | 967–976 | Unleserliche Schleife mit konstantem `expected` im Heal-Relic-Test | 90 | korrigiert
22 | quality | 966–977 | Schleife mit konstanter Liste, Assertion nur im ersten Durchlauf | 85 | korrigiert
23 | quality | 1386–1411 | Negativtest ohne Gegenprobe | 30 | korrigiert
24 | test-redundancy | 739–807 | Zwei Master-Tests wiederholen Szenarien, die der Golden-Replay in derselben Datei schon durch die echten Ketten fährt | 65 | korrigiert
25 | test-redundancy | 779–807 | Master-Fehlerpfad doppelt zur Golden-Replay | 65 | bestätigt
26 | test-redundancy | 738–777 | Antwortregel-Test: Golden-Abdeckung im Ok-Zweig, Logschranke zu schwach | 45 | korrigiert

### `crates/companion-app/tests/overlay_preview.rs` (8)

27 | duplication | 24–57 | Katalog-Test-Helfer und Ladeblock in drei Integrationstests dupliziert | 85 | korrigiert
28 | duplication | 68–173 | Preview-Page-Harness (Struct, page(), settle, shown) dupliziert mit live_match_context.rs | 75 | korrigiert
29 | duplication | 70–173 | Nahezu identisches `Page`-Mount-Harness in `overlay_preview.rs` und `live_match_context.rs` extrahieren | 85 | bestätigt
30 | duplication | 24–57 | Identische `item_rows`/`meta`-Fixture-Helfer in sechs Testdateien zusammenführen | 85 | korrigiert
31 | duplication | 24–57 | Fixture-Normalisierung, Meta und Catalog-Setup mehrfach kopiert | 85 | korrigiert
32 | duplication | 24–58 | Identische Fixture-Helfer `item_rows()`/`meta()` (samt Katalog-Block) in fünf App-Tests dupliziert | 85 | korrigiert
33 | duplication | 136–153 | `settle()`/`shown()` zwischen den beiden Preview-Integrationstests wortgleich dupliziert | 90 | neu
34 | duplication | 136–141 | `settle()`-Effektdrain nur als Teil des gemeinsamen Harness aus F2 führen (kein eigenständiges Finding) | 60 | korrigiert

### `crates/companion-app/tests/overlay_ssr.rs` (35)

35 | docs | 2–4 | Kommentare verweisen auf entfernte Dateien | 90 | bestätigt
36 | duplication | 32–413 | Eigener DOM-Parser/Kanonisierer statt `common/dom_lines.rs` — mit abweichender Semantik | 90 | korrigiert
37 | duplication | 43–311 | Vollständige DOM-Parser-Kopie statt geteiltem Modul | 75 | korrigiert
38 | duplication | 43–309 | Parser und Zeilen-Renderer sind eine Kopie von tests/common/dom_lines.rs | 90 | korrigiert
39 | duplication | 43–310 | overlay_ssr.rs trägt eine abweichende Parser-Kopie | 65 | korrigiert
40 | duplication | 38–310 | HTML-Parser und kanonische Zeilen sind eine dritte Kopie statt `common/dom_lines.rs` zu nutzen | 85 | korrigiert
41 | duplication | 287–305 | Gleiches Baum-Durchlauf-Muster vielfach ausgeschrieben | 85 | korrigiert
42 | duplication | 440–450 | Elf handgeschriebene rekursive Baum-Walks statt eines gemeinsamen Walk-/Find-Helpers | 85 | korrigiert
43 | duplication | 288–303 | Fünf nahezu identische Baum-Suchfunktionen plus weitere Traversierungen | 85 | korrigiert
44 | duplication | 326–338 | Settings-Kontext-Bootstrap fünfmal kopiert statt wiederverwendet | 85 | korrigiert
45 | duplication | 325–338 | Render-Kontext-Setup fünfmal statt zweimal kopiert | 80 | korrigiert
46 | duplication | 321–338, 856–876, 1083–1095, 1800–1823,… | Panel-Setup-Boilerplate fünfmal im Test kopiert | 70 | korrigiert
47 | duplication | 321–338 | Kontext-Aufbau (AppState, PrefStore, Contexts, AppHost) mehrfach kopiert | 80 | korrigiert
48 | duplication | 32–40 | `lines_of`/`compare` gegenüber dem geteilten Helfer dupliziert | 85 | korrigiert
49 | duplication | 1481–1486 | i18n-Vollständigkeits-Prüfschleifen mehrfach wortgleich | 90 | korrigiert
50 | duplication | 356–365 | Jungle-Snapshot-JSONs dreimal inline gebaut | 65 | neu
51 | duplication | 288–302, 515–529 | `find` in `host_lines` ist eine zweite Kopie von `find_node` in derselben Datei | 95 | bestätigt
52 | duplication | 20–30 | Golden-Datei wird bei jedem `golden()`-Aufruf neu geparst; `preview_page` implementiert den Zugriff ein zweites Mal | 90 | bestätigt
53 | duplication | 357–377 | Relic-/Jungle-Snapshot-JSON in drei Setup-Blöcken fast gleich gebaut | 70 | neu
54 | duplication | 20–30 | Golden-Case-Suche in `preview_page` wiederholt `golden()` | 85 | bestätigt
55 | duplication | 494–501 | Golden-Text-Extraktion zweimal ausgeschrieben statt über `lines_of`-Analogon | 80 | neu
56 | duplication | 366–373 | Relic-Fixture zweimal gebaut, dazu redundante Revisionszeile | 85 | neu
57 | duplication | 440–450 | `text_of_node` ist ein Wrapper ohne Mehrwert | 85 | korrigiert
58 | duplication | 366–368 | Relikt-Fixture inline dupliziert | 70 | korrigiert
59 | duplication | 313–317 | `render()` — Fünf-Zeilen-Klon in acht Testdateien, noch nicht in `common/` extrahiert | 80 | korrigiert
60 | quality | 20–30 | Golden-Fall-Suche doppelt; ein Sprach-`match` durch `Lang::from_code` ersetzbar | 85 | korrigiert
61 | quality | 1256 | `preview_page` gibt immer einen leeren Vec zurück, der nie gelesen wird | 95 | bestätigt
62 | quality | 1256–1363 | `preview_page` gibt immer einen leeren Vektor zurück, der niemand liest | 95 | bestätigt
63 | test-redundancy | 1151–1209 | Illustrations-Test ist schwächer als Vollbaum-Golden **und** Core-Modelltest | 80 | korrigiert
64 | test-redundancy | 966–1001 | `the_jungle_settings_match_the_extended_golden_in_every_language` ist vollständig durch zwei Nachbartests abgedeckt | 85 | bestätigt
65 | test-redundancy | 966–1000 | Test `the_jungle_settings_match_the_extended_golden_in_every_language` ist durch andere Tests abgedeckt | 80 | korrigiert
66 | test-redundancy | 902–926, 1081–1111 | Teil-Duplikate in den Zustands-Tests (Suche und Timer-Einstieg) | 70 | korrigiert
67 | test-redundancy | 1540–1621, 1636–1690 | Schlüssel-Listen und Katalog-Loops in den i18n-Tests sind mehrfach gepinnt | 75 | korrigiert
68 | test-redundancy | 1081–1110 | Test `the_search_hides_cards_by_their_position_and_keeps_the_markup` nur teilweise abgedeckt | 45 | korrigiert
69 | test-redundancy | 1669–1677 | Karten-Schlüssel-Schleife für Übersetzungen doppelt vorhanden | 85 | korrigiert

### `crates/companion-app/tests/settings_backup.rs` (5)

70 | duplication | 22–35 | Kein geteiltes Test-Harness — beide Settings-Tests duplizieren Gate-, Poll- und FakeBackend-Muster | 80 | korrigiert
71 | duplication | 206–239 | Vier Sequenz-Tests in `settings_backup.rs` sind parametrisierbar, aber mit überschaubarer Einsparung | 55 | korrigiert
72 | duplication | 167–223 | Gleicher Setup-Block in mehreren settings_backup-Tests (Konsolidierungskandidat) | 30 | korrigiert
73 | duplication | 146–154 | Poll-/Helfer-Mechanik in companion-app-Tests ohne gemeinsamen Ort dupliziert | 40 | korrigiert
74 | duplication | 172–174 | Wiederholter Setup-Block in den settings_backup-Tests | 35 | korrigiert

### `crates/companion-app/tests/settings_game_config.rs` (7)

75 | docs | 3 | Veraltete Verweise auf den nicht mehr vorhandenen Oracle-Generator | 85 | korrigiert
76 | docs | 2–3 | Veralteter Oracle-Verweis in `settings_game_config.rs` (Doku-Fehler, kein Code) | 95 | bestätigt
77 | docs | 1–3 | Verweise auf gelöschte Oracle-Skripte und entfernte ui/-Dateien in Test-Kommentaren | 90 | bestätigt
78 | duplication | 266–270 | Inverse Lang-Code-Abbildung in settings_game_config handnachgebaut statt `Lang::code()` | 95 | korrigiert
79 | duplication | 266–269 | Sprachcode-Umkehrung statt `Lang::code()` | 90 | korrigiert
80 | test-redundancy | 286–305 | Game-Config-Sondertests duplizieren Golden-Fälle desselben `run_action`-Pfads | 80 | korrigiert
81 | test-redundancy | 285–294 | Explizit-Test für restore-Abbruch dupliziert Golden-Fall restore-cancelled | 85 | bestätigt

### `crates/companion-app/tests/settings_ssr.rs` (5)

82 | docs | 545–550 | Doku ordnet settings_ssr-Test ein gespeichertes onboarded_v1 zu, das er nicht setzt | 85 | bestätigt
83 | duplication | 36–56 | Settings-App-Harness (`AppState` + PrefStore-Snapshot + Log + `SettingsSignals`) in drei Testdateien wiederholt | 65 | neu
84 | duplication | 58–81 | `text_of` in `settings_ssr.rs` dekodiert Entities falsch (Doppeldekodierung) statt Ein-Durchgang-Decoder | 70 | korrigiert
85 | test-obsolete | 360–361 | Tautologische Assertion auf app::VERSION | 90 | bestätigt
86 | test-redundancy | 102–171 | Sub-Tab-SSR-Fälle sind nur teilweise Dubletten der Core-Golden – Komponent-Verdrahtung ist einzigartig | 50 | korrigiert

### `crates/companion-app/tests/ssr.rs` (7)

87 | duplication | 13–17 | SSR-`render`-Helfer in 10 Testdateien kopiert | 90 | korrigiert
88 | duplication | 13–17 | `render()`-Helfer in 8 Testdateien wortidentisch kopiert (plus 2 Stil-Varianten), obwohl `tests/common/` als gemeinsamer Ort existiert | 85 | korrigiert
89 | duplication | 13–17 | SSR-`render()`-Helfer mehrfach kopiert statt in `common/` | 95 | korrigiert
90 | duplication | 13–17 | `render`-Helfer identisch in acht Testdateien (plus ein src-Testmodul) kopiert | 70 | korrigiert
91 | quality | 82–104 | Tab-Panel-Assertion ist global — und für das Live-Panel falsch (dashboard-grid) | 85 | korrigiert
92 | test-redundancy | 20–46, 268–360 | Titlebar-IDs werden zweimal im selben Binary assertiert (`ssr_renders_the_window_chrome_ids` ∩ `the_titlebar_is_…`) | 80 | korrigiert
93 | test-redundancy | 23–38 | Window-Chrome-IDs doppelt in zwei Tests geprüft | 80 | bestätigt

### `crates/companion-app/tests/theme_tokens.rs` (9)

94 | docs | 1–3 | Ticket-Nummer im Kommentar und Verweise auf nicht mehr vorhandene ui/- und JS-Dateien | 75 | korrigiert
95 | duplication | 200–221, 224–245 | `off`/`muted`-WCAG-Tests sind zeilengleiche Kopien — ein parametrisierter Helfer genügt | 95 | bestätigt
96 | duplication | 200–221 | `--off`- und `--muted`-WCAG-Tests sind nahezu identische Schleifen | 90 | bestätigt
97 | duplication | 200–221, 224–245 | WCAG-AA-Tests für `--off` und `--muted` sind bis auf Token-Name identische Kopien | 95 | bestätigt
98 | duplication | 200–222, 224–246 | WCAG-AA-Tests für `--off` und `--muted` fast identisch | 90 | korrigiert
99 | duplication | 15–29 | `SHELL`-Konstante kopiert die private `SHELL_CSS`-Liste aus `app.rs` — Driftgefahr, Test prüft eine Kopie statt des Produkts | 90 | korrigiert
100 | duplication | 15–27 | `SHELL`-Stylesheet-Liste in `theme_tokens.rs` kopiert `SHELL_CSS` aus `app.rs` | 90 | bestätigt
101 | duplication | 15–27 | SHELL-CSS-Liste im Test dupliziert `SHELL_CSS` aus app.rs | 85 | bestätigt
102 | duplication | 15–29 | CSS-Sheet-Liste (`SHELL`) in `theme_tokens.rs` dupliziert `SHELL_CSS` aus `app.rs` | 90 | bestätigt
