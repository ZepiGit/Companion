# Ticket B-be-02

## Owned paths
- `crates/companion-backend/src/augment_tiers.rs`
- `crates/companion-backend/src/augment_vision.rs`
- `crates/companion-backend/src/backend.rs`
- `crates/companion-backend/src/command_args.rs`
- `crates/companion-backend/src/data_dragon.rs`
- `crates/companion-backend/src/draft_intel.rs`
- `crates/companion-backend/src/events.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (162 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/augment_tiers.rs` (28)

1 | dead-code | 86–112, 182–196, 140–150, 636–644 | Champion-Arena-HTML-Zweig (`parse_arena`) ist produktiv ungenutzt | 75 | korrigiert
2 | dead-code | 25 | Arena-HTML-Pfad ist im Produktcode nicht erreichbar | 75 | korrigiert
3 | dead-code | 25 | Arena-Zweig des HTML-Parsers ist in der Produktion nicht erreichbar | 80 | korrigiert
4 | dead-code | 22–43 | Arena-Champion-HTML-Pfad ohne Produktaufrufer (nur Tests + Diagnose-Probe) | 60 | korrigiert
5 | dead-code | 25 | Toter „arena“-Zweig in `parse_champion_tiers` — nur Tests rufen ihn auf | 65 | korrigiert
6 | duplication | 86–112 | Tag-Scan-Schleife in augment_tiers.rs siebenmal (plus Innenschleife) wiederholt, Tag-Stripping zweimal | 85 | korrigiert
7 | duplication | 303–328 | Tier-Rangfolge (S..D → 0..4) viermal im Backend kopiert, dazu identischer Sortierkomparator zweimal | 85 | korrigiert
8 | duplication | 471–532 | Zweiter HTML-Attribut-Lexer in lolalytics_direct.rs | 80 | bestätigt
9 | duplication | 303–328 | Blitz-Tier-Skala S–D mehrfach als Match kopiert (Backend + Core) | 80 | korrigiert
10 | duplication | 303–328 | Tier-Rang-Funktion viermal dupliziert (Domäne aus find_tier) | 85 | korrigiert
11 | duplication | 314–320 | Tier-Skala S/A/B/C/D an vier Stellen im Backend separat kodiert (Querschnittsbefund, eine Stelle in meinem Shard) | 90 | korrigiert
12 | duplication | 165–180 | Tag-Scan-Skelett an sieben Finder-Stellen plus zweimal Tag-Stripping kopiert | 75 | korrigiert
13 | duplication | 165–212 | Drei fast identische Tag-Scan-Schleifen (Name/Icon) in einer Datei | 90 | korrigiert
14 | duplication | 52–72 | Entry-JSON wird zweimal gebaut (`parse_mode_tiers` vs. `make_entry`) | 90 | bestätigt
15 | duplication | 182–196 | Dreimal gleiches „erstes `<img>`-Attribut mit Klasse X“-Scan-Idiom | 80 | bestätigt
16 | duplication | 236–261 | Zwei handgerollte Tag-Stripping-Schleifen und doppelte Tag-Header-Logik in einer Datei | 65 | neu
17 | duplication | 471–532 | Zwei HTML-Attributlexer im Backend mit unterschiedlichen Randfällen | 30 | korrigiert
18 | duplication | 28–40 | Doppelte Deduplizierung der Champion-Karten (Parser und Blitz-Adapter) | 70 | korrigiert
19 | duplication | 45–84 | Eintragskonstruktion in parse_mode_tiers dupliziert make_entry (JSON-Form + Feldableitung) | 65 | neu
20 | duplication | 165–180, 198–215, 218–234, 267–277, 303… | Wiederholtes Tag-Scan-Prolog in allen `find_*`-Helfern (jscpd-Paar) | 70 | korrigiert
21 | duplication | 22–28 | Augment-Modus-Normalisierung parallel in Backend (2×) und Core | 85 | korrigiert
22 | duplication | 45–74 | Entry-JSON-Konstruktion in parse_mode_tiers dupliziert make_entry | 85 | korrigiert
23 | duplication | 67–71, 140–163 | Karten-JSON in `parse_mode_tiers` und `make_entry` doppelt gebaut | 85 | korrigiert
24 | duplication | 182–196 | find_icon und find_augment_alt suchen denselben ersten img.augment-img (jscpd-Paar) | 70 | korrigiert
25 | duplication | 67–71 | Eintrag-JSON wird in zwei Funktionen parallel aufgebaut | 50 | korrigiert
26 | quality | 28–42 | Dedupe-Stufe im Parser doppelt zur Konsumenten-Logik | 45 | bestätigt
27 | quality | 22–27 | Modus-Dispatch mit Fehlerpfad und ungenutztem Alias (nach F1) | 70 | korrigiert
28 | unused-export | 22, 45 | `pub`-API des Moduls ist breiter als jede Nutzung (`pub(crate)` genügt) | 90 | bestätigt

### `crates/companion-backend/src/augment_vision.rs` (41)

29 | architecture | 138–142 | `CardScanner::default` ist ungenutzter Trait-Impl ohne Aufrufer | 60 | neu
30 | architecture | 75 | Zwei pub-Funktionen nur innerhalb ihrer Datei genutzt | 85 | bestätigt
31 | dead-code | 44 | Nur von Tests benutzte Wrapper in `augment_vision.rs` (historischer Modus-Filter + Alloc-Wrapper) | 90 | korrigiert
32 | dead-code | 362–411 | Historischer Katalogpfad `augment_in_mode`/`catalog_for_mode` ist produktiv tot | 90 | korrigiert
33 | dead-code | 363–373, 397–410 | Historischer Modus-Filter `augment_in_mode`/`catalog_for_mode` ist produktiv tot | 92 | korrigiert
34 | dead-code | 362–373, 397–411 | Historischer Modus-Split `augment_in_mode` + `catalog_for_mode` ist tot (ID-Grenze 1000) | 90 | korrigiert
35 | dead-code | 362–372 | `catalog_for_mode` und `augment_in_mode` nur von Tests genutzt, Laufzeit nutzt `catalog_from_mode_metadata` | 80 | bestätigt
36 | dead-code | 362–372 | catalog_for_mode und augment_in_mode nur noch in Tests, Migrationsrest | 90 | bestätigt
37 | dead-code | 362–372 | Test-only Modus-Split `catalog_for_mode` und `augment_in_mode` mit überholter ID-Grenze 1000 | 95 | bestätigt
38 | dead-code | 44–48 | Test-only Delegations-Wrapper `packed_bgra`, `card_frames` und ungenutztes `CardScanner`-Default | 88 | bestätigt
39 | dead-code | 44–48, 266–274 | One-Shot-Wrapper `card_frames` und `packed_bgra` nur von Tests genutzt | 80 | korrigiert
40 | dead-code | 44–48 | `card_frames` und `packed_bgra` sind Wrapper ohne Produktaufrufer; README verweist noch auf `card_frames` | 75 | korrigiert
41 | dead-code | 44–48 | `card_frames` und `packed_bgra` sind reine Test-Wrapper ohne Produktaufrufer | 85 | korrigiert
42 | dead-code | 44–48 | Zwei test-only Wrapper `packed_bgra` und `card_frames` | 90 | bestätigt
43 | dead-code | 44–48 | Zwei pub-Wrapper nur für Tests (card_frames, packed_bgra) | 85 | korrigiert
44 | duplication | 503–525, 528–552 | Zwei Tests bauen dieselbe Drei-Karten-Fixture doppelt auf (jscpd-Paar) | 85 | korrigiert
45 | duplication | 505–515, 533–543 | Identische Drei-Karten-Pixel-Fixture in zwei Tests dupliziert (jscpd-Paar) | 85 | bestätigt
46 | duplication | 503–525 | Dreikarten-Pixelfixture im Test kopiert | 95 | bestätigt
47 | duplication | 383–395 | `catalog_for_mode` dupliziert den Körper von `catalog_from_mode_metadata` | 90 | neu
48 | duplication | 6–13 | Zwei identische `Rect`-Typen im Backend (`augment_vision` vs. `augment_selection`) mit manueller Feld-Konvertierung | 60 | korrigiert
49 | duplication | 7–13 | Mehrere identische Integer-`Rect`-Typen in companion-backend (mit manuellem drittem in companion-core) und Hand-Konvertierungen | 60 | korrigiert
50 | duplication | 505–514 | Identischer Testfixture-Block zweimal in `augment_vision.rs` | 95 | korrigiert
51 | duplication | 180 | Doppelte Luminanz-Formel und doppelte Test-Pixelzeichner in `augment_vision.rs` | 80 | korrigiert
52 | duplication | 505–515 | Duplizierter Pixel-Fixture-Bau in zwei Unit-Tests (jscpd-Paar) | 95 | korrigiert
53 | duplication | 6–19 | Drei strukturgleiche `Rect`-Typen im Backend | 70 | korrigiert
54 | duplication | 434–442 | Zwei Namens-Normalisierer mit unterschiedlichen Regeln (`tier_key` vs. `normalize`) | 30 | korrigiert
55 | duplication | 180, 330 | `114/587/299`-Grauformel wortgleich zweimal in `augment_vision` (OpenCV-Formel in `jungle_capture` bewusst getrennt) | 85 | korrigiert
56 | duplication | 180 | Luminanz-Formel (114/587/299)/1000 zweimal handkopiert | 95 | bestätigt
57 | duplication | 180 | Luminanz-Formel (114/587/299) zweimal in augment_vision.rs | 85 | neu
58 | duplication | 177–181, 328–331 | Helligkeitsformel (114/587/299) zweimal ausgeschrieben statt einer `brightness`-Hilfsfunktion | 75 | korrigiert
59 | duplication | 180–181 | Luma-Formel zweimal in derselben Datei kopiert | 70 | korrigiert
60 | duplication | 179–181 | Luma-Formel `(114·R + 587·G + 299·B) / 1000` zweimal inline | 70 | korrigiert
61 | quality | 375–379, 389–393, 424 | `CatalogName.key` ist ein abgeleitetes, potentiell inkonsistentes Duplikat von `text_key(name)` | 70 | bestätigt
62 | quality | 180–181 | Luma-Koeffizienten 114/587/299 zweimal kopiert | 80 | bestätigt
63 | quality | 288–295 | `title_scale` ohne jede Testabdeckung (produktiv, aber 2-Zeilen-Logik ungeprüft) | 85 | neu
64 | test-obsolete | 362–372 | `catalog_for_mode` und `augment_in_mode` nur in Tests erreichbar, widersprechen D-63 | 80 | bestätigt
65 | test-redundancy | 503–526 | Doppelter Drei-Karten-Pixelaufbau in zwei augment_vision-Tests | 90 | bestätigt
66 | test-redundancy | 503–514 | Kartenfixture-Block zweimal in den augment_vision-Tests kopiert | 90 | bestätigt
67 | unused-export | 44–48, 266–274 | Test-only Wrapper `packed_bgra` und `card_frames` | 85 | korrigiert
68 | unused-export | 23 | Gesamte `pub`-Oberfläche breiter als nötig; ungenutztes `Default for CardScanner` | 75 | korrigiert
69 | unused-export | 75 | Zu weite Sichtbarkeit von `text_key` und `compute_side` | 95 | bestätigt

### `crates/companion-backend/src/backend.rs` (8)

70 | architecture | 24–81 | Drei Schichten für denselben Zustandssatz (Backend-Ansicht, BackendParts, StandaloneParts) | 50 | korrigiert
71 | dead-code | 218–258 | `ReemitFilter` ist komplett tot — nur seine eigenen Tests rufen ihn | 95 | bestätigt
72 | docs | 1–9 | Veraltete Tauri-Doku in allen drei Dateien beschreibt abgeschaffte Verdrahtung | 90 | bestätigt
73 | docs | 1–13 | Veraltete Tauri-Doku in `backend.rs` beschreibt nicht mehr existierende Shell-Verdrahtung | 80 | korrigiert
74 | docs | 1–10 | `backend.rs`-Modulkopf beschreibt eine gelöschte Tauri-Shell als Gegenwart | 90 | bestätigt
75 | docs | 1–9 | Veraltete Tauri- und ui/-Verweise in den Modul-Dokumentationen | 90 | korrigiert
76 | docs | 1–9 | Veraltete Tauri-Verweise und Ticket-Nummer in Doku-Kommentaren | 65 | korrigiert
77 | duplication | 28–62 | `FakeHost` (Test) dupliziert `StandaloneParts`-Felder und das `Backend`-Literal | 70 | korrigiert

### `crates/companion-backend/src/command_args.rs` (11)

78 | architecture | 45–145 | Handgeschriebener `Item`-Deserializer dupliziert den `serde_json::Value`-Deserializer | 65 | korrigiert
79 | architecture | 44–64 | Tauri-Kompatibilitäts-Deserializer für Argument-Bindung | 40 | korrigiert
80 | dead-code | 299–325 | catalog_args und CatalogCall sind nur Testorakel; die Doku behauptet eine Produktnutzung | – | korrigiert
81 | dead-code | 299–325 | `catalog_args` und `CatalogCall` nur von Tests genutzt, Docstring veraltet | 90 | bestätigt
82 | dead-code | 301–327 | `catalog_args`/`CatalogCall` ist eine tote zweite Bindungsschicht für zwei Commands | 90 | korrigiert
83 | dead-code | 301–324 | `catalog_args`/`CatalogCall` sind test-only; ihr Test ist zirkulär und deckt `version`/`fallbackVersion`-Fehlerpfade nicht ab | 85 | korrigiert
84 | duplication | 301–326 | Tote Duplikation `catalog_args`/`CatalogCall` — zweiter Bindungsweg ohne Produktaufrufer | 90 | bestätigt
85 | duplication | 300–326 | `CatalogCall`/`catalog_args` dupliziert die typisierte Bindung und hat keinen Prod-Aufrufer mehr | 85 | korrigiert
86 | duplication | 202 | Backend-Argumentstructs duplizieren die IPC-Argumentstructs (neu) | 35 | neu
87 | unused-export | 299–325 | `catalog_args`/`CatalogCall` nur für Tests, Doku behauptet Produktnutzung | 90 | korrigiert
88 | unused-export | 299–325 | `catalog_args` und `CatalogCall` nur von einem Integrationstest genutzt (Pipe-Dispatch existiert nicht mehr) | 85 | bestätigt

### `crates/companion-backend/src/data_dragon.rs` (22)

89 | duplication | 111–191 | Parallele Data-Dragon-Lader: versions.json, Champion-Parsing und CDN-URL mehrfach implementiert | 75 | korrigiert
90 | duplication | 34–144 | `data_dragon.rs` lädt Versionen/Champions an Manifest-Cache und Retry-Infrastruktur vorbei; Locale-Lesung dupliziert `inproc.rs` | 75 | korrigiert
91 | duplication | 80–95 | app_state-Lesen mehrfach von Hand implementiert (Umfang in Lauf 1 zu klein) | 70 | korrigiert
92 | duplication | 80–95 | App-State-Lesen ist sechsfach kopiert — gemeinsamer Storage-Helfer fehlt | 60 | korrigiert
93 | duplication | 80–95 | app_state-Einzelwert-Lesen mehrfach implementiert — `read_value` sogar wortgleich doppelt | 75 | korrigiert
94 | duplication | 80–109 | Zwei Locale-Abbildungen UI-Sprache → Data-Dragon-Locale mit widersprüchlichem Fallback | 85 | korrigiert
95 | duplication | 111–134 | Abruf/Auswahl der neuesten Patch-Version an vier Stellen mit unterschiedlicher Validierung | 50 | korrigiert
96 | duplication | 127 | DD-Versions- und CDN-URLs in mehreren Modulen hart kodiert; Versions-Auswahl nicht synchronisierbar | 65 | korrigiert
97 | duplication | 111–141 | versions.json-Abruf + Patch-Wahl mehrfach — data_dragon.rs weicht von static_data.rs ab | 70 | korrigiert
98 | duplication | 115–132 | `versions.json` wird von vier unabhängigen Lesern geholt | 40 | korrigiert
99 | duplication | 121–143 | data_dragon holt versions.json und champion.json nackt statt über fetch::get_json | 70 | korrigiert
100 | duplication | 77–95 | ui_locale dupliziert den Storage-String-Read von inproc::stored_locale | 60 | neu
101 | duplication | 80–93 | ui_locale (data_dragon) dupliziert stored_locale (inproc) nahezu identisch | 60 | neu
102 | duplication | 42–48 | Doppelte Status-Publish-+Retry-Schleife in data_dragon::load (jscpd-Klon) | 95 | bestätigt
103 | duplication | 44–48 | Identische Fehler-Status-Publizierung zweimal in der DDragon-Ladeschleife | 95 | korrigiert
104 | duplication | 42–48 | Status-Meldung und 15-s-Retry in load() doppelt | 80 | bestätigt
105 | duplication | 101–109 | Zwei Locale-Mappings mit unterschiedlichem Fallback und unterschiedlicher Eingangsform | 45 | korrigiert
106 | duplication | 42–48 | Doppelter Fehlerpfad in data_dragon::load (identischer Status-Event-Text) | 75 | korrigiert
107 | duplication | 42–48 | Status-Publish und 15-s-Retry zweimal in `load` | 90 | korrigiert
108 | duplication | 34–75 | `data_dragon::load` kopiert Fehlerpfad und 15-s-Retry zweimal | 80 | korrigiert
109 | duplication | 42–72 | jscpd-Klon in data_dragon.rs:42-48 ↔ 66-72 ist der Retry-Block mit identischem Status-Text | 75 | korrigiert
110 | unused-export | 21–34 | `pub`-Sichtbarkeiten über dem tatsächlichen Gebrauch in data_dragon.rs und draft_intel.rs | 60 | korrigiert

### `crates/companion-backend/src/draft_intel.rs` (13)

111 | architecture | 152–164 | Draft-Intel-Wire-Form in Backend und IPC doppelt — aber nicht feldgleich | 30 | korrigiert
112 | dead-code | 159–161 | `physical`/`magic`/`hybrid` werden serialisiert, aber von niemandem gelesen (Enemy-Zähler sind auch intern tot) | 70 | korrigiert
113 | docs | 24 | Modul-Doku zu den Comp-Warnungen lässt die Hybrid-Ausnahme aus | 85 | korrigiert
114 | docs | 18–21 | Modul-Doku zur Damage-Ableitung verschweigt die Grey-Zone-Auflösung der Info-Werte | 70 | neu
115 | duplication | 153–165 | Wire-Typen für Draft-Intel doppelt definiert (Backend und IPC) — Beobachtung mit präzisierter Lage | 40 | korrigiert
116 | duplication | 51–118 | `draft_intel` liest Tag-/Info-Prädikate mehrfach — Schwelle `Mage && info_magic >= 8` wortgleich an zwei Stellen | 60 | korrigiert
117 | duplication | 51–65 | Champion-Trait-Ableitung (tags⊇X ∧ info-Schwelle) und Matchup-Verdict mehrfach verstreut | 70 | korrigiert
118 | duplication | 142–148 | Verdict-Label-Abbildung in zwei Dateien der Backend-Crate | 50 | korrigiert
119 | duplication | 62 | Mage-Burst-Prädikat in derive_traits und derive_phase doppelt | 40 | korrigiert
120 | quality | 291–304 | `advisor_matchup_score` baut komplette `Vec<Matchup>` (inkl. Namens-Klone), um nur zu mitteln | 75 | korrigiert
121 | test-redundancy | 429–435 | Test `matchup_early_vs_late` ist im Test `build_matchups_skips_unknown_enemies` enthalten | 70 | korrigiert
122 | unused-export | 230, 277 | `pub`-Sichtbarkeit ohne externen Konsumenten (`DraftIntel`, `get_draft_intel`) | 85 | bestätigt
123 | unused-export | 230 | `pub mod draft_intel` exponiert `get_draft_intel`/`DraftIntel` weiter als nötig, `advisor_matchup_score` ist dagegen korrekt `pub(crate)` | 60 | neu

### `crates/companion-backend/src/events.rs` (39)

124 | architecture | 35 | Broadcast-Kanal, `spawn_forwarder` und `BusReceiver` ohne Produktionskonsumenten | 80 | korrigiert
125 | architecture | 39–40 | Verlustbehafteter Broadcast-Kanal (`tx`/`subscribe()`/`spawn_forwarder`) ist produktiv ungenutzt — alle Konsumenten sind lossless | 85 | korrigiert
126 | architecture | 198–258 | `ReemitFilter` ist tote Tauri-Kompatibilitätsschicht ohne Produktkonsument | 95 | korrigiert
127 | architecture | 39–40 | Lossy-Broadcast-Kanal im EventBus hat keinen Produktionsleser | – | korrigiert
128 | backend | 86–89 | `encode` serialisiert doppelt — String plus erneutes Parsen statt `to_raw_value` | 80 | korrigiert
129 | dead-code | 30–56 | Lossy-Broadcast-Pfad (`subscribe`/`spawn_forwarder`/`BusReceiver`) nur noch testgenutzt | 88 | korrigiert
130 | dead-code | 195–259 | `ReemitFilter` ist toter Tauri-Altbau — nur noch von eigenen Tests benutzt | 95 | korrigiert
131 | dead-code | 199–259 | `ReemitFilter` ist nach der Tauri-Entfernung vollständig tot | 95 | korrigiert
132 | dead-code | 198–258 | Re-Emit-Filter `ReemitFilter` ohne Aufrufer (Event-Tap entfallen) | 95 | bestätigt
133 | dead-code | 198–258 | ReemitFilter ohne jeden Aufrufer (Tap-Mechanismus entfallen) | 97 | bestätigt
134 | dead-code | 198–258, 498–542 | Ungenutzter ReemitFilter (Relikt des entfernten Tauri-Event-Taps) | – | bestätigt
135 | dead-code | 198–258 | `ReemitFilter` ist toter Tauri-Rest — null Prod-Referenzen, nur eigene Tests | 92 | bestätigt
136 | dead-code | 198–258 | ReemitFilter ist in der Produktion ohne Aufrufer (Tauri-Relikt) | 90 | bestätigt
137 | dead-code | 198–258 | ReemitFilter ohne Produktionsnutzung (Tauri-Re-Emit-Filter) | 95 | korrigiert
138 | dead-code | 40 | `spawn_forwarder`, `BusReceiver` und der Broadcast-Kanal haben keinen Produktleser mehr | 80 | korrigiert
139 | dead-code | 56 | Broadcast-Kanal, `subscribe()`, `spawn_forwarder` und `BusReceiver` nur von Tests genutzt | 85 | korrigiert
140 | dead-code | 39–40 | Broadcast-Pfad des EventBus hat keinen Produktions-Subscriber | 80 | korrigiert
141 | dead-code | 39–40 | Lossy-Broadcast-Kanal sowie spawn_forwarder/BusReceiver ohne Produktionsempfänger | 85 | korrigiert
142 | dead-code | 264–308, 386–432 | spawn_forwarder und BusReceiver existieren nur für den Test-Harness der alten Shell | – | korrigiert
143 | dead-code | 264–308 | `spawn_forwarder`/`BusReceiver` sind nur noch Test-Infrastruktur, keine Produkt-API | 85 | korrigiert
144 | docs | 1–26 | Moduldoku und Kommentare beschreiben das gelöschte Tauri-Prozessmodell statt der heutigen Verdrahtung | 90 | korrigiert
145 | docs | 1–27 | Modul-Doku beschreibt die entfernte Tauri-Shell als Gegenwart | 90 | korrigiert
146 | docs | 1–27 | Modul- und Methoden-Doku beschreibt eine gelöschte Tauri-Shell und Pipe-Konsumenten | 95 | korrigiert
147 | docs | 3–11 | Veraltete Tauri-Doku in events.rs und backend.rs | – | korrigiert
148 | docs | 1–27 | Modul-, Typ- und Funktionsdoku verweisen auf nicht vorhandene Komponenten | 90 | korrigiert
149 | docs | 1–27 | Modul- und Methodendoku beschreibt entfernte Tauri-Architektur | 95 | bestätigt
150 | duplication | 317–332 | Test-Fixtures doppelt — jscpd-Paar 317↔349 ist ein echtes Test-Duplikat; Payload-Literal steht fünfmal (nicht viermal) | 85 | korrigiert
151 | duplication | 317–325 | jscpd-Klonpaar in den events.rs-Tests — wiederholtes Publish-/Assert-Gerüst | 60 | korrigiert
152 | duplication | 94–102 | Fallback `fan_out + tx.send` dreimal kopiert statt einmal gebündelt | 95 | bestätigt
153 | duplication | 134–138 | `publish_sync` ohne Sink dupliziert `publish` | 80 | korrigiert
154 | quality | 86–90 | encode serialisiert doppelt (to_string, danach RawValue-Revalidierung) | 80 | korrigiert
155 | quality | 1–17 | Modul-Doku beschreibt die gelöschte Tauri-Shell (Kommentar-Altlast) | 90 | bestätigt
156 | test-redundancy | 333–365 | Doppelte Publish-Tests (Startup-Fall und Publish ohne Subscriber) | 75 | korrigiert
157 | test-redundancy | 333–342, 344–365 | Redundante Tests in events.rs | – | bestätigt
158 | test-redundancy | 317–331 | Redundante Tests in events.rs (Subscription-Basisfall doppelt, Publish ohne Subscriber doppelt) | 85 | korrigiert
159 | test-redundancy | 316–331 | Doppelte Publish-Tests in events.rs | 90 | korrigiert
160 | test-redundancy | 316–333 | Zwei Tests prüfen byte-identisch denselben Publish-Pfad (jscpd-Paar) | 85 | bestätigt
161 | unused-export | 264–308 | `spawn_forwarder` + `BusReceiver` sind reine Test-Hilfen in der Prod-API — und lassen `EventBus::subscribe()` produktiv ungenutzt zurück | 85 | korrigiert
162 | unused-export | 260–262 | `DeliveredEvent` ist ein öffentlicher Alias ohne externen Nutzer | 95 | bestätigt
