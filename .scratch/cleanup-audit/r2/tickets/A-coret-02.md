# Ticket A-coret-02

## Owned paths
- `crates/companion-core/tests/overlay_wards_panel.rs`
- `crates/companion-core/tests/pet.rs`
- `crates/companion-core/tests/prefs.rs`
- `crates/companion-core/tests/profile.rs`
- `crates/companion-core/tests/profile_collection.rs`
- `crates/companion-core/tests/profile_history.rs`
- `crates/companion-core/tests/profile_overview.rs`
- `crates/companion-core/tests/profile_pool.rs`
- `crates/companion-core/tests/rec_model.rs`
- `crates/companion-core/tests/relative_time.rs`
- `crates/companion-core/tests/sequence.rs`
- `crates/companion-core/tests/settings_model.rs`
- `crates/companion-core/tests/shell.rs`
- `crates/companion-core/tests/trends_view.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-coret-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-coret-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (80 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/tests/overlay_wards_panel.rs` (4)

1 | test-redundancy | 407–584 | Ward-Store-Handtests decken sich großteils mit dem `overlay_wards`-Golden und den Shell-Tests | 70 | korrigiert
2 | test-redundancy | 255–340 | Patch-Prioritäts-Tests (Ward-Icon/Portrait) doppeln Shell- und Golden-Fälle – Leerstring-Fall entwertet | 55 | korrigiert
3 | test-redundancy | 254–338 | Ward-Portrait-/Icon-Unit-Tests (patch-Reihenfolge) sind weitgehend durch die patches-differ-*/items-failed-*-Goldens abgedeckt | 65 | neu
4 | test-redundancy | 518–527 | Zero-Count-Fall für Supportitems ist doppelt zu exactly_the_eight_support_items_exclude_a_player | 90 | bestätigt

### `crates/companion-core/tests/pet.rs` (4)

5 | docs | 1–2 | Veraltete Verweise auf entfernte Dateien und Tests in Kommentaren (inkl. übersehener Stellen) | 90 | korrigiert
6 | duplication | 263–274 | Lokales `cell_of` in pet.rs dupliziert `pet::cell_of` | 90 | neu
7 | duplication | 263–272 | Testlokale `cell_of`-Kopie dupliziert die Produktionsfunktion | 95 | korrigiert
8 | test-redundancy | 189–233 | 64er-Schalter-Schleife prüft eine weitgehend typseitig erzwungene Invariante | 75 | korrigiert

### `crates/companion-core/tests/prefs.rs` (5)

9 | dead-code | 445 | `BuildHotkeys::sanitized_for_write` nur durch Test genutzt — und mit `normalized()` funktional identisch | 85 | korrigiert
10 | duplication | 419–438 | Zwei `hold_config_for` mit abweichender itemdiff-Regel — Divergenz ist latent, nicht sichtbar | 70 | korrigiert
11 | test-redundancy | 240–250 | `retired_renderer_values_load_unchanged_from_old_snapshots` kann mit dem `entries`-Test konsolidiert werden | 55 | korrigiert
12 | test-redundancy | 252–276 | Test `desktop_shell_switches_are_off_until_written` mit veraltetem Kommentar und doppelter Prüfung | 80 | korrigiert
13 | unused-export | 266 | `PrefStore::set_bool` wird nur von Tests benutzt; das Produkt schreibt per `store_set` | 90 | korrigiert

### `crates/companion-core/tests/profile.rs` (14)

14 | quality | 1177 | Vakuöse Assertion am Ende von `trends_context_validation_matches_the_js` | 95 | bestätigt
15 | test-obsolete | 835–868 | `pool_matches_filter_queues_and_modes` testet eine `pub fn` ohne jeden Produktionsaufrufer | 85 | bestätigt
16 | test-redundancy | 730–788 | `perf_window_splits_lines_at_missing_values` ist transitiv durch das Perf-Golden in `profile_history.rs` abgedeckt | 70 | bestätigt
17 | test-redundancy | 1069–1106, 1110–1178 | `trends_helpers_match_the_js_contract` und `trends_context_validation_matches_the_js` weitgehend durch das Trends-Golden gedeckt; eine Assertion ist tautologisch | 60 | korrigiert
18 | test-redundancy | 791–833 | `teammates_filter_sort_and_dedupe` dupliziert die Schwester-Tests in `profile_overview.rs` mit identischen Eingaben über denselben Codepfad | 75 | bestätigt
19 | test-redundancy | 789–831 | Teammate-Test dupliziert `profile_overview.rs` (Schwester-Shard TEST-core-b) | 85 | bestätigt
20 | test-redundancy | 951–981 | `badges_stay_within_two_and_respect_the_mode` ist eine Teilmenge des eigenen Golden-Replays | 90 | bestätigt
21 | test-redundancy | 1023–1046, 1052–1066 | Accept-Teil von `overlay_control_rejects_malformed_state` und `overlay_control_snapshot_never_rolls_back` sind Golden-Fälle in anderer Form | 80 | bestätigt
22 | test-redundancy | 703–726 | Skalar-Test fast vollständig durch Golden gedeckt – einzige Lücke ist `INFINITY` bei `profile_number` | 85 | korrigiert
23 | test-redundancy | 1049–1065 | `overlay_control_snapshot_never_rolls_back` – Hydrate-Zweig durch Golden `event-beats-snapshot` gedeckt | 80 | korrigiert
24 | test-redundancy | 702–726 | `profile_scalars_measure_zero_and_reject_unknown` wiederholt die Golden-Skalarfälle; einzigartig bleibt nur INFINITY | 85 | korrigiert
25 | test-redundancy | 872–906 | `recap_aggregates_only_complete_observations` überlappt mit den Recap-Tests in `profile_overview.rs`; zwei Ränder sind einzigartig | 60 | bestätigt
26 | test-redundancy | 1009–1018 | Sammelfinding – Native Asserts, die Golden-Fälle wörtlich wiederholen (inkl. Ergänzung aus `trends_helpers`) | 75 | korrigiert
27 | test-redundancy | 950–980 | Badge-Test wiederholt zwei Golden-Fälle `matchBadges` wörtlich | 80 | korrigiert

### `crates/companion-core/tests/profile_collection.rs` (5)

28 | architecture | 650–670 | CSS-Token-Test liegt im Core-Crate und liest App-Assets über relative Pfade | 25 | korrigiert
29 | docs | 4–6 | Kommentare verweisen auf nicht vorhandene Generator- und UI-Pfade (`ui/`, `tools/oracle/`) | 90 | korrigiert
30 | duplication | 29–60 | Test-Helfer `case`/`assets_of`/`lang_of` in profile_collection.rs und profile_pool.rs identisch; `check`-Closure dupliziert `common::assert_case` | 90 | korrigiert
31 | duplication | 29–61 | Test-Helfer `case`/`assets_of`/`lang_of` mit `profile_pool.rs` doppelt — nach `tests/common/` ziehen | 95 | bestätigt
32 | duplication | 442–451 | Inline-`catch_unwind`-Duplikat von `common::assert_case` in der Page-Replay-Schleife | 90 | korrigiert

### `crates/companion-core/tests/profile_history.rs` (10)

33 | docs | 1–8 | Veraltete Verweise auf nicht vorhandene `ui/` und `tools/oracle/`; Doc-Kommentar auf falscher Konstante | 90 | bestätigt
34 | duplication | 435–470 | Compact↔Full-RuneBoard-Gleichheit als eigenen Test konsolidieren statt duplizieren | 70 | korrigiert
35 | quality | 856–874 | Testname passt nicht zu `fmtMinutes`; schwache Ungleichung; Golden wird von 20 (nicht 25) Tests neu geparst | 50 | korrigiert
36 | test-redundancy | 486–606 | Der handgeschriebene Real-Board-Test ist eine Teilmenge des Golden-Cases `board-real-full` | 75 | korrigiert
37 | test-redundancy | 1023–1046 | `the_queue_filter_keeps_only_the_chosen_queue_of_the_live_window` wiederholt die Golden-`fill`-Cases | 90 | korrigiert
38 | test-redundancy | 1023–1046 | Test `the_queue_filter_keeps_only_the_chosen_queue_of_the_live_window` dupliziert Golden-Fälle `fill-live-*` – Fall 440 muss entgegen Lauf 1 NICHT übertragen werden | 85 | korrigiert
39 | test-redundancy | 625–642 | `a_catalog_without_trees_draws_the_compact_board` ist ein exaktes Duplikat des Golden-Cases `board-full` | 95 | bestätigt
40 | test-redundancy | 625–641 | Test `a_catalog_without_trees_draws_the_compact_board` ist exakte Dublette des Golden-Falls `board-full` | 95 | bestätigt
41 | test-redundancy | 1235–1249 | Test `every_state_of_a_field_roundtrips` ist durch IPC-Roundtrip weitgehend gedeckt – Restfälle präzisiert | 60 | korrigiert
42 | test-redundancy | 614–618 | Assertion `answer["runeTrees"] == document` ist durch Backend-Tests transitiv exakt abgedeckt | 80 | bestätigt

### `crates/companion-core/tests/profile_overview.rs` (10)

43 | dead-code | 530–599 | Test-only pub-Funktion sidebar::recap_model, Tests prüfen nicht den Produktpfad | 85 | korrigiert
44 | duplication | 28–30 | (neu, Lauf 2): `parse`/`rows`/`teammates` – lokale Test-Helfer in profile_overview.rs duplizieren common bzw. lokale Parse-Pfade | 70 | neu
45 | test-redundancy | 332–374 | Teammate-Filtertests in profile_overview.rs wiederholen verbatim die Fixtures und Erwartungen aus tests/profile.rs | 85 | bestätigt
46 | test-redundancy | 309–324 | `seeding_leaves_the_input_series_untouched` behauptet eine Eigenschaft, die die Signatur bereits garantiert (Nahe-Tautologie) | 75 | bestätigt
47 | test-redundancy | 307–322 | seeding_leaves_the_input_series_untouched – Interne-Mutabilitäts-Assertion typsicher garantiert, Rest durch Golden abgedeckt | 85 | korrigiert
48 | test-redundancy | 333–373 | Teammate-Filtertests in profile_overview.rs weitgehend doppelt zu profile.rs | 80 | korrigiert
49 | test-redundancy | 601–611 | Integrationstest `replace_tokens_fills_every_placeholder` dupliziert den Unit-Test im Produktmodul und ist schwächer | 95 | bestätigt
50 | test-redundancy | 613–623 | `spark_shapes_carry_the_view_box_geometry` ist eine schwächere Teilmenge der eingefrorenen Golden-Fälle | 90 | bestätigt
51 | test-redundancy | 613–623 | spark_shapes_carry_the_view_box_geometry ist im Golden-Fall spark-two-points enthalten | 85 | bestätigt
52 | test-redundancy | 602–611 | replace_tokens_fills_every_placeholder ist Teilmenge eines Unit-Tests | 90 | bestätigt

### `crates/companion-core/tests/profile_pool.rs` (6)

53 | duplication | 20–56 | Identische Test-Helfer in profile_pool.rs und profile_collection.rs; PoolEnv- und Panic-Block dupliziert | 70 | korrigiert
54 | duplication | 22–54 | `case`/`assets_of`/`lang_of` identisch in profile_pool.rs und profile_collection.rs dupliziert | 95 | bestätigt
55 | duplication | 30–56 | Test-Helfer `assets_of` identisch doppelt, `lang_of` nur im Pool/Collection-Paar identisch | 85 | korrigiert
56 | duplication | 161–180, 337–345 | PoolEnv-Aufbau in profile_pool.rs dupliziert sich selbst (zweimal wortgleich) | 85 | korrigiert
57 | quality | 252–292 | Toggle-Test vergleicht Rust nie mit dem Golden-Panel; Golden-Fall toggle-closes verwaist | 80 | bestätigt
58 | test-redundancy | 252–292 | `toggling_a_row_only_changes_its_own_panel_state` vergleicht weitgehend das Golden-File mit sich selbst (Tautologie-Teilstück) | 80 | korrigiert

### `crates/companion-core/tests/rec_model.rs` (8)

59 | dead-code | 699–700 | `uiLang_v1`-Schreibung im Harness ohne Leser | 90 | bestätigt
60 | docs | 1–6 | Kopfkommentar verweist auf nicht mehr existierende Oracle-/JS-Dateien | 95 | korrigiert
61 | docs | 1–7 | Herkunftsangabe nennt nicht vorhandene Pfade; Verweis in der Doku ist verrutscht | 90 | korrigiert
62 | duplication | 696–702 | Sammelfinding – wiederholte Muster im Harness | 85 | korrigiert
63 | duplication | 184–188 | `Page::with_inputs` dupliziert die Auswahl der Assets | 85 | bestätigt
64 | quality | 910–933 | Live-Namensauflösung in `run_banner` reimplementiert `champ_id` (nur dieser Teil) | 75 | korrigiert
65 | quality | 1165–1208 | Golden-Harness ohne Mindestfallzahl – stiller Verlust von Fällen bleibt grün | 90 | bestätigt
66 | quality | 594 | Index-Kopplung an `ELEMENTS`/`HOSTS` für die Abschnitte „matchups“ und `dataState` | 60 | korrigiert

### `crates/companion-core/tests/relative_time.rs` (2)

67 | test-redundancy | 57–73 | `english_stays_the_string_the_format_module_pins` prüft eine Delegation, die beide Seiten bereits unabhängig gegen Goldens pinnen | 85 | bestätigt
68 | test-redundancy | 58–73 | Test english_stays_the_string_the_format_module_pins ist eine Tautologie | 90 | bestätigt

### `crates/companion-core/tests/sequence.rs` (1)

69 | test-redundancy | 9–56 | Vier Tests für den 25-Zeilen-Zähler LoadSequence überlappen sich; zwei davon sind auf einen Kernfall eindampfbar | 70 | korrigiert

### `crates/companion-core/tests/settings_model.rs` (5)

70 | test-redundancy | 308–378 | Englische Config-Status-Texte in Core-Tests doppelt zum App-Golden-Replay | 80 | korrigiert
71 | test-redundancy | 171–184 | Subtab-Namensliste in Core-Tests durch das Golden-Replay derselben Datei gepinnt | 75 | korrigiert
72 | test-redundancy | 473–494 | trap_key-Tab-Asserts wiederholen focus_trap und die JS-Tabellen-Tests | 85 | bestätigt
73 | test-redundancy | 480–487 | Tab-Asserts im `trap_key`-Test wiederholen den `focus_trap`-Test | 55 | korrigiert
74 | test-redundancy | 517 | Konstanten-Asserts in `regions_are_the_thirteen_of_the_markup` | 80 | korrigiert

### `crates/companion-core/tests/shell.rs` (1)

75 | docs | 1–6 | Quellverweise auf entfernte `ui/`- und `tools/oracle/`-Dateien sowie auf eine nicht laufende Spec | 90 | bestätigt

### `crates/companion-core/tests/trends_view.rs` (5)

76 | dead-code | 15–18 | `LINE_WIDTH` und `POINT_HOVER_RADIUS` nur im Golden-Vergleich | 75 | bestätigt
77 | duplication | 25–42 | `champs()`-Fixture dreifach identisch kopiert | 85 | bestätigt
78 | duplication | 25–44 | Identische `champs()`-Fixture in drei Test-Harnesses (jscpd-Paar) | 55 | bestätigt
79 | duplication | 365–376 | `Replay::apply` ist ein Sonderfall von `apply_all` | 85 | bestätigt
80 | duplication | 605–609 | trends_view-eigener catch_unwind-Wrapper dupliziert common::assert_case | 80 | bestätigt
