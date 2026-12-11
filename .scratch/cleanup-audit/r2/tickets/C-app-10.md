# Ticket C-app-10

## Owned paths
- `crates/companion-app/src/profile/history/timeline.rs`
- `crates/companion-app/src/profile/identity.rs`
- `crates/companion-app/src/profile/late_assets_tests.rs`
- `crates/companion-app/src/profile/lifecycle_tests.rs`
- `crates/companion-app/src/profile/lightbox.rs`
- `crates/companion-app/src/profile/local_time.rs`
- `crates/companion-app/src/profile/lp_chart.rs`
- `crates/companion-app/src/profile/mod.rs`
- `crates/companion-app/src/profile/pool.rs`
- `crates/companion-app/src/profile/ranks.rs`
- `crates/companion-app/src/profile/recap.rs`
- `crates/companion-app/src/profile/search.rs`
- `crates/companion-app/src/profile/ssr_tests.rs`
- `crates/companion-app/src/profile/state.rs`
- `crates/companion-app/src/profile/teammates.rs`
- `crates/companion-app/src/profile/test_support.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-10.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-10.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (152 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/profile/history/timeline.rs` (2)

1 | frontend | 90–108 | 4×18-Skill-Matrix an zwei Stellen separat gerendert | 35 | korrigiert
2 | quality | 90 | Magische 18 in der Skill-Grid-Darstellung (Längenvertrag nur im Core-Kommentar verankert) | 50 | korrigiert

### `crates/companion-app/src/profile/identity.rs` (10)

3 | duplication | 163–194 | Test-Seitenaufbauten `hero_page`/`stripe_page` duplizieren Page-/Context-Gerüst (auch gegen `lifecycle_tests.rs`) | 76 | korrigiert
4 | duplication | 163–171 | Test-Setup der Profilseite mehrfach dupliziert (identity.rs plus Schwester-Tests) | 55 | korrigiert
5 | duplication | 164–191 | Test-Fixture-Duplikation in identity.rs und lifecycle_tests.rs | 55 | korrigiert
6 | duplication | 163–192 | Test-Setup für Profil-Kontext ist in `identity.rs` und `lifecycle_tests.rs` dupliziert | 45 | korrigiert
7 | duplication | 164–171, 249 | Test-Provider-Blöcke und Neujahrs-Instant mehrfach kopiert (Nutzen kleiner als in Lauf 1 angegeben) | 40 | korrigiert
8 | duplication | 26 | i18n-Translator-Closure `let t = move \|key\| …` an ~35 Stellen identisch wiederholt | 85 | neu
9 | quality | 56–59 | Stripe-Sichtbarkeit wird doppelt berechnet, Badges statt Booleschem Wert durchreichen | 45 | korrigiert
10 | quality | 56–59 | Hero berechnet den Season-Stripe doppelt und klont die Rohdaten tief | 65 | korrigiert
11 | test-obsolete | 163–196 | jscpd-Klonpaar `identity.rs:164-171` ↔ `lifecycle_tests.rs:88-95` und `identity.rs:257-263` ↔ `lifecycle_tests.rs:88-94` — identischer Page-Aufbau in zwei Testdateien | 70 | korrigiert
12 | test-redundancy | 153–187 | Test-Setup für Hero/Season-Stripe und `ChampionAsset`-Helfer in identity.rs mehrfach gebaut | 65 | korrigiert

### `crates/companion-app/src/profile/late_assets_tests.rs` (10)

13 | duplication | 120–122 | Bytegleiche `count`/`position`-Helfer in fünf Profil-Testdateien (acht Definitionen) | 95 | korrigiert
14 | duplication | 569–573 | `handle.state.borrow().clone().expect("the page rendered once")` viermal von Hand statt über vorhandenen Helfer `handle_app` | 90 | korrigiert
15 | duplication | 529–535 | Handle-Lookup, ProfileChip- und Meta-Literale in late_assets_tests.rs mehrfach inline | 88 | korrigiert
16 | duplication | 45–66 | Mount-Gerüst (Page + AppState + Context) dreimal in den Scope-Dateien, Hook-Reihenfolge je Standort anders | 65 | korrigiert
17 | duplication | 569–573 | `handle_app()`-Extraktion wird in `late_assets_tests.rs` viermal inline wiederholt statt benutzt | 90 | korrigiert
18 | duplication | 568–593 | `publish_patch`/`fail_meta` sind fast-identisches Geschwister-Paar (jscpd-Treffer) | 85 | bestätigt
19 | duplication | 45–66 | Page-Gerüst (`AppState`-Context + `AssetsMemo`-Provider) in drei Harness-Varianten wiederholt | 40 | korrigiert
20 | duplication | 120–122 | Helfer `count` und `position` in fünf Test-Modulen identisch kopiert | 92 | bestätigt
21 | duplication | 82–88 | Champion-Builder in vier Test-Dateien mit gleichem Rumpf | 82 | korrigiert
22 | duplication | 529–535 | Vorhandener Helfer `handle_app()` wird an zwei Stellen durch wortgleichen Inline-Code umgangen | 90 | neu

### `crates/companion-app/src/profile/lifecycle_tests.rs` (12)

23 | dead-code | 128–130, 521 | Toter Wrapper `profile_value()` und toter Rumpf in `lifecycle_tests` | 95 | korrigiert
24 | dead-code | 11 | Toter Hilfsausdruck und Wrapper in lifecycle_tests.rs | 95 | korrigiert
25 | dead-code | 11 | Toter Dummy hält `Cell`/`ProfileState`-Importe in `lifecycle_tests.rs` künstlich am Leben | 95 | bestätigt
26 | duplication | 213–216 | Wiederholte `with_state`-Zugriffe in lifecycle_tests.rs ohne Helfer (15 Blöcke, 5 Muster) | 80 | korrigiert
27 | duplication | 33–53 | Nahezu gleiche `profile()`/`stats()`-Payload-Fixtures in drei Testmodulen | 55 | korrigiert
28 | duplication | 141–153 | `switch_language` in lifecycle und collection_ssr weicht im Effekt-Lauf ab | 55 | korrigiert
29 | duplication | 161–170, 525–529 | `card_of`/`picker_of` duplizieren das Slicing-Muster von `between` in derselben Datei | 70 | neu
30 | duplication | 161–169 | Drei Slice-Helfer (`card_of`, `picker_of`, `between`) mit gleicher Algorithmik in lifecycle_tests.rs | 65 | neu
31 | duplication | 128–130 | Trivialer Wrapper `profile_value()` ohne eigenen Wert | 95 | bestätigt
32 | quality | 113 | Einzeilige Weiterleitungs-Hilfsfunktion `profile_value()` ohne eigenen Zweck | 95 | neu
33 | quality | 11 | Platzhalter-Zuweisung unterdrückt ungenutzte Imports | 95 | bestätigt
34 | test-redundancy | 532–571 | Teilüberlappung der Overview-Neubau-Tests — eigenständig, aber konsolidierbar | 75 | korrigiert

### `crates/companion-app/src/profile/lightbox.rs` (10)

35 | duplication | 41–72 | Dokument-Keydown-Trap-Gerüst mehrfach implementiert (Lightbox, Onboarding, zwei Escape-Bridges) | 65 | korrigiert
36 | duplication | 42–78 | Eval-Keydown-Bridge-Muster mehrfach kopiert — Zwilling in onboarding.rs, generischer Helfer existiert schon | 45 | korrigiert
37 | duplication | 42–67 | Tastatur-Trap-Skelett in lightbox.rs und onboarding.rs doppelt | 60 | korrigiert
38 | duplication | 60 | Fokus-per-Klassen-Selektor als literal kopierte eval-Strings (teils doppelt in derselben Datei) | 85 | korrigiert
39 | quality | 76–78 | Konstante Bedingung im Lightbox-Schließen der App | 70 | bestätigt
40 | quality | 34 | `pub` weiter als die tatsächliche Nutzung (nur Teilmenge von Lauf 1; zwei Items korrigiert) | 85 | korrigiert
41 | quality | 34 | Lightbox-Close-Nachricht ist mehrfach gekoppelt statt aus einer Quelle gespleißt | 85 | korrigiert
42 | unused-export | 34 | `lightbox.rs` exportiert zwei Items ohne Außenverwendung, und `close_lightbox` prüft dieselbe Bedingung zweimal | 85 | bestätigt
43 | unused-export | 34, 90 | Drei unnötig öffentliche Items in lightbox.rs und local_time.rs | 90 | korrigiert
44 | unused-export | 34 | `close_lightbox` und `CLOSE_MESSAGE` sind `pub`, werden aber nur in eigener Datei benutzt | 90 | korrigiert

### `crates/companion-app/src/profile/local_time.rs` (3)

45 | duplication | 19–23 | Zwei parallele Test-Pin-Typen `PinnedYear`/`PinnedClock` für denselben Zweck | 75 | korrigiert
46 | unused-export | 19 | `PinnedYear`, `PinnedClock`, `LocalZone` und `offset_from_answer` sind test-only API mit `pub` | 85 | bestätigt
47 | unused-export | 19 | `pub`-Sichtbarkeit in `local_time.rs` und `HistoryState` weiter als nötig (Sammel-Finding, von Lauf 1 übersehen) | 70 | neu

### `crates/companion-app/src/profile/lp_chart.rs` (7)

48 | duplication | 44–54 | `SparkShapeNode` (lp_chart) und `ShapeNode` (history) rendern SVG-Modelle identisch | 85 | korrigiert
49 | duplication | 44–54 | `SparkShapeNode` (lp_chart.rs) dupliziert `ShapeNode` (history/mod.rs) | 70 | neu
50 | duplication | 44–54 | `SparkShapeNode` dupliziert `ShapeNode` aus `history/mod.rs` — generische SVG-Form-Komponente fehlt | 85 | korrigiert
51 | duplication | 44–54 | Nahezu identische SVG-Helfer `SparkShapeNode` und `ShapeNode` | 85 | bestätigt
52 | duplication | 44–54 | Zwei SVG-Element-Renderer (ShapeNode und SparkShapeNode) — Ersetzung braucht einen `path`-Arm | 75 | korrigiert
53 | duplication | 44–54 | Zwei SVG-Shape-Renderer (`SparkShapeNode` und `ShapeNode`) mit gleicher Fallback-Logik | 80 | korrigiert
54 | duplication | 42–54 | SVG-Form-Komponente in `lp_chart.rs` ist Zwilling von `ShapeNode` in `history/mod.rs` | 45 | neu

### `crates/companion-app/src/profile/mod.rs` (24)

55 | duplication | 161–166 | `wall_clock_ms` existiert dreifach (profile, builds, data) – zwei textgleiche Kopien | 90 | korrigiert
56 | duplication | 160–165 | Drei Wanduhr-Helfer mit gleicher Semantik (epoch ms) | 85 | korrigiert
57 | duplication | 455–460 | Handgeschriebene Fokus-`document::eval`-Aufrufe statt der vorhandenen `focus_selector`/`focus_element`-Helfer | 80 | korrigiert
58 | duplication | 336–341, 503–509 | Beobachtung (kleine Confidence) — identische Loading-`StateCard`-Form in `mod.rs`/`pool.rs` ohne Varianten-Helfer | 45 | korrigiert
59 | duplication | 161–166 | Dritte `now_ms`-Implementierung der App neben zweimal `wall_clock_ms` | 80 | korrigiert
60 | duplication | 443–472 | Roving-Tablist-Rechnung in `mod.rs` (SubTabs) und `recap.rs` (MostPlayedCard) dupliziert `shell::roving_next` | 92 | bestätigt
61 | duplication | 437–464 | Roving-Tablist-/Fokus-Logik mehrfach implementiert (SubTabs ↔ MostPlayedCard ↔ SearchRow) | 70 | korrigiert
62 | duplication | 168–176, 560 | `lang_code` in `profile/mod.rs` dupliziert `Lang::code()` aus companion-core | 98 | bestätigt
63 | duplication | 167–176 | `lang_code()` dupliziert `Lang::code()` aus companion-core | 100 | korrigiert
64 | duplication | 167–176 | `lang_code()` dupliziert `Lang::code()` aus companion-core | 95 | korrigiert
65 | duplication | 167–176 | `lang_code` dupliziert `Lang::code()` aus companion-core | 95 | bestätigt
66 | duplication | 168–176 | `profile::lang_code` dupliziert `Lang::code()` aus companion-core | 95 | neu
67 | duplication | 168–176 | `profile::lang_code` dupliziert `Lang::code()` aus companion-core | 95 | bestätigt
68 | duplication | 443–464 | Pfeiltasten-/Roving-Logik dupliziert `roving_next` aus companion-core (SubTabs und MostPlayedCard) | 75 | korrigiert
69 | duplication | 456–462 | Fokus-`document::eval`-Boilerplate, Helfer existieren mit anderer Semantik | 75 | korrigiert
70 | duplication | 559–560 | Mastery-Level/-Punkte in ForeignColumn teilweise parallel zu `profile_pool` | 50 | korrigiert
71 | frontend | 491–492 | Match-Fenster pro Overview-Render geklont und zweifach geparst; Grenze 100 als Literal dupliziert | 35 | korrigiert
72 | frontend | 328 | `ProfilePanel` klont den gesamten `ProfileState` pro Render, inklusive ungenutztem `own_data` — plus weitere Displayed-Klone | 65 | korrigiert
73 | quality | 190–212 | `with_*`-Methoden im `LiveHost` sind vier identische Körper | 60 | bestätigt
74 | quality | 490–492, 500, 518 | Match-Fenster wird beim Rendern der Übersicht mehrfach geclont und zweimal unterschiedlich geparst | 70 | korrigiert
75 | quality | 492 | Magic Number 100 für das Client-Match-Fenster an drei Stellen | 75 | korrigiert
76 | quality | 483 | Unnötige RankedPair- und RankedEntry-Klone in Overview und ForeignColumn | 75 | neu
77 | unused-export | 111, 181 | `ProfileHandle`/`LiveHost` nur crate-intern — Einengung nur koordiniert mit `AppState.profile` tragfähig | 80 | korrigiert
78 | unused-export | 90, 102, 134, 148, 155, 161, 168, 185,… | Weitere `pub`-Items in mod.rs/search.rs nur crate-intern verwendet → `pub(crate)` (Sammel-Finding, im Lauf 1 übersehen) | 90 | neu

### `crates/companion-app/src/profile/pool.rs` (4)

79 | duplication | 84–88 | Wiederholte Env-Literale in pool.rs und doppeltes Fokus-Skript in search.rs | 50 | neu
80 | duplication | 84–88 | `ChampionPool`/`PoolPanel` bauen `PoolEnv` zweimal identisch | 65 | korrigiert
81 | duplication | 84–88, 203–211 | Kleinduplikate in pool.rs/recap.rs — doppelte `PoolEnv`-Konstruktion und doppelte Champion-Namensauflösung | 85 | korrigiert
82 | quality | 53–66 | Unnötige Klone der Mastery-Liste (LP-Historie-Teil verworfen, s. u.) | 65 | korrigiert

### `crates/companion-app/src/profile/ranks.rs` (3)

83 | duplication | 24, 77 | `let t = move \|key\| i18n_ctx::tr(lang, key).into_owned()` — 36-mal im Profil-Modul, kein gemeinsamer Helfer | 85 | bestätigt
84 | duplication | 24 | Der Translator-Closure `let t = move \|key\| i18n_ctx::tr(lang, key).into_owned()` wird in jeder Komponente neu erfunden | 85 | korrigiert
85 | unused-export | 18, 72 | Komponenten nur crate-intern verwendet → `pub(crate)` | 95 | bestätigt

### `crates/companion-app/src/profile/recap.rs` (12)

86 | duplication | 25–29 | `champion_name(assets, id)` lokal in `recap.rs`; gleiche Lookup-Kette an weiteren Stellen inline — und bereits eine Core-Funktion mit anderer Semantik | 80 | korrigiert
87 | duplication | 187–201 | Champion-Auswahl + Tabwechsel (`select` + `switch_tab(Recs)`) an zwei Stellen desselben Shards gleich verdrahtet | 75 | korrigiert
88 | duplication | 35–39 | Zwei typisierte Parser für dieselben Match-Werte (`match_rows` vs. `HistoryRow`) | 35 | korrigiert
89 | duplication | 54–73 | Roving-Tablist-Tastatur in MostPlayedCard handgeschrieben, obwohl `roving_next` existiert | 65 | korrigiert
90 | duplication | 142–148 | Prozent-Text (Winrate mit Dash) in recap.rs doppelt, Core-Helfer ist privat | 80 | korrigiert
91 | duplication | 25–29 | Champion-Namensauflösung dreifach gleich implementiert | 65 | bestätigt
92 | duplication | 25–29 | Champion-Namens-Lookup zweimal ausgeschrieben; kein Namens-Helfer auf `Assets` | 75 | korrigiert
93 | duplication | 146 | Prozent- und Strich-Formatierung dreimal inline in recap.rs | 55 | korrigiert
94 | duplication | 146 | Winrate-Formatierung in recap.rs dupliziert Core-`percent_text` | 90 | bestätigt
95 | duplication | 177 | Champion-Name in Recap-Kachel doppelt aufgelöst, Prozentformat doppelt | 75 | korrigiert
96 | duplication | 146 | `recap.rs` baut Prozent-Text und En-Dash-Fallback von Hand nach, statt core-Helfer zu nutzen | 75 | korrigiert
97 | quality | 203 | Redundante Champion-Namenssuche im Recap-Kachel-Title | 90 | korrigiert

### `crates/companion-app/src/profile/search.rs` (9)

98 | duplication | 31–38 | Diagnose-Disclosure-Markup an fünf Stellen kopiert | 85 | korrigiert
99 | duplication | 68–74 | Identischer Fokus-eval-Spawn zweimal in search.rs | 85 | neu
100 | duplication | 69–72 | Identischer Focus-`eval`-String zweimal in search.rs | 60 | neu
101 | duplication | 69, 86 | Identische Focus-`eval`-Blöcke in `search.rs` zweimal | 80 | korrigiert
102 | duplication | 69–71 | Fokus-JS `"document.querySelector('.profile-search-input')?.focus();"` steht zweimal wortgleich in search.rs | 85 | korrigiert
103 | quality | 31 | `pub` auf Items mit ausschließlich modulinterner Nutzung | 80 | bestätigt
104 | unused-export | 31 | `ProviderDiagnostic` und `spawn_load_own` nur datei-lokal verwendet → Sichtbarkeit einengen | 96 | bestätigt
105 | unused-export | 31 | Drei Items sind breiter sichtbar als nötig (`pub`, ohne externen Produktaufrufer) | 75 | korrigiert
106 | unused-export | 31 | Zu weit gefasste Sichtbarkeit dreier `pub`-Items in `mod.rs`/`search.rs` | 90 | korrigiert

### `crates/companion-app/src/profile/ssr_tests.rs` (10)

107 | duplication | 22–26 | SSR-Testhelfer `render`, `count`, `position`, `element_of` vielfach kopiert — plus zwei abweichende Render-Varianten | 85 | korrigiert
108 | duplication | 54–95 | Profil-Fixtures (`own_profile`/`stats`) in vier Profil-Testdateien je neu gebaut statt im geteilten `test_support` | 80 | korrigiert
109 | duplication | 22–26 | SSR-Helfer (`render`/`count`/`position`/`element_of`) mehrfach lokal kopiert statt in `dom_tests` | 90 | korrigiert
110 | duplication | 22–140 | SSR-Helfer `render`/`count`/`position`/`element_of` mehrfach im Profil-Modul kopiert | 90 | korrigiert
111 | duplication | 22–26 | Test-Helfer count/position/element_of/render in mehreren SSR-Testdateien dupliziert | 85 | korrigiert
112 | duplication | 37–52 | Render-Setup-Skelett (`AppState`, Context, Seed) mehrfach aufgebaut | 35 | korrigiert
113 | duplication | 64–77 | Fixture-Überschneidung (ranked-Block, Season-Rows, Stats) kleiner als angegeben | 30 | korrigiert
114 | quality | 249 | Assertion akzeptiert zwei Schreibweisen des SVG-Attributs | 35 | bestätigt
115 | test-redundancy | 603–628 | Rail-Icon-SSR-Test überlappt weitgehend mit `late_assets_tests` | 80 | korrigiert
116 | test-redundancy | 629–635 | `a_new_tab_state_is_an_empty_body` prüft nur `#[derive(Default)]` | 90 | bestätigt

### `crates/companion-app/src/profile/state.rs` (22)

117 | architecture | 206 | Sichtbarkeit mehrerer `pub`-Methoden von `ProfileState` zu weit | 85 | bestätigt
118 | dead-code | 137, 181–187 | Feld `Shown::cached` wird in der Produktion gesetzt, aber nie gelesen | 85 | korrigiert
119 | dead-code | 137, 181–187 | `Shown.cached` wird im Produkt nie gelesen (nur einmal in einem Test) | 90 | korrigiert
120 | duplication | 359–372, 397–413, 321–322 | `load_own`/`open_foreign` duplizieren Snapshot+Cache+Show und den Cached-Fallback (dritter Ort + `show`/`start_details`-Muster übersehen) | 70 | korrigiert
121 | duplication | 359–364 | Profil-Snapshot schreiben/lesen (Serialize → `cache_profile`, `cached_profile` → Deserialize) dreifach bzw. zweifach dupliziert | 80 | korrigiert
122 | duplication | 388–391 | `serde_json::to_value(Args{...}).expect("args serialize")`-Boilerplate in `state.rs` | 85 | korrigiert
123 | duplication | 318–323 | Snapshot-Lesen/Schreiben in state.rs mehrfach ausgeschrieben | 60 | korrigiert
124 | duplication | 269–278 | Fünf-Felder-`AccountIdentity`-Bau wird viermal von Hand wiederholt (`own_identity` ist die vierte Kopie) | 85 | korrigiert
125 | duplication | 334–336 | `show_profile` + `start_details` wird 8-mal als Paar wiederholt | 85 | korrigiert
126 | duplication | 320–322, 359–364 | Cache-Lesen/-Schreiben in state.rs mehrfach ausgeschrieben (kleiner als von Lauf 1 geschätzt) | 40 | korrigiert
127 | duplication | 327–336 | „show_profile + start_details“-Paar an acht Stellen (statt sieben identischen) | 60 | korrigiert
128 | duplication | 269–277 | Konto-Identität aus gespeicherten Konten zweimal konvertiert | 45 | korrigiert
129 | duplication | 320–322 | Snapshot-Lesen zweimal, Snapshot-Schreiben zweimal im selben Muster | 55 | –
130 | duplication | 321–322 | Snapshot-Serialisierung + Cache-Schreiben und Cache-Lesen → Payload sind in state.rs dreifach bzw. zweifach kopiert | 75 | korrigiert
131 | duplication | 269–277 | `own_identity()` bildet `OwnAccount` → `AccountIdentity` feldweise nach; die Gegenrichtung existiert in core | 65 | korrigiert
132 | duplication | 320–323 | Wiederholte Store-Lese- und Snapshot-Schreibkette in den Lade-Chains | 60 | korrigiert
133 | quality | 283–293, 359, 634, 694–698 | Value→Struct→Value-Roundtrips beim Profil-Cachen und beim Rank-Seeding (vier Stellen statt zwei) | 45 | korrigiert
134 | quality | 622–637 | `load_season_ranks` klont die Season-Zeilen zweifach, und `parse_rows` klont jede Zeile ein drittes Mal | 75 | bestätigt
135 | quality | 583–587 | `or_else`-Fallback in `on_rail_click` unter der aktuellen Invariante unerreichbar | 45 | bestätigt
136 | quality | 619–627 | Unnötiger Klon der Season-Zeilen nur zur Plausibilitätsprüfung | 30 | korrigiert
137 | unused-export | 170, 199, 206, 211, 216, 222, 227 | Überweite `pub`-Sichtbarkeit in `profile/state.rs` und `profile/mod.rs:26,28` | 75 | korrigiert
138 | unused-export | 170–227 | Sechs `ProfileState`-Methoden sind nur dateiintern (+Tests) genutzt — `pub` ist weiter als nötig (`show_profile` übersehen) | 80 | korrigiert

### `crates/companion-app/src/profile/teammates.rs` (6)

139 | duplication | 39–44 | Profil-Icon-Paar (Primär-/Fallback-URL) an vier Stellen inline gebaut | 80 | korrigiert
140 | duplication | 39–44 | Profil-Icon-Paar (primary, fallback) viermal von Hand gebaut statt einer Core-Funktion | 85 | korrigiert
141 | duplication | 40–44 | Profil-Icon-URL-Paar (`profile_icon_url` + `profile_icon_fallback_url`) wird in `teammates.rs` (und anderswo) von Hand gebaut | 90 | bestätigt
142 | duplication | 48–51 | CSS-Klassen-Komposition „Basis + Richtung“ an zwei App-Stellen dupliziert — Core-Teil von Lauf 1 ist keine Dopplung | 35 | korrigiert
143 | duplication | 48–51 | Identische Klassenbildung für die Winrate-Zelle in teammates.rs und recap.rs | 85 | korrigiert
144 | duplication | 48–51 | Winrate-Klassen-String (`"" → Basis, sonst Basis + Richtung`) zweimal assembliert | 55 | neu

### `crates/companion-app/src/profile/test_support.rs` (8)

145 | duplication | 35–79 | Scripted-Backend-Fake existiert dreimal identisch plus zwei Varianten — eine gemeinsame Test-Backend-Familie fehlt | 90 | korrigiert
146 | duplication | 81–105 | `wait_immediate` und `park_once` sind achtfach kopierte Poll-Primitive | 95 | korrigiert
147 | duplication | 81–103 | Poll-/Wait-Helfer (`wait_immediate`/`wait`, `park_once`) in mehr Kopien als Lauf 1 angab | 90 | korrigiert
148 | duplication | 81–105 | `wait_immediate`/`park_once`/`calls_of` in vielen Testmodulen dupliziert | 85 | korrigiert
149 | duplication | 35–79 | Scripted-Backend-Muster — `Scripted` ist sogar dreimal byte-gleich, übrige Fakes haben andere Semantik | 55 | korrigiert
150 | duplication | 81–105 | park_once und wait_immediate in test_support.rs duplizieren identische Helfer anderer Testmodule | 75 | neu
151 | duplication | 46–53 | `calls_of` dreifach kopiert, aber Integrationstest-Kopie nicht direkt teilbar | 80 | korrigiert
152 | duplication | 34–79 | Zweite Scripted-Backend-Implementierung dupliziert calls_of und das Aufrufprotokoll | 55 | korrigiert
