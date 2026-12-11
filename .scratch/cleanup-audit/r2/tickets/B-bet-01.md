# Ticket B-bet-01

## Owned paths
- `crates/companion-backend/tests/catalog_args.rs`
- `crates/companion-backend/tests/contract.rs`
- `crates/companion-backend/tests/fixtures/mock-command-args.json`
- `crates/companion-backend/tests/item_freshness.rs`
- `crates/companion-backend/tests/log_filter.rs`
- `crates/companion-backend/tests/paths.rs`
- `crates/companion-backend/tests/static_data.rs`
- `crates/companion-backend/tests/storage.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-bet-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-bet-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (31 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/tests/catalog_args.rs` (3)

1 | dead-code | 1–10 | `catalog_args` und `CatalogCall` haben keinen Produktaufrufer, die Overlay-Pipe läuft über `invoke` | 80 | korrigiert
2 | duplication | 128–136 | Backend-Setup `InProcBackend::headless(…)` ist in den Testdateien dupliziert, ein gemeinsamer Helfer bringt wenig | 85 | korrigiert
3 | test-redundancy | 1–153 | `catalog_args`-Tests sichern einen produktionsseitig ungenutzten Parallel-Binder ab | 85 | korrigiert

### `crates/companion-backend/tests/contract.rs` (7)

4 | docs | 19–20 | Veraltete Verweise auf die entfernte Tauri-Shell, auf einen fehlenden Generator, Ticket-Nummer und unbelegte Abdeckung | 90 | bestätigt
5 | duplication | 608–622 | Zwei fast identische Stream-Puffer-Helfer in `contract.rs` | 90 | korrigiert
6 | quality | 41–65 | Acht Einträge in `ACCEPTS_EMPTY_ARGUMENTS` werden nie geprüft | 85 | bestätigt
7 | test-obsolete | 19 | Veraltete Herkunfts- und Tauri-Verweise (eingefrorene Mock-Fixture ohne Generator, gelöschte Shell als Begründung) | 85 | korrigiert
8 | test-redundancy | 512–530 | Ordnungstest über den `invoke`-Pfad überlappt mit den Burst-Tests | 35 | bestätigt
9 | test-redundancy | 19–21 | Command-Count-Test dupliziert `companion-ipc/tests/names.rs` und begründet sich über eine gelöschte Tauri-Shell | 90 | bestätigt
10 | test-redundancy | 91–96 | Der Listentest `the_command_list_is_the_one_the_tauri_shell_registers` ist tautologisch und doppelt zu companion-ipc | 75 | neu

### `crates/companion-backend/tests/fixtures/mock-command-args.json` (1)

11 | test-obsolete | 1–415 | `mock-command-args.json` (415 Zeilen) ist eine verwaiste Fixture — ihr Generator und sein Gate existieren nicht mehr | 90 | korrigiert

### `crates/companion-backend/tests/item_freshness.rs` (3)

12 | docs | 1–17 | Herkunftskommentar in `item_freshness.rs` verweist auf das gelöschte Oracle-Werkzeug | 90 | neu
13 | test-obsolete | 619–670 | Harness-Selbsttest der Stub-Routen prüft nur das Testdouble | 60 | bestätigt
14 | test-redundancy | 619–670 | Harness-Selbsttest `the_network_of_the_oracle_is_routed_like_the_js` prüft überwiegend Codepfade, die der Golden-Test schon durchläuft | 45 | korrigiert

### `crates/companion-backend/tests/log_filter.rs` (2)

15 | test-obsolete | 49–68 | `log_filter.rs` pinnt einen Shell-Filter, den es im Produkt nicht mehr gibt — und testet zusätzlich nur noch `EnvFilter`-Bibliotheksverhalten | 90 | korrigiert
16 | test-obsolete | 49–60 | Log-Filter-Test prüft eine Shell-Default-Zeichenkette, die kein Produktcode erzeugt | 80 | korrigiert

### `crates/companion-backend/tests/paths.rs` (3)

17 | docs | 1–2 | Ticket-Nummer und veraltete tools/oracle-Verweise in Kommentaren | 90 | korrigiert
18 | duplication | 13–34 | Doppelte Test-Helfer für Temp-Pfade (und Env-Lock) | 65 | korrigiert
19 | duplication | 13–33 | Temp-/Env-Helfer dreifach kopiert (`paths.rs`, `storage.rs`, `desktop_shell.rs`) | 60 | korrigiert

### `crates/companion-backend/tests/static_data.rs` (10)

20 | dead-code | 14 | `FakeFetch.count` wird geschrieben, aber nie gelesen | 98 | bestätigt
21 | dead-code | 14 | `FakeFetch::count` ist ein nur geschriebenes Duplikat von `hits` | 90 | neu
22 | docs | 1–11 | Datei-Header beschreibt nur noch die ursprünglichen vier Fälle | 90 | korrigiert
23 | docs | 1 | Kommentare und Testnamen verweisen auf gelöschtes `ui/` und tragen Ticket-Nummern | 90 | korrigiert
24 | docs | 727–730 | Kommentar nennt den falschen Bezugspunkt für das 6-h-Fenster | 75 | neu
25 | duplication | 278 | Testhilfen für Verzeichnis, Versions-URL und Fixture-Schleife dupliziert | 80 | korrigiert
26 | duplication | 278 | Manuelle Temp-Verzeichnisse mit `remove_dir_all`-Flickenteppich statt `tempfile` | 95 | korrigiert
27 | duplication | 621–642 | Die beiden Concurrency-Tests sind strukturell ein Fall — über einen gemeinsamen Helfer zusammenführen, nicht zu einem Test verschmelzen | 70 | korrigiert
28 | duplication | 1177 | `VERSIONS_URL` existiert erst ab Zeile 1177, davor 21 URL-Literale | 95 | korrigiert
29 | test-redundancy | 309–321 | Fallback-Setup in Testfunktion dupliziert `rollout_files()`, Items-Assertion nur teilweise doppelt | 55 | korrigiert

### `crates/companion-backend/tests/storage.rs` (2)

30 | duplication | 15–26 | Temp-Pfad-Helfer in Backend-Tests vierfach kopiert | 75 | korrigiert
31 | duplication | 15–26 | Temp-Verzeichnisse selbst gebaut, obwohl `tempfile` bereits dev-dependency ist | 75 | korrigiert
