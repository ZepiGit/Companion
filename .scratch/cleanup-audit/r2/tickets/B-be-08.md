# Ticket B-be-08

## Owned paths
- `crates/companion-backend/src/mayhem.rs`
- `crates/companion-backend/src/mobalytics_direct.rs`
- `crates/companion-backend/src/native_overlay_bridge.rs`
- `crates/companion-backend/src/overlay_window.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-08.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-08.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (183 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/mayhem.rs` (34)

1 | architecture | 95–192 | Persist-/Flush-Skelett parallel zu `RecCache` — nur mit Redesign vereinigbar | 45 | korrigiert
2 | architecture | 19 | Arena-Pool wird geladen, gecacht und ausgeliefert, aber nur auf Leerheit und Fehlerstatus gelesen | 45 | korrigiert
3 | duplication | 432–447 | Begrenztes HTTP-Body-Lesen an fünf Chunk-Stellen (plus einer `bytes()`-Variante) dupliziert statt eines geteilten Helfers in `http.rs` | 80 | korrigiert
4 | duplication | 418–447 | Bounded-Body-Download-Schleife an fünf Stellen dupliziert | 65 | korrigiert
5 | duplication | 418–464 | Begrenztes Chunk-Laden ist fünffach implementiert, ein Blitz-Fetch ganz ohne Limit | 70 | korrigiert
6 | duplication | 466–485 | tier_rank viermal identisch; Sortiervergleich ein fünftes Mal; Wrapper-Sortierung ungetestet | 90 | bestätigt
7 | duplication | 418–464 | Begrenzter Body-Read mit Redirect-URL-Guard mehrfach implementiert | 75 | korrigiert
8 | duplication | 476–485 | `tier_rank` existiert viermal mit identischer Logik | 95 | korrigiert
9 | duplication | 163–192 | Persistenz-/Flush-Mechanik von MayhemTiers und RecCache sind Parallelimplementierungen | 35 | neu
10 | duplication | 40–92 | `PoolStatus`/`RefreshReport` bauen JSON hand, das `companion-ipc` bereits typisiert hat | 85 | korrigiert
11 | duplication | 418–463 | Begrenzte Fetch-Logik (URL-/Größen-Guard) dupliziert aus `augment_provider::fetch` | 80 | korrigiert
12 | duplication | 476–484 | `tier_rank` vierfach implementiert (S=0 … D=4, sonst 9) | 90 | bestätigt
13 | duplication | 476–485 | Vierfache Tier-Rank-Abbildung (`S..D` → `0..4`, unbekannt → `9`) | 95 | korrigiert
14 | duplication | 476–484 | Vier identische Tier-Rank-Funktionen (S→0 … D→4, sonst 9) | 95 | korrigiert
15 | duplication | 674–682, 663–672 | Test-Helfer `wait_until` und `gated_write`/`stalled_write` sind paarweise identisch | 85 | korrigiert
16 | duplication | 674–682 | `wait_until` und `FetchedPool`-Fixture doppelt im Testcode, plus gated-write-Muster | 85 | korrigiert
17 | duplication | 674–682 | Test-Helfer wait_until und FetchedPool-Literal dupliziert | 80 | korrigiert
18 | duplication | 659–682 | Test-Helfer `wait_until` und gated Writer wortgleich zu cache.rs; FetchedPool-Literale mehrfach im File | 85 | korrigiert
19 | duplication | 466–485 | `tier_rank` vierfach kopiert, Sortier-Vergleicher (Tier, dann Name) doppelt | 90 | korrigiert
20 | duplication | 217–236 | `aram`/`arena` an vier Stellen von Hand parallel statt als Pool-Liste | 70 | korrigiert
21 | duplication | 432–447 | Gedeckeltes Body-Lesen in sechs Dateien kopiert, Limits und Fehlertexte verschieden | 75 | korrigiert
22 | duplication | 329–377 | PoolStatus-Literale viermal ausgeschrieben statt Konstruktoren | 85 | neu
23 | duplication | 674–683 | Testhelfer `wait_until` wortgleich in mayhem.rs und cache.rs | 95 | bestätigt
24 | duplication | 40–57 | MayhemPoolStatus wird im Backend parallel mit handgebautem JSON erzeugt | 60 | korrigiert
25 | duplication | 466–474 | Dünner Sort-Wrapper `parse_svelte_cards` dupliziert die Sortierung aus blitz.rs | 75 | korrigiert
26 | duplication | 611–613 | Wiederholte `FetchedPool`-Literale in den mayhem-Tests | 80 | bestätigt
27 | duplication | 659–672 | Testhelfer `gated_write`/`stalled_write` (blockierter Schreib-Hook) doppelt | 65 | neu
28 | duplication | 411–414 | http()-Client-Helper doppelt (mayhem 20 s vs. transport 12 s) | 45 | korrigiert
29 | duplication | 112–114 | Mayhem-Cache schreibt nicht atomar — die beiden atomaren Schreiber stehen daneben | 80 | korrigiert
30 | duplication | 112–114 | Nicht-atomares `write_file` statt des vorhandenen `write_atomic` (tmp + rename) | 90 | bestätigt
31 | duplication | 112–114 | Eigenes nicht-atomares Schreiben für den Mayhem-Cache statt `write_atomic` der RecCache; paralleles Single-Writer-Muster | 75 | korrigiert
32 | quality | 23–32 | Beobachtung (außerhalb des Cleanup-Rahmens) – Legacy-`updated`-Feld ist IPC-Naht, nicht tot | 98 | bestätigt
33 | test-redundancy | 659–683 | Identische Test-Helfer `wait_until` und gated write in `mayhem.rs` und `recommendations/cache.rs` | 90 | korrigiert
34 | test-redundancy | 609–614 | Wiederholte `FetchedPool`-Literale in den `mayhem.rs`-Tests (zweites jscpd-Paar, intra-Datei) | 85 | neu

### `crates/companion-backend/src/mobalytics_direct.rs` (77)

35 | backend | 431 | BEOBACHTUNG (außerhalb Cleanup-Rahmen): Arena-Tier-Felder `firstPlaceRate`/`avgPlacement` (und `banRate`) haben keinen benannten Leser | 85 | korrigiert
36 | backend | 745–747 | Stiller Default „MID“ im SR-Build-Pfad ist nie erreichbar | 85 | bestätigt
37 | dead-code | 384–417 | `augmentOptions`-Verarbeitung ist unerreichbar (nie angefragt, kein downstream-Leser) | 90 | korrigiert
38 | dead-code | 384–415 | ARENA-`augments`-Extraktion wird geschrieben, aber von keinem Leser verbraucht | 65 | korrigiert
39 | dead-code | 388–414 | ARENA-Augment-Verarbeitung in `normalize_build` ist produktiv unerreichbar, weil `BUILD_FIELDS` das Feld nie abfragt | 90 | neu
40 | dead-code | 786 | Nicht erreichbare Zweige in `tier_list` (CHERRY, MAYHEM, other) und Build-CHERRY-Alias | 75 | korrigiert
41 | dead-code | 236–242 | Metadaten-Felder `providerTier`, `populationUnit`, `access` ohne Leser; `population` als Zahl nie gelesen | 60 | korrigiert
42 | dead-code | 515 | Platzhalter `"updated": ""` in Tier-Ausgaben ohne Leser | 55 | korrigiert
43 | dead-code | 552–553 | Arena-Tier-Felder `firstPlaceRate`/`avgPlacement` ohne Leser — bleiben im ausgelieferten JSON stehen | 30 | neu
44 | dead-code | 617–618 | Ungelesene Felder in der GraphQL-Build-Query | 80 | bestätigt
45 | docs | 647–652 | Doc-Kommentar hängt am falschen Item | 95 | bestätigt
46 | docs | 647–652 | Doc-Kommentar zum SR-Tier-Query steht über `ARENA_TIER_QUERY` | 95 | bestätigt
47 | docs | 130 | Doc-Kommentare verweisen auf entfernte Provider (Parsebot, dpm) | 85 | korrigiert
48 | docs | 130–131 | Veraltete Doc-Kommentare verweisen auf den entfernten Parse.bot-/dpm-Normalizer | 90 | korrigiert
49 | docs | 129–131 | Veraltete Doc-Kommentare auf entfernte Provider und falsch platzierte Doc-Zeile | 90 | korrigiert
50 | duplication | 119–151 | Skill-Helfer (`skill_letter`, `skill_priority`) doppelt – mit divergierender Backfill-Regel | 85 | korrigiert
51 | duplication | 129–149 | Skill-Priorität (fünfter Punkt) zusätzlich in blitz inline implementiert, mit anderem Backfill | 65 | neu
52 | duplication | 502–512 | Interne Wiederholung – Champion-ID-Plausibilitätscheck und Best-Role-Suche je zweimal | 85 | korrigiert
53 | duplication | 155–164 | Tier-Rang (S..D) in vier Dateien identisch implementiert | 90 | korrigiert
54 | duplication | 502–508 | Interne Dopplung in `mobalytics_direct.rs`: „bekannte Champion-IDs"-Integritätscheck und „beste Rolle nach Spielezahl" zweimal implementiert | 92 | bestätigt
55 | duplication | 119–130 | `skill_letter` und `tier_rank` sind provider-lokal nachgebaut statt die gemeinsamen Helfer zu nutzen | 95 | korrigiert
56 | duplication | 129–152 | Skill-Prioritätsregel (fünfter Punkt) doppelt implementiert, Backfill-Reihenfolge und Eingabedomäne abweichend | 40 | korrigiert
57 | duplication | 119–130 | Kleine Helfer `skill_letter` und `tier_rank` lokal dupliziert statt der geteilten Varianten | 85 | korrigiert
58 | duplication | 465–494 | Auswahl der Primärrolle wird zweimal implementiert, mit abweichender Behandlung unbekannter Rollen | 72 | bestätigt
59 | duplication | 155–165 | `tier_rank` dupliziert `normalized_tier_rank` bytegleich (plus zwei `&str`-Kopien außerhalb des Scopes) | 95 | korrigiert
60 | duplication | 132–152 | `skill_priority` (Fifth-Point-Regel) ist gegen Blitz dupliziert, mit abweichendem Backfill | 75 | neu
61 | duplication | 154–164 | `tier_rank` (S..D → 0..4) ist vierfach kopiert | 92 | korrigiert
62 | duplication | 155–164 | `tier_rank` vierfach implementiert – Mobalytics kann `normalized_tier_rank` direkt wiederverwenden | 95 | bestätigt
63 | duplication | 246–261 | Rune-Page-Objekt wird in fünf Adaptern separat gebaut (Formen je Adapter verschieden) | 40 | korrigiert
64 | duplication | 421–436 | Tier-Eintrag zweimal aufgebaut, plus redundante championId-Zuweisung | 50 | korrigiert
65 | duplication | 117–127 | `skill_letter` ist zweimal definiert mit unterschiedlicher Fallback-Semantik | 60 | bestätigt
66 | duplication | 179–188 | `ids_of` ist eine um `>0`-Filter verkürzte Kopie von `ids_vec` | 85 | bestätigt
67 | duplication | 179–187 | `ids_of` ist eine zweite, inkompatible Kopie der zentralen ID-Listen-Logik | 80 | neu
68 | duplication | 119–127 | `skill_letter` in Mobalytics dupliziert die geteilte Funktion, mit anderer Semantik für Unbekanntes | 85 | bestätigt
69 | duplication | 603–615 | Most-played-Rolle innerhalb der Datei zweimal berechnet; Unbekannt-Rollen-Verhalten abweichend | 55 | korrigiert
70 | duplication | 168–175 | `gql_slug` ist eine Kopie von `trends_slug` – Slug-Validierung zweimal (von Lauf 1 übersehen) | 85 | neu
71 | duplication | 501–507 | Bekannte-Champion-Prüfung zweimal identisch in derselben Datei | 85 | bestätigt
72 | duplication | 168–176 | Champion-Slug-Validierung dupliziert (`gql_slug` vs. `trends_slug`) | 55 | neu
73 | duplication | 119–128 | `skill_letter` dupliziert die zentrale Abbildung aus normalize.rs mit anderer Unknown-Semantik | 70 | neu
74 | duplication | 500–508 | Champion-ID-Plausibilitätsprüfung ist zweimal identisch (jscpd-Paar) | 95 | bestätigt
75 | duplication | 65–68 | `BOOTS_IDS` existiert in zwei abweichenden Listen | 50 | korrigiert
76 | duplication | 502–508 | Champion-Map-Integritätsprüfung wortgleich zweifach in SR- und Arena-Tier-Normalisierung | 90 | bestätigt
77 | duplication | 478 | Interne Duplikation — Known-Champions-Check zweimal + redundante `championId`-Überschreibungen | 90 | korrigiert
78 | duplication | 502–508 | Identische „bekannte Champion-IDs“-Prüfung zweimal ausgeschrieben | 90 | korrigiert
79 | duplication | 677–681 | Doppelte Region-Auflösung in `build` und `tier_list` | 75 | korrigiert
80 | duplication | 677–681 | Region-Auflösung `moba_region(...) -> "GLOBAL"` ist in `build` und `tier_list` zweimal geschrieben | 90 | neu
81 | duplication | 177–187 | Drei Varianten der ID-Listen-Extraktion (`ids_of`, `ids_vec`, lolalytics `ids`) | 75 | korrigiert
82 | duplication | 603–615 | Best-of-Rollen-Schleife doppelt — aber mit unterschiedlicher Semantik | 60 | korrigiert
83 | duplication | 65–68 | Zwei divergierende `BOOTS_IDS`-Listen für dieselbe Data-Dragon-Bootswelt | 85 | korrigiert
84 | duplication | 65–68 | Boots-Allowlist zweifach und divergent gepflegt (21 vs. 9 IDs, Blitz-Liste ist strikte Teilmenge) | 85 | korrigiert
85 | duplication | 72–74 | Regions-Allowlist `REGIONS` dupliziert `OPGG_REGIONS` fast vollständig (von Lauf 1 übersehen) | 70 | neu
86 | duplication | 465–483 | Gleiche „meistgespielte Rolle“-Auswahl zweimal implementiert | 65 | korrigiert
87 | duplication | 60–68 | Boots-Allowlist zweimal hartkodiert (9er-Teilmenge vs. 20er-Liste); ItemDb-Tag-Ableitung braucht Plumbing | 35 | korrigiert
88 | duplication | 499–509 | Gleiche Champion-ID-Integritätsprüfung in `normalize_sr_tier` und `normalize_arena_tier` | 85 | korrigiert
89 | duplication | 422–436 | Überflüssige `championId`-Zuweisung und doppelter Push-Block in `normalize_sr_tier` | 95 | korrigiert
90 | quality | 677–680 | Kleinkram-Muster in der Datei (region_actual doppelt, redundante Prüfung, Sichtbarkeit, fehlender Arena-Test) | 60 | korrigiert
91 | quality | 677–681 | Region-Fallback zweimal ausgeschrieben und `moba_region` doppelt aufgerufen | 90 | bestätigt
92 | quality | 677–681 | Region-Auflösung in `build` und `tier_list` doppelt, `moba_region` je Funktion zweimal aufgerufen | 90 | bestätigt
93 | quality | 677–681 | Region wird in `build()` zweimal aufgelöst (inkl. unnötiger `String`-Allokation), in `tier_list()` ebenfalls doppelt | 90 | korrigiert
94 | quality | 478 | Redundante `championId`-Zuweisungen und unerreichbare Null-Prüfung | 95 | bestätigt
95 | quality | 743–746 | `build()` baut das Champion-Objekt per `json!` mit Klonen neu, statt es direkt zu übergeben | 85 | bestätigt
96 | quality | 463 | Redundante Schleifen-Arbeit in `normalize_sr_tier` (`wanted`-Neuberechnung, überschriebenes `championId`) | 95 | bestätigt
97 | quality | 338 | Redundante Zuweisungen und Prüfungen | 90 | korrigiert
98 | quality | 333–335 | Undokumentierter Basic-Boots-Strip (1001/2422) mit willkürlicher Scan-Bedingung in der Boot-Sammlung | 60 | bestätigt
99 | quality | 464 | Stiller Fallback auf Primärrolle bei gesetzter, aber unbekannter Rolle in `normalize_sr_tier` | 45 | korrigiert
100 | quality | 617–618 | GQL-Felder `skillMaxOrder`, `perks.style/subStyle` werden angefragt, aber nie gelesen | 90 | korrigiert
101 | quality | 617–618 | `BUILD_FIELDS` fordert ungenutzte GQL-Felder `skillMaxOrder`, `style`, `subStyle` an | 80 | neu
102 | quality | 267–419 | `normalize_build` ist mit ~150 Zeilen die längste Funktion der Datei und mischt fünf Aufgaben | 70 | bestätigt
103 | quality | 388–414 | Arena-Tier-Normalisierung, Augment-Zweig, `sort_and_rank` und weitere reine Helfer haben null/ungenügende Testabdeckung | 90 | korrigiert
104 | quality | 617–618 | Abgefragte, aber nie gelesene GQL-Felder (`skillMaxOrder`, `perks.style/subStyle`) in `BUILD_FIELDS` | 80 | neu
105 | quality | 523 | `normalize_arena_tier` ist `pub(crate)`, obwohl nur das eigene Modul es nutzt, und ist ungetestet | 90 | bestätigt
106 | quality | 617–618 | `skillMaxOrder`, `perks.style` und `perks.subStyle` werden per GQL geladen, aber nie ausgewertet (neu) | 60 | neu
107 | unused-export | 523 | `normalize_arena_tier` ist unnötig `pub(crate)` (nur interner Aufrufer) | 95 | bestätigt
108 | unused-export | 523 | `normalize_arena_tier` ist `pub(crate)`, wird aber nur in derselben Datei genutzt | 90 | bestätigt
109 | unused-export | 523 | `normalize_arena_tier` ist `pub(crate)`, wird aber nur dateiintern aufgerufen | 98 | korrigiert
110 | unused-export | 523 | `normalize_arena_tier` ist `pub(crate)`, wird aber nur dateilokal aufgerufen | 90 | bestätigt
111 | unused-export | 523 | `normalize_arena_tier` ist `pub(crate)`, wird aber nur in der eigenen Datei verwendet | 95 | bestätigt

### `crates/companion-backend/src/native_overlay_bridge.rs` (33)

112 | architecture | 1–450 | Native-DX11-Pipe-Server läuft im Produkt, hat aber keinen In-Produkt-Konsumenten mehr | 80 | korrigiert
113 | architecture | 1–450 | Pipe-Bridge bedient nur das eingefrorene C++-DX11-Harness | 45 | bestätigt
114 | architecture | 1–450 | Native-Bridge-Pipe ohne ausgelieferten Konsumenten | 35 | bestätigt
115 | architecture | 382–400 | Zweiter Named-Pipe-Transport mit eigener Accept-Schleife (NativeOverlay) neben der Overlay-Pipe | 20 | korrigiert
116 | dead-code | 259 | `window_label`-Parameter von `publish_native_overlay_minimap` ist produktiv konstant | 90 | bestätigt
117 | dead-code | 206–211 | Parameter `connected` in game_client_matches ist in der Produktion immer true | 75 | bestätigt
118 | dead-code | 206, 373, 377, 423 | `game_client_matches` — Parameter `connected` ist produktiv immer `true` | 95 | korrigiert
119 | duplication | 29–118 | Zwei `MinimapFrame`-Typen mit JSON-Übersetzung dazwischen | 45 | korrigiert
120 | duplication | 277–281 | `unix_ms()` fünfach im Backend implementiert, mit vier verschiedenen Overflow-Semantiken | 85 | korrigiert
121 | duplication | 36–58 | `BoundRect` ist ein weiterer, inkompatibler Rect-Typ für dasselbe `gameClientRectPx` — nächster Zwilling ist `augment_selection::Rect` | 70 | korrigiert
122 | duplication | 37–58 | `BoundRect` ist ein dritter Rect-Typ neben `augment_selection::Rect` und `GameClientRectPx` (plus `augment_vision::Rect`) | 60 | korrigiert
123 | duplication | 22 | Evidenz-TTL 1200 ms als unabhängige Konstanten in drei Rust-Stellen und im C++-Renderer nachgebaut | 80 | korrigiert
124 | duplication | 277–281 | `unix_ms()` dreimal identisch in der Backend-Crate | 85 | bestätigt
125 | duplication | 277–281 | `unix_ms()`-Helfer und inline Zeitlesungen in companion-backend mehrfach | 75 | korrigiert
126 | duplication | 277–281 | `unix_ms()`-Zwilling in Bridge und Jungle-Tracker (plus weitere Inline-Kopien im Backend) | 90 | korrigiert
127 | duplication | 284–294 | `create_server` in der Bridge baut dieselbe Pipe-Konfiguration wie `companion-ipc::pipe` von Hand nach | 75 | bestätigt
128 | duplication | 284–293 | Lokales `create_server` der Bridge dupliziert `companion-ipc::pipe::create_server` | 85 | korrigiert
129 | duplication | 284–295 | Pipe-Server-Builder doppelt in native_overlay_bridge und companion-ipc | 60 | bestätigt
130 | duplication | 284–294 | Pipe-Serveroptionen doppelt zu companion-ipc | 45 | bestätigt
131 | duplication | 277–281 | Dupliziertes unix_ms-Helferpaar (native_overlay_bridge ↔ jungle_tracker) | 55 | korrigiert
132 | duplication | 277–281 | `unix_ms()`-Helfer mehrfach im Backend — aber nur ein Paar ist wortgleich | 70 | korrigiert
133 | duplication | 25 | 1200-ms-Evidenz-TTL als Konstante in sechs Rust-Stellen | 75 | korrigiert
134 | duplication | 36–42 | Rechteck-Datenform in vier Typen — Validierung bleibt je Modul | 25 | korrigiert
135 | duplication | 19–25 | Evidenz-TTL 1200 ms ist ein Wire-Vertrag an vier Stellen — inklusive C++ | 60 | korrigiert
136 | duplication | 109 | Marker-Obergrenze 32 ist in Backend und Core dupliziert | 40 | bestätigt
137 | duplication | 270 | Direkter `overlay_control.lock_recover()` statt vorhandenem `AppState::overlay_snapshot()` — nur eine Stelle gefahrlos ersetzbar | 90 | korrigiert
138 | duplication | 109 | Literal `32` statt der Core-Konstante `MARKER_CAP` | 85 | bestätigt
139 | quality | 206–211 | Parameter `connected` in `game_client_matches` ist produktiv immer `true` | 80 | bestätigt
140 | quality | 259–266 | Parameter `window_label` hat genau einen Aufrufer mit festem Wert | 50 | bestätigt
141 | quality | 259–266 | Parameter `window_label` ist fest und seine Prüfung trivial | 40 | bestätigt
142 | quality | 206–210 | Parameter `connected` in game_client_matches ist in Produktion immer true | 65 | korrigiert
143 | unused-export | 29, 98, 140, 259, 382 | Nur intern genutzte `pub`-Items in `native_overlay_bridge` verengen — `NativeOverlayBridge` selbst muss `pub` bleiben | 80 | korrigiert
144 | unused-export | 29 | `pub`-Sichtbarkeit ohne externen Nutzer (EvidenceBinding, MinimapFrame) | 65 | korrigiert

### `crates/companion-backend/src/overlay_window.rs` (39)

145 | architecture | 216–242 | Sichtbarkeitsentscheidung ist an zwei Stellen kodiert, dazu abweichende Drittlogik im Foreground-Hook | 65 | korrigiert
146 | architecture | 56–58 | Dünne Ein-Aufrufer-Wrapper, immer-`true`-Parameter und immer-„overlay"-Label | 90 | korrigiert
147 | architecture | 17–360 | Schichteinversion – `companion-win` hängt von `companion-backend::overlay_window` ab | 75 | korrigiert
148 | docs | 1–10 | Modul-Doku nennt falschen Ladebildschirm-Aufrufer von target_monitor_bounds | 80 | korrigiert
149 | docs | 1, 244, 247 | Veraltete Moduldoku zu `target_monitor_bounds` und unnötiges `pub(crate)` | 95 | korrigiert
150 | duplication | 216–243 | Sichtbarkeits-/Fehlt-Entscheidung an drei Stellen parallel nachgerechnet | 65 | bestätigt
151 | duplication | 227–242 | Overlay-Sichtbarkeits-Gate mehrfach kodiert (`state.rs`, `visibility_reason`, `companion-win`, `shell_commands`) | 70 | korrigiert
152 | duplication | 188–214 | Zwei Log-Deduplizierer mit gleicher Form | 55 | bestätigt
153 | duplication | 291–328 | `show_overlay`/`hide_overlay` duplizieren die Sichtbarkeitsentscheidung | 95 | bestätigt
154 | duplication | 291–298, 317–324 | Duplizierter Prolog in show_overlay und hide_overlay (jscpd-Klonpaar aus den Inputs) | 40 | neu
155 | duplication | 25–28 | `keeps_game_foreground()` wird von zwei `matches!`-Stellen in `companion-win` umgangen | 90 | bestätigt
156 | duplication | 188–214 | `log_foreground`/`log_decision` duplizieren das Dedup-Log-Muster | 70 | korrigiert
157 | duplication | 291–300 | Gleicher Sichtbarkeits-Prolog in show_overlay und hide_overlay | 80 | bestätigt
158 | duplication | 188–215 | „Log nur bei Änderung“-Muster zweimal handgeschrieben (`LAST_DECISION`/`LAST_FOREGROUND`) | 60 | korrigiert
159 | duplication | 227–241 | Reason-Kette `visibility_reason` spiegelt das Gate von `AppState` als zweite Implementierung | 60 | korrigiert
160 | duplication | 188–214 | Zwei handgeschriebene „nur bei Änderung protokollieren"-Mechaniken | 60 | korrigiert
161 | duplication | 218–219 | Bedingung „Overlay-Prozess fehlt" steht zweimal (Backend und companion-win) | 75 | korrigiert
162 | duplication | 216–225 | „Overlay-Prozess fehlt“-Prädikat zweimal handgeschrieben (`log_visibility` vs. Foreground-Hook) | 80 | neu
163 | duplication | 291–298, 317–324 | jscpd-Klon in `show_overlay`/`hide_overlay` — gemeinsames Sichtbarkeits-Präfix auslagern | 85 | korrigiert
164 | duplication | 217–225 | „Kein Overlay-Prozess“-Prädikat doppelt (Backend-Log vs. Vordergrund-Hook in `companion-win`) | 85 | korrigiert
165 | duplication | 251–257 | Monitor-`RectPx` → Bounds-Tupel wird zweimal ungeprüft gecastet, statt eine Methode am Typ zu haben | 60 | korrigiert
166 | duplication | 216–224 | Prädikat „Overlay-Prozess fehlt" doppelt in Backend und companion-win | 75 | korrigiert
167 | duplication | 291–298 | show_overlay und hide_overlay haben dieselbe Entscheidungs-Präambel | 80 | korrigiert
168 | quality | 188–214 | Log-nur-bei-Änderung zweimal mit eigenem Mutex-Muster | 55 | korrigiert
169 | quality | 160–166 | `publish_fullscreen_hint` bestimmt die Änderung über umgekehrte `try_emit`/`reset`-Sequenz | 55 | korrigiert
170 | quality | 160–165 | OnceLatch wird als Lesezugriff per try_emit und reset missbraucht | 45 | korrigiert
171 | test-redundancy | 446–490 | Tests, die nur triviale Wrapper bzw. dieselbe Matrix doppelt absichern | 60 | korrigiert
172 | test-redundancy | 366–380, 447–464, 560–589, 432–446, 477… | Überlappende Tests in `diagnostic_tests` zusammenführen, ohne Abdeckung zu verlieren | 55 | korrigiert
173 | test-redundancy | 474–489 | Routing-Test ist Teilmenge der Owner-Matrix | 75 | bestätigt
174 | test-redundancy | 475–490 | Test foreground_routing ist im Matrixtest bereits enthalten | 75 | korrigiert
175 | test-redundancy | 450–465 | Test late_attach_reshows überschneidet sich mit champ_select_and_loading_evidence | 40 | bestätigt
176 | test-redundancy | 449–464 | Late-Attach-Test wiederholt Assertions des Nachbartests | 65 | bestätigt
177 | test-redundancy | 450–464 | Test `late_attach_reshows_without_loading_screen_start_evidence` fast vollständig in späterem Test enthalten | 55 | bestätigt
178 | test-redundancy | 475–489 | Test `foreground_routing_keeps_only_game_and_its_available_overlay` wiederholt die Eingaben der Owner-Matrix | 60 | bestätigt
179 | test-redundancy | 433–447 | Zwei Tests zur Config-Session-Sperre überschneiden sich teilweise | 35 | bestätigt
180 | unused-export | 3–5, 62–74, 78–97, 247–261 | Über-exponierte `pub`-Sichtbarkeiten und veraltete Modul-Doku zu `target_monitor_bounds` | 90 | bestätigt
181 | unused-export | 62, 291, 317, 335, 352 | Nur intern genutzte `pub`-Items in `overlay_window` auf `pub(crate)`/privat verengen | 92 | bestätigt
182 | unused-export | 62, 247 | Drei Items nur in der eigenen Datei genutzt, Sichtbarkeit verengen | 85 | bestätigt
183 | unused-export | 62 | `exclusive_fullscreen_signal` ist `pub`, wird aber nur modul-intern gebraucht | 80 | neu
