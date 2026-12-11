# Ticket C-css-01

## Owned paths
- `crates/companion-app/assets/draft.css`
- `crates/companion-app/assets/jungle-tracker.css`
- `crates/companion-app/assets/loading-view.css`
- `crates/companion-app/assets/overlay-cards.css`
- `crates/companion-app/assets/profile.css`
- `crates/companion-app/assets/settings.css`
- `crates/companion-app/assets/style.css`
- `crates/companion-app/assets/terminal.css`
- `crates/companion-app/assets/themes.css`
- `crates/companion-app/assets/tokens.css`
- `crates/companion-app/assets/variants.css`
- `crates/companion-app/index.html`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-css-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-css-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (58 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/assets/draft.css` (2)

1 | duplication | 160–166 | draft.css definiert `.draft-lane-role` zweimal mit abweichendem letter-spacing; style.css-Regel vollständig überschrieben | 80 | korrigiert
2 | duplication | 199–204 | `.draft-lane-role` doppelt definiert — style.css-Regel durch draft.css wirkungslos | 90 | korrigiert

### `crates/companion-app/assets/jungle-tracker.css` (4)

3 | dead-code | 4–24 | jungle-tracker.css enthält etwa 45 Zeilen für Klassen, die im Hauptfenster nie gerendert werden | 85 | korrigiert
4 | dead-code | 4–24 | Jungle-Selektoren, die im App-DOM nie gerendert werden (nur egui-Oracle) — inkl. `gank-sighting` | 90 | korrigiert
5 | dead-code | 44 | Klasse `ov-jungler--pulse` wird gesetzt, hat aber keine CSS-Regel — Puls läuft unbedingt auf `--danger` | 92 | bestätigt
6 | duplication | 2 | jungle-tracker.css nutzt Rohfarben statt Tokens — Werte parallel in theme.rs/Golden dupliziert (nicht wertgleich!) | 85 | korrigiert

### `crates/companion-app/assets/loading-view.css` (2)

7 | dead-code | 4–6 | Tote `.lv-*`-Selektoren in loading-view.css — Markup ist stark vereinfacht | 95 | bestätigt
8 | dead-code | 4–6 | loading-view.css enthält 14 Selektoren ohne jede Verwendung | 95 | bestätigt

### `crates/companion-app/assets/overlay-cards.css` (2)

9 | dead-code | 152–168 | Klasse `preview-muted` wird erzeugt, hat aber keine CSS-Regel — zwei ItemDiff-Linien ohne Stroke | 85 | neu
10 | duplication | 87–127 | Switch-Styles dreifach definiert (style.css Basis / settings.css global / overlay-cards.css host-scoped) | 87 | bestätigt

### `crates/companion-app/assets/profile.css` (6)

11 | dead-code | 572 | profile.css:572 — `.profile-chart-wrap canvas` trifft kein Element mehr (SVG statt Canvas) | 90 | neu
12 | dead-code | 398, 401 | Tote CSS-Regeln `.md-player-detail .pd-item` und `.pd-rune.sq` in profile.css (Sammel-Finding) | 95 | bestätigt
13 | duplication | 101–108 | profile.css überschreibt viele seiner eigenen Selektoren in der „v2 finishing“-Nachschicht | 70 | bestätigt
14 | duplication | 113–114 | profile.css und style.css definieren dieselben Selektoren doppelt (History, Rang-Karten, Match-Detail) | 60 | korrigiert
15 | duplication | 12 | Von späterer Regel derselben Datei überschriebene Deklarationen in profile.css | 93 | bestätigt
16 | duplication | 620–623 | `.history-sync` — Basis in style.css, wirksame Überschreibung als Vollblock in profile.css (Finishing-Schicht) | 75 | neu

### `crates/companion-app/assets/settings.css` (3)

17 | duplication | 75–102 | Legacy-`.btn`-Block in settings.css mit nirgends definierten Variablen | 88 | korrigiert
18 | duplication | 75–102 | settings.css redefiniert `.btn` mit undefinierten Tokens und überschreibt style.css | 80 | korrigiert
19 | duplication | 11–67 | Der Switch-Rahmen steht zweimal in settings.css und overlay-cards.css | 55 | bestätigt

### `crates/companion-app/assets/style.css` (16)

20 | dead-code | 3390–3441 | Tote Modal-Innenstyles (`.modal-content`/`-header`/`-body`/`-footer` u. a.) — Markup enthält nur den Backdrop | 92 | bestätigt
21 | dead-code | 3390–3441 | Modal-Klassenblock ohne Verwendung | 92 | bestätigt
22 | dead-code | 2746–2755 | Profil-Basisregeln in style.css vollständig durch profile.css überschrieben | 85 | korrigiert
23 | dead-code | 450–451, 852–861, 1761, 2213, 2882, 302… | Tote Klassen-Sammlung `.onboarding-theme`, `.row`, `.live-rec` | 88 | korrigiert
24 | dead-code | 2442, 2456, 2984–2990 | Tote `.live-source`-Familie (2442, 2984-2990) plus tote `.live-src-btn.on`-Altregel (2456) | 85 | neu
25 | dead-code | 3785–3794 | State-Chip-Modifier `--live` und `--stale` ohne Erzeuger | 90 | bestätigt
26 | dead-code | 3453 | Doppelte `.champion-inner-tabs`-Blöcke, erste Fassung komplett überschrieben | 90 | bestätigt
27 | dead-code | 449 | Toter Selektor `.dashboard-grid > #live-card` (Rubrik in 448-449) | 88 | neu
28 | duplication | 57–62, 362, 1509–1518, 3067–3077, 3453–… | Doppelte Selektorblöcke mit sich überschreibenden Deklarationen (Zusammenführung) | 85 | korrigiert
29 | duplication | 1511–1513 | Teilweise überschriebene Deklarationen in Basisregeln (Sammelfinding) | 75 | korrigiert
30 | duplication | 1420–1438 | Doppelte `.btn`-Basisregel mit gegenläufigen Werten | 70 | korrigiert
31 | duplication | 2669–2678, 2902–2903 | Doppelter `.match-row`-Block (2669 vs. 2902) | 90 | neu
32 | frontend | 2153, 3339, 3572 | Verweise auf nie definierte Custom Properties (`--bg-card`, `--bg3`, `--text-muted`) | 90 | bestätigt
33 | frontend | 3795–3810 | Erzeugter Modifier `state-chip--success` hat keine CSS-Regel | 90 | bestätigt
34 | frontend | 2153 | Undefinierte Custom Properties in live Regeln | 85 | korrigiert
35 | quality | 387 | Mehrfach-Blöcke desselben Selektors innerhalb style.css (zusammenführbar) | 65 | korrigiert

### `crates/companion-app/assets/terminal.css` (14)

36 | architecture | 4–6 | Selektoren mit Dauer-Gating über data-theme, data-tight und data-variant | 40 | korrigiert
37 | dead-code | 129–132 | Überschriebene Rune-Auswahl-Deklarationen (rot, per !important tot) | 90 | korrigiert
38 | dead-code | 52–67 | Rote Aktiv-Rahmen und weitere rote Border-Deklarationen durch spätere Regeln überschrieben | 85 | korrigiert
39 | dead-code | 31 | Selektoren für `.modal-footer` ohne Produzenten | 85 | bestätigt
40 | dead-code | 710–712 | `body.loading-stats-active`-Regeln matchen nie, weil die Klasse nirgends gesetzt wird | 95 | bestätigt
41 | dead-code | 709–712 | Regel für `body.loading-stats-active` ist tot | 90 | bestätigt
42 | dead-code | 735 | Wirkungslose @container-Regel für `.champion-loadout` (grid-template-columns auf Flex-Container) | 90 | neu
43 | duplication | 268–306 | Selektorlisten und Pseudo-Element-Regeln mehrfach über terminal.css verteilt (jscpd-Klone) | 75 | korrigiert
44 | duplication | 56–66, 96, 100, 130–131, 390, 479 | Abgeschattete Aktiv-State- und Hover-Deklarationen in terminal.css | 85 | korrigiert
45 | duplication | 134–144 | Rang-Farbregeln doppelt (`.t-IRON` … vs. `.rank-tier.t-IRON` …) | 75 | bestätigt
46 | duplication | 208–230 | Eckmarker-Gradient zweimal identisch (jscpd-Klon) | 85 | korrigiert
47 | duplication | 220–231, 653–664 | Wiederholte Corner-Gradient-Deklaration für Rune- und Next-Buy-Marker | 82 | korrigiert
48 | duplication | 481–484 | Reduced-Motion-Block in terminal.css redundant zur globalen Regel | 45 | bestätigt
49 | frontend | 714–717 | `.champion-loadout` überschreibt das Grid von `.loadout-split`; `@container`-Regel wirkungslos | 60 | korrigiert

### `crates/companion-app/assets/themes.css` (1)

50 | dead-code | 22–28 | `.card`-Hintergrund in themes.css wird von terminal.css überschrieben | 85 | korrigiert

### `crates/companion-app/assets/tokens.css` (4)

51 | dead-code | 183–187, 216–220 | Mayhem-Tier-Tokens und -Regeln sind unter dem festen Terminal-Theme tot (CSS-seitig) | 90 | korrigiert
52 | dead-code | 20–21, 91–92, 104, 148, 155, 159, 167–1… | Kandidaten für ungenutzte Custom Properties in tokens.css/themes.css/variants.css | 60 | korrigiert
53 | dead-code | 205–216 | Mayhem-Tier-Badge-Hintergründe in tokens.css durch Terminal-Regeln überschrieben (neu) | 65 | neu
54 | dead-code | 20–21 | Ungenutzte Custom Properties im Design-Sync-Vokabular | 45 | korrigiert

### `crates/companion-app/assets/variants.css` (2)

55 | dead-code | 78–85 | `image-rendering: pixelated` in variants.css durch terminal.css überschrieben | 80 | korrigiert
56 | dead-code | 26 | Einzige nachweislich ungenutzte Custom Property ohne DS-Deckung: `--card-border-width` | 80 | korrigiert

### `crates/companion-app/index.html` (2)

57 | config | 12 | Redundantes `http-equiv`-Meta in index.html | 60 | korrigiert
58 | docs | 2–7 | Kommentar in index.html verweist auf gelöschte `ui/index.html` als Spiegel-Quelle | 90 | neu
