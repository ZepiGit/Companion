# Ticket B-be-01

## Owned paths
- `crates/companion-backend/src/augment_capture.rs`
- `crates/companion-backend/src/augment_catalog.rs`
- `crates/companion-backend/src/augment_overlay.rs`
- `crates/companion-backend/src/augment_picks.rs`
- `crates/companion-backend/src/augment_provider.rs`
- `crates/companion-backend/src/augment_selection.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (180 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/augment_capture.rs` (28)

1 | architecture | 110–147 | Spiel-Fenster-Lookup und Client-Geometrie parallel zu `companion-win` (Neubau einer Abhängigkeit nötig) | 50 | korrigiert
2 | architecture | 581–583 | `max_dimension` unnötig `pub`; `CaptureResult` mit ungenutztem Generic `E` | 75 | korrigiert
3 | backend | 274–282 | `Capture::start` ermittelt die Geometrie ein zweites Mal — alle Aufrufer besitzen sie bereits | 90 | korrigiert
4 | backend | 274–282 | Zwei Einstiegspunkte mit unterschiedlicher Gerätenutzung; Geometrie in `start` eager berechnet | 55 | korrigiert
5 | backend | 418–434 | `copy_region` liest die Textur-Beschreibung je Frame neu, obwohl `self.size` bereits validiert vorliegt | 55 | korrigiert
6 | dead-code | 581–589 | Toter OCR-Wrapper `Ocr::lines` und über-öffentliches `Ocr::max_dimension` | 97 | bestätigt
7 | dead-code | 585–588 | `Ocr::lines` ist ohne Aufrufer | 95 | bestätigt
8 | dead-code | 585–588 | Ocr::lines ohne Aufrufer; Ocr::max_dimension nur intern öffentlich | 80 | bestätigt
9 | dead-code | 585–588 | `Ocr::lines` ist ein ungenutzter Wrapper | 85 | bestätigt
10 | dead-code | 585–588 | `Ocr::lines` ist ungenutzt | 95 | bestätigt
11 | docs | 6–7 | Modul-Doku nennt falsche Aufrufer der Capture-Schicht | 90 | bestätigt
12 | duplication | 97–110 | Fenster-/Capture-Einstieg an mehreren Stellen wiederholt | 45 | korrigiert
13 | duplication | 703–777 | Gleiches Test-Gerüst viermal kopiert | 80 | korrigiert
14 | duplication | 274–291 | Capture::start baut pro Aufruf ein eigenes D3D-Gerät und fragt geometry() nur für die Fehlermeldung ab (Migrationsrest zu start_with) | 35 | korrigiert
15 | quality | 711–720 | Testaufrufe von `take_newest` mit identischen Closures wiederholt | 50 | bestätigt
16 | quality | 68–72 | `take_newest` ist für Mehrbuffer-Pools verallgemeinert, produktiv existiert nur `POOL_BUFFERS = 1` | 65 | korrigiert
17 | quality | 127 | `find_game` alloziert pro Aufruf im Poll-Pfad — 64-KB-Stackpuffer plus String-Kopien für den Pfadvergleich | 65 | korrigiert
18 | quality | 503–551 | Frame-Pool-Logik ist allgemeiner als die Produktion | 30 | korrigiert
19 | quality | 274–299 | Parameter `borderless` ist in allen Aufrufen `true` | 85 | korrigiert
20 | quality | 581–583 | OCR-Grenze wird pro Aufruf abgefragt; Fehler wird zu 0 | 55 | korrigiert
21 | quality | 274–299 | Parameter `borderless: bool` ist an allen Aufrufern `true` | 88 | korrigiert
22 | quality | 345 | Best-effort-WGC-Aufrufe ohne Diagnose (`let _ =`), Erfolgsmeldung trotzdem gesetzt | 35 | korrigiert
23 | test-redundancy | 712–761 | Test-Boilerplate in `frame_pool_tests` mehrfach wiederholt (jscpd-Treffer 711–720 ↔ 730–739) | 65 | korrigiert
24 | test-redundancy | 710–724 | jscpd-Klonpaar im `take_newest`-Testaufbau in `augment_capture.rs` | 75 | korrigiert
25 | unused-export | 581–588 | Tote `pub`-Oberfläche in `augment_capture` (`Ocr::lines`, `Ocr::max_dimension`, `CaptureResult`) | 85 | korrigiert
26 | unused-export | 581–588 | Tote OCR-Wrapper `Ocr::lines` (und unnötig `pub` bei `max_dimension`) | 90 | bestätigt
27 | unused-export | 66 | Sammel-Finding — nur dateiintern genutzte `pub`-Items und tote OCR-Hilfs-API | 85 | korrigiert
28 | unused-export | 581 | Sichtbarkeit zu weit bei zwei Items ohne externen Aufrufer | 90 | bestätigt

### `crates/companion-backend/src/augment_catalog.rs` (20)

29 | dead-code | 174–175 | `entries(locale)` wird in der Produktion nur mit `None` aufgerufen | 65 | korrigiert
30 | docs | 83–84 | Veralteter Kommentar zu den geteilten Fetches | 85 | bestätigt
31 | duplication | 99–113 | Gecappte Body-Lese-Schleife in fünf Modulen dupliziert | 75 | korrigiert
32 | duplication | 100–113 | Der begrenzte 4-MB-Download-Pfad (Content-Length + Chunk-Schleife + JSON) ist vierfach implementiert | 55 | neu
33 | duplication | 69–124 | Zwei parallele Cache-/Single-Flight-Pfade in augment_catalog.rs, CDragon-Pfad ohne Größenschutz | 60 | korrigiert
34 | duplication | 69–124 | Doppelte Fetch-/Cache-Logik in `augment_catalog` — globaler Download-Lock serialisiert alle Modi/Patches/Locales | 70 | korrigiert
35 | duplication | 20–26 | Patch-`major.minor`-Validierung/-Extraktion an mehreren Stellen mit divergierender Strenge | 70 | korrigiert
36 | duplication | 69–124, 174–215 | Zwei Download-/Cache-Pfade mit identischem HTTP- und Parse-Code | 70 | korrigiert
37 | duplication | 85–88 | Zwei In-Flight-Sperrmuster in einer Datei; das bessere steht schon zweimal im Crate | 80 | korrigiert
38 | duplication | 69–123 | Cache-/Download-Gerüst in `entries()` und `mode_entries()` doppelt — und divergiert | 65 | korrigiert
39 | duplication | 20–26 | Patch-Major.Minor-Parser in fünf Varianten über Core und Backend | 50 | korrigiert
40 | duplication | 69–124 | Zwei parallele Download-/Cache-Pfade in augment_catalog, globale Sperre und unbegrenztes `.json()` in `entries` | 70 | korrigiert
41 | duplication | 92–114 | Begrenzter Body-Download mehrfach kopiert, in `entries()` im selben File unbegrenzt | 80 | korrigiert
42 | duplication | 93–113 | Begrenzter Chunk-Download ist ein Muster mit 5 Varianten im Backend | 60 | korrigiert
43 | duplication | 10–14 | Zwei Katalogtypen mit gleicher Form und dreifach geprüfter id/Name-Bedingung | 50 | korrigiert
44 | duplication | 10–16 | Drei Katalog-Repräsentationen und eine doppelte Filterung | 45 | korrigiert
45 | duplication | 20–26 | `valid_patch` dupliziert die Major.Minor-Validierung aus `patch_series` | 85 | korrigiert
46 | quality | 172–175 | `entries(locale)` hat nur einen Aufrufer und der übergibt immer `None` | 75 | korrigiert
47 | quality | 197–208 | entries() ohne Größen- und URL-Prüfung wie mode_entries | 55 | bestätigt
48 | unused-export | 11–16 | Überbreite `pub`-Sichtbarkeit in beiden Modulen — externe Konsumenten existieren nicht | 90 | korrigiert

### `crates/companion-backend/src/augment_overlay.rs` (38)

49 | dead-code | 138–150 | Ungenutzter Parameter `_variant` in `TierIndex::from_envelopes` (nur Tests) | 95 | bestätigt
50 | dead-code | 785–788 | `tier_supported` ist auf dem Prod-Pfad konstant `true` — Queue↔Mode-Abbildung in `begin` dupliziert und durch `from_queue`-Gate bereits erzwungen | 65 | neu
51 | dead-code | 123 | Tier-Refresh-Flag `tier_supported` ist immer `true` | 90 | bestätigt
52 | dead-code | 139–153 | Toter Parameter `_variant` in `TierIndex::from_envelopes` (nur Testcode) | 95 | korrigiert
53 | duplication | 154–208, 271–289 | Schema-3-Envelope-Validierung und Frischeprüfung doppelt zu `augment_selection.rs` | 78 | korrigiert
54 | duplication | 651–670 | Champion-Auflösung im Overlay parallel zu `live_client::champion_id` mit abweichenden Regeln | 50 | bestätigt
55 | duplication | 359–390, 950–978, 1512–1521, 1247–1251,… | „Nur bei Änderung loggen“-Muster siebenmal von Hand implementiert | 80 | korrigiert
56 | duplication | 536–539 | Unix-Zeit inline statt vorhandenem `recommendations::now_secs()` | 90 | korrigiert
57 | duplication | 160–164, 710–714, 931–935, 2842–2846, 2… | Mode-Name `arena`/`mayhem` fünfmal von Hand gebildet statt `Mode`-Methode | 95 | korrigiert
58 | duplication | 160–164 | Modus-Namensabbildung `"arena"`/`"mayhem"` fünfmal in derselben Datei dupliziert | 85 | bestätigt
59 | duplication | 536–539 | Zeitbasis `SystemTime::now().duration_since(UNIX_EPOCH)` direkt sechsmal inline statt Crate-Helfer | 80 | korrigiert
60 | duplication | 359–389 | Log-einmal-bei-Änderung-Logik mehrfach von Hand umgesetzt | 30 | korrigiert
61 | duplication | 536–539, 2540–2543, 2591–2594, 2761–276… | `unix_seconds`-Snippet sechsmal kopiert (Prod + Tests) | 88 | bestätigt
62 | duplication | 271–294 | Rating-Freshness (Stale-Berechnung) doppelt in `TierIndex::rating` und `SelectionState::apply_rating` | 80 | korrigiert
63 | duplication | 2540–2543 | `SystemTime::now()`-Unix-Sekunden-Ausdruck fünfmal in den Tests dupliziert | 70 | korrigiert
64 | duplication | 651–669 | Champion-Lookup nach Name/Slug doppelt zu `live_client::champion_id` | 65 | korrigiert
65 | duplication | 161–164 | Mode-zu-String-Abbildung an fünf Stellen wiederholt | 85 | bestätigt
66 | duplication | 856–902 | Patch-Validierung in mehreren Varianten über mehrere Crates verteilt | 35 | korrigiert
67 | duplication | 160–164 | Mode→Provider-Slug-Abbildung dreimal im selben File statt einer Methode auf `Mode` | 90 | korrigiert
68 | duplication | 998–1011 | Frame-Watchdog dreifach implementiert (Overlay, Jungle, Relic) | 80 | korrigiert
69 | duplication | 160–164 | Dreimal (Produktivcode) duplizierter Mode-Name-String („arena"/„mayhem") | 85 | korrigiert
70 | duplication | 785–788, 123, 817 | `tier_supported` nach erfolgreichem `begin_session` stets wahr; Queue-Listen mehrfach kopiert | 90 | korrigiert
71 | duplication | 1071–1082 | Fenster-/Geometrie-Gleichheit in drei Observer-Schleifen wiederholt | 50 | korrigiert
72 | duplication | 123 | `Active::tier_supported` ist im Produktpfad immer `true` — redundantes Feld aus doppelter Queue-Tabelle | 85 | bestätigt
73 | duplication | 647 | Publish-Sequenz `publish_sync(EVENT, snapshot)` sechsmal ausgeschrieben | 55 | neu
74 | duplication | 1468–1497 | Signaturvergleich `changed`/`stable`/`rerolled` in `read_cards` dreimal ausgerollt | 85 | korrigiert
75 | duplication | 406–412 | Freigabe-Prädikat „Overlays an, Opt-in an, nicht abgebrochen“ dreimal ausgeschrieben | 50 | korrigiert
76 | duplication | 646–648, 798, 839–841, 992–994, 1287–12… | `publish_sync(EVENT, snapshot)` sechsmal von Hand wiederholt | 70 | korrigiert
77 | duplication | 785–788 | Queue-Menge für Arena und Mayhem an vier Stellen festgeschrieben | 75 | bestätigt
78 | duplication | 644–649 | Stop-und-Publish-Sequenz zweimal ausgeschrieben | 65 | bestätigt
79 | duplication | 984–986 | Reiner Weiterleiter `get_augment_selection_snapshot`, Snapshot-Serialisierung an mehreren Stellen | 45 | korrigiert
80 | duplication | 647 | Snapshot-Publish-Muster sechsmal wiederholt statt eines Helfers | 70 | korrigiert
81 | quality | 139–150 | Testhelfer `from_envelopes` ignoriert `_variant`, mehrere Tests übergeben aber eine Variante | 75 | bestätigt
82 | quality | 2056–2076 | Testname verspricht „hide on the first tick“, prüft aber nur den Pure-Helfer `slots_complete` | 55 | korrigiert
83 | test-redundancy | 2130–2151 | Testfall mit falschem Namen wiederholt das Verhalten eines anderen Tests | 60 | bestätigt
84 | test-redundancy | 2079–2112 | Zwei Tests prüfen denselben Reset-Pfad der Kartenverlust-Logik | 45 | korrigiert
85 | test-redundancy | 1291–1295 | Funktion `slots_complete` ist ein Einzeiler, ihr Test prüft nur diesen Einzeiler | 35 | korrigiert
86 | unused-export | 452 | Sieben `pub`-Methoden/-Funktionen ohne externen Konsumenten (Modul-/Struktur-Sichtbarkeit durch `pub`-Felder erzwungen) | 75 | korrigiert

### `crates/companion-backend/src/augment_picks.rs` (9)

87 | backend | 46 | camelCase-Fallback für `playerAugment{n}`-Schlüssel ohne isolierten Test | 30 | korrigiert
88 | duplication | 82–96, 120–133 | `PlayerPicks`-Konstruktion in `picks_from_eog` zweimal kopiert (jscpd-Paar) | 95 | bestätigt
89 | duplication | 82–95 | PlayerPicks-Konstruktion in beiden EOG-Zweigen doppelt | 92 | korrigiert
90 | duplication | 82–96, 120–133 | `PlayerPicks`-Konstruktion in Arena- und Mayhem-Zweig identisch dupliziert | 90 | bestätigt
91 | duplication | 82–96 | Doppelter PlayerPicks-Aufbau in `picks_from_eog` (Arena- und Mayhem-Zweig) | 90 | bestätigt
92 | duplication | 82–96 | PlayerPicks-Konstruktion im Arena- und Mayhem-Zweig dupliziert | 92 | bestätigt
93 | duplication | 82–96 | jscpd-Dublette `PlayerPicks`-Konstruktion in beiden EOG-Layouts zusammenführen | 90 | bestätigt
94 | unused-export | 7 | Überweite `pub`-Sichtbarkeiten in beiden Dateien — auf `pub(crate)` bzw. dateiprivat abstufen | 85 | korrigiert
95 | unused-export | 7 | Sichtbarkeit breiter als die tatsächliche (rein interne/testinterne) Nutzung — Sammel-Finding | 88 | korrigiert

### `crates/companion-backend/src/augment_provider.rs` (40)

96 | dead-code | 29 | modeVariant wird über vier Ebenen durchgereicht und nirgends gelesen | 70 | korrigiert
97 | dead-code | 29 | Ungenutzter `mode_variant`-Parameter wird durch mehrere Signaturen gereicht | 80 | korrigiert
98 | dead-code | 25–43 | Ungenutzter Parameter `_variant` in `Context::new`, dazu Platzhalter-Konstruktion für General-Kontexte | 65 | korrigiert
99 | dead-code | 31 | Durchgereichte `mode_variant`-Argumente werden im Provider verworfen — interne Schnittstelle ehrlich machen (IPC-Form unverändert) | 75 | korrigiert
100 | dead-code | 27–42 | `Context::new` validiert einen Slug, der nie verwendet wird — Parameter entfernen | 85 | korrigiert
101 | dead-code | 96 | Schema-2-Fallbacks der Cache-Frischeprüfung sind produktiv unerreichbar — auf Schema 3 festnageln | 75 | korrigiert
102 | duplication | 501–514 | Begrenztes Body-Lesen (Content-Length + Chunk-Schleife) an vier Stellen kopiert | 90 | korrigiert
103 | duplication | 337–345 | Tier-Buchstabe und Tier-Rang mehrfach implementiert (Label 1→S…5→D dreimal, Rang „S=>0“ viermal) | 70 | korrigiert
104 | duplication | 261–321 | Kalenderarithmetik vierfach implementiert (`generated_at`, `fetch::days_from_civil`, `game_watcher::unix_year`, Core-`civil_from_days`) | 70 | korrigiert
105 | duplication | 261–321 | Zwei Implementierungen der UTC-Datum-zu-Epoche-Umrechnung | 70 | korrigiert
106 | duplication | 261–321 | Kalender-zu-Epoch-Kern dreimal implementiert (`generated_at`, `http_date_seconds`, `days_from_civil`) | 85 | korrigiert
107 | duplication | 261–319 | Dritte handgeschriebene Zivil-Datum→Unix-Umrechnung (`generated_at`) neben `fetch::days_from_civil` und `transport::http_date_seconds` | 80 | korrigiert
108 | duplication | 498–517 | Begrenztes Body-Lesen (4-MB-Kappung) an drei Stellen mit Literal/Konstante wiederholt | 85 | bestätigt
109 | duplication | 46–70 | Provider-URL-Bau dupliziert `augment_selection::source_url` bytegenau | 85 | neu
110 | duplication | 46–66 | Blitz-Query-URL-Bau zweimal implementiert (`Context::url` ↔ `selection::source_url`) | 75 | neu
111 | duplication | 545–553 | Wrapper `fetch_champion_augment_tiers` entfernt werden kann; Cache-Skelettfolge doppelt | 75 | korrigiert
112 | duplication | 46–70 | Blitz-Champion-/Modus-URL mehrfach gebaut (`Context::url`, `augment_selection::source_url`, Core-Validatoren, blitz.rs) | 85 | korrigiert
113 | duplication | 46–65 | URL-Bau für die Blitz-Query-Objects an zwei Stellen wortgleich (dritte Stelle in blitz.rs) | 85 | bestätigt
114 | duplication | 330–345 | Numerische Blitz-Tier-Codes werden dreimal auf S/A/B/C/D abgebildet | 75 | bestätigt
115 | duplication | 92–96, 518–522, 721–725 | Unix-Sekunden-Basis dreimal inline statt vorhandener `now_secs()`-Helper | 95 | bestätigt
116 | duplication | 576–584 | Reiner Durchreich-Wrapper `fetch_champion_augment_tiers` | 85 | korrigiert
117 | duplication | 330–346, 399–406 | `tier()` + `tier_id()` berechnen dieselbe ID zweimal (Zip über zwei Aufrufe) | 90 | bestätigt
118 | duplication | 92–95 | Inline-Epochensekunden statt vorhandenem Crate-Helfer | 92 | korrigiert
119 | duplication | 29, 561–583 | Tote `_variant`-Durchreichung durch drei Signaturen – Parameter wird nirgends gelesen (Wire-Feld bleibt!) | 85 | korrigiert
120 | duplication | 31–35 | Modus-Normalisierung (`mayhem\|aram-mayhem`, `arena`) zweifach | 80 | bestätigt
121 | duplication | 545–547, 591–593 | Sentinel-Konstruktion für modusweite Kontexte wiederholt | 80 | bestätigt
122 | duplication | 93–96, 518–521 | Epoch-Sekunden zweimal produktiv inline statt vorhandenem `recommendations::now_secs` | 90 | korrigiert
123 | duplication | 31–35 | Modus-Alias-Normalisierung vierfach (`"mayhem" \| "aram-mayhem"`) | 75 | korrigiert
124 | duplication | 422–425 | Tier-Label und Tier-ID werden doppelt aus demselben Wert geparst | 70 | korrigiert
125 | duplication | 92–95 | Inline-`SystemTime`-Berechnung statt vorhandenem `recommendations::now_secs` | 90 | bestätigt
126 | quality | 170–183 | Kleinere Redundanzen in Diagnose-Clone und Context-Konstruktion | 50 | korrigiert
127 | quality | 73–78 | FetchDiagnostic wird feldweise kopiert, obwohl das Original vorliegt | 90 | korrigiert
128 | quality | 337–345 | Tier-Label und Tier-ID werden pro Zeile doppelt aus demselben Wert abgeleitet | 80 | neu
129 | quality | 546–547 | Platzhalter-`champion_id` (und -Slug) bei Context-Konstruktion wird überschrieben | 65 | korrigiert
130 | quality | 251–257 | `fingerprint` heißt `html`, wird aber mit JSON-Serialisierung gefüttert — Benennung ehrlich machen | 85 | korrigiert
131 | quality | 15 | 48-h-Grenze `172800` als Literal in Backend-Konsumenten und beiden Core-Validatoren | 50 | korrigiert
132 | test-redundancy | 786–790, 886–1034 | Test-Aufbau (Fixture + `generated_at` + `normalize_sample`) in augment_overlay-Tests dreimal inline statt einmal geholfen | 75 | bestätigt
133 | test-redundancy | 866–883 | Test `explicit_unknown_tiers_remain_rows_and_duplicate_numeric_ids_stay_unrated` weitgehend redundant | 80 | korrigiert
134 | test-redundancy | 866–883 | Ungültige-Tier-Tests in zwei Testfunktionen überschneiden sich weitgehend | 65 | korrigiert
135 | test-redundancy | 528–538 | Overlay-Test baut den Produkt-Katalog-Join aus `fetch()` nach | 85 | bestätigt

### `crates/companion-backend/src/augment_selection.rs` (45)

136 | architecture | 552–595 | Rating-Validierung dreimal im Backend/Core parallel implementiert, mit Abweichungen | 55 | korrigiert
137 | architecture | 382–389 | `pub fn watchdog` wird nur intern genutzt, der bool-Rückgabewert nur in Tests gelesen | 55 | bestätigt
138 | dead-code | 233–255 | `Evidence::Hidden`, `Evidence::Resolved` und `Evidence::Unknown` (inkl. `Observation::game_minimized`) werden produktiv nie erzeugt – nur `Visible`/`Obscured` erreichen den State | 80 | korrigiert
139 | dead-code | 232–255 | Evidence-Varianten Hidden, Resolved und Unknown werden in der Produktion nie erzeugt | 70 | bestätigt
140 | dead-code | 43–49 | `Choice`-Persistenzfelder `raw_source_key`, `rarity`, `current_level`, `offered_level` und `ActionKind::New/Upgrade/Replace` sind produktiv Konstanten, tragen aber volle Enum-/Ver… | 75 | bestätigt
141 | dead-code | 596–613 | Legacy-Kontextzweig in `apply_rating` (`context_allowed` ohne `base_population`) ist produktiv unerreichbar – nur synthetische Test-Ratings durchlaufen ihn | 70 | neu
142 | dead-code | 108–113 | RatingStatus::Loading und RatingStatus::Unavailable werden nirgends erzeugt | 65 | bestätigt
143 | dead-code | 7 | `Deserialize`-Derives auf internen Typen ohne Rust-Deserialisierungs-Konsumenten | 35 | neu
144 | duplication | 552–693 | Blitz-Gültigkeitsregeln viermal geprüft — typisiert im Backend, zweimal als JSON-Port in Core, einmal als Backend-JSON-Gate | 55 | korrigiert
145 | duplication | 635–638 | `UNIX_EPOCH`-Zeitstempel-Idiom in rund 25 Stellen wiederholt, auch in dieser Datei | 50 | korrigiert
146 | duplication | 157–168 | Major.Minor-Patch-Extraktion mehrfach nachgebaut, teils mit divergierender Strenge | 80 | korrigiert
147 | duplication | 170–180 | Blitz-Source-URL wird an fünf Produktstellen gebaut | 85 | korrigiert
148 | duplication | 560–592, 636–654 | Rating-Freshness- und Envelope-Validierung dreifach paraphrasiert, Konstanten hartverdrahtet | 75 | bestätigt
149 | duplication | 62–79 | Zweiter `Rect`-Typ mit denselben Feldern plus Feld-für-Feld-Kopien an der Naht | 80 | korrigiert
150 | duplication | 157–168 | Patch-Normalisierung auf major.minor in zehn Varianten, teils mit abweichender Validierung | 60 | korrigiert
151 | duplication | 634–651 | Doppelte Frische-Prüfung desselben Ratings in `TierIndex::rating` und `SelectionState::apply_rating` – mit unterschiedlichen Zeitfeldern | 70 | korrigiert
152 | duplication | 170–182 | `source_url` dupliziert die Provider-URL aus `augment_provider::Context::url` (und eine dritte Kopie in companion-core) | 85 | korrigiert
153 | duplication | 63 | Zwei baugleiche Integer-`Rect`-Typen (`augment_vision::Rect` vs. `augment_selection::Rect`) | 80 | korrigiert
154 | duplication | 170–181 | Augment-Source-URL mehrfach gebaut, Gleichheit über mehrere Builder erzwungen | 80 | bestätigt
155 | duplication | 63–78 | Dritter `Rect`-Typ `{x,y,width,height}` neben `augment_vision::Rect` und `BoundRect` | 65 | korrigiert
156 | duplication | 15–22, 323–328, 594, 605 | Queue→Modus-Tabelle viermal im selben Umfeld handgeschrieben | 90 | bestätigt
157 | duplication | 170–181 | Source-URL-Builder vierfach kopiert (Lauf 1 fand drei Kopien) | 75 | korrigiert
158 | duplication | 15–22 | Queue→Modus-Zuordnung der Augment-Modi fünfmal als Literal-Muster | 90 | bestätigt
159 | duplication | 634–652 | Freshness-Prädikat für Ratings mehrfach implementiert (inkl. zwei Core-Kopien, von Lauf 1 übersehen) | 75 | korrigiert
160 | duplication | 157–168 | Patch-Major.Minor-Normalisierung in acht Varianten | 55 | korrigiert
161 | duplication | 17–19 | Queue-ID-Mengen je Modus an fünf Stellen wiederholt (inkl. Crates-Grenze) | 75 | korrigiert
162 | duplication | 16–19 | Queue-Whitelist für Arena und Mayhem ist an vier Stellen dupliziert (plus Schwester-Stelle in companion-core) | 80 | korrigiert
163 | duplication | 62–68 | Die Rect-Struktur ist in zwei Modulen identisch definiert (dritte, ähnliche Struktur mit anderem Zweck) | 30 | korrigiert
164 | duplication | 368–380, 462–478 | „Karte verstecken“-Logik zweimal inline (obscure vs. Hidden-Arm) | 75 | bestätigt
165 | duplication | 157–168 | `patch_series` und `valid_patch` implementieren dieselbe Major.Minor-Prüfung mit leicht unterschiedlicher Strenge | 80 | bestätigt
166 | duplication | 63–78 | Rechteck-Typ dreifach mit identischer Form, aber unterschiedlichen Derives/Sichtbarkeiten | 40 | korrigiert
167 | duplication | 17–19 | Queue-ID-zu-Modus-Tabelle mehrfach dupliziert | 85 | korrigiert
168 | duplication | 5 | Evidence-TTL 1200 ms dreimal definiert — zweimal sogar in derselben Crate | 95 | bestätigt
169 | duplication | 567 | Tier-Set und Scale-String hart kodiert statt einer Konstanten (von Lauf 1 übersehen) | 60 | neu
170 | duplication | 5 | EVIDENCE_TTL_MS (1200) mehrfach definiert, dazu abweichende Grenz-Semantik im Overlay | 70 | korrigiert
171 | duplication | 5 | Konstante EVIDENCE_TTL_MS zweimal definiert, dazu eine pub-Konstante ohne externen Nutzer | 80 | bestätigt
172 | duplication | 194–195 | Obergrenze 16384 für Capture-Dimensionen dreifach | 65 | bestätigt
173 | duplication | 334–346 | Reset-Block in begin_session und finish_session dupliziert — Einsparung kleiner als berichtet | 85 | korrigiert
174 | duplication | 5 | TTL-Konstante ist im Backend doppelt definiert (weitere prozessfremde Definitionen sind Wire-Verträge) | 50 | korrigiert
175 | quality | 498 | `SelectionState::snapshot`, `rating_ticket` und `clear_rating` sind `&mut self`, obwohl sie nur lesen (Watchdog-Destruktion ausgenommen) | 60 | bestätigt
176 | quality | 1040–1049 | Testname passt nicht zum Inhalt — Hidden-Abdeckung präzisiert | 90 | korrigiert
177 | test-obsolete | 1040–1049 | Testname behauptet einen Hidden-Fall, der Test prüft nur ungültige Geometrie | 75 | bestätigt
178 | test-redundancy | 1260–1265 | Test-Überschneidung bei nicht-endlichen pick_rate-Werten (nur INFINITY-Schritte redundant) | 40 | korrigiert
179 | unused-export | 382–389 | `SelectionState::watchdog` ist ohne Produktnutzer öffentlich | 95 | bestätigt
180 | unused-export | 5, 382 | `pub`-Fläche ohne Produktions-Aufrufer: `watchdog`, `EVIDENCE_TTL_MS` | 90 | korrigiert
