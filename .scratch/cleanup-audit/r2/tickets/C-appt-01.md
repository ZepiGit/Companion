# Ticket C-appt-01

## Owned paths
- `crates/companion-app/tests/builds_ssr.rs`
- `crates/companion-app/tests/champs_detail_ssr.rs`
- `crates/companion-app/tests/champs_events.rs`
- `crates/companion-app/tests/champs_ssr.rs`
- `crates/companion-app/tests/champs_trends_ssr.rs`
- `crates/companion-app/tests/common/dom_lines.rs`
- `crates/companion-app/tests/desktop_shell.rs`
- `crates/companion-app/tests/live_board_ssr.rs`
- `crates/companion-app/tests/live_draft_ssr.rs`
- `crates/companion-app/tests/live_match_context.rs`
- `crates/companion-app/tests/overlay_card_disclosure.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-appt-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-appt-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (125 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/tests/builds_ssr.rs` (27)

1 | dead-code | 59 | Unbenutzter Ahri-Eintrag (103) in der meta()-Fixture | 85 | bestätigt
2 | docs | 1–5 | Kommentare verweisen auf entfernte JS-UI-Dateien | 95 | korrigiert
3 | duplication | 25–65 | `item_rows()`/`meta()`/`VERSION`-Fixture in sechs Testdateien kopiert (Lauf 1: fünf) | 88 | korrigiert
4 | duplication | 83–97 | VirtualDom-/SSR-Mount-Helfer („render“) in ≥9 Testdateien kopiert, plus doppelte `ProList`-Renders in builds_ssr selbst | 80 | korrigiert
5 | duplication | 168–186 | Handgestrickte HTML-Scraping-Helfer (`element_of`/`tag_with`/`attribute`/`img_labels`) parallel zum vorhandenen Parser in common/dom_lines.rs | 70 | korrigiert
6 | duplication | 27–65 | `fixture`-, `item_rows`- und `meta`-Helfer in fünf Dateien – jetzt per Diff verifiziert | 75 | korrigiert
7 | duplication | 27–65 | `fixture()`/`item_rows()` und das `meta()`-Skelett in mehreren Test-Dateien identisch kopiert | 65 | korrigiert
8 | duplication | 586–647, 838–852, 854–858 | Nahezu identische Render-Harnesses und doppelte Zeit-Extraktion innerhalb der Datei | 85 | bestätigt
9 | duplication | 27–66 | Fixture-/Meta-Aufbau dupliziert über mehrere App-Testdateien | 70 | korrigiert
10 | duplication | 226 | Wiederholtes Schneiden auf das Öffnungstag und auf Abschnittsenden | 85 | korrigiert
11 | duplication | 1135–1139 | Schleife „Schlüssel existiert in vier Sprachen“ – nur zwei der fünf Körper sind identisch | 70 | korrigiert
12 | duplication | 136 | Dokument-Fixtures für `builds_v2` mehrfach ausgeschrieben, Aktivierung per String-Replace | 80 | korrigiert
13 | duplication | 586–618 | Zwei nahezu identische ProList-Mounts und fünf SSR-Render-Paare in einer Datei | 70 | korrigiert
14 | duplication | 169–186 | `element_of`/`tag_with` — Profil-Kopien identisch, Semantik zu `builds_ssr` jedoch verschieden | 50 | korrigiert
15 | duplication | 838–846 | Kleine interne Wiederholungen in builds_ssr.rs (Age-Extraktion, „active bauen“, No-op-replace) | 75 | korrigiert
16 | duplication | 83–99 | Render-Hülle (`VirtualDom` + `rebuild_in_place` + `render`) an vier Stellen | 60 | korrigiert
17 | duplication | 1135–1139 | Vier-Sprachen-Prüfung der Textschlüssel nur in drei Dateien wortgleich | 50 | korrigiert
18 | duplication | 701 | Altersauszug zweimal implementiert, zwei identische lokale Closures | 85 | korrigiert
19 | duplication | 840–846 | Age-Closure dupliziert `first_age` in derselben Datei | 90 | bestätigt
20 | duplication | 245–256 | Öffnungs-Tag-Slicing `&x[..x.find('>').expect("a tag")]` mehrfach inline wiederholt (neu) | 70 | neu
21 | duplication | 347–350 | Gold-Summen-Assertion viermal ausgeschrieben, einmal mit doppeltem `element_of`-Aufruf | 60 | neu
22 | duplication | 83–99 | Generisches SSR-`render()`-Harness wird in jeder Schwesterdatei neu erfunden | 50 | korrigiert
23 | quality | 439–443 | Laufzeit-`replace` in Raw-String im Such-Test ohne Nutzen | 95 | bestätigt
24 | test-redundancy | 1075–1141 | i18n-Vollständigkeitstest ist schwach (EN-Fallback maskiert Lücken) und dupliziert 5 Schlüssel | 85 | korrigiert
25 | test-redundancy | 837–851 | Alters-Anzeige pro Sprache teilweise durch `relative_time`-Golden und Playwright abgedeckt | 55 | korrigiert
26 | test-redundancy | 846–851 | Age-Sprachenfälle – Golden deckt alle fünf Sprachen, SSR-Wert ist nur die Verdrahtung | 70 | korrigiert
27 | test-redundancy | 834 | Assertion `html.contains("days ago")` durch strengen Test abgedeckt | 85 | bestätigt

### `crates/companion-app/tests/champs_detail_ssr.rs` (15)

28 | docs | 359 | Zeilenangaben in docs/APP_TESTS.md zeigen auf falsche Stellen | 95 | bestätigt
29 | docs | 20 | Ticket-Nummer im Kommentar zu OLD_IDS; Legacy-Dateiname an Z. 537 ohne Pfad | 80 | korrigiert
30 | duplication | 18, 133–177, 179–217, 219–243, 254–330 | Detail-Seed-Fixtures (`static_meta`, `recommendation`, `pro_builds`, `synergies`, `seed`) duplizieren `remount_tests.rs` | 90 | korrigiert
31 | duplication | 133, 235, 254 | Seed-Fixtures der Detail-Seite mit remount_tests.rs konsolidieren (nur static_meta, synergies und Seed-Skelett) | 70 | korrigiert
32 | duplication | 133–153 | Seed-Fixtures (static_meta, synergies, Katalog-Ladung) doppelt zu remount_tests.rs | 50 | neu
33 | duplication | 66–76 | Generische SSR-`render`-Funktion in acht Testdateien kopiert, `attr_of`/`html_escaped`/`count` doppelt | 85 | korrigiert
34 | duplication | 133–177 | Fixture-Helfer und Lade-Kette zwischen champs_detail_ssr.rs und dem Remount-Unit-Test doppelt | 60 | korrigiert
35 | duplication | 66–80, 111–124 | SSR-Helfer `render`/`count`/`attr_of`/`html_escaped` wortgleich in `champs_detail_ssr.rs` und `champs_ssr.rs` (und in weiteren SSR-Tests) | 95 | korrigiert
36 | duplication | 495–537 | i18n-Durchlauf über alle Sprachen semantisch doppelt zu `champs_ssr.rs` | 75 | korrigiert
37 | duplication | 66–123 | SSR-HTML-Helfer (render/count/attr_of/html_escaped) in tests/common teilen | 90 | korrigiert
38 | duplication | 66–76 | SSR-Helfer render/count/attr_of/html_escaped doppelt zu champs_ssr.rs | 75 | neu
39 | duplication | 547–560 | `HubBody`-Render-Helfer (`hub`/`hub_body`) doppelt in beiden Champs-SSR-Dateien | 85 | neu
40 | duplication | 461–466 | Handgebaute Tag-Suche für `data-elem="probuilds"` statt der Helfer `tag()`/`is_hidden()` | 75 | korrigiert
41 | test-redundancy | 542–572 | Mayhem-i18n-Test enthält eine bereits abgedeckte Key-Existenzschleife | 90 | korrigiert
42 | test-redundancy | 127–129 | Längenprüfung auf Konstante ist eine Tautologie | 90 | korrigiert

### `crates/companion-app/tests/champs_events.rs` (5)

43 | duplication | 24–54 | Test-Harness für Tastatur-Events und Document-Stub in zwei Testdateien kopiert | 95 | korrigiert
44 | duplication | 24, 58, 76, 166 | Event-Harness (TestKey, Converter-Makros, RecordingDocument) mit overlay_card_disclosure.rs teilen | 90 | bestätigt
45 | duplication | 24–55, 59–105, 166–193, 138–147 | Event-Harness (`TestKey`, `TestConverter`, `RecordingDocument`) identisch in `champs_events.rs` und `overlay_card_disclosure.rs` | 90 | korrigiert
46 | duplication | 23–104 | Event-Harness in champs_events.rs ist eine Dublette zu overlay_card_disclosure.rs | 70 | neu
47 | duplication | 136–148 | Listener-Suche aus den Mutations-Edits in zwei Testdateien inline kopiert | 80 | neu

### `crates/companion-app/tests/champs_ssr.rs` (19)

48 | docs | 2 | Kommentare verweisen auf nicht mehr vorhandene Dateien (`ui/index.html`, `ui/shared.js`, `feature-regressions.test.mjs`) | 90 | bestätigt
49 | duplication | 30–46 | SSR-Render- und HTML-Helfer in ~12 Testdateien kopiert (plain, `<style>`-gestrippt, plus `position`/`element_of`/`tag`) | 90 | korrigiert
50 | duplication | 1008–1058 | i18n-Viersprachen-Tests doppeln Schleife, Katalog-Laden und exakt 13 Schlüssel (5 davon auch in builds_ssr) | 90 | korrigiert
51 | duplication | 30–45 | SSR-Testhelfer `render`/`count`/`attr_of`/`html_escaped` in mehreren Dateien wortgleich kopiert | 85 | bestätigt
52 | duplication | 731–740 | Datei-interne Duplikation: Render-Seeding ×5, Tier-Fixture anwenden ×3, Container-Extraktion ×2 | 90 | korrigiert
53 | duplication | 202 | Fixture-Literale und Meta-/Item-Builder dupliziert: Icon-URL ×2, Patch-Version ×4, `ChampionAsset`-Minimalbau ×4 (+ `item_rows()` ×3, von Lauf 1 übersehen) | 85 | korrigiert
54 | duplication | 668–699 | Seed-Boilerplate in den vier Fixture-Tests — Setup konsolidieren und drei SSR-Tests gegen Playwright kürzen | 65 | korrigiert
55 | duplication | 30–45 | `render`/`count`/`attr_of`/`html_escaped` in neun SSR-Testdateien kopiert | 90 | korrigiert
56 | duplication | 27–45 | Identischer SSR-Harness (render/count/attr_of/html_escaped) in zwei Dateien | 85 | korrigiert
57 | duplication | 731–751 | Gleicher Seeding-Prolog in fünf Renderläufen von champs_ssr.rs | 65 | korrigiert
58 | duplication | 785–795 | Dreimal dieselbe Fixture-Ladung und SR-Fetch-Sequenz in champs_ssr.rs | 80 | bestätigt
59 | duplication | 866–870 | Container-Ausschnitt in den Fehler- und Meta-Tests doppelt — `between` existiert bereits | 85 | korrigiert
60 | duplication | 1061–1063 | `translation_catalog()` identisch mit `catalog()` in overlay_ssr.rs | 85 | neu
61 | quality | 202 | Versionsliteral "16.18.1" vierfach hart kodiert | 60 | korrigiert
62 | quality | 239 | Disjunktive Assertions lassen zwei Escape-Formen des Apostrophs zu | 65 | bestätigt
63 | quality | 49 | Sechs Tests rendern dieselbe `App {}`-Seite jeweils neu — nur optional | 40 | korrigiert
64 | test-redundancy | 1008–1208 | Zwei i18n-Keylisten doppeln sich intern und es fehlt der generische Katalog-Test | 90 | korrigiert
65 | test-redundancy | 1008–1057 | Schwacher i18n-Test prüft de/es/ko nur über den Englisch-Fallback | 80 | korrigiert
66 | test-redundancy | 1104–1106 | Builds-Schlüssel in der Zentralliste sind kein reiner Doppelbefund — die Builds-Liste ist die schwache | 70 | korrigiert

### `crates/companion-app/tests/champs_trends_ssr.rs` (10)

67 | docs | 1–6 | Kommentare verweisen auf nicht vorhandene Dateien (`ui/`, `tools/oracle/`) | 90 | korrigiert
68 | duplication | 38–57 | `champs()`-Fixture (Ahri 103 / Aatrox 266) dreimal kopiert, `env()`-Felder handschriftlich wiederholt | 70 | korrigiert
69 | duplication | 38–55 | champs()-Fixture dreifach, dazu gleicher Env-Aufbau an einer Stelle | 70 | korrigiert
70 | duplication | 25–35 | SSR-`render`-Helfer in 9 Testdateien kopiert — 6 wortgleich, 2 mit Style-Strip, 1 Spezialsignatur | 85 | korrigiert
71 | duplication | 135–166, 232–244 | `visible_text`/`texts_of`/`in_order` in `champs_trends_ssr.rs` — semantische Überlappung mit `dom_lines`-Parser, kein Text-Ersatz | 60 | korrigiert
72 | duplication | 36–57 | Trends-Fixture `champs()` dreifach vorhanden (SSR-Test, `chain_tests.rs`, Core-Test) | 50 | korrigiert
73 | duplication | 38–55 | Fixture `champs()` ist dreifach vorhanden, nicht doppelt | 70 | korrigiert
74 | duplication | 22 | Golden-Lader (`golden()`/`golden_cases()`) in jeder App-SSR-Suite neu geschrieben — Scope-Datei `champs_trends_ssr.rs` inklusive | 65 | neu
75 | duplication | 135–155 | visible_text in champs_trends_ssr.rs decodiert Entitäten zum zweiten Mal | 70 | neu
76 | test-redundancy | 174–187 | Gleiches Replay-Prädikat zweimal in `champs_trends_ssr.rs` formuliert | 65 | korrigiert

### `crates/companion-app/tests/common/dom_lines.rs` (3)

77 | duplication | 1–329 | Kanonischer DOM-Parser dreimal vorhanden — `dom_lines.rs` ist ungenutzter Zwilling von `live_draft_ssr.rs`, dritter Klon in `overlay_ssr.rs` | 95 | bestätigt
78 | duplication | 9–329 | Parser aus common/dom_lines.rs wörtlich in live_draft_ssr.rs kopiert | 95 | bestätigt
79 | duplication | 1 | Generischer SSR-`render`-Helfer zehnmal identisch kopiert | 85 | neu

### `crates/companion-app/tests/desktop_shell.rs` (12)

80 | architecture | 158–179 | Beobachtung (außerhalb des Cleanup-Rahmens) — bewusste Kleinstduplikate und geschützte Nahtstellen | 90 | korrigiert
81 | duplication | 35–157 | Sechs `respawn_pause`-Tests wiederholen dieselben Leiter-Sequenzen | 55 | korrigiert
82 | duplication | 37–38 | desktop_shell.rs wiederholt Test-Vorlauf für Overlay-Backoff und CSP-Auszug | 75 | bestätigt
83 | duplication | 158–178 | Temp-Verzeichnis- und Env-Lock-Helfer in mehreren Crates dupliziert | 50 | korrigiert
84 | duplication | 158–177 | `lock_env`/`temp_root`/`temp_db` in zwei Test-Crates kopiert | 55 | korrigiert
85 | duplication | 158–179, 343–350 | `temp_root`/`ENV_LOCK`/`lock_env` — identischer Helfer-Satz in Desktop-Shell- und Backend-Tests, CSP-Extraktion zweimal in derselben Datei | 75 | korrigiert
86 | quality | 446–458, 304–311 | Tautologische Ungleichungen im Fenster-Test; Literal-Array-Tests dagegen echte Reihenfolgen-Pins | 60 | korrigiert
87 | quality | 358–370 | CSP-Test behauptet „nichts breiter", prüft `img-src` aber nur per `contains` | 90 | bestätigt
88 | test-redundancy | 343–443 | Zwei CSP-Tests in `desktop_shell.rs` parsen dieselbe Policy zweimal | 85 | korrigiert
89 | test-redundancy | 454–458 | Zwei Ungleichungen nach `assert_eq!` sind bereits implizit | 85 | bestätigt
90 | test-redundancy | 351 | Die zwei CSP-Tests überlappen bei `script-src 'self'` — aber nur zu einem Teil | 80 | korrigiert
91 | test-redundancy | 295–302 | Desktop-Shell-Test pinnt dieselbe Klick-URL ein zweites Mal — mit veraltetem Kommentar | 85 | neu

### `crates/companion-app/tests/live_board_ssr.rs` (8)

92 | duplication | 10–11 | Kanonischer DOM-Linien-Parser liegt inline noch zweimal im Repo — Scope-Datei nutzt bereits die geteilte Fassung (overlay-Variante weicht semantisch ab, nicht nur in `VOID`) | 60 | korrigiert
93 | duplication | 27–31 | SSR-`render()`-Helfer zehnfach kopiert (8 wortgleich + 2 `<style>`-Varianten; Lauf 1 zählte 8 insgesamt) | 95 | korrigiert
94 | duplication | 21–25 | `golden()`-Loader (Golden-JSON öffnen, `cases` klonen) dupliziert — plus verwandte Loader an drei weiteren Stellen | 85 | korrigiert
95 | duplication | 103–139 | Sechs handgeschrieben äquivalente `compare(...)`-Aufrufe pro Schritt in der Testschleife — nur bedingt tabellierbar | 70 | korrigiert
96 | duplication | 21–30 | Identische `render`- und `golden`-Helfer in mehreren SSR-Tests | 85 | korrigiert
97 | duplication | 98–147 | Sechs parallele compare-Blöcke in der Replay-Schleife | 40 | neu
98 | duplication | 81–89 | Katalog- und Fixture-Setup dupliziert zwischen Core- und App-Test | 35 | korrigiert
99 | quality | 94–95 | Golden-Replay per `zip` ohne Längenprüfung | 90 | bestätigt

### `crates/companion-app/tests/live_draft_ssr.rs` (8)

100 | duplication | 25–344 | Testparser `dom_lines.rs` ist in `live_draft_ssr.rs` identisch kopiert | 95 | bestätigt
101 | duplication | 25–344 | live_draft_ssr.rs kopiert den gemeinsamen DOM-Parser aus common/dom_lines.rs | 95 | bestätigt
102 | duplication | 25–344 | `live_draft_ssr.rs` enthält eine vollständige Kopie von `common/dom_lines.rs` | 85 | korrigiert
103 | duplication | 25–344 | `live_draft_ssr.rs` enthält eine komplette private Kopie von `common/dom_lines.rs` | 95 | bestätigt
104 | duplication | 25–344 | live_draft_ssr.rs enthält eine vollständige Kopie von tests/common/dom_lines.rs | 92 | bestätigt
105 | duplication | 25–344 | `live_draft_ssr` enthält eine vollständige Kopie des vorhandenen `common/dom_lines`-Moduls | 95 | korrigiert
106 | duplication | 348–352 | Fünfzeilige `render()`-SSR-Hilfsfunktion in beiden Scope-Dateien (und weiteren Tests) kopiert | 90 | korrigiert
107 | duplication | 19–23 | `golden()`-Loader in `live_draft_ssr` dupliziert zu `live_board_ssr` | 70 | neu

### `crates/companion-app/tests/live_match_context.rs` (4)

108 | duplication | 24–160 | Preview-Page-Harness und Katalog-Fixtures in `live_match_context` duplizieren `overlay_preview` (und teils `builds_ssr`) | 85 | korrigiert
109 | duplication | 26–57 | live_match_context.rs dupliziert das Preview-Setup aus overlay_preview.rs | 85 | korrigiert
110 | duplication | 24–59 | Fixtures (VERSION/item_rows/meta) und Page-Harness in live_match_context.rs ≈ overlay_preview.rs, teils builds_ssr.rs | 70 | korrigiert
111 | duplication | 13–59 | Test-Harness von `live_match_context.rs` dupliziert `overlay_preview.rs` (Fixture-Loader, Meta, Katalog-Laden, Page-Settle/Shown) | 85 | korrigiert

### `crates/companion-app/tests/overlay_card_disclosure.rs` (14)

112 | docs | 1–4 | Doc-Kommentar mit Ticket-Nummer und Verweis auf eine nicht mehr vorhandene Spec | 80 | korrigiert
113 | duplication | 199–356 | Event-Harness (TestKey, RecordingDocument, Converter-Makros) ist fast zeilengleich zu `champs_events.rs` dupliziert | 90 | korrigiert
114 | duplication | 199–356 | Event-/Document-Testharness in `overlay_card_disclosure` dupliziert zu `champs_events` | 80 | korrigiert
115 | duplication | 199–356 | Test-Support für Tastatur-/Maus-Events und Dokument-Stub doppelt in overlay_card_disclosure.rs und champs_events.rs | 80 | korrigiert
116 | duplication | 199–224 | Event-Harness in champs_events.rs dupliziert | 90 | bestätigt
117 | duplication | 41–47 | render-Helfer mehrfach kopiert — aber nur 8 der 10 Kopien sind identisch | 85 | korrigiert
118 | duplication | 41–45 | render-Helfer in acht identischen Dateien (Lauf 1: zehn genannt, zwei davon nicht identisch) | 80 | korrigiert
119 | quality | 49–55 | Versteckte Karten und Fokus-Ziele werden über magische Indexpositionen angesprochen statt über Registry-Id | 75 | korrigiert
120 | quality | 101–106 | Sprachwechsel-Test wechselt die Sprache nicht | 85 | bestätigt
121 | quality | 435–463 | Fokus-Reihenfolge im Klick- und Escape-Test wird nicht beobachtet | 55 | korrigiert
122 | test-redundancy | 49–55 | Search-Test in overlay_ssr.rs teilweise im Scope-Test enthalten | 50 | bestätigt
123 | test-redundancy | 101–190 | Teile des Sprachwechsel-Tests sind durch Goldens + Element-Identität im selben Test bereits abgedeckt (Teilredundanz, kein Kandidat für Testlöschung) | 70 | korrigiert
124 | test-redundancy | 173–191 | Text-Assertions der versteckten Karte in fünf Sprachen sind in overlay_ssr.rs:487 abgedeckt | 65 | neu
125 | test-redundancy | 139–140 | Tautologische Assertion auf den eigenen Testhelfer | 95 | bestätigt
