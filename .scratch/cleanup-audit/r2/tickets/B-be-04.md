# Ticket B-be-04

## Owned paths
- `crates/companion-backend/src/host.rs`
- `crates/companion-backend/src/http.rs`
- `crates/companion-backend/src/image_cache.rs`
- `crates/companion-backend/src/inproc.rs`
- `crates/companion-backend/src/jungle_capture.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-04.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-04.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (162 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/host.rs` (53)

1 | architecture | 94–100, 200–224 | Webview-Shell-Fensternaht ist in Produktion ein No-op (außer Win32-Probe) | 70 | korrigiert
2 | architecture | 277–387 | `Handle`-Weiterreich-Methoden sind die eingefrorene Tauri-Hook-Schicht — Aufrufer wurden nie auf die Zielmodule umgestellt | 75 | korrigiert
3 | architecture | 234–276 | Shell-Fenster-Übergabe in `switch_to_native_windows` ist im Produkt tot — nur `FakeHost` hat echte Shell-Fenster | 85 | bestätigt
4 | architecture | 66–88 | `LoadscreenWindow` und `OverlayWindows` wiederholen dieselbe Fenster-Operationsmenge als zwei Traits | 45 | korrigiert
5 | architecture | 278–383 | Handle-Aliase als Migrationsrest neben direkten Modulaufrufen | 35 | korrigiert
6 | architecture | 278–330 | Handle-Fassade mit 1:1-Durchreichungen aus der Migrationszeit | 65 | korrigiert
7 | architecture | 119–169 | `IN_TURN`-Inline-Pfad der Turn-Serialisierung bedient nur den synchronen FakeHost — kein Produktiv-Host läuft inline | 60 | bestätigt
8 | architecture | 278–288 | Handle-Durchreichungen mit direkten Doppelwegen | 80 | korrigiert
9 | architecture | 117–119, 84–86 | Host::reassert_hardening ist in beiden Produktiv-Hosts ein No-op; LoadscreenWindow::reassert_hardening produktiv ebenfalls | 60 | korrigiert
10 | architecture | 277–288 | Handle-Forwarder show/hide/assert/reset_relic_tracker mit Parallelweg zur freien Funktion | 45 | korrigiert
11 | architecture | 310–318 | `jungle_on_game_end` / `jungle_on_live` treiben still den Scoreboard-Probe mit | 70 | korrigiert
12 | dead-code | 116–119 | `Host::reassert_hardening` ist in beiden Produktiv-Hosts ein No-Op — totes Trait-Methoden-Gerüst | 85 | korrigiert
13 | dead-code | 473 | Nie gesetzte Felder in den Test-Fakes (FakeWindow.probe, FakeOverlay.missing, FakeHost.window) | 85 | korrigiert
14 | dead-code | 473, 532 | Zwei nie gesetzte Felder im Test-Fake (`FakeWindow.probe`, `FakeOverlay.missing`) | 90 | korrigiert
15 | docs | 1–13 | Modulkopf und Kommentar beschreiben die Tauri-Migration statt der Invariante | 75 | korrigiert
16 | docs | 1–15 | Kopfkommentar und Terminologie beschreiben das gelöschte Tauri-Backend als gegenwärtige Architektur | 90 | bestätigt
17 | docs | 421–423 | Doc-Kommentar von replay_runtime_snapshot nennt den Scoreboard-Replay nicht | 85 | bestätigt
18 | duplication | 26–53 | companion-win hat Zwillingstypen zu host::RectPx, LoadingTarget und LoadingTargetProbe; desktop übersetzt feldweise | 80 | bestätigt
19 | duplication | 26–53 | RectPx, LoadingTarget und LoadingTargetProbe doppelt in companion-win und companion-backend | 55 | korrigiert
20 | duplication | 29–55 | `RectPx`, `LoadingTarget`, `LoadingTargetProbe` existieren doppelt in backend und win — mit manueller Übersetzungsschicht | 80 | korrigiert
21 | duplication | 29–56 | `RectPx`, `LoadingTarget`, `LoadingTargetProbe` existieren zweifach plus Hand-Konvertierung in companion-app | 85 | korrigiert
22 | duplication | 620–700 | `FakeHost` im Testmodul baut `Backend` von Hand nach, statt `StandaloneParts::backend()` zu nutzen | 70 | korrigiert
23 | duplication | 624–698 | FakeHost dupliziert StandaloneParts aus inproc.rs feldweise | 90 | bestätigt
24 | duplication | 90–124 | `Host`-Boilerplate doppelt — `on_app_storage_changed_boxed`, `run_on_main_thread_boxed` und No-Window-`OverlayWindows`/`LoadscreenWindow` in inproc- und Desktop-Host | 75 | korrigiert
25 | duplication | 66–126 | Identische No-Op-Fenster-Stand-ins in inproc.rs und desktop/host.rs | 85 | korrigiert
26 | duplication | 29–52 | `RectPx`/`LoadingTarget`/`LoadingTargetProbe` doppelt definiert und per Hand konvertiert | 60 | korrigiert
27 | duplication | 29–54 | `RectPx`/`LoadingTarget`/`LoadingTargetProbe` doppelt definiert (Backend-Host ↔ companion-win) mit Hand-Mapping in der App | 80 | korrigiert
28 | duplication | 277–289, 306–330 | `Handle`-Einzeiler sind reine Durchstecker mit je wenigen Aufrufern — teils schon umgangen | 75 | korrigiert
29 | duplication | 278–384 | `Handle` enthält reine 1:1-Delegationen – doppelte API-Oberfläche, inkonsistent genutzt | 75 | korrigiert
30 | duplication | 278–331 | Reine 1-Zeilen-Durchreich-Wrapper auf `Handle` duplizieren Modul-Signaturen (Signatur-Drift-Risiko) | 65 | korrigiert
31 | duplication | 462–810 | `fake`-Modul baut `Backend` Feld-für-Feld von Hand zusammen und nutzt `lock().unwrap()` statt des crate-eigenen `lock_recover` | 70 | korrigiert
32 | duplication | 73–76 | `LoadscreenWindow::inner_size` und `outer_size` liefern laut Doku dasselbe | 85 | korrigiert
33 | duplication | 73–76 | `LoadscreenWindow` verlangt `inner_size` und `outer_size` — alle Impls liefern denselben Wert | 90 | bestätigt
34 | duplication | 72–76 | LoadscreenWindow::inner_size und outer_size sind identisch | 70 | korrigiert
35 | duplication | 104–107 | Host-Implementierungen duplizieren Storage-Listener und Main-Thread-Job-Spawn | 80 | korrigiert
36 | duplication | 239–276 | `switch_to_native_windows` baut den Shell-State für beide Fenster in zwei fast identischen Blöcken | 80 | bestätigt
37 | duplication | 477–481 | Drei identische Test-Logger `note()` in den Fake-Typen | 75 | korrigiert
38 | duplication | 202–224 | Gleiche Fensterwahl- und Snapshot-Blöcke zweimal in host.rs | 40 | korrigiert
39 | duplication | 295–296 | Zweischritt-Lookup "gecachter Pfad, dann gecachter Parse" ist in drei Stellen kopiert | 55 | bestätigt
40 | duplication | 477–481 | Dreifach identische Test-Helfer `note` | 60 | bestätigt
41 | duplication | 478–480 | Identische `note()`-Methoden in den drei Test-Fakes | 55 | neu
42 | duplication | 293–304 | minimap_hud baut das JSON-Schema neu, das companion-ipc als Typ definiert | 40 | korrigiert
43 | duplication | 295–296 | Wiederholtes Muster „gecachter/gefundener Pfad, dann parsen" an vier Aufrufern | 55 | korrigiert
44 | duplication | 293–304 | Hand-gebautes `minimap_hud`-JSON spiegelt den IPC-Typ `Hud` ohne Bindung | 60 | korrigiert
45 | quality | 202–226 | `loadscreen_window()`/`overlay_windows()` allozieren pro Aufruf eine `Box<dyn …>`, Aufrufer im Poll-Pfad konstruieren Switches mehrfach | 65 | korrigiert
46 | quality | 341–363 | `native_overlay_record_live` serialisiert die EvidenceBinding pro Poll und schluckt einen Serialisierungsfehler still mit `.ok()` | 60 | korrigiert
47 | quality | 858–861 | Tautologische Payload-Assertion im Replay-Test | 80 | bestätigt
48 | quality | 802–808 | Zeit- und yield-basierte Synchronisation in den host.rs-Tests (200-ms-Negativwarten, 64× `yield_now`) | 80 | bestätigt
49 | quality | 938–963 | Test für `game_watcher::emit_status` liegt in host.rs | 60 | korrigiert
50 | test-redundancy | 478–480, 539–541, 673–675 | Test-Fakes `FakeWindow`/`FakeOverlay`/`FakeHost` duplizieren `note()` und die Logging-Stubs | 75 | korrigiert
51 | unused-export | 389–410 | `WeakHandle` ist `pub`, wird aber nur crate-intern benutzt | 95 | bestätigt
52 | unused-export | 218 | 15 `Handle`-Delegationen sind `pub`, werden aber nur crate-intern aufgerufen | 85 | neu
53 | unused-export | 389–410 | `WeakHandle` ist `pub`, wird aber nur crate-intern benutzt | 90 | bestätigt

### `crates/companion-backend/src/http.rs` (2)

54 | duplication | 17–62 | HTTP-Client-Singleton-Muster (OnceLock + http()-Funktion) an sechs Stellen nachgebaut | 60 | korrigiert
55 | duplication | 17–56 | Client-Singleton-Muster an fünf Stellen wiederholt | 25 | korrigiert

### `crates/companion-backend/src/image_cache.rs` (26)

56 | backend | 45–48 | Synchrones `std::fs` (Lesen **und** Schreiben) im async `image_cache::get` | 25 | korrigiert
57 | docs | 4–6 | Doku zur Bild-Allowlist widerspricht der aktuellen CSP und nennt Tauri | 95 | korrigiert
58 | docs | 3–7 | Bildcache-Doku verweist auf Tauri-CSP, die es nicht mehr gibt — CSP liegt jetzt in der Dioxus-App | 85 | korrigiert
59 | docs | 4–7 | CSP-Begründung in zwei Kommentaren widerspricht der CSP selbst | 85 | bestätigt
60 | docs | 1–7 | Kopfkommentar von `image_cache.rs` beschreibt eine nicht mehr existierende Tauri-CSP-Lage | 90 | korrigiert
61 | duplication | 75–98 | Atomare Datei-Schreibung (Temp+Rename) fünfach implementiert — nur image_cache.rs ist prozess-übergreifend sicher | 80 | korrigiert
62 | duplication | 71–97 | Temp+Rename-Schreiben sechsmal, zwei Varianten mit festem Temp-Namen | 55 | korrigiert
63 | duplication | 20–43 | Bild-URL-Allowlist dreifach implementiert, Hostliste zweimal, CSP-Text dritte Kopie | 55 | korrigiert
64 | duplication | 75–103 | Atomares Schreiben (`store`) ist das fünfte `write_atomic`/`write_cached` | 65 | korrigiert
65 | duplication | 136–151 | SHA-256-Hex-Encoding doppelt (Hand-Implementierung vs. `{:x}`-Formatierung, Digest zweimal) | 90 | bestätigt
66 | duplication | 109–132 | Pruning zweimal mit gleicher Scan-und-Sortier-Logik | 45 | bestätigt
67 | duplication | 71–97 | Temp-plus-Rename-Speicherung ist fünfach aufgebaut, mit drei Fehler-Semantiken | 45 | korrigiert
68 | duplication | 20–26 | Bild-Host-Allowlist vierfach gepflegt (Backend-Allowlist, CSP-String, Shell-Test, Core-View) | 75 | korrigiert
69 | duplication | 142–150 | `hex_encode` in image_cache.rs erfindet `format!("{:x}", digest)` neu | 80 | neu
70 | duplication | 142–150 | Handgerolltes hex_encode mit einem Aufrufer statt format!("{:x}", digest) | 75 | neu
71 | duplication | 20–26 | Allowlist-Hosts doppelt (Backend ↔ CSP ↔ CSP-Test), dazu eine engere Core-Teilmenge | 70 | korrigiert
72 | duplication | 18–26 | Bild-Host-Allowlist ist dreifach gepflegt und schon auseinandergelaufen | 55 | korrigiert
73 | duplication | 153–155 | Base64-Kodierung im Spiel-Code dupliziert statt zentralem Helfer | 85 | bestätigt
74 | quality | 136–150 | `hex_encode` in image_cache ist ein Eigenbau für `format!("{:x}")` | 90 | bestätigt
75 | quality | 204 | Concurrency-Test pinnt den Cache-Pfad nur tautologisch über cache_path selbst | 70 | korrigiert
76 | quality | 136 | `cache_path` ist `pub` ohne Aufrufer außerhalb der Datei | 85 | korrigiert
77 | quality | 46 | Synchrone Disk-I/O im async `image_cache::get` blockiert Runtime-Threads | 65 | bestätigt
78 | quality | 49–50 | Fehlgeschlagene Cache-Schreibung bricht den ganzen Icon-Abruf ab | 35 | bestätigt
79 | unused-export | 136 | `pub`-API breiter als nötig — `cache_path`, `encode_base64`, `REQUEST_TIMEOUT`, `MAX_ATTEMPTS` und Modul-Sichtbarkeiten | 85 | korrigiert
80 | unused-export | 136 | `cache_path` und `encode_base64` sind unnötig `pub` (ein Aufrufer bzw. nur intern) | 85 | korrigiert
81 | unused-export | 136 | `image_cache::cache_path` ist unnötig `pub`, `encode_base64` ist ein Ein-Zeiler-Wrapper | 75 | korrigiert

### `crates/companion-backend/src/inproc.rs` (58)

82 | architecture | 157–263 | `InProcBackend::headless` und `HeadlessHost` sind Produktcode mit reiner Testnutzung | 50 | bestätigt
83 | architecture | 505–507 | Legacy-localStorage-Import ohne Produktionsquelle – aber bewusste, dokumentierte No-op-Schnittstelle (D-24) | 40 | korrigiert
84 | architecture | 635–656 | Warten auf die Storage-Initialisierung ist als Polling-Schleife in inproc.rs statt als Storage-API gekapselt | 60 | neu
85 | architecture | 521–532 | Export-Envelope wird im Adapter gebaut, der Import-Teil liegt in `storage.rs` | 45 | korrigiert
86 | architecture | 533–541 | Import-Modus wird im Backend per String-Match erneut geparst statt über den Core-Enum | 45 | korrigiert
87 | docs | 2 | Veraltete Tauri-Verweise und unpräzise Doku in den drei Dateien | 70 | korrigiert
88 | duplication | 97–226 | `NoWindow`/`HeadlessHost` duplizieren die Desktop-`NoShellWindow`/`DesktopHost`-Implementierung | 85 | bestätigt
89 | duplication | 663–680 | app_state-Einzelwert-Lesen 10× ad hoc, `stored_locale` ≈ `ui_locale`, `read_value` zweimal identisch | 65 | korrigiert
90 | duplication | 97–155 | Zwei identische No-Op-Window-Structs für Headless und Desktop | 85 | bestätigt
91 | duplication | 97–157 | Zwei „kein Fenster"-Typen implementieren dieselben Traits (NoWindow vs. NoShellWindow) | 85 | bestätigt
92 | duplication | 97–155 | No-op-Fenster in companion-app dupliziert `NoWindow` aus dem Backend | 85 | bestätigt
93 | duplication | 97–226 | No-op-Fenster und Host-Boilerplate doppelt zwischen inproc.rs und Desktop-Host | 90 | korrigiert
94 | duplication | 94–155 | Fensterlose Stub-Implementierungen doppelt (headless vs. Desktop-Shell) | 70 | korrigiert
95 | duplication | 99–163 | Die „fehlendes Fenster“-Impls `NoWindow` (inproc) und `NoShellWindow` (desktop) sind zweimal implementiert | 90 | bestätigt
96 | duplication | 99–158, 167–228 | `NoWindow`/`HeadlessHost`-Stubblöcke duplizieren `NoShellWindow`/`DesktopHost` der Desktop-Shell | 70 | korrigiert
97 | duplication | 663–680 | Lesen eines `app_state`-Werts ist in acht Modulen wiederholt, `stored_locale` ist eine weitere Kopie | 70 | korrigiert
98 | duplication | 178–202, 710–734 | Host-Basisverhalten (Main-Thread-Jobs, Storage-Forwarding, Cache-Dir) und Lossless-Stream dreifach implementiert | 85 | korrigiert
99 | duplication | 97–226 | `NoWindow`/`HeadlessHost` in `inproc.rs` fast vollständig als `NoShellWindow`/`DesktopHost` in der App dupliziert | 85 | korrigiert
100 | duplication | 97–157 | `NoWindow`-Stubs doppelt zum Desktop-Host, nur die Loadscreen-Sonde unterscheidet sich | 80 | korrigiert
101 | duplication | 97–155 | NoWindow (inproc.rs) und NoShellWindow (desktop/host.rs) duplizieren die No-op-Impls beider Fenster-Traits | 85 | korrigiert
102 | duplication | 281–285, 714–736 | `DesktopBackend::subscribe` umgeht `InProcBackend::subscribe` und dupliziert `EventStream` | 85 | korrigiert
103 | duplication | 664–680 | App-State-Leser auf `app_state` in vielen Varianten, u. a. inproc.rs `stored_locale` | 70 | korrigiert
104 | duplication | 665–681 | `stored_locale` dupliziert die Storage-Lese-Logik aus `data_dragon` inklusive Roh-SQL | 80 | korrigiert
105 | duplication | 180–198 | `HeadlessHost` (inproc) und `DesktopHost` (companion-app) duplizieren die Host-Hilfsmethoden `run_on_main_thread_boxed` und `on_app_storage_changed_boxed` | 80 | neu
106 | duplication | 281–285 | Event-Stream-Entpackung (`Arc::try_unwrap`) in `desktop/backend.rs` trotz vorhandenem `InProcBackend::subscribe` ein zweites Mal implementiert | 80 | bestätigt
107 | duplication | 178–203 | Host-Hilfen `on_app_storage_changed_boxed`, `run_on_main_thread_boxed`, `app_cache_dir` identisch kopiert | 80 | bestätigt
108 | duplication | 281–289 | `DesktopBackend::subscribe` umgeht `InProcBackend::subscribe` und dupliziert dessen Logik | 85 | bestätigt
109 | duplication | 180–201 | Host-Gerüst in inproc.rs dupliziert Desktop-Host-Methoden (Hauptthread, Storage-Listener, Cache-Dir) | 75 | korrigiert
110 | duplication | 280–285, 714–733 | `DesktopBackend::subscribe` baut den EventStream nach statt `InProcBackend::subscribe` zu nutzen | 65 | neu
111 | duplication | 665–680 | `stored_locale` in `inproc.rs` dupliziert SQL-Abfrage und Quote-Trim von `data_dragon::ui_locale` | 75 | bestätigt
112 | duplication | 545–570 | GetItemDb/GetStaticMeta-Arm in inproc.rs verdoppelt dieselbe Argument-Auspackung (jscpd-Selbstklon) | 85 | bestätigt
113 | duplication | 665–680 | Dieselbe Storage-Textabfrage zweimal implementiert (stored_locale und ui_locale) | 60 | neu
114 | duplication | 544–570 | Die `GetItemDb`- und `GetStaticMeta`-Arme von `run` sind bis auf den Zielruf identisch | 85 | korrigiert
115 | duplication | 180–197 | Storage-Listener und Main-Thread-Job in `HeadlessHost` und `DesktopHost` identisch | 60 | korrigiert
116 | duplication | 665–694 | Storage-Locale-Lesung (SQL + Trim/Quote-Strip) zweimal implementiert | 75 | neu
117 | duplication | 544–568 | Identische Argumentvorbereitung für `GetItemDb` und `GetStaticMeta` | 90 | korrigiert
118 | duplication | 544–570 | GetItemDb- und GetStaticMeta-Arme in inproc.rs sind bis auf die Zielfunktion identisch | 60 | bestätigt
119 | duplication | 543–570 | `GetItemDb`- und `GetStaticMeta`-Arme in `run()` führen dieselbe Argument-Verdrahtung zweimal aus | 65 | bestätigt
120 | duplication | 180–197 | Identische Host-Bodies für Storage-Listener und Main-Thread-Job | 80 | korrigiert
121 | duplication | 544–569 | `GetItemDb` und `GetStaticMeta` haben identische Argumentbindung | 55 | bestätigt
122 | duplication | 180–202 | Gemeinsame Host-Methoden (`run_on_main_thread_boxed`, Storage-Forwarder, `app_cache_dir`) in beiden Hosts kopiert | 80 | korrigiert
123 | duplication | 544–570 | `GetItemDb` und `GetStaticMeta` wiederholen identische Argumentaufbereitung | 45 | korrigiert
124 | duplication | 721–731 | Event-Unwrap und Stream-Plumbing doppelt (inproc EventStream vs. DesktopBackend) | 75 | korrigiert
125 | duplication | 544–571 | GetItemDb und GetStaticMeta binden identische Argumente | 65 | korrigiert
126 | duplication | 544–571 | GetItemDb und GetStaticMeta haben identische Argumentaufbereitung | 85 | korrigiert
127 | duplication | 665–693 | Rohe SQL + String-Literale für Locale-Keys in inproc statt `Storage`-API und `PrefKeys` | 80 | korrigiert
128 | duplication | 544–569 | Identische Auswertung von `CatalogArgs` in den GetItemDb- und GetStaticMeta-Armen | 50 | korrigiert
129 | quality | 638–656 | Boot-Polling in `storage_initialize` (1200 × 50 ms, zwei Mutex-Locks pro Iteration, magische Timeout-Zahl) | 60 | korrigiert
130 | quality | 665–694 | `stored_locale` greift mit rohem SQL an der Storage-API vorbei; bis zu zwei DB-Zugriffe pro Catalog-Aufruf | 85 | korrigiert
131 | quality | 635–656 | 60s-Poll-Schleife (1200 × 50 ms) statt Init-Signal in `storage_initialize` | 70 | bestätigt
132 | quality | 658–661 | `data_dir()` erzeugt das Config-Verzeichnis bei jedem Catalog-/Bild-Aufruf synchron neu | 60 | korrigiert
133 | quality | 533–542 | Importmodus als String-Match mit Zurückgabe an das Frontend | 35 | korrigiert
134 | quality | 641–655 | storage_initialize-Polling mit doppelt kodierter Zeitschranke und fehlendem Recheck in der letzten Runde | 35 | korrigiert
135 | quality | 665–680 | Stiller Fallback beim Locale-Lookup (DB-Fehler wie „fehlender Wert" behandelt) | 30 | korrigiert
136 | quality | 771–785 | Zeitabhängige Negativprüfung im Replay-Test | 30 | korrigiert
137 | unused-export | 54–68 | `StandaloneParts`-Felder sind bis auf `core` ohne externen Leser `pub` | 80 | bestätigt
138 | unused-export | 250–263 | `InProcBackend::headless` ist ein `pub`-Konstruktor ohne Produktaufrufer (nur Tests) mit veralteter Doku-Behauptung | 85 | korrigiert
139 | unused-export | 270–272 | `InProcBackend::config_dir` ist `pub`, wird aber nur crate-intern gelesen | 90 | neu

### `crates/companion-backend/src/jungle_capture.rs` (23)

140 | dead-code | 20 | `Option<f64>`-Skala mit `DEFAULT_SCALE`-Fallback ist in der Produktion nicht erreichbar | 55 | korrigiert
141 | dead-code | 25 | Tote Konstante `NO_PRIOR_SIZE_FRAC` mit Dummy-Referenz | 100 | bestätigt
142 | dead-code | 10 | Ungenutzte Derives (`Serialize`, `Clone`, `Copy`, `PartialEq`) auf `Calibration` | 90 | korrigiert
143 | dead-code | 25 | Tote Konstante `NO_PRIOR_SIZE_FRAC` mit `let _`-Unterdrückung | 95 | korrigiert
144 | dead-code | 10 | Ungenutztes `#[derive(Serialize)]` und `#[serde(rename_all)]` auf `Calibration` | 90 | korrigiert
145 | dead-code | 25 | Tote Konstante `NO_PRIOR_SIZE_FRAC` mit `let _ =`-Unterdrückung in `detect_calibration` | 90 | bestätigt
146 | dead-code | 25 | Toter Konstante NO_PRIOR_SIZE_FRAC mit Lint-Unterdrückung | 95 | bestätigt
147 | dead-code | 25, 167 | Tote Konstante `NO_PRIOR_SIZE_FRAC` mit Dummy-Referenz | 98 | bestätigt
148 | dead-code | 25 | Ungenutzte Konstante `NO_PRIOR_SIZE_FRAC`, per `let _ =` stummgeschaltet | 95 | bestätigt
149 | dead-code | 25, 167 | Tote Konstante `NO_PRIOR_SIZE_FRAC` wird nur per `let _ =` am Leben gehalten | 97 | bestätigt
150 | dead-code | 25 | Toter Konstantenblock in `detect_calibration`, durch `let _ =` stummgeschaltet | 98 | bestätigt
151 | dead-code | 104 | Ungenutzte Derives `Clone`, `Copy`, `PartialEq` auf `Calibration` | 75 | neu
152 | duplication | 9 | Feldidentische Rect-Typen dreifach im Backend/Core (Rest der Lauf-1-Liste ist feldverschieden) | 30 | korrigiert
153 | duplication | 42–63 | Client→Capture-Offset-Logik mehrfach nachgebaut (`capture_roi`, `analysis_crop` u. a.) | 70 | korrigiert
154 | duplication | 52–53 | Client-zu-Capture-Offset (`client.origin − frame.origin`) an vier Stellen separat berechnet | 60 | korrigiert
155 | duplication | 17–20 | Zwei unabhängige Minimap-Kandidatenformeln mit unterschiedlichem Ergebnis bei identischer Eingabe | 45 | korrigiert
156 | quality | 155 | `canny`-Parameter `lo`/`hi` und Vertauschungszweig werden nur mit Konstanten aufgerufen | 30 | korrigiert
157 | quality | 66–76 | `compute_side` ist `pub`, wird aber nur innerhalb der Datei genutzt | 85 | korrigiert
158 | unused-export | 32 | Sichtbarkeit der pub-API zu breit — `compute_side` nur dateiintern, Rest crate-intern ausreichend | 90 | korrigiert
159 | unused-export | 66 | `compute_side` ist `pub`, wird aber nur in der eigenen Datei verwendet | 90 | bestätigt
160 | unused-export | 66–75 | `compute_side` ist `pub`, wird aber außerhalb von `jungle_capture.rs` nie aufgerufen | 95 | bestätigt
161 | unused-export | 66 | `compute_side` ist `pub`, wird aber nur dateiintern genutzt | 90 | neu
162 | unused-export | 66–77 | `compute_side` ist `pub`, hat aber keinen externen Aufrufer | 95 | bestätigt
