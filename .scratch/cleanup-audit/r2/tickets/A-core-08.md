# Ticket A-core-08

## Owned paths
- `crates/companion-core/src/overlay/minimap_tool.rs`
- `crates/companion-core/src/overlay/mod.rs`
- `crates/companion-core/src/overlay/next_buy.rs`
- `crates/companion-core/src/overlay/panels.rs`
- `crates/companion-core/src/overlay/relics.rs`
- `crates/companion-core/src/overlay/skills.rs`
- `crates/companion-core/src/overlay/timeline.rs`
- `crates/companion-core/src/overlay/timers.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-08.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-08.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (155 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/overlay/minimap_tool.rs` (14)

1 | duplication | 244–269 | `js_min`/`js_max`/`unit` in minimap_tool duplizieren panels.rs/minimap_layer.rs; zudem doppelte `unit_point`-Definition | 85 | korrigiert
2 | duplication | 244–268 | `js_min`/`js_max`/`unit` in minimap_tool duplizieren panels.rs und minimap_layer::valid_unit (plus `unit_point`-Paar) | 90 | korrigiert
3 | duplication | 244–268 | JS-Math-/Unit-Helfer in minimap_tool/next_buy dupliziert – Varianten präzisiert | 80 | korrigiert
4 | duplication | 243–260 | `js_min`/`js_max` in minimap_tool.rs duplizieren panels.rs (Lauf 1 F4) | 80 | korrigiert
5 | duplication | 54–77 | `DraftRect` ist ein Zwilling von `crate::minimap::Rect` | 80 | bestätigt
6 | duplication | 403–409 | `select()`/`click_target()` duplizieren die Auswahl, `view()` validiert den Rahmen doppelt | 80 | bestätigt
7 | duplication | 244–260 | `js_min`/`js_max` in minimap_tool.rs — `js_max` identisch, `js_min` nur als Slice-Variante gleicher Regel | 85 | korrigiert
8 | duplication | 262–268 | `unit()`/`finite()` in minimap_tool.rs duplizieren `valid_unit`/`unit_point` — aber Signaturen von `mod.rs` passen nicht direkt | 70 | korrigiert
9 | duplication | 89–94 | `Draft::anchor` ist eine Kopie von `Reference::anchor` | 85 | bestätigt
10 | duplication | 404–409 | Kleine Wiederholungen und unnötig öffentliche Helfer in minimap_tool.rs — `number_input_value`, `save`, `start` | 65 | korrigiert
11 | duplication | 23 | `DURATION_KEY` ist nur ein Alias für `keys::MINIMAP_DURATION_V1` | 50 | bestätigt
12 | unused-export | 366–369 | `CalibrationTool::draft()` nur von Integrationstests genutzt (Lauf 1 F7) | 20 | bestätigt
13 | unused-export | 83–86 | `Draft.rect` ist `pub`, wird aber außerhalb der Datei nie gelesen | 85 | neu
14 | unused-export | 178 | Öffentliche Items in minimap_tool werden nur intern genutzt | 85 | korrigiert

### `crates/companion-core/src/overlay/mod.rs` (3)

15 | duplication | 110–118 | `unit_point`, `unit` und `valid_unit` prüfen dasselbe (Lauf 1 F6, erweitert) | 80 | bestätigt
16 | duplication | 102–117 | `valid_rect` in mod.rs dupliziert `Rect::is_valid`; `valid_unit`/`unit` dreifach vorhanden | 70 | korrigiert
17 | quality | 17–24 | Modul-Deklarationen in overlay/mod.rs in zwei Blöcken | 90 | bestätigt

### `crates/companion-core/src/overlay/next_buy.rs` (48)

18 | architecture | 478–500 | Manuelle Zielauswahl — `live_board::update_gold_target` überspringt die Besitzprüfung, die `resolve_target` hat (Legalitätsprüfung ist dagegen identisch) | 45 | korrigiert
19 | dead-code | 312–322 | Legacy-Konstanten und Re-Export aus Zeit vor der `item_status`-Auslagerung | 85 | korrigiert
20 | dead-code | 312–318 | `VERSION_TTL` (tot) und `REVALIDATE_BACKOFF` in next_buy.rs duplizieren `item_status` | 90 | bestätigt
21 | dead-code | 316–318 | Ungenutzte Konstante `VERSION_TTL` in next_buy | 95 | bestätigt
22 | dead-code | 316–318 | Ungenutzte Konstante `VERSION_TTL` im Core (Lauf 1 F1) | 92 | bestätigt
23 | dead-code | 318 | TTL-/Backoff-Konstanten fünffach definiert; next_buy::VERSION_TTL ist tot | 90 | korrigiert
24 | docs | 1–4 | Veraltete Porting-Verweise auf gelöschte `ui/`-Dateien | 50 | korrigiert
25 | duplication | 434–442 | JS-Truthiness mehrfach implementiert, kanonische Variante existiert schon (Lauf 1 F2) | 80 | korrigiert
26 | duplication | 258–286 | `locale_int` ist ein exakter Zweitbau von `builds_model::grouped_number` | 95 | korrigiert
27 | duplication | 258–282 | `locale_int` ist eine exakte Kopie von `builds_model::grouped_number` | 92 | bestätigt
28 | duplication | 255–282 | `locale_int` dupliziert `builds_model::grouped_number` (neu) | 92 | neu
29 | duplication | 434–442 | JS-Truthiness in mehreren Modulen kopiert – kanonische Fassung existiert bereits | 90 | korrigiert
30 | duplication | 362–432 | `active_build_source` und `active_build_champion` lesen dieselbe gespeicherte Build-Auswahl zweimal | 90 | bestätigt
31 | duplication | 232–235 | `js_round` in drei Semantiken, teils mit falschem Doc-Kommentar (Lauf 1 F3) | 60 | korrigiert
32 | duplication | 362–406 | `active_build_source` und `active_build_champion` mit gleicher Auswahlkette (neu) | 75 | neu
33 | duplication | 362–406, 415–432 | Favorit-/Aktiv-Auswahl aus `perChamp` in `next_buy`/`live_board` dreifach, Favorit-Lookup in `preview` vs. `panel` doppelt — aber nicht über `BuildList` zusammenführbar | 70 | korrigiert
34 | duplication | 362–408, 411–432 | `active_build_source` und `active_build_champion` lesen denselben Build zweimal | 90 | bestätigt
35 | duplication | 292–339 | `item_db_from_replies` zählt die Mehrheits-Patchversion und die Champion-Slugs per Hand nach | 65 | korrigiert
36 | duplication | 258–279 | `locale_int` ist eine zweite Implementierung von `grouped_number` | 95 | korrigiert
37 | duplication | 468–495 | Manual-Target-Vorprüfung ist neben `resolve_target` ein zweiter, abweichender Pfad; zudem Inline-Kopien der Helfer und der owned-Liste | 55 | korrigiert
38 | duplication | 362–409 | Favoriten-/Aktiv-Build-Auswahl in zwei Funktionen — plus dritte Kopie in `live_board::live_build_label` | 80 | korrigiert
39 | duplication | 362–408, 411–432 | `active_build_source` und `active_build_champion` duplizieren dieselbe Build-Auflösung | 85 | bestätigt
40 | duplication | 233–235 | `js_round`/`rounded_text` — halb-hoch-Familie mehrfach implementiert, halb-weg-Familie ist eine andere Semantik | 80 | korrigiert
41 | duplication | 501–512 | `build_hotkeys` zweimal, gleiche Normalisierungsregel doppelt (Lauf 1 F5) | 70 | bestätigt
42 | duplication | 232–235 | JS-Mikrohelfer `js_round`/`js_truthy`/`rounded_text` lokal dupliziert statt geteilt | 75 | korrigiert
43 | duplication | 411–432 | `active_build_champion` dupliziert die Auswahl von `active_build_source` | 85 | korrigiert
44 | duplication | 503–512 | Die Ungebunden-Regel der Build-Hotkeys steht doppelt | 70 | bestätigt
45 | duplication | 239–253 | `icon_url` (next_buy) ist ein dritter, abweichender Bau der Data-Dragon-Item-URL-Kette | 75 | bestätigt
46 | duplication | 237–253 | Data-Dragon-Item-Icon-URL an vier Stellen gebaut (neu) | 40 | neu
47 | duplication | 324–338 | `champion_slugs` in next_buy dupliziert `ChampionTable::from_meta` (skills.rs Slug-Index) | 85 | neu
48 | duplication | 239–252 | Item-Icon-URL-Bau in fünf Varianten mit abweichenden Fallback-Regeln | 50 | korrigiert
49 | duplication | 434–444 | Lokales `js_truthy` dupliziert `overlay::timeline::js_truthy` (NaN-Unterschied unerreichbar) | 90 | korrigiert
50 | duplication | 434–444 | `js_truthy` in next_buy ist eine weitere Kopie desselben JS-Truthiness-Checks | 90 | bestätigt
51 | duplication | 503–515 | `build_hotkeys` in next_buy dupliziert die Normalisierung aus overlay_cards/hold.rs und prefs::BuildHotkeys | 80 | neu
52 | duplication | 233–235 | `js_round` (Math.round) dreifach im Overlay-Modul; `rounded_text` ist die vierte Variante | 85 | korrigiert
53 | duplication | 239–254 | `icon_url` in next_buy baut Data-Dragon-URLs strenger nach als alle anderen Stellen | 55 | bestätigt
54 | duplication | 434–442 | `js_truthy` in next_buy.rs ist identisch zu `builds_model::truthy` — Zahl der Kopien größer als angegeben | 92 | korrigiert
55 | duplication | 292–310 | `item_db_from_replies` zählt die Versions-Mehrheit selbst nach statt `items::majority_patch` zu nutzen (Tie-Break weicht ab) | 75 | neu
56 | duplication | 232–235 | `js_round`-Familie mit drei Semantiken — Vereinheitlichung ist Verhaltensänderung an einer Kante, nicht reines Refactoring | 70 | korrigiert
57 | duplication | 312–318 | `VERSION_TTL` ist tot; `REVALIDATE_BACKOFF` dupliziert `item_status::*_MS` | 95 | bestätigt
58 | duplication | 503–513 | `build_hotkeys` in next_buy und hold.rs normalisieren dieselbe Regel getrennt (verschiedene Eingabe-Form) | 85 | neu
59 | duplication | 468–474 | `flex_target`/`manual_mode` existieren, werden im Live-Board aber inline nachgebaut | 80 | korrigiert
60 | duplication | 312–318 | `VERSION_TTL` ist tot; `REVALIDATE_BACKOFF` dupliziert `item_status`-Zahlenquelle | 95 | korrigiert
61 | duplication | 312–314 | Doppel-Konstante `REVALIDATE_BACKOFF` in next_buy und item_status | 85 | bestätigt
62 | duplication | 320–322 | `CatalogStatus`-Re-Export in next_buy.rs ist zweiter Name für `item_status::CatalogStatus` (Alias-Muster wie F11) | 60 | neu
63 | unused-export | 341 | `pub`-Sichtbarkeit ohne Produktaufrufer außerhalb der eigenen Datei/Crate (Sammel-Finding) | 85 | korrigiert
64 | unused-export | 341–354 | Weitere nur intern genutzte `pub`-Items (von Lauf 1 übersehen) | 80 | neu
65 | unused-export | 341 | Mehrere `pub`-Items der Scope-Dateien haben keinen Produktiv-Aufrufer außerhalb ihrer Datei | 80 | –

### `crates/companion-core/src/overlay/panels.rs` (26)

66 | architecture | 155–209 | Golden-Dispatcher liegt im Produktionsmodul | 85 | bestätigt
67 | architecture | 155–208 | Golden-Dispatcher und Test-only-Helfer im Produktionscode von panels.rs | 50 | korrigiert
68 | architecture | 155–208 | panels.rs — Golden-`dispatch` inkl. `finite_or_null` ist Testadapter im Produktions-`pub` | 55 | korrigiert
69 | dead-code | 84–86 | `panel_hold_visible` produktiv tot — einziger Aufrufer ist der Golden-Dispatcher, Prod-Zwilling existiert im Overlay-Gate | 95 | bestätigt
70 | dead-code | 83–86 | `panel_hold_visible` nur über den Golden-Dispatcher erreichbar, Produktion nutzt Gate-Logik | 85 | korrigiert
71 | duplication | 155–208 | Rein testgetriebenes `dispatch` + `finite_or_null` im Produktcode von panels.rs | 70 | bestätigt
72 | duplication | 146–154 | js_round mit drei Semantik-Varianten — panels/jungler weichen von JS Math.round ab | 70 | korrigiert
73 | duplication | 20–25 | Hold-Konfiguration dreifach implementiert, zwei gleichnamige HoldConfig-Typen | 80 | korrigiert
74 | duplication | 146–153 | `js_round` in acht Produktionsdateien plus einem Testhelfer, drei Semantiken, Kommentar in panels.rs falsch | 85 | korrigiert
75 | duplication | 14–25 | Zweites `HoldConfig`/`PanelPos`/`hold_config_for` in panels.rs, abweichend von prefs.rs (itemdiff-Sonderfall fehlt dort) | 85 | korrigiert
76 | duplication | 15–26, 66–81 | Zwillingstypen `PanelPos` und `HoldConfig` in `prefs.rs` vs. `overlay/panels.rs` | 65 | neu
77 | duplication | 20–24, 62–82 | Parallele `HoldConfig`/`hold_config_for` in panels.rs und prefs.rs (String-Modus vs. Enum) | 80 | korrigiert
78 | duplication | 64–81 | Zwei `hold_config_for`-Implementierungen mit abweichendem Verhalten (itemdiff) | 65 | korrigiert
79 | duplication | 47–62 | Drei verschiedene `js_round`-Semantiken und doppelte `js_min`/`js_max` — panels.rs nutzt die abweichende | 80 | korrigiert
80 | duplication | 63–80 | Zwei Implementierungen von holdConfigFor mit abweichender itemdiff-Regel | 75 | korrigiert
81 | duplication | 147–153 | `js_round` in mehreren Varianten mit zwei Semantiken | 75 | korrigiert
82 | duplication | 46–62 | `js_max` identisch in panels.rs und minimap_tool.rs, `js_min` mit anderer Signatur | 85 | bestätigt
83 | duplication | 46–62 | js_min/js_max identisch in panels.rs und minimap_tool.rs | 90 | bestätigt
84 | duplication | 47–61 | `js_min`/`js_max` (JS-NaN-Semantik) doppelt in panels und minimap_tool | 85 | korrigiert
85 | duplication | 13–18 | `PanelPos` doppelt definiert (panels.rs vs. prefs.rs), prefs-Zwilling inkl. Alias ohne Konsument | 90 | bestätigt
86 | duplication | 13–19 | Doppelter PanelPos-Typ in prefs.rs ohne jeden Verwender | 90 | neu
87 | duplication | 82–86 | panels::panel_hold_visible dupliziert PanelGate::hold_allows und hat nur Golden-Aufrufer | 90 | korrigiert
88 | quality | 155–208 | Golden-Dispatcher liegt im Produktionsmodul panels.rs | 80 | korrigiert
89 | quality | 146–153 | `js_round` in panels.rs mit falscher Doku und abweichender Rundung bei negativen Halbwerten | 85 | korrigiert
90 | unused-export | 84–89 | pub-Items ohne externe Produktnutzung nur für internes/Test-Routing (panel_hold_visible, HealView/view_from/drawables/outline_shadow, IDS/SPAWN_OFFSET/ASSUMPTION) | 85 | korrigiert
91 | unused-export | 84–86 | `panel_hold_visible` ist nur noch Golden-Dispatcher-intern | 90 | neu

### `crates/companion-core/src/overlay/relics.rs` (18)

92 | architecture | 220–232, 274–292 | relics.rs — zwei reine Übersetzungsschichten im Produktpfad (HealTimer→HealTimerRow mit Revalidierung; Geometry→RelicGeometry mit Punkt→Value→Punkt) | 60 | korrigiert
93 | architecture | 274–296 | Stringly-typed Round-Trip für die Geometrie der Heal-Relics | 35 | korrigiert
94 | duplication | 36–47 | m:ss-Labelbau mehrfach implementiert (relics/inhibitors/timers), jungler/format als floor-Varianten | 65 | korrigiert
95 | duplication | 36–47 | Gleiche ceil-m:ss-Familie in vier Modulen, relics::label_for nur im ≥60-Zweig deckungsgleich | 60 | korrigiert
96 | duplication | 187–194 | Doppelte Duplikat-ID-Logik in relics.rs | 75 | bestätigt
97 | duplication | 36–48 | m:ss-Zeitformat mehrfach gebaut; relics `label_for` ist die einzige Variante mit Blanko-Minuten unter 60 | 75 | korrigiert
98 | duplication | 285–295 | Anchor-zu-JSON-Abbildung doppelt (jscpd-Paar) | 88 | bestätigt
99 | duplication | 275–296 | `Geometry`-Anker-Konvertierung (BTreeMap<String, Point> → BTreeMap<String, Value>) dupliziert | 90 | bestätigt
100 | duplication | 187–196, 375–382 | Interne Duplicate-ID-Dedup-Schleife zweimal in relics.rs | 85 | bestätigt
101 | duplication | 287–293 | Geometry→Anker-Konvertierung identisch in relics.rs und inhibitors.rs (jscpd-Paar) | 90 | bestätigt
102 | duplication | 187–194 | Duplikat-Id-Dedup („doppelte Id streicht alle“) zweimal in relics.rs | 85 | bestätigt
103 | duplication | 160–162, 249 | Safe-Integer-Prüfung inline statt zentralem `js_safe_integer`; Magic Number mehrfach | 80 | korrigiert
104 | duplication | 21 | Relikt-Konstanten (92.5, „wiki-beam-2.5s“) als Literale in Backend, Core-Card und Overlay-Shell dupliziert | 85 | korrigiert
105 | quality | 19 | Überflüssige `pub`-Sichtbarkeit für nur modulinterne Items (relics.rs, skills.rs) | 70 | neu
106 | unused-export | 187–194 | Dedupe-by-id zweimal in relics.rs; `drawables`, `outline_shadow` und `view_from` nur intern genutzt | 60 | korrigiert
107 | unused-export | 24, 311, 363, 371 | relics.rs — `pub`-Sichtbarkeit ohne Produktkonsument außerhalb der Datei (SPAWN_OFFSET, outline_shadow, view_from, drawables u. a.) | 85 | korrigiert
108 | unused-export | 20 | Interne Helfer und Konstanten in relics.rs sind pub ohne externen Gebrauch | 75 | korrigiert
109 | unused-export | 20 | Nur intern genutzte `pub`-Positionen in relics.rs und timeline.rs öffentlich exportiert | 85 | korrigiert

### `crates/companion-core/src/overlay/skills.rs` (10)

110 | dead-code | 238–264 | `getSkillOrder`-Leser in companion-app nur von seinem eigenen Test genutzt (tot), Core-Fassung produktiv mit anderer Rückgabeform | 55 | korrigiert
111 | duplication | 266–275 | JS-Truthiness in companion-core mehrfach kopiert, obwohl kanonische Fassungen existieren | 90 | korrigiert
112 | duplication | 266–275 | js_truthy ist fünfmal implementiert | 92 | korrigiert
113 | duplication | 267–275 | `js_truthy` mehrfach definiert (zwei Varianten) im selben Crate | 90 | korrigiert
114 | duplication | 46–73 | Zweiter Name→Id-Resolver `champ_id` neben `ChampionTable` (gleiche Normalisierungs-Semantik, andere Datenquelle) | 60 | neu
115 | duplication | 266–275 | `js_truthy` in skills.rs ist eine Kopie der pub(crate)-Funktion in timeline.rs | 90 | korrigiert
116 | duplication | 267–275 | `js_truthy` in skills.rs kopiert — kanonische Version existiert in timeline.rs bzw. gehört nach overlay/mod.rs | 90 | korrigiert
117 | duplication | 267–275 | skills.rs — lokale `js_truthy`-Kopie statt vorhandenes `timeline::js_truthy` | 90 | bestätigt
118 | duplication | 137–139 | Overlay-Deckkraft-Fallback dreimal identisch gelesen | 75 | korrigiert
119 | duplication | 191–199 | `champion_name` in skills.rs ist eine Teilkopie von `js_string` (String/Number/Bool) | 55 | neu

### `crates/companion-core/src/overlay/timeline.rs` (16)

120 | architecture | 117–121 | `Timeline` ist ein Wrapper mit genau einem Feld | 35 | bestätigt
121 | dead-code | 56–64 | `Tone::class()` wird nur von einem Test genutzt | 65 | neu
122 | docs | 1–6 | Kommentare verweisen auf gelöschte `ui/`-JS-Dateien | 90 | korrigiert
123 | duplication | 410–418 | `js_truthy`/`truthy` ist ~10× kopiert (die drei jscpd-Paare des Scopes) | 85 | korrigiert
124 | duplication | 410–418 | JS-Truthiness-Helfer in acht Kopien, davon zwei mit Option-Signatur | 90 | korrigiert
125 | duplication | 421–428 | `js_round` ist achtfach kopiert (Produktion), in drei Varianten, plus eine Test-Kopie | 85 | korrigiert
126 | duplication | 421–428 | `js_round` in acht Kopien mit drei Semantikformen | 75 | korrigiert
127 | duplication | 410–418 | `js_truthy` ist fünffach kopiert — aber die timeline-Fassung wird extern genutzt | 85 | korrigiert
128 | duplication | 410–428 | `js_truthy`/`js_round` mehrfach — mit abweichender Semantik — im Overlay-Modulbaum kopiert | 90 | korrigiert
129 | duplication | 421–428 | `js_round` (JS `Math.round`) mehrfach kopiert — mit drei verschiedenen Rundungsregeln | 70 | korrigiert
130 | duplication | 301–324 | Map-/Queue-Gates mehrfach auf zwei Repräsentationen (raw `Value` vs. typisierte Structs) | 65 | korrigiert
131 | duplication | 396–407 | `strict_equals` dupliziert `augments::strict_eq` (JS-`===` über Option<&Value>) | 80 | neu
132 | duplication | 308–324 | `heal_context_allowed` rekonstruiert den Map12-Zweig von `timeline::context_allowed` | 70 | neu
133 | unused-export | 44 | Test-only bzw. nur intern genutzte pub-Items in timeline.rs und relics.rs (Sammelfund) | 65 | korrigiert
134 | unused-export | 44 | `pub`-Sichtbarkeit ohne externen Konsumenten — nur für `AXIS_WIDTH` tragfähig | 95 | korrigiert
135 | unused-export | 44 | `pub const AXIS_WIDTH` ohne jeden externen Aufrufer | 90 | bestätigt

### `crates/companion-core/src/overlay/timers.rs` (20)

136 | architecture | 113–156 | TimerRow-Ausgabe trägt JS-Parity-Felder und ein Separator-Element, das beide Produktions-Konsumenten verwerfen | 55 | korrigiert
137 | architecture | 114–162 | Oracle-/Golden-Only-Felder und nie konsumierte Varianten in den `TimerRow`-Typen | 80 | korrigiert
138 | architecture | 123–162 | Stringly-typed `cls`-Übersetzung zwischen `timers` und `timeline` statt typisierter Übergabe | 70 | korrigiert
139 | duplication | 434–521 | SR-Camp-Locator-Tabelle (12 Camps, Koordinaten, Labels) und Weltgröße 14850 doppelt gepflegt | 90 | korrigiert
140 | duplication | 431–521 | Map11-Camp-Locator-Tabelle doppelt (timers und jungle_route) | 90 | bestätigt
141 | duplication | 21–25 | m:ss-Formatter in mindestens sechs Varianten verstreut | 75 | korrigiert
142 | duplication | 298–307 | Rift-/Bridge-Kontext-Prädikat in drei Modulen, plus `map_number_matches` als vierte Kopie | 50 | korrigiert
143 | duplication | 158–160 | `finite`-Helfer ~8× kopiert — drei byte-identische `&Value`-Varianten | 60 | neu
144 | duplication | 57–85 | `MapFields`-Duplikattyp für `TimerLive::map_fields` — parallele Feldliste ohne Not | 75 | korrigiert
145 | duplication | 533–535 | Doppelte Map-/Modus-Gates — inkl. eines dritten, exakt doppelten Bridge-Gates (neu) | 40 | korrigiert
146 | duplication | 22–25 | `timers::clock_text` doppelt `inhibitors::format_label` (und fast `jungle_route::format_clock`) | 80 | korrigiert
147 | duplication | 22–25 | Drei `m:ss`-Uhrformatierer mit ceil/floor-Semantik (`clock_text` ×2, `format_clock`, plus Inline-Kopien) | 85 | korrigiert
148 | duplication | 533–535 | Map-Freigabe `mapNumber == mapId` in vier Varianten nachgebaut | 80 | neu
149 | duplication | 298–303 | SR-/Bridge-Queue-Gates teilen den Map/Modus/Queue-Kern nicht | 75 | korrigiert
150 | duplication | 523–529 | `world_point` dupliziert die Welt-zu-Karte-Umrechnung, die Größe 14850 steht viermal | 80 | neu
151 | duplication | 298–303 | sr/bridge-Kartenprüfung in timers.rs ohne mapNumber, `map_number_matches` identisch mit `timeline::map_allowed` | 40 | korrigiert
152 | duplication | 22–27 | Zweites `clock_text` mit abweichender Rundungssemantik in `jungler.rs` | 80 | neu
153 | duplication | 523–529 | Map11-Weltgröße 14850 dreifach hartkodiert, Projektion dreifach | 90 | korrigiert
154 | duplication | 524–529 | Weltgröße 14850 dreifach als Magic Number (statt `MAP11_WORLD_SIZE`) | 70 | neu
155 | duplication | 336–363 | Drachen-/Baron-Respawnzeiten doppelt zwischen Backend und Core | 55 | korrigiert
