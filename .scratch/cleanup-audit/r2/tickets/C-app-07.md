# Ticket C-app-07

## Owned paths
- `crates/companion-app/src/live/draft/chain_tests.rs`
- `crates/companion-app/src/live/draft/comp.rs`
- `crates/companion-app/src/live/draft/lane.rs`
- `crates/companion-app/src/live/draft/mod.rs`
- `crates/companion-app/src/live/draft/pick_advisor.rs`
- `crates/companion-app/src/live/draft/teams.rs`
- `crates/companion-app/src/live/jungle_card.rs`
- `crates/companion-app/src/live/loading.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-07.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-07.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (152 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/live/draft/chain_tests.rs` (15)

1 | duplication | 29–49 | `in_runtime()`, Poll-Schleife und Backend-Stub in mehreren Test-Modulen kopiert | 75 | korrigiert
2 | duplication | 343–355 | `Scripted`-Backend-Stub dreimal identisch, `Answers` in der Shard-Datei ist die Teilmenge davon | 90 | neu
3 | duplication | 29–49 | `in_runtime`-Harness in sechs Dateien identisch kopiert | 95 | korrigiert
4 | duplication | 357–365 | Busy-Poll-Helfer `wait` / `wait_immediate` / `poll_to_end` achtfach statt sechsfach | 95 | korrigiert
5 | duplication | 435–443, 483–491, 567–592, 627–649, 149… | Interne Wiederholung in `chain_tests.rs` — Uhr-Lesung, Timer-Snapshot, Item-Wait-Aufbau und Fresh-State-Boilerplate | 85 | korrigiert
6 | duplication | 29–49 | `in_runtime`-Harness fünfmal kopiert, plus handgerollte Variante in `with_state` | 85 | korrigiert
7 | duplication | 340–367 | Scripted-Backend-Stub (`Answers`/`Scripted`) und `wait` mehrfach implementiert | 90 | bestätigt
8 | duplication | 570–587 | Doppelter Setup- und Release-Block der beiden Live-Recommendation-Tests | 70 | bestätigt
9 | duplication | 151–662 | Wiederholte Setup-Sequenzen je Test extrahieren (Champ-Select-Start, Uhren-Closure) | 70 | korrigiert
10 | duplication | 566–622 | Setup der beiden Live-Empfehlungs-Tests doppelt geschrieben | 85 | korrigiert
11 | duplication | 435–444 | Uhr-Closure und Timer-Setup zweimal kopiert | 85 | korrigiert
12 | duplication | 437–455, 485–503 | Timer-Clock-Closure und Timer-Setup zweimal in chain_tests.rs | 90 | bestätigt
13 | duplication | 357–367 | `wait()`-Pollschleife ist die vierte Kopie eines repo-weiten Test-Musters | 65 | neu
14 | duplication | 91–97 | `ItemReport`-Literal in `ready_boots()` dupliziert `reply_of()` — nur als Teil von F1 sinnvoll | 60 | korrigiert
15 | test-redundancy | 567–662 | Die zwei Live-Recommendation-Tests teilen Setup und Zwischen-Assertions fast vollständig | 85 | korrigiert

### `crates/companion-app/src/live/draft/comp.rs` (1)

16 | duplication | 10–24 | `AdvisorHead` dupliziert `BlockHead` (bis auf den Hint-Absatz) | 88 | bestätigt

### `crates/companion-app/src/live/draft/lane.rs` (1)

17 | quality | 13 | Zu weit gefasste pub-Sichtbarkeit (nur eigene Datei) — WrCellView, check_waits, Bridges-Konstanten, catalog_changed | 90 | korrigiert

### `crates/companion-app/src/live/draft/mod.rs` (42)

18 | architecture | 646–732 | `DraftBoardHost` trägt vier fast identische `use_effect`+`use_memo`+`last`-Zell-Blöcke für „Wert geändert → Handle-Methode“ — plus einen abweichenden Plain-Effect | 65 | korrigiert
19 | architecture | 646–652, 694–712 | Items-Effekt im DraftBoardHost löst `check_waits` vermutlich doppelt aus | 60 | korrigiert
20 | architecture | 251 | `document.hidden` liegt als Privat-`Cell` im Draft-Handle, wird aber vom Board-Handle über den Getter mitgelesen | 65 | korrigiert
21 | architecture | 361–364, 298–301 | Durchreich-Wrapper in DraftHandle (`live`, `carry_out_outcome`) | 85 | bestätigt
22 | architecture | 360–364 | Tote Weiterreich-Methode `DraftHandle::live` — Prod-Aufrufer geht direkt an `state.board.live` | 95 | korrigiert
23 | architecture | 360–364 | DraftHandle::live ist nur Test-Einstieg, weicht vom AppState-Dispatch ab | 60 | korrigiert
24 | architecture | 298–301 | `carry_out_outcome` ist ein reiner Weiterreich-Wrapper um das private `carry_out` — ein Aufrufer im Board-Shard | 90 | neu
25 | dead-code | 361–364 | `DraftHandle::live()` ist produktiv tot (reiner Durchreicher, nur Tests rufen ihn) | 90 | bestätigt
26 | duplication | 654–732, 658–666 | Change-Detector-Hook (Memo + Zelle + Effekt) viermal in DraftBoardHost, gleiche Familie im Live-Board, Profil und der Champs-Seite | 70 | korrigiert
27 | duplication | 656–671 | „Letzter Wert“-Hook-Effektmuster an mehreren Stellen kopiert | 55 | korrigiert
28 | duplication | 658–670 | Sprachwechsel-Effekt (`use_memo`+`last.replace`) mehrfach kopiert — jscpd-Paar draft↔board | 70 | korrigiert
29 | duplication | 656–671 | Hand-gebauter „Wert hat sich geändert“-Hook mehrfach kopiert (Sammel-Finding) | 60 | bestätigt
30 | duplication | 656–691 | Wiederholte „beim Wechsel reagieren“-Effekt-Boilerplate im Host (jscpd-Paar) | 60 | korrigiert
31 | duplication | 637–733 | `DraftBoardHost` wiederholt fünfmal dieselbe „Änderung seit letztem Lauf“-Effektmechanik | 70 | bestätigt
32 | duplication | 654–671 | Wiederholtes „letzter Wert“-Effektmuster, plus Duplikat in live/board | 75 | korrigiert
33 | duplication | 693–714 | Der Items-Effekt im `DraftBoardHost` dupliziert den ersten Katalog-Effekt | 65 | korrigiert
34 | duplication | 663–733 | „Wert geändert → Callback"-`use_effect` viermal im Draft-Host (und baugleich im Board-Host) | 75 | korrigiert
35 | duplication | 411–424 | Schreiben von `currentChamp` an fünf Stellen mit eigenem JSON-Aufbau | 55 | korrigiert
36 | duplication | 154–237 | Zwei `Inputs::of`-Konstruktoren lesen dieselben AppState-Felder | 60 | neu
37 | duplication | 320–380 | Siebenmal derselbe „stille“ call-Block in DraftHandle | 85 | bestätigt
38 | duplication | 139–229 | Inputs-Erhebung des Draft-Boards wird im Live-Board dupliziert aufgebaut | 40 | neu
39 | duplication | 80–102 | Typed-Check-Muster (prüfen, Wert unverändert weitergeben) mehrfach implementiert — im Draft-Fetch für Profile inkonsistent | 60 | korrigiert
40 | duplication | 155–214 | `Inputs::of` der Draft- und der Live-Board-Seite liest dieselben Page-Inputs zweimal | 50 | neu
41 | duplication | 656–732 | Änderungserkennung per Rc-„last“-Cell – nur der Sprachwechsel-Effekt ist ein echter Klon | 40 | korrigiert
42 | duplication | 139–150 | Formel „Live-Tab aktiv und Dokument sichtbar“ zweimal | 65 | bestätigt
43 | duplication | 201–203 | Die Bedingung „Live-Tab sichtbar“ steht zweimal – und greift einmal am `document_hidden()`-Getter vorbei | 70 | korrigiert
44 | duplication | 187–194 | Zeit-Override der Tests (`now_override` → `profile::now_ms`) zweimal implementiert | 60 | korrigiert
45 | frontend | 692–712 | Items-Effekt in DraftBoardHost ist redundant zum Katalog-Effekt | 70 | korrigiert
46 | frontend | 736–737 | Sekündlicher Vollaufbau der Board-Ansicht durch den Timer | 35 | korrigiert
47 | frontend | 155–158 | Inputs::of kopiert pro Session-Aufruf den kompletten Katalog | 80 | korrigiert
48 | quality | 320–325 | Sieben Aufrufe mit `Outcome::default()`-Boilerplate | 70 | korrigiert
49 | quality | 320–341 | `Outcome::default()`-Boilerplate in sieben Komfort-Wrappern der `DraftHandle` | 75 | korrigiert
50 | quality | 487 | Unnötiger Klon des Recommendation-Werts im Items-Zweig | 85 | bestätigt
51 | quality | 164, 593–623, 737–818 | Tick- und Renderpfad baut bei jedem Sekunden-Tick vollständige Inputs und die komplette BoardView neu | 50 | korrigiert
52 | quality | 79–99 | `checked!` klont jede erfolgreich typgeprüfte Backend-Antwort ein zweites Mal | 75 | korrigiert
53 | quality | 804, 810, 815, 818 | Ganze `BoardLabels` werden an Leaf-Komponenten geklont, die nur 1–3 Felder davon nutzen | 55 | neu
54 | quality | 41 | Weitere überbreite pub-Stellen: mod.rs-Re-Exports (11 Namen), fetch/settle, Bridges-Helfer, DraftHandle-Methoden | 80 | neu
55 | unused-export | 52–58, 90 | `pub`-Oberfläche der Draft-Module breiter als die tatsächliche Nutzung | 90 | korrigiert
56 | unused-export | 52–57 | Überflüssige `pub`-Sichtbarkeit an rein internen Items (Komponent-Re-Exports, Handle-Methoden, Bridge-Konstanten) — mit zwei Ausnahmen, die `pub` brauchen | 90 | korrigiert
57 | unused-export | 253–261 | Test-only-Felder/-Methoden (`issued`, `item_wait`, `now_override`, `take_item_wait`) sind als `pub`-API im Prod-Typ exponiert | 90 | korrigiert
58 | unused-export | 41 | `pub`-Sichtbarkeiten ohne Konsumenten ausserhalb der Crate bzw. des Moduls — erweitert | 85 | korrigiert
59 | unused-export | 47 | pub-Sichtbarkeiten überzogen — nur interne/testseitige Nutzer, Re-Exporte unnötig öffentlich | 80 | korrigiert

### `crates/companion-app/src/live/draft/pick_advisor.rs` (8)

60 | duplication | 57–61 | Hidden-Platzhalter `let Some(x) else { div hidden }` je Block kopiert | 40 | neu
61 | duplication | 15–23 | `AdvisorHead` baut den Block-Head ein zweites Mal statt `BlockHead` zu nutzen | 95 | korrigiert
62 | duplication | 13–24 | AdvisorHead ist eine Kopie von BlockHead | 90 | bestätigt
63 | duplication | 13–23 | AdvisorHead dupliziert BlockHead | 90 | korrigiert
64 | duplication | 15–26 | `AdvisorHead` in pick_advisor.rs dupliziert `BlockHead` aus comp.rs | 90 | bestätigt
65 | duplication | 14–24 | `AdvisorHead` dupliziert `BlockHead` statt es zu nutzen | 90 | korrigiert
66 | duplication | 14–23 | AdvisorHead baut den Kopf von BlockHead von Hand nach | 90 | korrigiert
67 | duplication | 15–24 | `AdvisorHead` dupliziert `BlockHead` bis auf den Hint-Absatz | 85 | korrigiert

### `crates/companion-app/src/live/draft/teams.rs` (12)

68 | architecture | 46 | Items mit `pub` sind nur in der eigenen Datei genutzt | 85 | korrigiert
69 | duplication | 60–62 | Platzhalter für ausgeblendete Draft-Blöcke ist mehrfach kopiert | 60 | korrigiert
70 | duplication | 58–65 | Wiederholter Draft-Abschnittsrahmen (leere Box oder Box mit Kopf), Köpfe uneinheitlich | 30 | korrigiert
71 | duplication | 13–21 | Drei strukturgleiche imgEl-Core-Typen, drei dünne App-Wrapper über FallbackImg | 75 | korrigiert
72 | duplication | 12–20 | `Img`-Wrapper in teams.rs dupliziert Core-Bildmodelle `ImgView`/`Img` | 60 | bestätigt
73 | duplication | 11–21 | Drei nahezu identische FallbackImg-Wrapper | 50 | korrigiert
74 | duplication | 12–22 | Zwei gleiche Icon-Wrapper um FallbackImg | 35 | bestätigt
75 | duplication | 12–22 | Zwei Bild-Adapter auf FallbackImg und zwei imgEl-Konstruktoren im Core | 35 | korrigiert
76 | duplication | 12–21 | Zwei identische `FallbackImg`-Wrapper (`teams::Img` und `items::ViewImg`) mappen dieselben drei Felder | 65 | korrigiert
77 | quality | 16–18, 29–35, 71, 111, 123 | Unnötige Tiefenklone in den Renderpfaden von Draft-, Loading- und Jungle-Ansicht | 85 | korrigiert
78 | unused-export | 13 | `pub use teams::{Img, PickCard, SquareView, Team}` exportiert drei Items ohne externen Konsumenten | 85 | neu
79 | unused-export | 46 | pub-Items, die nur in der eigenen Datei genutzt werden | 60 | korrigiert

### `crates/companion-app/src/live/jungle_card.rs` (31)

80 | architecture | 66–80 | Zwischenspeicher HeldBody hält Text nur im versteckten DOM (bewusster D-71-Port) | 35 | korrigiert
81 | dead-code | 3–54 | Pulse-Klasse und Reduced-Motion-Eval wirken nicht auf die Darstellung | 90 | korrigiert
82 | duplication | 14 | Jungle-Karte berechnet MIA-Gefahr doppelt — Core-Level wird verworfen, rohe 45-s-Regel entscheidet stattdessen | 85 | bestätigt
83 | duplication | 13–20 | Main-Window-Gefahrschwelle (45 s) dupliziert, Core-Level ungenutzt | 75 | bestätigt
84 | duplication | 12–20 | MIA-Gefahr in `jungle_card` dupliziert Core-Schwelle — mit abweichender Semantik | 90 | bestätigt
85 | duplication | 13–20, 29, 48, 173–181 | Danger-Schwelle in jungle_card dupliziert Core-Konstante — aber nicht äquivalent | 70 | korrigiert
86 | duplication | 14–20, 48–49, 62–65, 128, 167–181 | MIA-Gefahrenschwelle (45 s) dupliziert — und die Danger-Logik der Karte weicht vom Core-Modell ab | 70 | bestätigt
87 | duplication | 128–140 | Die time_limit-Kartenzeile wird in App und Core getrennt gebaut | 55 | korrigiert
88 | duplication | 128–140 | `time_limit`-Detailzeile der Jungle-Karte dupliziert die Core-Formatierung | 55 | korrigiert
89 | duplication | 14 | MIA-Schwelle dupliziert — und die Hauptfenster-Gefahr weicht vom Overlay-Golden ab | 60 | korrigiert
90 | duplication | 62 | jungle_card.rs wiederholt Lookups und die Time-Limit-Prüfung | 55 | bestätigt
91 | duplication | 142–148 | Snapshot-Entpackung (`jungler`-Objekt oder Snapshot selbst) dreimal unterschiedlich nachgebaut | 75 | korrigiert
92 | duplication | 13–20 | MIA-Danger-Schwelle in der App dupliziert und vom Overlay-Status abweichend | 80 | korrigiert
93 | duplication | 13–20 | MIA-Gefahrenschwelle (45 s) doppelt definiert; App leitet Gefahr aus rohem miaDuration ab | 80 | bestätigt
94 | duplication | 14 | MIA-Gefahrenschwelle steht zweimal (App und Core) | 85 | bestätigt
95 | duplication | 14 | MIA-Gefahrenschwelle (45 s) in App und Core dupliziert — Drift-Risiko | 70 | korrigiert
96 | duplication | 60–62 | Dreifaches Entpacken des Jungler-Objekts und doppelte time_limit-Prüfung in einer Datei | 70 | korrigiert
97 | frontend | 50–54 | Emittierte CSS-Klassen ohne Regel — `ov-jungler--pulse` inkl. toter Reduced-Motion-Eval-Maschinerie, `lv-team--own`, `lv-state` | 85 | korrigiert
98 | frontend | 31–46 | `asked`-Guard wirkungslos – Cell wird geklont, use_effect läuft faktisch bei jedem Render (kein Crash) | 85 | neu
99 | quality | 141–147 | Drei Unwrap-Varianten für den `jungler`-Schlüssel; Bare-Form-Fallbacks ohne Produzenten | 50 | korrigiert
100 | quality | 68–75 | Signal-Schreiben im Render-Body (jungle_card.rs:69-75) | 35 | neu
101 | quality | 32–46 | `use_effect` steht in einer Bedingung (Hook-Reihenfolge) | 40 | korrigiert
102 | quality | 32–44 | Bedingter `use_effect`-Aufruf hinter einem Cell-Guard in `JungleCardHost` | 65 | bestätigt
103 | test-redundancy | 303–311 | Fast tautologischer Sichtbarkeits-Test in jungle_card.rs | 70 | neu
104 | test-redundancy | 302–310 | Test `a_seen_jungler_with_no_mia_stays_visible` prüft eine Kopie der Sichtbarkeitsregel statt der Komponente | 60 | korrigiert
105 | test-redundancy | 305–311 | Test wiederholt das Sichtbarkeitsprädikat, statt die Komponente zu rendern | 60 | bestätigt
106 | test-redundancy | 60–63 | Sichtbarkeitsregel nur inline, der Test wiederholt die Regel statt sie zu prüfen | 70 | bestätigt
107 | unused-export | 18 | Über-publizierte Interna ohne Produktaufrufer außerhalb der eigenen Datei | 90 | korrigiert
108 | unused-export | 18 | Überbreite `pub`-Sichtbarkeit ohne Aufrufer ausserhalb der eigenen Datei | 80 | neu
109 | unused-export | 18, 161, 167, 173, 24 | Sammel-Finding — `pub`-Sichtbarkeit ohne Aufrufer außerhalb der Crate (erweitert) | 90 | korrigiert
110 | unused-export | 18, 161, 167, 173 | `pub`-Items nur für dateiinterne Aufrufer und Unit-Tests (Sichtbarkeit zu weit) | 90 | korrigiert

### `crates/companion-app/src/live/loading.rs` (42)

111 | architecture | 200–235 | Dieselbe LoadingScreen-Akzeptanzregel in App und Core doppelt implementiert | 60 | korrigiert
112 | dead-code | 37–74 | Tote CSS-Selektoren der Ladeansicht ohne Markup-Gegenstück | 85 | korrigiert
113 | docs | 1 | Modul-Doku verweist auf entfernte JS-Dateien `ui/loading-view.js` und `ui/onboarding.js` | 90 | korrigiert
114 | duplication | 92–209 | App-Seite (`live/loading.rs`) rechnet Player-Statistiken parallel zu Core-`Player` nach | 70 | korrigiert
115 | duplication | 92–198 | Loading-Listen-Statistiken doppeln das core-Loadscreen-Modell (form/champwr/KDA/results) | 90 | korrigiert
116 | duplication | 92–157 | Feldtext-Regeln der Live-Liste duplizieren companion-core loadscreen | 75 | korrigiert
117 | duplication | 92–186 | `visible_stats`/`form_text`/`recent_chips` implementieren das Loadscreen-Feldmodell aus core ein zweites Mal — mit abweichenden Rundungs- und Validierungsregeln | 85 | bestätigt
118 | duplication | 92–196 | Spielerzeilen-Formatierung im Live-Tab dupliziert companion-core, KDA-Rundung weicht ab | 80 | korrigiert
119 | duplication | 200–230 | Revisions-Gate der Live-Tab-Ladeliste dupliziert Core-Controller | 85 | korrigiert
120 | duplication | 209–236 | Ladegate im Live-Tab dupliziert Controller::receive im Core, mit Abweichung bei generation 0 | 80 | korrigiert
121 | duplication | 200–237 | LoadingGate dupliziert die Generations-/Revisionsregel des Core-Controllers | 65 | korrigiert
122 | duplication | 92–195 | Loading-Listen-Statistiken teilweise in der App statt im Core gerechnet – aber nur teilweise deckungsgleich | 40 | korrigiert
123 | duplication | 200–238 | `LoadingGate` dupliziert die Revisionsregel von core `Controller::receive` ein zweites Mal | 75 | bestätigt
124 | duplication | 92–197 | Stat-Formatierung des Ladebildschirms dupliziert Core-`Player`-Helfer mit abweichenden Formaten | 55 | korrigiert
125 | duplication | 200–236 | LoadingGate.receive spiegelt die Revisionsregel von core-Controller::receive (Generation/Revision/Ended) | 80 | neu
126 | duplication | 209–231 | Revisionsregel (`receive`) ist in App und Core zweimal implementiert | 70 | neu
127 | duplication | 111–120 | Form-, Champion-Winrate- und Ergebnis-Rechnung parallel zum Core (`Player::form`/`champ_win_rate`/`results`) | 45 | neu
128 | duplication | 188–197 | mastery_text in loading.rs dupliziert — und widerspricht — core::profile::fmt_compact | 85 | korrigiert
129 | duplication | 188–195 | `mastery_text` der Live-Liste ist eine eigene Compact-Formatierung neben Core-`fmt_compact` | 50 | neu
130 | duplication | 188–196 | `mastery_text` ist ein zweites, sprachblindes Kompakt-Zahlenformat neben core `fmt_compact` | 62 | bestätigt
131 | duplication | 187–196 | Mastery-Formatierung dupliziert den locale-fähigen `fmt_compact` aus dem Core | 50 | korrigiert
132 | duplication | 31–37 | Team-Reihenfolge (eigenes Team zuerst) in LoadingHost ein zweites Mal abgeleitet | 52 | neu
133 | duplication | 134–148 | KDA-Zahlen rundet die Live-Liste anders als das Overlay (Rust-Tie-Rundung) | 85 | korrigiert
134 | duplication | 141 | KDA-Verhältnis und KDA-Triple runden ohne JS-`toFixed(1)`-Parität | 75 | korrigiert
135 | quality | 31–35 | Redundante Match-Arme und doppelte Ergebnisfilter in loading.rs | 90 | bestätigt
136 | quality | 31–35 | Kleinvereinfachungen in loading.rs (redundanter Match-Arm, doppelter Filter) | 85 | korrigiert
137 | quality | 39 | Hartcodierter englischer Text und tote Klasse im Leerzustand der Loading-Liste | 85 | korrigiert
138 | quality | 188–196 | mastery_text zeigt "1000 k" für 999 500 bis 999 999 Punkte | 55 | bestätigt
139 | test-obsolete | 385–398 | Tautologischer Loading-Test prüft eine im Test kopierte Formel statt des Produkts; redundante Doppel-Assertions im Jungle-Test | 90 | korrigiert
140 | test-obsolete | 389–399 | Test `an_accepted_snapshot_stays_hidden_until_the_live_switch_is_on` ist vakuos | 90 | bestätigt
141 | test-obsolete | 388–398 | Tautologischer Test in `loading.rs` prüft nur seine eigene Rechnung | 95 | bestätigt
142 | test-obsolete | 390–398 | Tautologischer Test der Live-Schalter-Sichtbarkeit | 90 | bestätigt
143 | test-obsolete | 389–398 | Toter Test in loading.rs — tautologische Sichtbarkeits-Assertion ohne Produktcode | 95 | korrigiert
144 | test-obsolete | 390–399 | Test `an_accepted_snapshot_stays_hidden_until_the_live_switch_is_on` prüft keinen Produktcode | 95 | bestätigt
145 | test-obsolete | 388–398 | Tautologischer Test für die Sichtbarkeit der Ladeliste | 95 | bestätigt
146 | test-obsolete | 389–398 | Tautologischer Test für den Live-Schalter der Ladeansicht | 92 | bestätigt
147 | test-obsolete | 389–398 | Test prüft nur Konstanten statt der Komponente (tautologisch) | 90 | korrigiert
148 | test-obsolete | 390–398 | Vakuoser Test `an_accepted_snapshot_stays_hidden_until_the_live_switch_is_on` prüft Literale statt Code | 85 | bestätigt
149 | test-redundancy | 258–277 | Gate-Test der App wiederholt die Core-Tests (bis auf die Snapshot-Löschung) | 60 | korrigiert
150 | unused-export | 15 | Zu weite `pub`-Sichtbarkeit interner Helfer/Typen in `loading.rs`, `onboarding.rs` und Re-Exports in `live/mod.rs` | 85 | korrigiert
151 | unused-export | 179 | recent_chips ist pub ohne externen Aufrufer (nur interne Nutzung + eigener Test) | 95 | bestätigt
152 | unused-export | 179 | `recent_chips` und `LoadingGate::snapshot` sind ohne externen Aufrufer `pub` | 90 | neu
