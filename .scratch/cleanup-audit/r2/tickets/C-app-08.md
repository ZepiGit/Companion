# Ticket C-app-08

## Owned paths
- `crates/companion-app/src/live/mod.rs`
- `crates/companion-app/src/main.rs`
- `crates/companion-app/src/onboarding.rs`
- `crates/companion-app/src/pet.rs`
- `crates/companion-app/src/profile/accounts.rs`
- `crates/companion-app/src/profile/chain_tests.rs`
- `crates/companion-app/src/profile/collection.rs`
- `crates/companion-app/src/profile/collection_ssr_tests.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-08.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-08.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (172 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/live/mod.rs` (1)

1 | duplication | 34–37 | Identische Callback-Klammer für CardAction an drei Stellen (LiveEmptyHost in live/mod.rs) | 90 | korrigiert

### `crates/companion-app/src/main.rs` (3)

2 | duplication | 66–69 | Wide-String-Erzeugung (`encode_utf16().chain(once(0))`) an fünf Stellen kopiert | 70 | korrigiert
3 | duplication | 91, 114 | Eingebettete Fenster-Icon-Bytes zweimal in main.rs | 75 | korrigiert
4 | quality | 120 | Tray-Beschriftungen hart deutsch statt über i18n | 40 | korrigiert

### `crates/companion-app/src/onboarding.rs` (14)

5 | architecture | 140–145 | Escape-Pfad über trap_key mit Scheinargumenten; Tab-Zweig von trap_key nur aus Core-Tests erreicht | 65 | korrigiert
6 | docs | 1 | Doku verweist auf entfernte JS-Dateien ui/onboarding.js und ui/loading-view.js | 80 | korrigiert
7 | duplication | 94–161 | Dokument-Trap-Brücken mehrfach kopiert (onboarding ≡ lightbox; Escape-/Draft-Brücken mit ähnlichem Gerüst) — gemeinsamer Helfer fehlt | 85 | korrigiert
8 | duplication | 92–163 | Vier fast baugleiche `document::eval`-Trap-Brücken (Onboarding, Lightbox, Champs, Builds/ProRows) | 45 | korrigiert
9 | duplication | 94–161 | Dokument-Trap-Bridge-Harness (Install/Release/Recv-Loop) in onboarding.rs und lightbox.rs zweimal gebaut | 80 | bestätigt
10 | duplication | 94–122 | Dokumentlistener-Lebenszyklus mehrfach implementiert — generische Bridge existiert bereits | 50 | korrigiert
11 | duplication | 234–239 | Sprach-/Regions-`select`-Markup in onboarding.rs dupliziert die Settings-Karten | 72 | bestätigt
12 | test-redundancy | 334–360 | Test `the_table_follows_focus_trap_for_rings_of_every_size` prüft tote Allgemeinheit | 70 | bestätigt
13 | test-redundancy | 333–351 | Onboarding-Test `the_table_follows_focus_trap_for_rings_of_every_size` prüft hypothetische Ringgrößen | 65 | korrigiert
14 | test-redundancy | 315–332 | Trap-Tabelle doppelt getestet (Skripttext gegen trap_table) | 70 | bestätigt
15 | test-redundancy | 315–331 | Zwei Onboarding-Tests prüfen dieselbe Tabelle gegen `focus_trap` | 60 | korrigiert
16 | test-redundancy | 314–332 | Test verdoppelt die Tabellenprüfung aus `the_table_follows_focus_trap_for_rings_of_every_size` | 65 | korrigiert
17 | test-redundancy | 314–331 | Spleiß-Tabellentest wiederholt die Ringgrößen-Prüfung | 55 | korrigiert
18 | unused-export | 39–49 | `provide_gate()` gibt einen ungenutzten Wert zurück, `OnboardingGate` ist öffentlich, obwohl nur intern genutzt | 75 | korrigiert

### `crates/companion-app/src/pet.rs` (80)

19 | architecture | 759 | Weiterreich-Wrapper + Re-Exports auf `companion_core::pet` ohne Produktaufrufer | 95 | korrigiert
20 | architecture | 607–610 | `pose_along`-Wrapper exponiert Test-Helfer mit Dummy-Grid als Produkt-API | 94 | korrigiert
21 | architecture | 662–690 | `frame_keyed` ist reines Weiterreich auf `frame_posed` mit `Face::Left` | 80 | bestätigt
22 | architecture | 1688–1700 | Modus-Entscheidung in zwei Sprachen (Rust `pet::drawing` und JS `applyMode`) | 35 | bestätigt
23 | architecture | 794–1453 | `PetHost` ist eine 660-Zeilen-Komponente mit 37 Hook-Aufrufen | 55 | korrigiert
24 | config | 1255–1271 | Test-Seeding über die Web-Route `/ui/pet.js` im Produktionscode, Kommentar mit Ticketnummer | 40 | korrigiert
25 | dead-code | 607–609 | Nur testgenutzte Wrapper-Schicht um `companion-core/pet` löschen, exakte Duplikation von `settings_store` beseitigen | 90 | korrigiert
26 | dead-code | 607–610 | Test-only Wrapper und Re-Export in app pet.rs | 60 | korrigiert
27 | dead-code | 759 | Test-only Wrapper und Re-Export im Produktionsmodul `pet.rs` | 85 | korrigiert
28 | dead-code | 759 | Nur für Tests gedachte pub-Wrapper und Re-Exporte in der Produktionsdatei | 85 | bestätigt
29 | dead-code | 607–610 | Test-only Wrapper im Produktionsmodul | 90 | korrigiert
30 | dead-code | 607–610 | Test-only Wrapper im Produktionsmodul (`presentation`, `meals_after_two_offers`, `pose_along`) | 85 | korrigiert
31 | dead-code | 1706–1707, 3587–3593 | Query-Parameter `?pethour` ohne Wirkung, Zustand wird nur geschrieben | 85 | korrigiert
32 | dead-code | 605–610 | `pose_along` (App-Wrapper, Z.607) wird nur von Tests benutzt — Produktionspfad ruft direkt `pet::pose_along` | 94 | neu
33 | dead-code | 2096 | Tote JS-Fläche — `LoLPet.measure()` liefert immer leere Literale | 90 | bestätigt
34 | dead-code | 2097 | `LoLPet.refresh()` ohne Aufrufer — tote JS-Oberfläche mit echter, aber unerreichbarer Wirkung | 75 | neu
35 | dead-code | 2096–2097 | Toter JS-API-Teil `LoLPet.measure` liest eine Variable, die niemand setzt; `refresh` ungenutzt — aber von Rust-Tests als Pflichtfeld gepinnt | 80 | korrigiert
36 | dead-code | 2096 | Ungenutzte JS-API `LoLPet.measure` und nie gesetztes `window.__companionPetMeasured` in der injizierten Maschine | 92 | korrigiert
37 | dead-code | 2097 | `LoLPet.refresh` ohne Aufrufer — `bond = read(); applyMode();` ist produktiv tot | 88 | bestätigt
38 | dead-code | 759 | Core-Spiegel ohne Produktaufrufer (Cross-Shard-Hinweis zu Q-core) | 45 | korrigiert
39 | dead-code | 1650 | Nie geschriebene Fallback-Variablen `x`/`y`/`hard` (sowie `op`/`walkable`) im JS-State der Maschine | 70 | korrigiert
40 | docs | 1258 | Ticketnummer in Kommentar | 90 | bestätigt
41 | duplication | 759–782 | Tote Test-Wrapper + doppelte Settings-JSON (`settings_store`/`presentation`/`meals_after_two_offers` + Re-Exports) | 85 | korrigiert
42 | duplication | 607–610, 761–782 | Vier reine Durchreich-Wrapper in der App duplizieren Kernnamen/-aufrufe und werden nur von Tests benutzt | 92 | korrigiert
43 | duplication | 759, 780–782, 3571–3587, 1657 | Rust-Spiegel (`grass_after`/`second_offer`) und JS-Maschine implementieren dieselben Gras-/Cooldown-Regeln | 65 | korrigiert
44 | duplication | 761–774 | `petSettings_v1`-Serialisierung zweimal byte-identisch implementiert | 95 | bestätigt
45 | duplication | 264–270 | Vierfach kopierter JS-Timer-Wartehelfer über `document::eval` | 70 | korrigiert
46 | duplication | 761–774 | Test-Duplikat der settings-JSON-Form statt Produktionsfunktion | 85 | bestätigt
47 | duplication | 761–774 | `settings_store` ist byte-identisches Duplikat des Produkt-Writers `settings_json` | 92 | bestätigt
48 | duplication | 761–774 | settings_store ist identisch mit settings_json in appearance.rs | 90 | bestätigt
49 | duplication | 761–774 | Zwei identische JSON-Serialisierer für `petSettings_v1` | 90 | bestätigt
50 | duplication | 761–774 | `settings_store` ist eine Kopie von `settings_json` und wird nur in Tests genutzt | 92 | bestätigt
51 | duplication | 761–774 | `settings_store` ist test-only Kopie von `settings_json` | 90 | bestätigt
52 | duplication | 392–400 | Identische `__companionPetPose`-Schreibstelle + doppelte Zählung in `measure_passes` | 80 | korrigiert
53 | duplication | 607–610, 776–782 | Drei test-only Einzeiler-Wrapper um Core-Funktionen (`presentation`, `meals_after_two_offers`, `pose_along`-Fassade) | 90 | bestätigt
54 | duplication | 1666 | Stufe und Modus in Rust und JS doppelt geführt | 35 | korrigiert
55 | duplication | 3947–3955 | Test-Helfer tag ist eine Kopie von tag in champs_detail_ssr.rs | 40 | korrigiert
56 | duplication | 929–949, 1324–1335 | Store-Message-Dispatch ist in beiden cfg-Zweigen von PetHost doppelt | 35 | bestätigt
57 | duplication | 390–400, 458–485 | Pose-Push-`eval`-Block in `measure_passes` zweimal fast identisch | 80 | korrigiert
58 | duplication | 393–399 | Doppelte Pose-Write-Stelle in `measure_passes` — `__companionPetPose` wird an zwei Stellen (eine davon im Off-Zweig) geschrieben | 80 | korrigiert
59 | duplication | 264–270 | Sleep-Helfer in pet.rs (pause) dupliziert sleep_ms in drei anderen Modulen | 75 | korrigiert
60 | duplication | 605–610 | `pose_along`-Wrapper mit Fake-Grid (nur Testreferenzen in einem Test) | 95 | korrigiert
61 | duplication | 363 | Dubletten im Measure-Pass (Pose-Report, Cover-Toggle, Walkable-Zählung) | 75 | korrigiert
62 | duplication | 3455–3459 | Test-Duplikat `cell_of` kopiert die core-Formel ohne Bounds-Check | 90 | korrigiert
63 | duplication | 1741–1749 | JS-`save()`-Verdiktlogik zweimal (web vs. native Pfad) + `Array.isArray(failed) && !failed.includes(key)` zweimal | 75 | korrigiert
64 | duplication | 3455–3460 | Test-lokale `cell_of`-Kopie statt Kern-`pet::cell_of` | 85 | neu
65 | duplication | 3455–3459 | Test-Helfer cell_of dupliziert companion-core cell_of | 85 | bestätigt
66 | duplication | 392–397, 474–481 | __companionPetPose-eval-String steht zweimal in measure_passes | 85 | neu
67 | duplication | 3455–3459 | Testhelfer `cell_of` dupliziert `pet::cell_of` | 70 | bestätigt
68 | duplication | 3455–3459 | Test-Helfer `cell_of` dupliziert Core-Funktion ohne Bounds-Check | 85 | neu
69 | duplication | 250–252 | Doppelte Abbildung „no-anim/anim-toggle/reduced“ in `page_timer` und `applyMode` | 65 | korrigiert
70 | frontend | 1397–1403 | Leere Platzhalter im Markup für Bubble, Nische, Fliege, Himmel und Horizont-Canvas | 60 | korrigiert
71 | frontend | 1416 | Klasse `pet-grass-target` wird gesetzt, aber nirgends gelesen | 80 | neu
72 | frontend | 239–260 | Walk-Timer sendet auch dann Berichte, wenn die Shell sie verwirft | 35 | korrigiert
73 | frontend | 20–24 | Pixel-String wird bei jedem Tick neu gebaut | 40 | bestätigt
74 | quality | 1355–1367 | Doppelter Enter-Pfad auf dem Begleiter-Touch-Ziel, Kommentare widersprechen sich | 45 | korrigiert
75 | quality | 363 | Doppelte `hard`-Zählung und doppelte `walkable`-Scans im Measure-Pass | 90 | korrigiert
76 | quality | 34 | `pub`-Sichtbarkeit weiter als nötig für Items, die nur in der Datei genutzt werden | 75 | korrigiert
77 | quality | 34–47 | `pub` ohne externen Konsumenten (`IN_TARGET`, `MEASURE_SCRIPT`, `Obstacle`/`Measured`-Felder) | 85 | korrigiert
78 | quality | 20 | Sammel-Finding: pub-Items im Modul `pet` nur innerhalb der Datei genutzt | 78 | bestätigt
79 | quality | 682 | Pixel-Shadow wird pro Walk-Tick (120 ms) neu komponiert und geklont, obwohl jede Pose eindeutig ist | 75 | korrigiert
80 | quality | 1579–2105 | ~520 Zeilen JavaScript als `format!`-String | 50 | korrigiert
81 | quality | 302–483 | `measure_passes` ist 182 Zeilen lang mit tiefer Verschachtelung | 60 | bestätigt
82 | quality | 20 | Sichtbarkeit (`pub`) von Items, die nur in der Datei genutzt werden | 70 | korrigiert
83 | test-obsolete | 3568–3585 | Testfall pinnt Rust-Spiegel der Nachwuchslogik, den die Produktion nicht nutzt — JS-Verhalten ist inzwischen per Playwright abgedeckt | 55 | korrigiert
84 | test-redundancy | 3536–3593 | Wrapper-Tests duplizieren core-Abdeckung — drei core-Funktionen sind nur hier getestet, zwei Mode-Fälle fehlen in core | 80 | korrigiert
85 | test-redundancy | 3532–3593 | Redundante App-Tests zu `pet::drawing`/`grass_after`/`second_offer`, die der Core bzw. die Playwright-Specs bereits belegen | 85 | korrigiert
86 | test-redundancy | 3464–3490 | `the_sprite_follows_astar_and_skips_an_unchanged_transform` dupliziert Walk-/Presence-Verhalten, das die Nachbartests bereits prüfen | 85 | korrigiert
87 | test-redundancy | 759–782 | Test-only-Orakel-Trio `settings_store`, `presentation`, `meals_after_two_offers` (+ Re-Exporte) ohne Produktaufrufer | 95 | korrigiert
88 | test-redundancy | 3536–3566 | Settings-Test wiederholt die Fünf-Schalter-Prüfung aus dem Core-Test | 70 | korrigiert
89 | test-redundancy | 759 | Re-Export für Testzwecke und doppelte Grass-Assertion gegen Core-Tests | 85 | korrigiert
90 | test-redundancy | 3474–3480 | Überlappende Assertions zur unveränderten Frame-Schreibung | 70 | korrigiert
91 | test-redundancy | 2227–4023 | Testmodul prüft generierten JS-Quelltext per Substring, teils redundant | 55 | korrigiert
92 | test-redundancy | 3571–3587 | Grass-Assertions im Testmodul doppeln die Core-Tests | 85 | korrigiert
93 | test-redundancy | 3344–3347 | Doppelte Assertion zur Fehler-Storage | 80 | bestätigt
94 | unused-export | 20 | pub-Explosion — 27 nur datei-intern genutzte Items als Crate-API exponiert | 90 | korrigiert
95 | unused-export | 20 | Interne pub-Items in app pet.rs werden nur innerhalb der Datei genutzt | 55 | korrigiert
96 | unused-export | 20 | Übrige `pub`-Fläche von pet.rs ohne externen Konsumenten (Sammel-Finding) | 85 | neu
97 | unused-export | 20 | `pub`-Sichtbarkeiten im pet.rs-Modul ohne externe Konsumenten (interne Helfer als öffentliche API) | 90 | korrigiert
98 | unused-export | 158 | `pub`-Items nur in eigener Datei / nur in Tests referenziert — Sichtbarkeit auf `pub(crate)` bzw. modul-privat senken (mit cfg-Falle bei den Hook-Skripten) | 85 | korrigiert

### `crates/companion-app/src/profile/accounts.rs` (15)

99 | duplication | 181–186 | Profile-Icon-URL-Paar (DDRagon + CDragon-Fallback) wird an vier Stellen von Hand zusammengesetzt | 80 | korrigiert
100 | duplication | 58–66 | `identity_of_favorite()` dupliziert die `AccountIdentity`-Konstruktion feldweise | 80 | korrigiert
101 | duplication | 12 | Doppelte `replace_tokens` in companion-core (`String` vs. `&str`) | 70 | korrigiert
102 | duplication | 162 | `cached_at`-Sentinel-Filter in `RecentAccounts` zweimal im Abstand von 12 Zeilen wiederholt | 85 | bestätigt
103 | duplication | 58–67 | `identity_of_favorite` bildet `FavoriteAccount -> AccountIdentity` lokal nach — das Muster gehört in companion-core | 80 | korrigiert
104 | duplication | 58–66 | Identitäts-Mapping `FavoriteAccount`/`OwnAccount` -> `AccountIdentity` liegt in der App statt im Core | 75 | korrigiert
105 | quality | 159–164, 175–190 | `RecentAccounts` verknüpft Datumslabels über lineare Suche statt über die Reihenfolge | 70 | korrigiert
106 | quality | 159–177 | `RecentAccounts` ordnet Datumslabels über parallele Listen und `position` zu | 65 | korrigiert
107 | quality | 27 | Sichtbarkeit zu weit (`pub`) bei zwei Items, die (fast) nur die eigene Datei nutzt | 60 | korrigiert
108 | quality | 121–128, 157–179 | `FavoriteToggle` parst die komplette Favoritenliste zur Mitgliedschaftsprüfung; `RecentAccounts` sucht Datumslabel linear pro Zeile | 60 | korrigiert
109 | unused-export | 27 | Zwei `pub`-Items ohne Produkt-Aufrufer — `use_date_labels` und `CollectionState::cached` | 95 | bestätigt
110 | unused-export | 27 | `pub` bei `use_date_labels` ohne externen Aufrufer | 90 | bestätigt
111 | unused-export | 27, 71, 121, 155, 230, 248, 267 | Öffentliche Sichtbarkeiten in allen drei Dateien auf das tatsächlich erreichte Minimum reduzieren | 85 | korrigiert
112 | unused-export | 27, 71–278 | Sichtbarkeiten zu weit gefasst; `cached()`/`Finished` sind reine Test-API, `Answer::Failed`-Payload wird nie gelesen | 85 | korrigiert
113 | unused-export | 27 | Überweite `pub`-Sichtbarkeit bei `use_date_labels` und `FetchKey` (Kaskade nötig) | 65 | korrigiert

### `crates/companion-app/src/profile/chain_tests.rs` (14)

114 | duplication | 216–220 | Wiederholtes Poll-Once- und Script-Scaffolding in den Ketten-Tests zusammenführen | 80 | korrigiert
115 | duplication | 292–472 | Dreiteilige Detail-Script-Kulisse wird sechsmal von Hand aufgebaut | 75 | korrigiert
116 | duplication | 504–528 | Nebula-Fremdprofil-Script achtmal und „Eigen- dann Fremdprofil“ zweimal kopiert | 70 | korrigiert
117 | duplication | 294–297 | Vierteiliges Details-Skript in fünf Tests ausgeschrieben | 60 | neu
118 | duplication | 294–296 | Das Detail-Ketten-Script wird fünfmal von Hand gebaut statt per Helfer | 80 | korrigiert
119 | duplication | 216–221 | Poll-bis-Pending-Harness in der Datei fünfmal und `wait_immediate` repo-weit siebenmal kopiert | 80 | korrigiert
120 | duplication | 218–223 | Pending-Poll-Boilerplate an fünf Stellen wiederholt | 55 | neu
121 | duplication | 754–763 | Nur die `summoner()`-Fixture ist echt doppelt — die Profil-Fixtures sind absichtlich verschieden | 70 | korrigiert
122 | duplication | 754–762 | `summoner()`-Helfer in zwei Test-Modulen mit abweichender Icon-ID | 70 | bestätigt
123 | duplication | 606–614 | Gleiches Setup in den Zurück-Tests mehrfach ausgeschrieben | 80 | korrigiert
124 | duplication | 216–220 | Fünfmal dasselbe „einmal pollen, Pending erwarten“-Idiom | 85 | korrigiert
125 | duplication | 22–28 | Ranked-Block der Eigenprofil-Fixture doppelt zu ssr_tests.rs | 35 | korrigiert
126 | quality | 453–472 | Unverbrauchte Skript-Antworten in stale_details_never_apply | 85 | bestätigt
127 | test-redundancy | 186–200 | Err-Fälle von load_own wiederholen die Null-Fälle | 75 | korrigiert

### `crates/companion-app/src/profile/collection.rs` (22)

128 | duplication | 251–293, 205–232 | Identische rsx-Blöcke in `TopBar` und in den Phasen-Karten von `CollectionPage` | 90 | bestätigt
129 | duplication | 206–228 | Fünf `StateCard`-Aufrufe in collection.rs mit gleichem Titelschlüssel | 45 | korrigiert
130 | duplication | 250–287 | Zwei identische Segment-Button-Schleifen in `TopBar` | 45 | bestätigt
131 | duplication | 249–288 | Duplizierte Segment-Buttons in `TopBar` (Kategorie und Gruppierung) | 85 | bestätigt
132 | duplication | 250–267, 269–285 | jscpd-Klon in `TopBar` — zwei identische Segment-Button-Schleifen | 88 | bestätigt
133 | duplication | 37 | Dreifache `setTimeout`-`sleep`-Implementierung (image.rs, champs/mod.rs, Overlay-Host) | 85 | korrigiert
134 | duplication | 82 | Signal-Schreib-Idiom `let mut collection = app.profile.collection; collection.write()…` achtfach wiederholt | 45 | korrigiert
135 | duplication | 51–63 | `spawn_fetch`/`spawn_ward` sind zwei von elf gleichgebauten Profil-Spawn-Wrappern ohne gemeinsamen Helfer | 60 | korrigiert
136 | duplication | 251–268, 270–285 | Doppelte Toggle-Button-Schleife in `TopBar` zu einer Komponente zusammenführen (jscpd-Paar) | 90 | korrigiert
137 | duplication | 250–286 | Zwei nahezu identische Segment-Schleifen in TopBar | 75 | korrigiert
138 | duplication | 251–261 | TopBar-Kategorien- und Gruppierungs-Schleifen sind bis auf Callback identisch | 75 | bestätigt
139 | duplication | 250–287 | Zwei fast gleiche Segmentknopf-Schleifen im TopBar | 55 | korrigiert
140 | duplication | 68–70 | `fresh_assets()` dupliziert die Live-Peek-Idiomatik an dritter Stelle | 80 | korrigiert
141 | duplication | 51–64 | `spawn_fetch`/`spawn_ward` wiederholen das `spawn_forever`-Handler-Muster | 75 | korrigiert
142 | duplication | 512–518, 564–572 | Caption-Markup von `SkinCardView` und `PlainCardView` zu einer Komponente zusammenführen | 65 | korrigiert
143 | quality | 204–229 | Drei nahezu gleiche `StateCard`-Arme in `CollectionPage` – plus zwei weitere in `Content` | 75 | korrigiert
144 | quality | 310 | Besitzbasierte Destrukturierung statt Clone-Ketten in `Rail`, `SkinCardView`, `PlainCardView` | 55 | neu
145 | quality | 82 | Signal-Write-Boilerplate `let mut collection = app.profile.collection;` achtmal in collection.rs | 30 | korrigiert
146 | quality | 159 | Doppelte `tr`-Closure in CollectionPage; Callback-Hülle in Content | 80 | korrigiert
147 | quality | 550–605 | Ward-Emblem wird pro Karten-Neubau erneut geladen (kein Dedup nach `ward_id`) | 75 | korrigiert
148 | quality | 154–171 | `CollectionPage` rechnet `page_view` bei jedem Render vollständig neu | 45 | korrigiert
149 | quality | 300–345, 466–575 | Bereits im Besitz befindliche View-Werte werden in `Content`/`Rail`/Karten erneut geklont | 75 | korrigiert

### `crates/companion-app/src/profile/collection_ssr_tests.rs` (23)

150 | duplication | 649–679 | `Seed`-Literal-Boilerplate (13 Stellen) plus tote `label`-Variable; Prepare-Closures (5, nicht 4) wiederholen sich | 80 | korrigiert
151 | duplication | 477–482 | 13 Seed-Literale ohne Konstruktor; Wrapper übernehmen sich gegenseitig | 80 | korrigiert
152 | duplication | 70–85 | HTML-Assertion-Helfer `count`/`position`/`element_of` in fünf Profil-Testmodulen | 90 | korrigiert
153 | duplication | 70–86 | HTML-Snippet-Helfer `count`/`position`/`element_of` und `card_of`/`picker_of`/`rail_of` mehrfach kopiert | 95 | korrigiert
154 | duplication | 36–122 | HTML-/Golden-Helfer in mehreren Profil-Testmodulen dupliziert | 90 | korrigiert
155 | duplication | 142–156 | Drei fast gleiche Pool-Seitenbauer und doppelte Wrapper im selben Modul | 70 | korrigiert
156 | duplication | 70–85 | Test-Helfer sind in mehreren Profil-Testmodulen kopiert | 85 | korrigiert
157 | duplication | 732–737 | Kollektions-Mutation und fünf fast gleiche Prepare-Closures wiederholt | 65 | bestätigt
158 | duplication | 36–45 | Golden-Loader in vier Profil-Testmodulen dupliziert (inkl. `golden_args`) | 75 | korrigiert
159 | duplication | 142–157 | Wiederholtes Page-Mount-Boilerplate – aber nur vier der fünf Stellen tragen `AssetsMemo`; Harness-Zugriffe 6× statt 8× | 70 | korrigiert
160 | duplication | 36–68 | Golden-Lesen und `oracle_assets` – teilweise Duplikat zu `history/ssr_tests`, aber mit echten Unterschieden | 65 | korrigiert
161 | duplication | 911–917 | Wiederholte `page.update`-Closures auf die Collection (Snapshot-Klon + `collection.write()`) in den späten Tests | 70 | neu
162 | duplication | 349–361 | `switch_language`, `card_of` und `picker_of` mit lifecycle_tests.rs dupliziert | 65 | neu
163 | duplication | 349–361 | `switch_language` fast wortgleich in zwei Modulen – der auffällige Unterschied (`run_effects`) ist zu bewahren, nicht zu übernehmen | 90 | bestätigt
164 | duplication | 1073–1082 | `card_of`/`picker_of`-Closures duplizieren `lifecycle_tests.rs` wortgleich | 85 | neu
165 | duplication | 144–149 | AppState-/AssetsMemo-Kontext in den Page-Bauern (vier statt sechs Stellen) | 60 | korrigiert
166 | duplication | 1073–1081 | `card_of`/`picker_of`/`rail_of` duplizieren Helfer aus lifecycle_tests.rs | 80 | bestätigt
167 | duplication | 349–360 | `switch_language` doppelt, mit abweichendem Ablauf | 50 | bestätigt
168 | quality | 647–678 | Toter `label`-Durchlauf in `every_data_i18n_attribute...` | 95 | bestätigt
169 | quality | 874–889 | Wrapper `late_catalog_page`/`ready_page_with` ist eine doppelte Indirektionsebene | 80 | korrigiert
170 | quality | 647–679 | Ungenutzte Schleifenvariable `label` | 95 | bestätigt
171 | quality | 766 | Platzhalter-Assertion ist durch den Attributnamen immer wahr | 90 | bestätigt
172 | test-redundancy | 640–680 | Schleife über drei Zustände in `every_data_i18n_…` dupliziert den Zustandstest | 70 | korrigiert
