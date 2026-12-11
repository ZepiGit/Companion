# Ticket A-ipc-02

## Owned paths
- `crates/companion-ipc/src/payloads/recommendations.rs`
- `crates/companion-ipc/src/payloads/trends.rs`
- `crates/companion-ipc/src/pipe.rs`
- `crates/companion-ipc/src/protocol/codec.rs`
- `crates/companion-ipc/src/protocol/message.rs`
- `crates/companion-ipc/src/protocol/mod.rs`
- `crates/companion-ipc/src/protocol/session.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-ipc-02.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-ipc-02.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (115 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-ipc/src/payloads/recommendations.rs` (4)

1 | architecture | 162 | Beobachtung — typisierte Hüllen werden geparst und verworfen; Core liest parallel tolerant dasselbe JSON | 95 | bestätigt
2 | dead-code | 181 | Recommendations/Synergies: benannte Felder ohne Konsumenten (`partial`, `requestedContext`, `pickRate` an RunePage/Skills, `RecContext.population/role` u. a.) | 80 | korrigiert
3 | duplication | 24–74 | Identische Rate-Feldgruppen (`pickRate`/`winRate`/`games` bzw. `winRate`/`pickRate`/`banRate`) in mehreren Structs | 70 | korrigiert
4 | duplication | 25–36 | Wiederholte Metrikfelder in fünf (eigentlich sieben) Payload-Strukturen | 25 | korrigiert

### `crates/companion-ipc/src/payloads/trends.rs` (1)

5 | dead-code | 28 | Trends-Payloads: `TrendPoint.date/games` sowie `reason/source` ohne Leser | 90 | bestätigt

### `crates/companion-ipc/src/pipe.rs` (33)

6 | docs | 1 | Veraltete Ticket-, Spec- und Altbrücken-Verweise in Modul-Doku der Scope-Dateien | 85 | korrigiert
7 | docs | 228–241 | Fehlertexte "in a row" bei kumulativem Zähler | 90 | bestätigt
8 | docs | 252–269 | "rejected"-Zähler in Meldungen kumulativ, Wortlaut impliziert Gesamtzahl des Waits — ohne "in a row"-Problem, aber inkonsistent zu F2 | 60 | neu
9 | docs | 1 | Ticket-Nummer in pipe.rs:1 und dangling spec.md-Verweis in message.rs:64 | 80 | korrigiert
10 | duplication | 341–378, 465–482 | Zwei Retry-Schleifen (`open_with_retry`, `create_instance`) duplizieren das Attempt/Sleep-Muster | 55 | korrigiert
11 | duplication | 512–556 | Vier identische Zwei-Arm-Weiterleitungen in den AsyncRead/AsyncWrite-Impls von PipeClient | 60 | korrigiert
12 | duplication | 40–53 | Win32-Fehlercodes handgeschrieben statt aus der windows-Crate | 75 | korrigiert
13 | duplication | 684–698 | `client_pid` und `server_pid` duplizieren dieselbe PID-Abfrage | 65 | neu
14 | duplication | 618–630 | Zwei private `create_server` bauen dieselbe `ServerOptions`-Basis und duplizieren sich über die Crate-Grenze | 75 | neu
15 | duplication | 228–242 | Zweimal gleiches „Budget erschöpft“-Fehlerblock-Muster in accept() | 45 | neu
16 | duplication | 115–136 | Pipe-Name-Ableitung dreimal in `pipe.rs` (`pipe_name`/`listen`/`LOG_NAME`) | 95 | korrigiert
17 | duplication | 684–698 | client_pid und server_pid sind bis auf den FFI-Aufruf identisch | 80 | neu
18 | duplication | 342–379 | Zwei handgeschriebene Retry-Schleifen mit fester Pause | 45 | korrigiert
19 | duplication | 618–630 | Gleiche Pipe-Server-Optionskette in companion-backend und companion-ipc | 40 | korrigiert
20 | duplication | 618–630 | `ServerOptions`-Sicherheitsprofil zweimal konfiguriert (pipe.rs vs. native_overlay_bridge.rs) | 85 | korrigiert
21 | duplication | 189–213, 311–314 | Accept-Loop und `reset_instance` lesen `self.instance` viermal, dreimal mit identischem `unreachable!`-Arm | 60 | korrigiert
22 | duplication | 113–141 | Doppelte Pipe-Namensableitung und `log_name`-Konstanten-Wrapper | 70 | korrigiert
23 | duplication | 115–118 | Pipe-Namensformat steht zweimal in pipe.rs | 50 | korrigiert
24 | duplication | 115–136 | Pipe-Namensschema dreifach in pipe.rs und hart kodiert in Tests | 80 | bestätigt
25 | duplication | 115–125 | Pipe-Name wird an zwei Stellen aus der SID formatiert statt über einen gemeinsamen Präfix abgeleitet | 75 | korrigiert
26 | duplication | 113–141 | Pipe-Pfad zweimal in pipe.rs gebaut, Log-Name-Wrapper | 85 | korrigiert
27 | duplication | 684–698 | `client_pid` und `server_pid` sind bis auf den Win32-Aufruf identische PID-Leser | 65 | korrigiert
28 | duplication | 113–132 | Pipe-Name-Format in pipe_name() und listen() doppelt gebildet | 60 | korrigiert
29 | duplication | 486–488 | Gleiche Retry-Prüfung für Pipe-Verbindungsfehler in companion-app dupliziert — aber `pipe.rs` ist kein erreichbarer Zielort | 70 | korrigiert
30 | quality | 40–53 | Win32-Fehlercodes in pipe.rs als eigene i32-Konstanten, obwohl das windows-Crate sie bereits exportiert | 85 | korrigiert
31 | quality | 189–193 | Option-Unwrap mit unreachable! dreimal ausgeschrieben | 90 | korrigiert
32 | quality | 113–141 | Redundante Methode `log_name` und dreifach hartkodierter Pipe-Präfix | 85 | korrigiert
33 | quality | 228, 275 | accept() zählt einen transienten Connect-Fehler doppelt gegen MAX_CONNECT_FAILURES | 65 | neu
34 | unused-export | 115 | `pipe_name` und `security_sddl` sind `pub`, werden aber nur dateiintern + in Tests gebraucht (Sichtbarkeit weiter als nötig); `pipe_name`/`listen` duplizieren zudem die Namensbild… | 85 | korrigiert
35 | unused-export | 115 | `pipe_name` ist produktiv nur intern genutzt — `pub` deckt einen Test ab | 85 | bestätigt
36 | unused-export | 605 | `security_sddl` ist produktiv nur dateiintern nötig — externe Nutzung ist ein Backend-Test | 80 | bestätigt
37 | unused-export | 115, 605 | Zwei `pub`-Helfer in `pipe.rs` werden extern nur von Tests benutzt | 90 | korrigiert
38 | unused-export | 115, 605 | pipe_name() und security_sddl() sind nur von Tests extern genutzt, aber pub | 75 | neu

### `crates/companion-ipc/src/protocol/codec.rs` (2)

39 | architecture | 58–114 | Codec spiegelt jede Message-Variante in einer eigenen `*Wire`-Struktur | 35 | korrigiert
40 | duplication | 63–114, 151–184 | Codec: sechs `*Wire`-Structs und manuelles Varianten-Dispatch duplizieren die Message-Felder | 60 | korrigiert

### `crates/companion-ipc/src/protocol/message.rs` (8)

41 | architecture | 23–31 | `Hello.role` und `Hello.pid` werden propagiert, aber nie ausgewertet (`Role`-Enum ohne Leser) | 85 | korrigiert
42 | architecture | 63–68 | `Hello.hwnds` wird immer leer gesendet und nirgends gelesen — reservierter HWND-Austausch, der nie kam | 90 | korrigiert
43 | architecture | 82–86 | `Response.ok`/`err` sind zwei `Option`s für einen exklusiven Zustand (beide-null und beide-gesetzt sind wire-möglich) | 60 | korrigiert
44 | dead-code | 61–62, 25–31 | `Hello.role` und `Hello.pid` werden gesendet, aber nie ausgewertet | 80 | bestätigt
45 | dead-code | 63–68 | `Hello.hwnds` wird immer leer gesendet und nie gelesen (reserviertes Feld ohne Nutzer) | 85 | bestätigt
46 | dead-code | 68 | Beobachtung: `Hello.hwnds` — totes Drahtfeld, immer leer (außerhalb des Cleanup-Rahmens) | 95 | bestätigt
47 | dead-code | 96 | `Bye.reason` wird produziert, aber von beiden Empfängern ignoriert | 85 | bestätigt
48 | docs | 63–67 | Doc-Verweis "spec.md" ohne Pfad | 85 | korrigiert

### `crates/companion-ipc/src/protocol/mod.rs` (4)

49 | architecture | 7–19 | `protocol`-Module exportieren dieselben Typen über zwei öffentliche Pfade (Re-Export + Direktmodul) | 55 | korrigiert
50 | unused-export | 13 | Root-Re-Export der Codec-Items wird nur von Tests benutzt | 65 | korrigiert
51 | unused-export | 13–19 | Re-Exports in `protocol/mod.rs` sind breiter als jede externe Nutzung (Sammel-Finding) | 70 | korrigiert
52 | unused-export | 13–18 | Barrel-Re-Exports in `protocol/mod.rs` breiter als genutzt — `Queued` extern komplett ungenutzt, weitere Namen nur testgenutzt | 90 | korrigiert

### `crates/companion-ipc/src/protocol/session.rs` (63)

53 | architecture | 87–95, 679–686, 712–728 | `Queued` und `Ordered` sind strukturgleiche Duplikat-Enums; interne `Queued`-API ist öffentlich exportiert | 60 | korrigiert
54 | architecture | 868–875 | `ServerSession::serve` ist ein Test-only Wrapper um `serve_with_windows` (plus `EmptyStream`-Gerüst) | 40 | korrigiert
55 | architecture | 868–875, 996–1006 | `ServerSession::serve` ohne Fenster ist produktiv ungenutzt (nur Tests); `EmptyStream`-Gerüst nur für sie | 50 | korrigiert
56 | architecture | 1072–1078 | Beobachtung (außerhalb des Cleanup-Rahmens): `Hello.hwnds` wird immer leer gesendet und nirgends gelesen | 80 | bestätigt
57 | dead-code | 868–875, 998–1007 | `ServerSession::serve` nur von Tests benutzt, erzwingt `EmptyStream`-Gerüst | 75 | korrigiert
58 | dead-code | 868–875 | ServerSession::serve und EmptyStream werden nur von Tests genutzt | 70 | bestätigt
59 | dead-code | 690–701, 775–785, 730–740, 800–810, 749… | `WindowStream::from_receiver` ist tot; die Terminal-Logik ist in beiden Streams dupliziert — und die `Stream`-Impls haben keinen externen Konsumenten | 80 | korrigiert
60 | dead-code | 868–875 | ServerSession::serve und EmptyStream nur von Tests genutzt | 55 | korrigiert
61 | dead-code | 774–785 | WindowStream::from_receiver hat keinen Aufrufer | 90 | bestätigt
62 | dead-code | 776–786 | `WindowStream::from_receiver` ist tot | 95 | bestätigt
63 | dead-code | 776–785 | Ungenutzter `WindowStream::from_receiver` | 95 | bestätigt
64 | dead-code | 775–785 | WindowStream::from_receiver ist ungenutzt | 92 | bestätigt
65 | dead-code | 776–785 | WindowStream::from_receiver ohne Aufrufer | 90 | bestätigt
66 | dead-code | 776–785 | `WindowStream::from_receiver` ohne jeden Aufrufer | 95 | bestätigt
67 | dead-code | 776–785 | `WindowStream::from_receiver` ist ungenutzt | 95 | bestätigt
68 | dead-code | 776–785 | `WindowStream::from_receiver` ist ohne Aufrufer | 95 | bestätigt
69 | dead-code | 776–785 | `WindowStream::from_receiver` hat keinen Aufrufer — Gegenstück `EventStream::from_receiver` ist dagegen produktiv nötig | 90 | bestätigt
70 | dead-code | 862–876 | Test-only `ServerSession::serve` samt `EmptyStream` in der produktiven IPC-Crate | 45 | korrigiert
71 | docs | 6 | Veraltete Ticket-Verweise und „until then“-Kommentare | 85 | bestätigt
72 | docs | 6 | Veralteter Ticket-Verweis im Modulkopf von session.rs | 90 | bestätigt
73 | docs | 6 | Ticketnummer im Modul-Kommentar, und der Satz ist veraltet | 90 | bestätigt
74 | duplication | 1008–1055 | Handgerollte `NextEvent`/`NextWindow`-Future-Adapter duplizieren `std::future::poll_fn` (in derselben Datei dreimal verwendet) | 75 | neu
75 | duplication | 896–898 | Zwei Future-Adapter (`NextEvent`/`NextWindow`) für dasselbe `Stream::poll_next`-Muster | 85 | korrigiert
76 | duplication | 730–740, 745–748, 788–791, 800–814 | Terminal-/Next-Logik in `EventStream` und `WindowStream` dupliziert | 85 | bestätigt
77 | duplication | 83–93 | Queued und Ordered sind identische Enums | 75 | bestätigt
78 | duplication | 86–93 | Queued und Ordered sind identische Enums; poll_ordered ist öffentlich, obwohl nur intern genutzt | 80 | korrigiert
79 | duplication | 86–93 | `Queued` und `Ordered` sind dieselbe Enum-Form, `poll_ordered` übersetzt nur zwischen ihnen | 85 | korrigiert
80 | duplication | 83–94 | `Queued` und `Ordered` sind strukturgleiche Enum-Typen für denselben Kanalinhalt | 70 | neu
81 | duplication | 998–1052, 874 | Zwei `Stream`-als-`Future`-Adapter (`NextEvent`/`NextWindow`) plus `EmptyStream`-Singleton | 70 | korrigiert
82 | duplication | 731–740, 800–812 | Terminal-Fehlerlogik („Fehler einmal melden, dann Ende") zweimal implementiert | 95 | korrigiert
83 | duplication | 669–675 | EventStream und WindowStream duplizieren End-of-Stream-Logik und `next()` | 90 | korrigiert
84 | duplication | 1009–1031 | Future-Adapter `NextEvent`/`NextWindow` doppelt implementiert | 55 | neu
85 | duplication | 730–739, 800–810 | Ende-Logik der Ströme ist zweimal identisch implementiert | 85 | korrigiert
86 | duplication | 730–739 | Gleiche Endlogik („Fehler einmal melden, dann Ende") in zwei Streams | 70 | bestätigt
87 | duplication | 87–94, 679–689 | `Queued` und `Ordered` sind zwei identische Enums für dieselbe Sache | 90 | korrigiert
88 | duplication | 274 | Wiederholtes Lock-Recovery-Idiom zentralisieren | 70 | korrigiert
89 | duplication | 730–739 | Endlogik (`terminal`) von `EventStream` und `WindowStream` doppelt ausgeschrieben | 60 | korrigiert
90 | duplication | 490 | `finish(&pending, &closed_tx, None); return;` siebenmal wortgleich im Reader-Task | 55 | korrigiert
91 | quality | 1008–1052 | Handgeschriebene Future-Adapter ersetzen `std::future::poll_fn` | 75 | korrigiert
92 | quality | 1008–1052 | Gemeinsame Ablauf-Logik der Stream-Adapter als handgeschriebene Futures statt `poll_fn` | 75 | korrigiert
93 | quality | 1008–1052 | Handgeschriebene Future-Adapter `NextWindow`/`NextEvent` durch `std::future::poll_fn` ersetzen | 80 | korrigiert
94 | quality | 1008–1052 | Handgeschriebene Future-Wrapper NextWindow und NextEvent | 85 | bestätigt
95 | quality | 274 | Dasselbe Poisoning-Idiom zehnmal ausgeschrieben | 65 | korrigiert
96 | quality | 274 | `PoisonError`-Lock-Idiom zehnmal wortgleich in einer Datei | 70 | bestätigt
97 | quality | 712 | pub-Items ohne Nutzung außerhalb ihrer Datei | 55 | bestätigt
98 | quality | 274 | Sperren mit `PoisonError::into_inner` sind zehnmal ausgeschrieben | 45 | korrigiert
99 | test-redundancy | 868–875 | ServerSession::serve und EmptyStream nur von Tests genutzt | 60 | korrigiert
100 | test-redundancy | 863–875, 996–1006 | `ServerSession::serve` wird nur von Tests genutzt, mitsamt `EmptyStream` | 85 | korrigiert
101 | unused-export | 863–875 | Nur von Tests genutzte pub-API in session.rs: `ServerSession::serve` samt `EmptyStream`, und inherenter `EventStream::next` | 45 | korrigiert
102 | unused-export | 712, 744–746, 868–875 | Test-only- und unnötig öffentliche Exports in `session.rs` (Sammel-Finding, korrigiert) | 85 | korrigiert
103 | unused-export | 712, 778, 868 | Tote Session-API: `poll_ordered` (pub), `WindowStream::from_receiver`, `ServerSession::serve` | 90 | bestätigt
104 | unused-export | 866–875, 997–1008 | `ServerSession::serve` (ohne Fenster) hat keinen Produktivaufrufer — Produkt nutzt nur `serve_with_windows` | 75 | korrigiert
105 | unused-export | 712–727 | Öffentliche API ohne externe Aufrufer: `poll_ordered` und `WindowStream::from_receiver` | 85 | korrigiert
106 | unused-export | 778–787, 712–726 | `WindowStream::from_receiver` tot, `poll_ordered` nur intern gebraucht | 95 | bestätigt
107 | unused-export | 712 | Zwei `pub`-Türen ohne Produktaufrufer an den Session-Streams: `EventStream::poll_ordered` und `WindowStream::from_receiver` | 90 | bestätigt
108 | unused-export | 778–785 | `WindowStream::from_receiver` ist ohne jeden Aufrufer | 90 | korrigiert
109 | unused-export | 744–748 | `EventStream::next` produktiv ungenutzt, nur Test-Komfortoberfläche | 70 | neu
110 | unused-export | 712 | `EventStream::poll_ordered` ist nur der interne Helfer von `next_ordered` — `pub` ohne Konsument | 92 | bestätigt
111 | unused-export | 28, 87–93 | `INVOKE_TIMEOUT` und `Queued` nur test- bzw. intern gebraucht, aber `pub` re-exportiert | 80 | korrigiert
112 | unused-export | 712 | Überweite Sichtbarkeiten ohne externen Konsumenten | 40 | neu
113 | unused-export | 712–726 | `poll_ordered` ist außerhalb von session.rs ungenutzt (pub-Oberfläche ohne Konsument) | 85 | korrigiert
114 | unused-export | 712–727 | `ClientSession`-Stream-Methode `poll_ordered` ist öffentlich, aber nur intern genutzt | 80 | korrigiert
115 | unused-export | 712–727 | `poll_ordered` ist `pub`, wird aber nur intern von `next_ordered` genutzt | 95 | neu
