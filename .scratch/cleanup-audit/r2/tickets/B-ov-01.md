# Ticket B-ov-01

## Owned paths
- `crates/companion-overlay/src/app.rs`
- `crates/companion-overlay/src/backend_pipe.rs`
- `crates/companion-overlay/src/bridge_frame.rs`
- `crates/companion-overlay/src/catalog.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-ov-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-ov-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (169 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-overlay/src/app.rs` (87)

1 | architecture | 1652–1702, 1831–1846, 1235 | Unerreichbarer `paint_panel_at`-Zweig samt leerem `PanelModel`-Platzhalter in der Shell | 90 | korrigiert
2 | architecture | 207 | Test-Seams im Produktpfad: `painted`-Bookkeeping, `panel_boxes`, `timeline()`, `with_reduced_motion` | 45 | korrigiert
3 | architecture | 1778–1829, 285–324 | `Frozen` und `RetainedNodes` speichern dieselben vier Modelle doppelt (zwei Zustandsspeicher für denselben Move-Mode-Snapshot) | 50 | korrigiert
4 | architecture | 159, 231, 842 | Zustandsloses `PanelGate` als Feld der Shell gehalten | 90 | korrigiert
5 | architecture | 188–189 | Test-only Zustand (`boxes`) wird pro Frame kopiert | 40 | korrigiert
6 | backend | 628–634 | `ToolTexts` werden jeden Frame allokiert, auch wenn das Tool nicht sichtbar ist | 85 | bestätigt
7 | backend | 1316 | Jungler-Karteninhalt wird jeden Frame vollständig geklont | 55 | korrigiert
8 | backend | 1277–1285 | Scoreboard-Client-Rect wird pro Frame aus dem Live-Payload neu geparst | 45 | korrigiert
9 | backend | 841–889 | `gate_input_for` klont `down_keys` bei jedem Aufruf – im Frame mehrfach | 45 | neu
10 | config | 1296–1299 | Storage-Key `overlayBackground_v1` als Literal ohne Schreiber im Repo | 55 | bestätigt
11 | config | 1298 | Storage-Key als Literal statt Konstante – aber nicht in den 55-Key-Katalog | 60 | korrigiert
12 | dead-code | 1701 | Unerreichbarer Platzhalter-Malpfad für die Movable-Panels | 85 | bestätigt
13 | dead-code | 1701 | Unerreichbarer Fallback-Arm in `Models::paint` samt Platzhalter-Kette, `PanelModel` und weiterem Fallback in `Models::measure` | 80 | korrigiert
14 | dead-code | 1701 | Toter Stub-Zweig `_ => paint_panel_at(...)` ruft die leere `panels::paint`/`PanelModel` auf — beide sind reine Altlast vor den Panel-Tickets | 85 | korrigiert
15 | dead-code | 1235 | Unerreichbarer `_`-Arm in `Models::paint` samt `paint_panel_at` und `PanelModel`-Durchreichung | 90 | korrigiert
16 | dead-code | 409–412, 1953–1957 | Zwei tote freie Funktionen ohne jeden Aufrufer | 95 | bestätigt
17 | dead-code | 409–412 | Zwei tote pub-Items ohne jeden Aufrufer | 92 | bestätigt
18 | dead-code | 1953–1957 | `default_plate` ist referenzlos (Kommentar behauptet einen Snapshot-Test, der nicht existiert) | 95 | korrigiert
19 | dead-code | 1953–1957 | `default_plate` hat keinen Aufrufer; die Doku nennt einen Test, der sie nicht nutzt | 95 | bestätigt
20 | dead-code | 1953–1957 | Ungenutzte Funktion `default_plate` mit toter Doku zu einem Snapshot-Test | 93 | bestätigt
21 | dead-code | 409–412 | `replace_state` ist produktiv und in Tests ungenutzt (totes pub-Item) | 98 | bestätigt
22 | dead-code | 1953–1957 | Tote Funktion `default_plate` mit falschem Kommentar | 95 | bestätigt
23 | dead-code | 1953–1957 | `default_plate` ist ungenutzt | 95 | bestätigt
24 | dead-code | 409–413 | `replace_state` hat keinen Aufrufer | 95 | neu
25 | dead-code | 409–412 | `replace_state` hat keinen Aufrufer | 95 | bestätigt
26 | dead-code | 409–412 | Ungenutzte Methode `OverlayApp::replace_state` | 95 | bestätigt
27 | dead-code | 409–412 | Tote Methode `OverlayApp::replace_state` | 95 | bestätigt
28 | docs | 1–3 | Veraltete Doku mit Ticket-Verweisen auf die Panels | 90 | korrigiert
29 | duplication | 1848–1951 | Sechs gleichförmige `paint_*_at`-Wrapper duplizieren dieselbe Child-Ui-Konstruktion | 85 | korrigiert
30 | duplication | 1831–1953 | Sieben `paint_*_at`-Wrapper mit identischem Child-UI-Aufbau | 80 | korrigiert
31 | duplication | 1831–1952 | Sieben fast identische `paint_*_at`-Wrapper duplizieren die Child-Ui-Erzeugung | 90 | bestätigt
32 | duplication | 1831–1950 | Sechs lebende `paint_*_at`-Wrapper duplizieren identische Child-Ui-Erzeugung (plus das tote `paint_panel_at` aus F3) | 90 | korrigiert
33 | duplication | 1831–1951 | Sieben nahezu identische `paint_*_at`-Helfer | 90 | korrigiert
34 | duplication | 1848–1951 | Sechs identische `paint_*_at`-Helfer mit gleichem Child-Ui-Aufbau | 85 | bestätigt
35 | duplication | 1831–1952 | Siebenfache `paint_*_at`-Wrapper mit identischem Child-Ui-Aufbau | 85 | korrigiert
36 | duplication | 1838–1841 | Siebenfach identische Child-Ui-Konstruktion in den `paint_*_at`-Helfern | 92 | bestätigt
37 | duplication | 1831–1951 | Sieben identische Child-Ui-Helfer für Panels (`panel_at`-Salt) | 80 | korrigiert
38 | duplication | 830–837 | Der produktive `NoShell` in app.rs ist nicht wiederverwendbar — vier wortgleiche No-op-Kopien in Tests (weitere Shells sind verhaltensführend und bleiben) | 85 | korrigiert
39 | duplication | 1831–1844 | Sieben nahezu identische `paint_*_at`-Wrapper | 70 | korrigiert
40 | duplication | 120–133 | Panel-Namens-Tabelle (`name_key`) doppelt zur Core-Registry | 72 | korrigiert
41 | duplication | 936–938 | Doppelte Host-Request-Schleifen und Store-Übernahme in `app.rs` | 60 | korrigiert
42 | duplication | 635–639 | `PanelCtx`-Bau dreimal wiederholt; Shared-Store-Clone+Revision an zwei Stellen (dritte ist konditional) | 65 | korrigiert
43 | duplication | 66–76 | Doppelte Expiry-Mathematik (`EXPIRY_MARGIN` + `whole_ms`) in `app.rs`, `bridge_frame.rs` und `store.rs` | 90 | korrigiert
44 | duplication | 1030–1047 | Gestrichelter Rahmen zweimal identisch gezeichnet | 85 | korrigiert
45 | duplication | 939–946 | Dispatch der Tracker-/Snapshot-Requests an den Shell dreifach ausgeschrieben | 88 | bestätigt
46 | duplication | 120–134 | `Panel`-Name-Schlüssel (`name_key`) dupliziert die Core-Registry `OVERLAY_PANELS` | 90 | korrigiert
47 | duplication | 620–624 | Dreifach wiederholter Store-Rückspiegel und ein reiner Weiterleiter | 70 | bestätigt
48 | duplication | 415–420 | Opacity-Lesung (`overlayOpacity_v1` → Default 55) dreifach implementiert | 82 | bestätigt
49 | duplication | 936–946 | Request-Drain (Route/Jungler/Snapshot ans Shell) in `apply_event` und `connect_consumers` doppelt | 75 | neu
50 | duplication | 635–639 | `PanelCtx`-Konstruktion dreimal identisch im Frame | 90 | neu
51 | duplication | 622–623 | Store-Übernahme (`self.state = clone; self.copied = Some(rev)`) dreifach im Frame | 65 | korrigiert
52 | duplication | 69–76 | Expiry-Margin und Whole-Ms-Arithmetik doppelt zu `bridge_frame.rs` | 90 | korrigiert
53 | duplication | 147–149 | `lang_of` parst den bereits validierten Sprachcode erneut (Roundtrip über `store::language()`) | 72 | korrigiert
54 | duplication | 123–136 | `name_key`-Tabelle parallel zur Core-Overlay-Registry | 58 | korrigiert
55 | duplication | 66–76 | `whole_ms` und `EXPIRY_MARGIN` doppelt in `bridge_frame.rs` | 90 | bestätigt
56 | duplication | 123–133 | `name_key`-Tabelle dupliziert `OVERLAY_PANELS` aus companion-core | 55 | neu
57 | duplication | 69–76 | `EXPIRY_MARGIN`/`whole_ms` ist in `bridge_frame.rs` dupliziert (dritte 1-ms-Konstante `WAKE_MARGIN` in `store.rs`) | 80 | korrigiert
58 | duplication | 62–64, 69 | Trivial-Wrapper `periodic_repaint` und duplizierte `EXPIRY_MARGIN`-Konstante | 85 | korrigiert
59 | duplication | 854–855 | Switch-Schreibweise `"1"`/`"0"` an zehn Produktionsstellen ausgeschrieben — statt `set_bool` | 62 | korrigiert
60 | duplication | 1429–1441 | Zwei identische Match-Arme für Panels in `ui()` | 85 | korrigiert
61 | duplication | 618–626 | Dreifach kopierte Store-Übernahme (`state.clone()` → `copied`) | 65 | korrigiert
62 | duplication | 936–945 | Dreimal dieselbe Request-Drain-Schleife (Jungler-/Snapshot-Anfragen an die Shell) | 60 | neu
63 | quality | 1429–1441 | Gleicher Paint-Zweig doppelt und wiederholte Sichtbarkeitsabfrage im Frame | 80 | korrigiert
64 | quality | 617, 1180, 1264, 1274 | `origin_of` wird pro Frame mehrfach gelesen und existiert mit inkonsistenter Validierung/Rundung zweifach | 74 | korrigiert
65 | quality | 598–604 | Doppelt geführter Methodenwrapper `OverlayApp::paint_finish_button` | 70 | korrigiert
66 | quality | 602–604 | Methode `paint_finish_button` ist nur Weiterleitung auf gleichnamige freie Funktion | 85 | bestätigt
67 | quality | 1269 | Doppelte Verneinung bei `ring_animates`, und `animates` wird zweimal berechnet | 90 | bestätigt
68 | quality | 1811 | Jungler-Karte im Move-Mode ignoriert die Deckkraft aus dem Slider | 85 | bestätigt
69 | quality | 885 | `GateInput` klont das `down_keys`-Set bei jedem Aufruf im Frame-Hotpath | 82 | korrigiert
70 | quality | 619–625, 702–706, 1204–1213 | Vollständiger `OverlayState`-Clone plus erneutes Locken pro Frame in `paint_minimap` | 58 | bestätigt
71 | quality | 522–526, 535–540, 617–625, 700–706, 120… | Vergiftete Mutexes werden im Frame stillschweigend ignoriert — inkonsistent zum restlichen Overlay-Code | 88 | korrigiert
72 | quality | 1153–1526 | `OverlayApp::ui` ist eine ~373 Zeilen lange Frame-Megafunktion mit vielen Verantwortlichkeiten | 80 | bestätigt
73 | quality | 469, 1234, 1446 | Sprach-String wird per Alloc erzeugt und sofort wieder zu `Lang` zurückparst (Round-Trip) | 78 | korrigiert
74 | quality | 1316–1328, 1512 | Jungler-Content wird pro Frame tief geklont, obwohl nur eine Referenz und ein Pulse gebraucht werden | 42 | korrigiert
75 | quality | 1153–1526 | `fn ui` ist 374 Zeilen lang und vermischt zehn Phasen | 75 | bestätigt
76 | quality | 1811 | Im Move-Mode ignoriert die Jungler-Karte den Deckkraft-Slider | 65 | korrigiert
77 | quality | 1401–1403 | `expect` im Frame-Pfad widerspricht der Projektregel | 85 | bestätigt
78 | quality | 524 | Vergiftete Mutexe werden still übergangen | 40 | korrigiert
79 | unused-export | 1955, 409–412, 1030, 972 | Tote bzw. überbreite `pub`-Items in app.rs (Sammelfund) | 92 | korrigiert
80 | unused-export | 409–412 | Zwei ungenutzte pub-Helfer ohne jeden Aufrufer (`replace_state`, `default_plate`) | 85 | bestätigt
81 | unused-export | 409–412, 1953–1957 | Tote öffentliche Helfer `replace_state` und `default_plate` | 95 | bestätigt
82 | unused-export | 602–604 | Sichtbarkeiten zu weit und Einzeiler-Wrapper `paint_finish_button` | 70 | korrigiert
83 | unused-export | 415–437, 972–985, 1030–1045 | `pub`-Sichtbarkeiten ohne externen Konsumenten (nur interne Nutzung) | 95 | bestätigt
84 | unused-export | 375–378 | `with_loadscreen_window` ist `pub`, wird aber nur crate-intern gebraucht | 90 | neu
85 | unused-export | 415–420 | Drei nur intern genutzte Methoden sind `pub` statt `pub(crate)` | 75 | neu
86 | unused-export | 57 | `pub`-Sichtbarkeit ohne Produkt-Aufrufer: `opacity_percent`, `clear`, `paint_move_outline`, `commit_snapshot` (und der `DEFAULT_OPACITY_PERCENT`-Re-Export nur für einen Test) | 85 | korrigiert
87 | unused-export | 1030 | Zu weit sichtbare pub-Funktionen ohne externe Nutzer | 85 | bestätigt

### `crates/companion-overlay/src/backend_pipe.rs` (27)

88 | architecture | 108–127 | Backend-Trait-Impl für PipeBackend in der Overlay-Crate ungenutzt | 70 | korrigiert
89 | architecture | 8–16, 108–151, 186–193 | Ungenutzte `Backend`-Implementierung auf `PipeBackend` samt `EventAdapter`/`closed_stream` | 90 | korrigiert
90 | architecture | 31–106 | `PipeBackend` ist ein reiner 1-Feld-Wrapper — `new`/`connect`/`session`/`windows` reichen nur durch | 75 | bestätigt
91 | architecture | 170–185 | Tote Kompatibilitätsschicht `entries`-Wrapper in `storage_entries` (Overlay-Storage-Snapshot ist immer die flache Map) | 90 | bestätigt
92 | architecture | 171–178 | Unbenutzter `entries`-Wrapper-Zweig in `storage_entries` | 80 | korrigiert
93 | dead-code | 108–127 | Tote `Backend`-Impl von `PipeBackend` samt Stream-Adapter | 92 | korrigiert
94 | dead-code | 108–128, 130–152, 185–193 | `Backend`-Implementierung auf `PipeBackend` ist tot (inkl. `EventAdapter` und `closed_stream`) | 92 | bestätigt
95 | dead-code | 108–152 | `impl Backend for PipeBackend` samt `EventAdapter` und `closed_stream` ohne Aufrufer | 88 | bestätigt
96 | dead-code | 108–127 | `impl Backend for PipeBackend` (inkl. `EventAdapter`/`closed_stream`) wird nie benutzt | 90 | korrigiert
97 | dead-code | 108–152 | `impl Backend for PipeBackend` samt `EventAdapter` und `closed_stream` ohne Aufrufer | 60 | korrigiert
98 | dead-code | 22–27, 79–85, 88–93 | Tote Startup-API in `backend_pipe` — `STARTUP_COMMANDS`, `startup()`, test-only `startup_into` | 95 | korrigiert
99 | dead-code | 21–27 | `STARTUP_COMMANDS` und `PipeBackend::startup()` ohne Verwendung | 95 | bestätigt
100 | dead-code | 23–27 | `STARTUP_COMMANDS` und `startup()` sind ungenutzte Paralleldeklarationen in `backend_pipe.rs` | 92 | bestätigt
101 | dead-code | 22–27 | Tote Startup-Helfer `startup()` und `STARTUP_COMMANDS` in backend_pipe.rs | 95 | bestätigt
102 | dead-code | 23–27, 86–93 | Tote Startup-Wrapper und tote Konstante `STARTUP_COMMANDS`/`startup()` im Pipe-Client | 95 | bestätigt
103 | dead-code | 22–27 | Tote Startup-Helfer (`STARTUP_COMMANDS`, `startup()`); `startup_into` nur Testnutzung | 92 | bestätigt
104 | dead-code | 87–93 | PipeBackend::startup() ist tot | 90 | bestätigt
105 | dead-code | 87–93 | Ungenutzte Methode `PipeBackend::startup()` | 95 | bestätigt
106 | dead-code | 22–27 | Konstante STARTUP_COMMANDS ist tot | 95 | bestätigt
107 | dead-code | 22–27 | `STARTUP_COMMANDS` ist nirgends referenziert | 98 | bestätigt
108 | dead-code | 88–93 | `PipeBackend::startup()` hat keinen Aufrufer | 97 | korrigiert
109 | dead-code | 22–27 | Ungenutzte Konstante `STARTUP_COMMANDS` | 95 | bestätigt
110 | dead-code | 170–177 | Wrapper-Zweig `entries` in storage_entries wird vom Host nie erzeugt | 85 | bestätigt
111 | duplication | 172–186 | Wire-Form-Wissen des Storage-Snapshots liegt in `backend_pipe` statt im Store — enger gefasst als Lauf 1 | 65 | korrigiert
112 | unused-export | 21–27, 79–93 | Tote bzw. nur von Tests genutzte Startup-Oberfläche von `PipeBackend` (`STARTUP_COMMANDS`, `startup()`, `startup_into`) | 97 | korrigiert
113 | unused-export | 79–85 | `startup_into` wird nur von Tests genutzt | 90 | bestätigt
114 | unused-export | 79–84 | `startup_into()` wird nur von Tests genutzt (Produktivcode nutzt `startup_snapshots` + `apply` direkt) | 95 | bestätigt

### `crates/companion-overlay/src/bridge_frame.rs` (14)

115 | architecture | 90–132 | `spawn_sender` trägt eine manuelle „erster Poll entscheidet“-Maschine, die das Session-Schreibverhalten spiegelt | 40 | korrigiert
116 | dead-code | 62–69 | `bridge_frame::payload` (pub) hat nur Testnutzung, ist aber nicht deckungsgleich mit dem Produktionspfad | 45 | korrigiert
117 | docs | 5 | Veraltete JS-Orakel-Zeilenverweise in Kommentaren aller drei Dateien (Pre-Rust-Rewrite-Altlast) | 80 | korrigiert
118 | docs | 5 | Modul-Doku verweist auf gelöschte JS-Quellen `ui/*.js` | 90 | korrigiert
119 | docs | 5 | Kommentare verweisen auf gelöschtes `ui/overlay.js` und nennen Ticket-Nummern | 95 | bestätigt
120 | duplication | 67 | Kleinduplikate in den drei Dateien (Sammelbefund) | 55 | korrigiert
121 | duplication | 29–32, 80 | `EXPIRY_MARGIN` und Whole-ms-Rundung doppelt — `bridge_frame` vs. `app` | 85 | neu
122 | duplication | 32, 74–81 | `EXPIRY_MARGIN` und ms-Rundung doppelt — `bridge_frame.rs` vs. `app.rs` | 85 | neu
123 | duplication | 64–70 | `bridge_frame::payload` dupliziert die Payload-Berechnung von `offer` und ist test-only | 60 | korrigiert
124 | duplication | 67 | Wiederholter Ausdruck `state.live().map(\|live\| live.value.raw.as_ref())` | 50 | korrigiert
125 | duplication | 31–32 | Ablaufmarge und Duration-zu-ms-Umrechnung in bridge_frame.rs und app.rs doppelt | 78 | bestätigt
126 | unused-export | 62–70 | Über-publizierte Hilfs-API ohne Produktaufrufer (`payload`, `Call::command`, `OpenCalls::len`) | 85 | korrigiert
127 | unused-export | 62–70 | `bridge_frame::payload` ist reine Test-API — kein Produktaufrufer | 80 | bestätigt
128 | unused-export | 62–69 | `bridge_frame::payload()` wird nur von zwei Stellen eines Tests genutzt; die dort einzigartig geprüfte Route-Aussage ist kein Produktpfad-Beleg | 80 | korrigiert

### `crates/companion-overlay/src/catalog.rs` (41)

129 | architecture | 107–121 | Paralleler Lade-Treiber in companion-overlay (korrigierte Paarung) | 30 | korrigiert
130 | architecture | 766–794, 747–765 | `load_item_db` und `Loaded` existieren nur für Tests; der `meta`-Parameter von `item_db_of_reply` wird in der Produktion nie gesetzt | 80 | korrigiert
131 | architecture | 765–794 | Paralleler Ladeweg `load_item_db`/`Loaded` umgeht die Zustandsmaschine, nur Tests nutzen ihn | 85 | korrigiert
132 | architecture | 241 | Nur intern genutzte `pub`-Mechanik in `catalog.rs` zu weit sichtbar (Lauf 1 übersehen) | 80 | neu
133 | architecture | 241 | Zu weite Sichtbarkeit (`pub`) bei Items, die nur in der eigenen Datei genutzt werden | 85 | korrigiert
134 | dead-code | 770–792 | `load_item_db`/`Loaded` ist toter Produktivcode — nur Tests rufen den zweiten Ladeweg | 88 | korrigiert
135 | dead-code | 545–560, 268–270 | Tote Hüllen um den Claim-Mechanismus (`finish_load`, `fail_load`, `Claim::fail`) | 92 | korrigiert
136 | dead-code | 552–559, 265–270 | `fail_load` und `Claim::fail` sind ungenutzt | 95 | bestätigt
137 | dead-code | 552–559, 265–270 | Totes `ItemCatalog::fail_load` samt `Claim::fail` | 95 | korrigiert
138 | dead-code | 552–559, 265–270 | `ItemCatalog::fail_load` und `Claim::fail` ohne Aufrufer | 95 | bestätigt
139 | dead-code | 552–559, 265–270 | Tote Methoden `ItemCatalog::fail_load` und `Claim::fail` | 95 | bestätigt
140 | dead-code | 266–270, 551–561 | Tote Wrapper `fail_load` und `Claim::fail` (0 Referenzen) | 95 | bestätigt
141 | dead-code | 552–559 | `fail_load` ohne jeden Aufrufer, `Claim::fail` nur dort genutzt | 95 | bestätigt
142 | dead-code | 951–959 | `CatalogSync::follow` – Weiterreich-Wrapper ohne Produktaufrufer | 80 | bestätigt
143 | duplication | 493–515 | Katalog-Lade-Orchestrierung in Overlay und App doppelt implementiert | 50 | korrigiert
144 | duplication | 204–206, 220–232, 268–272, 545–561, 564… | Tote bzw. nur testgenutzte Ticket-Wrapper `fail_load` (tot), `finish_load`/`waits_for_the_manifest`/`note_asset_versions`/`manifest_told`/`Claim::install`/`Claim::fail` (nur Tests) | 90 | bestätigt
145 | duplication | 770–795 | `load_item_db`/`Loaded` ist ein zweiter, bereits divergierender Ladeweg, nur von Tests benutzt | 85 | korrigiert
146 | duplication | 767–793 | Test-only Parallel-Loader `load_item_db`/`Loaded` dupliziert den Produktionspfad | 70 | korrigiert
147 | duplication | 770–793 | `load_item_db` ist ein test-only Parallel-Loader, der den produktiven `CatalogSync`-Weg umgeht | 85 | korrigiert
148 | duplication | 204–206 | Test-only Convenience-Wrapper in `catalog.rs` duplizieren den Claim-Pfad | 90 | bestätigt
149 | duplication | 103–119 | Wanduhr-Helfer und Clock-Traits in Overlay, App und Backend mehrfach implementiert | 70 | korrigiert
150 | duplication | 105–119 | Dreifache `Clock`-/`SystemClock`-Definition (overlay `Duration`, app `now_ms`, backend `Instant`+`unix_ms`) | 65 | korrigiert
151 | duplication | 747–765 | Reply-Parsing `item_db_of_reply` (overlay) vs. `item_reply_of` (app) — gleiche Envelope-Lesart, divergierende Evidence-Quelle und Tabellen-Bau | 55 | korrigiert
152 | duplication | 678–730 | Patch-Projektion und -Merge für `AssetVersions` gehören nach `companion-core` | 80 | korrigiert
153 | duplication | 649–665 | `item_load_args` und `meta_load_args` sind bis auf den Accessor identisch | 70 | korrigiert
154 | quality | 741–765, 728–739 | Unnötig öffentliche Hilfsfunktionen in catalog.rs | 85 | bestätigt
155 | quality | 359 | `adopt_champions` klont die gesamte ItemDb unter dem Katalog-Lock, wenn der Arc geteilt ist | 65 | bestätigt
156 | test-obsolete | 767–794 | Test-Lader `load_item_db` samt `Loaded` liegt im Produktcode | 85 | bestätigt
157 | test-redundancy | 955–960 | Test-only Methoden im Produktionsmodul `catalog.rs` | 65 | bestätigt
158 | test-redundancy | 202–206 | Test-only Methoden auf Produkttypen | 45 | korrigiert
159 | test-redundancy | 767–794 | `load_item_db` und `Loaded` nur für Tests, paralleler Ladeweg im Produktionsmodul | 85 | bestätigt
160 | test-redundancy | 767–794 | `load_item_db` (+ `Loaded`) ist ein test-only Parallelpfad | 55 | korrigiert
161 | unused-export | 482–485 | Sammel-Finding: nur von Tests genutzte `pub`-Items im Produktionscode | 55 | korrigiert
162 | unused-export | 202–206 | Weitere pub-Items in catalog.rs werden nur von Tests genutzt | 60 | korrigiert
163 | unused-export | 545–554, 555–560, 770–797, 954–960, 268… | Test-only/dead `pub`-Wrapper in `catalog.rs` ohne Produktiv-Aufrufer (`fail_load`, `finish_load`, `load_item_db`+`Loaded`, `follow`, implizit `Claim::fail`) | 75 | korrigiert
164 | unused-export | 204–206, 483–485, 564–574, 712–714, 955… | Fünf nur von Integrationstests genutzte `pub`-Methoden ohne Produktiv-Aufrufer | 78 | korrigiert
165 | unused-export | 543–550, 217–229 | `finish_load` und `Claim::install` werden nur von Tests benutzt | 80 | bestätigt
166 | unused-export | 101 | Rein testdienliche `pub`-Oberfläche ohne Produktaufrufer (Sammel-Finding, korrigiert und erweitert) | 70 | korrigiert
167 | unused-export | 101, 510, 535, 732, 747 | `pub`-Sichtbarkeit ohne jeden externen Aufrufer (nur eigene Datei) — enger ziehen | 85 | korrigiert
168 | unused-export | 99–101 | Sammelfinding – Testseams als `pub` in der Produktdatei (überwiegend nicht ohne Ersatz entfernbar) | 70 | korrigiert
169 | unused-export | 510 | `pub`-Items ohne Außenaufrufer könnten enger sichtbar sein (Sichtbarkeits-Hygiene, 0 Zeilen) | 85 | neu
