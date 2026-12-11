# Ticket A-core-02

## Owned paths
- `crates/companion-core/src/champs_model.rs`
- `crates/companion-core/src/context.rs`
- `crates/companion-core/src/draft.rs`
- `crates/companion-core/src/draft/live_matchup.rs`
- `crates/companion-core/src/draft_board.rs`
- `crates/companion-core/src/draft_board/banner.rs`
- `crates/companion-core/src/draft_board/context.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (167 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/champs_model.rs` (49)

1 | architecture | 1381–1552 | 1552-Zeilen-Datei mit fünf Belangen; `source_matches` mit langer Bedingungskette | 75 | bestätigt
2 | backend | 1062–1068 | Fehlerklassifikation über Teilstrings deutscher Backend-Fehlertexte | 55 | bestätigt
3 | dead-code | 1173–1179 | Getter `pool_load()`/`champ_load()` und einige Zustandsvarianten nur für Tests | 60 | korrigiert
4 | dead-code | 1111–1113 | `MAYHEM_VISIBLE_CARDS` wird im Produkt nicht gelesen | 90 | bestätigt
5 | dead-code | 1113 | MAYHEM_VISIBLE_CARDS hat keinen Produktaufrufer | 85 | bestätigt
6 | duplication | 1385–1552 | Blitz-Augment-Quellenbindung (sourceMatches) dreifach portiert, mit Semantikdrift | 75 | korrigiert
7 | duplication | 1385–1552 | `augment_source::source_matches` ist in overlay/augments.rs ein zweites Mal implementiert | 85 | neu
8 | duplication | 1385–1551 | `augment_source::source_matches` ist eine zweite Implementierung von `overlay::augments::source_matches` | 80 | korrigiert
9 | duplication | 1442–1529 | `augment_source::source_matches` ist eine zweite, divergierte Kopie der Overlay-Implementierung | 85 | korrigiert
10 | duplication | 1385–1551 | `augment_source` (champs_model) dupliziert `source_matches` aus overlay/augments.rs fast vollständig | 80 | korrigiert
11 | duplication | 1385–1552 | augment_source::source_matches doppelt (champs_model vs. overlay) | 65 | korrigiert
12 | duplication | 18–105 | Zwei `locale_compare`-Implementierungen mit gleichem Namen | 55 | bestätigt
13 | duplication | 20–103 | Zwei verschiedene `locale_compare`-Implementationen in companion-core | 90 | korrigiert
14 | duplication | 18–105 | Zwei localeCompare-Nachbauten mit abweichender Akzentstufe und Faltungsbreite | 85 | korrigiert
15 | duplication | 18–104 | Zweite, abweichende ICU-Root-Kollation neben `builds_model::locale_compare` | 90 | korrigiert
16 | duplication | 20 | `locale_compare` zweimal in companion-core implementiert | 70 | neu
17 | duplication | 20–106 | `locale_compare` (ICU-Root-Kollation) zweimal implementiert | 85 | korrigiert
18 | duplication | 182–239 | Champion-Autocomplete (Filter, Lookup, UTF-16-Länge) doppelt | 85 | korrigiert
19 | duplication | 185–242 | Zwei Implementierungen der Champion-Suche (filterChamps / champByName) | 75 | korrigiert
20 | duplication | 185–242 | Autocomplete `filter_champs`/`champ_by_name` doppelt zu builds_model `filter_champions`/`champion_by_name` | 85 | korrigiert
21 | duplication | 185–239 | Zwei parallele Champion-Suchen (Filter und Namensauflösung) | 70 | korrigiert
22 | duplication | 185–212 | Champion-Namenssuche und -Lookup doppelt in companion-core | 65 | korrigiert
23 | duplication | 20–119 | Zwei locale_compare-Funktionen mit gleichem Namen und identischer PUNCTUATION-Konstante | 65 | korrigiert
24 | duplication | 185–242 | `filter_champs`/`champ_by_name` duplizieren `filter_champions`/`champion_by_name` | 85 | bestätigt
25 | duplication | 165–182 | Rank-Fallback-Sortierung (`sort_by_name`) ist in `profile_collection::Collator` nachgebaut | 70 | bestätigt
26 | duplication | 338–373 | Rank-Label-Tabelle (`RANK_OPTIONS`) dreifach kopiert: trends::tier_label + zwei rank_label-Auflöser | 80 | neu
27 | duplication | 332–379 | Rank-Tabellenwerte und Labels doppelt (RANK_OPTIONS vs. trends VALID_TIERS/tier_label) | 75 | neu
28 | duplication | 1389 | Blitz-URL-Bau in companion-core doppelt (Validatoren in champs_model und overlay/augments) | 65 | neu
29 | duplication | 1003–1011 | replace_tokens zweimal implementiert, zwei Inline-Aufrufstellen | 85 | korrigiert
30 | duplication | 1408–1417 | Patch-Parser "major.minor" in den beiden source_matches-Kopien identisch (Teil von F2) | 75 | korrigiert
31 | duplication | 694–707 | Wire-/Label-Zuordnung der Tier-Liste doppelt, Rollenregel zweimal | 40 | korrigiert
32 | duplication | 1005–1012 | `replace_tokens` existiert mit zwei Signaturen (`&str` / `String`) | 90 | bestätigt
33 | duplication | 1005–1011 | replace_tokens doppelt definiert | 90 | bestätigt
34 | duplication | 161–180 | Rank-Sortierung (`NameRanks::covers` + `sort_by_name`) dupliziert `profile_collection::Collator` | 70 | korrigiert
35 | duplication | 1005–1012 | `replace_tokens` existiert zweimal mit identischem Body, nur anderer Werttyp | 95 | bestätigt
36 | duplication | 1005–1011 | Zwei identische `replace_tokens`-Funktionen | 90 | bestätigt
37 | duplication | 314–327 | Trends-Seite dupliziert die Defaults von `rec_tier`/`rec_region` | 85 | bestätigt
38 | duplication | 1005–1011 | `replace_tokens` zweimal identisch in companion-core | 95 | bestätigt
39 | duplication | 314–328 | `rec_tier`/`rec_region`-Defaults sind in trends/page.rs einzeln nachgebaut | 70 | neu
40 | duplication | 321–327 | rec_region ist identisch zu settings_model::region_or_default | 90 | korrigiert
41 | duplication | 216–218 | UTF-16-Längen-Idiom (`js_len`) an mehreren Stellen einzeln nachgebaut | 75 | korrigiert
42 | duplication | 1323–1326 | `deep_dive_key` ist ein reiner Durchreicher auf `augment_key` | 80 | bestätigt
43 | quality | 648–684 | `tier_table` fragt Namen bei aktiver Suche doppelt ab und normalisiert doppelt – `Option<String>`-Signatur erzwingt Klone pro Zeile | 70 | korrigiert
44 | quality | 648–684 | `tier_table` erzwingt je Zeile Klone; App baut Map und Zeilen je Render neu | 25 | korrigiert
45 | quality | 1324–1326 | deep_dive_key ist nur Weiterleitung auf augment_key (Nit) | 60 | bestätigt
46 | quality | 85–104 | `locale_compare` allokiert Vecs pro Vergleich; `filter_champs`/`champ_by_name` normalisieren den Katalog pro Aufruf neu | 30 | korrigiert
47 | unused-export | 250 | Sammel-Finding – nur von Tests genutzte `pub`-API, zu weite Sichtbarkeiten und eine tote Konstante | 80 | korrigiert
48 | unused-export | 1111–1113 | MAYHEM_VISIBLE_CARDS ist nur Testkonstante, das Produkt nutzt den CSS-Wert | 90 | bestätigt
49 | unused-export | 249–250 | `QUICK_PICK_LIMIT` ist `pub` ohne externen Nutzer | 70 | bestätigt

### `crates/companion-core/src/context.rs` (10)

50 | docs | 3–4 | Veraltete Verweise auf `src-tauri` in context.rs | 92 | bestätigt
51 | duplication | 26–38 | JS-Whitespace-Menge sechsfach kopiert | 93 | korrigiert
52 | duplication | 26–40 | ECMAScript-Whitespace-Set mehrfach wörtlich kopiert statt `context::is_js_whitespace` | 95 | korrigiert
53 | duplication | 60–69 | Rolle-zu-`pos.*`-Schlüssel sechsmal, Rollenmenge mehrfach | 75 | korrigiert
54 | duplication | 26–40 | JS-Whitespace-Prädikat fünfmal kopiert | 92 | bestätigt
55 | duplication | 116–126 | trends::shared_mode weicht bei PRACTICETOOL von context::mode_with_map ab | 68 | bestätigt
56 | duplication | 46–55 | `trends::normalize_role` ist eine wörtliche Kopie von `context::normalize_role` | 95 | korrigiert
57 | duplication | 46–54 | Rollen-Alias an drei Stellen statt einer | 80 | korrigiert
58 | duplication | 46–54 | trends::normalize_role ist eine Kopie von context::normalize_role | 92 | bestätigt
59 | duplication | 74–80 | Queue-IDs für Arena und Mayhem im Backend neu verdrahtet | 55 | korrigiert

### `crates/companion-core/src/draft.rs` (31)

60 | architecture | 149–157 | Serialize-Derives und serde-Renames nur für den Golden-Harness | 60 | korrigiert
61 | dead-code | 195, 240–248 | Totes Feld `ScopedMatchups.synergies` — berechnet, serialisiert, nie gelesen | 80 | neu
62 | dead-code | 193–198 | `ScopedMatchups.synergies` wird berechnet, aber nie gelesen | 55 | bestätigt
63 | dead-code | 167, 446–456 | Tote View-/Ergebnis-Felder: `BotDuo.pair`, `DraftIntel.heuristic/ally_known/enemy_known` | 90 | korrigiert
64 | dead-code | 164–168 | Ungelesene Felder in Ergebnistypen | 65 | korrigiert
65 | dead-code | 163–168 | `BotDuo.pair` ohne Lesezugriff, nur für Golden-Ausgabe | 70 | bestätigt
66 | docs | 1 | Doku verweist auf gelöschte `ui/`- und `tools/oracle`-Dateien | 90 | bestätigt
67 | docs | 1–5 | Veraltete Verweise auf fehlende ui/-Dateien und tools/oracle | 90 | korrigiert
68 | duplication | 27–113 | JS-Coercions (`js_string`/`js_number`/`js_truthy`/`is_js_space`) mehrfach implementiert statt einmal in `companion-core` | 85 | bestätigt
69 | duplication | 26–125 | JS-Coercion-Helfer (`Number`/`String`/Truthiness/Trim) vielfach kopiert — Draft besitzt die vollständigste Fassung | 85 | korrigiert
70 | duplication | 23–160 | JS-Koerzionshelfer (`Number`/`String`/Truthiness/Whitespace) in `draft.rs` lokal nachgebaut statt gemeinsamer Core-Helfer | 70 | korrigiert
71 | duplication | 37–81 | JS-Zahlen-Coercion in acht Varianten mit abweichender Stringbehandlung | 65 | korrigiert
72 | duplication | 84–92 | JS-Truthiness fünfmal, JS-String in vier Varianten | 85 | korrigiert
73 | duplication | 95–111 | `js_string` doppelt implementiert — Familie umfasst 5 Stellen | 88 | korrigiert
74 | duplication | 95–112 | jscpd-Klon draft.rs:100-113 ↔ settings_model.rs:251-264 (`js_string` fast identisch) | 80 | korrigiert
75 | duplication | 84–92 | JS-Truthiness in 13+ Dateien kopiert (zwei sind bereits Delegationen) | 85 | korrigiert
76 | duplication | 137–145 | Vorzeichen-Logik (`sign`) in draft.rs dreifach implementiert | 90 | bestätigt
77 | duplication | 421–427 | `TraitCompareRow.edge` dupliziert `sign()` | 90 | bestätigt
78 | duplication | 351 | Kanonische Rollenliste `["TOP","JUNGLE","MID","ADC","SUPPORT"]` mehrfach hartkodiert statt von `context::canonical_role` abgeleitet | 90 | korrigiert
79 | duplication | 421–427 | draft_trait_compare wiederholt die sign-Logik | 92 | bestätigt
80 | duplication | 137–145 | `sign()` in draft.rs dupliziert, wird aber in `draft_trait_compare` inline nachgebaut; `advantage.cmp(&0)`-Muster an drei Stellen | 95 | bestätigt
81 | duplication | 365–367, 123–125 | `draft_trait_count` doppelt `count(js_number)` und wird nur intern genutzt, bleibt aber `fn` ohne externe Sichtbarkeit | 90 | neu
82 | duplication | 350–351 | Fünfer-Rollenliste als drei Konstanten (plus verwandte Normalisierungs-Dublette) | 80 | korrigiert
83 | duplication | 113–125 | `count()` in draft.rs ist die `Number(x) \|\| 0`-Semantik und sollte mit F1s kanonischen Helfern zusammengeführt werden | 80 | neu
84 | duplication | 123–147 | JS-Hilfen in draft.rs teils nur über die Goldens erreicht (sign/count/norm_role-Umweg) | 30 | neu
85 | quality | 348 | Unnötig öffentliche Items in draft.rs | 82 | bestätigt
86 | unused-export | 348 | Verwaiste `pub`-Fläche in `draft.rs`/`draft_board.rs` — intern genutzte Items, nur-vom-Golden-gelesene Felder und ein übersehener Kandidat (`PlanPhase`) | 85 | korrigiert
87 | unused-export | 348 | Überweite Sichtbarkeit für nur dateiintern genutzte Items in `draft.rs` | 85 | neu
88 | unused-export | 629 | `plan_action_key` ist `pub`, wird aber nur intern + über `generateLevelPlan`-Golden genutzt | 75 | korrigiert
89 | unused-export | 348, 371–395, 607–649 | Überbreite `pub`-API in draft.rs, live_matchup.rs und banner.rs — nur datei-/crate-interne Nutzung | 70 | korrigiert
90 | unused-export | 348 | Modulinterne pub-Items ohne externe Nutzung | 55 | korrigiert

### `crates/companion-core/src/draft/live_matchup.rs` (8)

91 | architecture | 18–32 | `LaneKind`-Enum ist eine write-only Unterscheidung — kein Konsument liest je `BotDuo` vs. `SoloLane` | 75 | bestätigt
92 | dead-code | 207–228 | `live_matchup::key` ohne Produktaufrufer (nur Golden-Harness) | 85 | bestätigt
93 | dead-code | 210–227 | `live_matchup::key` nur testgenutzt (kein Produktaufrufer) | 85 | korrigiert
94 | dead-code | 210–227 | `live_matchup::key` hat keinen Produktaufrufer — nur der Golden-Harness | 65 | korrigiert
95 | dead-code | 206–225 | `live_matchup::key` nur vom Golden-Test genutzt | 55 | bestätigt
96 | duplication | 71–84 | `draft_bot_duo`-Logik in `live_matchup::resolve` dupliziert `draft::derive_bot_duo`/`lane_opponents` (Partner-Rollen-Tabelle) | 80 | bestätigt
97 | test-redundancy | 210–228 | LiveMatchup.key wird im Produktpfad nicht genutzt | 60 | korrigiert
98 | unused-export | 204–227 | `live_matchup::key` hat keinen Produktaufrufer – nur Golden-Test unter `LiveMatchup.key` | 85 | korrigiert

### `crates/companion-core/src/draft_board.rs` (4)

99 | architecture | 17 | Test-Harness `draft_board::script` (420 Zeilen) liegt als `pub mod` in der Produktcrate | 55 | korrigiert
100 | unused-export | 21–26 | `draft_board.rs`-Re-Exports `banner_matchup`, `resolve_champion`, `second_line`, `BannerInputs`, `BannerView`, `BoardView` haben keinen externen Konsumenten über den Re-Export-Pfad | 90 | bestätigt
101 | unused-export | 21–23 | Re-Exports in draft_board.rs ohne Nutzer | 90 | bestätigt
102 | unused-export | 21–24 | Ungenutzte Root-Re-Exports in `draft_board.rs` | 90 | korrigiert

### `crates/companion-core/src/draft_board/banner.rs` (43)

103 | architecture | 51–66 | `Spec`/`Slot` in `banner.rs` spiegeln `LiveMatch`/`Slot` 1:1 | 85 | bestätigt
104 | architecture | 51–67 | `banner.rs` kopiert `LiveMatch`/`Slot` 1:1 als private `Spec`/`Slot` | 90 | bestätigt
105 | architecture | 70–79 | `BannerInputs` dupliziert die Banner-Teilmenge von `Env` — ein Übergabeobjekt zu viel | 85 | bestätigt
106 | architecture | 68–81 | `BannerInputs` spiegelt `BannerEnv`; `resolve_champion` läuft doppelt pro `refresh_banner` | 80 | bestätigt
107 | duplication | 83 | Rollen→i18n-Schlüssel-Tabelle und kanonische Rollenmenge mehrfach kopiert, dazu eine dritte, abweichende `pos.{}`-Variante in banner.rs | 80 | korrigiert
108 | duplication | 53–66 | `Slot`-Typ und `Spec`-Struktur in banner.rs duplizieren `live_matchup::Slot`/`LiveMatch` samt kopierender Konvertierung | 85 | korrigiert
109 | duplication | 105–115 | `role_label`/`role_key`-Familie (5 Kopien plus session-Tabelle) – Alias-Tabelle `ADC\|BOTTOM`, `SUPPORT\|UTILITY` je Modul neu geschrieben | 70 | korrigiert
110 | duplication | 85–92 | JS-Zahl-, Wahrheits- und String-Helfer mehrfach implementiert | 70 | bestätigt
111 | duplication | 83 | Rollen→i18n-Zuordnung und Rollenlisten mehrfach gepflegt | 80 | korrigiert
112 | duplication | 83 | Rollen-Label-Tabelle mehrfach im selben Crate (`banner::role_label`, `second_line`-Inline-Tabelle, `banner.rs:247`-Formatstring, `SR_ROLES`, `session::POSITION_KEYS`) | 85 | korrigiert
113 | duplication | 174–222 | Gegnerlane im Banner-Fallback parallel zu draft::lane_opponents | 45 | korrigiert
114 | duplication | 105–118 | Rollen-zu-i18n-Schlüssel fünffach dupliziert, mit abweichender Semantik | 80 | korrigiert
115 | duplication | 177–206 | Gegner auf der Lane doppelt implementiert (banner.rs vs. draft::lane_opponents) | 55 | bestätigt
116 | duplication | 52–57 | Banner-Slot und Spec kopieren die Typen aus live_matchup | 85 | korrigiert
117 | duplication | 174–233 | Gegnersuche im Banner parallel zu draft::lane_opponents | 40 | korrigiert
118 | duplication | 85–92 | `js_number`-Varianten mit subtil unterschiedlichen Semantiken (NaN vs. 0, Bool, String-Striktheit) – im Scope zwei Handimplementierungen | 75 | korrigiert
119 | duplication | 104–118 | Rollen-Label-Tabellen mehrfach implementiert — `vs`-Pfad erzeugt Rohschlüssel für SUPPORT | 80 | korrigiert
120 | duplication | 85–92 | JS-`Number`-Helfer im Draft-Board (`banner::js_number`, `context::number_or_zero`) plus Pendants in draft/items/trends/rec_model | 80 | korrigiert
121 | duplication | 85–92 | JS-`Number()`-Koerzierung in mindestens sieben Varianten | 65 | korrigiert
122 | duplication | 105–118 | Rollen→i18n-Schlüssel sechsfach implementiert (Lauf-1-Mitglied falsch, eines fehlte) | 85 | korrigiert
123 | duplication | 53–56 | banner-`Slot` dupliziert `live_matchup::Slot` samt Konvertierung | 80 | neu
124 | duplication | 177–228 | Zwei fast identische `js_number`-Filter-Ketten zum Slot-Bau in `banner_matchup` | 70 | neu
125 | duplication | 51–55 | Eigene `Slot`-Struktur in banner.rs parallel zu `live_matchup::Slot` (neu) | 70 | neu
126 | duplication | 105–117 | Rollen-Label-Mapping in `banner.rs` und `row.rs` nachgebaut, teils mit Abweichung | 60 | bestätigt
127 | duplication | 53–57 | Duplikat-Slot-Typ in banner.rs (`struct Slot`) — gleiche `{id, role}`-Form wie `live_matchup::Slot` | 75 | bestätigt
128 | duplication | 85–92 | Drei JS-Zahl-Helfer in draft_board mit divergierenden Defaults – und weitere Varianten im Crate | 60 | korrigiert
129 | duplication | 85–92 | JS-Zahlen-Helfer mehrfach implementiert, `banner`-Variante weicht ab | 65 | korrigiert
130 | duplication | 94–100 | `catalog_name` in banner.rs dupliziert `champ_name` aus session.rs — mit abweichender JADE-Semantik | 70 | neu
131 | duplication | 104–118 | Rollen-Label-Logik dreifach implementiert (role_label, second_line, Vs-Label) | 70 | korrigiert
132 | duplication | 95–102 | `banner::catalog_name` umgeht `Assets::champ_by_id` (inkl. JADE-Offset) | 75 | korrigiert
133 | duplication | 83 | Kleinduplikate im Banner-Modul (Rollenliste, Winrate-Ton, Icon-Konstruktion) | 45 | korrigiert
134 | duplication | 94–102 | Champion-Namensauflösung `catalog_name` parallel zu `Assets::champ_by_id`, Abweichung bei JADE-IDs | 40 | korrigiert
135 | duplication | 83 | Kanonische Rollenliste dreimal als Literal — `canonical_role` existiert bereits | 80 | neu
136 | frontend | 243–248 | Rohschlüssel `pos.support`/`pos.middle` im Champ-Select-Banner | 85 | korrigiert
137 | quality | 53–67, 139–324 | `banner_matchup` (~185 Zeilen) mit eigenem `Slot`-Typ, der `live_matchup::Slot` dupliziert, und Clone-Ketten beim Spec-Aufbau | 80 | korrigiert
138 | quality | 105–118, 247, 353–360 | Drei parallele Rollen→i18n-Abbildungen in banner.rs, eine davon erzeugt nicht existierende Schlüssel (`pos.bottom`/`pos.utility`) | 90 | bestätigt
139 | quality | 85–92 | JS-`Number()`-Varianten — banner.rs weicht ab (Familie hat 6 Mitglieder, nicht 5) | 70 | korrigiert
140 | quality | 244–248 | Rollen-Schlüssel per `format!("pos.{}")` ergibt fehlende i18n-Keys, UI zeigt Rohschlüssel | 85 | korrigiert
141 | quality | 247 | Lane-Label im Banner erzeugt nicht existierende i18n-Keys | 85 | korrigiert
142 | quality | 265–285 | Banner liest nur die Counters, bezahlt aber die Voll-Kopie aller `scope_matchups`-Listen | 40 | bestätigt
143 | quality | 243–248 | Vs-Label baut Roh-i18n-Keys – SUPPORT (Champ-Select) sowie SUPPORT/UTILITY/BOTTOM (Live) zeigen `pos.*` statt Übersetzung | 92 | korrigiert
144 | quality | 139–323 | `banner_matchup()` ist ~185 Zeilen lang, Spec-Auflösung gehört in eigene Funktion | 75 | bestätigt
145 | unused-export | 70–83, 139, 327, 397, 409 | Überbreite `pub`-Fläche in banner.rs/context.rs/script.rs ohne externe Konsumenten | 90 | korrigiert

### `crates/companion-core/src/draft_board/context.rs` (22)

146 | architecture | 156–176 | `item_context`/`item_context_with` übersetzen per JSON-Roundtrip zwischen 1:1-Typen | 85 | korrigiert
147 | architecture | 30 | Intern genutzte Items sind weiter sichtbar als nötig | 85 | korrigiert
148 | duplication | 179–215 | `recommendation_matches` existiert zweimal mit abweichender Semantik | 45 | korrigiert
149 | duplication | 181–214 | `recommendation_matches` existiert zweimal mit gleichem Namen, aber abweichender Semantik | 70 | korrigiert
150 | duplication | 181–214 | `recommendation_matches` existiert zweimal mit divergierender Semantik | 55 | korrigiert
151 | duplication | 181–214 | Zwei `recommendation_matches` mit fast gleicher Logik, abweichender ID-/Varianten-Semantik | 85 | korrigiert
152 | duplication | 115–135 | `assetVersion`-Logik in `to_json`, `item_context` und `item_context_with` doppelt | 85 | bestätigt
153 | duplication | 30–50 | `banner::js_number` ist eine zweite, näher liegende Kopie von `number_or_zero` im selben Modulbaum | 80 | neu
154 | duplication | 66–80 | championId-Auflösung und Ganzzahl-Normalisierung doppelt in from_payload und mayhem | 60 | neu
155 | duplication | 115–135 | assetVersion-Verzweigung in to_json und item_context_with ist doppelt | 85 | bestätigt
156 | duplication | 28–49 | JS-Number()-Kopien in companion-core, number_or_zero weicht bei Arrays ab | 60 | korrigiert
157 | duplication | 115–137 | `MatchContext::item_context_with` dupliziert die Asset-Version-Ersetzung aus `to_json` | 85 | neu
158 | duplication | 122–130 | `item_context_with` dupliziert die `assetVersion`-Logik aus `to_json` | 80 | bestätigt
159 | duplication | 157–178 | `item_context()`/`item_context_with()` duplizieren den `to_json()`-Pfad; `item_context_with` und `from_payload` sind unnötig `pub` | 85 | korrigiert
160 | duplication | 157–159 | `MatchContext::item_context()` wiederholt `item_context_with()` ohne Parameter | 90 | korrigiert
161 | duplication | 179–215 | Zwei Funktionen namens `recommendation_matches` mit abweichender Regel | 60 | korrigiert
162 | quality | 115–136, 157–175 | `MatchContext::item_context*` geht den JSON-Umweg über `to_json`, obwohl `ItemContext: From<&GameContext>` die Felder direkt kopiert | 75 | korrigiert
163 | quality | 157–176 | `MatchContext::item_context()` dupliziert `item_context_with()` | 92 | bestätigt
164 | quality | 30 | `number_or_zero` ist `pub(crate)` und nur in der eigenen Datei genutzt | 75 | bestätigt
165 | unused-export | 30–48 | `number_or_zero` ist `pub(crate)`, wird aber nur in der eigenen Datei gebraucht — und ist eine von fünf JS-`Number`-Portierungen | 70 | korrigiert
166 | unused-export | 30 | `number_or_zero` ist `pub(crate)`, wird aber nur in der eigenen Datei verwendet – Sichtbarkeit zu weit | 95 | bestätigt
167 | unused-export | 14–25 | `MatchContext`-Felder `session_key`/`generation`/`game_id`/`region`/`tier` sind `pub`, werden aber nur crate-intern gelesen | 80 | neu
