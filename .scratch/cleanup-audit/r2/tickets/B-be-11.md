# Ticket B-be-11

## Owned paths
- `crates/companion-backend/src/recommendations/resolver.rs`
- `crates/companion-backend/src/recommendations/synergies.rs`
- `crates/companion-backend/src/recommendations/tier_list.rs`
- `crates/companion-backend/src/recommendations/transport.rs`
- `crates/companion-backend/src/recommendations/trends.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-11.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-11.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (157 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/recommendations/resolver.rs` (42)

1 | architecture | 104–110 | Lesepfad für den Legacy-Cache-Schlüssel "auto:v3:ddg" ohne produktiven Schreiber | 55 | korrigiert
2 | architecture | 57–62 | Bool-Parameter `is_tier` durchzieht vier Funktionen und steuert Verzweigungen | 55 | bestätigt
3 | dead-code | 104–113 | Legacy-Lesepfad "auto:v3:ddg" in current_patch ohne Produktionsschreiber | 65 | korrigiert
4 | dead-code | 104–110 | Legacy-Lesezugriff auf Cache-Key `auto:v3:ddg` ohne Produktivschreiber | 65 | bestätigt
5 | duplication | 486–684 | Test-Fixtures in resolver.rs wiederholen neun große `json!`-Kandidaten-Literale mit Minimalvariation | 75 | korrigiert
6 | duplication | 482–914 | Test-Fixtures in resolver.rs bauen denselben Kandidaten-Kontext ~10× von Hand | 75 | korrigiert
7 | duplication | 482–913 | Resolver-Tests bauen denselben Candidate-Kontext-JSON-Block wiederholt von Hand | 70 | korrigiert
8 | duplication | 38–40 | Patch-Major.Minor-Parsing in mehreren Crates neu implementiert | 50 | korrigiert
9 | duplication | 272–278, 332–338 | „Stale markieren"-Idiom wird in resolver/synergies (und Nachbarmodulen) mehrfach von Hand gebaut | 80 | korrigiert
10 | duplication | 489–495 | Test-Fixture-Block in resolver-Tests dreifach kopiert | 55 | bestätigt
11 | duplication | 272–278 | Stale-Fallback-Muster mehrfach kopiert | 78 | korrigiert
12 | duplication | 489–495 | Test-Fixture-Block dreimal in resolver.rs-Tests | 70 | korrigiert
13 | duplication | 533–550 | ARENA-Test-Fixtures in zwei `choose_candidate`-Tests fast identisch | 65 | neu
14 | duplication | 272–278 | Stale-Fallback-Logik mehrfach kopiert, in build_candidate sogar zweimal | 80 | korrigiert
15 | duplication | 221–236 | `source_lock`-Implementierung ist 1:1 in `season_archive.rs` dupliziert (jscpd-Paar) | 95 | bestätigt
16 | duplication | 221–238 | `source_lock` (resolver) und `fetch_lock` (season_archive) sind dieselbe Weak-Map-Implementierung | 85 | neu
17 | duplication | 220–236 | Keyed-Lock-Mechanik zweimal identisch implementiert | 90 | bestätigt
18 | duplication | 221–236 | Weak-Lock-Registry (`source_lock`) ist 1:1 dupliziert in `season_archive::fetch_lock` | 90 | korrigiert
19 | duplication | 34–51 | `donor_compatible` dupliziert `same_population` bis auf ein Feld | 80 | bestätigt
20 | duplication | 221–236 | `source_lock` ist identisch zu `fetch_lock` in season_archive.rs | 90 | bestätigt
21 | duplication | 220–235 | Single-Flight-Lock `source_lock`/`fetch_lock` ist wortgleich doppelt implementiert | 95 | bestätigt
22 | duplication | 431–437, 270, 449–455 | Rec-Cache-Schlüssel (`syn-data`, `syn`, `:failure`) werden an mehreren Stellen von Hand formatiert | 90 | korrigiert
23 | duplication | 34–50 | `donor_compatible` (Alt-Modi-Zweig) ist `same_population` ohne Tier-Feld | 65 | neu
24 | duplication | 272–276, 332–338 | Identisches „stale markieren + Kompatibilität prüfen" an zwei Rückgabepfaden in `build_candidate` | 85 | korrigiert
25 | duplication | 485–508 | Testfixtures in resolver.rs mehrfach wörtlich kopiert | 85 | bestätigt
26 | duplication | 36–54 | `donor_compatible` dupliziert `same_population` bis auf die Tier-Ausnahme | 70 | neu
27 | duplication | 431–438 | `syn-data`- und `syn:`-Cache-Keys werden von Hand an mehreren Stellen formatiert (Schreiber/Leser müssen byte-gleich übereinstimmen) | 90 | korrigiert
28 | duplication | 272–276 | Stale-Fallback-Markierung mehrfach dupliziert (innerhalb resolver.rs, synergies.rs, shard-weit) | 90 | korrigiert
29 | duplication | 270–271 | Failure-Cache-Key und 60-s-TTL sind doppelt definiert; Quellenliste teilweise dupliziert | 60 | korrigiert
30 | duplication | 81–84 | `patch_not_older` und `patchStatus` berechnen dieselbe Patch-Relation zweimal | 70 | korrigiert
31 | duplication | 189–191 | Exakt-Feldliste `["region", "tier", "queue"]` dreimal in resolver.rs | 80 | korrigiert
32 | duplication | 81–84 | Patch-Vergleich gegen den aktuellen Patch an zwei Stellen mit abweichender Logik | 30 | korrigiert
33 | duplication | 270 | Failure-Cache-Schlüssel `"{key}:failure"` an fünf Stellen handgebaut | 75 | neu
34 | duplication | 189–191 | Kontextvergleich über region/tier/queue in drei Formen | 35 | bestätigt
35 | quality | 225–236 | `source_lock` scannt bei jedem Aufruf die gesamte Lock-Map (`retain` über alle Einträge) und ist identisch in `season_archive.rs` dupliziert | 70 | korrigiert
36 | quality | 107 | Failure-Cache-Key, 60-s-Cooldown und DDG-Schlüssel als Literale verstreut | 70 | korrigiert
37 | quality | 107, 214, 271, 456 | Magische Literale für Cache-/Recheck-Konstanten an mehreren Stellen (`60`, `300`, `"auto:v3:ddg"`, `":failure"`) | 90 | korrigiert
38 | quality | 54–56 | Redundantes #[allow(clippy::type_complexity)] nach Einführung des Typ-Alias | 65 | neu
39 | quality | 343–472 | `fetch_recommendations` mischt Provider-Orchestrierung, Deeplol-Synergie-Publishing und Diagnostik – und ist offline komplett ohne Testabdeckung | 80 | bestätigt
40 | quality | 57–62, 127–132, 196–201 | Boolescher `is_tier`-Parameter schaltet ganze Verhaltenspfade in `candidate_score`/`choose_candidate`/`auto_cached` – und in `candidate_compatible` – um | 60 | korrigiert
41 | quality | 81–84 | Patch-Status doppelt berechnet, Donor-Auffüllung tief verschachtelt in choose_candidate | 35 | bestätigt
42 | test-redundancy | 529–584 | Gleiche ARENA-Fixtures (und SR-Fixtures) in mehreren Resolver-Tests kopiert | 40 | korrigiert

### `crates/companion-backend/src/recommendations/synergies.rs` (18)

43 | backend | 19–21 | Schlüssel-Asymmetrie zwischen fetch_synergies und dem Resolver (Deeplol-Fallback) – latent, heute kanonisch versorgt | 30 | korrigiert
44 | docs | 132–133 | Kommentar nennt entfernte ui/-Dateien als Vertragsquelle | 90 | bestätigt
45 | docs | 131–135 | Veralteter Testkommentar verweist auf nicht mehr vorhandene ui/-Dateien | 90 | korrigiert
46 | duplication | 22–55 | Single-flight-Skelett „Lock → Fresh-Check → Fetch → Put → Stale-Fallback“ an jedem Einstiegspunkt neu gebaut | 65 | korrigiert
47 | duplication | 49–55 | Stale-Markierungs-Fallback mehrfach kopiert (synergies, probuilds, trends; resolver-Varianten) | 60 | korrigiert
48 | duplication | 49–54 | Stale-Markierung (`cache_get_stale` + `"stale" = true` setzen) sechsmal handkopiert | 85 | korrigiert
49 | duplication | 22–27 | Stale-Fallback- und Single-Flight-Muster kopiert, mit einer Abweichung | 50 | korrigiert
50 | duplication | 36 | Cache-Key `syn-data` dreimal formatiert, `auto:v3:ddg`-Literal dupliziert, `:failure`-Suffix fünfmal hartkodiert | 90 | korrigiert
51 | duplication | 21 | Synergie-/Matchup-Cache-Schlüssel an sechs Stellen in zwei Dateien gebaut | 75 | korrigiert
52 | duplication | 21 | Synergie- und syn-data-Cache-Keys an mehreren Stellen von Hand gebaut | 75 | bestätigt
53 | duplication | 21 | `syn:`-Key zweimal formatiert (`fetch_synergies` ↔ `matchups_cached`) | 90 | neu
54 | duplication | 19–20 | `fetch_synergies` kanonisiert den Tier nicht – Cache-Key passt nicht zum Deeplol-Fallback | 85 | korrigiert
55 | duplication | 19 | Emerald-Tier-Default zweimal handgeschrieben statt `trends_tier` – mit abweichender Validierung | 35 | neu
56 | duplication | 19 | `fetch_synergies` normalisiert den Tier nicht über `trends_tier` wie alle Schwester-Einstiege | 80 | neu
57 | quality | 21 | Schlüsselformate syn:/syn-data:/matchups: an sechs Stellen von Hand gebaut | 45 | korrigiert
58 | quality | 19 | `fetch_synergies` kanonisiert den Tier nicht über `trends_tier` – abweichendes Default und abweichende Cache-Keys gegenüber allen Schwesterpfaden | 55 | neu
59 | quality | 36–55 | Fallback-Pfade von synergies.rs ohne jede Offline-Testabdeckung | 85 | neu
60 | test-redundancy | 160–164 | Envelope-Existenz-Assertions im synergies.rs-Vertrags-Test sind durch opgg.rs-Tests abgedeckt – aber nur vier von fünf | 55 | korrigiert

### `crates/companion-backend/src/recommendations/tier_list.rs` (30)

61 | dead-code | 142–161 | Queue- und Rollen-Aliase ohne Produktaufrufer | 65 | korrigiert
62 | docs | 366 | Veraltete `ui/main.js`-Referenz im Vertragstest korrigieren | 95 | korrigiert
63 | docs | 366 | Test- und Doc-Kommentare verweisen auf nicht existierendes `ui/main.js` | 95 | bestätigt
64 | docs | 366 | Test-Kommentare verweisen auf nicht vorhandenes `ui/main.js` | 85 | bestätigt
65 | duplication | 220–229 | Tier-Rang-Funktion viermal identisch, Tier-Buchstabe doppelt | 90 | korrigiert
66 | duplication | 220–230 | Tier-Letter → Sort-Rang (`"S"=>0 … _=>9`) vierfach identisch kopiert | 95 | bestätigt
67 | duplication | 220–229 | Tier-Rang-Tabelle (S..D zu 0..4) viermal identisch | 90 | bestätigt
68 | duplication | 220–230 | Tier-Rang-Mapping (S=0..D=4, sonst 9) vierfach implementiert | 95 | korrigiert
69 | duplication | 220–229 | Tier-Rank-Mapping (`S→0 … D→4, _→9`) vierfach dupliziert — eine gemeinsame Funktion | 90 | bestätigt
70 | duplication | 151–161 | Rollen-Aliastabelle mehrfach mit unterschiedlicher Ausgabevokabel | 60 | korrigiert
71 | duplication | 151–161 | Rollen-Vokabular (MIDDLE→MID, BOTTOM/BOT→ADC, UTILITY→SUPPORT) in mehreren Dialekten neu erfunden statt `companion_core::context::canonical_role` | 75 | korrigiert
72 | duplication | 151–161 | Rollen-Normalisierung (MID/MIDDLE, ADC/BOT/BOTTOM, SUPPORT/UTILITY) in tier_list.rs dupliziert trends.rs (und verwandt in blitz.rs/lolalytics_direct.rs) | 85 | korrigiert
73 | duplication | 220–229 | Tier-Rank-Match (`S`→0 … `D`→4, sonst 9) vierfach im Backend dupliziert | 90 | neu
74 | duplication | 163–175 | Inverse Tier-Tabellen `tier_letter` und `normalized_tier_rank` doppelt gepflegt | 40 | neu
75 | duplication | 151–161 | tier_role wiederholt die Rollen-Aliase aus companion-core | 80 | bestätigt
76 | duplication | 142–150 | Queue-Normalisierung (SR\|RANKED/ARAM/ARENA, trim+uppercase, Whitelist) in tier_list.rs dupliziert lolalytics_direct.rs `mode()` | 70 | neu
77 | duplication | 142–149 | Queue-Abbildung SR/RANKED/ARAM/ARENA zweimal | 50 | neu
78 | duplication | 39–49 | op.gg-Tierlisten-URL (`/api/{region}/champions/{mode}` + `?tier=`) wird in tier_list.rs von Hand gebaut statt über einen gemeinsamen Helfer | 65 | korrigiert
79 | duplication | 151–161 | Rollen-Alias-Normalisierung liegt in fünf Kopien vor | 75 | korrigiert
80 | duplication | 163–175 | Tier-Buchstabe aus Zahl (1..5 zu S..D) doppelt | 60 | korrigiert
81 | quality | 37–50 | op.gg-Basis-URL und Modusnamen im Quelltext verstreut | 70 | korrigiert
82 | quality | 220, 87 | Drei überweite `pub`-Sichtbarkeiten ohne Aufrufer außerhalb des Backend-Crates | 60 | neu
83 | quality | 115 | Vollständige Champion-Map-Klonierung pro Tier-Listen-Abruf | 55 | korrigiert
84 | quality | 55–84 | Fehlergründe der Tier-Quellen gehen stumm verloren | 60 | bestätigt
85 | unused-export | 220–229 | `normalized_tier_rank` auf private Sichtbarkeit verengen | 100 | bestätigt
86 | unused-export | 87–93 | `fetch_tier_list`-Sichtbarkeit auf `pub(crate)` verengen (nur ein Prod-Aufrufer) | 95 | korrigiert
87 | unused-export | 220–230 | `normalized_tier_rank` ist `pub(crate)`, wird aber nur in der eigenen Datei benutzt | 90 | korrigiert
88 | unused-export | 220–229 | `normalized_tier_rank` ist `pub(crate)`, wird aber nur in tier_list.rs benutzt — Sichtbarkeit größer als nötig | 50 | neu
89 | unused-export | 220 | `pub`-API ohne externen Konsumenten — Sichtbarkeit einschränken | 90 | korrigiert
90 | unused-export | 220–229 | `pub(crate)` ohne Nutzung außerhalb der eigenen Datei | 90 | bestätigt

### `crates/companion-backend/src/recommendations/transport.rs` (15)

91 | architecture | 170–205 | Fehlerklassifikation per Schlüsselwort-Suche im Fehlertext | 25 | korrigiert
92 | architecture | 18–20 | Doc-Anspruch "alle Build-Adapter" stimmt nicht, Mayhem-Pfade umgehen den Transport | 55 | korrigiert
93 | backend | 34–43 | Cooldown-Antworten mit Grund `http-error` werden als `schema` klassifiziert | 90 | korrigiert
94 | duplication | 46–75 | Zwei Parser für den IMF-fixdate-HTTP-Datum im Retry-After | 80 | korrigiert
95 | duplication | 46–75 | HTTP-Date-Parser (IMF-fixdate → Unix-Sekunden) dupliziert mit `fetch.rs`; Hinnant-Civil-Algorithmen fünfach im Repo | 90 | korrigiert
96 | duplication | 45–85 | HTTP-Datum- und `Retry-After`-Parser doppelt vorhanden (`transport.rs` ≈ `fetch.rs`) | 85 | korrigiert
97 | duplication | 46–85 | IMF-fixdate-Parser in `transport.rs` mit `fetch.rs` konsolidieren | 85 | korrigiert
98 | duplication | 46–75 | IMF-fixdate-Parser (Hinnant-Datumsalgorithmus) doppelt implementiert — `transport.rs` vs. `fetch.rs` | 85 | korrigiert
99 | duplication | 46–75 | IMF-fixdate-Parser doppelt (transport.rs und fetch.rs), plus dritter Zivilkalender-Umweg in augment_provider | 70 | korrigiert
100 | duplication | 13–16 | Mehrere `OnceLock`-HTTP-Clients mit gleichem Aufbau | 40 | korrigiert
101 | quality | 21–22 | Retry-Indirektion über `RETRY_ATTEMPTS`-Array ist überdimensioniert | 70 | korrigiert
102 | quality | 21–22 | Retry-Konstrukt für genau einen Retry ist überdimensioniert | 45 | bestätigt
103 | quality | 21–22 | `RETRY_ATTEMPTS`/`RETRY_BACKOFF_MS`-Abstraktion für einen festen Wert streichen | 90 | bestätigt
104 | quality | 30–32 | Irreführender Funktionsname `ist_transient` und veralteter Doc-Kommentar | 80 | korrigiert
105 | unused-export | 13–16 | `http()`-Re-Export in `mod.rs` auf crate-intern verengen | 95 | bestätigt

### `crates/companion-backend/src/recommendations/trends.rs` (52)

106 | architecture | 54–131 | Drei verschiedene Next.js-RSC-Extraktionsstrategien im Backend – Trends-Handscan möglicherweise durch vorhandene Decoder ersetzbar (unsicher) | 35 | korrigiert
107 | architecture | 20 | Hilfsfunktionen `trends_tier` und `trends_slug` sind über Trends hinaus genutzt, liegen aber in trends.rs | 70 | bestätigt
108 | backend | 509–510 | Lock-Reihenfolge `Trends-Lock → Build-Lock` ist nur implizit dokumentiert — kein aktueller Deadlock belegbar, Haltezeit-Kürzung würde die Single-Flight-Semantik brechen | 55 | korrigiert
109 | backend | 574–576 | ARAM-Zweig ignoriert die Slug-Kandidaten, die Rift-Zweig und `opgg_aram` verwenden | 50 | korrigiert
110 | dead-code | 51–361 | Ohne-ID-OP.GG-HTML-Scrape-Pfad für die App unerreichbar, aber im Wire-Vertrag | 30 | korrigiert
111 | dead-code | 54–360 | Champion-ID-loser Rift-SSR-Pfad (HTML-Scrape) ist vom Produkt nicht erreichbar | 40 | korrigiert
112 | dead-code | 51–355 | Scraping-Familie (parse_opgg_trends u. a., Zeilen 51-355) nur über `champion_id=None` erreichbar — kein Sender tut das | 55 | neu
113 | dead-code | 11–14 | `trends_role`-Aliase (BOTTOM/BOT/UTILITY/MIDDLE) und AUTO-/ARAM-/ARENA-Arme über den Produktpfad unerreichbar | 55 | korrigiert
114 | duplication | 761 | Test-Fixtures in trends.rs dreifach geladen, Page-Scaffold und downloaded-Closure wiederholt | 80 | bestätigt
115 | duplication | 7–18 | Kanonische Rollen-Abbildung mehrfach implementiert – Core-`canonical_role` existiert bereits und wird vom Backend schon geforwardet | 85 | korrigiert
116 | duplication | 54–89 | Gleicher klammer- und stringbewusster JSON-Array-Scanner in season_archive.rs | 75 | korrigiert
117 | duplication | 7–18 | Rollen-Alias-Tabelle existiert fünfmal (`trends_role`, `tier_role`, Lolalytics-`lane`, Core-`normalize_role`/`canonical_role`, Core-`trends::normalize_role`) | 85 | korrigiert
118 | duplication | 575–585 | `checked_opgg_api_trends` + `trends_context` in beiden Ästen von `fetch_champion_trends` wortgleich wiederholt (Cache-Put **nicht** wortgleich) | 90 | korrigiert
119 | duplication | 304–323 | Rollen-Population wird per eigenem Ranked-Listen-Request gezählt, obwohl `tier_list` dieselbe Liste schon holt und zählt – mit `is_rip`-Differenz | 55 | korrigiert
120 | duplication | 325–360 | Slug-Kandidaten-Schleife (`slug_candidates` + last-Error-Muster) in `opgg_champion_trends` als vierte Kopie des Musters in opgg.rs | 45 | neu
121 | duplication | 475–484 | `trends_context` baut einen zweiten RecContext neben `source_context` – mit stillen Abweichungen in 6 Feldern | 60 | korrigiert
122 | duplication | 386–390 | Bruchteil→Prozent-Validierung in `opgg_api_trends` zweimal inline wiederholt; `average` unvalidiert; Summary-Muster dreifach | 70 | korrigiert
123 | duplication | 576–584 | Gleicher OP.GG-Kontext-Aufbau dreimal und doppelter Cache-Vorlauf in fetch_champion_trends | 85 | korrigiert
124 | duplication | 20–36 | Tier-Whitelist dreimal definiert (`trends_tier`, Core `VALID_TIERS`, Core `RANK_OPTIONS`) – mit abweichendem Fallback | 80 | bestätigt
125 | duplication | 97–159 | Handgerolltes JSON-Schlüssel-Scannen zweimal in einer Datei (`data_arrays` und `json_number`) | 75 | bestätigt
126 | duplication | 575–585 | Identischer op.gg-Abschluss zweimal inline, Test baut ihn nach | 85 | bestätigt
127 | duplication | 576–584 | Triplizierter Kontext-Aufbau für op.gg-Antworten (Produktion und Test) | 85 | korrigiert
128 | duplication | 576–585 | Duplikat „checked_opgg_api_trends + trends_context anhängen“ in beiden fetch-Zweigen | 85 | korrigiert
129 | duplication | 575–585 | Kontext-Anhang der OP.GG-API-Antwort in zwei Zweigen plus Testhelfer dupliziert | 70 | korrigiert
130 | duplication | 20–35 | Kanonische Tier-Liste + Emerald-Fallback doppelt (Backend `trends_tier` vs. Core `VALID_TIERS`); `synergies.rs:19` fällt nur auf "emerald" zurück, ohne Kanonisierung | 75 | korrigiert
131 | duplication | 97–130 | Schlüssel-Suche (`marker → colon → whitespace → Wertanfang`) zweimal implementiert (`data_arrays` und `json_number`) | 85 | korrigiert
132 | duplication | 38–49 | Slug-Validierung (`trends_slug`) parallel zu `gql_slug` (Mobalytics) und Inline-Prüfungen in augment_provider/jungle_route/jungle_tracker | 70 | korrigiert
133 | duplication | 7–18 | Lane-Alias-Mapping in drei Modulen mit gleicher Alias-Menge | 65 | korrigiert
134 | duplication | 97–130 | Key-Wert-Startsuche („data“-Schlüssel bzw. benanntes Feld) zweimal in trends.rs | 60 | neu
135 | duplication | 576–585 | Identischer „checked + context anhängen"-Block in beiden Ästen von `fetch_champion_trends` | 90 | korrigiert
136 | duplication | 432 | Zwei geteilte Ableitungsregeln stehen verstreut („Arena ist all-rank", „SR-Lane oder null") | 75 | korrigiert
137 | duplication | 558–567 | Doppelte Fetch-Vorbereitung (Slug/Tier/Region/Cache-Key/Lock/Cache-Lookup) in beiden Ästen von `fetch_champion_trends` | 75 | neu
138 | duplication | 20–36 | Kanonische Tier-Liste in Backend und Core doppelt | 55 | korrigiert
139 | duplication | 38–51 | Strikte Slug-Validierung zweimal (`trends_slug`, `gql_slug`) mit driftender Längengrenze; Lolalytics-`slug` ist eine dritte, semantisch andere Variante | 65 | korrigiert
140 | duplication | 376–422 | Prozent-Konvertierung und -Validierung in `opgg_api_trends` ohne gemeinsamen Helfer – `average` unvalidiert | 70 | bestätigt
141 | duplication | 7–18 | Rollen-Alias-Tabelle in trends.rs, obwohl core `canonical_role` existiert | 70 | korrigiert
142 | duplication | 38–49 | Champion-Slug-Validierung in mehreren Dateien, mit unterschiedlichen Grenzen | 45 | korrigiert
143 | duplication | 386–410 | Prozent-Filter in `opgg_api_trends` zweimal wortgleich (Netto-Gewinn klein) | 35 | korrigiert
144 | duplication | 388–389 | Identische Prozent-Umrechnung zweimal in opgg_api_trends | 75 | korrigiert
145 | duplication | 432 | ARENA→„all“-Tier-Regel dreimal implementiert, Kontext-Objekte nur überlappend | 30 | korrigiert
146 | duplication | 574–585 | ARAM-Trendpfad umgeht die Slug-Kandidatenschleife der übrigen op.gg-Mode-Abrufe | 35 | korrigiert
147 | quality | 561–566 | Zwei Zweige in `fetch_champion_trends` mit gleicher Cache-/Lock-Schleife, MAYHEM ohne Nutzen durch Lock und Cache | 70 | korrigiert
148 | quality | 332–358 | Kandidatenschleife für Slugs steht in fünf Funktionen in gleicher Struktur | 35 | korrigiert
149 | quality | 386–389 | Rate-Filter zweimal identisch in `opgg_api_trends`, dritte Umrechnung ungeprüft | 80 | korrigiert
150 | quality | 267–282 | `parse_opgg_trends` durchläuft die Array-Liste zweimal — einmal für Patch-Kandidaten, einmal für die Game-Length-Serie | 60 | korrigiert
151 | quality | 642 | Rift-Zweig cached auch `unavailable`-Antworten und überschreibt damit eine gute Serie | 45 | korrigiert
152 | quality | 544–551 | `fetch_champion_trends`-Signatur `Result<Value, String>` — MODES-Zweig schluckt Fehler in ein Payload, SR-Zweig gibt `Err` zurück; Vereinheitlichung wäre eine sichtbare Verhaltens… | 50 | korrigiert
153 | quality | 363–374 | `sections.trends.reason` im `unavailable_trends`-Payload wird von keinem Konsumenten gelesen — aber die Form ist IPC-geschützt und typisiert | 70 | korrigiert
154 | quality | 544–644 | `fetch_champion_trends` wird von keinem Test direkt ausgeführt (Zweiglogik F3/F4/F5 unabgedeckt) | 75 | neu
155 | test-obsolete | 674–677 | Zwei einzelne Whitelist-Asserts im Fixture-Test lassen sich zu einem Vollvergleich bündeln | 80 | bestätigt
156 | test-obsolete | 739–757 | `live_champion_trends_top_and_adc_match_contract` ist `#[ignore]` und einziger Live-Vertragstest der SSR-Seite — behalten | 90 | bestätigt
157 | test-redundancy | 655–682 | Zwei Parser-Tests teilen sich fast identische Page-Fixture | 85 | bestätigt
