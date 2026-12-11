# Ticket C-app-06

## Owned paths
- `crates/companion-app/src/lib.rs`
- `crates/companion-app/src/live/board/bridges.rs`
- `crates/companion-app/src/live/board/cards.rs`
- `crates/companion-app/src/live/board/lifecycle_tests.rs`
- `crates/companion-app/src/live/board/matchups.rs`
- `crates/companion-app/src/live/board/mayhem.rs`
- `crates/companion-app/src/live/board/mod.rs`
- `crates/companion-app/src/live/board/next_buy.rs`
- `crates/companion-app/src/live/board/power.rs`
- `crates/companion-app/src/live/board/runes.rs`
- `crates/companion-app/src/live/board/skills.rs`
- `crates/companion-app/src/live/board/spells.rs`
- `crates/companion-app/src/live/customize.rs`
- `crates/companion-app/src/live/draft/bans.rs`
- `crates/companion-app/src/live/draft/bridges.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-06.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-06.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (155 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/lib.rs` (2)

1 | architecture | 9, 27, 32 | `lib.rs` exportiert drei Module öffentlich, die nur crate-intern gebraucht werden | 85 | neu
2 | unused-export | 32 | `pub mod write_queue` exponiert reine Crate-interne Typen als öffentliche API | 90 | bestätigt

### `crates/companion-app/src/live/board/bridges.rs` (13)

3 | architecture | 20, 25, 98, 157 | Board-Bridge-API überbreit, hängt am Draft-Modul – und die Bridge-Lifecycle-Maschine existiert dreimal | 70 | korrigiert
4 | architecture | 157–171 | Zwei Escape-Bridges kopieren den generischen `use_bridge`-Rahmen nach | 75 | bestätigt
5 | architecture | 25 | Sichtbarkeit der Bridge- und Karten-Komponenten weiter als nötig | 90 | korrigiert
6 | duplication | 47–59 | Identischer Focus-Trap-JS-Block in Customize-Bridge und Champ-Escape-Bridge | 90 | bestätigt
7 | duplication | 44–58 | Tab-Fokusfalle als JS-Klon in zwei Bridge-Skripten (jscpd-Paar) | 85 | korrigiert
8 | duplication | 44–58 | Tab-Fokusfalle als zwei nahezu gleiche JS-Skripte | 55 | bestätigt
9 | duplication | 47–59 | Tab-Fokusfalle als identisches JS-Snippet in zwei Bridges | 80 | korrigiert
10 | duplication | 47–59 | Identische Tab-Focus-Wrap-Logik (inkl. Focusable-Selektor) steht zweimal in bridges.rs und champs/escape.rs | 90 | bestätigt
11 | duplication | 47–59 | Tab-Fokusfalle in zwei JS-Skripten dupliziert | 85 | bestätigt
12 | duplication | 47–59 | Identischer Focus-Trap-JS-Block in board/bridges.rs und champs/escape.rs (jscpd-Treffer) | 90 | bestätigt
13 | frontend | 61–68 | JS-`boxes()` misst bei jedem `pointermove` alle Karten neu und schickt volle Rects an Rust | 30 | neu
14 | quality | 61–83, 103–151 | `pointermove` sendet pro Move alle Karten-Rects über den eval-Kanal und löst pro Move einen Board-Write samt Voll-Klon aus, obwohl Rust nur Zielkarte + Seite braucht | 70 | korrigiert
15 | unused-export | 25, 98, 116 | `pub` auf `CUSTOMIZE`, `Message` und `message` ist zu weit – kein Aufrufer außerhalb der eigenen Datei | 85 | korrigiert

### `crates/companion-app/src/live/board/cards.rs` (16)

16 | architecture | 120 | Versteckte `Compat`-Hosts in `cards.rs` sind eine reine Test-/Golden-Schicht (Beobachtung außerhalb des Cleanup-Rahmens) | 90 | bestätigt
17 | architecture | 40–58 | Karten-ID-Zuordnung steht in drei String-Matches plus Core-Tabelle `NOTE_CARDS` | 45 | korrigiert
18 | architecture | 40–49 | Karten-IDs werden in drei getrennten String-Matches auf Markup abgebildet | 30 | korrigiert
19 | architecture | 118–155 | (Beobachtung, außerhalb des Cleanup-Rahmens): Compat-Host-Funktionen sind für Nutzer nicht erreichbar | 65 | neu
20 | dead-code | 97 | Ungenutztes `lang`-Prop in `cards::Compat` – Komponente liest es nie | 97 | bestätigt
21 | duplication | 39–57 | Karten-ID → CSS-Klasse / Noten-Index / Dispatch / Default-Kartenliste mehrfach unabhängig kodiert | 82 | korrigiert
22 | duplication | 33, 52, 180, 196 | `cards.rs` führt vier parallele String-Dispatch-Tabellen für dieselben Karten-IDs | 75 | korrigiert
23 | duplication | 40–57 | Karten-Mapping in cards.rs vierfach über denselben ID-Schlüsseln verstreut | 45 | neu
24 | duplication | 181–186 | Karten→Notiz-Index in cards.rs kopiert die NOTE_CARDS-Reihenfolge aus companion-core von Hand | 80 | bestätigt
25 | duplication | 181–187 | Notiz-Slot je Karte über Magic-Indizes statt Core-Konstante `NOTE_CARDS` | 70 | bestätigt
26 | frontend | 76–94 | Board-Props werden je Karte vollständig geklont; Compat-Hosts iterieren geklonte Listen | 40 | korrigiert
27 | quality | 40–60, 181–187 | `static_id()`, `base_class` und die `notes`-Indizierung spiegeln die Core-Konstanten `CARDS`/`NOTE_CARDS` als String-Literale – mit dreifachem stillen Power-Fallback | 45 | korrigiert
28 | quality | 40–49 | Kartenkennung und Notiz-Zuordnung in drei parallelen String-Matches plus Duplikat zur Core-`NOTE_CARDS` | 50 | korrigiert
29 | quality | 76–97, 159–203 | Pro Render werden `PanelView`/`Dashboard`/`MatchupsCard` je Karte mehrfach tief geklont, statt Ausschnitte oder `Rc` zu übergeben | 60 | korrigiert
30 | quality | 52–58 | Stiller Fallback auf die Power-Karte bei unbekannten Karten-IDs (drei Ebenen) | 60 | korrigiert
31 | unused-export | 18 | Tote Sichtbarkeiten und Mikro-Redundanzen in `cards.rs`, `matchups.rs`, `mayhem.rs` (Sammel-Finding) | 90 | korrigiert

### `crates/companion-app/src/live/board/lifecycle_tests.rs` (5)

32 | duplication | 21–36 | Fixture-Loader zweifach dupliziert — `preview_item_db` (2× inline) und `item_rows()` (5× wortgleich) | 85 | korrigiert
33 | duplication | 384–492 | Wiederholte Mayhem-Anfrage-Sequenz in `lifecycle_tests.rs` | 70 | korrigiert
34 | duplication | 63–109 | Sammel-Finding — doppelte `in_runtime`-/`with_state`-VirtualDom-Träger in beiden Shard-Dateien | 70 | korrigiert
35 | duplication | 21–36 | Item-Fixture-Loader (`item_db()`) mehrfach handgeschrieben | 75 | korrigiert
36 | duplication | 55–60 | `event(name, &Value)`-Helfer identisch in lifecycle_tests.rs und state.rs — Overlay-Kopien nicht mitzusammenführbar | 90 | korrigiert

### `crates/companion-app/src/live/board/matchups.rs` (4)

37 | architecture | 15 | `MatchupsCardView`/`MayhemCard` sind `pub` in bereits privaten Modulen | 95 | neu
38 | duplication | 15–52 | Matchup-Gitter (live/board/matchups.rs) dupliziert das Gitter der Champs-Detailseite | 65 | neu
39 | duplication | 28–49 | Favored- und Counters-Spalte der Matchup-Karte sind zwei nahezu gleiche Blöcke | 45 | bestätigt
40 | frontend | 16 | Matchup- und Mayhem-Karte klonen ganze View-Modelle pro Render | 45 | korrigiert

### `crates/companion-app/src/live/board/mayhem.rs` (1)

41 | frontend | 29 | Mayhem-Tier-Badge ohne Tier-Klasse – Buchstabe erbt Textfarbe statt Tierfarbe; Schwesterstellen setzen `t-{tier}` | 78 | korrigiert

### `crates/companion-app/src/live/board/mod.rs` (53)

42 | architecture | 142 | Test-Nähte als `#[cfg(test)]`-Felder und -Zweige im Produktions-Handle (Beobachtung) | 45 | korrigiert
43 | architecture | 684–699 | `tab_switched` und `document_shown` sind derselbe Dispatch | 90 | bestätigt
44 | architecture | 171–206 | View-Model-Logik für Champion-Tiers liegt im App-Crate | 35 | bestätigt
45 | architecture | 171–206 | Champion-Tier-Zeilenbildung (`settle_champion_tiers`) ist reine Logik im App-Crate | 40 | bestätigt
46 | architecture | 56 | Sichtbarkeit zu weit für board-interne Items | 75 | korrigiert
47 | architecture | 56 | Sichtbarkeit von Items, die nur in ihrer Datei (bzw. nur als pub(crate)) genutzt werden | 70 | korrigiert
48 | dead-code | 323–330 | Toter Zweig `Effect::OpenTab` mit "recs"/"builds" in der App | 85 | korrigiert
49 | docs | 577–578 | Kommentar zur Wiederholung nach Fehlern widerspricht dem Code | 90 | korrigiert
50 | docs | 153–155 | Feldkommentar zum Zähler veraltet (augment_seq) | 90 | bestätigt
51 | docs | 158–160 | Doku zu augment_retry_at passt nicht zur Initialisierung | 50 | korrigiert
52 | duplication | 194 | Zwei `source_matches`-Implementierungen in companion-core (Rückfrage, kein blinder Merge) | 50 | korrigiert
53 | duplication | 887–903 | Sprachwechsel-Effekt fünfmal gebaut statt zweimal | 65 | korrigiert
54 | duplication | 65–135 | `Inputs::of`/`env` in board/mod.rs parallel zu draft/mod.rs aufgebaut (gleiche Felder, gleiche Naht, zwei `now_ms`-Quellen, doppelter Aufbau in `live()`) | 85 | korrigiert
55 | duplication | 887–903 | Sprachwechsel-Effekt fünfmal kopiert (ein fünfter Ort von Lauf 1 übersehen) | 75 | korrigiert
56 | duplication | 375–384 | (neu): Zwölf dünne Einzeiler-Wrapper um Core-Board-Aufrufe in LiveBoardHandle | 35 | neu
57 | duplication | 194–196, 524–526 | Champion-Tier-Match dreimal – im Shard zweimal, einmal (teilweise) redundant zum Core | 90 | bestätigt
58 | duplication | 64–115 | Gemeinsames Eingabe-Gerüst in Board- und Draft-Inputs dupliziert | 45 | korrigiert
59 | duplication | 888–903 | Sprachwechsel-Hook (`use_memo`+`use_hook`+`use_effect`) dreimal gebaut | 60 | korrigiert
60 | duplication | 888–902 | Sprachwechsel-Erkennung (memo + last-Hook + Effect) mehrfach gebaut — Board-Host, Draft-Host und drei weitere Hosts | 80 | korrigiert
61 | duplication | 888–904 | Sprachwechsel-Erkennung (`use_memo(lang)` + `use_hook(Cell<Option<Lang>>)` + `use_effect`) wortgleich in board und draft – Muster app-weit 7× vorhanden | 85 | korrigiert
62 | duplication | 82–115 | `Inputs::of` zwischen Live-Board und Draft doppelt | 60 | korrigiert
63 | duplication | 922–933 | BoardView-Prop-Übergabe zwischen Host und SSR-Test dupliziert | 65 | korrigiert
64 | duplication | 888–903 | Sprachwechsel-Effekt in Board- und Draft-Host dupliziert | 80 | bestätigt
65 | duplication | 194–196 | Doppelte Champion-Tier-Prüfung und doppelter Tab-Wechsel-Pfad in mod.rs | 75 | bestätigt
66 | duplication | 925–936 | BoardView-Prop-Satz in Host und SSR-Test doppelt | 70 | korrigiert
67 | duplication | 65–140 | `Inputs::of(state)` — gemeinsame Lesefelder von Board- und Draft-Inputs doppelt | 70 | neu
68 | duplication | 83–115 | Eingabeerfassung (Inputs::of) in Live-Board und Live-Draft parallel, dritter Teilnutzer in Champ-Detail | 45 | korrigiert
69 | duplication | 923–937 | `BoardView`-Verdrahtung im SSR-Test dupliziert die Produktion | 70 | korrigiert
70 | duplication | 887–903 | Sprachwechsel-Effekt identisch in live/draft/mod.rs (und drei weiteren Hosts) | 80 | korrigiert
71 | duplication | 886–903 | Sprachwechsel-Hook in Board und Draft dupliziert | 80 | bestätigt
72 | duplication | 518 | Champion-Tier-Fluss: Kontext-Key und „champion-mode“-Match zweimal (mod.rs intern) | 90 | korrigiert
73 | duplication | 194–196 | Champion-Tier-Pfad berechnet dieselbe Bedingung und denselben Schlüssel doppelt | 70 | bestätigt
74 | duplication | 920–923 | Board-Callback für CardAction dreimal identisch | 85 | korrigiert
75 | duplication | 194–196 | Champion-Tier-Quellprädikat und Kontextschlüssel doppelt in mod.rs | 75 | korrigiert
76 | duplication | 684–699 | document_shown wiederholt den Live-Zweig von tab_switched | 85 | korrigiert
77 | duplication | 194–196, 524–526 | Champion-Tier-Prädikat in zwei Funktionen identisch berechnet, Teilausdruck dreimal | 90 | korrigiert
78 | duplication | 518, 576 | Kontext-Schlüssel `format!("{}\|{}", context.key(), context.game_patch)` zweimal gebaut | 70 | korrigiert
79 | duplication | 194–196 | Champion-Tier-Prüfung und Abrufschlüssel zweimal in mod.rs ausgeschrieben | 90 | korrigiert
80 | duplication | 530–535 | Frist-Berechnung des Champion-Tier-Abrufs rechnet die Core-Frischeregel erneut | 55 | korrigiert
81 | quality | 905, 926–934 | `LiveBoardHost` klont das gesamte `LiveBoard` pro Render doppelt (zweite Klonrunde in den `BoardView`-Props) | 85 | korrigiert
82 | quality | 83–118, 649 | `Inputs::of` klont die kompletten Browse-`Value`-JSONs bei jedem Board-Call; `picks()` klont das Payload zur Validierung | 70 | korrigiert
83 | quality | 772–776 | `drag_start`-Rückgabewert wird verworfen | 95 | korrigiert
84 | quality | 29 | cfg(test)-Silencer um CommandName-Import und Spawn-Pfade | 60 | korrigiert
85 | quality | 210–216, 403, 418 | `session_paint` baut die volle Draft-`BoardView` zweimal pro Live-Tick (Allokationen im 1-Hz-Pfad) | 65 | korrigiert
86 | quality | 472–507 | Selection-Timer spawned pro Event einen nicht abbrechbaren Sleeper; alte Sleeper akkumulieren bis zu ihrer Deadline | 80 | korrigiert
87 | quality | 56, 254, 366, 510, 546, 617, 792 | Überbreite `pub`-Sichtbarkeit an `DomOp`, `ops_script` und sechs Handle-Methoden — nur eigene Datei / Crate-intern genutzt | 90 | bestätigt
88 | quality | 84–85 | Vollständige Asset-Katalog-Kopie pro Board-Aufruf und pro Live-Tick | 75 | korrigiert
89 | quality | 403 | Draft-Sitzung pro Tick mehrfach vollständig als View aufgebaut | 40 | korrigiert
90 | quality | 905 | Gesamtes LiveBoard pro Render geklont, danach jedes Feld noch einmal | 35 | bestätigt
91 | quality | 878–881 | Verschluckter Fehler beim Ausführen der DOM-Umordnung | 35 | korrigiert
92 | unused-export | 56 | Zu weite `pub`-Sichtbarkeiten — mehrere Items sind datei- oder crate-lokal | 85 | korrigiert
93 | unused-export | 792–844 | `ops_script` ist `pub` ohne Fremdnutzer – Krücke über `pub mod board` hinaus exportiert | 95 | bestätigt
94 | unused-export | 56 | Überbreite `pub`-Sichtbarkeit in live/board/mod.rs | 90 | korrigiert

### `crates/companion-app/src/live/board/next_buy.rs` (11)

95 | architecture | 128–161 | `TargetIcon`-Zustandsmaschine — `FallbackImg` kann die Same-URL-Wiederholung nicht (Beobachtung) | 40 | korrigiert
96 | architecture | 44–46 | Versteckte Host-Spans in der Next-Buy-Karte ohne Leser — aber SSR-Golden pinnt sie | 70 | korrigiert
97 | duplication | 113–161 | `TargetIcon` (next_buy.rs) baut ein eigenes Error→Remount-Retry neben `FallbackImg`/`Attempt` | 70 | bestätigt
98 | duplication | 74–94 | Komponentenzeile des Next-Buy-Cards doppelt im Overlay-Preview | 65 | korrigiert
99 | duplication | 56–65, 84–92 | Fortschrittsbalken-Markup zweimal in next_buy.rs, dritte Stelle in der Preview | 55 | korrigiert
100 | frontend | 39 | Sichtbare Texte ohne tr() (Titel und aria-label, teils deutsch, teils englisch) | 85 | bestätigt
101 | frontend | 36–41 | Hartcodierte, nicht per `i18n` übersetzte Nutzertexte (deutscher Titel im Next-Buy, englische ARIA/Titel im Customize) | 85 | korrigiert
102 | frontend | 39 | Hartkodierte Texte in der sichtbaren UI statt i18n-Schlüsseln | 80 | korrigiert
103 | quality | 107–122 | `TargetIcon` mutiert Hook-State während des Renders | 65 | bestätigt
104 | quality | 115–141 | Zustand des Ziel-Icons als unbenanntes Tupel in Cell | 30 | bestätigt
105 | quality | 37 | Sichtbare Texte hartcodiert statt über i18n-Katalog | 50 | neu

### `crates/companion-app/src/live/board/power.rs` (1)

106 | quality | 66 | Hartcodierte, nicht übersetzte Texte in sichtbaren Elementen – Fix berührt eingefrorene Goldens | 80 | korrigiert

### `crates/companion-app/src/live/board/runes.rs` (11)

107 | duplication | 27–51 | Duplikation der Rune-Tabs- und Skill-Chip-Darstellung gegenüber `champs/detail/` (jscpd-bestätigt) | 80 | bestätigt
108 | duplication | 26–49 | Rune-Tab-Leiste im Live-Board dupliziert die private `RuneTabs` aus champs/detail | 75 | korrigiert
109 | duplication | 28–50 | Rune-Tabs doppelt implementiert (Live-Board und Champions-Detail) | 90 | bestätigt
110 | duplication | 24–50 | Rune-Tab-Buttons in zwei Komponenten dupliziert | 85 | bestätigt
111 | duplication | 24–45 | Rune-Tabs doppelt gerendert (Live-Board und Champions-Detail) | 85 | bestätigt
112 | duplication | 27–49 | Rune-Tab-Leiste zweimal gerendert (Detail ↔ Live-Board) | 92 | bestätigt
113 | duplication | 25–49 | Rune-Tab-Leiste (WR/Games-k-col) doppelt — Live-Board vs. Champ-Detail | 95 | bestätigt
114 | duplication | 25–46 | Rune-Tab-Chip (Keychip-Button mit Icon und Stat-Spalte) doppelt – plus lebendiger dritter Bauweg als JSON | 75 | korrigiert
115 | duplication | 31–50 | jscpd-Klonpaare Runen-Tabs und Skill-Kopf zwischen Live-Board und Champ-Detail | 60 | neu
116 | duplication | 27–45 | Rune-Tab-Button doppelt zu champs/detail/runes.rs | 80 | korrigiert
117 | quality | 17–24 | Karten-Komponenten klonen ganze Vecs statt owned Views zu konsumieren / per Referenz zu iterieren | 75 | bestätigt

### `crates/companion-app/src/live/board/skills.rs` (9)

118 | duplication | 20–34 | Skill-Head (WR/Games-Chip + Expl-Satz) doppelt — Live-SkillsCard vs. Champ-SkillsSection | 95 | korrigiert
119 | duplication | 23–33 | Skill-Kopf-Chip (loadout-chip + Erklärung) doppelt in Live-Board und Champs-Detail | 75 | bestätigt
120 | duplication | 23–33 | Skill-Kopf-Chip (WR/Games + Erklärung) doppelt implementiert | 90 | bestätigt
121 | duplication | 22–34 | Skill-Kopf-Chip (`loadout-chip` und `skill-expl`) in zwei Komponenten dupliziert | 85 | bestätigt
122 | duplication | 23–33 | Skill-Kopf-Chip (WR/Games + Erklärung) doppelt gerendert | 85 | bestätigt
123 | duplication | 23–33 | Skill-Head-Chip (WR/Games + `skill-expl`) zweimal gerendert | 92 | bestätigt
124 | duplication | 21–34 | Skill-Kopf (Stat-Chip und Erklärungszeile) doppelt | 80 | korrigiert
125 | duplication | 25–31 | Wr/Games-Span-Paar als Mini-Markup vierfach kopiert | 55 | neu
126 | duplication | 20–34 | Skill-Kopf (Kettenchip und Erklärung) doppelt zu champs/detail/skills.rs | 85 | bestätigt

### `crates/companion-app/src/live/board/spells.rs` (1)

127 | quality | 12 | Vollständige PanelView je Karte geklont, inklusive `rec`-JSON | 55 | korrigiert

### `crates/companion-app/src/live/customize.rs` (4)

128 | duplication | 28–31 | `act`-Callback (`state.board.act`) dreimal gebaut | 85 | neu
129 | frontend | 66 | Sichtbare Texte in Live-Komponenten umgehen den i18n-Katalog — Golden-Lock beachten | 55 | korrigiert
130 | frontend | 66 | Hartkodierte UI-Strings umgehen i18n (englisch/deutsch gemischt) | 90 | korrigiert
131 | quality | 66 | DOM-Verträge und Tooltips im Customize-Button und Drawer hartcodiert auf Englisch | 65 | korrigiert

### `crates/companion-app/src/live/draft/bans.rs` (5)

132 | duplication | 33–38 | Platzhalter-Block neunfach, AdvisorHead dupliziert BlockHead-Kopfzeile | 65 | korrigiert
133 | duplication | 36 | Platzhalter-Blöcke `hidden`-Div wiederholt | 60 | korrigiert
134 | duplication | 36 | Versteckte Leer-Hosts (`hidden: true`) — Zählung und Einsparung korrigiert | 70 | korrigiert
135 | quality | 33–37 | Leere Platzhalter-Blöcke `let Some(x) = x else { return rsx! { div { id, class: "draft-block", hidden: true } } }` in neun Komponenten | 45 | korrigiert
136 | quality | 34–37 | Platzhalter-Blöcke "None → leeres, verstecktes Div" in den Draft-Komponenten | 45 | korrigiert

### `crates/companion-app/src/live/draft/bridges.rs` (19)

137 | docs | 7 | Vier Kommentare verweisen auf das gelöschte `ui/`-Verzeichnis | 90 | korrigiert
138 | docs | 7 | Kommentare verweisen auf das entfernte ui/-Verzeichnis | 35 | korrigiert
139 | duplication | 103–122 | Zwei ältere Bridge-Eigenbauten außerhalb des Shards (`champs/escape.rs`, `builds/escape.rs`) — die generische `use_bridge` in diesem Shard ist die jüngere, vollständigere Fassung | 75 | korrigiert
140 | duplication | 22–48 | Drei Kopien desselben Document-Bridge-Frames (Draft, Builds, Champs) | 80 | korrigiert
141 | duplication | 26–121 | Eval-Bridge-Framework dreimal implementiert — `live/draft/bridges.rs` ist bereits die verallgemeinerte Fassung | 85 | korrigiert
142 | duplication | 24–121 | Bridge-Mechanik (install/release/teardown) in drei Modulen kopiert | 65 | korrigiert
143 | duplication | 17–121 | Bridge-Install/Teardown-Mechanik dreifach implementiert | 70 | korrigiert
144 | duplication | 20–140 | Document-Listener-Lebenszyklus (`install/ev al/teardown`) dreimal implementiert | 55 | neu
145 | duplication | 76–121 | Escape-Brücken duplizieren die use_bridge-Maschinerie – builds migrierbar, champs nur mit Semantikwechsel | 50 | korrigiert
146 | duplication | 103–121 | Escape-Bridges (champs/builds) duplizieren use_bridge — builds identisch, champs abweichend | 70 | korrigiert
147 | duplication | 74–121 | Escape- und Bridge-Lebenszyklus in champs/escape.rs und builds/escape.rs dupliziert, Gegenstück ist draft/bridges.rs | 60 | bestätigt
148 | quality | 92–99 | Einzeilige `as_u64`/`as_bool`-Wrapper `advisor_row` und `document_hidden(Value)` in bridges.rs | 75 | neu
149 | quality | 53 | `pub` auf Items, die nur im eigenen Modul (oder nur in Untermodulen) genutzt werden | 70 | korrigiert
150 | quality | 53 | Unnötig öffentliche Items, die nur im eigenen Modul (bzw. nur innerhalb des Draft-Moduls) genutzt werden | 60 | korrigiert
151 | quality | 53 | Überweite `pub`-Sichtbarkeit in bridges.rs/lane.rs/mod.rs, inkl. Durchreicher carry_out_outcome | 80 | korrigiert
152 | test-redundancy | 147–159 | Bridge-Skripttest in `draft/bridges.rs` überlappt den Board-Test zur selben Frame-Funktion | 70 | korrigiert
153 | unused-export | 53 | Überbreite `pub`-Sichtbarkeit in `bridges.rs` | 95 | bestätigt
154 | unused-export | 53 | Unnötig öffentliche Items, nur innerhalb der Datei genutzt | 85 | –
155 | unused-export | 53, 65, 92, 97, 124, 134 | Mehrere `pub`-Deklarationen sind auf die eigene Datei, den `draft`-Ordner oder das Crate beschränkbar | 85 | korrigiert
