# Ticket A-core-12

## Owned paths
- `crates/companion-core/src/profile_overview/mod.rs`
- `crates/companion-core/src/profile_overview/ranks.rs`
- `crates/companion-core/src/profile_overview/sidebar.rs`
- `crates/companion-core/src/profile_pool.rs`
- `crates/companion-core/src/rec_model.rs`
- `crates/companion-core/src/rec_model/adopt.rs`
- `crates/companion-core/src/rec_model/chain.rs`
- `crates/companion-core/src/rec_model/context.rs`
- `crates/companion-core/src/rec_model/head.rs`
- `crates/companion-core/src/rec_model/import.rs`
- `crates/companion-core/src/rec_model/js.rs`
- `crates/companion-core/src/rec_model/matchups.rs`
- `crates/companion-core/src/rec_model/render.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-12.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-12.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (165 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/profile_overview/mod.rs` (11)

1 | duplication | 51–67 | JS-Whitespace-Set ×6 (5 Duplikate), `js_trim` ×3 — kanonisch in `context.rs` | 95 | korrigiert
2 | duplication | 49–68 | ECMAScript-Whitespace-Menge sechsfach kopiert | 85 | korrigiert
3 | duplication | 51–68 | ECMAScript-Trim (`js_trim`/`is_js_space`) existiert in vier Modulen | 70 | korrigiert
4 | duplication | 51–68 | JS-Whitespace-Prädikat existiert mehrfach (korrigiert: weitere, anders formulierte Kopien) | 90 | korrigiert
5 | duplication | 51–68 | JS-Whitespace-Menge dreifach im selben Crate implementiert (context.rs ist die kanonische, pub(crate)-Version) | 95 | bestätigt
6 | duplication | 108–116 | `replace_tokens` in zwei Kopien (String- und &str-Wert), plus lokale Inline-Ersetzungen | 90 | korrigiert
7 | duplication | 110–116 | `replace_tokens` doppelt implementiert (identischer Rumpf, nur Wertetyp verschieden) | 85 | bestätigt
8 | duplication | 110–116 | `replace_tokens` existiert zweimal mit identischem Fold-Körper | 90 | bestätigt
9 | duplication | 110–116 | `replace_tokens` doppelt — `profile_overview` (String) vs. `champs_model` (&str) | 90 | korrigiert
10 | duplication | 110–116 | `replace_tokens` existiert zweimal mit identischem Algorithmus, nur anderer Wertetyp (&str vs. String) | 90 | korrigiert
11 | duplication | 108–116 | `replace_tokens` existiert zweimal mit fast gleichem Körper | 70 | neu

### `crates/companion-core/src/profile_overview/ranks.rs` (4)

12 | duplication | 18–63, 221–269 | Serde-Feldmuster in `RankedEntry`/`SeasonRank`: 17 lenient-Attributfelder (13 davon 5-zeilig) | 80 | korrigiert
13 | duplication | 18–62 | Serde-Attributblöcke für Zahlenfelder in zwei Structs wiederholt | 45 | korrigiert
14 | duplication | 67–83, 192, 299–311 | Tier-Listen und Apex-Check dreimal — `TIER_ORDER`/`RANK_EMBLEM_TIERS` (ranks.rs) vs. `tier_letters`/`division_digit` (loadscreen.rs) | 75 | korrigiert
15 | duplication | 67–75, 192, 299–310 | Tier- und Divisions-Wissen mehrfach als String-Literale verstreut (kein gemeinsamer Typ/Enum) | 70 | korrigiert

### `crates/companion-core/src/profile_overview/sidebar.rs` (14)

16 | dead-code | 247–251 | `recap_model` (Wert-Pfad) nur von Tests genutzt, Produktion nutzt `recap_model_of_rows` | 85 | bestätigt
17 | dead-code | 245–251 | `sidebar::recap_model` (JSON-Pfad) ist produktiv tot; die Produktion (`recap_model_of_rows`) hat keinen direkten Core-Test | 85 | bestätigt
18 | duplication | 76–87 | Das Sample-Suffix `"profile.stats.sample"` ist dreimal implementiert | 60 | bestätigt
19 | duplication | 41–43 | Winrate-Prozenttext und W-L-Record an mehreren Stellen je eigenständig zusammengesetzt | 80 | korrigiert
20 | duplication | 247–252 | `sidebar::recap_model` (JSON-Pfad) ist produktionslos — nur Tests, parallel zu `recap_model_of_rows` | 97 | korrigiert
21 | duplication | 264–282 | `recap_of` zählt `kda_games` ein zweites Mal — `profile::profile_recap` hat den Wert bereits | 95 | korrigiert
22 | duplication | 41–43 | Winrate-Text wird in der App von Hand nachgebaut, obwohl sidebar bereits Formatierungen besitzt | 75 | korrigiert
23 | duplication | 18 | `replace_tokens` zweifach implementiert (`profile_overview` vs. `champs_model`) | 98 | bestätigt
24 | duplication | 245–251 | `recap_model` ist eine zweite, nur von Tests benutzte Recap-Einstiegsfunktion | 95 | korrigiert
25 | duplication | 26–31 | `match_rows` dupliziert das Value→Row-Muster von `HistoryRow::from_values` | 55 | korrigiert
26 | duplication | 21 | Platzhalter-Konstante „–" (UNKNOWN) vierfach identisch definiert | 80 | bestätigt
27 | duplication | 41–43 | Prozent- und Spiele-Text in companion-app neu formatiert statt aus dem Modell | 65 | korrigiert
28 | duplication | 21 | Der Platzhalter für „unbekannt“ (`"\u{2013}"`) ist als Konstante vierfach definiert und zusätzlich an ~26 Stellen inline geschrieben | 85 | korrigiert
29 | duplication | 21 | `UNKNOWN`-Konstante (`–`) viermal im Core deklariert, dazu Inline-Literale | 99 | bestätigt

### `crates/companion-core/src/profile_pool.rs` (6)

30 | duplication | 88–94 | Integer-Prüfung (Number.isInteger / isSafeInteger) in zahlreichen Varianten nachgebaut | 50 | korrigiert
31 | duplication | 386–420 | `pool_detail` baut die Spielzeilen neu, die `profile_history::row::row_view` bereits ableitet | 60 | bestätigt
32 | duplication | 131–142 | Sammel-Finding: Sample-Suffix und Prozent-Text werden mehrfach implementiert | 90 | bestätigt
33 | duplication | 129–145 | Stichproben-Hinweis („n von total") dreimal implementiert – zwei bedingt, einer unbedingt | 70 | korrigiert
34 | duplication | 131–145 | Sample-Angabe („n of total“) der Raten zweimal implementiert | 85 | korrigiert
35 | duplication | 213–221 | Record-Text (`6W - 4L`) zweimal in `profile_pool` handgebaut | 80 | neu

### `crates/companion-core/src/rec_model.rs` (6)

36 | architecture | 33–66 | Die `pub use`-Liste von `rec_model` exportiert ~33 Namen, die außerhalb des Moduls nicht gebraucht werden | 50 | korrigiert
37 | unused-export | 59–60 | Teilmenge der Re-Exports in rec_model.rs ohne externen Nutzer (Funktions-/Konstanten-Namen) | 60 | korrigiert
38 | unused-export | 33–66 | Re-Export-Fassade `rec_model` – 33 Namen ohne direkten Außenverbraucher, davon nur `HOSTS` sicher tot | 65 | korrigiert
39 | unused-export | 63–66 | Fünf Re-Exports in `rec_model.rs` ohne Nutzer über den Modulpfad (`Visibility` ausgenommen) | 75 | korrigiert
40 | unused-export | 59–60 | Funktions-Re-Exports build_rune_page/rune_tabs ohne externen Aufrufer (View-Typen dagegen benötigt) | 70 | korrigiert
41 | unused-export | 53 | `build_rune_page`, `rune_tabs`, `skills_view` und `render_recommendation` sind workspace-`pub` re-exportiert, haben aber keinen Leser außerhalb des Crate — Sichtbarkeit auf `pub(c… | 75 | neu

### `crates/companion-core/src/rec_model/adopt.rs` (5)

42 | duplication | 85–98 | Zwei identische Dedup-Schleifen in `adopt_build` (boots und late) | 80 | neu
43 | duplication | 85–99 | Doppelte Dedupe-Schleife in `adopt_build` (Boots- und Late-Items) | 85 | bestätigt
44 | duplication | 16–31 | `AdoptOutcome` dupliziert Felder aus `BuildAction::Adopt` | 85 | korrigiert
45 | quality | 103–106 | Redundante Consumable-Klausel in `adopt_build` – `item_allowed(…, Recommendation)` schließt Verbrauchsgegenstände bereits aus | 85 | korrigiert
46 | unused-export | 16–31 | `AdoptOutcome.name` und `.count` werden geschrieben, aber nirgends gelesen | 97 | bestätigt

### `crates/companion-core/src/rec_model/chain.rs` (25)

47 | dead-code | 261–274 | `DetailPage::seq` und `DetailPage::requested` nur von Tests genutzt | 65 | neu
48 | dead-code | 261–264 | `DetailPage::seq()` und `requested()` werden nur von Tests genutzt (inkl. Golden-Harness) | 45 | korrigiert
49 | dead-code | 70–73 | `ProToggle::row_hidden` produktionsseitig ungenutzt; die Regel lebt in der App nachgebaut weiter | 70 | korrigiert
50 | duplication | 350–353 | `chain.rs`-`fail()`-Boilerplate 5× wiederholt (Restarted/Failed-Muster) | 85 | bestätigt
51 | duplication | 244–258 | `chain.rs` wiederholt Fail-/Error-Card-Muster fünfmal | 80 | korrigiert
52 | duplication | 349–353 | Fünfmal dasselbe `fail`-Ergebnis-Muster in den Settle-Methoden | 75 | bestätigt
53 | duplication | 244–258, 600–613 | Fehlerkarte im Rec-Pfad doppelt, ProBuilds-Variante weicht in Tag und Retry ab | 55 | bestätigt
54 | duplication | 599–613 | `pro_settled` baut die Fehlerkarte inline nach | 85 | bestätigt
55 | duplication | 141 | DetailPage in rec_model/chain.rs führt eigenen Sequenzzähler statt LoadSequence | 65 | korrigiert
56 | duplication | 244–257 | Inline-Fehlerkarte in `pro_settled` dupliziert `error_card()` — von Lauf 1 übersehen | 80 | neu
57 | duplication | 586–588 | Wächter (`seq` + Kontext-Key) in `pro_settled`/`syn_settled` doppelt — von Lauf 1 übersehen | 90 | neu
58 | duplication | 70–73 | `ProToggle::row_hidden` wird nur vom Test-Harness genutzt, die App rechnet dieselbe Regel selbst | 70 | korrigiert
59 | duplication | 65–74 | ProBuilds-Zeilenregel in App dupliziert; core `row_hidden` produktiv tot | 70 | korrigiert
60 | duplication | 658–659 | Matchups-Sichtbarkeits-Bit in `chain.rs` separat gesetzt statt über `apply_visibility` | 55 | korrigiert
61 | quality | 350–353 | Gleiche Fehler-Zuordnung fünfmal kopiert in chain.rs | 90 | bestätigt
62 | quality | 350–353 | Fehler-Weiche in chain.rs fünfmal kopiert, Guards mehrfach wiederholt | 65 | korrigiert
63 | quality | 346 | Attempt wird in allen drei settled-Funktionen vollständig geklont, nur um Felder zu lesen | 45 | neu
64 | quality | 472 | Klone des Empfehlungs-JSON je Ladung in items_settled/render | 40 | korrigiert
65 | quality | 487–490 | Recommendation-`Value` wird im Load-/Renderpfad mehrfach tief geklont | 75 | korrigiert
66 | quality | 322 | Kontext-Keys werden als JSON-Strings erzeugt und verglichen — doppelte Serialisierung pro Check | 80 | korrigiert
67 | quality | 659 | Magischer Index 7 für „matchups“ in zwei Dateien | 85 | bestätigt
68 | quality | 449 | `expect` im Produktpfad entgegen CLAUDE.md | 80 | bestätigt
69 | unused-export | 71–73 | `ProToggle::row_hidden` wird nur vom Test genutzt, Produkt rechnet die Formel selbst | 90 | bestätigt
70 | unused-export | 262–273 | Sammel-Finding – über-exportierte, nur intern/testgenutzte Items (korrigierte Liste) | 75 | korrigiert
71 | unused-export | 537 | Überweite pub-Sichtbarkeit bei update_meta, head_view, meta_view (und render_synergies) | 80 | korrigiert

### `crates/companion-core/src/rec_model/context.rs` (7)

72 | duplication | 37–52 | Modus-String auf `ItemMode` in context.rs dupliziert `ItemMode::known` | 85 | bestätigt
73 | duplication | 37–45 | `item_context` übersetzt den Modus-String erneut; `ItemMode::known` ist privat | 90 | bestätigt
74 | duplication | 37–52 | String→`ItemMode`-Mapping in `context.rs` dupliziert `ItemMode::known` | 90 | bestätigt
75 | duplication | 37–51 | `item_context()` in context.rs dupliziert den Mode-Match von `ItemMode::known` | 90 | bestätigt
76 | duplication | 37–45 | Modus-Abbildung in context.rs dupliziert ItemMode::known | 90 | bestätigt
77 | quality | 61–73 | Arena-Bool redundant zu ItemMode; Modus-Literale verstreut | 55 | korrigiert
78 | quality | 68–74 | `compatible_recommendation_in` klont den übergebenen `ItemContext` grundlos | 95 | bestätigt

### `crates/companion-core/src/rec_model/head.rs` (26)

79 | architecture | 54–65 | head_view mit neun Parametern, obwohl PageInputs die Hälfte schon trägt | 80 | korrigiert
80 | duplication | 171–210 | Provenienz-Quelltext (`source_text`) in zwei Modulen dupliziert | 75 | korrigiert
81 | duplication | 168–211 | `source_text` fast identisch in `head.rs` und `live_board/panel.rs` | 85 | korrigiert
82 | duplication | 25–34 | Position-zu-`pos.*`-Schlüssel in mehreren, nicht identischen Varianten kopiert | 85 | korrigiert
83 | duplication | 171–210 | `source_text` als Parallelimplementierung in `live_board/panel.rs` | 85 | korrigiert
84 | duplication | 143–155 | Modus-Beschriftung „queue.*“ in vier Modulen kopiert | 75 | bestätigt
85 | duplication | 143–155 | Mode-zu-Queue-Label vierfach implementiert (Lauf 1: dreifach) | 85 | korrigiert
86 | duplication | 25–35 | `role_key` wortgleich in `head.rs` und `matchups.rs`, plus vier abweichende Fast-Kopien | 95 | korrigiert
87 | duplication | 143–154 | `mode_label` in head.rs dupliziert `mayhem::mode_label` | 95 | bestätigt
88 | duplication | 143–155 | Mode-zu-`queue.*`-Label viermal vorhanden | 90 | bestätigt
89 | duplication | 25–35 | `role_key` in `head.rs` und `matchups.rs` wortgleich doppelt | 90 | bestätigt
90 | duplication | 25–36 | `role_key()` (Position → `pos.*`-Schlüssel) ist in `rec_model/head.rs` und `rec_model/matchups.rs` identisch dupliziert (jscpd-Paar) | 90 | neu
91 | duplication | 25–36 | `role_key` identisch in head.rs und matchups.rs dupliziert (jscpd-Paar) | 95 | bestätigt
92 | duplication | 25–34 | `role_key` wortgleich in head.rs und matchups.rs (jscpd-Treffer) | 100 | korrigiert
93 | duplication | 25–34 | `role_key` identisch in head.rs und matchups.rs dupliziert | 90 | bestätigt
94 | duplication | 143–154 | `mode_label`-Abbildung (RIFT/ARAM/MAYHEM/ARENA → `queue.*`) vierfach implementiert | 95 | bestätigt
95 | duplication | 25–34 | role_key ist in head.rs und matchups.rs identisch kopiert | 90 | bestätigt
96 | duplication | 36–43 | Rang-Label-Logik im App-Picker dupliziert den Kern von `rank_label` aus `rec_model` | 85 | korrigiert
97 | duplication | 79–83 | Modus-zu-Kartenname doppelt (shell.rs und rec_model/head.rs) | 90 | bestätigt
98 | duplication | 79–83 | head.rs – doppelte Patch-Zeilenbildung und Kartenname-Literale | 85 | korrigiert
99 | duplication | 113–119 | Patch-Text (`metaPatch`/`patchUnknown`) wird in head.rs zweimal gleich gebaut | 75 | neu
100 | duplication | 79–83 | Kartenname je Modus (Howling Abyss, Rings of Wrath, Summoner's Rift) doppelt | 80 | korrigiert
101 | duplication | 118 | Patch-Template-Ersetzung zweimal in head.rs | 60 | korrigiert
102 | frontend | 79–83 | Kartennamen im Empfehlungskopf hart englisch – Golden pinnt das sogar für de/ko/es | 60 | korrigiert
103 | quality | 118 | Sammel-Finding: kleine Wiederholungen in `rec_model` (korrigiert und verkleinert) | 60 | korrigiert
104 | unused-export | 55 | `head_view`, `meta_view`, `update_meta` sind pub ohne Produktaufrufer außerhalb der eigenen Kette | 90 | korrigiert

### `crates/companion-core/src/rec_model/import.rs` (4)

105 | duplication | 188–203 | import.rs – `runes_import_log`/`spells_import_log` fast wortgleich | 85 | bestätigt
106 | duplication | 188–193 | Zwei fast gleiche Log-Funktionen für Rune- und Spell-Import in import.rs | 70 | korrigiert
107 | duplication | 187–202 | `runes_import_log` und `spells_import_log` sind Kopien bis auf zwei Textfragmente | 80 | korrigiert
108 | quality | 37–49 | `runes_incomplete()` rekonstruiert den Zustand aus einem Log-Textvergleich | 60 | bestätigt

### `crates/companion-core/src/rec_model/js.rs` (13)

109 | dead-code | 24–27 | Unerreichbare `as_f64()`-Fallbacks bei JSON-Zahlen (per Coverage belegt) | 85 | korrigiert
110 | duplication | 10–13 | JS-Truthiness steht in 14 Definitionen; `builds_model::truthy` ist die einzige kanonische | 85 | korrigiert
111 | duplication | 11–32 | Fünf generische Helfer in `panel.rs` erneut implementiert (`truthy`/`list`/`finite`/`text_of` + Games-Label) | 85 | korrigiert
112 | duplication | 11–13 | JS-`truthy` in fünf Modulen kopiert — kanonische Stelle `builds_model` ist crate-intern nicht erreichbar | 75 | neu
113 | duplication | 11–13, 34–37 | Reine Durchreiche-Wrapper in `js.rs` und `render.rs` ohne Mehrwert | 85 | korrigiert
114 | duplication | 16–18 | `finite(&Value)` mehrfach kopiert; Option-Adapter daneben | 75 | korrigiert
115 | duplication | 15–18 | `finite` ist mehrfach als gleicher `&Value`-Körper neu geschrieben | 75 | korrigiert
116 | duplication | 74–84 | „N Spiele“-Text wird in drei Dateien separat zusammengesetzt | 70 | bestätigt
117 | duplication | 34–37 | `replace_token` ist ein Adapter-Wrapper; die eigentliche Duplikation liegt zwischen champs_model und profile_overview | 50 | korrigiert
118 | duplication | 34–37 | `replace_token` ist Ein-Aufrufer-Forwarder; `truthy`-Kopien sind Schwester-Shard-Sache, der js.rs-Wrapper bleibt | 75 | korrigiert
119 | quality | 11–13 | Wrapper `truthy` und `replace_token` in js.rs sind reine Weiterleitungen auf Einzeiler | 65 | korrigiert
120 | quality | 34–37 | Einzeiliger `replace_token`-Wrapper, und `replace_tokens` ist zweimal identisch vorhanden | 70 | bestätigt
121 | unused-export | 16 | `finite`, `SIDE_ROWS`, `matchups_view(_for_role)` und `HOSTS` ohne externe Aufrufer `pub` exponiert | 70 | korrigiert

### `crates/companion-core/src/rec_model/matchups.rs` (17)

122 | duplication | 55–72 | `number()`-Helfer (JS `Number(x)`) ist mehrfach kopiert — aber nicht alle Kopien sind gleich | 85 | korrigiert
123 | duplication | 56–74 | JS-`Number()`-Implementierung dreifach kopiert (`matchups.rs` ↔ `mayhem.rs` ↔ `trends/view.rs`) | 95 | korrigiert
124 | duplication | 55–72 | JS-`Number(x)`-Coercion ist dreimal byte-identisch dupliziert (matchups, mayhem, trends/view) | 85 | korrigiert
125 | duplication | 56–74 | JS-`Number(value)`-Helfer `number()` ist in `rec_model/matchups.rs` und `live_board/mayhem.rs` byte-gleich dupliziert (jscpd-Paar) | 90 | neu
126 | duplication | 56–72 | JS-`Number()`-Helfer `number()` dupliziert mit live_board/mayhem.rs | 95 | korrigiert
127 | duplication | 56–73 | JS-`Number()`-Koerzion mehrfach implementiert, kanonische Fassung existiert in `draft.rs` | 85 | korrigiert
128 | duplication | 55–72 | `Number(x)`-Helfer `number` wortgleich in `matchups.rs` und `live_board/mayhem.rs` | 95 | bestätigt
129 | duplication | 44–53 | `role_key` in `matchups.rs` und `head.rs` ist bis auf den Parameternamen identisch | 95 | korrigiert
130 | duplication | 44–53 | `role_key` ist in matchups.rs und head.rs identisch definiert | 90 | bestätigt
131 | duplication | 44–53 | `role_key` in head.rs und matchups.rs identisch (Nachbar-Tabellen weichen ab) | 90 | bestätigt
132 | duplication | 44–54 | `role_key` identisch in head.rs und matchups.rs — eine Kopie entfernen | 95 | korrigiert
133 | duplication | 44–53 | `role_key` wortgleich in head.rs und matchups.rs; weitere Lane-Tabellen mit abweichender Semantik | 90 | korrigiert
134 | quality | 150–169 | Counter-Filter über Zeigeridentität (`ptr::eq`) statt Prädikat | 90 | bestätigt
135 | quality | 83–87 | `side()` klont `shown_id`, obwohl der Name danach nur einmal gebraucht wird — Mikro-Vereinfachung | 90 | korrigiert
136 | unused-export | 17 | Tote Re-Exporte `SIDE_ROWS` und `RUNES_INCOMPLETE_LOG`, überbreites `pub` bei `finite` | 90 | korrigiert
137 | unused-export | 17 | `SIDE_ROWS` ist öffentlich, wird aber nur intern genutzt | 85 | bestätigt
138 | unused-export | 17 | Öffentliche Re-Exports ohne externen Konsumenten (`SIDE_ROWS`, `RUNES_INCOMPLETE_LOG`, `finite`) plus `matchups_view`-Wrapper | 90 | korrigiert

### `crates/companion-core/src/rec_model/render.rs` (27)

139 | architecture | 407–419 | Drei pub-Wrapper in render.rs durchreichen private Helfer — wobei `icon_row` bereits `pub(crate)` ist | 85 | korrigiert
140 | dead-code | 273–274 | Konstante `HOSTS` wird als Symbol nie verwendet; ihre Reihenfolge steht zusätzlich als Literal im Slot-Loop | 85 | korrigiert
141 | dead-code | 273–274 | `HOSTS`-Konstante in render.rs ist toter öffentlicher Export | 90 | bestätigt
142 | dead-code | 273–274 | `rec_model::HOSTS` ist ungenutzt; die App indiziert `data_state` mit festen Zahlen | 70 | korrigiert
143 | duplication | 366–371 | JSON-Wert-Helfer `list`, `finite` und `truthy` sind über das Crate mehrfach kopiert — mit unterschiedlichen Signaturen | 70 | korrigiert
144 | duplication | 459–491 | `live_variants` (panel.rs) spiegelt `variants` (render.rs) inkl. Stat-Logik — zweite, abweichende Implementierung | 55 | korrigiert
145 | duplication | 111–118, 366–371 | `list()`- und `without_win_rate`-Logik in `live_board/panel.rs` inline nachgebaut | 75 | bestätigt
146 | duplication | 407–419 | Drei öffentliche Wrapper duplizieren interne Funktionen (ein Original ist bereits pub(crate)) | 85 | korrigiert
147 | duplication | 366–371 | (neu): `list`-Helfer und `{ ...row, winRate: null }`-Inline-Code sind an Drittstellen nachgebaut | 75 | neu
148 | duplication | 404–420 | Drei Ein-Zeilen-Wrapper `*_for`/`*_of` in `render.rs` bilden eine redundante Alias-Schicht | 85 | bestätigt
149 | duplication | 111–119 | `without_win_rate` wird in `context.rs` und `panel.rs` inline kopiert statt wiederverwendet | 90 | korrigiert
150 | duplication | 342–345 | Item-Titel-Fallback und Statistik-Prädikat doppelt | 70 | korrigiert
151 | duplication | 110–117 | Parallele Arena-/Varianten-Logik in live_board/panel.rs dupliziert render.rs — mit dritter, abweichender has_stats-Variante | 65 | neu
152 | duplication | 342–345 | Name-mit-ID-Fallback steht zweimal in render.rs (nur der render-interne Teil bleibt) | 60 | korrigiert
153 | performance | 389 | Mehrfaches tiefes Kopieren des Empfehlungswerts pro Render (Beobachtung ohne Hot-Path-Beleg) | 20 | korrigiert
154 | quality | 111–118 | `without_win_rate` klont das ganze Row-`Value`, nur um `winRate` zu nullen — plus inline Kopien desselben Musters | 92 | korrigiert
155 | quality | 405–419 | Pass-through-Wrapper item_options_for, stat_tag_of, icon_row_of | 90 | korrigiert
156 | quality | 110–117 | without_win_rate klont ganze Zeilen nur zum Nullen von winRate (inkl. Clone im Nicht-Arena-Zweig) | 75 | korrigiert
157 | quality | 500–564 | `tiers()` scannt die Einträge 6× (O(6·n)) und klont jeden Tier-String pro Vergleich — einmal gruppieren statt filtern | 85 | korrigiert
158 | quality | 693–740 | Host-Schleife mit Strings statt typisierter Hosts | 55 | korrigiert
159 | quality | 567–742 | `render_recommendation` ist ~175 Zeilen und mischt fünf Hosts auf drei Arten (hidden/empty/card) — Abschnitts-Schleife am Ende als eigene Funktion extrahieren | 75 | korrigiert
160 | quality | 436–440 | `spell_rows` klont jeden Spell-Namen zweimal (`map(clone)` + `names.push(clone)`) | 70 | bestätigt
161 | quality | 478–490 | Arena-Varianten-Chip prüft ungestrippte Zeile (Beobachtung mit Verhaltensfrage) | 30 | bestätigt
162 | unused-export | 407–419 | `pub fn item_options_for/stat_tag_of/icon_row_of` sind 1-Zeilen-Delegaten um die privaten Funktionen — direkt `pub` schalten, Wrapper streichen | 90 | korrigiert
163 | unused-export | 274 | `HOSTS` und `SIDE_ROWS` sind öffentlich re-exportiert, haben aber keinen externen Konsumenten | 90 | bestätigt
164 | unused-export | 272–274 | Ungenutzte Konstante HOSTS | 92 | bestätigt
165 | unused-export | 274 | `HOSTS` ist re-exportiert, aber nirgends gelesen — Sticky-Kommentar trägt die Information bereits | 90 | korrigiert
