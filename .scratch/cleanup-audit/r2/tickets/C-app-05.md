# Ticket C-app-05

## Owned paths
- `crates/companion-app/src/desktop/autostart.rs`
- `crates/companion-app/src/desktop/backend.rs`
- `crates/companion-app/src/desktop/chrome.rs`
- `crates/companion-app/src/desktop/embedded_assets.rs`
- `crates/companion-app/src/desktop/host.rs`
- `crates/companion-app/src/desktop/index.rs`
- `crates/companion-app/src/desktop/mod.rs`
- `crates/companion-app/src/desktop/paths.rs`
- `crates/companion-app/src/desktop/single_instance.rs`
- `crates/companion-app/src/desktop/smoke.rs`
- `crates/companion-app/src/desktop/window.rs`
- `crates/companion-app/src/dom_tests.rs`
- `crates/companion-app/src/i18n_ctx.rs`
- `crates/companion-app/src/image.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-05.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-05.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (155 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/desktop/autostart.rs` (14)

1 | architecture | 25–36 | `registry_value(enabled: bool)` — der `false`-Zweig hat keinen Prod-Aufrufer | 85 | bestätigt
2 | architecture | 25–36 | `registry_value(enabled, …)` nimmt einen Bool, den nur der Test je auf `false` setzt | 90 | korrigiert
3 | architecture | 25–36 | `registry_value(enabled, ..)`: Flag ist in der Produktion immer `true` | 70 | bestätigt
4 | config | 22–36 | registry_value: Schalter ist in Produktion immer gesetzt | 70 | bestätigt
5 | dead-code | 23–36 | `registry_value`-Flag `enabled` ist in der Produktion immer `true` | 90 | korrigiert
6 | dead-code | 25–36 | `registry_value` nimmt `enabled` und gibt `Option` zurück, der `false`-Zweig ist nur im Test erreichbar | 65 | bestätigt
7 | dead-code | 22–36 | registry_value – der enabled=false-Zweig ist nur aus einem Test erreichbar | 60 | korrigiert
8 | duplication | 41–62 | Pref-Literale `"1"`/`"0"` umgehen die vorhandene `AUTOSTART_ON`-Konstante in derselben Datei und im Settings-Consumer | 70 | neu
9 | duplication | 41–67 | Switch-Literale `"1"`/`"0"` uneinheitlich — totes `pub const AUTOSTART_ON`, hartcodiertes `"1"` in chrome.rs | 75 | bestätigt
10 | unused-export | 25–41 | Autostart-API straffen — tote `enabled`-Verzweigung in `registry_value` und überweite Sichtbarkeit von `AUTOSTART_ON` | 85 | bestätigt
11 | unused-export | 41 | `AUTOSTART_ON` ist `pub`, wird aber nur in der eigenen Datei benutzt — und der zweite „1"-Literal-Pfad geht an der Konstante vorbei | 95 | korrigiert
12 | unused-export | 41 | `AUTOSTART_ON` ist `pub`, wird aber nur in der eigenen Datei benutzt | 95 | neu
13 | unused-export | 41 | Überflüssige pub-Sichtbarkeit (AUTOSTART_ON, host-Re-Export, instance-Helfer) | 65 | korrigiert
14 | unused-export | 41 | `AUTOSTART_ON` ist `pub`, wird aber nur in der eigenen Datei genutzt | 75 | bestätigt

### `crates/companion-app/src/desktop/backend.rs` (16)

15 | architecture | 61–91 | `DesktopBackend::subscribe` baut den InProc-Eventstrom komplett nach, statt zu delegieren | 75 | korrigiert
16 | architecture | 61–97 | `DesktopBackend::subscribe` hat eine überflüssige Enum- + unfold-Schicht | 85 | korrigiert
17 | duplication | 61–88 | DesktopBackend::subscribe (und overlay events_of) kopieren den EventStream aus inproc.rs | 75 | korrigiert
18 | duplication | 54–97 | `DesktopBackend::subscribe` baut den InProc-Event-Stream ein zweites Mal nach (doppelte `unfold`-Verschachtelung) | 80 | bestätigt
19 | duplication | 60–97 | Event-Stream-Konvertierung existiert bereits im Backend — der Desktop-Code baut sie als `unfold`-Konstrukte nach | 85 | korrigiert
20 | duplication | 61–97 | DesktopBackend::subscribe dupliziert InProcBackend::subscribe samt Zweitschicht | 70 | korrigiert
21 | duplication | 61–97 | `DesktopBackend::subscribe` kopiert `InProcBackend`-EventStream inkl. doppelter `unfold`-Hülle | 90 | korrigiert
22 | duplication | 61–97 | DesktopBackend::subscribe baut EventStream nach und umhüllt ihn doppelt | 80 | korrigiert
23 | duplication | 53–97 | `DesktopBackend::subscribe` baut den `InProcBackend`-EventStream von Hand nach | 75 | korrigiert
24 | duplication | 35–45 | `replay_after_loading_listener` dreimal implementiert (Desktop, Wasm-Mock, Stub) | 80 | korrigiert
25 | duplication | 35–44 | Dreifache Replay-Helfer mit gleicher Logik | 60 | korrigiert
26 | quality | 61–97 | DesktopBackend::subscribe ist doppelt verpackt | 75 | bestätigt
27 | quality | 61–91 | `DesktopBackend::subscribe` verpackt den Stream doppelt, ohne Wirkung | 70 | korrigiert
28 | unused-export | 47–51 | `DesktopBackend::default()` wird nirgends aufgerufen (nur `new()` produktiv) | 85 | korrigiert
29 | unused-export | 47–51 | `impl Default for DesktopBackend` ohne Aufrufer | 75 | korrigiert
30 | unused-export | 47–51 | `impl Default for DesktopBackend` hat keinen Aufrufer | 80 | korrigiert

### `crates/companion-app/src/desktop/chrome.rs` (5)

31 | docs | 1–6 | Veraltete Verweise auf das entfernte `ui/` und auf "später" verdrahtete Backends | 90 | korrigiert
32 | quality | 18 | Magic-Literal `"1"` in chrome.rs statt `MINIMIZE_TRAY_ON` | 80 | korrigiert
33 | quality | 18 | Bool-zu-String-Rundweg und hartkodiertes "1" in `on_control` | 80 | korrigiert
34 | quality | 18 | Literal "1" statt Konstante MINIMIZE_TRAY_ON (bzw. AUTOSTART_ON) | 80 | korrigiert
35 | quality | 18 | Literal `"1"` in `chrome.rs` statt der benannten Konstante `MINIMIZE_TRAY_ON` | 75 | korrigiert

### `crates/companion-app/src/desktop/embedded_assets.rs` (6)

36 | dependency | 70–86 | Eigener Prozent-Decoder, obwohl `percent-encoding` bereits im Lockfile ist | 55 | korrigiert
37 | dependency | 70–85 | Handgeschriebener Prozent-Decoder (Dependency-Vorschlag, spätere bewusste Änderung) | 30 | bestätigt
38 | duplication | 5–56 | `EMBEDDED_ASSETS`-Tabelle wiederholt MIME-Typ pro Eintrag statt aus Endung abzuleiten | 65 | bestätigt
39 | duplication | 5–56 | Die Tabelle `EMBEDDED_ASSETS` wiederholt bei jedem Eintrag den Pfad dreimal | 30 | korrigiert
40 | duplication | 70–85 | Prozent-Dekodierung existiert zweimal — strikt in `embedded_assets.rs`, lenient in `companion-core` | 75 | bestätigt
41 | duplication | 70–84 | Zweiter Percent-Decoder (`decode_path`) neben `decode_form`/`hex` in companion-core | 55 | korrigiert

### `crates/companion-app/src/desktop/host.rs` (48)

42 | architecture | 22 | Weiterreich-Wrapper ohne eigene Logik in host.rs, dazu Ein-Konstanten-Modul smoke.rs | 60 | korrigiert
43 | architecture | 22, 293–315, 922–924 | Reine Weiterreich-Wrapper und ein ungenutzter Re-Export an der Host-Oberfläche | 90 | bestätigt
44 | architecture | 183 | Das Backend liegt in drei statischen Slots, und es gibt zwei Accessor-Funktionen | 60 | bestätigt
45 | architecture | 293–315, 922–924 | Durchreich-Wrapper in `host.rs` (inkl. von Lauf 1 übersehener `end_overlay`-Wrapper) | 75 | korrigiert
46 | architecture | 183 | Drei Process-Globals halten dasselbe Backend | 50 | korrigiert
47 | architecture | 64–66, 183, 622, 918–944 | Drei `OnceLock`-Globals in host.rs halten denselben Backend-Prozesszustand – aber nur zwei sind frei zusammenlegbar | 80 | korrigiert
48 | architecture | 293–299 | Pass-through-Wrapper in host.rs | 75 | korrigiert
49 | architecture | 293–299 | `host::on_tray` und `host::menu_ids` sind reine Durchreicher | 90 | korrigiert
50 | architecture | 293–299 | Durchreichende Wrapper on_tray und menu_ids in host.rs | 55 | korrigiert
51 | architecture | 926–944 | Zwei Getter für denselben `OnceLock` (`installed`/`booted`) | 75 | neu
52 | architecture | 317–344, 346–506, 508–574, 576–916 | 944-Zeilen-`host.rs` versteckt vier Inline-Module entgegen der erklärten Sibling-Struktur (ehem. F7) | 65 | bestätigt
53 | architecture | 887–915 | Befehls-Allowlist des Overlay-Dispatch als String-Array neben `CommandName` | 50 | korrigiert
54 | config | 281 | Dioxus-Close-Verhalten wird zweimal gesetzt (Lauf-1-F8) | 30 | korrigiert
55 | config | 894 | Overlay-Allowlist enthält set_jungle_tracker_config ohne Aufrufer im Overlay | 45 | bestätigt
56 | duplication | 96–262 | DesktopHost/NoShellWindow duplizieren HeadlessHost/NoWindow aus companion-backend | 88 | korrigiert
57 | duplication | 106–164 | DesktopHost und NoShellWindow duplizieren HeadlessHost und NoWindow | 65 | korrigiert
58 | duplication | 98–169 | Host- und Window-Stubs in host.rs duplizieren inproc.rs | 70 | korrigiert
59 | duplication | 185–262 | NoShellWindow dupliziert das private NoWindow aus companion-backend | 85 | korrigiert
60 | duplication | 98–264 | `NoShellWindow`/`DesktopHost` dupliziert `NoWindow`/`HeadlessHost` aus dem Backend (alle 5 jscpd-Paare dieses Shards) | 85 | korrigiert
61 | duplication | 180–262 | NoShellWindow dupliziert das NoWindow-Stub-Window des Backends | 75 | bestätigt
62 | duplication | 106–177, 185–262 | `DesktopHost`/`NoShellWindow` duplizieren `HeadlessHost`/`NoWindow` des Backends | 70 | korrigiert
63 | duplication | 98–137 | DesktopHost und HeadlessHost teilen dieselben Host-Methoden | 50 | korrigiert
64 | duplication | 185–262 | `NoShellWindow` in host.rs dupliziert `NoWindow` aus companion-backend | 70 | korrigiert
65 | duplication | 180–262 | NoShellWindow ist eine nahezu identische Kopie von companion-backend NoWindow | 80 | korrigiert
66 | duplication | 171–179 | `RectPx`/`LoadingTarget`/`LoadingTargetProbe` sind Zwillinge in companion-win und companion-backend — plus manuelle Konvertierung `host_rect` | 85 | korrigiert
67 | duplication | 843–868 | Dritte `subscribe_lossless`-Umbau-Stelle `events_of` im Desktop-Host dupliziert die Stream-Plumbing von `EventStream` | 60 | neu
68 | duplication | 119–137 | Gleiche `Host`-Methoden in `DesktopHost` und `HeadlessHost` | 60 | korrigiert
69 | duplication | 119–137 | DesktopHost wiederholt die Host-Plumbing von HeadlessHost | 65 | korrigiert
70 | duplication | 119–137 | Storage-Weiterleitung (und zwei Mini-Methoden) in DesktopHost und HeadlessHost doppelt | 75 | korrigiert
71 | duplication | 886–913 | String-Allowlist in der Overlay-Dispatch dupliziert die CommandName-Tabelle | 80 | bestätigt
72 | duplication | 888–920 | Overlay-Command-Allowlist dupliziert die Wire-Namen aus `companion-ipc` als String-Literale | 90 | korrigiert
73 | duplication | 66 | Drei Prozess-Globals halten denselben Backend-Zugriff (PROCESS_HANDLE, INSTALLED, overlay::BACKEND) | 70 | korrigiert
74 | duplication | 171–178 | `host_rect` übersetzt zwei feld-identische `RectPx`-Typen | 90 | korrigiert
75 | duplication | 843–867 | events_of-Filter-Unfold in host.rs dupliziert die lossless-Stream-Schleife aus desktop/backend.rs | 70 | neu
76 | duplication | 292–315 | Zwei dünne Pub-Wrapper in `host.rs` sind reine Re-Export-Indirektionen; `"1"`-Literal in `chrome.rs` statt `MINIMIZE_TRAY_ON` | 75 | korrigiert
77 | duplication | 293–315, 922–924, 19 | host.rs hält eine zweite Schicht dünner Pass-Through-Wrapper über bereits öffentliche desktop-Items | 85 | korrigiert
78 | duplication | 396–399, 442–445, 474, 550 | NUL-terminierte UTF-16-Wandlung vierfach im selben File (host.rs instance/autostart) | 80 | bestätigt
79 | duplication | 842–867 | events_of parst den Payload unnötig neu und hat einen zweiten Event-Stream-Adapter | 85 | korrigiert
80 | duplication | 171–179, 215–235 | Hand-Konvertierungen zwischen den RectPx-/LoadingTarget-Zwillingen (host_rect + Probe-Mapping) | 80 | korrigiert
81 | duplication | 877–912 | Overlay-Dispatch in host.rs dupliziert die CommandName-Schreibweisen als String-Literale | 90 | korrigiert
82 | quality | 268–275 | Wiederholungen in host.rs (UTF-16-Puffer, Child-Reset, LogicalSize) | 80 | bestätigt
83 | quality | 785–830 | `bind_child` schließt den Job-Handle dreimal von Hand statt über den vorhandenen Guard | 60 | korrigiert
84 | quality | 884–915 | Overlay-`dispatch` übersetzt String→Enum über eine handgepflegte String-Allowlist (ehem. F6) | 80 | bestätigt
85 | quality | 921–945 | Zwei Accessoren (`installed`/`booted`) auf dieselbe `INSTALLED`-Zelle in host.rs | 55 | neu
86 | unused-export | 293–315 | Einzeilige pub-Wrapper um interne Funktionen in host.rs (Namensdopplung, kein Dead Code) | 60 | korrigiert
87 | unused-export | 22 | Tote und überbreite Re-Exports der Desktop-Shell | 90 | bestätigt
88 | unused-export | 7 | Toter Import `use super::overlay_child;` in host.rs | 70 | neu
89 | unused-export | 22 | Re-Export von index-Items in host.rs ist nach außen ungenutzt | 90 | bestätigt

### `crates/companion-app/src/desktop/index.rs` (3)

90 | duplication | 30 | CSP-Hostliste in `index.rs` dupliziert die Image-Allowlist des Backends (bewusste Doppelabsicherung — nur als Literal-Duplikat) | 70 | korrigiert
91 | duplication | 17–30 | Bild-Host-Liste dreifach geführt — und CSP-/Backend-Kommentare widersprechen der CSP-Zeile | 70 | korrigiert
92 | duplication | 33 | CSP-Hostliste in desktop/index.rs dupliziert die Image-Allowlist des Backends | 75 | bestätigt

### `crates/companion-app/src/desktop/mod.rs` (2)

93 | architecture | 10 | `EMBEDDED_ASSETS` wird auch ins Wasm-Binary eingebaut, obwohl nur der Windows-Handler es nutzt | 70 | neu
94 | docs | 1 | Kommentare verweisen auf Ticket-Nummern und entfernte Dateien | 90 | bestätigt

### `crates/companion-app/src/desktop/paths.rs` (9)

95 | architecture | 16–18 | data_root ist ein reiner Pass-through auf companion_backend::paths::data_dir | 55 | neu
96 | architecture | 16–18 | `paths::data_root` ist ein reiner Durchreicher auf `companion_backend::paths::data_dir` | 80 | neu
97 | duplication | 26–40 | `cache_dir()` dupliziert `APP_ID`, Env-Überschreibung und Basisauflösung aus `companion-backend::paths` | 88 | korrigiert
98 | duplication | 26–40 | `cache_dir()` dupliziert Override-Env und Pfadregel des Backends | 75 | bestätigt
99 | duplication | 26–37 | Cache-Pfadlogik in `desktop/paths.rs` dupliziert `companion_backend::paths` | 65 | korrigiert
100 | duplication | 16–37 | desktop/paths.rs dupliziert den Pfadbau von companion_backend::paths (cache_dir), data_root ist ein Durchreicher | 60 | korrigiert
101 | duplication | 26–34 | Cache-Pfad-Logik und Konstanten doppelt zu companion-backend::paths | 65 | korrigiert
102 | duplication | 26–37 | cache_dir() in desktop/paths.rs dupliziert APP_ID- und Override-Logik aus companion-backend::paths | 80 | korrigiert
103 | quality | 43–54 | Doppelter `is_dir`-Check in `webview_data_dir` | 80 | korrigiert

### `crates/companion-app/src/desktop/single_instance.rs` (4)

104 | architecture | 10–28 | Tautologischer Helfer `second_start`/`InstanceRole` ohne Entscheidungsgehalt | 85 | korrigiert
105 | duplication | 80–82 | `pipe_missing_or_busy` dupliziert das Retry-Prädikat aus `companion-ipc::pipe::is_retryable` | 65 | korrigiert
106 | duplication | 74–82 | Pipe-Fehlerregel doppelt, eine Kopie mit Magic Number 231 | 70 | bestätigt
107 | duplication | 80–82 | Predicate `pipe_missing_or_busy` der App dupliziert `is_retryable` aus companion-ipc | 70 | korrigiert

### `crates/companion-app/src/desktop/smoke.rs` (1)

108 | dead-code | 1–12 | Mikro-Datei `smoke.rs` mit genau einem Aufrufer und ohne Test | 80 | korrigiert

### `crates/companion-app/src/desktop/window.rs` (4)

109 | docs | 33–34 | Moduldokus verweisen auf gelöschte Dateien und Ticket-Nummern | 85 | korrigiert
110 | docs | 4 | Veraltete Kommentare verweisen auf gelöschte Tauri-Quellen und Ticketnummern | 85 | korrigiert
111 | docs | 30–35 | Veraltete Verweise auf nicht existierendes src-tauri/ in Kommentaren | 90 | bestätigt
112 | quality | 10 | Schalterwert „1“ ist literal dupliziert, obwohl die Konstante existiert | 80 | bestätigt

### `crates/companion-app/src/dom_tests.rs` (8)

113 | architecture | 37–130 | Event- und Maus-Mocks in Integrationstests doppelt, weil `dom_tests` nur unter cfg(test) privat ist | 40 | korrigiert
114 | duplication | 216–258 | Kein „fail every image“-Helfer im Harness – die Fehlerschleife steht in vier Testdateien | 85 | korrigiert
115 | duplication | 178–183 | Ereignisversand und Listener-Filter in dom_tests.rs dreimal bzw. viermal kopiert | 90 | bestätigt
116 | duplication | 216–275 | `fire_image`, `fire_latest_images` und `click` duplizieren Listener-Lookup und Event-Versand in `dom_tests.rs` | 95 | korrigiert
117 | duplication | 216–270 | `fire_image`, `fire_latest_images` und `click` in `dom_tests` konstruieren Listener-Auswahl und Event doppelt | 90 | korrigiert
118 | duplication | 216–274 | Event-Dispatch in dom_tests dreifach – click-Aufruf unterscheidet sich im bubbles-Flag | 85 | korrigiert
119 | quality | 21–31 | `ImageOutcome.load_error` ist konstant `false` und wird nie ausgewertet | 80 | bestätigt
120 | quality | 21–32 | fire_image signalisiert load_error immer als false – Feld und Kommentar widersprechen dem Event-Namen | 75 | neu

### `crates/companion-app/src/i18n_ctx.rs` (4)

121 | duplication | 15–20 | `i18n_ctx::lang_of` dupliziert `companion_core::i18n::ui_lang` wortgleich | 85 | korrigiert
122 | duplication | 15–21 | `i18n_ctx::lang_of` ist eine zeilengleiche Kopie von `companion_core::i18n::ui_lang` | 98 | bestätigt
123 | duplication | 13–20 | lang_of in i18n_ctx ist Kopie von companion_core::i18n::ui_lang | 95 | korrigiert
124 | duplication | 15–21 | i18n_ctx::lang_of ist byte-identisch zu companion_core::i18n::ui_lang | 98 | bestätigt

### `crates/companion-app/src/image.rs` (31)

125 | architecture | 17, 23, 38, 77, 101 | Interne Bild-Helfer von `image.rs` sind unnötig `pub` – und das Modul selbst auch | 95 | korrigiert
126 | docs | 1 | Kommentare in Scope-Dateien verweisen auf gelöschtes `ui/`-Verzeichnis | 55 | korrigiert
127 | docs | 1 | Doc-Kommentare verweisen auf nicht vorhandene Datei `ui/dom.js` | 40 | korrigiert
128 | docs | 1 | Kommentare verweisen auf die entfernte Datei `ui/dom.js` | 90 | korrigiert
129 | docs | 1 | Kommentare verweisen auf die entfernte Datei ui/dom.js | 55 | korrigiert
130 | duplication | 17–75 | `champs::GameImg` dupliziert `image::FallbackImg` inkl. eigener `retry_url` und `sleep_ms` | 94 | korrigiert
131 | duplication | 187–267 | `GameImg` (champs) ist eine parallele, schwächere Kopie von `FallbackImg` (image.rs) — inkl. naiver `retry_url` | 80 | korrigiert
132 | duplication | 187–265 | `GameImg` in `champs/mod.rs` ist eine zweite, abweichende Bildkomponente neben `FallbackImg` | 90 | korrigiert
133 | duplication | 187–264 | Champs-GameImg dupliziert den FallbackImg-Retry-Automaten | 80 | korrigiert
134 | duplication | 187, 268 | Zwei divergierende Bild-/Retry-Maschinen und zwei `sleep_ms`-Kopien – `champs/mod.rs` dupliziert `image.rs` | 75 | korrigiert
135 | duplication | 187–264 | Zwei parallele Bild-Retry-Zustandsmaschinen (GameImg und FallbackImg) | 75 | korrigiert
136 | duplication | 187–265 | `GameImg` (champs) ist eine zweite, schlechtere Kopie von `FallbackImg` (image.rs) | 90 | korrigiert
137 | duplication | 268–273 | `sleep_ms` ist dreimal kopiert (image.rs, champs/mod.rs, settings/overlay/host.rs) | 95 | korrigiert
138 | duplication | 268–274 | `sleep_ms` existiert dreimal (image.rs, champs/mod.rs, settings/overlay/host.rs) | 95 | korrigiert
139 | duplication | 266–273 | Dreifache Timer-Hilfsfunktion `sleep_ms`, generische Funktion im Bildmodul | 85 | korrigiert
140 | duplication | 268–273 | Drei `setTimeout`-`sleep`-Implementationen in der App | 90 | korrigiert
141 | duplication | 266–273 | Zwei sleep_ms-Helfer, Fehler von eval werden verschluckt | 85 | korrigiert
142 | duplication | 268–273 | `sleep_ms` doppelt definiert (u64 und u32) | 95 | bestätigt
143 | duplication | 34–73 | `retry_url` doppelt, die champs-Kopie verletzt die Cache-Buster-Regel | 90 | korrigiert
144 | duplication | 268–273 | Zwei `sleep_ms`-Implementierungen mit unterschiedlichem Typ und Return-Platzhalter | 95 | bestätigt
145 | frontend | 197 | `FallbackImg`-Prop `style` wird von genau einer Aufrufstelle gesetzt – Inline-Style nur über neue CSS-Regeln ersetzbar, Prop sonst toter API-Umfang | 70 | korrigiert
146 | quality | 204–212 | FallbackImg klont den Attempt bei jedem Render | 20 | bestätigt
147 | quality | 204 | `FallbackImg` klont Attempt-Struktur und URL bei jedem Render mehrfach | 70 | korrigiert
148 | test-redundancy | 366–368 | Doppelte Assertionen ohne Zustandswechsel im Retry-Test | 90 | korrigiert
149 | unused-export | 17 | Überbreite `pub`-API in `image.rs` und `live/board/bridges.rs` ohne Aufrufer außerhalb der Datei | 85 | neu
150 | unused-export | 17 | `image.rs` exportiert mehr, als je ein Produktcode außerhalb der Datei nutzt | 90 | korrigiert
151 | unused-export | 17 | Interne Helfer von image.rs sind unnötig `pub` exponiert | 85 | neu
152 | unused-export | 17 | Sichtbarkeit in `image.rs` und `live/board/bridges.rs` ist durchgehend weiter als nötig (`pub` statt privat/`pub(super)`) – Sammel-Finding | 95 | korrigiert
153 | unused-export | 17 | Interne `pub`-Items, die nur im eigenen Modul genutzt werden | 70 | korrigiert
154 | unused-export | 17 | Fast die gesamte pub-API von `image.rs` wird außerhalb der Datei nie genutzt | 95 | bestätigt
155 | unused-export | 17 | Pub-Sichtbarkeit der Bild-Interna ist zu weit | 85 | korrigiert
