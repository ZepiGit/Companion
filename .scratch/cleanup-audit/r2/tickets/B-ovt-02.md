# Ticket B-ovt-02

## Owned paths
- `crates/companion-overlay/tests/panel_item_diff.rs`
- `crates/companion-overlay/tests/panel_jungle_route.rs`
- `crates/companion-overlay/tests/panel_jungler.rs`
- `crates/companion-overlay/tests/panel_loadscreen.rs`
- `crates/companion-overlay/tests/panel_minimap_layer.rs`
- `crates/companion-overlay/tests/panel_next_buy.rs`
- `crates/companion-overlay/tests/panel_skills.rs`
- `crates/companion-overlay/tests/panel_timers.rs`
- `crates/companion-overlay/tests/panel_wards.rs`
- `crates/companion-overlay/tests/scenarios.rs`
- `crates/companion-overlay/tests/smoke.rs`
- `crates/companion-overlay/tests/snapshot.rs`
- `crates/companion-overlay/tests/store.rs`
- `crates/companion-overlay/tests/system_fonts.rs`
- `crates/companion-overlay/tests/theme.rs`
- `crates/companion-overlay/tests/window.rs`
- `crates/companion-overlay/tests/writes.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-ovt-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-ovt-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (119 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-overlay/tests/panel_item_diff.rs` (4)

1 | docs | 1–326 | Doku verweist auf panel_item_diff-Tests, die es nicht gibt (und großteils nicht geben kann) | 90 | korrigiert
2 | duplication | 10–25 | Fixture-Board in panel_item_diff.rs dupliziert das Backend-Testfixture (jscpd 17 Zeilen) | 80 | korrigiert
3 | duplication | 10–25 | Geometrie-Fixture in panel_item_diff.rs dupliziert scoreboard_probe.rs | 60 | korrigiert
4 | test-redundancy | 255–266 | compact_numbers- und delta-Tests prüfen überlappend die Zahlenformatierung | 65 | korrigiert

### `crates/companion-overlay/tests/panel_jungle_route.rs` (12)

5 | dead-code | 44–48 | Toter Zweig `op["check"] == false` im Golden-Replay | 85 | bestätigt
6 | docs | 5 | Kommentare verweisen auf gelöschte Quellen und auf falsche Golden-Pfade | 90 | korrigiert
7 | duplication | 511–559 | Zwei Snapshot-Helfer derselben Datei wiederholen denselben Harness-Aufbau | 70 | neu
8 | duplication | 509–526 | jscpd-Klon — Snapshot-Harness-Bau und GAME-Konstante mehrfach dupliziert | 80 | korrigiert
9 | duplication | 508–559 | Snapshot-Harness-Bausteine und GAME-Konstante in drei Dateien kopiert | 65 | korrigiert
10 | quality | 361–408 | Zeilenlisten doppelt, Korea-Test lädt den Fall zweimal | 65 | korrigiert
11 | test-redundancy | 74–99 | Stale-Antwort-Handtest doppelt zum Golden-Replay (beide Varianten) | 88 | korrigiert
12 | test-redundancy | 112–126 | Sprach-Handtest ist schwächeres Duplikat der Golden-Fälle language-xx/-de | 90 | bestätigt
13 | test-redundancy | 204–206, 697–707 | Logisch redundante Schluss-Asserts (Farbtest + Minimap-Publish) | 90 | korrigiert
14 | test-redundancy | 112–125 | Sprach-Test ist im Golden-Replay bereits exakt enthalten | 55 | korrigiert
15 | test-redundancy | 100–111 | Sessionwechsel-Handtest exakt durch Golden-Fall abgedeckt | 85 | korrigiert
16 | test-redundancy | 404–408 | Rot-Shelltest — CampId-Re-Asserts doppeln das Golden, gemalte Zeilen sind mit Blau identisch | 70 | korrigiert

### `crates/companion-overlay/tests/panel_jungler.rs` (10)

17 | duplication | 823–839, 1302–1321 | Zwei fast identische Harness-Helfer (`painted_boxes` / `card_panel_size`) zu einer Geometrie-Hilfe vereinen | 85 | bestätigt
18 | duplication | 511–537 | Die zwei Stillstands-Szenarien in `the_card_asks_for_frames_only_while_something_moves` sind wortgleich aufgebaut | 85 | bestätigt
19 | quality | 919, 949, 756 | Toter Code in der Testdatei: ungenutzte `theme`-Variable mit `let _ = theme;` und No-op-Arithmetik `- 13.0 + 13.0` | 95 | bestätigt
20 | quality | 919 | Ungenutzte Variable `theme` im Breiten-Test | 95 | bestätigt
21 | quality | 27 | Verworfenes Ergebnis von `run.draws_json()` mit Seiteneffekt | 40 | korrigiert
22 | quality | 756 | Wirkungsloser Ausdruck `- 13.0 + 13.0` in `relations()` | 90 | bestätigt
23 | quality | 209–213 | Testnamen passen nicht zu den Assertions | 65 | korrigiert
24 | test-redundancy | 550–570 | `the_glow_follows_the_clock_at_every_frame` ist weitgehend durch `the_pulse_begins_where_the_page_built_the_card`, `animations_switched_back_on_begin_at_their_first_keyframe` und… | 65 | korrigiert
25 | test-redundancy | 1325–1346, 1363–1383 | `a_game_that_is_already_running_shows_its_card_without_a_later_publication` und `a_tracker_that_has_not_answered_yet_paints_no_card_and_asks_once` sind Phasen einer Lebenslinie | 70 | korrigiert
26 | test-redundancy | 538–549 | `a_glowing_card_asks_for_thirty_frames_a_second` in `the_card_asks_for_frames_only_while_something_moves` falten statt eigenem Rig | 70 | korrigiert

### `crates/companion-overlay/tests/panel_loadscreen.rs` (12)

27 | docs | 1 | Veraltete Verweise auf entfernte Webview-Quellen und nicht mehr existierende Spec-Dateien | 90 | bestätigt
28 | duplication | 59–65 | Master-Schalter-Setup an drei Stellen ausgeschrieben | 80 | bestätigt
29 | duplication | 641–662 | Fly-in-Tests wiederholen Ruhe-Setup, Generation-2-Payload und 3-Frame-Schleifen | 75 | korrigiert
30 | duplication | 730–756 | Box<dyn Fn>-Tabelle dupliziert die Trigger-Menge der Storage-/Master-Tests | 85 | korrigiert
31 | duplication | 367–368 | Generation-2-Nutzlast dreimal von Hand gebaut (jscpd-Klon) | 85 | bestätigt
32 | quality | 911–914 | Titel-Literal `"LoL Companion Overlay"` statt importierter Konstante `OVERLAY_TITLE` (neu) | 90 | neu
33 | test-redundancy | 303–321 | Master-Switch-Hide/Show doppelt zur Integrationsprüfung | 78 | korrigiert
34 | test-redundancy | 758–770 | Einzel-Snapshot-vor-ersten-Frame-Test ist Komposit aus zwei Nachbartests | 70 | neu
35 | test-redundancy | 409–428 | Test `reduced_motion_draws_every_track_at_rest_at_once` — Assertionen doppelt, aber eigenständige statische Erst-Frame-Abdeckung; Konsolidierung statt Löschung | 80 | korrigiert
36 | test-redundancy | 920–932 | Zwei Farb-Tests prüfen dieselben Konstanten gegen dasselbe Golden | 85 | bestätigt
37 | test-redundancy | 588–596 | Test `frames_without_a_render_keep_the_fly_in_running` ist Teilmenge von `a_single_snapshot_before_the_first_frame_still_flies_in` | 90 | bestätigt
38 | test-redundancy | 164–179 | Kleine redundante Assert-Arme (Szenario-Zählung, Reduced-Motion-Gegenprobe) | 65 | korrigiert

### `crates/companion-overlay/tests/panel_minimap_layer.rs` (9)

39 | duplication | 540–863 | Font-Install-/Lookup-Testblock gehört nicht in die Minimap-Datei und dupliziert `fonts.rs` | 85 | korrigiert
40 | duplication | 385–434 | `painted_shapes`/`text_colours`/`families_of`-Helfer dreifach kopiert statt in `common/` | 75 | korrigiert
41 | duplication | 337–343 | `rule()`-Helfer in vier Testdateien identisch kopiert | 90 | bestätigt
42 | duplication | 385–419 | `painted_shapes`/`flatten` mit `panel_wards.rs` dupliziert | 70 | korrigiert
43 | duplication | 337–344 | `rule()`-Helfer vierfach kopiert | 90 | neu
44 | duplication | 605–616 | `definitions_after` parallel zu `fonts.rs` implementiert – aber mit anderer Mechanik | 55 | korrigiert
45 | quality | 866–899 | `every_label_is_centred...` behauptet Zentrierung auch für `translateX`-Boxen, die der Test nie sieht | 85 | bestätigt
46 | quality | 829–862 | Temp-Verzeichnis im Schrift-Test wird bei Fehlschlag nicht aufgeräumt | 85 | korrigiert
47 | test-redundancy | 582–593 | Windows-Schriftreihenfolge doppelt getestet (`the_system_faces_lead_their_css_families_…`) | 55 | korrigiert

### `crates/companion-overlay/tests/panel_next_buy.rs` (10)

48 | docs | 1 | Modul-Doku, Kommentare und Testnamen verweisen auf gelöschtes `ui/` und veraltete `preview.spec.js`-Zeilen | 90 | korrigiert
49 | duplication | 41–69 | Test-Helfer in `panel_next_buy.rs` sind in anderen Panel-Testdateien kopiert | 85 | korrigiert
50 | duplication | 1931–1992 | Katalog-Recovery-Test fährt dieselbe Backoff-Sequenz wie `catalog.rs` zum zweiten Mal | 85 | korrigiert
51 | duplication | 1355–1437 | ShellRig- und Positions-Helfer sind pro Panel-Testdatei kopiert statt in `tests/common` | 65 | korrigiert
52 | quality | 47–61 | `item_db()` baut die komplette ItemDb bei jedem Aufruf neu (kein Cache) | 60 | neu
53 | test-redundancy | 167–672 | Modell-Ebene dupliziert das eingefrorene Core-Golden für `next_buy` | 75 | korrigiert
54 | test-redundancy | 1170–1197 | Hotkey-Tests mischen echte Store-Zeit-Semantik mit bereits gegoldeten und intern doppelten Fällen | 70 | korrigiert
55 | test-redundancy | 231–243 | Zwei Paint-Tests behaupten nur Balkenwerte nach, die Modell-Test und Snapshot schon beweisen | 75 | korrigiert
56 | test-redundancy | 1182–1197 | `two_presses_step_twice` ist exakter Präfix von `presses_build_on_each_other_like_the_js_handler_runs` | 88 | bestätigt
57 | test-redundancy | 1439–1445 | `the_shell_paints_the_panel_for_fresh_evidence` prüft keine Frische, ist im Kern im Nachbartest enthalten | 40 | korrigiert

### `crates/companion-overlay/tests/panel_skills.rs` (12)

58 | architecture | 959–1794 | ~24 Katalog-Ladetests liegen im Panel-Oracle und nutzen einen zweiten Fake-Host | 35 | korrigiert
59 | docs | 730 | Kommentare nennen eine Ticket-Nummer und verweisen durchgängig auf gelöschtes ui/ | 80 | korrigiert
60 | docs | 710 | Zuordnungsdocs zeigen auf nicht existierende oder falsch verortete Tests | 90 | bestätigt
61 | duplication | 48–62 | Test-Harness-Infrastruktur in jeder Panel-Testdatei neu gebaut — aber nur teilweise identisch | 60 | korrigiert
62 | duplication | 1175–1191 | Test-Infrastruktur ist mehrfach kopiert (TestClock, Font-Helfer, rule) | 85 | korrigiert
63 | duplication | 691–707 | CSS-Helfer `rule`/`declared` und `manifest_like` mehrfach dupliziert | 85 | korrigiert
64 | duplication | 993–1030 | Next-Buy-Test baut Live-JSON und Build-Snapshot doppelt auf | 85 | korrigiert
65 | test-obsolete | 741–762 | Maß-Test prüft nur eine eingefrorene CSS-Fixture, kein Produktsymbol | 75 | korrigiert
66 | test-redundancy | 907–1794 | Katalog-/Meta-Sync-Suite (24 Tokio-Tests, ~890 Zeilen) ist ein zweites `CatalogSync`-Oracle neben `tests/catalog.rs` | 65 | korrigiert
67 | test-redundancy | 188–507 | Modell-Tests (Z. 188–507) wiederholen großenteils das eingefrorene Core-Golden `overlay_skills` | 70 | korrigiert
68 | test-redundancy | 1269–1292 | Meta-zuerst-Test ist im Reihenfolge-Test 1641 (Zweig items_first == false) enthalten | 75 | bestätigt
69 | test-redundancy | 1711–1729 | Item-Backoff-Test ist eine Kopie von catalog.rs:664 – bis auf einen Meta-Assert | 70 | korrigiert

### `crates/companion-overlay/tests/panel_timers.rs` (14)

70 | docs | 1–11 | Kommentare verweisen auf gelöschte ui/-JS-Quellen | 90 | bestätigt
71 | duplication | 34–43 | `repo_root()` und `event()` in weiteren Testdateien kopiert | 60 | korrigiert
72 | duplication | 783–789 | Farb-Schleife `overlay_element` in mehreren Panel-Tests identisch | 55 | korrigiert
73 | duplication | 662–672 | `get_by_label`-Schleife für NOW/Quiets/Rows dreimal kopiert — in einen lokalen Helfer `painted_texts(axis)` ziehen (neu aus Lauf 2) | 75 | neu
74 | duplication | 677–704 | Koreanischer Paint-Test dupliziert die Harness-Schleife aus F3 — als Parametrisierung konsolidierbar | 70 | korrigiert
75 | duplication | 411–414 | Hold-Konfiguration und Store-Initialisierung mehrfach kopiert | 60 | korrigiert
76 | duplication | 612–618 | `install_test_fonts` ist wortgleich in zehn Testdateien kopiert | 90 | korrigiert
77 | test-redundancy | 934–950 | Shell-Expiry-Test dupliziert Modell- und Repaint-Test in derselben Datei | 85 | korrigiert
78 | test-redundancy | 934–951 | Shell-Test für Inhibitor-Ablauf weitgehend durch `the_shell_draws_again_one_millisecond_after_the_evidence_expires` abgedeckt | 40 | korrigiert
79 | test-redundancy | 661–674 | Existenztest der Panel-Texte wird vom Geometrietest und NOW-Label-Test vollständig subsumiert | 85 | bestätigt
80 | test-redundancy | 661–675 | `the_panel_paints_every_text_of_the_axis` ist in `the_texts_sit_where_the_model_puts_them` enthalten | 70 | korrigiert
81 | test-redundancy | 792–800 | Tone→Farbe-Mapping ist weitgehend tautologisch gegenüber Farbtest und Snapshot — aber die `value_of`-Arme sind nicht im Snapshot gepinnt | 70 | korrigiert
82 | test-redundancy | 452–458 | Master-Switch-Test dupliziert den `master:false`-Fall des Gates-Golden | 75 | bestätigt
83 | test-redundancy | 367–371 | Doppelte NOW-Label-Assertion in `the_labels_follow_the_ui_language` (neu aus Lauf 2) | 85 | neu

### `crates/companion-overlay/tests/panel_wards.rs` (10)

84 | duplication | 43–45 | Driftende Test-Helfer-Kopien statt Nutzung von `tests/common` | 85 | korrigiert
85 | duplication | 594–615 | `png_of`-Helfer ist eine parametrisierte Kopie von `common_png` in der Schwesterdatei | 70 | neu
86 | duplication | 940–958 | Vierstufige ShellRig-Wrapper-Kette in einer Datei | 75 | korrigiert
87 | duplication | 626–629 | Request-Drain-Schleife fünfmal kopiert | 75 | neu
88 | quality | 557–566 | Testname/Kommentar behaupten Zeilenumbruch-Verhalten, der Körper prüft es nicht | 70 | korrigiert
89 | test-redundancy | 1278–1288 | Zwei Shell-Blöcke zur Patch-Auswahl doppeln Core-Modelltests — nur diese Blöcke, nicht der ganze Test | 65 | korrigiert
90 | test-redundancy | 620–650 | Identische Bild-URL-Liste zweimal hart kodiert | 80 | korrigiert
91 | test-redundancy | 875–907 | Größen-Konstanten gegen CSS geprüft, obwohl Paint-Geometrie sie bereits beweist | 65 | korrigiert
92 | test-redundancy | 671–677 | `a_hidden_model_paints_nothing` prüft kein Painten und ist vollständig redundant | 75 | korrigiert
93 | test-redundancy | 671–677 | `a_hidden_model_paints_nothing` doppelt zum Golden- und Store-Niveau | 90 | bestätigt

### `crates/companion-overlay/tests/scenarios.rs` (6)

94 | docs | 15 | Kommentare verweisen auf entfernte JS-Testdateien und gelöschtes `ui/` | 85 | korrigiert
95 | duplication | 31–33 | `repo_root()` und `install_test_fonts()` in vielen Testdateien kopiert | 85 | korrigiert
96 | duplication | 69–74 | `install_test_fonts` in scenarios.rs dupliziert den Replay-Helfer | 70 | neu
97 | duplication | 134–139 | Gleiche Surface-Sammlung zweimal in scenarios.rs | 90 | korrigiert
98 | test-redundancy | 201–211 | Szenario-Suite wiederholt First-Frame- und Surface-Assertions | 75 | korrigiert
99 | test-redundancy | 201–210 | Loadscreen-Erstframe-Prüfung dreifach überlagert | 40 | korrigiert

### `crates/companion-overlay/tests/smoke.rs` (2)

100 | test-obsolete | 8 | Smoke-Spike und `demo_panel` testen nur noch sich selbst | 90 | bestätigt
101 | test-obsolete | 1–17 | Spike-Platzhalter `demo_panel` samt Smoke-Test | 90 | bestätigt

### `crates/companion-overlay/tests/snapshot.rs` (2)

102 | docs | 1–4 | Kopfkommentar des Leer-Panel-Snapshots veraltet (Test selbst notwendig) | 75 | korrigiert
103 | test-obsolete | 12 | Snapshot-Test prüft nur das ungenutzte Platzhalter-`panels::paint` | 85 | korrigiert

### `crates/companion-overlay/tests/store.rs` (4)

104 | docs | 25 | Kommentare verweisen auf gelöschte `ui/`- und `src-tauri/`-Dateien sowie Ticket-Nummern | 85 | korrigiert
105 | quality | 381–402 | Relic-Zahlen-Test behauptet mehr, als er prüft (nur Revision explizit) | 40 | korrigiert
106 | test-redundancy | 294–380 | `evidence_clock.rs` (Schwester-Shard) wiederholt den Extra-Key-Fall aus `store.rs` — `store.rs` ist kanonisch | 75 | bestätigt
107 | test-redundancy | 481–489 | `a_storage_snapshot_seeds_the_pref_store` ist Teilmenge bereits abgedeckter Seeds | 75 | bestätigt

### `crates/companion-overlay/tests/system_fonts.rs` (3)

108 | duplication | 76–106 | Temp-Ordner-Helfer `Folder` doppelt in zwei Testdateien | 80 | korrigiert
109 | duplication | 76–106 | `Folder`-Helfer dupliziert zwischen `system_fonts.rs` und `font_render.rs` (jscpd-Paar) | 85 | bestätigt
110 | test-redundancy | 31–72, 242–264, 342–355 | Interne Konsolidierung in `system_fonts.rs` — generische `first_available`-Trio und doppelter Bold-Schadensfall | 65 | korrigiert

### `crates/companion-overlay/tests/theme.rs` (3)

111 | duplication | 16–18 | Helfer `repo_root()` in zwölf Testdateien kopiert, Fixture-Lesen ad hoc | 75 | korrigiert
112 | test-obsolete | 94–99 | Plate-Fallback-Assertion prüft nur die eingefrorene Fixture, nicht das Live-Produkt | 50 | korrigiert
113 | test-redundancy | 119, 75 | Doppelte `plate_text`-Assertion in `theme.rs` | 90 | bestätigt

### `crates/companion-overlay/tests/window.rs` (1)

114 | test-redundancy | 25–83 | `window.rs`-Integrationstests duplizieren die `src`-Unit-Tests zu `hardened_ex_style` | 75 | korrigiert

### `crates/companion-overlay/tests/writes.rs` (5)

115 | docs | 1–7 | Veraltete `ui/storage.js`-Verweise im Testkopf und an zwei Kommentarstellen | 95 | korrigiert
116 | duplication | 97–120, 240–244 | Arg-Aufbau in `queued_writes` dupliziert `PipeShell::save_panel_pos`; zweiter Test weicht von der Produktform ab | 65 | korrigiert
117 | quality | 124–140 | Polling-Wartehilfe `wait_for_log` mit 500-ms-Deadline (Flake-Risiko) | 60 | korrigiert
118 | test-redundancy | 257–269 | PrefStore-Rollback-Assertions im zweiten Test doppelt zu Core-Golden und App-Test | 75 | korrigiert
119 | test-redundancy | 41 | `GateHost.persisted` ist abgeleitetes Fake-Tautologikum — Assertion in Test 1 (und Feld-Plumbing) ohne Produktbeweis | 65 | neu
