# Ticket C-app-11

## Owned paths
- `crates/companion-app/src/profile/web_hooks.rs`
- `crates/companion-app/src/remount.rs`
- `crates/companion-app/src/router.rs`
- `crates/companion-app/src/settings/app.rs`
- `crates/companion-app/src/settings/appearance.rs`
- `crates/companion-app/src/settings/backup.rs`
- `crates/companion-app/src/settings/hook.rs`
- `crates/companion-app/src/settings/log.rs`
- `crates/companion-app/src/settings/mod.rs`
- `crates/companion-app/src/settings/overlay/calibration.rs`
- `crates/companion-app/src/settings/overlay/card.rs`
- `crates/companion-app/src/settings/overlay/events.rs`
- `crates/companion-app/src/settings/overlay/fullscreen.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/C-app-11.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/C-app-11.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (151 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-app/src/profile/web_hooks.rs` (7)

1 | dead-code | 42, 97–99 | `window.profileView`-Global (web_hooks) wird von keinem ausführbaren Test gelesen | 90 | korrigiert
2 | duplication | 97–103 | `web_hooks.rs` — Spawn-`document::eval`-Snippet und JS-String-Serialisierung zweifach kopiert | 70 | bestätigt
3 | duplication | 50–51 | `LolData`-Ensure-Zeile dreimal in JS-Strings kopiert (Publish-Mechanismen sind verschieden) | 35 | korrigiert
4 | frontend | 42, 97–98, 3 | `window.profileView` wird publiziert, aber nirgends gelesen | 70 | korrigiert
5 | frontend | 79–105 | Web-Hook serialisiert bei jeder Änderung des gesamten Profil-Zustands das volle Profil neu | 50 | bestätigt
6 | quality | 79–107, 137–140 | Web-Hooks verschlucken `eval`-Fehler still und klonen das Gesamtprofil pro Effect-Lauf in ein JS-Skript (nur Preview) | 85 | korrigiert
7 | quality | 71–74 | Web-Hook verschluckt eval-Fehler und verwirft unlesbare Nachrichten still | 35 | korrigiert

### `crates/companion-app/src/remount.rs` (8)

8 | architecture | 23 | `Remount` ist `pub` in einem `pub mod`, wird aber nur crate-intern genutzt | 75 | neu
9 | docs | 1–31 | CLAUDE.md nennt remount.rs (und image.rs) als Ort benannter eval-Skript-Konstanten — beide falsch | 90 | bestätigt
10 | quality | 23–24 | Generische Schranken `Clone + PartialEq` sind im Body ungenutzt (überdimensionierte API) | 35 | korrigiert
11 | quality | 170–188 | Testname behauptet "any printable value", Test prüft nur zwei `&'static str`-Werte | 70 | korrigiert
12 | quality | 23–30 | Doppelte String-Allokation für den Key bei jedem Render | 40 | korrigiert
13 | quality | 171–188 | Testname „any printable value“ wird nur mit zwei `&str`-Werten getestet | 75 | korrigiert
14 | unused-export | 23 | `Remount` ist nur crate-intern genutzt, aber `pub` exportiert | 85 | bestätigt
15 | unused-export | 23 | `pub fn Remount` ohne Konsumenten außerhalb der Crate | 85 | bestätigt

### `crates/companion-app/src/router.rs` (28)

16 | architecture | 25–43 | Die Liste der Rail-Tabs existiert zweimal (TAB_META und MAIN_TABS) plus weitere Per-Tab-Tabellen | 45 | korrigiert
17 | dead-code | 373–377 | Tote `#[cfg(not(wasm32))]`-Variante von `install_document_shortcuts` | 95 | korrigiert
18 | dead-code | 374–377 | Toter Desktop-Stub von `install_document_shortcuts` | 90 | bestätigt
19 | dead-code | 377 | Leere `install_document_shortcuts`-Stub-Variante für nicht-wasm wird nie aufgerufen | 90 | korrigiert
20 | dead-code | 374–377 | Toter Desktop-Stub von `install_document_shortcuts` (`#[cfg(not(wasm32))]`) | 90 | neu
21 | docs | 1–5 | Veraltete Kommentare verweisen auf entfernte `ui/`-Dateien und behaupten leere Tab-Hüllen | 95 | bestätigt
22 | docs | 2–3 | Kommentare in diesem Shard verweisen auf das entfernte `ui/`-Verzeichnis | 75 | korrigiert
23 | docs | 2–3 | Doc-Kommentare verweisen auf entfernte `ui/`-Dateien | 80 | korrigiert
24 | docs | 248–250 | Panel-Kommentare beschreiben einen Zustand, der nicht mehr stimmt („hulls stay empty“, „once that exists“) | 90 | neu
25 | duplication | 84–89, 349–362 | Tab-Fokus dreifach implementiert — plus zwei weitere Fokus-Helfer daneben | 70 | korrigiert
26 | duplication | 25–44 | `TAB_META` dupliziert Reihenfolge und Länge von `MAIN_TABS` | 80 | korrigiert
27 | duplication | 217–229 | Profil-Icon-Paar (primary, fallback) an vier Stellen von Hand gebaut | 85 | korrigiert
28 | duplication | 25–44 | `TAB_META` in router.rs dupliziert Reihenfolge und Metadaten von core::shell::TabId | 75 | korrigiert
29 | duplication | 224–225 | Paar `(profile_icon_url, profile_icon_fallback_url)` an 4 Stellen von Hand nachgebaut statt einer Core-Hilfe | 85 | korrigiert
30 | duplication | 79–89 | Tab-Fokus-Selektor zweimal gebaut — zwei Mechanismen (eval vs. web_sys), nicht einfach zusammenführbar | 30 | korrigiert
31 | duplication | 84–88 | Fokus-`document::eval` der Rail dupliziert `crate::champs::focus_selector` | 80 | neu
32 | duplication | 86, 354 | Zwei Fokus-Mechaniken + zweimal derselbe Selektor für den Rail-Tab-Fokus | 70 | korrigiert
33 | duplication | 25–43 | Tab-Reihenfolge zweimal enumeriert (TAB_META vs. MAIN_TABS) | 50 | korrigiert
34 | duplication | 83–89 | Doppelte Lauf-Logik für das Fokussieren eines Tab-Buttons (Eval- und web-sys-Pfad) | 50 | korrigiert
35 | duplication | 150, 155, 163, 173, 239 | SVG-Hülle der Rail-Icons 5× wortgleich kopiert | 80 | korrigiert
36 | duplication | 25–44 | TAB_META ist eine zweite Quelle für die Tab-Reihenfolge neben MAIN_TABS aus companion-core | 75 | korrigiert
37 | duplication | 150, 155, 163, 173, 239 | Identische SVG-Attribut-Sequenz fünfmal in TabIcon/ProfileChipAvatar wiederholt | 70 | korrigiert
38 | frontend | 283–288 | Accessibility-Verweis `aria-labelledby` zeigt auf nicht existierende IDs | 55 | bestätigt
39 | frontend | 283–288 | Tab-Panels mit `aria-labelledby` auf nicht existierende Element-IDs | 85 | korrigiert
40 | quality | 289–290 | Veralteter Kommentar in TabPanel behauptet leere Panel-Hüllen, obwohl alle fünf Flächen gerendert werden | 95 | korrigiert
41 | unused-export | 46 | Öffentliche Sichtbarkeit ohne Konsumenten ausserhalb der Crate | 85 | korrigiert
42 | unused-export | 46, 252, 317, 377 | `pub`-Sichtbarkeit der Module router/remount ist weiter als nötig (kein externer Konsument) | 90 | korrigiert
43 | unused-export | 46, 252, 317, 377 | Zu weite `pub`-Sichtbarkeiten in router.rs und onboarding.rs (Sammel-Finding) | 95 | korrigiert

### `crates/companion-app/src/settings/app.rs` (12)

44 | architecture | 76–130 | Such-Texte werden parallel zum Markup von Hand gepflegt | 30 | korrigiert
45 | architecture | 67 | Alter Repository-Name im Anchor-`href` neben kanonischer URL im Klickpfad | 40 | korrigiert
46 | docs | 64–66 | Kommentare verweisen auf das gelöschte `ui/`-Verzeichnis — der `pet.js`-Teil von Lauf 1 ist dagegen falsch | 85 | korrigiert
47 | duplication | 197–214 | `kept_autostart`-Nicht-Windows-Zweig wiederholt die „1“/„0“-Kodierung von `stored_after_click` | 85 | bestätigt
48 | duplication | 67–73 | Kanonische Repository-URL steht in App- und Backend-Code getrennt — eine gemeinsame Konstante in core fehlt | 60 | korrigiert
49 | duplication | 73 | Kanonische Repo-URL zweimal definiert – App-Konstante muss per Hand zum Backend-Ableitung stimmen | 75 | korrigiert
50 | duplication | 62 | Build-Nummer aus `LOLCOMPANION_BUILD_NUMBER` in App und Backend getrennt gelesen | 60 | korrigiert
51 | duplication | 267 | Bool-Schreibung als `if on { "1" } else { "0" }` an sechs Stellen statt `set_bool`-Helfer | 40 | korrigiert
52 | quality | 62 | Build-Nummer wird mit unterschiedlicher Regel gelesen (Anzeige vs. Updater) | 30 | korrigiert
53 | quality | 267 | Mikro-Befund Flag-Strings und `let … ; issued` — Einsparung deutlich kleiner als angegeben | 25 | korrigiert
54 | unused-export | 30 | Überbreite `pub`-Sichtbarkeit für crate-interne Settings-Items | 75 | korrigiert
55 | unused-export | 30 | Unnötige `pub`-Sichtbarkeit bei drei Items ohne Fremdnutzung | 60 | bestätigt

### `crates/companion-app/src/settings/appearance.rs` (20)

56 | architecture | 119–124 | Pet-`Settings`-JSON wird in der App-Schicht handgeschrieben — und in `pet.rs` ein zweites Mal baugleich kopiert | 70 | korrigiert
57 | architecture | 176–185 | Stringbasierter Dispatch in den Pet-Schaltern statt geschlossener Closure | 85 | korrigiert
58 | duplication | 57–102 | Switch-Zeilen (`label.switch-row` + Checkbox + `role="switch"`) fünfmal inline, obwohl `pet_switch` das Muster schon führt | 70 | korrigiert
59 | duplication | 204–217 | Pet-Settings-JSON zweimal handgeschrieben (appearance.rs + pet.rs) statt `Settings::to_json` in core | 95 | korrigiert
60 | duplication | 204–217 | Zwei byte-identische handgebaute Pet-JSON-Serializer (`appearance.rs` und `pet.rs`) | 90 | korrigiert
61 | duplication | 204–217 | Pet-Settings-Serialisierer doppelt (settings_json vs. pet::settings_store) | 90 | bestätigt
62 | duplication | 204–217 | Pet-Settings-Serializer doppelt implementiert | 90 | korrigiert
63 | duplication | 204–217 | Pet-Settings-JSON wird zweimal byte-identisch formatiert | 90 | bestätigt
64 | duplication | 204–217 | Pet-Einstellungen zweimal byte-identisch als JSON serialisiert — Kern hat nur `read`, kein `store` | 95 | bestätigt
65 | duplication | 57–94 | Drei handgerollte Switch-Zeilen neben dem bereits vorhandenen `pet_switch`-Helfer in derselben Datei | 50 | korrigiert
66 | duplication | 65 | Schalter schreiben "1"/"0" von Hand, obwohl Prefs::set_bool existiert | 55 | korrigiert
67 | duplication | 65 | „1“/„0“-Schalter-Schreibweise von Hand, obwohl `PrefStore::set_bool` existiert — `AppState` exponiert ihn nicht | 75 | korrigiert
68 | duplication | 65 | Bool-Schalter schreiben `"1"`/`"0"` von Hand, obwohl `PrefStore::set_bool` die kanonische Schreibseite ist | 80 | korrigiert
69 | frontend | 18–27 | Pet-Karte außerhalb des Such-Index — `hidden_at(…, 1)` ist immer `false` | 60 | korrigiert
70 | frontend | 18–27 | Pet-Karte wird von der Suche nie getroffen, `hidden_at(&hidden, 1)` daher immer false | 55 | korrigiert
71 | frontend | 18–28 | Appearance-Suchindex zählt die Pet-Karte nicht mit — Suche und Sichtbarkeit laufen auseinander | 90 | korrigiert
72 | quality | 204–217 | `settings_json` dupliziert `pet::settings_store` handgeschrieben und ohne Escaping | 35 | korrigiert
73 | quality | 126–192 | Pet-Schalter-Helfer sind string-getypt — unbekannte Keys werden still ignoriert bzw. als „normal" gerendert | 45 | neu
74 | quality | 66 | Hartcodierte deutsche Log-Texte am Animations-Schalter umgehen die i18n-Schicht | 50 | neu
75 | quality | 66 | Festes Deutsch im Diagnose-Log (`Animationen an.` / `Animationen aus.`) | 35 | korrigiert

### `crates/companion-app/src/settings/backup.rs` (3)

76 | duplication | 40–44 | Eval-String-Muster in `download()` und `DiagLog::push` zweimal — kein gemeinsamer `eval_string`-Helfer | 55 | neu
77 | duplication | 56–57 | JS-String-Literal-Idiom `serde_json::to_string(...).expect("a string serializes")` an 9 Stellen ohne gemeinsamen Helfer | 65 | korrigiert
78 | quality | 83–87 | `PickedFile`-Trait mit einer Methode für genau einen Produkt-Adapter | 60 | korrigiert

### `crates/companion-app/src/settings/hook.rs` (3)

79 | architecture | 19–71 | `use_storage_hook` ist auf dem Desktop ein No-op, der Aufruf bleibt unbedingt | 45 | korrigiert
80 | dead-code | 28 | Dead JS-Global `window.__companionWriteInstalled` im eval-Skript | 90 | bestätigt
81 | quality | 19–71 | `use_storage_hook` hat auf Nicht-Web einen leeren Zweig und wird unbedingt aufgerufen | 35 | korrigiert

### `crates/companion-app/src/settings/log.rs` (2)

82 | duplication | 25–51 | `DiagLog::push` und `push_with_time` wenden dieselbe Logik zweimal an | 80 | korrigiert
83 | duplication | 25–29 | DiagLog::push und push_with_time duplizieren die finale Log-Zeilenbildung (neu) | 85 | neu

### `crates/companion-app/src/settings/mod.rs` (22)

84 | dead-code | 91–103 | `CardCtx::quiet` wird nur von einem Test genutzt | 80 | korrigiert
85 | dead-code | 73–79 | SettingsSignals::default und CardCtx::quiet sind reine Default-/Test-Helfer ohne Produktnutzer | 75 | neu
86 | docs | 2–3 | Veraltete Kommentare verweisen auf die entfernte Vanilla-UI | 95 | bestätigt
87 | duplication | 143–151 | Zwei `focus_element`-Implementierungen mit leicht unterschiedlicher Semantik | 85 | bestätigt
88 | duplication | 143–149 | focus_element existiert doppelt (settings und builds) | 80 | korrigiert
89 | duplication | 143–149 | Zweite focus_element-Implementierung in builds (außerhalb des Scopes, Duplikat zu settings) | 50 | neu
90 | duplication | 143–150 | Zwei `focus_element`-Implementierungen mit unterschiedlichem Eval-Verhalten | 60 | bestätigt
91 | duplication | 124 | JS-Bridge-Helfer wiederholen dasselbe Serialisierungsmuster | 70 | bestätigt
92 | duplication | 143–149 | Zwei `focus_element`-Implementierungen mit gleicher JS-Zeile | 90 | bestätigt
93 | duplication | 143–149 | Dieselbe Fokus-Hilfsfunktion zweimal in der App | 85 | bestätigt
94 | duplication | 194–201 | Doppelte Auflösung der gespeicherten Subtab-Wahl | 85 | bestätigt
95 | duplication | 194–201 | Der gespeicherte Unterreiter wird in SettingsTab zweimal aufgelöst | 60 | bestätigt
96 | duplication | 121–159 | JS-eval-Muster mit JSON-Escape fünfmal kopiert — nur als js_str-Helfer sinnvoll, hand_focus_back nicht mergen | 45 | korrigiert
97 | duplication | 88 | CardCtx.autostart_available ist redundant, CardCtx::quiet nur für Tests | 85 | korrigiert
98 | duplication | 124 | JS-String-Literal-Bau mit wiederholtem serde-expect in den Settings | 50 | korrigiert
99 | unused-export | 73–77, 93–104 | Ungenutztes `Default` für `SettingsSignals` und test-only `CardCtx::quiet` in Produktionsdatei | 85 | bestätigt
100 | unused-export | 91–102 | CardCtx::quiet ist pub im Produktcode, aber nur ein Test nutzt es | 65 | korrigiert
101 | unused-export | 91–104 | `CardCtx::quiet` ist reine Test-API im Produktcode | 95 | bestätigt
102 | unused-export | 91–102 | `CardCtx::quiet` nur von einem Integrationstest genutzt | 85 | bestätigt
103 | unused-export | 59–104 | Toter `Default`-Impl für `SettingsSignals` + nur-Test-Konstruktor `CardCtx::quiet` | 95 | bestätigt
104 | unused-export | 8–13 | Zu breite `pub`-Oberfläche der Settings-Module, getrieben durch Integrationstest-Platzierung | 90 | korrigiert
105 | unused-export | 40–177 | Überbreite `pub`-Sichtbarkeit ohne Produktkonsumenten außerhalb der Settings-Familie | 90 | korrigiert

### `crates/companion-app/src/settings/overlay/calibration.rs` (11)

106 | architecture | 220–426 | `JunglerDetails` liegt in `calibration.rs` | 45 | korrigiert
107 | duplication | 92–111 | Zwei nahezu identische Live-Schalter in den Ladescreen-Details | 55 | korrigiert
108 | duplication | 92–131 | Zwei Loader-Switches in calibration.rs mit fast identischem Markup | 85 | bestätigt
109 | duplication | 92–133 | Zwei fast identische Live-Switch-Blöcke in der Loadscreen-Kalibrierung | 80 | korrigiert
110 | duplication | 307–331 | Zwei Jungler-Switches (heatmap/callouts) in calibration.rs duplizieren dasselbe Switch-Markup; Handler sind schon zusammengeführt | 80 | neu
111 | duplication | 21 | Feldschalter-Parsing dupliziert FieldSwitches::from_lookup | 90 | bestätigt
112 | duplication | 69 | `settings-hint`-Absatz ohne Komponente — 18 Schlüssel-Vorkommen in den Scope-Dateien | 70 | korrigiert
113 | duplication | 21 | Feldliste der Loadscreen-Schalter ist in App und Core doppelt (zwei Listen, nicht drei) | 65 | korrigiert
114 | duplication | 21 | Die Feldliste des Ladebildschirms ist an drei Stellen hart codiert | 65 | korrigiert
115 | duplication | 347–349 | Lost-after-Slider hart kodiert, Core-Konstanten gleichen Namens mit anderem Wert | 75 | korrigiert
116 | duplication | 347–348 | Slider-Grenzen, Schritt und Default „15“ als Literale in der App statt aus dem View-Model | 82 | korrigiert

### `crates/companion-app/src/settings/overlay/card.rs` (23)

117 | architecture | 188–206 | Karten-Details werden über String-IDs gewählt, Fehlfall paniert zur Laufzeit | 35 | korrigiert
118 | dead-code | 71 | Tote `let _ =`-Stellen und ungenutzte Variable in card.rs (Rest eines entfernten Fokuspfades) | 85 | bestätigt
119 | dead-code | 71, 165, 301, 312 | Tote Reste in `card.rs` — ungenutzter Clone im Escape-Handler und ungenutzte `facts()`-Subscription in `AramHealDetails` | 90 | bestätigt
120 | dead-code | 195–197 | Leeres `role=status`-Element im Augments-Detailbereich | 80 | korrigiert
121 | dead-code | 298–312 | Tote Reaktivitäts-Zauberei in `AramHealDetails` (`facts()` lesen und wegwerfen) | 85 | korrigiert
122 | dead-code | 71 | Verwaiste Closure-Variable `close_details` in der Escape-Behandlung des Disclosure | 98 | bestätigt
123 | dead-code | 301 | Toter Read `state.overlay.facts()` in AramHealDetails | 85 | bestätigt
124 | dead-code | 71 | `close_details` ist tot (Rest aus F5 in Lauf 1) | 90 | neu
125 | dead-code | 301 | Ungenutzter facts()-Read in AramHealDetails | 80 | bestätigt
126 | dead-code | 71 | close_details ist ein ungenutzter Klon | 92 | bestätigt
127 | dead-code | 71 | Tote Variable close_details in OverlayCard | 95 | bestätigt
128 | dead-code | 71 | Ungenutzter Klon `close_details` mit No-op-Referenz | 95 | bestätigt
129 | dead-code | 301 | `facts()`-Abo im Heal-Card-Detail ohne Wirkung | 90 | korrigiert
130 | duplication | 76–93 | Overlay-Kartenhülle doppelt in OverlayCard und FullscreenCard | 60 | korrigiert
131 | duplication | 174–184 | `hand_focus_back` (card.rs) dupliziert `focus_element`-JS inkl. identischem `serde_json::to_string(...).expect("a string serializes")`-Muster | 85 | korrigiert
132 | duplication | 76–93 | Vorschau-Figur und Kartenhülle in OverlayCard und FullscreenCard doppelt | 75 | bestätigt
133 | duplication | 86–94 | Preview-Figur (`figure.settings-preview` + figcaption) wortgleich in card.rs und fullscreen.rs | 90 | bestätigt
134 | duplication | 56 | Overlay-Karten bauen ihr section-Element selbst, wie die Card-Komponente — Beobachtung, kein Merge ohne DOM-Risiko | 35 | korrigiert
135 | quality | 33–38 | Jungler-Ansicht wird pro Render zweimal berechnet | 40 | korrigiert
136 | quality | 301 | facts() wird nur für eine Abo-Nebenwirkung gelesen (AramHealDetails) | 70 | korrigiert
137 | unused-export | 248–251 | `TIMER_ENTRY` nur für einen Integrationstest `pub` | 80 | neu
138 | unused-export | 249–251 | `TIMER_ENTRY` ist ein öffentlicher Alias für einen einzigen Enum-Wert | 75 | korrigiert
139 | unused-export | 251 | `TIMER_ENTRY` ist nur wegen eines Tests `pub` — produktiv nur dateiintern genutzt | 90 | bestätigt

### `crates/companion-app/src/settings/overlay/events.rs` (9)

140 | architecture | 107–126 | Jungle-Snapshot liegt in zwei Formen vor (validierte Struct und Roh-Value) | 30 | korrigiert
141 | dead-code | 52 | Facts-Feld `ticks` wird geschrieben, aber nie gelesen | 90 | korrigiert
142 | dead-code | 52 | Write-only Zähler `Facts.ticks` wird bei jedem `live`-Event inkrementiert, aber nie gelesen | 70 | neu
143 | dead-code | 52 | Schreib-nur-Zähler `Facts.ticks` — wird in `events.rs` inkrementiert, aber nirgends gelesen | 65 | korrigiert
144 | duplication | 108 | Vier Epoch-ms-Uhrenimplementierungen in companion-app — Builds hält zwei eigene parallel zur synchronen Uhr | 70 | korrigiert
145 | duplication | 20–37 | `live_context` in events.rs parst das `live`-Payload handschriftlich mit strenger Serde-Semantik statt der lenienten Core-Sicht | 70 | korrigiert
146 | duplication | 20–39 | gameClientRectPx-Lesen mehrfach implementiert — nur ClientRect::new-Regel ist gefahrlos teilbar | 45 | korrigiert
147 | duplication | 20–41 | `events.rs::live_context` parst die Payload doppelt und klont das Gesamt-`Value` | 70 | korrigiert
148 | duplication | 75–79 | Zwei refresh_settings mit gleichem Namen und Körper, nur mit und ohne notify — bewusste Trennung, nur Namensklärung | 40 | korrigiert

### `crates/companion-app/src/settings/overlay/fullscreen.rs` (3)

149 | architecture | 28–67 | `FullscreenCard` koppelt Proxy-Buttons über parallele Arrays statt über die `Proxy`-Registry | 65 | korrigiert
150 | quality | 74–99 | `proxy_button` mit acht Parametern als Ein-Aufrufer-Helper | 60 | korrigiert
151 | quality | 28–32 | `proxy_button` mit acht Parametern und positionaler Zuordnung | 40 | korrigiert
