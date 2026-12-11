# Ticket B-be-05

## Owned paths
- `crates/companion-backend/src/jungle_estimator.rs`
- `crates/companion-backend/src/jungle_map.rs`
- `crates/companion-backend/src/jungle_objectives.rs`
- `crates/companion-backend/src/jungle_route.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-05.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-05.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (131 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/jungle_estimator.rs` (58)

1 | architecture | 72 | Stringly-typisiertes `enemy_side` wird pro Schritt neu geparst, mit stillem Fallback auf Blue | 70 | korrigiert
2 | architecture | 126–132 | `pub struct PendingSighting` nur intern genutzt | 85 | bestätigt
3 | dead-code | 217–224 | `Estimator::clear()` gibt einen Frame zurück, den niemand verwendet | 88 | bestätigt
4 | dead-code | 226–228 | Test-only pub-Accessor `posterior()` und überflüssige pub-Sichtbarkeit von `PendingSighting` | 75 | bestätigt
5 | dead-code | 70, 86 | Vermutlich tote `Serialize`-Derives auf `JunglerFacts` und Estimator-`Sighting` | 82 | korrigiert
6 | docs | 3–5 | Veralteter Quellverweis auf `ref_port.py` und „parity trace s04“ | 85 | korrigiert
7 | docs | 3–5 | Kopfdoku verweist auf eine Datei, die im Repo nicht existiert | 80 | bestätigt
8 | duplication | 86–93 | Zwei identische `Sighting`-Strukturen (Detector vs. Estimator) | 85 | bestätigt
9 | duplication | 165–214 | Zustandsinitialisierung und Reset in `new()`/`reset()` doppelt, Budget-Formel zweimal | 75 | korrigiert
10 | duplication | 86–93 | Zwei identische `Sighting`-Typen (Estimator vs. Vision) | 90 | bestätigt
11 | duplication | 86–93 | Zwei identische Sighting-Typen mit Feld-für-Feld-Kopie | 75 | korrigiert
12 | duplication | 86–92 | `Sighting` dupliziert `jungle_vision::Sighting`, Tracker kopiert feldweise | 75 | korrigiert
13 | duplication | 872–880 | Eigene `clamp` neben `f64::clamp` | 85 | korrigiert
14 | duplication | 872–880 | Handgeschriebenes `clamp` dupliziert `f64::clamp` | 94 | bestätigt
15 | duplication | 86–93 | Sighting-Struct in zwei Modulen identisch definiert, Feld-für-Feld umkopiert | 85 | korrigiert
16 | duplication | 918–937 | `normalized`, `renorm` und die Division in `finalize` duplizieren dieselbe Normalisierung | 85 | korrigiert
17 | duplication | 872–880 | Eigene `clamp()`-Funktion dupliziert `f64::clamp` | 85 | korrigiert
18 | duplication | 390–392 | Normalisierungs-Schleife viermal, `normalized` ist eine Kopie von `renorm` | 85 | korrigiert
19 | duplication | 872–880 | Handgeschriebenes `clamp` dupliziert `f64::clamp` (drei Fassungen mit unterschiedlichem NaN-Verhalten) | 85 | korrigiert
20 | duplication | 918–936, 385–392, 579–595 | Divisionsschleife der Normalisierung vierfach dupliziert (`normalized`/`renorm`/`kernel`/`finalize`) | 80 | korrigiert
21 | duplication | 385–393 | Normalisierungs-Schleifen (kernel/finalize) duplizieren `renorm`/`normalized`; Literal-Paare 840/1500 in `phase` ohne Konstanten | 60 | korrigiert
22 | duplication | 872–878 | Handgerolltes `clamp` dupliziert `f64::clamp` | 90 | bestätigt
23 | duplication | 918–926, 928–936 | Normalisierungs-Schleifen in `normalized`/`renorm` (plus zwei Inline-Kopien) teilen den „dividiere-durch-Summe"-Kern nicht | 70 | korrigiert
24 | duplication | 316–341, 343–353 | Budget- und Fountain-Ausnahme-Berechnung in `gate` und `reachable` dupliziert | 74 | neu
25 | duplication | 578–595 | `finalize()` dupliziert die Renorm-Logik von `renorm()` | 70 | neu
26 | duplication | 320 | Anker-Budget-Formel, Evidenz-Reset und Statistik-Reset mehrfach ausgeschrieben | 70 | korrigiert
27 | duplication | 316–341, 343–351 | `gate()` und `reachable()` implementieren dasselbe Budget-Prädikat zweimal | 65 | korrigiert
28 | duplication | 548–556, 558–570 | „Skaliere alles mit (1−mix), addiere mix an der Fountain"-Muster in `base_trip()` und `recall()` doppelt | 70 | neu
29 | duplication | 316–351 | Budget- und Fountain-Ausnahme-Logik in `gate()`/`reachable()` dupliziert | 85 | neu
30 | duplication | 659–688 | Identischer Seed-Abschluss in drei Methoden dupliziert | 70 | korrigiert
31 | duplication | 659–688 | Dreifach duplizierte Seed-/Dead-Abschlusssequenz | 85 | korrigiert
32 | duplication | 548–556 | Identische Fountain-Mischung in `base_trip` und `recall` | 65 | korrigiert
33 | duplication | 208–212 | Statistik-Reset als eigener Helfer fehlt (in F7 mit enthalten, hier separat gezählt) | 80 | neu
34 | duplication | 22 | Confidence-Schwelle 0.35 dreifach als Literal/Konstante ohne gemeinsame Quelle | 55 | neu
35 | duplication | 659–668 | Dreifach dupliziertes Evidenz-Reset in den Seed- und Death-Pfaden | 55 | korrigiert
36 | duplication | 896 | Literal `"alive"` statt bestehender Konstante `STATUS_ALIVE` | 72 | korrigiert
37 | duplication | 896 | Status-Literal `"alive"` dupliziert statt `STATUS_ALIVE` genutzt | 95 | bestätigt
38 | duplication | 548–556, 558–570 | Identische Fountain-Mischlogik in `base_trip` und `recall` (plus wirkungsloser Clamp) | 85 | korrigiert
39 | quality | 872–880 | Lokales `clamp` dupliziert `f64::clamp`; Phasen-Schwelle `840.0` als Magic Number | 88 | bestätigt
40 | quality | 864–870 | Kleinkram-Sammelfund (Phasen-Literale, redundante Clamp, bool-Flag, triviale Konstante) | 45 | korrigiert
41 | quality | 70 | Sammel-Finding: ungenutzte `Serialize`-Derives und überflüssige `pub`-Sichtbarkeit | 65 | korrigiert
42 | quality | 864–871 | Phasen-Grenzen als Literale statt Konstanten | 50 | bestätigt
43 | quality | 622–626, 431 | `motive()` mutiert versteckt `self.our_side` — implizite Kopplung an `emission()` | 80 | bestätigt
44 | quality | 558–575, 763, 905 | Drei ungetestete Zweige (Recall-Mischung, Sortier-Tiebreak, Objective-Fenster) | 80 | korrigiert
45 | quality | 864–871 | Magische Phasengrenzen in `phase()` statt benannter Konstanten | 70 | korrigiert
46 | quality | 622–625 | `motive()` schreibt `self.our_side` als Seiteneffekt | 50 | korrigiert
47 | unused-export | 225–227 | Test-only-`posterior()` und produktiv verworfener Rückgabewert von `clear()` inkl. `emitted`-Maschine | 95 | korrigiert
48 | unused-export | 217–224 | Rückgabewert von `Estimator::clear()` wird produktiv nie konsumiert | 75 | neu
49 | unused-export | 226–228, 127–133 | Test-only öffentlicher Getter `posterior()` und unnötig `pub` `PendingSighting` | 92 | bestätigt
50 | unused-export | 226–228 | `pub fn posterior()` wird nur von einem Test genutzt | 90 | korrigiert
51 | unused-export | 226–228 | `pub fn posterior()` wird nur von einem Test genutzt | 90 | bestätigt
52 | unused-export | 226–228, 127–133 | Sichtbarkeits-Überbreite — `pub fn posterior` nur von Tests genutzt, `pub struct PendingSighting` nur dateiintern | 90 | korrigiert
53 | unused-export | 226–228, 127–133 | pub-Oberfläche über Bedarf — nur testgenutzter Accessor und intern genutzter Typ | 90 | korrigiert
54 | unused-export | 226–228 | `posterior()` ist nur für einen Test da | 85 | bestätigt
55 | unused-export | 127–132 | `PendingSighting` ist `pub`, wird aber nur dateiintern genutzt | 98 | bestätigt
56 | unused-export | 106–124 | `HeatCell`/`ProbabilityFrame` sind breiter sichtbar als nötig (`pub` statt crate-intern) | 60 | korrigiert
57 | unused-export | 127–132 | `PendingSighting` ist pub, obwohl nur die Datei sie nutzt | 85 | bestätigt
58 | unused-export | 64 | Serialize-Derives auf `ObjectiveFact`/`JunglerFacts` ohne Serialisierungspfad | 60 | neu

### `crates/companion-backend/src/jungle_map.rs` (23)

59 | architecture | 31–72 | Zwei unabhängige Side-Enums (Blue/Red) mit eigenem Wortschatz-Mapping | 40 | bestätigt
60 | architecture | 20–87, 613–693, 824 | Nahezu die gesamte `jungle_map`-API (und die von `jungle_objectives`) ist `pub`, hat aber keinen Konsumenten außerhalb des Backend-Crates | 90 | korrigiert
61 | dead-code | 654, 772, 793 | `NodeInfo.is_lane` wird gesetzt, aber nie gelesen | 95 | korrigiert
62 | dead-code | 653–654 | `NodeInfo.is_lane` wird nie gelesen | 90 | bestätigt
63 | dead-code | 653–654 | Feld `NodeInfo.is_lane` wird nie gelesen | 95 | korrigiert
64 | dead-code | 634–636 | `pub fn index_by_name` nur von Tests genutzt | 90 | bestätigt
65 | dead-code | 653–654 | NodeInfo.is_lane ist ein totes Feld | 95 | bestätigt
66 | dead-code | 634–636 | `index_by_name` wird nur von den eigenen Tests benutzt | 95 | korrigiert
67 | dead-code | 654 | `NodeInfo.is_lane` wird nie gelesen (totes Feld) | 92 | bestätigt
68 | duplication | 87–515 | Die 61 Ortsnamen sind doppelt, in companion-backend und companion-core | 70 | korrigiert
69 | duplication | 87–515 | Kanonische 61er-Ortsnamen doppelt in Backend-Karte und Core-Speech-Tabelle | 85 | korrigiert
70 | duplication | 32–74 | Vier `Side`-Typen für dieselbe Blue/Red-Achse (Backend-Karte, Core-Route, IPC, Backend-Route) | 70 | korrigiert
71 | duplication | 659–673 | `CAMP_NAMES` listet 12 Namen ein zweites Mal, die schon in `LOCATIONS` stehen | 80 | bestätigt
72 | duplication | 659–672 | `CAMP_NAMES` dupliziert zwölf Namen, die schon in `LOCATIONS` stehen | 70 | korrigiert
73 | duplication | 659–672 | `CAMP_NAMES` dupliziert die Region-Klassifikation | 55 | korrigiert
74 | duplication | 55–72 | Zwei Side-Parser und stringly typisierte `Location.side` | 70 | bestätigt
75 | duplication | 79–87 | `Location.side` als String statt typisiertem `Side` — doppelte Kodierung in der Karte | 90 | korrigiert
76 | duplication | 66–72 | Doppelte Seitenkodierung — `Location.side: Option<&str>` + `Side::from_name` neben `Side::parse` | 80 | korrigiert
77 | duplication | 87 | Ortsnamen-Register liegt doppelt vor (backend jungle_map und core callouts) | 65 | korrigiert
78 | quality | 66–72 | Team-Seite in jungle_map.rs doppelt repräsentiert (String und Enum) | 55 | korrigiert
79 | unused-export | 634–636 | Nur von Tests genutzte bzw. nie gelesene pub-Member in `jungle_map` | 90 | bestätigt
80 | unused-export | 633–636 | index_by_name ist pub, wird aber nur in Tests genutzt | 90 | bestätigt
81 | unused-export | 633–636 | `index_by_name` ist `pub` und nur in Tests genutzt | 85 | korrigiert

### `crates/companion-backend/src/jungle_objectives.rs` (17)

82 | architecture | 28–58 | `derive_with` und `ObjectiveTimings` sind eine Konfigurationsnaht ohne zweiten Aufrufer | 60 | bestätigt
83 | dead-code | 23–58 | Tote Flexibilität in `jungle_objectives` — `derive_with`/`ObjectiveTimings` ohne zweiten Konsumenten, Status-Konstanten nur dateiintern | 85 | korrigiert
84 | duplication | 110–197 | Objective-Zustandslogik in `jungle_objectives` drei- bis vierfach kopiert | 85 | bestätigt
85 | duplication | 110–164 | `dragon()` dupliziert die Logik von `repeatable()` und `latest_kill()` | 70 | korrigiert
86 | duplication | 110–164 | Respawn-/Letzter-Kill-Logik in dragon() und repeatable() dupliziert | 70 | korrigiert
87 | duplication | 100–108, 141–148 | `dragon()` implementiert die Latest-Kill-Schleife ein zweites Mal statt `latest_kill` zu nutzen | 75 | korrigiert
88 | duplication | 60–67 | `ObjectiveFacts` ist eine vierfeldige Kopie, die nur der Tracker umkopiert | 35 | korrigiert
89 | duplication | 117–119 | Vierfach kopierte Pre-Spawn-Prüfung in `jungle_objectives` | 85 | korrigiert
90 | duplication | 47–50 | Respawn-Dauern (300 s / 360 s) in Backend und Core hartcodiert | 70 | korrigiert
91 | quality | 28–58 | `ObjectiveTimings` und `derive_with` sind öffentlich, obwohl nie mit anderen Werten aufgerufen | 65 | korrigiert
92 | quality | 22–26 | Status-Konstanten im Modul, Estimator vergleicht Literal `"alive"` | 80 | korrigiert
93 | unused-export | 23–26 | pub-Sichtbarkeit ohne externe Nutzung in jungle_objectives.rs | 60 | korrigiert
94 | unused-export | 30–41, 209–213 | `derive_with`/`ObjectiveTimings` – parametrisierte Variante ohne einen einzigen Nicht-Default-Aufrufer | 90 | korrigiert
95 | unused-export | 60–67 | `Serialize` auf `ObjectiveFacts` wird nur vom eigenen Test gebraucht | 85 | korrigiert
96 | unused-export | 22–26 | `STATUS_*`-Konstanten sind `pub`, werden aber nur dateiintern gebraucht – während der Estimator das Literal dupliziert | 90 | korrigiert
97 | unused-export | 22–26 | `pub const STATUS_*` nur in der eigenen Datei benutzt | 75 | bestätigt
98 | unused-export | 23–26 | `pub`-API ohne Produktnutzer — auf beide Module ausgeweitet | 90 | korrigiert

### `crates/companion-backend/src/jungle_route.rs` (33)

99 | architecture | 33 | Fast alle `pub`-Items nur crate-intern genutzt (Sichtbarkeit zu weit) — inkl. `Status`/`Step`/`Response`/`get_jungle_route` | 70 | korrigiert
100 | architecture | 33 | Interne pub-Items mit Sichtbarkeit nur im Modul | 60 | korrigiert
101 | architecture | 57–80 | Antwort-Schema und Prüfung in Backend und Core doppelt | 25 | korrigiert
102 | docs | 15 | Drei lebende Verweise (Code + Preview-Mock) verweisen auf Zeilenanker der Specs | 92 | korrigiert
103 | docs | 191 | Dokumentation beschreibt den Cache als prozessweit | 40 | korrigiert
104 | duplication | 592 | Test-Harness in `jungle_route.rs` neunmal kopiert (jscpd 688–696 ↔ 711–719) | 90 | bestätigt
105 | duplication | 592–596, 613–617, 630–634, 652–656, 674… | Wiederholtes Test-Fixture-Tupel in allen Cache-Tests (jscpd-Paar) | 85 | korrigiert
106 | duplication | 592–596 | Test-Setup in neun Tests als Helfer zusammenführen | 85 | korrigiert
107 | duplication | 41–56 | Backend-`JungleRouteSide` dupliziert das IPC-Enum der Naht | 70 | korrigiert
108 | duplication | 169–175 | Wall-clock-Helfer `unix_ms` in drei Backend-Dateien kopiert | 80 | korrigiert
109 | duplication | 37 | Wire-Konstanten und Champion-Key-Prüfung zwischen Backend und Core doppelt | 65 | korrigiert
110 | duplication | 42–56 | `JungleRouteSide` ist in companion-backend und companion-ipc doppelt definiert | 75 | korrigiert
111 | duplication | 169–176 | `unix_ms` (Systemzeit→Millis, saturierend) dreimal im Backend-Crate kopiert | 85 | korrigiert
112 | duplication | 42–57 | `JungleRouteSide` zweimal definiert (Backend und companion-ipc) | 80 | korrigiert
113 | duplication | 169–175 | `unix_ms`-Helfer in jungle_route, native_overlay_bridge und jungle_tracker ist dreifach vorhanden | 80 | korrigiert
114 | duplication | 42–56 | `JungleRouteSide` ist zweimal definiert (Backend- und IPC-Typ, mit Typwechsel im Binding) | 80 | korrigiert
115 | duplication | 169–176 | `unix_ms()` ist im Backend dreimal kopiert (jungle_route, jungle_tracker, native_overlay_bridge) | 85 | korrigiert
116 | duplication | 42–55 | Eigenes `JungleRouteSide`-Enum im Backend dupliziert das byte-identische Wire-Enum aus `companion-ipc` | 90 | korrigiert
117 | duplication | 37 | Camp-/Champion-Validierung und `SOURCE`-Konstante parallel in Backend und Core | 75 | korrigiert
118 | duplication | 273–285 | `fetch_root` dupliziert den Einzel-GET nur teilweise | 25 | korrigiert
119 | duplication | 37, 40, 92–95 | Camp-ID-Liste, Champion-Key-Validierung und SOURCE-Tag sind wortgleich in Backend und Core dupliziert | 80 | korrigiert
120 | duplication | 92–94 | `valid_champion_key` doppelt zu `valid_champion` in companion-core | 85 | neu
121 | duplication | 92–95 | Champion-Key-Regel zweimal identisch implementiert | 80 | bestätigt
122 | duplication | 92–95 | Champion-Key-Regel in Backend und Core doppelt formuliert (Netto-Nutzen kleiner als in Lauf 1) | 40 | korrigiert
123 | duplication | 44–56 | `JungleRouteSide` dreifach definiert, Overlay konvertiert von Hand | 80 | korrigiert
124 | duplication | 37–40 | Camp-ID-Menge an zwei Stellen gepflegt | 70 | korrigiert
125 | test-redundancy | 592–596, 711–719 | Test-Setup (Cache+Clock+Callcounter, TTL-Ablauf) in neun async-Tests der Datei wiederholt | 75 | korrigiert
126 | test-redundancy | 593 | Test-Setup neunmal nahezu wortgleich kopiert | 60 | bestätigt
127 | test-redundancy | 688–696 | jscpd-Klon im Cache-Test-Setup — Seed+Expire-Muster mehrfach wiederholt | 55 | korrigiert
128 | unused-export | 33–37, 60–78, 121, 194–210, 262 | `pub`-Items der Route nur dateiintern genutzt — Sichtbarkeiten zu weit | 85 | korrigiert
129 | unused-export | 33, 35, 37, 60, 67, 74, 121, 204 | Acht `pub`-Items der Datei haben keinen Aufrufer außerhalb der Datei (API-Fläche ohne Konsument) | 80 | korrigiert
130 | unused-export | 33–37 | Modul-Exporte ohne Produktaufrufer außerhalb der Datei (Visibility zu breit) | 70 | korrigiert
131 | unused-export | 33 | Pub-Items ohne Nutzung außerhalb des Moduls | 75 | korrigiert
