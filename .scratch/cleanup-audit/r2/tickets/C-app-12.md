# Ticket C-app-12

## Owned paths
- `crates/companion-app/src/settings/overlay/globals.rs`
- `crates/companion-app/src/settings/overlay/hold.rs`
- `crates/companion-app/src/settings/overlay/host.rs`
- `crates/companion-app/src/settings/overlay/illustration.rs`
- `crates/companion-app/src/settings/overlay/mod.rs`
- `crates/companion-app/src/settings/overlay/preview.rs`
- `crates/companion-app/src/settings/overlay/runtime.rs`
- `crates/companion-app/src/settings/overlay/speech.rs`
- `crates/companion-app/src/settings/overlay/web_hooks.rs`
- `crates/companion-app/src/settings/search.rs`
- `crates/companion-app/src/state.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-12.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-12.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (167 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/settings/overlay/globals.rs` (14)

1 | architecture | 116–123 | Inline-document::eval ohne benannte Konstante + Magic-Selector in Globals | 85 | korrigiert
2 | duplication | 81–140 | Drei identische Preflight-Zeilen in Globals handkopiert | 75 | korrigiert
3 | duplication | 81–138, 150–173, 199–230 | Wiederholtes Markup in `Globals` (Preflight-Zeilen ×3, Hotkey-Selects ×2, Move/Preview-Buttons ×2) | 80 | korrigiert
4 | duplication | 81–140 | Drei identische Preflight-Zeilen in globals.rs | 60 | korrigiert
5 | duplication | 81–103 | Drei fast identische Preflight-Chip-Blöcke in globals.rs | 85 | bestätigt
6 | duplication | 81–140 | Drei identische Preflight-Zeilen in `Globals` | 95 | korrigiert
7 | duplication | 84–85 | Drei Preflight-Zeilen in `Globals` wortgleich aufgebaut | 90 | bestätigt
8 | duplication | 150–173 | Paarige Aktions-Buttons (Move/Preview, Cycle Prev/Next) sind kopierte rsx!-Blöcke | 85 | neu
9 | duplication | 198–228 | Zwei fast identische Hotkey-Selects in globals.rs | 80 | bestätigt
10 | duplication | 198–212 | Die zwei Hotkey-Selects in globals.rs sind zeilenweise kopiert | 40 | neu
11 | duplication | 82–139 | Drei gleiche Preflight-Chip-Matches in globals.rs | 85 | bestätigt
12 | duplication | 198–227 | Die zwei Build-Hotkey-Selects in `Globals` sind ein kopiertes Select-Paar | 85 | korrigiert
13 | duplication | 36 | data-search-hidden-Marker wiederholt | 30 | korrigiert
14 | quality | 80–140 | Preflight-Zeilen dreimal identisch ausgeschrieben | 85 | korrigiert

### `crates/companion-app/src/settings/overlay/hold.rs` (4)

15 | architecture | 32–41 | HoldBlock liest Hold-Werte am OverlayModel vorbei und dupliziert Core-Defaults | 65 | korrigiert
16 | duplication | 31–39 | Doppelte Fallback-Defaults in hold.rs (Hold-Modus und Taste) | 85 | korrigiert
17 | duplication | 26–38 | Hold-Zeilen-Lookup und Default-Werte in der App statt als Core-Helper | 75 | korrigiert
18 | duplication | 38 | Hold-Defaults hartkodiert statt aus dem Core-Modell | 80 | korrigiert

### `crates/companion-app/src/settings/overlay/host.rs` (7)

19 | duplication | 67–71 | Sleep-Helper dreifach implementiert | 85 | korrigiert
20 | duplication | 67–71 | Sleep-Helper (`document::eval`/`setTimeout`) dreifach kopiert statt vierfach | 90 | korrigiert
21 | duplication | 67–71 | `sleep`/`sleep_ms` als `document::eval`-Skript dreimal implementiert | 85 | korrigiert
22 | duplication | 67–72 | AppHost::sleep dupliziert image::sleep_ms (und champs::sleep_ms) | 95 | korrigiert
23 | duplication | 67–72 | `OverlayHost::sleep` in host.rs dupliziert `crate::image::sleep_ms` (doc-eval setTimeout) | 95 | korrigiert
24 | duplication | 67–71 | AppHost::sleep dupliziert image::sleep_ms | 90 | bestätigt
25 | duplication | 67–71 | AppHost::sleep dupliziert crate::image::sleep_ms | 90 | korrigiert

### `crates/companion-app/src/settings/overlay/illustration.rs` (3)

26 | duplication | 53 | `illustration.rs` löst i18n-Texte einen zweiten Weg auf | 65 | korrigiert
27 | quality | 51–54 | i18n-Aufruf in illustration.rs umgeht settings::text | 50 | korrigiert
28 | quality | 53 | Illustration-Texte umgehen `settings::text` (latent unterschiedlich) | 90 | korrigiert

### `crates/companion-app/src/settings/overlay/mod.rs` (7)

29 | architecture | 15–19 | pub-Sichtbarkeit zu weit — globals/hold/illustration (und mod-Helfer) nur crate-intern genutzt | 80 | korrigiert
30 | docs | 3 | Veraltete Kommentare verweisen auf das gelöschte Verzeichnis ui/ | 85 | korrigiert
31 | docs | 3 | Kommentare verweisen auf das nicht mehr vorhandene ui/-Verzeichnis | 90 | bestätigt
32 | duplication | 71–79 | ViewCtx-Konstruktion dreifach identisch (mod.rs + runtime.rs ×2) | 85 | korrigiert
33 | duplication | 61–80 | `ViewCtx`-Bau an drei Stellen (Reader/Writer/Host) | 90 | korrigiert
34 | duplication | 70–78 | ViewCtx-Konstruktion in `read_overlay_with`, `with_ctx` (und `with_model`) dupliziert | 80 | korrigiert
35 | unused-export | 15, 16, 18, 46, 54 | Übermäßig breite `pub`-Sichtbarkeit für nur geschwisterlich genutzte Module/Komponenten | 90 | korrigiert

### `crates/companion-app/src/settings/overlay/preview.rs` (3)

36 | duplication | 153–179, 204–238 | Dupliziertes Komponenten-Zeilen- und Cycle-Button-Markup in `InlinePreview`/`HotkeyDiagram` | 60 | neu
37 | duplication | 152–178 | InlinePreview-Komponentenreihe dupliziert den Live-NextBuy-Render (gleiche Felder, gleiche Klassen) | 70 | korrigiert
38 | duplication | 197–198 | Host-Klonzeilen in HotkeyDiagram sind reine Verdrahtungs-Artefakte | 30 | neu

### `crates/companion-app/src/settings/overlay/runtime.rs` (34)

39 | architecture | 83–85 | `OverlayHandle.live_page` ist ein redundanter Spiegel mit Test-only-Accessor | 55 | korrigiert
40 | architecture | 333–335 | Triviale Wrapper ohne Mehrwert | 45 | korrigiert
41 | architecture | 911–914 | open_minimap ist eine reine Weiterreich-Funktion | 95 | korrigiert
42 | dead-code | 83–85 | `live_page`-Signal wird nur geschrieben; einziger Leser ist ein Test — und die Events werden danach nirgends mehr geleert | 80 | korrigiert
43 | dead-code | 85, 103, 145–148, 730–733 | Toter `live_page`-Spiegel: geschrieben, nie produktiv gelesen | 90 | bestätigt
44 | dead-code | 83–85 | Signal `live_page` wird gesetzt, aber in keinem Produktivcode gelesen | 75 | korrigiert
45 | dead-code | 83–85 | `live_page`-Signal wird produktiv nur geschrieben, gelesen nur im Test | 75 | korrigiert
46 | dead-code | 38–42 | `Facts.ticks` wird geschrieben, aber nie gelesen | 95 | bestätigt
47 | dead-code | 41–42, 62 | Facts.ticks wird nur gezählt, nie gelesen | 95 | bestätigt
48 | dead-code | 41–42 | `Facts.ticks` wird nur geschrieben | 90 | bestätigt
49 | dead-code | 41–42 | `Facts.ticks` wird inkrementiert, aber nirgends gelesen | 85 | neu
50 | dead-code | 35–42 | Feld `Facts.ticks` wird geschrieben, aber nie gelesen | 85 | bestätigt
51 | dead-code | 41–42, 62 | `Facts.ticks` wird nur inkrementiert, nie gelesen (write-only Zähler) | 85 | neu
52 | dead-code | 34–36 | `Facts.ticks` wird hochgezählt, aber nirgends gelesen | 90 | korrigiert
53 | duplication | 264–272, 288–296 | ViewCtx-Konstruktion dreifach kopiert (runtime ×2, mod ×1) | 95 | korrigiert
54 | duplication | 264–272 | `ViewCtx`-Aufbau dreimal kopiert (`with_ctx`, `with_model`, `read_overlay_with`) | 80 | korrigiert
55 | duplication | 264–272, 288–296 | ViewCtx-Konstruktion in der App dreifach dupliziert | 85 | korrigiert
56 | duplication | 264–272, 288–296 | `ViewCtx`-Konstruktion dreimal identisch (Tracking-Semantik bleibt getrennt) | 80 | korrigiert
57 | duplication | 264–272 | `ViewCtx` wird dreimal aus denselben Feldern gebaut | 60 | korrigiert
58 | duplication | 258–301 | ViewCtx-Konstruktion dreifach, refresh_settings doppelt | 70 | korrigiert
59 | duplication | 264–272 | Identischer `ViewCtx`-Literal in `with_ctx` und `with_model` | 60 | bestätigt
60 | duplication | 429–435 | Destrukturierung `OverlayModel { loadscreen, records, .. }` dreimal kopiert | 50 | korrigiert
61 | duplication | 428–435 | Gleiche Destrukturierung von OverlayModel (loadscreen + records) dreimal | 35 | korrigiert
62 | duplication | 264–272 | `ViewCtx`-Konstruktion in `with_ctx` und `with_model` dupliziert | 80 | korrigiert
63 | duplication | 313–317 | Zwei gleichnamige `refresh_settings` mit identischer Logik (runtime vs. events) | 90 | korrigiert
64 | duplication | 911–914 | Einzeiliger Alias `open_minimap` um `change_action(Move)` | 85 | bestätigt
65 | quality | 33, 56–69 | Manuelles `Default` für `Facts` dupliziert `#[derive(Default)]` | 95 | bestätigt
66 | quality | 37 | Facts-Default manuell statt #[derive(Default)] | 90 | bestätigt
67 | quality | 110 | Sichtbarkeit zu weit — aber nur für drei Items (Lauf 1s Liste korrigiert) | 65 | korrigiert
68 | unused-export | 146–148 | `live_page_peek()` wird nur von einem Oracle-Test benutzt; `live_page`-Signal hat keinen Produkt-Leser | 85 | korrigiert
69 | unused-export | 145–148 | `live_page_peek` wird nur vom Test benutzt | 90 | korrigiert
70 | unused-export | 145–148 | OverlayHandle::live_page_peek nur von einem Integrationstest genutzt | 80 | korrigiert
71 | unused-export | 258, 281, 313, 327, 110, 469 | Publike API breiter als die tatsächliche Nutzung (erweitert um refresh_settings, report, with_ctx) | 80 | korrigiert
72 | unused-export | 110 | Unnötig breite `pub`-Sichtbarkeit mehrerer Runtime-/Speech-/Theme-Items | 85 | korrigiert

### `crates/companion-app/src/settings/overlay/speech.rs` (1)

73 | quality | 9–13 | `speech::available` ist de-facto privat, wird aber als `pub` API geführt — Sichtbarkeit mit `PROBE_SCRIPT` gemeinsam klären | 70 | neu

### `crates/companion-app/src/settings/overlay/web_hooks.rs` (5)

74 | dead-code | 21–24, 29–35, 51–73 | Ungenutzte Web-Test-Hooks `window.jungleUi.refresh` und `I18N.getLang` — plus verwaiste `refresh_ui` | 85 | korrigiert
75 | dead-code | 21 | `window.jungleUi`-Test-Hook ohne Verbraucher — `refresh_ui` ist dann test-only | 85 | korrigiert
76 | dead-code | 21–24 | Web-Test-Hooks `window.I18N.getLang` und `window.jungleUi.refresh` ohne Konsumenten | 75 | korrigiert
77 | dead-code | 22–24 | `window.jungleUi.refresh`-Hook hat keinen Konsumenten | 75 | bestätigt
78 | test-redundancy | 3 | `OverlayCards.refresh()` ist ein No-op-Stub, den zwei Specs als wirksamen Refresh prüfen | 65 | bestätigt

### `crates/companion-app/src/settings/search.rs` (3)

79 | docs | 1–2 | Kommentare verweisen auf entfernte `ui/`-Dateien und alte Globals | 85 | korrigiert
80 | docs | 1–4 | Veraltete Modulkommentare verweisen auf gelöschtes `ui/` | 85 | korrigiert
81 | duplication | 10 | Übersetzungshelfer `settings::text` und `model::label` sind dieselbe Funktion | 70 | neu

### `crates/companion-app/src/state.rs` (86)

82 | architecture | 327–331 | Reine Weiterreich-Aliase `set_pref`, `flush_write`, `activate_tab` verdoppeln die Schreib-/Tab-Einstiegspunkte | 65 | korrigiert
83 | architecture | 566–608 | `live`-Payload wird dreimal geparst, `champ-select` typisiert geparst und wieder serialisiert | 80 | korrigiert
84 | architecture | 427–434 | Durchreich-Wrapper mit nur einem Aufrufer bzw. asymmetrischer Log-Pfad (korrigiert: Einsparung ~9 statt ~12, Confidence 55%) | 55 | korrigiert
85 | architecture | 409–434 | `flush_write` ist ein Ein-Zeilen-Weiterreicher ohne eigenen Schritt | 70 | bestätigt
86 | architecture | 580–608 | `live`-Event wird dreimal geparst — ein `Value`-Parse genügt, Typed-Parse danach | 70 | korrigiert
87 | architecture | 50–65 | `Failed` und `MemoryOnly` sind für den einzigen Leser von `StorageVerdict` ununterscheidbar | 55 | bestätigt
88 | architecture | 360–364 | `AppState::set_pref` ist ein reiner Alias von `store_set` (bestätigt; Zeilen 360–364, Ziel 366–368) | 90 | bestätigt
89 | architecture | 92–93 | storage_error dupliziert StorageVerdict::MemoryOnly | 45 | korrigiert
90 | architecture | 566–576 | Typ → `Value` → String-Schlüssel-Lesen im ChampSelect-Pfad; Live-Payload dreifach geparst (korrigiert: Einsparung ~3 Zeilen, Confidence 30%) | 30 | korrigiert
91 | architecture | 569–576 | `ChampSelectSnapshot`-Validierung als `Value`-Roundtrip — Typed-Parse ohne Re-Serialisierung | 75 | korrigiert
92 | architecture | 443–444 | Legacy-Import-Argumente werden immer leer und `false` gesendet (Migrationspfad praktisch tot) (korrigiert: Beobachtung, Seam-geschützt; Backend-Scope) | 65 | korrigiert
93 | architecture | 271–291 | `PrefStore::take_write_errors` und `WRITE_FAILURE_MESSAGE` nur noch über `flush`/`flush_errors` erreichbar — Core-Seam-Kandidat (neu, Beobachtung) | 50 | neu
94 | dead-code | 85–86 | AppState.phase und AppState.game_id sind write-only | 90 | bestätigt
95 | dead-code | 86, 120–121, 316–318, 560–563, 596–605 | Write-only Signale `phase` und `game_id` werden gesetzt, aber nirgends gelesen | 90 | bestätigt
96 | dead-code | 86 | Tote Signale `phase` und `game_id` — werden geschrieben, aber nirgends gelesen | 90 | neu
97 | dead-code | 828–841 | Toter `CheckUpdate`-Sonderzweig im Test-`FakeHost` wird von keinem Test erreicht | 85 | neu
98 | dead-code | 86 | Toter `phase`-Zustand (Signal + Getter + Schreibstelle) und ungenutzte `Default`-Impl | 85 | bestätigt
99 | dead-code | 119–121 | `AppState::game_id` ist ein nur beschriebenes Signal (korrigiert: Zeilen 119–121, 199, 598–605 bestätigt; Einsparung ~12 statt ~10 Zeilen inkl. Doku) | 90 | korrigiert
100 | dead-code | 120–121 | `AppState.game_id` wird geschrieben, aber nirgends gelesen | 85 | bestätigt
101 | dead-code | 828–839 | Zweig `CheckUpdate` im `FakeHost` ist toter Testcode | 95 | korrigiert
102 | dead-code | 120–121 | Signal `AppState.game_id` wird nur geschrieben, nie gelesen | 90 | bestätigt
103 | dead-code | 119–121 | `AppState::game_id`-Signal wird geschrieben, aber nie gelesen | 85 | bestätigt
104 | dead-code | 85–86 | `AppState::phase()` und das `phase`-Signal ohne Leser (bestätigt; Zeilen 85–86, 211, 315–318, 561–563) | 90 | bestätigt
105 | dead-code | 315–318 | `AppState::phase()`-Getter tot — und das `phase`-Signal selbst wird nirgends gelesen | 90 | korrigiert
106 | dead-code | 85–86 | Signal `AppState.phase` / Methode `phase()` wird nur geschrieben, nie gelesen | 85 | neu
107 | dead-code | 316–318, 560–563 | Totes `phase`-Signal inklusive ungenutztem Getter | 95 | bestätigt
108 | dead-code | 85–86 | `AppState::phase`-Signal und Accessor sind write-only (tot) | 90 | bestätigt
109 | dead-code | 86–87 | `AppState::phase()`-Getter und `phase`-Signal haben keinen Leser (Lauf 1 fälschlich als genutzt eingestuft) | 80 | neu
110 | dead-code | 126–130 | `impl Default for AppState` wird nirgends genutzt | 85 | bestätigt
111 | dead-code | 126–130 | Ungenutztes `impl Default for AppState` | 70 | neu
112 | dead-code | 126–130 | `impl Default for AppState` ohne einen einzigen Aufrufer | 75 | neu
113 | docs | 4 | Kommentare verweisen auf gelöschte ui/*.js und src-tauri | 85 | bestätigt
114 | docs | 2–6 | Kommentare verweisen auf gelöschte JS-Dateien (`ui/`, `storage.js`, `main.js`, `tab-router.js`) (bestätigt; 16 Stellen gezählt) | 95 | bestätigt
115 | docs | 92 | Doc-Kommentar zum Storage-Alert widerspricht Code und Testname | 80 | bestätigt
116 | docs | 4 | Veraltete Verweise auf entfernte JS-UI-Dateien in Kommentaren | 70 | korrigiert
117 | duplication | 769–792 | Test-Helfer `in_runtime` sechsmal kopiert (nicht viermal) | 90 | korrigiert
118 | duplication | 772–792 | Test-Helfer `in_runtime` sechsmal kopiert statt viermal | 95 | korrigiert
119 | duplication | 772–792 | in_runtime-Testhelfer sechsfach kopiert | 90 | bestätigt
120 | duplication | 772–789 | Identische `in_runtime`-Testhelfer sechsfach kopiert (Lauf 1 zählte fünf) | 90 | korrigiert
121 | duplication | 752–792 | Doppelte Test-Helfer in `state.rs` (`live`/`event` und `in_runtime`) | 70 | korrigiert
122 | duplication | 1332–1340 | `ViewCtx`-Literal viermal mit gleicher Feldzuordnung gebaut | 75 | neu
123 | duplication | 443–460 | Boot- und Reload-Holelogik für `storage_initialize` doppelt — ein Helfer, Fehlerarten getrennt | 85 | korrigiert
124 | duplication | 1067–1072 | Test-Helfer `event(name, payload)` doppelt, `live(payload)` ist ein Spezialfall davon | 88 | bestätigt
125 | duplication | 762–767 | Doppelte Test-Helfer und wiederholter Pin/Box-Aufbau in den Write-Tests | 60 | korrigiert
126 | duplication | 439–460 | Storage-Snapshot-Abruf in `boot_and_pump` und `reload_storage` dupliziert, mit abweichender Fehlerpolitik (bestätigt) | 70 | bestätigt
127 | duplication | 579–614 | Ein `live`-Event wird mehrfach geparst (state.rs zweimal, Overlay-Handler ein weiteres Mal) | 75 | korrigiert
128 | duplication | 443–457 | `storage_initialize`-Abruf zweimal implementiert (Boot und Reload) | 85 | bestätigt
129 | duplication | 443–451, 506–514 | `boot_and_pump` und `reload_storage` duplizieren Aufruf und Snapshot-Parsing von `storage_initialize` | 70 | bestätigt
130 | duplication | 443 | `storage_initialize`-Ladevorgang zweimal implementiert (Boot und Reload) | 85 | korrigiert
131 | duplication | 416–422, 443–445 | Storage-Command-Argumente als handgebaute `json!` statt typisierter `companion-ipc`-Structs | 85 | korrigiert
132 | duplication | 443–451 | Snapshot-Abruf in `boot_and_pump` und `reload_storage` dupliziert, Fehlerbehandlung weicht ab | 75 | korrigiert
133 | duplication | 443–460, 505–521 | Storage-Snapshot-Laden in `boot_and_pump` und `reload_storage` dupliziert | 85 | korrigiert
134 | duplication | 360–364 | `set_pref` ist ein identischer Alias von `store_set` — aber kein reines Umbenennen | 90 | korrigiert
135 | duplication | 443–451, 506–519 | Storage-Snapshot-Ladung in `boot_and_pump` und `reload_storage` dupliziert | 65 | korrigiert
136 | duplication | 443–459, 506–521 | Storage-Snapshot-Abruf in Boot und Reload doppelt — aber Parse-Fehlerbehandlung ist nicht identisch | 88 | korrigiert
137 | duplication | 427–434 | `flush_write` — einzeilige Hülle mit genau einem Aufrufer | 95 | neu
138 | duplication | 443–451 | Storage-Snapshot-Abruf in `boot_and_pump` und `reload_storage` doppelt | 65 | bestätigt
139 | duplication | 762–767 | Test-Helfer `event()`/`live()` in den App-Tests doppelt | 70 | neu
140 | duplication | 185, 412–413, 528–530, 667–669 | Overlay-Benachrichtigung nach sichtbarer Store-Änderung viermal von Hand wiederholt | 85 | korrigiert
141 | duplication | 185 | Overlay-Storage-Change-Benachrichtigung an vier Stellen von Hand gestreut | 75 | korrigiert
142 | duplication | 362–364 | `AppState::set_pref` ist ein reiner Alias von `store_set` | 90 | bestätigt
143 | performance | 581–607 | `live`-Event wird pro Tick dreimal als JSON geparst und einmal tief kopiert | 55 | korrigiert
144 | quality | 126–129, 287, 362–364, 427–435 | Dünne Wrapper, Alias und totes `Default` rund um den Schreibpfad | 95 | bestätigt
145 | quality | 160–164 | Quality-Sammel: Rc<Cell>-Umweg, doppelter storage_initialize-Aufruf, pub-Sichtbarkeit | 55 | korrigiert
146 | quality | 409–434 | `flush_mutation`/`flush_write` heißen wie Flush, reihen aber nur ein; `flush_write` ist Durchreicher | 75 | bestätigt
147 | quality | 581, 597, 608 | `live`-Payload wird pro Sekunde dreimal vollständig geparst | 80 | korrigiert
148 | quality | 450–458, 505–518 | Boot akzeptiert einen kaputten Storage-Snapshot still als „Initialised“, Reload-Pfad behandelt ihn als Fehler | 90 | bestätigt
149 | quality | 578–608 | Live-Payload wird pro Tick dreimal geparst | 60 | korrigiert
150 | quality | 161–163 | `Rc<Cell<Signal>>`-Wrapper im Settle-Hook ohne Notwendigkeit (korrigiert: Confidence 40%, Risiko mittel) | 40 | korrigiert
151 | quality | 162–163 | Wrapper `Rc<Cell<Signal>>` im Settle-Closure ist unnötig | 70 | korrigiert
152 | quality | 161–163 | `Rc<Cell<Signal>>`-Wrapper im Settle-Closure sind unnötig | 45 | korrigiert
153 | quality | 287 | `flush_errors` ist `pub`, wird aber nur innerhalb der Datei genutzt | 80 | bestätigt
154 | quality | 411–413, 185, 529–531, 667–669 | `overlay.storage_changed` feuert für jede einzelne Mutation, auch für overlay-fremde Keys und ungebundene Karten | 70 | korrigiert
155 | quality | 541, 560, 611, 617, 623, 633, 650 | Parse-Fehler der niederfrequenten Events werden kommentarlos verschluckt | 55 | korrigiert
156 | quality | 449–454 | Malformed Snapshot beim Boot wird still zu leerem Store, Verdikt bleibt „ready" | 30 | korrigiert
157 | quality | 541 | Unparsbare Events werden in den meisten Handlern still verworfen, ChampSelect dagegen geloggt | 35 | korrigiert
158 | test-obsolete | 828–840 | Toter CheckUpdate-Zweig im Test-Fake und tautologischer Update-Badge-Test | 90 | korrigiert
159 | test-obsolete | 1484–1498 | Test `a_newer_release_reaches_the_update_badge` prüft nur Signal-Set/Get | 85 | korrigiert
160 | test-obsolete | 1483–1498 | Test `a_newer_release_reaches_the_update_badge` prüft nur sich selbst (Signal setzen → Signal lesen) | 85 | bestätigt
161 | test-redundancy | 772–790 | Test-Helfer `in_runtime` sechsmal dupliziert; `FakeHost`-Varianten nur im Poll-Muster ähnlich — Beobachtung mit Konsolidierungsvorschlag | 65 | korrigiert
162 | test-redundancy | 1471–1482 | Zwei Tests ohne eigenen Aussagewert (ehem. Lauf-1-F5, korrigiert) | 75 | korrigiert
163 | test-redundancy | 1470–1481 | Test `the_fullscreen_hint_shows_the_badge_and_modal` ist Teilmenge eines anderen Tests | 80 | bestätigt
164 | test-redundancy | 1470–1481 | Test `the_fullscreen_hint_shows_the_badge_and_modal` dupliziert eine Assertion des Overlay-Ordnungstests | 80 | bestätigt
165 | test-redundancy | 1470–1481 | Test `the_fullscreen_hint_shows_the_badge_and_modal` ist Teilmenge anderer Tests | 75 | korrigiert
166 | unused-export | 287 | `pub`-Items nur modulintern oder gar nicht genutzt — Sichtbarkeit senken, `Default`-Impl streichen | 90 | korrigiert
167 | unused-export | 287–291, 267, 327, 403, 505 | `flush_errors` ist `pub`, wird aber nur dateilokal gebraucht; vier weitere Helfer mit je einem Aufrufer sind breiter als nötig `pub` | 80 | korrigiert
