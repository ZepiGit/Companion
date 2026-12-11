# Ticket B-ovt-01

## Owned paths
- `crates/companion-overlay/tests/bridge_frame.rs`
- `crates/companion-overlay/tests/callouts.rs`
- `crates/companion-overlay/tests/catalog.rs`
- `crates/companion-overlay/tests/common/hangul_font.rs`
- `crates/companion-overlay/tests/common/mod.rs`
- `crates/companion-overlay/tests/common/wire_host.rs`
- `crates/companion-overlay/tests/drag.rs`
- `crates/companion-overlay/tests/evidence_clock.rs`
- `crates/companion-overlay/tests/font_render.rs`
- `crates/companion-overlay/tests/fonts.rs`
- `crates/companion-overlay/tests/gate.rs`
- `crates/companion-overlay/tests/heatmap.rs`
- `crates/companion-overlay/tests/hydration.rs`
- `crates/companion-overlay/tests/icons.rs`
- `crates/companion-overlay/tests/integration.rs`
- `crates/companion-overlay/tests/jungle_route_replay/mod.rs`
- `crates/companion-overlay/tests/jungler_replay/mod.rs`
- `crates/companion-overlay/tests/layout.rs`
- `crates/companion-overlay/tests/minimap_replay/mod.rs`
- `crates/companion-overlay/tests/minimap_tool.rs`
- `crates/companion-overlay/tests/move_mode.rs`
- `crates/companion-overlay/tests/move_mode_shell.rs`
- `crates/companion-overlay/tests/panel_augment_badges.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-ovt-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-ovt-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (138 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-overlay/tests/bridge_frame.rs` (7)

1 | duplication | 284–336 | Handgestrickter Raw-Wire-Host in `on_a_thread_pool_...` dupliziert `common/wire_host.rs::host` | 60 | korrigiert
2 | duplication | 290–308 | Raw-Host-Handshake in bridge_frame.rs dupliziert wire_host::host | 85 | korrigiert
3 | duplication | 286–308 | Roher Handshake im Bridge-Test dupliziert den Helfer in common/wire_host.rs | 70 | bestätigt
4 | quality | 11 | NoEvents-Warteschlange ist immer leer | 90 | bestätigt
5 | test-obsolete | 89–92 | Tautologischer Test pinnt nur die Konstante `MARKER_CAP` | 80 | bestätigt
6 | test-redundancy | 114–130 | Ereignis-Frame-Test wiederholt den ersten Golden-Schritt | 55 | korrigiert
7 | test-redundancy | 89–92 | Tautologischer Konstanten-Test `at_most_thirty_two_markers_reach_the_bridge` | 90 | korrigiert

### `crates/companion-overlay/tests/callouts.rs` (2)

8 | duplication | 90–95 | Sprachnotiz-Extraktion dreimal kopiert, eine Hilfsfunktion existiert schon | 85 | bestätigt
9 | quality | 364, 404–408 | Zwei Assertions auf den Recorder können nie fehlschlagen | 90 | bestätigt

### `crates/companion-overlay/tests/catalog.rs` (10)

10 | docs | 4 | Quellverweise auf nicht mehr im Repo vorhandene `ui/*.js` | 60 | bestätigt
11 | duplication | 1007–1025, 898–903, 922–932, 1702–1707,… | TestClock, Poll-Wartescheifen und generisches `until` doppelt zu panel_skills.rs | 85 | korrigiert
12 | duplication | 181–189 | Warteschleifen und Zählmuster mehrfach ausgeschrieben | 75 | korrigiert
13 | duplication | 1028–1057, 1091–1095, 1330–1336, 1587–1… | Wiederholtes Sync-/Clock-Setup, dreifache Leerlauf-Schleife und kopierte Fehler-JSONs (Lauf-1-F4) | 65 | korrigiert
14 | duplication | 29–47 | Preview-Fixture wird in catalog.rs und panel_skills.rs identisch geladen | 80 | neu
15 | duplication | 773–812 | Setup-Dopplung der Manifest-Wartetests | 45 | korrigiert
16 | quality | 876 | Ergebnisse von `follow`/`load` ohne Assertion verworfen | 60 | korrigiert
17 | quality | 29–47 | Fixture wird pro Aufruf neu gelesen und normalisiert | 40 | korrigiert
18 | test-redundancy | 1098–1108 | Retry-Backoff-Regel „fehlgeschlagener Retry hält einen vollen Backoff ab dem Fehler“ in drei Zuständen getrennt getestet | 40 | korrigiert
19 | test-redundancy | 415–421, 1412–1415 | Zwei Mikro-Tests prüfen nur Default-Zustände, die Nachbartests schon abdecken | 65 | korrigiert

### `crates/companion-overlay/tests/common/hangul_font.rs` (3)

20 | duplication | 20–30 | Neun identische install_test_fonts-Wrapper lesen dieselben zwei Font-Dateien | 75 | neu
21 | unused-export | 31–41 | hangul_font::install_files ist extern ungenutzt und einstufiger Wrapper zu viel | 95 | korrigiert
22 | unused-export | 32 | Unnötig breite Sichtbarkeit — install_files und Reply-Felder sind nur datei-intern genutzt | 90 | neu

### `crates/companion-overlay/tests/common/mod.rs` (1)

23 | docs | 1–4 | Modul-Kommentar verweist auf entfernten Oracle-Generator und gelöschte ui/-Dateien | 92 | korrigiert

### `crates/companion-overlay/tests/common/wire_host.rs` (3)

24 | duplication | 115–130 | Handshake-Sequenz in wire_host und bridge_frame dupliziert | 80 | korrigiert
25 | duplication | 124 | Hello-Zeile in Overlay-Tests handgebaut statt über `encode(&Message::Hello{…})` | 85 | korrigiert
26 | unused-export | 23–30 | Reply-Felder sind pub, werden aber außerhalb von wire_host nie gelesen oder konstruiert | 70 | neu

### `crates/companion-overlay/tests/drag.rs` (6)

27 | docs | 1–2 | Provenienzverweise auf nicht mehr vorhandene Dateien | 60 | korrigiert
28 | duplication | 216–291 | `a_release_frame_saves_the_final_pointer_position` baut ein zweites, handgestricktes Drag-Harness statt `DragRig` | 85 | korrigiert
29 | duplication | 215–293 | Release-Frame-Test baut denselben Rig manuell nach | 80 | korrigiert
30 | duplication | 143–155 | Zwei Recording-Shells mit doppeltem Trait-Gerüst | 65 | bestätigt
31 | duplication | 11–17 | Helfer SIZE, VIEW und pos doppelt in drag.rs und layout.rs | 60 | bestätigt
32 | test-redundancy | 118–138 | Placeholder-Namensprüfung auf Deutsch teilweise doppelt | 40 | korrigiert

### `crates/companion-overlay/tests/evidence_clock.rs` (6)

33 | docs | 269 | Herkunftsverweise auf nicht mehr vorhandene JS-Quellen | 70 | korrigiert
34 | duplication | 37–81, 91–97, 210–218 | `HandClock`, `event` und `install_test_fonts` sind Kopien der Replay-Helfer | 70 | korrigiert
35 | duplication | 113–147, 763–792 | Storage-Seed in `Rig::state` und `storage_of` doppelt (jscpd-Klonpaar) | 95 | korrigiert
36 | duplication | 120–144 | Storage-Seed in Rig::state dupliziert storage_of | 92 | korrigiert
37 | duplication | 210–218 | install_test_fonts ist in mindestens zehn Testdateien kopiert | 75 | neu
38 | test-redundancy | 682–707, 476–488 | Zwei Tests sind auf Store-/Panel-Ebene bereits abgedeckt (Konsolidierungskandidaten) | 55 | korrigiert

### `crates/companion-overlay/tests/font_render.rs` (2)

39 | duplication | 89–111 | Folder-Helfer zwischen font_render.rs und system_fonts.rs dupliziert, kein gemeinsamer Ort | 95 | bestätigt
40 | duplication | 89–111 | Temp-Ordner-Helfer `Folder` doppelt (Kern identisch, Ränder verschieden) | 80 | korrigiert

### `crates/companion-overlay/tests/fonts.rs` (6)

41 | duplication | 581–589 | Doppelter Literal-Erfassungsblock im Guard-Parser | 70 | bestätigt
42 | quality | 768–786 | Source-Guard prüft nur Top-Level-Dateien von src/, nicht src/panels/ | 90 | bestätigt
43 | quality | 50–84 | Name verspricht „without_reading_any_file“, Assertion zur CSS-Mono-Reihenfolge ist fast tautologisch | 65 | korrigiert
44 | test-obsolete | 496–786 | Handgeschriebener Rust-Lexer als Guard für genau eine Invariante (~280 Zeilen), mit Rekursions- und concat!-Lücke | 80 | korrigiert
45 | test-redundancy | 86–101 | Direkter `has_bold`-Test ist durch Familien-Assertions weitgehend mit abgedeckt; Prädikat bleibt einzigartig | 50 | korrigiert
46 | unused-export | 380 | theme::install_fonts (und install_fonts_with) produktseitig tot — nur Test-Shortcut, einziger Scope-Test prüft Junk-Rejection | 85 | bestätigt

### `crates/companion-overlay/tests/gate.rs` (11)

47 | quality | 927–951 | `switch_on`-Test lässt Jungler/Relics (Opt-in) und Minimap/Live (Default-on) ungepinnt | 85 | bestätigt
48 | quality | 86–94 | NO_AGE-Liste im Test lässt ItemDiff aus — seine Freshness::None ist unepinnt | 90 | neu
49 | test-redundancy | 317–367 | Augment-Lebensdauer in gate.rs doppelt, Fall aus 317-367 steckt in 724-765 (NEU) | 85 | neu
50 | test-redundancy | 591–617 | `timers_visible`-Wrapper hat keinen Produktionsaufrufer — sein einziger Test pinnt toten Code | 90 | bestätigt
51 | test-redundancy | 491–509, 844–849 | Zwei NO_AGE-Tests sind durch einen dritten vollständig subsumiert | 85 | bestätigt
52 | test-redundancy | 245–268 | Minimap-TTL-Grenze in gate.rs doppelt geprüft | 80 | bestätigt
53 | test-redundancy | 127–141, 159–168 | Live-Grenztests an TTL wiederholen fast alles, was die Familien-Tests unten schon pinnen — Wandalter 0 ist die einzige Lücke | 70 | korrigiert
54 | test-redundancy | 127–140 | Receipt-Grenze für Live in gate.rs doppelt | 85 | bestätigt
55 | test-redundancy | 233–242 | Exakte TTL-Grenze beider Hälften gleichzeitig nur kombiniert wiederholt | 55 | bestätigt
56 | test-redundancy | 527–532 | Hold-Modus-Asserts teils doppelt zu Basisfällen | 45 | korrigiert
57 | test-redundancy | 179–185 | Frische Observation rettet kein altes Receipt, doppelt in gate.rs | 80 | korrigiert

### `crates/companion-overlay/tests/heatmap.rs` (2)

58 | duplication | 362–410 | Snapshot-Harness mit Spielhintergrund ist in fünf Testdateien kopiert | 85 | korrigiert
59 | duplication | 392–405 | Snapshot-Harness in heatmap.rs ist ein jscpd-Klon von panel_jungle_route.rs (dritte Stelle in panel_jungler.rs) | 70 | korrigiert

### `crates/companion-overlay/tests/hydration.rs` (5)

60 | dead-code | 111–130 | `Calls.jungler` in hydration.rs wird beschrieben, aber nie gelesen | 90 | korrigiert
61 | duplication | 44–67 | Test-Helfer in hydration.rs und integration.rs doppelt (Clock, Harness-Aufbau, Runtime, Runden) | 80 | korrigiert
62 | duplication | 44–108 | Doppelte Test-Infrastruktur (Clock, repo_root, runtime, event) in hydration.rs und integration.rs | 90 | korrigiert
63 | test-redundancy | 356–394 | Test `the_time_the_augment_call_took_is_taken_off_the_life_of_its_answer` ist durch `an_augment_answer_before_the_event_is_taken_with_its_transport_age` abgedeckt | 80 | korrigiert
64 | test-redundancy | 356–398 | Transport-Alterungs-Grenzassertions in hydration.rs — nur die Doppelprüfung (Store + Paint) ist redundant | 60 | korrigiert

### `crates/companion-overlay/tests/icons.rs` (4)

65 | duplication | 16–59 | PNG-Bau-Helfer dreifach vorhanden (icons.rs, panel_wards.rs, panel_next_buy.rs) | 80 | korrigiert
66 | duplication | 26–59 | PNG-Encoder-Boilerplate in icons.rs doppelt zu panel_wards.rs und panel_next_buy.rs | 35 | korrigiert
67 | quality | 74–81 | `a_detached_cache_never_asks_anyone` prüft das im Namen Versprochene nicht | 70 | bestätigt
68 | test-redundancy | 84–113 | Zwei IconCache-Tests prüfen denselben Deliver-Pfad (Texture-Größe vs. einmaliges Hochladen) | 65 | korrigiert

### `crates/companion-overlay/tests/integration.rs` (3)

69 | test-redundancy | 397–434 | Augment-Plates nach Master-Switch — Generation-Sperre doppelt geprüft (integration.rs vs. panel_augment_badges.rs) | 68 | korrigiert
70 | test-redundancy | 396–434 | `after_the_master_switch_the_plates_wait_for_a_new_generation` dupliziert die Sequenz in panel_augment_badges.rs | 60 | bestätigt
71 | test-redundancy | 437–452 | Master-Switch über Loadscreen-Tracks doppelt geprüft (integration.rs vs. panel_loadscreen.rs) | 58 | korrigiert

### `crates/companion-overlay/tests/jungle_route_replay/mod.rs` (2)

72 | architecture | 11–12 | `jungle_route_replay` bindet das ganze `minimap_replay`-Modul für vier Helfer ein | 85 | korrigiert
73 | quality | 64–92 | Golden wird bei jedem `case()`-Aufruf komplett neu geparst | 75 | neu

### `crates/companion-overlay/tests/jungler_replay/mod.rs` (9)

74 | dead-code | 561–565, 238, 274 | Toter Helfercode in `jungler_replay`: `canvas_blobs` und `Run::icons` ohne Leser | 95 | korrigiert
75 | dead-code | 561–565 | `canvas_blobs` ist tot und wird vom `allow(dead_code)` verdeckt | 97 | bestätigt
76 | dead-code | 238 | Feld `Run.icons` wird nie gelesen | 95 | bestätigt
77 | docs | 1–2 | Doc-Verweise auf das entfernte Verzeichnis `tools/oracle/` in den beiden Replay-Modulen | 65 | korrigiert
78 | duplication | 115–142, 144–165, 334–343, 617–657 | Golden-Loader, `assert_close`, `event`, `origin_of`, `install_test_fonts` und `window`-Op mehrfach kopiert statt geteilt | 85 | korrigiert
79 | duplication | 144–149 | Identische Kopien von Replay-Helfern in mehreren Modulen | 82 | korrigiert
80 | duplication | 108–142 | Strukturdubletten bei Golden-Loader, `state_of`, Harness-Bau und Rig-Methoden | 60 | korrigiert
81 | duplication | 660–801 | Rig-Harness-Konstruktion (`Harness` bauen, Viewport setzen, `play`/`painted`/`rect_of`/`repaint_delay`) dreimal implementiert | 80 | korrigiert
82 | quality | 26, 153, 168, 196, 287, 293, 417, 450,… | `pub`-Sichtbarkeit auf internen Helfern beider Replay-Module, die kein Konsument erreicht | 85 | neu

### `crates/companion-overlay/tests/layout.rs` (2)

83 | duplication | 17–24 | `pos`/`SIZE`/`VIEW` in layout.rs duplizieren drag.rs | 75 | neu
84 | test-redundancy | 122–132 | `the_clamp_never_produces_a_negative_position_on_a_tiny_viewport` (layout.rs) ist weitgehend durch Core-Clamp + Vier-Ecken-Test gedeckt | 60 | korrigiert

### `crates/companion-overlay/tests/minimap_replay/mod.rs` (14)

85 | architecture | 29–30 | `hangul_font` über 14 `#[path]`-Einbindungen statt einmal — mit Ausnahme bridge_frame | 60 | korrigiert
86 | docs | 1–8 | Modul-Doku mit fehlendem Oracle-Pfad und falscher Binary-Zahl | 90 | bestätigt
87 | duplication | 35–77, 107–152, 163–196, 248–263, 398–4… | Golden-Lader, Event-Helfer, `assert_close`, Setup-Seed und gemeinsame Op-Payloads in drei Replay-Harnesses dupliziert | 75 | korrigiert
88 | duplication | 398–424 | `assert_close`, `event()` und `install_test_fonts` vielfach kopiert — weiter verbreitet als in Lauf 1 angegeben | 88 | korrigiert
89 | duplication | 107–145 | Golden-Loader `Case`/`cases()`/`case()` dreifach kopiert | 90 | bestätigt
90 | duplication | 466–473 | `install_test_fonts` als lokale Kopie in ~10 Testdateien in zwei Varianten statt einmal in `tests/common/` | 85 | korrigiert
91 | duplication | 477–546 | Harness-Aufbau und Rig-Methoden in drei Varianten | 80 | bestätigt
92 | duplication | 163–196 | Store- und Ursprungs-Setup dreimal, mit abweichendem Fallback bei null-Koordinaten | 80 | korrigiert
93 | duplication | 477–546 | eframe-Rig-Konstruktion (`new`/`play`/`play_case`/`painted`) in den drei Replay-Rigs dreimal gebaut | 80 | korrigiert
94 | duplication | 34–76 | Vier Uhr-Implementierungen mit gleichem Aufbau statt drei | 60 | korrigiert
95 | duplication | 114–116 | `repo_root()` in elf Test-Binaries dupliziert statt einmal in `common` | 80 | neu
96 | duplication | 114–116 | `repo_root()` in elf Testdateien als lokale Kopie statt einmal geteilt | 85 | neu
97 | quality | 118–145 | `case(id)` liest und parst die ~37,6k-Zeilen-Golden bei jedem Aufruf neu | 75 | bestätigt
98 | unused-export | 230 | Öffentliche Helfer und Felder nur intern genutzt, `derive(Clone)` auf HandClock ungenutzt | 80 | bestätigt

### `crates/companion-overlay/tests/minimap_tool.rs` (8)

99 | docs | 323 | Kommentare verweisen auf gelöschtes `ui/` und auf eine Ticket-Nummer | 80 | korrigiert
100 | duplication | 216–221 | Lokale Doppel-Helfer und wiederholte Setups | 85 | korrigiert
101 | duplication | 216–221 | Lokale `field`-Closures duplizieren die vorhandene `field()`-Funktion | 92 | neu
102 | duplication | 1149–1167 | Identischer Alt-Press-Nachweis in den beiden Drag-Ende-Tests als Helfer | 65 | neu
103 | duplication | 366 | `is_dragging`/`xy` erst ab Zeile 1035 verfügbar, frühe Tests duplizieren sie | 95 | neu
104 | test-redundancy | 517–536 | Batch-/Split-Zwillinge mit identischer Assertion | 55 | korrigiert
105 | test-redundancy | 517–559 | Split-vs-Batch-Paare für Rahmen/Ziel über Panel parametrisieren | 70 | korrigiert
106 | test-redundancy | 775–793 | „Presse daneben, Rutsch aufs Ziel" — split-Achse parametrisieren | 75 | bestätigt

### `crates/companion-overlay/tests/move_mode.rs` (5)

107 | docs | 5–7 | Kommentare verweisen auf Quellen, die im Arbeitsbaum fehlen (Webview wurde entfernt) | 70 | korrigiert
108 | quality | 86–97 | Golden-Fakten zu `itemdiff` werden nicht geprüft, Kommentar „all seven panels“ falsch | 70 | korrigiert
109 | test-redundancy | 219–232, 233–247, 281–298, 299–317 | Vier Gate-Einheiten in `move_mode.rs` prüfen dieselbe `move_view`-Entscheidung wie Nachbarfälle — JungleRoute-Test ist ausgenommen | 65 | korrigiert
110 | test-redundancy | 86–98, 99–115, 116–139 | Drei Tests in `move_mode.rs` prüfen nur das Golden, nicht den Produktcode | 75 | bestätigt
111 | test-redundancy | 219–232 | Vier Gate-Tests in move_mode.rs prüfen denselben `move_view`-Pfad | 80 | bestätigt

### `crates/companion-overlay/tests/move_mode_shell.rs` (7)

112 | duplication | 29–31 | Testhelfer in move_mode_shell.rs sind über viele Testdateien dupliziert (inkl. `item_db`/`champion_table`) | 70 | korrigiert
113 | duplication | 29–31, 150–155 | `install_test_fonts` und `repo_root` in `move_mode_shell.rs` sind wortgleich in zahlreichen Testdateien kopiert | 90 | korrigiert
114 | duplication | 669–691 | Dieselbe Fenster-verstecken-und-Spiel-enden-Sequenz steht zweimal in move_mode_shell.rs | 85 | bestätigt
115 | duplication | 681–687, 703–709 | Internes Setup-Duplikat in den beiden Hidden-Window-Tests von `move_mode_shell.rs` (jscpd 681-687 ↔ 703-709) | 70 | neu
116 | duplication | 112–117 | Szenario-Datei wird in move_mode_shell.rs zweimal auf dieselbe Art geladen | 85 | korrigiert
117 | quality | 262–269 | Platzhalter-Schlüsselliste doppelt, Tupel-Eintrag `lines` konstant | 80 | korrigiert
118 | quality | 614–657 | `assert_opacity_follows` ist stringgetypt und importiert `Panel` lokal | 85 | neu

### `crates/companion-overlay/tests/panel_augment_badges.rs` (20)

119 | docs | 1–10 | Veraltete Verweise auf gelöschte ui/-Dateien und nicht vorhandene Playwright-Spec | 90 | korrigiert
120 | duplication | 281–290 | Doppelte `flatten`-Helfer, überlappende Text-Extraktion und toter Alias `revision_of` | 80 | korrigiert
121 | duplication | 281–288 | Hilfsfunktionen in der Datei mehrfach implementiert | 85 | korrigiert
122 | duplication | 2230–2306 | Layout-Assertionsschleife in `small_client_layout` und `mayhem_plates_then_shifted` teilweise doppelt | 60 | korrigiert
123 | duplication | 591–601 | Fünf nahezu gleiche Farb-Lookup-Closures | 90 | korrigiert
124 | duplication | 1183–1207 | Mayhem-Fixture-Builder, URL-Literale und Client-Rect-Overrides mehrfach | 60 | korrigiert
125 | duplication | 1183–1208 | `mayhem_snapshot` und `matrix_snapshot` (Mayhem-Zweig) implementieren denselben Umbau doppelt | 50 | neu
126 | duplication | 1443–1448 | Inline-Kopien von lose_window_position und move_window_to | 95 | bestätigt
127 | duplication | 1484–1492 | Closure hidden_dialog dupliziert den Fall „dialog uncertain“ | 90 | bestätigt
128 | duplication | 33–35 | repo_root()-Kopie in dieser Datei und fünf weiteren Testdateien | 70 | neu
129 | duplication | 2225 | Identische Closure `close` in zwei Tests | 85 | neu
130 | quality | 261–262 | Parameter `scale` ist in allen Aufrufen 1.0 | 85 | neu
131 | quality | 1586–1588 | Alias revision_of ohne Mehrwert | 90 | korrigiert
132 | test-obsolete | 909–936 | Legacy-CSS-Block prüft nur das eingefrorene Fixture, nicht den Panel-Code | 65 | bestätigt
133 | test-redundancy | 133–259 | Modell-Testblock dubelt teilweise das Core-Golden (50 Fälle) — aber nicht pauschal löschbar | 80 | korrigiert
134 | test-redundancy | 132–154 | Modelltests 133, 196 und 235 wiederholen JS-Golden-Fälle | 80 | korrigiert
135 | test-redundancy | 700–724 | Direkte `Source::`-Modell-Matches in `the_pick_rate_value_is_the_only_coloured_text` sind doppelt | 85 | korrigiert
136 | test-redundancy | 1425–1437 | Zwei Shell-Tests wiederholen das Setup von Snapshot-Tests | 35 | bestätigt
137 | test-redundancy | 455 | Erste Platten-Abstands-Assertion im Shell-Test doppelt zum Panel-direkten Test — nur teilweise | 50 | korrigiert
138 | test-redundancy | 451–481 | Teil-Duplikat zwischen Panel- und Shell-Test für die Ausrichtung der Zeilen | 25 | korrigiert
