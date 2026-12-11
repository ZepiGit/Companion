# Ticket A-core-13

## Owned paths
- `crates/companion-core/src/rec_model/runes.rs`
- `crates/companion-core/src/rec_model/skills.rs`
- `crates/companion-core/src/rec_model/visibility.rs`
- `crates/companion-core/src/relative_time.rs`
- `crates/companion-core/src/scoreboard.rs`
- `crates/companion-core/src/settings_model.rs`
- `crates/companion-core/src/shell.rs`
- `crates/companion-core/src/trends.rs`
- `crates/companion-core/src/trends/chart.rs`
- `crates/companion-core/src/trends/layout.rs`
- `crates/companion-core/src/trends/page.rs`
- `crates/companion-core/src/trends/route.rs`
- `crates/companion-core/src/trends/view.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-13.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-13.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (153 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/rec_model/runes.rs` (20)

1 | duplication | 167–246 | Zwei parallele Rune-Board-Builder mit gleichem Algorithmus und unterschiedlichen Ausgabemodellen | 40 | bestätigt
2 | duplication | 167–346 | Zwei parallele Rune-Board-Builder für Empfehlung und Profil (gemeinsame Slot-/Shard-Schleifen) | 35 | korrigiert
3 | duplication | 127–164 | rec_model/runes.rs dupliziert Rune-Helfer, und tree_matches weicht von RuneTree::is ab | 60 | korrigiert
4 | duplication | 127–133 | Baum-Lookup und Runen-Name sind in rec_model/runes.rs und profile_history/runes.rs doppelt, mit abweichender Semantik | 55 | bestätigt
5 | duplication | 23 | Parallele SHARD_ROWS-Tabelle und rune_name in companion-core | 55 | korrigiert
6 | duplication | 118–124 | JSON-Int-Listen-Extraktion (ids) dreifach implementiert | 70 | neu
7 | duplication | 136–159 | Drei Tree-ID-Gleichheitssemantiken verstreut statt an einer Stelle (tree_matches / RuneTree::is / Field-Equality) | 80 | korrigiert
8 | duplication | 127–137 | Rune-Baum-Lookup und Rune-Name doppelt in rec_model und profile_history | 70 | korrigiert
9 | duplication | 127–134 | rune_name in rec_model/runes.rs dupliziert profile_history::rune_name (mit Leer-String-Asymmetrie) | 60 | korrigiert
10 | duplication | 127–133 | Lokales `rune_name` in `runes.rs` dupliziert `profile_history::rune_name` mit anderem Rückgabetyp — Import statt Kopie | 85 | neu
11 | duplication | 127–133 | `rune_name` in `rec_model/runes.rs` dupliziert `profile_history::rune_name` | 75 | neu
12 | duplication | 21–23 | SHARD_ROWS identisch zweimal definiert, Re-Export ohne Verbraucher | 90 | bestätigt
13 | duplication | 21–23 | Doppelte SHARD_ROWS-Konstante in runes.rs | 92 | bestätigt
14 | duplication | 23 | `SHARD_ROWS` zweimal literal definiert | 95 | bestätigt
15 | duplication | 21–23 | SHARD_ROWS ist zweimal definiert | 90 | bestätigt
16 | duplication | 22–23 | SHARD_ROWS doppelt definiert (rec_model/runes.rs ↔ profile_history) | 95 | bestätigt
17 | duplication | 23 | `SHARD_ROWS` ist doppelt definiert — eine der beiden Konstanten löschen und aus der anderen importieren | 95 | bestätigt
18 | quality | 291–313 | Rune-Kompaktzeile dupliziert; sekundärer rune_trees-Guard redundant, primärer nur teilweise | 85 | korrigiert
19 | unused-export | 287 | Reine interne Helfer als `pub` exportiert (`rune_tabs`, `build_rune_page`) | 85 | korrigiert
20 | unused-export | 287 | Öffentliche Funktionen rune_tabs und build_rune_page nur intern genutzt | 90 | bestätigt

### `crates/companion-core/src/rec_model/skills.rs` (6)

21 | duplication | 110–127 | Champion-Porträt-URL in `skills_view` von Hand gebaut statt `Assets`-Methode | 65 | korrigiert
22 | duplication | 114–126 | Handgebaute Data-Dragon-Champion-URL in skills.rs umgeht Assets-Builder | 65 | korrigiert
23 | duplication | 112–126 | skills.rs baut die Champion-Portrait-URL von Hand statt über Assets | 40 | neu
24 | duplication | 112–126 | Champion-Portrait-URL an vier Stellen inline statt über einen gemeinsamen Helfer | 55 | korrigiert
25 | duplication | 112–126 | Champion-Portrait-URL in skills.rs dupliziert Assets-Logik (nur Beobachtung) | 35 | korrigiert
26 | quality | 136 | Magische Zahl 18 (Levels) mehrfach in skills.rs | 50 | korrigiert

### `crates/companion-core/src/rec_model/visibility.rs` (21)

27 | dead-code | 21–23 | `legacy_element_writes` + `LEGACY_ITEMS_KEY` — produktiv ungerufen, nur Test/Golden-Helfer | 90 | korrigiert
28 | dead-code | 21–23 | Startmigration `recElem_items_v1` hat keinen Produktionsaufrufer | 90 | bestätigt
29 | dead-code | 21–23 | Einmal-Migration legacy_element_writes ist nur in Tests aufgerufen | 65 | korrigiert
30 | dead-code | 23 | legacy_element_writes() ist nur von Tests aufgerufen, die Migration von recElem_items_v1 läuft im Produktionscode nie | 70 | korrigiert
31 | duplication | 26–33 | recElem-Speicherschlüssel, An/Aus-Regel und Elementliste mehrfach gebaut | 85 | bestätigt
32 | duplication | 55–63 | is_alt_game_mode und mode_hides_runes sind dieselbe Funktion | 85 | bestätigt
33 | duplication | 49–63 | `is_alt_game_mode` und `mode_hides_runes` sind wortgleich | 95 | korrigiert
34 | duplication | 49–63 | is_alt_game_mode und mode_hides_runes sind dieselbe Funktion | 95 | bestätigt
35 | duplication | 55–63 | `is_alt_game_mode` und `mode_hides_runes` sind wortgleich | 95 | bestätigt
36 | duplication | 25–28 | Storage-Key-Bau recElem_<elem>_v1 dreifach statt über PrefKeys::rec_elem | 90 | korrigiert
37 | duplication | 26–28 | Storage-Key `recElem_<elem>_v1` doppelt gebaut; `keys::rec_elem` nur vom Test genutzt | 85 | bestätigt
38 | duplication | 26–28 | `element_key` dupliziert `prefs::keys::rec_elem` | 90 | neu
39 | duplication | 25–28 | element_key() dupliziert PrefKeys::rec_elem(), und die App baut den Schlüssel ein drittes Mal | 85 | korrigiert
40 | duplication | 7–16 | ELEMENTS-Liste und TOGGLES-Liste duplizieren die 8 Section-Namen | 55 | korrigiert
41 | duplication | 26–28 | Storage-Key-Bildung `recElem_<elem>_v1` dreifach vorhanden | 90 | korrigiert
42 | duplication | 53–63 | `is_alt_game_mode` und `mode_hides_runes` identisch — und in `visibility()` doppelt aufgerufen | 85 | korrigiert
43 | duplication | 49–51 | Alt-Modus-Positionsmenge (ARAM/ARENA/MAYHEM) ist ein zweites Mal inline geprüft | 65 | neu
44 | duplication | 49–51 | Alt-Queue-Menge `"ARAM" \| "ARENA" \| "MAYHEM"` mehrfach wiederholt (jetzt inkl. opgg.rs) | 65 | korrigiert
45 | quality | 104 | Magischer Index `hidden[7]` statt benannter Matchups-Stelle (dreifach) | 80 | bestätigt
46 | quality | 104 | Index-Kopplung `hidden[7]` an drei Stellen plus stiller Fallback `_ => true` | 70 | korrigiert
47 | unused-export | 23 | `legacy_element_writes`/`LEGACY_ITEMS_KEY` nur von Tests benutzt, produktiv unverdrahtet | 70 | neu

### `crates/companion-core/src/relative_time.rs` (3)

48 | duplication | 44–64 | Zeitbucket und en-Gruppierung doppelt in core | 80 | korrigiert
49 | duplication | 44–64 | relative_time.rs wiederholt die Bucket-Logik von format::time_ago; format::grouped dupliziert grouped_number (En) | 75 | korrigiert
50 | duplication | 44–66 | Zeit-Bucket-Logik in `relative_time.rs` parallel zu `format::time_ago` nachgebaut | 80 | korrigiert

### `crates/companion-core/src/scoreboard.rs` (5)

51 | architecture | 6–12 | `RectPx` existiert viermal statt dreimal — und die kanonische Richtung aus Lauf 1 ist zyklisch | 65 | korrigiert
52 | dead-code | 26 | `ScoreboardGeometry.header_separator_y` wird von keiner Komponente gerendert oder zur Platzierung gelesen | 85 | korrigiert
53 | duplication | 20–29 | ScoreboardGeometry-2560x1440-Testfixture zweifach identisch kopiert (nicht dreifach) | 40 | korrigiert
54 | duplication | 6–12 | `RectPx` dupliziert die Form von `companion-ipc::GameClientRectPx` (gleiche Felder/JSON-Namen, andere Integertypen) | 55 | korrigiert
55 | quality | 33–136 | detect() ist eine monolithische Funktion mit dünner Testabdeckung | 20 | bestätigt

### `crates/companion-core/src/settings_model.rs` (15)

56 | architecture | 565–610 | `extra_text` ist ein zweites i18n-Wörterbuch neben `assets/i18n.json` | 75 | korrigiert
57 | duplication | 130–134 | JS-Whitespace-Menge in fünf Kopien statt `context::is_js_whitespace` | 90 | korrigiert
58 | duplication | 569–610 | `extra_text` dupliziert die Fallback-Logik von `Dictionary::t` (bewusste, dokumentierte Übergangslösung) | 85 | bestätigt
59 | duplication | 130–134 | JS-Trim/Whitespace-Prädikat in settings_model (und 3× daneben) statt der vorhandenen `context`-Funktion | 95 | korrigiert
60 | duplication | 130–134 | js_trim existiert in vier Varianten mit derselben ECMAScript-Whitespace-Menge | 90 | bestätigt
61 | duplication | 243–264 | `settings_model::js_string` dupliziert `draft::js_string` (jscpd-Paar) | 90 | bestätigt
62 | duplication | 243–261 | `settings_model::js_string` dupliziert `draft::js_string` (jscpd-Paar) und die `template`-Familie | 95 | korrigiert
63 | duplication | 240–261 | js_string ist doppelt, in settings_model.rs (pub) und draft.rs (privat) | 90 | bestätigt
64 | duplication | 242–262 | `js_string` ist in settings_model.rs und draft.rs doppelt implementiert | 90 | bestätigt
65 | duplication | 210 | Platzhalter-Ersetzung `{name}` mehrfach kopiert, obwohl `replace_tokens` existiert | 75 | korrigiert
66 | duplication | 202–215 | `ConfigStatus::render` rollt Token-Ersetzung hand aus statt `replace_tokens` | 88 | bestätigt
67 | duplication | 533–538 | `settings_model::region_or_default` dupliziert `champs_model::rec_region` | 95 | neu
68 | duplication | 132–134 | JS-Whitespace-Prädikat in `settings_model::js_trim` dupliziert das vorhandene `context::is_js_whitespace` | 95 | korrigiert
69 | duplication | 243–261 | draft.rs:109 (Number→NaN→"NaN") weicht von settings_model.rs:249 (Number→to_string) ab – dritte js_truthy/js_number-Familie | 85 | neu
70 | duplication | 506–520 | Regionscodes in `REGIONS` (core) und `OPGG_REGIONS` (backend) doppelt | 35 | korrigiert

### `crates/companion-core/src/shell.rs` (4)

71 | duplication | 153–157 | Die Map-Label-Zuordnung (Aram/Mayhem→"Howling Abyss" usw.) steht wortgleich in shell.rs und rec_model/head.rs | 85 | neu
72 | duplication | 153–157 | Mode→Kartenname-Tabelle zweimal geschrieben (shell.rs und rec_model/head.rs) | 85 | bestätigt
73 | duplication | 148–162 | Kartenliterale („Howling Abyss“ etc.) existieren doppelt — Shell-Banner und Rec-Head | 90 | bestätigt
74 | duplication | 151–157 | Mode→Kartenname-Match in `shell::banner_line` dupliziert in `rec_model/head.rs` | 90 | neu

### `crates/companion-core/src/trends.rs` (26)

75 | dead-code | 258–348 | TrendsController und default_context werden nur von Tests genutzt, die App arbeitet mit TrendsPage | 80 | bestätigt
76 | duplication | 261–349 | TrendsController ist eine zweite, nur vom Golden-Test genutzte Fassung von TrendsPage | 55 | korrigiert
77 | duplication | 261–338 | `TrendsController` ist eine tote Parallel-Implementierung zu `TrendsPage`, nur noch vom Golden-Test benutzt | 85 | bestätigt
78 | duplication | 116–135 | Mode-Ableitung in trends.rs dupliziert context.rs — mit PRACTICETOOL-Abweichung | 80 | korrigiert
79 | duplication | 113–135 | shared_mode in trends.rs parallelisiert context::mode_with_map und weicht bei PRACTICETOOL ab | 70 | bestätigt
80 | duplication | 116–135 | `trends::shared_mode` dupliziert die queue-lose Ableitung von `context::mode_with_map` | 70 | korrigiert
81 | duplication | 116–134 | `trends::shared_mode` dupliziert `context::mode_with_map` (queue-lose Teilmenge) – inklusive `CLASSIC`+Map-11-Sonderregel | 80 | korrigiert
82 | duplication | 462–475 | Tier-Tabelle existiert dreimal — `tier_label`-Match, `VALID_TIERS` und `RANK_OPTIONS` | 85 | neu
83 | duplication | 116–135 | `trends::shared_mode` reimplementiert `context::mode_with_map` (mit einer Abweichung) | 75 | korrigiert
84 | duplication | 479–492 | `trends::game_length_label` ist ein nur von Tests benutzter Zwilling zu `trends/view::length_label` | 90 | bestätigt
85 | duplication | 477–491 | game_length_label in trends.rs wird nur von Tests genutzt, die Produktion hat eine Parallelfassung in trends/view.rs | 65 | korrigiert
86 | duplication | 38–49 | normalize_role in trends.rs ist eine wortgleiche Kopie von context::normalize_role | 95 | bestätigt
87 | duplication | 479–490 | `trends::game_length_label` ohne Prod-Konsument, dupliziert `view::length_label` | 85 | korrigiert
88 | duplication | 38–49 | `trends::normalize_role` ist eine wortgleiche Kopie von `context::normalize_role` | 95 | bestätigt
89 | duplication | 460–476 | Tier-Labels in `trends::tier_label` duplizieren `champs_model::RANK_OPTIONS` | 80 | neu
90 | duplication | 479–491 | `trends::game_length_label` nur von Integrationstests genutzt, Produktion hat eine eigene Kopie | 60 | korrigiert
91 | duplication | 41–51 | `trends::normalize_role` ist wortgleich zu `context::normalize_role` (selbes Crate) | 98 | bestätigt
92 | duplication | 38–50 | `trends::normalize_role` ist byte-gleiches Duplikat von `context::normalize_role` | 99 | bestätigt
93 | duplication | 41–51 | `trends::normalize_role` ist eine byte-gleiche Kopie von `context::normalize_role` | 95 | bestätigt
94 | duplication | 41–51 | `trends.rs` besitzt ein zweites `normalize_role` — wortgleiche Kopie von `context::normalize_role` | 90 | neu
95 | duplication | 41–50 | `trends::normalize_role` ist eine bytegleiche Kopie von `context::normalize_role` | 95 | neu
96 | duplication | 20–21 | Rollenlaut-Schatz (VALID_ROLES) als dritte Kopie desselben Vokabulars | 85 | bestätigt
97 | duplication | 21 | Rollenliste `VALID_ROLES` (trends.rs) doppelt `DRAFT_POSITIONS` (draft.rs) / `canonical_role` (context.rs) | 80 | neu
98 | duplication | 479–491 | js_string existiert eine dritte, semantisch abweichende Fassung in trends/view.rs | 75 | neu
99 | test-obsolete | 258–348 | Paralleler `TrendsController` nur für einen Core-Test | 85 | bestätigt
100 | test-redundancy | 478–491 | `game_length_label` (und Sichtbarkeit von `rate`/`number`) nur für den Test-Harness | 75 | korrigiert

### `crates/companion-core/src/trends/chart.rs` (19)

101 | architecture | 182–186 | `chart::y_bounds` ist ein reiner Durchreicher auf `trends::axis_bounds` | 85 | bestätigt
102 | config | 28, 30 | `POINT_HOVER_RADIUS` und `LINE_WIDTH` existieren nur als Golden-Spiegel, die Produktion nutzt CSS | 60 | korrigiert
103 | dead-code | 307–310 | `ChartSpec::geometry()` ist nur Testhelfer im Produktionscode | 85 | bestätigt
104 | dead-code | 302–305 | `ChartSpec::layout()` ohne jeden Aufrufer | 95 | bestätigt
105 | dead-code | 302–305 | `ChartSpec::layout()` ist ohne Aufrufer | 90 | bestätigt
106 | dead-code | 135 | `YTick.value` wird nirgends gelesen | 65 | neu
107 | duplication | 302–310 | `ChartSpec::layout()` ist komplett ungenutzt, `ChartSpec::geometry()` nur von den eigenen Unit-Tests | 85 | korrigiert
108 | duplication | 207–210 | `round2`-Duplikate (Scope-Seite: `coord`/`shell.rs`) — verwandte Konsolidierungskandidaten | 45 | neu
109 | duplication | 182–186 | `y_bounds` ist ein reiner Durchreich-Wrapper auf `axis_bounds` | 90 | bestätigt
110 | duplication | 182–186 | y_bounds in chart.rs ist ein reiner Durchreicher auf axis_bounds | 90 | bestätigt
111 | duplication | 182–186 | `y_bounds` ist ein reiner Weiterleitungs-Wrapper auf `trends::axis_bounds` | 75 | bestätigt
112 | duplication | 184–187 | Pass-through-Wrapper `chart::y_bounds` — einziger Aufrufer ist view.rs:302 (Cross-Shard-Zeiger) | 90 | bestätigt
113 | duplication | 207–210 | `-0`-Normalisierung vor `js_number_string` ist zweimal ausgeschrieben | 55 | bestätigt
114 | duplication | 201–204 | Dieselbe Kategorieposition-Formel in `x_position` und in `fit_x` | 70 | bestätigt
115 | duplication | 201–204 | Kategorie-Pixelformel für die x-Achse mehrfach implementiert | 50 | korrigiert
116 | quality | 182–186 | Kleine Wrapper und Sichtbarkeitsreste in den trends-Modulen (Sammelfinding) | 70 | korrigiert
117 | quality | 307–310 | `ChartSpec::geometry()` ist nur ein Testhelfer im Produktionsmodul | 50 | bestätigt
118 | quality | 190 | Überbreite `pub`-Sichtbarkeit von Layout-Helfern, die nur datei-intern oder nur im Geschwister-Modul genutzt werden | 85 | korrigiert
119 | unused-export | 184–186 | Weiterleitende `pub`-Helfer in chart.rs ohne Produktaufrufer (`y_bounds`, `ChartSpec::layout`, `ChartSpec::geometry`; `y_position`/`x_position` nur intern + Tests) | 90 | bestätigt

### `crates/companion-core/src/trends/layout.rs` (7)

120 | duplication | 71–79 | `js_round` in neun Varianten über mehrere Crates dupliziert | 85 | korrigiert
121 | duplication | 71–78 | `js_round` in neun Kopien über drei Crates, mit drei Semantik-Varianten | 85 | korrigiert
122 | duplication | 71–79 | Neun private `Math.round`-Implementierungen in companion-core mit drei Semantik-Varianten | 75 | korrigiert
123 | duplication | 72 | `js_round` achtmal produktiv kopiert (7× companion-core, 1× companion-overlay), teils abweichende Semantik | 90 | korrigiert
124 | duplication | 128–131 | `-0`-Normalisierung vor Zahlen-String ist an mehreren Stellen handkopiert statt zentral in `js_number_string` | 85 | korrigiert
125 | quality | 21, 23 | Mehrere `pub`-Items werden nur innerhalb des Moduls genutzt (Sammel-Finding) | 65 | korrigiert
126 | unused-export | 21–38 | `pub`-Sichtbarkeit von Layout-Helfern ohne jeden externen Aufrufer (`text_width`, `line_height`, `TICK_FONT_SIZE`, `TITLE_FONT_SIZE`, `TITLE_PADDING`) | 95 | neu

### `crates/companion-core/src/trends/page.rs` (4)

127 | architecture | 305–311 | `TrendsPage::restore` ist ein reiner Testpfad neben der Produktionsfunktion `restore_in_page` | 35 | bestätigt
128 | dead-code | 307–312 | TrendsPage::restore ist pub und nur von einem Integrationstest genutzt – aber kein Spezialfall von restore_in_page | 35 | korrigiert
129 | duplication | 142–507 | `TrendsController` ist eine parallele, nur von Tests genutzte Alt-Implementierung zu `TrendsPage` | 90 | korrigiert
130 | duplication | 488–496 | Inline-Truthiness-Klon in `answers_the_request` dupliziert `view::truthy` wortgleich | 95 | korrigiert

### `crates/companion-core/src/trends/route.rs` (5)

131 | duplication | 119–130 | Zwei Percent-Encoding-Schleifen mit unterschiedlicher Unreserved-Menge (`encode_uri_component` vs. Backend-`url_encode`) | 80 | korrigiert
132 | duplication | 40–42 | Positionsliste doppelt: route.rs ROLES und trends.rs VALID_POSITIONS | 70 | korrigiert
133 | duplication | 36–38 | Tiefen-Link-Rollenliste `ROLES` in route.rs wiederholt `VALID_POSITIONS` aus trends.rs | 85 | korrigiert
134 | unused-export | 18 | `pub`-Sichtbarkeiten ohne externe Konsumenten (route.rs-Items, view.rs-Helfer, `build`) | 90 | bestätigt
135 | unused-export | 18 | route_for, is_trends_route und encode_uri_component sind breiter pub als nötig (nur crate-interne Nutzung) | 70 | neu

### `crates/companion-core/src/trends/view.rs` (18)

136 | duplication | 23–32 | JS-Truthiness-Helfer mehrfach kopiert (11 Kopien plus 3 Wrapper) | 90 | korrigiert
137 | duplication | 24–32 | truthy liegt in mehreren identischen Kopien vor, obwohl eine pub(crate)-Fassung existiert | 85 | korrigiert
138 | duplication | 40–55 | Sechs JS-Number()-Kopien mit abweichenden Randfällen – eine vorhandene Konsolidierung wurde übersehen | 60 | korrigiert
139 | duplication | 19–93 | Private JS-Werthelfer in view.rs duplizieren kanonische Crate-Helfer (`truthy`, `rate`, `percent`, `js_number`, `js_string`) | 75 | korrigiert
140 | duplication | 490–498 | Modus-zu-Queue-Schlüssel steht viermal identisch im Code | 85 | bestätigt
141 | duplication | 39–66 | JS-Zahl- und String-Koerzion in mehreren Varianten (ähnlich, nicht identisch) | 40 | korrigiert
142 | duplication | 489–498 | Modus-zu-Queue-Schlüssel viermal identisch abgebildet | 85 | korrigiert
143 | duplication | 40–67, 95–97 | JS-`Number()`/`String()`- und Template-Helfer in view.rs parallel zu drei weiteren Fassungen mit abweichenden Rändern | 80 | korrigiert
144 | duplication | 490–498 | Mode→Label-Schlüssel-Mapping (`mode_key`) vierfach identisch kopiert | 90 | korrigiert
145 | duplication | 24–32 | JS-`truthy` in view.rs und page.rs identisch zu `builds_model::truthy` kopiert | 95 | bestätigt
146 | duplication | 82–92 | game_length_label ist nur von Tests genutzt, view.rs bildet dieselben Klassen erneut ab | 75 | bestätigt
147 | duplication | 82–93 | Game-Length-Bucket-Logik doppelt — `length_label` (view.rs) vs. `game_length_label` (trends.rs) | 80 | bestätigt
148 | duplication | 490–498 | `mode_key` (view.rs) dupliziert die `modeLabel`-Zuordnung aus profile_history/live_board/rec_model | 85 | neu
149 | duplication | 58–67 | js_string (view.rs) und js_text (rec_model/js.rs) sind fast gleich | 45 | bestätigt
150 | duplication | 470–476, 360–363 | `description_count` dupliziert die Chart-Zählregel aus `build` | 55 | korrigiert
151 | duplication | 95–97 | `template()` (view.rs) ist eine dritte Kopie der `{name}`-Ersetzung (`replace_tokens`) | 85 | neu
152 | duplication | 82–92 | Game-Length-Label-Logik in view.rs dupliziert `trends::game_length_label` – mit String-Randdifferenz | 85 | korrigiert
153 | duplication | 95–97 | `{name}`-Ersetzung in view.rs dupliziert replace_tokens – es existieren sogar zwei identische replace_tokens-Fassungen | 65 | korrigiert
