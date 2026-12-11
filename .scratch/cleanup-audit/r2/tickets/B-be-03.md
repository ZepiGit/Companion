# Ticket B-be-03

## Owned paths
- `crates/companion-backend/src/fetch.rs`
- `crates/companion-backend/src/fixtures/provider-lolalytics-diana-arena-live.json`
- `crates/companion-backend/src/fixtures/provider-mobalytics-diana-arena-live.json`
- `crates/companion-backend/src/fixtures/provider-opgg-diana-aram-live.json`
- `crates/companion-backend/src/fixtures/provider-opgg-diana-arena-live.json`
- `crates/companion-backend/src/fixtures/provider-opgg-diana-mayhem-page.html`
- `crates/companion-backend/src/game_context.rs`
- `crates/companion-backend/src/game_watcher.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-03.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-03.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (133 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/fetch.rs` (16)

1 | dependency | 146–205 | Handgerollter IMF-fixdate-Parser (~60 Zeilen) statt httpdate-Crate; Datums-Zweig ungetestet | 60 | korrigiert
2 | docs | 1 | Kommentare verweisen auf nicht vorhandene Dateien (ui/, src-tauri/, event_tap.rs) | 95 | bestätigt
3 | duplication | 145–201 | IMF-fixdate-Parser und Hinnant-Umrechnung mehrfach implementiert | 85 | bestätigt
4 | duplication | 146–205 | HTTP-Datum- und Zivilkalender-Algorithmen mehrfach implementiert | 85 | korrigiert
5 | duplication | 146–200 | HTTP-Datumsparser (IMF-fixdate) doppelt implementiert – mit unterschiedlicher Strenge | 85 | korrigiert
6 | duplication | 146–201 | HTTP-Datums-Parser (IMF-fixdate) doppelt implementiert | 70 | bestätigt
7 | duplication | 131–203 | IMF-fixdatum-Parser und Hinnant-Algorithmus zweimal implementiert | 95 | korrigiert
8 | duplication | 146–201 | HTTP-Datum (IMF-fixdate + Hinnant) zweimal implementiert — fetch.rs und recommendations/transport.rs | 80 | korrigiert
9 | duplication | 208–273 | Zwei parallele Retry-Transporte mit gleichen Funktionsnamen und widersprüchlicher 429-Politik | 60 | korrigiert
10 | quality | 227–230 | `get_with_retry` prüft die Retry-After-Obergrenze doppelt | 75 | korrigiert
11 | quality | 229 | `expect` im Retry-Pfad von `get_with_retry` | 75 | bestätigt
12 | quality | 13 | pub-Sichtbarkeit mehrerer nur crate-intern genutzter Items zu weit (Sammel-Finding) | 85 | korrigiert
13 | quality | 13 | Sichtbarkeit zu weit — drei `pub`-Items nur in der eigenen Datei bzw. einem Aufrufer genutzt | 70 | korrigiert
14 | quality | 145–201 | Retry-After-Datumsparser ist ungetestet — und existiert zweit in `transport.rs` (dort getestet) | 55 | korrigiert
15 | unused-export | 13 | `REQUEST_TIMEOUT` ist `pub` ohne externe Nutzung; gleicher 10-s-Wert als Literal dupliziert | 95 | bestätigt
16 | unused-export | 13, 16, 74, 79, 208, 265 | pub-Sichtbarkeiten ohne Konsumenten außerhalb der Crate — mit Expositions-Kaskade bei ChampMap | 80 | korrigiert

### `crates/companion-backend/src/fixtures/provider-lolalytics-diana-arena-live.json` (2)

17 | duplication | 41–185 | Ungenutzte Teilbäume in zwei Live-Captures (Lolalytics-`graph`, OP.GG-`summary`) | 65 | neu
18 | duplication | 1–255 | Lolalytics-Arena-Fixture: `graph`-Rank-Blöcke, `wrs`-Block und `header`-Platzierungsfelder werden von keinem Konsumenten gelesen (~150 von 255 Zeilen) | 100 | korrigiert

### `crates/companion-backend/src/fixtures/provider-mobalytics-diana-arena-live.json` (2)

19 | duplication | 1 | Mobalytics-„arena-live“-Fixture ist eine GraphQL-Form ohne Arena-Kennzeichen | 25 | korrigiert
20 | test-redundancy | 1 | Mobalytics-Live-Fixture ist eine 1-zeilige Minifizierung, deren Arena-Beleg sich mit der GQL-Fixture weitgehend deckt – aber nicht ersatzlos austauschbar (fehlendes `champion.id`… | 90 | korrigiert

### `crates/companion-backend/src/fixtures/provider-opgg-diana-aram-live.json` (1)

21 | duplication | 1–980 | op.gg-ARAM-Fixture: ~770 von 980 Zeilen werden von keinem Test gelesen (nur `data.trends` + `summary.id` + `meta.version` + `game_lengths` sind belegt) | 100 | korrigiert

### `crates/companion-backend/src/fixtures/provider-opgg-diana-arena-live.json` (2)

22 | duplication | 166–613 | Arena-Live-Fixture enthält ~450 Zeilen Skill-Rohdaten, von denen nur die ersten Einträge je gelesen werden | 85 | korrigiert
23 | duplication | 1–614 | Arena-Fixture wird in drei Tests mit identischer Ladepräambel eingelesen | 30 | korrigiert

### `crates/companion-backend/src/fixtures/provider-opgg-diana-mayhem-page.html` (2)

24 | duplication | 1 | Zwei Decoder für Next.js-Flight-Daten (`self.__next_f.push`) in companion-backend | 50 | korrigiert
25 | duplication | 1 | Mayhem-Page-Fixture ist mehrere KB Ballast für einen Ablehntest, der nur fünf Identitätsfelder braucht – auf minimales Flight-Skript kürzen | 65 | korrigiert

### `crates/companion-backend/src/game_context.rs` (9)

26 | architecture | 1–23 | `game_context.rs` ist eine reine Weiterleitung auf `companion_core::context` | 70 | korrigiert
27 | architecture | 1–23 | Weiterleitungs-Shim game_context.rs entfernen | 70 | bestätigt
28 | architecture | 1–23 | game_context.rs ist eine reine Weiterleitung auf companion_core::context (Migrationsrest) | 75 | korrigiert
29 | architecture | 8–24 | Weiterleitungs-Wrapper in companion-backend/src/game_context.rs | 65 | korrigiert
30 | architecture | 1–23 | `game_context.rs` ist ein Weiterleitungs-Wrapper — Caller-Umfang ist jetzt vollständig geprüft | 50 | korrigiert
31 | docs | 1–5 | Kopfkommentar verweist auf das gelöschte ui/shared.js | 90 | bestätigt
32 | duplication | 1–23 | Forwarding-Datei `game_context.rs` ist eine reine Umbenennungs-/Konvertierungsschicht ohne eigenen Wert | 85 | korrigiert
33 | duplication | 1–23 | `game_context.rs` ist reines 1:1-Forwarding an `companion-core::context` — Datei ersatzlos streichen | 90 | korrigiert
34 | duplication | 1–23 | `game_context.rs` ist ein reiner Forwarding-Shim zu `companion_core::context` | 90 | bestätigt

### `crates/companion-backend/src/game_watcher.rs` (99)

35 | architecture | 397–408 | get_*-Wrapper ohne Zweck (Option-Umweg) und pub-Items ohne Aufrufer außerhalb | 75 | korrigiert
36 | architecture | 189–203 | `DetailFetch`-Enum doppelt definiert (lcu_client vs. match_history) — Brücken-Mapping in game_watcher | 60 | bestätigt
37 | architecture | 1489–1498 | Rarity-Token-Fold liegt in der Backend-Crate, Klassen-Literale sind doppelt | 45 | bestätigt
38 | architecture | 295 | fetch_*-Funktionen (und übrige pub-/pub(crate)-Items dieser Datei) sind weiter sichtbar als nötig | 90 | korrigiert
39 | architecture | 2317–2567 | Profile-Parser-Tests liegen in game_watcher.rs statt profile_parser.rs | 85 | korrigiert
40 | architecture | 1190–1305 | get_season_ranks vermischt vier Quellen, LCU-Abrufe seriell | 40 | korrigiert
41 | backend | 1708–1725 | Collection-Metadaten werden erst nach den Inventar-Abrufen geladen | 85 | bestätigt
42 | backend | 240–293 | Fünf Profilseiten werden seriell abgerufen und liegen im join3-Pfad | 40 | bestätigt
43 | backend | 1715–1725 | get_collection lädt Ward-/Emote-/Icon-Metadaten erst nach den Inventaren | 35 | korrigiert
44 | backend | 272–278 | Unnötiges Klonen beim Zusammenführen der Seiten | 25 | korrigiert
45 | docs | 731–732 | Doc-Kommentar zu fetch_foreign_profile nennt 20 Spiele, der Code lädt 100 | 95 | bestätigt
46 | docs | 813–817 | Doc-Kommentar zu lcu_idle_backoff: 60er-Cap „matches the 30 s target cap exactly“ ist falsch | 95 | bestätigt
47 | docs | 7–25 | Dateikopf und „Command:“/„invoke“-Doku beschreiben einen alten Aufrufweg | 85 | korrigiert
48 | docs | 425–427 | Kommentare behaupten, lcu_get prüfe den HTTP-Status nicht – der Code prüft ihn | 85 | bestätigt
49 | docs | 730–732 | Doku von fetch_foreign_profile nennt 20 Matches, der Code lädt 100 | 95 | bestätigt
50 | docs | 811–814 | Kommentar zu lcu_idle_backoff nennt eine falsche 30-s-Schwelle | 90 | bestätigt
51 | duplication | 208–232 | `current_lcu`-Lockblock elfmal und Null-zu-None-Wrapper fünfmal | 90 | korrigiert
52 | duplication | 210 | Credential-Klon-Boilerplate elfmal wiederholt | 95 | korrigiert
53 | duplication | 210 | Credential-Klonen 11× wiederholt statt einer Hilfsfunktion | 85 | bestätigt
54 | duplication | 210 | Lock-Clone-Muster 11-mal statt Helfer | 95 | korrigiert
55 | duplication | 210 | `current_lcu`-Klon-Boilerplate elfmal kopiert | 95 | bestätigt
56 | duplication | 210 | Lock-Clone-Block (11×) und Null-zu-None-Wrapper (5×) wiederholt | 85 | korrigiert
57 | duplication | 209 | Elfmal derselbe LCU-Credential-Klon-Block in der Shard-Datei (plus zwei Einzeiler außerhalb) | 95 | korrigiert
58 | duplication | 210 | LCU-Zugriff „Lock, klonen, sonst Null“ elfmal in einer Datei, dazu in weiteren Modulen | 85 | bestätigt
59 | duplication | 338–341 | Saison-Ränge duplizieren Tier-/Divisionsprüfung und Eintragbau von `ranked_queue` — plus Queue-Key-Mapping | 70 | korrigiert
60 | duplication | 295 | Fünf `fetch_*`/`get_*`-Wrapper-Paare mit identischem Null-zu-None-Muster | 90 | korrigiert
61 | duplication | 338–355 | Saison-Rang-Zeilen werden dreimal von Hand gebaut statt über `ranked_queue`-Logik | 80 | bestätigt
62 | duplication | 1313–1336 | CDragon-Metadaten-Cache zweimal implementiert, Basis-URL fünfmal literal | 85 | korrigiert
63 | duplication | 1616–1645 | Fallback-Schleifen in Inventory- und Season-Eintragsbau doppelt | 65 | korrigiert
64 | duplication | 184–200 | Zwei identische DetailFetch-Enums, Variantenabbildung von Hand | 85 | korrigiert
65 | duplication | 295 | Fünf `fetch_*`→Null→`None`-Wrapper-Paare (Code + unnötiges `pub`) | 85 | korrigiert
66 | duplication | 189–201 | Zwei identische `DetailFetch`-Enums mit Umpacken in `WatcherLcu` | 85 | korrigiert
67 | duplication | 313–322 | Mastery-Fallback-Kette (neuer Endpoint vor altem) dreimal implementiert | 90 | bestätigt
68 | duplication | 112–143 | `lcu_post`/`lcu_delete`/`lcu_patch` duplizieren Request-Bau von `lcu_get`/`lcu_detail_fetch` im selben Crate | 85 | bestätigt
69 | duplication | 295–373 | Profil-Fetch-Gerüst (Identity-first + join3) in `fetch_profile` und `fetch_foreign_profile` doppelt | 75 | bestätigt
70 | duplication | 1097–1110 | Kalenderjahr aus Unix-Zeit doppelt (Backend unix_year vs. core year_of_ms) | 88 | korrigiert
71 | duplication | 295–372 | fetch_profile dupliziert build_foreign_profile | 70 | bestätigt
72 | duplication | 184–205 | DetailFetch-Enum doppelt definiert und per Hand umgemappt | 80 | bestätigt
73 | duplication | 1044 | Tier-/Division-Prädikat (`NONE`/`UNRANKED`/`NA`) an fünf Stellen handkopiert statt `ranked_queue` zu teilen | 90 | korrigiert
74 | duplication | 1097–1108 | `unix_year` kopiert den Hinnant-Algorithmus aus companion-core | 90 | korrigiert
75 | duplication | 1313–1334 | `skin_meta` ist eine Kopie von `cdragon_meta` | 90 | bestätigt
76 | duplication | 1313–1333 | `skin_meta` dupliziert den Rumpf von `cdragon_meta`; CDragon-Basis-URL viermal als Literal | 95 | bestätigt
77 | duplication | 1313–1334 | skin_meta dupliziert cdragon_meta bis auf die Form-Prüfung | 90 | bestätigt
78 | duplication | 1313–1335 | `skin_meta` dupliziert `cdragon_meta` bis auf die Formprüfung | 95 | korrigiert
79 | duplication | 1026–1085 | `parse_season_ranks` dupliziert die Filterlogik von `ranked_queue` (profile_parser) | 70 | korrigiert
80 | duplication | 184–202 | Zwei `DetailFetch`-Enums mit 1:1-Übersetzung in WatcherLcu | 90 | bestätigt
81 | duplication | 1313–1334 | skin_meta dupliziert cdragon_meta | 85 | bestätigt
82 | duplication | 2037–2050 | `assert_ipc_fixture` in beiden Backend-Dateien byte-identisch dupliziert | 85 | bestätigt
83 | duplication | 1307–1393 | CDragon-Wrapper `skin_meta` dupliziert das Fetch-/Cache-Muster von `cdragon_meta` | 65 | korrigiert
84 | duplication | 313–325 | Mastery-Fallback-Future in `fetch_profile` und `fetch_foreign_profile` doppelt | 95 | bestätigt
85 | duplication | 1453–1488 | Skin-Eintrag-Konstruktion in Katalog und Inventar doppelt | 90 | bestätigt
86 | duplication | 112–145 | LCU-Request-Bau (URL + Basic-Auth) an fünf Stellen, plus zwei weitere mit hartkodiertem Pfad | 80 | korrigiert
87 | duplication | 313–323 | Mastery-Fallback-Kette dreimal, Endpunkt-Pfade dupliziert | 75 | bestätigt
88 | duplication | 1453–1487 | Skin-Eintrag wird in `catalog_from_meta` und `collect_skin_entries` doppelt gebaut | 85 | bestätigt
89 | duplication | 295–372 | Profil-Skelett in `fetch_profile` und `fetch_foreign_profile` doppelt (Identität → Mastery-Fallback → join3) | 65 | neu
90 | duplication | 1097–1110 | `unix_year` dupliziert `civil_from_days` aus companion-core (dritte Kopie in jungle_route) | 85 | korrigiert
91 | duplication | 1616–1644 | Zwei identische Fallback-Schleifen für Inventare | 80 | bestätigt
92 | duplication | 91–143 | LCU-Requests von Hand gebaut (Schreiben, GET, Detail) | 65 | korrigiert
93 | duplication | 1313–1333 | `skin_meta` dupliziert Fetch-und-Cache-Rumpf von `cdragon_meta` | 90 | korrigiert
94 | duplication | 111–141 | LCU-Request-Gerüst (URL und Basic-Auth) fünffach gebaut | 60 | korrigiert
95 | duplication | 2037 | Identischer `assert_ipc_fixture`-Helfer doppelt in `companion-backend` (test-only) | 85 | neu
96 | duplication | 316–324 | Mastery-Fetch (neuer + alter Endpunkt) in `fetch_profile` und `fetch_foreign_profile` dupliziert | 80 | neu
97 | duplication | 400–407 | Fünf identische Null→None-Wrapper der get_*-Kommandos | 80 | neu
98 | duplication | 189–203 | `DetailFetch`-Enum-Mapping 1:1 von Hand nachgebaut | 90 | bestätigt
99 | duplication | 1453–1488 | Skin-Eintrag-Bau in `catalog_from_meta` und `collect_skin_entries` doppelt | 70 | neu
100 | duplication | 1616–1651 | `first_skins_inventory` und `first_id_inventory` sind dieselbe „erste nicht-leere Antwort gewinnt“-Schleife | 60 | neu
101 | duplication | 338–339 | Ranked-Regeln (Unranked-Tier, Division „NA“, Queue-Schlüssel) an mehreren Stellen | 80 | korrigiert
102 | duplication | 313–323 | Drei Mastery-Fallback-Ketten mit gleicher Reihenfolge und gleichen Pfaden | 70 | korrigiert
103 | duplication | 1465–1475 | Skin-Eintrag wird in zwei Funktionen fast gleich aufgebaut | 80 | bestätigt
104 | duplication | 295–365 | Profil-Skelett (Identität → join3 → Sections) in fetch_profile und fetch_foreign_profile doppelt | 60 | neu
105 | duplication | 313–314 | Mastery-Fallback-Logik in beiden Profil-Fetches dupliziert | 90 | korrigiert
106 | duplication | 317–323 | Mastery-Fallback identisch dupliziert (Identity-Helper so nicht umsetzbar) | 75 | korrigiert
107 | duplication | 1465–1475 | catalog_from_meta und collect_skin_entries bauen dieselbe Skin-Entry | 70 | bestätigt
108 | duplication | 809–817 | Zwei Backoff-Formeln mit gleicher Gestalt und parallelen Tests | 80 | korrigiert
109 | duplication | 1527–1580 | Ownership-Prädikat zweimal — mit abweichender Konflikt-Semantik | 70 | bestätigt
110 | duplication | 338–341 | QueueType→Schlüssel-Mapping (`solo`/`flex`) zweimal identisch | 85 | neu
111 | duplication | 809–821 | Zwei Backoff-Formeln mit gleicher Struktur (`lcu_idle_backoff`, `live_poll_backoff`) | 60 | korrigiert
112 | duplication | 112–143 | LCU-Request-Aufbau (URL und Basic-Auth) mehrfach dupliziert | 70 | korrigiert
113 | duplication | 1616–1631 | Inventar-Fallback-Ketten haben dieselbe Schleife zweimal | 55 | korrigiert
114 | duplication | 254–287 | Seitenschleife und PAGE-Konstante für denselben LCU-Endpunkt doppelt | 35 | korrigiert
115 | duplication | 243 | Pfad-Builder für Summoner-by-puuid und Match-Seiten mehrfach — mit Encoding-Falle | 60 | korrigiert
116 | duplication | 1319 | CDragon-Basis-URL in game_watcher als Literal, core hat eine (private) Konstante | 70 | korrigiert
117 | duplication | 2055–2071 | Test-Helfer `assembled_collection` dupliziert die Produktions-Assemblierung — bereits gedriftet | 80 | neu
118 | duplication | 1319 | CDragon-Basis-URL ist im Modul fünfmal wörtlich geschrieben | 65 | korrigiert
119 | quality | 40 | Kleinigkeiten in `get_collection_asset` — redundantes `use` und doppelte CDN-Prüfung | 90 | korrigiert
120 | quality | 1546–1549 | Zwei Ownership-Regeln für Inventare, die bei widersprüchlichen Feldern verschieden entscheiden | 50 | bestätigt
121 | quality | 1771–1830 | get_collection_asset: toter Code, doppelter Import; Redirect-Prüfung erst nach dem Folgen | 70 | korrigiert
122 | quality | 1771–1784 | get_collection_asset mit ungenutztem Parameter, veraltetem Kommentar und doppeltem Import | 80 | bestätigt
123 | quality | 40 | `let _ = &backend;` und doppeltes `use base64::Engine;` in get_collection_asset | 90 | bestätigt
124 | quality | 2317–2568 | Parser-Tests für `profile_parser` liegen in `game_watcher.rs` | 90 | korrigiert
125 | quality | 2055–2077 | Test der Sammelantwort prüft eine Kopie statt get_collection | 75 | bestätigt
126 | quality | 111 | Sichtbarkeit breiter als nötig für nur in-file genutzte Items | 70 | korrigiert
127 | quality | 561–566 | Timeline-Cache-Fehler werden ohne Begründung verschluckt | 25 | korrigiert
128 | test-obsolete | 2317–2335 | `profile_parser`-Tests liegen in `game_watcher.rs` — Umzug, keine Löschung | 80 | korrigiert
129 | unused-export | 295 | Überweite `pub`-Sichtbarkeit — 9 Items nur crate-intern genutzt | 90 | korrigiert
130 | unused-export | 400 | b: Command-Wrapper `get_*`/`search_*` und `run` sind ebenfalls nur crate-intern referenziert | 90 | korrigiert
131 | unused-export | 112 | Sechs nur datei-intern genutzte Helfer sind `pub(crate)` statt privat | 90 | neu
132 | unused-export | 112 | `pub(crate)`-Items werden nur dateiintern benutzt (Sammel-Finding Sichtbarkeit) | 90 | korrigiert
133 | unused-export | 295 | `pub`-Sichtbarkeit der `fetch_*`-Funktionen, `WatcherLcu` und `run` ohne Aufrufer außerhalb der Crate | 90 | korrigiert
