# Ticket B-ov-04

## Owned paths
- `crates/companion-overlay/src/panels/skills.rs`
- `crates/companion-overlay/src/panels/timers.rs`
- `crates/companion-overlay/src/panels/wards.rs`
- `crates/companion-overlay/src/preview.rs`
- `crates/companion-overlay/src/selftest.rs`
- `crates/companion-overlay/src/speech.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-ov-04.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-ov-04.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (148 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-overlay/src/panels/skills.rs` (20)

1 | docs | 2–4 | Kommentare verweisen auf die mit D-71 gelöschten `ui/overlay.html`, `ui/overlay.js`, `ui/ward-counter.js` — und zwei Aussagen sind falsch | 95 | korrigiert
2 | docs | 1–4 | Doc-Kommentare verweisen auf gelöschtes `ui/`-Verzeichnis — korrekte Quelle ist die eingefrorene Fixture | 90 | korrigiert
3 | duplication | 254–258 | Accessible-Label-Malerei in den Panels dupliziert — jetzt mit `jungle_route::text_at` als viertem, fast identischem Helfer | 60 | korrigiert
4 | duplication | 87–98 | Bold-Familien-Auswahl und Textlayout-Helfer dupliziert — plus per-Aufruf-`has_bold`-Kosten in `timers::text` | 65 | korrigiert
5 | duplication | 254, 263 | Beschriftetes Galley-Painting in skills (`paint_text`/`paint_key`) und timers (`place`) dreimal gebaut | 75 | korrigiert
6 | duplication | 87–94 | Bold-Schriftauswahl ("BOLD_FAMILY, sonst Monospace") an vier Stellen inline dupliziert, eine fünfte als Helper vorhanden | 80 | korrigiert
7 | duplication | 87–94 | Bold-Mono-Familie in allen drei Panels handgebaut (kein `mono_bold_family`-Helfer in theme.rs) | 85 | korrigiert
8 | duplication | 87–94 | Bold-Font-Auswahl in allen drei Panels gleich implementiert | 80 | korrigiert
9 | duplication | 87–97 | Bold-Font-Rückfalllogik dreimal von Hand nachgebaut statt einmal im Theme-Modul | 75 | korrigiert
10 | duplication | 87–101 | Font-Auflösung umgeht `theme::css_mono`/`css_mono_bold` und handrollt `has_bold`/`BOLD_FAMILY` | 50 | korrigiert
11 | duplication | 254–258 | Label-Muster aus Galley-Malen + Hover-Knoten mit Role::Label | 50 | korrigiert
12 | duplication | 254–258 | „Galley malen + AccessKit-Label“ in skills/timers (und jungler/jungle_route) mehrfach implementiert | 80 | korrigiert
13 | duplication | 87 | Bold-/Mono-Familienauflösung in skills und timers (gleiche TextFormat-Form) | 75 | korrigiert
14 | duplication | 254–258 | Accessibility-Label-Interaktion (`ui.interact` + `widget_info(Label)`) fünfmal kopiert | 65 | korrigiert
15 | duplication | 87–94 | Bold-Schriftwahl in skills/timers/wards dreimal selbst gebaut; Regular-Familie bei wards weicht vom eingefrorenen CSS ab | 65 | korrigiert
16 | duplication | 254–258, 274–286 | A11y-Label-Platzierung (`interact` + `widget_info`) in allen drei Panels dupliziert | 55 | neu
17 | duplication | 254–258 | `ui.interact` + `WidgetInfo::labeled` in vier Funktionen der drei Dateien kopiert | 40 | korrigiert
18 | duplication | 190, 206 | `plan()` wird pro Frame mindestens doppelt ausgeführt (Messung + Malen) | 70 | korrigiert
19 | quality | 187–192, 195–205 | Jede Frame-Textmessung läuft doppelt (measure + paint), Wards-Titel sogar dreifach, Badge zweifach | 60 | korrigiert
20 | quality | 61–72, 241 | Pro Frame erneut geparste CSS-Farben und überflüssige String-Klone beim Malen | 75 | korrigiert

### `crates/companion-overlay/src/panels/timers.rs` (8)

21 | docs | 1–5 | Doku verweist auf gelöschte ui/-Dateien und nennt falsche Testquelle | 85 | korrigiert
22 | duplication | 252–256 | Bold-/Monospace-Familienwahl an 7 Stellen dupliziert | 80 | korrigiert
23 | duplication | 264–277 | Beschriftete Text-Platzierung in drei Panels doppelt | 60 | korrigiert
24 | duplication | 83–98, 184–187 | `Tone::Soon\|Enemy`-Gruppierung in timers dreimal von Hand wiederholt | 80 | korrigiert
25 | duplication | 117–120 | 1-px-Markierungen in timers.rs viermal als Hand-Rechteck gezeichnet | 40 | korrigiert
26 | quality | 222–223 | Unnötige Klone von Label- und Wert-Strings pro Frame in `timers.rs` | 85 | bestätigt
27 | quality | 222–238 | timers.rs klont bei jedem Frame die Zeilentexte einer geöffneten Zeile | 90 | korrigiert
28 | quality | 222 | Unnötige String-Klone pro Frame in timers.rs | 90 | bestätigt

### `crates/companion-overlay/src/panels/wards.rs` (17)

29 | duplication | 215–226 | Vollflächige Textur-Zeichnung mehrfach kopiert | 75 | korrigiert
30 | duplication | 94–100 | Bold-oder-Mono-Schriftfamilie mehrfach von Hand entschieden | 75 | korrigiert
31 | duplication | 216–226 | Icon-Textur-Painting (`painter().image(texture.id(), rect, UV 0..1, Tint)`) an fünf Stellen kopiert | 70 | korrigiert
32 | duplication | 279–301 | wards::paint_badge legt denselben Text zweimal aus (Mess-Galley wird verworfen) | 70 | neu
33 | duplication | 130–152, 167–169 | Neu – `wards::plan` und `wards::paint` bauen dieselben TextJobs zweimal | 70 | neu
34 | duplication | 211–213 | Child-UI-Helfer dreifach identisch | 90 | bestätigt
35 | duplication | 211–213 | Identische `new_child`-Einzeiler (`child_ui`/`child`/`row_ui`) dreimal definiert | 50 | neu
36 | duplication | 211–213 | `child_ui`-Einzeiler in drei Panels wortgleich kopiert | 90 | korrigiert
37 | duplication | 211–213 | `child_ui` (neues Child-Ui mit Max-Rect+Layout) identisch in drei Panels | 95 | korrigiert
38 | duplication | 278–301 | `wards::paint_badge` layoutet denselben Text zweimal | 60 | korrigiert
39 | frontend | 89 | Schriftfamilie — nur Wards ist belegt falsch (`--font-mono` verlangt), Skills/Timers sind korrekt | 75 | korrigiert
40 | quality | 278–301 | Redundante Textarbeit in den Mal-Helfern (doppeltes Layout, unnötige Clones) | 80 | korrigiert
41 | quality | 278–301 | Badge-Zahl in `wards::paint_badge` wird doppelt layoutet und malt sich selbst zweimal | 85 | neu
42 | quality | 279–301 | wards-Badge layoutet denselben Text zweimal pro Frame | 45 | neu
43 | unused-export | 25–49 | Zu weite `pub`-Sichtbarkeit — nur von der eigenen Datei und von Tests genutzte Konstanten/Methoden | 85 | bestätigt
44 | unused-export | 25–49, 66–76 | Öffentliche Konstanten, `Colors`-Felder und -Methoden nur für Integrationstests exponiert | 90 | korrigiert
45 | unused-export | 25–49, 66–85 | Sichtbarkeit der Panel-Konstanten und Farb-Structs ist allein für Integrationstests `pub` | 85 | korrigiert

### `crates/companion-overlay/src/preview.rs` (34)

46 | architecture | 52–124 | Zweiter Abspielweg über die Szenariodatei – dokumentierter Fallback, kein toter Rest | 30 | korrigiert
47 | architecture | 175–197 | Test-only pub-Getter im Preview-Modul (`answer_jungle_route`, `scenario_names`, `visible`, `loadscreen_tracks`, `storage`, `overlay_control`) | 40 | korrigiert
48 | architecture | 149–151 | `fixtures_dir` reicht nur durch — Default-Pfad steht dupliziert bei beiden Aufrufern | 80 | korrigiert
49 | architecture | 408–419 | Wiederholte No-op-`Shell`-Methoden in `Asks` (und anderswo) | 25 | korrigiert
50 | dead-code | 441–453 | Öffentlicher Wrapper `preview::preview_app` ohne Aufrufer | 95 | bestätigt
51 | dead-code | 441–453 | `preview::preview_app` hat keinen Aufrufer | 95 | bestätigt
52 | dead-code | 446–453 | Ungenutzte pub-Funktion `preview::preview_app` | 95 | bestätigt
53 | dead-code | 446–453 | Toter Wrapper `preview_app` — niemand ruft ihn | 95 | korrigiert
54 | dead-code | 446–453 | Toter Wrapper `preview::preview_app` | 92 | bestätigt
55 | docs | 153–155 | Doc-Verweis auf absichtlich entferntes Generator-Skript `tools/oracle/export-preview-runtime.mjs` | 90 | korrigiert
56 | duplication | 314–318 | Jungle-Route-Seite und Notantwort sind in drei Crates doppelt definiert | 60 | korrigiert
57 | duplication | 549–553 | `system_wall_ms` ist ein wortgleiches Duplikat der Store-Wall-Clock | 95 | korrigiert
58 | duplication | 549–553 | Doppelte Unix-Zeit-Funktion (`system_wall_ms` = `store::unix_now_ms`) | 90 | korrigiert
59 | duplication | 547–553 | `system_wall_ms` dupliziert `store::unix_now_ms` | 95 | bestätigt
60 | duplication | 549–553 | `system_wall_ms` ist eine byte-identische Kopie von `store::unix_now_ms` | 100 | korrigiert
61 | duplication | 370–374 | `unavailable_route()` baut die Wire-Antwort des Backend-Typs von Hand als JSON-Literal nach | 60 | korrigiert
62 | duplication | 315–318 | Nachgebautes `Side::as_str` und handgeschriebene Side-Konvertierung (dreimal) | 95 | korrigiert
63 | duplication | 314–324 | Side-Konvertierung Core ↔ IPC wird an drei Stellen von Hand nachgebaut, statt `Side::as_str`/`From` zu nutzen | 75 | korrigiert
64 | duplication | 314–318 | Side→String-Mapping dupliziert `Side::as_str` aus companion-core | 95 | neu
65 | quality | 47 | `pub`-Sichtbarkeit für Items, die nur innerhalb von preview.rs genutzt werden (Sammel-Finding) | 90 | korrigiert
66 | test-redundancy | 332–338 | Test-only pub-Wrapper `PreviewRuntime::answer_jungle_route` | 60 | korrigiert
67 | unused-export | 47 | Überbreite `pub`-Sichtbarkeit auf Preview-Typen – Kern test-only, nicht alles | 40 | korrigiert
68 | unused-export | 329–340 | `PreviewRuntime::answer_jungle_route` nur von Tests benutzt | 90 | korrigiert
69 | unused-export | 293–295, 329–339 | Nur von Tests benutzte Helfer `answer_jungle_route` und `scenario_names` im Produktcode | 80 | korrigiert
70 | unused-export | 441–453 | Toter pub-Wrapper `preview::preview_app` | 95 | bestätigt
71 | unused-export | 329–338 | `PreviewRuntime::answer_jungle_route` ist eine reine Testhilfe im Produktmodul | 65 | korrigiert
72 | unused-export | 329–338 | `PreviewRuntime::answer_jungle_route` nur von einem Test genutzt | 70 | korrigiert
73 | unused-export | 446–453 | `pub fn preview_app` (preview.rs:446) hat keinen Produktaufrufer — nur die `_at`-Variante wird benutzt | 90 | bestätigt
74 | unused-export | 292–294 | `scenario_names` und `answer_jungle_route` sind reine Test-Oberflächen ohne Produktaufrufer | 80 | korrigiert
75 | unused-export | 47, 55, 155, 158, 227, 549 | Dateiinterne Items stehen auf `pub` — Sichtbarkeit weiter als nötig | 95 | korrigiert
76 | unused-export | 47–49 | `pub` ohne externe Aufrufer — nur eigene Datei (`RUNTIME_FILE`, `ITEM_DB_FILE`, `system_wall_ms`, `scenario_path`, `PreviewRuntime::parse`) | 65 | neu
77 | unused-export | 47 | Überweite `pub`-Sichtbarkeit an nur datei- bzw. crate-intern genutzten Helfern | 90 | korrigiert
78 | unused-export | 47 | `pub`-Items werden nur innerhalb von preview.rs (bzw. nur von Tests) benutzt | 80 | korrigiert
79 | unused-export | 293–295 | `scenario_names` und `answer_jungle_route` sind pub-Exporte nur für Integrationstests | 90 | korrigiert

### `crates/companion-overlay/src/selftest.rs` (47)

80 | architecture | 36–91 | Nicht-Windows-`StartProbe` — ein 55-Zeilen-Renderer-Starttest für eine Plattform, auf der `--selftest` sonst nichts prüft und die CI ihn nie fährt | 70 | bestätigt
81 | architecture | 136 | Placeholder-`SecondViewport`-Phase (Ticket 08) ist durch die echten Loadscreen-Phasen (Ticket 38) abgedeckt | 85 | korrigiert
82 | architecture | 305–361 | Zwei `Arc<Mutex<…>>` für ein Single-Thread-`eframe::App` – Zustand gehört als ungelockte Felder auf die App, ein geteilter Kanal genügt | 80 | korrigiert
83 | architecture | 173–174 | Zwei tautologische Checks in `step_init` – der Selbsttest setzt die Bits selbst und „prüft“ sie danach | 85 | bestätigt
84 | architecture | 736–775 | Loadscreen-Selbsttest prüft `apply_pending_window` – eine Funktion ohne jeden Produktaufrufer | 80 | korrigiert
85 | architecture | 27–95 | Linux-Probe des Selbsttests ist dokumentiert, die doppelten cfg-Wrapper sind es nicht | 45 | korrigiert
86 | architecture | 169–247 | `Checks`-Gate wird an vier Stellen gepflegt (Feld, Setzung, `all_ok`, JSON) – ein vergessenes `all_ok`-Glied schaltet einen Check lautlos ab | 75 | korrigiert
87 | architecture | 169–211 | Liste der Checks wird an drei Stellen gepflegt | 40 | korrigiert
88 | docs | 3 | Ticket- und Schrittnummern in Kommentaren gegen `CLAUDE.md` | 90 | bestätigt
89 | docs | 3 | Ticket-, Schritt- und Tauri-Verweise in Kommentaren | 85 | korrigiert
90 | docs | 3 | Ticket- und Schrittnummern in Kommentaren, Verstoß gegen die Konvention in CLAUDE.md | 85 | korrigiert
91 | docs | 3 | Ticket- und Schrittnummern in Kommentaren (CLAUDE.md-Konvention verletzt) | 90 | korrigiert
92 | duplication | 384, 603–613, 631, 637–652, 663–680, 76… | Win32-Abfrage-Helfer (`window_rect`, `ex_style`, `find_by_title`, Sichtbarkeit) in `window.rs` zentralisieren statt lokal nachbauen | 80 | korrigiert
93 | duplication | 113 | Win32-Lesehelfer (`window_rect`, `ex_style`, `IsWindowVisible`) im Selbsttest nachgebaut statt `window.rs`-API zu nutzen | 85 | korrigiert
94 | duplication | 397–409, 458, 471, 649–652, 657, 676–67… | Ex-Style-Prädikate vierfach von Hand ausbitseln — ein hartcodiertes Vier-Bit-Prädikat zweimal | 85 | korrigiert
95 | duplication | 27–35 | Doppelte Hülle in selftest.rs: zwei identische `pub fn run`, zwei Options-Builder, zwei Print-/Exit-Wege | 85 | bestätigt
96 | duplication | 27–36, 129–132, 384, 1040–1042 | Doppelte Title-Auflösung und doppelte cfg-Wrapper in selftest.rs | 90 | korrigiert
97 | duplication | 28–36 | `cfg`-Zwillinge `imp::run` duplizieren Optionsbau und Report-Druck | 78 | korrigiert
98 | duplication | 28–38, 56–63, 85–88, 57, 130, 132, 918–… | Identische cfg-`run`-Shims, dreifach literalierter Fenstertitel und identischer Report-Print über die cfg-Module hinweg | 80 | korrigiert
99 | duplication | 649–652 | Identisches 4-Bit-Hardening-Prädikat zweimal im File (`window_hardened` = `loadscreen_click_through`) | 90 | korrigiert
100 | duplication | 603–612 | Win32-Lesehelfer für Rect und ExStyle an drei Stellen, zwei Crates | 60 | korrigiert
101 | duplication | 393 | Identisches `lock().expect("… mutex poisoned")`-Boilerplate statt zentralem Lock-Helfer | 75 | korrigiert
102 | duplication | 637–642 | Duplizierte `show_rect`-Literaldefinitionen in `step_window_show` und `step_window_interactive` | 80 | neu
103 | duplication | 1040–1042 | `find_by_title` dupliziert `window::hwnd_by_title` | 90 | bestätigt
104 | duplication | 637–642 | Zwei identische Testrechtecke in Show- und Interactive-Phase | 85 | korrigiert
105 | duplication | 27–35 | Zwei cfg-Wrapper für run mit identischem Rumpf | 90 | korrigiert
106 | duplication | 130–132 | Sichtbarkeits- und Titel-Lookup doppelt zu `window::is_visible` / `window::hwnd_by_title` | 95 | korrigiert
107 | duplication | 384 | Zweiter Fenster-Lookup per Titel neben `window::hwnd_by_title` | 85 | bestätigt
108 | duplication | 649–652 | Identische ExStyle-Bitmasken-Konjuktionen zweimal in der Datei (neu) | 70 | neu
109 | duplication | 129–130 | Eigene find_by_title dupliziert window::hwnd_by_title | 80 | korrigiert
110 | duplication | 603–613 | `Self::window_rect` (Tupel) dupliziert die RECT→`WindowRect`-Abbildung in `window.rs` | 72 | korrigiert
111 | duplication | 130 | Fensterlookup doppelt implementiert (`find_by_title` vs. `window::hwnd_by_title`) | 85 | korrigiert
112 | duplication | 637–641 | Identisches `show_rect`-Literal zweimal statt benannter Konstante | 85 | korrigiert
113 | duplication | 637–642 | Doppelt geschriebenes Testrect `show_rect` (120,120,280,180) | 90 | korrigiert
114 | duplication | 649–652 | Dieselbe Vier-Bit-Prüfung zweimal im Selbsttest | 85 | korrigiert
115 | duplication | 637–642 | Gleiches Testrechteck-Literal zweimal | 90 | korrigiert
116 | duplication | 28 | Die beiden `pub fn run`-Wrapper sind identisch und könnten einer sein | 95 | neu
117 | duplication | 603–612 | Rechteck-Vergleich mehrfach ausgeschrieben; `loadscreen_at` ist nur der halbe Helfer | 40 | korrigiert
118 | duplication | 113 | Sichtbarkeitsabfrage parallel zu `window::is_visible` | 55 | korrigiert
119 | duplication | 631 | Achtmal rohes `IsWindowVisible` statt vorhandenem `window::is_visible` | 80 | korrigiert
120 | duplication | 395 | Wiederholtes `checks.lock().expect("checks mutex poisoned")` (neu) | 75 | neu
121 | quality | 169–251 | Die `Checks`-Struktur wird dreifach gepflegt – Einsparung deutlich kleiner als angegeben | 25 | korrigiert
122 | quality | 393, 461, 474, 486, 494, 532, 556, 701,… | `lock().expect("… mutex poisoned")`-Boilerplate an 15 Stellen | 80 | korrigiert
123 | quality | 28–38 | Doppelte `pub fn run`-Wrapper hinter zwei gleichnamigen `imp`-Modulen | 95 | bestätigt
124 | quality | 393 | Mutex-Zugriff mit identischem `expect` mehrfach ausgeschrieben | 35 | korrigiert
125 | test-redundancy | 394–409 | `styles.toolwindow`/`styles.noactivate` und `focus_attempted` prüfen den Selbsttest selbst, nicht die Produktion | 55 | neu
126 | unused-export | 741–770 | apply_pending_window wird nur vom Selbsttest genutzt, die Produktion nutzt apply_live_window | 85 | korrigiert

### `crates/companion-overlay/src/speech.rs` (22)

127 | architecture | 255–256 | Rate, Pitch und Volumen sind in der Produktion immer konstant | 35 | korrigiert
128 | architecture | 18–24, 66–73 | `Utterance` (core), `playback::Job` und `Speaker::say`-Signatur wiederholen dieselbe Text/Sprache/Lautstärke-Tripelstruktur | 50 | korrigiert
129 | architecture | 18 | Öffentliche `speech`-API enger fassen (nur Test-/Produktbedarf exportieren) | 80 | korrigiert
130 | dead-code | 339–343 | `Voice.token` wird im Produkt nie gelesen — Feld entfernen, Index direkt nutzen | 88 | korrigiert
131 | dead-code | 339–343 | Feld `Voice.token` wird nie gelesen | 90 | korrigiert
132 | dead-code | 336–342 | Feld `Voice.token` wird nie gelesen | 90 | korrigiert
133 | dead-code | 339–343 | Feld `Voice.token` wird nur gesetzt und in Tests verglichen | 85 | korrigiert
134 | docs | 1–11 | Kommentare verweisen auf gelöschte ui/-Dateien, den WebView und beschreiben `Silent` falsch | 70 | korrigiert
135 | duplication | 656–793 | Engine und Probe duplizieren den Stimmenaufbau, `prepare` hat 9 Parameter | 50 | korrigiert
136 | duplication | 656–668, 926–933 | `Engine` und `Probe` sind parallele Structs mit gleicher Voice-/Token-Liste | 60 | korrigiert
137 | duplication | 656–667 | `Engine` und `Probe` duplizieren den Stimmen-Zustand; `prepare()` hat neun Parameter | 45 | korrigiert
138 | duplication | 656–668, 926–934, 681–698, 937–956 | Live-`Engine` und Selftest-`Probe` duplizieren Stimmen-Listing und Struct-Aufbau | 65 | korrigiert
139 | duplication | 656–667 | `Engine`/`Probe`-Listenbefüllung dupliziert — eine gemeinsame Hilfsfunktion | 60 | korrigiert
140 | duplication | 889–910 | `locale_of` und `user_ui_language` rufen `LCIDToLocaleName` doppelt auf | 85 | bestätigt
141 | duplication | 889–910 | `locale_of` und `user_ui_language` duplizieren Puffer + `LCIDToLocaleName`-Aufruf | 85 | neu
142 | duplication | 889–894, 899–910 | `locale_of` und `user_ui_language` duplizieren Puffer + `LCIDToLocaleName` + `locale_name` | 90 | korrigiert
143 | duplication | 72–76 | `playback::Job` dupliziert `Utterance` aus companion-core als zweiten Carrier-Typ | 55 | korrigiert
144 | duplication | 889–894 | LCIDToLocaleName-Aufruf mit Puffer ist zweimal ausgeschrieben | 60 | bestätigt
145 | duplication | 889–911 | LCIDToLocaleName-Aufrufmuster ist zweifach ausgeschrieben | 45 | korrigiert
146 | duplication | 682–690 | Stimmenladen in `Engine::new` und im Selbsttest ist doppelt implementiert | 50 | korrigiert
147 | duplication | 888–894 | LCID→Locale-Auflösung zweimal in `mod win` implementiert | 40 | neu
148 | quality | 682–688 | Fehler beim Lesen der Stimmenliste wird ohne Ausgabe verworfen | 80 | bestätigt
