# Ticket B-ov-03

## Owned paths
- `crates/companion-overlay/src/panels/jungle_route.rs`
- `crates/companion-overlay/src/panels/jungler.rs`
- `crates/companion-overlay/src/panels/loadscreen.rs`
- `crates/companion-overlay/src/panels/minimap_layer.rs`
- `crates/companion-overlay/src/panels/minimap_tool.rs`
- `crates/companion-overlay/src/panels/mod.rs`
- `crates/companion-overlay/src/panels/next_buy.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-ov-03.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-ov-03.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (156 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-overlay/src/panels/jungle_route.rs` (28)

1 | architecture | 106–256 | `plate_size` und `paint` berechnen denselben Plan zweimal pro Frame | 60 | korrigiert
2 | docs | 3–4 | Stale Verweise auf das gelöschte `ui/`-Verzeichnis im Modul-Kopf | 95 | bestätigt
3 | duplication | 83–104 | Identische Layout-Hilfsfunktion in zwei Panels (plus Heatmap-Variante) | 85 | bestätigt
4 | duplication | 83–105 | Identischer `lay_out`-Texthelfer in `jungle_route.rs` und `jungler.rs` (jscpd-Klon), Variante auch in `heatmap.rs` | 85 | korrigiert
5 | duplication | 81–104 | Textlayout-Helfer (`lay_out`/`text`) dreifach dupliziert | 88 | korrigiert
6 | duplication | 83–106, 355–373 | Identische Text-Layout- und A11y-Helfer in `jungle_route` und `jungler` | 90 | korrigiert
7 | duplication | 81–104 | `lay_out` ist byte-identisch in `jungler.rs` dupliziert (jscpd-Klonpaar), dazu das Platten-Maßpaar | 98 | korrigiert
8 | duplication | 81–104 | `lay_out` in jungle_route.rs ist wörtlich identisch mit jungler.rs | 90 | korrigiert
9 | duplication | 81–103 | Layout-Helfer `lay_out` exakt identisch in jungler.rs dupliziert | 90 | korrigiert
10 | duplication | 81–100 | `lay_out` wortgleich in `jungle_route.rs` und `jungler.rs` dupliziert | 95 | bestätigt
11 | duplication | 83–104, 355–372 | `lay_out`/`text_at`-Helfer in `jungle_route.rs` und `jungler.rs` fast identisch dupliziert (jscpd-Paar) | 80 | korrigiert
12 | duplication | 79–102 | `lay_out` in `jungle_route.rs` und `jungler.rs` wortgleich dupliziert | 95 | korrigiert
13 | duplication | 355–373 | `text_at` (jungle_route) und `place` (timers) — fast identische Accessible-Text-Helfer | 65 | neu
14 | duplication | 355–373 | `text_at` (Galley + Accessible-Name) zweifach implementiert | 80 | korrigiert
15 | duplication | 24–27 | Platten-Konstanten MIN_WIDTH/MAX_WIDTH/PADDING identisch zu jungler.rs kopiert | 55 | neu
16 | duplication | 24–27 | Identische Platten-Konstanten `MIN_WIDTH`/`MAX_WIDTH`/`PADDING` in beiden Panels (in der Route zudem unnötig `pub`) | 90 | korrigiert
17 | duplication | 452–460 | `capsule` berechnet die beiden Halbkreis-Kappen mit wortgleicher Schleife zweimal | 85 | neu
18 | quality | 254–255, 205–220, 261–268 | Jungle-Route-Layout wird pro Frame doppelt (measure + paint) und in `plan()` zweifach aufgebaut | 85 | bestätigt
19 | quality | 108–109 | Font-Familien werden in `jungle_route::plan()` pro `lay_out` neu aufgelöst | 65 | neu
20 | quality | 106–249 | `plan()` der Jungle-Route layoutet pro Aufruf zweimal und läuft pro Frame (außerhalb Move-Mode) zweimal | 40 | korrigiert
21 | unused-export | 24–28 | `pub const MIN_WIDTH`/`MAX_WIDTH`/`PADDING` in jungle_route ohne externen Verbraucher; Werte zusätzlich in jungler dupliziert | 85 | korrigiert
22 | unused-export | 24–27 | `pub const MIN_WIDTH / MAX_WIDTH / PADDING` haben keinen externen Aufrufer | 95 | korrigiert
23 | unused-export | 24 | Modul-interne Konstanten als `pub` exportiert | 90 | korrigiert
24 | unused-export | 24–27 | `pub`-Konstanten und `number()` ohne Produktnutzer außerhalb der Datei | 95 | bestätigt
25 | unused-export | 24–27 | `jungle_route::MIN_WIDTH/MAX_WIDTH/PADDING` ohne Aufrufer außerhalb der Datei | 90 | bestätigt
26 | unused-export | 24–27 | Unnötig öffentliche Items (nur Eigennutzung in der Datei) | 90 | korrigiert
27 | unused-export | 24–27 | Mehrere `pub`-Items nur modul-intern oder nur für Tests gebraucht (Sichtbarkeit zu weit) | 85 | bestätigt
28 | unused-export | 24–27 | `pub`-Sichtbarkeit weiter als nötig in Jungle-Route und Heatmap | 85 | bestätigt

### `crates/companion-overlay/src/panels/jungler.rs` (43)

29 | dead-code | 495–497 | Vier Wrapper ohne Produktaufrufer (nur Testnutzung) | 80 | korrigiert
30 | dead-code | 495–497 | Nur von Tests genutzte Wrapper in der Panel-API | 80 | korrigiert
31 | docs | 3–4 | Herkunftskommentare verweisen auf gelöschte `ui/`-Dateien, eine Aussage ist falsch | 85 | bestätigt
32 | duplication | 160–180 | Byte-identisches `lay_out` und nahezu identisches `text_at` in Jungler- und Jungle-Route-Panel | 80 | korrigiert
33 | duplication | 156–182 | Identische `lay_out`-Hilfsfunktion in `jungler.rs` und `jungle_route.rs` | 90 | korrigiert
34 | duplication | 160–181 | `lay_out` identisch in jungler.rs und jungle_route.rs; `text_at` nur ähnlich, nicht identisch | 85 | korrigiert
35 | duplication | 160–181 | lay_out in jungler.rs und jungle_route.rs wortgleich | 92 | korrigiert
36 | duplication | 158–181, 512–518 | Identische `lay_out`-Hilfsfunktion und nahezu gleiches `text_at` in jungler und jungle_route | 85 | korrigiert
37 | duplication | 158–181 | `lay_out` byte-identisch in `jungler.rs` und `jungle_route.rs` | 95 | korrigiert
38 | duplication | 158–181 | Identische `lay_out`-Hilfsfunktion in jungler.rs und jungle_route.rs | 93 | bestätigt
39 | duplication | 160–181 | `lay_out` byte-identisch in jungler und jungle_route | 95 | bestätigt
40 | duplication | 160–181 | `lay_out` in jungler.rs ist wortgleich zu jungle_route.rs (jscpd-Klon) | 95 | bestätigt
41 | duplication | 160–177 | Identische `lay_out`-Helfer in `jungler.rs` und `jungle_route.rs` (jscpd-Klon) | 95 | bestätigt
42 | duplication | 150–156 | Wiederholtes Fallback-Muster zur Bold-Schriftfamilie | 45 | neu
43 | duplication | 150–156 | has_bold-Fallback-Muster mehrfach | 75 | korrigiert
44 | duplication | 512–518 | Doppelter Text-Helfer `text_at` mit Accessibility-Label, dazu verstreutes Interact-plus-Label-Muster | 50 | korrigiert
45 | duplication | 25–30 | Gemeinsame Plate-Geometrie (`padding: 7px 9px`, 1px-Border) in fünf Modulen wiederholt | 70 | korrigiert
46 | duplication | 513–518 | `text_at` (Galley malen + AccessKit-Label) zweimal implementiert | 85 | korrigiert
47 | duplication | 495–497, 729–737 | junglers `plate_size`/`paint` sind test-only-Kurzformen der `_with`-Varianten | 70 | neu
48 | duplication | 513–518 | Zwei text_at-Helfer mit gleicher Aufgabe | 65 | korrigiert
49 | duplication | 520–538 | Zwei handgebaute Gradient-Meshes mit gleicher Konstruktion, halbierter Semantik | 50 | korrigiert
50 | duplication | 146–155 | „Bold-Face oder Monospace“-Auflösung (`has_bold` + `BOLD_FAMILY`) verstreut statt in `theme` | 85 | bestätigt
51 | duplication | 522–536 | Zwei Gradient-Mesh-Implementierungen (jungler.out 4-Ecken vs. loadscreen-Grid) | 60 | korrigiert
52 | duplication | 150–156 | Bold-Familienauswahl in mehreren Panels einzeln ausgeschrieben — nur bei identischem Fallback zusammenführbar | 35 | korrigiert
53 | duplication | 150–156 | Bold-Familien-Auflösung (`has_bold` → BOLD_FAMILY sonst Monospace) mehrfach handgeschrieben | 70 | korrigiert
54 | duplication | 26–29 | Plattenmaße MIN_WIDTH/MAX_WIDTH/PADDING in jungler und jungle_route identisch | 80 | korrigiert
55 | duplication | 26–29 | Gleiche Plate-Konstanten MIN_WIDTH/MAX_WIDTH/PADDING doppelt | 80 | neu
56 | duplication | 150–156 | Bold-Font-Auflösung (`has_bold` + `BOLD_FAMILY`) in beiden Dateien dupliziert | 85 | korrigiert
57 | duplication | 26–29 | Identische Platten-Konstanten MIN_WIDTH/MAX_WIDTH/PADDING in jungler und jungle_route | 60 | neu
58 | duplication | 26–29 | Platten-Konstanten `MIN_WIDTH`/`MAX_WIDTH`/`PADDING` in zwei Panels dupliziert | 85 | neu
59 | quality | 236–263 | Kopfbreite in `card()` doppelt berechnet, Icon-Maß viermal geschrieben | 80 | bestätigt
60 | quality | 562–588 | Glow-Bild ist separabel, berechnet aber 4× `phi`/`erf` pro Außen-Pixel | 90 | korrigiert
61 | quality | 453–491 | Doppeltes Layout pro Frame — `plate_size_with` und `paint_with` bauen je einen vollständigen Plan | 85 | korrigiert
62 | quality | 150–156 | `has_bold()` scannt die Font-Familien bei jedem Text und pro Track erneut | 85 | korrigiert
63 | quality | 453–490 | `plan()` wird pro Frame zweimal aufgerufen und misst jeden Inhalt doppelt | 20 | bestätigt
64 | test-redundancy | 492–497, 726–737 | `jungler::paint` und `jungler::plate_size` sind reine Default-Wrapper ohne Produktaufrufer | 90 | korrigiert
65 | unused-export | 495–497, 729–738, 27, 29, 562 | Nur von Tests benutzte Wrapper/`pub`s in beiden Dateien – Produktpfad umgeht sie | 90 | bestätigt
66 | unused-export | 495, 729 | Nur von Tests benutzte `pub`-Wrapper und überweite Sichtbarkeiten | 90 | korrigiert
67 | unused-export | 495–497 | Pub-Weiterreich-Wrapper ohne Produktaufrufer neben den bereits genutzten `_with`-Varianten (Sammel-Finding) | 90 | korrigiert
68 | unused-export | 495–497, 729–738 | Test-only-Wrapper ohne Produktaufrufer verdoppeln die `*_with`-Einstiege bzw. einen Store-Aufruf | 90 | bestätigt
69 | unused-export | 492–497, 726–738, 722–724 | Drei Wrapper der Jungler-Karte nur für Tests | 75 | korrigiert
70 | unused-export | 27, 29 | `pub` ohne externe Referenz: `MAX_WIDTH`/`PADDING` (und jungle_routes `MIN_WIDTH`) | 90 | korrigiert
71 | unused-export | 27, 29 | `PADDING`, `MAX_WIDTH` und `loadscreen::paint_with` sind `pub` ohne externe Nutzung | 85 | bestätigt

### `crates/companion-overlay/src/panels/loadscreen.rs` (18)

72 | architecture | 154–186 | Zweite Reduced-Motion-Quelle in `LoadscreenWindow` neben dem Store | 85 | korrigiert
73 | architecture | 155–158 | Motion-Quelle als Test-Seam im Produktcode | 70 | korrigiert
74 | docs | 1–10 | Falsche Doku-Aussage zum Farbtest und Verweise auf gelöschte `ui/`-Quellen | 90 | bestätigt
75 | duplication | 78–96 | Cubic-Bezier-Easing dreifach implementiert | 85 | bestätigt
76 | duplication | 78–96 | Cubic-Bezier-Bisektion dreifach implementiert | 80 | bestätigt
77 | duplication | 79–96 | Drei Cubic-Bezier-Solver mit gleicher Bisektion | 80 | bestätigt
78 | duplication | 78–96 | Drei getrennte Cubic-Bézier-Solver für CSS-Easings (zwei davon im Overlay) | 75 | korrigiert
79 | duplication | 78–96 | Drei Cubic-Bezier-Solver per Bisektion (Easing) | 75 | korrigiert
80 | duplication | 79–97 | Cubic-Bezier-Löser (`ease`) zweimal implementiert | 85 | bestätigt
81 | duplication | 325–354 | Zwei Gradient-Mesh-Bauer für dieselbe Aufgabe (4-Vertex vs. Stop-Gitter) | 55 | korrigiert
82 | duplication | 129–133 | `loadscreen::env` ist ein reiner Durchreicher auf `OverlayState::loadscreen_env` | 90 | bestätigt
83 | quality | 509–518 | `paint_run` layoutet identische `+`/`.`-Glyphs pro Track und Frame neu | 60 | korrigiert
84 | quality | 460 | `has_bold` wird pro Track und Frame neu ermittelt (Mikro) | 30 | bestätigt
85 | test-redundancy | 128–133 | `loadscreen::env` ist ein reiner Test-Wrapper um `OverlayState::loadscreen_env` | 95 | korrigiert
86 | unused-export | 128–133 | Test-only Pass-Through-Wrapper im Produktmodul | 85 | bestätigt
87 | unused-export | 155–161 | `LoadscreenWindow::with_motion_source` nur für Tests, Produktionsfeld immer `None` — Alternativweg existiert bereits | 65 | korrigiert
88 | unused-export | 131–133, 299–311 | Zwei test-only Zugangsfunktionen in loadscreen.rs | 85 | neu
89 | unused-export | 304–310 | Über-`pub` Sichtbarkeiten — `loadscreen::paint_with`, junglers `MAX_WIDTH`/`PADDING` nur dateiintern genutzt | 70 | neu

### `crates/companion-overlay/src/panels/minimap_layer.rs` (27)

90 | architecture | 74 | Stringly-typed Verankerung (`transform`) und Quellenkennung (`source`) zwischen Core und Overlay | 50 | korrigiert
91 | docs | 2–5 | Veraltete Doku-Verweise auf das gelöschte Verzeichnis ui/ | 85 | bestätigt
92 | duplication | 62–68 | Dreifach dupliziertes Galley-Layout und doppelte Galley-Erzeugung in `minimap_layer.rs` | 80 | korrigiert
93 | duplication | 53–91 | Badge-Geometrie/-Zeichnung dupliziert, Galley wird zweimal layoutiert | 70 | korrigiert
94 | duplication | 53–60 | Duplizierte Badge-Geometrie und -Zeichnung für Marker und Ziel-Buttons | 55 | korrigiert
95 | duplication | 127–134, 162–169 | Schatten-Textmalerei in paint_inhibitor/paint_heal wortgleich dupliziert | 90 | bestätigt
96 | duplication | 120–135 | Identische Schatten-Text-Malschleifen für Inhibitor- und Heal-Labels | 90 | korrigiert
97 | duplication | 53–60 | Tag-Box-Größe und Zeichnung für Marker und Ziel-Button doppelt | 65 | korrigiert
98 | duplication | 176–183 | Accessibility-Label-Muster (interact + widget_info) mehrfach kopiert | 80 | korrigiert
99 | duplication | 126–134 | Identische Schattenschleife in `paint_inhibitor` und `paint_heal` | 60 | korrigiert
100 | duplication | 53–60 | Zentrierte Label-Box — dieselbe Formel in marker_rect und target_rect (nicht heal_rect) | 80 | korrigiert
101 | duplication | 126–133 | Schatten-Schleife in minimap_layer zweimal identisch | 85 | korrigiert
102 | duplication | 53–60 | Doppelte Box-Formel für zentrierte Labels (marker_rect / target_rect) | 50 | bestätigt
103 | duplication | 120–137 | Doppelter Schatten-Schleifen-Block in paint_inhibitor und paint_heal | 50 | bestätigt
104 | duplication | 62–68 | Galley-Funktionen mit gleichem Körper | 60 | korrigiert
105 | quality | 53–67 | Minimap-Layer layoutiert jeden Text zweimal pro Frame (Mess-Galley in WHITE, dann Farb-Galley) | 100 | korrigiert
106 | quality | 27 | Sichtbarkeit zu weit – pub-Items nur in eigener Datei genutzt | 90 | korrigiert
107 | quality | 74 | Stringvergleiche mit Core-Literalen (transform, source) | 30 | korrigiert
108 | unused-export | 27 | Sammel-Finding – `pub`-Konstanten/-Funktionen nur in der eigenen Datei genutzt (Visibility zu weit) | 95 | bestätigt
109 | unused-export | 27 | Interne Helfer und Konstanten sind `pub`, obwohl nur die eigene Datei sie nutzt | 85 | korrigiert
110 | unused-export | 27 | Pub-Items ohne externen Verbraucher (Sammelfinding, nur Sichtbarkeit) | 70 | korrigiert
111 | unused-export | 27, 29–30 | pub-Konstanten in minimap_layer/minimap_tool ohne Außenreferenz | 95 | korrigiert
112 | unused-export | 53 | pub-Geometrie-Funktionen marker_rect/frame_rect/handle_rect ohne Außenreferenz | 95 | bestätigt
113 | unused-export | 27 | Pub-Sichtbarkeit für Items, die nur innerhalb ihrer Datei gebraucht werden | 90 | korrigiert
114 | unused-export | 26–31 | Sammel-Finding — überweite `pub`-Sichtbarkeit in `minimap_layer.rs` und `minimap_tool.rs` (nur intern oder nur von Integrationstests benutzt) | 85 | korrigiert
115 | unused-export | 26–31 | pub-Konstanten/-Rechtecke nur in eigener Datei oder nur in Tests benutzt – Sichtbarkeit einschränken oder Test-Pins streichen (Sammel-Finding) | 85 | korrigiert
116 | unused-export | 27 | Pub-Sichtbarkeit zu weit bei Items nur aus eigener Datei | 85 | korrigiert

### `crates/companion-overlay/src/panels/minimap_tool.rs` (1)

117 | duplication | 369–376 | Gestrichelter 4-Seiten-Rahmen doppelt implementiert | 90 | korrigiert

### `crates/companion-overlay/src/panels/mod.rs` (16)

118 | architecture | 23–45 | Toter Platzhalter-Pfad `PanelModel`/`panels::paint` (Ticket-26-Rest) inkl. einzigem Snapshot-Test | 90 | korrigiert
119 | dead-code | 23–45 | Toter Platzhalter `PanelModel`/`panels::paint` (nie im Produkt erreicht) | 95 | korrigiert
120 | dead-code | 22–26 | Placeholder-Panelpfad im Produktbinary ist unerreichbar | 85 | korrigiert
121 | dead-code | 25 | Platzhalter-Panel `panels::paint` ist produktiv unerreichbar | 85 | korrigiert
122 | dead-code | 25–48 | Toter Platzhalter `panels::paint`/`PanelModel` wird nie produktiv erreicht | 90 | bestätigt
123 | dead-code | 23–25 | Placeholder `panels::paint`, `_`-Dispatch-Arm und `PanelModel` sind in Produktion unerreichbar | 75 | korrigiert
124 | dead-code | 19–45 | `panels::paint`/`PanelModel` ist toter Platzhalter – durch `Models::paint` vollständig abgedeckt, nur Snapshot-Test hält ihn am Leben | 90 | korrigiert
125 | dead-code | 33 | Totes Feld `PanelCtx::scale` wird überall gesetzt, nirgends gelesen | 97 | bestätigt
126 | dead-code | 33 | Feld `PanelCtx::scale` wird nirgends gelesen | 85 | neu
127 | dead-code | 33 | `PanelCtx.scale` wird von keinem Panel gelesen | 75 | neu
128 | dead-code | 33 | `PanelCtx.scale` wird gesetzt, aber nirgends gelesen | 85 | neu
129 | dead-code | 19–25 | Platzhalter `panels::paint` nur über formal unerreichbaren `_`-Zweig, veraltete Doku | 85 | korrigiert
130 | dead-code | 33 | `PanelCtx::scale` wird gesetzt, aber nirgends gelesen | 95 | korrigiert
131 | dead-code | 33 | Feld `PanelCtx.scale` wird nie gelesen | 85 | neu
132 | dead-code | 23–25 | Platzhalter-`panels::paint` und `PanelModel` produktiv unerreichbar | 75 | korrigiert
133 | docs | 1–3 | Kommentare verweisen auf gelöschte Dateien `ui/*` und auf Ticketnummern | 90 | bestätigt

### `crates/companion-overlay/src/panels/next_buy.rs` (23)

134 | dead-code | 129–136 | `next_buy::plate_size` ohne Aufrufer, `next_buy::paint` nur Test-Wrapper | 90 | bestätigt
135 | dead-code | 134–136 | `next_buy`-Wrapper `plate_size`/`paint` ohne Produktaufrufer | 90 | korrigiert
136 | dead-code | 134–136 | Ungenutzte `next_buy::plate_size` und test-only `next_buy::paint` | 90 | korrigiert
137 | dead-code | 134–136 | Tote Wrapper `plate_size` (ohne Aufrufer) und `paint` (nur Test) in next_buy.rs | 95 | korrigiert
138 | dead-code | 134–136 | `next_buy::plate_size` ohne Aufrufer, `paint` nur vom Test genutzt | 90 | bestätigt
139 | dead-code | 134–136 | Tote/test-only Wrapper `plate_size`/`paint` in `next_buy.rs` (Produkt ruft nur die `_with`-Varianten) | 90 | korrigiert
140 | dead-code | 131–136 | Toter Wrapper `plate_size` und nur testgenutztes `paint` in next_buy | 90 | korrigiert
141 | duplication | 221–223, 233–238, 426–428 | Identische `child_ui`-/Mono-Helfer in drei Panel-Modulen | 95 | bestätigt
142 | duplication | 19 | Platten-Padding `Vec2(9.0, 7.0)` fünfmal als „Konstante" kopiert | 85 | korrigiert
143 | duplication | 19 | Plattenpadding und Plattenformel je Panel neu definiert | 75 | bestätigt
144 | duplication | 19 | Plate-Grundgerüst (Padding, Border, Größenformel) in mehreren Panels dupliziert | 50 | korrigiert
145 | duplication | 19 | Plate-Padding und Plate-Größenformel in next_buy, skills und move_mode dreifach gesetzt | 50 | korrigiert
146 | duplication | 19 | `PLATE_PADDING` dreifach definiert statt einmal geteilt | 95 | korrigiert
147 | duplication | 453–459 | Icon-Textur malen — next_buy paint_icon vs. wards paint_image | 70 | korrigiert
148 | frontend | 106–129 | Next-Buy-Plan wird pro Frame zweimal berechnet | 50 | korrigiert
149 | quality | 66–81 | next_buy misst identische Digithöhe pro Zeile, parst CSS-Konstanten pro Frame neu, allokiert Rows/Plan doppelt für Messen+Paint | 85 | korrigiert
150 | quality | 66–80 | `Colors::css()` parst denselben Hex-Satz bei jedem Paint neu | 60 | korrigiert
151 | quality | 221–223 | `next_buy::font()` nutzt die generische Monospace-Familie statt der CSS-Mono-Familie des Themes | 30 | neu
152 | quality | 59–81 | `Colors::css()` re-parst konstante Hex-Farben beim Aufruf statt sie als Konstanten zu halten – auf den `next_buy`-Anteil begrenzt (Musterbeleg, s. F2b) | 70 | korrigiert
153 | unused-export | 134–136 | `next_buy::plate_size` ungenutzt, `next_buy::paint` nur testgenutzt | 95 | neu
154 | unused-export | 134–137 | `next_buy::plate_size` ist komplett ungenutzt, `next_buy::paint` nur vom eigenen Test genutzt – dünne Wrapper auf Standardmaß streichen | 90 | neu
155 | unused-export | 134–136, 155–157 | next_buy-Wrapper plate_size (gar nicht genutzt) und paint (nur testseitig) — Produktion nutzt die _with-Varianten | 90 | korrigiert
156 | unused-export | 19 | Überweite `pub`-Sichtbarkeit in `next_buy.rs` (`Colors`, `PLATE_PADDING`, `MIN_CONTENT_WIDTH`) | 75 | neu
