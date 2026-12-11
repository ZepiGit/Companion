# Ticket A-coret-01

## Owned paths
- `crates/companion-core/tests/assets_url.rs`
- `crates/companion-core/tests/build.rs`
- `crates/companion-core/tests/builds_model.rs`
- `crates/companion-core/tests/catalog_loads.rs`
- `crates/companion-core/tests/champs_model.rs`
- `crates/companion-core/tests/champs_model_rules.rs`
- `crates/companion-core/tests/common/mod.rs`
- `crates/companion-core/tests/context.rs`
- `crates/companion-core/tests/draft.rs`
- `crates/companion-core/tests/draft_board.rs`
- `crates/companion-core/tests/golden/overlay_cards.json`
- `crates/companion-core/tests/i18n.rs`
- `crates/companion-core/tests/item_status.rs`
- `crates/companion-core/tests/items.rs`
- `crates/companion-core/tests/live_board.rs`
- `crates/companion-core/tests/loadscreen.rs`
- `crates/companion-core/tests/meta_chain.rs`
- `crates/companion-core/tests/minimap.rs`
- `crates/companion-core/tests/overlay_a.rs`
- `crates/companion-core/tests/overlay_app_locale.rs`
- `crates/companion-core/tests/overlay_b.rs`
- `crates/companion-core/tests/overlay_callouts.rs`
- `crates/companion-core/tests/overlay_cards.rs`
- `crates/companion-core/tests/overlay_item_diff_view.rs`
- `crates/companion-core/tests/overlay_jungle_route_controller.rs`
- `crates/companion-core/tests/overlay_jungler_page.rs`
- `crates/companion-core/tests/overlay_next_buy.rs`
- `crates/companion-core/tests/overlay_skills.rs`
- `crates/companion-core/tests/overlay_timeline.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-coret-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-coret-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (111 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/tests/assets_url.rs` (3)

1 | dead-code | 155 | ability_icon_url (ID-Pfad) hat keinen Produktaufrufer | 80 | korrigiert
2 | duplication | 72–85 | Champion-Zeilen-Builder im assets_url-Test ist doppelt | 90 | bestätigt
3 | duplication | 101–117, 64–76 | `champ_row` dupliziert den `ChampionAsset`-Aufbau aus `assets_of` innerhalb derselben Datei | 80 | neu

### `crates/companion-core/tests/build.rs` (4)

4 | dead-code | 268–286 | BuildStore wird nur von einem Test genutzt | 85 | korrigiert
5 | dead-code | 266–286 | `BuildStore` ist produktiv tot — sein einziger Nutzer ist `build_store_keeps_bytes` | 95 | bestätigt
6 | docs | 5 | Kommentare verweisen auf fehlende ui/- und tools/oracle-Pfade | 85 | korrigiert
7 | test-redundancy | 288–332 | `named_types_serialize_like_js` überlappt fast vollständig mit den Goldens zu `nextTargets`/`componentGoldRows` — einzigartig bleiben nur Schlüsselreihenfolge und Ganzzahl-Druck | 65 | korrigiert

### `crates/companion-core/tests/builds_model.rs` (1)

8 | duplication | 28–38 | Fixture-Aufbau für `items-16.18.1.json` wird in mehreren Test-Binaries lokal nachgebaut statt in `common` (umfangreicher korrigiert) | 55 | korrigiert

### `crates/companion-core/tests/catalog_loads.rs` (2)

9 | duplication | 40–46 | Wiederholtes Waiting-Destructure-Boilerplate in catalog_loads (jscpd-Klon) | 80 | korrigiert
10 | duplication | 165–176 | Identischer Setup-Block in zwei catalog_loads-Tests | 75 | bestätigt

### `crates/companion-core/tests/champs_model.rs` (5)

11 | docs | 2–3 | Veraltete Provenienz-Verweise auf fehlendes `tools/oracle` und einen falschen `StaticData::open_meta`-Verweis | 88 | korrigiert
12 | duplication | 66–71 | Identische Test-Helfer (`lang_of`, ManifestNews-Bau) in mehreren Golden-Binaries dupliziert — nach `tests/common` ziehen | 75 | korrigiert
13 | duplication | 86–93 | `js_id` dupliziert `js_number` (JS-Number-Koerzierung) | 55 | bestätigt
14 | test-redundancy | 1081–1085 | Konstanten-Pin-Test für `TIER_COLLAPSED_ROWS` ist durch Verhaltens- und Golden-Tests abgedeckt | 90 | korrigiert
15 | test-redundancy | 1081–1085 | Konstanten-Test `TIER_COLLAPSED_ROWS == 20` ohne eigene Absicherung | 80 | bestätigt

### `crates/companion-core/tests/champs_model_rules.rs` (10)

16 | docs | 1–4 | Dateikopf von champs_model_rules.rs beschreibt gelöschte Quelle und falsche Abdeckung | 90 | bestätigt
17 | duplication | 1003–1010 | `replace_tokens`-Test spiegelt einen zweiten, identischen Implementierungs-Zwilling | 70 | korrigiert
18 | test-redundancy | 325–954 | TierListState-/MayhemHub-Handtests bilden die `chain-*`-Goldens und die App-Unit-Tests nach | 60 | korrigiert
19 | test-redundancy | 1012–1229 | Augment-Source-Tests duplizieren die `source-*`-Goldens vollständig | 85 | bestätigt
20 | test-redundancy | 371–820 | TierListState-Szenariotests wiederholen Golden-chain-tier-Fälle | 55 | korrigiert
21 | test-redundancy | 1035–1229 | Node-Case-Zwillinge duplizieren Golden-source-Fälle, plus interne Überschneidung | 70 | bestätigt
22 | test-redundancy | 337–368 | Hub- und Fenster-Szenariotests wiederholen Golden-Fälle | 50 | korrigiert
23 | test-redundancy | 115–136 | Rangtabellen-Sortierung im Toy-Roster wiederholt Golden-collation-Fälle | 30 | neu
24 | test-redundancy | 985–1002 | `the_deep_dive_never_invents_a_statistic` wird durch die `dive-*`-Goldens abgedeckt | 65 | neu
25 | test-redundancy | 985–1002 | deep_dive_never_invents_a_statistic wiederholt Golden-dive-Fälle | 40 | neu

### `crates/companion-core/tests/common/mod.rs` (4)

26 | docs | 4–5 | Doku im Modulkopf von common und champs_model_rules stimmt nicht | 90 | bestätigt
27 | duplication | 48–100 | assert_json_close identisch in companion-ipc kopiert, catch_unwind-Klon in profile_pool | 90 | bestätigt
28 | duplication | 50–84 | `assert_json_close` ist ein 35-zeiliger Klon in zwei Test-Common-Modulen | 80 | korrigiert
29 | duplication | 88–101 | `assert_case`-Panic-Auszug in profile_pool.rs dupliziert common/mod.rs:90-96 | 65 | neu

### `crates/companion-core/tests/context.rs` (4)

30 | docs | 14–15 | Ticket- und Build-Nummern in Test-Kommentaren (CLAUDE-Verstoß) | 80 | korrigiert
31 | docs | 14–18 | Kommentare verweisen auf entfernte Quellen und enthalten Ticket-/Commit-Nummern | 90 | bestätigt
32 | test-redundancy | 62–79 | `frontend_backend_share_mode_cases` dupliziert die Golden-Fälle fixture-01…26 | 95 | korrigiert
33 | test-redundancy | 62–79 | Modus-Vertragstest ist vollständig im Golden enthalten | 85 | korrigiert

### `crates/companion-core/tests/draft.rs` (4)

34 | duplication | 122–159 | Draft-Meta-Tests laden das Golden je separat — in den Replay-Lauf falten | 75 | korrigiert
35 | test-obsolete | 121–158 | Golden-Metatests ohne Produktbezug (Vollständigkeit je JS-Testgruppe, ID-Eindeutigkeit) | 35 | korrigiert
36 | test-redundancy | 160–174 | Präfix-Test für Schlüssel ist durch exakte Golden-Werte abgedeckt | 70 | korrigiert
37 | test-redundancy | 162–174 | `advice_results_are_keys_not_sentences` ist vom Draft-Golden strikt subsumiert | 85 | korrigiert

### `crates/companion-core/tests/draft_board.rs` (6)

38 | duplication | 433, 457, 502, 526, 624, 651, 694, 733,… | 13-fach wiederholtes Hidden-Block-Muster in der DOM-Rekonstruktion | 90 | korrigiert
39 | duplication | 62–103 | Vergleichs- und Zeilenhelfer in zwei Testcrates nahezu identisch kopiert | 40 | korrigiert
40 | quality | 1231 | Fallzahl-Schwelle ist veraltet (≥45 statt 54 Fälle) und doppelt gepflegt | 90 | bestätigt
41 | quality | 1231 | Mindestzahl der Golden-Fälle zu schwach | 90 | bestätigt
42 | test-redundancy | 20–1121, 1125–1171 | DOM-Rekonstruktion im Core-Test ist durch den App-SSR-Test abgedeckt; nur die Side-Effect-Assertions sind einzigartig | 80 | korrigiert
43 | test-redundancy | 20–1120 | Golden-DOM-Prüfung wird in Core-Test per Handnachbau doppelt gemacht | 70 | bestätigt

### `crates/companion-core/tests/golden/overlay_cards.json` (1)

44 | test-obsolete | 15924–15955 | Verwaister Golden-Fall `monitor/failed-push-retries` wird nirgends replayt | 95 | korrigiert

### `crates/companion-core/tests/i18n.rs` (1)

45 | test-redundancy | 89–112 | `embedded_catalog_matches_the_recorded_dict_size` vergleicht denselben Wert doppelt — Test ganz entfernbar | 85 | korrigiert

### `crates/companion-core/tests/item_status.rs` (5)

46 | dead-code | 396–399 | `ItemLoads::is_running()` ist nur Test-Accessor, die drei Aufrufe sind ersetzbar | 70 | korrigiert
47 | dead-code | 1 | `ItemLoads::has_table()` hat repo-weit keinen einzigen Aufrufer | 90 | neu
48 | docs | 1–2 | Provenienz-Verweise auf nicht vorhandene JS-Quellen und Oracle-Skripte | 90 | bestätigt
49 | duplication | 17–34 | `news()`-Helfer und Konstanten in item_status.rs und catalog_loads.rs dupliziert | 40 | korrigiert
50 | duplication | 17–34 | `ManifestNews`-Helfer in `item_status.rs` duplizieren `catalog_loads.rs` (und einen weiteren in `champs_model.rs`) | 50 | korrigiert

### `crates/companion-core/tests/items.rs` (6)

51 | architecture | 256 | `Reason::ALL` steht als pub-Produktcode nur für den Golden-Vollständigkeitstest bereit | 65 | korrigiert
52 | quality | 212 | Ticket-Nummern in Testkommentaren entgegen CLAUDE.md-Konvention | 85 | bestätigt
53 | test-redundancy | 305–320, 322–329 | Zwei Unit-Tests wiederholen Golden-Fälle von itemAvailability | 75 | korrigiert
54 | test-redundancy | 305–320, 322–328 | Zwei handgeschriebene Availability-Tests duplizieren Golden-Fälle exakt | 90 | bestätigt
55 | test-redundancy | 399–409 | `purpose_parses_exactly_the_three_names` prüft fast nur, was das Golden schon trägt | 70 | korrigiert
56 | test-redundancy | 391–397 | Round-Trip-Assertion vergleicht einen bereits round-getrippten Wert mit sich selbst | 55 | korrigiert

### `crates/companion-core/tests/live_board.rs` (1)

57 | architecture | 15–16 | Golden-Harness `live_board::script` (756 Zeilen) liegt ungegated im Produktcode | 60 | korrigiert

### `crates/companion-core/tests/loadscreen.rs` (1)

58 | duplication | 155–168 | `loadscreen_reproduces_the_js_golden` dupliziert `common::check` statt es zu nutzen | 90 | korrigiert

### `crates/companion-core/tests/meta_chain.rs` (4)

59 | docs | 1 | Provenienz-Verweise auf gelöschtes ui/shared.js | 70 | korrigiert
60 | test-redundancy | 129–142 | Vier Kern-Tests werden von Obermengen-Tests in derselben Datei subsumiert | 70 | korrigiert
61 | test-redundancy | 32–36 | Konstanten-Pin FAILURE_LOCK_MS == 60_000 ist durch den Golden-Fall abgedeckt | 80 | korrigiert
62 | test-redundancy | 32–36 | Tautologischer Konstanten-Test für `FAILURE_LOCK_MS` | 60 | bestätigt

### `crates/companion-core/tests/minimap.rs` (7)

63 | dead-code | 298–340 | `project_world` (und Welt-Typen) ohne Produktaufrufer, nur Test und Golden | 85 | korrigiert
64 | docs | 20 | Ticket-Nummer im Testkommentar | 90 | bestätigt
65 | duplication | 734–813 | Sechs einzeilige Varianten-Helfer lassen sich auf zwei parametrisierte Fabriken reduzieren | 60 | korrigiert
66 | duplication | 17–38 | Golden-Schleife dupliziert den vorhandenen `common::check`-Helfer statt ihn zu nutzen | 90 | korrigiert
67 | test-redundancy | 518–568 | `resolve_geometry`-Test wiederholt sieben Golden-Fälle wortgleich | 80 | korrigiert
68 | test-redundancy | 117–671 | Deutlich mehr exakt doppelte Assertions zwischen Golden und Rust-nativer Matrix als in Lauf 1 gemeldet | 75 | korrigiert
69 | test-redundancy | 344–367 | `layout_key`-Test wiederholt sieben Golden-Fälle `key-*` | 80 | korrigiert

### `crates/companion-core/tests/overlay_a.rs` (3)

70 | docs | 1–4 | Veraltete Verweise auf entferntes JS-Orakel, Ticket-Nummer und irreführende ceil-Doku | 90 | korrigiert
71 | test-redundancy | 182–196 | heal_labels_use_one_ceil weitgehend durch die Goldens abgedeckt | 60 | neu
72 | test-redundancy | 186–196 | `heal_labels_use_one_ceil` ist vollständig vom Relics-/Timers-Golden abgedeckt | 85 | korrigiert

### `crates/companion-core/tests/overlay_app_locale.rs` (2)

73 | test-redundancy | 105–110 | Locale-Fälle doppelt zwischen overlay_app_locale.rs und overlay_callouts.rs | 65 | korrigiert
74 | unused-export | 147 | CLDR_COMMIT-Längenassertion als einziger Leser der `pub const` | 65 | korrigiert

### `crates/companion-core/tests/overlay_b.rs` (3)

75 | dead-code | 24 | Golden-Dispatcher liegen in Produktmodulen und werden nur vom Test aufgerufen | 75 | korrigiert
76 | duplication | 18–72 | Vier handgeschriebene Golden-Schleifen in `overlay_b.rs` statt `common::check` | 85 | korrigiert
77 | duplication | 14–71 | Golden-Schleifen statt `common::check` (overlay_b, loadscreen) | 85 | korrigiert

### `crates/companion-core/tests/overlay_callouts.rs` (4)

78 | duplication | 18–40 | Handgerollter Golden-Loader in overlay_callouts.rs statt common::load_golden | 70 | neu
79 | test-redundancy | 176–197 | Exakter 10-s-Freshness-Edge-Test doppelt zum eingefrorenen Golden-Fall | 90 | bestätigt
80 | test-redundancy | 258–281 | Zwei reine `app_locale`-Tests doppeln das dedizierte Locale-Binary | 85 | korrigiert
81 | test-redundancy | 258–276 | app_locale-Fälle in overlay_callouts.rs wiederholen overlay_app_locale.rs | 80 | korrigiert

### `crates/companion-core/tests/overlay_cards.rs` (13)

82 | dead-code | 18 | `storage_switch` ist eine pub-Funktion, die nur der Test nutzt | 85 | bestätigt
83 | docs | 1–9 | Modulkopf und Helfer verweisen auf nicht mehr vorhandene JS-Oracle-Dateien | 85 | bestätigt
84 | duplication | 516–529 | Steuerungs-Vorbelegung und Titel-Projektion sind mehrfach kopiert | 90 | korrigiert
85 | duplication | 58–71 | Lokales `json_close` dupliziert `common::assert_json_close` mit abweichender Toleranz | 65 | neu
86 | duplication | 1332–1338 | Inline-Snapshot im Tracker-Settings-Test dupliziert `default_snapshot()` | 95 | bestätigt
87 | quality | 420–422 | Kleinkram – trivialer Helfer, doppelte Konstante, Tautologie | 70 | bestätigt
88 | quality | 444 | Durchlässige Golden-Zähl-Guards (`>= N` statt exakter Anzahl) in 14 Replay-Tests | 95 | korrigiert
89 | quality | 197–198 | Konventionsverstöße in Kommentaren und Struktur (Banner, Ticket-/Build-Nummern, verstreute `use`-Blöcke) | 85 | korrigiert
90 | test-obsolete | 964–1026 | Golden-Fall `monitor/failed-push-retries` wird von keinem Test gelesen | 75 | bestätigt
91 | test-redundancy | 1675–1701 | Test `jungle_settings_text_matches_the_extended_golden_in_every_language` ist in `the_card_texts_reproduce_the_js_golden` enthalten | 92 | bestätigt
92 | test-redundancy | 1675–1700 | `jungle_settings_text_matches_the_extended_golden_in_every_language` ist strikte Teilmenge von `the_card_texts_reproduce_the_js_golden` | 95 | bestätigt
93 | test-redundancy | 202–213 | Literale Registry-Zähler duplizieren den `counts`-Golden-Vergleich im selben Test | 70 | korrigiert
94 | test-redundancy | 209–213 | Disclosure-Assertion ist tautologisch, weil `has_details()` konstant `true` liefert | 90 | korrigiert

### `crates/companion-core/tests/overlay_item_diff_view.rs` (5)

95 | docs | 1–6 | Kopfkommentare verweisen auf entfernte UI- und Oracle-Dateien | 90 | korrigiert
96 | duplication | 24–89, 237–255 | Test-Infrastruktur für Preview-Katalog in drei Binaries dupliziert statt in `common` | 85 | korrigiert
97 | duplication | 27–34 | Fixture-, apply_edits- und Champion-Meta-Helfer in drei Golden-Tests kopiert | 90 | korrigiert
98 | duplication | 232–253 | Golden-Lauf und Benannte-Fälle-Guard in fünf Testdateien dupliziert | 85 | bestätigt
99 | test-redundancy | 318–340 | `every_text_of_the_panel_exists_in_every_language` weitgehend doppelt zum App-SSR-W2-Test | 80 | korrigiert

### `crates/companion-core/tests/overlay_jungle_route_controller.rs` (2)

100 | dead-code | 70–72 | Side::as_str nur im Test genutzt; Produktion schreibt das Wort als Literal | 60 | korrigiert
101 | test-redundancy | 75–274 | Hand geschriebene Controller-Tests großteils durch Panel-Golden-Replays gedeckt | 65 | korrigiert

### `crates/companion-core/tests/overlay_jungler_page.rs` (3)

102 | test-redundancy | 72–232 | Handgeschriebene `Page`-Controller-Tests überlagern den Jungler-Replay-Golden – mit zwei korrigierten Einzigkeits-Behauptungen | 60 | korrigiert
103 | test-redundancy | 209–232 | Glow-/Strip-Punktwerte in core durch Chromium-Samples im Overlay-Crate strenger abgedeckt | 75 | bestätigt
104 | test-redundancy | 208–219 | Glow- und Strip-Kurven-Asserts wiederholen die Chromium-Stichproben im Overlay-Crate — bis auf zwei Eckfälle | 55 | korrigiert

### `crates/companion-core/tests/overlay_next_buy.rs` (2)

105 | duplication | 30–86 | `fixture()`/`apply_edits()`/Katalog-Normalisierung in next_buy, wards_panel (und Schwester-Dateien) identisch kopiert | 85 | korrigiert
106 | duplication | 28–79 | fixture()/apply_edits()/Champion-Tabelle in next_buy und wards_panel (und item_diff_view) kopiert | 80 | korrigiert

### `crates/companion-core/tests/overlay_skills.rs` (3)

107 | docs | 1–5 | Testkommentare verweisen auf nicht vorhandene Oracle- und ui/-Quellen, plus Ticketnummer im Kommentar | 85 | bestätigt
108 | duplication | 96–118 | Golden-Harness (Divergenzschleife und Pflichtfall-Wächter) in vier Dateien kopiert | 90 | bestätigt
109 | duplication | 104–118 | Divergenz-Sammel-Loop und Required-Cases-Test viermal kopiert statt `common::check` zu erweitern | 80 | korrigiert

### `crates/companion-core/tests/overlay_timeline.rs` (2)

110 | test-redundancy | 137–219 | Timeline-Zusatztests teilweise durch Golden `live-null`, DE-Fälle und Shell-Uhr-Tests abgedeckt – `None`/`Null`-Rückfrage beantwortet | 70 | korrigiert
111 | test-redundancy | 181–192 | Zwei Timeline-Unit-Tests wiederholen Golden-Fälle (fehlende Payload, Uhrrichtung) — nur teilweise | 50 | korrigiert
