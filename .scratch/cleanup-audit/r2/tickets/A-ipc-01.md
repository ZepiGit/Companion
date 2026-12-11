# Ticket A-ipc-01

## Owned paths
- `crates/companion-ipc/src/backend.rs`
- `crates/companion-ipc/src/commands.rs`
- `crates/companion-ipc/src/events.rs`
- `crates/companion-ipc/src/lib.rs`
- `crates/companion-ipc/src/payloads.rs`
- `crates/companion-ipc/src/payloads/augments.rs`
- `crates/companion-ipc/src/payloads/catalog.rs`
- `crates/companion-ipc/src/payloads/collection.rs`
- `crates/companion-ipc/src/payloads/draft.rs`
- `crates/companion-ipc/src/payloads/history.rs`
- `crates/companion-ipc/src/payloads/meta.rs`
- `crates/companion-ipc/src/payloads/profile.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-ipc-01.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-ipc-01.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (159 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-ipc/src/backend.rs` (4)

1 | docs | 3–6 | Kommentarstand von vor D-71 — die Naht beschreibt ein gelöschtes Tauri-Shell-Modell als gegenwärtig | 95 | korrigiert
2 | docs | 3–5 | Veraltete Tauri- und Ticket-Verweise in den ipc-Kommentaren | 90 | korrigiert
3 | docs | 3–5 | Veraltete Tauri- und Ticket-Verweise in Kommentaren | 90 | bestätigt
4 | test-redundancy | 24–101 | `backend.rs` ist zu ~77 % ein selbstreferenzieller Test — das Testmodul prüft nur sein eigenes Double | 55 | neu

### `crates/companion-ipc/src/commands.rs` (49)

5 | architecture | 272 | Fünf leere Args-Structs, die nur `{}` serialisieren | 90 | bestätigt
6 | architecture | 270–272 | Fünf leere Args-Structs als typisierte Hüllen um `{}` | 40 | neu
7 | dead-code | 272, 300, 304, 316, 345 | Fünf leere Argument-Structs produzieren nur `{}` — `json!({})` tut es schon | 85 | bestätigt
8 | dead-code | 243–254 | Serialize/Deserialize für CommandName ohne Aufrufer | 85 | bestätigt
9 | dead-code | 306–312 | SetJungleTrackerConfigArgs wird nie konstruiert | 85 | korrigiert
10 | dead-code | 306–312 | `SetJungleTrackerConfigArgs` ist tot — der echte Vertrag lebt im Backend-Binder | 95 | korrigiert
11 | dead-code | 306–312 | `SetJungleTrackerConfigArgs` ohne Verwendung | 85 | bestätigt
12 | dead-code | 306–312 | `SetJungleTrackerConfigArgs` ist tote, doppelte IPC-Typdefinition | 95 | bestätigt
13 | dead-code | 306–312 | SetJungleTrackerConfigArgs ist ungenutzt (nur Re-Export) | 90 | bestätigt
14 | dead-code | 306–312 | SetJungleTrackerConfigArgs ist ungenutzt | 85 | korrigiert
15 | dead-code | 306–312 | `SetJungleTrackerConfigArgs` ist ungenutzt — Aufrufer baut das JSON von Hand | 95 | bestätigt
16 | docs | 3 | Veraltete Tauri-/`src-tauri`-Kommentare in IPC-, App- und Design-Sync-Dateien | 90 | korrigiert
17 | docs | 80 | Veraltete Doku mit Verweisen auf gelöschte Pfade, Tauri und Ticket-Nummern | 90 | korrigiert
18 | docs | 256 | Veraltete Pfad- und Toolverweise in Kommentaren (src-tauri/, ui/, tauri-config.spec) | 90 | korrigiert
19 | docs | 2–3 | Veraltete Tauri-, src-tauri- und contract.md-Verweise in Kommentaren und Testnamen | 85 | bestätigt
20 | docs | 80 | Ticket-Nummern und überholte „until then“-Kommentare | 90 | bestätigt
21 | duplication | 14–85 | Variantenlisten CommandName/EventName dreifach gepflegt (Enum, ALL, as_str) | 70 | neu
22 | duplication | 12–254 | Drei handgepflegte Namenslisten pro Enum (Variante, `ALL`, `as_str`) | 55 | korrigiert
23 | duplication | 12–255 | Wire-Name-Enums duplizieren Enum-/ALL-/as_str-Listen und die vier Trait-Impls | 80 | korrigiert
24 | duplication | 13–254 | Wire-Namen-Enums mit dupliziertem Boilerplate (CommandName / EventName) | 75 | bestätigt
25 | duplication | 12–255 | Wire-Name-Enums in `commands.rs` und `events.rs` dreifach gelistet, Trait-Impls wortgleich dupliziert | 90 | korrigiert
26 | duplication | 256–263 | Argument-Strukturen für dieselben Commands sind zweimal definiert (companion-ipc und companion-backend) | 25 | korrigiert
27 | duplication | 88–253 | `CommandName` und `EventName` duplizieren ~200 Zeilen identische Tabellen-Boilerplate | 70 | korrigiert
28 | duplication | 290–341 | Argument-Schemata doppelt (companion-ipc *Args vs. companion-backend command_args.rs) | 55 | korrigiert
29 | duplication | 225–254 | Wire-Name-Impls für CommandName und EventName dupliziert | 80 | bestätigt
30 | duplication | 225–256 | CommandName und EventName haben identische Trait-Implementierungen | 85 | bestätigt
31 | duplication | 225–256 | Boilerplate der beiden Namens-Enums wortwörtlich doppelt (Display/FromStr/Serialize/Deserialize + ALL/as_str-Struktur) | 85 | korrigiert
32 | duplication | 225 | jscpd-Klonpaare commands.rs ↔ events.rs: identisches Name-Boilerplate zweimal | 90 | bestätigt
33 | duplication | 225–255 | CommandName und EventName teilen identisches Namens-Boilerplate | 60 | bestätigt
34 | duplication | 256–263 | `JungleRouteSide` ist dreifach vorhanden (Wire-Enum, Backend-Enum, Core-`Side`) | 70 | korrigiert
35 | duplication | 321–341 | Arg-Structs für dieselben Wire-Formen doppelt (IPC und Backend) | 40 | neu
36 | duplication | 225–256 | `Display`/`FromStr`/`Serialize`/`Deserialize` für Command- und Event-Namen dupliziert | 85 | korrigiert
37 | duplication | 256–264 | `JungleRouteSide` existiert dreimal (ipc, backend, core) plus Konvertierungs-Matches an jeder Naht | 80 | korrigiert
38 | duplication | 225–254 | Display/FromStr/Serialize/Deserialize zwischen CommandName und EventName wortgleich dupliziert | 75 | korrigiert
39 | duplication | 272 | Fünf identische leere Args-Structs, nur für `{}`-Serialisierung | 65 | korrigiert
40 | duplication | 260–264 | Argument-Structs (und JungleRouteSide) sind in companion-ipc und companion-backend doppelt definiert | 45 | korrigiert
41 | duplication | 260–264 | Wire-Argumenttypen und JungleRouteSide in companion-ipc und companion-backend doppelt definiert | 60 | korrigiert
42 | duplication | 270–272 | Fünf identische leere Argument-Structs für argumentlose Commands | 50 | neu
43 | duplication | 272, 300, 304, 316, 345 | Fünf leere Args-Structs mit identischer Definition | 85 | korrigiert
44 | duplication | 256–263 | JungleRouteSide ist zweimal definiert (ipc und backend) | 90 | korrigiert
45 | duplication | 256–263 | `JungleRouteSide` existiert zweimal identisch — IPC und Backend pflegen dieselbe Wire-Enumeration separat | 75 | bestätigt
46 | duplication | 256–263 | JungleRouteSide doppelt definiert (companion-ipc und companion-backend) | 80 | bestätigt
47 | duplication | 256–264 | `JungleRouteSide` existiert zweimal mit identischer Serde-Form (ipc + backend) | 90 | korrigiert
48 | quality | 80 | Ticket-Nummern und Ticket-Verweise in Kommentaren | 95 | bestätigt
49 | unused-export | 306–312 | Tote pub Typen ohne Aufrufer (Sammelfinding) | 85 | bestätigt
50 | unused-export | 306–312 | SetJungleTrackerConfigArgs ist ein Platzhalter ohne Nutzer | 90 | bestätigt
51 | unused-export | 310 | `SetJungleTrackerConfigArgs` wird nie gebaut — der Sender schickt rohes JSON | 90 | bestätigt
52 | unused-export | 306–312 | `SetJungleTrackerConfigArgs` ist tote Duplikat-Handhabe — sein Zwilling im Backend ist der lebende | 90 | bestätigt
53 | unused-export | 306–312 | Platzhalter-Argumenttyp SetJungleTrackerConfigArgs ohne Verbraucher | 90 | korrigiert

### `crates/companion-ipc/src/events.rs` (1)

54 | dead-code | 85–89 | `impl Display for EventName` wird nirgends gebraucht | 65 | neu

### `crates/companion-ipc/src/lib.rs` (11)

55 | unused-export | 27–66 | Crate-Root-Re-Exports ohne Verwendung außerhalb von companion-ipc | 45 | korrigiert
56 | unused-export | 55–65 | Verschachtelte Draft-/Profile-Typen: Root-Re-Exports in `lib.rs` sind tot (Recommendations/Trends-Typen sind dagegen gar nicht am Root re-exportiert) | 90 | korrigiert
57 | unused-export | 50–65 | Ungenutzte Wurzel-Re-Exports verschachtelter Payload-Typen (Sammel-Finding) | 90 | korrigiert
58 | unused-export | 50–52, 55–57, 60, 64–65 | Ungenutzte Re-Exports und Typ-Aliasse in companion-ipc | 85 | korrigiert
59 | unused-export | 27–32 | Root-Re-Exports der commands-Argument-Structs in lib.rs werden nie über den Root-Pfad genutzt | 80 | neu
60 | unused-export | 27–32 | Root-Re-Exports für Args-Structs und `JungleRouteSide` haben keine Konsumenten | 90 | korrigiert
61 | unused-export | 27–32 | Root-Re-Exports der Command-Args-Structs und von JungleRouteSide in lib.rs sind ungenutzt | 80 | neu
62 | unused-export | 36 | Root-Re-Exports ohne Namensgebrauch außerhalb der ipc-Tests (ActiveLiveSnapshot, TierEntry, MayhemAugment, Pool-Status, AugmentPicksPlayer, LoadingReason) | 55 | neu
63 | unused-export | 55–58 | Elf Root-Re-Exports ohne Nutzer außerhalb companion-ipc | 65 | korrigiert
64 | unused-export | 56–57, 64–65 | Verwaiste Root-Re-Exporte verschachtelter Draft-/Profile-Typen in `lib.rs` | 90 | neu
65 | unused-export | 50 | Unbenutzter Alias MatchHistoryPayload, nur über Root-Re-Export erreichbar | 90 | korrigiert

### `crates/companion-ipc/src/payloads.rs` (32)

66 | architecture | 348–412 | Zwei `Field<T>`-Enum-Zwillinge über die Crate-Naht (ipc strikt vs. core tolerant) | 65 | korrigiert
67 | architecture | 466–479 | Parallele Wire- und Core-Typen mit 1:1-Mapping (TierEntry/TierRow, MayhemAugment/AugmentEntry) — Mapping ist semantikbedingt nötig | 20 | korrigiert
68 | backend | 320–341 | Beobachtung: hud-Pflichtfelder im Live-Payload, Producer schreibt null (außerhalb des Cleanup-Rahmens) | 65 | korrigiert
69 | dead-code | 154 | Live-Typisierung (`ActiveLiveSnapshot` u. Nested) wird produktiv nur für `items` gelesen | 85 | korrigiert
70 | dead-code | 208–229 | Fixture-only-Felder in `ActiveLiveSnapshot` ohne Produktleser | 80 | bestätigt
71 | dead-code | 226 | Sechs fixture-only Felder in `ActiveLiveSnapshot`, die der Producer nie emittiert | 75 | korrigiert
72 | dead-code | 569–578 | `MayhemChampionAugmentsPayload`-Kopfdaten (`source`, `mode`, `champion_id`, `slug`) nur typisiert, nie gelesen | 85 | bestätigt
73 | dead-code | 594–601 | `MayhemTiersEventPayload` vollständig typisiert, aber im Produkt nur als Zähl-Trigger benutzt | 75 | bestätigt
74 | dead-code | 323–326 | `Hud.game_foreground` typisiert, aber Leser arbeiten auf rohem JSON | 70 | korrigiert
75 | dead-code | 440–442 | `TierListPayload.source` wird typisiert, aber nie gelesen | 85 | bestätigt
76 | dead-code | 745–748 | `ProBuildsResponse.source` typisiert, aber nie gelesen | 80 | neu
77 | dead-code | 594–599 | MayhemTiersEventPayload — nur der Root-Re-Export ist entbehrlich, der Typ ist der einzige typisierte Pin | 50 | korrigiert
78 | dead-code | 208–228 | Typisierte Live-Felder ohne typisierten Leser (Beobachtung, Naht) | 15 | korrigiert
79 | docs | 590–591 | Doc-Kommentar zu mayhem-tiers nennt einen Emitter, den es nicht gibt | 80 | bestätigt
80 | docs | 1–2 | Modulheader verweist auf eine contract.md, die es nicht gibt | 85 | neu
81 | duplication | 348–412 | Tri-state `Field<T>` existiert zweimal (ipc strikt, core tolerant) mit fast identischer API | 70 | korrigiert
82 | duplication | 348–419 | Zwei `Field<T>`-Typen für denselben Drei-Zustand (strict in ipc, tolerant in core) | 55 | korrigiert
83 | duplication | 344–413 | Field-Typ in companion-ipc und companion-core doppelt definiert | 55 | korrigiert
84 | duplication | 348–418 | Zwei `Field<T>`-Typen für dieselbe Drei-Zustände-Semantik (strikt vs. tolerant) | 70 | korrigiert
85 | duplication | 348–416 | Zwei strukturell gleiche `Field`-Enums (ipc strict vs. core tolerant) — Deserialisierungs-Unterschied präzisiert | 35 | korrigiert
86 | duplication | 626–662 | Loading-Enums doppelt (companion-backend state.rs und companion-ipc payloads.rs) | 60 | korrigiert
87 | duplication | 626–663 | Loading-Enums in companion-backend und companion-ipc doppelt definiert | 80 | korrigiert
88 | duplication | 669–749 | Loading-Screen-Spieler-Typen parallel in ipc (strikt) und core-Overlay (tolerant) — REST: Feldlisten-Überlappung | 40 | korrigiert
89 | duplication | 764–766 | `Option<Vec<Option<T>>>`-Abflachung in payloads.rs dreifach von Hand | 85 | bestätigt
90 | duplication | 594–601 | `MayhemTiersEventPayload` dupliziert handgebautes Producer-JSON des Backends | 70 | korrigiert
91 | test-obsolete | 594–599 | Vertragstypen nur von Tests bespielt (MayhemTiersEventPayload, StaticMetaPayload) | 30 | bestätigt
92 | unused-export | 590–599 | MayhemTiersEventPayload wird nur von Tests benutzt | 30 | bestätigt
93 | unused-export | 594 | `MayhemTiersEventPayload` wird produktiv nie geparst — die App zählt das Event nur | 85 | neu
94 | unused-export | 502 | `pub`-Sichtbarkeiten ohne externen Produktaufrufer — `MayhemAugment::to_entry` und vier Katalog-Argument-Konstanten | 85 | korrigiert
95 | unused-export | 502 | `MayhemAugment::to_entry` ist `pub`, wird aber extern nie aufgerufen | 75 | neu
96 | unused-export | 501–513 | MayhemAugment::to_entry ist public-API ohne Aufrufer außerhalb der Datei (Sichtbarkeit zu weit) | 85 | neu
97 | unused-export | 14 | Root-Re-Export von AugmentPicksPlayer ohne Konsumenten (nur Feldtyp) | 80 | neu

### `crates/companion-ipc/src/payloads/augments.rs` (1)

98 | architecture | 18–44 | `AugmentPicksPayload` ist im Produktpfad ein Validierungs-Parse ohne Leser — die Semantik trägt der tolerante Core-Reader | 55 | korrigiert

### `crates/companion-ipc/src/payloads/catalog.rs` (13)

99 | architecture | 189–202 | Lesezweig für Katalog-Antworten ohne withStatus wird im Produktpfad nicht mehr erreicht | 25 | korrigiert
100 | docs | 57–65 | Doc-Verweise auf die nicht mehr vorhandene ui/-Oberfläche | 85 | korrigiert
101 | docs | 60–65 | Doku verweist auf nicht vorhandene `ui/shared.js` (contract.md-Shorthand ist dagegen belegt) | 75 | korrigiert
102 | duplication | 36–55 | Katalog-Argument- und Status-Feldnamen an mehreren Stellen unabhängig gepflegt | 85 | korrigiert
103 | duplication | 36–55 | Protokoll-Argumentschlüssel doppelt definiert (ipc-Konstanten vs. Backend-Literale) — nur CatalogArgs betroffen | 30 | korrigiert
104 | duplication | 243–263 | Handgepflegte Schlüsselliste in `MetaStatus::of_reply` ohne Test-Pin für `manifestPrevious`/`retryAfterMs` | 70 | korrigiert
105 | unused-export | 36, 40, 52, 55 | Nur interner/testgenutzte `pub`-Konstanten und `pipe_name`: Sichtbarkeit zu weit | 80 | korrigiert
106 | unused-export | 36 | Vier Katalog-Konstanten nur intern benötigt (`as_deref`-Teil aus Lauf 1 verworfen, siehe unten) | 70 | korrigiert
107 | unused-export | 40, 52, 55 | Nur intern benutzte Argument-Konstanten unnötig `pub` | 95 | korrigiert
108 | unused-export | 36, 40, 52, 55 | Katalog-Konstanten und `MayhemAugment::to_entry` unnötig `pub` | 95 | korrigiert
109 | unused-export | 40 | Drei pub-Schlüsselkonstanten werden nur innerhalb ihrer Datei benutzt | 85 | korrigiert
110 | unused-export | 40 | pub-Konstanten in catalog.rs nur intern benutzt | 85 | korrigiert
111 | unused-export | 40, 52, 55 | Sammel-Finding – `pub`-Items nur dateiintern genutzt (Konstanten, `Field::as_deref`, `MayhemAugment::to_entry`) | 85 | korrigiert

### `crates/companion-ipc/src/payloads/collection.rs` (6)

112 | unused-export | 22–24 | Re-Export der core-Collection-Typen ohne Konsumenten über den ipc-Root | 60 | bestätigt
113 | unused-export | 22–24 | `collection.rs` re-exportiert Core-Typen nutzlos — und erzeugt eine `InventoryItem`-Namenskollision im Crate-Root | 90 | korrigiert
114 | unused-export | 22–24 | Tote Re-Exporte der Collection-Typen in `companion-ipc` | 95 | korrigiert
115 | unused-export | 22–24 | Collection-Re-Exports (`Collection`, `InventoryEntry`, `InventoryItem`, `SkinEntry`) ungenutzt bzw. nur testseitig genutzt | 90 | korrigiert
116 | unused-export | 22–24 | Drei Root-Re-Exports ohne benannten Konsumenten (`InventoryItem`, `SkinEntry`, `AugmentPicksPlayer`) | 85 | korrigiert
117 | unused-export | 22–24 | Re-Export von SkinEntry und InventoryItem ohne Konsumenten; Namenskollision mit dem Live-InventoryItem | 80 | korrigiert

### `crates/companion-ipc/src/payloads/draft.rs` (7)

118 | architecture | 25–276 | Typed-Payload-Parse in der App ist reine Verwerf-Validierung über Value-Konsumenten | 85 | korrigiert
119 | architecture | 69 | Beobachtung: Wire-Felder, die das Backend schreibt, aber kein Rust-Crate liest (geschützt, keine Entfernungsempfehlung) | 90 | bestätigt
120 | dead-code | 25 | Check-only-Payload-Familien: Draft/Recommendations/Synergies/Trends/AugmentPicks werden nur geparst, nie typisiert gelesen | 80 | korrigiert
121 | dead-code | 55 | Draft-Payloads: mehrere benannte Felder liest kein Konsument (Korrektur: `gameMode`/`queueId`/`mapId`/`modeVariant` werden gelesen — indirekt über `normalize_context`) | 85 | korrigiert
122 | duplication | 25–276 | Wiederholtes `Field`+`extra`-Boilerplate über die Payload-Structs in draft/recommendations/trends | 75 | korrigiert
123 | duplication | 183–237 | Draft-Intel-Wire-Form doppelt definiert (Backend-Produzent vs. ipc-Konsument) | 30 | korrigiert
124 | unused-export | 87 | Feld-Untertypen werden nie mit Namen benannt (Sammel-Finding, nicht additiv zu F1) | 75 | korrigiert

### `crates/companion-ipc/src/payloads/history.rs` (17)

125 | dead-code | 33 | Zwei pub-Typ-Aliasse ohne Verwender | 90 | bestätigt
126 | dead-code | 33 | Ungenutzte Typ-Aliase MatchHistoryPayload und RankHistoryPayload | 90 | korrigiert
127 | dead-code | 32–33 | Typ-Aliasse ohne Nutzer: MatchHistoryPayload und RankHistoryPayload | 90 | bestätigt
128 | docs | 16–21 | D-27-Klammer vereinfacht die Null-Antworten | 70 | korrigiert
129 | duplication | 38–63 | Argument-Structs doppelt: ipc (Schreibseite der App) und backend `args!` (Leseseite) — mit präzisierter Zuordnung | 35 | korrigiert
130 | unused-export | 24–31 | Core→IPC-Durchreiche-Re-Exports in history.rs/profile.rs/meta.rs ohne Produktkonsument | 90 | korrigiert
131 | unused-export | 26–30 | Toter Core-Re-Export-Block in history.rs (11 Typen, nur 5 testweise genutzt) | 85 | neu
132 | unused-export | 26–30 | Ungenutzte Re-Exports aus companion-core in companion-ipc (korrigierte Zusammensetzung) | 75 | korrigiert
133 | unused-export | 26–33 | History-Re-Exports und die Aliase `MatchHistoryPayload`/`RankHistoryPayload` sind ungenutzt | 95 | bestätigt
134 | unused-export | 33 | Zwei Typ-Aliase und neun Re-Exporte ohne Konsumenten — `ChampionPerformance` ausgenommen | 90 | korrigiert
135 | unused-export | 33 | Ungenutzte Typ-Aliase und tote Re-Export-Kette in meinen Dateien | 85 | korrigiert
136 | unused-export | 33 | Zwei reine Typ-Aliase ohne jeden Konsumenten (`MatchHistoryPayload`, `RankHistoryPayload`) | 95 | bestätigt
137 | unused-export | 26–30 | Ungenutzte Root- und Modul-Re-Exports — korrigiert: fünf Namen werden nur von Tests über `companion_ipc::` genutzt | 85 | korrigiert
138 | unused-export | 33 | Ungenutzte Typ-Aliase MatchHistoryPayload und RankHistoryPayload | 90 | bestätigt
139 | unused-export | 31–33 | Typ-Aliasse MatchHistoryPayload und RankHistoryPayload sind ungenutzt | 80 | bestätigt
140 | unused-export | 32–33 | Zwei ungenutzte Typ-Aliasse (MatchHistoryPayload, RankHistoryPayload) | 80 | bestätigt
141 | unused-export | 26–29 | Re-Exporte ohne Konsumenten im IPC-Vokabular (history.rs, meta.rs) — Liste korrigiert | 35 | korrigiert

### `crates/companion-ipc/src/payloads/meta.rs` (7)

142 | architecture | 6–9 | Kompatibilitätspfad „Backend vor runeTrees“ — Kernbefund bestätigt, aber die Begründungslage ist anders als Lauf 1 darstellt | 35 | korrigiert
143 | dead-code | 20 | `StaticMetaPayload` wird produktiv nie geparst — nur Tests; Produkt nutzt einen zweiten, toleranten Parserpfad | 88 | korrigiert
144 | duplication | 25–46 | `StaticMetaPayload` ist ein produktiv ungenutzter dritter Zwilling der StaticMeta-Form | 65 | korrigiert
145 | test-redundancy | 25–46 | StaticMetaPayload wird nur von Tests genutzt (Beobachtung, nicht entfernen) | 25 | bestätigt
146 | unused-export | 25–46 | `StaticMetaPayload` hat keinen Produktkonsumenten — reines Test-Orakel neben dem core-Paralleltyp | 80 | neu
147 | unused-export | 25 | `StaticMetaPayload` und die Alias-Typen `MatchHistoryPayload`/`RankHistoryPayload` haben keinen Produktnutzer | 90 | bestätigt
148 | unused-export | 25–46 | `StaticMetaPayload` wird nur von IPC-Tests benutzt, nicht vom Produkt | 80 | bestätigt

### `crates/companion-ipc/src/payloads/profile.rs` (11)

149 | dead-code | 188–198 | Profile-Payloads: `SearchHit` außer `puuid`, `ProfileStatsPayload.queue_records/recent_by_queue` und `TeammateWindow.limit` ohne Leser | 88 | bestätigt
150 | dead-code | 149–156, 162–176 | `queue_records`/`recent_by_queue` und `TeammateWindow.limit` werden im Produkt nie gelesen — Beobachtung am geschützten Nahtpunkt | 80 | bestätigt
151 | docs | 1–22 | Veralteter Modul-Dok-Verweis auf gelöschte `src-tauri`-Quelle in profile.rs | 95 | bestätigt
152 | docs | 3–4 | Veraltete Doku-Verweise auf gelöschtes src-tauri/ und die „old UI“ — mit Präzisierung der Begründungslage | 85 | korrigiert
153 | docs | 4–5 | Veraltete Tauri- und src-tauri-Verweise in Modul-Doku und Kommentaren | 85 | korrigiert
154 | docs | 4 | Veraltete Doku-Verweise auf entfernte Pfade und die alte UI | 90 | korrigiert
155 | docs | 3–4 | Veraltete Pfad- und Aussageverweise in Modul-Doku | 90 | bestätigt
156 | docs | 3–4 | Veraltete Pfade in den Modul-Docs | 90 | bestätigt
157 | docs | 3–4 | Doku verweist auf nicht vorhandenes Verzeichnis src-tauri | 90 | bestätigt
158 | duplication | 113–146 | Mehrfache `AccountIdentity`-Abbildung für dieselben fünf Felder | 80 | korrigiert
159 | duplication | 117–143 | `identity()`-Konstruktion doppelt (ProfilePayload und SummonerPayload) | 85 | korrigiert
