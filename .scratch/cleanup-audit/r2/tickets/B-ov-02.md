# Ticket B-ov-02

## Owned paths
- `crates/companion-overlay/src/cli.rs`
- `crates/companion-overlay/src/drag.rs`
- `crates/companion-overlay/src/gate.rs`
- `crates/companion-overlay/src/hydration.rs`
- `crates/companion-overlay/src/icons.rs`
- `crates/companion-overlay/src/jungle_route.rs`
- `crates/companion-overlay/src/jungler.rs`
- `crates/companion-overlay/src/layout.rs`
- `crates/companion-overlay/src/lib.rs`
- `crates/companion-overlay/src/minimap.rs`
- `crates/companion-overlay/src/move_mode.rs`
- `crates/companion-overlay/src/panels/augment_badges.rs`
- `crates/companion-overlay/src/panels/heatmap.rs`
- `crates/companion-overlay/src/panels/item_diff_scoreboard.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-ov-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-ov-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (173 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-overlay/src/cli.rs` (39)

1 | architecture | 322–346 | Szenario-Wiedergabe (`--preview`) ist im Produkt-Binary kompiliert und in den Frame-Loop verdrahtet | 30 | korrigiert
2 | architecture | 637–688 | `LateShell` reicht jede Shell-Nachricht über eine zusätzliche Forwarding-Schicht | 70 | korrigiert
3 | architecture | 686–699 | `apply_pending_window` nur vom Selbsttest genutzt — produktiver Fensterpfad ist ein zweiter, ungetesteter Codeweg | 65 | bestätigt
4 | architecture | 690–699 | `apply_pending_window` ist ein zweiter, nur vom Selbsttest genutzter Fenster-Anwender | 90 | korrigiert
5 | config | 125–133 | `keep_window_shown` ohne `cfg`-Gate — auf Nicht-Windows ohne Testtarget mutmaßlich `dead_code` | 40 | korrigiert
6 | dead-code | 686–699 | `apply_pending_window` ist im Produktionspfad tot; der Selbsttest prüft eine andere Funktion als die Produktion | 80 | bestätigt
7 | dead-code | 649–653 | `LateShell::save_pref` ist eine redundante Override des Default-Verhaltens | 95 | bestätigt
8 | dead-code | 131–133 | keep_window_shown ohne cfg-Gate ist auf Nicht-Windows-Nicht-Test-Builds ungenutzt | 75 | bestätigt
9 | docs | 517 | Doc-Kommentare verweisen auf gelöschtes `ui/` und eine Preview-Beschreibung hängt an der falschen Funktion | 85 | korrigiert
10 | docs | 1113–1116 | Doc-Kommentare in cli.rs falsch platziert, verweisen auf gelöschtes src-tauri und nennen Ticketnummer | 90 | korrigiert
11 | docs | 1113–1116 | Doc-Kommentar von preview_window_size falsch zugeordnet und mit unbelegter Aussage | 95 | bestätigt
12 | docs | 517 | Kommentare verweisen auf gelöschte `ui/` und `src-tauri/`; Ticket-Verweis; verrutschte Preview-Doku | 90 | korrigiert
13 | duplication | 605 | 18× identischer Lock-Recovery-Boilerplate in `spawn_pipe_app` | 95 | korrigiert
14 | duplication | 605 | 18× dasselbe Mutex-Poisons-Lock-Idiom für den geteilten OverlayState | 90 | korrigiert
15 | duplication | 605–1067 | Poison-Recovery steht 18-mal inline in `cli.rs`; `companion-backend` hat dafür bereits `LockExt` | 85 | korrigiert
16 | duplication | 605 | Poison-Recovery-Ausdruck 18-mal in `cli.rs`, obwohl `LockExt::lock_recover` im Backend (und für `Mutex` generisch) existiert | 80 | korrigiert
17 | duplication | 605 | Poison-Recovery-Idiom in cli.rs 18x, eigene Kopien in drei Dateien, LockExt liegt im Backend | 60 | korrigiert
18 | duplication | 642–685, 535–630 | LateShell delegiert alle 7 Shell-Methoden von Hand | 75 | korrigiert
19 | duplication | 605 | 18× Lock-Poison-Idiom in `cli.rs` ohne Helfer; EOF-`note_host_eof` an 5 Stellen | 90 | korrigiert
20 | duplication | 335–340, 444–475, 1117–1149 | Preview lädt die Runtime doppelt und ignoriert `--fixtures` bei der Fenstergröße | 95 | korrigiert
21 | duplication | 336–340 | Preview-Runtime wird zweimal geladen, Fixtures-Pfad zweimal gebaut | 90 | korrigiert
22 | duplication | 690–700, 702–750 | Zwei parallele Window-Applier; apply_pending_window ist nur noch Selftest-Code — mit abweichender Semantik | 70 | korrigiert
23 | duplication | 444–462 | `--preview`-Pfad berechnet Fixture-Verzeichnis und lädt `PreviewRuntime` zweimal; `preview_window_size` ignoriert `--fixtures` | 85 | bestätigt
24 | duplication | 445–459 | Standardpfad und Runtime-Laden in preview_app und preview_window_size doppelt | 85 | korrigiert
25 | duplication | 690–700 | Window-Anwendung hat einen doppelten Pending-Kern; Visibility-Show steht separat in `reassert_root_visibility` | 65 | korrigiert
26 | duplication | 444–476, 1117–1150 | Preview-Fixture-Pfad doppelt, preview_window_size ignoriert --fixtures und lädt Runtime doppelt | 65 | korrigiert
27 | duplication | 336–338, 1117–1149, 444–475 | Preview-Fenstergröße ignoriert `--fixtures` und lädt die Runtime ein zweites Mal | 85 | korrigiert
28 | duplication | 837–840 | Fünfmal kopierte Host-EOF-Behandlung; viermal kopierte Disconnect-Logzeile | 80 | korrigiert
29 | duplication | 832 | Verbindungsabbruch-Sequenz 5x in spawn_pipe_app kopiert | 70 | korrigiert
30 | duplication | 1117–1149 | `preview_window_size` parst `gameClientRectPx` per Hand-JSON statt core-Helper `client_rect` | 70 | korrigiert
31 | duplication | 445–451, 1118–1124, 336 | Fixtures-Verzeichnis zweimal identisch gebaut, preview_window_size ignoriert --fixtures — und die Runtime wird im Preview-Start zweimal geladen | 90 | korrigiert
32 | quality | 336–338 | preview_window_size ignoriert --fixtures und liest den Quellbaum | 80 | korrigiert
33 | quality | 764 | reassert_root_visibility ist pub, wird aber nur crate-intern genutzt | 85 | neu
34 | quality | 764 | `reassert_root_visibility` ist `pub`, wird aber nur crate-intern benutzt | 90 | korrigiert
35 | unused-export | 689–699 | apply_pending_window wird produktiv nicht aufgerufen – nur vom Windows-Selftest | 35 | neu
36 | unused-export | 131, 144, 163, 764, 1117, 1151 | Sichtbarkeiten über dem tatsächlichen Verbrauch (`pub`/`pub(crate)` ohne externen Aufrufer) | 95 | korrigiert
37 | unused-export | 689–699 | `apply_pending_window` wird im Produkt nicht mehr aufgerufen — nur noch vom Selftest | 80 | korrigiert
38 | unused-export | 764 | Zu weite Sichtbarkeiten in `cli.rs` — `pub`/`pub(crate)` ohne externen Konsumenten | 85 | korrigiert
39 | unused-export | 33 | Re-Export von `is_glow_initialisation_error` über `cli` hat keinen Konsumenten | 90 | neu

### `crates/companion-overlay/src/drag.rs` (7)

40 | dead-code | 36–46 | `PanelDrag::start` gibt einen immer-`true`-bool zurück | 90 | korrigiert
41 | dead-code | 36–45 | PanelDrag::start liefert konstant true, Produktion liest den Wert nie | 85 | bestätigt
42 | quality | 38–46 | `PanelDrag::start` gibt einen tautologischen bool zurück | 100 | bestätigt
43 | quality | 27–31 | `PanelDrag::new()` ist ein inhaltsleerer `Default`-Wrapper (Mikro-Befund aus Lauf 1, hier systematisch) | 55 | neu
44 | quality | 38–45 | PanelDrag::start gibt ein immer-wahres Bool zurück | 95 | bestätigt
45 | quality | 38–45 | (neu): `PanelDrag::start` gibt einen tautologischen bool zurück – immer `true` | 90 | neu
46 | quality | 38–45 | PanelDrag::start gibt immer true zurück | 90 | bestätigt

### `crates/companion-overlay/src/gate.rs` (24)

47 | architecture | 440–447 | Zwei echte Durchreich-Namen in `PanelGate` (`hold_visible`/`hold_open`, `evidence_left`/`remaining`) | 60 | korrigiert
48 | dead-code | 401–406 | `timers_visible` ist nur test-referenziert; die Produktlogik stellt das ODER anders her | 75 | korrigiert
49 | dead-code | 402–406 | `PanelGate::timers_visible` wird nur vom eigenen Test aufgerufen | 92 | bestätigt
50 | dead-code | 402–406 | `PanelGate::timers_visible` wird im Produkt nicht benutzt, nur von einem Test | 85 | korrigiert
51 | dead-code | 402–406 | `timers_visible` ist nur in Tests aufgerufen, die Produktion wiederholt die OR-Regel inline | 75 | bestätigt
52 | duplication | 425–457 | Zwei parallele Hold-Config-Resolver mit abweichender ItemDiff-Regel | 65 | korrigiert
53 | duplication | 425–427 | Hold-Logik (`holdConfigFor`/`panelHoldVisible`) zweifach in `companion-core` plus Kopien im Gate | 50 | korrigiert
54 | duplication | 255–277 | Deadline-/TTL-Ableitung des Augment-Gates dupliziert die Core-Logik (`augments.rs`) | 70 | korrigiert
55 | duplication | 282 | MAX_SAFE_INTEGER-Konstante und Safe-Integer-Prüfung mehrfach definiert (gate.rs ×2 weitere Stellen) | 80 | neu
56 | duplication | 281–286 | Safe-Integer-Prädikat (`MAX_SAFE_INTEGER`) viermal als f64-Definition vorhanden | 88 | korrigiert
57 | duplication | 455–457, 449–452 | Hold-Sichtbarkeitsprüfung dreimal (core ×2 Typen, overlay ×1) | 88 | bestätigt
58 | duplication | 413–422 | Default-Schalter-Regel doppelt zu `read_switch` und den Registry-Defaults | 70 | korrigiert
59 | duplication | 166–185 | Grenzlogik für das Evidenzalter zweimal implementiert (`Bound::left` und `Bound::left_ms`) | 40 | korrigiert
60 | duplication | 21 | EVIDENCE_TTL (1200 ms) ist in drei Crates dreimal definiert | 95 | bestätigt
61 | duplication | 282 | `MAX_SAFE_INTEGER`-Konstante in `gate.rs` doppelt zur Schalen- und Core-Konvention | 60 | neu
62 | duplication | 15–21 | 1200-ms-Evidenz-TTL in drei Konstanten (Relic-`FRAME_TTL_MS` ist ein anderer Begriff) | 70 | korrigiert
63 | duplication | 282 | (neu): `MAX_SAFE_INTEGER`-Konstante und Safe-Integer-Prädikat doppelt im Overlay-Crate | 40 | neu
64 | duplication | 449–457 | Hold-Prädikat im PanelGate doppelt implementiert (`hold_open` und `hold_allows`) | 60 | korrigiert
65 | unused-export | 402–406 | PanelGate::timers_visible ohne Produktaufrufer | 78 | bestätigt
66 | unused-export | 404–406 | `timers_visible` nur von Tests genutzt; die OR-Entscheidung lebt produktiv als Boolean-Paar | 88 | bestätigt
67 | unused-export | 404–406 | Zwei nur von Tests genutzte pub-Methoden ohne Produktaufrufer | 90 | korrigiert
68 | unused-export | 402–406 | `PanelGate::timers_visible` wird nur von Tests benutzt, die Produktion fragt die beiden Gates getrennt ab | 90 | korrigiert
69 | unused-export | 21, 214–216 | `pub`-Konstanten und -Methode ohne Konsumenten außerhalb der eigenen Datei | 85 | neu
70 | unused-export | 120, 214 | Vier pub-Methoden nur in der eigenen Datei genutzt (Panel::freshness, WallObservation::age_ms, Call::command, OpenCalls::len) | 75 | neu

### `crates/companion-overlay/src/hydration.rs` (5)

71 | quality | 65–76, 127 | `Call::args` unterscheidet drei Fälle mit identischem Ergebnis (`{}` für jede Variante) | 65 | neu
72 | unused-export | 57 | Nur intern oder nur von Tests benutzte `pub`-Zugriffe in hydration/jungler/jungle_route/gate | 85 | korrigiert
73 | unused-export | 102–105 | `OpenCalls::len` wird nur vom eigenen `is_empty` benutzt | 92 | neu
74 | unused-export | 57, 103–109 | Zwei `pub`-Methoden ohne externe Aufrufer — Sichtbarkeit enger fassen bzw. totes `len` | 85 | neu
75 | unused-export | 102–105 | `OpenCalls::len` ist pub, wird außerhalb der Datei aber nirgends aufgerufen | 95 | korrigiert

### `crates/companion-overlay/src/icons.rs` (3)

76 | duplication | 168–224 | PNG-Dekodierung zweimal (Overlay-RGBA, Backend-BGR) mit geteilter Normalisierungslogik | 70 | bestätigt
77 | duplication | 168–195 | PNG-Decode-Kopf zweimal aufgebaut (Icon-Cache und Vision-Template) | 25 | korrigiert
78 | unused-export | 168 | `pub`-API ohne Produktaufrufer, nur von Tests genutzt — icons::decode_png, backend_pipe::startup_into und startup | 85 | korrigiert

### `crates/companion-overlay/src/jungle_route.rs` (9)

79 | duplication | 146–162 | Kubische Bezier-Bisektion dreifach implementiert | 60 | korrigiert
80 | duplication | 148–162 | Cubic-Bézier-Löser (Bisection) dreifach implementiert (overlay ×2, core ×1) | 92 | bestätigt
81 | duplication | 146–162 | Cubic-Bezier-Solver dreifach implementiert | 85 | bestätigt
82 | duplication | 148–162 | Kubische Bézier-Löser dreifach implementiert (overlay `ease_out`, core `ease_in_out`, loadscreen `ease`) | 80 | korrigiert
83 | duplication | 146–162 | Cubic-Bezier-Solver dreifach implementiert | 75 | korrigiert
84 | duplication | 72–101 | Animations-Uhr-Muster (started/animating/switched_on) in RingClock und PulseClock doppelt | 85 | korrigiert
85 | duplication | 61–63 | `ring_animates` dupliziert `OverlayState::animates` (mit doppelter Negation am Aufrufer) | 95 | bestätigt
86 | duplication | 61–63 | `ring_animates` ist eine redundante Kopie von `OverlayState::animates` | 85 | bestätigt
87 | duplication | 82–84 | „Switched-on“-Kantenlogik der Animationsuhren (RingClock/PulseClock) doppelt | 45 | korrigiert

### `crates/companion-overlay/src/jungler.rs` (6)

88 | dead-code | 57–59 | Test-only Accessor `PulseClock::started_ms`; `RingClock::observe`-`bool` produktiv verworfen | 65 | korrigiert
89 | duplication | 80–88 | `is_danger`/`has_fresh_strip` spiegeln Fragmente von `Content::animates_at` im Core | 55 | neu
90 | duplication | 80–88 | Danger- und Strip-Prädikate in `jungler.rs` sind keine Duplikate von `Content::animates_at`, sondern dessen Einzelteile | 55 | korrigiert
91 | test-obsolete | 56–59 | Test-only Accessor `started_ms` und ungenutzte bool-Rückgabe in den Animationsuhren | 50 | korrigiert
92 | unused-export | 56–59 | `PulseClock::started_ms()` ist reine Test-Sichtbarkeit ohne Produktnutzer | 80 | korrigiert
93 | unused-export | 57–59 | `PulseClock::started_ms` ist ein toter Getter; übrige Helfer sind nur eine Sichtbarkeits-Option | 70 | korrigiert

### `crates/companion-overlay/src/layout.rs` (9)

94 | architecture | 25–27 | Zu weite `pub`-Sichtbarkeit in den Shard-Dateien (keine Zeilenersparnis, nur API-Hygiene) | 80 | korrigiert
95 | duplication | 93–100 | Neun `js_round`-Kopien mit drei verschiedenen Semantiken statt dreier | 65 | korrigiert
96 | duplication | 95–101 | `js_round` neunfach kopiert — auch in `layout.rs` | 90 | korrigiert
97 | duplication | 95–100 | `js_round` in `layout.rs` ist eine von 8 Src-Kopien mit zwei Semantiken | 80 | korrigiert
98 | duplication | 93–100 | `js_round` mehrfach definiert, mit abweichender Tie-Regel | 75 | korrigiert
99 | duplication | 93–100 | js_round neunfach definiert, NaN-Zweig in layout.rs redundant | 70 | korrigiert
100 | quality | 25–27 | Überweite `pub`-Sichtbarkeit und test-only API (Sammelfinding) | 85 | korrigiert
101 | unused-export | 25–27 | Nur dateiintern genutzte Items sind unnötig `pub` (inkl. neu: `WallObservation::age_ms`) | 90 | korrigiert
102 | unused-export | 25–27 | Vier Konstanten sichtbarer als nötig (pub nur intern genutzt) | 85 | korrigiert

### `crates/companion-overlay/src/lib.rs` (8)

103 | dead-code | 51–61 | Spike-Funktion `demo_panel` mit Smoke-Test im Crate-Root | 92 | bestätigt
104 | dead-code | 52–61 | `demo_panel` ist toter Spike-Code, nur der Smoke-Test ruft ihn auf | 95 | korrigiert
105 | dead-code | 51–61 | Spike-Panel `demo_panel` samt Smoke-Test ist Produkt-Totcode | 95 | bestätigt
106 | dead-code | 52–61 | `demo_panel` ist ein ungenutzter Spike aus dem egui-Proof-of-Concept | 90 | korrigiert
107 | dead-code | 50–61 | `demo_panel` ist toter Spike-Code, nur der Smoke-Test nutzt ihn | 92 | bestätigt
108 | test-obsolete | 51–61 | Spike-Platzhalter `demo_panel` nur noch von einem Smoke-Test genutzt | 90 | korrigiert
109 | test-obsolete | 51–61 | Spike-Platzhalter `demo_panel` samt Smoke-Test entfernen | 85 | bestätigt
110 | unused-export | 51–61 | Spike-Funktion demo_panel nur vom Smoke-Test benutzt | 92 | bestätigt

### `crates/companion-overlay/src/minimap.rs` (6)

111 | duplication | 142–152 | Fenster-Origin zweimal abgeleitet, mit widersprüchlicher Validierung und Rundung | 85 | bestätigt
112 | duplication | 139–151 | Zwei `origin_of`-Funktionen mit abweichender Rundung und zwei `Origin`-Typen | 60 | korrigiert
113 | duplication | 142–154 | Duplikat `origin_of` in minimap.rs und panels/augment_badges.rs | 60 | korrigiert
114 | duplication | 142–151 | Zwei `origin_of` mit abweichender Rundung und Validierung | 60 | korrigiert
115 | duplication | 139–151 | Fensterursprung zweimal berechnet, mit abweichender Rundung und verschiedenen Origin-Typen | 60 | korrigiert
116 | duplication | 142–152 | Zwei `origin_of`-Implementierungen für dieselbe Viewport-Abfrage | 85 | korrigiert

### `crates/companion-overlay/src/move_mode.rs` (7)

117 | docs | 3 | Doc-Verweise auf gelöschte `ui/`-Dateien und auf ein nicht existierendes `tools/oracle/` | 85 | korrigiert
118 | test-redundancy | 132–135 | Test-only Wrapper `Retained::apply` in Produktcode (vier statt drei Test-Aufrufe) | 70 | korrigiert
119 | test-redundancy | 133–136 | `Retained::apply` hat keinen Produktnutzer — nur der Move-Mode-Test ruft ihn | 88 | bestätigt
120 | unused-export | 133–135 | `Retained::apply` wird nur von Tests benutzt | 90 | bestätigt
121 | unused-export | 132–135 | `Retained::apply` ist ein reiner Test-Wrapper ohne Produktkonsument | 90 | neu
122 | unused-export | 132–135 | `Retained::apply` nur von Tests benutzt | 95 | korrigiert
123 | unused-export | 132–135 | `Retained::apply` wird nur von Tests benutzt | 90 | bestätigt

### `crates/companion-overlay/src/panels/augment_badges.rs` (20)

124 | architecture | 160–171 | `plate_width`, `plate_rect` und `origin_of` in `augment_badges.rs` sind zu weit sichtbar | 85 | korrigiert
125 | duplication | 78–85 | Bold-Family-Fallback (`has_bold` → JetBrainsMono-Bold, sonst Fallback) an 7 Stellen kopiert | 85 | korrigiert
126 | duplication | 80–84 | Bold-Font-Auflösung (`has_bold ? BOLD_FAMILY : fallback`) in jedem Panel neu gebaut | 70 | korrigiert
127 | duplication | 189–200 | `origin_of` existiert zweimal mit leicht verschiedener Semantik | 70 | korrigiert
128 | duplication | 120–183 | Badge-Textzeilen werden pro Platte zweimal layoutet | 85 | bestätigt
129 | duplication | 189–197 | Zwei egui-`origin_of`-Helfer mit fast identischem Körper (Rounding-Differenz) | 85 | bestätigt
130 | duplication | 189–197 | `origin_of` existiert doppelt (augment_badges und minimap), mit unterschiedlichem Verhalten | 45 | bestätigt
131 | duplication | 275–277 | Dreifache identische Ein-Zeilen-Kopie `child`/`child_ui`/`row_ui` in Panels | 85 | korrigiert
132 | duplication | 275–277 | Dreifach identischer `child`-Helfer in Panels | 90 | bestätigt
133 | duplication | 183–197 | Zwei `origin_of`-Implementierungen mit unterschiedlichem Verhalten (und verschiedenen Typen) | 40 | korrigiert
134 | duplication | 275–277 | Identischer `child`-Ui-Helfer dreimal in den Panels | 95 | korrigiert
135 | duplication | 275–277 | Identische `child()`/`child_ui()`/`row_ui()`-Einzeiler in drei Panels | 95 | bestätigt
136 | performance | 160–171 | Augment-Plates bauen Schriften und Textlayouts pro Plate und Frame doppelt | 35 | korrigiert
137 | quality | 153–172, 289–295, 343 | Augment-Plates bauen Text-Layouts pro Frame doppelt auf (Messung + Anzeige), inkl. Font-Lookups pro Plate | 70 | korrigiert
138 | quality | 160–171 | Doppelte Textlayouts pro Plate und Frame | 40 | bestätigt
139 | unused-export | 160 | Überbreite `pub`-Fläche: nur intern genutzte Symbole ohne jede externe Namensnutzung | 90 | korrigiert
140 | unused-export | 160 | Überdehnte Sichtbarkeit und test-only API in Produktmodulen (vier Stellen) | 75 | korrigiert
141 | unused-export | 160 | `pub`-Exporte ohne Aufrufer außerhalb der Datei (augment_badges/heatmap/layout) | 90 | bestätigt
142 | unused-export | 160 | Über-öffentliche Items ohne externen Produktnutzer (Sichtbarkeit zu weit) | 80 | korrigiert
143 | unused-export | 160–189 | Überweite `pub`-Sichtbarkeit für items, die nur in der eigenen Datei (oder gar nicht produktiv) genutzt werden | 80 | korrigiert

### `crates/companion-overlay/src/panels/heatmap.rs` (6)

144 | docs | 3–4 | Modul-Doku verweist auf gelöschte `ui/`-Dateien | 60 | korrigiert
145 | duplication | 130–148 | Text-Layout-Helfer in mehreren Panels (ein bitidentisches Paar außerhalb des Scopes) | 70 | korrigiert
146 | duplication | 130–148 | Identische Text-Layout-Helfer in heatmap.rs, jungler.rs und jungle_route.rs | 90 | korrigiert
147 | duplication | 130–148 | Gleiches LayoutJob-Grundmuster in mehreren Panel-Textfunktionen kopiert | 40 | korrigiert
148 | unused-export | 81 | `heatmap::image` und `move_mode::HINT_PREFIX` ohne externen Nutzer | 88 | neu
149 | unused-export | 81 | `heatmap::image` ist nur dateiintern benutzt, aber `pub` | 95 | bestätigt

### `crates/companion-overlay/src/panels/item_diff_scoreboard.rs` (24)

150 | architecture | 272–283 | Hintergrundmodus als Pref-String und 9 positionelle Parameter in item_diff paint | 40 | korrigiert
151 | architecture | 131–135 | Item-Diff-Scoreboard: hart kodierte Farben statt Theme-Palette (Beobachtung) | 35 | korrigiert
152 | dead-code | 345–381 | Totes Hintergrund-Rendering `full`/`subtle` im Item-Diff, gespeist von einem Schlüssel ohne Schreiber | 55 | bestätigt
153 | duplication | 137–180 | Drei Varianten für „Text mit Outline“ (8-Nachbarn, 16-Winkel-Kopien, Schatten-Offsets) | 70 | korrigiert
154 | duplication | 100–114 | Dezimalzeichen-Logik der Kompaktzahl handgerollt statt Kern-Helfer | 55 | bestätigt
155 | duplication | 124–129 | Trivial-Wrapper `row_order` ohne eigene Logik | 90 | bestätigt
156 | duplication | 161–171 | Text-Outline durch versetzte Galley-Kopien zweimal handimplementiert | 65 | korrigiert
157 | duplication | 109–113 | Dezimalkomma-Regel für de/es/fr steht doppelt (Overlay und Core) | 60 | bestätigt
158 | duplication | 100–113 | `number()` in `item_diff_scoreboard` ist eine zweite, abweichende Compact-Zahlformatierung neben `fmt_compact` in companion-core | 45 | korrigiert
159 | duplication | 154–181, 249–268 | Outline-/Schatten-Farbliterale zweifach in `item_diff_scoreboard.rs` | 45 | korrigiert
160 | duplication | 131–135 | Farb-Konstanten am Panel vorbei, `GOLD` dupliziert `Theme.gold` | 65 | bestätigt
161 | duplication | 100–114 | Zwei kompakte Zahlenformatierer mit unterschiedlicher Ausgabe (nur zur Entscheidung, keine Zusammenführung empfohlen) | 40 | korrigiert
162 | duplication | 169 | Halo-/Schatten-Farbliterale doppelt im Item-Diff – Hilfsfunktion für Galley und Pfeil so nicht möglich | 65 | korrigiert
163 | performance | 205–229 | `difference()` layoutet denselben Text zweimal pro Frame – zweite Layout-Stelle ist der redundante Teil | 30 | korrigiert
164 | quality | 124–129 | row_order ist ein Ein-Zeilen-Wrapper ohne eigene Invariante | 80 | korrigiert
165 | quality | 194–220, 137–148 | `difference()` layoutet jeden Label-Text doppelt (Messung + `text()`) | 90 | korrigiert
166 | quality | 80–94, 124–131 | `placement()` wiederholt `22.0 * scale` dreimal; `row_order()` ist ein Ein-Aufrufer-Wrapper | 75 | korrigiert
167 | quality | 124–129 | Toter Ein-Zeilen-Wrapper `row_order` in `item_diff_scoreboard.rs` | 85 | bestätigt
168 | quality | 124–129 | `row_order` ist ein einzeiliger Wrapper mit irreführendem Kommentar | 60 | bestätigt
169 | quality | 273–423 | `paint()` in `item_diff_scoreboard.rs` ist ~150 Zeilen mit drei Hintergrund-Modi — Tab-Zeichnen abspalten | 50 | korrigiert
170 | quality | 137–145 | Boolesche Parameterkaskade (`outline`, `centered`) und String-Parameter `background` im Item-Diff | 35 | korrigiert
171 | quality | 428–440 | Testname verspricht mehr, als der Test prüft – `delta`-Ergebnisse sind teilweise schon abgedeckt | 55 | korrigiert
172 | unused-export | 17 | `placement`/`number`/`Placement` in `item_diff_scoreboard.rs` sind nur testweise `pub` | 70 | korrigiert
173 | unused-export | 17–22, 25 | `Placement` und `placement()` sind extern nur von Tests genutzt | 75 | neu
