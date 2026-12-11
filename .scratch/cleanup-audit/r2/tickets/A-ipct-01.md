# Ticket A-ipct-01

## Owned paths
- `crates/companion-ipc/tests/catalog_status.rs`
- `crates/companion-ipc/tests/collection_roundtrip.rs`
- `crates/companion-ipc/tests/command_payloads.rs`
- `crates/companion-ipc/tests/common/mod.rs`
- `crates/companion-ipc/tests/draft_roundtrip.rs`
- `crates/companion-ipc/tests/fixtures/draft/champ_select_prepick.json`
- `crates/companion-ipc/tests/fixtures/draft/draft_intel_unknown.json`
- `crates/companion-ipc/tests/fixtures/history/match_detail.json`
- `crates/companion-ipc/tests/fixtures/item_db_status_backend.json`
- `crates/companion-ipc/tests/fixtures/mayhem_tiers.json`
- `crates/companion-ipc/tests/fixtures/mayhem_tiers_partial.json`
- `crates/companion-ipc/tests/fixtures/probuilds_preview.json`
- `crates/companion-ipc/tests/fixtures/recommendations_aram.json`
- `crates/companion-ipc/tests/fixtures/recommendations_arena.json`
- `crates/companion-ipc/tests/fixtures/recommendations_rift_older_patch.json`
- `crates/companion-ipc/tests/fixtures/static_meta_backend.json`
- `crates/companion-ipc/tests/fixtures/synergies_deeplol.json`
- `crates/companion-ipc/tests/fixtures/synergies_opgg.json`
- `crates/companion-ipc/tests/history_roundtrip.rs`
- `crates/companion-ipc/tests/names.rs`
- `crates/companion-ipc/tests/pipe_windows.rs`
- `crates/companion-ipc/tests/probuilds.rs`
- `crates/companion-ipc/tests/profile_roundtrip.rs`
- `crates/companion-ipc/tests/protocol.rs`
- `crates/companion-ipc/tests/recommendations.rs`
- `crates/companion-ipc/tests/roundtrip.rs`
- `crates/companion-ipc/tests/trends.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-ipct-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-ipct-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (69 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-ipc/tests/catalog_status.rs` (1)

1 | test-redundancy | 200–242 | Zwei `catalog_status.rs`-Tests lesen Fixtures erneut für je 1–3 Zusatz-Assertions | 75 | korrigiert

### `crates/companion-ipc/tests/collection_roundtrip.rs` (2)

2 | duplication | 25–61 | `fixture()`/`roundtrip()`-Helfer in fast jeder IPC-Testdatei kopiert | 90 | korrigiert
3 | duplication | 33–46 | Golden-Fall-Lookup doppelt in `collection_roundtrip.rs` | 80 | korrigiert

### `crates/companion-ipc/tests/command_payloads.rs` (1)

4 | duplication | 35–53 | Identische `roundtrip`- und `fixture`-Helfer in fünf Testdateien | 85 | korrigiert

### `crates/companion-ipc/tests/common/mod.rs` (2)

5 | duplication | 49–83 | `assert_json_close` in `companion-core`- und `companion-ipc`-Test-`common` dupliziert | 45 | neu
6 | duplication | 49–83 | `assert_json_close` ist zwischen Crates kopiert | 55 | bestätigt

### `crates/companion-ipc/tests/draft_roundtrip.rs` (1)

7 | test-redundancy | 87–103 | Preview-Champ-Select-Roundtrip doppelt zu `roundtrip.rs` | 90 | bestätigt

### `crates/companion-ipc/tests/fixtures/draft/champ_select_prepick.json` (2)

8 | quality | 3 | Einzigartiger Pre-Lock-Zustand der Fixture ist nicht gezielt gepinnt | 85 | korrigiert
9 | quality | 1–226 | Pre-Lock-Zustand nur per Roundtrip, ohne Feld-Assertions abgesichert | 90 | korrigiert

### `crates/companion-ipc/tests/fixtures/draft/draft_intel_unknown.json` (1)

10 | duplication | 1–29 | `draft_intel_unknown.json` als Inline-JSON im Test abbildbar | 50 | korrigiert

### `crates/companion-ipc/tests/fixtures/history/match_detail.json` (1)

11 | test-redundancy | 30–354 | Wiederholte, semantisch unassertete Runes-Blöcke in `match_detail.json`, `history_rows_db.json` und (von Lauf 1 übersehen) `history_rows_live.json` kürzen | 85 | korrigiert

### `crates/companion-ipc/tests/fixtures/item_db_status_backend.json` (2)

12 | duplication | 1–3139 | items-Payload ist Duplikat der Core-Fixture item-db-preview – Envelope zur Laufzeit ableiten statt 3139 Zeilen zu speichern | 75 | neu
13 | test-redundancy | 1–3139 | Vollständiger 76-Item-Katalog als IPC-Fixture entbehrlich – Envelope mit 1–2 Items genügt | 80 | korrigiert

### `crates/companion-ipc/tests/fixtures/mayhem_tiers.json` (2)

14 | duplication | 1–157 | `mayhem_tiers.json` enthält den ARAM-Pool wortgleich als Arena-Pool (plus doppelte Metadaten) | 70 | korrigiert
15 | quality | 1 | Vier Fixture-Familien haben keinen Producer-Pin — Drift zwischen Backend-Ausgabe und IPC-Orakel bleibt unentdeckt | 80 | korrigiert

### `crates/companion-ipc/tests/fixtures/mayhem_tiers_partial.json` (1)

16 | duplication | 1–90 | `mayhem_tiers_partial.json` ist eine fast vollständige Kopie von `mayhem_tiers.json` | 85 | bestätigt

### `crates/companion-ipc/tests/fixtures/probuilds_preview.json` (1)

17 | quality | 1–20 | `probuilds_preview.json` dupliziert den Preview-Mock, ohne mit ihm synchron zu sein | 70 | bestätigt

### `crates/companion-ipc/tests/fixtures/recommendations_aram.json` (2)

18 | duplication | 195–392 | `recommendations_aram.json` bettet einen kompletten, separat getesteten Trends-Baum und neun gleichförmige Provenance-Einträge ein | 65 | korrigiert
19 | test-redundancy | 1–605 | `recommendations_aram.json` hat keinen feldspezifischen Assert — ARAM-Eigenheiten sind nur Schleifenfutter | 85 | neu

### `crates/companion-ipc/tests/fixtures/recommendations_arena.json` (2)

20 | duplication | 134–152 | Arena-Fixture dupliziert ~95 Zeilen bereits anderweitig abgedeckten Envelope/Provenance mit | 40 | korrigiert
21 | quality | 180–261 | Provenance-Blöcke im Arena-Fixture sind weitgehend identisch | 20 | korrigiert

### `crates/companion-ipc/tests/fixtures/recommendations_rift_older_patch.json` (2)

22 | test-redundancy | 1–331 | `recommendations_rift_older_patch.json` ist eine 331-Zeilen-Kopie von `recommendations_rift.json` mit nur zwei Abweichungen | 90 | korrigiert
23 | test-redundancy | 1–331 | recommendations_rift_older_patch.json ist bis auf 2 Stellen eine Kopie der Rift-Fixture und nur im Roundtrip-Array geprüft | 75 | korrigiert

### `crates/companion-ipc/tests/fixtures/static_meta_backend.json` (1)

24 | duplication | 1–1016 | `static_meta_backend.json` wird an sieben Stellen mit vier Lade-Idiomen gelesen — Konsolidierung nur ipc-intern sinnvoll | 70 | korrigiert

### `crates/companion-ipc/tests/fixtures/synergies_deeplol.json` (3)

25 | quality | 1–21 | Vier Fixtures (`synergies_*.json`, `tier_list_*.json`) haben keinen Producer-Pin — anders als die beiden `static_meta_*`-Fixtures können sie vom Backend wegdriften, ohne dass ein… | 65 | bestätigt
26 | quality | 1–21 | `synergies_deeplol.json` ist eine vom Fallback-Pfad nicht erzeugbare Form (leere `matchups` + `fallbackSource`) | 75 | korrigiert
27 | test-obsolete | 2–5 | `synergies_deeplol.json` beschreibt eine Antwort, die `fetch_synergies` so nicht ausliefert — und die einzige „Denkmarke" der Datei wird nie assertiert | 85 | korrigiert

### `crates/companion-ipc/tests/fixtures/synergies_opgg.json` (1)

28 | quality | 1–78 | `synergies_opgg.json` hat ebenfalls keinen lebenden Produzenten-Pin (Writer entfernt, Handabbild) | 55 | neu

### `crates/companion-ipc/tests/history_roundtrip.rs` (4)

29 | docs | 9–10 | Veraltete Herkunftsverweise auf nicht mehr vorhandene `tools/oracle/`, `ui/main.js` — plus überholte Fallzahl in `pipe_windows.rs` | 90 | korrigiert
30 | duplication | 30–37 | Gleiche `fixture()`-/`roundtrip()`-Helfer (und `repo_root()`) in 12 Testdateien kopiert | 75 | korrigiert
31 | duplication | 39–49 | Golden-Fall-Lader `preview(id)` — vier Kopien, nicht drei | 75 | korrigiert
32 | test-redundancy | 281–292 | `no_argument_carries_the_riot_key` ist durch exakte Args-Vergleiche subsumiert | 85 | korrigiert

### `crates/companion-ipc/tests/names.rs` (4)

33 | duplication | 12–16 | Doppelte Test-Helfer (`repo_root`, `fixture`, `roundtrip`) statt `common` — im Scope kleiner als in Lauf 1 dargestellt | 85 | korrigiert
34 | quality | 3–6 | Ticket-/Laufnummern in Test-Kommentaren verstoßen gegen die Kommentar-Konvention | 85 | korrigiert
35 | test-obsolete | 78–82 | Tautologischer Zähltest `name_counts_match_the_contract_headings` | 85 | bestätigt
36 | test-redundancy | 78–82 | `name_counts_match_the_contract_headings` ist weitgehend tautologisch — aber nicht vollständig | 80 | korrigiert

### `crates/companion-ipc/tests/pipe_windows.rs` (3)

37 | duplication | 56–70 | `FixedEvents`-Stream-Stub in `pipe_windows.rs` identisch zu `protocol.rs` | 75 | bestätigt
38 | test-redundancy | 237–247 | Codec-Test in `pipe_windows.rs` prüft die Pipe gar nicht und ist schwächer als `protocol.rs` | 90 | korrigiert
39 | test-redundancy | 237–247 | Codec-Test der Pipe prüft nur Protokoll-Encoding, das `protocol.rs` schon exakt (byte-genau) prüft | 90 | korrigiert

### `crates/companion-ipc/tests/probuilds.rs` (2)

40 | test-redundancy | 48–63 | `the_typed_fields_carry_the_values` ist weitgehend durch den Roundtrip-Test impliziert | 55 | korrigiert
41 | test-redundancy | 80–83 | Trailing-Block in `explicit_nulls_stay_where_the_backend_put_them` ist durch den Roundtrip-Test abgedeckt | 65 | bestätigt

### `crates/companion-ipc/tests/profile_roundtrip.rs` (7)

42 | docs | 3–4 | Doc-Kommentar und Fehlermeldung verweisen auf entfernten Oracle-Generator | 95 | bestätigt
43 | duplication | 40–53 | `roundtrip`-Testhelfer siebenfach dupliziert (jscpd-Paare) | 80 | neu
44 | duplication | 26–51 | `roundtrip`- und Fixture-Helfer sind in jeder Oracle-Datei kopiert statt in `common` | 85 | korrigiert
45 | duplication | 40–53 | `fixture()`-/`roundtrip()`-Helfer pro Testdatei statt im geteilten `common`-Modul (jscpd-Klone) | 50 | neu
46 | test-redundancy | 184–191 | `a_disconnected_client_answers_null` prüft nur Serde-Verhalten, kein Produktverhalten | 50 | korrigiert
47 | test-redundancy | 72–76 | Gleicher Golden-Fall `profile-stats` wird in zwei Dateien roundgetript (Pool-Länge doppelt) | 55 | korrigiert
48 | test-redundancy | 105–108 | Trailing-Block in `a_teammate_with_unknown_results_keeps_its_explicit_null` ist durch `roundtrip()` abgedeckt | 65 | neu

### `crates/companion-ipc/tests/protocol.rs` (8)

49 | docs | 1 | Ticket-Nummern in Kommentaren verstoßen gegen die CLAUDE.md-Konvention | 80 | bestätigt
50 | duplication | 56–70 | Duplizierte `VecDeque`-Stream-Helfer in `protocol.rs` und `pipe_windows.rs` | 75 | korrigiert
51 | duplication | 35–52 | Doppelte Zeilenleser (`read_line`/`read_line_from`) und doppelte Event-Closure | 70 | korrigiert
52 | duplication | 821–828 | Inline-duplizierte Host-`Hello`-Konstruktionen statt vorhandenem `host_hello()` | 90 | neu
53 | quality | 648–684 | `invoke_gives_up_after_five_seconds` wartet 5 s Echtzeit statt pausierter Tokio-Zeit | 80 | korrigiert
54 | test-redundancy | 270–326, 332–396, 441–508, 398–431 | Drei Fenster-Tests zu einem verschmelzen, doppelten `read_line_from` und `FixedWindows` streichen | 85 | korrigiert
55 | test-redundancy | 264–326 | `mirrored_windows_arrive_as_window_messages` prüft nichts, was `the_client_yields_windows_and_stays_alive` nicht schon prüft — Doc-Behauptung falsch | 50 | korrigiert
56 | test-redundancy | 648–684 | `invoke_gives_up_after_five_seconds` auf pausierte Uhr umstellen statt 5 s Echtzeit | 85 | bestätigt

### `crates/companion-ipc/tests/recommendations.rs` (4)

57 | duplication | 34–50 | `roundtrip()`-Helfer und `fixture()`-Lader in jeder IPC-Testdatei neu definiert statt in `common` | 90 | korrigiert
58 | duplication | 34–48 | Test-Helfer `fixture`/`roundtrip` in drei Dateien kopiert | 85 | korrigiert
59 | duplication | 145–165 | Preview-Antwort als JSON-Literal in zwei Dateien kopiert | 35 | korrigiert
60 | test-obsolete | 150–165 | `the_preview_answer_loads` pinnt eine handkopierte, vom echten Preview-Mock abweichende JSON-Form | 82 | bestätigt

### `crates/companion-ipc/tests/roundtrip.rs` (5)

61 | docs | 62–63, 116–125 | Veraltete Zahl und falscher Doc-Kommentar in roundtrip.rs | 95 | korrigiert
62 | quality | 62–84 | Veraltete Zeilennummern und Zählung („Five of the nine typed events“) in `roundtrip.rs` | 95 | korrigiert
63 | quality | 48–49, 117–127 | Kommentare in `roundtrip.rs` behaupten Szenarien mit `live: null` — tatsächlich `{"inGame": false}` | 96 | korrigiert
64 | quality | 34–59 | `scenario_events_with_typed_payloads_roundtrip` schluckt sieben Events still über `_ => {}` | 90 | korrigiert
65 | test-redundancy | 113 | Ein Roundtrip wird im Idle-/In-Game-Test doppelt geprüft | 85 | korrigiert

### `crates/companion-ipc/tests/trends.rs` (4)

66 | duplication | 25–39 | `fixture()`- und `roundtrip()`-Helfer in zwölf Testdateien dupliziert | 85 | korrigiert
67 | duplication | 25–41 | `fixture()`/`roundtrip()`-Helfer sind lokale Kopien statt zentraler `common`-Helfer | 90 | korrigiert
68 | quality | 17–18 | `#[allow(dead_code)]` auf `mod common` verdeckt ungenutzte Helfer in trends.rs | 60 | korrigiert
69 | test-redundancy | 119–125 | `a_null_member_is_not_a_missing_member` — `population`-Teil ist bereits doppelt abgesichert | 70 | korrigiert
