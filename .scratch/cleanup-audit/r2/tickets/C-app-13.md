# Ticket C-app-13

## Owned paths
- `crates/companion-app/src/state_card.rs`
- `crates/companion-app/src/theme.rs`
- `crates/companion-app/src/titlebar.rs`
- `crates/companion-app/src/toast.rs`
- `crates/companion-app/src/topbar.rs`
- `crates/companion-app/src/write_queue.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-13.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-13.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (108 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/state_card.rs` (11)

1 | docs | 1–4 | Kommentare verweisen auf das gelöschte `ui/`-Verzeichnis | 85 | korrigiert
2 | duplication | 16–52 | `StateCard` dupliziert `CardPaint`/`CardView` fast 1:1 | 85 | korrigiert
3 | duplication | 16–51 | state_card-Renderer doppelt implementiert — `StateCard` und `champs/detail::CardPaint` (plus Inline-Nachbauten) | 80 | korrigiert
4 | duplication | 15–51 | State-Card-Hülle in fünf Varianten implementiert | 80 | korrigiert
5 | duplication | 16–52 | State-Card-Rendering existiert doppelt: `StateCard` vs. `CardPaint` (plus drei Hand-Nachbauten) | 85 | korrigiert
6 | duplication | 16–52 | Hand-gebaute State-Card-Markup außerhalb von `StateCard` | 65 | korrigiert
7 | duplication | 16–52 | Zweite State-Card-Implementierung `CardPaint` neben `StateCard` | 75 | korrigiert
8 | quality | 20–21 | `StateCard`-Aktions-Prop-Paar (`action_label_key` + `on_action`) fällt still aus, wenn nur eine Hälfte gesetzt ist | 70 | korrigiert
9 | quality | 16–26 | Freie Strings für StateCard-Art und Update-Hinweis | 55 | korrigiert
10 | quality | 17–24 | `StateCard`-Props sind durchgehend `String`, obwohl jeder Aufrufer dieser Crate Literale/"statische" Werte übergibt (`kind`, `title_key`, `body_key`, `action_label_key`) | 75 | korrigiert
11 | quality | 16–21 | API-Form von `StateCard` ist stringly-typed und lässt eine Fehlkonfiguration still zu | 55 | korrigiert

### `crates/companion-app/src/theme.rs` (7)

12 | docs | 5–6 | Kommentare verweisen auf gelöschte `ui/`-Dateien | 90 | korrigiert
13 | duplication | 112–146 | Zoomformel doppelt (Rust-Core und JS-String) mit überflüssigem Eval-Round-Trip | 55 | korrigiert
14 | duplication | 137–146 | Die Zoom-Formel steht in Rust und als JS-Kopie im Resize-Handler | 45 | bestätigt
15 | duplication | 116–145 | Zoom-Formel existiert zweimal — Rust (`autoscale_zoom`) und JS-String in `use_theme` | 70 | bestätigt
16 | duplication | 139–145 | Autoscale-Zoom-Formel doppelt — Rust (`core::shell::autoscale_zoom`) und eingebettetes JS (`__companionFit`) in theme.rs | 65 | korrigiert
17 | unused-export | 18, 37, 77, 165 | Sichtbarkeits-Bündel — nur datei- bzw. crate-interne `pub`-Items in theme.rs/toast.rs | 85 | korrigiert
18 | unused-export | 50–55 | `ScaleOverride::read` wird nur von einem Integrationstest genutzt | 55 | korrigiert

### `crates/companion-app/src/titlebar.rs` (17)

19 | config | 45 | Tote `data-tauri-drag-region`-Attribute in titlebar.rs (Tauri-Rest) | 85 | korrigiert
20 | dead-code | 67–71 | `#patch-pill` wird nie befüllt — totes Hull-Element in der Titlebar | 90 | korrigiert
21 | dead-code | 67–71 | Totes `#patch-pill` in der Titelleiste | 85 | korrigiert
22 | dead-code | 45 | `data-tauri-drag-region` ist ein Tauri-Attribut ohne Wirkung in Dioxus | 85 | bestätigt
23 | dead-code | 19–20 | Tauri-Attribut `data-tauri-drag-region` ist tot und wird vom Test gepinnt | 95 | korrigiert
24 | dead-code | 19–21 | `data-tauri-drag-region` ist ein Tauri-Relikt ohne Wirkung | 85 | bestätigt
25 | dead-code | 67–71 | Dauerhaft versteckter, nie befüllter `#patch-pill`-Platzhalter in der Titelleiste | 65 | bestätigt
26 | docs | 2 | Veraltete Verweise auf das gelöschte `ui/`-Verzeichnis in Doc-Kommentaren | 95 | korrigiert
27 | duplication | 73–135 | Drei fast identische Fenster-Buttons in der Titelleiste | 60 | neu
28 | duplication | 75–139 | Titelbalken-Schaltflächen dreifach dupliziert | 85 | korrigiert
29 | duplication | 75–136 | Drei nahezu identische Fensterknöpfe ausgeschrieben | 80 | korrigiert
30 | duplication | 75–136 | Drei Fenster-Knöpfe in titlebar.rs mit identischem Gerüst | 80 | korrigiert
31 | duplication | 72–139 | Fenster-Button-Block dreimal kopiert (minimize/maximize/close) | 70 | neu
32 | duplication | 75–95 | Window-Control-Buttons der Titlebar dreifach kopiert — identische Button-Hülle, nur Icon und Key verschieden | 60 | neu
33 | duplication | 29–33 | Tray-Flag `minimizeTray_v1` wird an mehreren Stellen einzeln gelesen | 40 | korrigiert
34 | duplication | 29–33 | Tray-Schalter `minimizeTray_v1` in Titelleiste gelesen und über String-Literale zurückkonvertiert | 50 | korrigiert
35 | frontend | 67–71 | Patch-Pill ist dauerhaft versteckt und hat keinen Schreiber | 70 | korrigiert

### `crates/companion-app/src/toast.rs` (11)

36 | architecture | 21–24 | Zwei Speicher für den Dashboard-Toast (Core-Modell und AppState-Signal) | 60 | korrigiert
37 | docs | 1–3 | Doc-Kommentare verweisen auf nicht vorhandene Artefakte | 85 | bestätigt
38 | duplication | 63–87 | Toast-Lifecycle doppelt verdrahtet — App-`toast::show` repliziert core-`Dashboard::show_toast`/`toast_expired` auf einem zweiten `Toast`-Signal | 70 | korrigiert
39 | duplication | 61–87, 22–31 | Toast-Zustand und Timer doppelt geführt | 45 | korrigiert
40 | duplication | 79 | Dokument-`sleep_ms` dreifach implementiert (u32, u64, Trait-Methode) | 75 | neu
41 | duplication | 16–17 | Toast-Dauer 5000 ms in App und Core getrennt festgeschrieben | 60 | korrigiert
42 | quality | 17 | Sichtbarkeit und unnötige Klone in den State-Card-/Toast-Dateien | 70 | korrigiert
43 | unused-export | 17 | Überweite `pub`-Sichtbarkeit in den Scope-Dateien | 70 | neu
44 | unused-export | 17 | `TOAST_MS` ist `pub`, wird aber nur dateiintern genutzt | 70 | neu
45 | unused-export | 17 | Sichtbarkeit breiter als nötig — `TOAST_MS` ist `pub`, wird aber extern nicht gelesen; `StateCard`-Re-Export in lib.rs ist nur Test-API | 90 | bestätigt
46 | unused-export | 17 | Sichtbarkeit in `toast.rs` weiter als nötig (`TOAST_MS`, `Toast`, `show` nur intern bzw. nur im eigenen File genutzt) | 90 | korrigiert

### `crates/companion-app/src/topbar.rs` (29)

47 | docs | 1–4 | Veraltete Verweise auf entfernte ui/-Dateien und veralteter Zeilenverweis im Preview-Manifest | 55 | korrigiert
48 | duplication | 47–71 | Bild-Retry-Epochenmaschine doppelt implementiert | 80 | bestätigt
49 | duplication | 417–422 | Gleiches Tag-Ausschneide-Muster in Testcode mehrfach kopiert | 70 | korrigiert
50 | duplication | 47–71 | Retry-Epoche für Bilder doppelt implementiert (topbar und next_buy) | 85 | bestätigt
51 | duplication | 47–68 | Bild-Retry-Epoch-Maschine doppelt implementiert (Topbar-Porträt vs. Next-Buy-Icon) | 92 | korrigiert
52 | duplication | 45–70 | Failed→Retry-Epoch-Logik in topbar.rs fast zeilengleich zu `TargetIcon` in live/board/next_buy.rs | 75 | neu
53 | duplication | 47–71 | Bild-Retry-Zustandsmaschine doppelt in topbar.rs und live/board/next_buy.rs | 85 | bestätigt
54 | duplication | 364–368 | Testseeding des Katalogs wird in mehreren Testmodulen dupliziert | 55 | korrigiert
55 | duplication | 44 | Champion-Assets pro Render neu gebaut statt geteiltem `read_assets()` | 80 | korrigiert
56 | duplication | 279–290 | `champion_assets()` baut ein zweites, ärmeres `Assets` statt der bestehenden Datenlayer-Methode | 90 | korrigiert
57 | duplication | 279–290 | `champion_assets` baut `Assets` parallel zur zentralen `assets()`-Ableitung nach | 80 | korrigiert
58 | duplication | 279–289 | Topbar baut Katalog-`Assets` parallel zum kanonischen Shared-Catalogs-Pfad | 88 | korrigiert
59 | duplication | 44 | `champion_assets()` in topbar.rs klont Kataloge, obwohl `read_assets()` die geteilte Rc-Variante liefert | 80 | korrigiert
60 | duplication | 277–289 | `champion_assets` baut Assets parallel zum Kanon des Datenlayers nach | 55 | neu
61 | duplication | 349–383 | `Page`-Slot-Seeding-Muster der Modultests steht wortgleich in mehreren Dateien | 55 | korrigiert
62 | duplication | 216–226 | `OpenRelease`-Aufruf zweimal identisch (Fire-and-forget) | 75 | bestätigt
63 | duplication | 219–224 | OpenRelease-Aufruf doppelt in topbar.rs und settings/app.rs | 65 | korrigiert
64 | duplication | 218–224 | `CommandName::OpenRelease`-Aufruf zweimal mit identischer Spawn-Hülle | 60 | korrigiert
65 | duplication | 330–332 | Mode-Alt-Prädikat lokal statt in `companion-core::shell::Mode` | 70 | korrigiert
66 | duplication | 330–332 | `mode_is_alt` dupliziert das Core-Prädikat `mode != Mode::Rift` | 80 | korrigiert
67 | duplication | 58–71 | `icon_failed`/`icon_loaded`-Closures unterscheiden sich nur im Bool | 50 | neu
68 | duplication | 208–210 | Update-Badge liest `latest`/`url` dreimal aus dem rohen JSON statt typisiert | 75 | korrigiert
69 | duplication | 279–289 | `champion_assets` baut dieselben `Assets`-Felder wie `Assets::from_catalogs` — bewusste Abkürzung, kein Verhaltensthema | 30 | korrigiert
70 | quality | 425–449 | Test-Setup-Sequenzen in topbar- und write_queue-Tests wiederholt (Sammel-Finding, korrigiert) | 45 | korrigiert
71 | quality | 207–210 | Update-Hinweis wird zweimal aus demselben Wert gelesen | 70 | korrigiert
72 | quality | 207–210 | Update-Badge liest `latest` zweimal aus dem JSON — inkonsistente Ableitung, praktisch aber unerreichbar | 65 | korrigiert
73 | test-redundancy | 424–449, 451–492 | Zwei Fullscreen-Tests überlappen in Aufbau und Endzustand | 65 | korrigiert
74 | test-redundancy | 349–451 | Topbar-Test-Helfer `page()`/`badge_hidden()`/`fullscreen_hint()` und Tag-Slicing dreifach gebaut | 70 | korrigiert
75 | test-redundancy | 444–448 | Duplizierter Test-Abschluss in den beiden Fullscreen-Tests (Extraktion statt Entfernung) | 60 | neu

### `crates/companion-app/src/write_queue.rs` (33)

76 | architecture | 52–72 | Zwei parallele Fehlerlisten für denselben Fehler (Queue-`failures` und `PrefStore.write_errors`) | 60 | korrigiert
77 | architecture | 44–56 | Zwei parallele Fehler-Protokolle für Storage-Writes (Queue-`position` vs. `PrefStore.write_errors`) | 70 | korrigiert
78 | architecture | 31 | Pub-Sichtbarkeit weiter als nötig | 90 | bestätigt
79 | docs | 1–10 | Moduldoku referenziert gelöschte JS-Datei `ui/storage.js` als lebende Spezifikation | 90 | bestätigt
80 | docs | 1–2 | Doc-Kommentare verweisen auf gelöschtes `ui/storage.js` | 95 | korrigiert
81 | docs | 1–2 | Kommentare verweisen auf `ui/storage.js`, das es nicht mehr gibt | 90 | korrigiert
82 | docs | 1–6 | Kommentare verweisen auf die entfernte `ui/storage.js` und ihre `writeQueue`-Kette | 45 | korrigiert
83 | docs | 1–2 | Veraltete Doku-Verweise auf das entfernte `ui/storage.js` | 95 | bestätigt
84 | duplication | 44–55 | Zwei parallele Fehler-Logs und zwei Sequenz-Zähler für dieselben Schreibvorgänge | 65 | korrigiert
85 | duplication | 56, 71, 140–152, 174–181 | Zweiparallele Fehler-Protokolle — Zusammenführung nur mit neuem Verbrauchsmodell tragfähig | 35 | korrigiert
86 | duplication | 246–253 | Panic-Payload-Text wird in der App und dreimal in Core-Tests separat extrahiert | 80 | bestätigt
87 | duplication | 228–242 | Settlement-Sequenz in `drain` und `DrainGuard::drop` dupliziert | 70 | bestätigt
88 | duplication | 228–244, 281–300 | Settlement-Abschluss in `drain` und `DrainGuard::drop` dupliziert | 90 | bestätigt
89 | duplication | 455–478 | Drei Queue-Tests teilen identisches Setup-/Assert-Skelett (jscpd-Paar in der Datei) | 85 | bestätigt
90 | duplication | 455–488 | Drei Failure-Isolation-Tests wiederholen dasselbe Setup-/Assert-Gerüst | 60 | korrigiert
91 | duplication | 228–243 | Drain-Abschluss ist im Drop-Pfad und im Normalpfad dupliziert | 65 | korrigiert
92 | duplication | 230–239 | Settle-Sequenz für entnommene Schreibung in Drop und drain doppelt | 50 | korrigiert
93 | duplication | 229–238, 292–299 | Settle-/Fehlerprotokoll-/Notify-Sequenz doppelt in `DrainGuard::drop` und `drain` | 60 | korrigiert
94 | duplication | 228–242 | Settle-und-Record-Block in `drain` und `DrainGuard::drop` doppelt | 80 | bestätigt
95 | duplication | 53–56 | Schreibfehler doppelt geführt — Queue-Log gekappt, Prefs-Log ungekappt (und im Overlay-Prozess nie geleert) | 60 | korrigiert
96 | quality | 286, 296 | Pro Schreibvorgang wird der Key einmal zu viel allokiert (auch im Erfolgsfall) | 90 | bestätigt
97 | quality | 158–169 | `settled()` hängt bei jedem Pending-Poll einen Waker an, ohne Abmeldung; `note_settled` weckt alle | 65 | korrigiert
98 | quality | 73, 158–168, 183–191 | `settled()`-Waker werden pro Poll ungeprüft angehängt und bei jedem Settlement alle geweckt | 45 | korrigiert
99 | quality | 136–152 | Fehlerbericht über spätere Schreibungen fremder Flusher | 65 | korrigiert
100 | quality | 158–169 | Wartende Schreibungen nach abgebrochenem Drain bleiben ohne Drain stehen | 35 | korrigiert
101 | test-redundancy | 455–464 | Teilredundanz zwischen Queue-Unit-Tests und State-Integrationstests | 50 | korrigiert
102 | test-redundancy | 454–490 | Drei nahezu identische Panic-/Reject-Tests (jscpd-Paar Z. 457-463 ↔ 468-474) | 80 | korrigiert
103 | test-redundancy | 454–488 | Drei FIFO-Fehlertests mit gleichem Aufbau | 50 | korrigiert
104 | unused-export | 30–158 | Ganzes Modul `pub` exponiert, obwohl nur `state.rs` (crate-intern) es nutzt | 85 | bestätigt
105 | unused-export | 30–41 | Öffentliche Typen der WriteQueue sind nur crate-intern genutzt | 85 | neu
106 | unused-export | 31–41, 81 | `pub mod write_queue` exportiert die Queue-Signaturen ohne externe Nutzer | 80 | bestätigt
107 | unused-export | 31 | Gesamte Queue-API ist `pub`, obwohl alle Konsumenten crate-intern sind | 90 | bestätigt
108 | unused-export | 31–158 | Gesamte `pub`-API der Write-Queue ist nur crate-intern genutzt | 95 | korrigiert
