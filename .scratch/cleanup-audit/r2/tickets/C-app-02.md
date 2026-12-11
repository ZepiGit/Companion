# Ticket C-app-02

## Owned paths
- `crates/companion-app/src/champs/detail/chain_tests.rs`
- `crates/companion-app/src/champs/detail/items.rs`
- `crates/companion-app/src/champs/detail/matchups.rs`
- `crates/companion-app/src/champs/detail/mod.rs`
- `crates/companion-app/src/champs/detail/pro_detail_tests.rs`
- `crates/companion-app/src/champs/detail/probuilds.rs`
- `crates/companion-app/src/champs/detail/remount_tests.rs`
- `crates/companion-app/src/champs/detail/runes.rs`
- `crates/companion-app/src/champs/detail/skills.rs`
- `crates/companion-app/src/champs/detail/spells.rs`
- `crates/companion-app/src/champs/detail/variants.rs`
- `crates/companion-app/src/champs/detail/web_hooks.rs`
- `crates/companion-app/src/champs/escape.rs`
- `crates/companion-app/src/champs/mayhem_hub.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (135 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/champs/detail/chain_tests.rs` (4)

1 | duplication | 21–79 | `Scripted`-Backend, `wait` und Park-Logik mehrfach identisch kopiert | 95 | korrigiert
2 | duplication | 21–79 | Scripted-Backend und wait-Helfer in champs/detail und champs/trends dupliziert | 85 | korrigiert
3 | duplication | 21–79 | Backend-Harness `Scripted`/`wait` mehrfach identisch kopiert | 85 | korrigiert
4 | duplication | 104–118 | Start-eines-Loads-und-Meta-Settle-Helfer nur semantisch ähnlich – keine Zusammenführung empfohlen | 20 | korrigiert

### `crates/companion-app/src/champs/detail/items.rs` (10)

5 | duplication | 131–188 | Section-Hülle der Detailseite 7× von Hand (hidden, HideButton, data_state-Index, Remount/CardPaint) | 65 | bestätigt
6 | duplication | 131–157 | `StarterSection` und `CompletedSection` sind fast identisch | 80 | bestätigt
7 | duplication | 131–158, 160–190 | Starter- und Completed-Sektion teilen identisches Sektions-Gerüst | 75 | bestätigt
8 | duplication | 131–156 | Section-Gerüst von StarterSection und CompletedSection dupliziert | 60 | bestätigt
9 | duplication | 131–190 | StarterSection und CompletedSection teilen eine identische Section-Hülle | 70 | korrigiert
10 | duplication | 131–190 | StarterSection und CompletedSection haben dasselbe Gerüst | 65 | korrigiert
11 | frontend | 135–137 | Klone ganzer View-Teile bei jedem Render | 15 | korrigiert
12 | quality | 37–39 | Starter-/Completed-Sektionen klonen Rows und Tiers mehrfach bis zur Komponente | 85 | korrigiert
13 | quality | 136 | Magische `data_state`-Slot-Indizes 1 und 2 ohne benannte Ordnung | 75 | korrigiert
14 | quality | 136 | Magische Indizes in `sticky.data_state[1]` und `[2]` | 90 | bestätigt

### `crates/companion-app/src/champs/detail/matchups.rs` (7)

15 | duplication | 28–67 | Matchup-Grid-Markup zweimal (Detailseite vs. Live-Board), nur `Side` ist geteilt | 80 | bestätigt
16 | duplication | 37–67 | Matchup-Kartenrahmen (Grid + Spalten) in Detail und Live-Board dupliziert | 65 | neu
17 | duplication | 36–64 | Favored- und Counters-Spalte in matchups.rs sind identisch kopiert | 80 | bestätigt
18 | duplication | 16–67 | Matchup-Gitter (Titelzeile + Favored/Counters) in Detail- und Live-Karte doppelt gerendert | 55 | neu
19 | duplication | 18–31 | Sektionsgerüst der sechs Detail-Sektionen wiederholt sich (nur teilweise) | 30 | korrigiert
20 | quality | 20–28 | Matchups-Sektion klont die gesamte Ansicht dreimal pro Render | 90 | korrigiert
21 | unused-export | 70 | `pub`-Sichtbarkeit ohne Konsumenten außerhalb der App-Crate bzw. des Detail-Moduls | 90 | korrigiert

### `crates/companion-app/src/champs/detail/mod.rs` (23)

22 | duplication | 71–80 | Katalog-Warteketten (Meta/Items) parallel in Detail- und Live-Draft-Pfad implementiert | 65 | korrigiert
23 | duplication | 796–830 | CardPaint dupliziert StateCard; Rollenregel und Markup an vierter Stelle inline | 50 | korrigiert
24 | duplication | 396 | Wall-Clock-Funktion dreifach vorhanden (Scope-Anker: Import in detail/mod.rs) | 65 | korrigiert
25 | duplication | 163–188 | Antwort-Validierung (`invoke` → `from_value`-Check) mehrfach kopiert | 85 | korrigiert
26 | duplication | 362–383 | Drei Spawn-Funktionen und handgeschriebenes with_inputs-Muster in mod.rs | 65 | korrigiert
27 | duplication | 782–787 | Diagnose-Ausklapper (`details.data-provenance` mit `pre.provider-diagnostic`) mehrfach ausgeschrieben — Komponente existiert bereits | 65 | korrigiert
28 | duplication | 362–408 | `spawn_rec`/`spawn_pro` kopieren das Spawn-Gerüst der Lade-Kette | 65 | korrigiert
29 | duplication | 163–170 | Fetch-Wrapper mit identischem Prüfmuster | 60 | bestätigt
30 | duplication | 172–179 | Typisierter Fetch doppelt; Builds umgeht den Helfer, Wire-Check uneinheitlich | 75 | korrigiert
31 | duplication | 362–408, 417–429, 480–502 | `spawn_rec`/`spawn_pro`/`ask_items`/`spawn_syn` duplizieren Clone+Spawn-Prolog | 55 | korrigiert
32 | duplication | 783–789 | Provenance-/Diagnose-Details (pre-Variante) zweimal identisch im selben Modul | 75 | neu
33 | duplication | 629–637 | Adopt-Button („rec.adopt“) zweimal ausgeschrieben — Mikro-Duplikat | 40 | neu
34 | duplication | 782–787 | Diagnose-Disclosure (data-provenance) — im Shard zweimal, repo-weit ähnliche Muster | 55 | korrigiert
35 | duplication | 726–748 | `DetailTab`-Namensmapping (`data-champion-view`, i18n-Key, Kontroll-ID) an einer Stelle bündeln | 55 | korrigiert
36 | quality | 293 | `unwrap_or_default` für die Item-DB an drei Stellen – heute wirkungslos, aber undokumentiert | 65 | korrigiert
37 | quality | 708–735 | `DetailTabs` verpackt einen Zwei-Zeilen-Aufruf in `Rc<Closure>` mit Klon pro Button | 65 | korrigiert
38 | quality | 564–570 | Subscription-Konstrukt in DetailColumn mit manuellem drop | 75 | korrigiert
39 | quality | 15–23, 59, 75, 84–91, 95–136, 163–225,… | `pub`-Oberfläche der Detail-Module weit über den tatsächlichen Konsumenten担负 | 90 | korrigiert
40 | quality | 163–186 | Fetch-Validierung klont die komplette Provider-Antwort nur zur Formprüfung | 55 | korrigiert
41 | quality | 371 | Spawn- und Render-Pfade in `mod.rs` klonen Requests/Provenance unnötig | 60 | neu
42 | unused-export | 117 | pub-API weiter als nötig (Sammelfund) — Korrektur der Aufruferlage | 80 | korrigiert
43 | unused-export | 95 | Sichtbarkeit mehrerer DetailHandle-Methoden und Helfer weiter als nötig (`pub` statt `pub(crate)`/privat) | 70 | neu
44 | unused-export | 117 | `pub`-Sichtbarkeit ohne Aufrufer außerhalb der eigenen Datei (Sammelbefund) | 85 | korrigiert

### `crates/companion-app/src/champs/detail/pro_detail_tests.rs` (4)

45 | duplication | 18–36 | `Page`-Harness-Helfer (`img_tag`, Section-Slicing, „alle Bilder scheitern lassen“, Mount-Boilerplate) fehlen in `dom_tests` | 80 | korrigiert
46 | duplication | 17–25 | img_tag-Helfer in pro_detail_tests und builds/image_tests identisch | 90 | korrigiert
47 | duplication | 17–25 | `img_tag` in zwei Testdateien identisch | 85 | bestätigt
48 | test-redundancy | 81–88 | Kollaps-Assertion in `pro_detail_tests` ist Teilmenge des `image_tests`-Kollaps-Tests | 70 | korrigiert

### `crates/companion-app/src/champs/detail/probuilds.rs` (12)

49 | duplication | 31–112 | ProBuilds-Akkordeon- und Toggle-Mechanik dreifach (Detail, Builds-Karte, shared `ProList`) | 82 | bestätigt
50 | duplication | 48–73 | ProBuilds-Listentoggle in zwei Dateien nahezu identisch | 75 | bestätigt
51 | duplication | 48–71 | Pro-Listen-Toggle mit Scroll-Reset in champs/detail/probuilds.rs und builds/probuilds_card.rs doppelt | 60 | bestätigt
52 | duplication | 48–71 | ProBuilds-Listen-Toggle doppelt; Sichtbarkeits-Prädikat zweimal formuliert | 70 | korrigiert
53 | duplication | 53–72 | ProBuilds-Umschalt-Button und Scroll-zurück-Eval in Detail- und Builds-Tab dupliziert | 80 | korrigiert
54 | duplication | 48–71 | ProBuilds-Expand-Knopf zweimal implementiert, mit zwei Zustandsmodellen | 65 | bestätigt
55 | duplication | 48–71 | ProBuilds-Aufklapp-Toggle (Button + Scroll-zurück-`eval`) doppelt zum Builds-Tab | 80 | korrigiert
56 | duplication | 55–68 | ProBuilds-Toggle-Scroll ist mit dem Builds-Tab dupliziert | 80 | bestätigt
57 | quality | 81–82 | Kleinkram in probuilds.rs (redundante Klone) und web_hooks.rs (doppelter json-Import) | 40 | korrigiert
58 | quality | 43 | Redundante Klone von Props im Render (sieben Stellen, zwei sind nötig) | 55 | korrigiert
59 | quality | 26, 43, 85, 89 | Tiefe Clone-Ketten der View-Models in den Render-Pfaden der Sektionen | 50 | korrigiert
60 | quality | 97 | Hartkodiertes `generation: 0` am ProList-Aufruf der Champs-Seite | 65 | bestätigt

### `crates/companion-app/src/champs/detail/remount_tests.rs` (6)

61 | duplication | 25–62 | Detail-Fixtures (`static_meta`, `recommendation`, `synergies`, `seed`) doppelt in Unit- und SSR-Tests | 75 | korrigiert
62 | duplication | 25–162 | `remount_tests`-Helfer (`static_meta`/`recommendation`/`pro_builds`/`synergies`/`seed`) duplizieren `tests/champs_detail_ssr.rs` | 50 | neu
63 | duplication | 25–62 | StaticMeta-Rune-Loop, synergies- und seed-Präambel zwischen Unit-Test und SSR-Integrationstest dupliziert | 55 | korrigiert
64 | duplication | 204–216 | Dioxus-Test-Harness-Setup (AppState-Hooks plus Slot) wiederholt | 40 | korrigiert
65 | duplication | 25–62 | `static_meta`-Rune-Schleife, Synergie-JSON und Empfehlungs-JSON im Integrationstest doppelt | 45 | korrigiert
66 | duplication | 220–226 | Bild-Fehlerschleife (give_up) in den remount-Tests doppelt – dazu eine dritte Kopie in topbar.rs | 65 | korrigiert

### `crates/companion-app/src/champs/detail/runes.rs` (9)

67 | duplication | 54–94 | Rune-Tab-Leiste doppelt gerendert (Detail und Live-Board), dritte Kopie als JSON-Baum in web_hooks | 80 | korrigiert
68 | duplication | 54–95 | Rune-Tab-Zeile (`RuneTabs`) ist im Live-Board dupliziert | 85 | bestätigt
69 | duplication | 54–93 | Rune-Tab-Chips im Detail und im Live-Board doppelt ausgeschrieben | 75 | korrigiert
70 | duplication | 54–94 | RuneTabs-Komponente in champs/detail/runes.rs und live/board/runes.rs doppelt | 80 | bestätigt
71 | duplication | 16–30 | Section-Gerüst (hidden + HideButton + Titel) in allen Detail-Sektionen wiederholt | 70 | korrigiert
72 | duplication | 50–96 | Rune-Tab-Leiste und WR/Games-Schlitz doppelt in champs-Detail und Live-Board | 88 | korrigiert
73 | duplication | 53–92 | Rune-Tab-Leiste in Detail- und Live-Board zusammenführen | 85 | bestätigt
74 | duplication | 54–96 | Rune-Tabs (`RuneTabs`) in Detail- und Live-Board nahezu identisch | 85 | korrigiert
75 | duplication | 77–89 | Rune-Tab-Inhalt (Icon und k-col) zweimal identisch | 80 | bestätigt

### `crates/companion-app/src/champs/detail/skills.rs` (8)

76 | duplication | 34–43 | Wr/Games-Chip-Markup an fünf rsx-Stellen (plus JSON-Form) wiederholt | 60 | bestätigt
77 | duplication | 34–44 | WR/Games-Chip mehrfach von Hand gezeichnet (bar spans, `loadout-chip`, `k-col`) | 80 | korrigiert
78 | duplication | 33–47 | Skill-Kopf (Chip + Erklärungssatz) ist im Live-Board dupliziert | 80 | korrigiert
79 | duplication | 27–46 | Skill-Kopf-Chip (WR/Games + `skill-expl`) doppelt in champs-Detail und Live-Board | 90 | bestätigt
80 | duplication | 31–46 | Skill-Kopf (Chip und Erklärsatz) in Detail und Live identisch | 85 | bestätigt
81 | duplication | 34–43 | Wr/Games-Chip und Kopfzeile in Skills (Detail und Live) doppelt | 60 | korrigiert
82 | duplication | 32–46 | Skill-Kopf (Chip + Priority-Satz) ist mit dem Live-Board dupliziert | 85 | neu
83 | duplication | 34–44 | Skill-Kopf (Chip und Erklärung) zweimal identisch | 80 | bestätigt

### `crates/companion-app/src/champs/detail/spells.rs` (2)

84 | duplication | 43–48 | wr/games-Span-Paar in fünf rsx-Komponenten ausgeschrieben (plus JSON-Kopie) | 65 | korrigiert
85 | duplication | 44–48 | `wr`/`games`-Span-Paar als drittes Mikro-Muster in `champs/detail/spells.rs` (Kontext zu F2/F3) | 60 | neu

### `crates/companion-app/src/champs/detail/variants.rs` (3)

86 | frontend | 23–24, 45–46 | `data-data-state`- und `data-selected-core`-Attribute werden geschrieben, aber nirgends gelesen | 80 | korrigiert
87 | quality | 23 | Magic-Number-Indizes in `Sticky::data_state` ohne benannte Slots | 85 | korrigiert
88 | quality | 23 | Magische data_state-Indizes (0,3,4) ohne benannte Slots | 50 | korrigiert

### `crates/companion-app/src/champs/detail/web_hooks.rs` (13)

89 | architecture | 21–142 | Rune-Ansicht wird als JSON-DOM-Baum in web_hooks.rs parallel nachgebaut | 45 | korrigiert
90 | config | 20–166 | JSON-Rune-Baukasten und publish_script in web_hooks.rs werden im Desktop-Build kompiliert, aber nur unter wasm32/test genutzt | 70 | bestätigt
91 | duplication | 20–142 | Test-Hook rendert Runen-DOM als JSON parallel zur rsx-Komponente | 70 | korrigiert
92 | duplication | 29–141 | Zweiter Rune-Renderer: JSON-Baum in `web_hooks.rs` spiegelt die native rsx-Komponente `Column`/`RunePage`/`RuneTabs` Zeile für Zeile | 55 | korrigiert
93 | duplication | 21–139 | Runenbaum wird in web_hooks.rs parallel zu runes.rs gebaut (zwei Renderer für dieselbe RunePageView) | 60 | korrigiert
94 | duplication | 21–141 | Rune-Bereich wird von zwei Renderern mit identischer Struktur/Klassennamen beschrieben | 70 | korrigiert
95 | frontend | 29–137 | Das Rune-Markup existiert parallel als JSON-Baum für den Preview-Hook (web_hooks.rs) und als rsx (runes.rs, live/board wiederverwendet) | 40 | korrigiert
96 | performance | 277–301 | Vorschau-Effekt in web_hooks.rs serialisiert Kataloge bei jeder Seitenschreibung neu | 40 | bestätigt
97 | quality | 101 | Nur in der eigenen Datei genutzte `pub`-Items (Sichtbarkeit zu weit) | 70 | korrigiert
98 | quality | 279–301 | `web_hooks`-Publish-Effekt serialisiert die kompletten Kataloge bei jeder Seitenänderung neu | 55 | bestätigt
99 | quality | 227, 241, 250, 287, 293, 312 | Stille `unwrap_or`-Fallbacks in den wasm-Web-Hooks schlucken Parse-Fehler ohne Spur | 60 | korrigiert
100 | unused-export | 101, 140, 146, 158, 220 | Überbreite `pub`-Sichtbarkeit in allen drei Dateien — Sichtbarkeiten deutlich über dem tatsächlichen Gebrauch | 85 | korrigiert
101 | unused-export | 101, 140, 158 | Überweite `pub`-Sichtbarkeit in den Scope-Dateien einschränken | 85 | korrigiert

### `crates/companion-app/src/champs/escape.rs` (21)

102 | docs | 1–2 | Modulkopf-Kommentare verweisen auf entfernte ui/-UI und Alt-Funktionsnamen | 75 | korrigiert
103 | duplication | 29–123 | Drei parallele Bridge-Installationen statt des generischen `use_bridge` | 70 | korrigiert
104 | duplication | 20–123 | Escape-Bridge-Gerüst in champs/escape.rs und builds/escape.rs doppelt implementiert — generisches Muster existiert bereits in live/draft | 60 | korrigiert
105 | duplication | 36–124 | `champs/escape.rs` dupliziert die generische Document-Bridge (`live/draft/bridges.rs`) als eigene, abweichende Kopie | 85 | korrigiert
106 | duplication | 29–123 | Escape-Bridge-Gerüst in champs/ und builds/ doppelt — generischer Bridge existiert bereits in live/draft | 85 | korrigiert
107 | duplication | 29–123 | champs-Escape-Bridge auf die generische `use_bridge`-Maschinerie migrieren | 85 | korrigiert
108 | duplication | 36–123 | Escape-Bridge-Lebenszyklus in champs/escape.rs ist eine zweite, abweichende Implementierung von use_bridge | 75 | korrigiert
109 | duplication | 29–124 | champs/escape.rs dupliziert die Bridge-Maschinerie aus builds/escape.rs und live/draft/bridges.rs — inklusive einer älteren, abweichenden Variante | 70 | korrigiert
110 | duplication | 29–123 | Escape-Bridge-Gerüst in champs/escape.rs und builds/escape.rs doppelt | 70 | korrigiert
111 | duplication | 36–125 | Escape-Bridge der Champs-Seite auf das generische Bridge-Framework migrieren | 65 | korrigiert
112 | duplication | 43–58 | Focus-Trap-JS-Block wortgleich in `champs/escape.rs` und `live/board/bridges.rs` dupliziert | 90 | korrigiert
113 | duplication | 43–57 | Tab-Fokusfalle des Detail-Drawers ist in zwei JS-Strings identisch kopiert | 80 | korrigiert
114 | duplication | 43–57 | Tab-Fokusfalle des Augment-Drawers ist als JS-String wortgleich in der Live-Bridge dupliziert | 75 | bestätigt
115 | duplication | 43–57 | Focus-Trap-JS in zwei Skript-Konstanten dupliziert | 70 | bestätigt
116 | duplication | 43–57 | Tab-Fokusfalle als identisches JS in champs/escape und live/board/bridges | 80 | korrigiert
117 | duplication | 41–55 | JS-Fokusfalle (Tab-Wrap im Drawer) ist bytegleich doppelt | 90 | korrigiert
118 | quality | 119–122 | Teardown in `use_drop` ruft `dioxus::document::eval` direkt auf, die übrigen Stellen holen das Document-Handle vorab | 35 | korrigiert
119 | quality | 29 | pub-Items werden nur in eigener Datei (bzw. Kindmodul) genutzt (Sammelfinding) | 85 | korrigiert
120 | test-redundancy | 155–187 | Teardown-Lifecycle-Pins der Bridge sind in champs/builds doppelt — aber nur sie, nicht der Message-Test | 45 | korrigiert
121 | unused-export | 29 | Überbreite `pub`-Sichtbarkeit in den Scope-Dateien (Interne nur für Datei-interne Tests gebraucht — Restbefund nach Abzug der Integrationstest-Nutzungen) | 90 | korrigiert
122 | unused-export | 29 | `pub`-API der Scope-Dateien über den tatsächlichen Bedarf hinaus exponiert | 85 | korrigiert

### `crates/companion-app/src/champs/mayhem_hub.rs` (13)

123 | architecture | 123–195 | Ansichtslogik in der Komponente, im Core-Test gespiegelt | 75 | korrigiert
124 | duplication | 147–154 | mayhem_hub — Handkopie einer StateCard und doppeltes Iconbox-Match | 85 | bestätigt
125 | duplication | 223–234 | Icon-oder-Symbol-Zweig in Augment-Karte und Deep-Dive-Drawer doppelt (`mayhem_hub.rs`) | 80 | bestätigt
126 | duplication | 151 | replace_tokens ist in companion-core zweimal mit identischer Logik definiert | 85 | bestätigt
127 | duplication | 147–154 | Ladekarte in HubBody baut StateCard-Markup von Hand nach | 75 | korrigiert
128 | duplication | 29–47 | Fallback-Label mehrfach berechnet, Komponenten-Prolog dupliziert | 40 | korrigiert
129 | duplication | 228–236 | Icon-oder-Symbol-Block ist in Karte und Drawer doppelt | 55 | korrigiert
130 | frontend | 21–25 | Inline-Style-Strings in Rust statt CSS-Klassen | 45 | korrigiert
131 | frontend | 23–25, 55, 72, 79 | Inline-Style-Konstanten der Mayhem-Toolbar duplizieren vorhandene CSS-Klassen; Klasse `.mayhem-toolbar` ist ohne Regel | 75 | korrigiert
132 | frontend | 23–25 | Inline-Stilkonstanten der Mayhem-Hub-Toolbar duplizieren vorhandene CSS-Regeln; Klasse `mayhem-toolbar` ohne Regel | 50 | korrigiert
133 | frontend | 102 | Klasse `mayhem-champ-icon` ohne CSS-Regel und ohne weitere Referenz | 80 | neu
134 | quality | 36 | Wiederholte String-/Struktur-Klone und `into_owned()` bei jedem Hub-Render | 75 | korrigiert
135 | quality | 41 | HubBody und Karten hängen am gesamten DrawerState, Host abonniert den Drawer nur dafür | 40 | korrigiert
