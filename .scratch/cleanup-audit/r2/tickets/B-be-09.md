# Ticket B-be-09

## Owned paths
- `crates/companion-backend/src/overlay_windows.rs`
- `crates/companion-backend/src/paths.rs`
- `crates/companion-backend/src/pick_advisor.rs`
- `crates/companion-backend/src/profile_parser.rs`
- `crates/companion-backend/src/recommendations/blitz.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/B-be-09.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/B-be-09.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (152 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-backend/src/overlay_windows.rs` (39)

1 | architecture | 110–131 | Webview-Shell-Zweig in OverlaySwitch/LoadscreenSwitch erreicht in Produktion nie ein reales Fenster | 75 | korrigiert
2 | architecture | 110–132 | Verworfene Webview-Shell-Route — Switches, `shell_state`, `activate_with` und Aktivierungs-Gate sind produktiv tot | 85 | korrigiert
3 | architecture | 110–131 | Webview-Shell-Zweig der Fensterschalter ist in Produktion nur ein Stub (Probe ausgenommen) | 80 | korrigiert
4 | architecture | 61–70 | `WindowState` dupliziert die Felder von `WindowRect` und übersetzt sie 1:1 | 45 | korrigiert
5 | architecture | 302–377 | Win32-Fenstersuche und Primary-Monitor in Backend statt in `companion-win` – mit parallelen Helfern im Win32-Layer | 60 | korrigiert
6 | dead-code | 33–34 | Tote `outer_*`-Kette auf `OverlayWindows` und `LoadscreenSwitch::outer_size` | 85 | korrigiert
7 | dead-code | 33–34 | outer_position/outer_size auf OverlaySwitch und NativeWindow ohne Produktaufrufer | 55 | korrigiert
8 | docs | 25–27 | Kommentare beschreiben den entfernten Webview-/Tauri-Renderer als wäre er noch Produktpfad | 90 | korrigiert
9 | docs | 95–96 | Veraltete `tauri.conf.json`-Referenz im Doc-Kommentar von `hidden()` | 95 | bestätigt
10 | docs | 31–32 | Kommentare verweisen auf gelöschte `tauri.conf.json` und entfernten „anchor mirror" | 90 | bestätigt
11 | docs | 1–11 | Doc-Kommentare nennen entfernte Mechanismen (`tauri.conf.json`, „anchor mirror") und eine Shell-Übernahme, die es nicht gibt | 85 | bestätigt
12 | docs | 96–97 | Veraltete `tauri.conf.json`-Referenz in WindowState::hidden-Doku | 70 | neu
13 | duplication | 26 | Zwei deckungsgleiche No-Op-Fensterimplementierungen (`NoWindow` und `NoShellWindow`) | 85 | korrigiert
14 | duplication | 548–638 | `LoadscreenSwitch` delegiert jede Methode einzeln statt über ein `active()`-Muster; seine `outer_size`-Delegation hat keinen Produktaufrufer | 70 | korrigiert
15 | duplication | 553–638 | `LoadscreenSwitch` dupliziert das `match self.native`-Muster elfmal | 70 | korrigiert
16 | duplication | 553–639 | `LoadscreenSwitch` wiederholt die Delegations-Boilerplate von `OverlaySwitch` Methode für Methode | 65 | bestätigt
17 | duplication | 548–626 | `LoadscreenSwitch` wiederholt das Shell/Nativ-Matching für jede Methode | 70 | korrigiert
18 | duplication | 698–703 | Test-Helfer mit gleichem Tupel-Typ und Timeout-Logik mehrfach ausgeschrieben | 55 | bestätigt
19 | duplication | 361–379 | Monitor-Rechteck-Umwandlung doppelt; Fenster-Titel/-Suche dagegen NICHT doppelt zu companion-win | 65 | korrigiert
20 | duplication | 563–580 | LoadscreenSwitch und OverlaySwitch wiederholen NativeWindow-Getter und das match self.native-Muster | 80 | korrigiert
21 | duplication | 361–377 | MONITORINFO-Abfrage (GetMonitorInfoW) in zwei Crates dupliziert | 45 | korrigiert
22 | duplication | 313–377 | Win32-Fensterprüfung und Monitorabfrage an mehreren Stellen ausgeschrieben | 25 | korrigiert
23 | duplication | 563–580 | LoadscreenSwitch dupliziert NativeWindow-Getter inline | 90 | korrigiert
24 | quality | 76 | Entbehrliche `set_interactive`-Überschreibung und überweite Sichtbarkeit | 50 | korrigiert
25 | quality | 533–535 | `OverlaySwitch::set_interactive` ist identisch zur Trait-Default-Methode | 90 | bestätigt
26 | quality | 61–71 | Sichtbarkeit zu weit — aber nur `activate` ist isoliert schrumpfbar | 55 | korrigiert
27 | test-obsolete | 757–782 | Tests pinnen die tote Webview-Shell-Route als wären es zwei Produkt-Renderer | 85 | korrigiert
28 | test-obsolete | 760–782 | Tests, die nur den Webview-Shell-Pfad absichern (nur zusammen mit F1 sinnvoll) | 70 | korrigiert
29 | test-obsolete | 757–782 | Tests, die Webview-Zustand und Shell-Parität prüfen, sind nach F1 obsolet | 75 | korrigiert
30 | test-redundancy | 844–891 | Doppelter Cache-Test für `ChildWindows::resolve` | 60 | bestätigt
31 | test-redundancy | 654 | Zwei Tests sichern überlappend die HWND-Cache-Invalidierung ab (`set_child`-Reset vs. `resolve`) | 55 | korrigiert
32 | test-redundancy | 698–705 | Test-Helfer in `overlay_windows.rs` dekodieren `Message::Window` und warten auf Nachrichten doppelt | 65 | korrigiert
33 | unused-export | 97 | `WindowState::hidden` ist privat – Test-Duplikat des Fresh-Zustands in `host.rs`; `NativeWindows::activate` unnötig `pub` | 85 | bestätigt
34 | unused-export | 424–426 | `NativeWindows::activate` ist produktiv unbelegt — nur Tests aktivieren direkt | 90 | bestätigt
35 | unused-export | 401–425 | `NativeWindows::activate` ohne Produktaufrufer; `WindowMessages` wird nie benannt | 88 | korrigiert
36 | unused-export | 62 | `WindowMessages`, `NativeWindow` und `WindowState` sind Publika ohne Fremdnutzer | 65 | korrigiert
37 | unused-export | 187 | Sichtbarkeit breiter als nötig (`pub` für crate-interne Items) | 90 | korrigiert
38 | unused-export | 424 | `NativeWindows::activate` ist `pub`, wird produktiv aber nie aufgerufen | 85 | bestätigt
39 | unused-export | 62–110 | Weitere `pub`-Items in `overlay_windows.rs` haben keinen Aufrufer außerhalb der Crate | 80 | neu

### `crates/companion-backend/src/paths.rs` (6)

40 | docs | 3–8 | Veraltete Tauri-Doku in den fünf Dateien (Modul-Kommentare beschreiben eine Shell, die es nicht mehr gibt) | 90 | korrigiert
41 | docs | 1–8 | Veraltete Tauri- und Ticket-Verweise in der Modul-Doku von paths.rs | 85 | bestätigt
42 | duplication | 16–57 | Cache-Pfadlogik in companion-app dupliziert Override, LOCALAPPDATA und APP_ID aus paths.rs | 70 | bestätigt
43 | duplication | 21–38 | Pfad-Logik für Cache und Override in App und Backend doppelt | 70 | korrigiert
44 | duplication | 16 | `cache_dir` in der App dupliziert `LOCALAPPDATA`+APP_ID-Logik aus `paths.rs` | 80 | korrigiert
45 | duplication | 16–38 | `cache_dir`-Pfadauflösung in der App dupliziert `LOCALAPPDATA`+App-ID aus Backend-`paths.rs` | 80 | korrigiert

### `crates/companion-backend/src/pick_advisor.rs` (12)

46 | backend | 265 | Beobachtung (außerhalb des Cleanup-Rahmens) — `ownWins`, `poolSize`, `enemyKnown` werden von keinem Konsumenten gelesen, sind aber IPC-Naht | 85 | korrigiert
47 | duplication | 249–281 | PickSuggestions werden im Backend als lose `json!`-Maps gebaut (neu, Kleinbefund) | 40 | neu
48 | duplication | 260 | Rundungsformeln über Crates dupliziert (3 Stellen in pick_advisor, 2 Helfer, 2 Inline-Stellen) | 75 | korrigiert
49 | duplication | 260, 262, 269, 423–429, 455–461 | Sammel-Finding — wiederholte Klein-Formeln in `pick_advisor.rs` (Rundung ×3, Test-Arrange) | 75 | korrigiert
50 | duplication | 369–392 | Wiederholter build/sort/ids-Block in den pick_advisor-Tests | 60 | korrigiert
51 | duplication | 59–66 | Vorzeichen-zu-Verdict-Vokabel doppelt | 55 | bestätigt
52 | duplication | 387–391 | Wiederholter Assert-Aufbau in den pick_advisor-Tests | 45 | korrigiert
53 | duplication | 59–66 | Verdict-Label `FAVORED/UNFAVORED/EVEN` zweimal implementiert (`pick_advisor` ↔ `draft_intel`) | 65 | korrigiert
54 | duplication | 260 | Rundungsformel `round(x*1000)/1000` bzw. `round2` inline kopiert | 40 | korrigiert
55 | quality | 260 | Dreifache Milli-Rundung inline statt eines kleinen Rundungs-Helpers | 65 | neu
56 | test-redundancy | 369–469 | Test-Wiederholung in pick_advisor — gleiche Kandidaten-Sortier-Fixtures zweimal aufgebaut | 75 | korrigiert
57 | unused-export | 43 | Überbreite Sichtbarkeiten in beiden Modulen — nur datei- bzw. crate-interne Nutzung | 90 | korrigiert

### `crates/companion-backend/src/profile_parser.rs` (48)

58 | backend | 507–544 | `parse_match_detail` lässt `profileIconId` aus, den DB-Pfad und der Core-Typ führen | 60 | korrigiert
59 | backend | 683–705 | parse_mastery_top5 begrenzt vor dem Filtern auf 5, daher fehlen Einträge | 65 | bestätigt
60 | dead-code | 84–96 | Vier geschriebene Ausgabefelder in parse_match_history werden von niemandem gelesen (geschützt) | 85 | korrigiert
61 | docs | 148–166 | Dokumentation der Runen-Formen ist unvollständig, der Zweig `perks.styles` hat keinen eigenen Test | 90 | korrigiert
62 | docs | 229–246 | Kommentar zur Shard-Deduplizierung beschreibt eine Filterstufe, die es nicht gibt | 85 | korrigiert
63 | duplication | 359–407 | Gleiche Feldextraktion in parse_profile_matches und parse_match_detail | 80 | korrigiert
64 | duplication | 361–448, 501–598 | Participant-Kernfelder in `parse_profile_matches` und `parse_match_detail` doppelt extrahiert | 82 | korrigiert
65 | duplication | 359–379, 501–515 | Gemeinsamer Stats-Block in parse_profile_matches und parse_match_detail | 85 | korrigiert
66 | duplication | 358–446, 503–517 | Stat-/Item-/Spell-Mapping in parse_profile_matches und parse_match_detail doppelt | 70 | korrigiert
67 | duplication | 28–44, 334–350 | Puuid-zu-Teilnehmer-Auflösung vierfach implementiert (Lauf 1 hatte drei Stellen) | 90 | korrigiert
68 | duplication | 24–44 | Eigene-Teilnehmer-Auflösung, Sortierung, CS, Items/Spells und KDA-Blöcke mehrfach implementiert | 80 | korrigiert
69 | duplication | 360–375, 424–446, 501–595 | Participant-Skalarfelder in `parse_profile_matches` und `parse_match_detail` doppelt aufgebaut | 80 | korrigiert
70 | duplication | 28–47, 334–352 | Eigener-Participant-Lookup mehrfach implementiert (puuid → participantId → participants-Eintrag) | 95 | korrigiert
71 | duplication | 24–45 | Eigener-Teilnehmer-Lookup und Sortierung je Spiel mehrfach kopiert | 85 | korrigiert
72 | duplication | 25–50, 330–355 | Eigener Participant + Spielreihenfolge/Dedup mehrfach implementiert | 85 | korrigiert
73 | duplication | 108–146 | `ranked_queue` und `parse_season_ranks` implementieren dieselbe Tier-/Division-/PrevSeason-Logik getrennt | 76 | korrigiert
74 | duplication | 17–48 | Spielschleife (Sortierung, PUUID-Auflösung, gameId-Dedupe) doppelt in parse_match_history und parse_profile_matches | 75 | korrigiert
75 | duplication | 108–146 | `parse_season_ranks` baut Tier-/Division-/PrevSeason-Filter von `ranked_queue` erneut nach; Queue-Key-Mapping doppelt | 80 | korrigiert
76 | duplication | 373–374 | Stat-Felder für Zeilen- und Detailansicht doppelt gelesen | 85 | korrigiert
77 | duplication | 170–210 | Legacy-Rune- und Shard-Felder in mehreren Zweigen dupliziert | 75 | korrigiert
78 | duplication | 203–206, 238–246, 602–617 | Stat-Perk- und Legacy-Style-Extraktion innerhalb von `parse_participant_runes`/`parse_match_detail` wiederholt | 88 | korrigiert
79 | duplication | 108–146, 713–726 | Ranked-Queue-Logik in zwei Modulen (profile_parser, game_watcher, zusätzlich season_archive) | 80 | korrigiert
80 | duplication | 25, 330, 44–48, 352–356 | Sortierung nach `gameCreation` (absteigend) und gameId-Dedup in beiden Match-History-Parsern wiederholt | 90 | korrigiert
81 | duplication | 735–768 | Profil-Zusammenbau in `build_foreign_profile` und im Inline-Code von `fetch_profile` doppelt | 90 | bestätigt
82 | duplication | 647–676 | Summoner-Identitätsfelder parallel extrahiert – jetzt drei Stellen mit verschiedenen Ausgabe-Verträgen | 85 | korrigiert
83 | duplication | 360–372 | Subteam- und Placement-Kette an vier Stellen, mit inkonsistentem `> 0`-Filter | 65 | korrigiert
84 | duplication | 202–205 | Rune- und Shard-Lesen mehrfach innerhalb von profile_parser.rs | 80 | bestätigt
85 | duplication | 361–372 | subteamId/placement-Lesekette vierfach (neu, gehört zu F2) | 80 | neu
86 | duplication | 24–48, 329–356 | Eigener-Teilnehmer-Lookup und Sortierung doppelt — plus drittes Duplikat in match_history.rs | 80 | korrigiert
87 | duplication | 108–126 | ranked_queue dupliziert die Filterlogik von game_watcher::parse_season_ranks (dreifach vorhanden) | 55 | korrigiert
88 | duplication | 202–267, 602–617 | Runen-Shard- und Style-Extraktion mehrfach wiederholt | 85 | korrigiert
89 | duplication | 395–400 | Items-/Spells-Extraktion (gefüllte Slots) fünfmal ausgeschrieben — NEU | 70 | neu
90 | duplication | 380–392 | Zwei Positionsableitungen mit unterschiedlicher Vokabel und unterschiedlichem Ergebnis | 70 | korrigiert
91 | duplication | 28–41 | Identische Participant-Auflösung in `parse_match_history` und `parse_profile_matches` (28 Zeilen Duplikat) | 90 | neu
92 | duplication | 202–205 | Drei Varianten derselben Shard- und Perk-Logik in parse_participant_runes | 65 | korrigiert
93 | duplication | 602–608 | Legacy-Runenstapel in `parse_match_detail` liest `primaryStyle` ein zweites Mal für bereits geparsten Wert | 60 | korrigiert
94 | duplication | 527–540 | Name-Zusammenbau „gameName #tagLine“ doppelt (neu) | 65 | neu
95 | duplication | 203–206 | Benannte Shard-Extraktion innerhalb parse_participant_runes zweimal identisch | 85 | neu
96 | quality | 379–391 | Position wird in `parse_profile_matches` doppelt kanonisiert — lokales `DUO_SUPPORT`-Mapping plus `GameContext`-Normalisierung mit Serialize-Roundtrip pro Spiel; dritte Ableitung… | 85 | korrigiert
97 | quality | 230–247 | Kommentar verspricht eine Deduplizierung, die der Code nicht macht | 90 | bestätigt
98 | quality | 223 | Vier `format!`-Allokationen für `item{i}`/`perk{i}`-Schlüssel — Hot-Path-Begründung aus Lauf 1 falsch, nur Konsistenz-/Mikro-Finding | 50 | korrigiert
99 | quality | 470–634 | parse_match_detail ist 165 Zeilen lang, der Teilnehmer-Closure ~140 Zeilen | 60 | korrigiert
100 | quality | 222–223 | Slotbereiche 0..=6 / 0..=5 und format!-Schlüssel je zweimal im Code | 40 | korrigiert
101 | quality | 401–408 | Zwei Filter-Zweige ohne jeden Backend-Test (spells-Filter Zeile 405, backgroundSkinId Zeile 674) | 75 | neu
102 | unused-export | 17 | Alle Parser-`pub` ohne Konsumenten außerhalb der Crate | 95 | bestätigt
103 | unused-export | 713 | parse_ranked_by_queuemap ist pub, hat aber keinen Produktaufrufer außerhalb der eigenen Datei | 85 | neu
104 | unused-export | 17 | Gesamte `profile_parser`-API ist `pub`, wird aber nur crate-intern benutzt | 90 | bestätigt
105 | unused-export | 713 | `parse_ranked_by_queuemap` ist `pub`, wird aber nur in eigener Datei (produktiv) und in Crate-Tests benutzt | 95 | bestätigt

### `crates/companion-backend/src/recommendations/blitz.rs` (47)

106 | architecture | 8–10 | Zwei Wege für champion-spezifische Mayhem-Augment-Tiers, Blitz-Kommentar veraltet | 35 | korrigiert
107 | backend | 64 | `fetch_mayhem_augments` liest den Body unbegrenzt; Bounded-Reader-Muster vierfach dupliziert | 80 | korrigiert
108 | backend | 87–105, 118 | `fetch_mayhem_augments` umgeht den zentralen Provider-Transport (Retry/Cooldown) und klont das Ergebnis nur fürs Cachen | 80 | korrigiert
109 | backend | 403–428 | Zwei Helfer für `itemIds` mit unterschiedlichem Eingabeverhalten – Fixture belegt Array-Form für `situationalItems` | 35 | korrigiert
110 | docs | 60–63 | Doku von `fetch_mayhem_augments` widerspricht dem Code; Fehlerklassifikation per Teilstring | 90 | bestätigt
111 | docs | 60 | Veraltete Doku-Kommentare: „Tauri“ und entfernter Parse.bot-Provider | 95 | bestätigt
112 | duplication | 17–26 | Tier-Rang-Abbildung (`S=0 … D=4, sonst 9`) vierfach implementiert | 95 | bestätigt
113 | duplication | 17–27 | Tier-Rang S<A<B<C<D mehrfach implementiert (drei Signaturen, sieben Stellen) | 85 | korrigiert
114 | duplication | 163–178 | Rollen-Kanonisierung (Provider-Vokabular → TOP/JUNGLE/MID/ADC/SUPPORT) mehrfach implementiert — Kern existiert bereits in `companion-core` | 85 | korrigiert
115 | duplication | 17–26 | Tier-Rang-Funktion viermal identisch implementiert | 90 | bestätigt
116 | duplication | 17–27 | Tier-Buchstaben-Rangtabelle (S/A/B/C/D → 0–4) vierfach wortgleich | 90 | neu
117 | duplication | 17–26 | Tier-Rang-Funktion vierfach kopiert, Sortier-Komparator zweimal | 95 | korrigiert
118 | duplication | 368–393 | `skill_letter` und Skill-Prioritätsermittlung doppelt — mit abweichender Backfill-Semantik | 70 | bestätigt
119 | duplication | 366–395 | Skill-Priorität „fünfter Punkt“ zweimal implementiert (blitz vs. mobalytics) | 60 | neu
120 | duplication | 163–177 | Positions-Vokabular (BOT/BOTTOM→ADC, MIDDLE→MID, UTILITY→SUPPORT) in fünf Normalisierern verstreut | 55 | korrigiert
121 | duplication | 269–425 | blitz_normalize wiederholt games-Max- und Late-Dedup-Schleifen | 70 | neu
122 | duplication | 17–26 | Tier-Rang und Sortier-Comparator in blitz.rs doppelt zu mayhem.rs (plus zwei weitere Kopien in tier_list.rs/mobalytics_direct.rs) | 90 | korrigiert
123 | duplication | 64–120 | Zwei Abrufe umgehen den gemeinsamen Provider-Transport (Blitz-Championseite und Mayhem-Pools) | 85 | korrigiert
124 | duplication | 17–27 | `mm_tier_rank` ist eine von vier identischen Kopien der Tier-Rang-Funktion | 95 | korrigiert
125 | duplication | 170–177 | Rollen-Vokabular in fünf Varianten, plus hartcodierte Positionsliste | 60 | korrigiert
126 | duplication | 17–27, 52–53, 131–134, 247–250 | Zwei kleine Duplikate in blitz.rs – Tier-Rang-Mapping und Champion-ID-Parsing | 90 | korrigiert
127 | duplication | 188–191 | Zwei divergierende BOOTS_IDS-Listen für blitz und mobalytics | 35 | korrigiert
128 | duplication | 70–77 | Champion-Slug-Validierung in blitz dupliziert trends_slug (mit anderem Längenlimit) | 75 | korrigiert
129 | duplication | 170–177 | Rollen-Normalisierung an mehreren Stellen mit verschiedenem Ausgabevokabular | 30 | korrigiert
130 | duplication | 132–133, 248–249, 403–412, 418–426 | Innerdateiliche Mikro-Duplikate in `blitz.rs` (Champion-ID-Extraktion, Late-Item-Aufbau) | 95 | neu
131 | duplication | 17–26 | Mayhem-Tier-Skala „S A B C D“ mehrfach hart codiert | 50 | korrigiert
132 | duplication | 131–135 | champion_id-als-String-oder-Zahl-Idiom dreimal (zweimal in blitz.rs, einmal in augment_provider) | 85 | korrigiert
133 | duplication | 163–176 | `blitz_pos_back` dupliziert die Rückwärts-Positions-Abbildung aus `tier_list.rs`/`trends.rs` — Konsolidierung statt normalize-Verdacht | 55 | korrigiert
134 | duplication | 188–191 | Boots-Allowlists in Blitz und Mobalytics divergieren | 45 | korrigiert
135 | duplication | 191 | Zwei divergierende `BOOTS_IDS`-Allowlisten (Blitz 9 IDs vs. Mobalytics 19 IDs) | 75 | bestätigt
136 | duplication | 188–191 | Zwei handgepflegte Boots-ID-Listen, die auseinanderlaufen | 45 | korrigiert
137 | duplication | 191 | BOOTS_IDS-Allowlist divergiert zwischen blitz (9) und mobalytics (20) | 80 | bestätigt
138 | duplication | 477 | Lanen-Literal statt `OPGG_POSITIONS`; leere Hüllen-JSON in Blitz und op.gg ähnlich | 50 | korrigiert
139 | duplication | 132–134 | Champion-ID-Extraktion in blitz.rs zweimal identisch kopiert | 80 | neu
140 | quality | 643–647 | No-op-Ersetzung im Test `mayhem_champ_entry_matches_hub_renderer_contract` | 90 | bestätigt
141 | quality | 199–206 | Umständliche Regionsschleife in `blitz()` | 55 | bestätigt
142 | quality | 643–646 | No-op-Ersetzung im Hub-Vertragstest | 85 | bestätigt
143 | quality | 138 | Codezeilen in blitz.rs über der rustfmt-Standardbreite | 40 | korrigiert
144 | quality | 35–56 | Fallunterscheidung bei Namen nach Groß-/Kleinschreibung uneinheitlich | 20 | bestätigt
145 | quality | 265–494, 266, 286 | `blitz_normalize` klont die Build-Liste und die Rune-Liste unnötig (≈230 Zeilen lange Funktion) | 85 | bestätigt
146 | quality | 64 | `fetch_mayhem_augments` ist `pub`, obwohl der einzige Rust-Aufrufer crate-intern ist | 85 | neu
147 | quality | 200–232 | AUTO-Rollensuche verschluckt Netzfehler und meldet sie als „keine Rolle“ | 65 | bestätigt
148 | test-redundancy | 677–686 | Test `sorts_by_tier_then_name` pinnt dieselbe Sortier-Invariante wie der Fixture-Test bereits strenger | 90 | bestätigt
149 | test-redundancy | 677–685 | Test `sorts_by_tier_then_name` ist durch `parses_blitz_champ_augments_and_ignores_decoys` abgedeckt | 60 | bestätigt
150 | test-redundancy | 677–686 | `sorts_by_tier_then_name` ist strikt schwächer als die Exakt-Reihenfolge im Nachbar-Test | 80 | bestätigt
151 | test-redundancy | 677–685 | Test `sorts_by_tier_then_name` ist im exakten Reihenfolge-Test enthalten, Namens-Tiebreak ungetestet | 65 | korrigiert
152 | test-redundancy | 643–646 | Test `mayhem_champ_entry_matches_hub_renderer_contract` enthält einen No-op-Guard | 95 | bestätigt
