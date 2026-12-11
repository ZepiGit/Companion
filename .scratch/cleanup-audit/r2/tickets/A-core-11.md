# Ticket A-core-11

## Owned paths
- `crates/companion-core/src/profile.rs`
- `crates/companion-core/src/profile_collection/collator.rs`
- `crates/companion-core/src/profile_collection/data.rs`
- `crates/companion-core/src/profile_collection/lightbox.rs`
- `crates/companion-core/src/profile_collection/mod.rs`
- `crates/companion-core/src/profile_collection/rarity.rs`
- `crates/companion-core/src/profile_collection/view.rs`
- `crates/companion-core/src/profile_history/cache.rs`
- `crates/companion-core/src/profile_history/data.rs`
- `crates/companion-core/src/profile_history/detail.rs`
- `crates/companion-core/src/profile_history/field.rs`
- `crates/companion-core/src/profile_history/gold.rs`
- `crates/companion-core/src/profile_history/mod.rs`
- `crates/companion-core/src/profile_history/perf.rs`
- `crates/companion-core/src/profile_history/row.rs`
- `crates/companion-core/src/profile_history/runes.rs`
- `crates/companion-core/src/profile_history/skills.rs`
- `crates/companion-core/src/profile_history/source.rs`
- `crates/companion-core/src/profile_history/time.rs`
- `crates/companion-core/src/profile_overview/accounts.rs`
- `crates/companion-core/src/profile_overview/clock.rs`
- `crates/companion-core/src/profile_overview/lenient.rs`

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
1. `.scratch/cleanup-audit/r2/verdicts/A-core-11.tsv` — exactly one line per finding number, tab-separated:
   `<number>\t<VERDICT>\t<one-line note>`. VERDICT is one of:
   `DONE` (you changed code for it) · `ALREADY` (already fixed or the code is gone) · `FALSE` (claim is wrong) ·
   `DUP` (same issue as another row; note = `see #<number>`; the other row carries the real verdict) ·
   `RULE` (claim true, a rule above forbids the change; name the rule) · `CROSS` (claim true, needs edits outside your paths or
   central handling; note = exact change) · `BUG` (verified faulty behavior, see rule 4) · `NOCHANGE` (claim true but no concrete
   behavior-preserving improvement exists; say why).
2. `.scratch/cleanup-audit/r2/reports/A-core-11.md` with the sections: `## Done` (one bullet per change: file, symbol, what, proof of
   zero references or of identical behavior), `## Deleted tests` (names + proof, or "none"), `## Cross` (bullets precise enough
   for another engineer to do the change), `## Bugs` (verified, with trigger and effect), `## Checks for the orchestrator`.
Your final answer: counts per verdict, the files you changed, and anything that blocked you.

## Findings (151 rows; columns: number | category | lines at audit time | claim | model confidence % | audit status)

### `crates/companion-core/src/profile.rs` (23)

1 | dead-code | 760–770 | `pool_matches` nur vom Test genutzt, Produktion hat eigene Kopie | 85 | korrigiert
2 | dead-code | 760–773 | `pool_matches` ist ungenutzter Produktcode, die echte Filterung läuft in `pool_detail` | 95 | korrigiert
3 | dead-code | 757–770 | Produktiv ungenutzte Funktion `pool_matches` (nur Testaufrufer) | 90 | korrigiert
4 | dead-code | 760–771 | `profile::pool_matches` ist produktiv tot und dupliziert die Filterlogik von `pool_detail` | 85 | korrigiert
5 | dead-code | 760–770 | `pool_matches` ist produktiv tot, die Logik läuft parallel in `profile_pool.rs` | 90 | korrigiert
6 | duplication | 595–611 | ECMAScript-Whitespace-Prädikat sechsfach dupliziert | 92 | korrigiert
7 | duplication | 595–610 | ECMAScript-Whitespace-Menge sechsmal implementiert | 90 | korrigiert
8 | duplication | 1041–1051 | Viermal dieselbe Tausendergruppen-Schleife (`group_integer`/`grouped`/`grouped_number`/`locale_int`) | 85 | bestätigt
9 | duplication | 1041–1051 | Ziffern-Gruppierung vierfach implementiert | 90 | korrigiert
10 | duplication | 1041–1050 | Dreier-Gruppierung für Tausender viermal implementiert, Trennertabellen mehrfach | 85 | korrigiert
11 | duplication | 53–67 | KdaTriple-Boilerplate an acht Konstruktionsstellen | 80 | neu
12 | duplication | 595–612 | `strip_js_whitespace` dupliziert das exakte ECMAScript-`\s`-Set aus `context::is_js_whitespace` | 95 | korrigiert
13 | duplication | 216–220 | `KdaTriple`-Literal aus `MatchRow` sechsmal wiederholt | 85 | neu
14 | duplication | 216–220 | `KdaTriple`-Literale werden an mehreren Stellen von Hand gebaut statt per `MatchRow`-Methode | 90 | korrigiert
15 | duplication | 595–610 | ECMAScript-Whitespace-Set in `profile.rs` ausgespellt statt `context::is_js_whitespace` | 95 | bestätigt
16 | duplication | 53 | `KdaTriple { kills, deaths, assists }` wird an neun Stellen von Hand gebaut | 85 | neu
17 | duplication | 1041–1052 | Tausendergruppierung in `fmt_compact` ist eine von vier Kopien desselben Dreierschleifen-Algorithmus | 88 | korrigiert
18 | duplication | 100–111 | KDA-Ratio und Prozentrechnung inline wiederholt; verworfene Berechnungen (`let _ = kda`) | 80 | korrigiert
19 | duplication | 123 | Winrate- und KDA-Formeln in `profile.rs` mehrfach inline | 55 | korrigiert
20 | duplication | 775–782 | Die Pool-Exclusion-Listen stehen ein zweites Mal als SQL-Literale im Backend | 72 | korrigiert
21 | quality | 100–105 | Verworfener KDA-Wert `let _ = kda;` als Gültigkeitsprüfung – zweimal | 85 | korrigiert
22 | quality | 100–105 | Quality – `let _ = kda;` als Guard-Hack | 75 | korrigiert
23 | unused-export | 760–772 | `pool_matches` wird nur vom Test benutzt; Filter+Take-5 sind in `profile_pool` dupliziert | 95 | korrigiert

### `crates/companion-core/src/profile_collection/collator.rs` (9)

24 | duplication | 12 | Zwei verschiedene `locale_compare`-Implementierungen in companion-core; der Collator nutzt die Builds-Variante statt der Champs-Variante | 82 | korrigiert
25 | duplication | 12 | Zwei verschiedene `locale_compare`-Implementierungen im Core, Collator nutzt die abweichende Builds-Variante | 85 | korrigiert
26 | duplication | 12 | Zwei `locale_compare` mit unterschiedlicher Logik in companion-core | 40 | korrigiert
27 | duplication | 12 | Rang-oder-Root-Regel und `locale_compare` doppelt, mit abweichendem Fallback | 65 | bestätigt
28 | duplication | 19–25 | `#<id>`-Fallback für namenlose Champions dreimal in der Collection implementiert | 80 | bestätigt
29 | duplication | 19–26 | Der `#<id>`-Fallback für namenlose Champions ist dreimal handgeschrieben | 82 | bestätigt
30 | quality | 17–26 | Champion-Namens-Fallback in der Collection mit zwei Konventionen | 50 | korrigiert
31 | unused-export | 38–40 | `Collator::root` wird nur von Tests benutzt | 80 | neu
32 | unused-export | 37–39 | `Collator::root()` nur von Tests genutzt | 80 | neu

### `crates/companion-core/src/profile_collection/data.rs` (2)

33 | duplication | 52 | Vier wortgleiche Listen-Accessoren und mehrfach identischer Non-Empty-Filter in `Collection`/`InventoryEntry` | 75 | korrigiert
34 | quality | 51–53 | Wiederholtes Accessor-Muster in data.rs (`non_empty` und Listen-Getter) | 60 | korrigiert

### `crates/companion-core/src/profile_collection/lightbox.rs` (1)

35 | duplication | 10 | `replace_tokens` zweimal implementiert (String- und &str-Variante), Lightbox nutzt die fremde | 90 | korrigiert

### `crates/companion-core/src/profile_collection/mod.rs` (1)

36 | unused-export | 20 | `champion_name` wird über das Modul-Re-Export nicht genutzt | 60 | bestätigt

### `crates/companion-core/src/profile_collection/rarity.rs` (1)

37 | duplication | 63–67 | CDragon-Rarity-Token-Mapping doppelt im Backend statt in core `Rarity` | 65 | neu

### `crates/companion-core/src/profile_collection/view.rs` (20)

38 | duplication | 11 | `js_trim` (ECMAScript-Whitespace) ist in core vierfach implementiert | 80 | korrigiert
39 | duplication | 791–798 | Trefferzeile und Einzelgruppe in `page_view` mehrfach kopiert | 85 | bestätigt
40 | duplication | 871–877 | Vierfach kopierter Treffertext und doppelte Ein-Gruppen-Logik in `page_view` | 85 | bestätigt
41 | duplication | 871–878 | Identischer Hits-Text in drei Kategorie-Armen (`page_view`) | 95 | bestätigt
42 | duplication | 871–877, 905–911, 930–936 | `hits_text` für Icons/Wards/Emotes dreimal identisch im selben Match | 90 | korrigiert
43 | duplication | 533–555 | `ward_card` und `emote_card` sind dieselbe PlainCard-Konstruktion | 85 | bestätigt
44 | duplication | 841–852 | Gruppenaufbau für Skins und Wards ist identisch dupliziert | 85 | bestätigt
45 | duplication | 533–555 | `ward_card`/`emote_card` duplizieren PlainCard-Aufbau | 75 | neu
46 | duplication | 841–853 | Skins- und Wards-Gruppenbau sind identisch | 85 | bestätigt
47 | duplication | 45–58 | Splash-URL wird doppelt gebaut, Alias-Auflösung weicht ab | 70 | bestätigt
48 | duplication | 20–44 | Bild-Host-Allowlist dreifach gepflegt (Collection-Gate, Backend-Cache, CSP), Kommentare driften | 70 | korrigiert
49 | duplication | 841–849 | Gruppen-Bau für Skins und Wards zweimal identisch (jscpd-Paar) | 85 | korrigiert
50 | duplication | 841–851, 893–903 | Gruppenbau (group_by → Group-Map) für Skins und Wards zweimal im page_view-Match (das jscpd-Paar) | 75 | neu
51 | duplication | 11 | `replace_tokens` ist in core zweimal implementiert | 90 | bestätigt
52 | duplication | 533–551 | `ward_card` und `emote_card` teilen Bildauflösung und Namensbehandlung | 60 | korrigiert
53 | duplication | 18–25 | Bild-Host-Allowlist ist dreifach gepflegt, CSP-Kommentare widersprechen sich | 60 | korrigiert
54 | duplication | 48–58 | Splash-URL-Bau zweifach implementiert, aber Lookup-Semantik verschieden (JADE ist Absicht) | 65 | korrigiert
55 | duplication | 687–691 | Identisches erstes `SumBox`-Element in beiden Rail-Zweigen von `page_view` | 80 | neu
56 | duplication | 48–60 | Splash-URL-Bau doppelt — `view.rs` hartcodiert vs. `assets_url.rs` mit Katalog-Konstante (beide companion-core), aber unterschiedliche Champion-Auflösung | 70 | korrigiert
57 | duplication | 500–505 | Monogramm-Bildung (erster Buchstabe groß) zweimal — benannte Funktion in view.rs, Inline-Kopie in sidebar.rs | 55 | neu

### `crates/companion-core/src/profile_history/cache.rs` (7)

58 | dead-code | 7 | Ungenutzte pub-Oberfläche in `InsertionCache` | 75 | korrigiert
59 | duplication | 40–44 | Parallele Kapazitäts-Eviction im Backend – Beobachtung, keine direkte Zusammenführung | 30 | korrigiert
60 | duplication | 13–53 | Parallele Kapazitätsbegrenzung für Caches im Backend | 30 | bestätigt
61 | duplication | 7–84 | Begrenzter Cache mit Eviction im Backend parallel zum Core-`InsertionCache` (gleicher Name, andere Semantik) | 45 | korrigiert
62 | quality | 7 | Überzogene Sichtbarkeit und ungenutzte Methoden in `profile_history/cache.rs` | 75 | korrigiert
63 | unused-export | 7 | Unbenutzte `pub`-API von `InsertionCache` (nur interner Gebrauch) | 90 | korrigiert
64 | unused-export | 7, 32–44, 76–82 | `InsertionCache` exponiert Methoden und Konstante ohne Produktaufrufer | 85 | korrigiert

### `crates/companion-core/src/profile_history/data.rs` (4)

65 | duplication | 59–65 | Sieben `serialize`-Funktionen in data.rs sind identisch zur generischen Impl von `Field<T>` | 85 | bestätigt
66 | duplication | 35–238 | Acht repetitive leniente Serde-Module in data.rs (Serialize/Deserialize-Ritual) | 90 | bestätigt
67 | duplication | 59–64 | Serialize-Shims in data.rs wiederholen die blanket impl von Field<T> | 90 | bestätigt
68 | duplication | 32–46 | Acht Serde-Helfermodule in `data.rs` mit wortgleichen `serialize`-Zweigen | 75 | korrigiert

### `crates/companion-core/src/profile_history/detail.rs` (6)

69 | duplication | 93–108 | Detail-Pfad serialisiert alle Teilnehmer zweimal nach `Value` (`find_self` + `teams`) | 90 | korrigiert
70 | duplication | 20 | Platzhalter „–“ ist in vier Modul-Konstanten und ~21 Produktions-Literalen verteilt | 75 | korrigiert
71 | duplication | 20 | Unbekannt-Platzhalter „–“ (`\u{2013}`) in zwei Darstellungen im Scope | 85 | neu
72 | duplication | 98–101 | Participant→Value-Konvertierung in detail.rs zweimal identisch | 45 | korrigiert
73 | quality | 93–110 | JSON-Umwege in der Detail-Ansicht (doppelte Serialisierung; Clone-Frage offen) | 35 | korrigiert
74 | unused-export | 121 | pub-API, die produktiv nur intern oder nur von Tests genutzt wird | 80 | bestätigt

### `crates/companion-core/src/profile_history/field.rs` (3)

75 | duplication | 11–105 | `Field<T>`-Zwilling in companion-core (tolerant) und companion-ipc (strict) | 75 | korrigiert
76 | unused-export | 35–37 | `Field::is_some` nur von Tests genutzt, kein Produktaufrufer | 70 | neu
77 | unused-export | 34–37 | `Field::is_some` wird nur von einem Integrationstest genutzt (kein Produktaufrufer) | 85 | korrigiert

### `crates/companion-core/src/profile_history/gold.rs` (1)

78 | duplication | 88–122 | SVG-Charts in gold.rs und perf.rs bauen Elemente parallel nach | 65 | korrigiert

### `crates/companion-core/src/profile_history/mod.rs` (11)

79 | duplication | 122–141 | js_to_number ist eine von sechs JS-Number()-Varianten im Core, mit Abweichungen | 75 | korrigiert
80 | duplication | 126–141 | JS-Number-/Safe-Integer-Coercion mehrfach nachgebaut (Anker: js_to_number, integer_of) | 55 | korrigiert
81 | duplication | 79–102 | Shard-Namen werden in der App als deutsche Tabelle dupliziert | 65 | bestätigt
82 | duplication | 126–141 | Flache `js_to_number`/`js_number`/`number`-Helfer mehrfach in der Crate mit unterschiedlicher String-Semantik | 70 | korrigiert
83 | duplication | 104–112 | rune_name existiert zweimal (plus Closure in der App) – Leer-Verhalten an den Aufrufern folgenlos | 80 | korrigiert
84 | duplication | 105–112 | `rune_name` fast identisch in `profile_history/mod.rs` (pub) und `rec_model/runes.rs` (privat) | 80 | bestätigt
85 | duplication | 96 | `SHARD_ROWS` zweimal identisch definiert | 95 | korrigiert
86 | duplication | 94–96 | SHARD_ROWS ist zweimal identisch definiert | 95 | bestätigt
87 | duplication | 94–96 | `SHARD_ROWS` bytegleich in `profile_history/mod.rs` und `rec_model/runes.rs` dupliziert | 95 | bestätigt
88 | duplication | 94–96 | `SHARD_ROWS` ist doppelt definiert (identische Werte) | 90 | bestätigt
89 | quality | 126–139 | JS-Number- und JS-Trim-Helfer in sechs bzw. drei Kopien | 55 | korrigiert

### `crates/companion-core/src/profile_history/perf.rs` (1)

90 | duplication | 105–121 | KDA-Reihe wird in perf_chart doppelt berechnet, KdaTriple-Bau wiederholt sich 8-mal | 75 | bestätigt

### `crates/companion-core/src/profile_history/row.rs` (14)

91 | duplication | 132–143 | Lane→`pos.*`-Key-Abbildung mehrfach, obwohl `context.rs` die kanonischen Rollen schon besitzt | 90 | korrigiert
92 | duplication | 132–144 | Rollen-Label-Tabelle fünfmal kopiert, teils tote Zweige in row.rs | 90 | korrigiert
93 | duplication | 132–143 | Rollen-/Lane-Schlüssel sechsmal, mit abweichender Normalisierung | 75 | korrigiert
94 | duplication | 103–112 | `mode_label` vierfach implementiert (Scope-Kopie in `row.rs`, drei weitere in core, plus abweichender Banner-Fallback) | 93 | korrigiert
95 | duplication | 102–111 | mode_label-Tabelle viermal identisch, plus map.*-Variante | 90 | korrigiert
96 | duplication | 103–111 | mode_label (Queue-Modus zu i18n-Schlüssel) vierfach implementiert | 85 | neu
97 | duplication | 103–112 | Mode-Label-Tabelle vierfach in companion-core kopiert | 95 | korrigiert
98 | duplication | 132–142 | Lane-/Rollen-Label (Position zu pos.*) mehrfach implementiert, mit abweichenden Alias-Regeln | 65 | neu
99 | duplication | 190–227 | Drei Icon-Helfer in `row.rs` wiederholen URL+Name-Lookup-Muster der `Assets`-Schicht | 75 | korrigiert
100 | duplication | 199–226 | Icon-Helfer item_icon und spell_icon sind fast identisch | 50 | korrigiert
101 | duplication | 118–127 | Queue-Label-Tabelle in row.rs wiederholt die Filterliste aus source.rs | 55 | bestätigt
102 | quality | 24 | Strich-Platzhalter „–“ als Konstante in vier Modulen und als Literal an vielen Stellen | 45 | korrigiert
103 | test-redundancy | 182–187 | RowView::expandable() wird nur von der Golden-Projektion genutzt, die App prüft game_id selbst | 60 | korrigiert
104 | unused-export | 184–186 | RowView::expandable nur von Tests genutzt, Produkt liest game_id direkt | 90 | neu

### `crates/companion-core/src/profile_history/runes.rs` (9)

105 | duplication | 131–165 | `runes_preview` und `detail_strip` duplizieren die Sekundär-Rune-Schleife (jscpd-Paar im Scope) | 80 | korrigiert
106 | duplication | 407–429 | SHARD_ROWS doppelt definiert und Shard-Reihen in zwei Modulen fast gleich gebaut | 85 | korrigiert
107 | duplication | 132–153 | Wiederholte Mini-/Strip-Schleifen in runes.rs (Preview, Board, Detail-Strip) | 85 | korrigiert
108 | duplication | 132–140 | Primär- und Sekundär-Mini-Schleifen in runes_preview kopieren sich (jscpd-Paar) | 85 | bestätigt
109 | duplication | 132–155 | Primär- und Sekundär-Schleife in runes_preview sind fast identisch | 85 | bestätigt
110 | duplication | 16 | SHARD_ROWS doppelt definiert, rec_model-Kopie samt Re-Export | 90 | bestätigt
111 | duplication | 33–35 | Shard-ID-Bereich (5000..6000) als `is_shard` im Core und inline im Backend | 90 | bestätigt
112 | duplication | 33–35 | Stat-Shard-Bereich 5000..6000 in Core und Backend getrennt definiert | 80 | bestätigt
113 | duplication | 16 | `SHARD_ROWS`-Konstante zweimal definiert (Scope-Import nutzt die eine, rec_model die andere) | 97 | bestätigt

### `crates/companion-core/src/profile_history/skills.rs` (3)

114 | duplication | 14–22 | Skill-Slot-Buchstaben (1–4 zu Q/W/E/R) dreimal implementiert | 85 | bestätigt
115 | duplication | 14–21 | Skill-Buchstaben-Mapping (1/2/3/4 → Q/W/E/R) in Backend dreimal, Core-Variante privat | 85 | bestätigt
116 | quality | 155 | Gedankenstrich "\u{2013}" als Literal oder lokale Konstante an 19 Stellen im Crate | 45 | bestätigt

### `crates/companion-core/src/profile_history/source.rs` (11)

117 | duplication | 152–211 | `sync_outcome` und `backfill_outcome` duplizieren Fehler-/Zähler-Auswertung | 90 | korrigiert
118 | duplication | 152–231 | Fehler-Extraktion aus SyncAnswer in sync_outcome/backfill_outcome doppelt | 95 | bestätigt
119 | duplication | 229–234 | Region-Default „GLOBAL“ in vielen Stellen, drei identische Helfer | 70 | korrigiert
120 | duplication | 152–181 | sync_outcome und backfill_outcome wiederholen Fehler- und Zählerlogik | 80 | bestätigt
121 | duplication | 229–234 | Region-Default "GLOBAL" dreifach als Funktion implementiert | 85 | korrigiert
122 | duplication | 158–163 | sync_outcome und backfill_outcome teilen Fehler- und Zählerlogik | 70 | korrigiert
123 | duplication | 34 | Arena-Queue-Menge [1700, 1710, 1740] mehrfach hartkodiert statt einer Konstanten in core | 90 | bestätigt
124 | duplication | 230–234 | stored_region doppelt zu champs_model::rec_region (ungelesener Leerstring-Filter) | 75 | neu
125 | duplication | 34 | Arena-Queue-Menge 1700/1710/1740 mehrfach hartcodiert | 80 | korrigiert
126 | duplication | 31–34 | Arena-Queue-Menge {1700, 1710, 1740} an vielen Stellen als Literal oder privat dupliziert | 80 | korrigiert
127 | duplication | 23–29 | Queue-ID-zu-Label-Zuordnung zweimal (Filter und Zeilenlabel) | 60 | bestätigt

### `crates/companion-core/src/profile_history/time.rs` (6)

128 | duplication | 11–17 | `time_label` ist ungenutztes `pub` (nur interner Einmal-Aufruf), `MAX_DATE_MS` dreifach definiert | 92 | bestätigt
129 | duplication | 11 | MAX_DATE_MS-Konstante (JS-Date-Grenze) dreifach als Literal definiert | 70 | neu
130 | duplication | 11 | JS-Date-Grenze MAX_DATE_MS = 8.64e15 dreimal definiert | 95 | bestätigt
131 | quality | 11 | time_label nur intern genutzt, MAX_DATE_MS dreimal definiert, Lang-Fallback fünfmal | 75 | korrigiert
132 | unused-export | 13–17 | time_label ist eine pub-Hülle ohne externen Nutzer | 70 | korrigiert
133 | unused-export | 15–17 | pub fn time_label ohne externe Aufrufer | 95 | bestätigt

### `crates/companion-core/src/profile_overview/accounts.rs` (10)

134 | duplication | 68–79, 93–98, 155–161 | Identitätsfelder mehrfach manuell kopiert (OwnAccount/FavoriteAccount/AccountIdentity, inkl. App- und IPC-Stellen) | 70 | korrigiert
135 | duplication | 118–133, 184–202 | Dedup-Filter in `favorite_accounts`/`recent_accounts` wortgleich (jscpd accounts.rs:119-132 ↔ 186-199 bestätigt) | 95 | bestätigt
136 | duplication | 116–133 | `favorite_accounts` und `recent_accounts` mit identischem Filter | 85 | bestätigt
137 | duplication | 117–133 | `favorite_accounts` und `recent_accounts` teilen die Dedupe-Pipeline | 90 | bestätigt
138 | duplication | 121–131, 188–198 | Zwei byte-identische Filterblöcke für gültige, eindeutige Account-Zeilen in accounts.rs | 95 | korrigiert
139 | duplication | 18–21, 203–206 | `cache_key` ist ein reiner Pass-through auf `PrefKeys::profile_cache`, und die beiden `pub`-Konstanten MAX_* haben keinen externen Konsumenten | 90 | korrigiert
140 | duplication | 43–45 | `utf16_len` (accounts.rs:43) = `js_len` (champs_model.rs:216), Inline-Stelle in `valid_puuid` | 95 | korrigiert
141 | duplication | 43–45 | UTF-16-Längen-Helfer mehrfach implementiert (Sammel-Finding, Einsparung korrigiert) | 50 | korrigiert
142 | quality | 43–45 | UTF-16-Länge (`encode_utf16().count()`) in fünf Kopien | 60 | korrigiert
143 | quality | 203–206 | Durchgereichte Wrapper-Funktion und überflüssige pub-Sichtbarkeit | 60 | korrigiert

### `crates/companion-core/src/profile_overview/clock.rs` (6)

144 | duplication | 16–29 | Hinnant-Zivilkalender in fünf Kopien über drei Crates, plus `MAX_DATE_MS` in drei Kopien | 80 | korrigiert
145 | duplication | 7 | Howard-Hinnant-Kalender ×3 (`civil_from_days` / `iso_string` / `unix_year`), `MAX_DATE_MS` ×3 | 85 | korrigiert
146 | duplication | 18–34 | `unix_year` im Backend dupliziert `clock::year_of_ms` (+ dritte Kopie in jungle_route) | 90 | korrigiert
147 | duplication | 7–30 | Hinnant-`civil_from_days` und JS-Date-Grenze `MAX_DATE_MS` mehrfach implementiert (clock.rs ↔ backend game_watcher; Konstante dreifach) | 85 | korrigiert
148 | duplication | 18–30 | `civil_from_days` auch in `jungle_route::iso_string` kopiert | 85 | neu
149 | unused-export | 32–34 | `year_of_ms` ist (außerhalb seiner eigenen Tests) ungenutzt – nur indirekt über `local_year_of_ms` und im Integrationstest erreicht | 85 | bestätigt

### `crates/companion-core/src/profile_overview/lenient.rs` (2)

150 | duplication | 10–37 | Lenient-Deserializer-Familie über drei Crates verteilt (Lauf 1: F6), plus JS-Zahl-Serializer in lenient.rs gegen drei Varianten | 50 | korrigiert
151 | duplication | 41–52 | `serialize_number` (lenient) vs. `ser_js_number` (draft.rs) vs. `JsNumber` (build.rs:184) | 80 | korrigiert
