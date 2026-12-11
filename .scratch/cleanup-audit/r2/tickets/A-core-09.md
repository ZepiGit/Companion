# Ticket A-core-09

## Owned paths
- `crates/companion-core/src/overlay/wards.rs`
- `crates/companion-core/src/overlay_cards.rs`
- `crates/companion-core/src/overlay_cards/card.rs`
- `crates/companion-core/src/overlay_cards/control.rs`
- `crates/companion-core/src/overlay_cards/hold.rs`
- `crates/companion-core/src/overlay_cards/illustration.rs`
- `crates/companion-core/src/overlay_cards/jungle.rs`
- `crates/companion-core/src/overlay_cards/loadscreen.rs`
- `crates/companion-core/src/overlay_cards/model.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-09.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-09.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (180 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/overlay/wards.rs` (7)

1 | architecture | 30 | `wards.rs` exportiert Konstanten und Tick-Felder weiter als nötig | 85 | korrigiert
2 | architecture | 30–35 | Item-IDs als `f64` in `wards.rs` (JS-Port-Artefakt, D-71) — korrigierte Fassung von Lauf-1-F8 | 65 | korrigiert
3 | docs | 2 | Veraltete Verweise auf gelöschte `ui/`-Dateien, fehlendes `tools/oracle/` und Ticketnummer in Kommentaren | 95 | korrigiert
4 | duplication | 97–134 | Inventar-Validierung (id/count/slot, Ganz-Inventar-„unbekannt“) zweimal implementiert | 70 | bestätigt
5 | duplication | 106–134 | Inventar-Parser für Kontrollwards und Item-Diff sind parallel implementiert – mit weiteren Abweichungen als in Lauf 1 | 50 | korrigiert
6 | duplication | 330–358 | Wartezustands-Kette (`trackable` → `inventory_known`) in `cell_of` und `label_of` doppelt | 85 | bestätigt
7 | unused-export | 30 | `CONTROL_WARD_ID` ist `pub` ohne Konsumenten außerhalb der eigenen Datei | 85 | neu

### `crates/companion-core/src/overlay_cards.rs` (1)

8 | docs | 1 | Veraltete Doku-Verweise auf gelöschte `ui/*.js` und fehlendes `tools/oracle/`; falscher `mode`-Parameter in Doc | 90 | bestätigt

### `crates/companion-core/src/overlay_cards/card.rs` (10)

9 | architecture | 15–23 | `External`-Wrapper hat genau einen produktiven Konstruktor und einen Konsumenten | 70 | korrigiert
10 | architecture | 46–55 | `CardView` führt denselben Fehlerwert dreimal (`error`, `failed_title`, `failed`) | 95 | bestätigt
11 | architecture | 79–108 | Wiederholtes begin/finish-Ticket-Muster für Schreibvorgänge (Architektur-Beobachtung) | 25 | korrigiert
12 | dead-code | 55 | `CardView.external` wird nur in Tests gelesen | 70 | korrigiert
13 | dead-code | 55 | `CardView.external` wird nur im Oracle-Test gelesen, nicht im Produktcode | 70 | korrigiert
14 | duplication | 42–43 | CardView führt drei identische Fehler-Felder | 90 | bestätigt
15 | duplication | 39–55 | `CardView` trägt dieselbe Fehlerinformation dreimal (`error`, `failed_title`, `failed`) | 85 | korrigiert
16 | duplication | 39–56 | `CardView` führt drei identische Fehler-Bools (`error`, `failed`, `failed_title`) | 85 | korrigiert
17 | quality | 42–54 | Drei identische Fehlerfelder in `CardView` (`error`, `failed_title`, `failed`) | 90 | bestätigt
18 | quality | 42 | `CardView` hat drei Felder mit identischem Wert (`error`, `failed_title`, `failed`) | 75 | korrigiert

### `crates/companion-core/src/overlay_cards/control.rs` (20)

19 | architecture | 24–30 | `ActionKind::command()` nur in Tests, Produktion mappt parallel auf `CommandName` | 55 | korrigiert
20 | architecture | 25–31 | `ActionKind::command()` ist produktiv tot — die App mappt selbst auf `CommandName` | 85 | bestätigt
21 | dead-code | 114–117 | `ControlModel::preview_on()` ist produktiv tot (neu) | 90 | neu
22 | dead-code | 67 | `ControlsView.minimap_disabled` wird in der Produktion nicht gelesen | 75 | korrigiert
23 | dead-code | 114–117 | Ungenutzter Getter `preview_on()` an `ControlModel` (`Default`-Impl dagegen notwendig) | 95 | korrigiert
24 | dead-code | 114–117 | `ControlModel::preview_on()` ohne Aufrufer | 95 | bestätigt
25 | dead-code | 63–68 | `ControlsView::minimap_disabled` wird produktiv nie gelesen — nur die Goldens projizieren es (neu) | 80 | neu
26 | dead-code | 115–117 | Ungenutzter pub-Accessor `ControlModel::preview_on()` | 95 | bestätigt
27 | dead-code | 115–117 | Toter Getter `ControlModel::preview_on()` | 95 | bestätigt
28 | dead-code | 115–117 | `ControlModel::preview_on()` ohne Aufrufer | 95 | bestätigt
29 | docs | 1–4 | Kommentare verweisen auf entfernte Datei ui/overlay-cards.js | 85 | korrigiert
30 | duplication | 24–38 | `ActionKind::command()`/`args()` duplizieren den IPC-Vertrag; dritte Abbildung in der App | 85 | korrigiert
31 | duplication | 23–31 | Draht-Commandnamen für Move/Preview stehen zusätzlich als String-Literale in core und im Desktop-Host (`ActionKind::command`) | 65 | korrigiert
32 | duplication | 25–31 | `ActionKind::command()` dupliziert die IPC-Namen — produktiv tot | 90 | korrigiert
33 | duplication | 23–30 | `ActionKind::command()` nur in Tests, dupliziert die IPC-Zuordnung der App | 65 | korrigiert
34 | duplication | 24–30 | Command-Namen für Overlay-Aktionen doppelt: `ActionKind::command()` im Core und `CommandName` im IPC | 78 | korrigiert
35 | duplication | 66–67 | `ControlsView.minimap_disabled` ungelesen, Regel in der App dupliziert | 75 | korrigiert
36 | frontend | 67–68 | Tote/redundante Felder `minimap_disabled` und `relic_open_disabled` in `ControlsView` | 90 | korrigiert
37 | test-redundancy | 67 | `ControlsView.minimap_disabled` wird nur von Tests gelesen, die Produktion berechnet denselben Wert neu | 70 | korrigiert
38 | unused-export | 25–32 | `ActionKind::command()` nur von Tests genutzt und dupliziert den IPC-Wahrheitsstand | 70 | neu

### `crates/companion-core/src/overlay_cards/hold.rs` (15)

39 | architecture | 46–48 | Zwei `hold_config_for`-Implementierungen mit itemdiff-Regel nur auf einer Seite; Overlay-Gate kompensiert | 55 | korrigiert
40 | architecture | 20–26 | `HoldDoc` speichert denselben Inhalt zweimal (`object` + `parsed`) | 75 | bestätigt
41 | dead-code | 67–91 | Hold-Zeilen-Kette in Produktion unerreichbar, App rechnet dasselbe selbst | 80 | bestätigt
42 | duplication | 14 | Zwei `HoldConfig`/`hold_config_for`-Implementierungen mit divergierender itemdiff-Regel | 85 | korrigiert
43 | duplication | 103–120, 167–185 | Regel „next == previous ⇒ ungebunden“ vierfach implementiert, zwei gleichnamige `build_hotkeys` | 90 | bestätigt
44 | duplication | 14 | Zwei `HoldConfig`-Typen und zwei `hold_config_for` mit divergierender itemdiff-Regel | 75 | bestätigt
45 | duplication | 69–92 | `hold_rows()`/`HoldRowState`/`model::rows()` ohne Prod-Aufrufer — App leitet selbst ab | 90 | korrigiert
46 | duplication | 103–122 | `build_hotkeys` in hold.rs dupliziert `BuildHotkeys::normalized` + next_buy-Leser (+ identische `sanitized_for_write`) | 90 | korrigiert
47 | duplication | 101–124 | `build_hotkeys` dreifach implementiert | 55 | bestätigt
48 | duplication | 103–124 | Hotkey-Parser `buildHotkeys_v1` mehrfach implementiert | 70 | bestätigt
49 | duplication | 103–122 | `hold::build_hotkeys` dupliziert `BuildHotkeys::normalized` aus `prefs.rs` | 90 | korrigiert
50 | duplication | 103–122 | `hold::build_hotkeys` dupliziert die Normalisierung aus prefs/next_buy — mit semantischer Fußnote | 70 | korrigiert
51 | duplication | 118–122 | Regel „nächste Taste gleich vorherige Taste ist unbelegt“ mehrfach implementiert | 60 | korrigiert
52 | duplication | 167–182 | Hotkey-Schreibregel in `hotkey_change` dupliziert `BuildHotkeys::sanitized_for_write` | 80 | bestätigt
53 | quality | 22–27 | `HoldDoc` hält dasselbe JSON-Dokument zweimal | 85 | bestätigt

### `crates/companion-core/src/overlay_cards/illustration.rs` (25)

54 | architecture | 130–132 | `Illustration`-Wrapper ohne jede Invariante | 85 | bestätigt
55 | architecture | 134–135 | `VIEW_BOX`/`SVG_CLASS` sind Render-Konstanten der App, keine Core-Modelldaten | 80 | bestätigt
56 | architecture | 231–245 | `skeleton()` bekommt redundanten Kind-Parameter und einen wirkungslosen Dummy-String | 85 | korrigiert
57 | dead-code | 75–106 | `Kind::ALL` und `Kind::id()` nur vom Golden-Test genutzt | 85 | bestätigt
58 | dead-code | 75–107 | `Kind::ALL` und `Kind::id()` nur von Tests genutzt, id-Strings doppelt zur Registry | 85 | korrigiert
59 | dead-code | 74–106 | `Kind::ALL` und `Kind::id()` nur von Tests genutzt, Mapping dupliziert `CardDef.id` | 55 | korrigiert
60 | docs | 1–2 | Provenienz-Kommentar verweist auf gelöschtes `ui/overlay-cards.js` | 85 | korrigiert
61 | docs | 1–2 | Modul-Doku als Gegenwart formuliert, Quelle ui/overlay-cards.js existiert nicht mehr | 65 | korrigiert
62 | duplication | 303–308 | Legenden-Zeile "location" 11-fach kopiert | 90 | korrigiert
63 | duplication | 303 | Legende „location“ elfmal identisch kopiert in `illustration.rs` | 85 | bestätigt
64 | duplication | 303–308 | Die „location“-Legende (Zeile 0) ist 11-mal kopiert statt ein `Builder`-Helper | 95 | korrigiert
65 | duplication | 303–307 | Identische Location-Legende in elf der zwölf Illustrationen | 90 | bestätigt
66 | duplication | 303–308 | Elfmal identische Location-Legende von Hand wiederholt | 90 | korrigiert
67 | duplication | 75–90 | Fünf parallele Kind-Tabellen (ALL, id/anchor-Match, Dispatch-Match, skeleton-Literale) lassen sich auf eine Tabelle zusammenführen | 78 | korrigiert
68 | duplication | 91–107 | `Kind::id()` dupliziert die Registry-IDs und ist nur noch vom Test benutzt | 92 | bestätigt
69 | duplication | 86–120 | `Kind::id()` dupliziert die Card-IDs der Registry; `anchor()` wiederholt sie mit Präfix | 60 | korrigiert
70 | duplication | 481–510 | Zwei datengetriebene Zeichenfunktionen sind von Hand ausgerollt (Loadscreen-Spalte, Ward-Zellen) | 70 | korrigiert
71 | frontend | 362 | Klasse `preview-muted` ohne CSS-Regel — Trennlinien im ItemDiff-Bild unsichtbar | 75 | neu
72 | quality | 305 | Legend-Aufruf "location" 11× kopiert | 40 | bestätigt
73 | quality | 137–141 | `legend_key!`-Makro verbirgt i18n-Schlüssel vor der Textsuche im Produktivcode | 50 | korrigiert
74 | quality | 362 | Klasse `preview-muted` ist in keinem CSS definiert – zwei Linien werden nie gestylt | 90 | korrigiert
75 | quality | 292 | Klasse `preview-text` (19 Stellen) hat keine CSS-Regel – nur durch Element-Default gedeckt | 90 | neu
76 | unused-export | 75–105 | `Kind::ALL` und `Kind::id()` in illustration.rs sind reine Test-APIs | 85 | korrigiert
77 | unused-export | 75–88 | Kind::ALL und Kind::id() nur im Integrationstest, id() dupliziert CARDS-IDs | 80 | korrigiert
78 | unused-export | 75–124 | Kind-Tabellen parallel geführt; `ALL` und `id()` sind reine Test-API | 85 | korrigiert

### `crates/companion-core/src/overlay_cards/jungle.rs` (44)

79 | architecture | 139–141, 494–530 | Duplizierte JS-Formatierung (`format`/`tr`, `js_number`) und triviale Weiterreich-Wrapper | 85 | korrigiert
80 | architecture | 127–226 | Zwei Portierungen von `createController` mit gleicher Revisions- und Uhrlogik | 45 | korrigiert
81 | architecture | 139–141 | Triviale Weiterreich-Wrapper `message_of` und `boolean` | 80 | korrigiert
82 | architecture | 483–492 | `Inputs` wird in `model.rs` viermal inline gebaut statt über den vorhandenen `inputs()`-Helfer | 65 | korrigiert
83 | dead-code | 135–136 | `jungle::Controller::emissions()` ist ohne Aufrufer | 90 | korrigiert
84 | dead-code | 136–137 | `Controller::emissions()` und Zähler-Feld ohne Aufrufer | 85 | bestätigt
85 | dead-code | 136 | `Controller::emissions` zählt ohne Leser | 92 | korrigiert
86 | dead-code | 136, 170–172 | Toter Emissions-Zähler des Controllers (JS-Listener-Erbe, durch `signature()` ersetzt) | 95 | bestätigt
87 | dead-code | 135–137 | Controller::emissions() und Zähler ohne Aufrufer | 90 | bestätigt
88 | docs | 2–3 | Doc-Kommentare verweisen auf gelöschte `ui/`-Dateien | 75 | bestätigt
89 | duplication | 139–141 | Lokale `format`/`tr`-Helfer in `jungle.rs` duplizieren `jungler_page::fill/tr`; `message_of` ist ein Identitäts-Wrapper | 88 | korrigiert
90 | duplication | 492–530 | format() in jungle.rs dupliziert fill()/tr() aus jungler_page.rs | 80 | bestätigt
91 | duplication | 494–530 | Zwei Implementierungen des `{name}`-Platzhalterersatzes (`format`/`fill`) plus zwei `tr`-Wrapper | 90 | korrigiert
92 | duplication | 492–531 | `format()`/`tr()` in jungle.rs duplizieren `fill()`/`tr()` aus jungler_page.rs | 85 | korrigiert
93 | duplication | 494–530 | Template-Formatierer `format`/`fill` doppelt implementiert (jungle.rs vs jungler_page.rs) | 90 | bestätigt
94 | duplication | 494–530 | Template-Füllfunktion (`format`/`fill` + `tr`) zweimal implementiert | 90 | korrigiert
95 | duplication | 492–530 | `{name}`-Ersetzung und `tr`-Wrapper doppelt (`format`/`fill`) | 90 | korrigiert
96 | duplication | 18 | `is_game_live` samt `GAME_STALE_MS`/`LIVE_STATUSES` dreifach vorhanden | 85 | bestätigt
97 | duplication | 18 | Live-Status-Prädikat (`is_game_live`, `LIVE_STATUSES`, 15-s-Stale) in zwei Controllern kopiert | 85 | korrigiert
98 | duplication | 18 | Duplizierte `is_game_live`-Regel und Stale-/Status-Konstanten (jungle.rs ↔ jungler_page.rs) | 85 | korrigiert
99 | duplication | 18 | Jungle-Snapshot: `is_game_live`, `LIVE_STATUSES` und `GAME_STALE_MS` dreifach | 85 | korrigiert
100 | duplication | 330–332 | `finite`-JSON-Helfer mehrfach identisch implementiert | 95 | bestätigt
101 | duplication | 437–457 | `ClientRect` (jungle.rs) ist ein weiterer `{x,y,width,height}`-Typ im selben Crate | 60 | korrigiert
102 | duplication | 437–455 | `ClientRect` dupliziert `minimap::Rect` samt Validierung | 70 | korrigiert
103 | duplication | 435–455 | `overlay_cards::jungle::ClientRect` dupliziert `minimap::Rect` | 60 | korrigiert
104 | duplication | 389–390 | Kalibrierungs-Pruning „höchstens 20 Einträge“ doppelt (jungle.rs vs minimap_layer.rs) | 60 | korrigiert
105 | duplication | 344 | Frame-Grenzen 64–1200 px in `validate_proposal` getrennt von `valid_reference`/`valid_frame` codiert | 70 | neu
106 | duplication | 330–332 | `finite(Option<&Value>)` mehrfach identisch implementiert | 85 | korrigiert
107 | duplication | 330–332 | `finite`-Helfer in fünf identischen JSON-Kopien (plus Option-Variante) | 85 | korrigiert
108 | duplication | 343–346 | Gültigkeitsregel für Kalibrier-Rechtecke (64–1200 px, Ursprung ≥ 0) an vier Stellen | 70 | korrigiert
109 | duplication | 330–332 | Helper finite() in mehreren Modulen definiert | 85 | korrigiert
110 | duplication | 18 | `is_game_live` samt `LIVE_STATUSES`/`GAME_STALE_MS` ist in jungler_page.rs dupliziert | 60 | neu
111 | duplication | 21–22 | Zwei Persistenz-nahe Konstantenpaare unabhängig definiert (LOST_AFTER_*, SCALE/OFFSET-Bounds) | 75 | korrigiert
112 | duplication | 330–332 | `finite(Option<&Value>)` und kleine JSON-Helfer in jungle.rs lokal nachgebaut statt `rec_model::finite` | 90 | korrigiert
113 | duplication | 170–173 | `Controller::emissions()` ohne externen Produktaufrufer, `emissions`-Zähler nur intern gepflegt | 60 | neu
114 | quality | 139–141 | Triviale Wrapper (`message_of`, `boolean`, `read`) und doppelter Match-Arm | 65 | korrigiert
115 | quality | 139–141 | Dünne interne Wrapper `message_of` und `boolean` | 70 | korrigiert
116 | quality | 20–22 | Öffentliche Items ohne externen Aufrufer (`LOST_AFTER_*`, `JungleSettings::sync`) | 70 | korrigiert
117 | quality | 20–22 | Zwei pub-Konstanten nur in der eigenen Datei genutzt | 85 | bestätigt
118 | unused-export | 21–22, 336, 373, 605 | Reine Test-/Oracle-API als `pub` exponiert (`validate_proposal`, `confidence_percent`, `sync`, `LOST_AFTER_*`) | 85 | korrigiert
119 | unused-export | 21–22 | Öffentliche `LOST_AFTER_MIN/MAX` (10–30) ohne Außennutzung, Namensgleichheit mit privaten Werten (10–300) | 90 | bestätigt
120 | unused-export | 21–22 | Sichtbarkeiten überzogen: `JungleSettings::sync`, `Signature`-Alias (innen genutzt), `LOST_AFTER_MIN/MAX` | 90 | korrigiert
121 | unused-export | 572–574 | `JungleSettings::proposal()` hat keinen Produktaufrufer – nur Tests (inkl. `#[cfg(test)]` in der App) lesen ihn | 80 | neu
122 | unused-export | 112 | pub-Sichtbarkeit ohne externen Nutzer (Signature, JungleSettings::view/render/sync) | 60 | neu

### `crates/companion-core/src/overlay_cards/loadscreen.rs` (21)

123 | architecture | 53–58, 143–151, 175–179 | Redundantes `request`-Flag im Live-Zustand (aus `busy` ableitbar) | 85 | korrigiert
124 | architecture | 52–61 | `Live.hydrated` ist redundant zu `Live.enabled.is_some()` | 85 | bestätigt
125 | dead-code | 40–49 | `LiveWrite::command()` wird nur vom Test benutzt und dupliziert die Command-Auswahl der Produktion | 65 | korrigiert
126 | dead-code | 41–49 | `LiveWrite::command()` nur von Tests genutzt, Prod bildet die IPC-Namen separat ab | 75 | neu
127 | duplication | 289–295 | `js_number`-Stringform (`String(number)` mit `-0`→`0`) mehrfach statt einmal in `format.rs` | 90 | korrigiert
128 | duplication | 289–295 | `loadscreen::js_number` ist eine zweite Kopie von `callouts::js_number`; nahe an `format::js_number_string` | 70 | korrigiert
129 | duplication | 40–49 | Befehlsnamen für Loadscreen-Live-Schalter doppelt gepflegt | 50 | korrigiert
130 | duplication | 287–295 | JS-`String(number)` für Labels dreifach implementiert (`js_number` vs. `js_number_string`) | 85 | korrigiert
131 | duplication | 42–49 | `LiveWrite::command()` hardcodiert IPC-Namen, wird nur von Tests genutzt | 85 | bestätigt
132 | duplication | 287–295 | `js_number` mit identischem Körper in zwei Modulen (plus `-0`-Normalisierungen an zwei weiteren Stellen) | 90 | korrigiert
133 | duplication | 42–48 | `LiveWrite::command()` dupliziert die IPC-Wahrheit und wird produktiv nicht genutzt | 90 | neu
134 | duplication | 287–295 | `js_number` (String-Form mit −0-Regel) zweimal identisch implementiert | 85 | korrigiert
135 | duplication | 33–48 | `LiveWrite::command()` gibt IPC-Namen als String zurück, die App mappt parallel auf `CommandName` | 85 | korrigiert
136 | duplication | 302–306 | `loadscreen::read` ist ein reiner Durchreicher auf `Calibration::from_pref` | 95 | bestätigt
137 | duplication | 289–295 | `loadscreen::js_number` dupliziert `format::js_number_string` – und Kopien in `callouts.rs` (+ `-0`-Normalisierung an zwei weiteren Stellen) | 88 | korrigiert
138 | duplication | 268–285 | Kalibrier-Grenzen (Skala 25–200, Versatz −50–50) in zwei Modulen | 70 | korrigiert
139 | duplication | 275–283 | Kalibrierungs-Grenzen (25–200 / ±50) zweimal literal definiert | 80 | bestätigt
140 | duplication | 276–285 | Kalibrierungsgrenzen (Skala 25–200, Versatz −50 bis 50) doppelt als Literale | 80 | bestätigt
141 | duplication | 275–285 | Kalibrierungs-Wertebereiche stehen zweimal (Reader-Literale und UI-Konstanten) | 60 | bestätigt
142 | quality | 79–81 | Triviale Wrapper boolean/message_of ohne Mehrwert | 90 | korrigiert
143 | unused-export | 40–48 | `LiveWrite::command()` wird produktiv nie benutzt – die App baut den Command-Namen selbst | 95 | bestätigt

### `crates/companion-core/src/overlay_cards/model.rs` (37)

144 | architecture | 94–100 | `StorageEffects.poll_keys` wird von keinem Produktionsaufrufer gelesen — tote Rückgabeschicht | 90 | korrigiert
145 | architecture | 56–78 | Gemischte Fassade — Pass-through-Delegatoren neben offenen pub-Teilobjekten | 70 | korrigiert
146 | architecture | 66 | Magische Card-Index-Konstanten duplizieren die `CARDS`-Ordnung der Registry | 80 | korrigiert
147 | dead-code | 94–99 | `StorageEffects.poll_keys` wird von der Produktion nie gelesen | 65 | korrigiert
148 | dead-code | 93–99 | StorageEffects.poll_keys im Produktivpfad ohne Verbraucher | 90 | korrigiert
149 | dead-code | 94–99 | `StorageEffects.poll_keys` wird außerhalb der Core-Modultests nie gelesen | 85 | korrigiert
150 | dead-code | 96–99 | `StorageEffects.poll_keys` wird produktiv nie gelesen — totes Rückgabefeld von `storage_changed` | 90 | neu
151 | dead-code | 712–715 | Tote Export-Funktion `rows()` — kein Aufrufer im gesamten Repo | 95 | korrigiert
152 | dead-code | 712–715 | `pub fn rows()` hat keinen Aufrufer im gesamten Repo | 90 | neu
153 | dead-code | 712–715 | `rows()` ohne Aufrufer | 95 | bestätigt
154 | dead-code | 713–715 | `model::rows` ist komplett ungenutzt (kein Aufrufer irgendwo) | 95 | bestätigt
155 | dead-code | 712–715 | `OverlayModel::rows()` ohne jeden Aufrufer | 95 | bestätigt
156 | duplication | 257–267 | `Inputs`-Literal vierfach kopiert statt vorhandener Helfer `inputs()` benutzt | 95 | korrigiert
157 | duplication | 257–340 | Jungle-`Inputs` wird in `model.rs` viermal von Hand gebaut, obwohl es den Helfer `inputs()` gibt | 95 | korrigiert
158 | duplication | 257–340 | Vier Kopien der `Inputs`-Konstruktion (jungle-Settings-Binder) in `model.rs` | 85 | bestätigt
159 | duplication | 258–267 | Vierfach duplizierte `Inputs`-Konstruktion in den JungleSettings-Durchreichern (jscpd-Treffer, Helfer existiert bereits) | 95 | korrigiert
160 | duplication | 257–337 | Inputs-Literal fünfmal dupliziert, obwohl Helfer `inputs()` existiert | 90 | korrigiert
161 | duplication | 257–336 | Fünffach kopierter `Inputs`-Literal in OverlayModel-Methoden | 95 | bestätigt
162 | duplication | 257–268 | Vierfach duplizierter `Inputs`-Aufbau im Jungle-Binder | 100 | korrigiert
163 | duplication | 257–337 | Inputs-Konstruktion fünfmal dupliziert | 85 | korrigiert
164 | duplication | 647–655 | Opacity-Lesen (`overlayOpacity_v1`, Default 55) in zwei Varianten mit abweichender Randsemantik | 80 | korrigiert
165 | duplication | 626–629 | i18n-Fallback „Supplemental-Table zuerst, dann Dictionary" existiert zweimal (`model::label` vs. `settings::text`) | 85 | korrigiert
166 | duplication | 632–655 | Drei Opacity-Leser mit divergierender Defaults-Semantik und dreifachem 55-Literal | 85 | korrigiert
167 | duplication | 721–723 | Test-Helfer `store()` ist datei-lokal dupliziert (jscpd-Paar mit `live_board/dashboard.rs`) | 75 | korrigiert
168 | duplication | 472–477 | Vorschau-Kopf (Illustration + Beispielhinweis + Titel + Beschreibung) zweimal ausgeschrieben | 45 | korrigiert
169 | duplication | 472–475 | Kleine Textgerüst- und Test-Helfer-Duplikate | 45 | korrigiert
170 | quality | 270–282 | render_settings liefert einen SettingsView, den alle Aufrufer verwerfen | 85 | korrigiert
171 | unused-export | 712–715 | model::rows() ohne Aufrufer | 95 | bestätigt
172 | unused-export | 711–715 | Öffentliches `rows()` ohne jeden Aufrufer | 98 | bestätigt
173 | unused-export | 713–715 | `pub fn rows()` in `model.rs` hat keinen Aufrufer; die App liest Hold-Daten direkt | 96 | bestätigt
174 | unused-export | 342 | Überbelichtete `pub`-Sichtbarkeit interner Helfer und Felder (Sammel-Finding) | 85 | korrigiert
175 | unused-export | 170–173 | Nur von Tests benutzte `pub`-Methoden `render_preview` und `confirmed_update` auf der Fassade | 85 | neu
176 | unused-export | 342 | pub-Sichtbarkeit für nur dateiintern (plus Unit-Tests der eigenen Datei) genutzte Items | 95 | neu
177 | unused-export | 671–685 | Vier `pub`-Items in `model.rs`/`preflight.rs` werden nur crate-intern genutzt — `pub` ohne Konsumenten | 95 | korrigiert
178 | unused-export | 342 | `pub`-Sichtbarkeiten über den tatsächlichen Nutzungsbereich hinaus (`svg_text`, `overlay_bg_color`, `opacity_percent`, `modules_on`, `polled_keys`) | 85 | neu
179 | unused-export | 342 | Sechs nur crate-intern genutzte Funktionen sind `pub` statt `pub(crate)` (inkl. `preflight()`-Freifunktion) | 90 | korrigiert
180 | unused-export | 342 | Pub-Items mit ausschließlich internem bzw. sibling-internem Gebrauch | 85 | korrigiert
