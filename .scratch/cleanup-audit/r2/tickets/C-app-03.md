# Ticket C-app-03

## Owned paths
- `crates/companion-app/src/champs/mod.rs`
- `crates/companion-app/src/champs/name_order.rs`
- `crates/companion-app/src/champs/picker.rs`
- `crates/companion-app/src/champs/quick_pick.rs`
- `crates/companion-app/src/champs/tier_lists.rs`
- `crates/companion-app/src/champs/trends/cards.rs`
- `crates/companion-app/src/champs/trends/chain_tests.rs`
- `crates/companion-app/src/champs/trends/chart.rs`
- `crates/companion-app/src/champs/trends/mod.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-03.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-03.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (161 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/champs/mod.rs` (59)

1 | dead-code | 71 | Totes Feld `DrawerState.champion_scope` — geschrieben, nie gelesen | 95 | neu
2 | dead-code | 70–71 | `DrawerState.champion_scope` wird nur geschrieben, nie gelesen | 95 | korrigiert
3 | dead-code | 71 | DrawerState.champion_scope wird geschrieben, aber nie gelesen | 85 | bestätigt
4 | duplication | 874–928 | Test-Backend Scripted, Park- und Warte-Helfer mehrfach kopiert | 85 | korrigiert
5 | duplication | 493–601 | Zweite Bild-Fallback-Maschine (`GameImg`) dupliziert `FallbackImg` | 80 | korrigiert
6 | duplication | 524–603 | `GameImg` ist eine zweite, schlechtere Bildkomponente neben `FallbackImg` | 80 | korrigiert
7 | duplication | 526–602 | `GameImg` dupliziert `crate::image::FallbackImg` (eigene Retry-Logik, schwächer) | 85 | korrigiert
8 | duplication | 494–501 | GameImg dupliziert FallbackImg aus image.rs (inkl. Retry-Helfer und sleep_ms) | 80 | korrigiert
9 | duplication | 525–602 | Bild-Retry-Zustandsmaschine doppelt (champs GameImg vs. image::FallbackImg) | 80 | korrigiert
10 | duplication | 525–601 | GameImg dupliziert FallbackImg aus image.rs | 80 | korrigiert
11 | duplication | 529–603 | `GameImg` dupliziert `FallbackImg` inklusive einer schwächeren `retry_url` | 92 | korrigiert
12 | duplication | 526–603 | `GameImg` ist eine zweite, divergierende Bildkomponente neben `FallbackImg` | 90 | bestätigt
13 | duplication | 874–930 | Testhelfer (`Scripted`-Backend, `wait_immediate`, Park-Mechanik) mehrfach wortgleich kopiert | 88 | korrigiert
14 | duplication | 525–601 | GameImg dupliziert image::FallbackImg samt Retry-URL | 88 | korrigiert
15 | duplication | 526–601 | `GameImg` dupliziert `FallbackImg`-Logik aus `image.rs` | 70 | neu
16 | duplication | 874–928 | `Scripted`-Backend und `wait_immediate` sind in vier Testmodulen kopiert (hier + 2 Schwester-Dateien) | 90 | bestätigt
17 | duplication | 524–602 | `GameImg` in champs dupliziert die Retry-Maschine von `FallbackImg` | 60 | korrigiert
18 | duplication | 874–929 | Test-Infrastruktur (`Scripted`, `wait_immediate`, Park-Logik) mehrfach kopiert | 75 | korrigiert
19 | duplication | 407–429 | Drei run_*-Fetch-Ketten mit identischem Skelett | 45 | korrigiert
20 | duplication | 40–62 | Generisches `StateCell<S>` dupliziert das hartcodierte `StateCell` aus `data/static_data` | 75 | korrigiert
21 | duplication | 44–65 | Generisches `StateCell<S>` dupliziert das konkrete `StateCell` von `static_data` | 88 | bestätigt
22 | duplication | 407–491 | Invoke→Parse→Log→Apply-Muster in den drei Ladefunktionen dreifach kopiert | 80 | korrigiert
23 | duplication | 44–63 | StateCell-Trait in champs/mod.rs dupliziert den Trait aus data/static_data.rs | 70 | neu
24 | duplication | 44–61 | Zwei `StateCell`-Traits mit identischer Implementierung (generisch in champs, konkret in data::static_data) | 85 | bestätigt
25 | duplication | 41–61 | StateCell-Trait mit identischen Impls in champs und data::static_data | 85 | bestätigt
26 | duplication | 902–911 | Poll-einmal-Helfer in den Testmodulen dupliziert | 75 | bestätigt
27 | duplication | 44–61 | Zwei `StateCell`-Traits mit identischen Impl-Körpern | 80 | korrigiert
28 | duplication | 496–502, 514–522 | `sleep_ms` doppelt; Scroll-/Focus-Eval-Helfer verstreut | 55 | korrigiert
29 | duplication | 496–524 | `sleep_ms` und die Fokus-`eval`-Helfer sind app-weit dupliziert | 80 | korrigiert
30 | duplication | 407–492 | Fetch→Parse→Log→Apply-Sequenz dreimal von Hand in mod.rs | 50 | korrigiert
31 | duplication | 503–523 | Mehrere Helfer setzen DOM-Fokus per Selektor oder ID | 45 | korrigiert
32 | duplication | 493–500 | sleep_ms in drei Varianten (u64, u32, Trait-Methode) | 85 | bestätigt
33 | duplication | 407–428 | Drei `run_*`-Fetchfunktionen wiederholen Invoke→Parse→Log→Apply | 85 | bestätigt
34 | duplication | 496–525 | Zweites `sleep_ms` und duplizierte Fokus-`eval`-Helfer in derselben Datei | 90 | korrigiert
35 | duplication | 697–776 | `use_previous`-Muster (`Rc<RefCell<…>>` + `replace`) in den `use_effect`-Blöcken mehrfach kopiert | 60 | neu
36 | duplication | 494–501 | sleep_ms in champs/mod.rs ist eine Kopie von image::sleep_ms | 95 | korrigiert
37 | duplication | 496–502 | `sleep_ms` existiert zweimal im App-Crate (u32 in champs, u64 in image), drittes Inline-Exemplar in settings | 95 | bestätigt
38 | duplication | 494–501 | sleep_ms existiert zweimal in derselben Crate | 95 | bestätigt
39 | duplication | 621–629 | Champion-Slug-Auflösung mit Fallback nur lokal; Kern-`Assets` hat keinen Slug-Zugriff | 75 | korrigiert
40 | duplication | 494–501 | `champs::sleep_ms` dupliziert `image::sleep_ms` | 95 | bestätigt
41 | duplication | 419–424 | invoke-dann-decodieren-Muster in mehreren Chains wiederholt | 40 | korrigiert
42 | duplication | 494–501 | `sleep_ms` existiert dreimal in unterschiedlicher Form | 85 | bestätigt
43 | duplication | 901–911 | Die „einmal parken“-Future steht zweimal im Testcode | 65 | korrigiert
44 | duplication | 504–512 | focus_card wiederholt das Gerüst von focus_selector | 40 | korrigiert
45 | duplication | 496–501 | `sleep_ms` existiert zweimal mit identischem JS | 95 | bestätigt
46 | duplication | 850–854 | `current_rank`-Helfer existiert, wird aber von vier Stellen als Inline-Ausdruck dupliziert | 45 | korrigiert
47 | quality | 96 | pub-Items mit nur modulinterner bzw. teilmodul-interner Nutzung (Sichtbarkeit, kein toter Code) | 55 | korrigiert
48 | quality | 1766–1796 | Testname nennt Clear-Fall, Körper prüft nur „andere Auswahl" | 95 | bestätigt
49 | quality | 96 | Mehrere `pub`-Items mit ausschließlich modulinterner Nutzung | 70 | korrigiert
50 | quality | 638–834 | `ChampsTab` ist eine ~200-Zeilen-Komponente mit acht Effekt-Blöcken und viermal kopiertem Vorher-Wert-Muster | 50 | korrigiert
51 | quality | 1765–1796 | Testname verspricht „after clear“, der Test prüft nur „another pick“ | 65 | bestätigt
52 | quality | 96 | Mehrere pub-Items werden nur in champs/mod.rs (bzw. nur in Descendant-Modulen) genutzt | 65 | korrigiert
53 | test-redundancy | 874–929 | Test-Fakes `Scripted`, `wait_immediate`, `park_once` und `Moved`-Clock mehrfach kopiert statt wiederverwendet | 90 | korrigiert
54 | test-redundancy | 869–928 | Scripted-Fake-Backend und wait_immediate in mehreren Testmodulen kopiert | 90 | korrigiert
55 | test-redundancy | 1451–1480 | Test a_start_on_a_failed_meta_fails_the_attempt_at_once ist im Lock-Fall bereits abgedeckt | 55 | bestätigt
56 | test-redundancy | 1632–1660 | Retry-im-Lock-Test ist durch zwei andere Tests abgedeckt | 75 | bestätigt
57 | unused-export | 407 | `pub`-Sichtbarkeiten der Ladefunktionen ohne Produktaufrufer außerhalb des Moduls | 90 | korrigiert
58 | unused-export | 8–15 | Durchgehend zu weite `pub`-Sichtbarkeit — alle Items werden nur modul-/crate-intern gebraucht | 85 | bestätigt
59 | unused-export | 44 | Überweite `pub`-Sichtbarkeit — zahlreiche nur crate-interne Items sind öffentlich | 85 | korrigiert

### `crates/companion-app/src/champs/name_order.rs` (7)

60 | duplication | 108–116 | Test-Helfer `wait_immediate`/`poll_to_end` mehrfach kopiert | 85 | korrigiert
61 | duplication | 33 | `StateCell`-Trait zweimal definiert (generisch in champs/mod.rs, hart verdrahtet in static_data.rs) | 85 | bestätigt
62 | duplication | 108 | Identischer Future-Poll-Helfer in name_order- und quick_pick-Tests | 90 | korrigiert
63 | duplication | 108–116 | Identischer No-op-Waker-Poll-Helfer mehrfach in Tests kopiert | 90 | bestätigt
64 | duplication | 108–118 | `wait_immediate`/`poll_to_end` (Noop-Waker-Pollschleife) mehrfach kopiert, davon 2× im Scope | 95 | bestätigt
65 | duplication | 108–118 | Identische Test-Pollschleife steht zweimal in diesem Scope (repo-weit fünfmal) — als gemeinsamer `#[cfg(test)]`-Helfer fehlend | 95 | –
66 | test-redundancy | 118–148 | Der Test „älterer Katalog-Antwort verworfen“ wiederholt Core-Tests – mit async-Eigenanteil | 30 | korrigiert

### `crates/companion-app/src/champs/picker.rs` (23)

67 | duplication | 83–254 | Zweite Champion-Autocomplete-Implementierung in builds statt ChampAutocomplete | 80 | bestätigt
68 | duplication | 83–254 | Zweite Champion-Search-Combobox im Builds-Tab dupliziert `ChampAutocomplete` | 85 | korrigiert
69 | duplication | 83–258 | Zweite, handgeschriebene Champion-Combobox in builds/mod.rs dupliziert ChampAutocomplete | 50 | korrigiert
70 | duplication | 38–51 | Builds-Champion-Suche (`ChampionSearch`) dupliziert `ChampAutocomplete` semantisch | 80 | korrigiert
71 | duplication | 83 | Champion-Autocomplete existiert zweimal (picker.rs ↔ builds/mod.rs) | 65 | korrigiert
72 | duplication | 83–254 | Champion-Autocomplete ist in picker.rs und builds/mod.rs doppelt implementiert | 65 | korrigiert
73 | duplication | 64 | Champion-Filter, Lookup und locale_compare sind in companion-core doppelt | 60 | bestätigt
74 | duplication | 128–133 | `filter_champs`/`champ_by_name` und `filter_champions`/`champion_by_name` sind dieselbe Suchlogik über zwei Katalogtypen | 85 | korrigiert
75 | duplication | 103–108 | Parallele Filter-/Lookup-Logik in Core (`filter_champs` vs. `filter_champions`) — Querverweis aus dem App-Scope | 70 | korrigiert
76 | duplication | 319–412 | Rank-Dropdown rechnet Wrap-Arithmetik von Hand statt `roving_next` zu nutzen | 85 | korrigiert
77 | duplication | 257–266 | Fokus-Helfer doppelt, Eval-Boilerplate ~60-fach (enger gefasst als Lauf 1) | 40 | korrigiert
78 | duplication | 38–51 | Such-Icon-SVG in `RecControls` ist zeilenidentisch mit dem in `builds/mod.rs` — extrahierbares Shared-Component | 90 | –
79 | duplication | 452–461 | Element-Schalter: Schlüsselbau und Elementliste doppelt | 80 | bestätigt
80 | duplication | 38–50 | Such-Lupe-SVG in picker.rs dupliziert builds/mod.rs | 85 | korrigiert
81 | duplication | 256–266 | Zwei `scrollIntoView`-Helfer mit gleichem `spawn(document::eval(...))`-Gerüst — von Lauf 1 übersehen | 70 | neu
82 | duplication | 15 | sleep_ms ist zweimal definiert | 85 | bestätigt
83 | duplication | 39–50 | Lupen-SVG der Champion-Suche 1:1 in builds/mod.rs dupliziert | 80 | korrigiert
84 | duplication | 15, 175 | Zwei `sleep_ms`-Helfer mit identischem `setTimeout`-Eval (nur Rückgabewert-Literal differiert) | 90 | bestätigt
85 | duplication | 308–314 | Rank-Label-Logik in picker.rs dupliziert `rec_model::rank_label` aus companion-core | 75 | bestätigt
86 | duplication | 452–461 | recElem-Schalter in picker.rs kopieren die Core-Helfer | 90 | korrigiert
87 | quality | 83–253, 319–449 | `ChampAutocomplete` und `RankDropdown` sind lange, eng verschachtelte Event-Maschinen; dieselbe Logik liegt kopiert in `builds/mod.rs` | 75 | –
88 | quality | 504–519 | `CustomizeToggles` liest den PrefStore pro Schalter einzeln und klont den AppState in der Schleife | 85 | –
89 | unused-export | 26, 83 | Nahezu alle `pub`-Items der drei Dateien sind breiter als nötig; `QpTile`/`QuickPickView` sind nur für den Integrationstest öffentlich | 90 | –

### `crates/companion-app/src/champs/quick_pick.rs` (15)

90 | architecture | 26–48 | `ProfileState` ist eine reine Hülle um `LoadSequence` — das Sequenz-Muster wird je State neu verdrahtet | 55 | bestätigt
91 | backend | 192, 245, 251 | Render-Pfad klont bei jedem Render komplette Tile-/Trefferlisten — die Memos werden dadurch konterkariert | 60 | korrigiert
92 | duplication | 377–388 | Der Testhelfer „Future sofort pollen“ ist achtfach kopiert | 85 | korrigiert
93 | duplication | 377–386 | Test-Poll-Helfer wortgleich kopiert — acht statt sechs Stellen | 95 | korrigiert
94 | duplication | 366–413 | `Scripted`-Test-Backend (inkl. `park_first`-Stall) dreimal kopiert, davon indirekt im Scope | 80 | neu
95 | duplication | 377–385 | Noop-Waker-Poll-Helper in Tests achtfach kopiert | 85 | korrigiert
96 | duplication | 54–82 | `profile_usage` parst das `get_profile`-JSON von Hand, obwohl der typisierte `ProfilePayload` existiert | 65 | korrigiert
97 | duplication | 54–82 | `profile_of` im Core-Integrationstest kopiert `profile_usage` aus dem Scope | 70 | neu
98 | duplication | 19 | Der Trait StateCell existiert zweimal unter gleichem Namen | 75 | korrigiert
99 | duplication | 281 | Enter/Space-Prüfung siebenfach von Hand statt `row_key_toggles` | 80 | korrigiert
100 | duplication | 54–82 | profile_usage liest Mastery-Zeilen roh statt über das typisierte MasteryEntry | 45 | korrigiert
101 | frontend | 262–308 | Tastatur-Bubbling: Enter/Space auf dem Favoriten-Stern wählt den Champion statt zu toggeln | 70 | korrigiert
102 | test-redundancy | 354–361 | Test `a_newer_profile_load_wins_over_an_older_answer` prüft überwiegend bereits abgesicherte Sequenzlogik | 50 | korrigiert
103 | unused-export | 54 | `pub`-Sichtbarkeiten der drei Module sind breiter als nötig | 90 | korrigiert
104 | unused-export | 54 | `profile_usage` ist `pub`, wird aber nur in der eigenen Datei benutzt | 90 | bestätigt

### `crates/companion-app/src/champs/tier_lists.rs` (20)

105 | architecture | 65, 144 | Sammel-Finding: pub-Sichtbarkeit weiter als nötig (nur eigene Datei / Eltern- / Geschwistermodul) | 70 | korrigiert
106 | dead-code | 357 | Drei Klassen-Hooks in tier_lists.rs ohne CSS und ohne Verwendung | 85 | bestätigt
107 | duplication | 83–89 | Champion-Namensmap und Champion-Lookup werden mehrfach separat aufgebaut — Trends-Pfad ist davon auszunehmen | 45 | korrigiert
108 | duplication | 83–89 | Champion-Namensmap und Champion-Lookup werden mehrfach separat aufgebaut — Trends-Pfad auszunehmen | 45 | korrigiert
109 | duplication | 449–470, 470 | `SegRow` reimplementiert `roving_next` und dupliziert den Fokus-Stringbau | 80 | korrigiert
110 | duplication | 83–89, 270 | Champion-Lookup nach ID wird in `screen_of`, `on_open` und `quick_pick` unterschiedlich gebaut | 60 | korrigiert
111 | duplication | 83–88, 270 | Champion-Namenslookup auf drei Arten (Map-Neubau, Katalog-Map, lineare Suche) statt einer `ChampsCtx`-Methode | 60 | korrigiert
112 | duplication | 447–471, 485–497 | Gleiche Auswahl- und Fokus-Logik zweimal in SegRow | 60 | korrigiert
113 | duplication | 467–470 | `SegRow` wiederholt Auswahl und Fokus in Tastatur- und Klick-Pfad | 40 | korrigiert
114 | duplication | 130 | Toggle-Label ersetzt `{n}` per Hand statt über vorhandenes `replace_tokens` | 85 | bestätigt
115 | duplication | 130 | Manuelles `replacen("{n}")` statt `replace_tokens` in tier_lists; zwei identische `replace_tokens` in companion-core | 65 | korrigiert
116 | duplication | 130 | Manuelles `replacen("{n}")` statt `replace_tokens`; zwei identische `replace_tokens` in companion-core | 65 | korrigiert
117 | duplication | 378 | Enter/Space-Aktivierung wird an ~7 Stellen von Hand nachgebaut (ein Standort in meinem Shard) | 60 | korrigiert
118 | frontend | 203–204 | Inline-`style` der Tier-Toolbar dupliziert die CSS-Klasse `.tier-toolbar` | 55 | korrigiert
119 | frontend | 203–204 | Inline-Style der Tier-Toolbar dupliziert die Klassenregel .tier-toolbar | 80 | bestätigt
120 | frontend | 512, 518, 526 | Tote Klasse `seg-icon-svg` an den drei QueueIcon-SVGs | 95 | korrigiert
121 | quality | 83–121 | Tier-Liste baut pro Render die komplette Namen-Map und klont jede Zeile mehrfach | 70 | korrigiert
122 | unused-export | 65, 144 | Sammel-Finding — überbreite `pub`-Sichtbarkeit, Items nur in eigener Datei/eigenem Modul genutzt | 90 | korrigiert
123 | unused-export | 65 | Pub-Items nur in eigener Datei bzw. nur im eigenen Modulbaum genutzt (9 Stellen, davon 5 neu) | 85 | korrigiert
124 | unused-export | 65, 144 | Überbreite pub-Sichtbarkeiten – nur datei-, modul- oder champs-teilbauminterne Verwendung | 85 | korrigiert

### `crates/companion-app/src/champs/trends/cards.rs` (2)

125 | frontend | 59–62 | Diagnose-Block `details.data-provenance` mit `pre.provider-diagnostic` mehrfach im Markup | 45 | korrigiert
126 | quality | 96–102, 134–148 | DataPage klont Summary- und Chart-Karten statt die frisch gebaute View zu konsumieren | 85 | korrigiert

### `crates/companion-app/src/champs/trends/chain_tests.rs` (9)

127 | duplication | 21–79 | Scripted-Backend und wait() in mehreren chain_tests kopiert – Lauf 1 sah nur eine der Kopien | 90 | korrigiert
128 | duplication | 25–81 | `Scripted`-Backend und `wait` je Datei neu implementiert statt ein geteiltes Test-Lager | 90 | korrigiert
129 | duplication | 81–123 | Trends-Testdaten (`champs()`, `series()`, `answer()`) mehrfach gebaut | 80 | korrigiert
130 | duplication | 81–144 | Trends-Fixtures (`champs`/`series`/`answer`) in beiden Shard-Dateien und zwei weiteren Test-Crates kopiert | 75 | korrigiert
131 | duplication | 81–99 | champs()-Fixture in drei Testdateien (chain_tests, champs_trends_ssr, companion-core trends_view) wortgleich | 50 | neu
132 | duplication | 81–123 | Fixtures in chain_tests und remount_tests ähnlich, aber nicht identisch – champs() und meta() sind verschiedene Typen | 50 | korrigiert
133 | duplication | 111–122 | Trends-Antwort-Fixtures (series und answer) doppelt | 70 | korrigiert
134 | quality | 71–79 | wait() dreht ohne Obergrenze – gleicher unbegrenzter Poll-Loop an mindestens acht Teststellen | 75 | korrigiert
135 | test-redundancy | 193–208 | Zwei Chain-Tests prüfen dieselbe Seq-Gate-Regel wie ihr Nachbar bzw. das Core-Golden — als Fälle in die Nachbarn falten | 70 | bestätigt

### `crates/companion-app/src/champs/trends/chart.rs` (1)

136 | unused-export | 21, 40 | Vier `pub`-Items ohne Außenaufrufer (nur Modul-/Datei-intern + eigener Test) | 92 | bestätigt

### `crates/companion-app/src/champs/trends/mod.rs` (25)

137 | duplication | 314–329 | `sync()` baut Tier- und Region-Defaults von Hand nach | 95 | korrigiert
138 | duplication | 314–328 | Rank-/Region-Defaults in `sync()` neu erfunden statt `rec_tier`/`rec_region` aus dem Core | 90 | bestätigt
139 | duplication | 313–329 | Tier- und Region-Standardwerte im Trends-Sync neu implementiert statt rec_tier/rec_region | 90 | bestätigt
140 | duplication | 317–330 | Tier-/Region-Default in `TrendsHandle::sync` dupliziert `rec_tier`/`rec_region` aus companion-core | 95 | korrigiert
141 | duplication | 317–330 | Tier-/Region-Default in `TrendsHandle::sync` dupliziert `rec_tier`/`rec_region` aus companion-core | 95 | korrigiert
142 | duplication | 317–330 | Tier-/Region-Defaults in `sync()` duplizieren die Core-Helfer `rec_tier`/`rec_region` | 95 | bestätigt
143 | duplication | 59–67 | `fetch_trends` ist eine Kopie des „invoke + gegen Wire-Typ prüfen"-Musters | 80 | korrigiert
144 | duplication | 59–66 | „Invoke + gegen Payload-Typ prüfen + Value zurückgeben“ mehrfach implementiert | 80 | korrigiert
145 | duplication | 57–66 | Typisierte Antwortprüfung fünffach dupliziert | 65 | bestätigt
146 | duplication | 314–329 | sync dupliziert rec_tier/rec_region aus companion-core | 92 | bestätigt
147 | duplication | 319–330, 229–230 | Trends-`sync` reimplementiert `rec_tier`/`rec_region` | 85 | korrigiert
148 | duplication | 59–67 | Invoke-und-Validieren-Wrapper ist dreimal kopiert | 65 | bestätigt
149 | duplication | 499–505 | `busy_attribute` — Ein-Zweck-Helfer für ein Muster, das sonst ~38× inline steht | 80 | bestätigt
150 | duplication | 498–505 | `busy_attribute` ist ein Ein-Aufrufer-Helfer für `"true"/"false"` | 85 | korrigiert
151 | duplication | 225–232, 315–328 | Tier-/Region-Ablesung aus den Prefs zweimal im selben Modul, inklusive duplizierter Default-Literale | 80 | korrigiert
152 | frontend | 435–481 | Resize-Pfad baut das komplette Trends-View-Modell bei jeder Breitenänderung neu auf | 20 | korrigiert
153 | quality | 499–505 | `busy_attribute` ist ein Ein-Aufrufer-Helfer gegen die sonst inline geschriebene Aria-Boolean-Form | 50 | korrigiert
154 | quality | 499–505 | busy_attribute-Wrapper mit genau einem Aufrufer | 85 | korrigiert
155 | quality | 475–480 | TrendsContent klont den kompletten Content (inklusive Antwort-JSON) bei jedem Render – auch bei jeder Breitenänderung | 60 | korrigiert
156 | quality | 63 | `fetch_trends` klont den gesamten JSON-Payload nur zur Validierung | 75 | korrigiert
157 | quality | 497–505 | Bool-zu-ARIA-Abbildung ~38-mal inline; `busy_attribute` ist der einzige benannte Helfer | 60 | korrigiert
158 | quality | 63 | `fetch_trends` klont den gesamten JSON-Payload nur zur Validierung | 75 | korrigiert
159 | quality | 497–505 | Bool-zu-ARIA-Abbildung ~38-mal inline; `busy_attribute` ist der einzige benannte Helfer | 60 | korrigiert
160 | quality | 258–267 | Routen-Schreibfehler wird per let _ verschluckt, ohne Begründung im Code | 60 | korrigiert
161 | quality | 76 | Serialisierungsfehler der Fetch-Argumente still zu `null` verworfen | 30 | korrigiert
