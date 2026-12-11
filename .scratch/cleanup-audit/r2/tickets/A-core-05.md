# Ticket A-core-05

## Owned paths
- `crates/companion-core/src/live_board/mayhem.rs`
- `crates/companion-core/src/live_board/next_buy.rs`
- `crates/companion-core/src/live_board/panel.rs`
- `crates/companion-core/src/live_board/script.rs`
- `crates/companion-core/src/meta_chain.rs`
- `crates/companion-core/src/minimap.rs`
- `crates/companion-core/src/overlay/app_locale.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-05.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-05.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (173 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/live_board/mayhem.rs` (29)

1 | dead-code | 39–47 | `MayhemView.renders` ist ein nur von Tests gelesener Diagnostik-Zähler | 90 | korrigiert
2 | dead-code | 44–45 | `MayhemView.renders` wird produktiv nicht gelesen | 85 | bestätigt
3 | duplication | 290–308 | JS-`Number()`-Coercion vierfach in companion-core (drei identisch, eine Superset-Variante) | 85 | korrigiert
4 | duplication | 289–306 | JS-`Number()`-Helfer in fünf Varianten kopiert | 90 | korrigiert
5 | duplication | 290–308 | Wortgleiche `number()`-Helfer in mayhem.rs, rec_model/matchups.rs und trends/view.rs (jscpd-Klon, 19 Zeilen) | 95 | korrigiert
6 | duplication | 69–78 | `LolData.modeLabel` viermal implementiert (mayhem, rec_model/head, profile_history, trends) | 90 | bestätigt
7 | duplication | 68–78 | Modus-Label-Tabelle viermal vorhanden | 85 | korrigiert
8 | duplication | 69–78 | Queue-Modus-Label (RIFT/ARAM/MAYHEM/ARENA → queue.*) viermal gleich, einmal abweichend | 85 | korrigiert
9 | duplication | 290–306 | JS-Number()-Koerzion mehrfach implementiert (nur 3 Kopien identisch; session.rs weicht ab) | 85 | korrigiert
10 | duplication | 69–78 | `mode_label` (queue.rift/aram/mayhem/arena/unknown) vierfach implementiert | 95 | korrigiert
11 | duplication | 290–308 | `number()` (JS `Number(value)`) wortgleich in mayhem.rs und rec_model/matchups.rs; weitere Varianten in draft/trends/items/profile_history | 92 | korrigiert
12 | duplication | 289–308 | Doppelte JS-`Number()`-Implementierung in `mayhem.rs` (jscpd-Klonpaar) | 94 | bestätigt
13 | duplication | 289–308 | Eigenes `Number()` in mayhem.rs dupliziert den vorhandenen `number_or_zero`-Helfer | 85 | korrigiert
14 | duplication | 69–79 | `mode_label` dreifach implementiert (mayhem, rec_model/head, profile_history/row) | 80 | korrigiert
15 | duplication | 289–306 | `number()` (JS `Number(x)`-Port) ist in zwei Dateien identisch | 90 | korrigiert
16 | duplication | 289–306 | JS-`Number()`-Helfer doppelt | 90 | korrigiert
17 | duplication | 290–308 | JS `Number(value)` als private Kopie in mayhem = rec_model/matchups, mit weiteren abweichenden Fassungen | 85 | korrigiert
18 | duplication | 95–107 | GameId-Stringifizierung in mayhem::picked ist Copy von board::augment_picks | 90 | bestätigt
19 | duplication | 68–78 | Queue-Modus-Beschriftung (RIFT/ARAM/MAYHEM/ARENA → queue.*) viermal implementiert | 85 | korrigiert
20 | duplication | 68–78 | `mode_label` (Queue-Modus → i18n-Schlüssel) existiert dreimal | 85 | korrigiert
21 | duplication | 95–107 | `gameId`-Textnormalisierung (`"null"`/`"undefined"`/Zahl→String) doppelt in `picked` und `board.rs` | 70 | neu
22 | duplication | 151–156 | Mayhem `picked()`/`offer()`: identisches Rows-Commit-Muster (epoch/render) zweimal in einer Datei | 85 | bestätigt
23 | duplication | 93–107 | gameId-Textvergleich doppelt | 80 | korrigiert
24 | duplication | 151–156 | Zeilen-Set-Block im Mayhem-Modul doppelt | 85 | korrigiert
25 | duplication | 151–156 | Zeilenersetzung mit Epoch-Zähler zweimal in mayhem.rs | 75 | korrigiert
26 | quality | 194–212 | `expect` im Angebotspfad von `mayhem::offer` | 60 | korrigiert
27 | quality | 173 | `mayhem::offer` klont den Live-Payload und die Choice-Liste je Tick | 20 | korrigiert
28 | quality | 172–190 | `mayhem::offer` klont den gesamten Live-Payload, um ein Feld zu überschreiben | 90 | bestätigt
29 | unused-export | 61–79, 93, 161–172 | Überweite `pub`-Sichtbarkeit für crate-interne Items der drei Dateien | 80 | korrigiert

### `crates/companion-core/src/live_board/next_buy.rs` (21)

30 | docs | 61–64 | `NextBuyView.renders` — Doku nennt eine Retry-Rolle, die `icon_sets` hat; Feld ist trotzdem Golden-relevant | 80 | korrigiert
31 | duplication | 112–118 | Next-Buy: `legal()`, Gold-Fortschrittsformel und Item-Icon-Fallback doppelt zu Overlay-Preview bzw. Panel | 85 | bestätigt
32 | duplication | 122–149 | `live_build_label` dupliziert die Favorit/Aktiv-Auswahl aus `overlay::next_buy` | 80 | korrigiert
33 | duplication | 122–145 | Favorit-vor-aktiv-Auswahl dreifach, `js_truthy` mehrfach | 65 | korrigiert
34 | duplication | 112–118 | `legal`, Icon-URL-Fallbackkette und Prozent-Clamp als Mikro-Duplikate entlang der Next-Buy-Kette | 88 | korrigiert
35 | duplication | 122–148 | Favorit-vor-Aktiv-Build-Auswahl mehrfach ausgeschrieben (plus `js_truthy`/`truthy`-Kopien) | 55 | korrigiert
36 | duplication | 122–148 | `live_build_label` wiederholt die `perChamp`-/`fav`-/`active`-Kette aus `overlay::next_buy` | 60 | korrigiert
37 | duplication | 221–236 | Komponentenstatus und Fortschritt doppelt zur Overlay-Vorschau | 65 | korrigiert
38 | duplication | 112–118 | Helfer `legal` und Icon-Kette dupliziert – `item_allowed` existiert bereits | 85 | korrigiert
39 | duplication | 160–170 | Manuelles Ziel in der Karte umgeht `resolve_target` — Abweichung durch Board-Pass aber weitgehend maskiert | 50 | korrigiert
40 | duplication | 122–151 | Favoriten-/Aktiv-Build-Auswahl in `live_build_label` dupliziert overlay/next_buy.rs | 55 | korrigiert
41 | duplication | 112–114 | Ein-Zeilen-Wrapper `legal` ist `ItemDb::item_allowed`, in zwei Dateien kopiert | 95 | bestätigt
42 | duplication | 116–118 | Icon-Fallback `icon_url(id).or_else(item_icon_url)` siebenfach inline | 70 | korrigiert
43 | duplication | 116–118 | Item-Icon-Fallback `icon_url(id) \|\| item_icon_url(id)` an sieben Stellen; ItemDb-Varianten weichen ab | 75 | korrigiert
44 | duplication | 112–114 | `legal()` ist eine Kopie von `ItemDb::item_allowed(..., Purpose::Target)` | 90 | bestätigt
45 | duplication | 186–190 | Fortschrittsprozent doppelt berechnet (Gold-Fortschritt und Komponenten-Anteil) | 70 | korrigiert
46 | duplication | 116–118 | Item-Icon-Fallback-Kette (iconUrl \|\| itemIconUrl) an sieben Stellen | 85 | korrigiert
47 | duplication | 214–218 | Identitätsvergleich vor/nach dem Neuaufbau doppelt in `update_gold_target` | 40 | korrigiert
48 | quality | 122–148 | `live_build_label` parst `BUILDS_V2`/`CURRENT_CHAMP` mehrfach und hat einen doppelten Zweig | 40 | korrigiert
49 | quality | 214–218 | Identitäts-Vergleiche in `next_buy` klonen alle Zeilen-Strings doppelt | 91 | bestätigt
50 | quality | 122–149 | `update_gold_target` parst `BUILDS_V2`/`CURRENT_CHAMP` 3× pro Gold-Durchlauf | 88 | korrigiert

### `crates/companion-core/src/live_board/panel.rs` (29)

51 | architecture | 495–506 | Reine Weiterreich-Wrapper `runes_of` und `skills_host` in panel.rs | 90 | korrigiert
52 | architecture | 175–177 | Weiterreich-Wrapper ohne Mehrwert in panel.rs (und board.rs) | 85 | korrigiert
53 | architecture | 123–125 | App schreibt Augment-Felder der core-PanelView (Zustandsmaschine außerhalb von companion-core) | 45 | korrigiert
54 | duplication | 446–482 | `source_text` doppelt implementiert (panel.rs vs. rec_model/head.rs), dazu lokale JS-Helfer-Kopien | 85 | korrigiert
55 | duplication | 446–481 | `sourceText` doppelt implementiert (panel.rs und rec_model/head.rs) | 80 | korrigiert
56 | duplication | 446–481 | sourceText ist zweimal implementiert | 75 | korrigiert
57 | duplication | 445–481 | `sourceText` ist zweimal implementiert (panel.rs und rec_model/head.rs) | 90 | korrigiert
58 | duplication | 446–483 | `panel::source_text` dupliziert `rec_model::head::source_text` | 90 | korrigiert
59 | duplication | 446–482 | panel::source_text dupliziert rec_model/head::source_text | 88 | neu
60 | duplication | 445–481 | sourceText doppelt in panel.rs und rec_model/head.rs | 90 | korrigiert
61 | duplication | 174–199 | JS-Wert-Helfer in panel.rs neu implementiert | 85 | korrigiert
62 | duplication | 175–201 | JS-Semantik-Helfer in panel.rs duplizieren `rec_model::js` und `builds_model` (drei-Ebenen-`truthy`-Kette) | 85 | korrigiert
63 | duplication | 410–445 | `live_variants` in live_board/panel.rs baut dieselben Varianten-Karten wie `variants()` in render.rs nach, mit abweichendem Stats-Prädikat | 55 | korrigiert
64 | duplication | 175–201 | Lokale JS-Hilfsfunktionen in `panel.rs` duplizieren die zentralen in `rec_model/js.rs` | 88 | korrigiert
65 | duplication | 174–199 | Kopierte JSON-Helfer und Durchreich-Wrapper in panel.rs | 85 | korrigiert
66 | duplication | 175–201, 338–354 | Lokale Value-Helfer in `panel.rs` duplizieren `rec_model::js`, `rec_model::render`, `builds_model` (plus `games_text`-Nachbau in `power_spikes`) | 90 | korrigiert
67 | duplication | 175–199 | Lokale JS-Semantik-Wrapper in panel.rs duplizieren builds_model/rec_model::js | 90 | korrigiert
68 | duplication | 201–212 | Favoriten-Build-Lookup mehrfach implementiert | 75 | korrigiert
69 | duplication | 203–212 | favorite_build (panel.rs) ist die dritte Implementierung von getFavoriteBuild | 75 | korrigiert
70 | duplication | 190–198 | `panel::text_of` ist semantisch exakt `js::js_text` — von Lauf 1 als notwendig eingestuft | 85 | neu
71 | duplication | 203–212 | Favoriten-Lookup parallel zu builds_model | 70 | korrigiert
72 | duplication | 503–505 | runes_of ist ein reiner Durchreicher | 85 | bestätigt
73 | quality | 203–213 | Tiefe JSON-Klone in den Panel-Buildern (`to_vec`, `clone` ganzer Objekte) | 55 | korrigiert
74 | quality | 502–505 | Pass-through-Wrapper `runes_of` und board-lokales `truthy` ohne Mehrwert | 60 | korrigiert
75 | quality | 90–127 | `PanelView.rec: Option<Value>` wird bei jedem Dioxus-Render tief geklont | 60 | korrigiert
76 | unused-export | 203 | `pub`-Funktionen von panel.rs und `card_rects` ohne externen Konsumenten — Sichtbarkeit auf `pub(crate)`/privat verengen | 95 | bestätigt
77 | unused-export | 81, 203 | `pub`-Sichtbarkeit an Stellen, die nur crate-intern genutzt werden | 85 | korrigiert
78 | unused-export | 203 | `pub`-Panel-Helfer, `NOTE_CARDS` und Script-Konstanten sind crate-intern — Sichtbarkeit zu weit | 92 | korrigiert
79 | unused-export | 81 | Überbreite `pub`-Sichtbarkeiten in `panel.rs` und `script.rs` | 95 | korrigiert

### `crates/companion-core/src/live_board/script.rs` (30)

80 | architecture | 1–756 | Replay-Harness (script.rs) als pub-Produktionsmodul ohne Produktkonsumenten | 65 | korrigiert
81 | architecture | 1–756 | `live_board/script.rs` ist reiner Test-Replay-Code, wird aber un-gated in `companion-core` gebaut | 90 | bestätigt
82 | architecture | 1–756 | Oracle-Replay-Harness `script.rs` (756 Zeilen) läuft ohne `cfg`/Feature im Produktions-Build mit und dupliziert `draft_board/script.rs` | 85 | korrigiert
83 | architecture | 23–49 | Testharness im Produktions-Crate; pub-Items nur intern genutzt | 40 | bestätigt
84 | dead-code | 91–102 | `ScriptStep.session` (live_board) wird geschrieben, aber nie gelesen | 85 | neu
85 | dead-code | 95 | Ungelesenes Feld `ScriptStep.session` mit Vollklon pro Schritt | 90 | korrigiert
86 | dead-code | 95 | Ungenutztes Feld `ScriptStep.session` wird je Schritt geklont | 90 | bestätigt
87 | duplication | 24–25, 146–158, 252–300, 331–347, 458–4… | Skript-Harness von `live_board` dupliziert `draft_board/script.rs` (Konstanten, `result_of`/`wait_result`, Request-Buchhaltung, `answer`-Arms) | 85 | korrigiert
88 | duplication | 252–290 | Replay-Helfer und Request-Dispatch doppelt in live_board/script.rs und draft_board/script.rs | 80 | korrigiert
89 | duplication | 252–346 | Script-Harness (result_of/wait_result + take/take_draft) zwischen draft_board/script.rs und live_board/script.rs dupliziert | 85 | korrigiert
90 | duplication | 24–25 | Strukturduplikation zwischen `live_board/script.rs` und `draft_board/script.rs` | 65 | korrigiert
91 | duplication | 146–158 | Request-/Effekt-Routing und Page-Gerüst der beiden Script-Runner sind doppelt | 65 | korrigiert
92 | duplication | 260–278 | Doppelte Replay-Helfer zwischen live_board/script.rs und draft_board/script.rs | 75 | korrigiert
93 | duplication | 331–345 | Harness-Code in script.rs dupliziert draft_board/script.rs und sich selbst | 90 | korrigiert
94 | duplication | 261–278 | Request-Sammelschleife der Outcome-Verarbeitung in beiden script.rs dupliziert (19 Zeilen) | 80 | neu
95 | duplication | 331–345 | result_of und wait_result sind in beiden Replay-Skripten identisch | 90 | bestätigt
96 | duplication | 260–275 | Request-Routing-Schleife ist doppelt, auf demselben Typ | 80 | korrigiert
97 | duplication | 331–347 | `result_of` und `wait_result` sind identisch in zwei Script-Runnern dupliziert | 90 | bestätigt
98 | duplication | 331–345 | `result_of`/`wait_result` doppelt in live_board/script.rs und draft_board/script.rs | 95 | korrigiert
99 | duplication | 280–303 | Pick- und SkillOrder-Effekt sind doppelt | 65 | bestätigt
100 | duplication | 24–25 | ORACLE_NOW_MS und ORACLE_VERSION sind je in zwei Quellen und mehreren Tests definiert | 85 | korrigiert
101 | duplication | 280–290 | Zwei `Effect::Pick`-Handler in den Orakel-Scripts | 50 | neu
102 | duplication | 415–421, 432–439 | Identische `gameflow`-Behandlung in zwei `run`-Zweigen von `live_board/script.rs` | 95 | bestätigt
103 | duplication | 412–417 | Gleiche Gameflow-Logik zweimal im Skript-Runner | 85 | bestätigt
104 | duplication | 24–25 | Oracle-Konstanten doppelt definiert und in Tests kopiert; `card_rects` unnötig `pub` | 65 | korrigiert
105 | duplication | 24–25 | ORACLE_NOW_MS / ORACLE_VERSION doppelt in draft_board/script.rs und live_board/script.rs | 95 | korrigiert
106 | duplication | 24–25 | ORACLE-Konstanten in beiden script.rs dupliziert und `pub` ohne externen Nutzer | 95 | neu
107 | quality | 355–620 | `script::run` ist eine ~265 Zeilen lange Op-Dispatch-Maschine mit Panic-Pfaden | 75 | korrigiert
108 | unused-export | 29 | `card_rects` ist pub, wird aber nur dateiintern genutzt | 95 | neu
109 | unused-export | 29 | card_rects ist pub, aber nur intern genutzt | 90 | bestätigt

### `crates/companion-core/src/meta_chain.rs` (14)

110 | dead-code | 353–356 | MetaChain::desired ohne Aufrufer, installed und complete nur von Tests genutzt | 90 | korrigiert
111 | dead-code | 353–356 | MetaChain::desired() hat keinen Aufrufer | 90 | bestätigt
112 | duplication | 51, 592–594 | FAILURE_LOCK/`lock_end` dupliziert `failed_until_ms`/`REVALIDATE_BACKOFF_MS` (item_status) und `REVALIDATE_BACKOFF` (overlay/next_buy) | 95 | korrigiert
113 | duplication | 98–107, 431–462 | decide() dupliziert die MetaAsk→MetaStart-Abbildung von MetaAsk::start() | 90 | bestätigt
114 | duplication | 443–455 | `decide()` wiederholt die `MetaAsk::start()`-Abbildung statt sie zu nutzen | 80 | neu
115 | duplication | 520–524, 536–540 | Doppelte Failure-Konstruktion in `complete_with` (Fallback- und Failed-Zweig) | 85 | bestätigt
116 | duplication | 51, 590–594 | FAILURE_LOCK_MS und lock_end duplizieren REVALIDATE_BACKOFF_MS und failed_until_ms | 90 | korrigiert
117 | duplication | 150–160 | MetaResult::Failed-Konstruktion dreifach (App, Overlay, IPC-Status) | 30 | korrigiert
118 | duplication | 51 | Gleiche Sperr-/Backoff-Formel in meta_chain und item_status, Konstante dreifach | 50 | korrigiert
119 | duplication | 77–81 | From<&MetaKey> für MetaKey ist ungenutzt (nur identischer Clone) | 60 | neu
120 | unused-export | 354–357, 360–363, 387–389, 150–162 | desired() ist tot; complete() und installed() sind reine Test-API | 65 | korrigiert
121 | unused-export | 360–362 | installed() und complete() sind nur von Tests genutzt | 35 | korrigiert
122 | unused-export | 354–362, 387–389 | Test-only-/ungenutzte Accessoren in MetaChain: `complete()`, `desired()`, `installed()` | 70 | korrigiert
123 | unused-export | 387–389 | `MetaChain::complete()` ist eine reine Test-API ohne Produktaufrufer | 85 | bestätigt

### `crates/companion-core/src/minimap.rs` (21)

124 | dead-code | 48–77, 141–185, 386–410 | Produktloses JS-Port-/Referenz-Surface: Weltprojektion und OP.GG-Heal-Anker ohne Produktaufrufer | 85 | korrigiert
125 | dead-code | 50–77, 149–184, 389–410 | `project_world`/`WorldPoint`/`world_size` und `OPGG_ARAM_HEAL_ANCHORS_280` ohne Produktaufrufer (nur Golden-Port-Oberfläche) | 45 | korrigiert
126 | dead-code | 46–77 | Map11-Weltprojektion ohne Produktaufrufer (nur Test und eingefrorene Goldens) | 45 | bestätigt
127 | dead-code | 143–183 | OPGG_ARAM_HEAL_ANCHORS_280 nur als Test-Referenz, ohne Produktaufrufer | 40 | bestätigt
128 | dead-code | 143–152 | OPGG_ARAM_HEAL_ANCHORS_280 nur von einem Test referenziert | 25 | bestätigt
129 | dead-code | 143–182 | Heal-Referenztabelle OP.GG ARAM nur in Test-Assertion genutzt | 65 | bestätigt
130 | docs | 2 | Provenienz-Kommentare verweisen auf JS-Dateien, die es im Repo nicht mehr gibt | 65 | korrigiert
131 | duplication | 207–221 | Map12-Profil und Geometrie-Auflösung in companion-backend dupliziert (neu) | 55 | neu
132 | duplication | 185–222 | Map12-Geometrie in companion-backend parallel zu core minimap::resolve_geometry | 70 | korrigiert
133 | duplication | 206–220 | Map12-Messprofil (Key, Rect, Heal-Anker) zusätzlich in `companion-backend/src/relic_vision` dupliziert | 85 | korrigiert
134 | duplication | 32–36 | `Rect::is_valid` (minimap) dupliziert `valid_rect` (overlay/mod) | 90 | korrigiert
135 | duplication | 31–36 | Rect-Gültigkeitsprüfung doppelt in companion-core (neu) | 75 | neu
136 | duplication | 389–409 | Weltkoordinaten-Projektion dreifach, project_world nur von Tests genutzt | 65 | korrigiert
137 | duplication | 47–77 | World-zu-Normalkoordinate dreifach implementiert, project_world nur in Tests | 65 | korrigiert
138 | duplication | 65–77, 389–410 | Welt-Normalisierung dreimal implementiert | 80 | korrigiert
139 | quality | 503–505 | Redundante Guards in `resolve_geometry`; Magic-Zahlen nur teilweise sinnvoll zentralisierbar | 60 | korrigiert
140 | quality | 463–472, 507, 513–516 | Per-Frame-Allokationen in `valid_reference`/`resolve_geometry` im Overlay-Frame-Pfad (ohne Messbeleg) | 45 | korrigiert
141 | quality | 513–528 | Measured-Profil-Anker werden pro Aufruf als String-BTreeMap neu aufgebaut (nur Measured-Zweig) | 25 | korrigiert
142 | unused-export | 144–184, 45–76, 389–410 | OPGG-Healtabelle und project_world sind reine Paritäts-API ohne Produktaufrufer | 60 | korrigiert
143 | unused-export | 330–356 | minimap_rect und valid_reference sind nur intern + Golden-Test genutzt | 50 | neu
144 | unused-export | 200, 259–285, 330, 448 | Über-öffentliche Items, die nur intern oder nur von Integrationstests genutzt werden | 85 | korrigiert

### `crates/companion-core/src/overlay/app_locale.rs` (29)

145 | architecture | 379–380 | Zwei parallele Maps `distance` und `closest` speichern dieselbe Information | 70 | korrigiert
146 | architecture | 368–497 | Generische `Matcher`-API ist produktiv eine Ein-Instanz-Abstraktion und nur für Tests generisch | 75 | bestätigt
147 | dead-code | 431–447 | `Matcher::find` und `Matcher::resolve` sind nur intern genutzt, und `resolve` parst doppelt | 75 | korrigiert
148 | dead-code | 169–192 | Parameter `has_region` in `replace` ist in allen Aufrufen `false` | 95 | bestätigt
149 | duplication | 101–124 | Zweiter BCP-47-Parser für Sprach- und Regionsteile in callouts.rs | 65 | bestätigt
150 | duplication | 67–125 | BCP-47-Subtag-Parsing zweimal implementiert (`app_locale::subtags` vs. `callouts::language_tag`) | 60 | korrigiert
151 | duplication | 67–124 | BCP-47-Zerlegung doppelt in `app_locale` und `callouts::language_tag` | 65 | korrigiert
152 | duplication | 71–78 | Zwei BCP-47-Tag-Parser mit gleichen Prädikaten | 70 | korrigiert
153 | duplication | 431–447 | `Matcher::resolve` dupliziert den ersten Schritt von `Matcher::find` | 90 | bestätigt
154 | duplication | 127–164 | Binary-Search-Muster dreifach statt über den vorhandenen `lookup`-Helfer hinaus verallgemeinert | 50 | korrigiert
155 | duplication | 116–117 | Varianten-Sortierung + Dedup dreimal dupliziert | 80 | neu
156 | duplication | 431–447 | `Matcher::resolve` parst denselben Tag zweimal (resolve → find) | 85 | korrigiert
157 | duplication | 116–117, 189–190, 269–270 | `variants.sort(); variants.dedup();` an drei Stellen wiederholt | 90 | korrigiert
158 | quality | 441–447 | `resolve()` parst bei Nicht-Treffer doppelt und sein Fast-Path ist redundant | 90 | bestätigt
159 | quality | 127–164 | Vier fast gleiche binary_search-Helfer | 45 | bestätigt
160 | quality | 370–371 | `distance` und `closest` werden immer zusammen geführt | 45 | korrigiert
161 | quality | 44 | Ungenutzte `derive`s auf `Tag` und `Matcher` | 80 | bestätigt
162 | quality | 512–528 | Sortier-Asserts fehlen für PARENT_LOCALES und LANGUAGE_VARIANT_ALIASES | 90 | korrigiert
163 | unused-export | 34–35 | `app_locale::CLDR_COMMIT` wird nur von einer Längen-Assertion im Integrationstest genutzt | 70 | korrigiert
164 | unused-export | 35 | Re-Exportierte Konstanten `CLDR_COMMIT` und `FALLBACK` sind reine Test-/Alias-Oberfläche | 85 | bestätigt
165 | unused-export | 35–39 | Test-only Alias-/Methoden-Oberfläche um `FALLBACK`, `CLDR_COMMIT`, `Matcher::find`/`resolve` | 75 | korrigiert
166 | unused-export | 35–39 | `CLDR_COMMIT`- und `FALLBACK`-Re-Exports werden produktiv nicht gelesen, nur von Tests gepinnt | 70 | bestätigt
167 | unused-export | 34–35 | `CLDR_COMMIT` wird nur von einer Assertion im Test genutzt | 80 | korrigiert
168 | unused-export | 35 | `CLDR_COMMIT`-Re-Export wird nur von einem Test gelesen | 65 | korrigiert
169 | unused-export | 35 | CLDR_COMMIT ist ein test-only Re-Export | 70 | neu
170 | unused-export | 35 | pub-Konstante app_locale::CLDR_COMMIT ohne Produktnutzer (nur Test) | 92 | korrigiert
171 | unused-export | 431–447 | Matcher::find und Matcher::resolve sind pub ohne externe Aufrufer; resolve parst zweimal | 90 | korrigiert
172 | unused-export | 431–447 | `Matcher::find` und `Matcher::resolve` sind `pub`, haben aber keinen externen Aufrufer | 85 | bestätigt
173 | unused-export | 39 | `FALLBACK` ist doppelt öffentlich exportiert | 70 | neu
