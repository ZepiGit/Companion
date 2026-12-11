# Ticket A-core-10

## Owned paths
- `crates/companion-core/src/overlay_cards/preflight.rs`
- `crates/companion-core/src/overlay_cards/preview.rs`
- `crates/companion-core/src/overlay_cards/registry.rs`
- `crates/companion-core/src/overlay_cards/relic.rs`
- `crates/companion-core/src/overlay_control.rs`
- `crates/companion-core/src/pet.rs`
- `crates/companion-core/src/prefs.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-10.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-10.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (161 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/overlay_cards/preflight.rs` (4)

1 | quality | 10–15 | JS-Port-Artefakt `Option<count>` mit Literal `"undefined"` in der Preflight-Zeile | 75 | korrigiert
2 | quality | 14–16 | `Row::count` als `Option` mit „undefined“-Fallback, der nie sichtbar wird | 45 | korrigiert
3 | quality | 15 | Row.count-Option mit wirkungslosem "undefined"-Fallback (Beobachtung) | 50 | korrigiert
4 | unused-export | 12 | `Row.warn`, `Row.key` und `Preflight.will_show` unnötig `pub` | 90 | neu

### `crates/companion-core/src/overlay_cards/preview.rs` (41)

5 | architecture | 57–68 | Mehrstufige Zeilen-Typ-Kette für eine Komponenten-Zeile | 35 | korrigiert
6 | architecture | 33 | Überbreite `pub`-Sichtbarkeit — Lauf-1-Einschätzung zu weit; nur ein schmaler Rest ist reduzierbar | 70 | korrigiert
7 | dead-code | 470 | Totes Feld `PaintedPreview::sample`, toter Accessor `PreviewState::page()` und ungenutzter Rückgabewert von `cycle()` | 92 | bestätigt
8 | dead-code | 165–167 | Sammel-Finding: ungelesener Accessor und ungelesenes Feld | 90 | bestätigt
9 | dead-code | 165–167 | `PreviewState::page()` ohne Aufrufer | 88 | bestätigt
10 | dead-code | 165–167 | Tote Methode `PreviewState::page()` | 95 | korrigiert
11 | dead-code | 470 | Write-only Feld `PaintedPreview.sample` | 92 | bestätigt
12 | dead-code | 165–167 | `PreviewState::page()` hat keinen Aufrufer | 90 | bestätigt
13 | dead-code | 470 | Feld `PaintedPreview::sample` wird gesetzt, aber nirgends gelesen | 95 | bestätigt
14 | dead-code | 470 | `PaintedPreview.sample` wird gesetzt, aber nie gelesen | 90 | neu
15 | docs | 1–4 | Veraltete Verweise auf entferntes `ui/main.js` | 70 | korrigiert
16 | duplication | 403–441 | `truthy` gesichert dupliziert; `icon_url` nur über neuen gemeinsamen `ItemDb`-Helper deduplizierbar | 85 | korrigiert
17 | duplication | 29 | Item-Icon-URL-Kette in preview.rs dupliziert Assets-Logik (Fallback-Ketten weichen ab) | 55 | korrigiert
18 | duplication | 414–438 | Item-Icon-URL in vier Varianten mit abweichender Semantik | 65 | korrigiert
19 | duplication | 24 | Item-Icon-URL-Bau (`icon_url`) dreifach implementiert statt `Assets::icon_url \|\| item_icon_url` | 70 | korrigiert
20 | duplication | 413–438 | Item-Icon-URL-Kette in drei Varianten | 60 | korrigiert
21 | duplication | 414–439 | Item-Icon-URL dreifach implementiert (preview/next_buy/assets_url) mit abweichender Semantik | 80 | korrigiert
22 | duplication | 246–250 | Prozent-/Gesamt-/Fehlbetrag-Rechnung (Gold-Anteil) kopiert inkl. `live_board/next_buy` | 80 | korrigiert
23 | duplication | 540–552 | Komponenten-Zeile (Status + Prozentbalken) in zwei Ansichten doppelt | 80 | korrigiert
24 | duplication | 403–411 | Lokale Kopie von `truthy` statt `builds_model::truthy` | 92 | korrigiert
25 | duplication | 403–411 | `truthy` in preview.rs ist eine exakte Kopie von `builds_model::truthy` | 95 | bestätigt
26 | duplication | 402–411 | `truthy` in preview.rs ist exakte Kopie von `builds_model::truthy` | 90 | bestätigt
27 | duplication | 403–411 | Lokale `truthy()`-Kopie in `preview.rs` dupliziert `builds_model::truthy` | 95 | korrigiert
28 | duplication | 403–411 | Private `truthy`-Kopie statt `builds_model::truthy` | 95 | bestätigt
29 | duplication | 403–410 | JS-`truthiness` lokal dupliziert statt `builds_model::truthy` / `rec_model::truthy` | 95 | korrigiert
30 | duplication | 366–368 | `legal` und `favorite_name` duplizieren vorhandene Helfer in Nachbarmodulen | 80 | neu
31 | duplication | 252–270 | `live_build` und `settings_build` sind derselbe Wrapper mit anderer Champion-Quelle | 60 | neu
32 | duplication | 403–409 | `truthy` ist ein Duplikat von `builds_model::truthy` | 95 | korrigiert
33 | duplication | 390–401 | Favoriten-Lookup in preview.rs dupliziert `builds_model::favorite_index` | 65 | bestätigt
34 | duplication | 391–401 | Favoriten-Build-Lookup mehrfach implementiert | 45 | korrigiert
35 | duplication | 391–401 | `favorite_name` liest denselben Builds-Container wie `live_board::panel::favorite_build` erneut — Copy der Lookup-Kette | 85 | korrigiert
36 | duplication | 393–401 | `favorite_name` dupliziert `live_board::panel::favorite_build` | 70 | korrigiert
37 | duplication | 29 | Weitere Kopien kleiner Helfer: `legal` und CDN-Konstante | 85 | bestätigt
38 | duplication | 346–360 | Hold-Key-Default `"Tab"` lokal in `target_of` nachgebaut statt über `HoldConfig`-Default | 90 | bestätigt
39 | duplication | 366–368 | `legal()`-Helfer dupliziert vorhandenes `ItemDb::item_allowed(…, Purpose::Target)` / identisch in `live_board/next_buy` | 95 | korrigiert
40 | duplication | 366–368 | `legal()` ist ein Wrapper für `ItemDb::item_allowed` | 95 | bestätigt
41 | duplication | 366–368 | `legal()`-Hilfsfunktion exakt doppelt in preview.rs und live_board/next_buy.rs (von Lauf 1 übersehen) | 85 | neu
42 | duplication | 29 | Item-Icon-URL-Logik dreifach, CDN-Konstante dupliziert | 35 | korrigiert
43 | unused-export | 165–167 | Toter pub-Zugriff `PreviewState::page()` ohne Produkt- oder Testnutzer; `PaintedPreview::sample` nur gesetzt, nie gelesen | 95 | bestätigt
44 | unused-export | 165–168 | `PreviewState::page()` hat keinen Aufrufer | 95 | bestätigt
45 | unused-export | 165–167 | `PreviewState::page()` hat keinen Aufrufer | 85 | neu

### `crates/companion-core/src/overlay_cards/registry.rs` (19)

46 | architecture | 88–91 | `CardDef::has_details()` ist konstant `true` | 85 | bestätigt
47 | dead-code | 89–92 | Nur-testgenutzte `pub`-Helfer ohne Produkt-Aufrufer (`has_details`, `storage_switch`, `valid_snapshot`, `highwater`) | 80 | korrigiert
48 | dead-code | 272–278 | Test-only Helfer im Produktmodul (`storage_switch`, `RelicState::highwater`) | 70 | korrigiert
49 | dead-code | 409–410 | `Proxy.target_id` wird nirgends gelesen — totes Datenfeld der Fullscreen-Karte | 85 | neu
50 | dead-code | 409–410 | `Proxy::target_id` wird nirgends gelesen | 90 | korrigiert
51 | dead-code | 409–410 | `Proxy.target_id` wird nie gelesen | 80 | bestätigt
52 | dead-code | 410 | `Proxy::target_id` wird nirgends gelesen | 80 | neu
53 | duplication | 118–265 | Panel-IDs und Titel-Keys in drei Tabellen (CARDS, HOLD_ROWS, OVERLAY_PANELS) — Ableitung möglich, aber nicht verlustfrei | 55 | korrigiert
54 | duplication | 282–288 | `read_switch`-Regel wird an wenigen Stellen inline paraphrasiert statt gerufen | 45 | korrigiert
55 | test-redundancy | 88–91 | `CardDef::has_details()` ist konstant `true` und nur in einer Test-Zählung genutzt | 90 | bestätigt
56 | test-redundancy | 88–91 | `CardDef::has_details()` ist konstant `true`, nur ein Tautologie-Test nutzt es | 82 | bestätigt
57 | test-redundancy | 88–91 | `has_details()` ist konstant `true` — Tautologie-Assertion im Test | 80 | bestätigt
58 | unused-export | 89–92 | Sammel-Finding: test-only / nur dateiintern benutzte `pub`-Helfer in `registry.rs` und `relic.rs` | 85 | korrigiert
59 | unused-export | 89–92, 273–278 | Nur von Tests genutzte pub-Helfer in registry.rs und relic.rs (`has_details`, `storage_switch`, `highwater`) | 75 | korrigiert
60 | unused-export | 272–278 | `registry::storage_switch()` wird nur von einem Test genutzt, die Produktion matcht `Source::Storage` selbst | 75 | bestätigt
61 | unused-export | 272–278 | `storage_switch()` wird nur vom Test benutzt | 80 | bestätigt
62 | unused-export | 273–278 | `storage_switch` ist eine reine Test-Hilfs-API ohne Produktaufrufer | 90 | bestätigt
63 | unused-export | 89–92 | `CardDef::has_details` wird nur vom Test gezählt, nie vom Produkt | 90 | bestätigt
64 | unused-export | 272–278 | `storage_switch` nur im Test verwendet | 70 | korrigiert

### `crates/companion-core/src/overlay_cards/relic.rs` (15)

65 | duplication | 68–105 | Gesamte Relic-Snapshot-Validierung doppelt — `valid_snapshot` (core) vs. `accepted_relic_revision` (companion-overlay) | 70 | neu
66 | duplication | 68–102 | `validRelicSnapshot` zweimal implementiert — Core und Overlay-Prozess — mit divergierender Strenge | 85 | korrigiert
67 | duplication | 68–105 | Relikt-Snapshot-Validierung (`validRelicSnapshot`) zweimal implementiert, Core gegen Overlay-Shell | 60 | neu
68 | duplication | 68–102 | Relic-Snapshot-Validierung (`validRelicSnapshot`) in zwei Crates mit unterschiedlicher Strenge | 60 | korrigiert
69 | duplication | 15–21 | Relic-Validator und Highwater-Guard existieren doppelt (core vs. companion-overlay, unterschiedliche Strenge) | 45 | korrigiert
70 | duplication | 26–27 | `Number.MAX_SAFE_INTEGER`-Prüfung an über vierzehn Stellen der Core kopiert (nicht acht) | 60 | korrigiert
71 | duplication | 26–27 | (neu): Safe-Integer-Prüfung dreimal implementiert — zwei Stellen im Scope, eine im Schwester-Shard | 65 | neu
72 | duplication | 26–27 | `MAX_SAFE_INTEGER`-Literal in companion-core vielfach dupliziert (nicht nur viermal) | 70 | korrigiert
73 | duplication | 92, 100, 68 | Relic-Konstanten (`heal:1..4`, `wiki-beam-2.5s`) in relic.rs als Literale dupliziert — `valid_snapshot` zudem unnötig pub | 85 | korrigiert
74 | unused-export | 160–163 | `RelicState::highwater()` wird nur vom Golden-Test gelesen | 80 | neu
75 | unused-export | 161–163 | `RelicState::highwater` ist eine reine Test-API | 80 | bestätigt
76 | unused-export | 65–68 | `valid_snapshot` ist `pub`, wird aber nur innerhalb von relic.rs genutzt | 90 | bestätigt
77 | unused-export | 68 | `relic::valid_snapshot` ist `pub`, wird aber nur datei-intern gebraucht | 90 | bestätigt
78 | unused-export | 65–102 | Nur-test- bzw. nur-intern genutzte `pub`-Items in relic.rs — `valid_snapshot` privatisierbar, `highwater` nur über Test-Umbau entfernbar | 50 | korrigiert
79 | unused-export | 68 | `valid_snapshot` ist `pub`, wird aber nur in der eigenen Datei benutzt | 85 | bestätigt

### `crates/companion-core/src/overlay_control.rs` (13)

80 | architecture | 15–22 | Drei OverlayControl-Typen für denselben Draht-Zustand (core, ipc, backend) | 75 | korrigiert
81 | architecture | 186–188 | `emissions()`-Zähler ist zugleich Produkt-Sensor und Golden-Zähler — zwei Rollen, ein Feld | 70 | bestätigt
82 | dead-code | 165–167 | `dispose()`/`is_disposed()` — JS-Lebenszyklus ohne Produkt-Aufrufer (aber `disposed`-Feld ist intern aktiv) | 85 | korrigiert
83 | dead-code | 165–167, 190–192 | `dispose()`/`is_disposed()` in OverlayControl ohne Produktaufrufer | 85 | korrigiert
84 | dead-code | 165–167 | `OverlayControl::dispose` / `is_disposed` werden produktiv nie aufgerufen | 80 | korrigiert
85 | dead-code | 189–192 | `OverlayControl::is_disposed` ohne Aufrufer | 92 | bestätigt
86 | dead-code | 190–192 | `OverlayControl::is_disposed` ohne Aufrufer | 95 | bestätigt
87 | dead-code | 190–192 | `OverlayControl::is_disposed()` hat keine einzige Referenz | 92 | korrigiert
88 | dead-code | 190–192 | `OverlayControl::is_disposed()` ist tot — aber `dispose()` selbst ist produktiv ungerufen (nur Golden-Replay) | 92 | korrigiert
89 | duplication | 17–23 | Drei Structs für denselben Draht-Snapshot `{enabled, revision}` — Core, Backend, IPC | 55 | korrigiert
90 | duplication | 40–42, 75 | Safe-Integer-Prüfung (2^53−1) mehrfach implementiert — vorhandener `js_safe_integer`-Helfer wird von den Scope-Dateien nicht genutzt | 75 | korrigiert
91 | duplication | 39–42 | `Number.isSafeInteger`-Prüfung und Grenze `2^53-1` an ~17 Stellen mehrfach implementiert | 65 | korrigiert
92 | unused-export | 189–192 | `OverlayControl::is_disposed` hat repo-weit keinen einzigen Aufrufer | 95 | bestätigt

### `crates/companion-core/src/pet.rs` (42)

93 | architecture | 1–1411 | Fünf fachliche Bausteine in einer 1998-Zeilen-Datei | 70 | bestätigt
94 | dead-code | 1087–1110 | `grass_after`, `second_offer`, `hour_override`, `anim_restored_keeps_reduce` sind produktiv tote Spiegel der JS-Maschine | 75 | korrigiert
95 | dead-code | 1087–1109 | Gras- und Zweitangebot-Helfer (`grass_after`, `second_offer`, `Tufts`, `meals_after_two_offers`) sind nur Test-Oracles | 65 | korrigiert
96 | dead-code | 1092–1098, 1111–1118, 1152–1156 | Test-only Rust-Spiegel der JS-Logik ohne Produktaufrufer | 65 | korrigiert
97 | dead-code | 5 | Grid.quiet wird in der Produktion berechnet, aber nie gelesen | 80 | korrigiert
98 | dead-code | 889–894, 813–821 | next_gesture und Gesture::name sind nur für Tests da | 90 | bestätigt
99 | dead-code | 1111–1118 | `hour_override` ist nur ein Test-Duplikat der JS-Logik | 75 | korrigiert
100 | dead-code | 430–455 | `transforms` nimmt `previous` an, das in der Produktion immer `None` ist, und `keep()` ist wirkungslos | 95 | korrigiert
101 | dead-code | 1085–1108 | second_offer/Tufts nur über App-Testhelfer erreicht, kein Produktaufrufer | 90 | neu
102 | dead-code | 432–456 | transforms-Parameter `previous` und keep-Zweig werden nie mit Some aufgerufen | 85 | neu
103 | dead-code | 432–455 | `transforms` trägt einen nie genutzten `Some`-Zweig samt `keep`-Helfer | 90 | korrigiert
104 | dead-code | 432–456 | `transforms()`-Parameter `previous` und `keep()` sind produktiv tot | 95 | korrigiert
105 | dead-code | 1152–1156 | `anim_restored_keeps_reduce` ist ein Test-Oracle für eine Regel, die im Produkt durch Konstruktion gilt, und parst JSON per Substring | 70 | korrigiert
106 | duplication | 182–208 | Achter-Nachbarschaftsschleife in astar und largest_region dupliziert | 70 | bestätigt
107 | duplication | 148–281 | Duplizierte 8-Nachbarschafts-Logik in `astar` und `largest_region`; dupliziertes URL-Parsing in `hour_override`/`pet_off` | 80 | korrigiert
108 | duplication | 188–215, 302–327 | Nachbarschafts- und Diagonalregel in A* und Largest-Region zusammenführen | 92 | korrigiert
109 | duplication | 432–455 | `transforms`-Previous-Zweig und `keep()` sind ohne Aufrufer tot | 95 | bestätigt
110 | duplication | 188–219, 302–327 | Nachbarschaftsschleife mit Diagonalregel doppelt in A* und largest_region | 85 | bestätigt
111 | duplication | 348–356 | Testlokale cell_of-Kopien duplizieren pet::cell_of | 85 | neu
112 | duplication | 188–210 | Die 8-Nachbarn-Schleife mit Diagonal-Eckregel ist in `astar` und `largest_region` doppelt implementiert | 60 | korrigiert
113 | duplication | 54–93 | Footprint-Abfragen und Ankerformel in Grid::build wiederholt | 40 | korrigiert
114 | duplication | 57–90 | `Grid::build` berechnet dreimal fast identische Flächenabfragen | 45 | bestätigt
115 | duplication | 348–356 | Test-Helfer cell_of dupliziert pub fn cell_of | 90 | korrigiert
116 | duplication | 202–209, 316–323 | Die Diagonal-Ecken-Regel ist in `astar` und `largest_region` wortgleich dupliziert | 92 | korrigiert
117 | duplication | 1111–1121, 1388–1396 | Query-Parsing (`hour_override`/`pet_off`) dupliziert dieselbe Split-Logik zweimal | 85 | korrigiert
118 | duplication | 1113–1119, 1390–1395 | Zwei handgeschriebene Query-Parser in `pet.rs` auf einen gemeinsamen Kern stellen | 65 | korrigiert
119 | duplication | 36–39, 123–126 | Zellbereichs-Umrechnung doppelt in Grid::build und area | 85 | korrigiert
120 | quality | 1123–1149 | Drawing kopiert fünf Settings-Flags, die produktiv niemand liest | 75 | neu
121 | quality | 562–564, 585, 641–643 | Stride::Walk1 und Stride::Walk3 erzeugen dieselben Beine wie Stand | 80 | korrigiert
122 | quality | 687–714 | `frame()` baut die `box-shadow`-Liste pro Tick neu, obwohl es nur ~22 Schlüssel gibt | 60 | bestätigt
123 | test-obsolete | 1087–1110 | Rust-Zwillinge des Haustier-Automaten ohne Produktaufrufer (grass_after, second_offer/Tufts, hour_override, anim_restored_keeps_reduce) | 85 | korrigiert
124 | test-redundancy | 135–137 | Test-only-Helfer im Produkt-API: `next_gesture`, `Gesture::name`, `may_measure` | 75 | korrigiert
125 | test-redundancy | 813–820 | Test-only pub-Helfer next_gesture und Gesture::name | 85 | bestätigt
126 | test-redundancy | 889–894 | `next_gesture` und `Gesture::name` werden nur von Tests benutzt | 90 | korrigiert
127 | unused-export | 1087–1119, 1151–1156 | Test-only Re-Exports und Helfer um `grass_after`/`second_offer`/`anim_restored_keeps_reduce`/`hour_override` entkoppeln | 82 | korrigiert
128 | unused-export | 1123–1150 | Felder `bubbles/e1/e4/e6/horizon` von `Drawing` werden produktiv nie gelesen | 90 | korrigiert
129 | unused-export | 889–894 | `next_gesture` ist ein ungenutzter Einzeiler-Shorthand um `GestureDraw::next` | 90 | neu
130 | unused-export | 889–894 | `next_gesture` ist ein produktiv ungenutztes Shorthand über `GestureDraw` – nur Inline-Tests | 95 | bestätigt
131 | unused-export | 359, 792, 759, 814, 829, 840, 1222, 1286 | Sammel-Finding – mehrere pub-Items sind nur dateiintern/testintern gebraucht (Sichtbarkeit > nötig) | 85 | korrigiert
132 | unused-export | 359 | Pub-Items nur innerhalb des Moduls oder nur von Tests genutzt (Sichtbarkeit zu weit) | 60 | korrigiert
133 | unused-export | 359 | `pub`-Sichtbarkeit ohne externen Konsumenten (erweitert um `IdleFrame`, `stands`, `roam_cells`) | 85 | korrigiert
134 | unused-export | 359 | `pub`-Items werden nur innerhalb von pet.rs genutzt (inkl. zwei von Lauf 1 übersehener) | 90 | korrigiert

### `crates/companion-core/src/prefs.rs` (27)

135 | architecture | 188–197 | Wire-Formen `RemoteChange`/`WriteCommand` duplizieren die IPC-Wahrheit — Zusammenführung nur Richtung core→ipc möglich | 65 | korrigiert
136 | dead-code | 221–225 | Ungenutzte Alias- und Re-Export-Typen in prefs.rs sowie `WriteCommand::key` | 80 | bestätigt
137 | dead-code | 594–604 | `BuildHotkeys::sanitized_for_write` ohne Produktaufruf – wortgleich zu `normalized` | 90 | korrigiert
138 | dead-code | 221–225 | Ungenutzte Schreib-Helfer `set_bool`, `set_json` und `WriteCommand::key` | 85 | korrigiert
139 | dead-code | 332–335 | `PrefStore::set_bool` und `set_json` ohne Produktionsaufrufer, Schalter-Kodierung „1“/„0“ außerhalb dupliziert | 80 | bestätigt
140 | duplication | 617–662 | Hold-Logik doppelt, `itemdiff`-Ausnahme nur in einer Kopie (Verhaltensdivergenz) | 85 | bestätigt
141 | duplication | 609–663 | Zwei konkurrierende Hold-Systeme (`HoldConfig`/`hold_config_for`) in companion-core | 85 | bestätigt
142 | duplication | 621–662 | Zwei `hold_config_for`/`HoldConfig`-Implementierungen mit abweichender itemdiff-Regel | 75 | korrigiert
143 | duplication | 577–590 | BuildHotkeys-Normalisierung in einer dritten Kopie (neu) | 85 | neu
144 | duplication | 609–661 | Zwei `hold_config_for`-Implementierungen mit divergierender `itemdiff`-Regel und zwei `HoldConfig`-Typen | 85 | korrigiert
145 | duplication | 578–605 | BuildHotkeys-Normalisierung mehrfach implementiert, `sanitized_for_write` ohne Produktnutzer | 88 | korrigiert
146 | duplication | 570–606 | BuildHotkeys-Normalisierung mehrfach implementiert — und `normalized()` ≡ `sanitized_for_write()` | 85 | korrigiert
147 | duplication | 592–604 | `BuildHotkeys::sanitized_for_write` nur in Tests, Ausgabe identisch zu `normalized` | 92 | bestätigt
148 | duplication | 577–590 | Doppelte BuildHotkeys-Parser mit identischer Regel | 85 | korrigiert
149 | duplication | 664–672 | Doppelte `PanelPos`-Struktur und ungenutzter Alias `OverlayPanelPositions` | 90 | bestätigt
150 | duplication | 678–683 | `RelicTrackerSettings` — dritte Darstellung derselben Wire-Form `{"enabled":bool}` | 85 | korrigiert
151 | duplication | 678–683 | `RelicTrackerSettings` nur in Tests, Backend hat eigene Config, Overlay-Store liest `enabled` ad hoc | 75 | korrigiert
152 | duplication | 342–352 | Zwei Parsarten für denselben Key `overlayOpacity_v1` mit divergierender Semantik | 75 | korrigiert
153 | duplication | 112–115 | `keys::rec_elem` dupliziert `rec_model::element_key` bytegleich | 95 | bestätigt
154 | duplication | 112–115 | `keys::rec_elem` nur in Tests, Produktion baut den gleichen Key in `rec_model::visibility` | 85 | korrigiert
155 | duplication | 112–115 | `recElem_`-Key-Bau dreimal, der `prefs`-Helfer wird im Produkt nicht benutzt | 95 | korrigiert
156 | duplication | 112–115 | Drei übereinstimmende `recElem_<elem>_v1`-Builder; `keys::rec_elem` ohne Produktaufruf | 90 | korrigiert
157 | quality | 324–330 | Schalterlesen per `Some("0")`/`Some("1")` statt `get_bool` | 40 | korrigiert
158 | unused-export | 212–225 | Sammel-Finding — nur von Tests genutzte bzw. ungenutzte prefs-Exporte (inkl. `WriteCommand::key`) | 90 | korrigiert
159 | unused-export | 221–226 | Test-only Helfer `set_bool`, `set_json` und `WriteCommand::key()` ohne Produktaufrufer | 85 | korrigiert
160 | unused-export | 664–688 | Unbenutzte bzw. nur testgenutzte Storage-Formen am Ende von prefs.rs (PanelPos-Duplikat, tote Aliase, RelicTrackerSettings, LoadingCalibration-Re-Export) | 90 | bestätigt
161 | unused-export | 664–688 | Ungenutzte Typ-Aliasse, `PanelPos`-Duplikat und `LoadingCalibration`-Re-Export | 85 | korrigiert
