# Ticket B-ov-05

## Owned paths
- `crates/companion-overlay/src/store.rs`
- `crates/companion-overlay/src/system_fonts.rs`
- `crates/companion-overlay/src/theme.rs`
- `crates/companion-overlay/src/window.rs`
- `crates/companion-overlay/src/writes.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-ov-05.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-ov-05.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (147 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-overlay/src/store.rs` (64)

1 | architecture | 84–157 | `Parsed<T>` speichert jeden Payload doppelt — typisiert und als abgeflachte Skalare; `typed()`-Zugriff ist tot | 80 | bestätigt
2 | architecture | 924–935 | Jungler-Aufzeichnung der Canvas-Befehle ist Test-Instrumentierung im Produktionsstruct | 70 | bestätigt
3 | architecture | 924–934 | Canvas-Aufzeichnungs-Hooks nur für Tests im Produktzustand | 60 | korrigiert
4 | architecture | 524–526 | Frame-Kopie des gesamten Stores bei jeder Revisionsänderung (Performance-Verdacht) | 15 | korrigiert
5 | dead-code | 384–388 | Vier Empfangs-Felder ohne Produktleser, Getter nur für Tests | 75 | korrigiert
6 | dead-code | 385–388 | Vier Empfangsfelder in OverlayState nur in Produktion geschrieben, Getter nur von Tests genutzt | 70 | korrigiert
7 | dead-code | 385–388 | Vier Event-Zustände werden in Produktion nur geschrieben | 70 | korrigiert
8 | dead-code | 386–389 | Vier Store-Felder mit Accessoren werden nur von Integrationstests gelesen | 65 | korrigiert
9 | dead-code | 385–388 | Vier gespeicherte Event-Empfänge werden produktiv nie gelesen | 90 | bestätigt
10 | dead-code | 385–388 | Empfangs-Zeitstempel für `overlay-control`, `global_key`, `loading_screen`, `app_storage_changed` (und Getter `move_mode()`) werden gespeichert, aber von keinem Produktpfad gelesen | 80 | korrigiert
11 | dead-code | 1428–1443 | Receipt-Getter `global_key()`, `loading_screen()`, `app_storage_changed()` nur von Tests gelesen | 60 | bestätigt
12 | dead-code | 70–74 | Tote und nur-testgenutzte Getter (`typed`, `received_at`, `loadscreen_view`) | 80 | korrigiert
13 | dead-code | 83–116 | `Parsed<T>::typed()` ohne Aufrufer, Feld `typed` nur dafür gehalten | 90 | bestätigt
14 | dead-code | 1420–1426 | Getter `move_mode()` und `overlay_control()` nur von Tests gelesen; Feld `overlay_control` produktiv ungenutzt | 75 | neu
15 | dead-code | 83–116 | `Parsed::typed()` ist ohne Aufrufer, das Feld `typed` dient nur der Ableitung | 95 | bestätigt
16 | dead-code | 1468–1472 | `loadscreen_view()`-Getter wird nur von Integrationstests gelesen | 60 | neu
17 | dead-code | 69–74 | `Received::received_at()`-Methode wird nur von Tests genutzt (Feld steht daneben) | 80 | neu
18 | dead-code | 1469–1471 | Getter `loadscreen_view()` wird nur von Tests gelesen — Feld ist nötig, Accessor nicht | 92 | neu
19 | dead-code | 113–115 | `Parsed::typed()` ohne jeden Aufrufer | 95 | bestätigt
20 | duplication | 1585–1651 | Relic-Snapshot-Validierung doppelt, Strenge divergiert | 90 | korrigiert
21 | duplication | 1586–1651 | Relic-Snapshot-Validator doppelt, mit abweichender Strenge | 85 | bestätigt
22 | duplication | 1585–1651 | Relic-Snapshot-Validierung existiert zweimal — `store.rs` vs. `companion-core::overlay_cards::relic` | 80 | bestätigt
23 | duplication | 1586–1657 | Relic-Snapshot-Validierung doppelt implementiert (store.rs vs. companion-core) — mit zwei echten Abweichungen | 95 | korrigiert
24 | duplication | 1586–1651 | Relic-Snapshot-Validierung doppelt, mit abweichender Strenge | 85 | korrigiert
25 | duplication | 1585–1651 | `validRelicSnapshot` ist doppelt implementiert, die Varianten weichen ab | 65 | korrigiert
26 | duplication | 1586–1651 | Relic-Snapshot-Validierung in `store.rs` dupliziert Core `valid_snapshot` — mit abweichender, testgepinnter Exakt-Schlüssel-Regel | 85 | korrigiert
27 | duplication | 1612–1649 | Relikt-Snapshot-Validator und Highwater doppelt, Schlüsselprüfung weicht ab | 80 | bestätigt
28 | duplication | 84–170 | `Parsed<T>` hält Payload-Felder doppelt — lose Felder spiegeln die typisierte Kopie, `typed()` hat keinen Aufrufer | 75 | korrigiert
29 | duplication | 84–170 | `Parsed<T>` führt Payload doppelt — `typed` plus sechs Mirror-Felder | 85 | korrigiert
30 | duplication | 528–541 | `with_page_clock` / `with_wall_clock` nur für Tests, neben `set_clocks` | 85 | korrigiert
31 | duplication | 65–75 | `Parsed`-Helferspiegel teils ungenutzt, `typed()` komplett tot, `Received::received_at()` dupliziert das Feld | 85 | korrigiert
32 | duplication | 1558–1560 | `OverlayState::language()` macht einen String-Umweg über `ui_lang`, den jeder Lang-Leser rückgängig macht | 85 | korrigiert
33 | duplication | 733–738 | Zwei identische Clock-Structs in companion-core und zwei identische Konstruktoren in store.rs | 85 | bestätigt
34 | duplication | 733–738 | Identische `Clocks`-Struktur zweimal in companion-core, zweimal identisch konstruiert | 85 | bestätigt
35 | duplication | 530–549 | Drei Clock-Setter duplizieren `touch()` + Zuweisung | 90 | bestätigt
36 | duplication | 1586 | `MAX_SAFE_INTEGER`-Literal und Safe-Integer-Prädikat lokal statt in `companion-core` | 85 | bestätigt
37 | duplication | 786–793 | Wake-Marge dreimal, Wake-Arithmetik zweimal in store.rs | 65 | bestätigt
38 | duplication | 211–287 | `system_wall_ms` in preview.rs dupliziert stores `unix_now_ms` bytegleich; Page/Wall-Clock-Parallelität nur Beobachtung | 95 | korrigiert
39 | duplication | 289–293 | Wall-Clock-Helfer zweimal mit identischem Körper | 90 | bestätigt
40 | duplication | 1585–1586 | MAX_SAFE_INTEGER fünfmal definiert, f64-Sicherheitsprüfung viermal | 75 | korrigiert
41 | duplication | 813–820 | Zweimal (plus Sonderfall) dasselbe Abholmuster für Anfrage-Warteschlangen | 55 | korrigiert
42 | duplication | 1585–1586 | `MAX_SAFE_INTEGER` als f64-Konstante mehrfach definiert | 85 | korrigiert
43 | duplication | 67–73 | `Received::received_at()` dupliziert das öffentliche Feld `received_at` | 90 | neu
44 | quality | 786 | Wiederholte Wake-Dauer- und Repaint-Muster in store.rs | 55 | korrigiert
45 | quality | 1323–1340 | `scoreboard_client_rect()` klont und deserialisiert zwei JSON-Teilbäume — pro Frame | 80 | korrigiert
46 | quality | 543–551 | Drei Wege zur Uhren-Injektion, `set_clocks` nur im Preview-Pfad | 40 | korrigiert
47 | quality | 1374–1377 | Zwei Varianten derselben Repaint-Anforderung, eine davon nur unter Windows | 80 | korrigiert
48 | quality | 1558–1560 | `OverlayState::language()` wird als String zurückgegeben und sofort zurückübersetzt | 85 | korrigiert
49 | quality | 822–833 | Fehlertext der Snapshot-Antworten wird in allen Commit-Methoden verworfen | 40 | korrigiert
50 | quality | 306–340 | `PrefCache`-Clone sperrt vier Mutexes und klont Strings bei jedem `OverlayState`-Clone | 80 | bestätigt
51 | quality | 1558–1560 | `language()` allokiert pro Aufruf einen `String` und wird anschließend revalidiert | 85 | korrigiert
52 | quality | 1564–1566 | Präfix "lsField_" als Literal, obwohl core mit keys::ls_field die Schlüsselbildung kennt | 55 | bestätigt
53 | quality | 198–201 | `FrameAnchor::elapsed_secs` ist `pub`, wird aber nur in store.rs genutzt | 90 | korrigiert
54 | quality | 1323–1339 | Unnötige Allokation der Scoreboard-Rechtecke pro Frame | 35 | bestätigt
55 | test-obsolete | 70–73 | Tote und nur von Tests genutzte pub-Helfer in store.rs | 75 | bestätigt
56 | test-redundancy | 924–934 | Test-Hooks für Canvas-Aufzeichnung im Produktions-Store | 25 | korrigiert
57 | test-redundancy | 70–74 | `Received::received_at()` dupliziert das gleichnamige pub-Feld | 85 | korrigiert
58 | unused-export | 384–388 | Receipt-only-Felder und -Getter für nicht-autoritative Events (`overlay_control`, `global_key`, `loading_screen`, `app_storage_changed`) | 80 | bestätigt
59 | unused-export | 84–93 | `Parsed::typed()` ohne Aufrufer und doppelte Felder `enabled`/`revision` | 85 | bestätigt
60 | unused-export | 530–541 | Test-only pub-API auf `OverlayState` (Clock-Builder, Jungler-Rekorder, Loadscreen-View) | 80 | korrigiert
61 | unused-export | 65–74 | Drei öffentliche Accessoren ohne Produktionsaufrufer | 75 | korrigiert
62 | unused-export | 71–73 | Kleine überflüssige Hüllen: `Received::received_at()`, publisches `FrameAnchor::elapsed_secs`, Einzeiler `visibility_repaint` | 95 | korrigiert
63 | unused-export | 71–73 | `Received::received_at()` dupliziert das pub-Feld — nur Testaufrufer | 90 | neu
64 | unused-export | 530–543 | Nur von Tests benutzte Store-Helfer als `pub` im Produkt-API — bestätigt, aber kein Löschkandidat | 90 | korrigiert

### `crates/companion-overlay/src/system_fonts.rs` (13)

65 | architecture | 170–177 | Doppelte Font-Validierung an zwei Grenzen — Leser filtern, Installierer filtert dieselben System-Faces erneut | 60 | korrigiert
66 | dead-code | 30–38 | `impl From<Vec<u8>> for FaceFile` nur von Tests benutzt – aber an 22 Stellen | 50 | korrigiert
67 | duplication | 30–38 | `FaceFile`-Struct-Literale an drei Stellen ohne gemeinsamen Konstruktor | 35 | neu
68 | duplication | 136–140 | Tag-Filterung für VariationCoords/Lokation an zwei Stellen (system_fonts.rs + theme.rs) | 85 | korrigiert
69 | duplication | 170–172 | `usable(std::fs::read(p).ok(), Script::Latin)` dreifach in theme.rs | 35 | korrigiert
70 | duplication | 170–176 | `read` + `usable` an drei Stellen in theme.rs ausgeschrieben | 50 | korrigiert
71 | duplication | 136–140 | Tag→skrifa-Iterator an zwei Stellen wortgleich dupliziert | 55 | korrigiert
72 | duplication | 139 | OpenType-Tag-Validierung an zwei Konsumenten wortgleich (dritter Ort ist der Erzeuger) | 80 | korrigiert
73 | duplication | 136–140 | Gleiche Tag-Filterregel an zwei Stellen wortgleich | 55 | korrigiert
74 | unused-export | 17, 170–177, 205–214, 244–253, 305 | Überbreite `pub`-Fläche in `system_fonts.rs` — interne Helfer als öffentliche API, ein generischer Helfer für einen Produktiv-Aufruf | 75 | korrigiert
75 | unused-export | 244 | `pub read_face` ohne produktiven Aufrufer außerhalb des Moduls | 95 | bestätigt
76 | unused-export | 305 | `pub mod directwrite` nur crate-intern genutzt | 85 | neu
77 | unused-export | 244–253 | `pub fn read_face` nur intern genutzt | 85 | bestätigt

### `crates/companion-overlay/src/theme.rs` (55)

78 | architecture | 434–443, 566–568 | Weiterreich-Kette `install_fonts → install_fonts_with → install_fonts_and_faces` — Mittelstufe ohne Aufrufer außerhalb der Kette | 85 | bestätigt
79 | architecture | 663–680 | LeagueSans-Fallback liest Windows-Schriften außerhalb der Injektionsnaht | 55 | bestätigt
80 | architecture | 663–680 | Windows-Schriftladen mit I/O im Injektionspfad, dreifache Windir-Ermittlung, `arialbd.ttf` doppelt geladen | 50 | korrigiert
81 | architecture | 852–854, 861–876, 878–884 | Doppelter Einstieg `read_system_faces_from`/`read_system_faces_with` | 80 | korrigiert
82 | architecture | 489–502, 660–685 | `install_fonts_and_faces` liest LeagueSans-Dateien selbst von der Platte — I/O im Installations-Seam, der „Faces hereingereicht" verspricht | 75 | bestätigt
83 | architecture | 663–680 | Windows-Dateizugriff im Font-Seam `install_fonts_and_faces` | 70 | korrigiert
84 | dead-code | 434–444 | `install_fonts`/`install_fonts_with` nur von Tests genutzt (3 Aufrufer, nicht 2) | 80 | korrigiert
85 | dead-code | 62–75 | Fünf `Theme`-Felder werden in Produktion nie gelesen (`off`, `ok`, `danger`, `gold`, `radius_sm`) | 90 | korrigiert
86 | dead-code | 62 | Sechs Palettenfelder ohne Produktlesung (nur Golden-Token-Tests) | 50 | korrigiert
87 | dead-code | 62 | Theme-Felder ohne Produktleser: `off`, `ok`, `danger`, `gold`, `radius_sm`, Jungler-`muted_text` | 40 | korrigiert
88 | dead-code | 140 | `JunglerPalette::muted_text` wird nie gezeichnet — Muted-Detail-Text nutzt `palette.detail` | 95 | bestätigt
89 | docs | 4–5 | Veraltete Verweise auf das gelöschte ui/-Verzeichnis und auf ein nicht vorhandenes `npm run oracle` | 95 | bestätigt
90 | docs | 4–5 | Veraltete Herkunftsverweise auf gelöschte Pfade ui/ und src-tauri/ | 90 | korrigiert
91 | docs | 4–5 | Veraltete Doc-Verweise auf das gelöschte `ui/`-Verzeichnis | 85 | korrigiert
92 | duplication | 605–608 | FontData-Registrierung fünfmal ausgeschrieben, LeagueSans- und JetBrainsMono-Bold-Literale wiederholt | 85 | korrigiert
93 | duplication | 537–542, 548–552, 664–672, 822–845, 878… | Windows-Verzeichnis-Auflösung (`SystemRoot`/`WINDIR`/`C:\Windows`) an mehreren Stellen kopiert | 90 | korrigiert
94 | duplication | 434–445, 566–568 | Tote Wrapperkette `install_fonts`/`install_fonts_with` — nur Tests, kein Produktaufrufer | 90 | bestätigt
95 | duplication | 513–533 | `css_mono` und `league_sans` duplizieren die Logik von `installed_or` statt sie zu nutzen | 90 | korrigiert
96 | duplication | 513–521, 525–533, 772–790 | `league_sans` und `css_mono` duplizieren `installed_or` statt sie zu nutzen | 95 | bestätigt
97 | duplication | 513–533 | Familien-Existenzprüfung dreifach statt installed_or | 90 | bestätigt
98 | duplication | 513–533 | Font-Familie-Verfügbarkeit sechsmal kopiert statt über `installed_or` | 90 | korrigiert
99 | duplication | 513–520 | Gleiche „Familie installiert?"-Prüfung viermal kopiert | 90 | korrigiert
100 | duplication | 549–551 | Windows-Fontpfaden dreifach aufgelöst; LeagueSans-Dateien umgehen die SystemFaces-Naht | 50 | korrigiert
101 | duplication | 513–533 | `league_sans` und `css_mono` duplizieren den vorhandenen `installed_or`-Helfer | 95 | bestätigt
102 | duplication | 537–541 | Windows-Fonts-Verzeichnis und Windir-Auflösung mehrfach gebaut | 90 | bestätigt
103 | duplication | 895–904 | Bold-Familien-Fallback („installierte Bold-Familie oder Monospace“) an mehreren Stellen nachgebaut | 70 | korrigiert
104 | duplication | 537–541 | Windows-Schriftpfade mehrfach aufgelöst; LeagueSans liest am `SystemFaces`-Injektionspunkt vorbei | 60 | korrigiert
105 | duplication | 549, 665–667, 879 | Windows-Fontverzeichnis-Auflösung (Env + `C:\Windows`-Fallback + `Fonts`) dreifach, Latin-Leseprobe dreifach statt über `read_face` | 70 | korrigiert
106 | duplication | 513–520 | installed_or-Logik zweifach ausprogrammiert, has_bold wiederholt sie | 90 | bestätigt
107 | duplication | 537–541, 549–554, 663–681, 822–848, 877… | Windows-Fontverzeichnis dreimal gebaut; `LeagueSans`-IO versteckt im Installer statt in der System-Font-Naht | 65 | korrigiert
108 | duplication | 537–552, 665–672, 822–838, 878–884 | Windows-Fonts-Verzeichnis (`SystemRoot`/`WINDIR` + `Fonts`) dreimal gebaut | 90 | bestätigt
109 | duplication | 605–626 | Font-Registrierung fünfmal von Hand in `install_fonts_and_faces` | 70 | neu
110 | duplication | 538 | Windows-Verzeichnis und Fonts-Pfad mehrfach aufgelöst | 80 | bestätigt
111 | duplication | 155–207, 239–250, 293–314, 393, 404 | Wiederholte Hex-Literale in den Paletten-Konstruktoren statt benannter lokaler Token | 80 | korrigiert
112 | duplication | 513–521, 525–533, 772–790 | Font-Family-Fallback dreifach implementiert (`css_mono`/`league_sans` ignorieren `installed_or`) | 95 | korrigiert
113 | duplication | 562–568 | `install_fonts_with` ist ein einzeiliger Wrapper ohne externen Aufrufer — direkt `install_fonts_and_faces(.., SystemFaces::default())` schreiben | 95 | korrigiert
114 | duplication | 549 | Windows-Verzeichnisermittlung dreifach kopiert | 75 | bestätigt
115 | duplication | 514, 683, 736 | `LeagueSans`-Familienname als nacktes Literal dreimal statt benannter Konstante | 70 | neu
116 | duplication | 158 | Farbliteral `#262626` viermal in theme.rs statt einmal als Konstante | 45 | neu
117 | quality | 513–533, 772–790, 898–904 | Font-Family-Accessoren dupliziert und allokieren pro Aufruf im Frame-Pfad | 60 | korrigiert
118 | quality | 434–443 | install_fonts_with ist nur eine Durchreiche | 85 | korrigiert
119 | quality | 575–685 | `install_fonts_and_faces` — 110-Zeilen-Funktion mit vier Verantwortlichkeiten | 45 | korrigiert
120 | quality | 537 | Zu weit sichtbare Items ohne Außennutzung | 55 | korrigiert
121 | quality | 513–520 | `families()` allokiert bei jeder Schriftfamilien-Prüfung im Zeichenpfad | 35 | korrigiert
122 | unused-export | 430–443 | Testhelfer `install_fonts` und `install_fonts_with` in der Produktbibliothek | 75 | korrigiert
123 | unused-export | 434–443 | Font-Installer-Wrapperkette mit zwei produktiv ungenutzten Stufen | 80 | korrigiert
124 | unused-export | 434–443 | Nur von Tests genutzte Font-Helfer in theme.rs | 90 | korrigiert
125 | unused-export | 434–443 | `install_fonts`/`install_fonts_with` sind Testhelfer ohne Produktaufrufer | 80 | korrigiert
126 | unused-export | 434–443 | Zwei pub-Wrapper in theme.rs haben nur Test-Aufrufer | 75 | neu
127 | unused-export | 434–443 | `theme::install_fonts` ist reine Test-API ohne Produktaufrufer | 80 | bestätigt
128 | unused-export | 434–443 | Font-Wrapper `install_fonts` (pub) nur von Tests genutzt — Produktpfad ist `install_overlay_fonts` | 90 | bestätigt
129 | unused-export | 566–568, 537–541, 861–873 | Drei `pub`-Wrapper ohne jeden externen Aufrufer — API-Oberfläche unnötig groß | 85 | korrigiert
130 | unused-export | 537–542 | `system_mono_path` ist `pub` ohne Test und außerhalb des Windows-Zweigs ungenutzt — reines Datei-Internum als öffentliche API | 90 | neu
131 | unused-export | 537 | pub-Items, die nur intern genutzt werden | 80 | bestätigt
132 | unused-export | 537, 861 | `system_mono_path` und `read_system_faces_with` sind `pub`, werden aber nur in theme.rs selbst genutzt | 90 | neu

### `crates/companion-overlay/src/window.rs` (6)

133 | docs | 11–27 | Veraltete Tauri-/`src-tauri`-Verweise in Modul-Dokumentation nach dem D-71-Cutover | 90 | korrigiert
134 | docs | 1 | Stale Verweise auf gelöschte `ui/`- und `src-tauri/`-Pfade, `npm run oracle`, Ticket-Nummern | 90 | korrigiert
135 | duplication | 342–356, 359–375 | Nahezu identische Unit-Tests `identical_visible_apply_only_reasserts_topmost` / `identical_hidden_apply_does_nothing` | 90 | korrigiert
136 | duplication | 218–226 | ShowWindow-Sichtbarkeitsmapping und Titelsuche doppelt | 70 | korrigiert
137 | unused-export | 67–69 | `pub`-Sichtbarkeit ohne Produktkonsumenten (Nur-Datei-Items) in `window.rs` und `win_overlay.rs` | 85 | korrigiert
138 | unused-export | 67–69 | `pub` ohne externen Bedarf an drei Stellen (Sichtbarkeit, keine Logik) | 85 | neu

### `crates/companion-overlay/src/writes.rs` (9)

139 | architecture | 32–38, 24–28 | `WriteHost`-Name verspricht Schreibpfad, ist aber das allgemeine Invoke-Seam für Lese-Commands | 55 | korrigiert
140 | architecture | 43–82 | Semantisch doppelte Storage-Write-FIFO — bewusste Trennung nach Executor, keine Zusammenführung ohne Umbau | 75 | korrigiert
141 | duplication | 24–28 | Zwei FIFO-Schreibketten mit gleichem Vertrag über Crate-Grenzen | 25 | bestätigt
142 | duplication | 43–81 | FIFO-Schreibkette zweimal implementiert (Overlay-Prozess und Shell) | 35 | korrigiert
143 | duplication | 62–79 | FIFO-Schreibkette existiert zweimal — Overlay-`WriteChain` und App-`WriteQueue` | 60 | korrigiert
144 | quality | 74–79 | Redundantes map_err in WriteChain::run | 95 | korrigiert
145 | quality | 75–78 | Redundantes `map_err(to_string)` auf bereits String-Fehlertyp in `WriteChain::run` | 95 | bestätigt
146 | quality | 75–78 | Redundantes `map_err` auf bereits `String`-Fehlern in `writes.rs` | 95 | korrigiert
147 | quality | 55–59 | Schreibkette verwirft Tickets still, wenn der Drain-Task endet | 40 | korrigiert
