# Ticket A-core-04

## Owned paths
- `crates/companion-core/src/items.rs`
- `crates/companion-core/src/items/availability.rs`
- `crates/companion-core/src/items/db.rs`
- `crates/companion-core/src/items/import.rs`
- `crates/companion-core/src/layout.rs`
- `crates/companion-core/src/live_board.rs`
- `crates/companion-core/src/live_board/board.rs`
- `crates/companion-core/src/live_board/dashboard.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-04.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-04.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (160 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/items.rs` (9)

1 | duplication | 29–76 | JS-Primitive-Helfer (`js_truthy`/`js_number`/`js_integer`/`js_string`) mehrfach mit abweichender Semantik implementiert | 85 | korrigiert
2 | duplication | 28–37 | JS-Truthiness als dreizehn gleichartige Kopien | 92 | korrigiert
3 | duplication | 29–37 | JS-Truthiness-Helfer mehrfach eigenständig implementiert | 85 | korrigiert
4 | duplication | 29–39 | `js_truthy`/`truthy` achtmal implementiert — eine kanonische Fassung genügt | 90 | korrigiert
5 | duplication | 29–76 | `js_truthy`/`truthy`/`js_number` existieren mehrfach in `companion-core` mit divergierender Semantik | 80 | korrigiert
6 | duplication | 43–71 | `js_number`/`js_integer`-Familie mehrfach mit divergierender String-Semantik | 70 | korrigiert
7 | duplication | 29–38 | `js_truthy` ist sechsmal im Crate kopiert (eine Kopie nutzt die Shard-Dateien) | 75 | neu
8 | duplication | 43–64 | `Number(value)`-Parser in items.rs weicht von draft/trends ab (neu) | 60 | neu
9 | duplication | 43–63 | js_number-Varianten in items/draft/trends/banner mit abweichender Parser-Semantik | 50 | neu

### `crates/companion-core/src/items/availability.rs` (3)

10 | duplication | 9–12 | Assetversions-Kette „itemVersion \|\| version, leer = fehlend“ mehrfach implementiert | 65 | korrigiert
11 | duplication | 107–115 | Mode-String-Abbildung in rec_model dupliziert ItemMode::known | 90 | bestätigt
12 | duplication | 107–115 | `ItemMode`-String-Mapping wird in `rec_model/context.rs` als `match` nachgebaut statt `ItemMode::known` zu nutzen | 80 | neu

### `crates/companion-core/src/items/db.rs` (16)

13 | architecture | 72–97 | Parallele Item-Tabellen `Item` (items/db.rs) und `ItemEntry` (assets_url.rs) | 35 | neu
14 | dead-code | 213–216 | Der Namensindex hat keinen Produktleser | 45 | korrigiert
15 | duplication | 295–361 | `narrow()` und `from_data_dragon()` duplizieren `tags`-Aufbau, `has_tag` und `is_final` inkl. 900er-Schwelle | 85 | korrigiert
16 | duplication | 421–438, 196–200 | `majority_patch`/`rules_patch` werden an zwei Stellen divergent nachimplementiert | 65 | korrigiert
17 | duplication | 270, 121 | `name_index`-Aufbau wird zweimal handgeschrieben, ein dritter Konstruktor übergibt eine leere Index-Tabelle | 80 | bestätigt
18 | duplication | 294–312 | Tags- und Maps-Lesehelfer sind zwischen db.rs und builds_model/catalog.rs doppelt | 80 | korrigiert
19 | duplication | 294–313 | Item-Feld-Extraktion (Tags, Maps, Boots-Schwelle) doppelt in `items/db.rs` und `builds_model/catalog.rs::narrow` | 85 | bestätigt
20 | duplication | 181–207 | Die Leerstring-Regel für Versionsfelder ist sechsmal kopiert | 80 | korrigiert
21 | duplication | 244 | Patch-Präfix (`split('.').take(2)`) dreimal implementiert — in core, backend und jungle_tracker; `item.json`-URL dreimal als Literal gebaut | 80 | korrigiert
22 | duplication | 244 | Patch-Präfix (`major.minor`) wird in `db.rs` inline gebaut statt geteilt | 70 | korrigiert
23 | duplication | 179–207 | Leere-Versions-Filterung dreimal in `db.rs` wiederholt, `present()` existiert schon in `availability.rs` und `overlay/item_diff/view.rs` | 85 | korrigiert
24 | duplication | 373–375 | Data-Dragon-`item.json`-URL an drei Stellen gebaut | 70 | bestätigt
25 | duplication | 244 | Patch-Zerlegung (`split('.').take(2)`) in db.rs dupliziert `assets_url::patch_prefix` – mit abweichender Semantik | 50 | neu
26 | quality | 325–330 | Redundante `js_truthy`-Verzweigung in der Preisgrenze | 85 | bestätigt
27 | quality | 325–330 | Redundanter `js_truthy`-Guard bei `mRequiredLevel` | 85 | bestätigt
28 | quality | 361 | Die 900-Gold-Grenze steht als Literal statt als geteilte Konstante | 70 | korrigiert

### `crates/companion-core/src/items/import.rs` (4)

29 | dead-code | 37 | `ItemSet.champions` und `SearchHit.acquisition` werden in der Produktion nicht gelesen – aber von den eingefrorenen Goldens als Vertrag gefordert | 35 | korrigiert
30 | duplication | 57–63 | JS-Hilfsfunktionen fünfmal kopiert, `item_key` dupliziert `js_integer` | 75 | bestätigt
31 | duplication | 59–63 | Zahlenprädikat aus `js_integer` ist in `item_key` kopiert | 85 | bestätigt
32 | unused-export | 26 | `MAX_ENTRY_COUNT` ist nur für den Test öffentlich re-exportiert | 60 | neu

### `crates/companion-core/src/layout.rs` (6)

33 | dead-code | 47–84 | `flat_apply` und `FlatLayout` werden nur im Golden-Test genutzt | 65 | korrigiert
34 | dead-code | 49–84 | `layout::flat_apply`/`FlatLayout` sind nur Test-Code im Produkt (0 Prod-Referenzen) | 80 | bestätigt
35 | dead-code | 47–84 | `flat_apply`/`FlatLayout` nur über Golden-Test erreichbar | 65 | bestätigt
36 | duplication | 10–17 | Kartenliste dreimal als Literale dupliziert — `LAYOUT_DEFAULT`, `CARDS` und `TICK_CARDS` | 90 | korrigiert
37 | duplication | 10–17 | Kartenliste dreifach (`LAYOUT_DEFAULT`, `CARDS`, `TICK_CARDS`) | 70 | korrigiert
38 | unused-export | 49–85 | `flat_apply`/`FlatLayout` sind nur Test-API und im Produkt ungenutzt | 90 | bestätigt

### `crates/companion-core/src/live_board.rs` (12)

39 | architecture | 18 | Test-Replay-Harness (`live_board::script` / `draft_board::script`) im Produktions-Crate kompiliert | 75 | korrigiert
40 | architecture | 18 | Oracle-Replay-Harness als `pub mod script` in der Produktions-Lib | 50 | korrigiert
41 | architecture | 18 | 756-Zeilen-Replay-Harness wird in die Produktions-Bibliothek companion-core kompiliert | 55 | korrigiert
42 | docs | 3 | Doc-Verweise auf entfernte Dateien `ui/` und `tools/oracle/` | 90 | korrigiert
43 | duplication | 21 | Kartenliste `CARDS` und `TICK_CARDS` sind wortgleich doppelt definiert | 95 | korrigiert
44 | unused-export | 20–26 | Elf tote Barrel-Re-Exports in `live_board.rs` | 85 | korrigiert
45 | unused-export | 20–26 | Facade-Re-Exports in `live_board.rs` ohne Konsumenten | 85 | bestätigt
46 | unused-export | 23–26 | Ungenutzte Root-Re-Exports in `live_board` | 85 | korrigiert
47 | unused-export | 20–27 | Ungenutzte Root-Re-Exports in `live_board.rs` | 92 | bestätigt
48 | unused-export | 20–26 | Elf ungenutzte Re-Export-Namen in `live_board.rs` | 95 | korrigiert
49 | unused-export | 20–26 | Re-Exporte in live_board.rs, die außerhalb des Moduls nie per Pfad benutzt werden | 80 | korrigiert
50 | unused-export | 24–27 | Ungenutzte Re-Exporte in live_board.rs für Panel-Typen | 80 | neu

### `crates/companion-core/src/live_board/board.rs` (79)

51 | architecture | 182–184 | Weiterreich-Wrapper ohne eigene Logik auf `LiveBoard` (Alias-Methoden und 1-Zeiler) | 80 | korrigiert
52 | architecture | 24–55 | Parallele Umgebungs-Typen (`draft_board::Env` + `live_board::Env`) für einen Aufruf | 70 | korrigiert
53 | architecture | 817–884 | Weiterreich-Methoden wiederholen dasselbe Umwandlungsmuster | 80 | korrigiert
54 | architecture | 91–127 | Zwei parallele Effekt-Typen (`Actions` vs. `Outcome`) mit 1:1-Übersetzungsschicht | 75 | korrigiert
55 | architecture | 168–169 | Hotkey-Flag wird nie gesetzt, Spielende-Reset ist unerreichbar | 85 | korrigiert
56 | architecture | 28–53 | Env dupliziert Eingaben, die companion-app zweimal aus demselben Zustand ableitet | 50 | korrigiert
57 | architecture | 780 | Redundante `render_matchups`-Aufrufe in `language_changed` | 75 | korrigiert
58 | architecture | 29–53 | `Env` (core) und `Inputs` (app) sind strukturgleiche Spiegel — Drift-Risiko, aber kein entfernbarer Spiegel | 50 | korrigiert
59 | architecture | 187–888 | impl LiveBoard umfasst ~700 Zeilen und mehrere Belange, darunter der Mayhem-Block | 30 | bestätigt
60 | dead-code | 168–169 | Hotkey-Flag wird nie gesetzt, Spielende-Reset ist unerreichbar | 85 | bestätigt
61 | dead-code | 168–169 | `hotkey_target_active` wird nie auf `true` gesetzt — der Game-End-Reset ist toter Code | 90 | bestätigt
62 | duplication | 430–437 | Dreifache und zweifache Duplikate innerhalb von board.rs | 90 | korrigiert
63 | duplication | 181–184 | `truthy` mehrfach kopiert, board.rs-Wrapper ist reiner Durchreicher | 85 | korrigiert
64 | duplication | 817–888 | Delegations-Wrapper auf `Dashboard` als `pub`-API des Boards (12 Stück, nicht 10) | 75 | korrigiert
65 | duplication | 721–733 | JS-`String(gameId)`-Vergleich in board.rs, mayhem.rs und panel.rs dreimal implementiert statt über `js_text` | 92 | korrigiert
66 | duplication | 724–732, 182–184 | JS-`String(x)`-Konvertierung und Truthiness-Wrapper mehrfach implementiert | 85 | korrigiert
67 | duplication | 817–887, 760–765 | Dreizehn Dashboard-Delegationen mit identischem Outcome-Boilerplate | 70 | korrigiert
68 | duplication | 601–609 | „Zurück zur Build-Reihenfolge"-Mutationspaar dreimal dupliziert | 90 | bestätigt
69 | duplication | 817–884 | `Outcome`-Aufbau um `Actions` zehnmal als Wrapper dupliziert | 70 | korrigiert
70 | duplication | 1052–1111 | `TickStamp` pflegt dieselbe Feldliste zweimal (`of` und `same`) | 85 | bestätigt
71 | duplication | 722–734 | Doppelte `gameId`-Textnormalisierung in board.rs und mayhem.rs | 85 | neu
72 | duplication | 722–734 | Spiel-ID-Textkonvertierung in `augment_picks` dupliziert `mayhem::picked` | 90 | bestätigt
73 | duplication | 603–606 | Rücksprung zur Build-Reihenfolge ist dreimal inline ausgeschrieben | 80 | korrigiert
74 | duplication | 1066–1074 | `TICK_CARDS` dupliziert `CARDS` aus dashboard.rs Element für Element | 95 | neu
75 | duplication | 1066–1074 | `TICK_CARDS` dupliziert `dashboard::CARDS` | 90 | bestätigt
76 | duplication | 598–607, 998–1014, 1032–1040 | Manual-Target-Rücksetzung (remove flexTarget + setze targetMode=build) an drei Stellen in board.rs dupliziert, vorhandene Lese-Helfer umgangen | 90 | bestätigt
77 | duplication | 256–257 | Kleine Wiederholungen von Reset-, Live-Kontext- und Item-Name-Logik innerhalb von board.rs | 70 | korrigiert
78 | duplication | 1066–1074 | TICK_CARDS ist eine Kopie von dashboard::CARDS | 95 | bestätigt
79 | duplication | 603–606 | Rücksetzung auf die Build-Reihenfolge ist dreimal dupliziert | 85 | bestätigt
80 | duplication | 603–606, 1008–1013, 1033–1038 | Flex-Target-Reset (remove + mode="build") dreimal identisch | 85 | korrigiert
81 | duplication | 768–800 | `language_changed` ruft `render_matchups` bis zu dreimal im selben Aufruf | 40 | neu
82 | duplication | 991–995, 1001–1004 | Owned-Extraktion aus dem Live-Payload und `owned_counts`+`credit_tree`-Schleife duplizieren vorhandene Helfer | 88 | neu
83 | duplication | 722–734 | Inline-JS-String-Konvertierung statt vorhandenem `js_text` (nur gameId byte-gleich ersetzbar) | 75 | korrigiert
84 | duplication | 430–437 | `RenderCtx`-Konstruktion mit `empty_db`-Fallback zweimal dupliziert | 85 | neu
85 | duplication | 430–437 | `RenderCtx`-Literal mit leerer `ItemDb` zweimal aufgebaut | 75 | neu
86 | duplication | 780 | `language_changed` ruft `render_matchups` bis zu dreimal auf — die Folgaufrufe sind wirkungslos | 90 | korrigiert
87 | duplication | 430–437 | Identische `RenderCtx`-Konstruktion mit `empty_db`-Fallback an zwei Stellen | 90 | neu
88 | duplication | 430–437, 782–789 | RenderCtx-Bau mit leerer ItemDb-Fallback zweimal kopiert | 85 | korrigiert
89 | duplication | 780, 793–798 | language_changed ruft render_matchups bis zu dreimal auf | 75 | korrigiert
90 | duplication | 430–437, 782–789 | `RenderCtx`-Konstruktion mit leerer `ItemDb` an zwei Stellen in board.rs identisch wiederholt | 78 | korrigiert
91 | duplication | 780, 793–799 | `language_changed` ruft `render_matchups` bis zu dreimal im selben Aufruf (Sig-Gate macht Folgerufe wirkungslos) | 80 | bestätigt
92 | duplication | 430–437 | `RenderCtx` wird zweimal in derselben Datei von Hand gebaut | 70 | korrigiert
93 | duplication | 56–62 | `Env::asset_version` dupliziert private `fallback`-Logik aus assets_url – und eine identische Kopie in draft_board | 90 | korrigiert
94 | duplication | 594–597, 1015–1018 | Item-Name mit „undefined“-Fallback zweimal lokal als Closure/Kopie statt über einen gemeinsamen Helfer | 90 | bestätigt
95 | duplication | 430–437 | RenderCtx-Aufbau ist doppelt ausgeschrieben | 85 | korrigiert
96 | duplication | 598–599 | Manuelles Ziel wird neben vorhandenen Helfern inline gelesen | 95 | korrigiert
97 | duplication | 182–184 | JS-Truthiness über dreistufige Wrapper-Kette in board.rs und sechs weitere Kopien | 90 | bestätigt
98 | duplication | 182–184 | Truthy-Helfer dupliziert, board.rs hat einen reinen Wrapper | 65 | korrigiert
99 | duplication | 182–184 | truthy-Wrapper in board.rs ist reine Durchreichung (Kopien anderswo divergieren bei NaN) | 75 | korrigiert
100 | duplication | 990, 1111–1113 | Golddarstellung „{floor} G“ und NaN-Guard in Host-Anzeige vs. `shown_gold` doppelt und divergent | 75 | korrigiert
101 | quality | 1048–1156 | Hand-gepflegte Paint-Fingerprints sind unvollständig und driftgefährdet | 90 | korrigiert
102 | quality | 1051–1107 | `TickStamp::of` und `TickStamp::same` pflegen dieselbe Feldliste zweimal | 60 | korrigiert
103 | quality | 918 | TickStamp klont und formatiert die komplette Panel-/NextBuy-Ansicht zweimal pro Live-Tick | 75 | korrigiert
104 | quality | 780 | `language_changed` ruft `render_matchups` dreimal mit identischem Input auf | 75 | korrigiert
105 | quality | 171–172 | `panel_calls`/`mayhem_calls` sind reine Diagnose-Zähler im Produkt-Struct | 60 | korrigiert
106 | quality | 793–798 | Doppelte render_matchups-Aufrufe in language_changed | 90 | bestätigt
107 | quality | 768–800 | `language_changed` ruft `render_matchups` bis zu dreimal auf | 95 | korrigiert
108 | quality | 614–626 | `next_skip` liest, parst und schreibt die Skips-Liste pro Build-Schritt neu (O(n²)) | 85 | korrigiert
109 | quality | 615–627 | next_skip liest, parst und schreibt SKIPS_V1 für jedes Build-Item neu | 50 | korrigiert
110 | quality | 616–624 | `next_skip` liest/schreibt die `skips_v1`-Liste je Build-Schritt statt einmal am Ende | 65 | korrigiert
111 | quality | 982–990 | Fehlendes `gold`/`gameTime` ergibt „NaN G“/„NaN:00“, intern inkonsistent zu last_gold/shown_gold | 50 | korrigiert
112 | quality | 1115–1136 | `panel_paint` lässt `augment_state` aus — Handliste driftgefährdet, aber kein Tick-Repaint-Verlust | 35 | korrigiert
113 | quality | 1124 | Änderungserkennung für das Panel zählt Zauberkombinationen nur per Länge | 65 | korrigiert
114 | quality | 645 | `render_mayhem` klont das gesamte Picks-JSON pro Aufruf | 90 | korrigiert
115 | quality | 965–975 | `CURRENT_CHAMP` wird bei jedem In-Game-Tick neu gebaut und serialisiert | 60 | korrigiert
116 | quality | 329 | `render_panel` klont das Recommendation-JSON bis zu dreimal | 60 | korrigiert
117 | quality | 308–456 | Zwei lange Methoden (`live_event`, `render_panel`) mit vielen Verantwortlichkeiten | 75 | korrigiert
118 | quality | 909–1046 | live_event ist eine 137-zeilige freie Funktion mit 95-zeiligem In-Game-Zweig | 70 | bestätigt
119 | quality | 308–457 | render_panel ist 150 Zeilen lang; Source-Leiste inline; rec-Klone | 60 | korrigiert
120 | quality | 1115–1136 | panel_paint lässt augment_state aus und vergleicht spells nur über len | 65 | korrigiert
121 | quality | 1077–1107 | Kosten pro Live-Tick: Paint-Vergleich, Signatur-JSON und wiederholtes Parsen | 25 | bestätigt
122 | unused-export | 636 | `render_mayhem` ist `pub`, wird aber außerhalb des Files nie aufgerufen | 90 | bestätigt
123 | unused-export | 503 | `render_mayhem` und `render_matchups` sind pub, werden aber nur in der Datei genutzt | 90 | korrigiert
124 | unused-export | 503 | `render_mayhem` und `render_matchups` sind `pub`, werden aber nur innerhalb der Datei genutzt | 90 | bestätigt
125 | unused-export | 230 | `render_mayhem`/`render_matchups` unnötig `pub`; `sync_draft(bool)` — `false`-Zweig ist No-Op, aber der Golden-Treiber braucht ihn | 75 | korrigiert
126 | unused-export | 156 | `LiveBoard.{owned,last_gold,selection}` sind `pub`, haben aber keinen externen Leser | 80 | neu
127 | unused-export | 503 | Interne Funktionen und Felder sind pub, obwohl niemand außerhalb board.rs sie nutzt | 90 | korrigiert
128 | unused-export | 636 | `render_mayhem` ist `pub`, wird aber nur in eigener Datei gerufen | 95 | bestätigt
129 | unused-export | 503 | render_matchups und render_mayhem sind pub, werden aber nur in board.rs genutzt | 90 | bestätigt

### `crates/companion-core/src/live_board/dashboard.rs` (31)

130 | architecture | 87–97 | `Actions` ist eine 1:1-Übersetzungsschicht vor `Outcome` | 70 | korrigiert
131 | architecture | 245–252 | Zwei Leser von LIVE_HIDDEN_V1 mit unterschiedlicher Semantik für Nicht-Array-Werte (Beobachtung) | 40 | bestätigt
132 | architecture | 233 | In-Datei-only `pub`-Items sollten nicht `pub` sein | 75 | korrigiert
133 | dead-code | 606–610 | Tote Methode `dragging_now` ohne einzigen Aufrufer | 99 | bestätigt
134 | dead-code | 605–609 | Tote Methode `dragging_now` ohne Aufrufer | 95 | bestätigt
135 | dead-code | 606–609 | Dashboard::dragging_now ist tot | 95 | bestätigt
136 | dead-code | 606–609 | Tote pub-Methode `Dashboard::dragging_now` | 95 | bestätigt
137 | dead-code | 606–610 | `Dashboard::dragging_now` ohne Aufrufer | 95 | bestätigt
138 | dead-code | 606–609 | `dragging_now` ohne Aufrufer | 95 | bestätigt
139 | dead-code | 605–609 | `dragging_now` ist toter Code | 95 | korrigiert
140 | dead-code | 606–609 | Tote Methode `dragging_now` ohne jeden Aufrufer | 98 | korrigiert
141 | dead-code | 339–341 | Tote Schreibung in `apply_layout` (`self.hidden.insert`) | 80 | korrigiert
142 | docs | 445–462 | Doku von `setup()` steht über `relabel()`; Ticket-Verweis gegen CLAUDE.md; Default-Liste zweimal gebaut | 90 | bestätigt
143 | docs | 447–457 | Doc-Kommentar verrutscht, Ticket-Nummer im Kommentar, tote ui/-Verweise | 90 | bestätigt
144 | docs | 445–457 | Doku-Kommentar falsch platziert, Ticketnummer im Kommentar | 95 | bestätigt
145 | duplication | 140–150 | `read_json` in dashboard.rs und im App-Crate (`JsonRead`-Trait) duplizieren dieselbe JS-`readJSON`-Semantik | 90 | korrigiert
146 | duplication | 140–150 | `read_json` (remove-on-corrupt) und `HoldDoc::read` implementieren dieselbe Speicher-JSON-Klassifikation getrennt | 60 | bestätigt
147 | duplication | 26–34 | TICK_CARDS in board.rs dupliziert CARDS aus dashboard.rs | 95 | bestätigt
148 | duplication | 510–520 | `left_live_tab` dupliziert den Körper von `close` | 55 | bestätigt
149 | quality | 329–341 | `apply_layout` mit toter Zuweisung; `hide_card` ebenso | 80 | korrigiert
150 | quality | 329–336 | Hidden-Liste wird im Muster „lesen, ändern, schreiben“ dreimal gebaut; `apply_layout` umhüllt Array doppelt | 50 | korrigiert
151 | quality | 245–292 | `apply_runtime` parst `LIVE_HIDDEN_V1` pro Karte neu – statt einmal pro Aufruf | 92 | bestätigt
152 | quality | 238–240 | `ordered()`-Klone im Drag-Pfad: pro Pointermove mehrfaches Kopieren der Kartenliste | 82 | korrigiert
153 | quality | 265–270 | `set_runtime` liest und parst die Hidden-Liste pro Live-Tick neu | 20 | korrigiert
154 | test-redundancy | 670–672 | Test-Helfer `fn store(entries)` wortgleich in dashboard.rs und overlay_cards/model.rs | 95 | korrigiert
155 | unused-export | 607–609 | `Dashboard::dragging_now` ist ungenutztes pub-API (symbol-refs 0) | 95 | bestätigt
156 | unused-export | 233 | Überweite `pub`-Sichtbarkeit / toter Getter in den drei Dateien (Sammel-Finding) | 90 | korrigiert
157 | unused-export | 140 | `pub` auf crate-interne Entry-Funktionen, Methoden und Input-Typen | 85 | korrigiert
158 | unused-export | 233 | Zu weite pub-Sichtbarkeit für Items ohne Aufrufer außerhalb der Datei (Sammelfinding, um `show_toast` erweitert) | 80 | korrigiert
159 | unused-export | 140 | Überflüssig weites `pub` an drei Stellen ohne externe Aufrufer | 85 | neu
160 | unused-export | 140 | `pub` auf Items, die nur die eigene Datei (oder ein Nachbar-Modul) nutzt | 75 | korrigiert
