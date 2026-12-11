# Ticket A-core-03

## Owned paths
- `crates/companion-core/src/draft_board/script.rs`
- `crates/companion-core/src/draft_board/session.rs`
- `crates/companion-core/src/draft_board/view.rs`
- `crates/companion-core/src/format.rs`
- `crates/companion-core/src/i18n.rs`
- `crates/companion-core/src/item_status.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-03.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-03.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (162 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/draft_board/script.rs` (27)

1 | architecture | 1–420 | Test-Replay-Harness `draft_board::script` ist unbedingtes Produktionsmodul | 90 | korrigiert
2 | architecture | 1–420 | Skript-Harness (`draft_board::script`) ist reine Test-Infrastruktur, wird aber ohne Gate im Produktiv-Build kompiliert und ist vollständig `pub` exponiert | 85 | korrigiert
3 | architecture | 1–420 | Test-Harness `draft_board::script` liegt im Produktcrate | 50 | korrigiert
4 | architecture | 21 | `ORACLE_NOW_MS`/`ORACLE_VERSION` und `number_or_zero` zu weit sichtbar | 85 | korrigiert
5 | architecture | 1–420 | Replay-Harness und Oracle-Katalog liegen im Produktions-Crate | 30 | korrigiert
6 | dead-code | 313 | Unerreichbarer Match-Arm für `Request::Meta`/`Request::Items` im `answer`-Schritt | 80 | bestätigt
7 | duplication | 21–24 | Oracle-Script-Harness in `draft_board/script.rs` dupliziert das von `live_board/script.rs` | 85 | korrigiert
8 | duplication | 128–134 | Script-Harness von `draft_board/script.rs` großenteils wortgleich zu `live_board/script.rs` | 90 | bestätigt
9 | duplication | 156–219 | Oracle-Harness-Duplikate zwischen draft_board/script.rs und live_board/script.rs | 85 | korrigiert
10 | duplication | 156–198 | Request-Verteilung, Pick-Effekt, SkillOrder-Merge und Browse-Position doppelt in den Script-Runnern | 80 | korrigiert
11 | duplication | 21–24 | Oracle-Harness-Gerüst in `draft_board/script.rs` und `live_board/script.rs` doppelt; Konstanten mehrfach definiert | 75 | korrigiert
12 | duplication | 157–175 | Der jscpd-Klon zwischen `draft_board/script.rs` und `live_board/script.rs` ist ein gemeinsamer Test-Harness-Kern, der nur einmal existieren müsste | 75 | korrigiert
13 | duplication | 137–200, 202–219 | Skript-Harness von `draft_board/script.rs` ist zu ~30 Zeilen netto mit `live_board/script.rs` identisch; Storage-Keys als Literale statt `PrefKeys::*` | 85 | korrigiert
14 | duplication | 113–125 | Draft-Script hält einen Roh-`BTreeMap`-Store, obwohl `PrefStore` dieselbe Schnittstelle hat | 90 | korrigiert
15 | duplication | 157–172 | Request-Routing und Pick-Eintrag im `take()`-Pfad zwischen draft- und live-Harness dupliziert | 70 | korrigiert
16 | duplication | 21–24 | `result_of`, `wait_result` und Oracle-Konstanten doppelt zu `live_board/script.rs` | 85 | bestätigt
17 | duplication | 202–217 | result_of und wait_result sind in zwei Script-Runnern identisch kopiert | 93 | bestätigt
18 | duplication | 202–217 | `result_of` und `wait_result` in beiden Replay-Harnesses identisch kopiert | 90 | bestätigt
19 | duplication | 137–149 | `region()`/`tier()` und `browse_position` zwischen den beiden Harnesses dupliziert (neu) | 65 | neu
20 | duplication | 137–149 | Region/Tier-Lese-Defaults in beiden Script-Harnesses doppelt | 40 | neu
21 | duplication | 21–24 | `ORACLE_NOW_MS` und `ORACLE_VERSION` in beiden Script-Modulen wortgleich dupliziert | 90 | korrigiert
22 | duplication | 21 | Oracle-Konstanten ORACLE_NOW_MS und ORACLE_VERSION sind mehrfach deklariert | 75 | korrigiert
23 | duplication | 139 | Storage-Keys in `draft_board/script.rs` hartcodiert statt `prefs::keys::*` | 95 | bestätigt
24 | duplication | 137–149 | Rohe Storage-Key-Literale und `region`/`tier`-Helfer im Oracle-Harness statt `prefs::keys` (neu) | 75 | neu
25 | quality | 137–149 | Storage-Keys `recRegion_v1`/`recTier_v1` als Literale statt `PrefKeys`-Konstanten | 70 | neu
26 | quality | 139 | Rohe Storage-Key-Literale statt `PrefKeys`-Konstanten in `script.rs` (5 Stellen) | 95 | korrigiert
27 | quality | 139 | Storage-Keys in `draft_board/script.rs` als String-Literale statt `prefs::keys::*` | 90 | bestätigt

### `crates/companion-core/src/draft_board/session.rs` (79)

28 | architecture | 91–102 | Request-Dispatch existiert mehrfach (core `invoke()`, App `command_of()`/`settle()`, beide `script.rs`) | 65 | korrigiert
29 | architecture | 1583–1660 | Pick-Card und lane_opponents/matchup_win_rates werden pro Champ-Select-Snapshot zwei- bis dreimal gerechnet | 65 | korrigiert
30 | architecture | 885–902 | live_match() ist nur für den Skript-Harness da und dupliziert die Live-Reihenfolge | 50 | korrigiert
31 | architecture | 89–100 | Doppelte Request→Command-Zuordnung: `Request::invoke` (Harness) und `command_of` (App) | 40 | korrigiert
32 | architecture | 2391–2404 | `champ_id()` (Namens→ID-Auflösung) liegt in session.rs, gehört aber zum Asset-Katalog | 85 | bestätigt
33 | architecture | 222–224 | Asset-Versions-Übernahme ist ein eigener Zustandsautomat für eine reine Ladereihenfolge | 35 | korrigiert
34 | architecture | 940 | Session arbeitet auf untypisierten `serde_json::Value`-Snapshots trotz typisiertem Seam | 40 | korrigiert
35 | architecture | 91–102 | companion-core hängt nicht von companion-ipc ab — `CommandName`-Wahrheit dreifach kopiert | 90 | neu
36 | architecture | 1–2631 | 2631-Zeilen-God-File – `DraftSession` mit 39 Feldern und ~68 Methoden in einer Datei | 55 | korrigiert
37 | dead-code | 193–194 | `LiveRec.unavailable` ist nur schreibend, der Getter `live_unavailable` existiert nur für einen Test | 90 | bestätigt
38 | dead-code | 798–801 | Toter Accessor `DraftSession::live_unavailable()` samt Zustandsfeld | 90 | bestätigt
39 | dead-code | 194 | LiveRec.unavailable und live_unavailable() nur von einem Test gelesen | 85 | bestätigt
40 | dead-code | 193–194 | `live_unavailable()` und Feld `rec.unavailable` nur testgenutzt | 85 | bestätigt
41 | dead-code | 193–194 | Tote Methode `DraftSession::live_unavailable` und nur dafür geschriebenes Feld `LiveRec.unavailable` | 92 | bestätigt
42 | dead-code | 193–194 | `LiveRec.unavailable` und `live_unavailable()` sind write-only (toter Zustand) | 90 | bestätigt
43 | dead-code | 799–801 | `live_unavailable()`-Getter und `LiveRec.unavailable`-Feld werden produktiv nie gelesen | 92 | bestätigt
44 | dead-code | 799–801 | `live_unavailable()` ist nur von einem Unit-Test genutzt — Produktpfad nutzt `LiveSignal::Unavailable` | 90 | neu
45 | dead-code | 887–904 | `DraftSession::live_match` ohne Produktionsaufrufer, Lebenszyklus in `live_board` nachgebaut | 60 | korrigiert
46 | docs | 1–6 | Modulkopf verweist auf die gelöschte `ui/main.js` | 85 | bestätigt
47 | duplication | 274–355 | JS-Werthelfer (`truthy`/`js_num`/`template`) existieren mehrfach in companion-core | 80 | korrigiert
48 | duplication | 274–352 | JS-Werthelfer (`truthy`/`js_num`/`template`) sind in session.rs die dritte/vierte Kopie — mit abweichender Semantik in banner.rs | 75 | korrigiert
49 | duplication | 274–383 | JS-Wert-Semantik (`truthy`/`js_num`/`template`/`js_round`) lokal nachgebaut statt zentraler Helfer | 82 | korrigiert
50 | duplication | 274–303 | JS-Wert-Semantik (`truthy`, `js_num`, `js_round`) mehrfach lokal nachimplementiert statt gemeinsam | 85 | korrigiert
51 | duplication | 257–271 | Rollen-zu-i18n-Schlüssel mehrfach kopiert, mit abweichenden Alias-Mengen | 65 | korrigiert
52 | duplication | 274–303 | Duplizierte JS-Werthelfer (`truthy`/`js_num`) statt kanonischer Core-Implementierungen | 65 | korrigiert
53 | duplication | 285–303 | JS-`Number()`/`String()`-Semantik in session.rs dupliziert (banner.rs, draft.rs, rec_model, live_board, trends) | 70 | neu
54 | duplication | 284–304 | `js_num` (session.rs) ist eine von fünf `Number()`-Implementierungen — die vollständige steht in draft.rs | 70 | korrigiert
55 | duplication | 1053–1061 | Wiederholte Kleinstlogik innerhalb von session.rs (ID-Liste, Local-Zelle, Rollen-Fallback, NaN→0, aktive Rolle) | 80 | korrigiert
56 | duplication | 305–323 | `template` (session.rs) und `js_string`-Familie — die vollständige JS-String()-Implementierung steht bereits in draft.rs | 75 | korrigiert
57 | duplication | 365–386 | Champion-Namen-/Icon-Auflösung parallel zu `banner.rs` — JADE-Lücke liegt im Banner, nicht in der Session | 85 | korrigiert
58 | duplication | 273–282 | JS-`truthy` mehrfach implementiert, eine Kopie byte-identisch in `overlay/augments.rs` | 85 | korrigiert
59 | duplication | 1744–1748 | Champion-Namens-Fallback-Kette viermal identisch in session.rs, Varianten außerhalb | 65 | korrigiert
60 | duplication | 257–271 | Rollen-zu-i18n-Schlüssel mehrfach dupliziert (POSITION_KEYS) | 60 | korrigiert
61 | duplication | 805–829 | Kleine duplizierte Lookup- und Guard-Muster in der Session | 80 | korrigiert
62 | duplication | 1052–1059 | Namens- und ID-Fallbacks an mehreren Stellen ausgeschrieben | 65 | korrigiert
63 | duplication | 257–271 | Rollen→i18n-Schlüssel-Abbildung mehrfach (Session, Banner, rec_model, profile_history) | 80 | korrigiert
64 | duplication | 1746–1748 | Namens-Fallback-Kette (Katalogname → Payload-Name → `#id`) fünfmal kopiert | 80 | neu
65 | duplication | 430 | Wiederholte Helfer-Muster für Namen, Positionen, Champion-IDs, Chain-Prüfung und Rec-Position | 70 | korrigiert
66 | duplication | 257–271 | Rollen→i18n-Schlüssel (`position_key`/`POSITION_KEYS`) ist eine von mindestens sechs Kopien derselben Abbildung | 90 | korrigiert
67 | duplication | 257–272 | Rollen-zu-Lokalisierungsschlüssel in sieben Dateien, kanonische Quelle existiert | 80 | korrigiert
68 | duplication | 430 | Champion-Anzeigenname-Fallback mehrfach in der Datei wiederholt — aber in drei Varianten | 80 | korrigiert
69 | duplication | 91–102 | Request→Command-Abbildung existiert zweimal (Core-Strings vs. App-Enum) | 70 | korrigiert
70 | duplication | 305–323 | template() dupliziert settings_model::js_string bis auf die None-Behandlung | 70 | neu
71 | duplication | 89–101 | `Request::invoke` dupliziert `command_of` der App, Command-Namen als Literale im Core | 75 | korrigiert
72 | duplication | 356–362 | `normalize_role_of` als Value-Umweg und doppelter Matchup-Rate-Block in Pick-Card und Matchups | 75 | korrigiert
73 | duplication | 805–829 | Rollen-Ableitung (`active_role` / `live_rec_position` / `board_tag`) dreimal kopiert | 85 | korrigiert
74 | duplication | 1744–1748 | Champion-Namens-Fallback-Kette (`champ_name → or_empty(name) → hash_name`) viermal kopiert | 92 | bestätigt
75 | duplication | 1628–1645 | Lane-Gegner- + Winrate-Berechnung in `render_matchups` und `render_pick_card` doppelt | 75 | korrigiert
76 | duplication | 1186–1187 | Identischer Fehlerpfad in der Live-Recommendation-Kette und Seq-Guard-Boilerplate in allen `settle_*` | 75 | korrigiert
77 | duplication | 273–282 | `truthy` in zehn Kopien, davon acht in companion-core | 90 | korrigiert
78 | duplication | 326–363 | Private Helfer `joined`/`or_empty` und die Draft-`norm_role`/`normalize_role_of`-Kette duplizieren draft.rs-Logik | 65 | neu
79 | duplication | 804–829 | `active_role`-Fallback und `live_rec_position` sind identische Extraktionsketten | 90 | bestätigt
80 | duplication | 273–282 | JS-Truthiness-Helfer vielfach im Crate dupliziert | 92 | korrigiert
81 | duplication | 950–958 | `champ_select`-Ended-Zweig dupliziert `end_match` Zeile für Zeile | 92 | bestätigt
82 | duplication | 627–630 | `js_round` in acht Src-Varianten, drei byte-identisch | 70 | korrigiert
83 | duplication | 2391–2404 | `champ_id` als Name-zu-ID-Suche parallel zu drei Modulen, aber mit eigener Regel (Lauf 1: F10b) | 45 | korrigiert
84 | duplication | 274–283 | Lokales `truthy` dupliziert `builds_model::truthy` | 65 | neu
85 | duplication | 951–959 | Ended-Zweig in `champ_select` dupliziert `end_match` | 95 | bestätigt
86 | duplication | 805–818 | `active_role`-Fallback dupliziert `live_rec_position` | 85 | neu
87 | duplication | 867–876 | `end_match` und der `ended`-Zweig von `champ_select` dupliziert | 95 | bestätigt
88 | duplication | 549 | Gewinnraten-Ton 0.5-Schwelle dreimal inline, `adv_class` parallel zu `matchup_verdict_class` | 55 | korrigiert
89 | duplication | 1566–1575 | `m:ss`-Uhrformat in vier Dateien plus Inline-Form in session.rs (Lauf 1: F11) | 50 | korrigiert
90 | duplication | 952–958 | End-of-Match-Sequenz in `champ_select` dupliziert `end_match` | 95 | bestätigt
91 | duplication | 950–959 | `champ_select`-Zweig „ended“ dupliziert `end_match` | 90 | korrigiert
92 | duplication | 1197–1203 | Champion-Slug wird zweimal über die `champs`-Map aufgelöst statt über `Assets::champ_by_id` | 85 | neu
93 | duplication | 627–630 | js_round identisch in drei Dateien | 85 | korrigiert
94 | duplication | 1198–1203 | Slug-Lookups in session.rs umgehen `champ_by_id` (JADE-Offset 60000) | 55 | neu
95 | duplication | 626–630 | `js_round` in zehn Kopien — aber in vier, nicht drei, Varianten; session-Variante ist die häufigste | 85 | korrigiert
96 | duplication | 89–101 | Request::invoke() nur für den Harness, Befehlstabelle in der App doppelt | 35 | korrigiert
97 | quality | 1180–1240 | Seq-Guard-Boilerplate in allen sieben settle_*-Methoden | 60 | korrigiert
98 | quality | 1591–1601 | Pick-Karte berechnet die Intent-Logik neu, mit abweichender Null-/Negativregel (Lauf 1: F12) | 40 | korrigiert
99 | quality | 753–776 | Banner-Refresh löst den Champion doppelt auf, `apply_lang`/`champ_select` refreshen mehrfach | 65 | korrigiert
100 | quality | 2391–2403 | `champ_id` als lineare Suche mit Normalisierung je Eintrag | 30 | korrigiert
101 | quality | 1583–1589 | `expect` im Pick-Card-Renderer statt Pattern-Match | 85 | korrigiert
102 | quality | 2246–2307 | `view()` klont die ganze `BoardView` – auch für reine Sichtbarkeitsfragen | 85 | korrigiert
103 | quality | 2391–2403 | `champ_id` normalisiert bei jedem Aufruf den ganzen Katalog neu (O(n)-Allokationen) | 75 | korrigiert
104 | quality | 1445–1466 | Tiefe Klone nur zur Borrow-Befriedigung in Render-Pfaden | 80 | bestätigt
105 | quality | 968–1003 | Champ-Select-Analysekey allokiert pro Snapshot Strings, bevor der Early-Return greift | 60 | bestätigt
106 | unused-export | 890–904 | `live_match` ist `pub`, wird aber nur vom Core-Orakel und Unit-Tests genutzt | 85 | bestätigt

### `crates/companion-core/src/draft_board/view.rs` (16)

107 | architecture | 212–262 | `BoardLabels`-Snapshot — redundanter zweiter Übersetzungsmechanismus mit Clone-/Allokationskosten | 50 | korrigiert
108 | dead-code | 231–232 | `BoardLabels.loading_title` / `loading_body` werden im Produkt nie gelesen | 90 | korrigiert
109 | dead-code | 231–232 | `BoardLabels.loading_title` / `loading_body` nur vom Golden-Test gelesen | 85 | bestätigt
110 | dead-code | 231–232 | BoardLabels.loading_title und loading_body werden nur vom Test gelesen | 90 | bestätigt
111 | dead-code | 231–232 | `BoardLabels.loading_title`/`loading_body` werden im Produkt nie gerendert | 90 | korrigiert
112 | dead-code | 231–232 | BoardLabels.loading_title / loading_body nur vom Core-Test befüllt | 85 | bestätigt
113 | dead-code | 231–232 | `BoardLabels::loading_title`/`loading_body` haben im Produkt keinen Leser (nur Golden-Test) | 92 | bestätigt
114 | dead-code | 231–232 | BoardLabels.loading_title und loading_body nur vom Golden-Test gelesen | 90 | bestätigt
115 | duplication | 11–16 | Drei parallele Bild-Typen für `imgEl(url, cls, title)` in companion-core | 80 | korrigiert
116 | duplication | 11–16 | `ImgView` dupliziert `rec_model::Img` mit leicht abweichender Semantik | 55 | korrigiert
117 | duplication | 8–15 | ImgView dupliziert `rec_model::Img` und die imgEl-Normalisierung | 50 | korrigiert
118 | duplication | 148 | `AdvisorRow.pick` dupliziert `name` und trägt Interaktionsdaten im View-Modell | 85 | korrigiert
119 | quality | 265–291 | `view()` baut pro Live-Snapshot mindestens drei vollständige Deep-Copies — zwei davon nur für ein `bool` | 80 | korrigiert
120 | quality | 212–261 | `BoardLabels::new` allokiert 20 Strings pro Aufruf, obwohl 19 davon statische `&'static str` sind | 75 | korrigiert
121 | quality | 141–150 | `AdvisorRow.pick.1` dupliziert den Namen — das Tupel trägt einen redundanten `String` durch jeden Clone | 60 | neu
122 | quality | 265–292 | BoardView pro live-Event viermal voll gebaut, zweimal nur für `visible` | 70 | korrigiert

### `crates/companion-core/src/format.rs` (19)

123 | duplication | 87 | `js_round` siebenmal kopiert, drei Varianten — eine Fassung in `format.rs` | 90 | korrigiert
124 | duplication | 66–76 | Zahlengruppierung in vier Kopien; `grouped_number` ≡ `locale_int` | 85 | korrigiert
125 | duplication | 78–107 | js_round in acht Produktdateien (plus eine Testkopie), vier Implementierungsvarianten | 80 | korrigiert
126 | duplication | 78–87 | `to_fixed_1`/`to_fixed_2` neu erfunden statt `format::js_fixed` | 85 | korrigiert
127 | duplication | 87–107 | toFixed(1) und toFixed(2) ein zweites Mal implementiert | 75 | korrigiert
128 | duplication | 30–56 | Bucket-Logik von time_ago doppelt in relative_time.rs | 80 | korrigiert
129 | duplication | 87–108 | to_fixed_1/to_fixed_2 parallel zu js_fixed — mit einer echten Semantikdifferenz bei negativen Ties | 80 | korrigiert
130 | duplication | 30–63 | Zeitbuckets zweimal implementiert | 80 | korrigiert
131 | duplication | 19–23 | Sechs Implementierungen desselben `m:ss`-Formats mit drei Rundungsarten (5 Helfer + 1 Inline) | 80 | korrigiert
132 | duplication | 30–46 | Zeit-Bucket-Logik (Sekunden/Minuten/Stunden/Tage) doppelt in format::time_ago und relative_time::elapsed | 70 | neu
133 | duplication | 116–118 | `js_number_string` von `format.rs` dreimal mit `-0`-Sonderfall neu erfunden | 80 | neu
134 | duplication | 30–64 | Bucket-Berechnung von `time_ago` zweimal implementiert (format.rs vs. relative_time.rs) | 90 | korrigiert
135 | duplication | 63–79 | grouped() in format.rs dupliziert builds_model::grouped_number (en-Fall) | 90 | korrigiert
136 | duplication | 66–77 | Tausendergruppierung in `format.rs` dupliziert `builds_model::grouped_number` | 85 | korrigiert
137 | duplication | 30–56 | Zeit-Bucket-Rechnung von `format::time_ago` in `relative_time::elapsed` wiederholt | 85 | neu
138 | duplication | 66–77 | Tausendergruppierung dreimal implementiert (format.rs, builds_model, profile) | 85 | korrigiert
139 | duplication | 66–76 | Ziffern-Gruppierung zweimal implementiert | 75 | korrigiert
140 | duplication | 19–23 | m:ss-Ausgabe in sieben Formatierern (Lauf 1: sechs — relics::label_for fehlte) | 60 | korrigiert
141 | duplication | 110–118 | `-0`-Guards an vier Aufrufstellen kompensieren eine dokumentierte Port-Lücke von `js_number_string` | 80 | korrigiert

### `crates/companion-core/src/i18n.rs` (8)

142 | architecture | 39–59 | Sprachdispatch über &str in der Profile-Kette parallel zu Lang — plus exakte `lang_code`-Kopie in companion-app | 45 | korrigiert
143 | dead-code | 125–128 | Zwei pub-Items der i18n-Bibliothek nur von Tests genutzt | 75 | korrigiert
144 | dead-code | 135–138 | Zwei tote `pub`-Zugriffe unterhalb der 0-prod_refs-Schwelle (neu) | 80 | neu
145 | duplication | 66–72 | `companion-app` dupliziert `ui_lang` aus companion-core als `lang_of` | 95 | bestätigt
146 | duplication | 66–71 | ui_lang dreifach implementiert (core + companion-app + companion-overlay) | 70 | neu
147 | unused-export | 125–137 | Test-only pub-API in i18n.rs (insert, key_count, len, is_empty) | 50 | korrigiert
148 | unused-export | 135–137, 173–175 | Ein ungenutztes pub-Item und ein test-only pub-Item in i18n.rs (`Dictionary::is_empty`, `key_count`) | 80 | korrigiert
149 | unused-export | 135–137 | `Dictionary::is_empty` tot, `len` öffentlich ohne externen Bedarf | 85 | korrigiert

### `crates/companion-core/src/item_status.rs` (13)

150 | dead-code | 428–431 | Drei `ItemLoads`-Accessoren werden nur von Tests genutzt | 50 | korrigiert
151 | dead-code | 418–421 | `ItemLoads::has_table` ist toter Code | 94 | bestätigt
152 | dead-code | 418–421 | ItemLoads::has_table ist toter pub-Code | 95 | bestätigt
153 | duplication | 47–53 | Vierfache Abbildung „Evidenz vollständig → Ready, sonst Partial“ in item_status.rs | 80 | bestätigt
154 | duplication | 19–24 | TTL-/Backoff-Konstanten für Item-Katalog und Manifest dreifach definiert | 90 | korrigiert
155 | duplication | 74–93 | `evidence_complete_of` und `evidence_complete_of_rows` — dieselbe Evidenzregel in zwei Repräsentationen | 70 | korrigiert
156 | duplication | 506–518 | Statusbestimmung aus (stale/fallback, evidence_complete) dreifach im selben File wiederholt | 65 | neu
157 | duplication | 159–161 | failed_until_ms und meta_chain::lock_end sind identische Backoff-Funktionen | 90 | bestätigt
158 | test-obsolete | 47–53 | CatalogStatus::of_table wird nur von einem Test-Harness aufgerufen | 55 | korrigiert
159 | test-redundancy | 428–431 | Drei ItemLoads-Accessoren werden nur von Tests genutzt – nur is_running ist streichbar | 60 | korrigiert
160 | unused-export | 419–448 | Vier nur von Tests (oder gar nicht) genutzte `ItemLoads`-Zugriffe in der pub-API | 85 | korrigiert
161 | unused-export | 419–422 | Tote bzw. nur von Tests genutzte `pub`-Zugriffe in `item_status.rs` | 95 | korrigiert
162 | unused-export | 216–226 | Manifest-Accessoren recheck_at_ms/is_due nur intern genutzt; ItemReport::is_fallback ebenso | 75 | korrigiert
