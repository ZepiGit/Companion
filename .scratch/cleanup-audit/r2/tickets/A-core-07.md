# Ticket A-core-07

## Owned paths
- `crates/companion-core/src/overlay/jungler.rs`
- `crates/companion-core/src/overlay/jungler_page.rs`
- `crates/companion-core/src/overlay/loadscreen.rs`
- `crates/companion-core/src/overlay/minimap_layer.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-07.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-07.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (172 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/overlay/jungler.rs` (46)

1 | architecture | 349–441 | Golden-Dispatcher und drei nur darüber erreichbare Helfer stehen im Produktionscode — ihre Logik existiert produktiv bereits in `jungler_page.rs` | 70 | korrigiert
2 | architecture | 726–790 | Dispatch-Golden-Harness liegt im Produktionsmodul | 50 | korrigiert
3 | architecture | 727–790 | Golden-Dispatcher liegt im Produktionsmodul | 70 | korrigiert
4 | architecture | 707–724 | Oracle-Dispatcher und fade_plan sind Testcode in der Produktbibliothek | 60 | korrigiert
5 | architecture | 501–529 | blob_specs gibt JSON zurück, das die Seite wieder in Structs zerlegt | 45 | korrigiert
6 | dead-code | 69 | `DEFAULT_CONFIG` ist größtenteils ungenutzt und widerspricht dem tatsächlichen Default | 90 | bestätigt
7 | docs | 1 | Doku verweist auf gelöschtes ui/jungle-tracker.js (D-71) | 90 | bestätigt
8 | duplication | 349–441 | describe_jungler nur für Golden-Dispatch, Produktion nutzt jungler_page::describe | 80 | korrigiert
9 | duplication | 349–440 | `describe_jungler` ist eine zweite, nur über Goldens genutzte Implementierung von `jungler_page::describe` | 70 | korrigiert
10 | duplication | 349–440 | describe_jungler ist ein Oracle-Duplikat zu jungler_page::describe | 55 | korrigiert
11 | duplication | 349–440 | `describe_jungler` dupliziert `jungler_page::describe` (Status→Chip/Detail) | 70 | korrigiert
12 | duplication | 701–724 | fade_plan und center_alpha sind reine Golden-Ports; Fade- und Stale-Konstanten in jungler_page doppelt | 85 | korrigiert
13 | duplication | 349–440 | `describe_jungler` ist eine zweite, nur über Goldens erreichte Implementierung von `jungler_page::describe` | 65 | korrigiert
14 | duplication | 85–88 | `js_round` existiert in neun Varianten in drei Semantik-Gruppen; die `jungler.rs`-Variante weicht bei negativen Halbwahrheiten ab | 75 | korrigiert
15 | duplication | 33–35 | Fade-Algorithmus und HEAT-Konstanten doppelt in `jungler.rs` und `jungler_page::Fade` | 85 | korrigiert
16 | duplication | 707–725 | `fade_plan` rechnet den Fade-Takt ein zweites Mal neben — statt mit — `Fade::frame` | 80 | korrigiert
17 | duplication | 71–92 | Generische JSON-Helfer (`finite`/`num`/`obj`/`js_round`) lokal nachgebaut – wortgleich zu `jungle_route.rs`, `js_round` semantisch divergent zu Nachbarmodulen | 85 | korrigiert
18 | duplication | 71–79 | finite/num-JSON-Helfer in jungler.rs baugleich zu jungle_route.rs und rec_model/js.rs | 80 | neu
19 | duplication | 707–724 | `fade_plan` dupliziert den Fade-Zeitplan von `Fade::frame` in `jungler_page` | 70 | korrigiert
20 | duplication | 71–79 | `finite` und `num` sind byte-gleich zu Kopien in `rec_model::js` und `jungle_route` | 90 | bestätigt
21 | duplication | 71–79 | JS-Werthelfer `finite`/`num` sind kopierte Einzeiler (hier: `finite`, `num` byte-identisch zu Nachbarmodulen) | 85 | korrigiert
22 | duplication | 32–35 | Heat-, Frame- und Strip-Lebensdauern in mehreren Dateien doppelt definiert | 85 | korrigiert
23 | duplication | 33–36 | Konstanten doppelt gepflegt — gleiche HEAT-/STRIP-Werte in `jungler.rs` und `jungler_page.rs`, dazu totes `DEFAULT_CONFIG`-Tupel | 90 | bestätigt
24 | duplication | 66–69 | Config-Grenzen (10–300 s) zweifach kodiert; Backend validiert dieselbe Regel wie Core-`build_config` | 80 | korrigiert
25 | duplication | 13–22 | LIVE_STATUSES-Liste in zwei Core-Modulen doppelt definiert | 85 | neu
26 | duplication | 27 | Zeit-/Schwellen-Konstanten sind mehrfach definiert (`GAME_STALE_MS`, `FRAME_TTL`, `STRIP_EXPIRE`, `MIA_DANGER_SECONDS`) | 70 | neu
27 | duplication | 442–445 | `clock_text` doppelt — `jungler.rs:442` vs. `timers.rs:22` | 85 | korrigiert
28 | duplication | 442–445 | Mehrere mm:ss-Formatierer im Core, mit anderer Rundung | 70 | korrigiert
29 | duplication | 442–445 | `clock_text` existiert doppelt mit abweichendem Rundungsverhalten zu `timers::clock_text` | 80 | korrigiert
30 | duplication | 442–445 | clock_text in jungler.rs wiederholt format::fmt_time (für negative Eingaben semantikverschieden) | 70 | korrigiert
31 | duplication | 33–34 | HEAT-Lebensdauern (3500 ms / 15000 ms / 180000 ms) doppelt definiert in `jungler.rs` und `jungler_page.rs` | 70 | neu
32 | duplication | 520–521 | Alpha-Formel in blob_specs dupliziert center_alpha | 90 | bestätigt
33 | duplication | 491–497 | `center_alpha` wiederholt die normalisierte Alpha-Formel aus `blob_specs` | 85 | korrigiert
34 | duplication | 521–525 | `center_alpha` dupliziert die Alpha-Formel aus `blob_specs` statt sie aufzurufen | 95 | bestätigt
35 | duplication | 27 | `MIA_DANGER_SECONDS` (45 s) doppelt — Core-`derive_jungler_status` und App-`danger_class` | 90 | neu
36 | duplication | 532–540 | `center_alpha` ist nur Testcode, die Formel steht dupliziert in `blob_specs` | 85 | korrigiert
37 | duplication | 27 | Schwelle 45 s für die Gefahrenanzeige doppelt definiert | 85 | bestätigt
38 | quality | 69 | Kleinkram in jungler.rs – DEFAULT_CONFIG-Tupel, js_round mit falscher Doku, redundante location-Prüfung | 90 | bestätigt
39 | quality | 69 | Tupel-Konstante DEFAULT_CONFIG ist unklar und teils ungenutzt | 90 | bestätigt
40 | quality | 442–445 | Zwei `clock_text` mit gegensätzlicher Semantik im selben `overlay`-Modulbaum | 95 | bestätigt
41 | unused-export | 51 | Nur intern genutzte Konstanten mit überbreiter Sichtbarkeit bzw. toten Tupel-Feldern | 90 | neu
42 | unused-export | 51 | Mehrere `pub`-Items sind nur crate-intern oder nur im eigenen Modul nötig — API-Fläche ohne Konsument | 90 | korrigiert
43 | unused-export | 51 | Überbreite pub-Sichtbarkeit für nur dateiintern genutzte Items (Sammelpunkt) | 75 | neu
44 | unused-export | 349 | `pub`-Oberfläche nur für Golden-Dispatch bzw. crate-intern – Helfer ohne Produktaufrufer außerhalb der Datei | 85 | korrigiert
45 | unused-export | 51 | `pub`-Oberfläche von `jungler.rs` ist breiter als nötig — mehrere Exporte haben keinen Prod-Konsumenten außerhalb der Datei bzw. des Golden-Dispatchers | 85 | korrigiert
46 | unused-export | 51 | pub-Items nur innerhalb der Datei genutzt | 85 | korrigiert

### `crates/companion-core/src/overlay/jungler_page.rs` (47)

47 | architecture | 1508–1532, 941–948 | Canvas-Recording (`record`/`take_draws`) nur für Tests — inklusive unbedingtem `blobs.clone()` in jedem `draw` | 65 | korrigiert
48 | architecture | 762–774, 1318–1326 | `heatmap_plan` wird pro Render zweimal mit fast gleichen Eingaben berechnet (Karte + Layer) | 55 | korrigiert
49 | architecture | 1126–1135 | Feld `Hydration.connecting` ist abgeleitet und redundant | 70 | bestätigt
50 | dead-code | 262–268 | Feld `Canvas.dpr` wird nie gelesen | 90 | bestätigt
51 | docs | 2–12 | Modul-Doku verweist auf gelöschte JS-Quellen und einen gelöschten Oracle | 90 | bestätigt
52 | duplication | 656–728 | `describe` und `describe_jungler` implementieren dieselbe Kartenlogik zweimal | 85 | korrigiert
53 | duplication | 656–717 | `describe` (jungler_page) und `describe_jungler` (jungler.rs) implementieren denselben JS-Status-Text zweimal | 70 | neu
54 | duplication | 610–641 | Textersetzung `fill`/`tr` ist doppelt implementiert | 80 | bestätigt
55 | duplication | 656 | `describe()` dupliziert `describe_jungler()` aus `jungler.rs` Zeile für Zeile | 85 | bestätigt
56 | duplication | 343–369 | Dreimal derselbe kubische Bézier-Solver (Bisektion) in drei Dateien | 90 | korrigiert
57 | duplication | 610–646 | Lokale Text-Helfer `fill`/`tr`/`whole` duplizieren `overlay_cards::jungle::format` bzw. `format::js_number_string` | 90 | korrigiert
58 | duplication | 608–642 | Template-Helfer `fill`/`tr` doppelt in core (overlay_cards/jungle.rs) | 80 | bestätigt
59 | duplication | 610–641 | JS-`format()`/`tr()`-Helfer doppelt implementiert (`fill` hier vs. `format` in `overlay_cards/jungle.rs`) | 85 | korrigiert
60 | duplication | 425–602 | `Tracker`/`Controller`-Kern (accept, Spieluhr, `is_game_live`) in `jungler_page` und `overlay_cards::jungle` doppelt | 70 | neu
61 | duplication | 341–365 | Easing-Solver dreifach implementiert (core + companion-overlay) | 75 | korrigiert
62 | duplication | 610–641 | `fill()`/`tr()` duplizieren `format()`/`tr()` in `overlay_cards/jungle.rs` | 90 | bestätigt
63 | duplication | 608–641 | Platzhalter-Ersetzung `{name}` und tr-Wrapper doppelt (fill vs. format) | 85 | bestätigt
64 | duplication | 341–365 | Drei Bisektions-Löser für cubic-bezier | 55 | korrigiert
65 | duplication | 272 | is_game_live, LIVE_STATUSES, GAME_STALE_MS und track_clock doppelt zu overlay_cards/jungle.rs | 80 | korrigiert
66 | duplication | 272 | Spielanwesenheits-Regel `is_game_live` dreimal implementiert (inkl. Konstanten in overlay/jungler.rs) | 60 | korrigiert
67 | duplication | 343–365 | Generischer Cubic-Bezier-Solver ist dreimal implementiert, eine Kopie davon hier | 80 | neu
68 | duplication | 343–365 | Cubic-Bezier-Solver dreifach implementiert (60/60/24 Bisektions-Schritte) | 85 | korrigiert
69 | duplication | 272–291 | Heat-/Fade-Konstanten und das Fade-Schedule (`fade_plan`) zweimal implementiert | 85 | korrigiert
70 | duplication | 272 | Controller-Konstanten und `is_game_live`-Logik sind in drei Modulen wortgleich dupliziert | 85 | neu
71 | duplication | 455–603 | `is_game_live`-Entscheidung und Revisionsregel doppelt in zwei Jungle-Controllern | 65 | korrigiert
72 | duplication | 28–31 | Identischer `Clocks`-Typ in `jungler_page` und `jungle_route` (inkl. identischer Konstruktoren im Store) | 95 | bestätigt
73 | duplication | 272–291 | Heat-/Strip-Konstanten mehrfach definiert — Drift-Gefahr bei Orakel-Änderungen | 90 | korrigiert
74 | duplication | 590–602 | `is_game_live`-Logik doppelt implementiert (Tracker hier vs. Controller in `overlay_cards/jungle.rs`) | 75 | neu
75 | duplication | 518–589 | Receipt-Schlüssel, Zeitstempel und „too old“ werden dreimal von Hand gebaut | 95 | bestätigt
76 | duplication | 1015–1039 | `Fade::frame` implementiert den Fade-Zeitplan ein zweites Mal neben `fade_plan` | 70 | korrigiert
77 | duplication | 1015–1038 | Fade-Schedule (phase-locked Draw-Entscheidung) ist in Fade::frame und fade_plan doppelt implementiert | 75 | neu
78 | duplication | 763–775 | Der `heatmap_plan`-Kontext wird zweimal als JSON-Literal gebaut | 85 | bestätigt
79 | duplication | 523–526 | Sighting-Schlüssel und Veraltet-Prüfung je zweimal innerhalb von jungler_page.rs | 85 | bestätigt
80 | duplication | 27–31 | Zwei identische Clocks-Structs in core | 85 | bestätigt
81 | duplication | 28 | `Clocks` ist in `jungler_page.rs` und `jungle_route.rs` wortgleich definiert | 95 | bestätigt
82 | duplication | 272–276 | HEAT-Konstanten (Stale/Fade/DrawHz/TTL) stehen als Literale in beiden Jungler-Dateien | 90 | bestätigt
83 | duplication | 272 | Die fünf Heat-/Strip-Konstanten sind Kopien der privaten Konstanten in jungler.rs | 90 | korrigiert
84 | duplication | 272–291 | Doppelte Konstanten der Lebensdauern zwischen jungler_page.rs und dem Pure-Modul jungler.rs | 80 | korrigiert
85 | duplication | 523–526 | Receipt-Schlüssel für Sichtungen an zwei Stellen gebaut | 80 | bestätigt
86 | duplication | 1015–1038 | Dieselbe Fade-Schedule-Regel in fade_plan (jungler.rs) und Fade::frame (jungler_page.rs) | 70 | korrigiert
87 | duplication | 644–646 | `whole()` ist eine identische Kopie von `js_number_string` | 75 | korrigiert
88 | quality | 643–646 | whole ist js_number_string unter irreführendem Namen (Namensvetter rundet) | 70 | korrigiert
89 | quality | 941–947 | Kopie der Blob-Liste bei jedem Fade-Zeichnen, auch ohne Testprotokoll | 85 | bestätigt
90 | quality | 886–887 | Test-Aufzeichnung der Canvas-Befehle liegt im Produktionstyp und klont unbedingt | 55 | korrigiert
91 | unused-export | 1313 | `pub fn render_heat` ohne externen Aufrufer | 85 | korrigiert
92 | unused-export | 1313 | Test-only pub-Accessoren, store-Wrapper ohne Produktaufrufer und pub render_heat | 70 | korrigiert
93 | unused-export | 1313 | `render_heat` ist pub, wird aber nur intern genutzt | 80 | bestätigt

### `crates/companion-core/src/overlay/loadscreen.rs` (36)

94 | architecture | 140–169 | Parallele Player-Typen in core und ipc sind Abhängigkeits-bedingt (Beobachtung) | 95 | korrigiert
95 | dead-code | 538–547 | Test-only öffentliche Accessoren in `loadscreen.rs` — jetzt inkl. `revision()` | 70 | korrigiert
96 | dead-code | 538–546 | `Controller::generation()` und `Controller::revision()` werden nur von Tests gelesen | 40 | korrigiert
97 | docs | 1–3 | Doc-Kommentare verweisen auf gelöschte `ui/`-Dateien | 95 | korrigiert
98 | duplication | 221–251 | Die Live-Ansicht in companion-app berechnet Form, Gewinnrate und KDA-Verhältnis erneut – mit abweichenden Regeln | 60 | korrigiert
99 | duplication | 177–255 | Feld-Formatierung (Form, Champion-Winrate, KDA, Ergebnisliste) ist in Core und App parallel implementiert – mit kleinen, möglicherweise unbeabsichtigten Abweichungen | 75 | korrigiert
100 | duplication | 64–66 | `js_round` siebenmal in companion-core kopiert — drei verschiedene Rundungssemantiken | 95 | korrigiert
101 | duplication | 63–66 | `js_round` ist neunfach definiert (plus eine Inline-Stelle), mit drei Rundungsvarianten | 75 | korrigiert
102 | duplication | 63–66 | `js_round` ist in neun Dateien kopiert, in vier Semantiken | 80 | korrigiert
103 | duplication | 48–79 | JS-Zahlenhelfer in loadscreen.rs sind lokale Kopien bereits vorhandener bzw. mehrfach replizierter Helfer | 88 | korrigiert
104 | duplication | 555–613 | Die Revisions-/Generations-Regel ist zweimal implementiert (Core-Controller auf rohem JSON, App-LoadingGate auf typisiertem Snapshot) | 80 | korrigiert
105 | duplication | 555–622 | Die Revisionsregel (Generation/Revision/Ende) ist in companion-app als `LoadingGate` zweitimplementiert | 55 | neu
106 | duplication | 68–78 | `to_fixed_1` dupliziert `format::js_fixed` mit gleicher Tie-Regel | 80 | korrigiert
107 | duplication | 47–61 | `safe_integer`/`is_integer`/`finite` duplizieren Overlay-Helfer in `overlay/mod.rs` | 85 | korrigiert
108 | duplication | 47–56 | `safe_integer` und `is_integer` duplizieren `js_safe_integer`/`js_integer` (inkl. dritter Kopie in `items.rs`) | 80 | korrigiert
109 | duplication | 68–78 | `to_fixed_1` dupliziert `crate::format::js_fixed(_, 1)` (von Lauf 1 übersehen) | 80 | neu
110 | duplication | 72–79 | `to_fixed_1` ist eine Teilkopie von `format::js_fixed(value, 1)` | 90 | bestätigt
111 | duplication | 655–659 | `render()` rechnet die Geometrie-Diagnose ein zweites Mal, die `layout()` schon verworfen hat | 85 | korrigiert
112 | duplication | 342–344 | Calibration-Grenzen (25–200 / −50–50) hartcodiert statt aus den `Range`-Konstanten | 80 | korrigiert
113 | duplication | 47–61 | JS-Zahlenhelfer (`safe_integer`, `is_integer`, `finite`) sind kopiert; die MAX_SAFE-Schranke steht ~16-mal als Literal | 70 | korrigiert
114 | duplication | 81–90 | `role_letter` pflegt eine zweite Rollen-Alias-Tabelle neben `canonical_role`/`normalize_role` | 75 | bestätigt
115 | duplication | 331–345 | `js_number` in overlay_cards/loadscreen dupliziert `format::js_number_string` bis auf den −0-Fall | 50 | neu
116 | duplication | 655–660 | Geometrie-Prädikat in `layout()` und `render()` doppelt | 85 | bestätigt
117 | duplication | 656–659 | Geometrie-Prädikat zweimal in derselben Datei (`layout()` vs. Diagnose in `render()`) | 90 | bestätigt
118 | duplication | 58–61 | `finite`-Helfer in `loadscreen.rs` ist eine von sechs leicht abweichenden Kopien in companion-core | 75 | neu
119 | duplication | 47–66 | JS-Zahlenhelfer lokal dupliziert — aber die Varianten sind NICHT baugleich | 65 | korrigiert
120 | duplication | 47–51 | `safe_integer` dupliziert `js_safe_integer` aus dem Overlay-Modul | 75 | neu
121 | duplication | 340–345 | Kalibrationsgrenzen stehen zweimal in companion-core | 45 | bestätigt
122 | duplication | 39 | Die Liste der unterstützten Loading-Modi ist als Literal in Core und Backend dupliziert | 95 | neu
123 | duplication | 342–344 | Wertebereiche für Kalibrierung zweimal als Literale bzw. Konstanten | 75 | korrigiert
124 | quality | 460–466 | Layout-Struktur unnötig umständlich (team_order, ungenutztes &self, doppelte Own-Suche) | 75 | korrigiert
125 | quality | 655–660 | Die Geometrieprüfung ist innerhalb der Datei zweimal formuliert | 85 | korrigiert
126 | quality | 297–325 | Zweiter Lesepfad für `loadingCalibration_v1` mit abweichender Validierung | 40 | korrigiert
127 | unused-export | 384–404 | `FieldKind::title_key()` und `FieldKind::class()` sind reine Test-Oberflächen | 85 | korrigiert
128 | unused-export | 539–548 | `generation()`/`revision()` sind nur Test-Getter ohne Produktaufrufer | 90 | korrigiert
129 | unused-export | 122–169 | `RecentResult`, `ChampKda`, `Player` sind `pub`, obwohl nur die Datei selbst sie liest | 95 | korrigiert

### `crates/companion-core/src/overlay/minimap_layer.rs` (43)

130 | architecture | 135–145, 199–222, 245–272 | Doppelte Anchor-Lesart in `Calibrations` (`anchors_of` vs. `calibration_of`) | 60 | korrigiert
131 | architecture | 278–285, 412–415 | `MinimapFrame`-Wrapper (Namenskollision mit Backend-Typ) und `resolve`/`layout_key`-Weiterreicher | 55 | korrigiert
132 | architecture | 637–646 | Wire-Schema der Minimap-Marker in Core, Backend und nativem Overlay handgeschrieben | 35 | korrigiert
133 | dead-code | 397–407 | Drei Felder ohne Leser: `Marker.expires_at_game_time`, `MarkerBadge.kind`, `MarkerBadge.title` | 60 | neu
134 | dead-code | 473–476 | Tote Accessoren `MinimapController::live()` und `manual()`, zwei unnötig pub Items | 90 | bestätigt
135 | dead-code | 473–476 | Zwei tote Controller-Accessoren `live()` und `manual()` | 95 | bestätigt
136 | dead-code | 407 | Feld `Marker::expires_at_game_time` wird gesetzt, aber nie gelesen | 60 | neu
137 | dead-code | 289 | Nicht genutzte `PartialEq`/`Eq`-Derives auf zwölf Typen der Datei | 65 | neu
138 | docs | 2 | Veraltete Verweise auf gelöschte JS-Dateien in Modul- und Funktionskommentaren | 90 | bestätigt
139 | duplication | 32 | Wire-Typ des Minimap-Frames ist in Core und Backend parallel modelliert; `companion-ipc` bleibt untypisiert | 75 | bestätigt
140 | duplication | 37–40 | `number()`-Extraktion existiert in mindestens sieben Varianten in der Crate (davon mehrere mit abweichender Finite-Semantik) | 75 | korrigiert
141 | duplication | 38–92 | Lokale JSON-Helfer (`number`, `rect_of`, `unit_point`, `valid_unit`) duplizieren die Helfer in `overlay/mod.rs` | 85 | korrigiert
142 | duplication | 45–68 | Drei inkompatible `js_number`-Implementierungen für „wie JSON.stringify“ in companion-core | 75 | korrigiert
143 | duplication | 45–52 | JSON-Ganzzahl-Schreibregel in vier Serializern kopiert | 65 | korrigiert
144 | duplication | 340–360 | `Origin` ist zweimal im Core definiert (minimap_layer und augments) | 85 | bestätigt
145 | duplication | 42–53 | `js_number` (f64 → Value) ist eine von mindestens sechs JS-Zahlenformatierungen in der Crate | 82 | korrigiert
146 | duplication | 343–360 | Zweiter identischer `Origin`-Typ in `overlay/augments.rs` | 90 | bestätigt
147 | duplication | 81–85 | Anchor-Parsing an zwei Stellen dupliziert — gemeinsamer Parser verhaltensgleich | 65 | korrigiert
148 | duplication | 836–891 | Skelett von `inhibitor_layer` und `heal_layer` doppelt | 55 | neu
149 | duplication | 82–92 | Lokales `unit_point`/`valid_unit` duplizieren `overlay::unit_point` | 75 | neu
150 | duplication | 208–221 | Anker-Extraktion aus gespeicherten Einträgen zweimal implementiert (`anchors_of` vs. `calibration_of`) | 70 | bestätigt
151 | duplication | 82–92 | Anker-Einheitsprüfung fünffach statt vierfach kopiert | 85 | korrigiert
152 | duplication | 860–868 | `heal_context_allowed` ist die Map12-Hälfte von `timeline::context_allowed`, ein zweites Mal geschrieben | 90 | bestätigt
153 | duplication | 224–241 | 20-Einträge-Eviction dupliziert zwischen `Calibrations::saved_with` und `merge_calibration` — mit beabsichtigten semantischen Differenzen | 55 | bestätigt
154 | duplication | 81–93 | Prüfung „Ankerpunkt in 0..=1“ in vier Varianten | 85 | korrigiert
155 | duplication | 42–52 | JSON-Zahl-Schreibung „ganzzahlig als Integer“ dreifach implementiert | 70 | korrigiert
156 | duplication | 82–92 | Lokales `unit_point`/`valid_unit` dupliziert `overlay::unit_point`, `valid_reference`-Filter und `minimap_tool::unit` | 90 | korrigiert
157 | duplication | 859–868 | `heal_context_allowed` dupliziert den Map-12-Zweig von `timeline::context_allowed` | 80 | korrigiert
158 | duplication | 835–857 | `inhibitor_layer` und `heal_layer` teilen identisches Gerüst | 55 | korrigiert
159 | duplication | 860–868 | `heal_context_allowed` dupliziert den Map12-Zweig von `timeline::context_allowed` | 95 | bestätigt
160 | duplication | 859–868 | `heal_context_allowed` ist der Map-12-Zweig von `timeline::context_allowed` | 90 | korrigiert
161 | duplication | 455–462 | `observe()` berechnet den Uhr-Rücklauf neu | 85 | korrigiert
162 | duplication | 440–447 | `observe()`-Sessionvalidierung dupliziert den Kern von `timeline::evidence_allowed` | 82 | bestätigt
163 | duplication | 859–868 | `heal_context_allowed` wiederholt den Bridge-Zweig von `timeline::context_allowed` | 80 | korrigiert
164 | duplication | 437–447 | Live-Identitätsprüfung in `observe()` ist der Anfang von `timeline::evidence_allowed` | 60 | korrigiert
165 | quality | 373–394 | `FrameGates::of` hardcodiert `visible: true`, einziger Aufrufer überschreibt es sofort | 80 | bestätigt
166 | test-obsolete | 145–153 | `impl PartialEq for Calibrations` und sein Test ohne Produktionsnutzer | 80 | korrigiert
167 | unused-export | 32, 98, 364, 474, 483 | `pub`-Accessoren und -Konstanten ohne Produktaufrufer (`live()`, `manual()`, `ManualTimer`, `geometry_live`, `MARKER_CAP`) | 85 | korrigiert
168 | unused-export | 98 | Überbreite `pub`-Oberfläche — `geometry_live`, `MinimapController::live()`/`manual()`, `Reference::anchor` ohne externe/genutzte Aufrufer | 90 | korrigiert
169 | unused-export | 474–485 | `MinimapController::live()` und `manual()` ohne auffindbaren Aufrufer (unsicher) | 70 | korrigiert
170 | unused-export | 98 | Controller-Accessoren `live`/`manual` ohne Aufrufer, `geometry_live` nur intern | 90 | korrigiert
171 | unused-export | 407 | `Marker.expires_at_game_time` wird nur geschrieben, nirgends gelesen | 78 | neu
172 | unused-export | 45 | Zehn `pub`-Items unnötig über `companion-core`-Grenze hinaus sichtbar | 80 | korrigiert
